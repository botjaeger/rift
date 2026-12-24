//! The views phones have of the coding agents in this window's panes
//! (protocol feature `views`, docs/remote-protocol.md).
//!
//! A view is a hidden pane of one phone: its own id, its own terminal at the
//! phone's size, its own byte stream. It is no pane of any tab, so nothing
//! that lists panes knows it. Two kinds:
//!
//! - `feed` (Claude Code, Codex): what the agent's hooks and its session file
//!   say (`rift_core::agent_view`), painted into a [`Canvas`]. The hooks'
//!   data is collected for every pane, whether or not a phone looks.
//! - `program` (OpenCode): the agent's own program again on its session, in a
//!   PTY of its own ([`program`]).
//!
//! One thread ([`worker`]) owns the feeds, reads the session files and
//! paints. The PTY readers and the UI thread only put messages in its queue;
//! control connections answer from [`Shared`], which is locked for moments
//! and never while a file is read or a view is painted. So neither a slow
//! disk nor a busy UI thread holds up the other side.
//!
//! What a view shows comes from the pane or from a file the pane named:
//! untrusted, shown and never run. Which phone a view belongs to is checked
//! here on each request, whatever the gateway checked before.

mod program;
#[cfg(test)]
mod tests;
mod worker;

use crate::control::{Request, Response};
use program::Program;
use rift_core::notifications::Agent;
use rift_pty::ShellRef;
use rift_pty::stream::Canvas;
use rift_remote::protocol::ViewKind;
use rift_remote::{MAX_PHONE_VIEWS, MAX_VIEWS, STREAM_HISTORY, VIEW_LEASE, View, ViewAsk};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant};

/// View ids: the upper half of the ids a window has for its panes, which
/// count up from 1.
const FIRST_ID: u64 = 1 << 23;
const LAST_ID: u64 = (1 << 24) - 1;

/// Bytes of one pane's hook messages that wait for the worker at most. Past
/// it the oldest go: the newest say how the agent stands now, and the session
/// file has the others.
const MAX_WAITING: usize = 4 << 20;

/// The hook messages of one pane that wait, with the block that ran when each
/// came.
#[derive(Default)]
struct Waiting {
    parts: VecDeque<(Option<u64>, String)>,
    bytes: usize,
}

impl Waiting {
    fn cost(part: &str) -> usize {
        // (with what an entry itself takes: the parts can be very short)
        part.len() + 64
    }

    fn pop(&mut self) -> Option<(Option<u64>, String)> {
        let first = self.parts.pop_front()?;
        self.bytes -= Self::cost(&first.1);
        Some(first)
    }

    /// Whether older ones had to go.
    fn push(&mut self, block: Option<u64>, part: String) -> bool {
        self.bytes += Self::cost(&part);
        self.parts.push_back((block, part));
        let before = self.parts.len();
        while self.bytes > MAX_WAITING && self.parts.len() > 1 {
            self.pop();
        }
        self.parts.len() < before
    }
}

pub fn is_view(pane: u64) -> bool {
    (FIRST_ID..=LAST_ID).contains(&pane)
}

/// What runs in a pane now, as the UI thread sees it ([`Views::set_run`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    /// The coding agent, when its command or process names one.
    pub agent: Option<Agent>,
    /// The command's block (`None`: the shell does not mark its commands).
    pub block: Option<u64>,
    /// The pane shows another machine (ssh).
    pub remote: bool,
    pub shell: ShellRef,
    /// The profile's environment, and `PATH` as the shell has it.
    pub env: Vec<(String, String)>,
    /// The pane's folder and title, which name an OpenCode session.
    pub cwd: Option<String>,
    pub title: String,
}

/// What a pane has to show a phone.
#[derive(Debug, Clone, Default, PartialEq)]
enum Kind {
    #[default]
    None,
    /// Of this agent.
    Feed(Agent),
    Program(program::Found),
}

impl Kind {
    fn wire(&self) -> ViewKind {
        match self {
            Kind::None => ViewKind::None,
            Kind::Feed(_) => ViewKind::Feed,
            Kind::Program(_) => ViewKind::Program,
        }
    }
}

/// What a view shows, while it is open.
#[derive(Clone)]
enum Body {
    Feed(Arc<Canvas>),
    Program(Arc<Program>),
}

impl Body {
    /// Since when nobody streams it (`None`: someone does).
    fn unused_since(&self, opened: Instant) -> Option<Instant> {
        let (followed, idle) = match self {
            Body::Feed(c) => (c.log().followed(), c.log().idle_since()),
            Body::Program(p) => p.followed(),
        };
        (!followed).then(|| idle.map_or(opened, |t| t.max(opened)))
    }
}

struct Open {
    id: u64,
    body: Body,
    at: Instant,
}

/// One phone's view of one pane. It stays while the gateway asks for it.
struct Entry {
    pane: u64,
    phone: String,
    cols: u16,
    rows: u16,
    operate: bool,
    /// When the gateway last asked.
    asked: Instant,
    open: Option<Open>,
    /// It closed because nobody streamed it, or its program ended: closed
    /// until the phone asks again or the pane shows something else.
    closed: Option<Closed>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Closed {
    Unused,
    /// Its program could not start or ended: the pane has no view.
    Ended,
}

impl Entry {
    fn unused_since(&self) -> Option<Instant> {
        match &self.open {
            Some(o) => o.body.unused_since(o.at),
            None => Some(self.asked),
        }
    }
}

struct Shared {
    entries: Vec<Entry>,
    kinds: HashMap<u64, Kind>,
    runs: HashMap<u64, Option<Run>>,
    /// Panes the worker has a feed of.
    fed: HashSet<u64>,
    next: u64,
    /// `remote_access`.
    on: bool,
}

impl Shared {
    fn new_id(&mut self) -> u64 {
        loop {
            let id = self.next;
            self.next = if id == FIRST_ID { LAST_ID } else { id - 1 };
            if !self
                .entries
                .iter()
                .any(|e| e.open.as_ref().is_some_and(|o| o.id == id))
            {
                return id;
            }
        }
    }

    fn entry(&mut self, pane: u64, phone: &str) -> Option<&mut Entry> {
        (self.entries.iter_mut()).find(|e| e.pane == pane && e.phone == phone)
    }

    /// Give entry `i` the canvas its pane's feed is painted into, or close
    /// what the pane no longer shows. A program is started by the worker.
    /// What was open is handed back, to be dropped without the lock.
    fn settle(&mut self, i: usize) -> Option<Open> {
        let e = &self.entries[i];
        let kind = self.kinds.get(&e.pane).unwrap_or(&Kind::None);
        let fits = match (&e.open, kind) {
            (None, _) => true,
            (Some(o), Kind::Feed(_)) => matches!(o.body, Body::Feed(_)),
            (Some(o), Kind::Program(f)) => {
                e.operate && matches!(&o.body, Body::Program(p) if p.session == f.session)
            }
            (Some(_), Kind::None) => false,
        };
        let feed = matches!(kind, Kind::Feed(_));
        let gone = if fits {
            None
        } else {
            self.entries[i].open.take()
        };
        if feed && self.entries[i].open.is_none() && self.entries[i].closed.is_none() {
            let id = self.new_id();
            let e = &mut self.entries[i];
            let canvas = Canvas::new(e.cols.into(), e.rows.into(), STREAM_HISTORY);
            e.open = Some(Open {
                id,
                body: Body::Feed(Arc::new(canvas)),
                at: Instant::now(),
            });
        }
        gone
    }

    fn answer(&self, e: &Entry) -> View {
        let kind = self.kinds.get(&e.pane).unwrap_or(&Kind::None).wire();
        match (&e.open, e.closed) {
            (Some(o), _) => View {
                kind,
                view: Some(o.id),
            },
            (None, Some(Closed::Unused)) => View { kind, view: None },
            // a program that has not started, or ended
            _ => View::default(),
        }
    }

    /// Take away the entry unused for the longest time, of `phone` or of all.
    fn evict(&mut self, phone: Option<&str>) -> Option<Entry> {
        let now = Instant::now();
        let of = |e: &Entry| phone.is_none_or(|p| e.phone == p);
        let i = (0..self.entries.len())
            .filter(|&i| of(&self.entries[i]))
            .min_by_key(|&i| {
                let e = &self.entries[i];
                let at = e.open.as_ref().map_or(e.asked, |o| o.at);
                (e.unused_since().unwrap_or(now), at)
            })?;
        Some(self.entries.remove(i))
    }

    fn wants(&self, pane: u64) -> bool {
        self.entries.iter().any(|e| e.pane == pane)
    }
}

/// What the worker is told.
enum Msg {
    /// A part of a hook's message waits in [`Views::waiting`].
    Part(u64),
    Run(u64),
    Closed(u64),
    /// An entry came, changed its size or went.
    Look(u64),
    Found {
        pane: u64,
        asked: u64,
        found: Option<program::Found>,
    },
    Ended {
        view: u64,
    },
    /// Drop it away from the caller (ending a program takes time).
    Drop(#[allow(dead_code)] Body),
}

/// What the views need of the window.
pub struct Hooks {
    /// The phones that have a view, or the panes to look at, changed.
    pub changed: Box<dyn Fn() + Send + Sync>,
    /// A view's program asks for a colour.
    pub color: Box<dyn Fn(u64, usize, rift_pty::ColorReply) + Send + Sync>,
}

pub struct Views {
    shared: Arc<Mutex<Shared>>,
    tx: mpsc::Sender<Msg>,
    waiting: Arc<Mutex<HashMap<u64, Waiting>>>,
    /// Hook messages were dropped: the session files have what they said.
    lost: Arc<AtomicBool>,
    hooks: Arc<Hooks>,
}

impl Views {
    fn start(hooks: Hooks, lease: Duration) -> Views {
        let shared = Arc::new(Mutex::new(Shared {
            entries: Vec::new(),
            kinds: HashMap::new(),
            runs: HashMap::new(),
            fed: HashSet::new(),
            next: LAST_ID,
            on: false,
        }));
        let (tx, rx) = mpsc::channel();
        let views = Views {
            shared,
            tx,
            waiting: Arc::default(),
            lost: Arc::default(),
            hooks: Arc::new(hooks),
        };
        let worker = worker::Worker::new(&views, rx, lease);
        let spawned = std::thread::Builder::new()
            .name("agent-views".into())
            .spawn(move || worker.run());
        if let Err(e) = spawned {
            log::warn!("agent views: {e}");
        }
        views
    }

    fn send(&self, msg: Msg) {
        // the worker ends only with this
        let _ = self.tx.send(msg);
    }

    fn drop_open(&self, open: Option<Open>) {
        if let Some(o) = open {
            self.send(Msg::Drop(o.body));
        }
    }

    /// A part of a hook's message came out of `pane`. On its reader thread:
    /// never waits.
    pub fn part(&self, pane: u64, block: Option<u64>, part: String) {
        let mut waiting = self.waiting.lock().unwrap();
        let lost = waiting.entry(pane).or_default().push(block, part);
        drop(waiting);
        if lost {
            // the message about one that went stands for this one
            self.lost.store(true, Ordering::Release);
        } else {
            self.send(Msg::Part(pane));
        }
    }

    /// The panes [`Self::set_run`] is wanted for, and whether a phone has a
    /// view now (else a change can wait for the window's next event).
    pub fn watched(&self) -> (HashSet<u64>, bool) {
        let s = self.shared.lock().unwrap();
        let wanted = s.entries.iter().map(|e| e.pane);
        (
            s.fed.iter().copied().chain(wanted).collect(),
            !s.entries.is_empty(),
        )
    }

    /// What runs in `pane` now (`None`: its shell waits for a command).
    pub fn set_run(&self, pane: u64, run: Option<Run>) {
        let mut s = self.shared.lock().unwrap();
        if s.runs.get(&pane) != Some(&run) {
            s.runs.insert(pane, run);
            drop(s);
            self.send(Msg::Run(pane));
        }
    }

    /// `pane` is no pane of this window any more.
    pub fn closed(&self, pane: u64) {
        self.send(Msg::Closed(pane));
    }

    /// `remote_access`: off closes every view.
    pub fn set_on(&self, on: bool) {
        let mut s = self.shared.lock().unwrap();
        s.on = on;
        let gone = match on {
            true => Vec::new(),
            false => std::mem::take(&mut s.entries),
        };
        drop(s);
        for e in gone {
            self.drop_open(e.open);
        }
    }

    /// The phones with an open view, by pane: they do not own the pane.
    pub fn viewers(&self) -> HashMap<u64, Vec<String>> {
        let mut out: HashMap<u64, Vec<String>> = HashMap::new();
        for e in &self.shared.lock().unwrap().entries {
            if e.open.is_some() {
                out.entry(e.pane).or_default().push(e.phone.clone());
            }
        }
        out
    }

    /// The agent whose feed the pane has (it may run on another machine,
    /// where no process here names it).
    pub fn feed_agent(&self, pane: u64) -> Option<Agent> {
        match self.shared.lock().unwrap().kinds.get(&pane) {
            Some(Kind::Feed(agent)) => Some(*agent),
            _ => None,
        }
    }

    /// `remote-view`: how `phone`'s view of `pane` stands.
    fn view(&self, pane: u64, phone: &str, ask: ViewAsk) -> Result<View, &'static str> {
        let mut gone: Vec<Open> = Vec::new();
        let mut news = false;
        let mut s = self.shared.lock().unwrap();
        if !s.on {
            return Err("remote access is off");
        }
        let now = Instant::now();
        if s.entry(pane, phone).is_none() {
            let of_phone = |s: &Shared| s.entries.iter().filter(|e| e.phone == phone).count();
            // the gateway keeps asking for one that gave its place away
            if !ask.open && (of_phone(&s) >= MAX_PHONE_VIEWS || s.entries.len() >= MAX_VIEWS) {
                let kind = s.kinds.get(&pane).unwrap_or(&Kind::None).wire();
                return Ok(View { kind, view: None });
            }
            if of_phone(&s) >= MAX_PHONE_VIEWS {
                gone.extend(s.evict(Some(phone)).and_then(|e| e.open));
            }
            if s.entries.len() >= MAX_VIEWS {
                gone.extend(s.evict(None).and_then(|e| e.open));
            }
            s.entries.push(Entry {
                pane,
                phone: phone.to_string(),
                cols: ask.cols,
                rows: ask.rows,
                operate: ask.operate,
                asked: now,
                open: None,
                closed: None,
            });
            news = true;
        }
        let i = (s.entries.iter())
            .position(|e| e.pane == pane && e.phone == phone)
            .expect("the entry is there");
        let e = &mut s.entries[i];
        news |= (e.cols, e.rows, e.operate) != (ask.cols, ask.rows, ask.operate);
        news |= ask.open && e.closed.is_some();
        (e.cols, e.rows, e.operate, e.asked) = (ask.cols, ask.rows, ask.operate, now);
        if ask.open {
            e.closed = None;
        }
        let was_open = e.open.is_some();
        gone.extend(s.settle(i));
        let e = &s.entries[i];
        news |= e.open.is_some() != was_open;
        let answer = s.answer(e);
        drop(s);
        for o in gone {
            self.drop_open(Some(o));
            news = true;
        }
        if news {
            self.send(Msg::Look(pane));
            (self.hooks.changed)();
        }
        Ok(answer)
    }

    fn unview(&self, pane: u64, phone: &str) {
        let mut s = self.shared.lock().unwrap();
        let i = (s.entries.iter()).position(|e| e.pane == pane && e.phone == phone);
        let gone = i.map(|i| s.entries.remove(i));
        drop(s);
        if let Some(e) = gone {
            self.drop_open(e.open);
            self.send(Msg::Look(pane));
            (self.hooks.changed)();
        }
    }

    /// What `phone` may stream and type into as `view`: its own, and a
    /// program only while it may operate.
    fn body(&self, view: u64, phone: &str) -> Option<Body> {
        let s = self.shared.lock().unwrap();
        let e = (s.entries.iter())
            .find(|e| e.phone == phone && e.open.as_ref().is_some_and(|o| o.id == view))?;
        let body = &e.open.as_ref()?.body;
        (e.operate || matches!(body, Body::Feed(_))).then(|| body.clone())
    }

    /// Answer `req` if it is about views; on the control connection's thread.
    pub fn answer(&self, req: &Request) -> Option<Response> {
        let ok = || Response {
            ok: true,
            ..Default::default()
        };
        let phone_and_view = match req {
            Request::RemoteView {
                pane,
                phone,
                cols,
                rows,
                operate,
                open,
            } => {
                if is_view(*pane) || !crate::remote_stream::registered(*pane) {
                    self.unview(*pane, phone);
                    return Some(Response::error("no such pane"));
                }
                let ask = ViewAsk {
                    cols: *(rift_remote::FIT_COLS
                        .start()
                        .max(rift_remote::FIT_COLS.end().min(cols))),
                    rows: *(rift_remote::FIT_ROWS
                        .start()
                        .max(rift_remote::FIT_ROWS.end().min(rows))),
                    operate: *operate,
                    open: *open,
                };
                return Some(match self.view(*pane, phone, ask) {
                    Ok(view) => Response {
                        view: Some(view),
                        ..ok()
                    },
                    Err(why) => Response::error(why),
                });
            }
            Request::RemoteUnview { pane, phone } => {
                self.unview(*pane, phone);
                return Some(ok());
            }
            Request::RemoteStream { pane, phone, .. }
            | Request::RemoteInput { pane, phone, .. }
            | Request::RemotePaste { pane, phone, .. }
            | Request::RemoteMouse { pane, phone, .. }
                if is_view(*pane) =>
            {
                (phone.as_str(), *pane)
            }
            Request::RemoteScroll { pane, phone, .. } if is_view(*pane) => {
                (phone.as_deref().unwrap_or_default(), *pane)
            }
            _ => return None,
        };
        let (phone, view) = phone_and_view;
        Some(match (self.body(view, phone), req) {
            (None, _) => Response::error("no such pane"),
            (Some(body), Request::RemoteStream { after, owner, .. }) => match body {
                Body::Feed(c) => {
                    crate::remote_stream::respond_with(c.follow(), c.scrollback(), *after, *owner)
                }
                Body::Program(p) => crate::remote_stream::respond(&p.source, *after, *owner),
            },
            // keys for a feed go to its pane
            (Some(Body::Feed(_)), _) => Response::error("no such pane"),
            (Some(Body::Program(p)), req) => p.input(req),
        })
    }

    /// The program of view `id`, for the answer to its colour query.
    pub fn with_program<R>(&self, id: u64, f: impl FnOnce(&rift_pty::Session) -> R) -> Option<R> {
        let program = {
            let s = self.shared.lock().unwrap();
            s.entries.iter().find_map(|e| match &e.open {
                Some(Open {
                    id: i,
                    body: Body::Program(p),
                    ..
                }) if *i == id => Some(p.clone()),
                _ => None,
            })?
        };
        Some(program.with(f))
    }

    /// Rift quits: no view's program stays.
    fn shut_down(&self) {
        let entries = std::mem::take(&mut self.shared.lock().unwrap().entries);
        let programs: Vec<_> = (entries.into_iter())
            .filter_map(|e| match e.open?.body {
                Body::Program(p) => Some(p),
                Body::Feed(_) => None,
            })
            .collect();
        program::end_all(&programs);
    }
}

static VIEWS: OnceLock<Views> = OnceLock::new();

/// Start the views of this window process, once.
pub fn install(hooks: Hooks) {
    VIEWS.get_or_init(|| Views::start(hooks, VIEW_LEASE));
}

/// This process's views (`None`: it has no window).
pub fn views() -> Option<&'static Views> {
    VIEWS.get()
}

/// End the programs of the views; the process is about to end.
pub fn shut_down() {
    if let Some(v) = views() {
        v.shut_down();
    }
}
