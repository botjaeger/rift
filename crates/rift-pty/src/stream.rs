//! A pane's output as a byte stream for a phone that runs its own terminal
//! (protocol feature `stream`, `docs/remote-protocol.md` § Byte stream).
//!
//! Three parts:
//!
//! - [`StreamLog`]: the bytes the reader thread fed the pane's `Term`, in
//!   order, with every resize at its byte offset, kept in a 2 MiB ring while
//!   someone follows the pane (and [`KEEP_AFTER_LAST`] after the last one
//!   left). Written under the term lock, so a [`repaint`] taken under the
//!   same lock and the log's offset describe one instant.
//! - [`repaint`]: VT bytes that, fed to a fresh [`Replica`] of the pane's
//!   size, rebuild its `Term`: up to [`MAX_REPAINT_HISTORY`] history rows and
//!   the screen (text, zero-width characters, wide cells, SGR, hyperlinks,
//!   wrapped-line flags), the alternate screen over its saved primary, both
//!   cursors and the DECSC cursors, the scroll region, origin, autowrap,
//!   insert and LNM modes, charsets, tab stops, palette overrides and the
//!   mouse, focus and bracketed-paste modes.
//! - [`Replica`]: the phone's side, a `Term` fed the repaint and then the
//!   live bytes, read the way the desktop reads them (Rift's dialect: `CSI 3
//!   J` keeps the history, and a program's own resize request applies at
//!   once).
//!
//! [`Follower`] ties them together: it starts a stream (resuming after an
//! offset the ring still holds, else with a repaint) and hands out what
//! followed.

use crate::abs_term::AbsTerm;
use alacritty_terminal::event::{EventListener, VoidListener};
use alacritty_terminal::grid::{Cursor, Dimensions, Grid};
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::cell::{Cell, Flags, Hyperlink};
use alacritty_terminal::term::{Config as TermConfig, Term, TermMode};
use alacritty_terminal::vte;
use alacritty_terminal::vte::ansi::{
    CharsetIndex, Color, CursorShape, CursorStyle, NamedColor, StandardCharset,
};
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// Bytes a pane's ring keeps.
pub const RING_BYTES: usize = 2 << 20;
/// How long the ring stays after the last follower left (a phone that
/// reconnects within it resumes).
pub const KEEP_AFTER_LAST: Duration = Duration::from_secs(60);
/// Begins a synchronized update (`CSI ? 2026 h`).
pub const SYNC_BEGIN: &[u8] = b"\x1b[?2026h";
/// Ends one: what the log records when the desktop ends an update itself
/// (its 150 ms timeout, a shell marker), so the phone ends it at the same
/// byte.
pub const SYNC_END: &[u8] = b"\x1b[?2026l";
/// History rows a repaint carries at most.
pub const MAX_REPAINT_HISTORY: usize = 5000;
/// Bytes a repaint carries at most: past it, it carries fewer history rows.
/// 5000 rows of a wide pane coloured cell by cell (an image drawn in
/// half blocks) come to tens of MiB; the window's frame to the gateway
/// (`MAX_FRAME`, 32 MiB) holds twice this.
pub const MAX_REPAINT_BYTES: usize = 16 << 20;
/// How long a start waits for the parser to reach a point the stream may be
/// cut at (the end of a synchronized update, an escape sequence split
/// across reads) before it cuts anyway.
const CUT_WAIT: Duration = Duration::from_secs(2);
/// A ring nobody follows that holds this much room and uses under a
/// quarter of it gives the room back (a long string, an image, made it
/// grow): every pane keeps one.
const IDLE_RING_ROOM: usize = 256 << 10;

/// One resize in the log: applied at byte offset `seq`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct LoggedResize {
    /// Its number: resizes are told apart by it, several may share a `seq`.
    n: u64,
    seq: u64,
    cols: u16,
    rows: u16,
}

#[derive(Debug)]
struct Inner {
    /// Bytes ever fed (the next byte's offset). Starts at a random base per
    /// log: a phone's offset from another pane or process is never mistaken
    /// for one of this log's.
    head: u64,
    /// The ring holds bytes `start..head`.
    start: u64,
    ring: VecDeque<u8>,
    resizes: VecDeque<LoggedResize>,
    next_resize: u64,
    /// The least `after` a resume accepts: the ring's start, or one past
    /// the offset where the log was (re)started or invalidated.
    floor: u64,
    /// Bumped when the `Term` changed in a way the bytes do not carry
    /// (⌘K's clear, a parser restart): every follower starts over.
    epoch: u64,
    /// Recording (someone follows, or did within [`KEEP_AFTER_LAST`]).
    active: bool,
    followers: usize,
    idle_since: Option<Instant>,
    /// A thread waits to stop recording once [`KEEP_AFTER_LAST`] passed
    /// with no follower (a quiet pane gives its ring back then, not at its
    /// next output).
    retire_pending: bool,
    /// [`KEEP_AFTER_LAST`] (shorter in tests).
    keep: Duration,
    /// The pane is gone.
    closed: bool,
    /// The parser after the last bytes fed (read under the term lock).
    parser: ParserState,
    /// Who used the pane's full-screen program last, and the change's
    /// number (followers compare it).
    owner: Owner,
    owner_n: u64,
}

/// Who used a pane's full-screen program last ([`StreamLog::set_owner`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Owner {
    /// The pane shows no full-screen program.
    #[default]
    NoProgram,
    /// The computer.
    Computer,
    /// The phone with this device id.
    Phone(String),
}

/// What the reader's parser holds after the bytes fed so far.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ParserState {
    /// No escape sequence or partial UTF-8 character under way.
    pub ground: bool,
    /// Bytes of a partial UTF-8 character.
    pub partial_utf8: usize,
    /// Bytes held by a synchronized update (`CSI ? 2026 h`), not yet parsed.
    pub sync_pending: usize,
    /// The last character printed (`CSI b` repeats it).
    pub preceding: Option<char>,
}

impl ParserState {
    pub fn of(p: &vte::ansi::Processor) -> ParserState {
        ParserState {
            ground: p.is_ground(),
            partial_utf8: p.partial_utf8_len(),
            sync_pending: p.sync_bytes_count(),
            preceding: p.preceding_char(),
        }
    }
}

impl Inner {
    /// How many of the last bytes the parser holds unparsed (a
    /// synchronized update, a partial character, a sequence under way);
    /// `None` when the ring does not hold the sequence's start.
    fn tail(&self) -> Option<u64> {
        let p = self.parser;
        if p.sync_pending > 0 {
            Some(p.sync_pending as u64)
        } else if p.ground {
            Some(0)
        } else if p.partial_utf8 > 0 {
            Some(p.partial_utf8 as u64)
        } else {
            // an escape sequence or string under way: from its ESC
            self.ring
                .iter()
                .rev()
                .position(|&b| b == 0x1b)
                .map(|i| i as u64 + 1)
        }
    }

    /// Nobody followed for [`KEEP_AFTER_LAST`]: stop recording and give the
    /// ring back, keeping only the unparsed tail.
    fn retire_if_idle(&mut self) {
        if self.active
            && self.followers == 0
            && self.idle_since.is_some_and(|t| t.elapsed() >= self.keep)
        {
            self.active = false;
            self.keep_tail();
            self.ring.shrink_to_fit();
        }
    }

    /// Keep only the bytes the parser holds unparsed: a follower that
    /// starts now gets them after its repaint.
    fn keep_tail(&mut self) {
        let keep = self.tail().map_or(self.ring.len(), |t| t as usize);
        let drop = self.ring.len().saturating_sub(keep);
        self.ring.drain(..drop);
        self.start = self.head - self.ring.len() as u64;
        self.resizes.clear();
    }
}

/// A pane's byte log ([module docs](self)). Every method that changes it is
/// called with the pane's term lock held ([`StreamLog::set_owner`] alone
/// needs none: the owner has no place among the bytes).
#[derive(Debug)]
pub struct StreamLog {
    inner: Mutex<Inner>,
    changed: Condvar,
}

impl Default for StreamLog {
    fn default() -> Self {
        Self::new()
    }
}

/// A random offset base below 2^48: offsets stay exact in a JavaScript
/// number for 2^53 − 2^48 bytes.
fn random_base() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default(),
    );
    h.finish() & ((1 << 48) - 1)
}

impl StreamLog {
    pub fn new() -> StreamLog {
        let base = random_base();
        StreamLog {
            inner: Mutex::new(Inner {
                head: base,
                start: base,
                ring: VecDeque::new(),
                resizes: VecDeque::new(),
                next_resize: 0,
                floor: base + 1,
                epoch: 0,
                active: false,
                followers: 0,
                idle_since: None,
                retire_pending: false,
                keep: KEEP_AFTER_LAST,
                closed: false,
                parser: ParserState {
                    ground: true,
                    ..ParserState::default()
                },
                owner: Owner::default(),
                owner_n: 0,
            }),
            changed: Condvar::new(),
        }
    }

    /// Bytes fed to the `Term` (output, or what Rift feeds it itself).
    pub fn record(&self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        let mut g = self.inner.lock().unwrap();
        g.retire_if_idle();
        g.head += bytes.len() as u64;
        g.ring.extend(bytes);
        if !g.active {
            // trimmed to the unparsed tail by `parser`
            g.floor = g.head + 1;
        }
        if g.ring.len() > RING_BYTES {
            let drop = g.ring.len() - RING_BYTES;
            g.ring.drain(..drop);
            g.start += drop as u64;
            g.floor = g.floor.max(g.start);
            let start = g.start;
            while g.resizes.front().is_some_and(|r| r.seq < start) {
                g.resizes.pop_front();
            }
        }
        drop(g);
        self.changed.notify_all();
    }

    /// The parser's state after the bytes fed so far.
    pub fn parser(&self, state: ParserState) {
        let mut g = self.inner.lock().unwrap();
        g.parser = state;
        if !g.active {
            g.keep_tail();
            if g.ring.capacity() > IDLE_RING_ROOM && g.ring.len() < g.ring.capacity() / 4 {
                let len = g.ring.len();
                g.ring.shrink_to(len);
            }
        }
    }

    /// The `Term` was resized to `cols` × `rows` after the bytes fed so far.
    pub fn resize(&self, cols: usize, rows: usize) {
        let mut g = self.inner.lock().unwrap();
        if !g.active {
            return;
        }
        let r = LoggedResize {
            n: g.next_resize,
            seq: g.head,
            cols: cols.min(u16::MAX as usize) as u16,
            rows: rows.min(u16::MAX as usize) as u16,
        };
        g.next_resize += 1;
        g.resizes.push_back(r);
        drop(g);
        self.changed.notify_all();
    }

    /// The `Term` changed in a way the bytes do not carry: every follower
    /// starts over with a repaint.
    pub fn invalidate(&self) {
        let mut g = self.inner.lock().unwrap();
        g.epoch += 1;
        g.keep_tail();
        g.floor = g.head + 1;
        drop(g);
        self.changed.notify_all();
    }

    /// Who used the pane's full-screen program last: every follower hears a
    /// change at once.
    pub fn set_owner(&self, owner: Owner) {
        let mut g = self.inner.lock().unwrap();
        if g.owner == owner {
            return;
        }
        g.owner = owner;
        g.owner_n += 1;
        drop(g);
        self.changed.notify_all();
    }

    /// The pane is gone: followers end.
    pub fn close(&self) {
        self.inner.lock().unwrap().closed = true;
        self.changed.notify_all();
    }

    /// The pane is gone ([`StreamLog::close`]).
    pub fn closed(&self) -> bool {
        self.inner.lock().unwrap().closed
    }

    /// Since when nobody follows it: `None` while someone does, and before
    /// the first one.
    pub fn idle_since(&self) -> Option<Instant> {
        self.inner.lock().unwrap().idle_since
    }

    /// Someone follows it now.
    pub fn followed(&self) -> bool {
        self.inner.lock().unwrap().followers > 0
    }

    /// Whether anything is recording (tests).
    pub fn active(&self) -> bool {
        self.inner.lock().unwrap().active
    }

    /// The parser's state as the log holds it (tests, which are Unix only).
    #[cfg(all(test, unix))]
    pub(crate) fn parser_state(&self) -> ParserState {
        self.inner.lock().unwrap().parser
    }

    /// Keep the ring this long after the last follower (tests).
    #[cfg(test)]
    pub(crate) fn set_keep(&self, keep: Duration) {
        self.inner.lock().unwrap().keep = keep;
    }
    /// Follow this log; the ring is kept while the follower lives.
    pub fn follow<L>(self: &Arc<Self>, term: Arc<FairMutex<Term<L>>>) -> Follower<L> {
        let mut g = self.inner.lock().unwrap();
        g.followers += 1;
        g.idle_since = None;
        if !g.active {
            g.active = true;
            // the ring holds just what the parser has not parsed yet
            g.floor = g.head + 1;
        }
        drop(g);
        Follower {
            log: self.clone(),
            term,
            pos: 0,
            next_resize: 0,
            epoch: u64::MAX,
            owner_n: None,
            owner_told: false,
            marks: None,
        }
    }
}

/// The OSC a fresh stream's repaint ends with: the pane's command blocks
/// (`docs/remote-protocol.md` § Block marks). The repaint redraws the rows,
/// not the shell's OSC 133 marks in them; the live bytes after it carry
/// the shell's own.
pub const MARKS_OSC: &str = "6974";
/// Blocks the list names at most (the newest).
pub const MAX_MARKS: usize = 4000;
/// The list's bytes at most (the oldest blocks go first).
pub const MAX_MARKS_BYTES: usize = 500 << 10;
/// A block's command line, in bytes before encoding, at most.
pub const MAX_MARK_COMMAND: usize = 512;

/// One block as the list names it: rows relative to the screen's first row
/// (negative: in the history); `state` is `p` (prompt), `r` (running) or
/// `d` (done); `ms` the elapsed time while running, the duration once done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkedBlock {
    pub prompt: i64,
    pub output: Option<i64>,
    pub end: Option<i64>,
    pub exit: Option<i32>,
    pub ms: u64,
    pub state: char,
    pub command: String,
    /// Its program showed the alternate screen while it ran.
    pub full: bool,
}

/// What builds the list for a repaint carrying `history` rows of history.
pub type MarksFn = dyn Fn(usize) -> Vec<u8> + Send + Sync;

/// `OSC 6974 ; 1 ; <block> ; <block> … ST`, each block
/// `prompt,output,end,exit,ms,state,command` with the command
/// percent-encoded. Only blocks with rows the repaint holds (`history` rows
/// above the screen); empty when there are none. A prompt above them goes out
/// as the row just above them, an output as the first of them: a phone from
/// before that skips such a block. Rows go out in order
/// (prompt ≤ output ≤ end, an end only with an output), as the phone's
/// parser takes them: a program that moved the cursor up before its shell's
/// mark leaves a block whose rows are not, and one such entry would drop
/// the whole list.
///
/// After it, `OSC 6974 ; f ; <prompt> ; <prompt> … ST` names the listed
/// blocks whose program drew full screen, by their prompt rows: a phone
/// before it ignores the OSC (its version is not `1`), so the list itself
/// stays as every phone parses it.
pub fn block_marks(blocks: &[MarkedBlock], history: usize) -> Vec<u8> {
    let opt = |v: Option<i64>| v.map(|v| v.to_string()).unwrap_or_default();
    let top = -i64::try_from(history).unwrap_or(i64::MAX);
    let left = |b: &MarkedBlock| match b.state {
        'r' => b.output.is_some(),
        'd' => b.output.is_some() && b.end.is_some_and(|e| e > top),
        _ => false,
    };
    let kept: Vec<&MarkedBlock> = blocks
        .iter()
        .filter(|b| b.prompt >= top || left(b))
        .collect();
    let prompt = |b: &MarkedBlock| b.prompt.max(top - 1);
    let mut entries: Vec<String> = kept
        .iter()
        .map(|b| {
            let output = b.output.map(|o| o.max(b.prompt).max(top));
            let end = output.and_then(|o| b.end.map(|e| e.max(o)));
            let mut cmd = b.command.as_str();
            if cmd.len() > MAX_MARK_COMMAND {
                let mut cut = MAX_MARK_COMMAND;
                while !cmd.is_char_boundary(cut) {
                    cut -= 1;
                }
                cmd = &cmd[..cut];
            }
            format!(
                "{},{},{},{},{},{},{}",
                prompt(b),
                opt(output),
                opt(end),
                b.exit.map(|e| e.to_string()).unwrap_or_default(),
                b.ms,
                b.state,
                percent_encode(cmd)
            )
        })
        .collect();
    let skip = entries.len().saturating_sub(MAX_MARKS);
    entries.drain(..skip);
    let kept = &kept[skip..];
    let mut len: usize = entries.iter().map(|e| e.len() + 1).sum();
    let mut first = 0;
    while len > MAX_MARKS_BYTES && first < entries.len() {
        len -= entries[first].len() + 1;
        first += 1;
    }
    if first == entries.len() {
        return Vec::new();
    }
    let mut out = format!("\x1b]{MARKS_OSC};1");
    for e in &entries[first..] {
        out.push(';');
        out.push_str(e);
    }
    out.push_str("\x1b\\");
    let full: Vec<String> = kept[first..]
        .iter()
        .filter(|b| b.full)
        .map(|b| prompt(b).to_string())
        .collect();
    if !full.is_empty() {
        let _ = write!(out, "\x1b]{MARKS_OSC};f;{}\x1b\\", full.join(";"));
    }
    out.into_bytes()
}

/// Every byte but letters, digits and `-_./~` as `%XX`: the list's `,` and
/// `;`, controls and the string terminator never appear raw.
fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_./~".contains(&b) {
            out.push(b as char);
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// How a follower's stream starts. `ambiguous_wide`: the pane measures
/// East Asian Ambiguous characters two cells wide, and the phone's terminal
/// must too ([`Replica::set_ambiguous_wide`]); a change of the setting
/// invalidates the log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Start {
    /// The phone keeps its terminal; bytes go on at `seq`.
    Resume {
        seq: u64,
        cols: u16,
        rows: u16,
        ambiguous_wide: bool,
    },
    /// A fresh terminal of `cols` × `rows`: `repaint`, then bytes from `seq`.
    Fresh {
        seq: u64,
        cols: u16,
        rows: u16,
        ambiguous_wide: bool,
        repaint: Vec<u8>,
    },
}

/// What followed a follower's position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Bytes starting at offset `seq`.
    Bytes { seq: u64, data: Vec<u8> },
    /// Resize to `cols` × `rows` here (after the bytes before `seq`).
    Resize { seq: u64, cols: u16, rows: u16 },
    /// Who used the pane's full-screen program last: the first event after
    /// every start, and on every change.
    Owner(Owner),
}

/// [`Follower::next`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Next {
    Events(Vec<Event>),
    /// Nothing new within the wait.
    Idle,
    /// The ring no longer holds the position, or the log was invalidated:
    /// start over ([`Follower::start`] with no offset).
    Lost,
    /// The pane is gone.
    Closed,
}

/// One follower of a [`StreamLog`].
pub struct Follower<L> {
    log: Arc<StreamLog>,
    term: Arc<FairMutex<Term<L>>>,
    pos: u64,
    next_resize: u64,
    epoch: u64,
    /// The owner's change last handed out (`None`: none since the start).
    owner_n: Option<u64>,
    /// An owner was handed out, by any start of this follower.
    owner_told: bool,
    /// The pane's block list after a repaint ([`block_marks`]).
    marks: Option<Arc<MarksFn>>,
}

impl<L> Follower<L> {
    /// A fresh start's repaint ends with the list `marks` builds (called
    /// under the term lock, so the rows are the repaint's).
    pub fn with_marks(mut self, marks: Arc<MarksFn>) -> Self {
        self.marks = Some(marks);
        self
    }
}

impl<L> Drop for Follower<L> {
    fn drop(&mut self) {
        let mut g = self.log.inner.lock().unwrap();
        g.followers = g.followers.saturating_sub(1);
        if g.followers == 0 {
            g.idle_since = Some(Instant::now());
            if !g.retire_pending {
                g.retire_pending = true;
                StreamLog::retire_later(Arc::downgrade(&self.log), g.keep);
            }
        }
    }
}

impl StreamLog {
    /// One waiting thread per log: once [`KEEP_AFTER_LAST`] passed since the
    /// last follower left (a later one coming and going moves the time),
    /// the log stops recording. Ends early when a follower comes back or
    /// the pane is gone.
    fn retire_later(log: std::sync::Weak<StreamLog>, keep: Duration) {
        let weak = log.clone();
        let spawned = std::thread::Builder::new()
            .name("stream-retire".into())
            .spawn(move || {
                let log = weak;
                let mut wait = keep;
                loop {
                    std::thread::sleep(wait);
                    let Some(log) = log.upgrade() else { return };
                    let mut g = log.inner.lock().unwrap();
                    let left = match g.idle_since {
                        Some(t) if g.active && g.followers == 0 && !g.closed => {
                            g.keep.saturating_sub(t.elapsed())
                        }
                        _ => Duration::ZERO,
                    };
                    if left.is_zero() {
                        g.retire_if_idle();
                        g.retire_pending = false;
                        return;
                    }
                    wait = left;
                }
            });
        if spawned.is_err()
            && let Some(log) = log.upgrade()
        {
            // no thread: the next output retires it, as before
            log.inner.lock().unwrap().retire_pending = false;
        }
    }
}

impl<L: EventListener> Follower<L> {
    /// Start the stream: resume after `after` when the ring still holds
    /// everything since, else a repaint taken with its offset. `None` when
    /// the pane is gone.
    pub fn start(&mut self, after: Option<u64>) -> Option<Start> {
        // the owner first, unless there is no program and the other end can
        // think nothing else: it begins here and was told nothing
        let begins = after.is_none() && !self.owner_told;
        self.owner_n = {
            let g = self.log.inner.lock().unwrap();
            (begins && g.owner == Owner::NoProgram).then_some(g.owner_n)
        };
        let deadline = Instant::now() + CUT_WAIT;
        loop {
            let term = self.term.lock();
            let g = self.log.inner.lock().unwrap();
            if g.closed {
                return None;
            }
            let cols = term.columns().min(u16::MAX as usize) as u16;
            let rows = term.screen_lines().min(u16::MAX as usize) as u16;
            if let Some(after) = after
                && g.active
                && after >= g.floor
                && after <= g.head
            {
                self.pos = after;
                self.epoch = g.epoch;
                // a resize logged exactly at `after` may not have arrived:
                // it is sent again (the same size twice is no change)
                self.next_resize = g
                    .resizes
                    .iter()
                    .find(|r| r.seq >= after)
                    .map_or(g.next_resize, |r| r.n);
                return Some(Start::Resume {
                    seq: after,
                    cols,
                    rows,
                    ambiguous_wide: term.ambiguous_wide(),
                });
            }
            // the bytes the parser holds unparsed go out after the repaint:
            // cut where they begin. A resize logged among them needs no
            // sending: the repaint has the size, and the pane parses them
            // at it too (the follower starts past every logged resize)
            let p = g.parser;
            let cut = g.tail().map(|t| g.head - t).filter(|&s| s >= g.start);
            let seq = match cut {
                Some(s) => s,
                None if Instant::now() < deadline => {
                    drop(term);
                    let _ = self
                        .log
                        .changed
                        .wait_timeout(g, Duration::from_millis(10))
                        .unwrap();
                    continue;
                }
                // never reached a clean cut: the phone may see one garbled
                // sequence, which the next redraw repairs
                None => g.head,
            };
            let mut history = MAX_REPAINT_HISTORY;
            let mut repaint = repaint(&term, history, p.preceding);
            // too big: fewer history rows, in proportion and a tenth less
            while repaint.len() > MAX_REPAINT_BYTES && history > 0 {
                let fit =
                    history as u128 * MAX_REPAINT_BYTES as u128 * 9 / (10 * repaint.len() as u128);
                history = (fit as usize).min(history - 1);
                repaint = self::repaint(&term, history, p.preceding);
            }
            self.pos = seq;
            self.epoch = g.epoch;
            self.next_resize = g.next_resize;
            drop(g);
            // the blocks, at the rows the repaint drew (the term lock is
            // still held; the block store is locked after it, as the
            // reader locks them)
            if let Some(marks) = &self.marks {
                repaint.extend(marks(history.min(term.history_size())));
            }
            if p.sync_pending > 0 && cut.is_some() {
                // the bytes after the cut are a synchronized update's: the
                // phone holds them too until it ends (a resize between
                // lands before them on both)
                repaint.extend_from_slice(SYNC_BEGIN);
            }
            return Some(Start::Fresh {
                seq,
                cols,
                rows,
                ambiguous_wide: term.ambiguous_wide(),
                repaint,
            });
        }
    }

    /// What followed the position, at most `max` bytes; waits up to `wait`
    /// for something.
    pub fn next(&mut self, wait: Duration, max: usize) -> Next {
        let mut g = self.log.inner.lock().unwrap();
        let until = Instant::now() + wait;
        loop {
            if g.epoch != self.epoch || self.pos < g.start || !g.active {
                return Next::Lost;
            }
            let fresh_resize = g.resizes.iter().any(|r| r.n >= self.next_resize);
            if g.head > self.pos || fresh_resize || self.owner_n != Some(g.owner_n) {
                break;
            }
            if g.closed {
                return Next::Closed;
            }
            let now = Instant::now();
            if now >= until {
                return Next::Idle;
            }
            g = self.log.changed.wait_timeout(g, until - now).unwrap().0;
        }
        let mut out = Vec::new();
        if self.owner_n != Some(g.owner_n) {
            self.owner_n = Some(g.owner_n);
            self.owner_told = true;
            out.push(Event::Owner(g.owner.clone()));
        }
        let mut budget = max.max(1);
        let ring_at = |g: &Inner, from: u64, to: u64| -> Vec<u8> {
            let a = (from - g.start) as usize;
            let b = (to - g.start) as usize;
            g.ring.range(a..b).copied().collect()
        };
        let pending: Vec<LoggedResize> = g
            .resizes
            .iter()
            .filter(|r| r.n >= self.next_resize)
            .copied()
            .collect();
        for r in pending {
            if r.seq > self.pos {
                let to = r.seq.min(self.pos + budget as u64);
                out.push(Event::Bytes {
                    seq: self.pos,
                    data: ring_at(&g, self.pos, to),
                });
                budget -= (to - self.pos) as usize;
                self.pos = to;
                if self.pos < r.seq {
                    return Next::Events(out);
                }
            }
            out.push(Event::Resize {
                seq: r.seq,
                cols: r.cols,
                rows: r.rows,
            });
            self.next_resize = r.n + 1;
        }
        if g.head > self.pos && budget > 0 {
            let to = g.head.min(self.pos + budget as u64);
            out.push(Event::Bytes {
                seq: self.pos,
                data: ring_at(&g, self.pos, to),
            });
            self.pos = to;
        }
        Next::Events(out)
    }
}

// ---------------------------------------------------------------- repaint --

/// The SGR state of a cell or a cursor's template.
#[derive(Debug, Clone, PartialEq)]
struct Pen {
    fg: Color,
    bg: Color,
    flags: Flags,
    underline: Option<Color>,
}

/// Flags SGR sets (the rest are layout: wide, wrapped, protected).
const SGR_FLAGS: Flags = Flags::BOLD
    .union(Flags::DIM)
    .union(Flags::ITALIC)
    .union(Flags::ALL_UNDERLINES)
    .union(Flags::BLINK)
    .union(Flags::INVERSE)
    .union(Flags::HIDDEN)
    .union(Flags::STRIKEOUT);

impl Pen {
    fn of(cell: &Cell) -> Pen {
        Pen {
            fg: cell.fg,
            bg: cell.bg,
            flags: cell.flags & SGR_FLAGS,
            underline: cell.underline_color(),
        }
    }

    fn plain() -> Pen {
        Pen::of(&Cell::default())
    }

    fn sgr(&self, out: &mut String) {
        out.push_str("\x1b[0");
        let f = self.flags;
        for (flag, code) in [
            (Flags::BOLD, "1"),
            (Flags::DIM, "2"),
            (Flags::ITALIC, "3"),
            (Flags::UNDERLINE, "4"),
            (Flags::DOUBLE_UNDERLINE, "4:2"),
            (Flags::UNDERCURL, "4:3"),
            (Flags::DOTTED_UNDERLINE, "4:4"),
            (Flags::DASHED_UNDERLINE, "4:5"),
            (Flags::BLINK, "5"),
            (Flags::INVERSE, "7"),
            (Flags::HIDDEN, "8"),
            (Flags::STRIKEOUT, "9"),
        ] {
            if f.contains(flag) {
                out.push(';');
                out.push_str(code);
            }
        }
        color(out, self.fg, 30, 90, 38, NamedColor::Foreground);
        color(out, self.bg, 40, 100, 48, NamedColor::Background);
        match self.underline {
            Some(Color::Indexed(i)) => {
                let _ = write!(out, ";58;5;{i}");
            }
            Some(Color::Spec(c)) => {
                let _ = write!(out, ";58;2;{};{};{}", c.r, c.g, c.b);
            }
            _ => {}
        }
        out.push('m');
    }
}

/// One colour's SGR parameters (nothing for the default).
fn color(out: &mut String, c: Color, base: u8, bright: u8, ext: u8, default: NamedColor) {
    match c {
        Color::Named(n) if n == default => {}
        Color::Named(n) if (n as usize) < 8 => {
            let _ = write!(out, ";{}", base as usize + n as usize);
        }
        Color::Named(n) if (n as usize) < 16 => {
            let _ = write!(out, ";{}", bright as usize + n as usize - 8);
        }
        // Rift's renderer derives these from flags; SGR cannot set them
        Color::Named(_) => {}
        Color::Indexed(i) => {
            let _ = write!(out, ";{ext};5;{i}");
        }
        Color::Spec(c) => {
            let _ = write!(out, ";{ext};2;{};{};{}", c.r, c.g, c.b);
        }
    }
}

/// Builds a repaint: tracks the pen, hyperlink and protection written so far.
struct Painter {
    out: String,
    pen: Pen,
    link: Option<Hyperlink>,
    protected: bool,
    /// The character `CSI b` repeats on the desktop.
    repeat: Option<char>,
}

impl Painter {
    fn new() -> Painter {
        Painter {
            out: String::new(),
            pen: Pen::plain(),
            link: None,
            protected: false,
            repeat: None,
        }
    }

    fn set_pen(&mut self, pen: &Pen, link: Option<Hyperlink>, protected: bool) {
        if *pen != self.pen {
            pen.sgr(&mut self.out);
            self.pen = pen.clone();
        }
        if link != self.link {
            match &link {
                Some(l) => {
                    let _ = write!(self.out, "\x1b]8;id={};{}\x1b\\", l.id(), l.uri());
                }
                None => self.out.push_str("\x1b]8;;\x1b\\"),
            }
            self.link = link;
        }
        if protected != self.protected {
            self.out
                .push_str(if protected { "\x1b[1\"q" } else { "\x1b[0\"q" });
            self.protected = protected;
        }
    }

    fn plain(&mut self) {
        self.set_pen(&Pen::plain(), None, false);
    }

    /// Write `cell` at the cursor with its own pen.
    fn cell(&mut self, cell: &Cell) {
        self.set_pen(
            &Pen::of(cell),
            cell.hyperlink(),
            cell.flags.contains(Flags::PROTECTED),
        );
        // a tab's mark is set by a tab of its own ([`Painter::rows`])
        self.out.push(if cell.c == '\t' { ' ' } else { cell.c });
        if let Some(z) = cell.zerowidth() {
            self.out.extend(z.iter());
        }
    }

    /// The cursor to `line` (0-based screen row), `col`, absolute.
    fn goto(&mut self, line: usize, col: usize) {
        let _ = write!(self.out, "\x1b[{};{}H", line + 1, col + 1);
    }

    fn column(&mut self, col: usize) {
        let _ = write!(self.out, "\x1b[{}G", col + 1);
    }

    /// Rewrite the cell that ends at `col` of `row` (a wide character's
    /// spacer is written by its character), leaving the cursor where
    /// writing it leaves it.
    fn rewrite_at(&mut self, row: &alacritty_terminal::grid::Row<Cell>, col: usize) {
        let start = if col > 0 && row[Column(col)].flags.contains(Flags::WIDE_CHAR_SPACER) {
            col - 1
        } else {
            col
        };
        self.column(start);
        self.cell(&row[Column(start)]);
    }

    /// After a wide character written at `col` (the cursor now at `at`):
    /// where the row holds no spacer after it (moved by ICH, DCH), the
    /// one just made goes again. Whether the cursor moved.
    fn unspace(&mut self, spacer: &impl Fn(usize) -> bool, col: usize, at: &mut usize) -> bool {
        if *at != col + 2 || spacer(col + 1) {
            return false;
        }
        self.column(col + 1);
        self.plain();
        self.out.push_str("\x1b[P");
        *at = col + 1;
        true
    }

    /// Paint `lines` of `grid` from the cursor's row down, one after the
    /// other: a wrapped row runs on into the next as the program's text
    /// did, any other ends with CR LF (which scrolls the rows above into
    /// history at the bottom).
    fn rows(&mut self, grid: &Grid<Cell>, lines: impl Iterator<Item = Line>) {
        let cols = grid.columns();
        let lines: Vec<Line> = lines.collect();
        for (i, &line) in lines.iter().enumerate() {
            let row = &grid[line];
            let last_cell = &row[Column(cols - 1)];
            let wrapped = last_cell.flags.contains(Flags::WRAPLINE);
            let end = if wrapped {
                Some(cols - 1)
            } else {
                (0..cols).rev().find(|&c| {
                    let mut cell = row[Column(c)].clone();
                    cell.flags.remove(Flags::WRAPLINE);
                    cell != Cell::default()
                })
            };
            // characters that could join the cluster before them are
            // written apart, right to left, after the rest of the row
            let mut apart = Vec::new();
            let mut tabs = Vec::new();
            let mut before: Option<char> = None;
            // the cursor left the order of writing (pending wrap lost)
            let mut moved = false;
            let spacer =
                |c: usize| c < cols && row[Column(c)].flags.contains(Flags::WIDE_CHAR_SPACER);
            // a wide character in the last column (moved there by ICH, or
            // by a resize) holds one cell: written a column before and
            // pushed over by ICH, at the end
            let narrow = cols >= 2 && row[Column(cols - 1)].flags.contains(Flags::WIDE_CHAR);
            if let Some(end) = end {
                let mut col = 0;
                // the column the cursor is at
                let mut at = 0;
                while col <= end {
                    let cell = &row[Column(col)];
                    if (narrow && col == cols - 1)
                        || cell.flags.contains(Flags::LEADING_WIDE_CHAR_SPACER)
                        || (cell.flags.contains(Flags::WIDE_CHAR_SPACER) && at > col)
                    {
                        // written by the wrap, or by the wide character
                        // (a tab may have marked it)
                        if cell.c == '\t' {
                            tabs.push(col);
                        }
                        col += 1;
                        continue;
                    }
                    if at != col {
                        self.column(col);
                        at = col;
                        moved = true;
                        before = None;
                    }
                    if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                        // a spacer its character left (moved by ICH, DCH):
                        // a wide character makes it, and goes again
                        moved = true;
                        if col + 1 < cols {
                            self.cell(&dummy_wide(cell));
                            self.column(col);
                            self.plain();
                            self.out.push_str("\x1b[P");
                        }
                        if cell.c == '\t' {
                            tabs.push(col);
                        }
                        before = None;
                        col += 1;
                        continue;
                    }
                    let wide = cell.flags.contains(Flags::WIDE_CHAR);
                    let width = if wide && col + 1 < cols { 2 } else { 1 };
                    if cell.c == '\t' {
                        // a tab marks the blank it started from: the blank
                        // now, the tab after the rest
                        let mut blank = cell.clone();
                        blank.c = ' ';
                        self.cell(&blank);
                        tabs.push(col);
                        at += 1;
                    } else if col > 0 && alacritty_terminal::term::width::may_join(before, cell.c) {
                        apart.push(col);
                        self.plain();
                        self.out.push(' ');
                        at += 1;
                        if width == 2 && spacer(col + 1) {
                            self.out.push(' ');
                            at += 1;
                        }
                    } else {
                        self.cell(cell);
                        at += width;
                        if width == 2 {
                            moved |= self.unspace(&spacer, col, &mut at);
                        }
                    }
                    before = cell
                        .zerowidth()
                        .and_then(|z| z.last().copied())
                        .or(Some(cell.c));
                    col += 1;
                }
            }
            let mut lost_last = false;
            for &col in apart.iter().rev() {
                let cell = &row[Column(col)];
                let wide = cell.flags.contains(Flags::WIDE_CHAR) && col + 1 < cols;
                if wide && !spacer(col + 1) {
                    // what follows is no spacer: made room for one, which
                    // goes again (the last cell moves out and back blank)
                    self.column(col + 1);
                    self.plain();
                    self.out.push_str("\x1b[@");
                    self.column(col);
                    self.cell(cell);
                    self.column(col + 1);
                    self.plain();
                    self.out.push_str("\x1b[P");
                    lost_last = true;
                } else {
                    self.column(col);
                    self.cell(cell);
                }
            }
            if narrow {
                // over the cell before it, which goes back after
                self.column(cols - 2);
                self.cell(&row[Column(cols - 1)]);
                self.column(cols - 2);
                self.plain();
                self.out.push_str("\x1b[@");
                self.rewrite_at(row, cols - 2);
                if row[Column(cols - 2)].c == '\t' {
                    tabs.push(cols - 2);
                }
            } else if lost_last && end == Some(cols - 1) {
                self.rewrite_at(row, cols - 1);
            }
            for &col in &tabs {
                self.column(col);
                self.out.push('\t');
            }
            let mut apart = !apart.is_empty() || !tabs.is_empty() || lost_last || moved || narrow;
            if i + 1 == lines.len() {
                break;
            }
            let stale: Vec<usize> = (0..cols - 1)
                .filter(|&k| {
                    let f = row[Column(k)].flags;
                    f.contains(Flags::WRAPLINE) && !f.contains(Flags::WIDE_CHAR)
                })
                .collect();
            if !stale.is_empty() {
                // a wrap flag a reflow left inside the row (it counts again
                // once the columns shrink to it): a wrap at a right margin
                // there writes it, into the next row, made first
                self.plain();
                self.out.push_str("\n\x1b[A\x1b7");
                for &k in &stale {
                    let _ = write!(self.out, "\x1b[?69h\x1b[1;{}s\x1b8", k + 1);
                    self.rewrite_at(row, k);
                    self.plain();
                    self.out.push_str(" \x1b[?69l\x1b8");
                }
                apart = true;
            }
            if wrapped {
                let leading = last_cell.flags.contains(Flags::LEADING_WIDE_CHAR_SPACER);
                if leading {
                    // the next row's wide character did not fit here: a
                    // wide character in the spacer's pen writes it and
                    // wraps, then goes (overwriting it with the real one
                    // would clear the spacer). The row it wraps into is
                    // made first (a scroll there would fill it with the
                    // character's background)
                    self.plain();
                    self.out.push_str("\n\x1b[A");
                    self.column(cols - 1);
                    self.cell(&dummy_wide(last_cell));
                    self.plain();
                    self.out.push_str("\r\x1b[2X");
                    if last_cell.c == '\t' {
                        // the spacer's tab mark, once the wrap is made
                        self.out.push_str("\x1b[A");
                        self.column(cols - 1);
                        self.out.push_str("\t\x1b[B\r");
                    }
                    continue;
                } else {
                    if apart {
                        // the cursor must sit on the last column again,
                        // with the wrap pending
                        self.rewrite_at(row, cols - 1);
                    }
                    self.plain();
                    self.out.push(' ');
                    if last_cell.c == '\t' {
                        // its tab mark, once the wrap is made
                        self.out.push_str("\x1b[A");
                        self.column(cols - 1);
                        self.out.push_str("\t\x1b[B");
                    }
                }
                self.out.push('\r');
            } else {
                self.plain();
                self.out.push_str("\r\n");
            }
        }
    }

    /// The screen's last row wraps into a row that is gone (scrolled down
    /// off the screen, cut by a resize): [`Painter::rows`] cannot wrap it
    /// without a scroll. Wrap it inside a two-row region (no history),
    /// scroll that region back down, then paint the row above again.
    /// Entered after the last row was painted, with the full region.
    fn last_wrap(&mut self, grid: &Grid<Cell>) {
        let n = grid.screen_lines();
        let cols = grid.columns();
        let last = &grid[Line(n as i32 - 1)];
        let last_cell = &last[Column(cols - 1)];
        if n < 2 || !last_cell.flags.contains(Flags::WRAPLINE) {
            return;
        }
        self.plain();
        let _ = write!(self.out, "\x1b[{};{}r", n - 1, n);
        if last_cell.flags.contains(Flags::LEADING_WIDE_CHAR_SPACER) {
            // a wide character that does not fit leaves the spacer
            self.goto(n - 1, cols - 1);
            self.cell(&dummy_wide(last_cell));
        } else {
            self.goto(n - 1, 0);
            self.rewrite_at(last, cols - 1);
            self.plain();
            self.out.push(' ');
        }
        self.plain();
        self.out.push_str("\x1b[T\x1b[r");
        let above_line = Line(n as i32 - 2);
        self.goto(n - 2, 0);
        self.rows(grid, std::iter::once(above_line));
        self.restore_wrap(grid, n - 2);
        if last_cell.c == '\t' {
            // its tab mark, once the wrap is made
            self.goto(n - 1, cols - 1);
            self.out.push('\t');
        }
    }

    /// After a DECSC cursor with a pending wrap was saved: writing its cell
    /// cleared the wrap that row may have gone on with since.
    fn saved_wrap(&mut self, grid: &Grid<Cell>) {
        let saved = &grid.saved_cursor;
        if saved.input_needs_wrap && saved.point.line.0 >= 0 {
            self.restore_wrap(grid, saved.point.line.0 as usize);
        }
    }

    /// Wrap screen row `line` into the next one again, as painted (writing
    /// its last cell since cleared the flag): the last cell written, a
    /// wrap, the next row's first cell back. Entered with the full region,
    /// no margins and origin off; the cursor ends anywhere.
    fn restore_wrap(&mut self, grid: &Grid<Cell>, line: usize) {
        let n = grid.screen_lines();
        let cols = grid.columns();
        let row = &grid[Line(line as i32)];
        let last = &row[Column(cols - 1)];
        if !last.flags.contains(Flags::WRAPLINE) {
            return;
        }
        if line + 1 >= n {
            self.last_wrap(grid);
            return;
        }
        let first = &grid[Line(line as i32 + 1)][Column(0)];
        if last.flags.contains(Flags::LEADING_WIDE_CHAR_SPACER) {
            // a wide character in the spacer's pen writes it as it wraps,
            // into blanks (writing over a wide one would clear the
            // spacer), then the next row's first character goes back
            self.plain();
            self.goto(line + 1, 0);
            self.out.push_str("\x1b[2X");
            self.goto(line, cols - 1);
            self.cell(&dummy_wide(last));
            self.plain();
            self.out.push_str("\r\x1b[2X");
            self.cell(first);
        } else {
            self.goto(line, 0);
            self.rewrite_at(row, cols - 1);
            self.plain();
            self.out.push(' ');
            if last.c == '\t' {
                self.out.push_str("\x1b[A");
                self.column(cols - 1);
                self.out.push_str("\t\x1b[B");
            }
            self.column(0);
            self.cell(first);
        }
        if first.c == '\t' {
            self.column(0);
            self.out.push('\t');
        }
        if last.c == '\t' && last.flags.contains(Flags::LEADING_WIDE_CHAR_SPACER) {
            // the spacer's tab mark, once the wrap is made
            self.goto(line, cols - 1);
            self.out.push('\t');
        }
    }

    /// Put a cursor in place: position (relative to the region and
    /// margins under origin mode), a pending wrap, its pen and charsets.
    /// `open`: the character cluster before it is still open. Entered with
    /// the full region, no margins and origin off.
    fn cursor(
        &mut self,
        grid: &Grid<Cell>,
        cur: &Cursor<Cell>,
        origin: bool,
        region: std::ops::Range<Line>,
        lr: Option<(usize, usize)>,
        open: bool,
    ) {
        let lines = grid.screen_lines();
        if cur.origin {
            // the cursor's own origin flag (DECRC copies it back into the
            // mode): set through a save and restore
            self.out.push_str("\x1b[?6h\x1b7\x1b8\x1b[?6l");
        }
        if region.start.0 != 0 || region.end.0 as usize != lines {
            let _ = write!(self.out, "\x1b[{};{}r", region.start.0 + 1, region.end.0);
        }
        if let Some((l, r)) = lr {
            let _ = write!(self.out, "\x1b[?69h\x1b[{};{}s", l + 1, r + 1);
        }
        if origin {
            self.out.push_str("\x1b[?6h");
        }
        let line = cur.point.line.0.max(0) as usize;
        let col = cur.point.column.0;
        let row = &grid[cur.point.line];
        if cur.input_needs_wrap && row[Column(col)].flags.contains(Flags::WRAPLINE) {
            // the row wraps on into the next (the cursor came back to it by
            // DECRC): writing the cell would end that. A wide character that
            // does not fit, with autowrap off, sets the pending wrap and
            // writes nothing
            self.goto_rel(line, col, origin, &region, lr);
            // (the one `CSI b` repeats when it is wide)
            let wide = self
                .repeat
                .filter(|&c| alacritty_terminal::term::width::char_width(c) == Some(2))
                .unwrap_or('\u{4e2d}');
            let _ = write!(self.out, "\x1b[?7l{wide}\x1b[?7h");
        } else if cur.input_needs_wrap {
            // a pending wrap comes from writing the last column: write it
            let start = if col > 0 && row[Column(col)].flags.contains(Flags::WIDE_CHAR_SPACER) {
                col - 1
            } else {
                col
            };
            self.goto_rel(line, start, origin, &region, lr);
            self.last_cell(&row[Column(start)], cur);
        } else if open && col > 0 {
            // the character cluster before the cursor is open (a combining
            // character or joiner written next joins it): its cell, written
            // last, opens it here too
            let mut start = col - 1;
            if start > 0 && row[Column(start)].flags.contains(Flags::WIDE_CHAR_SPACER) {
                start -= 1;
            }
            self.goto_rel(line, start, origin, &region, lr);
            self.last_cell(&row[Column(start)], cur);
        } else {
            self.goto_rel(line, col, origin, &region, lr);
        }
        self.set_pen(
            &Pen::of(&cur.template),
            cur.template.hyperlink(),
            cur.template.flags.contains(Flags::PROTECTED),
        );
        for (i, set) in b"()*+".iter().copied().enumerate() {
            let index = [
                CharsetIndex::G0,
                CharsetIndex::G1,
                CharsetIndex::G2,
                CharsetIndex::G3,
            ][i];
            self.out.push('\x1b');
            self.out.push(set as char);
            self.out.push(charset_final(cur.charsets[index]));
        }
    }

    fn goto_rel(
        &mut self,
        line: usize,
        col: usize,
        origin: bool,
        region: &std::ops::Range<Line>,
        lr: Option<(usize, usize)>,
    ) {
        if origin {
            let top = region.start.0.max(0) as usize;
            let left = lr.map_or(0, |m| m.0);
            self.goto(line.saturating_sub(top), col.saturating_sub(left));
        } else {
            self.goto(line, col);
        }
    }

    /// Write `cell` at the cursor as the last character printed, which
    /// `CSI b` repeats: through the character set of `cur` that makes the
    /// repeated character into the cell's when it is not the cell's own (a
    /// line-drawing `q` shows as `─`). A wide cell is erased first: writing
    /// over a wide character in the first column would clear the leading
    /// spacer of the row above.
    fn last_cell(&mut self, cell: &Cell, cur: &Cursor<Cell>) {
        if cell.flags.contains(Flags::WIDE_CHAR) {
            self.plain();
            self.out.push_str("\x1b[2X");
        }
        let plain = cell.zerowidth().is_none_or(|z| z.is_empty());
        let through = self.repeat.filter(|&r| plain && r != cell.c).and_then(|r| {
            [
                CharsetIndex::G0,
                CharsetIndex::G1,
                CharsetIndex::G2,
                CharsetIndex::G3,
            ]
            .into_iter()
            .map(|i| cur.charsets[i])
            .find(|cs| cs.map(r) == cell.c)
            .map(|cs| (r, cs))
        });
        match through {
            Some((r, cs)) => {
                // the charset designations are put back after the cursor
                let _ = write!(self.out, "\x1b({}", charset_final(cs));
                let mut raw = cell.clone();
                raw.c = r;
                self.cell(&raw);
            }
            None => {
                // as it is: G0 may still hold the saved cursor's charset
                self.out.push_str("\x1b(B");
                self.cell(cell);
            }
        }
    }

    /// Leave origin mode, the region and the margins as a fresh terminal
    /// has them (the cursor goes home).
    fn reset_frame(&mut self) {
        self.out.push_str("\x1b[?6l\x1b[?69l\x1b[r");
    }

    /// Make `c` the character `CSI b` repeats without changing a cell:
    /// write it on a plain blank cell (a combining one joins a space
    /// written there first), then erase that cell again with its own
    /// background.
    fn preceding(&mut self, grid: &Grid<Cell>, c: char) {
        let Some(width) = alacritty_terminal::term::width::char_width(c) else {
            return;
        };
        if width > 2 {
            return;
        }
        let cols = grid.columns();
        let blank = |cell: &Cell| {
            cell.c == ' '
                && cell.flags.is_empty()
                && cell.fg == Color::Named(NamedColor::Foreground)
                && cell.underline_color().is_none()
                && cell.hyperlink().is_none()
                && cell.zerowidth().unwrap_or_default().is_empty()
        };
        for line in 0..grid.screen_lines() {
            let row = &grid[Line(line as i32)];
            for col in 0..cols.saturating_sub(width.max(1)) {
                let first = &row[Column(col)];
                if !blank(first)
                    || (width == 2
                        && !(blank(&row[Column(col + 1)]) && row[Column(col + 1)].bg == first.bg))
                {
                    continue;
                }
                let pen = Pen {
                    bg: first.bg,
                    ..Pen::plain()
                };
                self.set_pen(&pen, None, false);
                // a space first: what follows starts a cluster of its own
                self.goto(line, col);
                self.out.push(' ');
                if width > 0 {
                    self.goto(line, col);
                }
                self.out.push(c);
                self.goto(line, col);
                let _ = write!(self.out, "\x1b[{}X", width.max(1));
                return;
            }
        }
    }
}

/// The final byte designating `c` (`ESC ( <final>`).
fn charset_final(c: StandardCharset) -> char {
    match c {
        StandardCharset::Ascii => 'B',
        StandardCharset::SpecialCharacterAndLineDrawing => '0',
        StandardCharset::UnitedKingdom => 'A',
        StandardCharset::Dutch => '4',
        StandardCharset::Finnish => 'C',
        StandardCharset::French => 'R',
        StandardCharset::FrenchCanadian => 'Q',
        StandardCharset::German => 'K',
        StandardCharset::Italian => 'Y',
        StandardCharset::NorwegianDanish => 'E',
        StandardCharset::Spanish => 'Z',
        StandardCharset::Swedish => 'H',
        StandardCharset::Swiss => '=',
        StandardCharset::DecSupplemental => '<',
        StandardCharset::DecTechnical => '>',
    }
}

/// The modes a repaint carries: DEC private ones by number, the rest apart.
const PRIVATE_MODES: [(TermMode, u16); 11] = [
    (TermMode::APP_CURSOR, 1),
    (TermMode::LINE_WRAP, 7),
    (TermMode::SHOW_CURSOR, 25),
    (TermMode::MOUSE_REPORT_CLICK, 1000),
    (TermMode::MOUSE_DRAG, 1002),
    (TermMode::MOUSE_MOTION, 1003),
    (TermMode::FOCUS_IN_OUT, 1004),
    (TermMode::UTF8_MOUSE, 1005),
    (TermMode::SGR_MOUSE, 1006),
    (TermMode::ALTERNATE_SCROLL, 1007),
    (TermMode::BRACKETED_PASTE, 2004),
];

/// Every mode a repaint reproduces (and [`differences`] compares).
pub fn carried_modes() -> TermMode {
    PRIVATE_MODES
        .iter()
        .fold(TermMode::empty(), |m, (f, _)| m | *f)
        | TermMode::APP_KEYPAD
        | TermMode::INSERT
        | TermMode::LINE_FEED_NEW_LINE
        | TermMode::ORIGIN
        | TermMode::ALT_SCREEN
}

/// The modes of a fresh `Term`.
fn fresh_modes() -> TermMode {
    *Term::new(
        TermConfig::default(),
        &crate::GridSize { cols: 2, rows: 2 },
        VoidListener,
    )
    .mode()
}

/// VT bytes that rebuild `term` in a fresh [`Replica`] of its size (see
/// the [module docs](self)): at most `history` rows of history, and
/// `preceding` as the character `CSI b` repeats.
pub fn repaint<L>(term: &Term<L>, history: usize, preceding: Option<char>) -> Vec<u8> {
    let mut p = Painter::new();
    p.repeat = preceding;
    let mode = *term.mode();
    let alt = mode.contains(TermMode::ALT_SCREEN);
    let cols = term.columns();
    // palette overrides: OSC 4 for the 256 colours, OSC 10/11/12
    let colors = term.colors();
    for i in 0..=NamedColor::Cursor as usize {
        let Some(c) = colors[i] else { continue };
        let rgb = format!("rgb:{:02x}/{:02x}/{:02x}", c.r, c.g, c.b);
        let _ = match i {
            0..=255 => write!(p.out, "\x1b]4;{i};{rgb}\x1b\\"),
            _ => write!(
                p.out,
                "\x1b]{};{rgb}\x1b\\",
                10 + i - NamedColor::Foreground as usize
            ),
        };
    }
    // tab stops (shared by both screens)
    if (0..cols).any(|c| term.tab_stop(c) != (c % 8 == 0)) {
        p.out.push_str("\x1b[3g");
        for c in (0..cols).filter(|&c| term.tab_stop(c)) {
            p.column(c);
            p.out.push_str("\x1bH");
        }
        p.out.push('\r');
    }
    // the primary screen, its history first
    let primary = term.primary_grid();
    let kept = primary.history_size().min(history);
    let first = -(kept as i32);
    p.rows(primary, (first..primary.screen_lines() as i32).map(Line));
    p.last_wrap(primary);
    let full = Line(0)..Line(term.screen_lines() as i32);
    let hidden = term.alt_grid();
    if !alt && left_something(hidden) {
        // the alternate screen as a program left it: `?47`/`?1047` show
        // it again (its cursor is the primary's, its DECSC one its own)
        p.out.push_str("\x1b[?47h\x1b[H\x1b(B\x1b)B\x1b*B\x1b+B");
        p.rows(hidden, (0..hidden.screen_lines() as i32).map(Line));
        p.last_wrap(hidden);
        p.cursor(
            hidden,
            &hidden.saved_cursor,
            hidden.saved_cursor.origin,
            full.clone(),
            None,
            false,
        );
        p.out.push_str("\x1b7");
        p.reset_frame();
        p.saved_wrap(hidden);
        // where its cursor was left (a resize keeps the rows around it)
        let at = hidden.cursor.point;
        p.goto(at.line.0.max(0) as usize, at.column.0);
        p.out.push_str("\x1b[?47l");
    }
    if alt {
        // the primary's DECSC cursor and its cursor: entered by `?47`,
        // which keeps the one apart from the other (`?1049` would save
        // the cursor over the DECSC one), and leaving by either restores
        // what the program had
        p.cursor(
            primary,
            &primary.saved_cursor,
            primary.saved_cursor.origin,
            full.clone(),
            None,
            false,
        );
        p.out.push_str("\x1b7");
        p.reset_frame();
        p.saved_wrap(primary);
        p.cursor(primary, &primary.cursor, false, full.clone(), None, false);
        // the alternate screen's cursor starts as a copy of that one: its
        // charsets go back to ASCII for the painting
        p.out.push_str("\x1b[?47h\x1b[H\x1b(B\x1b)B\x1b*B\x1b+B");
        let grid = term.grid();
        p.rows(grid, (0..grid.screen_lines() as i32).map(Line));
        p.last_wrap(grid);
    }
    let grid = term.grid();
    // the screen's DECSC cursor, then its cursor
    p.cursor(
        grid,
        &grid.saved_cursor,
        grid.saved_cursor.origin,
        full,
        None,
        false,
    );
    p.out.push_str("\x1b7");
    p.reset_frame();
    p.saved_wrap(grid);
    // an open cluster's cell, written last, makes its last character the
    // one `CSI b` repeats too, as on the desktop
    let open = term.cluster_open();
    // the character `CSI b` repeats, written where nothing shows it (the
    // DECSC cursor above may write a cell of its own)
    if let Some(c) = preceding
        && !grid.cursor.input_needs_wrap
        && !open
    {
        p.preceding(grid, c);
    }
    p.cursor(
        grid,
        &grid.cursor,
        mode.contains(TermMode::ORIGIN),
        term.scroll_region(),
        term.lr_margins(),
        open,
    );
    if term.active_charset() == CharsetIndex::G1 {
        p.out.push('\x0e');
    }
    // modes last: insert mode would shift what was written above
    let fresh = fresh_modes();
    for (flag, n) in PRIVATE_MODES {
        if mode.contains(flag) != fresh.contains(flag) {
            let _ = write!(
                p.out,
                "\x1b[?{n}{}",
                if mode.contains(flag) { 'h' } else { 'l' }
            );
        }
    }
    for (flag, n) in [(TermMode::INSERT, 4), (TermMode::LINE_FEED_NEW_LINE, 20)] {
        if mode.contains(flag) {
            let _ = write!(p.out, "\x1b[{n}h");
        }
    }
    if mode.contains(TermMode::APP_KEYPAD) {
        p.out.push_str("\x1b=");
    }
    if term.reverse_screen() {
        p.out.push_str("\x1b[?5h");
    }
    if let Some(style) = term.cursor_style_set() {
        let code = match (style.shape, style.blinking) {
            (CursorShape::Block, true) => Some(1),
            (CursorShape::Block, false) => Some(2),
            (CursorShape::Underline, true) => Some(3),
            (CursorShape::Underline, false) => Some(4),
            (CursorShape::Beam, true) => Some(5),
            (CursorShape::Beam, false) => Some(6),
            _ => None,
        };
        if let Some(code) = code {
            let _ = write!(p.out, "\x1b[{code} q");
        }
    }
    p.out.into_bytes()
}

// ---------------------------------------------------------------- replica --

/// The `Term` config a replica runs with: the desktop's, but for the
/// history it keeps.
pub fn replica_config(history: usize) -> TermConfig {
    TermConfig {
        scrolling_history: history,
        kitty_keyboard: true,
        grow_from_history: !cfg!(windows),
        ..TermConfig::default()
    }
}

/// Resize `term` as Rift resizes a pane: the primary screen reflows, the
/// alternate screen keeps its content and is cut or padded.
pub fn resize_grid<L>(term: &mut Term<L>, cols: usize, rows: usize) {
    term.resize_keeping_alt(crate::GridSize { cols, rows });
}

/// A phone's copy of a pane: a fresh `Term` fed a repaint and the live
/// bytes after it.
pub struct Replica {
    term: Term<VoidListener>,
    parser: vte::ansi::Processor,
    scrolled: u64,
    history: usize,
}

impl Replica {
    pub fn new(cols: usize, rows: usize, history: usize) -> Replica {
        Replica {
            term: Term::new(
                replica_config(history),
                &crate::GridSize { cols, rows },
                VoidListener,
            ),
            parser: vte::ansi::Processor::new(),
            scrolled: 0,
            history,
        }
    }

    /// Parse `bytes` as the desktop does.
    pub fn feed(&mut self, bytes: &[u8]) {
        let resize = |t: &mut Term<VoidListener>, rows: usize, cols: usize, _: &mut u64| {
            resize_grid(t, cols, rows);
        };
        let mut abs = AbsTerm {
            term: &mut self.term,
            scrolled: &mut self.scrolled,
            scrollback_cap: self.history,
            saw_clear_saved: false,
            on_resize: Some(&resize),
        };
        self.parser.advance(&mut abs, bytes);
    }

    /// Measure East Asian Ambiguous characters two cells wide (a
    /// `stream_start`'s `ambiguous_wide`).
    pub fn set_ambiguous_wide(&mut self, wide: bool) {
        self.term.set_ambiguous_wide(wide);
    }

    /// A `stream_resize`.
    pub fn resize(&mut self, cols: usize, rows: usize) {
        resize_grid(&mut self.term, cols, rows);
    }

    /// End a synchronized update the bytes left open, as the desktop does
    /// after 150 ms: by parsing [`SYNC_END`].
    pub fn flush_sync(&mut self) {
        if self.parser.sync_bytes_count() == 0 {
            return;
        }
        let mut abs = AbsTerm {
            term: &mut self.term,
            scrolled: &mut self.scrolled,
            scrollback_cap: self.history,
            saw_clear_saved: false,
            on_resize: None,
        };
        self.parser.advance(&mut abs, SYNC_END);
    }

    pub fn term(&self) -> &Term<VoidListener> {
        &self.term
    }

    /// The parser's state (tests check the cut points).
    pub fn parser(&self) -> ParserState {
        ParserState::of(&self.parser)
    }
}

// ----------------------------------------------------------------- canvas --

/// A terminal nobody types into, which Rift itself writes (an agent's view)
/// and phones follow as they follow a pane.
pub struct Canvas {
    term: Arc<FairMutex<Term<VoidListener>>>,
    log: Arc<StreamLog>,
    /// Its parser and the rows it scrolled.
    state: Mutex<(vte::ansi::Processor, u64)>,
    history: usize,
}

impl Canvas {
    pub fn new(cols: usize, rows: usize, history: usize) -> Canvas {
        Canvas {
            term: Arc::new(FairMutex::new(fresh_term(cols, rows, history))),
            log: Arc::new(StreamLog::new()),
            state: Mutex::new((vte::ansi::Processor::new(), 0)),
            history,
        }
    }

    /// `bytes` go after what was written before.
    pub fn write(&self, bytes: &[u8]) {
        let mut state = self.state.lock().unwrap();
        let mut term = self.term.lock();
        self.feed(&mut state, &mut term, bytes);
        self.log.record(bytes);
        self.log.parser(ParserState::of(&state.0));
    }

    /// The terminal starts over at `cols` × `rows` with `bytes`, its history
    /// too: whoever follows it gets a fresh start.
    pub fn replace(&self, cols: usize, rows: usize, bytes: &[u8]) {
        let mut state = self.state.lock().unwrap();
        let mut term = self.term.lock();
        *state = (vte::ansi::Processor::new(), 0);
        *term = fresh_term(cols, rows, self.history);
        self.feed(&mut state, &mut term, bytes);
        self.log.parser(ParserState::of(&state.0));
        self.log.invalidate();
    }

    fn feed(
        &self,
        state: &mut (vte::ansi::Processor, u64),
        term: &mut Term<VoidListener>,
        bytes: &[u8],
    ) {
        let (parser, scrolled) = state;
        let mut abs = AbsTerm {
            term,
            scrolled,
            scrollback_cap: self.history,
            saw_clear_saved: false,
            on_resize: None,
        };
        parser.advance(&mut abs, bytes);
    }

    pub fn follow(&self) -> Follower<VoidListener> {
        self.log.follow(self.term.clone())
    }

    /// The history rows it keeps at most.
    pub fn scrollback(&self) -> usize {
        self.history
    }

    pub fn log(&self) -> &StreamLog {
        &self.log
    }

    /// The text it shows (`dump`, tests), as [`text_lines`].
    pub fn text(&self) -> Vec<String> {
        text_lines(&self.term.lock(), self.history)
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        self.log.close();
    }
}

fn fresh_term(cols: usize, rows: usize, history: usize) -> Term<VoidListener> {
    Term::new(
        replica_config(history),
        &crate::GridSize { cols, rows },
        VoidListener,
    )
}

// ------------------------------------------------------------- comparison --

/// The text of a terminal as a phone would compare it by hand: the last
/// `history` history rows and the screen of the shown grid (trailing blanks
/// cut, `⏎` after a row that wraps), then the cursor and which screen shows.
pub fn text_lines<L>(term: &Term<L>, history: usize) -> Vec<String> {
    let grid = term.grid();
    let cols = grid.columns();
    let from = -(grid.history_size().min(history) as i32);
    let mut out: Vec<String> = (from..grid.screen_lines() as i32)
        .map(|l| {
            let row = &grid[Line(l)];
            let mut s: String = (0..cols)
                .filter(|&c| !row[Column(c)].flags.contains(Flags::WIDE_CHAR_SPACER))
                .map(|c| {
                    let cell = &row[Column(c)];
                    if cell.flags.contains(Flags::LEADING_WIDE_CHAR_SPACER) {
                        " ".to_string()
                    } else {
                        cell_text(cell)
                    }
                })
                .collect::<String>()
                .trim_end()
                .to_string();
            if row[Column(cols - 1)].flags.contains(Flags::WRAPLINE) {
                s.push('⏎');
            }
            s
        })
        .collect();
    let c = grid.cursor.point;
    out.push(format!(
        "cursor {},{} alt={} size {}x{}",
        c.line.0,
        c.column.0,
        term.mode().contains(TermMode::ALT_SCREEN),
        cols,
        grid.screen_lines()
    ));
    out
}

/// A short digest of [`text_lines`] (FNV-1a, hex): equal terminals have
/// equal digests (a window's `dump` and a phone's copy).
pub fn text_digest<L>(term: &Term<L>, history: usize) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for line in text_lines(term, history) {
        for b in line.bytes().chain(std::iter::once(b'\n')) {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{h:016x}")
}

fn cell_text(c: &Cell) -> String {
    let mut s = String::new();
    s.push(c.c);
    if let Some(z) = c.zerowidth() {
        s.extend(z.iter());
    }
    s
}

fn cells_differ(a: &Cell, b: &Cell) -> Option<String> {
    let zw = |c: &Cell| c.zerowidth().unwrap_or_default().to_vec();
    if a.c != b.c || zw(a) != zw(b) {
        return Some(format!("text {:?} vs {:?}", cell_text(a), cell_text(b)));
    }
    if a.flags != b.flags {
        return Some(format!("flags {:?} vs {:?}", a.flags, b.flags));
    }
    if a.fg != b.fg || a.bg != b.bg {
        return Some(format!(
            "colours {:?}/{:?} vs {:?}/{:?}",
            a.fg, a.bg, b.fg, b.bg
        ));
    }
    if a.underline_color() != b.underline_color() {
        return Some("underline colour".into());
    }
    // a link without an id gets a counter's (`N_alacritty`), which differs
    // between two terminals: only the given ids are compared
    let link = |c: &Cell| {
        c.hyperlink().map(|h| {
            let id = (!h.id().ends_with("_alacritty")).then(|| h.id().to_owned());
            (id, h.uri().to_owned())
        })
    };
    if link(a) != link(b) {
        return Some(format!("hyperlink {:?} vs {:?}", link(a), link(b)));
    }
    None
}

/// A wide character in `spacer`'s pen and link: writing it where it does
/// not fit leaves a spacer like that one.
fn dummy_wide(spacer: &Cell) -> Cell {
    let mut w = spacer.clone();
    w.c = '\u{4e00}';
    w
}

/// Whether a hidden alternate screen holds anything a later `?47h` would
/// show: a written cell or a DECSC cursor.
fn left_something(grid: &Grid<Cell>) -> bool {
    cursor_differs("", &grid.saved_cursor, &Cursor::default(), true).is_some()
        || (0..grid.screen_lines() as i32).any(|l| {
            let row = &grid[Line(l)];
            (0..grid.columns()).any(|c| row[Column(c)] != Cell::default())
        })
}

fn cursor_differs(what: &str, a: &Cursor<Cell>, b: &Cursor<Cell>, origin: bool) -> Option<String> {
    if a.point != b.point {
        return Some(format!("{what} at {:?} vs {:?}", a.point, b.point));
    }
    if a.input_needs_wrap != b.input_needs_wrap {
        return Some(format!(
            "{what} pending wrap {} vs {}",
            a.input_needs_wrap, b.input_needs_wrap
        ));
    }
    if a.charsets != b.charsets {
        return Some(format!(
            "{what} charsets {:?} vs {:?}",
            a.charsets, b.charsets
        ));
    }
    if origin && a.origin != b.origin {
        return Some(format!("{what} origin {} vs {}", a.origin, b.origin));
    }
    let mut ta = a.template.clone();
    let mut tb = b.template.clone();
    ta.c = ' ';
    tb.c = ' ';
    cells_differ(&ta, &tb).map(|d| format!("{what} pen: {d}"))
}

fn grid_differences(
    what: &str,
    a: &Grid<Cell>,
    b: &Grid<Cell>,
    history: usize,
    out: &mut Vec<String>,
) {
    if a.columns() != b.columns() || a.screen_lines() != b.screen_lines() {
        out.push(format!(
            "{what}: size {}x{} vs {}x{}",
            a.columns(),
            a.screen_lines(),
            b.columns(),
            b.screen_lines()
        ));
        return;
    }
    let h = a.history_size().min(b.history_size()).min(history);
    if a.history_size().min(history) != b.history_size().min(history) {
        out.push(format!(
            "{what}: history {} vs {}",
            a.history_size(),
            b.history_size()
        ));
    }
    for line in -(h as i32)..a.screen_lines() as i32 {
        for col in 0..a.columns() {
            let (ca, cb) = (&a[Line(line)][Column(col)], &b[Line(line)][Column(col)]);
            if let Some(d) = cells_differ(ca, cb) {
                out.push(format!("{what} line {line} col {col}: {d}"));
                return;
            }
        }
    }
}

/// How `b` differs from `a`: cells (the last `history` history rows and
/// the screen, and the primary under an alternate screen), cursors, DECSC
/// cursors, modes and the rest a repaint carries. Empty when equal.
pub fn differences<A, B>(a: &Term<A>, b: &Term<B>, history: usize) -> Vec<String> {
    let mut out = Vec::new();
    let carried = carried_modes();
    if (*a.mode() & carried) != (*b.mode() & carried) {
        out.push(format!(
            "modes {:?} vs {:?}",
            *a.mode() & carried,
            *b.mode() & carried
        ));
    }
    grid_differences("screen", a.grid(), b.grid(), history, &mut out);
    let alt = a.mode().contains(TermMode::ALT_SCREEN);
    if alt {
        grid_differences(
            "primary",
            a.primary_grid(),
            b.primary_grid(),
            history,
            &mut out,
        );
        if let Some(d) = cursor_differs(
            "primary cursor",
            &a.primary_grid().cursor,
            &b.primary_grid().cursor,
            false,
        ) {
            out.push(d);
        }
        if let Some(d) = cursor_differs(
            "primary saved cursor",
            &a.primary_grid().saved_cursor,
            &b.primary_grid().saved_cursor,
            true,
        ) {
            out.push(d);
        }
    } else {
        grid_differences("hidden alternate", a.alt_grid(), b.alt_grid(), 0, &mut out);
        if let Some(d) = cursor_differs(
            "hidden alternate saved cursor",
            &a.alt_grid().saved_cursor,
            &b.alt_grid().saved_cursor,
            true,
        ) {
            out.push(d);
        }
    }
    if let Some(d) = cursor_differs("cursor", &a.grid().cursor, &b.grid().cursor, false) {
        out.push(d);
    }
    if let Some(d) = cursor_differs(
        "saved cursor",
        &a.grid().saved_cursor,
        &b.grid().saved_cursor,
        true,
    ) {
        out.push(d);
    }
    if a.scroll_region() != b.scroll_region() {
        out.push(format!(
            "scroll region {:?} vs {:?}",
            a.scroll_region(),
            b.scroll_region()
        ));
    }
    if a.lr_margins() != b.lr_margins() {
        out.push("left/right margins".into());
    }
    if a.active_charset() != b.active_charset() {
        out.push(format!(
            "active charset {:?} vs {:?}",
            a.active_charset(),
            b.active_charset()
        ));
    }
    if (0..a.columns()).any(|c| a.tab_stop(c) != b.tab_stop(c)) {
        out.push("tab stops".into());
    }
    for i in 0..=NamedColor::Cursor as usize {
        if a.colors()[i] != b.colors()[i] {
            out.push(format!(
                "colour {i} {:?} vs {:?}",
                a.colors()[i],
                b.colors()[i]
            ));
        }
    }
    let style = |s: Option<CursorStyle>| s.map(|s| (s.shape, s.blinking));
    if style(a.cursor_style_set()) != style(b.cursor_style_set()) {
        out.push("cursor style".into());
    }
    if a.reverse_screen() != b.reverse_screen() {
        out.push("reverse screen".into());
    }
    out
}

#[cfg(test)]
#[path = "stream_tests.rs"]
mod tests;

#[cfg(test)]
mod marks_tests {
    use super::*;

    fn block(prompt: i64, state: char, command: &str) -> MarkedBlock {
        MarkedBlock {
            prompt,
            output: Some(prompt + 1),
            end: Some(prompt + 2),
            exit: Some(1),
            ms: 26,
            state,
            command: command.into(),
            full: false,
        }
    }

    #[test]
    fn full_screen_blocks_follow_the_list_in_an_osc_of_their_own() {
        let full = |prompt: i64| MarkedBlock {
            full: true,
            ..block(prompt, 'd', "claude")
        };
        let list = [full(-50), block(-6, 'd', "ls"), full(-4), full(-2)];
        let osc = String::from_utf8(block_marks(&list, 10)).unwrap();
        // the list as before, then only the kept full-screen blocks' prompts
        let (head, tail) = osc.split_once("\x1b\\").unwrap();
        assert!(head.starts_with("\x1b]6974;1;-6,"), "{head:?}");
        assert_eq!(tail, "\x1b]6974;f;-4;-2\x1b\\");
        // none full screen: no second OSC
        let plain = String::from_utf8(block_marks(&list[1..2], 10)).unwrap();
        assert_eq!(plain.matches("\x1b]").count(), 1);
    }

    #[test]
    fn the_list_names_only_rows_the_repaint_holds_and_escapes_commands() {
        let list = [
            block(-50, 'd', "old"),
            block(-4, 'd', "a,b;c\x1b\\\x07 é"),
            block(-2, 'r', "cargo test"),
        ];
        let osc = String::from_utf8(block_marks(&list, 10)).unwrap();
        assert_eq!(
            osc,
            "\x1b]6974;1;-4,-3,-2,1,26,d,a%2Cb%3Bc%1B%5C%07%20%C3%A9;-2,-1,0,1,26,r,cargo%20test\x1b\\"
        );
        assert!(
            block_marks(&list[..1], 10).is_empty(),
            "none in the repaint"
        );
    }

    #[test]
    fn the_list_is_bounded() {
        let long = "x".repeat(10_000);
        let list: Vec<_> = (0..MAX_MARKS as i64 + 50)
            .map(|i| block(-(MAX_MARKS as i64 + 50) + i, 'd', &long))
            .collect();
        let osc = block_marks(&list, usize::MAX >> 2);
        assert!(osc.len() <= MAX_MARKS_BYTES + 32, "{}", osc.len());
        let text = String::from_utf8(osc).unwrap();
        // the newest kept, each command cut
        assert!(text.contains(&format!(
            "-1,0,1,1,26,d,{}\x1b",
            "x".repeat(MAX_MARK_COMMAND)
        )));
        assert!(text.matches(';').count() <= MAX_MARKS + 1);
    }
}
