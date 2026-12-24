//! The connection on its own thread over real sockets: [`Client`] driven by
//! `poll(2)` over its WebSockets (sync tungstenite, as rift-remote's), a
//! wake pipe for the app's commands, and its timers. Dialing (DNS, TCP,
//! TLS, the upgrade) runs on a short-lived thread per socket, so a dead
//! address never holds the loop. Stream bytes go from the socket into the
//! attached terminal on this thread; the app hears the rest as JSON events.

use std::collections::{HashMap, VecDeque};
use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rift_remote::relay::{RelayUrl, dial};
use tungstenite::protocol::WebSocketConfig;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

use super::client::{Client, ConnStatus, Event, Net, Options, SockEvent, SockId, check_outgoing};
use crate::view::SharedPane;

type Ws = WebSocket<MaybeTlsStream<TcpStream>>;

/// Dial timeout (the client's own handshake timer abandons it sooner).
const DIAL_TIMEOUT: Duration = Duration::from_secs(12);
/// Events waiting for the app at most; past it the oldest go.
const MAX_EVENTS: usize = 4096;
/// The longest the loop sleeps without a timer due.
const IDLE_WAIT_MS: u64 = 1000;

/// The clock the client runs on (epoch ms: `since` / `retryAt` are shown).
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

enum Cmd {
    Start,
    Stop,
    Suspend(ConnStatus),
    Restart(bool),
    ReconnectNow,
    Check,
    GiveUp,
    Probe,
    SetProbing(bool),
    Send(String),
    Follow(Option<u64>),
    TallOk(Option<u64>),
    Attach(u64, SharedPane),
    Detach(u64),
    Digest(u64, Sender<Option<String>>),
    Dialed(SockId, Result<Box<Ws>, String>),
    Shutdown,
}

/// The wake pipe: a byte makes `poll` return.
struct Wake {
    tx: UnixStream,
    rx: UnixStream,
}

impl Wake {
    fn new() -> std::io::Result<Wake> {
        let (tx, rx) = UnixStream::pair()?;
        tx.set_nonblocking(true)?;
        rx.set_nonblocking(true)?;
        Ok(Wake { tx, rx })
    }

    fn wake(&self) {
        let _ = (&self.tx).write(&[1]);
    }

    fn drain(&self) {
        let mut buf = [0u8; 64];
        while matches!((&self.rx).read(&mut buf), Ok(n) if n > 0) {}
    }
}

/// Events for the app, waited for on a platform thread.
#[derive(Default)]
struct Queue {
    items: Mutex<VecDeque<String>>,
    ready: Condvar,
    closed: AtomicBool,
}

impl Queue {
    fn push(&self, e: String) {
        let mut q = self.items.lock().unwrap_or_else(|e| e.into_inner());
        if q.len() >= MAX_EVENTS {
            q.pop_front();
        }
        q.push_back(e);
        self.ready.notify_all();
    }

    fn next(&self, timeout: Duration) -> Option<String> {
        let mut q = self.items.lock().unwrap_or_else(|e| e.into_inner());
        if q.is_empty() && !self.closed.load(Ordering::Acquire) {
            q = self
                .ready
                .wait_timeout(q, timeout)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        q.pop_front()
    }
}

/// A connection running on its own thread. Dropping it closes the socket
/// and ends the thread.
pub struct Conn {
    tx: Sender<Cmd>,
    wake: Arc<Wake>,
    events: Arc<Queue>,
    open: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    /// Its place in [`LIVE`].
    id: u64,
}

/// Every connection not yet freed, for [`stop_all`]: a JS reload drops the
/// app's objects without freeing them, and each kept its sockets.
/// A live connection's id and how to reach its loop.
type Live = (u64, Sender<Cmd>, Arc<Wake>);
static LIVE: Mutex<Vec<Live>> = Mutex::new(Vec::new());
static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Stops every connection in this process (as [`Conn::stop`]): a new JS
/// runtime calls it before it makes its own, so the objects an earlier one
/// left behind (a reload, "Restart now" after an update) close their sockets
/// instead of holding the gateway's slots. Their handles stay valid.
pub fn stop_all() {
    for (_, tx, wake) in LIVE.lock().unwrap_or_else(|e| e.into_inner()).iter() {
        if tx.send(Cmd::Stop).is_ok() {
            wake.wake();
        }
    }
}

impl Conn {
    pub fn new(mut opts: Options) -> Result<Conn, String> {
        // the gateway keeps the newest object's sessions (a reload leaves the old ones)
        opts.hello.started.get_or_insert_with(now_ms);
        let client = Client::new(opts).ok_or("no gateway address")?;
        let wake = Arc::new(Wake::new().map_err(|e| e.to_string())?);
        let events = Arc::new(Queue::default());
        let open = Arc::new(AtomicBool::new(false));
        let (tx, rx) = channel();
        let engine = Engine {
            client,
            net: RealNet {
                next: 1,
                socks: HashMap::new(),
                tx: tx.clone(),
                wake: Arc::clone(&wake),
                pending: Vec::new(),
            },
            rx,
            wake: Arc::clone(&wake),
            events: Arc::clone(&events),
            open: Arc::clone(&open),
        };
        let thread = std::thread::Builder::new()
            .name("rift-conn".into())
            .spawn(move || engine.run())
            .map_err(|e| e.to_string())?;
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        LIVE.lock()
            .unwrap_or_else(|e| e.into_inner())
            .push((id, tx.clone(), Arc::clone(&wake)));
        Ok(Conn {
            tx,
            wake,
            events,
            open,
            thread: Some(thread),
            id,
        })
    }

    fn cmd(&self, c: Cmd) {
        if self.tx.send(c).is_ok() {
            self.wake.wake();
        }
    }

    pub fn start(&self) {
        self.cmd(Cmd::Start)
    }
    pub fn stop(&self) {
        self.cmd(Cmd::Stop)
    }
    /// `offline`: the device has no network.
    pub fn suspend(&self, offline: bool) {
        self.cmd(Cmd::Suspend(if offline {
            ConnStatus::Offline
        } else {
            ConnStatus::Closed
        }))
    }
    pub fn restart(&self, lan_first: bool) {
        self.cmd(Cmd::Restart(lan_first))
    }
    pub fn reconnect_now(&self) {
        self.cmd(Cmd::ReconnectNow)
    }
    /// The app came back: find out now whether an open connection is alive.
    pub fn check(&self) {
        self.cmd(Cmd::Check)
    }
    pub fn give_up(&self) {
        self.cmd(Cmd::GiveUp)
    }
    pub fn probe(&self) {
        self.cmd(Cmd::Probe)
    }
    pub fn set_probing(&self, on: bool) {
        self.cmd(Cmd::SetProbing(on))
    }

    /// One of the app's messages (a `ClientMsg`, JSON). False when not
    /// connected or not one the app may send.
    pub fn send(&self, json: &str) -> bool {
        if !self.open.load(Ordering::Acquire) || check_outgoing(json).is_none() {
            return false;
        }
        self.cmd(Cmd::Send(json.to_string()));
        true
    }

    pub fn follow(&self, pane: Option<u64>) {
        self.cmd(Cmd::Follow(pane))
    }

    /// The pane whose full-screen program may be held tall (a coding
    /// agent's, a pager's), or none.
    pub fn tall_ok(&self, pane: Option<u64>) {
        self.cmd(Cmd::TallOk(pane))
    }

    pub fn attach(&self, pane: u64, sink: SharedPane) {
        self.cmd(Cmd::Attach(pane, sink))
    }

    pub fn detach(&self, pane: u64) {
        self.cmd(Cmd::Detach(pane))
    }

    /// The attached terminal's `term_digest` (as the desktop's `dump`).
    pub fn digest(&self, pane: u64) -> Option<String> {
        let (tx, rx) = channel();
        self.cmd(Cmd::Digest(pane, tx));
        rx.recv_timeout(Duration::from_secs(2)).ok().flatten()
    }

    /// The next event (JSON), waiting at most `timeout`.
    pub fn next_event(&self, timeout: Duration) -> Option<String> {
        self.events.next(timeout)
    }
}

impl Drop for Conn {
    fn drop(&mut self) {
        LIVE.lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|(id, _, _)| *id != self.id);
        self.cmd(Cmd::Shutdown);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        self.events.closed.store(true, Ordering::Release);
        self.events.ready.notify_all();
    }
}

enum Slot {
    Dialing,
    Open { ws: Box<Ws>, want_write: bool },
}

/// The client's sockets.
struct RealNet {
    next: SockId,
    socks: HashMap<SockId, Slot>,
    tx: Sender<Cmd>,
    wake: Arc<Wake>,
    /// What sockets did meanwhile, for the client after the current call.
    pending: Vec<(SockId, SockEvent)>,
}

impl Net for RealNet {
    fn open(&mut self, url: &str) -> SockId {
        let id = self.next;
        self.next += 1;
        self.socks.insert(id, Slot::Dialing);
        let (tx, wake, url) = (self.tx.clone(), Arc::clone(&self.wake), url.to_string());
        let spawned = std::thread::Builder::new()
            .name("rift-dial".into())
            .spawn(move || {
                let r = dial_url(&url).map(Box::new);
                if tx.send(Cmd::Dialed(id, r)).is_ok() {
                    wake.wake();
                }
            });
        if let Err(e) = spawned {
            self.socks.remove(&id);
            self.pending
                .push((id, SockEvent::Error(Some(e.to_string()))));
            self.pending.push((id, SockEvent::Close(None)));
        }
        id
    }

    fn send(&mut self, id: SockId, frame: Vec<u8>) {
        let Some(Slot::Open { ws, want_write }) = self.socks.get_mut(&id) else {
            return;
        };
        let r = ws.write(Message::binary(frame)).and_then(|()| ws.flush());
        match r {
            Ok(()) => {}
            Err(e) if would_block(&e) => *want_write = true,
            Err(e) => self.lost(id, Some(e.to_string())),
        }
    }

    fn close(&mut self, id: SockId) {
        if let Some(Slot::Open { mut ws, .. }) = self.socks.remove(&id) {
            let _ = ws.close(None);
            let _ = ws.flush();
        }
    }
}

impl RealNet {
    fn lost(&mut self, id: SockId, error: Option<String>) {
        self.socks.remove(&id);
        if error.is_some() {
            self.pending.push((id, SockEvent::Error(error)));
        }
        self.pending.push((id, SockEvent::Close(None)));
    }

    fn dialed(&mut self, id: SockId, r: Result<Box<Ws>, String>) {
        if !matches!(self.socks.get(&id), Some(Slot::Dialing)) {
            // given up on meanwhile: the socket goes
            return;
        }
        match r {
            Ok(ws) => {
                if let Err(e) = set_nonblocking(&ws) {
                    self.lost(id, Some(e.to_string()));
                    return;
                }
                self.socks.insert(
                    id,
                    Slot::Open {
                        ws,
                        want_write: false,
                    },
                );
                self.pending.push((id, SockEvent::Open));
            }
            Err(e) => self.lost(id, Some(e)),
        }
    }

    /// Everything socket `id` has to read now.
    fn read(&mut self, id: SockId) {
        let Some(Slot::Open { ws, want_write }) = self.socks.get_mut(&id) else {
            return;
        };
        let mut out = Vec::new();
        let mut ended: Option<Option<String>> = None;
        let mut error = None;
        loop {
            match ws.read() {
                Ok(Message::Binary(b)) => out.push(SockEvent::Binary(b.to_vec())),
                Ok(Message::Text(_)) => out.push(SockEvent::Text),
                Ok(Message::Close(f)) => {
                    ended = Some(f.map(|f| f.reason.to_string()));
                    break;
                }
                // pings are answered by tungstenite (flushed below)
                Ok(_) => {}
                Err(e) if would_block(&e) => break,
                Err(tungstenite::Error::ConnectionClosed | tungstenite::Error::AlreadyClosed) => {
                    ended = Some(None);
                    break;
                }
                Err(e) => {
                    error = Some(e.to_string());
                    ended = Some(None);
                    break;
                }
            }
        }
        if ended.is_none() {
            match ws.flush() {
                Ok(()) => *want_write = false,
                Err(e) if would_block(&e) => *want_write = true,
                Err(e) => {
                    error = Some(e.to_string());
                    ended = Some(None);
                }
            }
        }
        self.pending.extend(out.into_iter().map(|e| (id, e)));
        if let Some(reason) = ended {
            self.socks.remove(&id);
            if error.is_some() {
                self.pending.push((id, SockEvent::Error(error)));
            }
            self.pending.push((id, SockEvent::Close(reason)));
        }
    }

    fn flush(&mut self, id: SockId) {
        let Some(Slot::Open { ws, want_write }) = self.socks.get_mut(&id) else {
            return;
        };
        match ws.flush() {
            Ok(()) => *want_write = false,
            Err(e) if would_block(&e) => {}
            Err(e) => self.lost(id, Some(e.to_string())),
        }
    }
}

fn would_block(e: &tungstenite::Error) -> bool {
    matches!(e, tungstenite::Error::Io(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut))
}

fn tcp(ws: &Ws) -> Option<&TcpStream> {
    #[allow(unreachable_patterns)]
    match ws.get_ref() {
        MaybeTlsStream::Plain(s) => Some(s),
        MaybeTlsStream::Rustls(s) => Some(&s.sock),
        _ => None,
    }
}

fn set_nonblocking(ws: &Ws) -> std::io::Result<()> {
    tcp(ws)
        .ok_or_else(|| std::io::Error::other("unsupported stream"))?
        .set_nonblocking(true)
}

fn raw_fd(ws: &Ws) -> Option<RawFd> {
    tcp(ws).map(|s| s.as_raw_fd())
}

/// `ws://host:port` (a LAN address) or `wss://relay/…/connect?id=…`.
fn dial_url(url: &str) -> Result<Ws, String> {
    let (base, path_query) = match url.split_once('?') {
        Some((left, q)) => {
            let scheme_end = left.find("://").map_or(0, |i| i + 3);
            match left[scheme_end..].rfind('/') {
                Some(i) => (
                    &left[..scheme_end + i],
                    format!("{}?{q}", &left[scheme_end + i..]),
                ),
                None => (left, format!("/?{q}")),
            }
        }
        None => (url, "/".to_string()),
    };
    let target = RelayUrl::parse(base)?;
    let config = WebSocketConfig::default()
        .max_message_size(Some(1 << 20))
        .max_frame_size(Some(1 << 20));
    dial(&target, &path_query, None, config, DIAL_TIMEOUT)
}

struct Engine {
    client: Client,
    net: RealNet,
    rx: Receiver<Cmd>,
    wake: Arc<Wake>,
    events: Arc<Queue>,
    open: Arc<AtomicBool>,
}

impl Engine {
    fn run(mut self) {
        loop {
            let now = now_ms();
            self.client.tick(now, &mut self.net);
            self.settle();
            let wait = self.client.next_deadline().map_or(IDLE_WAIT_MS, |d| {
                d.saturating_sub(now_ms()).min(IDLE_WAIT_MS)
            });
            let ready = self.poll(wait);
            self.wake.drain();
            loop {
                match self.rx.try_recv() {
                    Ok(Cmd::Shutdown) => {
                        self.client.stop(now_ms(), &mut self.net);
                        self.settle();
                        for id in self.net.socks.keys().copied().collect::<Vec<_>>() {
                            self.net.close(id);
                        }
                        return;
                    }
                    Ok(c) => self.command(c),
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => return,
                }
            }
            for (id, readable, writable) in ready {
                if writable {
                    self.net.flush(id);
                }
                if readable {
                    self.net.read(id);
                }
                // in order: a socket's events may close another
                self.settle();
            }
        }
    }

    /// Socket events to the client, then the client's events to the app.
    fn settle(&mut self) {
        while !self.net.pending.is_empty() {
            for (id, ev) in std::mem::take(&mut self.net.pending) {
                self.client.on_socket(now_ms(), &mut self.net, id, ev);
            }
        }
        let events = self.client.take_events();
        if !events.is_empty() {
            let extras = self.client.extras();
            for e in events {
                if let Event::State(s) = &e {
                    log::info!(
                        "rift-conn: {:?} attempt {} path {:?} error {:?}",
                        s.status,
                        s.attempt,
                        s.path,
                        s.error
                    );
                }
                self.events.push(e.to_json(&extras));
            }
        }
        self.open.store(self.client.is_open(), Ordering::Release);
    }

    fn command(&mut self, c: Cmd) {
        let now = now_ms();
        let (client, net) = (&mut self.client, &mut self.net);
        match c {
            Cmd::Start => client.start(now, net),
            Cmd::Stop => client.stop(now, net),
            Cmd::Suspend(s) => client.suspend(now, net, s),
            Cmd::Restart(lan_first) => client.restart(now, net, lan_first),
            Cmd::ReconnectNow => client.reconnect_now(now, net),
            Cmd::Check => client.check(now, net),
            Cmd::GiveUp => client.give_up(now, net),
            Cmd::Probe => client.probe(now, net),
            Cmd::SetProbing(on) => client.set_probing(now, net, on),
            Cmd::Send(json) => {
                client.send(now, net, &json);
            }
            Cmd::Follow(p) => client.follow(now, net, p),
            Cmd::TallOk(p) => client.set_tall_ok(now, net, p),
            Cmd::Attach(p, sink) => client.attach(now, net, p, sink),
            Cmd::Detach(p) => client.detach(p),
            Cmd::Digest(p, reply) => {
                let d = client
                    .sink(p)
                    .map(|s| crate::view::digest(&s.lock().unwrap_or_else(|e| e.into_inner())));
                let _ = reply.send(d);
            }
            Cmd::Dialed(id, r) => net.dialed(id, r),
            Cmd::Shutdown => {}
        }
        self.settle();
    }

    /// Waits up to `ms` for the wake pipe or a socket; which sockets are
    /// readable / writable.
    fn poll(&self, ms: u64) -> Vec<(SockId, bool, bool)> {
        let mut fds = vec![libc::pollfd {
            fd: self.wake.rx.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        }];
        let mut ids = Vec::new();
        for (id, slot) in &self.net.socks {
            if let Slot::Open { ws, want_write } = slot
                && let Some(fd) = raw_fd(ws)
            {
                let mut events = libc::POLLIN;
                if *want_write {
                    events |= libc::POLLOUT;
                }
                fds.push(libc::pollfd {
                    fd,
                    events,
                    revents: 0,
                });
                ids.push(*id);
            }
        }
        // SAFETY: fds is a valid array of fds.len() pollfd structs
        let n = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, ms as i32) };
        if n <= 0 {
            return Vec::new();
        }
        ids.into_iter()
            .zip(&fds[1..])
            .filter(|(_, f)| f.revents != 0)
            .map(|(id, f)| {
                let gone = f.revents & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL) != 0;
                (
                    id,
                    f.revents & libc::POLLIN != 0 || gone,
                    f.revents & libc::POLLOUT != 0,
                )
            })
            .collect()
    }
}
