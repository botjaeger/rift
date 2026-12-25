//! One followed pane: alacritty's `Term` fed with the desktop's bytes.
//!
//! The phone's `Term` is the same vendored alacritty the desktop runs, fed
//! the same bytes at the same size, so its grid and scrollback are the
//! desktop's. Scrolling reads this grid; it never asks the computer.

use alacritty_terminal::event::VoidListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::{Config, Term, TermMode};
use alacritty_terminal::vte::ansi::Processor;

use crate::blocks::{Event, Marks, Scanner};

/// A full-screen program this tall or taller is held tall (the gateway's
/// 1000 rows): the phone scrolls it locally instead of wheeling it.
const WHEEL_ROWS: usize = 200;

/// Rows of history a repaint sends at most, and the rows the digest
/// compares.
pub const HISTORY: usize = rift_remote::STREAM_HISTORY;

/// Output held back while a selection is up (the screen stands still): more
/// than this and the selection is dropped, the output applied.
const HOLD_MAX: usize = 4 << 20;

/// Grid dimensions in cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub cols: usize,
    pub rows: usize,
}

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.rows
    }
    fn screen_lines(&self) -> usize {
        self.rows
    }
    fn columns(&self) -> usize {
        self.cols
    }
}

/// A terminal fed from the byte stream.
pub struct Pane {
    pub term: Term<VoidListener>,
    parser: Processor,
    /// Bumped by every change: the renderer's row cache and the native
    /// scroll view's content height follow it.
    pub generation: u64,
    /// Output that arrived while a selection was up, applied in order when
    /// it ends: what the program draws meanwhile waits.
    held: Vec<u8>,
    /// How many of `held`'s first bytes are a repaint's
    /// ([`Pane::feed_repaint`]): a block list in them is the desktop's.
    held_repaint: usize,
    /// Painted from a stored snapshot (snapshot.rs), not the computer's
    /// bytes: shown until the stream's repaint replaces it, and never
    /// stored again as if it were current.
    pub restored: bool,
    /// The command blocks in the stream (blocks.rs) and the scanner that
    /// finds their marks.
    pub marks: Marks,
    scanner: Scanner,
    /// Rows ever pushed into the primary screen's history (trimmed ones
    /// too): `scrolled + line` is a row's absolute index, as the desktop's
    /// `AbsTerm` counts it.
    pub scrolled: u64,
    /// The history rows this terminal keeps at most.
    cap: usize,
    /// The primary screen's cap is lifted ([`Pane::advance`]).
    lifted: bool,
    /// The absolute row the screen last started afresh on (`CSI 2 J`).
    erased: Option<u64>,
    /// What was typed and is not answered yet (typing.rs).
    pub(crate) typing: crate::typing::Typing,
}

/// Bytes parsed between two looks at the history: lines pushed past the cap
/// within one piece are counted as long as they are at most its bytes and a
/// screen (one byte pushes one line, one sequence a screen at most).
const PIECE: usize = 4096;

impl Size {
    /// `cols` × `rows` within what a phone's terminal takes
    /// ([`rift_remote::STREAM_MAX_COLS`] × [`rift_remote::STREAM_MAX_ROWS`]):
    /// the size comes from the network (`stream_start`, `stream_resize`).
    pub fn bounded(cols: usize, rows: usize) -> Size {
        Size {
            cols: cols.clamp(2, rift_remote::STREAM_MAX_COLS as usize),
            rows: rows.clamp(1, rift_remote::STREAM_MAX_ROWS as usize),
        }
    }
}

impl Pane {
    pub fn new(cols: usize, rows: usize) -> Pane {
        Pane::with_scrollback(cols, rows, None)
    }

    /// A pane mirroring a desktop pane that keeps `desktop` history rows
    /// ([`rift_remote::stream_history_cap`]).
    pub fn with_scrollback(cols: usize, rows: usize, desktop: Option<u32>) -> Pane {
        let cap = rift_remote::stream_history_cap(desktop);
        let config = Config {
            scrolling_history: cap,
            ..Config::default()
        };
        let size = Size::bounded(cols, rows);
        Pane {
            term: Term::new(config, &size, VoidListener),
            parser: Processor::new(),
            generation: 0,
            held: Vec::new(),
            held_repaint: 0,
            restored: false,
            marks: Marks::default(),
            scanner: Scanner::default(),
            scrolled: 0,
            cap,
            lifted: false,
            erased: None,
            typing: Default::default(),
        }
    }

    /// Parse `bytes`: the terminal takes them, the blocks take their marks
    /// at the rows the cursor was on. A block list counts only when it ends
    /// within the first `repaint` bytes (the desktop's, after a repaint): one
    /// in the live output is a program's own and is ignored.
    fn apply(&mut self, bytes: &[u8], repaint: usize) {
        self.take_guess_off();
        let now = std::time::Instant::now();
        let mut start = 0;
        for (end, event) in self.scanner.scan(bytes) {
            self.advance(&bytes[start..end]);
            start = end;
            if matches!(event, Event::List(_) | Event::Full(_)) && end > repaint {
                continue;
            }
            self.on_event(event, now);
        }
        self.advance(&bytes[start..]);
        self.marks.prune(self.oldest_abs());
        self.judge();
        self.typing_seen();
    }

    /// Whether the newest blocks' outputs are tables ([`crate::table`]),
    /// for those not told yet: from the first lines they have.
    pub(crate) fn judge(&mut self) {
        use crate::blocks::State;
        if self.alt_screen() {
            return;
        }
        let mut told = Vec::new();
        for (i, b) in self.marks.list.iter().enumerate().rev() {
            if b.table.is_some() {
                break;
            }
            let Some(output) = b.output else { continue };
            let done = b.state == State::Done;
            // the line the cursor is on is not whole yet
            let end = match b.end.filter(|_| done) {
                Some(end) => end,
                None => self.row_abs(self.line_start(crate::view::cursor_row(self))),
            };
            let oldest = self.oldest_abs();
            let row = |abs: u64| abs.saturating_sub(oldest) as usize;
            let lines = self.first_lines(row(output), row(end).min(self.total_rows()));
            if let Some(table) = crate::table::judge(&lines, done) {
                told.push((i, table));
            }
        }
        for (i, table) in told {
            self.marks.list[i].table = Some(table);
        }
    }

    /// Whether document row `row` goes on onto the next one.
    fn wraps(&self, row: usize) -> bool {
        use alacritty_terminal::term::cell::Flags;
        let last = alacritty_terminal::index::Column(self.cols() - 1);
        self.term.grid()[self.line(row)][last]
            .flags
            .contains(Flags::WRAPLINE)
    }

    /// The first row of the logical line row `row` is part of.
    fn line_start(&self, mut row: usize) -> usize {
        while row > 0 && self.wraps(row - 1) {
            row -= 1;
        }
        row
    }

    /// The first logical lines with text on rows `from..to`, as many and as
    /// long as [`crate::table`] looks at, without a table's frame lines.
    fn first_lines(&self, from: usize, to: usize) -> Vec<crate::table::Line> {
        use crate::table::{LINE, LOOK, Line, ROWS, is_frame};
        use alacritty_terminal::index::Column;
        use alacritty_terminal::term::cell::Flags;
        let mut out = Vec::new();
        let mut line = Line::new();
        for row in from..to.min(from + ROWS) {
            let cells = &self.term.grid()[self.line(row)];
            for col in 0..self.cols() {
                let c = &cells[Column(col)];
                if line.len() >= LINE {
                    break;
                }
                if c.flags.contains(Flags::LEADING_WIDE_CHAR_SPACER) {
                    continue;
                }
                line.push(match c.c {
                    // a wide character's second cell is its own
                    _ if c.flags.contains(Flags::WIDE_CHAR_SPACER) => {
                        line.last().copied().unwrap_or(' ')
                    }
                    '\t' | '\0' => ' ',
                    c => c,
                });
            }
            if row + 1 < to && self.wraps(row) {
                continue;
            }
            let whole = std::mem::take(&mut line);
            if !is_frame(&whole) {
                out.push(whole);
            }
            if out.len() >= LOOK {
                break;
            }
        }
        out
    }

    /// The parser over `bytes`, counting the rows they push into the
    /// primary screen's history: its cap is lifted for each piece so a push
    /// at the cap shows, then put back once the primary screen shows (the
    /// rows kept are the same). [`Scanner`] cuts the bytes after every
    /// screen switch, so a piece that ends on the alternate screen pushed
    /// its rows before the switch.
    fn advance(&mut self, bytes: &[u8]) {
        for piece in bytes.chunks(PIECE) {
            if !self.alt_screen() {
                let grid = self.term.grid_mut();
                let lifted = grid.history_size().max(self.cap) + grid.screen_lines() + piece.len();
                grid.update_history(lifted);
                self.lifted = true;
            }
            let before = self.term.primary_grid().history_size();
            self.parser.advance(&mut self.term, piece);
            let after = self.term.primary_grid().history_size();
            self.scrolled += after.saturating_sub(before) as u64;
            if self.lifted && !self.alt_screen() {
                self.term.grid_mut().update_history(self.cap);
                self.lifted = false;
            }
        }
    }

    /// The absolute row of the primary screen's first row.
    pub fn screen_abs(&self) -> u64 {
        self.scrolled
    }

    /// The absolute row of the oldest history row kept.
    pub fn oldest_abs(&self) -> u64 {
        self.scrolled
            .saturating_sub(self.term.primary_grid().history_size() as u64)
    }

    /// Document row `row` (0 = the oldest history row) of the primary
    /// screen as an absolute row.
    pub fn row_abs(&self, row: usize) -> u64 {
        self.oldest_abs() + row as u64
    }

    fn on_event(&mut self, event: Event, now: std::time::Instant) {
        // marks belong to the shell, on the primary screen
        let grid = self.term.primary_grid();
        let cursor = grid.cursor.point;
        let abs = self.scrolled + cursor.line.0.max(0) as u64;
        match event {
            Event::Prompt => self.marks.on_prompt(abs, now),
            Event::Input => self.marks.on_input(abs, cursor.column.0),
            Event::Output { command } => {
                let term = &self.term;
                let scrolled = self.scrolled;
                self.marks.on_output(abs, command, now, |from, to| {
                    read_text(term, scrolled, from, to)
                })
            }
            Event::Done { exit } => self.marks.on_done(abs, exit, now),
            Event::List(list) => {
                let oldest = self.oldest_abs();
                // a repaint's last frames may land after it was shown: what
                // the person selected meanwhile stays selected
                let picks = self.marks.picks();
                self.marks.on_list(list, self.scrolled, oldest, now);
                self.marks.pick(&picks);
            }
            Event::Full(rows) => self.marks.on_full_list(&rows, self.scrolled),
            Event::Clear => self.marks.clear(),
            Event::Erase => {
                if !self.alt_screen() {
                    self.erased = Some(self.scrolled);
                    self.marks.on_erase(self.scrolled);
                }
            }
            Event::Screen => {
                if self.alt_screen() {
                    self.marks.on_full_screen();
                }
            }
        }
    }

    /// The document row the screen last started afresh on (⌃L): the rows
    /// above it are history, out of sight. 0 when it never did.
    pub fn fresh_row(&self) -> usize {
        self.erased
            .and_then(|e| e.checked_sub(self.oldest_abs()))
            .map_or(0, |r| r as usize)
    }

    /// The program's output bytes, in stream order. A block list (OSC 6974)
    /// in them is the program's own and is ignored: only a repaint carries
    /// the desktop's ([`Pane::feed_repaint`]).
    pub fn feed(&mut self, bytes: &[u8]) {
        self.feed_with(bytes, false);
    }

    /// A fresh stream's repaint bytes, in stream order: its block list is
    /// the desktop's (`docs/remote-protocol.md` § Block marks).
    pub fn feed_repaint(&mut self, bytes: &[u8]) {
        self.feed_with(bytes, true);
    }

    fn feed_with(&mut self, bytes: &[u8], repaint: bool) {
        if self.term.selection.is_some() {
            if self.held.len() + bytes.len() <= HOLD_MAX {
                // a repaint's bytes count as such only before any live ones
                if repaint && self.held_repaint == self.held.len() {
                    self.held_repaint += bytes.len();
                }
                self.held.extend_from_slice(bytes);
                return;
            }
            self.term.selection = None;
        }
        self.release();
        self.apply(bytes, if repaint { bytes.len() } else { 0 });
        self.generation += 1;
    }

    /// Applies the output held while a selection was up (a no-op while one
    /// still is).
    pub fn release(&mut self) {
        if self.held.is_empty() || self.term.selection.is_some() {
            return;
        }
        let held = std::mem::take(&mut self.held);
        let repaint = std::mem::take(&mut self.held_repaint);
        self.apply(&held, repaint);
        self.generation += 1;
    }

    /// The desktop resized the pane (in stream order).
    pub fn resize(&mut self, cols: usize, rows: usize) {
        // stream order: what was held comes before the new size
        self.term.selection = None;
        self.release();
        self.typing_reset();
        if self.lifted && !self.alt_screen() {
            self.term.grid_mut().update_history(self.cap);
            self.lifted = false;
        }
        let old = RowLayout::of(self.term.primary_grid());
        // as the desktop resizes the pane (rift-pty's resize_grid): an alt
        // screen is cut or padded, so a program that redraws only what
        // changed leaves the same cells here as on the computer
        self.term.resize_keeping_alt(Size::bounded(cols, rows));
        let new = RowLayout::of(self.term.primary_grid());
        // the blocks' rows move as the desktop's do (rift-pty resize_term)
        let base = self.scrolled.saturating_sub(old.history as u64);
        let new_base = base + old.trimmed_by(&new);
        self.scrolled = new_base + new.history as u64;
        if old.cols != new.cols || old.starts.len() != new.starts.len() {
            self.marks
                .remap(|abs, col| old.map(&new, base, new_base, abs, col));
            self.erased = self
                .erased
                .map(|abs| old.map(&new, base, new_base, abs, 0).0);
        }
        self.marks.prune(self.oldest_abs());
        self.generation += 1;
    }

    pub fn cols(&self) -> usize {
        self.term.grid().columns()
    }

    pub fn screen_rows(&self) -> usize {
        self.term.grid().screen_lines()
    }

    /// A full-screen program's own screen (vim, htop, Claude Code's
    /// fullscreen renderer): no history of its own.
    pub fn alt_screen(&self) -> bool {
        self.term.mode().contains(TermMode::ALT_SCREEN)
    }

    /// The program shows the terminal's cursor (DECTCEM). Claude Code hides
    /// it and draws its own.
    pub fn cursor_shown(&self) -> bool {
        self.term.mode().contains(TermMode::SHOW_CURSOR)
    }

    /// Scrolling this pane is the program's business: a full-screen program
    /// at its own size gets the wheel. Held tall (1000 rows) it is scrolled
    /// here, like history.
    pub fn wheel_goes_to_program(&self) -> bool {
        self.alt_screen() && self.screen_rows() < WHEEL_ROWS
    }

    pub fn history_rows(&self) -> usize {
        self.term.grid().history_size()
    }

    /// Rows of the whole document: history, then the screen.
    pub fn total_rows(&self) -> usize {
        self.history_rows() + self.screen_rows()
    }

    /// Row `i` of the document (0 = the oldest history row) as alacritty's
    /// grid line: negative in the history.
    pub fn line(&self, i: usize) -> alacritty_terminal::index::Line {
        alacritty_terminal::index::Line(i as i32 - self.history_rows() as i32)
    }

    /// The full-screen program's screen as it is now, for a view to keep
    /// while the program goes on elsewhere: its cells, its colours, its
    /// cursor and what is selected on it. No stream feeds it.
    pub fn picture(&self) -> Pane {
        use std::fmt::Write;
        let mut p = Pane::with_scrollback(self.cols(), self.screen_rows(), Some(0));
        let mut modes = String::from("\x1b[?1049h");
        if !self.cursor_shown() {
            modes.push_str("\x1b[?25l");
        }
        // the colours it changed (OSC 4; then its text, ground and cursor)
        let colors = self.term.colors();
        for i in 0..=258 {
            let Some(c) = colors[i] else { continue };
            let _ = match i {
                0..=255 => write!(modes, "\x1b]4;{i};"),
                _ => write!(modes, "\x1b]{};", i - 256 + 10),
            };
            let _ = write!(modes, "rgb:{:02x}/{:02x}/{:02x}\x07", c.r, c.g, c.b);
        }
        p.feed(modes.as_bytes());
        *p.term.grid_mut() = self.term.grid().clone();
        p.term.selection = self.term.selection.clone();
        p.generation = self.generation + 1;
        p
    }

    /// Nothing was printed yet, as while a shell starts: the app's line under
    /// the output tells that, and a cursor over it would look like a prompt.
    pub fn untouched(&self) -> bool {
        let at = self.term.grid().cursor.point;
        !self.alt_screen()
            && (at.line.0, at.column.0) == (0, 0)
            && self.history_rows() == 0
            && (0..self.screen_rows()).all(|r| self.row_blank(r))
    }

    /// Whether document row `i` has no text.
    pub fn row_blank(&self, i: usize) -> bool {
        use alacritty_terminal::index::Column;
        let row = &self.term.grid()[self.line(i)];
        (0..self.cols()).all(|c| row[Column(c)].c.is_whitespace())
    }

    /// The text of document row `i`, trailing blanks trimmed (tests, a11y).
    pub fn row_text(&self, i: usize) -> String {
        use alacritty_terminal::index::Column;
        use alacritty_terminal::term::cell::Flags;
        let row = &self.term.grid()[self.line(i)];
        let mut s = String::new();
        for c in 0..self.cols() {
            let cell = &row[Column(c)];
            if cell
                .flags
                .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
            {
                continue;
            }
            s.push(cell.c);
            if let Some(z) = cell.zerowidth() {
                s.extend(z);
            }
        }
        s.trim_end().to_string()
    }
}

/// Read the command a shell echoed: from `from` (133;B: row, column) up to
/// row `to` (133;C), soft-wrapped rows joined.
fn read_text(term: &Term<VoidListener>, scrolled: u64, from: (u64, usize), to: u64) -> String {
    use alacritty_terminal::index::{Column, Line};
    let grid = term.primary_grid();
    let cols = grid.columns();
    let mut out = String::new();
    // a command echo is a few rows; never more than a screen
    let last = to.min(from.0 + grid.screen_lines() as u64);
    for abs in from.0..last.max(from.0 + 1) {
        let line = abs as i64 - scrolled as i64;
        if line < -(grid.history_size() as i64) || line >= grid.screen_lines() as i64 {
            break;
        }
        let row = &grid[Line(line as i32)];
        let start = if abs == from.0 { from.1.min(cols) } else { 0 };
        for c in start..cols {
            out.push(row[Column(c)].c);
        }
        if !row[Column(cols - 1)]
            .flags
            .contains(alacritty_terminal::term::cell::Flags::WRAPLINE)
        {
            out = out.trim_end().to_string();
            out.push('\n');
        }
    }
    out.trim().to_string()
}

/// Grid rows grouped into logical (unwrapped) lines, for moving rows across
/// a reflowing resize: rift-pty's `RowLayout`, which the desktop moves its
/// blocks with. Row 0 is the oldest history row.
struct RowLayout {
    starts: Vec<usize>,
    rows: usize,
    cols: usize,
    history: usize,
    cursor_line: usize,
    cursor_row: usize,
}

impl RowLayout {
    fn of(grid: &alacritty_terminal::grid::Grid<alacritty_terminal::term::cell::Cell>) -> Self {
        use alacritty_terminal::index::{Column, Line};
        use alacritty_terminal::term::cell::Flags;
        let history = grid.history_size();
        let rows = history + grid.screen_lines();
        let cols = grid.columns();
        let mut starts = Vec::new();
        let mut wrapped = false;
        for r in 0..rows {
            if !wrapped {
                starts.push(r);
            }
            let row = &grid[Line(r as i32 - history as i32)];
            wrapped = cols > 0 && row[Column(cols - 1)].flags.contains(Flags::WRAPLINE);
        }
        let cursor_row = history + grid.cursor.point.line.0.max(0) as usize;
        let cursor_line = starts
            .partition_point(|&s| s <= cursor_row)
            .saturating_sub(1);
        Self {
            starts,
            rows,
            cols,
            history,
            cursor_line,
            cursor_row,
        }
    }

    fn trimmed_by(&self, new: &RowLayout) -> u64 {
        if self.cols != new.cols {
            return 0;
        }
        self.cursor_row.saturating_sub(new.cursor_row) as u64
    }

    fn map(&self, new: &RowLayout, base: u64, new_base: u64, abs: u64, col: usize) -> (u64, usize) {
        let Some(row) = abs.checked_sub(base).map(|r| r as usize) else {
            return (abs, col);
        };
        if row >= self.rows || self.starts.is_empty() || new.starts.is_empty() {
            let shifted = row as i64 + new.rows as i64 - self.rows as i64;
            return (new_base + shifted.max(0) as u64, col);
        }
        let line = self.starts.partition_point(|&s| s <= row) - 1;
        let offset = (row - self.starts[line]) * self.cols + col.min(self.cols);
        let target = line as i64 - self.cursor_line as i64 + new.cursor_line as i64;
        if target < 0 {
            return (new_base.saturating_sub(1), 0);
        }
        let target = target as usize;
        if target >= new.starts.len() {
            return (new_base + new.rows as u64, 0);
        }
        let start = new.starts[target];
        let next = new.starts.get(target + 1).copied().unwrap_or(new.rows);
        let cols = new.cols.max(1);
        let sub = (offset / cols).min(next - start - 1);
        (
            new_base + (start + sub) as u64,
            (offset - sub * cols).min(cols),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wheel_goes_to_a_full_screen_program_unless_held_tall() {
        let mut p = Pane::new(20, 5);
        assert!(
            !p.wheel_goes_to_program(),
            "the primary screen scrolls here"
        );
        p.feed(b"\x1b[?1049h");
        assert!(p.alt_screen());
        assert!(p.wheel_goes_to_program());
        p.resize(20, 1000);
        assert!(!p.wheel_goes_to_program(), "held tall: scrolled here");
        p.feed(b"\x1b[?1049l");
        assert!(!p.alt_screen());
    }

    #[test]
    fn output_scrolls_into_history() {
        let mut p = Pane::new(20, 5);
        for i in 0..30 {
            p.feed(format!("line {i}\r\n").as_bytes());
        }
        assert_eq!(p.screen_rows(), 5);
        assert_eq!(
            p.history_rows(),
            26,
            "30 lines + the cursor's row, 5 on screen"
        );
        assert_eq!(p.row_text(0), "line 0");
        assert_eq!(p.row_text(29), "line 29");
        assert_eq!(p.total_rows(), 31);
    }

    #[test]
    fn a_full_screen_program_held_tall_and_released_keeps_its_rows() {
        // as the computer (rift-pty resize_grid): the alt screen is cut or
        // padded at its bottom, the program's rows stay where it drew them
        let mut phone = Pane::new(57, 40);
        for i in 0..60 {
            phone.feed(format!("shell line {i}\r\n").as_bytes());
        }
        // the program: alt screen, rows from the top, a status line last
        phone.feed(b"\x1b[?1049h\x1b[H");
        for i in 1..=38 {
            phone.feed(format!("\x1b[{i};1Hrow {i}").as_bytes());
        }
        phone.feed(b"\x1b[40;1Hstatus");
        // held tall: padded below, nothing moves
        phone.resize(57, 1000);
        assert!(phone.alt_screen());
        assert_eq!(phone.row_text(phone.total_rows() - 1000), "row 1");
        assert_eq!(phone.row_text(phone.total_rows() - 1000 + 39), "status");
        // back: cut below, the program's rows where it drew them
        phone.resize(57, 40);
        assert_eq!(phone.row_text(phone.total_rows() - 40), "row 1");
        assert_eq!(phone.row_text(phone.total_rows() - 1), "status");
        // and the primary screen comes back with its shell lines
        phone.feed(b"\x1b[?1049l");
        assert!((0..phone.total_rows()).any(|i| phone.row_text(i) == "shell line 59"));
    }

    #[test]
    fn every_terminal_is_sized_through_size_bounded() {
        // the size comes from the network: a `Term` built or resized
        // anywhere but here would take it unbounded
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    out.push(p);
                }
            }
        }
        let mut files = Vec::new();
        walk(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut files,
        );
        assert!(files.len() > 10);
        for f in files.iter().filter(|f| !f.ends_with("term.rs")) {
            let src = std::fs::read_to_string(f).unwrap();
            for site in ["Term::new(", "resize_keeping_alt(", ".term.resize("] {
                assert!(
                    !src.contains(site),
                    "{} calls {site}: size it with Size::bounded in term.rs",
                    f.display()
                );
            }
        }
        let p = Pane::new(usize::MAX, usize::MAX);
        assert_eq!(
            (p.cols(), p.screen_rows()),
            (
                rift_remote::STREAM_MAX_COLS as usize,
                rift_remote::STREAM_MAX_ROWS as usize
            )
        );
    }

    /// `n` commands, each printing `lines` rows, through Rift's hooks.
    fn commands(p: &mut Pane, n: usize, lines: usize) {
        for i in 0..n {
            let mut out = String::new();
            for l in 0..lines {
                out.push_str(&format!("out {i}.{l}\r\n"));
            }
            p.feed(
                format!(
                    "\x1b]133;A\x07$ \x1b]133;B\x07cmd{i}\r\n\x1b]133;C;cmdline_url=cmd{i}\x07{out}\x1b]133;D;0\x07"
                )
                .as_bytes(),
            );
        }
    }

    /// Every block's prompt row shows its own command line (but the oldest
    /// one's, once it left the history before the end of its output).
    fn anchored(p: &Pane) -> usize {
        let mut n = 0;
        for (i, b) in p.marks.list.iter().enumerate() {
            if i == 0 && b.prompt < p.oldest_abs() {
                assert!(b.end.unwrap() > p.oldest_abs());
                continue;
            }
            let row = (b.prompt - p.oldest_abs()) as usize;
            assert_eq!(
                p.row_text(row),
                format!("$ {}", b.command),
                "block {}",
                b.command
            );
            let out = (b.output.unwrap() - p.oldest_abs()) as usize;
            assert!(
                p.row_text(out)
                    .starts_with(&format!("out {}.0", &b.command[3..]))
            );
            n += 1;
        }
        n
    }

    #[test]
    fn block_rows_stay_on_their_rows_past_the_history_cap() {
        // a desktop keeping 50 rows: the history fills, then every row
        // pushed trims one; the blocks keep pointing at their own rows
        let mut p = Pane::with_scrollback(40, 6, Some(50));
        commands(&mut p, 60, 3);
        assert_eq!(p.history_rows(), 50);
        // 60 commands of 5 rows, 50 + 6 rows kept: the last 11 or so remain
        assert!(anchored(&p) >= 10, "{}", p.marks.list.len());
        // in one chunk too (the cap lifted per piece, not per line)
        let mut q = Pane::with_scrollback(40, 6, Some(50));
        let mut all = Vec::new();
        for i in 0..60 {
            all.extend(format!("\x1b]133;A\x07$ \x1b]133;B\x07cmd{i}\r\n\x1b]133;C;cmdline_url=cmd{i}\x07out {i}.0\r\nout {i}.1\r\n\x1b]133;D;0\x07").into_bytes());
        }
        q.feed(&all);
        assert!(anchored(&q) >= 10);
        assert_eq!(
            q.marks
                .list
                .iter()
                .filter(|b| b.state == crate::blocks::State::Done)
                .count(),
            q.marks.list.len()
        );
    }

    #[test]
    fn block_rows_follow_a_reflowing_resize() {
        let mut p = Pane::new(40, 10);
        commands(&mut p, 8, 2);
        anchored(&p);
        p.resize(20, 8);
        assert_eq!(anchored(&p), 8);
        p.resize(60, 12);
        assert_eq!(anchored(&p), 8);
    }

    #[test]
    fn a_full_screen_program_pushes_no_rows_and_the_blocks_stay() {
        let mut p = Pane::with_scrollback(40, 6, Some(50));
        commands(&mut p, 30, 2);
        p.feed(b"\x1b]133;A\x07$ \x1b]133;B\x07vim\r\n\x1b]133;C;cmdline_url=vim\x07\x1b[?1049h");
        let before = p.marks.list.len();
        for i in 0..100 {
            p.feed(format!("\x1b[6;1Hline {i}\r\n").as_bytes());
        }
        p.feed(b"\x1b[?1049l\x1b]133;D;0\x07");
        assert_eq!(p.marks.list.len(), before);
        let vim = p.marks.list.back().unwrap();
        assert_eq!(p.row_text((vim.prompt - p.oldest_abs()) as usize), "$ vim");
    }

    /// The desktop's list (rift-pty's `block_marks`) after a repaint lands
    /// the blocks on the rows the repaint drew, history included.
    #[test]
    fn the_desktops_list_after_a_repaint_lands_on_its_rows() {
        use rift_pty::stream::{MarkedBlock, block_marks};
        let mut p = Pane::new(40, 5);
        // a repaint: rows only, no shell marks; 3 commands, 2 rows each,
        // then the prompt: 7 rows on a 5-row screen, 3 in the history
        p.feed(b"$ echo ok\r\nok\r\n$ false\r\n\r\n$ sleep 40\r\n^C\r\n$ ");
        assert_eq!(p.history_rows(), 2);
        let row = |r: i64| r - 2; // document row r, relative to the screen
        let b = |prompt: i64, exit: Option<i32>, state: char, command: &str| MarkedBlock {
            prompt: row(prompt),
            output: (state != 'p').then(|| row(prompt + 1)),
            end: (state == 'd').then(|| row(prompt + 2)),
            exit,
            ms: 26,
            state,
            command: command.into(),
            full: false,
        };
        let list = [
            b(0, Some(0), 'd', "echo ok"),
            b(2, Some(1), 'd', "false"),
            b(4, Some(130), 'd', "sleep 40"),
            b(6, None, 'p', ""),
        ];
        p.feed_repaint(&block_marks(&list, p.history_rows()));
        assert_eq!(p.marks.list.len(), 4);
        for (i, b) in p.marks.list.iter().take(3).enumerate() {
            let prompt = (b.prompt - p.oldest_abs()) as usize;
            assert_eq!(prompt, i * 2);
            assert_eq!(p.row_text(prompt), format!("$ {}", b.command));
        }
        let st: Vec<_> = p
            .marks
            .list
            .iter()
            .map(|b| (b.failed(), b.interrupted()))
            .collect();
        assert_eq!(
            st,
            vec![(false, false), (true, false), (false, true), (false, false)]
        );
        // the shell's live marks go on from the open prompt
        p.feed(b"\x1b]133;B\x07ls\r\n\x1b]133;C;cmdline_url=ls\x07a\r\n\x1b]133;D;0\x07");
        assert_eq!(p.marks.list.len(), 4);
        let last = p.marks.list.back().unwrap();
        assert_eq!((last.command.as_str(), last.exit), ("ls", Some(0)));
        assert_eq!(p.row_text((last.prompt - p.oldest_abs()) as usize), "$ ls");
    }

    /// A block whose program showed the alternate screen is known as one:
    /// from the desktop's word after its list (a repaint only), and from the
    /// live bytes while it runs.
    #[test]
    fn a_full_screen_programs_block_is_known_from_the_list_and_live() {
        let full = |p: &Pane| p.marks.list.iter().map(|b| b.full).collect::<Vec<_>>();
        let list = b"$ ls\r\na\r\n$ claude\r\n$ \x1b]6974;1;0,1,2,0,3,d,ls;2,3,3,0,9,d,claude;3,,,,0,p,\x1b\\";
        let mut p = Pane::new(40, 10);
        let mut bytes = list.to_vec();
        bytes.extend_from_slice(b"\x1b]6974;f;2\x1b\\");
        p.feed_repaint(&bytes);
        assert_eq!(full(&p), [false, true, false]);
        // in the live bytes the word is a program's own: it changes nothing
        p.feed(b"\x1b]6974;f;0\x1b\\");
        assert_eq!(full(&p), [false, true, false]);
        // a malformed word is dropped; the list still counts
        let mut q = Pane::new(40, 10);
        let mut bytes = list.to_vec();
        bytes.extend_from_slice(b"\x1b]6974;f;2;x\x1b\\");
        q.feed_repaint(&bytes);
        assert_eq!(full(&q), [false, false, false]);
        // live: the alternate screen while a command runs, not at a prompt
        let mut r = Pane::new(40, 10);
        r.feed(b"\x1b]133;A\x07$ \x1b]133;B\x07vim\r\n\x1b]133;C\x07\x1b[?1049hfile\x1b[?1049l\x1b]133;D;0\x07");
        r.feed(b"\x1b]133;A\x07$ \x1b[?1049h\x1b[?1049l");
        assert_eq!(full(&r), [true, false]);
    }

    /// A program that prints the desktop's block list itself (`printf
    /// '\e]6974;1;…'`) forges nothing: only a repaint's list counts, also
    /// when the bytes waited behind a selection.
    #[test]
    fn a_block_list_in_the_live_output_is_ignored() {
        use alacritty_terminal::index::{Column, Line, Side};
        use alacritty_terminal::selection::{Selection, SelectionType};
        let forged = b"\x1b]6974;1;0,1,2,0,3,d,rm%20-rf;2,,,,0,p,\x1b\\";
        let mut p = Pane::new(40, 10);
        commands(&mut p, 3, 1);
        let before: Vec<_> = p.marks.list.iter().map(|b| b.command.clone()).collect();
        p.feed(forged);
        let after: Vec<_> = p.marks.list.iter().map(|b| b.command.clone()).collect();
        assert_eq!(after, before, "a live list changes nothing");
        // split across chunks, and with BEL for ST
        p.feed(&forged[..9]);
        p.feed(b"1;0,,,,0,p,\x07");
        assert_eq!(p.marks.list.len(), before.len());
        // held behind a selection: the repaint's list counts, live ones do not
        let select = |p: &mut Pane| {
            let at = alacritty_terminal::index::Point::new(Line(0), Column(0));
            p.term.selection = Some(Selection::new(SelectionType::Simple, at, Side::Left));
        };
        let mut q = Pane::new(40, 10);
        select(&mut q);
        q.feed_repaint(b"$ ls\r\na\r\n$ \x1b]6974;1;0,1,2,0,3,d,ls;2,,,,0,p,\x1b\\");
        q.feed(forged);
        q.term.selection = None;
        q.release();
        let cmds: Vec<_> = q.marks.list.iter().map(|b| b.command.as_str()).collect();
        assert_eq!(cmds, ["ls", ""]);
        let mut r = Pane::new(40, 10);
        select(&mut r);
        r.feed(b"x");
        r.feed_repaint(forged);
        r.term.selection = None;
        r.release();
        assert!(r.marks.list.is_empty(), "repaint bytes after live ones");
    }

    #[test]
    fn clear_drops_the_blocks_as_the_desktop_does() {
        let mut p = Pane::new(40, 10);
        commands(&mut p, 3, 1);
        assert_eq!(p.marks.list.len(), 3);
        p.feed(b"\x1b[H\x1b[2J\x1b[3J");
        assert!(p.marks.list.is_empty());
    }

    #[test]
    fn a_pane_is_untouched_until_its_first_text() {
        let fresh = |bytes: &[u8]| {
            let mut p = Pane::new(20, 5);
            p.feed(bytes);
            p.untouched()
        };
        assert!(fresh(b"") && fresh(b"\x1b[?2004h"));
        assert!(!fresh(b"$ ") && !fresh(b"\r\n") && !fresh(b"loading\r"));
        assert!(!fresh(b"\x1b[?1049h"), "a program's own screen");
        // a command that cleared the screen and waits for a line (`clear; cat`)
        let ran = b"\x1b]133;A\x07$ \x1b]133;B\x07x\r\n\x1b]133;C;cmdline_url=x\x07";
        assert!(!fresh(&[&ran[..], b"\x1b[H\x1b[2J"].concat()));
        // the prompt's mark comes before its text
        assert!(fresh(b"\x1b]133;A\x07"));
    }

    /// An output without text to judge (blank lines, rules) was read to its
    /// end again on every read: 25 times the work at a full history.
    #[test]
    fn only_the_first_rows_of_an_output_are_judged() {
        let mut p = Pane::with_scrollback(20, 5, Some(5000));
        p.feed(b"\x1b]133;A\x07$ \x1b]133;B\x07x\r\n\x1b]133;C;cmdline_url=x\x07");
        let first = p.total_rows();
        p.feed("\r\n".repeat(crate::table::ROWS - 1).as_bytes());
        p.feed(b"near\r\nfar\r\n");
        let end = p.total_rows();
        assert!(end > first);
        let lines = p.first_lines(1, end);
        let text: Vec<String> = lines.iter().map(|l| l.iter().collect()).collect();
        assert_eq!(text.iter().map(|t| t.trim()).collect::<Vec<_>>(), ["near"]);
        // as many rows as the lines looked at can take on a narrow screen
        const { assert!(crate::table::ROWS * 20 >= crate::table::LOOK * crate::table::LINE) };
    }

    #[test]
    fn resize_keeps_the_document() {
        let mut p = Pane::new(20, 5);
        for i in 0..10 {
            p.feed(format!("row {i}\r\n").as_bytes());
        }
        let g = p.generation;
        p.resize(30, 8);
        assert!(p.generation > g);
        assert_eq!((p.cols(), p.screen_rows()), (30, 8));
        assert_eq!(p.row_text(0), "row 0");
    }
}
