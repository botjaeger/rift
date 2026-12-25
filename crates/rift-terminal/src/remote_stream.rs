//! A pane's byte stream (protocol feature `stream`) between a window and
//! the remote gateway.
//!
//! The window answers `remote-stream` on its control socket with the
//! response line `{"ok":true,"scrollback":N}` (`N`: the history rows the
//! pane keeps at most, which the gateway puts on every start it reads; the
//! frames do not carry it), then keeps the connection as a one-way push
//! channel of frames: `kind` u8, `seq` u64 LE, `len` u32 LE, then `len`
//! bytes. Kinds:
//!
//! | kind | `seq` | payload |
//! |---|---|---|
//! | 0 start | where live bytes go on | `cols` u16 LE, `rows` u16 LE, `resume` u8, `ambiguous_wide` u8, the repaint |
//! | 1 bytes | the first byte's stream offset | the bytes |
//! | 2 resize | after the bytes up to it | `cols` u16 LE, `rows` u16 LE |
//! | 3 end | 0 | `reason` u8: 0 gone, 1 stopped, 2 denied |
//! | 4 owner | 0 | `side` u8: 0 no full-screen program, 1 the computer, 2 a phone, whose device id follows (UTF-8, at most [`MAX_DEVICE_ID`] bytes) |
//!
//! The owner goes only to a gateway that asked for it (`owner` in the
//! request): one of an earlier version ends the stream at a kind it does
//! not know.
//!
//! Bounded both ways: the window writes with the control socket's write
//! timeout (a gateway that stops reading ends the stream), and the
//! gateway's reader hands frames on through a bounded queue
//! ([`QUEUE_FRAMES`]). Either side closing the socket ends it. A start
//! after the first is fresh: the follower fell out of the pane's ring, the
//! pane changed in a way its bytes do not carry, or another shell took the
//! place of the pane's ([`PaneFeed`]).
//!
//! The control connection's own thread opens the stream ([`answer_pending`]):
//! a phone that connects while the UI thread hangs still gets the pane's
//! present screen and what follows.

use crate::control::{Pending, Request, Response, StreamHandle};
use rift_pty::StreamSource;
use rift_pty::stream::{Event, Follower, Next, Start};
use rift_remote::protocol::StreamEndReason;
use rift_remote::{Owner, StreamEvent, StreamFeed};
use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const START: u8 = 0;
const BYTES: u8 = 1;
const RESIZE: u8 = 2;
const END: u8 = 3;
const OWNER: u8 = 4;
/// A device id is 8 characters ([`rift_remote::registry`]).
const MAX_DEVICE_ID: usize = 64;

/// Bytes one frame carries at most: a start's repaint is held to
/// [`rift_pty::stream::MAX_REPAINT_BYTES`] (fewer history rows past it).
pub const MAX_FRAME: usize = 32 << 20;
const _: () = assert!(
    MAX_FRAME >= rift_pty::stream::MAX_REPAINT_BYTES + 6 + rift_pty::stream::SYNC_BEGIN.len()
);
/// Live bytes the window reads from the pane's log per frame.
const LIVE_READ: usize = 256 << 10;
/// Frames the gateway's reader holds before it stops reading.
pub const QUEUE_FRAMES: usize = 64;

/// The open panes' streams, of every window of this process.
static PANES: Mutex<Option<HashMap<u64, StreamSource>>> = Mutex::new(None);
/// `remote_access`, for the threads that cannot ask the app.
static REMOTE_ACCESS: AtomicBool = AtomicBool::new(false);

/// The config's `remote_access`, at start and on every change.
pub fn set_remote_access(on: bool) {
    REMOTE_ACCESS.store(on, Ordering::Release);
}

/// Pane `id`'s shell started (or another one in its place): phones follow it
/// from here on. Panes that closed are let go of.
pub fn register(id: u64, source: StreamSource) {
    let mut panes = PANES.lock().unwrap();
    let panes = panes.get_or_insert_default();
    panes.retain(|_, s| !s.closed());
    panes.insert(id, source);
}

/// Pane `id` is open in a window of this process.
pub fn registered(id: u64) -> bool {
    let panes = PANES.lock().unwrap();
    (panes.as_ref().and_then(|p| p.get(&id))).is_some_and(|s| !s.closed())
}

/// `remote-stream`'s answer, or `None` for a pane that is not registered.
fn answer(pane: u64, after: Option<u64>, owner: bool) -> Option<Response> {
    if !REMOTE_ACCESS.load(Ordering::Acquire) {
        return Some(Response::error("remote access is off"));
    }
    let source = source_of(pane)?;
    let Some((follower, scrollback)) = source.follow() else {
        return Some(Response::error("no such pane"));
    };
    let feed = PaneFeed {
        pane,
        feed: LocalFeed {
            owner,
            ..LocalFeed::new(follower, after)
        },
    };
    Some(started(feed, scrollback))
}

/// The registered source of pane `id`'s present shell.
fn source_of(id: u64) -> Option<StreamSource> {
    PANES.lock().unwrap().as_ref()?.get(&id).cloned()
}

/// A pane's stream over the shells it runs: when its shell ends because
/// another one took its place (Restart, Reconnect, a session service that no
/// longer had it), the stream goes on with that one, from a fresh start. A
/// phone heard `gone` before, about a pane that is still there.
struct PaneFeed<L> {
    pane: u64,
    feed: LocalFeed<L>,
}

impl StreamFeed for PaneFeed<rift_pty::EventProxy> {
    fn next(&mut self, wait: Duration) -> StreamEvent {
        let e = self.feed.next(wait);
        // the shell in its place is registered before the old one closes
        if e == StreamEvent::End(StreamEndReason::Gone)
            && let Some((follower, _)) = source_of(self.pane).and_then(|s| s.follow())
        {
            self.feed = LocalFeed {
                owner: self.feed.owner,
                ..LocalFeed::new(follower, None)
            };
            return self.feed.next(Duration::ZERO);
        }
        e
    }
}

/// The answer that starts `source`'s stream: the control connection pushes
/// the feed after it. `owner`: the gateway knows the owner frames.
pub fn respond(source: &StreamSource, after: Option<u64>, owner: bool) -> Response {
    match source.follow() {
        Some((follower, scrollback)) => respond_with(follower, scrollback, after, owner),
        None => Response::error("no such pane"),
    }
}

/// [`respond`] for a terminal that is no pane (a view), which keeps
/// `scrollback` history rows.
pub fn respond_with<L>(
    follower: Follower<L>,
    scrollback: usize,
    after: Option<u64>,
    owner: bool,
) -> Response
where
    L: rift_pty::alacritty_terminal::event::EventListener + Send + Sync + 'static,
{
    let feed = LocalFeed {
        owner,
        ..LocalFeed::new(follower, after)
    };
    started(feed, scrollback)
}

fn started(feed: impl StreamFeed + 'static, scrollback: usize) -> Response {
    Response {
        ok: true,
        scrollback: Some(u32::try_from(scrollback).unwrap_or(u32::MAX)),
        stream: Some(StreamHandle::new(Box::new(WhileOn(feed)))),
        ..Default::default()
    }
}

/// A pane's feed for the gateway, until `remote_access` is turned off: the
/// control socket may stay open then (`control_api`), and the gateway may
/// not be the window's own to stop.
struct WhileOn<F>(F);

impl<F: StreamFeed> StreamFeed for WhileOn<F> {
    fn next(&mut self, wait: Duration) -> StreamEvent {
        if !REMOTE_ACCESS.load(Ordering::Acquire) {
            return StreamEvent::End(StreamEndReason::Denied);
        }
        self.0.next(wait)
    }
}

/// Answer `p` here, on the control connection's thread, if it is about a
/// view or a `remote-stream` of a registered pane; else it is the UI
/// thread's.
pub fn answer_pending(p: Pending) -> Option<Pending> {
    if let Some(response) = crate::agent_views::views().and_then(|v| v.answer(&p.request)) {
        let _ = p.reply.send(response);
        return None;
    }
    if let Request::RemoteStream {
        pane, after, owner, ..
    } = p.request
        && let Some(response) = answer(pane, after, owner)
    {
        let _ = p.reply.send(response);
        return None;
    }
    Some(p)
}

/// A pane's [`Follower`] as gateway stream events: a start (again after
/// the follower was lost), then its bytes and resizes.
pub struct LocalFeed<L> {
    follower: Follower<L>,
    /// The stream has not started: resume after this offset if the ring
    /// still holds it.
    first: Option<Option<u64>>,
    queued: VecDeque<StreamEvent>,
    /// Whether the reader knows [`StreamEvent::Owner`].
    owner: bool,
}

impl<L> LocalFeed<L> {
    pub fn new(follower: Follower<L>, after: Option<u64>) -> Self {
        LocalFeed {
            follower,
            first: Some(after),
            queued: VecDeque::new(),
            owner: true,
        }
    }
}

impl<L: rift_pty::alacritty_terminal::event::EventListener> LocalFeed<L> {
    fn start(&mut self, after: Option<u64>) -> StreamEvent {
        match self.follower.start(after) {
            None => StreamEvent::End(StreamEndReason::Gone),
            Some(Start::Resume {
                seq,
                cols,
                rows,
                ambiguous_wide,
            }) => StreamEvent::Start {
                seq,
                cols,
                rows,
                resume: true,
                ambiguous_wide,
                // the response line carries it
                scrollback: None,
                repaint: Vec::new(),
            },
            Some(Start::Fresh {
                seq,
                cols,
                rows,
                ambiguous_wide,
                repaint,
            }) => StreamEvent::Start {
                seq,
                cols,
                rows,
                resume: false,
                ambiguous_wide,
                scrollback: None,
                repaint,
            },
        }
    }
}

/// `RIFT_STREAM_TRACE=<file>` (debugging): every event a window sends the
/// gateway for a phone, appended to that file: `--- start SEQ CxR` and the
/// repaint, `--- bytes SEQ` and the bytes (each followed by `N` bytes and a
/// newline, `N` in the header's last field), `--- resize SEQ CxR`,
/// `--- end`. Replaying it shows what a phone's terminal holds. It holds
/// everything the pane printed: never set it where that output is private.
fn stream_trace(e: &StreamEvent) {
    use std::io::Write as _;
    static PATH: std::sync::OnceLock<Option<std::ffi::OsString>> = std::sync::OnceLock::new();
    let Some(path) = PATH.get_or_init(|| std::env::var_os("RIFT_STREAM_TRACE")) else {
        return;
    };
    let (head, bytes): (String, &[u8]) = match e {
        StreamEvent::Idle => return,
        StreamEvent::Start {
            seq,
            cols,
            rows,
            resume,
            repaint,
            ..
        } => (
            format!(
                "start {seq} {cols}x{rows} {} {}",
                u8::from(*resume),
                repaint.len()
            ),
            repaint,
        ),
        StreamEvent::Bytes { seq, data } => (format!("bytes {seq} {}", data.len()), data),
        StreamEvent::Resize { seq, cols, rows } => (format!("resize {seq} {cols}x{rows}"), &[]),
        StreamEvent::Owner(owner) => (format!("owner {owner:?}"), &[]),
        StreamEvent::End(_) => ("end".into(), &[]),
    };
    let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    else {
        return;
    };
    let _ = writeln!(f, "--- {head}");
    if !bytes.is_empty() {
        let _ = f.write_all(bytes);
        let _ = writeln!(f);
    }
}

impl<L: rift_pty::alacritty_terminal::event::EventListener + Send> StreamFeed for LocalFeed<L> {
    fn next(&mut self, wait: Duration) -> StreamEvent {
        let e = self.next_event(wait);
        stream_trace(&e);
        e
    }
}

impl<L: rift_pty::alacritty_terminal::event::EventListener + Send> LocalFeed<L> {
    fn next_event(&mut self, wait: Duration) -> StreamEvent {
        if let Some(after) = self.first.take() {
            return self.start(after);
        }
        if let Some(e) = self.queued.pop_front() {
            return e;
        }
        match self.follower.next(wait, LIVE_READ) {
            Next::Idle => StreamEvent::Idle,
            Next::Closed => StreamEvent::End(StreamEndReason::Gone),
            // out of the ring, or the pane changed under it: fresh
            Next::Lost => self.start(None),
            Next::Events(events) => {
                let owner = self.owner;
                self.queued
                    .extend(events.into_iter().filter_map(|e| match e {
                        Event::Bytes { seq, data } => Some(StreamEvent::Bytes { seq, data }),
                        Event::Resize { seq, cols, rows } => {
                            Some(StreamEvent::Resize { seq, cols, rows })
                        }
                        Event::Owner(o) => owner.then(|| StreamEvent::Owner(owner_of(o))),
                    }));
                self.queued.pop_front().unwrap_or(StreamEvent::Idle)
            }
        }
    }
}

fn owner_of(owner: rift_pty::stream::Owner) -> Owner {
    match owner {
        rift_pty::stream::Owner::NoProgram => Owner::NoProgram,
        rift_pty::stream::Owner::Computer => Owner::Computer,
        rift_pty::stream::Owner::Phone(id) => Owner::Phone(id),
    }
}

fn reason_byte(r: StreamEndReason) -> u8 {
    match r {
        StreamEndReason::Gone => 0,
        StreamEndReason::Stopped => 1,
        StreamEndReason::Denied => 2,
    }
}

/// Write one event as a frame (an `Idle` writes nothing).
pub fn write_event(out: &mut impl Write, e: &StreamEvent) -> std::io::Result<()> {
    let (kind, seq, payload): (u8, u64, Vec<u8>) = match e {
        StreamEvent::Idle => return Ok(()),
        StreamEvent::Start {
            seq,
            cols,
            rows,
            resume,
            ambiguous_wide,
            scrollback: _,
            repaint,
        } => {
            let mut p = Vec::with_capacity(6 + repaint.len());
            p.extend_from_slice(&cols.to_le_bytes());
            p.extend_from_slice(&rows.to_le_bytes());
            p.push(u8::from(*resume));
            p.push(u8::from(*ambiguous_wide));
            p.extend_from_slice(repaint);
            (START, *seq, p)
        }
        StreamEvent::Bytes { seq, data } => (BYTES, *seq, data.clone()),
        StreamEvent::Resize { seq, cols, rows } => {
            let mut p = cols.to_le_bytes().to_vec();
            p.extend_from_slice(&rows.to_le_bytes());
            (RESIZE, *seq, p)
        }
        StreamEvent::Owner(owner) => {
            let (side, id) = match owner {
                Owner::NoProgram => (0, ""),
                Owner::Computer => (1, ""),
                Owner::Phone(id) => (2, id.as_str()),
            };
            (OWNER, 0, [&[side], id.as_bytes()].concat())
        }
        StreamEvent::End(r) => (END, 0, vec![reason_byte(*r)]),
    };
    if payload.len() > MAX_FRAME {
        return Err(std::io::Error::other("stream frame too large"));
    }
    let mut head = [0u8; 13];
    head[0] = kind;
    head[1..9].copy_from_slice(&seq.to_le_bytes());
    head[9..13].copy_from_slice(&(payload.len() as u32).to_le_bytes());
    out.write_all(&head)?;
    out.write_all(&payload)?;
    out.flush()
}

/// Read one frame as an event; `None` at a clean end of the connection.
/// A frame that breaks the format is an error.
pub fn read_event(input: &mut impl Read) -> std::io::Result<Option<StreamEvent>> {
    let mut head = [0u8; 13];
    match input.read_exact(&mut head[..1]) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    input.read_exact(&mut head[1..])?;
    let seq = u64::from_le_bytes(head[1..9].try_into().unwrap());
    let len = u32::from_le_bytes(head[9..13].try_into().unwrap()) as usize;
    let bad = |what: &str| std::io::Error::new(std::io::ErrorKind::InvalidData, what.to_string());
    if len > MAX_FRAME {
        return Err(bad("stream frame too large"));
    }
    let mut p = vec![0u8; len];
    input.read_exact(&mut p)?;
    let size = |p: &[u8]| {
        (
            u16::from_le_bytes([p[0], p[1]]),
            u16::from_le_bytes([p[2], p[3]]),
        )
    };
    Ok(Some(match head[0] {
        START if len >= 6 => {
            let (cols, rows) = size(&p);
            let resume = p[4] != 0;
            let ambiguous_wide = p[5] != 0;
            p.drain(..6);
            StreamEvent::Start {
                seq,
                cols,
                rows,
                resume,
                ambiguous_wide,
                scrollback: None,
                repaint: p,
            }
        }
        BYTES => StreamEvent::Bytes { seq, data: p },
        RESIZE if len == 4 => {
            let (cols, rows) = size(&p);
            StreamEvent::Resize { seq, cols, rows }
        }
        OWNER if (1..=1 + MAX_DEVICE_ID).contains(&len) => {
            let id = String::from_utf8(p.split_off(1)).map_err(|_| bad("device id"))?;
            StreamEvent::Owner(match p[0] {
                0 => Owner::NoProgram,
                1 => Owner::Computer,
                2 => Owner::Phone(id),
                _ => return Err(bad("unknown owner")),
            })
        }
        END if len == 1 => StreamEvent::End(match p[0] {
            0 => StreamEndReason::Gone,
            1 => StreamEndReason::Stopped,
            2 => StreamEndReason::Denied,
            _ => return Err(bad("unknown stream end")),
        }),
        _ => return Err(bad("unknown stream frame")),
    }))
}

/// The window's side: push `feed` to the gateway on `out` until the pane
/// goes, the gateway hangs up (`hung_up`, asked while idle), a write fails
/// or `active` turns false.
pub fn push(
    feed: &mut dyn StreamFeed,
    out: &mut impl Write,
    active: &dyn Fn() -> bool,
    hung_up: &dyn Fn() -> bool,
) {
    while active() {
        let e = feed.next(Duration::from_millis(100));
        if matches!(e, StreamEvent::Idle) {
            if hung_up() {
                return;
            }
            continue;
        }
        let end = matches!(e, StreamEvent::End(_));
        if write_event(out, &e).is_err() || end {
            return;
        }
    }
}

/// The gateway's side: frames read from a window's connection, handed on
/// through a bounded queue by a reader thread. Dropping it shuts the
/// connection down, which ends the window's push.
pub struct RemoteFeed {
    rx: std::sync::mpsc::Receiver<StreamEvent>,
    stream: rift_pty::uds::UnixStream,
}

impl RemoteFeed {
    /// Read frames from `input` (the connection after its response line;
    /// `stream` is the same connection, shut down on drop). `scrollback`:
    /// the response line's, put on every start.
    pub fn new(
        mut input: impl Read + Send + 'static,
        stream: rift_pty::uds::UnixStream,
        scrollback: Option<u32>,
    ) -> std::io::Result<RemoteFeed> {
        let (tx, rx) = std::sync::mpsc::sync_channel(QUEUE_FRAMES);
        std::thread::Builder::new()
            .name("remote-stream-read".into())
            .spawn(move || {
                loop {
                    let e = match read_event(&mut input) {
                        Ok(Some(e)) => with_scrollback(e, scrollback),
                        Ok(None) => StreamEvent::End(StreamEndReason::Gone),
                        Err(e) => {
                            log::info!("remote: stream from the window: {e}");
                            StreamEvent::End(StreamEndReason::Gone)
                        }
                    };
                    let end = matches!(e, StreamEvent::End(_));
                    if tx.send(e).is_err() || end {
                        return;
                    }
                }
            })?;
        Ok(RemoteFeed { rx, stream })
    }
}

/// `e` with the pane's `scrollback` if it is a start.
fn with_scrollback(mut e: StreamEvent, pane: Option<u32>) -> StreamEvent {
    if let StreamEvent::Start { scrollback, .. } = &mut e {
        *scrollback = pane;
    }
    e
}

impl StreamFeed for RemoteFeed {
    fn next(&mut self, wait: Duration) -> StreamEvent {
        match self.rx.recv_timeout(wait) {
            Ok(e) => e,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => StreamEvent::Idle,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                StreamEvent::End(StreamEndReason::Gone)
            }
        }
    }
}

impl Drop for RemoteFeed {
    fn drop(&mut self) {
        let _ = self.stream.shutdown(std::net::Shutdown::Both);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The phone keeps `STREAM_HISTORY` rows and compares as many: a repaint
    /// of more or fewer leaves its digest unequal to the window's.
    #[test]
    fn the_repaint_carries_the_history_the_phone_keeps() {
        assert_eq!(
            rift_pty::stream::MAX_REPAINT_HISTORY,
            rift_remote::STREAM_HISTORY
        );
    }

    #[test]
    fn every_event_round_trips_and_broken_frames_are_refused() {
        let events = [
            StreamEvent::Start {
                seq: 4096,
                cols: 80,
                rows: 24,
                resume: false,
                ambiguous_wide: true,
                scrollback: None,
                repaint: b"\x1b[Hhi".to_vec(),
            },
            StreamEvent::Start {
                seq: 9,
                cols: 1,
                rows: 2,
                resume: true,
                ambiguous_wide: false,
                scrollback: None,
                repaint: Vec::new(),
            },
            StreamEvent::Bytes {
                seq: 4096,
                data: b"abc".to_vec(),
            },
            StreamEvent::Resize {
                seq: 4099,
                cols: 100,
                rows: 30,
            },
            StreamEvent::Owner(Owner::NoProgram),
            StreamEvent::Owner(Owner::Computer),
            StreamEvent::Owner(Owner::Phone("a1b2c3d4".into())),
            StreamEvent::End(StreamEndReason::Gone),
            StreamEvent::End(StreamEndReason::Denied),
        ];
        let mut wire = Vec::new();
        for e in &events {
            write_event(&mut wire, e).unwrap();
        }
        write_event(&mut wire, &StreamEvent::Idle).unwrap();
        let mut r = &wire[..];
        for e in &events {
            assert_eq!(read_event(&mut r).unwrap().as_ref(), Some(e));
        }
        assert_eq!(read_event(&mut r).unwrap(), None, "a clean end");
        // an unknown kind, a resize of the wrong size, a cut frame, a start
        // without its ambiguous width
        for bad in [
            &[0u8, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 80, 0, 24, 0, 0][..],
            &[9u8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0][..],
            &[2u8, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 7][..],
            &[1u8, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, b'a'][..],
            &[4u8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0][..],
            &[4u8, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 3][..],
        ] {
            assert!(read_event(&mut &bad[..]).is_err(), "{bad:?}");
        }
        let mut huge = vec![1u8, 0, 0, 0, 0, 0, 0, 0, 0];
        huge.extend_from_slice(&u32::MAX.to_le_bytes());
        assert!(read_event(&mut &huge[..]).is_err());
    }

    /// A pane's follower through the wire: a fresh start with the repaint,
    /// then the bytes the pane is fed, then a fresh start again once the
    /// pane changed in a way its bytes do not carry.
    #[test]
    fn a_local_feed_starts_streams_and_starts_over_when_lost() {
        use rift_pty::alacritty_terminal::event::VoidListener;
        use rift_pty::alacritty_terminal::sync::FairMutex;
        use rift_pty::alacritty_terminal::term::{Config, Term};
        use rift_pty::stream::StreamLog;
        use std::sync::Arc;
        let size = rift_pty::GridSize { cols: 20, rows: 5 };
        let term = Arc::new(FairMutex::new(Term::new(
            Config::default(),
            &size,
            VoidListener,
        )));
        let log = Arc::new(StreamLog::new());
        let mut feed = LocalFeed::new(log.follow(term.clone()), None);
        let StreamEvent::Start {
            seq, resume: false, ..
        } = feed.next(Duration::ZERO)
        else {
            panic!("a fresh start first")
        };
        {
            let _t = term.lock();
            log.record(b"hi");
        }
        assert_eq!(
            feed.next(Duration::from_secs(1)),
            StreamEvent::Bytes {
                seq,
                data: b"hi".to_vec()
            }
        );
        {
            // the ambiguous width changed: the next start says so
            let mut t = term.lock();
            t.set_ambiguous_wide(true);
            log.invalidate();
        }
        assert!(matches!(
            feed.next(Duration::from_secs(1)),
            StreamEvent::Start {
                resume: false,
                ambiguous_wide: true,
                ..
            }
        ));
        log.close();
        assert_eq!(
            feed.next(Duration::from_secs(1)),
            StreamEvent::End(StreamEndReason::Gone)
        );
    }

    /// The owner of the pane goes to a gateway that asked for it, and to an
    /// older one nothing.
    #[test]
    fn the_owner_goes_only_to_a_gateway_that_knows_it() {
        use rift_pty::alacritty_terminal::event::VoidListener;
        use rift_pty::alacritty_terminal::sync::FairMutex;
        use rift_pty::alacritty_terminal::term::{Config, Term};
        use std::sync::Arc;
        let size = rift_pty::GridSize { cols: 20, rows: 5 };
        let term = Term::new(Config::default(), &size, VoidListener);
        let term = Arc::new(FairMutex::new(term));
        let log = Arc::new(rift_pty::stream::StreamLog::new());
        for knows in [true, false] {
            let mut feed = LocalFeed {
                owner: knows,
                ..LocalFeed::new(log.follow(term.clone()), None)
            };
            assert!(matches!(
                feed.next(Duration::ZERO),
                StreamEvent::Start { .. }
            ));
            log.set_owner(rift_pty::stream::Owner::Phone("p".into()));
            let want = match knows {
                true => StreamEvent::Owner(Owner::Phone("p".into())),
                false => StreamEvent::Idle,
            };
            assert_eq!(feed.next(Duration::ZERO), want);
        }
    }
}
