//! The thread behind the views: it puts the hooks' messages together, reads
//! the agents' session files, paints the open views and ends those nobody
//! uses.

use super::program::{self, Program};
use super::{Body, Closed, Hooks, Kind, Msg, Open, Run, Shared, Views, Waiting};
use rift_core::agent_view::{
    self as agent_view, Assembler, Feed, HookEvent, HookKind, Paint, Painter, Refused, SessionFile,
    Size, agent_root,
};
use rift_core::notifications::Agent;
use rift_core::sys;
use rift_pty::SessionEvent;
use rift_pty::stream::Canvas;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak, mpsc};
use std::time::{Duration, Instant};

/// How often a session file is looked at: Codex tells most of a turn only
/// there, and neither agent has a hook for an interrupt.
const FILE_POLL: Duration = Duration::from_millis(500);
/// How often views that nobody uses, or whose program ended, are looked for.
const LEASE_POLL: Duration = Duration::from_secs(1);
/// Messages taken before the views are painted.
const BATCH: usize = 256;
/// A title settles for this long before the session it names is looked for.
const TITLE_REST: Duration = Duration::from_millis(500);
/// Then a few more tries: a new session is listed a moment after its title.
const FIND_AGAIN: Duration = Duration::from_secs(5);
const FIND_TRIES: u32 = 3;

/// The session file of a feed.
#[derive(Default)]
struct Source {
    /// The session and the path its hooks named.
    of: Option<(String, PathBuf)>,
    file: Option<SessionFile>,
    /// The agent's folder, once looked up.
    root: Option<PathBuf>,
    /// It may not be read: not asked again for this path.
    refused: bool,
    /// Something new may be in it.
    due: bool,
}

struct PaneFeed {
    parts: Assembler,
    feed: Feed,
    source: Source,
    /// The block that ran when the newest event came.
    block: Option<u64>,
    /// An event came since the last agent quit.
    fresh: bool,
    /// The session said it ended, and nothing came after it.
    ended: bool,
    /// The run has a view: it stays while the run does, also when a new
    /// session starts it empty.
    shown: bool,
    polled: Instant,
}

impl PaneFeed {
    fn new() -> PaneFeed {
        PaneFeed {
            parts: Assembler::default(),
            feed: Feed::default(),
            source: Source::default(),
            block: None,
            fresh: false,
            ended: false,
            shown: false,
            polled: Instant::now(),
        }
    }

    fn agent(&self) -> Agent {
        match self.feed.agent() {
            agent_view::Agent::Claude => Agent::ClaudeCode,
            agent_view::Agent::Codex => Agent::Codex,
        }
    }

    /// The feed is of what runs in the pane now.
    fn is_of(&self, run: &Run) -> bool {
        let agent = self.agent();
        self.fresh
            && self.block == run.block
            && match run.agent {
                Some(a) => a == agent,
                // a wrapper, or an agent on another machine: only its own
                // command's messages say that it runs
                None => run.block.is_some() && !self.ended,
            }
    }

    fn event(&mut self, event: &HookEvent, block: Option<u64>) -> bool {
        // another session in another command, whose start was not heard: what
        // is here is of an agent that quit
        let other = !self.feed.session().is_empty() && event.session != self.feed.session();
        if other && (self.block != block || !self.fresh) {
            self.feed = Feed::default();
            self.source = Source::default();
        }
        let changed = self.feed.apply(event);
        // an agent that a step of this one started
        if event.session != self.feed.session() {
            return changed;
        }
        self.block = block;
        self.fresh = true;
        self.ended = event.kind == HookKind::SessionEnd;
        if let Some(path) = &event.transcript {
            let of = (event.session.clone(), path.clone());
            if self.source.of.as_ref() != Some(&of) {
                self.source = Source {
                    of: Some(of),
                    due: true,
                    ..Source::default()
                };
            }
        }
        // the start of a session, and the end of a turn: what the hooks
        // did not say is in the file by then
        self.source.due |= matches!(event.kind, HookKind::SessionStart | HookKind::Stop);
        // it is made with the first message
        self.source.due |= self.source.file.is_none();
        changed
    }

    /// Merge what the session file has. `run`: what runs in the pane.
    fn read(&mut self, run: &Run) -> bool {
        self.polled = Instant::now();
        self.source.due = false;
        if self.source.file.is_none() {
            self.open(run);
        }
        let Some(file) = &mut self.source.file else {
            return false;
        };
        let mut changed = false;
        loop {
            match file.read_into(&mut self.feed) {
                Ok(true) => changed = true,
                Ok(false) => return changed,
                Err(e) => {
                    log::info!("agent views: session file: {e}");
                    self.source.file = None;
                    self.source.refused = true;
                    return changed;
                }
            }
        }
    }

    fn open(&mut self, run: &Run) {
        let Some((session, path)) = &self.source.of else {
            return;
        };
        if self.source.refused {
            return;
        }
        // only a file of this very session: the path can be one of another
        // machine (ssh, not always known here), or forged
        let named = path
            .file_stem()
            .is_some_and(|n| n.to_string_lossy().ends_with(session.as_str()));
        if session.len() < 8 || !named {
            self.source.refused = true;
            return;
        }
        let agent = self.feed.agent();
        let Some(home) = sys::home_os().map(PathBuf::from) else {
            return;
        };
        let root = (self.source.root)
            .get_or_insert_with(|| agent_root(agent, &home, config_dir(agent, run).as_deref()));
        match SessionFile::open(path, root, agent) {
            Ok(f) => self.source.file = Some(f),
            // not written yet
            Err(Refused::Missing) => {}
            Err(e) => {
                log::info!("agent views: {e}");
                self.source.refused = true;
            }
        }
    }

    /// What runs in the pane changed to `run`.
    fn ran(&mut self, run: Option<&Run>) -> bool {
        let same = run.is_some_and(|r| self.is_of(r));
        if same {
            return false;
        }
        // an event of the new command can be faster than the news of it
        let newer = run.is_some_and(|r| r.block.is_some() && r.block == self.block);
        self.fresh &= newer;
        self.shown = false;
        self.feed.end_turn()
    }

    /// The session file is to be read when nothing tells of a change.
    fn polls(&self, watched: bool) -> bool {
        let codex = self.feed.agent() == agent_view::Agent::Codex;
        (watched || (codex && self.feed.running())) && !self.source.refused
    }
}

/// The folder the agent was told to keep its files in: what its process got
/// from its environment, else what Rift did.
fn config_dir(agent: agent_view::Agent, run: &Run) -> Option<PathBuf> {
    let name = match agent {
        agent_view::Agent::Claude => "CLAUDE_CONFIG_DIR",
        agent_view::Agent::Codex => "CODEX_HOME",
    };
    let of_process = || {
        let info = sys::process_info(sys::foreground_group(run.shell.pid()?)?)?;
        info.env
            .into_iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v)
    };
    let of_profile = || {
        run.env
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
    };
    (!run.remote)
        .then(of_process)
        .flatten()
        .or_else(of_profile)
        .map(PathBuf::from)
        .or_else(|| std::env::var_os(name).map(PathBuf::from))
        .filter(|d| d.is_absolute())
}

/// The search for the session an OpenCode pane shows.
#[derive(Default)]
struct Search {
    /// Its number: an answer to an earlier one is dropped.
    n: u64,
    of: Option<(String, Option<String>)>,
    due: Option<Instant>,
    tries: u32,
    found: Option<program::Found>,
}

struct Painted {
    painter: Painter,
    canvas: Weak<Canvas>,
}

pub(super) struct Worker {
    shared: Arc<Mutex<Shared>>,
    tx: mpsc::Sender<Msg>,
    rx: mpsc::Receiver<Msg>,
    waiting: Arc<Mutex<HashMap<u64, Waiting>>>,
    lost: Arc<AtomicBool>,
    hooks: Arc<Hooks>,
    lease: Duration,
    feeds: HashMap<u64, PaneFeed>,
    searches: HashMap<u64, Search>,
    painted: HashMap<u64, Painted>,
    /// Panes whose feed changed, or whose views did.
    dirty: HashSet<u64>,
    leased: Instant,
}

impl Worker {
    pub fn new(views: &Views, rx: mpsc::Receiver<Msg>, lease: Duration) -> Worker {
        Worker {
            shared: views.shared.clone(),
            tx: views.tx.clone(),
            rx,
            waiting: views.waiting.clone(),
            lost: views.lost.clone(),
            hooks: views.hooks.clone(),
            lease,
            feeds: HashMap::new(),
            searches: HashMap::new(),
            painted: HashMap::new(),
            dirty: HashSet::new(),
            leased: Instant::now(),
        }
    }

    pub fn run(mut self) {
        loop {
            let first = match self.due() {
                Some(at) => {
                    let wait = at.saturating_duration_since(Instant::now());
                    match self.rx.recv_timeout(wait) {
                        Ok(m) => Some(m),
                        Err(mpsc::RecvTimeoutError::Timeout) => None,
                        Err(mpsc::RecvTimeoutError::Disconnected) => return,
                    }
                }
                None => match self.rx.recv() {
                    Ok(m) => Some(m),
                    Err(_) => return,
                },
            };
            if let Some(m) = first {
                self.take(m);
                for _ in 1..BATCH {
                    let Ok(m) = self.rx.try_recv() else { break };
                    self.take(m);
                }
            }
            if self.lost.swap(false, Ordering::AcqRel) {
                self.feeds.values_mut().for_each(|f| f.source.due = true);
            }
            self.read_files();
            self.search();
            self.settle();
            self.paint();
            if self.leased.elapsed() >= LEASE_POLL {
                self.leased = Instant::now();
                self.end_unused();
            }
        }
    }

    /// When there is something to do without a message.
    fn due(&self) -> Option<Instant> {
        let s = self.shared.lock().unwrap();
        let running = |pane: &u64| matches!(s.runs.get(pane), Some(Some(_)));
        let files = (self.feeds.iter())
            .filter(|(pane, f)| running(pane) && f.polls(s.wants(**pane)))
            .map(|(_, f)| f.polled + FILE_POLL);
        let searches = self.searches.values().filter_map(|s| s.due);
        let lease = (!s.entries.is_empty()).then(|| self.leased + LEASE_POLL);
        files.chain(searches).chain(lease).min()
    }

    fn run_of(&self, pane: u64) -> Option<Run> {
        self.shared
            .lock()
            .unwrap()
            .runs
            .get(&pane)
            .cloned()
            .flatten()
    }

    fn take(&mut self, msg: Msg) {
        match msg {
            Msg::Part(pane) => {
                let next = (self.waiting.lock().unwrap().get_mut(&pane)).and_then(Waiting::pop);
                let Some((block, part)) = next else { return };
                let new = !self.feeds.contains_key(&pane);
                let feed = self.feeds.entry(pane).or_insert_with(PaneFeed::new);
                let event = feed
                    .parts
                    .push(&part)
                    .and_then(|j| agent_view::parse_hook(&j));
                if let Some(event) = event
                    && feed.event(&event, block)
                {
                    self.dirty.insert(pane);
                }
                if new {
                    self.shared.lock().unwrap().fed.insert(pane);
                    (self.hooks.changed)();
                }
            }
            Msg::Run(pane) => {
                let run = self.run_of(pane);
                if let Some(f) = self.feeds.get_mut(&pane) {
                    f.ran(run.as_ref());
                }
                self.dirty.insert(pane);
            }
            Msg::Look(pane) => {
                if let Some(f) = self.feeds.get_mut(&pane) {
                    f.source.due = true;
                }
                self.dirty.insert(pane);
            }
            Msg::Closed(pane) => {
                self.waiting.lock().unwrap().remove(&pane);
                self.feeds.remove(&pane);
                self.searches.remove(&pane);
                let mut s = self.shared.lock().unwrap();
                s.fed.remove(&pane);
                s.runs.remove(&pane);
                s.kinds.remove(&pane);
                let (gone, stay) = std::mem::take(&mut s.entries)
                    .into_iter()
                    .partition::<Vec<_>, _>(|e| e.pane == pane);
                s.entries = stay;
                drop(s);
                if !gone.is_empty() {
                    drop(gone);
                    (self.hooks.changed)();
                }
            }
            Msg::Found { pane, asked, found } => {
                let Some(s) = self.searches.get_mut(&pane).filter(|s| s.n == asked) else {
                    return;
                };
                if found.is_none() && s.tries < FIND_TRIES {
                    s.due = Some(Instant::now() + FIND_AGAIN);
                }
                s.found = found;
                self.dirty.insert(pane);
            }
            Msg::Ended { view } => {
                let mut s = self.shared.lock().unwrap();
                let gone = (s.entries.iter_mut())
                    .find(|e| e.open.as_ref().is_some_and(|o| o.id == view))
                    .and_then(|e| {
                        e.closed = Some(Closed::Ended);
                        e.open.take()
                    });
                drop(s);
                if gone.is_some() {
                    drop(gone);
                    (self.hooks.changed)();
                }
            }
            Msg::Drop(body) => drop(body),
        }
    }

    fn read_files(&mut self) {
        for (pane, f) in &mut self.feeds {
            let (run, watched) = {
                let s = self.shared.lock().unwrap();
                (s.runs.get(pane).cloned().flatten(), s.wants(*pane))
            };
            // before the window said what runs there, it waits
            let Some(run) = run else { continue };
            let polls = f.polls(watched) && f.polled.elapsed() >= FILE_POLL;
            if (f.source.due || polls) && f.is_of(&run) && f.read(&run) {
                self.dirty.insert(*pane);
            }
        }
    }

    /// Look for the sessions the OpenCode panes with a view show.
    fn search(&mut self) {
        let wanted: HashMap<u64, Run> = {
            let s = self.shared.lock().unwrap();
            let of = |pane: u64| s.runs.get(&pane).cloned().flatten().map(|r| (pane, r));
            (s.entries.iter().filter_map(|e| of(e.pane)))
                .filter(|(_, r)| r.agent == Some(Agent::OpenCode) && !r.remote)
                .collect()
        };
        let dirty = &mut self.dirty;
        self.searches.retain(|pane, _| {
            let stays = wanted.contains_key(pane);
            if !stays {
                dirty.insert(*pane);
            }
            stays
        });
        for (pane, run) in wanted {
            let s = self.searches.entry(pane).or_default();
            let of = (run.title.clone(), run.cwd.clone());
            if s.of.as_ref() != Some(&of) {
                s.of = Some(of);
                s.n += 1;
                s.tries = 0;
                s.due = Some(Instant::now() + TITLE_REST);
            }
            if s.due.is_none_or(|t| t > Instant::now()) {
                continue;
            }
            s.due = None;
            s.tries += 1;
            let (tx, asked) = (self.tx.clone(), s.n);
            let spawned = std::thread::Builder::new()
                .name("agent-session".into())
                .spawn(move || {
                    let found = program::find(&run);
                    let _ = tx.send(Msg::Found { pane, asked, found });
                });
            if let Err(e) = spawned {
                log::warn!("agent views: {e}");
            }
        }
    }

    /// Bring what each changed pane shows, and its views, up to date.
    fn settle(&mut self) {
        let mut gone = Vec::new();
        let mut news = false;
        for &pane in &self.dirty {
            let run = self.run_of(pane);
            let kind = match &run {
                None => Kind::None,
                Some(r) if r.agent == Some(Agent::OpenCode) => (self.searches.get(&pane))
                    .and_then(|s| s.found.clone())
                    .map_or(Kind::None, Kind::Program),
                Some(r) => match self.feeds.get_mut(&pane) {
                    Some(f) if f.is_of(r) && (f.shown || !f.feed.is_empty()) => {
                        f.shown = true;
                        Kind::Feed(f.agent())
                    }
                    _ => Kind::None,
                },
            };
            let mut s = self.shared.lock().unwrap();
            let was = s.kinds.insert(pane, kind.clone()).unwrap_or_default();
            for i in 0..s.entries.len() {
                if s.entries[i].pane != pane {
                    continue;
                }
                if was != kind {
                    s.entries[i].closed = None;
                    news = true;
                }
                let open = s.settle(i);
                news |= open.is_some();
                gone.extend(open);
            }
            drop(s);
            news |= was != kind;
            if let Kind::Program(found) = &kind {
                news |= self.start_programs(pane, found);
            }
        }
        // a program takes a moment to end
        drop(gone);
        if news {
            (self.hooks.changed)();
        }
    }

    /// Start the programs of `pane`'s views that have none, and give those
    /// that run their phone's size.
    fn start_programs(&self, pane: u64, found: &program::Found) -> bool {
        let mut started = false;
        loop {
            let (phone, size, id) = {
                let mut s = self.shared.lock().unwrap();
                for e in s.entries.iter().filter(|e| e.pane == pane) {
                    if let Some(Open {
                        body: Body::Program(p),
                        ..
                    }) = &e.open
                    {
                        p.resize(e.cols, e.rows);
                    }
                }
                let Some(e) = s.entries.iter().find(|e| {
                    e.pane == pane && e.operate && e.open.is_none() && e.closed.is_none()
                }) else {
                    return started;
                };
                let (phone, size) = (e.phone.clone(), (e.cols, e.rows));
                (phone, size, s.new_id())
            };
            let (tx, hooks) = (self.tx.clone(), self.hooks.clone());
            let observer: rift_pty::Observer = Arc::new(move |view, event| match event {
                SessionEvent::Exit => {
                    let _ = tx.send(Msg::Ended { view });
                }
                SessionEvent::ColorRequest(index, reply) => (hooks.color)(view, index, reply),
                // its title, bells, copies and notifications are the pane's
                // own program's to send
                _ => {}
            });
            let program = Program::start(found, id, size, observer);
            let mut s = self.shared.lock().unwrap();
            // the phone may have left, or may only view, meanwhile
            let e = (s.entry(pane, &phone)).filter(|e| e.open.is_none() && e.operate);
            match (e, program) {
                (Some(e), Ok(p)) => {
                    e.open = Some(Open {
                        id,
                        body: Body::Program(Arc::new(p)),
                        at: Instant::now(),
                    });
                    started = true;
                }
                (e, Err(why)) => {
                    log::warn!("agent views: {}: {why}", found.program.display());
                    if let Some(e) = e {
                        e.closed = Some(Closed::Ended);
                    }
                }
                (None, Ok(p)) => {
                    drop(s);
                    drop(p);
                }
            }
        }
    }

    fn paint(&mut self) {
        for pane in std::mem::take(&mut self.dirty) {
            let Some(f) = self.feeds.get(&pane) else {
                continue;
            };
            let views: Vec<(u64, Arc<Canvas>, Size)> = {
                let s = self.shared.lock().unwrap();
                (s.entries.iter().filter(|e| e.pane == pane))
                    .filter_map(|e| match e.open.as_ref()? {
                        Open {
                            id,
                            body: Body::Feed(c),
                            ..
                        } => Some((*id, c.clone(), Size::new(e.cols.into(), e.rows.into()))),
                        _ => None,
                    })
                    .collect()
            };
            for (id, canvas, size) in views {
                let p = self.painted.entry(id).or_insert_with(|| Painted {
                    painter: Painter::new(size),
                    canvas: Arc::downgrade(&canvas),
                });
                // an id that came round again
                if !std::ptr::eq(p.canvas.as_ptr(), Arc::as_ptr(&canvas)) {
                    *p = Painted {
                        painter: Painter::new(size),
                        canvas: Arc::downgrade(&canvas),
                    };
                }
                p.painter.resize(size);
                match p.painter.paint(&f.feed) {
                    Paint::Nothing => {}
                    Paint::Update(bytes) => canvas.write(&bytes),
                    Paint::Repaint(bytes) => canvas.replace(size.cols, size.rows, &bytes),
                }
            }
        }
        self.painted.retain(|_, p| p.canvas.strong_count() > 0);
    }

    /// Let go of the views no gateway asks for and no phone streams, and of
    /// those whose program ended while its terminal stays open.
    fn end_unused(&mut self) {
        let mut gone: Vec<Open> = Vec::new();
        let mut news = false;
        let mut s = self.shared.lock().unwrap();
        s.entries.retain_mut(|e| {
            if e.asked.elapsed() >= self.lease {
                gone.extend(e.open.take());
                news = true;
                return false;
            }
            if let Some(Open {
                body: Body::Program(p),
                ..
            }) = &e.open
                && p.ended()
            {
                gone.extend(e.open.take());
                e.closed = Some(Closed::Ended);
                news = true;
                return true;
            }
            let unused = (e.open.as_ref())
                .and_then(|o| o.body.unused_since(o.at))
                .is_some_and(|t| t.elapsed() >= self.lease);
            if unused {
                gone.extend(e.open.take());
                e.closed = Some(Closed::Unused);
                news = true;
            }
            true
        });
        drop(s);
        drop(gone);
        if news {
            (self.hooks.changed)();
        }
    }
}
