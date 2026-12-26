//! The gateway: two threads per connection, one poller thread.
//!
//! A connection's own thread ([`session`]) owns its socket and never calls
//! the [`Source`]: a window may take seconds to answer. What needs the source
//! goes in order to the connection's worker ([`Worker`]), and a byte stream
//! to its pump ([`StreamPump`]); pings, live output and the end of a
//! connection wait for neither.
//!
//! Every connection runs the Noise handshake ([`crate::transport`]), then
//! authenticates the client's static key against the paired devices (or
//! pairs it with a live secret) in [`crate::registry`].
//!
//! The poller reads the blocks of every subscribed pane from the
//! [`Source`], diffs them against what it sent last (serialized form per
//! block), and broadcasts each change as an `update` with the pane's next
//! `seq`. The last [`REPLAY_RING`] updates per pane are kept so a client
//! that reconnects with `subscribe{after}` gets exactly what it missed. It
//! also sends the topology when it changes, and detects finished commands for
//! `done` ([`DoneTracker`]) and for the devices' alerts while their app is
//! closed ([`crate::push`]; panes are watched then even with nobody
//! connected). For connections that set a `screen` mode it also reads the
//! subscribed pane's screen and queues each its own diff
//! ([`refresh_screen`]). The accept thread re-reads `devices.json` (closing
//! revoked devices' connections): the poller can wait for a window.
//!
//! A connection is the same whether its socket was accepted on the
//! listening address or dialed at a relay ([`crate::uplink`]): both go
//! through [`connection`] with every limit. Each one that ends (or fails
//! its handshake) is appended to `history.jsonl` with one of these
//! reasons: `closed` (the peer closed), `error` (the socket failed),
//! `idle`, `too_slow`, `too_large`, `bad_request`, `revoked`,
//! `permission` (its permission changed), `forgotten`, `stopped` (the
//! gateway stopped); failed handshakes: `handshake`, `version`, `auth`,
//! `busy`. A socket whose peer leaves before it sent a byte of the Noise
//! handshake is neither recorded nor a failure.

use crate::protocol::{
    Block, BlockState, ClientHello, ClientMsg, ClosingReason, ErrorCode, GatewayHello,
    MAX_WELCOME_ADDRESSES, MoveKind, OpenKind, PageDir, PageState, Permission, Role, Run,
    STREAM_FRAME_BYTES, ScreenMode, ServerMsg, StreamEndReason, StreamKind, Theme, VERSION,
    stream_frame,
};
use crate::registry::{self, Device, RelayState, RelayStatus, Via};
use crate::transport::{self, Channel, KEY_LEN, Recv, Socket};
use crate::{
    FAILURE_WINDOW, FIT_COLS, FIT_RATE, FIT_ROWS, HANDSHAKE_DEADLINE, Hold, IDLE_TIMEOUT, Input,
    InputError, KEYS_RATE, Key, MAX_BLOCKS, MAX_CLIENT_MESSAGE, MAX_COMMAND, MAX_CONNECTIONS,
    MAX_DIFF_PATH, MAX_FAILURES, MAX_GATEWAY_MESSAGE, MAX_KEYS, MAX_OUTPUT_PAGE_LINES, MAX_PASTE,
    MAX_REQUEST_ID, MAX_SCREEN_COLS, MAX_SCREEN_ROWS, MAX_TEXT, MAX_TRACKED, Menu, MenuKind,
    NOT_ANSWERING, OPEN_RATE, OUTPUT_RATE, OutputError, PANE_POLL, PING_INTERVAL, Page, Phone,
    REFUSAL, REPLAY_RING, RUN_RATE, Screen, Source, SourceError, TOPOLOGY_POLL,
};
use crate::{
    ImageKind, MAX_HELD_UPLOADS, MAX_HISTORY_LINES, MAX_SCROLL_LINES, MAX_UPLOAD_BYTES,
    MAX_UPLOAD_CHUNK, MAX_UPLOAD_EXT, MAX_UPLOAD_MESSAGE, MAX_UPLOADS, UPLOAD_RATE,
    valid_upload_ext,
};
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::io::ErrorKind;
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{
    Receiver, RecvTimeoutError, Sender, SyncSender, TryRecvError, TrySendError, channel,
    sync_channel,
};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};
use tungstenite::protocol::WebSocketConfig;
use tungstenite::{HandshakeError, Message, WebSocket};

/// How long one socket write may block on a peer that stopped reading,
/// before the connection counts as failed (direct and relay sockets alike).
pub(crate) const WRITE_TIMEOUT: Duration = Duration::from_secs(5);
/// How long one socket read waits before the client loop checks its queue.
pub(crate) const READ_SLICE: Duration = Duration::from_millis(25);
/// The read's wait while the client's pane was just scrolled or typed into:
/// its next screen is ready within a few ms, and waited out the rest of a
/// [`READ_SLICE`] before it went (measured: ready 3 ms after a scroll, sent 27 ms after).
const HOT_READ_SLICE: Duration = Duration::from_millis(3);
/// Frames queued per client before it counts as too slow and is dropped
/// (it resumes with `subscribe{after}`): a full replay plus headroom.
const CLIENT_QUEUE: usize = REPLAY_RING + 64;
/// Requests handed to a connection's [`Worker`] and not done yet, past which
/// its socket is not read (each is at most [`MAX_UPLOAD_MESSAGE`]).
const WORK_QUEUE: usize = 64;
/// How long a connection waits for the answer to a request it just handed
/// over: a window usually answers within it, and its answer then goes out at
/// once.
const ANSWER_WAIT: Duration = Duration::from_millis(10);
/// A request that waited longer than this behind others is refused, not
/// carried out: the user has moved on, and a late keystroke or command would
/// surprise.
const MAX_REQUEST_WAIT: Duration = Duration::from_secs(5);
/// How long a connecting client waits for a fresh topology when an earlier
/// one is known; and a stream, for the requests sent before it.
const SOURCE_WAIT: Duration = Duration::from_millis(300);
/// Open sockets past which a new one is dropped without a handshake (the
/// ones between [`MAX_CONNECTIONS`] and this get `busy`).
pub(crate) const MAX_SOCKETS: usize = 2 * MAX_CONNECTIONS;
/// Blocks read per pane by the `done` probe of panes nobody follows: a
/// burst of up to this many commands between two probes is reported whole.
const DONE_PROBE: usize = 4;
/// Running block ids remembered per pane by the `done` tracker.
const DONE_RUNNING: usize = 64;
/// A client counts as following its pane only when heard from this
/// recently: the app pings every 15 s (`PING_INTERVAL_MS` in
/// `mobile-next/src/protocol/client.ts`), so a live one is never older than that
/// plus a round trip; a dropped connection stops counting after this, not
/// after the 45 s idle timeout.
pub const FOLLOW_FRESH: Duration = Duration::from_secs(20);
/// What this gateway serves beyond Phase 2 (`welcome.features`).
const FEATURES: [&str; 33] = [
    "screen",
    "text",
    "output",
    "push_failures",
    "push_ntfy",
    "git",
    "notify_off",
    "chips",
    "waiting",
    "complete",
    "running",
    "open",
    "close",
    "move",
    "fit",
    "prompt_chips",
    "closing",
    "scroll",
    "upload",
    "upload_files",
    "upload_hold",
    "paste",
    "mouse",
    "clipboard",
    "history",
    "stitch",
    "dirs_path",
    "tunnel",
    "open_cwd",
    "owner",
    "views",
    "restart",
    "usage",
];

/// Gateway settings. [`Config::new`] takes the limits from the protocol;
/// tests shorten the timers.
#[derive(Debug, Clone)]
pub struct Config {
    /// The registry directory (`<data dir>/remote`, see
    /// [`registry::remote_dir`]).
    pub dir: PathBuf,
    /// Handshake hello / `welcome` fields.
    pub host: String,
    pub os: String,
    pub version: String,
    /// Addresses written to `status.json` (what `remote pair` links list);
    /// `None`: [`registry::addresses`] of the bound address.
    pub addresses: Option<Vec<SocketAddr>>,
    pub handshake_deadline: Duration,
    pub ping_interval: Duration,
    pub idle_timeout: Duration,
    pub pane_poll: Duration,
    /// How long a client loop waits on its socket before it flushes what is
    /// pending (25 ms; a test widens it to tell the shortened wait of
    /// a kicked pane from it under load).
    pub read_slice: Duration,
    /// How long one stitch job may scroll the program ([`crate::PAGE_JOB_TIME`]).
    pub page_job_time: Duration,
    pub topology_poll: Duration,
    pub devices_poll: Duration,
    pub failure_window: Duration,
    pub refusal: Duration,
    /// How long one `upload` may take from its first chunk to its last
    /// ([`crate::UPLOAD_DEADLINE`]).
    pub upload_deadline: Duration,
    /// The relay to register at (`remote_relay`; `ws://` or `wss://`), or
    /// none. [`Gateway::set_relay`] changes it while running.
    pub relay: Option<String>,
    /// Reconnect delays of the relay connection: from the first, doubling
    /// up to the last (with jitter).
    pub relay_backoff: (Duration, Duration),
    /// Where alerts are posted ([`crate::push::EXPO_PUSH_URL`]; tests use a
    /// loopback `http://` server).
    pub push_url: String,
    /// Where ntfy alerts are posted instead of each device's topic URL
    /// (tests: a URL starting with `.0` goes to `.1` and the rest); empty in
    /// the app.
    pub ntfy_redirect: Vec<(String, String)>,
    /// A client counts as following its pane (no ntfy banner about it)
    /// only when heard from this recently (20 s by default): a dropped
    /// connection stays open until `idle_timeout`.
    pub follow_fresh: Duration,
    /// The `seq` a pane's feed starts from. `None` (the app): the gateway's
    /// start time in milliseconds, so a `subscribe{after}` from an earlier
    /// run of the gateway never lines up with this run's replay ring and
    /// gets a fresh `snapshot` (tests pin 0 for readable sequences).
    pub seq_base: Option<u64>,
    /// [`crate::FIT_RENEW`].
    pub fit_renew: Duration,
}

impl Config {
    pub fn new(dir: PathBuf, host: String, os: String, version: String) -> Config {
        Config {
            dir,
            host,
            os,
            version,
            addresses: None,
            handshake_deadline: HANDSHAKE_DEADLINE,
            ping_interval: PING_INTERVAL,
            idle_timeout: IDLE_TIMEOUT,
            pane_poll: PANE_POLL,
            read_slice: READ_SLICE,
            page_job_time: crate::PAGE_JOB_TIME,
            topology_poll: TOPOLOGY_POLL,
            devices_poll: crate::DEVICES_POLL,
            failure_window: FAILURE_WINDOW,
            refusal: REFUSAL,
            upload_deadline: crate::UPLOAD_DEADLINE,
            relay: None,
            relay_backoff: (crate::RELAY_BACKOFF_MIN, crate::RELAY_BACKOFF_MAX),
            push_url: crate::push::EXPO_PUSH_URL.to_string(),
            ntfy_redirect: Vec::new(),
            follow_fresh: FOLLOW_FRESH,
            fit_renew: crate::FIT_RENEW,
            seq_base: None,
        }
    }
}

/// A running gateway. Dropping it stops accepting and polling, removes
/// `status.json` and releases `gateway.lock`; client threads end on their
/// next loop turn.
pub struct Gateway {
    addr: SocketAddr,
    shared: Arc<dyn Stop>,
    threads: Vec<JoinHandle<()>>,
    _lock: std::fs::File,
}

impl Gateway {
    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    /// Block until the gateway stops (see [`Gateway::stopper`]).
    pub fn join(mut self) {
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }

    /// A handle that stops the gateway from another thread (`join`
    /// returns, status and lock are released when it drops).
    pub fn stopper(&self) -> impl Fn() + Send + Sync + 'static {
        let shared = self.shared.clone();
        move || shared.stop()
    }

    /// Register at `relay` from now on (`None`: no relay). A change closes
    /// the current relay connection; phones spliced through it stay.
    pub fn set_relay(&self, relay: Option<String>) {
        self.shared.set_relay(relay);
    }

    /// Tell every connected device the gateway is about to stop
    /// (`closing`): `Quit` for good, `Update` back in about `back_in_s`
    /// seconds. Returns at once; each connection writes it on its next loop
    /// turn, after what was queued before it and even when its queue is
    /// full. A device that connects afterwards gets it right after its
    /// `topology`. [`Gateway::flush`] waits until it is written.
    pub fn announce_closing(&self, reason: ClosingReason, back_in_s: Option<u32>) {
        self.shared
            .announce_closing(frame(&ServerMsg::Closing { reason, back_in_s }));
    }

    /// Wait up to `timeout` until every connection has written the
    /// `closing` of [`Gateway::announce_closing`] (or ended). True when none
    /// is left to write.
    pub fn flush(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            if self.shared.closing_unsent() == 0 {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Drop for Gateway {
    fn drop(&mut self) {
        self.shared.stop();
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
        self.shared.finish();
    }
}

/// The type-erased part of [`Shared`] the [`Gateway`] handle needs.
trait Stop: Send + Sync {
    fn stop(&self);
    /// After the threads ended: remove `status.json`.
    fn finish(&self);
    fn set_relay(&self, relay: Option<String>);
    /// Owe every connection (and every later one) `frame`.
    fn announce_closing(&self, frame: Arc<str>);
    /// Connections that still owe their `closing`.
    fn closing_unsent(&self) -> usize;
}

impl<S: Source> Stop for Shared<S> {
    fn stop(&self) {
        self.stop.store(true, Ordering::Release);
    }

    fn finish(&self) {
        let _g = self.status_lock.lock().unwrap();
        registry::remove_status(&self.config.dir);
    }

    fn announce_closing(&self, frame: Arc<str>) {
        *self.closing.lock().unwrap() = Some(frame);
        for c in self.hub.lock().unwrap().clients.values() {
            c.closing.store(true, Ordering::Release);
        }
    }

    fn closing_unsent(&self) -> usize {
        self.hub
            .lock()
            .unwrap()
            .clients
            .values()
            .filter(|c| c.closing.load(Ordering::Acquire))
            .count()
    }

    fn set_relay(&self, relay: Option<String>) {
        let relay = relay
            .map(|r| r.trim().to_string())
            .filter(|r| !r.is_empty());
        {
            let mut link = self.relay.lock().unwrap();
            if link.url == relay {
                return;
            }
            link.generation += 1;
            link.status = relay.as_ref().map(|url| RelayStatus {
                url: url.clone(),
                state: RelayState::Connecting,
                error: None,
                latency_ms: None,
                retry_at_ms: None,
            });
            link.url = relay;
        }
        write_status(self);
    }
}

/// The gateway's relay setting and the state of its connection.
#[derive(Default)]
pub(crate) struct RelayLink {
    pub url: Option<String>,
    pub status: Option<RelayStatus>,
    /// Bumped on every change of `url`: the connection to an old URL ends.
    pub generation: u64,
}

/// Start serving `listener` from `source`. Fails when another gateway holds
/// `gateway.lock` (`ErrorKind::AddrInUse`), or the registry cannot be read.
pub fn serve<S: Source>(
    listener: TcpListener,
    source: S,
    mut config: Config,
) -> std::io::Result<Gateway> {
    let addr = listener.local_addr()?;
    let lock = registry::lock_gateway(&config.dir)?.ok_or_else(|| {
        std::io::Error::new(
            ErrorKind::AddrInUse,
            "another Rift remote gateway is running for this user",
        )
    })?;
    let key = registry::gateway_private_key(&config.dir)?;
    let devices = registry::devices(&config.dir).unwrap_or_else(|e| {
        log::warn!("remote: {e}; refusing every device until it is fixed");
        Vec::new()
    });
    let addresses = config.addresses.take();
    let (stitch_tx, stitch_rx) = std::sync::mpsc::channel();
    listener.set_nonblocking(true)?;
    let relay = config.relay.take();
    let pusher = crate::push::Pusher::start(
        config.push_url.clone(),
        config.ntfy_redirect.clone(),
        registry::encode_key(&transport::public_key(&key)),
        config.dir.clone(),
    )?;
    let seq_base = config.seq_base.unwrap_or_else(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64)
    });
    let shared = Arc::new(Shared {
        source,
        config,
        key,
        addresses,
        listen: addr,
        listed: Mutex::new(Vec::new()),
        relay: Mutex::new(RelayLink::default()),
        stop: AtomicBool::new(false),
        hub: Mutex::new(Hub::default()),
        fit_lock: Mutex::new(()),
        view_lock: Mutex::new(()),
        poll_lock: Mutex::new(()),
        kicks: (Mutex::new(HashMap::new()), Condvar::new()),
        pages: Mutex::new(HashMap::new()),
        stitch_jobs: Mutex::new(stitch_tx),
        // a gateway run's epochs never repeat an earlier run's (a phone may still hold one)
        page_epoch: AtomicU64::new(seq_base),
        status_lock: Mutex::new(()),
        devices: Mutex::new(devices),
        permissions: Mutex::new(None),
        uploads: AtomicUsize::new(0),
        held: Mutex::new(Vec::new()),
        failures: Mutex::new(Failures::default()),
        done: Mutex::new(DoneTracker::default()),
        watches: Mutex::new(crate::push::Watches::default()),
        pusher,
        connections: AtomicUsize::new(0),
        relay_connections: AtomicUsize::new(0),
        next_client: AtomicU64::new(1),
        seq_base,
        closing: Mutex::new(None),
    });
    // writes status.json (with the relay, if any)
    shared.set_relay(relay);
    write_status(&shared);
    let uplink = {
        let shared = shared.clone();
        std::thread::Builder::new()
            .name("remote-relay".into())
            .spawn(move || crate::uplink::run(shared))?
    };
    let poller = {
        let shared = shared.clone();
        std::thread::Builder::new()
            .name("remote-poll".into())
            .spawn(move || poll_loop(&shared))?
    };
    let acceptor = {
        let shared = shared.clone();
        std::thread::Builder::new()
            .name("remote-accept".into())
            .spawn(move || accept_loop(listener, shared))?
    };
    let stitcher = {
        let shared = shared.clone();
        std::thread::Builder::new()
            .name("remote-stitch".into())
            .spawn(move || stitch_loop(&shared, stitch_rx))?
    };
    Ok(Gateway {
        addr,
        shared,
        threads: vec![acceptor, poller, uplink, stitcher],
        _lock: lock,
    })
}

pub(crate) struct Shared<S> {
    source: S,
    pub(crate) config: Config,
    /// The gateway's static private key.
    pub(crate) key: [u8; KEY_LEN],
    /// [`Config::addresses`]: `None` reads the interfaces each time
    /// ([`Shared::addresses`]), since the computer changes networks while the
    /// gateway runs.
    addresses: Option<Vec<SocketAddr>>,
    /// The bound address, for [`registry::addresses`].
    listen: SocketAddr,
    /// What `status.json` last listed, to write it again when they change.
    listed: Mutex<Vec<SocketAddr>>,
    pub(crate) relay: Mutex<RelayLink>,
    pub(crate) stop: AtomicBool,
    hub: Mutex<Hub>,
    /// One [`sync_fits`] at a time, so the source hears them in order.
    fit_lock: Mutex<()>,
    /// One read of a view at a time, so its phone hears the changes in
    /// their order ([`show_view`]).
    view_lock: Mutex<()>,
    /// One fetch-and-diff at a time, so updates apply in fetch order.
    poll_lock: Mutex<()>,
    /// Panes a device just scrolled or typed into, until when their screen
    /// is read every [`crate::KICK_POLL`]; the condvar wakes the poll loop.
    kicks: (Mutex<HashMap<u64, Instant>>, Condvar),
    /// Stitched pages by pane (feature `stitch`).
    pages: Mutex<HashMap<u64, PaneStitch>>,
    /// Jobs for the stitch worker ([`stitch_loop`]).
    stitch_jobs: Mutex<std::sync::mpsc::Sender<StitchJob>>,
    /// The last page epoch handed out (each new page takes the next).
    page_epoch: AtomicU64,
    /// Orders `status.json` writes (and the final removal).
    status_lock: Mutex<()>,
    /// The paired devices as last read.
    devices: Mutex<Vec<Device>>,
    /// `devices.json` as [`operates`] last read it, by its stamp: re-read
    /// only when the file changed, so a scroll does not parse it each time.
    permissions: Mutex<Option<(registry::DevicesStamp, Vec<Device>)>>,
    /// Images being received across every connection ([`MAX_UPLOADS`]).
    uploads: AtomicUsize,
    /// Uploads saved and not yet attached, oldest first: the device's id and
    /// the file's name. At most [`MAX_HELD_UPLOADS`] a device; they outlive
    /// its connection, not the gateway.
    held: Mutex<Vec<(String, String)>>,
    failures: Mutex<Failures>,
    done: Mutex<DoneTracker>,
    /// The panes devices asked about (`notify`).
    watches: Mutex<crate::push::Watches>,
    pusher: crate::push::Pusher,
    /// Open sockets, authenticated or not.
    pub(crate) connections: AtomicUsize,
    /// The same for sockets dialed at the relay (a separate budget: whoever
    /// knows the routing id can make the relay send `open`s).
    pub(crate) relay_connections: AtomicUsize,
    next_client: AtomicU64,
    /// Where every pane's feed `seq` starts in this run ([`Config::seq_base`]).
    seq_base: u64,
    /// The `closing` frame once announced ([`Gateway::announce_closing`]).
    closing: Mutex<Option<Arc<str>>>,
}

#[derive(Default)]
struct Hub {
    /// Authenticated clients.
    clients: HashMap<u64, Slot>,
    /// Authenticated tunnel connections ([`crate::tunnel`]): no session, no
    /// broadcasts; revoked, displaced and ended on a permission change like
    /// a client.
    tunnels: HashMap<u64, TunnelSlot>,
    feeds: HashMap<u64, Feed>,
    /// Last topology frame sent ([`Hub::publish_topology`]).
    topology: Option<Arc<str>>,
    /// What each device holds of a pane, by pane and device id
    /// ([`Source::fit`], [`sync_fits`]).
    fits: HashMap<(u64, String), Held>,
}

/// What a device holds of a pane.
#[derive(Clone, Copy)]
struct Held {
    hold: Hold,
    /// When the source last heard it (`None`: it has not).
    sent: Option<Instant>,
}

impl Hub {
    /// [`watches`].
    fn watches(&self, device: &str, pane: u64) -> bool {
        watches(&self.clients, device, pane)
    }

    /// A device's session whose connection object was made at `started`
    /// ends the device's sessions made no later (an app reloaded on the
    /// phone leaves its old objects connected, each holding a slot): true
    /// when it ended any. Only sessions that said when (never an older
    /// app's, never a tunnel); the key is proven by the Noise handshake, so
    /// only the device itself can end its own.
    fn replace(&mut self, key: &[u8; KEY_LEN], started: Option<u64>) -> bool {
        let Some(t) = started else { return false };
        let mut any = false;
        for c in self.clients.values() {
            if c.key == *key && c.started.is_some_and(|u| u <= t) {
                let _ =
                    c.end
                        .compare_exchange(LIVE, DISPLACED, Ordering::AcqRel, Ordering::Acquire);
                any = true;
            }
        }
        any
    }

    /// Whether the device holds a session made after `started`: this one is
    /// an object its app left behind, and gives way.
    fn superseded(&self, key: &[u8; KEY_LEN], started: Option<u64>) -> bool {
        let Some(t) = started else { return false };
        self.clients
            .values()
            .any(|c| c.key == *key && c.started.is_some_and(|u| u > t))
    }

    /// Send the topology `f` to every client that has one, when it changed.
    fn publish_topology(&mut self, f: Arc<str>) {
        if self.topology.as_ref() == Some(&f) {
            return;
        }
        for c in self.clients.values().filter(|c| c.listed) {
            c.push(f.clone());
        }
        self.topology = Some(f);
    }

    /// Drop the feeds (and their replay rings) of panes that are gone:
    /// neither in the topology (`all`) nor followed by a client (`followed`).
    /// Only a followed pane is refreshed, and only that read notices a pane
    /// closing, so without this every pane a phone ever opened kept its
    /// feed for the gateway's life. A followed pane stays even when a window
    /// missed one topology read: its feed's `seq` goes on.
    fn forget_feeds(&mut self, all: &HashSet<u64>, followed: &HashSet<u64>) {
        self.feeds
            .retain(|p, _| all.contains(p) || followed.contains(p));
    }
}

/// Why a client's connection must end ([`Slot::end`]).
const LIVE: u8 = 0;
const TOO_SLOW: u8 = 1;
const REVOKED: u8 = 2;
/// Its device's permission changed: it reconnects with the new one.
const PERMISSION: u8 = 3;
/// Its device connected again with every slot taken ([`Shared::displace`]).
const DISPLACED: u8 = 4;

/// A tunnel connection in the [`Hub`].
struct TunnelSlot {
    key: [u8; KEY_LEN],
    permission: Permission,
    end: Arc<AtomicU8>,
    seen: Arc<Heard>,
}

/// When a client was last heard from, readable from other threads.
struct Heard {
    opened: Instant,
    /// Milliseconds after `opened`.
    at_ms: AtomicU64,
}

impl Heard {
    fn new() -> Heard {
        Heard {
            opened: Instant::now(),
            at_ms: AtomicU64::new(0),
        }
    }

    fn mark(&self) {
        let ms = u64::try_from(self.opened.elapsed().as_millis()).unwrap_or(u64::MAX);
        self.at_ms.store(ms, Ordering::Release);
    }

    /// Heard from within `fresh`.
    fn within(&self, fresh: Duration) -> bool {
        let at = self.opened + Duration::from_millis(self.at_ms.load(Ordering::Acquire));
        at.elapsed() < fresh
    }
}

struct Slot {
    tx: SyncSender<Arc<str>>,
    /// It was sent its first topology (by its own loop) and gets every change.
    listed: bool,
    pane: Option<u64>,
    /// The pane its last `subscribe` was refused (`no_pane`): the `screen`
    /// the app sends right after it is dropped, not refused again.
    refused: Option<u64>,
    /// The app is on screen (`visible`; true until it says otherwise).
    visible: bool,
    /// What it wants of `pane`'s screen (`off` after every (un)subscribe).
    screen: ScreenMode,
    /// Its screen frames, written by its own loop ([`flush_screen`]).
    out: ScreenOut,
    end: Arc<AtomicU8>,
    /// It owes the announced `closing` (written by its own loop, outside
    /// its queue).
    closing: Arc<AtomicBool>,
    /// When its app was last heard from (any Noise message).
    seen: Arc<Heard>,
    /// The device's static key and registry entry.
    key: [u8; KEY_LEN],
    device: String,
    name: String,
    /// It said which pane it follows, or that it follows none: until then a
    /// connection that came back does not let go of what its device held.
    chose: bool,
    /// The permission it connected with.
    permission: Permission,
    since: SystemTime,
    via: Via,
    /// When its app made the connection object (hello `started`).
    started: Option<u64>,
    /// The panes it wants a view of, oldest first (at most
    /// [`crate::MAX_PHONE_VIEWS`]).
    views: Vec<Wanted>,
}

/// A view this connection asked for (`view`).
#[derive(Clone, Copy)]
struct Wanted {
    pane: u64,
    cols: u16,
    rows: u16,
    /// What the phone was last told.
    told: Option<crate::View>,
}

impl Slot {
    /// Follow `pane` (or nothing): screens stop silently, mode `off`.
    fn follow(&mut self, pane: Option<u64>) {
        self.pane = pane;
        self.chose = true;
        self.refused = None;
        self.screen = ScreenMode::Off;
        self.out.restart(false);
    }

    fn push(&self, frame: Arc<str>) {
        if let Err(TrySendError::Full(_)) = self.tx.try_send(frame) {
            // too slow: drop it; it resumes from its last seq
            let _ = self
                .end
                .compare_exchange(LIVE, TOO_SLOW, Ordering::AcqRel, Ordering::Acquire);
        }
    }
}

/// A connection's screen frames. The poll loop leaves the newest screen in
/// `pending` ([`ScreenOut::offer`]); the connection's own loop diffs it
/// against what it actually wrote when it writes it ([`flush_screen`]). A
/// client slower than the screen changes gets fewer, later frames, never a
/// queue of them: at most one screen waits per connection.
#[derive(Default)]
struct ScreenOut {
    /// The screen the client has: what was written (unstyled when it went
    /// out so). The next frame is a diff against it; `None`: none since the
    /// mode was set, screens stopped, or a frame was dropped (the next is
    /// full).
    shown: Option<Screen>,
    /// The source's screen `shown` was made from.
    basis: Option<Screen>,
    /// The newest screen not written yet (a newer one replaces it).
    pending: Option<Screen>,
    /// The client shows a screen, or one is on its way: screens stopping
    /// owe it a `screen_end`.
    showing: bool,
    /// A `screen_end` is due.
    end: bool,
    /// Bumped whenever it starts over: a write begun before does not set
    /// `shown`.
    epoch: u64,
}

impl ScreenOut {
    /// Start over: the next screen goes out full. `showing`: the client
    /// still shows the last one (the mode changed, the screen did not end).
    fn restart(&mut self, showing: bool) {
        *self = ScreenOut {
            showing,
            epoch: self.epoch + 1,
            ..ScreenOut::default()
        };
    }

    /// The source's screen for this connection now (`None`: none to show
    /// in its mode).
    fn offer(&mut self, s: Option<&Screen>) {
        match s {
            Some(s) => {
                self.end = false;
                self.showing = true;
                if self.pending.is_some() || self.basis.as_ref() != Some(s) {
                    self.pending = Some(s.clone());
                }
            }
            None if self.showing => {
                self.showing = false;
                self.pending = None;
                self.end = true;
            }
            None => {}
        }
    }
}

/// Failed handshakes per remote address.
#[derive(Default)]
struct Failures {
    by_ip: HashMap<IpAddr, (VecDeque<Instant>, Option<Instant>)>,
}

impl Failures {
    /// `ip` is refused now.
    fn refused(&mut self, ip: IpAddr, now: Instant) -> bool {
        self.by_ip
            .get(&ip)
            .and_then(|(_, until)| *until)
            .is_some_and(|until| now < until)
    }

    /// Count one failure of `ip`; the [`MAX_FAILURES`]th within `window`
    /// refuses it for `refusal`.
    fn fail(&mut self, ip: IpAddr, now: Instant, window: Duration, refusal: Duration) {
        // forget addresses that are quiet and not refused
        self.by_ip.retain(|_, (log, until)| {
            log.retain(|t| now.duration_since(*t) < window);
            !log.is_empty() || until.is_some_and(|u| now < u)
        });
        let (log, until) = self.by_ip.entry(ip).or_default();
        log.push_back(now);
        if log.len() >= MAX_FAILURES {
            log.clear();
            *until = Some(now + refusal);
            log::warn!("remote: {ip}: {MAX_FAILURES} failed handshakes, refused for {refusal:?}");
        }
    }
}

/// Requests per second of one kind on one connection.
struct Rate {
    limit: usize,
    hits: VecDeque<Instant>,
}

impl Rate {
    fn new(limit: usize) -> Rate {
        Rate {
            limit,
            hits: VecDeque::new(),
        }
    }

    fn allow(&mut self, now: Instant) -> bool {
        while self
            .hits
            .front()
            .is_some_and(|t| now.duration_since(*t) >= Duration::from_secs(1))
        {
            self.hits.pop_front();
        }
        if self.hits.len() >= self.limit {
            return false;
        }
        self.hits.push_back(now);
        true
    }
}

/// Finds finished commands for `done`.
///
/// Every page of a pane's newest blocks the gateway reads (subscribed panes
/// every [`PANE_POLL`], the others through a [`DONE_PROBE`]-block probe every
/// [`TOPOLOGY_POLL`]) goes through [`DoneTracker::observe`]. A block is
/// reported once when it is `done` and either was seen `running` or is newer
/// than every block seen before in that pane. Block ids only grow, so a
/// command that started and finished between two reads (never seen
/// running) is still reported: its id is new and it is already done. The
/// first read of a pane only records where it stands (history is not
/// reported); restored blocks are never reported.
#[derive(Default)]
struct DoneTracker {
    panes: HashMap<u64, PaneDone>,
}

struct PaneDone {
    /// Highest block id seen (`None`: the pane had no block yet; ids start
    /// at 0, so 0 cannot stand for "none").
    newest: Option<u64>,
    /// Blocks last seen running.
    running: BTreeSet<u64>,
}

impl DoneTracker {
    fn observe(&mut self, pane: u64, blocks: &[Block]) -> Vec<ServerMsg> {
        let live = blocks.iter().filter(|b| !b.restored);
        let Some(st) = self.panes.get_mut(&pane) else {
            self.panes.insert(
                pane,
                PaneDone {
                    newest: blocks.iter().map(|b| b.id).max(),
                    running: live
                        .filter(|b| b.state == BlockState::Running)
                        .map(|b| b.id)
                        .collect(),
                },
            );
            return Vec::new();
        };
        let mut out = Vec::new();
        for b in live {
            match b.state {
                BlockState::Done => {
                    let was_running = st.running.remove(&b.id);
                    if was_running || st.newest.is_none_or(|n| b.id > n) {
                        out.push(ServerMsg::Done {
                            pane,
                            block: b.id,
                            command: b.command.clone(),
                            exit: b.exit,
                            duration_ms: b.duration_ms,
                        });
                    }
                }
                BlockState::Running => {
                    st.running.insert(b.id);
                }
            }
        }
        if let Some(max) = blocks.iter().map(|b| b.id).max() {
            st.newest = Some(st.newest.map_or(max, |n| n.max(max)));
        }
        while st.running.len() > DONE_RUNNING {
            st.running.pop_first();
        }
        out
    }

    /// Forget panes that are gone.
    fn retain(&mut self, panes: &HashSet<u64>) {
        self.panes.retain(|p, _| panes.contains(p));
    }
}

pub(crate) fn write_status<S: Source>(shared: &Shared<S>) {
    let _g = shared.status_lock.lock().unwrap();
    if shared.stop.load(Ordering::Acquire) {
        return;
    }
    let mut clients: Vec<registry::Client> = shared
        .hub
        .lock()
        .unwrap()
        .clients
        .values()
        .map(|c| registry::Client {
            device: c.device.clone(),
            name: c.name.clone(),
            since: c.since,
            via: c.via,
        })
        .collect();
    clients.sort_by_key(|c| c.since);
    let status = registry::Status {
        pid: std::process::id(),
        addresses: {
            let now = shared.addresses();
            *shared.listed.lock().unwrap() = now.clone();
            now
        },
        clients,
        relay: shared.relay.lock().unwrap().status.clone(),
    };
    if let Err(e) = registry::write_status(&shared.config.dir, &status) {
        log::warn!("remote: cannot write status.json: {e}");
        return;
    }
    shared.source.status_changed();
}

/// Diff state of one pane.
#[derive(Default)]
struct Feed {
    seq: u64,
    blocks: Vec<Block>,
    has_older: bool,
    /// Serialized form of each block of the newest window.
    sent: HashMap<u64, String>,
    /// Every id a client may hold: the window and `older` pages, until
    /// reported removed (at most [`MAX_TRACKED`], lowest forgotten first).
    known: BTreeSet<u64>,
    /// (seq, frame) of the last updates.
    ring: VecDeque<(u64, Arc<str>)>,
}

fn frame(msg: &ServerMsg) -> Arc<str> {
    serde_json::to_string(msg).unwrap_or_default().into()
}

impl Feed {
    fn new(page: Page) -> Feed {
        let mut feed = Feed {
            sent: page.blocks.iter().map(|b| (b.id, diff_key(b))).collect(),
            has_older: page.has_older,
            ..Default::default()
        };
        feed.track(page.blocks.iter().map(|b| b.id));
        feed.blocks = page.blocks;
        feed
    }

    /// Remember ids a client received (window or `older` page).
    fn track(&mut self, ids: impl IntoIterator<Item = u64>) {
        self.known.extend(ids);
        while self.known.len() > MAX_TRACKED {
            self.known.pop_first();
        }
    }

    /// Diff against the last state; the updates to broadcast (each with the
    /// next seq, each within [`MAX_GATEWAY_MESSAGE`]).
    fn apply(&mut self, pane: u64, page: Page) -> Vec<Arc<str>> {
        let Page {
            blocks,
            has_older,
            oldest,
        } = page;
        let now: HashMap<u64, String> = blocks.iter().map(|b| (b.id, diff_key(b))).collect();
        let changed: Vec<&Block> = blocks
            .iter()
            .filter(|b| self.sent.get(&b.id) != now.get(&b.id))
            .collect();
        // gone: missing inside the window, or below the pane's oldest block;
        // a missing id between the two was only paged out of the window
        let floor = blocks.first().map(|b| b.id).filter(|_| has_older);
        let removed: Vec<u64> = self
            .known
            .iter()
            .filter(|&&id| {
                !now.contains_key(&id)
                    && (floor.is_none_or(|f| id > f) || oldest.is_none_or(|o| id < o))
            })
            .copied()
            .collect();
        for id in &removed {
            self.known.remove(id);
        }
        self.track(now.keys().copied());
        let mut frames = Vec::new();
        if !changed.is_empty() || !removed.is_empty() {
            for (chunk, removed) in chunk_blocks(pane, &changed, removed) {
                self.seq += 1;
                let f = frame(&ServerMsg::Update {
                    pane,
                    seq: self.seq,
                    blocks: chunk,
                    removed,
                });
                self.ring.push_back((self.seq, f.clone()));
                if self.ring.len() > REPLAY_RING {
                    self.ring.pop_front();
                }
                frames.push(f);
            }
        }
        self.blocks = blocks;
        self.has_older = has_older;
        self.sent = now;
        frames
    }

    /// Updates after `after`, when the ring still holds all of them.
    fn replay(&self, after: u64) -> Option<Vec<Arc<str>>> {
        if after > self.seq {
            return None;
        }
        if after == self.seq {
            return Some(Vec::new());
        }
        let first = self.ring.front()?.0;
        (first <= after + 1).then(|| {
            self.ring
                .iter()
                .filter(|(s, _)| *s > after)
                .map(|(_, f)| f.clone())
                .collect()
        })
    }

    fn snapshot(&self, pane: u64) -> Arc<str> {
        let (blocks, trimmed) = fit_newest(&self.blocks, |blocks| ServerMsg::Snapshot {
            pane,
            seq: self.seq,
            blocks,
            has_older: true,
        });
        frame(&ServerMsg::Snapshot {
            pane,
            seq: self.seq,
            blocks,
            has_older: self.has_older || trimmed,
        })
    }
}

fn block_json(b: &Block) -> String {
    serde_json::to_string(b).unwrap_or_default()
}

/// What makes a block "changed": its serialized form, except the elapsed
/// time of a running block. That ticks on every poll; diffing it would send
/// an update every 100 ms per running command (and push resumable history
/// out of the ring within 26 s). The client advances it locally; the next
/// real change carries the current value.
fn diff_key(b: &Block) -> String {
    if b.state == crate::protocol::BlockState::Running {
        block_json(&Block {
            duration_ms: 0,
            ..b.clone()
        })
    } else {
        block_json(b)
    }
}

/// Split `changed` into updates that each fit a gateway frame; `removed`
/// rides in the first.
fn chunk_blocks(pane: u64, changed: &[&Block], removed: Vec<u64>) -> Vec<(Vec<Block>, Vec<u64>)> {
    let base = |removed: &[u64]| {
        frame(&ServerMsg::Update {
            pane,
            seq: u64::MAX,
            blocks: Vec::new(),
            removed: removed.to_vec(),
        })
        .len()
    };
    let mut out: Vec<(Vec<Block>, Vec<u64>)> = Vec::new();
    let mut cur: Vec<Block> = Vec::new();
    let mut cur_removed = removed;
    let mut size = base(&cur_removed);
    for b in changed {
        let n = block_json(b).len() + 1;
        if !cur.is_empty() && size + n > MAX_GATEWAY_MESSAGE {
            out.push((std::mem::take(&mut cur), std::mem::take(&mut cur_removed)));
            size = base(&[]);
        }
        size += n;
        cur.push((*b).clone());
    }
    if !cur.is_empty() || !cur_removed.is_empty() {
        out.push((cur, cur_removed));
    }
    out
}

/// The newest of `blocks` whose message (built by `wrap`) fits a gateway
/// frame, and whether any were left out.
fn fit_newest(blocks: &[Block], wrap: impl Fn(Vec<Block>) -> ServerMsg) -> (Vec<Block>, bool) {
    let base = frame(&wrap(Vec::new())).len();
    let mut size = base;
    let mut keep = 0;
    for b in blocks.iter().rev() {
        let n = block_json(b).len() + 1;
        if size + n > MAX_GATEWAY_MESSAGE {
            break;
        }
        size += n;
        keep += 1;
    }
    let from = blocks.len() - keep;
    (blocks[from..].to_vec(), from > 0)
}

/// Count one more open socket: `None` past [`MAX_SOCKETS`] (drop it
/// unread), else whether it is past [`MAX_CONNECTIONS`] (`busy`) and the
/// guard that uncounts it.
pub(crate) fn admit(connections: &AtomicUsize) -> Option<(bool, ConnGuard<'_>)> {
    let open = connections.fetch_add(1, Ordering::AcqRel);
    let guard = ConnGuard(connections);
    (open < MAX_SOCKETS).then_some((open >= MAX_CONNECTIONS, guard))
}

impl<S> Shared<S> {
    /// A page epoch never handed out before (never 0: `page_ahead` asks for
    /// a new page with 0).
    fn next_page_epoch(&self) -> u64 {
        self.page_epoch.fetch_add(1, Ordering::AcqRel) + 1
    }

    /// Where a phone can reach this gateway now (`status.json`, `welcome`):
    /// the configured addresses, else this computer's current interfaces.
    fn addresses(&self) -> Vec<SocketAddr> {
        self.addresses
            .clone()
            .unwrap_or_else(|| registry::addresses(self.listen))
    }

    /// With every slot taken, a device connecting again ends those of its
    /// connections gone silent for half the idle timeout (the app pings every
    /// 15 s): what a dropped network left behind, each otherwise taking a slot
    /// until the idle timeout. Never one still heard: a phone paired twice
    /// holds two live ones, and ending them brings both straight back. The
    /// key is proven by the handshake. A session whose app says when its
    /// connection object was made (`started`) also ends the device's sessions
    /// made no later ([`Hub::replace`]). False when it ends none: `busy`.
    fn displace(&self, key: &[u8; KEY_LEN], started: Option<u64>) -> bool {
        let silent = self.config.idle_timeout / 2;
        let mut hub = self.hub.lock().unwrap();
        let mut any = hub.replace(key, started);
        let ends = hub
            .clients
            .values()
            .map(|c| (&c.key, &c.seen, &c.end))
            .chain(hub.tunnels.values().map(|t| (&t.key, &t.seen, &t.end)));
        for (_, _, end) in ends.filter(|(k, seen, _)| *k == key && !seen.within(silent)) {
            let _ = end.compare_exchange(LIVE, DISPLACED, Ordering::AcqRel, Ordering::Acquire);
            any = true;
        }
        any
    }
}

fn accept_loop<S: Source>(listener: TcpListener, shared: Arc<Shared<S>>) {
    let mut last_devices = Instant::now();
    while !shared.stop.load(Ordering::Acquire) {
        // here, not in the poll loop: that one can wait for a window for
        // seconds, and a revoked device must be off at once
        if last_devices.elapsed() >= shared.config.devices_poll {
            last_devices = Instant::now();
            reload_devices(&shared);
            // the computer joined another network: `remote pair` reads the new addresses
            if *shared.listed.lock().unwrap() != shared.addresses() {
                write_status(&shared);
            }
        }
        let (stream, peer) = match listener.accept() {
            Ok(s) => s,
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(20));
                continue;
            }
            Err(e) => {
                log::warn!("remote: accept failed: {e}");
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }
        };
        let opened = Instant::now();
        if shared.failures.lock().unwrap().refused(peer.ip(), opened) {
            log::debug!("remote: {peer}: refused (failed handshakes)");
            continue;
        }
        let Some((busy, guard)) = admit(&shared.connections) else {
            continue;
        };
        // the client thread counts it from here
        std::mem::forget(guard);
        let thread_shared = shared.clone();
        let spawned = std::thread::Builder::new()
            .name("remote-client".into())
            .spawn(move || {
                let shared = thread_shared;
                let _guard = ConnGuard(&shared.connections);
                client(&shared, stream, peer, opened, busy);
            });
        if let Err(e) = spawned {
            // the thread that would uncount it never ran
            shared.connections.fetch_sub(1, Ordering::AcqRel);
            log::warn!("remote: cannot start a client thread: {e}");
        }
    }
}

pub(crate) struct ConnGuard<'a>(&'a AtomicUsize);

impl Drop for ConnGuard<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Whether client `id`'s pane was scrolled or typed into a moment ago (its
/// screen is read every [`crate::KICK_POLL`]): then its loop waits on the
/// socket [`HOT_READ_SLICE`] at most, so a frame ready meanwhile goes out at
/// once rather than after the rest of a [`READ_SLICE`]. A client showing
/// blocks (no screen subscribed) has no screen frame to hurry and keeps the
/// full slice.
fn pane_kicked<S>(shared: &Shared<S>, id: u64) -> bool {
    let Some(pane) = shared
        .hub
        .lock()
        .unwrap()
        .clients
        .get(&id)
        .filter(|c| c.screen != ScreenMode::Off)
        .and_then(|c| c.pane)
    else {
        return false;
    };
    shared
        .kicks
        .0
        .lock()
        .unwrap()
        .get(&pane)
        .is_some_and(|until| *until > Instant::now())
}

/// A device scrolled or typed into `pane`: read its screen every
/// [`crate::KICK_POLL`] for a while, starting now.
fn kick<S>(shared: &Shared<S>, pane: u64) {
    let (kicks, wake) = &shared.kicks;
    kicks
        .lock()
        .unwrap()
        .insert(pane, Instant::now() + crate::KICK_WINDOW);
    wake.notify_one();
}

/// Wait until the next full poll is due (`next`), refreshing the screens of
/// kicked panes every [`crate::KICK_POLL`] meanwhile.
fn wait_polling_kicks<S: Source>(shared: &Shared<S>, next: Instant) {
    let (kicks, wake) = &shared.kicks;
    loop {
        if shared.stop.load(Ordering::Acquire) {
            return;
        }
        let now = Instant::now();
        let hot: Vec<u64> = {
            let mut k = kicks.lock().unwrap();
            k.retain(|_, until| *until > now);
            k.keys().copied().collect()
        };
        if !hot.is_empty() {
            let (followed, screens) = {
                let hub = shared.hub.lock().unwrap();
                let mut followed: HashSet<u64> = HashSet::new();
                let mut screens: HashMap<u64, bool> = HashMap::new();
                for c in hub.clients.values() {
                    let Some(p) = c.pane.filter(|p| hot.contains(p)) else {
                        continue;
                    };
                    followed.insert(p);
                    if c.screen != ScreenMode::Off {
                        *screens.entry(p).or_default() |= c.screen == ScreenMode::On;
                    }
                }
                (followed, screens)
            };
            // the blocks too: a program on the primary screen (a shell's
            // echo, an agent redrawing in place) answers within a frame or
            // two as well, not at the next PANE_POLL
            // (as the poll does: a pane whose blocks fail to read is gone)
            for pane in followed {
                if refresh(shared, pane).is_ok()
                    && let Some(&force) = screens.get(&pane)
                {
                    refresh_screen(shared, pane, force);
                }
            }
        }
        let now = Instant::now();
        if now >= next {
            return;
        }
        let until = if hot.is_empty() {
            next
        } else {
            (now + crate::KICK_POLL).min(next)
        };
        let k = kicks.lock().unwrap();
        // a kick that came meanwhile is served at once
        if hot.is_empty() && !k.is_empty() {
            continue;
        }
        let _ = wake.wait_timeout(k, until.saturating_duration_since(now));
    }
}

fn poll_loop<S: Source>(shared: &Shared<S>) {
    let cfg = &shared.config;
    let mut last_topology: Option<Instant> = None;
    let mut copies = None;
    let mut last_copy = Instant::now();
    let mut theme = None;
    let mut last_theme = Instant::now();
    let mut last_view = Instant::now();
    while !shared.stop.load(Ordering::Acquire) {
        wait_polling_kicks(shared, Instant::now() + cfg.pane_poll);
        if last_copy.elapsed() >= crate::COPY_POLL {
            last_copy = Instant::now();
            forward_copy(shared, &mut copies);
            alert_agents(shared);
            alert_limits(shared);
        }
        if last_view.elapsed() >= crate::VIEW_POLL {
            last_view = Instant::now();
            poll_views(shared);
        }
        if last_theme.elapsed() >= crate::THEME_POLL {
            last_theme = Instant::now();
            forward_theme(shared, &mut theme);
        }
        let (panes, screens, connected) = {
            let hub = shared.hub.lock().unwrap();
            let panes: HashSet<u64> = hub.clients.values().filter_map(|c| c.pane).collect();
            // panes whose screen someone wants: forced when one wants `on`
            let mut screens: HashMap<u64, bool> = HashMap::new();
            for c in hub.clients.values().filter(|c| c.screen != ScreenMode::Off) {
                if let Some(p) = c.pane {
                    *screens.entry(p).or_default() |= c.screen == ScreenMode::On;
                }
            }
            (panes, screens, !hub.clients.is_empty())
        };
        // a device with a push token is told even while its app is closed
        let anyone = connected
            || shared
                .devices
                .lock()
                .unwrap()
                .iter()
                .any(|d| d.alerts().is_some());
        for &pane in &panes {
            if refresh(shared, pane).is_ok()
                && let Some(&force) = screens.get(&pane)
            {
                refresh_screen(shared, pane, force);
            }
        }
        // a client that stopped following its pane lets go of it, and what
        // the others hold is refreshed
        let _ = sync_fits(shared, None);
        if !anyone {
            // nobody to tell: the next client starts from where panes stand
            shared.done.lock().unwrap().panes.clear();
            last_topology = None;
            continue;
        }
        if last_topology.is_none_or(|t| t.elapsed() >= cfg.topology_poll) {
            last_topology = Some(Instant::now());
            let windows = crate::bound_topology(shared.source.topology());
            let all: HashSet<u64> = windows
                .iter()
                .flat_map(|w| &w.tabs)
                .flat_map(|t| &t.panes)
                .map(|p| p.id)
                .collect();
            // `done` for the panes nobody follows
            for &pane in all.difference(&panes) {
                if let Ok(mut page) = shared.source.blocks_meta(pane, DONE_PROBE) {
                    crate::bound_blocks(&mut page.blocks);
                    let done = shared.done.lock().unwrap().observe(pane, &page.blocks);
                    broadcast(shared, &done);
                    alert(shared, &done);
                }
            }
            shared.done.lock().unwrap().retain(&all);
            let failed = crate::bound_failed(shared.source.failed());
            let f = frame(&ServerMsg::Topology { windows, failed });
            let mut hub = shared.hub.lock().unwrap();
            hub.forget_feeds(&all, &panes);
            hub.publish_topology(f);
        }
    }
    // a client that left just before the stop (see `SlotGuard`)
    let _ = sync_fits(shared, None);
}

/// Queue the push alerts the `done`s in `msgs` call for.
fn alert<S: Source>(shared: &Shared<S>, msgs: &[ServerMsg]) {
    // no device takes alerts: nothing to word, and the tabs are not read (an IPC round to
    // every window) for a command that tells nobody
    if !msgs.iter().any(|m| matches!(m, ServerMsg::Done { .. }))
        || !shared
            .devices
            .lock()
            .unwrap()
            .iter()
            .any(|d| d.alerts().is_some())
    {
        return;
    }
    let now = Instant::now();
    let mut out = Vec::new();
    // the tabs, read once and only when a command finished: the alert names the pane's tab
    let mut windows: Option<Vec<crate::protocol::Window>> = None;
    for m in msgs {
        if let ServerMsg::Done {
            pane,
            command,
            exit,
            duration_ms,
            ..
        } = m
        {
            let windows = windows.get_or_insert_with(|| shared.source.topology());
            let tab = windows
                .iter()
                .flat_map(|w| &w.tabs)
                .find(|t| t.panes.iter().any(|p| p.id == *pane))
                .map(|t| crate::push::tab_name(&t.title, t.index));
            let done = crate::push::Finished {
                pane: *pane,
                command,
                exit: *exit,
                duration_ms: *duration_ms,
                tab: tab.as_deref(),
            };
            let devices = shared.devices.lock().unwrap();
            let mut watches = shared.watches.lock().unwrap();
            out.extend(crate::push::alerts(
                &done,
                &devices,
                &mut watches,
                &shared.config.host,
                now,
            ));
        }
    }
    if out.is_empty() {
        return;
    }
    // the panes a device is looking at now (a live, on-screen app following
    // it): no ntfy banner for those
    let followed: HashSet<(String, u64)> = shared
        .hub
        .lock()
        .unwrap()
        .clients
        .values()
        .filter(|c| {
            c.end.load(Ordering::Acquire) == LIVE
                && c.visible
                && c.seen.within(shared.config.follow_fresh)
        })
        .filter_map(|c| c.pane.map(|p| (c.device.clone(), p)))
        .collect();
    crate::push::skip_followed(&mut out, &followed);
    shared.pusher.send(out);
}

/// Queue the phone alerts of the coding-agent turns you asked to hear about
/// (`/rift-notify`), to every device that takes alerts. The source is read
/// every time, so an alert raised while no device takes them is used up.
fn alert_agents<S: Source>(shared: &Shared<S>) {
    let found = shared.source.agent_alerts();
    if found.is_empty() {
        return;
    }
    let windows = shared.source.topology();
    let mut out = Vec::new();
    {
        let devices = shared.devices.lock().unwrap();
        for a in &found {
            let tab = windows
                .iter()
                .flat_map(|w| &w.tabs)
                .find(|t| t.panes.iter().any(|p| p.id == a.pane))
                .map(|t| crate::push::tab_name(&t.title, t.index));
            out.extend(crate::push::agent_alerts(
                a,
                tab.as_deref(),
                &devices,
                &shared.config.host,
            ));
        }
    }
    if !out.is_empty() {
        shared.pusher.send(out);
    }
}

/// Tell of the AI limits nearly reached: every connection (its app shows the
/// alert when no push does), and through push the devices that asked. Read
/// every time, so an alert raised while nobody takes it is used up.
fn alert_limits<S: Source>(shared: &Shared<S>) {
    let found: Vec<crate::AiLimitAlert> = shared
        .source
        .ai_limit_alerts()
        .into_iter()
        .take(crate::push::PUSH_RATE)
        .map(|a| crate::AiLimitAlert {
            title: crate::shown_text(&a.title, crate::MAX_AI_TEXT),
            text: crate::shown_text(&a.text, crate::MAX_AI_TEXT),
        })
        .collect();
    if found.is_empty() {
        return;
    }
    let out = {
        let devices = shared.devices.lock().unwrap();
        found
            .iter()
            .flat_map(|a| crate::push::limit_alerts(a, &devices))
            .collect()
    };
    shared.pusher.send(out);
    let msgs: Vec<ServerMsg> = found
        .into_iter()
        .map(|a| ServerMsg::AiLimitAlert {
            title: a.title,
            text: a.text,
        })
        .collect();
    broadcast(shared, &msgs);
}

/// What a program copied since the last look goes to the phones that may
/// operate; a phone connecting later does not get an older copy.
fn forward_copy<S: Source>(shared: &Shared<S>, copies: &mut Option<u64>) {
    if shared.hub.lock().unwrap().clients.is_empty() {
        // what is copied with nobody here is old by the time a phone connects
        *copies = None;
        return;
    }
    let found = shared.source.clipboard(copies.unwrap_or(0));
    // the first look only finds where things stand: a gateway starting anew
    // sends nobody an old copy
    let first = copies.is_none();
    *copies = Some(found.as_ref().map_or(copies.unwrap_or(0), |(seq, _)| *seq));
    let Some((_, text)) = found else {
        return;
    };
    if first {
        return;
    }
    let f = frame(&ServerMsg::Clipboard { text });
    for c in shared.hub.lock().unwrap().clients.values() {
        if c.permission == Permission::Operate {
            c.push(f.clone());
        }
    }
}

/// A theme that differs from the last one sent goes to every connection.
/// Nobody here: nothing is asked. A phone that has the theme from its
/// welcome may get it once more (the first look, or one after a change
/// while nobody was here), never miss a change made after its welcome.
fn forward_theme<S: Source>(shared: &Shared<S>, last: &mut Option<Theme>) {
    if shared.hub.lock().unwrap().clients.is_empty() {
        return;
    }
    let Some(now) = shared.source.theme() else {
        return;
    };
    if last.as_ref() == Some(&now) {
        return;
    }
    *last = Some(now.clone());
    broadcast(shared, &[ServerMsg::Theme { theme: now }]);
}

/// Queue `msgs` to every connection.
fn broadcast<S>(shared: &Shared<S>, msgs: &[ServerMsg]) {
    if msgs.is_empty() {
        return;
    }
    let hub = shared.hub.lock().unwrap();
    for m in msgs {
        let f = frame(m);
        for c in hub.clients.values() {
            c.push(f.clone());
        }
    }
}

/// Re-read `devices.json`; connections whose key is gone end (an unreadable
/// file revokes everyone until it is readable again), and so do those whose
/// device's permission changed (they reconnect with the new one).
fn reload_devices<S>(shared: &Shared<S>) {
    let now = registry::devices(&shared.config.dir).unwrap_or_else(|e| {
        log::warn!("remote: {e}");
        Vec::new()
    });
    let keys: HashMap<[u8; KEY_LEN], Permission> = now
        .iter()
        .filter_map(|d| Some((d.key_bytes()?, d.permission)))
        .collect();
    *shared.devices.lock().unwrap() = now;
    let hub = shared.hub.lock().unwrap();
    let ends = hub
        .clients
        .values()
        .map(|c| (&c.key, c.permission, &c.end))
        .chain(hub.tunnels.values().map(|t| (&t.key, t.permission, &t.end)));
    for (key, permission, end) in ends {
        let why = match keys.get(key) {
            None => REVOKED,
            Some(p) if *p != permission => PERMISSION,
            Some(_) => continue,
        };
        let _ = end.compare_exchange(LIVE, why, Ordering::AcqRel, Ordering::Acquire);
    }
}

/// Fetch `pane`'s newest blocks and broadcast what changed. A vanished pane
/// ends its subscriptions with `no_pane`.
fn refresh<S: Source>(shared: &Shared<S>, pane: u64) -> Result<(), SourceError> {
    let _one = shared.poll_lock.lock().unwrap();
    let result = shared
        .source
        .blocks(pane, None, MAX_BLOCKS)
        .map(|mut page| {
            crate::bound_blocks(&mut page.blocks);
            page
        });
    if let Ok(page) = &result {
        let done = shared.done.lock().unwrap().observe(pane, &page.blocks);
        broadcast(shared, &done);
        alert(shared, &done);
    }
    let mut hub = shared.hub.lock().unwrap();
    match result {
        Ok(page) => {
            let frames = match hub.feeds.get_mut(&pane) {
                Some(feed) => feed.apply(pane, page),
                None => {
                    let mut feed = Feed::new(page);
                    feed.seq = shared.seq_base;
                    hub.feeds.insert(pane, feed);
                    Vec::new()
                }
            };
            for c in hub.clients.values().filter(|c| c.pane == Some(pane)) {
                for f in &frames {
                    c.push(f.clone());
                }
            }
            Ok(())
        }
        Err(SourceError::NoPane) => {
            hub.feeds.remove(&pane);
            // its stitched page goes with it (not while a job holds it: that job ends on the
            // closed pane and the next refresh finds it gone again)
            shared
                .pages
                .lock()
                .unwrap()
                .retain(|&p, s| p != pane || s.busy);
            let f = frame(&ServerMsg::error(ErrorCode::NoPane, "pane closed"));
            for c in hub.clients.values_mut().filter(|c| c.pane == Some(pane)) {
                c.follow(None);
                c.push(f.clone());
            }
            Err(SourceError::NoPane)
        }
        Err(e) => {
            log::debug!("remote: pane {pane}: {e:?}");
            Err(e)
        }
    }
}

/// Read `pane`'s screen (`force`: also off the alternate screen) and offer
/// it to each connection that wants it ([`ScreenOut::offer`]); its loop
/// writes what changed since the client's last one: everything after a
/// mode change or a resize, else the changed rows; nothing when nothing
/// changed. `screen_end` when screens stop for it.
fn refresh_screen<S: Source>(shared: &Shared<S>, pane: u64, force: bool) {
    // the stitcher is scrolling the program: its screens wait for the page
    if shared
        .pages
        .lock()
        .unwrap()
        .get(&pane)
        .is_some_and(|p| p.busy)
    {
        return;
    }
    let screen = match shared.source.screen(pane, force) {
        Ok(s) => s.map(clamp_screen),
        Err(e) => {
            // a closed pane ends the subscription through `refresh`
            log::debug!("remote: screen of pane {pane}: {e:?}");
            return;
        }
    };
    let mut hub = shared.hub.lock().unwrap();
    for c in hub.clients.values_mut().filter(|c| c.pane == Some(pane)) {
        let wanted = match c.screen {
            ScreenMode::Off => continue,
            ScreenMode::Auto => screen.as_ref().filter(|s| s.alt),
            ScreenMode::On => screen.as_ref(),
        };
        c.out.offer(wanted);
    }
}

/// Write connection `id`'s due screen frame, if any: a `screen_end`, or
/// its pending screen diffed against the one it was last written. What
/// went out becomes `shown` (unless the mode changed meanwhile); a frame
/// over [`MAX_GATEWAY_MESSAGE`] is dropped and the next one is full. What
/// was queued (`rx`) before the screen was due goes first: the `snapshot` of
/// a pane comes before its screens. False when the socket failed.
fn flush_screen<S, T: Socket>(
    shared: &Shared<S>,
    id: u64,
    rx: &Receiver<Arc<str>>,
    ch: &mut Conn<T>,
) -> bool {
    let (queued, pane, prev, s, epoch) = {
        let mut hub = shared.hub.lock().unwrap();
        let Some(c) = hub.clients.get_mut(&id) else {
            return true;
        };
        let Some(pane) = c.pane else {
            return true;
        };
        if std::mem::take(&mut c.out.end) {
            c.out.shown = None;
            c.out.basis = None;
            let queued: Vec<Arc<str>> = rx.try_iter().collect();
            drop(hub);
            return queued.iter().all(|f| send(ch, f))
                && send_msg(ch, &ServerMsg::ScreenEnd { pane });
        }
        let Some(s) = c.out.pending.take() else {
            return true;
        };
        let queued: Vec<Arc<str>> = rx.try_iter().collect();
        (queued, pane, c.out.shown.take(), s, c.out.epoch)
    };
    if !queued.iter().all(|f| send(ch, f)) {
        return false;
    }
    let (shown, basis) = match screen_frame(pane, prev.as_ref(), &s) {
        // nothing changed
        None => (prev, Some(s)),
        Some((f, plain)) if f.len() <= MAX_GATEWAY_MESSAGE => {
            if !ch.send(&f) {
                return false;
            }
            (Some(plain.unwrap_or_else(|| s.clone())), Some(s))
        }
        Some((f, _)) => {
            log::error!("remote: dropped a {} byte screen", f.len());
            (None, None)
        }
    };
    let mut hub = shared.hub.lock().unwrap();
    if let Some(c) = hub.clients.get_mut(&id)
        && c.out.epoch == epoch
    {
        c.out.shown = shown;
        c.out.basis = basis;
    }
    true
}

/// A source's screen within the protocol's bounds: at most
/// [`MAX_SCREEN_COLS`] × [`MAX_SCREEN_ROWS`], one entry per row, the
/// cursor inside it.
fn clamp_screen(mut s: Screen) -> Screen {
    s.cols = s.cols.min(MAX_SCREEN_COLS);
    s.rows = s.rows.min(MAX_SCREEN_ROWS);
    s.lines.resize(s.rows as usize, Vec::new());
    s.cursor = s.cursor.filter(|[r, c]| *r < s.rows && *c < s.cols);
    s
}

/// The `screen` frame that takes a client from `prev` to `s`, or none when
/// nothing changed. A full screen over [`MAX_GATEWAY_MESSAGE`] (or a diff
/// that big) goes out whole without styles, each row's text cut to its
/// share of the limit; that unstyled screen comes back with the frame (it
/// is what the client then has).
fn screen_frame(
    pane: u64,
    prev: Option<&Screen>,
    s: &Screen,
) -> Option<(Arc<str>, Option<Screen>)> {
    let full = prev.is_none_or(|p| (p.cols, p.rows) != (s.cols, s.rows));
    let lines: Vec<(u16, Vec<Run>)> = s
        .lines
        .iter()
        .enumerate()
        .filter(|&(i, l)| full || prev.is_some_and(|p| p.lines.get(i) != Some(l)))
        .map(|(i, l)| (i as u16, l.clone()))
        .collect();
    if !full
        && lines.is_empty()
        && prev.is_some_and(|p| {
            (
                p.alt,
                p.cursor,
                &p.fg,
                &p.bg,
                &p.rules,
                p.age_ms,
                p.scrollback,
            ) == (
                s.alt,
                s.cursor,
                &s.fg,
                &s.bg,
                &s.rules,
                s.age_ms,
                s.scrollback,
            )
        })
    {
        return None;
    }
    let msg = |full: bool, lines: Vec<(u16, Vec<Run>)>| {
        frame(&ServerMsg::Screen {
            pane,
            cols: s.cols,
            rows: s.rows,
            alt: s.alt,
            cursor: s.cursor,
            full,
            fg: s.fg.clone(),
            bg: s.bg.clone(),
            rules: s.rules.clone(),
            lines,
            age_ms: s.age_ms,
            scrollback: s.scrollback,
        })
    };
    let f = msg(full, lines);
    if f.len() <= MAX_GATEWAY_MESSAGE {
        return Some((f, None));
    }
    // each row's share of the frame, its JSON envelope (`[i,[[…,null,null,0]]],`) aside
    let share = (MAX_GATEWAY_MESSAGE - 1024) / s.lines.len().max(1) - 32;
    let plain = Screen {
        lines: s
            .lines
            .iter()
            .map(|runs| {
                let text: String = runs.iter().map(|r| r.text.as_str()).collect();
                match fit_json(&text, share) {
                    "" => Vec::new(),
                    t => vec![Run::plain(t)],
                }
            })
            .collect(),
        cols: s.cols,
        rows: s.rows,
        alt: s.alt,
        cursor: s.cursor,
        fg: s.fg.clone(),
        bg: s.bg.clone(),
        rules: s.rules.clone(),
        age_ms: s.age_ms,
        scrollback: s.scrollback,
    };
    // the client has it already (an unstyled screen went out before)
    if prev == Some(&plain) {
        return None;
    }
    let lines = plain
        .lines
        .iter()
        .enumerate()
        .map(|(i, l)| (i as u16, l.clone()))
        .collect();
    Some((msg(true, lines), Some(plain)))
}

/// The longest prefix of `text` whose JSON string escape takes at most
/// `budget` bytes.
fn fit_json(text: &str, budget: usize) -> &str {
    let mut used = 0;
    for (i, c) in text.char_indices() {
        used += match c {
            '"' | '\\' | '\n' | '\r' | '\t' | '\u{8}' | '\u{c}' => 2,
            c if (c as u32) < 0x20 => 6,
            c => c.len_utf8(),
        };
        if used > budget {
            return &text[..i];
        }
    }
    text
}

type Conn<T> = Channel<T>;

fn send_msg<T: Socket>(ch: &mut Conn<T>, msg: &ServerMsg) -> bool {
    send(ch, &frame(msg))
}

fn send<T: Socket>(ch: &mut Conn<T>, f: &str) -> bool {
    if f.len() > MAX_GATEWAY_MESSAGE {
        log::error!("remote: dropped a {} byte message", f.len());
        return true;
    }
    ch.send(f)
}

/// Send `msg` and close.
fn refuse<T: Socket>(mut ch: Conn<T>, msg: ServerMsg) {
    send_msg(&mut ch, &msg);
    ch.close();
}

/// Where a connection came from.
#[derive(Debug, Clone)]
pub(crate) struct Peer {
    pub via: Via,
    /// What history records: `IP:PORT`, or the relay's `host:port`.
    pub address: String,
    /// The address failed handshakes count against (none through a relay:
    /// every phone shares the relay's address there, and the relay limits
    /// `/connect` per phone address itself).
    pub ip: Option<IpAddr>,
}

impl<S: Source> Shared<S> {
    /// Append one history line (best effort).
    fn record(&self, device: Option<(&str, &str)>, peer: &Peer, start: SystemTime, reason: &str) {
        let entry = registry::Entry {
            device: device.map(|d| d.0.to_string()),
            name: device.map(|d| d.1.to_string()),
            via: peer.via,
            address: peer.address.clone(),
            start: registry::whole_secs(start),
            end: registry::whole_secs(SystemTime::now()),
            reason: reason.to_string(),
        };
        if let Err(e) = registry::append_history(&self.config.dir, &entry) {
            log::warn!("remote: cannot write history.jsonl: {e}");
        }
    }

    /// A handshake that did not authenticate: counted against the address
    /// (direct sockets) and recorded.
    fn failed(&self, peer: &Peer, start: SystemTime, reason: &str) {
        if let Some(ip) = peer.ip {
            self.failures.lock().unwrap().fail(
                ip,
                Instant::now(),
                self.config.failure_window,
                self.config.refusal,
            );
        }
        self.record(None, peer, start, reason);
    }
}

/// Drop the client's slot when its thread ends, and record the connection.
struct SlotGuard<'a, S: Source> {
    shared: &'a Shared<S>,
    id: u64,
    device: String,
    name: String,
    peer: Peer,
    since: SystemTime,
    reason: &'static str,
}

impl<S: Source> Drop for SlotGuard<'_, S> {
    fn drop(&mut self) {
        self.shared.hub.lock().unwrap().clients.remove(&self.id);
        // what its device held stays for FIT_LEASE, so a phone that comes
        // back in time finds its program as it left it. A stopped gateway
        // gives it back at once.
        if self.shared.stop.load(Ordering::Acquire) {
            let _ = sync_fits(self.shared, None);
        }
        write_status(self.shared);
        let _ = registry::touch(&self.shared.config.dir, &self.device, SystemTime::now());
        self.shared.record(
            Some((&self.device, &self.name)),
            &self.peer,
            self.since,
            self.reason,
        );
    }
}

/// When `opened` was, by the wall clock.
fn wall(opened: Instant) -> SystemTime {
    SystemTime::now()
        .checked_sub(opened.elapsed())
        .unwrap_or_else(SystemTime::now)
}

/// A socket accepted on the listening address.
fn client<S: Source>(
    shared: &Arc<Shared<S>>,
    stream: TcpStream,
    addr: SocketAddr,
    opened: Instant,
    busy: bool,
) {
    let cfg = &shared.config;
    let deadline = opened + cfg.handshake_deadline;
    let peer = Peer {
        via: Via::Lan,
        address: addr.to_string(),
        ip: Some(addr.ip()),
    };
    let _ = stream.set_nodelay(true);
    let remaining = deadline
        .saturating_duration_since(Instant::now())
        .max(Duration::from_millis(1));
    if stream.set_nonblocking(false).is_err()
        || stream.set_read_timeout(Some(remaining)).is_err()
        || stream.set_write_timeout(Some(WRITE_TIMEOUT)).is_err()
    {
        return;
    }
    let stream = transport::Timed::new(stream, deadline);
    let ws = match tungstenite::accept_with_config(stream, Some(client_ws_config())) {
        Ok(ws) => ws,
        Err(HandshakeError::Failure(e)) if peer_left(&e) => {
            log::debug!("remote: {addr}: closed before its upgrade");
            return;
        }
        Err(HandshakeError::Interrupted(_)) | Err(HandshakeError::Failure(_)) => {
            shared.failed(&peer, wall(opened), "handshake");
            return;
        }
    };
    connection(shared, ws, peer, opened, busy);
}

/// The upgrade failed because the peer closed, not because of what it sent or
/// how long it took: a phone dials several addresses at once and drops those
/// that lose, which is no failed handshake.
fn peer_left(e: &tungstenite::Error) -> bool {
    use tungstenite::error::ProtocolError;
    match e {
        tungstenite::Error::Protocol(ProtocolError::HandshakeIncomplete)
        | tungstenite::Error::ConnectionClosed => true,
        tungstenite::Error::Io(e) => matches!(
            e.kind(),
            ErrorKind::ConnectionReset
                | ErrorKind::ConnectionAborted
                | ErrorKind::BrokenPipe
                | ErrorKind::NotConnected
                | ErrorKind::UnexpectedEof
        ),
        _ => false,
    }
}

/// The WebSocket limits of a client connection (direct or through a relay)
/// until it authenticates: every frame within [`MAX_CLIENT_MESSAGE`]
/// (the handshake's are smaller still). An operate device's are raised
/// for `upload` chunks once it has ([`allow_uploads`]).
pub(crate) fn client_ws_config() -> WebSocketConfig {
    let max_frame = transport::max_client_frame(MAX_CLIENT_MESSAGE);
    WebSocketConfig::default()
        .max_frame_size(Some(max_frame))
        .max_message_size(Some(max_frame))
}

/// Raise an authenticated operate device's limits to an `upload` chunk's:
/// its frames and the messages they assemble ([`MAX_UPLOAD_MESSAGE`]).
/// Every other message is still held to [`MAX_CLIENT_MESSAGE`] in
/// [`session`] before it is parsed.
fn allow_uploads<T: Socket>(ch: &mut Conn<T>) {
    let max_frame = transport::max_client_frame(MAX_UPLOAD_MESSAGE);
    ch.ws.set_config(|c| {
        c.max_frame_size = Some(max_frame);
        c.max_message_size = Some(max_frame);
    });
    ch.set_limit(MAX_UPLOAD_MESSAGE);
}

/// One connection once its WebSocket is open (accepted here, or dialed at
/// the relay): the Noise handshake by `opened + handshake_deadline`,
/// `busy`, authentication, then the session.
pub(crate) fn connection<S: Source, T: Socket>(
    shared: &Arc<Shared<S>>,
    mut ws: WebSocket<T>,
    peer: Peer,
    opened: Instant,
    busy: bool,
) {
    let cfg = &shared.config;
    let deadline = opened + cfg.handshake_deadline;
    let start = wall(opened);
    if ws.get_ref().set_read_timeout(Some(READ_SLICE)).is_err() {
        return;
    }
    let hello = serde_json::to_vec(&GatewayHello {
        v: VERSION,
        host: cfg.host.clone(),
        os: cfg.os.clone(),
        version: cfg.version.clone(),
    })
    .unwrap_or_default();
    let first = match transport::first_message(&mut ws, deadline) {
        Err((_, true)) => {
            log::debug!("remote: {}: closed before its handshake", peer.address);
            return;
        }
        r => r.map_err(|(e, _)| e),
    };
    let answered =
        first.and_then(|m1| transport::respond_to(&mut ws, &m1, &shared.key, &hello, deadline));
    let (noise, payload) = match answered {
        Ok(r) => {
            ws.get_mut().end_deadline();
            r
        }
        Err(e) => {
            log::info!("remote: {}: {e}", peer.address);
            shared.failed(&peer, start, "handshake");
            let _ = ws.close(None);
            let _ = ws.flush();
            return;
        }
    };
    // only an authenticated operate device may send more (`allow_uploads`)
    let ch = Channel::new(ws, noise, MAX_CLIENT_MESSAGE);
    // a session's hello says when its connection object was made
    let started = serde_json::from_slice::<ClientHello>(&payload)
        .ok()
        .filter(|h| h.role.is_none())
        .and_then(|h| h.started);
    if busy && !shared.displace(&ch.remote_static(), started) {
        refuse(
            ch,
            ServerMsg::error(ErrorCode::Busy, "too many connections"),
        );
        shared.record(None, &peer, start, "busy");
        return;
    }
    let (device, mut ch, role) = match authenticate(shared, ch, &payload, &peer.address) {
        Ok(r) => r,
        Err(reason) => {
            shared.failed(&peer, start, reason);
            return;
        }
    };
    if role == Some(Role::Tunnel) {
        serve_tunnel(shared, ch, device, peer, start);
        return;
    }
    // a permission change ends the connection: a view device never uploads
    if device.permission == Permission::Operate {
        allow_uploads(&mut ch);
    }
    serve_device(shared, ch, device, peer, started);
}

/// The client's hello and key against the paired devices and pairing
/// secrets. `Err(reason)` after refusing the connection.
fn authenticate<S: Source, T: Socket>(
    shared: &Shared<S>,
    ch: Conn<T>,
    payload: &[u8],
    ip: &str,
) -> Result<(Device, Conn<T>, Option<Role>), &'static str> {
    let v = serde_json::from_slice::<serde_json::Value>(payload)
        .ok()
        .and_then(|v| v.get("v").and_then(serde_json::Value::as_u64));
    if v.is_some() && v != Some(u64::from(VERSION)) {
        refuse(
            ch,
            ServerMsg::error(
                ErrorCode::Version,
                format!("this gateway speaks protocol version {VERSION}"),
            ),
        );
        return Err("version");
    }
    let Ok(hello) = serde_json::from_slice::<ClientHello>(payload) else {
        refuse(ch, ServerMsg::error(ErrorCode::Auth, "malformed hello"));
        return Err("auth");
    };
    let key = ch.remote_static();
    // read now, not the watcher's copy: a device revoked or changed a
    // moment ago must not authenticate with what it had
    let devices = registry::devices(&shared.config.dir).unwrap_or_else(|e| {
        log::warn!("remote: {e}; refusing every device until it is fixed");
        Vec::new()
    });
    let paired = registry::find_device(&devices, &key).cloned();
    let device = match (paired, &hello.pair) {
        (Some(d), _) => Some(d),
        (None, Some(secret)) => {
            match registry::pair_device(
                &shared.config.dir,
                secret,
                &hello.name,
                &hello.platform,
                &key,
                SystemTime::now(),
            ) {
                Ok(Some(d)) => {
                    log::info!(
                        "remote: {ip}: paired {:?} ({}) as {} with {:?}",
                        d.name,
                        d.platform,
                        d.id,
                        d.permission
                    );
                    reload_devices(shared);
                    Some(d)
                }
                Ok(None) => None,
                Err(e) => {
                    log::warn!("remote: pairing: {e}");
                    None
                }
            }
        }
        (None, None) => None,
    };
    let Some(device) = device else {
        log::info!("remote: {ip}: refused an unpaired key");
        refuse(
            ch,
            ServerMsg::error(ErrorCode::Auth, "this device is not paired"),
        );
        return Err("auth");
    };
    Ok((device, ch, hello.role))
}

/// An authenticated tunnel connection ([`crate::tunnel`]): only an
/// `operate` device's (a view device could reach a local server's admin
/// page), held in the hub so a revoke or permission change ends it, and
/// recorded in the history.
fn serve_tunnel<S: Source, T: Socket>(
    shared: &Shared<S>,
    mut ch: Conn<T>,
    device: Device,
    peer: Peer,
    start: SystemTime,
) {
    if device.permission != Permission::Operate {
        refuse(
            ch,
            ServerMsg::error(ErrorCode::Forbidden, "a view-only device has no tunnel"),
        );
        shared.record(Some((&device.id, &device.name)), &peer, start, "forbidden");
        return;
    }
    let max_frame = transport::max_client_frame(crate::tunnel::MAX_FRAME);
    ch.ws.set_config(|c| {
        c.max_frame_size = Some(max_frame);
        c.max_message_size = Some(max_frame);
    });
    ch.set_limit(crate::tunnel::MAX_FRAME);
    let id = shared.next_client.fetch_add(1, Ordering::Relaxed);
    let end = Arc::new(AtomicU8::new(LIVE));
    let seen = Arc::new(Heard::new());
    shared.hub.lock().unwrap().tunnels.insert(
        id,
        TunnelSlot {
            key: ch.remote_static(),
            permission: device.permission,
            end: end.clone(),
            seen: seen.clone(),
        },
    );
    log::info!(
        "remote: {:?} ({}) opened a tunnel via {}",
        device.name,
        device.id,
        peer.via.as_str()
    );
    let reason = crate::tunnel::serve(
        &mut ch,
        &end,
        shared.config.idle_timeout,
        || seen.mark(),
        crate::tunnel::connect_local,
    );
    shared.hub.lock().unwrap().tunnels.remove(&id);
    ch.close();
    log::info!(
        "remote: {:?} ({}) closed its tunnel: {reason}",
        device.name,
        device.id
    );
    shared.record(
        Some((&device.id, &device.name)),
        &peer,
        start,
        // ended from outside: why, as the history names it for a session
        match end.load(Ordering::Acquire) {
            REVOKED => "revoked",
            PERMISSION => "permission",
            DISPLACED => "displaced",
            LIVE => reason,
            _ => "too_slow",
        },
    );
}

fn serve_device<S: Source, T: Socket>(
    shared: &Arc<Shared<S>>,
    mut ch: Conn<T>,
    device: Device,
    peer: Peer,
    started: Option<u64>,
) {
    let cfg = &shared.config;
    let now = SystemTime::now();
    // an object the app left behind (a reload) once a newer one is in
    if shared
        .hub
        .lock()
        .unwrap()
        .superseded(&ch.remote_static(), started)
    {
        refuse(
            ch,
            ServerMsg::error(
                ErrorCode::Busy,
                "a newer connection from this device is open",
            ),
        );
        shared.record(Some((&device.id, &device.name)), &peer, now, "replaced");
        return;
    }
    let _ = registry::touch(&cfg.dir, &device.id, now);
    let theme = shared.source.theme();
    if !send_msg(
        &mut ch,
        &ServerMsg::Welcome {
            v: VERSION,
            host: cfg.host.clone(),
            os: cfg.os.clone(),
            version: cfg.version.clone(),
            device: device.id.clone(),
            permission: device.permission,
            features: FEATURES
                .iter()
                .copied()
                // only where the computer allows shells while Rift is closed
                .chain(shared.source.can_start().then_some("start"))
                .chain(theme.is_some().then_some("theme"))
                .chain(shared.source.has_ai_limits().then_some("ai-limits"))
                .chain(shared.source.can_stream().then_some("stream"))
                .chain(shared.source.can_stream().then_some("tall"))
                .map(String::from)
                .collect(),
            theme,
            addresses: shared
                .addresses()
                .iter()
                .take(MAX_WELCOME_ADDRESSES)
                .map(SocketAddr::to_string)
                .collect(),
        },
    ) {
        shared.record(Some((&device.id, &device.name)), &peer, now, "error");
        return;
    }
    let id = shared.next_client.fetch_add(1, Ordering::Relaxed);
    let (tx, rx) = sync_channel(CLIENT_QUEUE);
    let end = Arc::new(AtomicU8::new(LIVE));
    let seen = Arc::new(Heard::new());
    let closing = Arc::new(AtomicBool::new(false));
    {
        let mut hub = shared.hub.lock().unwrap();
        // connected after the announcement: it owes one too
        closing.store(shared.closing.lock().unwrap().is_some(), Ordering::Release);
        // the device's sessions made no later end (one that came in since the check above)
        hub.replace(&ch.remote_static(), started);
        // and a newer one that came in since then ends this one: the check
        // above and this insert are two locks apart
        if hub.superseded(&ch.remote_static(), started) {
            end.store(DISPLACED, Ordering::Release);
        }
        hub.clients.insert(
            id,
            Slot {
                tx,
                listed: false,
                pane: None,
                refused: None,
                visible: true,
                screen: ScreenMode::Off,
                out: ScreenOut::default(),
                end: end.clone(),
                closing: closing.clone(),
                seen: seen.clone(),
                key: ch.remote_static(),
                device: device.id.clone(),
                name: device.name.clone(),
                chose: false,
                permission: device.permission,
                since: now,
                via: peer.via,
                started,
                views: Vec::new(),
            },
        );
    }
    let via = peer.via;
    let mut slot = SlotGuard {
        shared,
        id,
        device: device.id.clone(),
        name: device.name.clone(),
        peer,
        since: now,
        reason: "error",
    };
    write_status(shared);
    log::info!(
        "remote: {:?} ({}) connected via {}",
        device.name,
        device.id,
        via.as_str()
    );
    slot.reason = session(shared, id, ch, &device, &rx, &end, via);
    log::info!(
        "remote: {:?} ({}) disconnected: {}",
        device.name,
        device.id,
        slot.reason
    );
}

/// An authenticated client's loop: its first topology, then queued frames
/// out, requests in (to its [`Worker`], what needs the source), pings. It
/// never calls the source itself. Returns why it ended (a history reason).
fn session<S: Source, T: Socket>(
    shared: &Arc<Shared<S>>,
    id: u64,
    mut ch: Conn<T>,
    device: &Device,
    rx: &Receiver<Arc<str>>,
    end: &Arc<AtomicU8>,
    via: Via,
) -> &'static str {
    let cfg = &shared.config;
    // when this client was last heard from, for [`alert`], and whether it
    // owes a `closing`
    let (seen, closing) = shared
        .hub
        .lock()
        .unwrap()
        .clients
        .get(&id)
        .map(|c| (c.seen.clone(), c.closing.clone()))
        .unwrap_or_else(|| (Arc::new(Heard::new()), Arc::new(AtomicBool::new(false))));
    let closing = &*closing;
    let mut streams = Rate::new(crate::STREAM_RATE);
    // the pane this connection follows as a byte stream (feature `stream`)
    let mut streaming: Option<Streaming> = None;
    // the read's wait, shortened while this client's pane is kicked (see `HOT_READ_SLICE`)
    let mut slice = READ_SLICE;
    let mut worker = match Worker::start(shared, id, device, end) {
        Ok(w) => w,
        Err(e) => {
            log::warn!("remote: cannot start a worker thread: {e}");
            ch.close();
            return "error";
        }
    };
    // the first message after `welcome`: the present topology, or the last one
    // known while the source does not answer (the present one then follows
    // when it differs)
    let begun = Instant::now();
    while end.load(Ordering::Acquire) == LIVE && !shared.stop.load(Ordering::Acquire) {
        let topology = {
            let mut hub = shared.hub.lock().unwrap();
            let due = worker.ended > 0 || begun.elapsed() >= SOURCE_WAIT;
            let known = hub.topology.clone().filter(|_| due);
            if let (Some(_), Some(c)) = (&known, hub.clients.get_mut(&id)) {
                c.listed = true;
            }
            known
        };
        if let Some(f) = topology {
            if !send(&mut ch, &f) {
                return "error";
            }
            break;
        }
        if worker.answer(&mut ch, rx, READ_SLICE).is_err() {
            break;
        }
    }
    // the phone's last sign of life: through a relay WebSocket pongs come
    // from the relay, so only Noise messages count (the app pings in them)
    let mut heard = Instant::now();
    let mut pinged = Instant::now();
    loop {
        match end.load(Ordering::Acquire) {
            LIVE => {}
            REVOKED => {
                log::info!("remote: {:?} ({}) revoked", device.name, device.id);
                refuse(
                    ch,
                    ServerMsg::error(ErrorCode::Auth, "this device was revoked"),
                );
                return "revoked";
            }
            DISPLACED => {
                log::info!("remote: {:?} ({}) reconnected", device.name, device.id);
                ch.close();
                return "displaced";
            }
            PERMISSION => {
                // the next handshake carries the new permission
                log::info!(
                    "remote: {:?} ({}) permission changed; reconnect",
                    device.name,
                    device.id
                );
                ch.close();
                return "permission";
            }
            _ => {
                ch.close();
                return "too_slow";
            }
        }
        if shared.stop.load(Ordering::Acquire) {
            // a `closing` announced just before the stop still goes out
            send_closing(shared, &mut ch, closing);
            ch.close();
            return "stopped";
        }
        match worker.answer(&mut ch, rx, Duration::ZERO) {
            Ok(()) => {}
            Err(Failed::Socket) => return "error",
            Err(Failed::Worker) => {
                // it also ends with the connection: the next turn says why
                if end.load(Ordering::Acquire) != LIVE || shared.stop.load(Ordering::Acquire) {
                    continue;
                }
                log::error!("remote: the worker of client {id} died");
                ch.close();
                return "error";
            }
        }
        if !flush_queue(rx, &mut ch) {
            return "error";
        }
        if !send_closing(shared, &mut ch, closing) {
            return "error";
        }
        if !flush_screen(shared, id, rx, &mut ch) {
            return "error";
        }
        if !flush_stream(shared, &mut streaming, &mut ch) {
            return "error";
        }
        if heard.elapsed() >= cfg.idle_timeout {
            log::info!("remote: client {id} silent, dropped");
            ch.close();
            return "idle";
        }
        if pinged.elapsed() >= cfg.ping_interval {
            pinged = Instant::now();
            if ch.ws.send(Message::Ping(Vec::new().into())).is_err() {
                return "error";
            }
        }
        // enough waits for the source: the client is not read, so it is not
        // silent either
        if worker.waiting() >= WORK_QUEUE {
            heard = Instant::now();
            seen.mark();
            if matches!(
                worker.answer(&mut ch, rx, HOT_READ_SLICE),
                Err(Failed::Socket)
            ) {
                return "error";
            }
            continue;
        }
        let want = if worker.waiting() > 0 || pane_kicked(shared, id) {
            HOT_READ_SLICE
        } else if streaming.is_some() {
            STREAM_READ_SLICE.min(cfg.read_slice)
        } else {
            cfg.read_slice
        };
        if want != slice && ch.ws.get_ref().set_read_timeout(Some(want)).is_ok() {
            slice = want;
        }
        let text = match ch.recv() {
            Recv::Idle => continue,
            Recv::Alive => {
                if via == Via::Lan {
                    heard = Instant::now();
                    seen.mark();
                }
                continue;
            }
            Recv::Partial => {
                heard = Instant::now();
                seen.mark();
                continue;
            }
            Recv::Closed => return "closed",
            Recv::TooLarge => {
                refuse(
                    ch,
                    ServerMsg::error(ErrorCode::TooLarge, "message too large"),
                );
                return "too_large";
            }
            Recv::Violation(why) => {
                refuse(ch, ServerMsg::error(ErrorCode::BadRequest, why));
                return "bad_request";
            }
            // a gateway's channel never takes stream frames
            Recv::Stream(_) => {
                refuse(
                    ch,
                    ServerMsg::error(ErrorCode::BadRequest, "bad chunk flag"),
                );
                return "bad_request";
            }
            Recv::Msg(m) => m,
        };
        heard = Instant::now();
        seen.mark();
        // only an `upload` chunk, a `paste` or a `say` may pass MAX_CLIENT_MESSAGE,
        // told by its type alone before the message is built (`MsgType`
        // skips the rest without keeping any of it)
        if text.len() > MAX_CLIENT_MESSAGE
            && !serde_json::from_slice::<MsgType>(&text)
                .is_ok_and(|m| matches!(m.t, "upload" | "paste" | "say"))
        {
            refuse(
                ch,
                ServerMsg::error(ErrorCode::TooLarge, "message too large"),
            );
            return "too_large";
        }
        let msg = serde_json::from_slice::<ClientMsg>(&text);
        if text.len() > MAX_CLIENT_MESSAGE
            && !matches!(
                msg,
                Ok(ClientMsg::Upload { .. } | ClientMsg::Paste { .. } | ClientMsg::Say { .. })
            )
        {
            refuse(
                ch,
                ServerMsg::error(ErrorCode::TooLarge, "message too large"),
            );
            return "too_large";
        }
        let reply = match msg {
            Err(e) => Some(ServerMsg::error(ErrorCode::BadRequest, e.to_string())),
            Ok(ClientMsg::Ping { n }) => Some(ServerMsg::Pong { n }),
            Ok(ClientMsg::Visible { on }) => {
                if let Some(c) = shared.hub.lock().unwrap().clients.get_mut(&id) {
                    c.visible = on;
                }
                None
            }
            Ok(ClientMsg::Stream { pane, after }) => {
                if !streams.allow(Instant::now()) {
                    Some(ServerMsg::error(
                        ErrorCode::Rate,
                        "too many requests; slow down",
                    ))
                } else {
                    // a new stream replaces the old one, which ends
                    if let Some(old) = streaming.take()
                        && !send_msg(
                            &mut ch,
                            &ServerMsg::StreamEnd {
                                pane: old.pane,
                                reason: StreamEndReason::Stopped,
                            },
                        )
                    {
                        return "error";
                    }
                    match pane {
                        None => None,
                        Some(pane) => {
                            streaming = Some(open_stream(
                                shared,
                                &device.id,
                                pane,
                                after,
                                Some(worker.so_far()),
                            ));
                            None
                        }
                    }
                }
            }
            Ok(ClientMsg::Push {
                token,
                ntfy,
                long_ms,
                show_command,
                failures_only,
                ai_limits,
            }) => set_push(
                shared,
                device,
                registry::PushReg {
                    token,
                    ntfy,
                    long_ms,
                    show_command,
                    failures_only,
                    ai_limits,
                },
            ),
            Ok(ClientMsg::Notify { pane, off: true }) => {
                shared
                    .watches
                    .lock()
                    .unwrap()
                    .take(&device.id, pane, Instant::now());
                None
            }
            Ok(ClientMsg::Notify { pane, off: false }) => {
                if shared
                    .watches
                    .lock()
                    .unwrap()
                    .add(&device.id, pane, Instant::now())
                {
                    None
                } else {
                    Some(ServerMsg::error(
                        ErrorCode::BadRequest,
                        "waiting on too many panes",
                    ))
                }
            }
            Ok(ClientMsg::Forget) => {
                match registry::forget(&cfg.dir, &device.id) {
                    Ok(_) => log::info!("remote: {:?} ({}) forgot itself", device.name, device.id),
                    Err(e) => log::warn!("remote: forget {}: {e}", device.id),
                }
                reload_devices(shared);
                ch.close();
                return "forgotten";
            }
            // the source's: in order, by the worker
            Ok(msg) => {
                let idle = worker.waiting() == 0;
                worker.hand(Some(msg));
                // with others before it its answer is not near: go on
                let wait = if idle { ANSWER_WAIT } else { Duration::ZERO };
                if matches!(worker.answer(&mut ch, rx, wait), Err(Failed::Socket)) {
                    return "error";
                }
                None
            }
        };
        if let Some(r) = reply
            && !(flush_queue(rx, &mut ch) && send(&mut ch, &fit_reply(&r)))
        {
            return "error";
        }
    }
}

/// One request for a connection's worker.
struct Job {
    /// `None`: read the topology (the first job of every connection).
    msg: Option<ClientMsg>,
    /// When it was handed over ([`MAX_REQUEST_WAIT`]).
    at: Instant,
}

/// What a worker tells its connection.
struct Done {
    /// The answer to send, if any.
    reply: Option<Arc<str>>,
    /// A job ended (not when an upload ran out of time between jobs).
    ended: bool,
    /// The input this refuses, for what follows it ([`Lost`]).
    lost: Option<LostInput>,
}

/// The panes that take no input of this connection for now, because one was
/// not answered ([`crate::INPUT_REFUSED_FOR`]), each with when its last
/// refusal went out (`None`: not yet).
#[derive(Default)]
struct Lost(Mutex<HashMap<LostInput, Option<Instant>>>);

/// A pane, and whether only typed parts of a line are held there: after one
/// refused for its rate, a whole command (`run`) may still go.
type LostInput = (u64, bool);

impl Lost {
    /// An input is refused.
    fn refuse(&self, input: LostInput) {
        let mut panes = self.0.lock().unwrap();
        // pane ids are the phone's: keep only those still held
        panes.retain(|_, told| told.is_none_or(|t| t.elapsed() < crate::INPUT_REFUSED_FOR));
        panes.insert(input, None);
    }

    /// Its refusal went out.
    fn told(&self, input: LostInput) {
        self.0.lock().unwrap().insert(input, Some(Instant::now()));
    }

    /// Whether an input to `pane` that arrived `at` may follow a lost one
    /// (`part`: it is typed, not a whole command).
    fn holds(&self, pane: u64, part: bool, at: Instant) -> bool {
        let panes = self.0.lock().unwrap();
        let holds = |parts_only| match panes.get(&(pane, parts_only)) {
            None => false,
            Some(None) => true,
            Some(Some(told)) => at < *told + crate::INPUT_REFUSED_FOR,
        };
        holds(false) || (part && holds(true))
    }
}

/// Jobs a worker has done, for a stream that waits for those before it.
#[derive(Default)]
struct Progress {
    ended: Mutex<u64>,
    wake: Condvar,
}

/// The jobs handed over before a `stream`.
struct Before {
    progress: Arc<Progress>,
    jobs: u64,
}

impl Before {
    /// Wait until they are done, `wait` at most.
    fn wait(&self, wait: Duration) {
        let ended = self.progress.ended.lock().unwrap();
        let _ = self
            .progress
            .wake
            .wait_timeout_while(ended, wait, |n| *n < self.jobs);
    }
}

/// Why [`Worker::answer`] failed.
enum Failed {
    Socket,
    /// The worker's thread is gone.
    Worker,
}

/// A connection's side of its worker: a thread that carries out, one after
/// another, the requests that need the [`Source`]. It is not waited for when
/// the connection ends: it finishes what a closed connection had sent, and
/// drops what one that was ended from outside had ([`work`]).
struct Worker {
    jobs: Sender<Job>,
    done: Receiver<Done>,
    progress: Arc<Progress>,
    lost: Arc<Lost>,
    /// Jobs handed over, and those the connection knows are done.
    handed: u64,
    ended: u64,
}

impl Worker {
    fn start<S: Source>(
        shared: &Arc<Shared<S>>,
        id: u64,
        device: &Device,
        end: &Arc<AtomicU8>,
    ) -> std::io::Result<Worker> {
        // the connection bounds what waits ([`WORK_QUEUE`])
        let (jobs, queue) = channel();
        let (tx, done) = channel();
        let progress = Arc::new(Progress::default());
        let lost = Arc::new(Lost::default());
        {
            let (shared, device, end) = (shared.clone(), device.clone(), end.clone());
            let (progress, lost) = (progress.clone(), lost.clone());
            std::thread::Builder::new()
                .name("remote-work".into())
                .spawn(move || {
                    let requests = Requests::new(&shared, id, &device);
                    work(requests, &end, &queue, &tx, &progress, &lost)
                })?;
        }
        let mut worker = Worker {
            jobs,
            done,
            progress,
            lost,
            handed: 0,
            ended: 0,
        };
        worker.hand(None);
        Ok(worker)
    }

    fn hand(&mut self, msg: Option<ClientMsg>) {
        self.handed += 1;
        // a worker that is gone is noticed by `answer`
        let _ = self.jobs.send(Job {
            msg,
            at: Instant::now(),
        });
    }

    /// Jobs not done yet.
    fn waiting(&self) -> usize {
        usize::try_from(self.handed - self.ended).unwrap_or(usize::MAX)
    }

    /// The requests handed over until now (the first job is none: it reads the
    /// topology, and changes nothing a stream shows).
    fn so_far(&self) -> Before {
        Before {
            progress: self.progress.clone(),
            jobs: if self.handed == 1 { 0 } else { self.handed },
        }
    }

    /// Send the answers that are ready, waiting up to `wait` for the first.
    /// What was queued meanwhile goes before each (`open` queues the topology
    /// with its new pane before its ack).
    fn answer<T: Socket>(
        &mut self,
        ch: &mut Conn<T>,
        rx: &Receiver<Arc<str>>,
        wait: Duration,
    ) -> Result<(), Failed> {
        let mut next = match self.done.recv_timeout(wait) {
            Ok(d) => d,
            Err(RecvTimeoutError::Timeout) => return Ok(()),
            Err(RecvTimeoutError::Disconnected) => return Err(Failed::Worker),
        };
        loop {
            self.ended += u64::from(next.ended);
            if let Some(f) = next.reply
                && !(flush_queue(rx, ch) && send(ch, &f))
            {
                return Err(Failed::Socket);
            }
            if let Some(pane) = next.lost {
                self.lost.told(pane);
            }
            next = match self.done.try_recv() {
                Ok(d) => d,
                Err(TryRecvError::Empty) => return Ok(()),
                Err(TryRecvError::Disconnected) => return Err(Failed::Worker),
            };
        }
    }
}

/// Send the frames queued for this connection. False when the socket failed.
fn flush_queue<T: Socket>(rx: &Receiver<Arc<str>>, ch: &mut Conn<T>) -> bool {
    rx.try_iter().all(|f| send(ch, &f))
}

/// A worker's thread. It ends with its connection: once `jobs` is empty when
/// that one closed, at once (dropping what waits) when it was ended from
/// outside or the gateway stopped.
fn work<S: Source>(
    mut requests: Requests<S>,
    end: &AtomicU8,
    jobs: &Receiver<Job>,
    done: &Sender<Done>,
    progress: &Progress,
    lost: &Lost,
) {
    let (shared, device) = (requests.shared, requests.device);
    loop {
        // also between chunks, so a trickle of them holds no memory past it
        if let Some(r) = requests.upload.expire(shared, Instant::now()) {
            let _ = done.send(Done {
                reply: Some(fit_reply(&r)),
                ended: false,
                lost: None,
            });
        }
        let job = if requests.upload.current.is_some() {
            match jobs.recv_timeout(READ_SLICE) {
                Ok(j) => j,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        } else {
            match jobs.recv() {
                Ok(j) => j,
                Err(_) => return,
            }
        };
        if end.load(Ordering::Acquire) != LIVE || shared.stop.load(Ordering::Acquire) {
            return;
        }
        // revoked since, also after its phone closed the connection (`end`
        // is then nobody's to set); a key paired again keeps its connections
        if !registered(shared, |d| d.key == device.key) {
            let _ = end.compare_exchange(LIVE, REVOKED, Ordering::AcqRel, Ordering::Acquire);
            return;
        }
        let mut lost_pane = None;
        let reply = match job.msg {
            None => {
                push_topology(shared);
                None
            }
            Some(msg) => {
                let pane = input_pane(&msg);
                let part = matches!(
                    msg,
                    ClientMsg::Keys { .. } | ClientMsg::Text { .. } | ClientMsg::Paste { .. }
                );
                let held = pane.is_some_and(|p| lost.holds(p, part, job.at));
                let reply = refusal(&msg, job.at, held).or_else(|| requests.handle(msg, job.at));
                if let Some(ServerMsg::Ack {
                    not_answering,
                    error,
                    ..
                }) = &reply
                    && (*not_answering || (part && *error == Some(ErrorCode::Rate)))
                {
                    lost_pane = pane.map(|p| (p, !not_answering));
                }
                reply
            }
        };
        if let Some(p) = lost_pane {
            lost.refuse(p);
        }
        *progress.ended.lock().unwrap() += 1;
        progress.wake.notify_all();
        // the connection may be gone; what it sent before is still done
        let _ = done.send(Done {
            reply: reply.map(|r| fit_reply(&r)),
            ended: true,
            lost: lost_pane,
        });
    }
}

/// The pane `msg` types or clicks into.
fn input_pane(msg: &ClientMsg) -> Option<u64> {
    match msg {
        ClientMsg::Run { pane, .. }
        | ClientMsg::Keys { pane, .. }
        | ClientMsg::Text { pane, .. }
        | ClientMsg::Paste { pane, .. }
        | ClientMsg::Mouse { pane, .. }
        | ClientMsg::Say { pane, .. }
        | ClientMsg::Attach { pane, .. } => Some(*pane),
        _ => None,
    }
}

/// The refusal of a request that waited behind others for longer than
/// [`MAX_REQUEST_WAIT`], or of an input that may follow a lost one (`held`,
/// [`Lost`]). Not of one without an answer of its own, nor of an upload's
/// chunk (it has a deadline, and one missing breaks the rest), nor of a size
/// given back (the pane would keep the phone's).
fn refusal(msg: &ClientMsg, at: Instant, held: bool) -> Option<ServerMsg> {
    let id = match msg {
        ClientMsg::Run { id, .. }
        | ClientMsg::Keys { id, .. }
        | ClientMsg::Text { id, .. }
        | ClientMsg::Paste { id, .. }
        | ClientMsg::Mouse { id, .. }
        | ClientMsg::Say { id, .. }
        | ClientMsg::Fit {
            id, cols: Some(_), ..
        }
        | ClientMsg::Tall { id, .. }
        | ClientMsg::Output { id, .. }
        | ClientMsg::History { id, .. }
        | ClientMsg::Dirs { id, .. }
        | ClientMsg::Branches { id, .. }
        | ClientMsg::Changes { id, .. }
        | ClientMsg::Diff { id, .. }
        | ClientMsg::Complete { id, .. }
        | ClientMsg::Chip { id, .. }
        | ClientMsg::Usage { id }
        | ClientMsg::AiLimits { id }
        | ClientMsg::ResetElapsed { id, .. }
        | ClientMsg::Open { id, .. }
        | ClientMsg::Close { id, .. }
        | ClientMsg::Restart { id, .. }
        | ClientMsg::Move { id, .. }
        | ClientMsg::Start { id }
        | ClientMsg::Scroll { id, .. }
        | ClientMsg::PageAhead { id, .. }
        | ClientMsg::PageSeek { id, .. }
        | ClientMsg::Attach { id, .. }
        | ClientMsg::Drop { id, .. } => id,
        ClientMsg::Upload { .. }
        | ClientMsg::Fit { cols: None, .. }
        | ClientMsg::Subscribe { .. }
        | ClientMsg::Unsubscribe
        | ClientMsg::Older { .. }
        | ClientMsg::Screen { .. }
        | ClientMsg::Stream { .. }
        | ClientMsg::Visible { .. }
        | ClientMsg::Take { .. }
        | ClientMsg::View { .. }
        | ClientMsg::Unview { .. }
        | ClientMsg::Push { .. }
        | ClientMsg::Notify { .. }
        | ClientMsg::Ping { .. }
        | ClientMsg::Forget => return None,
    };
    // an id too long is refused by its request, not echoed
    ((held || at.elapsed() > MAX_REQUEST_WAIT) && id.chars().count() <= MAX_REQUEST_ID)
        .then(|| ServerMsg::ack_not_answering(id.clone()))
}

/// The requests of one connection that need the source, and their limits.
struct Requests<'a, S> {
    shared: &'a Shared<S>,
    id: u64,
    device: &'a Device,
    runs: Rate,
    /// `keys` and `text`
    keys: Rate,
    fits: Rate,
    takes: Rate,
    talls: Rate,
    views: Rate,
    opens: Rate,
    moves: Rate,
    outputs: Rate,
    histories: Rate,
    scrolls: Rate,
    page_rate: Rate,
    uploads: Rate,
    upload: Uploads<'a>,
}

impl<'a, S: Source> Requests<'a, S> {
    fn new(shared: &'a Shared<S>, id: u64, device: &'a Device) -> Self {
        Requests {
            shared,
            id,
            device,
            runs: Rate::new(RUN_RATE),
            keys: Rate::new(KEYS_RATE),
            fits: Rate::new(FIT_RATE),
            takes: Rate::new(FIT_RATE),
            talls: Rate::new(FIT_RATE),
            views: Rate::new(FIT_RATE),
            opens: Rate::new(OPEN_RATE),
            moves: Rate::new(FIT_RATE),
            outputs: Rate::new(OUTPUT_RATE),
            histories: Rate::new(crate::HISTORY_RATE),
            scrolls: Rate::new(crate::SCROLL_RATE),
            page_rate: Rate::new(crate::PAGE_RATE),
            uploads: Rate::new(UPLOAD_RATE),
            upload: Uploads::default(),
        }
    }

    /// Carry `msg` out, which arrived `at`: its answer, if it has one.
    fn handle(&mut self, msg: ClientMsg, at: Instant) -> Option<ServerMsg> {
        let Requests {
            shared,
            id,
            device,
            runs,
            keys,
            fits,
            takes,
            talls,
            views,
            opens,
            moves,
            outputs,
            histories,
            scrolls,
            page_rate,
            uploads,
            upload,
        } = self;
        let (shared, id, device) = (*shared, *id, *device);
        match msg {
            ClientMsg::Unsubscribe => {
                if let Some(c) = shared.hub.lock().unwrap().clients.get_mut(&id) {
                    c.follow(None);
                }
                let _ = sync_fits(shared, None);
                None
            }
            ClientMsg::Subscribe { pane, after } => {
                let reply = subscribe(shared, id, pane, after);
                let _ = sync_fits(shared, None);
                reply
            }
            ClientMsg::Screen { pane, mode } => set_screen(shared, id, pane, mode),
            ClientMsg::Take { pane } => take(shared, device, takes, at, pane),
            ClientMsg::View { pane, cols, rows } => {
                want_view(shared, device, id, views, at, pane, cols, rows)
            }
            ClientMsg::Unview { pane } => {
                drop_view(shared, device, id, pane);
                None
            }
            ClientMsg::Say {
                id: rid,
                pane,
                text,
            } => Some(say(shared, device, keys, at, rid, pane, &text)),
            ClientMsg::Tall { id: rid, pane, on } => {
                Some(tall_request(shared, device, talls, rid, pane, on))
            }
            ClientMsg::Output {
                id: rid,
                pane,
                block,
                from,
                limit,
            } => Some(output(shared, outputs, rid, pane, block, from, limit)),
            ClientMsg::History {
                id: rid,
                pane,
                epoch,
                from,
                to,
            } => Some(history(shared, histories, rid, pane, epoch, from, to)),
            ClientMsg::Dirs {
                id: rid,
                pane,
                path: None,
            } => Some(menu(shared, outputs, rid, pane, MenuKind::Dirs)),
            ClientMsg::Dirs {
                id: rid,
                pane,
                path: Some(path),
            } => Some(dirs_at(shared, device, outputs, rid, pane, &path)),
            ClientMsg::Branches { id: rid, pane } => {
                Some(menu(shared, outputs, rid, pane, MenuKind::Branches))
            }
            ClientMsg::Changes { id: rid, pane } => {
                Some(menu(shared, outputs, rid, pane, MenuKind::Changes))
            }
            ClientMsg::Chip {
                id: rid,
                pane,
                kind,
            } => Some(chip(shared, outputs, rid, pane, kind)),
            ClientMsg::Usage { id: rid } => Some(usage(shared, outputs, rid)),
            ClientMsg::AiLimits { id: rid } => Some(ai_limits(shared, outputs, rid)),
            ClientMsg::ResetElapsed { id: rid, pane } => {
                Some(reset_elapsed(shared, device, opens, rid, pane))
            }
            ClientMsg::Diff {
                id: rid,
                pane,
                path,
                staged,
            } => Some(diff(shared, device, outputs, rid, pane, path, staged)),
            ClientMsg::Complete {
                id: rid,
                pane,
                line,
                cursor,
            } => Some(complete(shared, device, outputs, rid, pane, line, cursor)),
            ClientMsg::Older { pane, before } => Some(older(shared, pane, before)),
            ClientMsg::Run {
                id: rid,
                pane,
                command,
            } => Some(input(shared, device, runs, at, rid, pane, || {
                check_command(&command).map(|()| Input::Command(command.clone()))
            })),
            ClientMsg::Keys {
                id: rid,
                pane,
                keys: names,
            } => Some(input(shared, device, keys, at, rid, pane, || {
                parse_keys(&names).map(Input::Keys)
            })),
            ClientMsg::Text {
                id: rid,
                pane,
                text,
            } => Some(input(shared, device, keys, at, rid, pane, || {
                check_text(&text).map(|()| Input::Text(text.clone()))
            })),
            ClientMsg::Paste {
                id: rid,
                pane,
                text,
            } => Some(input(shared, device, keys, at, rid, pane, || {
                check_paste(&text).map(|()| Input::Paste(text.clone()))
            })),
            ClientMsg::Mouse {
                id: rid,
                pane,
                col,
                row,
            } => Some(input(shared, device, keys, at, rid, pane, || {
                Ok(Input::Mouse { col, row })
            })),
            ClientMsg::Fit {
                id: rid,
                pane,
                cols,
                rows,
            } => Some(fit(shared, device, id, fits, rid, pane, cols, rows)),
            ClientMsg::Open {
                id: rid,
                pane,
                kind,
                cwd,
            } => Some(open(shared, device, opens, rid, pane, kind, cwd.as_deref())),
            ClientMsg::Close {
                id: rid,
                pane,
                kind,
            } => Some(ends(shared, device, opens, rid, pane, || {
                shared.source.close(pane, &device.name, kind)
            })),
            ClientMsg::Restart { id: rid, pane } => {
                Some(ends(shared, device, opens, rid, pane, || {
                    shared.source.restart(pane, &device.name)
                }))
            }
            ClientMsg::Move {
                id: rid,
                pane,
                kind,
                to,
            } => Some(move_to(shared, device, moves, rid, pane, kind, to)),
            ClientMsg::Start { id: rid } => Some(start(shared, device, opens, rid)),
            ClientMsg::Scroll {
                id: rid,
                pane,
                lines,
            } => Some(scroll(shared, device, scrolls, rid, pane, lines)),
            ClientMsg::PageAhead {
                id: rid,
                pane,
                epoch,
                dir,
                rows,
            } => Some(page_request(
                shared,
                device,
                page_rate,
                StitchJob {
                    client: id,
                    pane,
                    device: device.id.clone(),
                    epoch,
                    kind: StitchKind::Ahead { dir, rows },
                    operate: false,
                },
                rid,
            )),
            ClientMsg::PageSeek {
                id: rid,
                pane,
                epoch,
                at,
            } => Some(page_request(
                shared,
                device,
                page_rate,
                StitchJob {
                    client: id,
                    pane,
                    device: device.id.clone(),
                    epoch,
                    kind: StitchKind::Seek { at },
                    operate: false,
                },
                rid,
            )),
            ClientMsg::Upload {
                id: rid,
                pane,
                size,
                offset,
                data,
                ext,
                hold,
            } => upload.chunk(
                shared,
                device,
                uploads,
                Chunk {
                    rid,
                    pane,
                    size,
                    offset,
                    data,
                    ext,
                    hold,
                },
            ),
            ClientMsg::Attach {
                id: rid,
                pane,
                file,
            } => Some(attach(shared, device, keys, at, rid, pane, &file)),
            ClientMsg::Drop { id: rid, file } => {
                Some(drop_held(shared, device, keys, at, rid, &file))
            }
            // answered by the connection itself ([`session`])
            ClientMsg::Stream { .. }
            | ClientMsg::Visible { .. }
            | ClientMsg::Push { .. }
            | ClientMsg::Notify { .. }
            | ClientMsg::Ping { .. }
            | ClientMsg::Forget => None,
        }
    }
}

/// How long a connection that follows a byte stream waits on its socket at
/// most: its frames go out within this of being gathered.
const STREAM_READ_SLICE: Duration = Duration::from_millis(4);
/// How long a stream's pump waits for the pane between checks that its
/// connection still wants it.
const STREAM_PUMP_WAIT: Duration = Duration::from_millis(100);

/// What a stream's pump hands its connection, in order.
enum StreamOut {
    Json(Arc<str>),
    /// A stream frame's plaintext and the live bytes in it (counted while
    /// unsent: [`crate::STREAM_LAG_BYTES`]).
    Frame(Vec<u8>, usize),
}

/// The byte stream one connection follows (feature `stream`): a pump
/// thread reads the pane's [`crate::StreamFeed`], gathers live bytes for
/// [`crate::STREAM_COALESCE`] and queues frames the connection's loop
/// sends. Dropping it stops the pump.
struct Streaming {
    pane: u64,
    /// The connection's device id.
    device: String,
    rx: Receiver<StreamOut>,
    /// Live bytes queued and not sent yet.
    unsent: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    /// The pump gave up: more than [`crate::STREAM_LAG_BYTES`] unsent.
    lagged: Arc<AtomicBool>,
}

impl Drop for Streaming {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

/// Start following `pane`'s bytes, resuming after `after` when the pane
/// still holds what followed. It returns at once: the pump opens the pane,
/// after the requests in `before` (a `fit` applies first; [`SOURCE_WAIT`] at
/// most), and says why not (`stream_end`) when it cannot. Dropped meanwhile,
/// it sends nothing.
fn open_stream<S: Source>(
    shared: &Arc<Shared<S>>,
    device: &str,
    pane: u64,
    after: Option<u64>,
    before: Option<Before>,
) -> Streaming {
    // unbounded, but bounded in bytes: past STREAM_LAG_BYTES unsent the
    // pump stops (a repaint and the JSON between are bounded by the
    // pane's size)
    let (tx, rx) = channel();
    let unsent = Arc::new(AtomicUsize::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let lagged = Arc::new(AtomicBool::new(false));
    let pump = StreamPump {
        pane,
        device: device.to_string(),
        tx: tx.clone(),
        unsent: unsent.clone(),
        stop: stop.clone(),
        lagged: lagged.clone(),
    };
    let shared = shared.clone();
    let spawned = std::thread::Builder::new()
        .name("remote-stream".into())
        .spawn(move || {
            if let Some(b) = before {
                b.wait(SOURCE_WAIT);
            }
            if pump.stop.load(Ordering::Acquire) {
                return;
            }
            match feed_of(&shared, pane, &pump.device, after) {
                Ok(feed) => {
                    drop(shared);
                    pump.run(feed);
                }
                Err(reason) => {
                    pump.json(&ServerMsg::StreamEnd { pane, reason });
                }
            }
        });
    if spawned.is_err() {
        let end = ServerMsg::StreamEnd {
            pane,
            reason: StreamEndReason::Gone,
        };
        let _ = tx.send(StreamOut::Json(frame(&end)));
    }
    Streaming {
        pane,
        device: device.to_string(),
        rx,
        unsent,
        stop,
        lagged,
    }
}

/// The source's bytes of `pane`, or why there are none.
fn feed_of<S: Source>(
    shared: &Shared<S>,
    pane: u64,
    device: &str,
    after: Option<u64>,
) -> Result<Box<dyn crate::StreamFeed>, StreamEndReason> {
    if !shared.source.can_stream() {
        return Err(StreamEndReason::Denied);
    }
    shared
        .source
        .stream_for(pane, device, after)
        .map_err(|e| match e {
            SourceError::NoPane => StreamEndReason::Gone,
            SourceError::Unavailable(why) => {
                log::info!("remote: stream of pane {pane} refused: {why}");
                StreamEndReason::Denied
            }
        })
}

struct StreamPump {
    pane: u64,
    /// The connection's device id ([`crate::StreamEvent::Owner`]).
    device: String,
    tx: Sender<StreamOut>,
    unsent: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    lagged: Arc<AtomicBool>,
}

impl StreamPump {
    fn run(mut self, mut feed: Box<dyn crate::StreamFeed>) {
        use crate::StreamEvent;
        // live bytes gathered: their first offset, them, and when they go
        // (the pane quiet for STREAM_QUIET, or STREAM_COALESCE at the latest)
        let mut gathered: Option<(u64, Vec<u8>, Instant)> = None;
        let due = |g: &(u64, Vec<u8>, Instant), last: Instant| g.2.min(last + crate::STREAM_QUIET);
        let mut last = Instant::now();
        loop {
            if self.stop.load(Ordering::Acquire) {
                return;
            }
            let wait = gathered.as_ref().map_or(STREAM_PUMP_WAIT, |g| {
                due(g, last).saturating_duration_since(Instant::now())
            });
            let ok = match feed.next(wait) {
                StreamEvent::Start {
                    seq,
                    cols,
                    rows,
                    resume,
                    ambiguous_wide,
                    scrollback,
                    repaint,
                } => {
                    let mut ok = self.json(&ServerMsg::StreamStart {
                        pane: self.pane,
                        seq,
                        cols,
                        rows,
                        resume,
                        ambiguous_wide,
                        scrollback,
                    });
                    for (i, chunk) in repaint.chunks(STREAM_FRAME_BYTES).enumerate() {
                        let at = (i * STREAM_FRAME_BYTES) as u64;
                        let f = stream_frame(StreamKind::Repaint, self.pane, at, chunk);
                        ok &= self.tx.send(StreamOut::Frame(f, 0)).is_ok();
                    }
                    ok
                }
                StreamEvent::Bytes { seq, data } => {
                    let joins = gathered
                        .as_ref()
                        .is_some_and(|g| g.0.checked_add(g.1.len() as u64) == Some(seq));
                    if !joins && !self.flush(&mut gathered) {
                        return;
                    }
                    last = Instant::now();
                    match &mut gathered {
                        Some(g) => g.1.extend_from_slice(&data),
                        None => {
                            gathered = Some((seq, data, last + crate::STREAM_COALESCE));
                        }
                    }
                    true
                }
                StreamEvent::Resize { seq, cols, rows } => {
                    self.flush(&mut gathered)
                        && self.json(&ServerMsg::StreamResize {
                            pane: self.pane,
                            seq,
                            cols,
                            rows,
                        })
                }
                StreamEvent::Owner(owner) => {
                    let none = owner == crate::Owner::NoProgram;
                    let yours = none || owner == crate::Owner::Phone(self.device.clone());
                    self.flush(&mut gathered)
                        && self.json(&ServerMsg::Owner {
                            pane: self.pane,
                            yours,
                            none,
                        })
                }
                StreamEvent::End(reason) => {
                    if self.flush(&mut gathered) {
                        self.json(&ServerMsg::StreamEnd {
                            pane: self.pane,
                            reason,
                        });
                    }
                    return;
                }
                StreamEvent::Idle => true,
            };
            if !ok {
                return;
            }
            if gathered
                .as_ref()
                .is_some_and(|g| Instant::now() >= due(g, last))
                && !self.flush(&mut gathered)
            {
                return;
            }
        }
    }

    fn json(&self, msg: &ServerMsg) -> bool {
        self.tx.send(StreamOut::Json(frame(msg))).is_ok()
    }

    /// Queue what was gathered; false when the connection is gone or too
    /// far behind (then [`Streaming::lagged`] is set).
    fn flush(&mut self, gathered: &mut Option<(u64, Vec<u8>, Instant)>) -> bool {
        let Some((seq, data, _)) = gathered.take() else {
            return true;
        };
        // too far behind already: what would be queued is dropped with the
        // rest (the connection starts over fresh)
        if self.unsent.load(Ordering::Acquire) + data.len() > crate::STREAM_LAG_BYTES {
            self.lagged.store(true, Ordering::Release);
            return false;
        }
        for (i, chunk) in data.chunks(STREAM_FRAME_BYTES).enumerate() {
            let at = seq.saturating_add((i * STREAM_FRAME_BYTES) as u64);
            let f = stream_frame(StreamKind::Live, self.pane, at, chunk);
            self.unsent.fetch_add(chunk.len(), Ordering::AcqRel);
            if self.tx.send(StreamOut::Frame(f, chunk.len())).is_err() {
                return false;
            }
        }
        true
    }
}

/// Send what this connection's stream queued. A stream too far behind
/// drops its queue and starts over fresh (no resume); one that ended is
/// forgotten. False when a write failed.
fn flush_stream<S: Source, T: Socket>(
    shared: &Arc<Shared<S>>,
    streaming: &mut Option<Streaming>,
    ch: &mut Conn<T>,
) -> bool {
    let Some(s) = streaming.as_ref() else {
        return true;
    };
    if s.lagged.load(Ordering::Acquire) {
        let (pane, device) = (s.pane, s.device.clone());
        log::info!("remote: stream of pane {pane} fell behind; starting over");
        *streaming = Some(open_stream(shared, &device, pane, None, None));
    }
    let Some(s) = streaming.as_ref() else {
        return true;
    };
    loop {
        if s.lagged.load(Ordering::Acquire) {
            // what is still queued is stale: the next pass starts over
            return true;
        }
        match s.rx.try_recv() {
            Ok(StreamOut::Json(f)) => {
                if !send(ch, &f) {
                    return false;
                }
            }
            Ok(StreamOut::Frame(f, live)) => {
                let sent = ch.send_stream(&f);
                s.unsent.fetch_sub(live, Ordering::AcqRel);
                if !sent {
                    return false;
                }
            }
            Err(TryRecvError::Empty) => return true,
            Err(TryRecvError::Disconnected) => {
                // ended (its `stream_end` was the last), or lagged: the
                // next pass starts it over
                if !s.lagged.load(Ordering::Acquire) {
                    *streaming = None;
                }
                return true;
            }
        }
    }
}

/// Write the `closing` this connection owes, if any. False when the write
/// failed.
fn send_closing<S, T: Socket>(shared: &Shared<S>, ch: &mut Conn<T>, owed: &AtomicBool) -> bool {
    if !owed.load(Ordering::Acquire) {
        return true;
    }
    let Some(f) = shared.closing.lock().unwrap().clone() else {
        return true;
    };
    let ok = send(ch, &f);
    owed.store(false, Ordering::Release);
    ok
}

/// `reply` as a frame; an answer over [`MAX_GATEWAY_MESSAGE`] (JSON escapes
/// can grow a bounded page several times) is refused with a `too_large` ack
/// instead, so the request does not wait for an answer that never comes.
fn fit_reply(reply: &ServerMsg) -> Arc<str> {
    let f = frame(reply);
    if f.len() <= MAX_GATEWAY_MESSAGE {
        return f;
    }
    let id = match reply {
        ServerMsg::Output { id, .. }
        | ServerMsg::History { id, .. }
        | ServerMsg::Dirs { id, .. }
        | ServerMsg::Branches { id, .. }
        | ServerMsg::Changes { id, .. }
        | ServerMsg::Chip { id, .. }
        | ServerMsg::Diff { id, .. }
        | ServerMsg::Usage { id, .. }
        | ServerMsg::AiLimits { id, .. }
        | ServerMsg::Complete { id, .. } => id,
        // the rest are small; `send` drops one with a log line
        _ => return f,
    };
    log::warn!("remote: a {} byte answer refused as too large", f.len());
    frame(&ServerMsg::ack_err(
        id.clone(),
        ErrorCode::TooLarge,
        "the answer is too large to send",
    ))
}

/// `push`: store (or, with neither a token nor an ntfy URL, clear) the
/// device's alert registration.
fn set_push<S>(shared: &Shared<S>, device: &Device, reg: registry::PushReg) -> Option<ServerMsg> {
    if reg
        .token
        .as_deref()
        .is_some_and(|t| !crate::push::valid_token(t))
    {
        return Some(ServerMsg::error(
            ErrorCode::BadRequest,
            "not an Expo push token",
        ));
    }
    if reg
        .ntfy
        .as_deref()
        .is_some_and(|u| !crate::push::valid_ntfy(u))
    {
        return Some(ServerMsg::error(
            ErrorCode::BadRequest,
            "not an ntfy topic URL",
        ));
    }
    let reg = if reg.token.is_none() && reg.ntfy.is_none() {
        shared.watches.lock().unwrap().forget(&device.id);
        None
    } else if reg.long_ms.is_some_and(|ms| ms > crate::push::MAX_LONG_MS) {
        return Some(ServerMsg::error(
            ErrorCode::BadRequest,
            "long_ms is over a day",
        ));
    } else {
        Some(reg)
    };
    match registry::set_push(&shared.config.dir, &device.id, reg) {
        Ok(_) => {
            reload_devices(shared);
            None
        }
        Err(e) => {
            log::warn!("remote: push for {}: {e}", device.id);
            Some(ServerMsg::error(
                ErrorCode::Busy,
                "cannot save the push token now",
            ))
        }
    }
}

/// `run` / `keys` / `text`: permission, rate, validation, then the source.
/// The rate counts when each arrived (`at`): what was typed while the window
/// hung is carried out in one burst after it.
fn input<S: Source>(
    shared: &Shared<S>,
    device: &Device,
    rate: &mut Rate,
    at: Instant,
    rid: String,
    pane: u64,
    build: impl FnOnce() -> Result<Input, (ErrorCode, String)>,
) -> ServerMsg {
    if rid.chars().count() > MAX_REQUEST_ID {
        return ServerMsg::error(
            ErrorCode::BadRequest,
            format!("id is longer than {MAX_REQUEST_ID} characters"),
        );
    }
    if !operates(shared, device) {
        return ServerMsg::ack_err(rid, ErrorCode::Forbidden, VIEW_ONLY);
    }
    if !rate.allow(at) {
        return ServerMsg::ack_err(rid, ErrorCode::Rate, "too many requests; slow down");
    }
    let input = match build() {
        Ok(i) => i,
        Err((code, msg)) => return ServerMsg::ack_err(rid, code, msg),
    };
    let busy = match input {
        Input::Text(_) | Input::Paste(_) => {
            format!("pane {pane} is at its prompt; send the command with run")
        }
        _ => format!("pane {pane} is running a command"),
    };
    match shared.source.input(pane, by(device), input) {
        Ok(()) => {
            used(shared, device, pane);
            kick(shared, pane);
            ServerMsg::ack_ok(rid)
        }
        Err(e) => refused_ack(rid, e, busy, format!("no pane {pane}")),
    }
}

/// `device` as the [`Source`] knows it.
fn by(device: &Device) -> Phone<'_> {
    Phone {
        id: &device.id,
        name: &device.name,
    }
}

/// `device` used `pane`: it holds it from here on, with the size it gave
/// ([`fit`]) or none, until it lets go ([`sync_fits`]).
fn used<S>(shared: &Shared<S>, device: &Device, pane: u64) {
    let mut hub = shared.hub.lock().unwrap();
    // an input took a while: the phone may have left the pane meanwhile
    if !hub.watches(&device.id, pane) {
        return;
    }
    hub.fits.entry((pane, device.id.clone())).or_insert(Held {
        hold: Hold::Keep,
        sent: Some(Instant::now()),
    });
}

/// The ack of a request the source refused with `e`: `busy` says why a busy
/// pane (or desktop) refused it, `no_pane` what was missing.
fn refused_ack(rid: String, e: InputError, busy: String, no_pane: String) -> ServerMsg {
    match e {
        InputError::Busy => ServerMsg::ack_err(rid, ErrorCode::Busy, busy),
        InputError::NoPane => ServerMsg::ack_err(rid, ErrorCode::NoPane, no_pane),
        InputError::Denied => ServerMsg::ack_err(
            rid,
            ErrorCode::Forbidden,
            "remote access is off on the desktop",
        ),
        InputError::ViewOnly => ServerMsg::ack_err(rid, ErrorCode::Forbidden, VIEW_ONLY),
        InputError::NoFile => ServerMsg::ack_err(
            rid,
            ErrorCode::NoFile,
            "that upload is no longer held; send it again",
        ),
        InputError::Unavailable(why) if why == NOT_ANSWERING => ServerMsg::ack_not_answering(rid),
        InputError::Unavailable(why) => ServerMsg::ack_err(rid, ErrorCode::Busy, why),
    }
}

/// `scroll`: rate (`keys`' limit, counted apart), the clamp, then the
/// source, which knows what the wheel does in the pane: any device may move
/// a pane's own view, only an `operate` device reach its program.
fn scroll<S: Source>(
    shared: &Shared<S>,
    device: &Device,
    rate: &mut Rate,
    rid: String,
    pane: u64,
    lines: i32,
) -> ServerMsg {
    if rid.chars().count() > MAX_REQUEST_ID {
        return ServerMsg::error(
            ErrorCode::BadRequest,
            format!("id is longer than {MAX_REQUEST_ID} characters"),
        );
    }
    if !rate.allow(Instant::now()) {
        return ServerMsg::ack_err(rid, ErrorCode::Rate, "too many requests; slow down");
    }
    let lines = lines.clamp(-MAX_SCROLL_LINES, MAX_SCROLL_LINES);
    if lines == 0 {
        return ServerMsg::ack_ok(rid);
    }
    let operate = operates(shared, device);
    match shared.source.scroll(pane, Some(&device.id), lines, operate) {
        Ok(()) => {
            if operate {
                used(shared, device, pane);
            }
            kick(shared, pane);
            ServerMsg::ack_ok(rid)
        }
        Err(e) => refused_ack(rid, e, "pane is busy".into(), format!("no pane {pane}")),
    }
}

/// A pane's stitched page (feature `stitch`).
pub(crate) struct PaneStitch {
    epoch: u64,
    /// None until the scrolling area is learned.
    page: Option<crate::stitch::Page>,
    /// The program's start and end were reached.
    ends: [bool; 2],
    /// A job is scrolling the program: its screens are held back
    /// ([`refresh_screen`]) until the page goes out.
    busy: bool,
}

/// One `page_ahead` or `page_seek`, for the stitch worker.
pub(crate) struct StitchJob {
    client: u64,
    pane: u64,
    /// The device's id: only the pane's owner may hold it tall.
    device: String,
    epoch: u64,
    kind: StitchKind,
    operate: bool,
}

pub(crate) enum StitchKind {
    Ahead { dir: PageDir, rows: u32 },
    Seek { at: i64 },
}

/// Queue a stitch job for the worker; the ack says it was taken. One job per
/// pane at a time; a view device may not scroll the program.
fn page_request<S: Source>(
    shared: &Shared<S>,
    device: &Device,
    rate: &mut Rate,
    mut job: StitchJob,
    rid: String,
) -> ServerMsg {
    if rid.chars().count() > MAX_REQUEST_ID {
        return ServerMsg::error(
            ErrorCode::BadRequest,
            format!("id is longer than {MAX_REQUEST_ID} characters"),
        );
    }
    if !rate.allow(Instant::now()) {
        return ServerMsg::ack_err(rid, ErrorCode::Rate, "too many requests; slow down");
    }
    job.operate = operates(shared, device);
    if !job.operate {
        return ServerMsg::ack_err(
            rid,
            ErrorCode::Forbidden,
            "view only: this device may not scroll the program",
        );
    }
    {
        let mut pages = shared.pages.lock().unwrap();
        let p = pages.entry(job.pane).or_insert(PaneStitch {
            epoch: 0,
            page: None,
            ends: [false; 2],
            busy: false,
        });
        if p.busy {
            return ServerMsg::ack_err(rid, ErrorCode::Busy, "already stitching this pane");
        }
        p.busy = true;
    }
    let pane = job.pane;
    if shared.stitch_jobs.lock().unwrap().send(job).is_err() {
        if let Some(p) = shared.pages.lock().unwrap().get_mut(&pane) {
            p.busy = false;
        }
        return ServerMsg::ack_err(rid, ErrorCode::Busy, "the gateway is stopping");
    }
    ServerMsg::ack_ok(rid)
}

/// The stitch worker: one job at a time until the gateway stops.
fn stitch_loop<S: Source>(shared: &Shared<S>, jobs: std::sync::mpsc::Receiver<StitchJob>) {
    while !shared.stop.load(Ordering::Acquire) {
        let Ok(job) = jobs.recv_timeout(Duration::from_millis(200)) else {
            continue;
        };
        let (pane, client) = (job.pane, job.client);
        let device = job.device.clone();
        let what = match job.kind {
            StitchKind::Ahead { .. } => "ahead",
            StitchKind::Seek { .. } => "seek",
        };
        let started = Instant::now();
        // a job that panics must not end the worker (every later page_ahead would wait
        // for a page that never comes): the pane's page is dropped, its size given back,
        // and the phone told the page stopped
        let ran =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_stitch(shared, job)));
        let msgs = ran.unwrap_or_else(|_| {
            log::error!("remote: pane {pane}: the stitch job panicked; its page is dropped");
            let _ = shared.source.tall(pane, &device, None);
            if let Some(p) = shared.pages.lock().unwrap().get_mut(&pane) {
                p.page = None;
            }
            vec![page_msg(shared, pane, PageState::Stopped)]
        });
        if let Some(ServerMsg::Page {
            epoch,
            top,
            bottom,
            at,
            state,
            ends,
            area,
            ..
        }) = msgs.first()
        {
            log::debug!(
                "remote: pane {pane}: {what}: page {epoch} {top}..{bottom} at {at} area {area:?} ends {ends:?} {state:?} in {:?}",
                started.elapsed()
            );
        }
        if let Some(p) = shared.pages.lock().unwrap().get_mut(&pane) {
            p.busy = false;
        }
        {
            let hub = shared.hub.lock().unwrap();
            if let Some(c) = hub.clients.get(&client) {
                for m in &msgs {
                    c.push(frame(m));
                }
            }
        }
        // the screens held back meanwhile go out now
        kick(shared, pane);
    }
}

/// `pane`'s screen once it rests: [`crate::SETTLE`] without a change after
/// one was seen, or [`crate::SETTLE_NO_CHANGE`] without any (the program
/// did not move). None when the pane has no screen. `tall`: the pane is
/// held tall ([`Source::tall`]): the screen keeps up to
/// [`crate::TALL_ROWS`] rows, and the program gets [`crate::SETTLE_TALL`]
/// to draw them.
fn rested_screen<S: Source>(
    shared: &Shared<S>,
    pane: u64,
    before: Option<&Screen>,
    tall: bool,
) -> Option<Screen> {
    let clamp = if tall { clamp_tall } else { clamp_screen };
    rested_with(shared, pane, before, clamp, tall, None)
}

/// [`rested_screen`] with the screen's bound and the pace apart: `slow` for
/// a screen the program draws anew in several passes (a tall one, and its
/// own again after it was tall). `page`: only its rows count as a change
/// once both screens show them: what moves beside the document all the time
/// (a clock, a spinner, a panel that counts seconds) would keep the screen
/// from ever resting.
fn rested_with<S: Source>(
    shared: &Shared<S>,
    pane: u64,
    before: Option<&Screen>,
    clamp: fn(Screen) -> Screen,
    slow: bool,
    page: Option<&crate::stitch::Page>,
) -> Option<Screen> {
    let same = |a: &Option<Screen>, b: &Option<Screen>| match (page, a, b) {
        (Some(p), Some(x), Some(y)) if p.height_of(&frame_of(x)) > 0 => {
            p.same_area(&frame_of(x), &frame_of(y))
        }
        _ => a == b,
    };
    let (most, settle, no_change) = if slow {
        (
            Duration::from_millis(1500),
            crate::SETTLE_TALL,
            crate::SETTLE_NO_CHANGE * 3,
        )
    } else {
        (
            Duration::from_millis(600),
            crate::SETTLE,
            crate::SETTLE_NO_CHANGE,
        )
    };
    let start = Instant::now();
    let mut last = before.cloned();
    let mut changed: Option<Instant> = None;
    loop {
        // an error is no news (the poller reads the same pane, and the window may answer
        // "read again"): only an answer counts, a pane without a screen included
        let Ok(now) = shared.source.screen(pane, false).map(|s| s.map(clamp)) else {
            if start.elapsed() >= most {
                return last;
            }
            std::thread::sleep(Duration::from_millis(4));
            continue;
        };
        let t = Instant::now();
        if !same(&now, &last) {
            changed = Some(t);
        }
        last = now;
        let done = match changed {
            Some(c) => t - c >= settle,
            None => t - start >= no_change,
        };
        if done || t - start >= most {
            return last;
        }
        std::thread::sleep(Duration::from_millis(4));
    }
}

/// [`clamp_screen`] for a pane held tall: up to [`crate::TALL_ROWS`] rows.
fn clamp_tall(mut s: Screen) -> Screen {
    s.cols = s.cols.min(MAX_SCREEN_COLS);
    s.rows = s.rows.min(crate::TALL_ROWS);
    s.lines.resize(s.rows as usize, Vec::new());
    s.cursor = s.cursor.filter(|[r, c]| *r < s.rows && *c < s.cols);
    s
}

/// One wheel step of a stitch job: `lines` toward `dir`, in as many `scroll`s
/// of at most [`MAX_SCROLL_LINES`] as it takes.
fn wheel<S: Source>(
    shared: &Shared<S>,
    pane: u64,
    operate: bool,
    dir: crate::stitch::Dir,
    lines: i32,
) -> bool {
    let sign = match dir {
        crate::stitch::Dir::Up => 1,
        crate::stitch::Dir::Down => -1,
    };
    let mut left = lines.max(0);
    while left > 0 {
        let n = left.min(MAX_SCROLL_LINES);
        if let Err(e) = shared.source.scroll(pane, None, sign * n, operate) {
            log::debug!("remote: pane {pane}: stitching stopped, the wheel was refused: {e:?}");
            return false;
        }
        left -= n;
    }
    true
}

/// Hold `pane` tall and its screen once the program drew it, or none when
/// the pane did not grow (`device` does not own its program, a source without
/// the feature): the job then goes on at the pane's own size.
fn enter_tall<S: Source>(
    shared: &Shared<S>,
    pane: u64,
    device: &str,
    live: &Screen,
    page: &crate::stitch::Page,
) -> Option<Screen> {
    if live.rows >= MAX_SCREEN_ROWS
        || shared
            .source
            .tall(pane, device, Some(crate::TALL_ROWS))
            .is_err()
    {
        return None;
    }
    // the grid is tall at once; the program's redraw follows
    let grown = shared
        .source
        .screen(pane, false)
        .ok()
        .flatten()
        .map(clamp_tall);
    let tall = rested_with(shared, pane, grown.as_ref(), clamp_tall, true, Some(page))
        .filter(|s| s.alt && s.rows > live.rows && s.cols == live.cols);
    if tall.is_none() {
        let _ = shared.source.tall(pane, device, None);
    }
    tall
}

/// Give `pane` its own size back; its screen once the program drew it
/// there (none when it did not come back to `live`'s size).
fn leave_tall<S: Source>(
    shared: &Shared<S>,
    pane: u64,
    device: &str,
    live: &Screen,
    page: Option<&crate::stitch::Page>,
) -> Option<Screen> {
    let _ = shared.source.tall(pane, device, None);
    let shrunk = shared
        .source
        .screen(pane, false)
        .ok()
        .flatten()
        .map(clamp_screen);
    rested_with(shared, pane, shrunk.as_ref(), clamp_screen, true, page)
        .filter(|s| s.alt && s.rows == live.rows && s.cols == live.cols)
}

/// Step the program until it shows page row `at` first, each screen found
/// in the page. A step is as many lines as the rows left divided by the
/// most rows a line has moved it so far (a program speeds up under a
/// repeated wheel: Claude Code moves one to six rows a line), so a long way
/// takes a few steps and none goes far past the target. `Stopped` when the
/// program shows rows the page does not hold.
fn seek_live<S: Source>(
    shared: &Shared<S>,
    pane: u64,
    operate: bool,
    page: &mut crate::stitch::Page,
    at: i64,
    mut prev: Screen,
    until: Instant,
) -> PageState {
    use crate::stitch::Dir;
    let mut stuck = 0;
    // rows a line, in tenths: six until a step shows less
    let mut pace: u64 = 60;
    while page.at() != at && Instant::now() < until {
        let dir = if at < page.at() { Dir::Up } else { Dir::Down };
        let d = (at - page.at()).unsigned_abs();
        let lines = (d * 10 / pace).clamp(1, MAX_SCROLL_LINES as u64);
        if !wheel(shared, pane, operate, dir, lines as i32) {
            break;
        }
        let Some(now) = rested_with(shared, pane, Some(&prev), clamp_screen, false, Some(page))
        else {
            break;
        };
        prev = now.clone();
        match page.locate(&frame_of(&now)) {
            Some(i) if i != page.at() => {
                // half as fast again as it just went: the next step may speed up
                let went = (i - page.at()).unsigned_abs();
                pace = (went * 15 / lines).clamp(10, 200);
                page.set_at(i);
                stuck = 0;
            }
            Some(_) => {
                stuck += 1;
                if stuck >= 2 {
                    break;
                }
            }
            // the program showed something the page does not hold (it laid a
            // message out anew since): the next page_ahead starts a page there
            None => {
                log::debug!(
                    "remote: pane {pane}: seek: the program shows rows the page does not hold"
                );
                return PageState::Stopped;
            }
        }
    }
    PageState::Ok
}

/// A `page_ahead` for a page the pane already has, with the pane held tall:
/// each step shows hundreds of rows, so a page grows by a screen of the
/// phone's in a few milliseconds, and a program that jumps (Claude Code
/// lays a long message out anew) still overlaps the page. The pane has its
/// own size again when this returns, the program where the last step left
/// it (the page's `at` says where: the phone seeks from there). None when
/// the pane did not grow, or shows no document when tall.
#[allow(clippy::too_many_arguments)]
fn ahead_tall<S: Source>(
    shared: &Shared<S>,
    pane: u64,
    device: &str,
    operate: bool,
    page: &mut crate::stitch::Page,
    dir: crate::stitch::Dir,
    want: usize,
    live: &Screen,
    ends: &mut [bool; 2],
    new_rows: &mut NewRows,
) -> Option<PageState> {
    use crate::stitch::{Dir, Joined};
    if page.tall_failed() {
        return None;
    }
    // a full page stops before the pane is touched
    if page.len() >= crate::MAX_PAGE_ROWS {
        return Some(PageState::Stopped);
    }
    let mut prev = enter_tall(shared, pane, device, live, page)?;
    let started = Instant::now();
    let until = started + shared.config.page_job_time;
    let end = match dir {
        Dir::Up => 0,
        Dir::Down => 1,
    };
    let back = match dir {
        Dir::Up => Dir::Down,
        Dir::Down => Dir::Up,
    };
    let mut state = PageState::Ok;
    let mut note = |j: &Joined| {
        if let Joined::Added { from, count } = j {
            new_rows.add(*from, *count);
        }
    };
    // the page's edge on the side asked for: what a step gained there (a tall
    // screen may add rows on the other side too, which nobody asked for)
    let edge = |p: &crate::stitch::Page| match dir {
        Dir::Up => -p.top(),
        Dir::Down => p.bottom(),
    };
    // wheel lines a step: toward a third of the tall area's rows a step, from
    // what the last one brought (Claude Code moves one to six rows a line)
    let mut lines: i32 = 40;
    let mut added = 0usize;
    let mut still = 0;
    let mut retries = 0;
    // Two small steps first. A program that draws a taller screen's rows late
    // shows them all after one (Claude Code fills it at the next wheel event);
    // the two screens then tell which rows scroll at this height (not the
    // phone-size area moved down: a taller screen has room for a panel a short
    // one hides). A program that shows no document there keeps its own size.
    let mut begun = false;
    'begin: {
        if !wheel(shared, pane, operate, dir, 1) {
            break 'begin;
        }
        let Some(a) = rested_with(shared, pane, Some(&prev), clamp_tall, true, Some(page)) else {
            break 'begin;
        };
        prev = a;
        if !page.knows_tall(&frame_of(&prev)) {
            if !wheel(shared, pane, operate, dir, 2) {
                break 'begin;
            }
            let Some(b) = rested_screen(shared, pane, Some(&prev), true) else {
                break 'begin;
            };
            let learned = page.learn_tall(&frame_of(&prev), &frame_of(&b), dir);
            prev = b;
            if !learned {
                break 'begin;
            }
        }
        let was = edge(page);
        match page.extend_tall(&frame_of(&prev), dir, true) {
            Joined::Unstitched => break 'begin,
            j => note(&j),
        }
        added += (edge(page) - was) as usize;
        begun = true;
    }
    log::trace!(
        "remote: pane {pane}: tall: begun {begun} at {:?}",
        started.elapsed()
    );
    if !begun {
        log::debug!("remote: pane {pane}: tall: no document found on the tall screen");
        page.set_tall_failed();
        let _ = leave_tall(shared, pane, device, live, None);
        return None;
    }
    while added < want && Instant::now() < until {
        if page.len() >= crate::MAX_PAGE_ROWS {
            state = PageState::Stopped;
            break;
        }
        let step = lines;
        if !wheel(shared, pane, operate, dir, step) {
            state = PageState::Stopped;
            break;
        }
        let Some(now) = rested_with(shared, pane, Some(&prev), clamp_tall, true, Some(page)) else {
            state = PageState::Stopped;
            break;
        };
        let moved = !page.same_area(&frame_of(&prev), &frame_of(&now));
        prev = now;
        let f = frame_of(&prev);
        let was = edge(page);
        if !moved {
            still += 1;
            if still >= 2 {
                ends[end] = true;
                break;
            }
            continue;
        }
        still = 0;
        let h = page.height_of(&f).max(1);
        let joined = page.extend_tall(&f, dir, false);
        log::trace!(
            "remote: pane {pane}: tall: {step} lines, {joined:?}, page {}..{} at {:?}",
            page.top(),
            page.bottom(),
            started.elapsed()
        );
        match joined {
            j @ Joined::Added { .. } => {
                note(&j);
                let count = (edge(page) - was) as usize;
                added += count;
                // toward a third of the area a step, growing by half at most: a
                // program speeds up under a repeated wheel, more the longer the run
                if let Some(aim) = (lines as usize * (h / 3).max(1)).checked_div(count) {
                    lines = aim
                        .min(lines as usize + (lines as usize / 2).max(1))
                        .clamp(1, crate::TALL_STEP_LINES as usize)
                        as i32;
                }
            }
            // inside the rows the page holds: on toward its end in long steps
            Joined::Same => {
                let left = match dir {
                    Dir::Up => page.at() - page.top(),
                    Dir::Down => page.bottom() - page.at() - h as i64,
                };
                lines = (left / 6).clamp(lines as i64, crate::TALL_STEP_LINES as i64) as i32;
            }
            Joined::Unstitched => {
                // too far for an overlap: back, and on in smaller steps
                retries += 1;
                let mut found = false;
                // its own time: the way back is as long as the jump was
                let back_until = Instant::now() + shared.config.page_job_time;
                for _ in 0..crate::STITCH_BACK_STEPS {
                    if retries > crate::STITCH_RECOVERIES
                        || Instant::now() >= back_until
                        // long steps: the page is far longer than a step, so its end
                        // is not passed over
                        || !wheel(shared, pane, operate, back, MAX_SCROLL_LINES)
                        || !wheel(shared, pane, operate, back, MAX_SCROLL_LINES)
                    {
                        break;
                    }
                    let Some(now) =
                        rested_with(shared, pane, Some(&prev), clamp_tall, true, Some(page))
                    else {
                        break;
                    };
                    prev = now;
                    // joined at either end: on the way back a screen overlaps the end
                    // of the page the program left through before it is inside it
                    let j = page.extend_tall(&frame_of(&prev), back, true);
                    log::trace!("remote: pane {pane}: tall: back, {j:?}");
                    if j != Joined::Unstitched {
                        note(&j);
                        found = true;
                        break;
                    }
                }
                if !found {
                    log::debug!("remote: pane {pane}: stitching: a tall screen too far to join");
                    state = PageState::Stopped;
                    break;
                }
                lines = (step / 4).max(1);
            }
        }
    }
    log::debug!(
        "remote: pane {pane}: tall: {added} rows in {:?}, page {}..{}",
        started.elapsed(),
        page.top(),
        page.bottom()
    );
    match leave_tall(shared, pane, device, live, Some(page)) {
        Some(mut now) => {
            // A program that shows rows past the page (a row or two where its own
            // screen starts higher than the tall one did, or far off after a jump
            // no step back found again) is walked back the way it came until it
            // shows the page: left there, the next page_ahead would start a new
            // page far from what the phone shows. Small steps first.
            let mut at = page.locate(&frame_of(&now));
            let back_until = Instant::now() + shared.config.page_job_time;
            let mut lines = 2;
            while at.is_none() && Instant::now() < back_until {
                if !wheel(shared, pane, operate, back, lines) {
                    break;
                }
                lines = (lines * 3).min(MAX_SCROLL_LINES);
                let Some(next) = rested_screen(shared, pane, Some(&now), false) else {
                    break;
                };
                if next == now {
                    break;
                }
                now = next;
                at = page.locate(&frame_of(&now));
            }
            match at {
                Some(i) => page.set_at(i),
                None => {
                    log::debug!(
                        "remote: pane {pane}: tall: back at its own size the program shows rows the page does not hold"
                    );
                    state = PageState::Stopped;
                }
            }
        }
        None => {
            log::debug!("remote: pane {pane}: tall: the pane did not come back to its own size");
            state = PageState::Stopped;
        }
    }
    Some(state)
}

/// A first page from `frames`, rested screens one step apart toward `dir`:
/// the rows that scroll, and every screen joined. None when no rows scroll
/// (the program does not move like a document). A program may show its
/// first screen laid out for another size and draw it at the pane's only at
/// the first wheel event (less after the phone fitted the pane): screens
/// before that join none after it, so they are left out and the page starts
/// at the first one that does (three screens at least). When none does, the
/// page from all of them, stopped where they part.
fn learn_page(
    frames: &[crate::stitch::Frame],
    dir: crate::stitch::Dir,
) -> Option<(crate::stitch::Page, PageState)> {
    use crate::stitch::{Joined, Page};
    let area = crate::stitch::learn(frames)?;
    let build = |frames: &[crate::stitch::Frame], area| {
        let mut p = Page::new(area, &frames[0]);
        let whole = frames[1..]
            .iter()
            .all(|f| p.extend(f, dir) != Joined::Unstitched);
        (p, whole)
    };
    let (all, whole) = build(frames, area);
    if whole {
        return Some((all, PageState::Ok));
    }
    for start in 1..frames.len().saturating_sub(2) {
        let rest = &frames[start..];
        if let Some(area) = crate::stitch::learn(rest)
            && let (p, true) = build(rest, area)
        {
            log::debug!("remote: stitching: the first {start} screens were drawn for another size");
            return Some((p, PageState::Ok));
        }
    }
    Some((all, PageState::Stopped))
}

fn frame_of(s: &Screen) -> crate::stitch::Frame {
    crate::stitch::Frame::new(&s.lines, s.rows, s.cols)
}

/// Run one job: scroll the program, join its screens, and the `page`
/// messages that answer it.
fn run_stitch<S: Source>(shared: &Shared<S>, job: StitchJob) -> Vec<ServerMsg> {
    use crate::stitch::{Dir, Joined, Page};
    let pane = job.pane;
    let started = Instant::now();
    let Some(first) = rested_screen(shared, pane, None, false).filter(|s| s.alt) else {
        return vec![page_msg(shared, pane, PageState::Flat)];
    };
    let first_frame = frame_of(&first);
    // the page holds while the program shows a part of it; else a new one
    let mut taken = shared.pages.lock().unwrap().get_mut(&pane).and_then(|p| {
        let keep = p.epoch == job.epoch && job.epoch != 0;
        let page = p.page.take();
        page.filter(|_| keep)
    });
    let mut new_rows = NewRows::default();
    if let Some(page) = taken.as_mut() {
        match page.locate(&first_frame) {
            Some(i) => page.set_at(i),
            None => taken = None,
        }
    }
    let fresh = taken.is_none();
    let epoch = if fresh {
        let mut pages = shared.pages.lock().unwrap();
        let p = pages.get_mut(&pane).expect("page_request made it");
        p.epoch = shared.next_page_epoch();
        p.ends = [false; 2];
        p.epoch
    } else {
        job.epoch
    };
    let mut state = PageState::Ok;
    let mut ends = shared
        .pages
        .lock()
        .unwrap()
        .get(&pane)
        .map_or([false; 2], |p| p.ends);
    // `lines` toward `dir` (positive), as the wheel turns: up is positive
    let step = |dir: Dir, lines: i32| -> bool {
        let lines = match dir {
            Dir::Up => lines,
            Dir::Down => -lines,
        };
        match shared.source.scroll(pane, None, lines, job.operate) {
            Ok(()) => true,
            Err(e) => {
                log::debug!("remote: pane {pane}: stitching stopped, the wheel was refused: {e:?}");
                false
            }
        }
    };
    // inside the rows a page holds, on the way to its end, larger steps (each
    // screen is found in the page, no overlap needed); past it the usual ones
    let stride = |page: Option<&Page>, dir: Dir| -> i32 {
        let Some(p) = page else {
            return crate::STITCH_STEP_LINES;
        };
        let h = p.height() as i64;
        let left = match dir {
            Dir::Down => p.bottom() - h - p.at(),
            Dir::Up => p.at() - p.top(),
        };
        if left > crate::STITCH_STEP_LINES as i64 {
            left.min(h / 2).max(crate::STITCH_STEP_LINES as i64) as i32
        } else {
            crate::STITCH_STEP_LINES
        }
    };
    match job.kind {
        StitchKind::Ahead { dir, rows } => {
            let dir = match dir {
                PageDir::Up => Dir::Up,
                PageDir::Down => Dir::Down,
            };
            let end = match dir {
                Dir::Up => 0,
                Dir::Down => 1,
            };
            let want = rows.clamp(1, crate::MAX_PAGE_AHEAD) as usize;
            let mut prev = first.clone();
            let mut learning = vec![first_frame];
            let mut added = 0usize;
            let mut still = 0;
            let mut page = taken;
            // wheel lines a step past the page's end: doubled while a step brings less than a
            // third of the area, halved when it brings more than two thirds, so each screen
            // still overlaps the last and a page grows several times faster than at a fixed
            // step. After a screen too far to join: one line (a program that speeds up under a
            // repeated wheel, as Claude Code does, moves one row for one line), growing again
            let mut ahead = crate::STITCH_STEP_LINES;
            let mut recoveries = 0;
            // a page the pane already has grows with the pane held tall (a step there
            // brings hundreds of rows); the first page comes at the pane's own size (it
            // shows sooner), and so does every page of a pane that cannot grow
            let mut tall_done = false;
            if let Some(p) = page.as_mut() {
                let rows = want.max(crate::TALL_ROWS as usize);
                match ahead_tall(
                    shared,
                    pane,
                    &job.device,
                    job.operate,
                    p,
                    dir,
                    rows,
                    &first,
                    &mut ends,
                    &mut new_rows,
                ) {
                    Some(s) => {
                        state = s;
                        tall_done = true;
                    }
                    None => match rested_screen(shared, pane, None, false).filter(|s| s.alt) {
                        Some(now) => {
                            if let Some(i) = p.locate(&frame_of(&now)) {
                                p.set_at(i);
                            }
                            prev = now;
                        }
                        None => {
                            state = PageState::Stopped;
                            tall_done = true;
                        }
                    },
                }
            }
            while !tall_done && added < want && started.elapsed() < shared.config.page_job_time {
                if page
                    .as_ref()
                    .is_some_and(|p| p.len() >= crate::MAX_PAGE_ROWS)
                {
                    state = PageState::Stopped;
                    break;
                }
                // learning the area: single lines too, so its screens always overlap
                let lines = match page.as_ref() {
                    None => 1,
                    Some(p) => match stride(Some(p), dir) {
                        inside if inside > crate::STITCH_STEP_LINES => inside,
                        _ => ahead,
                    },
                };
                if !step(dir, lines) {
                    state = PageState::Stopped;
                    break;
                }
                let Some(now) = rested_screen(shared, pane, Some(&prev), false) else {
                    state = PageState::Stopped;
                    break;
                };
                // once the area is known only it counts: a status line that ticks (Claude Code's
                // clock) is no move, and the program's end is still found
                let moved = match page.as_ref() {
                    Some(p) => !p.same_area(&frame_of(&prev), &frame_of(&now)),
                    None => now != prev,
                };
                prev = now.clone();
                if !moved {
                    still += 1;
                    if still >= 2 {
                        ends[end] = true;
                        break;
                    }
                    continue;
                }
                still = 0;
                let f = frame_of(&now);
                match page.as_mut() {
                    None => {
                        learning.push(f);
                        if learning.len() < crate::STITCH_LEARN_FRAMES {
                            continue;
                        }
                        let Some((p, s)) = learn_page(&learning, dir) else {
                            state = PageState::Flat;
                            break;
                        };
                        state = s;
                        added = p.len() - p.height();
                        page = Some(p);
                        if state != PageState::Ok {
                            break;
                        }
                    }
                    Some(p) => {
                        let mut joined = p.extend(&f, dir);
                        let recovered = joined == Joined::Unstitched;
                        // a step that went too far for an overlap (Claude Code jumps tens or
                        // hundreds of rows now and then: a long message above is laid out anew
                        // at its real height): back in steps that double until the screen is
                        // one the page holds or overlaps its end. A step is at most a quarter
                        // of the page (a program may move a few lines further than asked) and
                        // within the wheel's bound, so none passes over it: one past the end
                        // lands inside, found there. Then on in single lines (the message has
                        // its height now)
                        if joined == Joined::Unstitched && recoveries < crate::STITCH_RECOVERIES {
                            recoveries += 1;
                            ahead = (lines / 2).max(1);
                            let back = match dir {
                                Dir::Up => Dir::Down,
                                Dir::Down => Dir::Up,
                            };
                            let quarter = (p.len() / 4).clamp(1, MAX_SCROLL_LINES as usize) as i32;
                            let mut lines = crate::STITCH_STEP_LINES.min(quarter);
                            for back_steps in 1..=crate::STITCH_BACK_STEPS {
                                if started.elapsed() >= 2 * shared.config.page_job_time
                                    || !step(back, lines)
                                {
                                    break;
                                }
                                lines = (lines * 2).min(quarter);
                                let Some(now) = rested_screen(shared, pane, Some(&prev), false)
                                else {
                                    break;
                                };
                                prev = now.clone();
                                let g = frame_of(&now);
                                if let Some(i) = p.locate(&g) {
                                    p.set_at(i);
                                    joined = Joined::Same;
                                    break;
                                }
                                let j = p.extend(&g, dir);
                                if j != Joined::Unstitched {
                                    joined = j;
                                    break;
                                }
                                if back_steps == crate::STITCH_BACK_STEPS {
                                    log::debug!(
                                        "remote: pane {pane}: stitching: the page not found again"
                                    );
                                }
                            }
                            log::debug!(
                                "remote: pane {pane}: stitching: a screen too far to join at {}, back: {joined:?}",
                                p.at()
                            );
                        }
                        match joined {
                            Joined::Added { from, count } => {
                                // the next step aims at a third of the area from this one's
                                // rows a line (a step that came back from too far keeps its
                                // halved lines). Claude Code moves up to 2.5 rows a line under a
                                // repeated wheel: at most 2/5 of the area past the overlap a step
                                if !recovered && count > 0 && lines == ahead {
                                    let h = p.height();
                                    let most = (h.saturating_sub(crate::stitch::MIN_OVERLAP) * 2
                                        / 5)
                                    .clamp(1, MAX_SCROLL_LINES as usize);
                                    let aim =
                                        (lines as usize * (h / 3).max(1) / count).clamp(1, most);
                                    // grows by half at most a step: the program speeds up too
                                    ahead = (aim as i32).min(ahead + (ahead / 2).max(1));
                                }
                                added += count;
                                new_rows.add(from, count);
                            }
                            Joined::Same => {}
                            Joined::Unstitched => {
                                state = PageState::Stopped;
                                break;
                            }
                        }
                    }
                }
            }
            // the start reached before the area could be learned: learn from what there is
            if page.is_none() && learning.len() >= 3 && state == PageState::Ok {
                match learn_page(&learning, dir) {
                    Some((p, s)) => {
                        state = s;
                        page = Some(p);
                    }
                    None => state = PageState::Flat,
                }
            } else if page.is_none() && state == PageState::Ok {
                state = PageState::Flat;
            }
            taken = page;
        }
        StitchKind::Seek { at } => {
            if let Some(page) = taken.as_mut() {
                let until = started + shared.config.page_job_time;
                state = seek_live(shared, pane, job.operate, page, at, first.clone(), until);
            } else {
                state = PageState::Stopped;
            }
        }
    }
    let msgs = page_messages(pane, epoch, taken.as_ref(), fresh, &new_rows, ends, state);
    let mut pages = shared.pages.lock().unwrap();
    if let Some(p) = pages.get_mut(&pane) {
        p.page = taken;
        p.ends = ends;
    }
    msgs
}

/// The rows a job added to a page, as separate spans (sorted, apart): a held-tall
/// job adds rows at both ends of a page, and one span over both would send the
/// whole page again.
#[derive(Default, Debug, PartialEq)]
struct NewRows(Vec<(i64, i64)>);

impl NewRows {
    /// `count` rows from `from` were added: joined with the spans they touch.
    fn add(&mut self, from: i64, count: usize) {
        if count == 0 {
            return;
        }
        let (mut a, mut b) = (from, from + count as i64);
        self.0.retain(|&(x, y)| {
            let touches = x <= b && a <= y;
            if touches {
                a = a.min(x);
                b = b.max(y);
            }
            !touches
        });
        self.0.push((a, b));
        self.0.sort_unstable();
    }
}

/// The `page` messages for a job's result: the whole page when it is new,
/// else the rows it added (none for a seek), in chunks of
/// [`crate::PAGE_CHUNK`].
fn page_messages(
    pane: u64,
    epoch: u64,
    page: Option<&crate::stitch::Page>,
    fresh: bool,
    new_rows: &NewRows,
    ends: [bool; 2],
    state: PageState,
) -> Vec<ServerMsg> {
    let Some(p) = page else {
        return vec![ServerMsg::Page {
            pane,
            epoch,
            area: [0; 4],
            top: 0,
            bottom: 0,
            at: 0,
            from: 0,
            lines: Vec::new(),
            ends,
            state,
        }];
    };
    let a = p.area();
    let area = [
        a.rows.start as u16,
        a.rows.end as u16,
        a.cols.start as u16,
        a.cols.end as u16,
    ];
    let spans = if fresh {
        vec![(p.top(), p.bottom())]
    } else if new_rows.0.is_empty() {
        vec![(p.at(), p.at())]
    } else {
        new_rows.0.clone()
    };
    let mut out = Vec::new();
    for (from, to) in spans {
        span_messages(&mut out, pane, epoch, p, area, from, to, ends, state);
    }
    out
}

/// The `page` messages carrying the page's rows `from..to` (one, without
/// rows, for an empty span), appended to `out`.
#[allow(clippy::too_many_arguments)]
fn span_messages(
    out: &mut Vec<ServerMsg>,
    pane: u64,
    epoch: u64,
    p: &crate::stitch::Page,
    area: [u16; 4],
    from: i64,
    to: i64,
    ends: [bool; 2],
    state: PageState,
) {
    let mut at = from;
    loop {
        // at most PAGE_CHUNK rows, and at most PAGE_CHUNK_BYTES of them: a row of many
        // coloured runs (highlighted code) is ten times a plain one, and a message past
        // MAX_GATEWAY_MESSAGE never goes out
        let mut end = at;
        let mut bytes = 0usize;
        while end < to && end - at < crate::PAGE_CHUNK as i64 {
            let row = serde_json::to_string(&p.slice(end, end + 1)[0]).map_or(0, |s| s.len());
            if end > at && bytes + row > crate::PAGE_CHUNK_BYTES {
                break;
            }
            bytes += row;
            end += 1;
        }
        out.push(ServerMsg::Page {
            pane,
            epoch,
            area,
            top: p.top(),
            bottom: p.bottom(),
            at: p.at(),
            from: at,
            lines: p.slice(at, end).to_vec(),
            ends,
            state,
        });
        at = end;
        if at >= to {
            break;
        }
    }
}

/// A `page` saying there is no page (`flat`, or the pane has no screen).
fn page_msg<S>(shared: &Shared<S>, pane: u64, state: PageState) -> ServerMsg {
    let epoch = shared
        .pages
        .lock()
        .unwrap()
        .get(&pane)
        .map_or(0, |p| p.epoch);
    ServerMsg::Page {
        pane,
        epoch,
        area: [0; 4],
        top: 0,
        bottom: 0,
        at: 0,
        from: 0,
        lines: Vec::new(),
        ends: [false; 2],
        state,
    }
}

/// One `upload` message's fields.
struct Chunk {
    rid: String,
    pane: u64,
    size: u64,
    offset: u64,
    data: String,
    ext: Option<String>,
    hold: bool,
}

/// The image or file one connection is receiving (`upload`), at most one at a
/// time: a chunk at offset 0 starts a new one. Across the gateway at most
/// [`MAX_UPLOADS`] are received at once, each within
/// [`Config::upload_deadline`] of its first chunk.
#[derive(Default)]
struct Uploads<'a> {
    current: Option<Receiving<'a>>,
    /// An upload refused part-way: its later chunks are dropped unanswered
    /// (the client has its error).
    refused: Option<String>,
}

struct Receiving<'a> {
    rid: String,
    pane: u64,
    size: u64,
    /// Reserved for `size` at once (at most [`MAX_UPLOAD_BYTES`]): never
    /// grown by doubling as chunks arrive.
    bytes: Vec<u8>,
    /// Told by the first bytes; never asked of a file (`ext`).
    kind: Option<ImageKind>,
    /// A file's extension ([`crate::valid_upload_ext`]); `None`: an image.
    ext: Option<String>,
    /// Saved, not pasted.
    hold: bool,
    /// Past it what arrived is dropped ([`Uploads::expire`]).
    deadline: Instant,
    /// Its place among the gateway's [`MAX_UPLOADS`], given back on drop.
    _slot: ConnGuard<'a>,
}

/// The `busy` message of an upload past its deadline.
fn upload_too_slow(noun: &str, deadline: Duration) -> String {
    format!(
        "the {noun} took longer than {} s to arrive; try again",
        deadline.as_secs()
    )
}

/// What an upload carrying `ext` is called in its refusals.
fn upload_noun(ext: Option<&str>) -> &'static str {
    if ext.is_some() { "file" } else { "image" }
}

/// The `busy` message of an image or file for a pane at its prompt.
fn upload_at_prompt(pane: u64, ext: Option<&str>) -> String {
    let what = if ext.is_some() { "a file" } else { "an image" };
    format!("pane {pane} is at its prompt; {what} goes to a running program")
}

impl<'a> Uploads<'a> {
    /// Take one chunk: an ack once the last one is pasted (or at the first
    /// that fails), nothing in between.
    fn chunk<S: Source>(
        &mut self,
        shared: &'a Shared<S>,
        device: &Device,
        rate: &mut Rate,
        c: Chunk,
    ) -> Option<ServerMsg> {
        if c.rid.chars().count() > MAX_REQUEST_ID {
            return Some(ServerMsg::error(
                ErrorCode::BadRequest,
                format!("id is longer than {MAX_REQUEST_ID} characters"),
            ));
        }
        let now = Instant::now();
        if c.offset == 0 {
            self.current = None;
            self.refused = None;
            if !operates(shared, device) {
                return Some(self.refuse(c.rid, ErrorCode::Forbidden, VIEW_ONLY));
            }
            if !rate.allow(now) {
                return Some(self.refuse(c.rid, ErrorCode::Rate, "too many requests; slow down"));
            }
            let noun = upload_noun(c.ext.as_deref());
            if c.ext.as_deref().is_some_and(|e| !valid_upload_ext(e)) {
                return Some(self.refuse(
                    c.rid,
                    ErrorCode::BadRequest,
                    format!("ext holds 1 to {MAX_UPLOAD_EXT} of a-z and 0-9"),
                ));
            }
            if c.size == 0 {
                return Some(self.refuse(
                    c.rid,
                    ErrorCode::BadRequest,
                    format!("the {noun} is empty"),
                ));
            }
            if c.size > MAX_UPLOAD_BYTES {
                return Some(self.refuse(
                    c.rid,
                    ErrorCode::TooLarge,
                    format!("the {noun} is larger than {} MiB", MAX_UPLOAD_BYTES >> 20),
                ));
            }
            // a pane at its prompt is refused now, not after every chunk
            if let Err(e) = shared.source.upload_ready(c.pane) {
                let msg = refused_ack(
                    c.rid.clone(),
                    e,
                    upload_at_prompt(c.pane, c.ext.as_deref()),
                    format!("no pane {}", c.pane),
                );
                return Some(self.refuse_with(c.rid, msg));
            }
            let Some(slot) = upload_slot(&shared.uploads) else {
                return Some(self.refuse(
                    c.rid,
                    ErrorCode::Busy,
                    format!("other {noun}s are arriving; try again in a moment"),
                ));
            };
            let mut bytes = Vec::new();
            // within MAX_UPLOAD_BYTES, checked above
            if bytes.try_reserve_exact(c.size as usize).is_err() {
                return Some(self.refuse(
                    c.rid,
                    ErrorCode::Busy,
                    format!("the desktop cannot hold the {noun} now"),
                ));
            }
            self.current = Some(Receiving {
                rid: c.rid.clone(),
                pane: c.pane,
                size: c.size,
                bytes,
                kind: None,
                ext: c.ext.clone(),
                hold: c.hold,
                deadline: now + shared.config.upload_deadline,
                _slot: slot,
            });
        } else if self.refused.as_deref() == Some(c.rid.as_str()) {
            return None;
        }
        if let Some(msg) = self.expire(shared, now) {
            return Some(msg);
        }
        let fits = self.current.as_ref().is_some_and(|r| {
            r.rid == c.rid
                && r.pane == c.pane
                && r.size == c.size
                && r.ext == c.ext
                && r.hold == c.hold
                && r.bytes.len() as u64 == c.offset
        });
        if !fits {
            return Some(self.refuse(c.rid, ErrorCode::BadRequest, "an upload chunk out of order"));
        }
        use base64::Engine as _;
        let data = match base64::engine::general_purpose::STANDARD.decode(c.data.as_bytes()) {
            Ok(d) if !d.is_empty() && d.len() <= MAX_UPLOAD_CHUNK => d,
            Ok(_) => {
                return Some(self.refuse(
                    c.rid,
                    ErrorCode::BadRequest,
                    format!("a chunk holds 1 to {MAX_UPLOAD_CHUNK} bytes"),
                ));
            }
            Err(_) => {
                return Some(self.refuse(c.rid, ErrorCode::BadRequest, "data is not base64"));
            }
        };
        let r = self.current.as_mut().expect("checked above");
        if r.bytes.len() as u64 + data.len() as u64 > r.size {
            return Some(self.refuse(
                c.rid,
                ErrorCode::BadRequest,
                "more bytes than the upload's size",
            ));
        }
        r.bytes.extend_from_slice(&data);
        let done = r.bytes.len() as u64 == r.size;
        // an image's type from the signature as soon as it has arrived (8
        // bytes, or the whole of a smaller file); a file's bytes are its own
        if r.ext.is_none() && r.kind.is_none() && (r.bytes.len() >= 8 || done) {
            match ImageKind::sniff(&r.bytes) {
                Some(k) => r.kind = Some(k),
                None => {
                    return Some(self.refuse(
                        c.rid,
                        ErrorCode::BadRequest,
                        "not a PNG or JPEG image",
                    ));
                }
            }
        }
        if !done {
            return None;
        }
        let r = self.current.take().expect("checked above");
        // a permission lowered while it arrived
        if !operates(shared, device) {
            return Some(self.refuse(c.rid, ErrorCode::Forbidden, VIEW_ONLY));
        }
        if r.hold {
            let ext = match (r.ext.as_deref(), r.kind) {
                (Some(ext), _) => ext,
                (None, Some(kind)) => kind.extension(),
                (None, None) => unreachable!("an image is sniffed when done"),
            };
            return Some(match shared.source.hold_upload(ext, &r.bytes) {
                Ok(file) => {
                    keep_held(shared, device, &file);
                    ServerMsg::ack_held(c.rid, file)
                }
                Err(e) => refused_ack(c.rid, e, String::new(), format!("no pane {}", r.pane)),
            });
        }
        let delivered = match (r.ext.as_deref(), r.kind) {
            (Some(ext), _) => shared.source.upload_file(r.pane, by(device), ext, &r.bytes),
            (None, Some(kind)) => shared.source.upload(r.pane, by(device), kind, &r.bytes),
            (None, None) => unreachable!("an image is sniffed when done"),
        };
        if delivered.is_ok() {
            used(shared, device, r.pane);
        }
        Some(match delivered {
            Ok(()) => ServerMsg::ack_ok(c.rid),
            Err(e) => refused_ack(
                c.rid,
                e,
                upload_at_prompt(r.pane, r.ext.as_deref()),
                format!("no pane {}", r.pane),
            ),
        })
    }

    /// The image being received, dropped and answered `busy` once past its
    /// deadline (also between chunks: the worker calls it every slice, so
    /// a trickle of chunks holds no memory past it).
    fn expire<S>(&mut self, shared: &Shared<S>, now: Instant) -> Option<ServerMsg> {
        let r = self.current.as_ref().filter(|r| now >= r.deadline)?;
        let rid = r.rid.clone();
        let noun = upload_noun(r.ext.as_deref());
        Some(self.refuse(
            rid,
            ErrorCode::Busy,
            upload_too_slow(noun, shared.config.upload_deadline),
        ))
    }

    /// Drop what arrived of `rid` and answer `code`; its later chunks go
    /// unanswered.
    fn refuse(&mut self, rid: String, code: ErrorCode, msg: impl Into<String>) -> ServerMsg {
        let ack = ServerMsg::ack_err(rid.clone(), code, msg);
        self.refuse_with(rid, ack)
    }

    /// [`Uploads::refuse`] with the ack made already.
    fn refuse_with(&mut self, rid: String, ack: ServerMsg) -> ServerMsg {
        self.current = None;
        self.refused = Some(rid);
        ack
    }
}

/// `file` is `device`'s to attach; past [`MAX_HELD_UPLOADS`] its oldest goes.
fn keep_held<S: Source>(shared: &Shared<S>, device: &Device, file: &str) {
    let oldest = {
        let mut held = shared.held.lock().unwrap();
        held.push((device.id.clone(), file.to_string()));
        let mine = held.iter().filter(|(d, _)| *d == device.id).count();
        (mine > MAX_HELD_UPLOADS)
            .then(|| held.iter().position(|(d, _)| *d == device.id))
            .flatten()
            .map(|i| held.remove(i).1)
    };
    if let Some(f) = oldest {
        shared.source.drop_upload(&f);
    }
}

/// Takes `file` out of what `device` has held; false when it is not its.
fn take_held<S>(shared: &Shared<S>, device: &Device, file: &str) -> bool {
    let mut held = shared.held.lock().unwrap();
    let at = held.iter().position(|(d, f)| *d == device.id && f == file);
    at.map(|i| held.remove(i)).is_some()
}

/// What `attach` and `drop` check first: the id, the permission and the rate
/// (`keys`' limit, shared).
fn held_refusal<S>(
    shared: &Shared<S>,
    device: &Device,
    rate: &mut Rate,
    at: Instant,
    rid: &str,
) -> Option<ServerMsg> {
    if rid.chars().count() > MAX_REQUEST_ID {
        return Some(ServerMsg::error(
            ErrorCode::BadRequest,
            format!("id is longer than {MAX_REQUEST_ID} characters"),
        ));
    }
    if !operates(shared, device) {
        return Some(ServerMsg::ack_err(rid, ErrorCode::Forbidden, VIEW_ONLY));
    }
    (!rate.allow(at))
        .then(|| ServerMsg::ack_err(rid, ErrorCode::Rate, "too many requests; slow down"))
}

/// `attach`: the held `file` pasted into `pane`'s program. Taken before the
/// paste, so two at once paste once; a refused paste gives it back.
fn attach<S: Source>(
    shared: &Shared<S>,
    device: &Device,
    rate: &mut Rate,
    at: Instant,
    rid: String,
    pane: u64,
    file: &str,
) -> ServerMsg {
    if let Some(msg) = held_refusal(shared, device, rate, at, &rid) {
        return msg;
    }
    let pasted = if take_held(shared, device, file) {
        shared.source.attach_upload(pane, by(device), file)
    } else {
        Err(InputError::NoFile)
    };
    match pasted {
        Ok(()) => {
            used(shared, device, pane);
            kick(shared, pane);
            ServerMsg::ack_ok(rid)
        }
        Err(e) => {
            if !matches!(e, InputError::NoFile) {
                keep_held(shared, device, file);
            }
            refused_ack(
                rid,
                e,
                upload_at_prompt(pane, Some(file).filter(|f| !is_image_name(f))),
                format!("no pane {pane}"),
            )
        }
    }
}

/// Whether a held upload's name is an image's (by the extensions
/// [`ImageKind`] gives).
fn is_image_name(file: &str) -> bool {
    [ImageKind::Png, ImageKind::Jpeg].iter().any(|k| {
        file.rsplit_once('.')
            .is_some_and(|(_, e)| e == k.extension())
    })
}

/// `drop`: the held `file` deleted. One that is gone already is no error.
fn drop_held<S: Source>(
    shared: &Shared<S>,
    device: &Device,
    rate: &mut Rate,
    at: Instant,
    rid: String,
    file: &str,
) -> ServerMsg {
    if let Some(msg) = held_refusal(shared, device, rate, at, &rid) {
        return msg;
    }
    if take_held(shared, device, file) {
        shared.source.drop_upload(file);
    }
    ServerMsg::ack_ok(rid)
}

/// One of the gateway's [`MAX_UPLOADS`] places, or none while they are all
/// taken.
fn upload_slot(n: &AtomicUsize) -> Option<ConnGuard<'_>> {
    n.fetch_update(Ordering::AcqRel, Ordering::Acquire, |v| {
        (v < MAX_UPLOADS).then_some(v + 1)
    })
    .ok()
    .map(|_| ConnGuard(n))
}

/// `take` (feature `owner`): the user takes the pane's full-screen program
/// without sending it anything. Permission and rate like `fit`. It has no
/// id: the `owner` of the change answers it, a refusal is an `error`.
fn take<S: Source>(
    shared: &Shared<S>,
    device: &Device,
    rate: &mut Rate,
    at: Instant,
    pane: u64,
) -> Option<ServerMsg> {
    if !operates(shared, device) {
        return Some(ServerMsg::error(ErrorCode::Forbidden, VIEW_ONLY));
    }
    if !rate.allow(at) {
        return Some(ServerMsg::error(
            ErrorCode::Rate,
            "too many requests; slow down",
        ));
    }
    match shared.source.take(pane, &device.id) {
        Ok(()) => {
            used(shared, device, pane);
            None
        }
        // worded as the ack of any refused request
        Err(e) => match refused_ack(
            String::new(),
            e,
            "pane is busy".into(),
            format!("no pane {pane}"),
        ) {
            ServerMsg::Ack { error, message, .. } => Some(ServerMsg::error(
                error.unwrap_or(ErrorCode::Busy),
                message.unwrap_or_default(),
            )),
            other => Some(other),
        },
    }
}

/// `fit`: permission and rate like `keys`, then the size goes to the source
/// as what this device holds of the pane ([`sync_fits`]), on every `fit`:
/// that keeps the desktop's lease.
#[allow(clippy::too_many_arguments)]
fn fit<S: Source>(
    shared: &Shared<S>,
    device: &Device,
    client: u64,
    rate: &mut Rate,
    rid: String,
    pane: u64,
    cols: Option<u16>,
    rows: Option<u16>,
) -> ServerMsg {
    if rid.chars().count() > MAX_REQUEST_ID {
        return ServerMsg::error(
            ErrorCode::BadRequest,
            format!("id is longer than {MAX_REQUEST_ID} characters"),
        );
    }
    if !operates(shared, device) {
        return ServerMsg::ack_err(rid, ErrorCode::Forbidden, VIEW_ONLY);
    }
    if !rate.allow(Instant::now()) {
        return ServerMsg::ack_err(rid, ErrorCode::Rate, "too many requests; slow down");
    }
    let size = match (cols, rows) {
        (Some(c), Some(r)) => Some((
            c.clamp(*FIT_COLS.start(), *FIT_COLS.end()),
            r.clamp(*FIT_ROWS.start(), *FIT_ROWS.end()),
        )),
        (None, None) => None,
        _ => {
            return ServerMsg::ack_err(
                rid,
                ErrorCode::BadRequest,
                "cols and rows are both numbers or both null",
            );
        }
    };
    {
        let mut hub = shared.hub.lock().unwrap();
        let Some(c) = hub.clients.get(&client) else {
            return ServerMsg::ack_err(rid, ErrorCode::NoPane, format!("no pane {pane}"));
        };
        let hold = match size {
            Some(_) if c.pane != Some(pane) => {
                return ServerMsg::ack_err(
                    rid,
                    ErrorCode::BadRequest,
                    "subscribe to the pane first",
                );
            }
            Some((cols, rows)) => Some(Hold::Size(cols, rows)),
            // nothing held: nothing to give back
            None => hub
                .fits
                .contains_key(&(pane, device.id.clone()))
                .then_some(Hold::Release),
        };
        if let Some(hold) = hold {
            hub.fits
                .insert((pane, device.id.clone()), Held { hold, sent: None });
        }
    }
    match sync_fits(shared, Some((pane, &device.id))) {
        Ok(()) => ServerMsg::ack_ok(rid),
        Err(e) => refused_ack(rid, e, "pane is busy".into(), format!("no pane {pane}")),
    }
}

/// `tall` (feature `tall`): an operate device holds the pane's full-screen
/// program [`crate::TALL_ROWS`] tall, a lease renewed by each `on`, or
/// gives its size back; the source refuses unless the device owns it.
fn tall_request<S: Source>(
    shared: &Shared<S>,
    device: &Device,
    rate: &mut Rate,
    rid: String,
    pane: u64,
    on: bool,
) -> ServerMsg {
    if rid.chars().count() > MAX_REQUEST_ID {
        return ServerMsg::error(
            ErrorCode::BadRequest,
            format!("id is longer than {MAX_REQUEST_ID} characters"),
        );
    }
    if !operates(shared, device) {
        return ServerMsg::ack_err(rid, ErrorCode::Forbidden, VIEW_ONLY);
    }
    if !rate.allow(Instant::now()) {
        return ServerMsg::ack_err(rid, ErrorCode::Rate, "too many requests; slow down");
    }
    match shared
        .source
        .tall(pane, &device.id, on.then_some(crate::TALL_ROWS))
    {
        Ok(()) => ServerMsg::ack_ok(rid),
        Err(e) => refused_ack(rid, e, "pane is busy".into(), format!("no pane {pane}")),
    }
}

/// `view`: rate, the clamp, then the source. A device that may only view
/// asks too: the source shows it no program. The answer goes through the
/// connection's queue, in order with the changes [`poll_views`] finds.
#[allow(clippy::too_many_arguments)]
fn want_view<S: Source>(
    shared: &Shared<S>,
    device: &Device,
    client: u64,
    rate: &mut Rate,
    at: Instant,
    pane: u64,
    cols: u16,
    rows: u16,
) -> Option<ServerMsg> {
    if !rate.allow(at) {
        return Some(ServerMsg::error(
            ErrorCode::Rate,
            "too many requests; slow down",
        ));
    }
    let wanted = Wanted {
        pane,
        cols: cols.clamp(*FIT_COLS.start(), *FIT_COLS.end()),
        rows: rows.clamp(*FIT_ROWS.start(), *FIT_ROWS.end()),
        told: None,
    };
    let _serial = shared.view_lock.lock().unwrap();
    {
        let mut hub = shared.hub.lock().unwrap();
        let c = hub.clients.get_mut(&client)?;
        c.views.retain(|w| w.pane != pane);
        if c.views.len() >= crate::MAX_PHONE_VIEWS {
            c.views.remove(0);
        }
        c.views.push(wanted);
    }
    show_view(
        shared,
        client,
        &device.id,
        operates(shared, device),
        &wanted,
        true,
    );
    None
}

/// `unview`: the view closes and nothing more is told of it.
fn drop_view<S: Source>(shared: &Shared<S>, device: &Device, client: u64, pane: u64) {
    let _serial = shared.view_lock.lock().unwrap();
    {
        let mut hub = shared.hub.lock().unwrap();
        if let Some(c) = hub.clients.get_mut(&client) {
            c.views.retain(|w| w.pane != pane);
        }
        // another connection of this phone still shows it
        if hub
            .clients
            .values()
            .any(|c| c.device == device.id && c.views.iter().any(|w| w.pane == pane))
        {
            return;
        }
    }
    let _ = shared.source.unview(pane, &device.id);
}

/// Ask the source how the view `wanted` of `client` stands, and tell the
/// client when that is news ([`Wanted::told`]). The caller holds
/// [`Shared::view_lock`].
fn show_view<S: Source>(
    shared: &Shared<S>,
    client: u64,
    device: &str,
    operate: bool,
    wanted: &Wanted,
    open: bool,
) {
    use crate::protocol::ViewKind;
    let ask = crate::ViewAsk {
        cols: wanted.cols,
        rows: wanted.rows,
        operate,
        open,
    };
    let (now, gone) = match shared.source.view(wanted.pane, device, ask) {
        Ok(v) => (v, false),
        // a window that does not answer keeps what it had
        Err(InputError::Unavailable(why)) if why == NOT_ANSWERING && !open => return,
        Err(e) => (crate::View::default(), e == InputError::NoPane),
    };
    let mut hub = shared.hub.lock().unwrap();
    let Some(c) = hub.clients.get_mut(&client) else {
        return;
    };
    let Some(w) = c.views.iter_mut().find(|w| w.pane == wanted.pane) else {
        return;
    };
    // one that closed because nobody streamed it is no news: the phone asks
    // again when it wants it
    let closed = now.kind != ViewKind::None && now.view.is_none();
    let news = w.told != Some(now) && !(closed && !open);
    if news {
        w.told = Some(now);
    }
    if gone {
        c.views.retain(|w| w.pane != wanted.pane);
    }
    if news {
        c.push(frame(&ServerMsg::View {
            pane: wanted.pane,
            view: now.view,
            kind: if closed { ViewKind::None } else { now.kind },
        }));
    }
}

/// Look at every view a connection wants, and tell what changed.
fn poll_views<S: Source>(shared: &Shared<S>) {
    let wanted: Vec<(u64, String, Permission, u64)> = {
        let hub = shared.hub.lock().unwrap();
        hub.clients
            .iter()
            .filter(|(_, c)| c.end.load(Ordering::Acquire) == LIVE)
            .flat_map(|(id, c)| {
                c.views
                    .iter()
                    .map(|w| (*id, c.device.clone(), c.permission, w.pane))
            })
            .collect()
    };
    for (client, device, permission, pane) in wanted {
        let _serial = shared.view_lock.lock().unwrap();
        // it may have changed, or gone, since
        let now = shared
            .hub
            .lock()
            .unwrap()
            .clients
            .get(&client)
            .and_then(|c| c.views.iter().find(|w| w.pane == pane).copied());
        if let Some(w) = now {
            let operate = permission == Permission::Operate;
            show_view(shared, client, &device, operate, &w, false);
        }
    }
}

/// `say`: permission, rate and limits as `paste`, then the source, which
/// answers once the agent has the whole message.
fn say<S: Source>(
    shared: &Shared<S>,
    device: &Device,
    rate: &mut Rate,
    at: Instant,
    rid: String,
    pane: u64,
    text: &str,
) -> ServerMsg {
    if rid.chars().count() > MAX_REQUEST_ID {
        return ServerMsg::error(
            ErrorCode::BadRequest,
            format!("id is longer than {MAX_REQUEST_ID} characters"),
        );
    }
    if !operates(shared, device) {
        return ServerMsg::ack_err(rid, ErrorCode::Forbidden, VIEW_ONLY);
    }
    if !rate.allow(at) {
        return ServerMsg::ack_err(rid, ErrorCode::Rate, "too many requests; slow down");
    }
    if let Err((code, why)) = check_paste(text) {
        return ServerMsg::ack_err(rid, code, why);
    }
    match shared.source.say(pane, by(device), text) {
        Ok(()) => {
            used(shared, device, pane);
            kick(shared, pane);
            ServerMsg::ack_ok(rid)
        }
        Err(e) => refused_ack(
            rid,
            e,
            format!("no coding agent runs in pane {pane}"),
            format!("no pane {pane}"),
        ),
    }
}

/// Tell the source what the devices hold of its panes ([`Hub::fits`]): what
/// it has not heard yet, `force`'s, a release for a device that let go, and
/// again every [`crate::FIT_RENEW`] what a device that is heard from holds.
/// A device lets go when it follows another pane or none, when its app is
/// not on screen, when it may only view, and when it is not paired any
/// more. One without a connection keeps what it held until the source's
/// lease ([`crate::FIT_LEASE`]) ends, unless the gateway stops. The result
/// is of `force`; what the source has no pane for is dropped.
fn sync_fits<S: Source>(shared: &Shared<S>, force: Option<(u64, &str)>) -> Result<(), InputError> {
    let _serial = shared.fit_lock.lock().unwrap();
    let stopping = shared.stop.load(Ordering::Acquire);
    let paired: HashSet<String> = shared
        .devices
        .lock()
        .unwrap()
        .iter()
        .map(|d| d.id.clone())
        .collect();
    let todo: Vec<(u64, String, Hold)> = {
        let mut hub = shared.hub.lock().unwrap();
        let Hub { clients, fits, .. } = &mut *hub;
        let mut todo = Vec::new();
        fits.retain(|(pane, device), held| {
            let of_device = || clients.values().filter(|c| c.device == *device);
            let age = held.sent.map(|t| t.elapsed());
            if !watches(clients, device, *pane)
                && (stopping
                    || !paired.contains(device)
                    || of_device().any(|c| c.chose || !c.visible))
            {
                held.hold = Hold::Release;
            } else if of_device().next().is_none() && age.is_some_and(|a| a >= crate::FIT_LEASE) {
                return false;
            }
            let renew = shared.config.fit_renew;
            if held.hold == Hold::Release
                || age.is_none()
                || force == Some((*pane, device.as_str()))
                || (age.is_some_and(|a| a >= renew) && of_device().any(|c| c.seen.within(renew)))
            {
                todo.push((*pane, device.clone(), held.hold));
            }
            true
        });
        todo
    };
    let mut result = Ok(());
    for (pane, device, hold) in todo {
        let r = shared.source.fit(pane, &device, hold);
        let key = (pane, device);
        let mut hub = shared.hub.lock().unwrap();
        // a window that did not answer is asked again with the next renewal
        let gone =
            hold == Hold::Release || matches!(r, Err(InputError::NoPane | InputError::Denied));
        // what the device asked for meanwhile stays
        if let Some(held) = hub.fits.get_mut(&key).filter(|h| h.hold == hold) {
            held.sent = Some(Instant::now());
            if gone {
                hub.fits.remove(&key);
            }
        }
        if force == Some((pane, key.1.as_str())) {
            result = r;
        }
    }
    result
}

/// Whether `device` has a connection that follows `pane` with its app on
/// screen, and may operate.
fn watches(clients: &HashMap<u64, Slot>, device: &str, pane: u64) -> bool {
    clients.values().any(|c| {
        c.device == device
            && c.pane == Some(pane)
            && c.visible
            && c.permission == Permission::Operate
    })
}

/// `open`: permission and rate like `run`, a `cwd` that is a folder here
/// (else `bad_request`: a folder deleted since the phone kept it), then the
/// source. On success every connection gets the new topology before the
/// ack, so the client already knows the new pane when it goes there.
fn open<S: Source>(
    shared: &Shared<S>,
    device: &Device,
    rate: &mut Rate,
    rid: String,
    pane: u64,
    kind: OpenKind,
    cwd: Option<&str>,
) -> ServerMsg {
    if rid.chars().count() > MAX_REQUEST_ID {
        return ServerMsg::error(
            ErrorCode::BadRequest,
            format!("id is longer than {MAX_REQUEST_ID} characters"),
        );
    }
    if !operates(shared, device) {
        return ServerMsg::ack_err(rid, ErrorCode::Forbidden, VIEW_ONLY);
    }
    if !rate.allow(Instant::now()) {
        return ServerMsg::ack_err(rid, ErrorCode::Rate, "too many requests; slow down");
    }
    if let Some(Err(why)) = cwd.map(crate::start_folder) {
        return ServerMsg::ack_err(rid, ErrorCode::BadRequest, why);
    }
    opened(
        shared,
        rid,
        shared.source.open(pane, &device.name, kind, cwd),
        || format!("no pane {pane}"),
    )
}

/// `close` and `restart`: permission and rate like `open`, then the source
/// (`act`). On success every connection gets the new topology before the ack.
fn ends<S: Source>(
    shared: &Shared<S>,
    device: &Device,
    rate: &mut Rate,
    rid: String,
    pane: u64,
    act: impl FnOnce() -> Result<(), InputError>,
) -> ServerMsg {
    if rid.chars().count() > MAX_REQUEST_ID {
        return ServerMsg::error(
            ErrorCode::BadRequest,
            format!("id is longer than {MAX_REQUEST_ID} characters"),
        );
    }
    if !operates(shared, device) {
        return ServerMsg::ack_err(rid, ErrorCode::Forbidden, VIEW_ONLY);
    }
    if !rate.allow(Instant::now()) {
        return ServerMsg::ack_err(rid, ErrorCode::Rate, "too many requests; slow down");
    }
    match act() {
        Ok(()) => {
            push_topology(shared);
            ServerMsg::ack_ok(rid)
        }
        Err(e) => opened(shared, rid, Err(e), || format!("no pane {pane}")),
    }
}

/// `move`: permission as `open`, rate like `fit` (a screen reader's Move up /
/// down repeats quickly), then the source. On success every connection gets
/// the new topology before the ack.
fn move_to<S: Source>(
    shared: &Shared<S>,
    device: &Device,
    rate: &mut Rate,
    rid: String,
    pane: u64,
    kind: MoveKind,
    to: usize,
) -> ServerMsg {
    if rid.chars().count() > MAX_REQUEST_ID {
        return ServerMsg::error(
            ErrorCode::BadRequest,
            format!("id is longer than {MAX_REQUEST_ID} characters"),
        );
    }
    if !operates(shared, device) {
        return ServerMsg::ack_err(rid, ErrorCode::Forbidden, VIEW_ONLY);
    }
    if !rate.allow(Instant::now()) {
        return ServerMsg::ack_err(rid, ErrorCode::Rate, "too many requests; slow down");
    }
    match shared.source.move_to(pane, &device.name, kind, to) {
        Ok(()) => {
            push_topology(shared);
            ServerMsg::ack_ok(rid)
        }
        Err(e) => opened(shared, rid, Err(e), || format!("no pane {pane}")),
    }
}

/// `start`: permission and rate like `open`, then the source (which
/// refuses unless the computer allows shells while Rift is closed).
fn start<S: Source>(
    shared: &Shared<S>,
    device: &Device,
    rate: &mut Rate,
    rid: String,
) -> ServerMsg {
    if rid.chars().count() > MAX_REQUEST_ID {
        return ServerMsg::error(
            ErrorCode::BadRequest,
            format!("id is longer than {MAX_REQUEST_ID} characters"),
        );
    }
    if !operates(shared, device) {
        return ServerMsg::ack_err(rid, ErrorCode::Forbidden, VIEW_ONLY);
    }
    if !rate.allow(Instant::now()) {
        return ServerMsg::ack_err(rid, ErrorCode::Rate, "too many requests; slow down");
    }
    opened(shared, rid, shared.source.start(&device.name), || {
        "no shell started".into()
    })
}

/// The ack of `open` and `start`: on success every connection gets the new
/// topology first.
fn opened<S: Source>(
    shared: &Shared<S>,
    rid: String,
    result: Result<u64, InputError>,
    no_pane: impl FnOnce() -> String,
) -> ServerMsg {
    match result {
        Ok(new) => {
            push_topology(shared);
            ServerMsg::ack_opened(rid, new)
        }
        Err(e) => {
            let no_pane = if matches!(e, InputError::NoPane) {
                no_pane()
            } else {
                String::new()
            };
            refused_ack(rid, e, "the desktop is busy".into(), no_pane)
        }
    }
}

/// Send the source's topology to every connection now when it changed
/// (the poll loop's, without waiting for the next poll).
fn push_topology<S: Source>(shared: &Shared<S>) {
    let windows = crate::bound_topology(shared.source.topology());
    let failed = crate::bound_failed(shared.source.failed());
    let f = frame(&ServerMsg::Topology { windows, failed });
    shared.hub.lock().unwrap().publish_topology(f);
}

/// The `forbidden` ack's message for a view device.
const VIEW_ONLY: &str = "this device may only view";

/// A client message's type alone: what tells an `upload` chunk, the only
/// message that may pass [`MAX_CLIENT_MESSAGE`], before it is parsed.
#[derive(serde::Deserialize)]
struct MsgType<'a> {
    t: &'a str,
}

/// `device` may operate, by the permission it connected with and the one
/// as of now (the connection closes within a second of a change, but
/// nothing runs in between on the old one). The file is read again only
/// when its stamp changed (every write replaces it).
fn operates<S>(shared: &Shared<S>, device: &Device) -> bool {
    device.permission == Permission::Operate
        && registered(shared, |d| {
            d.id == device.id && d.permission == Permission::Operate
        })
}

/// Whether `devices.json` has a device now that `is` accepts.
fn registered<S>(shared: &Shared<S>, is: impl Fn(&Device) -> bool) -> bool {
    let dir = &shared.config.dir;
    let Some(stamp) = registry::devices_stamp(dir) else {
        return false;
    };
    let mut cache = shared.permissions.lock().unwrap();
    if cache.as_ref().is_none_or(|(s, _)| *s != stamp) {
        // read, then stamped as of before the read: a write in between
        // only makes the next call read again
        *cache = registry::devices(dir).ok().map(|all| (stamp, all));
    }
    cache.as_ref().is_some_and(|(_, all)| all.iter().any(is))
}

/// A `run` command: one line, no control characters, at most
/// [`MAX_COMMAND`] bytes, not blank.
fn check_command(command: &str) -> Result<(), (ErrorCode, String)> {
    if command.len() > MAX_COMMAND {
        return Err((
            ErrorCode::TooLarge,
            format!("the command is longer than {MAX_COMMAND} bytes"),
        ));
    }
    if command.chars().any(char::is_control) {
        return Err((
            ErrorCode::BadRequest,
            "the command may not contain a newline or a control character".into(),
        ));
    }
    if command.trim().is_empty() {
        return Err((ErrorCode::BadRequest, "the command is empty".into()));
    }
    Ok(())
}

/// A `text`: one line without control characters (C0, DEL, C1), 1 to
/// [`MAX_TEXT`] bytes.
fn check_text(text: &str) -> Result<(), (ErrorCode, String)> {
    if text.len() > MAX_TEXT {
        return Err((
            ErrorCode::TooLarge,
            format!("the text is longer than {MAX_TEXT} bytes"),
        ));
    }
    if text.chars().any(char::is_control) {
        return Err((
            ErrorCode::BadRequest,
            "the text may not contain a control character (send enter, tab, … as keys)".into(),
        ));
    }
    if text.is_empty() {
        return Err((ErrorCode::BadRequest, "the text is empty".into()));
    }
    Ok(())
}

/// A `paste`: 1 to [`MAX_PASTE`] bytes, with line breaks and tabs the only
/// control characters (no escape sequence can leave the paste).
fn check_paste(text: &str) -> Result<(), (ErrorCode, String)> {
    if text.len() > MAX_PASTE {
        return Err((
            ErrorCode::TooLarge,
            format!("the text is longer than {MAX_PASTE} bytes"),
        ));
    }
    if text
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        return Err((
            ErrorCode::BadRequest,
            "a paste may hold only line breaks and tabs as control characters".into(),
        ));
    }
    if text.is_empty() {
        return Err((ErrorCode::BadRequest, "the text is empty".into()));
    }
    Ok(())
}

/// `screen`: set the mode of this connection's subscription. `off` sends
/// `screen_end` (after any screen already written); `auto` / `on` start
/// over with a full screen, and a screen the client shows ends when the
/// new mode has none (`on` to `auto` on the primary screen).
fn set_screen<S>(shared: &Shared<S>, id: u64, pane: u64, mode: ScreenMode) -> Option<ServerMsg> {
    let mut hub = shared.hub.lock().unwrap();
    let c = hub.clients.get_mut(&id)?;
    // the `subscribe` just before it failed (a pane that closed while the
    // app was away) and already said `no_pane`
    if c.pane.is_none() && c.refused == Some(pane) {
        return None;
    }
    if c.pane != Some(pane) {
        return Some(ServerMsg::error(
            ErrorCode::BadRequest,
            format!("pane {pane} is not the subscribed pane"),
        ));
    }
    let was = std::mem::replace(&mut c.screen, mode);
    let showing = c.out.showing;
    c.out.restart(mode != ScreenMode::Off && showing);
    if mode == ScreenMode::Off && was != ScreenMode::Off {
        c.push(frame(&ServerMsg::ScreenEnd { pane }));
    }
    None
}

/// `output`: rate, validation, then the source; the page bounded again
/// here ([`crate::bound_page`]). Any device may page.
fn output<S: Source>(
    shared: &Shared<S>,
    rate: &mut Rate,
    rid: String,
    pane: u64,
    block: u64,
    from: u64,
    limit: usize,
) -> ServerMsg {
    if rid.chars().count() > MAX_REQUEST_ID {
        return ServerMsg::error(
            ErrorCode::BadRequest,
            format!("id is longer than {MAX_REQUEST_ID} characters"),
        );
    }
    if !rate.allow(Instant::now()) {
        return ServerMsg::ack_err(rid, ErrorCode::Rate, "too many requests; slow down");
    }
    if !(1..=MAX_OUTPUT_PAGE_LINES).contains(&limit) {
        return ServerMsg::ack_err(
            rid,
            ErrorCode::BadRequest,
            format!("limit is 1 to {MAX_OUTPUT_PAGE_LINES} lines"),
        );
    }
    match shared.source.output(pane, block, from, limit) {
        Ok(page) => ServerMsg::Output {
            id: rid,
            pane,
            block,
            from: page.from,
            text: crate::bound_page(&page.text, limit).to_string(),
            total: page.total,
        },
        Err(OutputError::NoBlock) => ServerMsg::ack_err(
            rid,
            ErrorCode::NoBlock,
            format!("block {block} is not in pane {pane}"),
        ),
        Err(OutputError::NoPane) => {
            ServerMsg::ack_err(rid, ErrorCode::NoPane, format!("no pane {pane}"))
        }
        Err(OutputError::Unavailable(e)) => ServerMsg::ack_err(
            rid,
            ErrorCode::NoPane,
            format!("pane {pane} unavailable: {e}"),
        ),
    }
}

/// `history`: the id's bound, the rate, then lines `from` … `to - 1` of the
/// pane's numbered lines, at most [`MAX_HISTORY_LINES`] (a longer range
/// keeps its end, the lines nearest the screen) and at most a gateway
/// frame (lines leave from the start until it fits).
fn history<S: Source>(
    shared: &Shared<S>,
    rate: &mut Rate,
    rid: String,
    pane: u64,
    epoch: u64,
    from: u64,
    to: u64,
) -> ServerMsg {
    if rid.chars().count() > MAX_REQUEST_ID {
        return ServerMsg::error(
            ErrorCode::BadRequest,
            format!("id is longer than {MAX_REQUEST_ID} characters"),
        );
    }
    if !rate.allow(Instant::now()) {
        return ServerMsg::ack_err(rid, ErrorCode::Rate, "too many requests; slow down");
    }
    if from >= to {
        return ServerMsg::ack_err(rid, ErrorCode::BadRequest, "from must be below to");
    }
    let from = from.max(to - to.min(MAX_HISTORY_LINES));
    match shared.source.history(pane, epoch, from, to) {
        Ok(mut page) => {
            // a source answering more than asked keeps the lines nearest `to`
            let over = page.lines.len().saturating_sub(MAX_HISTORY_LINES as usize);
            cut_history(&mut page, over);
            loop {
                let msg = ServerMsg::History {
                    id: rid.clone(),
                    pane,
                    epoch: page.epoch,
                    first: page.first,
                    from: page.from,
                    lines: page.lines.clone(),
                    rules: page.rules.clone(),
                };
                if page.lines.len() <= 1 || frame(&msg).len() <= MAX_GATEWAY_MESSAGE {
                    return msg;
                }
                let half = page.lines.len() / 2;
                cut_history(&mut page, half);
            }
        }
        Err(OutputError::NoPane | OutputError::NoBlock) => {
            ServerMsg::ack_err(rid, ErrorCode::NoPane, format!("no pane {pane}"))
        }
        Err(OutputError::Unavailable(e)) => ServerMsg::ack_err(
            rid,
            ErrorCode::NoPane,
            format!("pane {pane} unavailable: {e}"),
        ),
    }
}

/// Drop the first `n` lines of `page`, its rules following them.
fn cut_history(page: &mut crate::HistoryPage, n: usize) {
    if n == 0 {
        return;
    }
    let n = n.min(page.lines.len());
    page.lines.drain(..n);
    page.from += n as u64;
    page.rules = page
        .rules
        .iter()
        .filter(|(i, _)| *i as usize >= n)
        .map(|(i, c)| (*i - n as u16, c.clone()))
        .collect();
}

/// The `ack` for a chip request the window could not answer.
fn chip_error(rid: String, pane: u64, e: OutputError) -> ServerMsg {
    match e {
        OutputError::NoBlock => {
            ServerMsg::ack_err(rid, ErrorCode::NoBlock, "no such change in the repository")
        }
        OutputError::NoPane => {
            ServerMsg::ack_err(rid, ErrorCode::NoPane, format!("no pane {pane}"))
        }
        OutputError::Unavailable(e) => ServerMsg::ack_err(
            rid,
            ErrorCode::NoPane,
            format!("pane {pane} unavailable: {e}"),
        ),
    }
}

/// The id check and the rate (`output`'s) every chip request goes through.
fn chip_admit(rid: &str, rate: &mut Rate) -> Option<ServerMsg> {
    if rid.chars().count() > MAX_REQUEST_ID {
        return Some(ServerMsg::error(
            ErrorCode::BadRequest,
            format!("id is longer than {MAX_REQUEST_ID} characters"),
        ));
    }
    if !rate.allow(Instant::now()) {
        return Some(ServerMsg::ack_err(
            rid,
            ErrorCode::Rate,
            "too many requests; slow down",
        ));
    }
    None
}

/// `dirs` / `branches` / `changes`: a prompt chip's menu, bounded.
fn menu<S: Source>(
    shared: &Shared<S>,
    rate: &mut Rate,
    rid: String,
    pane: u64,
    kind: MenuKind,
) -> ServerMsg {
    if let Some(refused) = chip_admit(&rid, rate) {
        return refused;
    }
    match shared.source.menu(pane, kind) {
        Ok(m) => match (kind, crate::bound_menu(m)) {
            (MenuKind::Dirs, (Menu::Dirs { cwd, parent, dirs }, more)) => ServerMsg::Dirs {
                id: rid,
                pane,
                cwd,
                parent,
                dirs,
                more,
            },
            (MenuKind::Branches, (Menu::Branches { current, branches }, more)) => {
                ServerMsg::Branches {
                    id: rid,
                    pane,
                    current,
                    branches,
                    more,
                }
            }
            (MenuKind::Changes, (Menu::Changes { branch, files }, more)) => ServerMsg::Changes {
                id: rid,
                pane,
                branch,
                files,
                more,
            },
            (kind, (Menu::Chip { detail }, more)) if chip_kind_of(&detail) == Some(kind) => {
                ServerMsg::Chip {
                    id: rid,
                    pane,
                    detail,
                    more,
                }
            }
            _ => ServerMsg::ack_err(
                rid,
                ErrorCode::NoPane,
                format!("pane {pane} answered another menu"),
            ),
        },
        Err(e) => chip_error(rid, pane, e),
    }
}

/// `dirs` with a `path`: another folder's sub-directories, for browsing
/// before a `cd` (the phone's Change folder sheet). Operate devices only:
/// it lists any folder, as path completion does. Read here, in the gateway
/// (the same user's file system), not through the window.
fn dirs_at<S: Source>(
    shared: &Shared<S>,
    device: &Device,
    rate: &mut Rate,
    rid: String,
    pane: u64,
    path: &str,
) -> ServerMsg {
    if let Some(refused) = chip_admit(&rid, rate) {
        return refused;
    }
    if !operates(shared, device) {
        return ServerMsg::ack_err(rid, ErrorCode::Forbidden, VIEW_ONLY);
    }
    match crate::list_dirs(path) {
        Ok(m) => match crate::bound_menu(m) {
            (Menu::Dirs { cwd, parent, dirs }, more) => ServerMsg::Dirs {
                id: rid,
                pane,
                cwd,
                parent,
                dirs,
                more,
            },
            _ => unreachable!("list_dirs answers a folder menu"),
        },
        Err(why) => ServerMsg::ack_err(rid, ErrorCode::BadRequest, why),
    }
}

/// The `chip` request's kind an answer is of.
fn chip_kind_of(detail: &crate::protocol::ChipDetail) -> Option<MenuKind> {
    use crate::protocol::ChipDetail as D;
    Some(match detail {
        D::Pr { .. } => MenuKind::Pr,
        D::Python { .. } => MenuKind::Python,
        D::Php { .. } => MenuKind::Php,
        D::Docker { .. } => MenuKind::Docker,
        D::Elapsed { .. } => MenuKind::Elapsed,
    })
}

/// `chip`: the menu of a pull request, interpreter, Docker or Time on tab
/// chip (the folder, branch and changes chips have their own requests).
fn chip<S: Source>(
    shared: &Shared<S>,
    rate: &mut Rate,
    rid: String,
    pane: u64,
    kind: MenuKind,
) -> ServerMsg {
    if matches!(
        kind,
        MenuKind::Dirs | MenuKind::Branches | MenuKind::Changes
    ) {
        return ServerMsg::ack_err(
            rid,
            ErrorCode::BadRequest,
            "kind is pr, python, php, docker or elapsed",
        );
    }
    menu(shared, rate, rid, pane, kind)
}

/// `usage`: what every pane uses, bounded. A read: `view` devices may ask.
fn usage<S: Source>(shared: &Shared<S>, rate: &mut Rate, rid: String) -> ServerMsg {
    if let Some(refused) = chip_admit(&rid, rate) {
        return refused;
    }
    let mut panes = shared.source.usage();
    let more = panes.len() > crate::MAX_USAGE_PANES;
    panes.truncate(crate::MAX_USAGE_PANES);
    ServerMsg::Usage {
        id: rid,
        panes,
        more,
    }
}

/// `ai_limits`: the AI accounts and their limits, bounded. A read: `view`
/// devices may ask.
fn ai_limits<S: Source>(shared: &Shared<S>, rate: &mut Rate, rid: String) -> ServerMsg {
    if let Some(refused) = chip_admit(&rid, rate) {
        return refused;
    }
    if !shared.source.has_ai_limits() {
        return ServerMsg::ack_err(rid, ErrorCode::BadRequest, "this computer has no AI limits");
    }
    match shared.source.ai_limits() {
        Some(accounts) => ServerMsg::AiLimits {
            id: rid,
            accounts: crate::bound_ai_limits(accounts),
        },
        None => ServerMsg::ack_err(rid, ErrorCode::Busy, "Rift did not answer"),
    }
}

/// `reset_elapsed`: permission and rate like `open`, then the source.
fn reset_elapsed<S: Source>(
    shared: &Shared<S>,
    device: &Device,
    rate: &mut Rate,
    rid: String,
    pane: u64,
) -> ServerMsg {
    if rid.chars().count() > MAX_REQUEST_ID {
        return ServerMsg::error(
            ErrorCode::BadRequest,
            format!("id is longer than {MAX_REQUEST_ID} characters"),
        );
    }
    if !operates(shared, device) {
        return ServerMsg::ack_err(rid, ErrorCode::Forbidden, VIEW_ONLY);
    }
    if !rate.allow(Instant::now()) {
        return ServerMsg::ack_err(rid, ErrorCode::Rate, "too many requests; slow down");
    }
    match shared.source.reset_elapsed(pane, &device.name) {
        Ok(()) => {
            push_topology(shared);
            ServerMsg::ack_ok(rid)
        }
        Err(e) => opened(shared, rid, Err(e), || format!("no pane {pane}")),
    }
}

/// `complete`: the desktop's completions and history for a command line,
/// bounded. Operate devices only: history can hold secrets typed on a
/// command line, and path completion lists any folder.
fn complete<S: Source>(
    shared: &Shared<S>,
    device: &Device,
    rate: &mut Rate,
    rid: String,
    pane: u64,
    line: String,
    cursor: usize,
) -> ServerMsg {
    if let Some(refused) = chip_admit(&rid, rate) {
        return refused;
    }
    if !operates(shared, device) {
        return ServerMsg::ack_err(rid, ErrorCode::Forbidden, VIEW_ONLY);
    }
    if line.len() > crate::MAX_COMPLETE_LINE {
        return ServerMsg::ack_err(
            rid,
            ErrorCode::BadRequest,
            format!("line is longer than {} bytes", crate::MAX_COMPLETE_LINE),
        );
    }
    if !line.is_char_boundary(cursor) {
        return ServerMsg::ack_err(
            rid,
            ErrorCode::BadRequest,
            "cursor is outside the line or inside a character",
        );
    }
    match shared.source.complete(pane, &line, cursor) {
        Ok(page) => {
            let (page, more) = crate::bound_complete(page);
            ServerMsg::Complete {
                id: rid,
                pane,
                items: page.items,
                history: page.history,
                more,
            }
        }
        Err(e) => chip_error(rid, pane, e),
    }
}

/// `diff`: one changed file's lines, bounded. An untracked file's lines
/// (its whole content: a `.env`, a key) go to operate devices only.
fn diff<S: Source>(
    shared: &Shared<S>,
    device: &Device,
    rate: &mut Rate,
    rid: String,
    pane: u64,
    path: String,
    staged: bool,
) -> ServerMsg {
    if let Some(refused) = chip_admit(&rid, rate) {
        return refused;
    }
    if path.is_empty() || path.len() > MAX_DIFF_PATH {
        return ServerMsg::ack_err(
            rid,
            ErrorCode::BadRequest,
            format!("path is 1 to {MAX_DIFF_PATH} bytes"),
        );
    }
    match shared.source.diff(pane, &path, staged) {
        Ok(page) if page.untracked && !operates(shared, device) => ServerMsg::ack_err(
            rid,
            ErrorCode::Forbidden,
            "an untracked file's content needs a device that may operate",
        ),
        Ok(page) => {
            let binary = page.binary;
            let (lines, truncated) = crate::bound_diff(page);
            ServerMsg::Diff {
                id: rid,
                pane,
                path,
                staged,
                binary,
                truncated,
                lines,
            }
        }
        Err(e) => chip_error(rid, pane, e),
    }
}

/// `keys` names: 1 to [`MAX_KEYS`], each one of [`Key`]'s.
fn parse_keys(names: &[String]) -> Result<Vec<Key>, (ErrorCode, String)> {
    if names.len() > MAX_KEYS {
        return Err((
            ErrorCode::TooLarge,
            format!("more than {MAX_KEYS} keys in one message"),
        ));
    }
    if names.is_empty() {
        return Err((ErrorCode::BadRequest, "no keys".into()));
    }
    names
        .iter()
        .map(|n| {
            Key::parse(n).ok_or_else(|| {
                let shown: String = n.chars().take(32).collect();
                (ErrorCode::BadRequest, format!("unknown key {shown:?}"))
            })
        })
        .collect()
}

/// Follow `pane`: queue a replay or a snapshot, or answer with an error.
fn subscribe<S: Source>(
    shared: &Shared<S>,
    id: u64,
    pane: u64,
    after: Option<u64>,
) -> Option<ServerMsg> {
    let fresh = refresh(shared, pane);
    let mut guard = shared.hub.lock().unwrap();
    let hub = &mut *guard;
    let Some(feed) = hub
        .feeds
        .get(&pane)
        .filter(|_| fresh != Err(SourceError::NoPane))
    else {
        if let Some(c) = hub.clients.get_mut(&id) {
            c.follow(None);
            c.refused = Some(pane);
        }
        let why = match fresh {
            Err(SourceError::Unavailable(e)) => format!("pane {pane} unavailable: {e}"),
            _ => format!("no pane {pane}"),
        };
        return Some(ServerMsg::error(ErrorCode::NoPane, why));
    };
    let frames = after
        .and_then(|a| feed.replay(a))
        .unwrap_or_else(|| vec![feed.snapshot(pane)]);
    let c = hub.clients.get_mut(&id)?;
    c.follow(Some(pane));
    for f in frames {
        c.push(f);
    }
    None
}

fn older<S: Source>(shared: &Shared<S>, pane: u64, before: u64) -> ServerMsg {
    match shared.source.blocks(pane, Some(before), MAX_BLOCKS) {
        Ok(Page {
            mut blocks,
            has_older,
            ..
        }) => {
            crate::bound_blocks(&mut blocks);
            let (blocks, trimmed) = fit_newest(&blocks, |blocks| ServerMsg::Older {
                pane,
                blocks,
                has_older: true,
            });
            // a paged block is reported when it is trimmed later
            if let Some(feed) = shared.hub.lock().unwrap().feeds.get_mut(&pane) {
                feed.track(blocks.iter().map(|b| b.id));
            }
            ServerMsg::Older {
                pane,
                blocks,
                has_older: has_older || trimmed,
            }
        }
        Err(SourceError::NoPane) => ServerMsg::error(ErrorCode::NoPane, format!("no pane {pane}")),
        Err(SourceError::Unavailable(e)) => {
            ServerMsg::error(ErrorCode::NoPane, format!("pane {pane} unavailable: {e}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(id: u64, output: &str) -> Block {
        Block {
            id,
            command: format!("cmd {id}"),
            state: BlockState::Done,
            exit: Some(0),
            duration_ms: 1,
            cwd: None,
            branch: None,
            output: output.into(),
            dropped: 0,
            restored: false,
        }
    }

    #[test]
    fn diff_upserts_changes_and_reports_removals() {
        let mut feed = Feed::new(page(vec![block(1, "a"), block(2, "b")], false));
        assert!(
            feed.apply(5, page(vec![block(1, "a"), block(2, "b")], false))
                .is_empty()
        );
        let frames = feed.apply(5, page(vec![block(2, "b2"), block(3, "c")], false));
        assert_eq!(frames.len(), 1);
        let v: serde_json::Value = serde_json::from_str(&frames[0]).unwrap();
        assert_eq!(v["seq"], 1);
        assert_eq!(v["removed"], serde_json::json!([1]));
        let ids: Vec<u64> = v["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| b["id"].as_u64().unwrap())
            .collect();
        assert_eq!(ids, [2, 3]);
        // paged out below the window (older ones exist): not removed
        let frames = feed.apply(5, page(vec![block(3, "c"), block(4, "d")], true));
        let v: serde_json::Value = serde_json::from_str(&frames[0]).unwrap();
        assert_eq!(v["removed"], serde_json::json!([]));
        // trimmed below the pane's oldest block: removed, and only once
        let mut p = page(vec![block(3, "c"), block(4, "d")], true);
        p.oldest = Some(3);
        let v: serde_json::Value = serde_json::from_str(&feed.apply(5, p.clone())[0]).unwrap();
        assert_eq!(v["removed"], serde_json::json!([2]));
        assert!(feed.apply(5, p).is_empty());
    }

    /// A page whose oldest block is the first one, or older when `has_older`.
    fn page(blocks: Vec<Block>, has_older: bool) -> Page {
        let oldest = if has_older {
            Some(0)
        } else {
            blocks.first().map(|b| b.id)
        };
        Page {
            blocks,
            has_older,
            oldest,
        }
    }

    #[test]
    fn tracked_ids_are_bounded() {
        let mut feed = Feed::new(page(vec![block(u64::MAX, "")], true));
        feed.track(0..(MAX_TRACKED as u64 * 2));
        assert_eq!(feed.known.len(), MAX_TRACKED);
        assert!(feed.known.contains(&u64::MAX), "the window is kept");
        assert!(!feed.known.contains(&0), "the lowest go first");
    }

    #[test]
    fn a_running_clock_alone_is_not_a_change() {
        let mut running = block(7, "1\n");
        running.state = BlockState::Running;
        running.exit = None;
        let mut feed = Feed::new(page(vec![running.clone()], false));
        running.duration_ms = 900;
        assert!(feed.apply(1, page(vec![running.clone()], false)).is_empty());
        assert_eq!(feed.snapshot(1).matches("\"duration_ms\":900").count(), 1);
        running.output = "1\n2\n".into();
        assert_eq!(feed.apply(1, page(vec![running.clone()], false)).len(), 1);
        // finishing changes the state: an update with the final duration
        running.state = BlockState::Done;
        running.exit = Some(0);
        assert_eq!(feed.apply(1, page(vec![running], false)).len(), 1);
    }

    #[test]
    fn replay_needs_a_contiguous_ring() {
        let mut feed = Feed::new(page(Vec::new(), false));
        for i in 0..(REPLAY_RING as u64 + 10) {
            feed.apply(1, page(vec![block(1, &i.to_string())], false));
        }
        assert_eq!(feed.seq, REPLAY_RING as u64 + 10);
        assert_eq!(feed.replay(feed.seq).unwrap().len(), 0);
        assert_eq!(feed.replay(feed.seq - 3).unwrap().len(), 3);
        assert_eq!(feed.replay(10).unwrap().len(), REPLAY_RING);
        assert!(feed.replay(9).is_none(), "seq 10 fell out of the ring");
        assert!(
            feed.replay(feed.seq + 1).is_none(),
            "from another gateway run"
        );
    }

    #[test]
    fn large_updates_and_snapshots_fit_a_frame() {
        let big = "x".repeat(crate::MAX_OUTPUT_BYTES);
        let blocks: Vec<Block> = (1..=30).map(|i| block(i, &big)).collect();
        let mut feed = Feed::new(page(Vec::new(), false));
        let frames = feed.apply(1, page(blocks, false));
        assert!(frames.len() > 1);
        assert!(frames.iter().all(|f| f.len() <= MAX_GATEWAY_MESSAGE));
        let total: usize = frames
            .iter()
            .map(|f| {
                let v: serde_json::Value = serde_json::from_str(f).unwrap();
                v["blocks"].as_array().unwrap().len()
            })
            .sum();
        assert_eq!(total, 30);
        assert_eq!(feed.seq, frames.len() as u64);
        let snap = feed.snapshot(1);
        assert!(snap.len() <= MAX_GATEWAY_MESSAGE);
        let v: serde_json::Value = serde_json::from_str(&snap).unwrap();
        assert_eq!(v["has_older"], true);
        assert_eq!(v["blocks"].as_array().unwrap().last().unwrap()["id"], 30);
    }

    fn running(id: u64) -> Block {
        Block {
            state: BlockState::Running,
            exit: None,
            ..block(id, "")
        }
    }

    #[test]
    fn page_messages_split_heavily_coloured_rows_under_the_size_bound() {
        use crate::stitch::{Area, Frame, Page};
        // a full-width screen in a different colour per cell: about 10 KiB a row
        let lines: Vec<Vec<Run>> = (0..120)
            .map(|r| {
                (0..300)
                    .map(|c| Run {
                        text: char::from(b'a' + ((r + c) % 26) as u8).to_string(),
                        fg: Some(format!("{:06x}", r * 300 + c)),
                        bg: Some("101010".into()),
                        flags: 1,
                    })
                    .collect()
            })
            .collect();
        let page = Page::new(
            Area {
                rows: 0..120,
                cols: 0..300,
            },
            &Frame::new(&lines, 120, 300),
        );
        let msgs = page_messages(
            12,
            1,
            Some(&page),
            true,
            &NewRows::default(),
            [false; 2],
            PageState::Ok,
        );
        assert!(msgs.len() > 1, "one {} byte message", frame(&msgs[0]).len());
        let mut next = 0i64;
        for m in &msgs {
            let f = frame(m);
            assert!(
                f.len() < crate::PAGE_CHUNK_BYTES + 4096,
                "{} bytes",
                f.len()
            );
            let ServerMsg::Page { from, lines, .. } = m else {
                panic!()
            };
            assert_eq!(*from, next);
            next += lines.len() as i64;
        }
        assert_eq!(next, 120);
    }

    #[test]
    fn new_rows_keep_apart_spans_apart_and_join_the_ones_that_touch() {
        let mut n = NewRows::default();
        n.add(-40, 40);
        n.add(100, 2);
        assert_eq!(n.0, vec![(-40, 0), (100, 102)]);
        // a run of rows added further up touches the first span
        n.add(-90, 50);
        assert_eq!(n.0, vec![(-90, 0), (100, 102)]);
        // one that bridges both joins them
        n.add(-5, 106);
        assert_eq!(n.0, vec![(-90, 102)]);
        n.add(7, 0);
        assert_eq!(n.0, vec![(-90, 102)]);
    }

    #[test]
    fn page_messages_send_only_the_rows_a_job_added_at_each_end() {
        use crate::stitch::{Area, Frame, Page};
        let lines: Vec<Vec<Run>> = (0..10)
            .map(|r| {
                vec![Run {
                    text: format!("row {r}"),
                    fg: None,
                    bg: None,
                    flags: 0,
                }]
            })
            .collect();
        let page = Page::new(
            Area {
                rows: 0..10,
                cols: 0..20,
            },
            &Frame::new(&lines, 10, 20),
        );
        // rows 0..3 came in at the top and 8..10 at the bottom of a page the phone has
        let mut added = NewRows::default();
        added.add(0, 3);
        added.add(8, 2);
        let msgs = page_messages(12, 1, Some(&page), false, &added, [false; 2], PageState::Ok);
        let sent: Vec<(i64, usize)> = msgs
            .iter()
            .map(|m| match m {
                ServerMsg::Page { from, lines, .. } => (*from, lines.len()),
                _ => panic!(),
            })
            .collect();
        assert_eq!(sent, vec![(0, 3), (8, 2)]);
    }

    fn done_ids(msgs: &[ServerMsg]) -> Vec<u64> {
        msgs.iter()
            .map(|m| match m {
                ServerMsg::Done { block, .. } => *block,
                other => panic!("{other:?}"),
            })
            .collect()
    }

    #[test]
    fn done_is_reported_once_including_commands_never_seen_running() {
        let mut t = DoneTracker::default();
        // a fresh pane: its first command is block 0
        assert!(t.observe(7, &[]).is_empty());
        assert_eq!(done_ids(&t.observe(7, &[block(0, "")])), [0]);
        assert!(t.observe(7, &[block(0, "")]).is_empty());
        // first sight: history is not reported
        assert!(
            t.observe(1, &[block(1, ""), block(2, ""), running(3)])
                .is_empty()
        );
        // running → done
        let d = t.observe(1, &[block(2, ""), block(3, "")]);
        assert_eq!(done_ids(&d), [3]);
        assert!(
            t.observe(1, &[block(2, ""), block(3, "")]).is_empty(),
            "once"
        );
        // started and finished between two reads: new id, already done
        let d = t.observe(1, &[block(3, ""), block(4, ""), block(5, ""), running(6)]);
        assert_eq!(done_ids(&d), [4, 5]);
        match &d[0] {
            ServerMsg::Done {
                pane,
                command,
                exit,
                duration_ms,
                ..
            } => assert_eq!(
                (pane, command.as_str(), exit, duration_ms),
                (&1, "cmd 4", &Some(0), &1)
            ),
            _ => unreachable!(),
        }
        // a page that no longer shows the running block keeps it pending
        assert!(t.observe(1, &[block(5, "")]).is_empty());
        assert_eq!(done_ids(&t.observe(1, &[block(6, "")])), [6]);
        // restored blocks are never reported
        let mut r = block(9, "");
        r.restored = true;
        assert!(t.observe(1, &[r]).is_empty());
        // panes are independent; a gone pane starts over
        assert!(t.observe(2, &[block(100, "")]).is_empty());
        t.retain(&HashSet::from([2]));
        assert!(t.observe(1, &[block(50, "")]).is_empty());
    }

    #[test]
    fn rates_and_failures_are_windowed() {
        let t0 = Instant::now();
        let mut r = Rate::new(4);
        assert!((0..4).all(|_| r.allow(t0)));
        assert!(!r.allow(t0 + Duration::from_millis(999)));
        assert!(r.allow(t0 + Duration::from_secs(1)));
        let ip: IpAddr = "10.0.0.9".parse().unwrap();
        let other: IpAddr = "10.0.0.8".parse().unwrap();
        let (w, refuse) = (Duration::from_secs(60), Duration::from_secs(60));
        let mut f = Failures::default();
        for i in 0..9 {
            f.fail(ip, t0 + Duration::from_secs(i), w, refuse);
        }
        assert!(!f.refused(ip, t0 + Duration::from_secs(9)));
        // the 10th within a minute
        f.fail(ip, t0 + Duration::from_secs(9), w, refuse);
        assert!(f.refused(ip, t0 + Duration::from_secs(10)));
        assert!(!f.refused(other, t0 + Duration::from_secs(10)));
        assert!(!f.refused(ip, t0 + Duration::from_secs(70)), "for a minute");
        // failures spread over more than a minute never add up
        let mut f = Failures::default();
        for i in 0..20 {
            f.fail(ip, t0 + Duration::from_secs(i * 7), w, refuse);
            assert!(!f.refused(ip, t0 + Duration::from_secs(i * 7)), "{i}");
        }
    }

    #[test]
    fn feeds_of_gone_panes_are_forgotten_unless_followed() {
        let mut hub = Hub::default();
        for pane in [1, 2, 3] {
            hub.feeds
                .insert(pane, Feed::new(page(vec![block(1, "a")], false)));
        }
        // pane 2 closed while nobody followed it; pane 3 is missing from
        // this topology read but a client follows it
        hub.forget_feeds(&HashSet::from([1]), &HashSet::from([3]));
        let mut kept: Vec<u64> = hub.feeds.keys().copied().collect();
        kept.sort_unstable();
        assert_eq!(kept, vec![1, 3]);
    }

    #[test]
    fn an_unstyled_screen_fits_the_limit_and_is_what_the_client_has() {
        // two cells each carrying 300k combining marks (a source that does
        // not cap them): the rows are cut to fit
        let mut big = String::from("a");
        big.extend(std::iter::repeat_n('\u{0301}', 300_000));
        let s = Screen {
            cols: 80,
            rows: 2,
            alt: true,
            cursor: None,
            fg: None,
            bg: None,
            rules: Vec::new(),
            lines: vec![vec![Run::plain(big.clone())], vec![Run::plain(big)]],
            age_ms: None,
            scrollback: None,
        };
        let (f, plain) = screen_frame(1, None, &s).unwrap();
        assert!(f.len() <= MAX_GATEWAY_MESSAGE, "{} bytes", f.len());
        let plain = plain.expect("sent unstyled");
        assert!(plain.lines[1][0].text.starts_with("a\u{301}\u{301}"));
        // the client has that: the same screen again is no frame
        assert_eq!(screen_frame(1, Some(&plain), &s), None);
        // every character JSON escapes longer still fits
        let quotes = Screen {
            lines: vec![vec![Run::plain("\"\u{1}".repeat(400_000))]; 2],
            ..s.clone()
        };
        let (f, _) = screen_frame(1, None, &quotes).unwrap();
        assert!(f.len() <= MAX_GATEWAY_MESSAGE, "{} bytes", f.len());
        assert!(serde_json::from_str::<serde_json::Value>(&f).is_ok());
    }
}
