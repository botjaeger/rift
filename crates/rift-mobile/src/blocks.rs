//! The pane's command blocks, as the phone draws them (chrome.rs): where each
//! command's prompt, output and end sit among the terminal's rows, its
//! command, exit status and duration.
//!
//! Two sources, both in the byte stream:
//!
//! - the shell's own OSC 133 marks (`A` prompt, `B` input, `C` output with
//!   kitty's `cmdline_url`, `D;<exit>` done), which the live bytes carry as
//!   the desktop's terminal got them;
//! - the desktop's list of the blocks it already holds, one OSC 6974 after
//!   the repaint of a fresh stream (`docs/remote-protocol.md` § Block marks):
//!   the repaint redraws the rows, not the marks that were in them.
//!
//! Rows are absolute ([`Marks`] counts every row pushed into the primary
//! screen's history, as the desktop's `AbsTerm` does), so they survive the
//! history's trim. Everything here is untrusted (it comes from the pane's
//! output): every field is bounded, and a malformed list is dropped whole.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// The OSC number of the desktop's block list (Rift's own; 6973 is the shell
/// widget's).
pub const OSC_MARKS: &[u8] = b"6974;";
/// The list's format version; another one is ignored.
pub const MARKS_VERSION: &str = "1";
/// Blocks a list carries at most (more and it is dropped).
pub const MAX_LIST: usize = 4000;
/// A list's bytes at most.
pub const MAX_LIST_BYTES: usize = 512 << 10;
/// A command's bytes at most, as the list carries it (percent-encoded).
pub const MAX_COMMAND_ENCODED: usize = 3 * 512;
/// A command line kept for a header, in bytes (`133;C` may carry a pasted
/// script: the header shows its first line).
const MAX_COMMAND: usize = 512;
/// Blocks a pane keeps at most (the oldest go first).
const MAX_BLOCKS: usize = 10_000;
/// A `133;C` with its command line, at most (as the desktop's scanner).
const MAX_OSC: usize = 64 << 10;
/// Rows a list may name around the screen, either way (a pane's history
/// is at most a few hundred thousand rows).
const MAX_ROW: i64 = 10_000_000;
/// Interrupted: the shell's status for a command ended by SIGINT (^C).
pub const EXIT_INTERRUPTED: i32 = 130;

/// What a block is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// The shell's prompt: nothing submitted yet.
    Prompt,
    Running,
    Done,
}

/// One command block. Rows are absolute (see [`Marks`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub id: u64,
    pub state: State,
    /// The prompt's first row (133;A).
    pub prompt: u64,
    /// Where the typed command begins (133;B): row, column.
    pub input: Option<(u64, usize)>,
    /// The output's first row (133;C).
    pub output: Option<u64>,
    /// One past the output's last row (133;D).
    pub end: Option<u64>,
    pub exit: Option<i32>,
    pub command: String,
    /// When it started, on the phone's clock (running), or its duration
    /// (done).
    pub started: Option<Instant>,
    pub duration: Duration,
    /// Picked on the phone (a tap on its header).
    pub selected: bool,
    /// Its program showed the alternate screen while it ran: the rows it
    /// left hold little or nothing of what it showed.
    pub full: bool,
    /// Its output is a table ([`crate::table`]); None until its first lines
    /// told. Never worked out again.
    pub table: Option<bool>,
    /// The person's own choice for its long lines, by its header's switch:
    /// they wrap, or go on past the edge.
    pub wrap: Option<bool>,
    /// How far its unwrapped output is moved sideways, in cells.
    pub side: f32,
}

/// A block again in another list of the same pane: ids and durations are
/// the phone's own, so its command and how many blocks from the newest ran
/// it (1 = the newest that did) know it.
#[derive(Debug, Clone, PartialEq)]
struct Pick {
    command: String,
    nth: usize,
    selected: bool,
    wrap: Option<bool>,
    side: f32,
}

/// What the person did to a pane's blocks ([`Marks::picks`]).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Picks {
    blocks: Vec<Pick>,
    asked: u32,
}

impl Picks {
    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }

    /// The newest `n` of them.
    pub fn truncate(&mut self, n: usize) {
        self.blocks.truncate(n);
    }
}

impl Block {
    /// None of its rows is at `oldest` or below: it left the kept history.
    /// One whose prompt left it, but not all its output, stays (its header
    /// names the command), as on the desktop.
    fn gone(&self, oldest: u64) -> bool {
        self.prompt < oldest
            && match self.state {
                State::Prompt => true,
                State::Running => false,
                State::Done => self.end.or(self.output).is_none_or(|end| end <= oldest),
            }
    }

    /// Failed: drawn with the error mark and its exit code (an interrupted
    /// command is not a failure).
    pub fn failed(&self) -> bool {
        self.state == State::Done && self.exit.is_some_and(|e| e != 0) && !self.interrupted()
    }

    pub fn interrupted(&self) -> bool {
        self.state == State::Done && self.exit == Some(EXIT_INTERRUPTED)
    }

    /// Elapsed while running, the duration once done.
    pub fn elapsed(&self, now: Instant) -> Duration {
        match (self.state, self.started) {
            (State::Running, Some(at)) => now.saturating_duration_since(at),
            _ => self.duration,
        }
    }

    /// The duration its header ends with, once done.
    pub fn took(&self) -> Option<String> {
        (self.state == State::Done).then(|| format_duration(self.duration))
    }
}

/// `20ms`, `1.74s`, `12.3s`, `2m 05s`, `1h 02m`.
pub fn format_duration(d: Duration) -> String {
    let ms = d.as_millis();
    if ms < 1000 {
        format!("{ms}ms")
    } else if ms < 10_000 {
        format!("{:.2}s", ms as f64 / 1000.0)
    } else if ms < 60_000 {
        format!("{:.1}s", ms as f64 / 1000.0)
    } else if ms < 3_600_000 {
        let s = ms / 1000;
        format!("{}m {:02}s", s / 60, s % 60)
    } else {
        let m = ms / 60_000;
        format!("{}h {:02}m", m / 60, m % 60)
    }
}

/// One block of the desktop's list (OSC 6974): rows relative to the screen's
/// first row (negative: in the history), as the repaint drew them.
#[derive(Debug, Clone, PartialEq)]
pub struct Listed {
    pub prompt: i64,
    pub output: Option<i64>,
    pub end: Option<i64>,
    pub exit: Option<i32>,
    pub ms: u64,
    pub state: State,
    pub command: String,
}

/// A shell mark or the desktop's list, at the byte after it.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Prompt,
    Input,
    Output {
        command: Option<String>,
    },
    Done {
        exit: Option<i32>,
    },
    List(Vec<Listed>),
    /// The listed blocks whose program drew full screen, by their prompt
    /// rows (`OSC 6974 ; f ; …`, right after the list).
    Full(Vec<i64>),
    /// `CSI 3 J` (`clear`): the desktop drops its blocks with the history
    /// (Rift's soft clear), and so does the phone.
    Clear,
    /// `CSI 2 J` (⌃L): the screen starts afresh, its old rows now history.
    Erase,
    /// A private mode set or reset (`CSI ? … h` / `l`): the alternate screen
    /// may have come or gone; the rows pushed before it are counted first.
    Screen,
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
enum Scan {
    #[default]
    Ground,
    Esc,
    Osc,
    OscEsc,
    /// An OSC past its bound: skipped to its end.
    Skip,
    SkipEsc,
    Csi,
}

/// Finds the marks in the stream's bytes, across chunk boundaries. The bytes
/// are not consumed: the terminal parses the same bytes.
#[derive(Debug, Default)]
pub struct Scanner {
    state: Scan,
    buf: Vec<u8>,
}

const fn aborts(b: u8) -> bool {
    b == 0x18 || b == 0x1a
}

impl Scanner {
    /// The marks in `chunk`, each with the offset just past it.
    pub fn scan(&mut self, chunk: &[u8]) -> Vec<(usize, Event)> {
        let mut out = Vec::new();
        for (i, &b) in chunk.iter().enumerate() {
            match self.state {
                Scan::Ground => {
                    if b == 0x1b {
                        self.state = Scan::Esc;
                    }
                }
                Scan::Esc => self.after_esc(b),
                Scan::Osc => {
                    if aborts(b) {
                        self.reset();
                    } else if b == 0x07 {
                        self.finish(i, &mut out);
                    } else if b == 0x1b {
                        self.state = Scan::OscEsc;
                    } else if self.buf.len() < self.bound() {
                        self.buf.push(b);
                    } else {
                        self.buf.clear();
                        self.state = Scan::Skip;
                    }
                }
                Scan::OscEsc => {
                    if b == b'\\' {
                        self.finish(i, &mut out);
                    } else {
                        // ESC inside the string starts a new sequence
                        self.buf.clear();
                        self.after_esc(b);
                    }
                }
                Scan::Skip => {
                    if aborts(b) || b == 0x07 {
                        self.reset();
                    } else if b == 0x1b {
                        self.state = Scan::SkipEsc;
                    }
                }
                Scan::SkipEsc => {
                    if b == b'\\' {
                        self.reset();
                    } else {
                        self.after_esc(b);
                    }
                }
                Scan::Csi => {
                    if (0x40..=0x7e).contains(&b) {
                        if b == b'J' && self.buf == b"3" {
                            out.push((i + 1, Event::Clear));
                        } else if b == b'J' && self.buf == b"2" {
                            out.push((i + 1, Event::Erase));
                        } else if (b == b'h' || b == b'l') && self.buf.first() == Some(&b'?') {
                            out.push((i + 1, Event::Screen));
                        }
                        self.reset();
                    } else if aborts(b) || b == 0x1b || self.buf.len() >= 16 {
                        self.reset();
                        if b == 0x1b {
                            self.state = Scan::Esc;
                        }
                    } else {
                        self.buf.push(b);
                    }
                }
            }
        }
        out
    }

    fn reset(&mut self) {
        self.state = Scan::Ground;
        self.buf.clear();
    }

    fn after_esc(&mut self, b: u8) {
        self.buf.clear();
        self.state = match b {
            b']' => Scan::Osc,
            b'[' => Scan::Csi,
            0x1b => Scan::Esc,
            _ => Scan::Ground,
        };
    }

    /// How far the OSC being read may go: the desktop's list and a command
    /// line are long, anything else of ours is short.
    fn bound(&self) -> usize {
        if self.buf.starts_with(OSC_MARKS) {
            MAX_LIST_BYTES
        } else if self.buf.starts_with(b"133;C") {
            MAX_OSC
        } else if b"6974;".starts_with(&self.buf) || b"133;C".starts_with(&self.buf) {
            // not told apart yet
            8
        } else {
            // neither: only its first bytes matter (none of ours)
            64
        }
    }

    fn finish(&mut self, i: usize, out: &mut Vec<(usize, Event)>) {
        if let Some(e) = parse_osc(&self.buf) {
            out.push((i + 1, e));
        }
        self.reset();
    }
}

fn parse_osc(body: &[u8]) -> Option<Event> {
    if let Some(rest) = body.strip_prefix(OSC_MARKS) {
        if let Some(rows) = rest.strip_prefix(b"f;") {
            return parse_full(rows).map(Event::Full);
        }
        return parse_list(rest).map(Event::List);
    }
    let rest = body.strip_prefix(b"133;")?;
    let (&kind, args) = rest.split_first()?;
    let args = args.strip_prefix(b";").unwrap_or(args);
    // `A`, `B`, `C`, `D` alone or with `;` arguments
    if !(rest.len() == 1 || rest.get(1) == Some(&b';')) {
        return None;
    }
    match kind {
        b'A' => Some(Event::Prompt),
        b'B' => Some(Event::Input),
        b'C' => {
            let command = std::str::from_utf8(args).ok().and_then(|a| {
                a.split(';')
                    .find_map(|kv| kv.strip_prefix("cmdline_url="))
                    .and_then(percent_decode)
            });
            Some(Event::Output {
                command: command.map(|c| clip(&c)),
            })
        }
        b'D' => {
            let exit = std::str::from_utf8(args)
                .ok()
                .and_then(|a| a.split(';').next())
                .and_then(|e| e.parse::<i32>().ok());
            Some(Event::Done { exit })
        }
        _ => None,
    }
}

/// A command line's first line, at most [`MAX_COMMAND`] bytes, control
/// characters dropped (it is drawn, never typed).
fn clip(s: &str) -> String {
    let line = s.lines().next().unwrap_or("");
    let mut out = String::new();
    for c in line.chars().filter(|c| !c.is_control()) {
        if out.len() + c.len_utf8() > MAX_COMMAND {
            break;
        }
        out.push(c);
    }
    out.trim().to_string()
}

/// A command as a list carries it: `%`, `,`, `;` and controls as `%XX`,
/// cut (at a character) to [`MAX_COMMAND_ENCODED`].
fn percent_encode(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        let mut one = String::new();
        if matches!(c, '%' | ',' | ';') || c.is_control() {
            let mut buf = [0; 4];
            for b in c.encode_utf8(&mut buf).bytes() {
                one.push_str(&format!("%{b:02X}"));
            }
        } else {
            one.push(c);
        }
        if out.len() + one.len() > MAX_COMMAND_ENCODED {
            break;
        }
        out.push_str(&one);
    }
    out
}

/// `%XX` escapes decoded (UTF-8); None when malformed.
pub fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The desktop's list: `1;` then entries split by `;`, each
/// `prompt,output,end,exit,ms,state,command` (empty fields for none; state
/// `p`, `r` or `d`; the command percent-encoded). Any malformed entry drops
/// the list.
pub fn parse_list(body: &[u8]) -> Option<Vec<Listed>> {
    if body.len() > MAX_LIST_BYTES {
        return None;
    }
    let s = std::str::from_utf8(body).ok()?;
    let mut parts = s.split(';');
    if parts.next()? != MARKS_VERSION {
        return None;
    }
    let row = |f: &str| -> Option<Option<i64>> {
        if f.is_empty() {
            return Some(None);
        }
        let v: i64 = f.parse().ok()?;
        (v.abs() <= MAX_ROW).then_some(Some(v))
    };
    let mut list = Vec::new();
    for entry in parts.filter(|p| !p.is_empty()) {
        if list.len() >= MAX_LIST {
            return None;
        }
        let f: Vec<&str> = entry.split(',').collect();
        let [p, o, e, x, ms, st, cmd] = f.as_slice() else {
            return None;
        };
        if cmd.len() > MAX_COMMAND_ENCODED {
            return None;
        }
        let state = match *st {
            "p" => State::Prompt,
            "r" => State::Running,
            "d" => State::Done,
            _ => return None,
        };
        let exit = if x.is_empty() {
            None
        } else {
            Some(x.parse::<i32>().ok()?)
        };
        let listed = Listed {
            prompt: row(p)??,
            output: row(o)?,
            end: row(e)?,
            exit,
            ms: if ms.is_empty() { 0 } else { ms.parse().ok()? },
            state,
            command: clip(&percent_decode(cmd)?),
        };
        // rows in order: prompt ≤ output ≤ end
        let ordered = listed.output.is_none_or(|o| o >= listed.prompt)
            && listed
                .end
                .is_none_or(|e| listed.output.is_some_and(|o| e >= o));
        if !ordered {
            return None;
        }
        list.push(listed);
    }
    Some(list)
}

/// The full-screen word's prompt rows, split by `;`: at most [`MAX_LIST`],
/// each within the list's bounds; None when any is malformed.
pub fn parse_full(body: &[u8]) -> Option<Vec<i64>> {
    let s = std::str::from_utf8(body).ok()?;
    let mut rows = Vec::new();
    for f in s.split(';').filter(|f| !f.is_empty()) {
        if rows.len() >= MAX_LIST {
            return None;
        }
        let v: i64 = f.parse().ok()?;
        if v.abs() > MAX_ROW {
            return None;
        }
        rows.push(v);
    }
    Some(rows)
}

/// The blocks of one pane, oldest first.
#[derive(Debug, Default, Clone)]
pub struct Marks {
    pub list: VecDeque<Block>,
    next_id: u64,
    /// The app's last choice for all long lines ([`Marks::ask`]).
    asked: u32,
}

impl Marks {
    pub fn last(&self) -> Option<&Block> {
        self.list.back()
    }

    fn push(&mut self, b: Block) {
        self.list.push_back(b);
        while self.list.len() > MAX_BLOCKS {
            self.list.pop_front();
        }
    }

    fn new_block(&mut self, prompt: u64) -> Block {
        self.next_id += 1;
        Block {
            id: self.next_id,
            state: State::Prompt,
            prompt,
            input: None,
            output: None,
            end: None,
            exit: None,
            command: String::new(),
            started: None,
            duration: Duration::ZERO,
            selected: false,
            full: false,
            table: None,
            wrap: None,
            side: 0.0,
        }
    }

    /// The alternate screen came while the newest block runs (a live
    /// stream: the desktop's list says so of the blocks before it).
    pub fn on_full_screen(&mut self) {
        if let Some(last) = self.list.back_mut()
            && last.state == State::Running
        {
            last.full = true;
        }
    }

    /// The desktop's word on which listed blocks drew full screen, by their
    /// prompt rows relative to `base` (as [`Marks::on_list`] takes them).
    pub fn on_full_list(&mut self, rows: &[i64], base: u64) {
        let rows: std::collections::HashSet<i64> = rows.iter().copied().collect();
        for b in &mut self.list {
            let rel = b.prompt as i64 - base as i64;
            // a prompt above row 0 is on it here ([`Marks::on_list`])
            if rows.contains(&rel) || b.prompt == 0 && rows.contains(&(rel - 1)) {
                b.full = true;
            }
        }
    }

    /// 133;A at row `abs`. A prompt drawn again (an empty Enter, a redraw)
    /// moves the open one; a running block that never got its 133;D ends
    /// here with no status (as the desktop's `on_prompt_start`).
    pub fn on_prompt(&mut self, abs: u64, now: Instant) {
        if let Some(last) = self.list.back_mut() {
            match last.state {
                State::Prompt => {
                    last.prompt = abs;
                    last.input = None;
                    return;
                }
                State::Running => {
                    last.end = Some(abs.max(last.output.unwrap_or(abs)));
                    last.duration = last.elapsed(now);
                    last.state = State::Done;
                }
                State::Done => {}
            }
        }
        let b = self.new_block(abs);
        self.push(b);
    }

    /// `CSI 2 J` with the screen's first row now at `abs`: the shell draws
    /// its open prompt again there, with no 133;A (zsh and bash send it once,
    /// before the prompt). Left on its old row, the next command's header
    /// stood in the history, out of sight.
    pub fn on_erase(&mut self, abs: u64) {
        if let Some(last) = self.list.back_mut()
            && last.state == State::Prompt
        {
            last.prompt = abs;
            last.input = None;
        }
    }

    /// 133;B at row `abs`, column `col`.
    pub fn on_input(&mut self, abs: u64, col: usize) {
        if let Some(last) = self.list.back_mut()
            && last.state == State::Prompt
        {
            last.input = Some((abs, col));
        }
    }

    /// 133;C at row `abs`: `command` is the shell's copy of the line, else
    /// `read` reads it from the screen (from 133;B on).
    pub fn on_output(
        &mut self,
        abs: u64,
        command: Option<String>,
        now: Instant,
        read: impl FnOnce((u64, usize), u64) -> String,
    ) {
        let Some(last) = self.list.back_mut() else {
            return;
        };
        match last.state {
            // a second C right after the first carries the line
            State::Running if last.output == Some(abs) => {
                if let Some(c) = command {
                    last.command = c;
                }
            }
            State::Prompt => {
                last.command = command
                    .or_else(|| last.input.map(|i| clip(&read(i, abs))))
                    .unwrap_or_default();
                last.output = Some(abs.max(last.prompt));
                last.started = Some(now);
                last.state = State::Running;
            }
            _ => {}
        }
    }

    /// 133;D at row `abs`.
    pub fn on_done(&mut self, abs: u64, exit: Option<i32>, now: Instant) {
        if let Some(last) = self.list.back_mut()
            && last.state == State::Running
        {
            last.end = Some(abs.max(last.output.unwrap_or(abs)));
            last.exit = exit;
            last.duration = last.elapsed(now);
            last.state = State::Done;
        }
    }

    /// The desktop's list replaces what is known (a fresh stream): `base` is
    /// the absolute row of the screen's first row.
    pub fn on_list(&mut self, list: Vec<Listed>, base: u64, oldest: u64, now: Instant) {
        self.list.clear();
        // (a row above the first one there ever was here is that one)
        let abs = |r: i64| (base as i64).saturating_add(r).max(0) as u64;
        let mut floor = 0u64;
        for l in list {
            let prompt = abs(l.prompt);
            if prompt < floor {
                continue;
            }
            let mut b = self.new_block(prompt);
            b.output = l.output.map(abs);
            b.end = l.end.map(abs);
            b.exit = l.exit;
            b.command = l.command;
            b.state = l.state;
            let ms = Duration::from_millis(l.ms);
            match l.state {
                State::Running => b.started = Some(now.checked_sub(ms).unwrap_or(now)),
                _ => b.duration = ms,
            }
            // still in the kept history: a row above row 0 never was
            let above = (base as i64).saturating_add(l.prompt) < 0;
            if b.state != State::Prompt && b.output.is_none()
                || b.gone(oldest)
                || above && (b.state == State::Prompt || b.end == Some(0))
            {
                continue;
            }
            floor = b.end.or(b.output).unwrap_or(prompt);
            self.push(b);
        }
    }

    /// Blocks that left the kept history (`oldest`: the absolute row of the
    /// oldest one kept) go.
    pub fn prune(&mut self, oldest: u64) {
        while self.list.front().is_some_and(|b| b.gone(oldest)) {
            self.list.pop_front();
        }
    }

    pub fn clear(&mut self) {
        self.list.clear();
    }

    /// Every row through `f` (a resize that reflows the history).
    pub fn remap(&mut self, mut f: impl FnMut(u64, usize) -> (u64, usize)) {
        for b in &mut self.list {
            b.prompt = f(b.prompt, 0).0;
            b.input = b.input.map(|(l, c)| f(l, c));
            b.output = b.output.map(|o| f(o, 0).0);
            b.end = b.end.map(|e| f(e, 0).0);
        }
    }

    /// Select or unselect block `id`; whether it is selected now.
    pub fn toggle(&mut self, id: u64) -> bool {
        match self.list.iter_mut().find(|b| b.id == id) {
            Some(b) => {
                b.selected = !b.selected;
                b.selected
            }
            None => false,
        }
    }

    /// The blocks with rows in `from..to`, in the desktop's list
    /// format ([`parse_list`]) with rows relative to `from` and none past
    /// `to`: a stored snapshot's (snapshot.rs). The newest that fit in
    /// `max_bytes`; None when none does.
    pub fn format_list(
        &self,
        from: u64,
        to: u64,
        now: Instant,
        max_bytes: usize,
    ) -> Option<String> {
        let rel = |r: u64| r.min(to).saturating_sub(from);
        let mut entries: Vec<String> = Vec::new();
        let mut used = MARKS_VERSION.len();
        for b in self.list.iter().rev() {
            if b.prompt >= to {
                continue;
            }
            if b.gone(from) || entries.len() >= MAX_LIST {
                break;
            }
            // in order, as `parse_list` takes them (prompt ≤ output ≤ end)
            let prompt = rel(b.prompt);
            let output = b.output.map(|o| rel(o).max(prompt));
            let end = output.and_then(|o| b.end.map(|e| rel(e).max(o)));
            let opt = |r: Option<u64>| r.map(|r| r.to_string()).unwrap_or_default();
            let (state, ms) = match b.state {
                State::Prompt => ("p", 0),
                State::Running => ("r", b.elapsed(now).as_millis()),
                State::Done => ("d", b.duration.as_millis()),
            };
            let entry = format!(
                "{},{},{},{},{ms},{state},{}",
                prompt,
                opt(output),
                opt(end),
                b.exit.map(|x| x.to_string()).unwrap_or_default(),
                percent_encode(&b.command),
            );
            if used + entry.len() + 1 > max_bytes.min(MAX_LIST_BYTES) {
                break;
            }
            used += entry.len() + 1;
            entries.push(entry);
        }
        if entries.is_empty() {
            return None;
        }
        entries.reverse();
        Some(format!("{MARKS_VERSION};{}", entries.join(";")))
    }

    fn block_mut(&mut self, id: u64) -> Option<&mut Block> {
        // ids grow along the list
        let i = self.list.partition_point(|b| b.id < id);
        self.list.get_mut(i).filter(|b| b.id == id)
    }

    /// Block `id`'s long lines wrap (or not) from now on, from their start.
    pub fn set_wrap(&mut self, id: u64, wrap: bool) {
        if let Some(b) = self.block_mut(id) {
            (b.wrap, b.side) = (Some(wrap), 0.0);
        }
    }

    /// Block `id`'s output is `cells` moved sideways.
    pub fn set_side(&mut self, id: u64, cells: f32) {
        if let Some(b) = self.block_mut(id) {
            b.side = if cells.is_finite() {
                cells.max(0.0)
            } else {
                0.0
            };
        }
    }

    pub fn side(&self, id: u64) -> f32 {
        let i = self.list.partition_point(|b| b.id < id);
        self.list
            .get(i)
            .filter(|b| b.id == id)
            .map_or(0.0, |b| b.side)
    }

    /// The app chose for all long lines the `n`th time: the blocks' own
    /// switches go. Told again with the same `n` (a new view), they stay.
    /// Whether one went.
    pub fn ask(&mut self, n: u32) -> bool {
        if self.asked == n {
            return false;
        }
        self.asked = n;
        let mut went = false;
        for b in &mut self.list {
            went |= b.wrap.take().is_some();
            b.side = 0.0;
        }
        went
    }

    /// The app's last choice these switches came after ([`Marks::ask`]).
    pub fn asked(&self) -> u32 {
        self.asked
    }

    /// Do again what was done to `old`'s blocks (selected, their long lines
    /// switched): a fresh stream's repaint builds the pane anew, with the
    /// desktop's list.
    pub fn carry_selection(&mut self, old: &Marks) {
        self.asked = old.asked;
        self.pick(&old.picks());
    }

    /// The blocks the person did something to, from the newest.
    pub fn picks(&self) -> Picks {
        let picked = |b: &Block| b.selected || b.wrap.is_some() || b.side > 0.0;
        let mut blocks = Vec::new();
        if self.list.iter().any(picked) {
            let mut seen: std::collections::HashMap<&str, usize> = Default::default();
            for b in self.list.iter().rev() {
                let n = seen.entry(b.command.as_str()).or_default();
                *n += 1;
                if picked(b) && b.state != State::Prompt {
                    blocks.push(Pick {
                        command: b.command.clone(),
                        nth: *n,
                        selected: b.selected,
                        wrap: b.wrap,
                        side: b.side,
                    });
                }
            }
        }
        Picks {
            blocks,
            asked: self.asked,
        }
    }

    /// Does [`Marks::picks`] again (other blocks stay as they are): not the
    /// switches from before the app's last choice for all.
    pub fn pick(&mut self, picks: &Picks) {
        if picks.is_empty() {
            return;
        }
        let mut seen: std::collections::HashMap<String, usize> = Default::default();
        for b in self.list.iter_mut().rev() {
            let n = seen.entry(b.command.clone()).or_default();
            *n += 1;
            let same = |p: &&Pick| p.nth == *n && p.command == b.command;
            let Some(p) = picks.blocks.iter().find(same) else {
                continue;
            };
            if b.state == State::Prompt {
                continue;
            }
            b.selected |= p.selected;
            if picks.asked == self.asked {
                (b.wrap, b.side) = (p.wrap, p.side);
            }
        }
    }

    pub fn unselect_all(&mut self) -> bool {
        let mut any = false;
        for b in &mut self.list {
            any |= std::mem::take(&mut b.selected);
        }
        any
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn events(bytes: &[u8]) -> Vec<Event> {
        Scanner::default()
            .scan(bytes)
            .into_iter()
            .map(|e| e.1)
            .collect()
    }

    #[test]
    fn the_scanner_finds_the_shells_marks_across_chunks() {
        let all = b"\x1b]133;A\x07$ \x1b]133;B\x1b\\ls\r\n\x1b]133;C;cmdline_url=ls%20-la\x07out\r\n\x1b]133;D;1\x07";
        let whole = events(all);
        assert_eq!(
            whole,
            vec![
                Event::Prompt,
                Event::Input,
                Event::Output {
                    command: Some("ls -la".into())
                },
                Event::Done { exit: Some(1) },
            ]
        );
        // byte by byte, the same marks
        let mut s = Scanner::default();
        let mut split = Vec::new();
        for b in all {
            split.extend(s.scan(&[*b]).into_iter().map(|e| e.1));
        }
        assert_eq!(split, whole);
        // others are not marks
        assert!(events(b"\x1b]133;Z\x07\x1b]1330;A\x07\x1b]0;title\x07\x1b[J\x1b[4h").is_empty());
        assert_eq!(events(b"\x1b[3J"), vec![Event::Clear]);
        assert_eq!(events(b"\x1b[H\x1b[2J"), vec![Event::Erase]);
        assert_eq!(events(b"\x1b[?1049h"), vec![Event::Screen]);
    }

    #[test]
    fn an_oversized_or_aborted_osc_is_no_mark() {
        let mut long = b"\x1b]6974;1;".to_vec();
        long.extend(std::iter::repeat_n(b'x', MAX_LIST_BYTES + 10));
        long.extend(b"\x07\x1b]133;A\x07");
        // the list is skipped whole, the next mark still counts
        assert_eq!(events(&long), vec![Event::Prompt]);
        assert!(events(b"\x1b]133;A\x18\x07").is_empty());
    }

    #[test]
    fn a_list_parses_or_is_dropped_whole() {
        let ok = parse_list(b"1;-40,-39,-37,0,20,d,echo%20ok;-37,-36,-30,130,1740,d,sleep%2040;-30,-29,,,1540,r,cargo%20test;-2,,,,0,p,").unwrap();
        assert_eq!(ok.len(), 4);
        assert_eq!(ok[1].exit, Some(130));
        assert_eq!(ok[1].command, "sleep 40");
        assert_eq!(ok[2].state, State::Running);
        assert_eq!(ok[3].output, None);
        for bad in [
            &b"2;-4,-3,-1,0,20,d,ls"[..],
            b"1;-4,-3,-1,0,20,x,ls",
            b"1;-4,-3,-1,zero,20,d,ls",
            b"1;-4,-3,-1,0,20,d",
            b"1;-4,-5,-1,0,20,d,ls",
            b"1;99999999999,,,,0,p,",
            b"1;-4,-3,-1,0,20,d,%zz",
        ] {
            assert_eq!(parse_list(bad), None, "{}", String::from_utf8_lossy(bad));
        }
        let mut many = b"1".to_vec();
        for _ in 0..=MAX_LIST {
            many.extend(b";1,,,,0,p,");
        }
        assert_eq!(parse_list(&many), None);
    }

    #[test]
    fn commands_are_one_bounded_line_without_controls() {
        let e = events(b"\x1b]133;C;cmdline_url=a%1Bb%0Asecond\x07");
        assert_eq!(
            e,
            vec![Event::Output {
                command: Some("ab".into())
            }]
        );
        assert!(clip(&"x".repeat(5000)).len() <= MAX_COMMAND);
    }

    #[test]
    fn states_and_what_their_headers_end_with() {
        let t0 = Instant::now();
        let mut m = Marks::default();
        // ok
        m.on_prompt(0, t0);
        m.on_output(1, Some("echo ok".into()), t0, |_, _| String::new());
        m.on_done(2, Some(0), t0 + Duration::from_millis(20));
        // failed
        m.on_prompt(2, t0);
        m.on_output(3, Some("cargo biuld".into()), t0, |_, _| String::new());
        m.on_done(4, Some(1), t0 + Duration::from_millis(26));
        // interrupted
        m.on_prompt(4, t0);
        m.on_output(5, Some("sleep 40".into()), t0, |_, _| String::new());
        m.on_done(6, Some(130), t0 + Duration::from_millis(1740));
        // running
        m.on_prompt(6, t0);
        m.on_output(7, Some("cargo test".into()), t0, |_, _| String::new());
        let took: Vec<_> = m.list.iter().map(|b| b.took()).collect();
        assert_eq!(
            took,
            vec![
                Some("20ms".into()),
                Some("26ms".into()),
                Some("1.74s".into()),
                None,
            ]
        );
        let kinds: Vec<_> = m
            .list
            .iter()
            .map(|b| (b.state, b.failed(), b.interrupted()))
            .collect();
        assert_eq!(
            kinds,
            vec![
                (State::Done, false, false),
                (State::Done, true, false),
                (State::Done, false, true),
                (State::Running, false, false),
            ]
        );
        // selected: two at once, each its own
        let (a, b) = (m.list[0].id, m.list[2].id);
        assert!(m.toggle(a) && m.toggle(b));
        assert_eq!(m.list.iter().filter(|b| b.selected).count(), 2);
        assert!(!m.toggle(a));
        assert!(m.unselect_all() && !m.list.iter().any(|b| b.selected));
    }

    #[test]
    fn duplicated_marks_change_nothing() {
        let t0 = Instant::now();
        let mut m = Marks::default();
        m.on_prompt(0, t0);
        m.on_prompt(0, t0);
        m.on_input(0, 2);
        m.on_output(1, None, t0, |_, _| "ls".into());
        m.on_output(1, Some("ls -la".into()), t0, |_, _| unreachable!());
        m.on_done(3, Some(0), t0);
        m.on_done(5, Some(2), t0);
        assert_eq!(m.list.len(), 1);
        let b = &m.list[0];
        assert_eq!(
            (b.command.as_str(), b.end, b.exit),
            ("ls -la", Some(3), Some(0))
        );
        // a prompt with no D before it ends the running block
        m.on_prompt(3, t0);
        m.on_output(4, Some("vim".into()), t0, |_, _| String::new());
        m.on_prompt(9, t0);
        assert_eq!(m.list[1].state, State::Done);
        assert_eq!(m.list[1].end, Some(9));
        assert_eq!(m.list[1].exit, None);
    }

    #[test]
    fn a_list_lands_on_absolute_rows_and_skips_trimmed_ones() {
        let t0 = Instant::now() + Duration::from_secs(10);
        let list =
            parse_list(b"1;-60,-59,-58,0,5,d,old;-10,-9,-7,1,26,d,bad;-7,-6,,,1000,r,run").unwrap();
        let mut m = Marks::default();
        // the screen's first row is absolute row 100; row 50 is the oldest kept
        m.on_list(list, 100, 50, t0);
        assert_eq!(m.list.len(), 2, "the one at 40 was trimmed");
        assert_eq!((m.list[0].prompt, m.list[0].end), (90, Some(93)));
        assert!(m.list[0].failed());
        assert_eq!(
            m.list[1].elapsed(t0 + Duration::from_millis(500)),
            Duration::from_millis(1500)
        );
        // its prompt is gone, not all its output: it stays
        m.prune(91);
        assert_eq!(m.list.len(), 2);
        m.prune(93);
        assert_eq!(m.list.len(), 1);
        // a running one stays however long its output is
        m.prune(5000);
        assert_eq!(m.list[0].command, "run");
    }

    /// A small deterministic generator (no dependency): xorshift64.
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn below(&mut self, n: u64) -> u64 {
            self.next() % n.max(1)
        }
    }

    /// What the desktop's encoder (rift-pty `block_marks`) sends, the phone
    /// takes whole: rows in any order (a program moved the cursor up before
    /// its shell's mark), any exit, huge durations, commands with every
    /// delimiter, controls, `ESC \`, non-ASCII and over the length bound.
    #[test]
    fn every_list_the_desktop_encodes_parses() {
        use rift_pty::stream::{
            MAX_MARK_COMMAND, MAX_MARKS, MAX_MARKS_BYTES, MarkedBlock, block_marks,
        };
        let pieces = [
            "ls", ",", ";", "%", "%zz", "\x1b\\", "\x07", "\x1b]", "\n", "\r", "\t", "é", "漢字",
            "🦀", " ", "\u{9c}", "\u{202e}", "x",
        ];
        let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
        for round in 0..300 {
            let n = rng.below(if round == 0 {
                MAX_MARKS as u64 + 20
            } else {
                40
            }) as usize;
            let mut row = -(rng.below(5000) as i64);
            let list: Vec<MarkedBlock> = (0..n)
                .map(|_| {
                    let prompt = row;
                    row += rng.below(30) as i64;
                    let jitter = |r: &mut Rng| r.below(7) as i64 - 3;
                    let mut command = String::new();
                    let most = if rng.below(10) == 0 { 400 } else { 8 };
                    for _ in 0..rng.below(most) {
                        command.push_str(pieces[rng.below(pieces.len() as u64) as usize]);
                    }
                    MarkedBlock {
                        prompt,
                        output: (rng.below(4) > 0).then(|| prompt + jitter(&mut rng)),
                        end: (rng.below(3) > 0).then(|| prompt + jitter(&mut rng)),
                        exit: match rng.below(4) {
                            0 => None,
                            1 => Some(i32::MIN),
                            2 => Some(i32::MAX),
                            _ => Some(rng.below(256) as i32 - 128),
                        },
                        ms: if rng.below(5) == 0 {
                            u64::MAX
                        } else {
                            rng.below(1 << 40)
                        },
                        state: ['p', 'r', 'd'][rng.below(3) as usize],
                        command,
                        full: rng.below(3) == 0,
                    }
                })
                .collect();
            let osc = block_marks(&list, 10_000);
            if osc.is_empty() {
                assert!(list.iter().all(|b| b.prompt < -10_000), "round {round}");
                continue;
            }
            // the scanner finds it as one list (and the full-screen word
            // after it), also fed byte by byte
            let whole = events(&osc);
            let Event::List(got) = &whole[0] else {
                panic!("round {round}: {whole:?}")
            };
            let full: Vec<i64> = list[list.len() - got.len()..]
                .iter()
                .filter(|b| b.full)
                .map(|b| b.prompt)
                .collect();
            match &whole[1..] {
                [] => assert!(full.is_empty(), "round {round}"),
                [Event::Full(rows)] => assert_eq!(rows, &full, "round {round}"),
                other => panic!("round {round}: {other:?}"),
            }
            let mut s = Scanner::default();
            let mut split = Vec::new();
            let mut at = 0;
            while at < osc.len() {
                let step = (1 + rng.below(4096) as usize).min(osc.len() - at);
                split.extend(s.scan(&osc[at..at + step]).into_iter().map(|e| e.1));
                at += step;
            }
            assert_eq!(split, whole, "round {round}");
            // the newest blocks, each as the desktop has it, first line only
            let sent = &list[list.len() - got.len()..];
            let list_len = osc.windows(2).position(|w| w == b"\x1b\\").unwrap() + 2;
            assert!(got.len() <= MAX_MARKS && list_len <= MAX_MARKS_BYTES + 16);
            assert!(osc.len() - list_len <= 16 + MAX_MARKS * 21);
            assert!(!got.is_empty());
            for (b, g) in sent.iter().zip(got) {
                assert_eq!((g.prompt, g.exit, g.ms), (b.prompt, b.exit, b.ms));
                let mut cut = b.command.len().min(MAX_MARK_COMMAND);
                while !b.command.is_char_boundary(cut) {
                    cut -= 1;
                }
                assert_eq!(g.command, clip(&b.command[..cut]), "round {round}");
                assert!(!g.command.chars().any(char::is_control));
            }
        }
    }

    /// Bytes from a hostile program never panic the scanner or the parser,
    /// and a list in them is bounded.
    #[test]
    fn random_bytes_never_panic_the_scanner_or_the_parser() {
        let alphabet =
            b"\x1b]\\\x07\x18\x1a[?hlJ3;,%6974133ABCDdpr-0123456789x\xc3\xa9\xff\x9c\x9d";
        let mut rng = Rng(42);
        for _ in 0..2000 {
            let len = rng.below(300) as usize;
            let mut bytes: Vec<u8> = (0..len)
                .map(|_| alphabet[rng.below(alphabet.len() as u64) as usize])
                .collect();
            if rng.below(3) == 0 {
                bytes.splice(0..0, b"\x1b]6974;1;".iter().copied());
            }
            let mut s = Scanner::default();
            for (end, e) in s.scan(&bytes) {
                assert!(end <= bytes.len());
                if let Event::List(list) = e {
                    assert!(list.len() <= MAX_LIST);
                    let mut m = Marks::default();
                    m.on_list(list, rng.below(1 << 20), rng.below(1 << 20), Instant::now());
                    let _ = m.format_list(0, u64::MAX, Instant::now(), MAX_LIST_BYTES);
                }
            }
            let _ = parse_list(&bytes);
        }
    }
}
