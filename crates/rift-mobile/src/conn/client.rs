//! The connection logic, ported 1:1 from the app's
//! `mobile-next/src/protocol/client.ts` (`RiftClient`), without I/O: the caller
//! opens sockets ([`Net`]), reports what they do ([`Client::on_socket`]),
//! passes the clock into every call and fires the timers
//! ([`Client::tick`] at [`Client::next_deadline`]).
//!
//! What it owns: the path order (LAN addresses, then the relay), the 1.5 s
//! LAN handshake tries beside a relay, the relay beside LAN addresses that
//! do not answer within 250 ms, moving back to a LAN address that answers
//! beside the relay, the reconnect backoff and its retry limit, an update's
//! steady reconnects, pings and the idle timeout, the check of an open
//! connection when the app comes back, key pinning (`key_mismatch`), the
//! handshake, `auth` / `version` failures, and the byte stream of one
//! followed pane. Every other gateway
//! message goes up as [`Event::Msg`]; the app's own messages come down
//! through [`Client::send`].

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use rift_remote::protocol::{
    ClientHello, ClientMsg, ClosingReason, ErrorCode, GatewayHello, STREAM_FLAG, ServerMsg,
    StreamEndReason, StreamKind, VERSION, parse_stream_frame,
};
use rift_remote::transport::{self, FrameError, KEY_LEN, NOISE_MAX, Reassembler};
use serde::Serialize;

use crate::term::Pane;
use crate::view::SharedPane;

pub const PING_INTERVAL_MS: u64 = rift_remote::PING_INTERVAL.as_millis() as u64;
/// The gateway drops a client silent for 45 s; the client gives up on a
/// silent gateway alike.
pub const IDLE_TIMEOUT_MS: u64 = rift_remote::IDLE_TIMEOUT.as_millis() as u64;
/// From opening the socket to a finished handshake. The gateway allows 5 s
/// after the socket opens; the extra covers the TCP connect, which on a
/// dead address can otherwise hang a minute.
pub const HANDSHAKE_TIMEOUT_MS: u64 = 8_000;
/// A LAN address when a relay is there to fall back on: off the home
/// network the addresses never answer, and the relay should not wait
/// behind them.
pub const LAN_HANDSHAKE_TIMEOUT_MS: u64 = 1_500;
/// How long the LAN addresses have before the relay is tried beside them.
/// The first LAN socket that opens still takes over.
pub const LAN_HEAD_START_MS: u64 = 250;
/// Between the first dials of the LAN addresses. Not all at once: they are
/// often addresses of one computer, and an older gateway counts each socket
/// closed before its handshake as a failed one (`rift_remote::MAX_FAILURES`).
pub const LAN_STAGGER_MS: u64 = 50;
/// Through the relay: it gives the gateway 10 s to accept, then the
/// gateway's own handshake.
pub const RELAY_HANDSHAKE_TIMEOUT_MS: u64 = 12_000;
/// How long an open connection has to answer [`Client::check`].
pub const CHECK_TIMEOUT_MS: u64 = 2_000;
pub const BACKOFF_BASE_MS: u64 = 500;
pub const BACKOFF_CAP_MS: u64 = 10_000;
/// Reconnect rounds after a failed one, before the client stops and waits
/// for the user.
pub const MAX_RETRIES: u32 = 5;
/// Panes whose selected blocks are kept while their view is gone, at most.
const MAX_KEPT_SELECTIONS: usize = 64;
/// Selected blocks kept for one pane, at most.
const MAX_KEPT_SELECTED: usize = 64;
/// After a `closing` for an update (Rift restarts on the computer), how long
/// the client keeps reconnecting at [`UPDATE_RETRY_MS`] without counting the
/// rounds against [`MAX_RETRIES`].
pub const UPDATE_GRACE_MS: u64 = 180_000;
/// The fixed wait between reconnect rounds during [`UPDATE_GRACE_MS`].
pub const UPDATE_RETRY_MS: u64 = 3_000;
/// The Connection speed page is open: a ping every second.
pub const PROBE_INTERVAL_MS: u64 = 1_000;
/// LAN addresses kept beyond the ones the computer's last welcome named.
pub const MAX_KEPT_ADDRESSES: usize = 4;
/// While an image goes out (until its ack, at most the gateway's 60 s for
/// one upload) the connection counts as alive.
pub const UPLOAD_LIVE_MS: u64 = 60_000;
/// A repaint is complete once a live frame or any other message follows,
/// or once nothing more of it came for this long.
pub const REPAINT_SETTLE_MS: u64 = 30;
/// An input or a scroll no stream bytes follow within this long caused
/// none (a program that does not redraw): dropped, never counted late
/// (speed.ts `ECHO_WINDOW_MS`).
pub const ECHO_WINDOW_MS: u64 = 5_000;
/// Only an input or a scroll this long after the one before starts a
/// clock: after a quiet second the next bytes can only answer this one
/// (speed.ts `QUIET_MS`).
pub const QUIET_MS: u64 = 1_000;
/// How often the phone renews its `tall` hold (the desktop's lease is
/// `TALL_LEASE`, 8 s).
pub const TALL_RENEW_MS: u64 = 3_000;
/// A full-screen program taken back from the computer shows this long after
/// at the latest, its last picture until then...
pub const TAKEN_MS: u64 = 300;
/// ...or this long after it got the phone's size: what it draws again comes
/// first, so the size it had there never shows.
pub const REDRAW_MS: u64 = 80;
/// The traffic counts go to the app at most this often.
pub const TRAFFIC_EVERY_MS: u64 = 1_000;
/// Pongs waited for at once (several while probing on a slow link).
const MAX_PINGS: usize = 8;

/// The `error` of an attempt whose handshake timer ran out.
pub const NO_ANSWER: &str = "no answer from the computer";
/// A gateway key other than the pinned one answered.
pub const KEY_MISMATCH: &str = "the computer's key does not match the paired key";

/// Backoff before reconnect round `attempt` (0-based): 0.5 s doubling to
/// 10 s, equal jitter (`random` in 0..=1).
pub fn backoff_delay(attempt: u32, random: f64) -> u64 {
    let ceiling = BACKOFF_CAP_MS.min(BACKOFF_BASE_MS.saturating_mul(1u64 << attempt.min(30)));
    let half = ceiling as f64 / 2.0;
    (half + half * random.clamp(0.0, 1.0)).round() as u64
}

/// `host:port` → WebSocket URL (IPv6 hosts keep their brackets).
pub fn ws_url(address: &str) -> String {
    format!("ws://{address}")
}

/// `<relay>/connect?id=<routing id>`; `relay` is a normalized relay URL.
pub fn relay_connect_url(relay: &str, gateway_key: &[u8; KEY_LEN]) -> String {
    format!(
        "{}/connect?id={}",
        relay.trim_end_matches('/'),
        rift_remote::registry::routing_id(gateway_key)
    )
}

/// One way to the gateway: a LAN address or the relay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Endpoint {
    Lan { address: String },
    Relay { url: String },
}

impl Endpoint {
    pub fn is_relay(&self) -> bool {
        matches!(self, Endpoint::Relay { .. })
    }
}

/// Every path in trying order: the LAN addresses, then the relay.
pub fn endpoints_for(addresses: &[String], relay: Option<&str>) -> Vec<Endpoint> {
    let mut out: Vec<Endpoint> = addresses
        .iter()
        .map(|a| Endpoint::Lan { address: a.clone() })
        .collect();
    if let Some(url) = relay {
        out.push(Endpoint::Relay {
            url: url.to_string(),
        });
    }
    out
}

/// `offline`: the device has no network; nothing is tried until it returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnStatus {
    Idle,
    Connecting,
    Open,
    Closed,
    Failed,
    Offline,
}

/// Why a client stopped for good (status `failed`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Failure {
    /// The gateway refused this device.
    Auth,
    /// The relay, or every path of a round, answered with another key.
    KeyMismatch,
    /// The gateway speaks another protocol version.
    Version,
    /// No address answered (only when retrying is off, i.e. pairing).
    Unreachable,
    /// [`MAX_RETRIES`] reconnect rounds found no answer, or the user
    /// cancelled the retrying.
    GaveUp,
    /// Rift quit on the computer.
    HostQuit,
    /// Rift runs on the computer, but `remote_access` was turned off there.
    RemoteOff,
}

impl Failure {
    /// A gateway that said why it stops (`closing`): nothing answers until
    /// the computer's person acts, so no run of retries.
    fn of_closing(reason: ClosingReason) -> Option<(Failure, &'static str)> {
        match reason {
            ClosingReason::Quit => Some((Failure::HostQuit, "Rift quit on the computer")),
            ClosingReason::RemoteOff => {
                Some((Failure::RemoteOff, "Remote access is off on the computer"))
            }
            ClosingReason::Update => None,
        }
    }
}

/// `trying`: connecting now; `failed`: this path ended the last round
/// without a welcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PathState {
    Idle,
    Trying,
    Ok,
    Failed,
}

/// What is known of one path, for the Connection sheet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PathStatus {
    pub path: Endpoint,
    pub state: PathState,
    pub error: Option<String>,
    pub waited_ms: Option<u64>,
    pub latency_ms: Option<u64>,
    pub reached: bool,
}

impl PathStatus {
    fn fresh(path: &Endpoint) -> PathStatus {
        PathStatus {
            path: path.clone(),
            state: PathState::Idle,
            error: None,
            waited_ms: None,
            latency_ms: None,
            reached: false,
        }
    }
}

/// The gateway said it is about to stop.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Closing {
    pub reason: ClosingReason,
    pub back_in_s: Option<u32>,
    pub at: u64,
}

/// The connection as the app shows it (the same fields as client.ts's
/// `ConnState`, camelCase in JSON).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnState {
    pub status: ConnStatus,
    /// Reconnect rounds since the last successful welcome.
    pub attempt: u32,
    pub retry_in_ms: Option<u64>,
    pub error: Option<String>,
    pub failure: Option<Failure>,
    pub address: Option<String>,
    pub path: Option<Endpoint>,
    pub paths: Vec<PathStatus>,
    /// Epoch ms the current stretch of connecting began; null while open.
    pub since: Option<u64>,
    pub retry_at: Option<u64>,
    pub closing: Option<Closing>,
}

/// What the client tells the app, in order.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    State(Box<ConnState>),
    /// The gateway's handshake hello (before `welcome`).
    Hello(GatewayHello),
    /// A gateway message, as it came (JSON). The ones the core acts on
    /// (`welcome`, `closing`, `error`, `stream_*`) come too.
    Msg(String),
    /// The followed pane cannot stream: the gateway has no `stream`.
    StreamUnsupported,
    /// From an input (`what` "input") or a scroll ("scroll") to the
    /// followed pane's next bytes, in ms: the Connection speed page's
    /// Typing / Scrolling to screen.
    Echo {
        what: &'static str,
        ms: u64,
    },
    /// One keep-alive's round trip, in ms (every pong, equal ones too):
    /// the Connection speed page's samples.
    Pong {
        ms: u64,
    },
    /// Since the welcome: bytes received and sent on the wire (encrypted
    /// WebSocket payloads) and the followed pane's stream frames. At most
    /// every [`TRAFFIC_EVERY_MS`], and only after they changed.
    Traffic {
        bytes_in: u64,
        bytes_out: u64,
        frames: u64,
    },
}

impl Event {
    /// `{"e":…}` JSON for the app.
    pub fn to_json(&self, extra: &Extras) -> String {
        match self {
            Event::State(s) => serde_json::json!({
                "e": "state",
                "state": s,
                "answeredBy": extra.answered_by,
                "lanAddresses": extra.lan_addresses,
                "preferredPath": extra.preferred_path,
                "preferredAddress": extra.preferred_address,
            })
            .to_string(),
            Event::Hello(h) => serde_json::json!({"e": "hello", "hello": h}).to_string(),
            Event::Msg(raw) => format!("{{\"e\":\"msg\",\"msg\":{raw}}}"),
            Event::StreamUnsupported => r#"{"e":"stream_unsupported"}"#.to_string(),
            Event::Echo { what, ms } => {
                serde_json::json!({"e": "echo", "what": what, "ms": ms}).to_string()
            }
            Event::Pong { ms } => serde_json::json!({"e": "pong", "ms": ms}).to_string(),
            Event::Traffic {
                bytes_in,
                bytes_out,
                frames,
            } => serde_json::json!({"e": "traffic", "in": bytes_in, "out": bytes_out, "frames": frames})
                .to_string(),
        }
    }
}

/// What a state event carries beyond [`ConnState`] (client.ts's getters).
#[derive(Debug, Clone, Default, Serialize)]
pub struct Extras {
    pub answered_by: Option<String>,
    pub lan_addresses: Vec<String>,
    pub preferred_path: Option<Endpoint>,
    pub preferred_address: String,
}

/// A socket the caller opened for [`Net::open`].
pub type SockId = u64;

/// What a socket did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SockEvent {
    /// Connected and upgraded.
    Open,
    Binary(Vec<u8>),
    /// A text frame (a protocol violation).
    Text,
    Error(Option<String>),
    /// Closed, with the peer's close reason when it gave one.
    Close(Option<String>),
}

/// The sockets the client uses. `open` starts connecting and returns at
/// once; how it goes comes back through [`Client::on_socket`].
pub trait Net {
    fn open(&mut self, url: &str) -> SockId;
    /// One binary frame.
    fn send(&mut self, id: SockId, frame: Vec<u8>);
    /// Drop the socket; nothing more is reported for it.
    fn close(&mut self, id: SockId);
}

/// The device's handshake message 3 payload, without `v`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelloInfo {
    pub name: String,
    pub platform: String,
    /// The pairing secret, on the first connection only.
    pub pair: Option<String>,
    /// When this connection object was made (epoch ms; [`Conn::new`] sets
    /// it): the gateway ends the device's sessions of objects made before it,
    /// which a reloaded app leaves connected.
    ///
    /// [`Conn::new`]: super::runtime::Conn::new
    pub started: Option<u64>,
}

pub struct Options {
    /// `host:port` addresses, tried in order.
    pub addresses: Vec<String>,
    /// The gateway's relay (normalized URL), tried after the addresses.
    pub relay: Option<String>,
    /// Start at the relay: it was the last path that worked.
    pub prefer_relay: bool,
    /// This device's static private key.
    pub identity: [u8; KEY_LEN],
    /// The gateway static key pinned at pairing.
    pub gateway_key: [u8; KEY_LEN],
    pub hello: HelloInfo,
    /// Jitter source for the backoff (0..=1).
    pub random: Box<dyn FnMut() -> f64 + Send>,
    /// false: one pass over the paths, then fail with `unreachable`.
    pub retry: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RetryKind {
    /// An update's steady cadence (not counted).
    Update,
    Backoff,
}

/// A LAN socket opening beside the current one: beside an open relay
/// connection, or one of a round's tries beside each other.
struct Probe {
    sock: SockId,
    address: String,
    /// When it was dialed.
    at: u64,
    deadline: u64,
}

/// The repaint arriving after a fresh `stream_start`, into its own terminal
/// until it is complete.
struct Staged {
    pane: Pane,
    /// The stream offset live bytes start at.
    seq: u64,
    /// The next repaint offset.
    next: u64,
    deadline: u64,
}

/// The pane whose bytes the client follows.
struct Follow {
    pane: u64,
    /// The end offset of the bytes the attached terminal holds (`after`);
    /// none until a repaint was applied.
    pos: Option<u64>,
    staged: Option<Staged>,
    /// A repaint shown before its last frame came (a slow link let the
    /// settle time pass): the offset its next frame continues at. Those
    /// frames go to the shown terminal until a live frame ends the repaint.
    repaint_next: Option<u64>,
    /// Who has its full-screen program (feature `owner`); none until the
    /// desktop said.
    owner: Option<Owner>,
    /// The terminal the stream feeds while the attached one keeps the last
    /// picture of a program in use elsewhere ([`Client::keep_picture`]).
    aside: Option<Pane>,
    /// It got another size and printed nothing since: no picture to keep.
    undrawn: bool,
    /// When the picture gives way to it, once this phone has the program.
    shows_at: Option<u64>,
}

impl Follow {
    fn new(pane: u64) -> Follow {
        Follow {
            pane,
            pos: None,
            staged: None,
            repaint_next: None,
            owner: None,
            aside: None,
            undrawn: false,
            shows_at: None,
        }
    }
}

/// Who has a pane's full-screen program (feature `owner`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Owner {
    /// The pane shows none.
    NoProgram,
    /// This phone.
    Mine,
    /// The computer or another phone.
    Theirs,
}

/// The connection logic (client.ts's `RiftClient`).
pub struct Client {
    endpoints: Vec<Endpoint>,
    has_relay: bool,
    identity: [u8; KEY_LEN],
    gateway_key: [u8; KEY_LEN],
    hello: HelloInfo,
    random: Box<dyn FnMut() -> f64 + Send>,
    retry: bool,

    now: u64,
    ws: Option<SockId>,
    hs: Option<Box<snow::HandshakeState>>,
    noise: Option<Box<snow::TransportState>>,
    rx: Reassembler,
    stopped: bool,
    authed: bool,
    state: ConnState,
    attempt_at: u64,
    attempt_error: Option<String>,
    pings_sent: VecDeque<(u64, u64)>,
    ping_timer: Option<u64>,
    speed_probe: bool,
    idle_timer: Option<u64>,
    /// A [`Client::check`] waits for the gateway's next message.
    checking: bool,
    retry_timer: Option<(u64, RetryKind)>,
    handshake_timer: Option<u64>,
    ping_n: u64,
    /// Path index the next round starts at: the last one that reached
    /// `welcome`.
    preferred: usize,
    /// The LAN address that last reached `welcome` (or the first one).
    last_lan: usize,
    current: usize,
    /// When the round's next LAN address is dialed beside the ones out, and
    /// when the relay is.
    lan_timer: Option<u64>,
    relay_timer: Option<u64>,
    /// The relay had its turn this round and made way for a LAN socket that
    /// opened: if that one fails, it gets no second head start.
    relay_put_off: bool,
    lan_tried_this_round: bool,
    mismatched_this_round: usize,
    answered_by: Option<[u8; KEY_LEN]>,
    lan_probes: Vec<Probe>,
    /// A `probe` is on its way: the views hear only how it ends.
    probing: bool,
    /// The probe out is of a computer where Rift quit: no answer keeps
    /// saying so (it is not "can't reach it": nothing there is broken).
    probe_quit: Option<Failure>,
    /// An image going out: its request id and until when it keeps the
    /// connection alive.
    upload: Option<(String, u64)>,
    /// The last welcome's `features`.
    features: Vec<String>,
    /// Clocks from an input / a scroll to the followed pane's next bytes,
    /// and the last input or scroll (speed.ts `SpeedMeter`).
    echo_at: Option<u64>,
    scroll_at: Option<u64>,
    last_input_at: Option<u64>,
    /// The pane held tall (feature `tall`) and when the hold is renewed.
    tall: Option<(u64, u64)>,
    tall_n: u64,
    /// The pane the app lets be held tall ([`Client::set_tall_ok`]): one
    /// whose program draws a document to scroll (a coding agent, a pager).
    /// An editor or a program with a bottom bar (vim, htop) is never held:
    /// its last row would sit a thousand rows down.
    tall_ok: Option<u64>,
    /// The welcome's permission is `operate` (a `view` device is refused
    /// `tall`: it never asks).
    operate: bool,
    /// When the `stream` requests of the last [`rift_remote::STREAM_RATE_WINDOW`]
    /// went out, and when the one that had to wait goes.
    stream_sent: VecDeque<u64>,
    stream_due: Option<u64>,
    /// Traffic since the welcome ([`Event::Traffic`]), whether it changed
    /// since the last report, and when the next may go.
    traffic: (u64, u64, u64),
    traffic_dirty: bool,
    traffic_next: u64,
    follow: Option<Follow>,
    sinks: HashMap<u64, SharedPane>,
    /// The blocks selected in a pane's terminal when its view went (the
    /// app shows another pane): selected again in the next one's repaint.
    selected: HashMap<u64, crate::blocks::Picks>,
    events: Vec<Event>,
}

impl Client {
    /// None when there is no address (client.ts throws).
    pub fn new(opts: Options) -> Option<Client> {
        if opts.addresses.is_empty() {
            return None;
        }
        let endpoints = endpoints_for(&opts.addresses, opts.relay.as_deref());
        let has_relay = opts.relay.is_some();
        let preferred = if opts.prefer_relay && has_relay {
            endpoints.len() - 1
        } else {
            0
        };
        let paths = endpoints.iter().map(PathStatus::fresh).collect();
        Some(Client {
            endpoints,
            has_relay,
            identity: opts.identity,
            gateway_key: opts.gateway_key,
            hello: opts.hello,
            random: opts.random,
            retry: opts.retry,
            now: 0,
            ws: None,
            hs: None,
            noise: None,
            rx: Reassembler::new(rift_remote::MAX_GATEWAY_MESSAGE),
            stopped: true,
            authed: false,
            state: ConnState {
                status: ConnStatus::Idle,
                attempt: 0,
                retry_in_ms: None,
                error: None,
                failure: None,
                address: None,
                path: None,
                paths,
                since: None,
                retry_at: None,
                closing: None,
            },
            attempt_at: 0,
            attempt_error: None,
            pings_sent: VecDeque::new(),
            ping_timer: None,
            speed_probe: false,
            idle_timer: None,
            checking: false,
            retry_timer: None,
            handshake_timer: None,
            ping_n: 0,
            preferred,
            last_lan: 0,
            current: 0,
            lan_timer: None,
            relay_timer: None,
            relay_put_off: false,
            lan_tried_this_round: false,
            mismatched_this_round: 0,
            answered_by: None,
            lan_probes: Vec::new(),
            probing: false,
            probe_quit: None,
            upload: None,
            features: Vec::new(),
            echo_at: None,
            scroll_at: None,
            last_input_at: None,
            tall: None,
            tall_n: 0,
            tall_ok: None,
            operate: false,
            stream_sent: VecDeque::new(),
            stream_due: None,
            traffic: (0, 0, 0),
            traffic_dirty: false,
            traffic_next: 0,
            follow: None,
            sinks: HashMap::new(),
            selected: HashMap::new(),
            events: Vec::new(),
        })
    }

    // --- what the app reads ------------------------------------------------

    pub fn conn_state(&self) -> &ConnState {
        &self.state
    }

    /// Welcomed: the app's messages go out.
    pub fn is_open(&self) -> bool {
        self.authed
    }

    /// Who answered in place of the paired computer, proven (it holds that
    /// key), since this client started.
    pub fn answered_by(&self) -> Option<[u8; KEY_LEN]> {
        self.answered_by
    }

    /// The LAN address that last reached `welcome` (the first until one has).
    pub fn preferred_address(&self) -> String {
        match &self.endpoints[self.last_lan] {
            Endpoint::Lan { address } => address.clone(),
            Endpoint::Relay { .. } => String::new(),
        }
    }

    /// The path that last reached `welcome`, where the next round starts.
    pub fn preferred_path(&self) -> Endpoint {
        self.endpoints[self.preferred].clone()
    }

    /// Every LAN address in trying order.
    pub fn lan_addresses(&self) -> Vec<String> {
        self.endpoints
            .iter()
            .filter_map(|e| match e {
                Endpoint::Lan { address } => Some(address.clone()),
                Endpoint::Relay { .. } => None,
            })
            .collect()
    }

    pub fn extras(&self) -> Extras {
        Extras {
            answered_by: self
                .answered_by
                .as_ref()
                .map(rift_remote::registry::encode_key),
            lan_addresses: self.lan_addresses(),
            preferred_path: Some(self.preferred_path()),
            preferred_address: self.preferred_address(),
        }
    }

    /// What happened since the last call, in order.
    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// The pane being followed and the end offset of what it holds.
    pub fn following(&self) -> Option<(u64, Option<u64>)> {
        self.follow.as_ref().map(|f| (f.pane, f.pos))
    }

    /// The terminal attached to `pane`.
    pub fn sink(&self, pane: u64) -> Option<SharedPane> {
        self.sinks.get(&pane).cloned()
    }

    /// The earliest timer (epoch ms), for the caller's wait.
    pub fn next_deadline(&self) -> Option<u64> {
        let stream = self
            .follow
            .as_ref()
            .and_then(|f| f.staged.as_ref())
            .map(|s| s.deadline);
        [
            self.ping_timer,
            self.idle_timer,
            self.retry_timer.map(|(t, _)| t),
            self.handshake_timer,
            self.lan_timer,
            self.relay_timer,
            stream,
            self.follow.as_ref().and_then(|f| f.shows_at),
            self.stream_due,
            self.tall.map(|t| t.1),
            self.traffic_dirty.then_some(self.traffic_next),
        ]
        .into_iter()
        .flatten()
        .chain(self.lan_probes.iter().map(|p| p.deadline))
        .min()
    }

    // --- the app's controls ------------------------------------------------

    pub fn start(&mut self, now: u64, net: &mut dyn Net) {
        self.now = now;
        if !self.stopped {
            return;
        }
        self.stopped = false;
        self.set(None, |s| {
            s.attempt = 0;
            s.error = None;
            s.failure = None;
        });
        self.start_round(self.preferred, net);
    }

    /// Closes the socket and stops reconnecting.
    pub fn stop(&mut self, now: u64, net: &mut dyn Net) {
        self.suspend(now, net, ConnStatus::Closed);
    }

    /// Closes the socket and stops reconnecting until `restart`: `offline`
    /// while the device has no network, `closed` otherwise. A `failed` state
    /// is kept.
    pub fn suspend(&mut self, now: u64, net: &mut dyn Net, status: ConnStatus) {
        self.now = now;
        self.stopped = true;
        self.teardown(net);
        self.idle_trying();
        if self.state.status != ConnStatus::Failed {
            self.set(Some(status), |s| {
                s.retry_in_ms = None;
                s.retry_at = None;
                s.since = None;
            });
        }
    }

    /// Stops retrying now (the user cancelled): ends as `failed` with
    /// `gave_up`. Does nothing once open or failed.
    pub fn give_up(&mut self, now: u64, net: &mut dyn Net) {
        self.now = now;
        if matches!(self.state.status, ConnStatus::Open | ConnStatus::Failed) {
            return;
        }
        let error = self.state.error.clone().unwrap_or_else(|| NO_ANSWER.into());
        self.fail(net, Failure::GaveUp, error);
    }

    /// While waiting to retry, tries again now with the backoff reset.
    pub fn reconnect_now(&mut self, now: u64, net: &mut dyn Net) {
        self.now = now;
        if self.stopped || self.ws.is_some() || self.retry_timer.is_none() {
            return;
        }
        self.retry_timer = None;
        self.set(None, |s| s.attempt = 0);
        self.start_round(self.preferred, net);
    }

    /// The app came back: an open connection has [`CHECK_TIMEOUT_MS`] to
    /// say anything, or it is replaced at once (a socket that died while the
    /// app was away can stay silent until [`IDLE_TIMEOUT_MS`]). An image
    /// going out keeps its own time. While waiting to retry: as
    /// [`Client::reconnect_now`].
    pub fn check(&mut self, now: u64, net: &mut dyn Net) {
        self.reconnect_now(now, net);
        if !self.authed {
            return;
        }
        let by = now + CHECK_TIMEOUT_MS;
        self.idle_timer = Some(self.idle_timer.map_or(by, |t| t.min(by)));
        self.checking = true;
        self.ping(net);
    }

    /// Drops the current socket, open or not, and connects again at once
    /// with the backoff reset (the network changed). `lan_first` starts at
    /// the first LAN address. Does nothing once failed with auth or
    /// version; a key mismatch, a gave-up and a quit computer are tried
    /// again. An update's wait goes on.
    pub fn restart(&mut self, now: u64, net: &mut dyn Net, lan_first: bool) {
        self.now = now;
        let f = self.state.failure;
        if self.state.status == ConnStatus::Failed
            && !matches!(
                f,
                Some(
                    Failure::KeyMismatch | Failure::GaveUp | Failure::HostQuit | Failure::RemoteOff
                )
            )
        {
            return;
        }
        self.teardown(net);
        self.stopped = false;
        self.probing = false;
        self.set(None, |s| {
            s.attempt = 0;
            s.error = None;
            s.failure = None;
            s.retry_in_ms = None;
            s.retry_at = None;
            s.since = None;
        });
        self.start_round(if lan_first { 0 } else { self.preferred }, net);
    }

    /// One more round for a client that stopped because nothing answered;
    /// no answer ends it as `gave_up` again, with no run of retries.
    pub fn probe(&mut self, now: u64, net: &mut dyn Net) {
        self.now = now;
        let f = self.state.failure;
        if self.state.status != ConnStatus::Failed
            || !matches!(
                f,
                Some(Failure::GaveUp | Failure::HostQuit | Failure::RemoteOff)
            )
        {
            return;
        }
        self.probing = true;
        self.probe_quit = f.filter(|f| matches!(f, Failure::HostQuit | Failure::RemoteOff));
        self.teardown(net);
        self.stopped = false;
        self.set(None, |s| {
            s.attempt = MAX_RETRIES;
            s.failure = None;
            s.retry_in_ms = None;
            s.retry_at = None;
            s.since = None;
        });
        self.start_round(self.preferred, net);
    }

    /// Pings every [`PROBE_INTERVAL_MS`] while `on` (the Connection speed
    /// page), the first at once; back to the keep-alive's interval when off.
    pub fn set_probing(&mut self, now: u64, net: &mut dyn Net, on: bool) {
        self.now = now;
        if self.speed_probe == on {
            return;
        }
        self.speed_probe = on;
        if self.noise.is_none() {
            return;
        }
        self.start_pings();
        if on {
            self.ping(net);
        }
    }

    /// Sends one of the app's messages (a `ClientMsg` as JSON). False when
    /// not connected, not a client message, one the core owns (`stream`,
    /// `ping`), or over its size limit.
    pub fn send(&mut self, now: u64, net: &mut dyn Net, json: &str) -> bool {
        self.now = now;
        let Some(msg) = check_outgoing(json) else {
            return false;
        };
        if !self.authed {
            return false;
        }
        if !self.send_json(net, json, outgoing_limit(&msg)) {
            return false;
        }
        let quiet = self
            .last_input_at
            .is_none_or(|t| self.now.saturating_sub(t) >= QUIET_MS);
        match &msg {
            ClientMsg::Keys { .. }
            | ClientMsg::Text { .. }
            | ClientMsg::Paste { .. }
            | ClientMsg::Mouse { .. }
            | ClientMsg::Run { .. } => {
                if quiet && self.echo_at.is_none() {
                    self.echo_at = Some(self.now);
                }
                self.last_input_at = Some(self.now);
            }
            ClientMsg::Scroll { .. } => {
                if quiet && self.scroll_at.is_none() {
                    self.scroll_at = Some(self.now);
                }
                self.last_input_at = Some(self.now);
            }
            _ => {}
        }
        self.typed(&msg);
        if let ClientMsg::Upload { id, .. } = msg {
            self.upload = Some((id, self.now + UPLOAD_LIVE_MS));
        }
        true
    }

    /// Input went out: the terminal of the pane it goes to guesses what
    /// comes back. Not a picture of a program in use elsewhere.
    fn typed(&mut self, msg: &ClientMsg) {
        let pane = match msg {
            ClientMsg::Keys { pane, .. }
            | ClientMsg::Text { pane, .. }
            | ClientMsg::Paste { pane, .. }
            | ClientMsg::Mouse { pane, .. }
            | ClientMsg::Run { pane, .. }
            | ClientMsg::Scroll { pane, .. } => *pane,
            _ => return,
        };
        if self.follow.as_ref().is_none_or(|f| f.pane != pane) {
            return;
        }
        self.fed(|p| match msg {
            ClientMsg::Text { text, .. } => p.typed(Some(text.as_bytes())),
            ClientMsg::Keys { keys, .. } => {
                for key in keys {
                    p.typed(crate::typing::key_bytes(key));
                }
            }
            _ => p.typed(None),
        });
    }

    /// The followed pane's bytes arrived: an input or a scroll waiting
    /// for its answer is timed.
    fn answered(&mut self) {
        for (what, at) in [
            ("input", self.echo_at.take()),
            ("scroll", self.scroll_at.take()),
        ] {
            if let Some(at) = at {
                let ms = self.now.saturating_sub(at);
                if ms <= ECHO_WINDOW_MS {
                    self.events.push(Event::Echo { what, ms });
                }
            }
        }
    }

    // --- the byte stream -----------------------------------------------------

    /// Follows `pane`'s bytes into the terminal attached to it (a new pane
    /// replaces the old one), or stops with `None`.
    pub fn follow(&mut self, now: u64, net: &mut dyn Net, pane: Option<u64>) {
        self.now = now;
        match pane {
            Some(p) => {
                if self.follow.as_ref().is_none_or(|f| f.pane != p) {
                    self.follow = Some(Follow::new(p));
                }
                self.request_stream(net);
            }
            None => {
                if self.follow.take().is_some() && self.streams() {
                    self.send_stream(net);
                }
            }
        }
        // another pane, or none: a hold on the old one is given back
        self.sync_tall(net);
    }

    /// The terminal `pane`'s bytes go into (a view's). Another terminal
    /// than before for the followed pane holds nothing yet: the stream
    /// starts over with a fresh repaint.
    pub fn attach(&mut self, now: u64, net: &mut dyn Net, pane: u64, sink: SharedPane) {
        self.now = now;
        let changed = self.sinks.get(&pane).is_none_or(|s| !Arc::ptr_eq(s, &sink));
        self.sinks.insert(pane, sink);
        if changed && let Some(f) = self.follow.as_mut().filter(|f| f.pane == pane) {
            // a new view has no picture to keep
            (f.aside, f.shows_at) = (None, None);
            self.request_fresh(net);
        }
    }

    pub fn detach(&mut self, pane: u64) {
        if let Some(sink) = self.sinks.remove(&pane) {
            let mut picks = sink.lock().unwrap_or_else(|e| e.into_inner()).marks.picks();
            if picks.is_empty() {
                self.selected.remove(&pane);
            } else if self.selected.len() < MAX_KEPT_SELECTIONS || self.selected.contains_key(&pane)
            {
                picks.truncate(MAX_KEPT_SELECTED);
                self.selected.insert(pane, picks);
            }
        }
        if let Some(f) = self.follow.as_mut().filter(|f| f.pane == pane) {
            *f = Follow {
                owner: f.owner,
                ..Follow::new(pane)
            };
        }
    }

    /// The terminal the followed pane's stream feeds: the attached one, or
    /// the one beside its picture. None with no terminal attached.
    fn fed<T>(&mut self, with: impl FnOnce(&mut Pane) -> T) -> Option<T> {
        let f = self.follow.as_mut()?;
        let sink = self.sinks.get(&f.pane)?;
        Some(match &mut f.aside {
            Some(pane) => with(pane),
            None => with(&mut sink.lock().unwrap_or_else(|e| e.into_inner())),
        })
    }

    /// `owner`: who has the pane's full-screen program now. In use
    /// elsewhere it takes a size that is not this phone's: the view keeps
    /// the last picture from when it was, and the stream goes on beside it.
    fn on_owner(&mut self, net: &mut dyn Net, pane: u64, owner: Owner) {
        let now = self.now;
        let Some(f) = self.follow.as_mut().filter(|f| f.pane == pane) else {
            return;
        };
        let was = f.owner.replace(owner);
        match owner {
            Owner::Theirs => {
                f.shows_at = None;
                if was == Some(Owner::Mine) && f.aside.is_none() {
                    self.keep_picture();
                }
            }
            Owner::Mine if was == Some(Owner::Theirs) => {
                f.shows_at = f.aside.is_some().then_some(now + TAKEN_MS);
            }
            Owner::Mine | Owner::NoProgram => self.show_fed(),
        }
        self.sync_tall(net);
    }

    /// The attached terminal keeps its full-screen program's picture; the
    /// stream goes on into the terminal itself, set aside. A program that
    /// has not drawn at its last size has none: held tall just before the
    /// computer took it, it would stay a thousand empty rows.
    fn keep_picture(&mut self) {
        let Some(f) = self.follow.as_mut().filter(|f| !f.undrawn) else {
            return;
        };
        let Some(sink) = self.sinks.get(&f.pane) else {
            return;
        };
        let mut held = sink.lock().unwrap_or_else(|e| e.into_inner());
        if !held.alt_screen() {
            return;
        }
        let picture = held.picture();
        let mut live = std::mem::replace(&mut *held, picture);
        // what is selected is on the picture; output held for it goes on
        live.clear_selection();
        f.aside = Some(live);
    }

    /// The picture gives way to the terminal the stream feeds.
    fn show_fed(&mut self) {
        let Some(f) = self.follow.as_mut() else {
            return;
        };
        f.shows_at = None;
        let Some(mut pane) = f.aside.take() else {
            return;
        };
        if let Some(sink) = self.sinks.get(&f.pane) {
            let mut held = sink.lock().unwrap_or_else(|e| e.into_inner());
            pane.generation = held.generation + pane.generation + 1;
            *held = pane;
        }
    }

    fn streams(&self) -> bool {
        self.authed && self.features.iter().any(|f| f == "stream")
    }

    /// The pane whose full-screen program may be held tall (the app's
    /// classification: a coding agent or a pager), or none. A hold on a
    /// pane no longer allowed is given back at once.
    pub fn set_tall_ok(&mut self, now: u64, net: &mut dyn Net, pane: Option<u64>) {
        self.now = now;
        self.tall_ok = pane;
        self.sync_tall(net);
    }

    /// The followed pane shows a full-screen program the app lets be held
    /// ([`Client::set_tall_ok`]): hold it [`rift_remote::TALL_ROWS`] tall
    /// (feature `tall`), so the attached terminal holds a thousand rows of
    /// its document to scroll locally; a lease renewed every
    /// [`TALL_RENEW_MS`]. Given back once the program leaves the alternate
    /// screen, is no longer allowed, or another pane is followed. The
    /// desktop refuses while its window is in use (the renewal asks again);
    /// one that says who has the program (feature `owner`) is asked only
    /// while this phone has it.
    fn sync_tall(&mut self, net: &mut dyn Net) {
        let has = |name: &str| self.features.iter().any(|f| f == name);
        let owners = has("owner");
        let want = self
            .follow
            .as_ref()
            .filter(|f| self.tall_ok == Some(f.pane))
            .filter(|_| self.authed && self.operate && has("tall"))
            .filter(|f| !owners || f.owner == Some(Owner::Mine))
            .map(|f| f.pane);
        let want = want.filter(|_| self.fed(|p| p.alt_screen()) == Some(true));
        let now = self.now;
        match (want, self.tall) {
            (Some(p), Some((q, next))) if p == q && now < next => {}
            (want, held) => {
                if let Some((q, _)) = held.filter(|h| Some(h.0) != want) {
                    self.send_tall(net, q, false);
                }
                self.tall = want.map(|p| (p, now + TALL_RENEW_MS));
                if let Some(p) = want {
                    self.send_tall(net, p, true);
                }
            }
        }
    }

    fn send_tall(&mut self, net: &mut dyn Net, pane: u64, on: bool) {
        self.tall_n += 1;
        let json = format!(
            r#"{{"t":"tall","id":"h{}","pane":{pane},"on":{on}}}"#,
            self.tall_n
        );
        self.send_json(net, &json, rift_remote::MAX_CLIENT_MESSAGE);
    }

    /// `stream` for the followed pane, resuming after what its terminal
    /// holds.
    fn request_stream(&mut self, net: &mut dyn Net) {
        if self.follow.is_none() || !self.authed {
            return;
        }
        if !self.streams() {
            self.events.push(Event::StreamUnsupported);
            return;
        }
        self.send_stream(net);
    }

    /// `stream` for what is followed now (`pane` null: none), within the
    /// gateway's rate: past [`rift_remote::STREAM_RATE`] requests in
    /// [`rift_remote::STREAM_RATE_WINDOW`] it waits (a refused request
    /// would leave the stream stopped), and goes out then with what is
    /// followed by that time.
    fn send_stream(&mut self, net: &mut dyn Net) {
        let window = rift_remote::STREAM_RATE_WINDOW.as_millis() as u64;
        let now = self.now;
        while self
            .stream_sent
            .front()
            .is_some_and(|&t| now.saturating_sub(t) >= window)
        {
            self.stream_sent.pop_front();
        }
        if self.stream_sent.len() >= rift_remote::STREAM_RATE {
            self.stream_due = self.stream_sent.front().map(|t| t + window);
            return;
        }
        self.stream_due = None;
        self.stream_sent.push_back(now);
        let json = match &self.follow {
            Some(f) => serde_json::json!({"t": "stream", "pane": f.pane, "after": f.pos}),
            None => serde_json::json!({"t": "stream", "pane": null, "after": null}),
        };
        self.send_json(net, &json.to_string(), rift_remote::MAX_CLIENT_MESSAGE);
    }

    /// The terminal no longer matches the stream: ask for a fresh repaint.
    fn request_fresh(&mut self, net: &mut dyn Net) {
        if let Some(f) = self.follow.as_mut() {
            f.pos = None;
            f.staged = None;
            f.repaint_next = None;
        }
        self.request_stream(net);
    }

    /// The staged repaint is complete: it replaces the attached terminal.
    fn commit_repaint(&mut self) {
        let Some(f) = self.follow.as_mut() else {
            return;
        };
        let Some(staged) = f.staged.take() else {
            return;
        };
        let Some(sink) = self.sinks.get(&f.pane) else {
            f.pos = None;
            return;
        };
        let mut pane = staged.pane;
        f.pos = Some(staged.seq);
        f.repaint_next = Some(staged.next);
        f.undrawn = false;
        if let Some(old) = &mut f.aside {
            // the view keeps its picture; until the desktop says that the
            // program is in use elsewhere, only for a moment
            pane.marks.carry_selection(&old.marks);
            *old = pane;
            if f.owner == Some(Owner::Mine) {
                f.shows_at = Some(self.now + TAKEN_MS);
            }
            return;
        }
        let mut held = sink.lock().unwrap_or_else(|e| e.into_inner());
        // the view redraws on a changed generation: never the old one again
        pane.generation = held.generation + pane.generation + 1;
        // the blocks the person selected stay selected, and their long lines
        // as switched (in this view, or the one before it)
        pane.marks.carry_selection(&held.marks);
        if let Some(picks) = self.selected.remove(&f.pane) {
            pane.marks.pick(&picks);
        }
        *held = pane;
    }

    fn on_stream_frame(&mut self, net: &mut dyn Net, body: &[u8]) {
        if let Some((_, pane, _, _)) = parse_stream_frame(body)
            && self.follow.as_ref().is_some_and(|f| f.pane == pane)
        {
            self.traffic.2 += 1;
        }
        self.apply_stream_frame(net, body);
        self.sync_tall(net);
    }

    fn apply_stream_frame(&mut self, net: &mut dyn Net, body: &[u8]) {
        let Some((kind, pane, seq, bytes)) = parse_stream_frame(body) else {
            return;
        };
        let Some(f) = self.follow.as_mut().filter(|f| f.pane == pane) else {
            // a pane this phone does not follow (any more)
            return;
        };
        match kind {
            StreamKind::Repaint => {
                let Some(st) = f.staged.as_mut() else {
                    // the rest of a repaint already shown: the shown
                    // terminal takes it, as the staged one would have
                    let Some(next) = f.repaint_next else {
                        return;
                    };
                    // (an offset past u64 is no frame of ours)
                    let Some(end) = next.checked_add(bytes.len() as u64).filter(|_| seq == next)
                    else {
                        self.request_fresh(net);
                        return;
                    };
                    if self.fed(|p| p.feed_repaint(bytes)).is_some()
                        && let Some(f) = self.follow.as_mut()
                    {
                        f.repaint_next = Some(end);
                    }
                    return;
                };
                let Some(end) = st
                    .next
                    .checked_add(bytes.len() as u64)
                    .filter(|_| seq == st.next)
                else {
                    self.request_fresh(net);
                    return;
                };
                st.pane.feed_repaint(bytes);
                st.next = end;
                st.deadline = self.now + REPAINT_SETTLE_MS;
            }
            StreamKind::Live => {
                self.commit_repaint();
                let Some(f) = self.follow.as_mut() else {
                    return;
                };
                // live bytes end the repaint
                f.repaint_next = None;
                if !self.sinks.contains_key(&pane) {
                    // no terminal: nothing is held, a later attach starts over
                    f.pos = None;
                    return;
                }
                let Some(pos) = f.pos else {
                    return;
                };
                // an offset past u64 is no frame of this stream
                let Some(end) = seq.checked_add(bytes.len() as u64) else {
                    self.request_fresh(net);
                    return;
                };
                if end <= pos {
                    return;
                }
                if seq > pos {
                    // bytes missing: the terminal is no longer the desktop's
                    self.request_fresh(net);
                    return;
                }
                let fresh = &bytes[(pos - seq) as usize..];
                f.pos = Some(end);
                f.undrawn = false;
                self.fed(|p| p.feed(fresh));
                self.answered();
            }
        }
    }

    /// A `stream_start` ([`ServerMsg::StreamStart`]; any other message is
    /// ignored).
    fn on_stream_start(&mut self, net: &mut dyn Net, msg: ServerMsg) {
        let ServerMsg::StreamStart {
            pane,
            seq,
            cols,
            rows,
            resume,
            ambiguous_wide,
            scrollback,
        } = msg
        else {
            return;
        };
        let now = self.now;
        let Some(f) = self.follow.as_mut().filter(|f| f.pane == pane) else {
            return;
        };
        f.staged = None;
        f.repaint_next = None;
        if resume {
            if f.pos != Some(seq) {
                self.request_fresh(net);
            } else {
                self.fed(|p| p.term.set_ambiguous_wide(ambiguous_wide));
            }
            return;
        }
        // measured as the desktop measures East Asian Ambiguous characters
        // keeping as much history as the desktop's pane
        let mut term = Pane::with_scrollback(cols as usize, rows as usize, scrollback);
        term.term.set_ambiguous_wide(ambiguous_wide);
        f.pos = None;
        f.staged = Some(Staged {
            pane: term,
            seq,
            next: 0,
            deadline: now + REPAINT_SETTLE_MS,
        });
        // the `owner` after the repaint can say that the program is in use
        // elsewhere by now: its picture is kept until then
        if f.owner == Some(Owner::Mine) && f.aside.is_none() {
            self.keep_picture();
        }
    }

    fn on_stream_resize(&mut self, net: &mut dyn Net, pane: u64, seq: u64, size: (u16, u16)) {
        let Some(f) = self.follow.as_ref().filter(|f| f.pane == pane) else {
            return;
        };
        let Some(pos) = f.pos else {
            return;
        };
        if pos != seq {
            self.request_fresh(net);
            return;
        }
        self.fed(|p| p.resize(size.0 as usize, size.1 as usize));
        // taken back, the program has this phone's size: what it draws next
        let now = self.now;
        if let Some(f) = self.follow.as_mut() {
            f.undrawn = true;
            if f.shows_at.is_some() {
                f.shows_at = Some(now + REDRAW_MS);
            }
        }
    }

    // --- the caller's I/O ----------------------------------------------------

    /// Fires every timer due at `now`.
    pub fn tick(&mut self, now: u64, net: &mut dyn Net) {
        self.now = now;
        if self.tall.is_some_and(|t| t.1 <= now) {
            self.sync_tall(net);
        }
        // one at a time: a timer's work can set or clear the others
        for _ in 0..64 {
            if let Some(i) = self.lan_probes.iter().position(|p| p.deadline <= now) {
                self.drop_probe(net, i, NO_ANSWER.into());
                continue;
            }
            if self.lan_timer.is_some_and(|t| t <= now) {
                self.lan_timer = None;
                self.race_next_lan(net);
                self.lan_timer = self.next_lan().map(|_| now + LAN_STAGGER_MS);
                continue;
            }
            if self.relay_timer.is_some_and(|t| t <= now) {
                self.race_relay(net);
                continue;
            }
            if self.handshake_timer.is_some_and(|t| t <= now) {
                self.handshake_timer = None;
                if self.ws.is_some() && self.noise.is_none() {
                    self.drop_attempt(net, Some(NO_ANSWER.into()));
                }
                continue;
            }
            if let Some((t, kind)) = self.retry_timer
                && t <= now
            {
                self.retry_timer = None;
                // stopped meanwhile
                if self.stopped {
                    continue;
                }
                if kind == RetryKind::Backoff {
                    self.set(None, |s| s.attempt += 1);
                }
                self.start_round(self.preferred, net);
                continue;
            }
            if self.idle_timer.is_some_and(|t| t <= now) {
                self.idle_timer = None;
                // an image still going out: the gateway's answers wait behind it
                let left = self.upload.as_ref().map_or(0, |u| u.1.saturating_sub(now));
                if left > 0 {
                    self.touch(left);
                } else {
                    self.drop_attempt(net, Some("gateway stopped responding".into()));
                }
                continue;
            }
            if let Some(t) = self.ping_timer
                && t <= now
            {
                self.ping_timer = Some(t + self.ping_interval());
                self.ping(net);
                continue;
            }
            if self
                .follow
                .as_ref()
                .and_then(|f| f.staged.as_ref())
                .is_some_and(|s| s.deadline <= now)
            {
                self.commit_repaint();
                continue;
            }
            let shows_at = self.follow.as_ref().and_then(|f| f.shows_at);
            if shows_at.is_some_and(|t| t <= now) {
                self.show_fed();
                continue;
            }
            if self.stream_due.is_some_and(|t| t <= now) {
                self.stream_due = None;
                if self.streams() {
                    self.send_stream(net);
                }
                continue;
            }
            break;
        }
        if self.traffic_dirty && self.traffic_next <= now {
            self.traffic_dirty = false;
            self.traffic_next = now + TRAFFIC_EVERY_MS;
            let (bytes_in, bytes_out, frames) = self.traffic;
            self.events.push(Event::Traffic {
                bytes_in,
                bytes_out,
                frames,
            });
        }
    }

    /// What socket `id` did.
    pub fn on_socket(&mut self, now: u64, net: &mut dyn Net, id: SockId, ev: SockEvent) {
        self.now = now;
        if let Some(i) = self.lan_probes.iter().position(|p| p.sock == id) {
            self.on_probe(net, i, ev);
            return;
        }
        if self.ws != Some(id) {
            return;
        }
        match ev {
            SockEvent::Open => self.on_open(net),
            SockEvent::Binary(bytes) => {
                if self.noise.is_some() {
                    self.checking = false;
                    self.touch(IDLE_TIMEOUT_MS);
                    if self.authed {
                        self.traffic.0 += bytes.len() as u64;
                        self.traffic_dirty = true;
                    }
                    self.on_transport_message(net, &bytes);
                } else {
                    self.on_handshake_message(net, &bytes);
                }
            }
            // Text frames are a protocol violation (binary only).
            SockEvent::Text => self.drop_attempt(net, Some("unexpected text frame".into())),
            SockEvent::Error(message) => {
                if self.attempt_error.is_none() {
                    self.attempt_error = Some(
                        message
                            .filter(|m| !m.is_empty())
                            .unwrap_or_else(|| "connection error".into()),
                    );
                }
                self.set(None, |s| {
                    s.error.get_or_insert_with(|| "connection error".into());
                });
            }
            SockEvent::Close(reason) => {
                // the relay says why it closed a phone whose gateway did not
                // answer; a close reason says more than a bare error
                if let Some(r) = reason.filter(|r| !r.is_empty())
                    && self
                        .attempt_error
                        .as_deref()
                        .is_none_or(|e| e == "connection error")
                {
                    self.attempt_error = Some(r);
                }
                self.drop_attempt(net, None);
            }
        }
    }

    fn on_probe(&mut self, net: &mut dyn Net, i: usize, ev: SockEvent) {
        if ev != SockEvent::Open {
            let error = match ev {
                SockEvent::Error(m) => m.or_else(|| Some("connection error".into())),
                SockEvent::Close(reason) => reason,
                _ => None,
            };
            let error = error.filter(|e| !e.is_empty());
            self.drop_probe(net, i, error.unwrap_or_else(|| "connection closed".into()));
            return;
        }
        let p = self.lan_probes.remove(i);
        let Some(at) = self.lan_index(&p.address) else {
            net.close(p.sock);
            return;
        };
        if self.authed {
            // still open over the relay: the first address to answer takes over
            self.relay_put_off = false;
            self.mismatched_this_round = 0;
            self.state.paths = self.endpoints.iter().map(PathStatus::fresh).collect();
        } else if self.noise.is_some() && self.hello.pair.is_some() {
            // the pairing secret is out over the relay and works once: that
            // connection goes on, and its welcome tries the addresses again
            net.close(p.sock);
            self.state.paths[at].state = PathState::Idle;
            self.lan_tried_this_round = false;
            return;
        } else {
            // the first LAN socket to open wins the round's race
            self.relay_put_off |= self.endpoints[self.current].is_relay();
            self.put_off_others();
        }
        self.teardown(net);
        self.current = at;
        self.open(net, Some(p.sock));
    }

    /// The probe `i` did not open: in a round, its path failed.
    fn drop_probe(&mut self, net: &mut dyn Net, i: usize, error: String) {
        let p = self.lan_probes.remove(i);
        net.close(p.sock);
        if !self.authed
            && let Some(at) = self.lan_index(&p.address)
        {
            self.path_failed(at, error, p.at);
        }
    }

    fn lan_index(&self, address: &str) -> Option<usize> {
        self.endpoints
            .iter()
            .position(|e| matches!(e, Endpoint::Lan { address: a } if a == address))
    }

    // --- connection lifecycle ------------------------------------------------

    fn start_round(&mut self, from: usize, net: &mut dyn Net) {
        self.relay_put_off = false;
        self.lan_tried_this_round = false;
        self.mismatched_this_round = 0;
        self.current = from;
        self.state.paths = self.endpoints.iter().map(PathStatus::fresh).collect();
        self.open(net, None);
    }

    /// The next LAN address this round did not try, after the current path.
    fn next_lan(&self) -> Option<usize> {
        let n = self.endpoints.len();
        (1..n)
            .map(|k| (self.current + k) % n)
            .find(|&i| !self.endpoints[i].is_relay() && self.untried(i))
    }

    /// The relay, when this round did not try it.
    fn next_relay(&self) -> Option<usize> {
        let i = self.endpoints.len() - 1;
        (self.has_relay && self.untried(i)).then_some(i)
    }

    fn untried(&self, i: usize) -> bool {
        self.state.paths[i].state == PathState::Idle
    }

    /// Dials the next LAN address beside the current path.
    fn race_next_lan(&mut self, net: &mut dyn Net) {
        let Some(i) = self.next_lan() else {
            return;
        };
        let Endpoint::Lan { address } = self.endpoints[i].clone() else {
            return;
        };
        self.set(None, |s| s.paths[i].state = PathState::Trying);
        self.probe_lan(net, vec![address]);
    }

    /// The head start is over: the relay becomes the current path, and the
    /// LAN dials go on beside it.
    fn race_relay(&mut self, net: &mut dyn Net) {
        self.relay_timer = None;
        while self.next_lan().is_some() {
            self.race_next_lan(net);
        }
        let Some(relay) = self.next_relay() else {
            return;
        };
        if let Endpoint::Lan { address } = self.endpoints[self.current].clone()
            && let Some(sock) = self.ws.take()
        {
            self.lan_probes.push(Probe {
                sock,
                address,
                at: self.attempt_at,
                deadline: self.handshake_timer.unwrap_or(self.now),
            });
        }
        self.current = relay;
        self.open(net, None);
    }

    /// A LAN socket opened: the round's other tries are closed (by the
    /// caller) and count as not made, for when it fails its handshake.
    fn put_off_others(&mut self) {
        let current = self.current;
        let opened = self.state.paths[current].reached && !self.endpoints[current].is_relay();
        for (i, p) in self.state.paths.iter_mut().enumerate() {
            if p.state == PathState::Trying && !(opened && i == current) {
                p.state = PathState::Idle;
            }
        }
    }

    /// Connects over the current path; `opened`: a LAN socket that already
    /// answered beside the relay.
    fn open(&mut self, net: &mut dyn Net, opened: Option<SockId>) {
        let path = self.endpoints[self.current].clone();
        let address = match &path {
            Endpoint::Lan { address } => address.clone(),
            Endpoint::Relay { url } => url.clone(),
        };
        if !path.is_relay() {
            self.lan_tried_this_round = true;
        }
        self.attempt_at = self.now;
        self.attempt_error = None;
        let at = self.attempt_at;
        let current = self.current;
        self.set(Some(ConnStatus::Connecting), |s| {
            s.retry_in_ms = None;
            s.retry_at = None;
            s.address = Some(address.clone());
            s.path = Some(path.clone());
            s.since = Some(s.since.unwrap_or(at));
            let p = &mut s.paths[current];
            p.state = PathState::Trying;
            p.error = None;
            p.waited_ms = None;
            p.latency_ms = None;
            p.reached = false;
        });
        let deadline = if path.is_relay() {
            RELAY_HANDSHAKE_TIMEOUT_MS
        } else if self.has_relay {
            LAN_HANDSHAKE_TIMEOUT_MS
        } else {
            HANDSHAKE_TIMEOUT_MS
        };
        let id = opened.unwrap_or_else(|| {
            net.open(&match &path {
                Endpoint::Lan { address } => ws_url(address),
                Endpoint::Relay { url } => relay_connect_url(url, &self.gateway_key),
            })
        });
        self.ws = Some(id);
        self.handshake_timer = Some(self.now + deadline);
        if path.is_relay() {
            self.lan_timer = None;
            self.relay_timer = None;
        } else if self.next_relay().is_some() {
            let head_start = if self.relay_put_off {
                0
            } else {
                LAN_HEAD_START_MS
            };
            self.lan_timer = self.next_lan().map(|_| at + LAN_STAGGER_MS);
            self.relay_timer.get_or_insert(at + head_start);
        }
        // a probe's socket answered already: its open does not come again
        if opened.is_some() {
            self.on_open(net);
        }
    }

    fn on_open(&mut self, net: &mut dyn Net) {
        let current = self.current;
        self.state.paths[current].reached = true;
        if !self.endpoints[current].is_relay() {
            self.lan_timer = None;
            self.relay_timer = None;
            self.close_lan_probes(net);
            self.put_off_others();
        }
        self.set(None, |_| {});
        let mut hs = match transport::builder()
            .local_private_key(&self.identity)
            .and_then(|b| b.build_initiator())
        {
            Ok(hs) => hs,
            Err(e) => {
                self.drop_attempt(net, Some(e.to_string()));
                return;
            }
        };
        let mut buf = vec![0u8; NOISE_MAX];
        match hs.write_message(&[], &mut buf) {
            Ok(n) => {
                self.hs = Some(Box::new(hs));
                self.send_raw(net, buf[..n].to_vec());
            }
            Err(e) => self.drop_attempt(net, Some(e.to_string())),
        }
    }

    /// Message 2 from the gateway: check the pinned key and its hello,
    /// answer with message 3.
    fn on_handshake_message(&mut self, net: &mut dyn Net, bytes: &[u8]) {
        let Some(mut hs) = self.hs.take().filter(|h| !h.is_my_turn()) else {
            self.drop_attempt(net, Some("unexpected handshake message".into()));
            return;
        };
        let mut buf = vec![0u8; NOISE_MAX];
        let read = hs.read_message(bytes, &mut buf);
        let remote: Option<[u8; KEY_LEN]> = hs.get_remote_static().and_then(|k| k.try_into().ok());
        if let Some(k) = remote
            && k != self.gateway_key
        {
            // The rest of message 2 decrypts only for a responder that holds
            // that key, so a key merely claimed is never reported.
            let proven = read.is_ok().then_some(k);
            self.key_mismatch(net, KEY_MISMATCH.into(), proven);
            return;
        }
        let n = match read {
            Ok(n) => n,
            Err(e) => {
                self.drop_attempt(net, Some(format!("handshake failed: {e}")));
                return;
            }
        };
        let Ok(hello) = serde_json::from_slice::<GatewayHello>(&buf[..n]) else {
            self.drop_attempt(net, Some("bad gateway hello".into()));
            return;
        };
        if hello.v != VERSION {
            let msg = format!(
                "the computer speaks protocol version {}, this app {VERSION}",
                hello.v
            );
            self.fail(net, Failure::Version, msg);
            return;
        }
        self.events.push(Event::Hello(hello));
        let ours = ClientHello {
            v: VERSION,
            name: self.hello.name.clone(),
            platform: self.hello.platform.clone(),
            pair: self.hello.pair.clone(),
            role: None,
            started: self.hello.started,
        };
        let body = serde_json::to_vec(&ours).unwrap_or_default();
        let sent = hs.write_message(&body, &mut buf).map(|n| buf[..n].to_vec());
        let frame = match sent {
            Ok(f) => f,
            Err(e) => {
                self.drop_attempt(net, Some(e.to_string()));
                return;
            }
        };
        self.send_raw(net, frame);
        match hs.into_transport_mode() {
            Ok(t) => self.noise = Some(Box::new(t)),
            Err(e) => {
                self.drop_attempt(net, Some(e.to_string()));
                return;
            }
        }
        self.handshake_timer = None;
        self.start_pings();
        self.touch(IDLE_TIMEOUT_MS);
    }

    fn ping_interval(&self) -> u64 {
        if self.speed_probe {
            PROBE_INTERVAL_MS
        } else {
            PING_INTERVAL_MS
        }
    }

    fn start_pings(&mut self) {
        self.ping_timer = Some(self.now + self.ping_interval());
    }

    /// A keep-alive ping, timed: its pong gives the path's round trip.
    fn ping(&mut self, net: &mut dyn Net) {
        self.ping_n += 1;
        let n = self.ping_n;
        self.pings_sent.push_back((n, self.now));
        // pongs that never came (a dropped link reconnects anyway): keep a few
        while self.pings_sent.len() > MAX_PINGS {
            self.pings_sent.pop_front();
        }
        let json = format!(r#"{{"t":"ping","n":{n}}}"#);
        self.send_json(net, &json, rift_remote::MAX_CLIENT_MESSAGE);
    }

    fn on_transport_message(&mut self, net: &mut dyn Net, bytes: &[u8]) {
        let Some(noise) = self.noise.as_mut() else {
            return;
        };
        let mut plain = vec![0u8; bytes.len()];
        let n = match noise.read_message(bytes, &mut plain) {
            Ok(n) => n,
            Err(_) => {
                // A forged or corrupted frame: this channel is unusable.
                self.drop_attempt(net, Some("decryption failed".into()));
                return;
            }
        };
        plain.truncate(n);
        if plain.first() == Some(&STREAM_FLAG) {
            self.on_stream_frame(net, &plain[1..]);
            return;
        }
        let msg = match self.rx.push(&plain) {
            Ok(Some(m)) => m,
            Ok(None) => return,
            Err(FrameError::TooLarge) => {
                self.drop_attempt(net, Some("message too large".into()));
                return;
            }
            Err(FrameError::BadFlag) => {
                let e = match plain.first() {
                    None => "empty chunk".to_string(),
                    Some(f) => format!("bad chunk flag {f}"),
                };
                self.drop_attempt(net, Some(e));
                return;
            }
        };
        // a repaint's frames come back to back: anything else ends it
        self.commit_repaint();
        self.handle(net, msg);
    }

    fn handle(&mut self, net: &mut dyn Net, raw: Vec<u8>) {
        let Ok(value) = serde_json::from_slice::<serde_json::Value>(&raw) else {
            return;
        };
        let Some(t) = value.get("t").and_then(|t| t.as_str()) else {
            return;
        };
        let Ok(text) = String::from_utf8(raw) else {
            return;
        };
        let typed = || serde_json::from_value::<ServerMsg>(value.clone()).ok();
        match t {
            "welcome" => {
                if let Some(ServerMsg::Welcome {
                    features,
                    addresses,
                    permission,
                    ..
                }) = typed()
                {
                    self.operate = permission == rift_remote::protocol::Permission::Operate;
                    self.on_welcome(net, text, features, addresses);
                }
            }
            "closing" => {
                if let Some(ServerMsg::Closing { reason, back_in_s }) = typed() {
                    let at = self.now;
                    self.set(None, |s| {
                        s.closing = Some(Closing {
                            reason,
                            back_in_s,
                            at,
                        })
                    });
                    self.events.push(Event::Msg(text));
                }
            }
            "pong" => {
                if let Some(ServerMsg::Pong { n }) = typed() {
                    self.on_pong(n);
                }
            }
            "error" => {
                if let Some(ServerMsg::Error { code, message }) = typed() {
                    self.events.push(Event::Msg(text));
                    match code {
                        ErrorCode::Auth => self.fail(net, Failure::Auth, message),
                        ErrorCode::Version => self.fail(net, Failure::Version, message),
                        _ => self.set(None, |s| s.error = Some(message)),
                    }
                }
            }
            "ack" => {
                if let Some(ServerMsg::Ack { id, .. }) = typed() {
                    // an image's answer: nothing more of it goes out
                    if self.upload.as_ref().is_some_and(|u| u.0 == id) {
                        self.upload = None;
                    }
                }
                self.events.push(Event::Msg(text));
            }
            "stream_start" => {
                // a desktop from before `ambiguous_wide` leaves it out: narrow
                let mut v = value.clone();
                if let Some(o) = v.as_object_mut() {
                    o.entry("ambiguous_wide").or_insert(false.into());
                }
                if let Ok(msg @ ServerMsg::StreamStart { .. }) =
                    serde_json::from_value::<ServerMsg>(v)
                {
                    self.on_stream_start(net, msg);
                    self.events.push(Event::Msg(text));
                }
            }
            "stream_resize" => {
                if let Some(ServerMsg::StreamResize {
                    pane,
                    seq,
                    cols,
                    rows,
                }) = typed()
                {
                    self.on_stream_resize(net, pane, seq, (cols, rows));
                    self.events.push(Event::Msg(text));
                }
            }
            "owner" => {
                if let Some(ServerMsg::Owner { pane, yours, none }) = typed() {
                    let owner = match (none, yours) {
                        (true, _) => Owner::NoProgram,
                        (_, true) => Owner::Mine,
                        _ => Owner::Theirs,
                    };
                    self.on_owner(net, pane, owner);
                    self.events.push(Event::Msg(text));
                }
            }
            "stream_end" => {
                if let Some(ServerMsg::StreamEnd { pane, reason }) = typed() {
                    if self.follow.as_ref().is_some_and(|f| f.pane == pane) {
                        // `stopped` for a pane still followed: replaced by a
                        // newer `stream` of ours, whose start follows
                        if reason != StreamEndReason::Stopped {
                            self.follow = None;
                        }
                    }
                    self.events.push(Event::Msg(text));
                }
            }
            _ => self.events.push(Event::Msg(text)),
        }
    }

    fn on_welcome(
        &mut self,
        net: &mut dyn Net,
        text: String,
        features: Vec<String>,
        addresses: Vec<String>,
    ) {
        self.authed = true;
        // a new connection: its numbers start over
        self.echo_at = None;
        self.scroll_at = None;
        self.last_input_at = None;
        self.traffic = (0, 0, 0);
        self.traffic_dirty = true;
        self.traffic_next = 0;
        self.preferred = self.current;
        if !self.endpoints[self.current].is_relay() {
            self.last_lan = self.current;
        }
        let current = self.current;
        self.set(Some(ConnStatus::Open), |s| {
            s.attempt = 0;
            s.error = None;
            s.failure = None;
            s.since = None;
            s.retry_at = None;
            s.closing = None;
            for (i, p) in s.paths.iter_mut().enumerate() {
                p.state = if i == current {
                    PathState::Ok
                } else {
                    PathState::Idle
                };
                p.error = None;
                p.waited_ms = None;
                p.latency_ms = None;
                p.reached = i == current;
            }
        });
        // the pairing secret is spent
        self.hello.pair = None;
        self.features = features;
        // a new connection: the gateway counts its `stream`s anew
        self.stream_sent.clear();
        self.stream_due = None;
        // the pane first: its bytes come back before anything else
        self.request_stream(net);
        self.learn_addresses(net, addresses);
        self.events.push(Event::Msg(text));
        // the first round trip, so the Connection sheet has a latency early
        self.ping(net);
    }

    fn on_pong(&mut self, n: u64) {
        let Some(i) = self.pings_sent.iter().position(|p| p.0 == n) else {
            return;
        };
        let (_, at) = self.pings_sent.remove(i).unwrap_or_default();
        let ms = self.now.saturating_sub(at).max(1);
        let current = self.current;
        self.events.push(Event::Pong { ms });
        if self.state.paths[current].latency_ms != Some(ms) {
            self.set(None, |s| s.paths[current].latency_ms = Some(ms));
        }
    }

    /// The computer's addresses now (`welcome`): they go first, the old
    /// ones after. Over the relay, the LAN addresses this round did not try
    /// are opened beside it; one that answers takes the connection over.
    fn learn_addresses(&mut self, net: &mut dyn Net, addresses: Vec<String>) {
        let known = self.lan_addresses();
        let fresh: Vec<String> = addresses
            .iter()
            .filter(|a| !known.contains(a))
            .cloned()
            .collect();
        if !fresh.is_empty() {
            self.merge_addresses(&addresses, &known);
        }
        if self.endpoints[self.current].is_relay() {
            let probe = if self.lan_tried_this_round {
                fresh
            } else {
                self.lan_addresses()
            };
            self.probe_lan(net, probe);
        }
    }

    fn merge_addresses(&mut self, addresses: &[String], known: &[String]) {
        let at = self.endpoints[self.current].clone();
        let preferred = self.endpoints[self.preferred].clone();
        let last_lan = self.endpoints[self.last_lan].clone();
        let mut lan: Vec<String> = addresses.to_vec();
        lan.extend(known.iter().filter(|a| !addresses.contains(a)).cloned());
        lan.truncate(addresses.len().max(MAX_KEPT_ADDRESSES));
        let relay = self.endpoints.iter().find_map(|e| match e {
            Endpoint::Relay { url } => Some(url.clone()),
            Endpoint::Lan { .. } => None,
        });
        let old = self.state.paths.clone();
        self.endpoints = endpoints_for(&lan, relay.as_deref());
        let index_of =
            |eps: &[Endpoint], e: &Endpoint| eps.iter().position(|x| x == e).unwrap_or(0);
        self.current = index_of(&self.endpoints, &at);
        self.preferred = index_of(&self.endpoints, &preferred);
        self.last_lan = index_of(&self.endpoints, &last_lan);
        let paths = self
            .endpoints
            .iter()
            .map(|path| {
                old.iter()
                    .find(|p| p.path == *path)
                    .cloned()
                    .unwrap_or_else(|| PathStatus::fresh(path))
            })
            .collect();
        self.set(None, |s| s.paths = paths);
    }

    fn probe_lan(&mut self, net: &mut dyn Net, addresses: Vec<String>) {
        for address in addresses {
            // still opening from the round's race
            if self.lan_probes.iter().any(|p| p.address == address) {
                continue;
            }
            let sock = net.open(&ws_url(&address));
            self.lan_probes.push(Probe {
                sock,
                address,
                at: self.now,
                deadline: self.now + LAN_HANDSHAKE_TIMEOUT_MS,
            });
        }
    }

    fn close_lan_probes(&mut self, net: &mut dyn Net) {
        for p in std::mem::take(&mut self.lan_probes) {
            net.close(p.sock);
        }
    }

    /// Encrypts and sends one JSON message; false without a channel or
    /// when it is larger than `max`.
    fn send_json(&mut self, net: &mut dyn Net, json: &str, max: usize) -> bool {
        if json.len() > max {
            return false;
        }
        let (Some(noise), Some(ws)) = (self.noise.as_mut(), self.ws) else {
            return false;
        };
        let Ok(frames) = transport::seal(noise, json.as_bytes()) else {
            return false;
        };
        for f in frames {
            if self.authed {
                self.traffic.1 += f.len() as u64;
                self.traffic_dirty = true;
            }
            net.send(ws, f);
        }
        true
    }

    fn send_raw(&mut self, net: &mut dyn Net, frame: Vec<u8>) {
        if let Some(ws) = self.ws {
            if self.authed {
                self.traffic.1 += frame.len() as u64;
                self.traffic_dirty = true;
            }
            net.send(ws, frame);
        }
    }

    fn touch(&mut self, ms: u64) {
        self.idle_timer = Some(self.now + ms);
    }

    /// The current attempt ended without a welcome: its path failed.
    fn fail_path(&mut self, error: Option<String>) {
        let current = self.current;
        if self.state.paths.get(current).map(|p| p.state) != Some(PathState::Trying) {
            return;
        }
        let error = error
            .or_else(|| self.attempt_error.clone())
            .unwrap_or_else(|| "connection closed".into());
        self.path_failed(current, error, self.attempt_at);
    }

    /// The try of path `i` that began at `at` failed.
    fn path_failed(&mut self, i: usize, error: String, at: u64) {
        let waited = self.now.saturating_sub(at);
        self.set(None, |s| {
            let p = &mut s.paths[i];
            p.state = PathState::Failed;
            p.error = Some(error);
            p.waited_ms = Some(waited);
        });
    }

    /// No attempt is in flight any more: `trying` paths go back to `idle`.
    fn idle_trying(&mut self) {
        if self
            .state
            .paths
            .iter()
            .any(|p| p.state == PathState::Trying)
        {
            self.set(None, |s| {
                for p in s.paths.iter_mut().filter(|p| p.state == PathState::Trying) {
                    p.state = PathState::Idle;
                }
            });
        }
    }

    /// The current socket is done (closed, broken or timed out): try the
    /// next address or back off.
    fn drop_attempt(&mut self, net: &mut dyn Net, error: Option<String>) {
        let was_open = self.authed;
        let checking = self.checking;
        if was_open || self.stopped {
            self.teardown(net);
        } else {
            // the round's other tries go on
            self.drop_socket(net);
        }
        if let Some(e) = &error {
            let e = e.clone();
            self.set(None, |s| s.error = Some(e));
        }
        if was_open {
            let now = self.now;
            let current = self.current;
            let e = error
                .clone()
                .or_else(|| self.attempt_error.clone())
                .unwrap_or_else(|| "connection closed".into());
            self.set(None, |s| {
                s.since = Some(now);
                let p = &mut s.paths[current];
                p.state = PathState::Failed;
                p.error = Some(e);
                p.waited_ms = None;
                p.latency_ms = None;
            });
        } else if self.stopped {
            self.idle_trying();
        } else {
            self.fail_path(error);
        }
        if self.stopped {
            if self.state.status != ConnStatus::Failed {
                self.set(Some(ConnStatus::Closed), |s| {
                    s.retry_in_ms = None;
                    s.retry_at = None;
                });
            }
            return;
        }
        if was_open
            && let Some((failure, why)) = self
                .state
                .closing
                .as_ref()
                .and_then(|c| Failure::of_closing(c.reason))
        {
            // Rift quit on the computer, or its remote access was turned off:
            // nothing answers until it is opened, or turned on, again
            self.fail(net, failure, why.into());
            return;
        }
        if was_open {
            // A working connection broke: a fresh round, from the path that worked.
            self.schedule_reconnect(net);
            if checking {
                // the person just came back to the app: no wait
                self.reconnect_now(self.now, net);
            }
            return;
        }
        self.attempt_failed(net);
    }

    /// Another key answered (message 3, with the hello, was never sent). A
    /// LAN address can belong to some other machine: go on to the next
    /// path. The relay routes by the pinned key, so a mismatch there, or on
    /// every path of the round, fails for good (once no LAN try is left).
    fn key_mismatch(&mut self, net: &mut dyn Net, error: String, proven: Option<[u8; KEY_LEN]>) {
        self.mismatched_this_round += 1;
        if proven.is_some() {
            self.answered_by = proven;
        }
        if (self.endpoints[self.current].is_relay() && self.lan_probes.is_empty())
            || self.mismatched_this_round >= self.endpoints.len()
        {
            self.fail(net, Failure::KeyMismatch, error);
            return;
        }
        self.drop_attempt(net, Some(error));
    }

    fn attempt_failed(&mut self, net: &mut dyn Net) {
        if self.stopped {
            return;
        }
        if let Some(i) = self.next_lan() {
            self.current = i;
            self.open(net, None);
            return;
        }
        if !self.lan_probes.is_empty() {
            // a LAN address still opening: the round waits for it
            let p = self.lan_probes.remove(0);
            self.current = self.lan_index(&p.address).unwrap_or(0);
            self.ws = Some(p.sock);
            self.attempt_at = p.at;
            self.attempt_error = None;
            self.handshake_timer = Some(p.deadline);
            let path = self.endpoints[self.current].clone();
            self.set(None, |s| {
                s.address = Some(p.address);
                s.path = Some(path);
            });
            return;
        }
        if let Some(i) = self.next_relay() {
            self.current = i;
            self.open(net, None);
            return;
        }
        // the relay answered with another key while LAN tries were still out
        let mismatched =
            |p: &PathStatus| p.path.is_relay() && p.error.as_deref() == Some(KEY_MISMATCH);
        if self.state.paths.iter().any(mismatched) {
            self.fail(net, Failure::KeyMismatch, KEY_MISMATCH.into());
            return;
        }
        if !self.retry {
            let e = self
                .state
                .error
                .clone()
                .unwrap_or_else(|| "no address answered".into());
            self.fail(net, Failure::Unreachable, e);
            return;
        }
        self.schedule_reconnect(net);
    }

    fn fail(&mut self, net: &mut dyn Net, failure: Failure, error: String) {
        // a quiet round for a computer where Rift quit (or remote access was turned off) that
        // found nothing: still so there, not a computer that stopped answering
        let (failure, error) = match self.probe_quit {
            Some(kept) if self.probing && matches!(failure, Failure::GaveUp) => {
                let why = match kept {
                    Failure::RemoteOff => "Remote access is off on the computer",
                    _ => "Rift quit on the computer",
                };
                (kept, why.to_string())
            }
            _ => (failure, error),
        };
        self.stopped = true;
        self.teardown(net);
        self.fail_path(Some(error.clone()));
        self.idle_trying();
        self.set(Some(ConnStatus::Failed), |s| {
            s.failure = Some(failure);
            s.error = Some(error);
            s.retry_in_ms = None;
            s.retry_at = None;
            s.closing = None;
        });
    }

    fn schedule_reconnect(&mut self, net: &mut dyn Net) {
        if self.stopped {
            return;
        }
        let now = self.now;
        if let Some(c) = self
            .state
            .closing
            .as_ref()
            .filter(|c| c.reason == ClosingReason::Update)
        {
            if now.saturating_sub(c.at) < UPDATE_GRACE_MS {
                // Rift is restarting on the computer: a steady cadence, not counted
                self.set(Some(ConnStatus::Closed), |s| {
                    s.retry_in_ms = Some(UPDATE_RETRY_MS);
                    s.retry_at = Some(now + UPDATE_RETRY_MS);
                });
                self.retry_timer = Some((now + UPDATE_RETRY_MS, RetryKind::Update));
                return;
            }
            // it has not come back: the usual backoff and retry limit from here
            self.set(None, |s| {
                s.closing = None;
                s.attempt = 0;
            });
        }
        if self.state.attempt >= MAX_RETRIES {
            let e = self.state.error.clone().unwrap_or_else(|| NO_ANSWER.into());
            self.fail(net, Failure::GaveUp, e);
            return;
        }
        let delay = backoff_delay(self.state.attempt, (self.random)());
        self.set(Some(ConnStatus::Closed), |s| {
            s.retry_in_ms = Some(delay);
            s.retry_at = Some(now + delay);
        });
        self.retry_timer = Some((now + delay, RetryKind::Backoff));
    }

    /// Drops every socket and timer; events of the old sockets are ignored
    /// from here.
    fn teardown(&mut self, net: &mut dyn Net) {
        self.close_lan_probes(net);
        self.lan_timer = None;
        self.relay_timer = None;
        self.drop_socket(net);
    }

    /// Drops the current socket and its timers.
    fn drop_socket(&mut self, net: &mut dyn Net) {
        if let Some(ws) = self.ws.take() {
            net.close(ws);
        }
        self.hs = None;
        self.noise = None;
        self.rx = Reassembler::new(rift_remote::MAX_GATEWAY_MESSAGE);
        self.authed = false;
        self.checking = false;
        self.ping_timer = None;
        self.idle_timer = None;
        self.retry_timer = None;
        self.handshake_timer = None;
        self.upload = None;
        // the desktop's lease runs out by itself
        self.tall = None;
        // a repaint cut off: the terminal holds nothing to resume from
        if let Some(f) = self.follow.as_mut()
            && (f.staged.take().is_some() || f.repaint_next.take().is_some())
        {
            f.pos = None;
        }
    }

    /// Changes the state and reports it. `status`: the status this change
    /// sets (while a `probe` is out, only `open` and `failed` are heard).
    fn set(&mut self, status: Option<ConnStatus>, patch: impl FnOnce(&mut ConnState)) {
        if let Some(st) = status {
            self.state.status = st;
        }
        patch(&mut self.state);
        if self.probing {
            // the card keeps saying it stopped: its rows must not jump under a finger
            if !matches!(status, Some(ConnStatus::Open | ConnStatus::Failed)) {
                return;
            }
            self.probing = false;
        }
        self.events.push(Event::State(Box::new(self.state.clone())));
    }
}

/// The app's message, when it may go out through the core: a `ClientMsg`
/// other than the ones the core owns.
pub fn check_outgoing(json: &str) -> Option<ClientMsg> {
    let msg: ClientMsg = serde_json::from_str(json).ok()?;
    if matches!(msg, ClientMsg::Stream { .. } | ClientMsg::Ping { .. }) {
        return None;
    }
    (json.len() <= outgoing_limit(&msg)).then_some(msg)
}

/// The largest message of its kind: an `upload` chunk, a `paste` or a `say`
/// may pass the usual limit.
pub fn outgoing_limit(msg: &ClientMsg) -> usize {
    match msg {
        ClientMsg::Upload { .. } | ClientMsg::Paste { .. } | ClientMsg::Say { .. } => {
            rift_remote::MAX_UPLOAD_MESSAGE
        }
        _ => rift_remote::MAX_CLIENT_MESSAGE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_to_an_agent_may_be_as_large_as_a_paste() {
        let text = "a".repeat(rift_remote::MAX_PASTE);
        for t in ["say", "paste"] {
            let json = format!(r#"{{"t":"{t}","id":"m1","pane":1,"text":"{text}"}}"#);
            assert!(check_outgoing(&json).is_some(), "{t}");
        }
        let keys = format!(r#"{{"t":"text","id":"m1","pane":1,"text":"{text}"}}"#);
        assert!(check_outgoing(&keys).is_none(), "typed text stays small");
    }
}
