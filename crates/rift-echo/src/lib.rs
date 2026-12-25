//! Instant typing echo: guesses what a program on a slow connection will
//! show for the keys just typed, until its real answer arrives (the method
//! of Mosh, <https://mosh.org/mosh-paper.pdf>).
//!
//! The guess is an overlay for the painter and never enters the terminal's
//! grid. Only plain characters, Backspace, Left and Right are guessed, on the
//! cursor's row. A guess shows only after the program itself echoed a
//! character on that row since the last other key ([`Echo::trusted`]), so a
//! prompt that hides what is typed never shows it.
//!
//! Nothing here reads a clock: every call takes `now` in milliseconds.

use std::collections::VecDeque;

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::{Dimensions, Row as GridRow};
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::{Cell as GridCell, Flags};
use alacritty_terminal::term::width::{char_width, may_join};
use alacritty_terminal::term::{Term, TermMode};
use alacritty_terminal::vte::ansi::{Color, NamedColor};

/// Guesses show once the echo takes longer than this (ms)…
const SLOW_MS: f32 = 30.0;
/// …and stop once it takes less than this.
const FAST_MS: f32 = 20.0;
/// A screen that fits no guess may be half drawn: how long it may last (ms).
const GRACE_MS: u64 = 30;
/// A guess without an answer goes away after this long (ms).
const EXPIRE_MS: u64 = 5_000;
/// Keys the program may never echo are forgotten after this long (ms), or
/// after [`EXPIRE_ECHOES`] times the usual delay when that is longer.
const FORGET_MS: u64 = 1_500;
const EXPIRE_ECHOES: f32 = 4.0;
/// A guess older than this (ms) and than twice the usual delay is underlined.
const LATE_MS: u64 = 250;
/// The delay assumed before one was measured (ms).
const UNKNOWN_MS: f32 = 250.0;
/// Keys waiting for their answer, at most.
const MAX_KEYS: usize = 128;

/// When guesses show (`typing_echo`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Show {
    /// Only while the echo is slow.
    WhenSlow,
    Always,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Cell {
    /// `'\0'` for the second half of a wide character.
    ch: char,
    /// A suggestion the program shows past the cursor: typing writes over it.
    faint: bool,
}

impl Cell {
    const BLANK: Cell = Cell {
        ch: ' ',
        faint: false,
    };

    fn free(self) -> bool {
        self.faint || self.ch == ' '
    }
}

/// The row the cursor is on, as the program last drew it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The absolute line.
    abs: u64,
    cursor: usize,
    cells: Vec<Cell>,
    alt: bool,
    /// The program hides the cursor and draws its own (one inverse cell).
    painted: bool,
}

impl Row {
    /// `None` where nothing can be guessed: the cursor waits past the last
    /// column, or the program shows none.
    pub fn of<T: EventListener>(term: &Term<T>, scrolled: u64) -> Option<Row> {
        let grid = term.grid();
        let painted = !term.mode().contains(TermMode::SHOW_CURSOR);
        let (line, cursor) = if painted {
            painted_cursor(term)?
        } else {
            let cursor = &grid.cursor;
            if cursor.input_needs_wrap {
                return None;
            }
            (cursor.point.line, cursor.point.column.0)
        };
        let row = &grid[line];
        let cells: Vec<Cell> = (0..grid.columns())
            .map(|c| cell_of(&row[Column(c)]))
            .collect();
        (cursor < cells.len()).then(|| Row {
            abs: scrolled + line.0.max(0) as u64,
            cursor,
            cells,
            alt: term.mode().contains(TermMode::ALT_SCREEN),
            painted,
        })
    }

    /// The same place in the same screen: guesses can go on from one to the
    /// other.
    fn beside(&self, other: &Row) -> bool {
        self.abs == other.abs
            && self.alt == other.alt
            && self.painted == other.painted
            && self.cells.len() == other.cells.len()
    }

    fn same(&self, other: &Row, from: usize, to: usize) -> bool {
        (from..to.min(self.cells.len())).all(|c| self.cells[c].ch == other.cells[c].ch)
    }
}

fn cell_of(cell: &GridCell) -> Cell {
    if cell
        .flags
        .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
    {
        return Cell {
            ch: '\0',
            faint: false,
        };
    }
    let grey = matches!(
        cell.fg,
        Color::Named(NamedColor::BrightBlack) | Color::Indexed(8 | 232..=246)
    );
    Cell {
        ch: match cell.c {
            '\0' | '\t' => ' ',
            c => c,
        },
        faint: grey || cell.flags.contains(Flags::DIM),
    }
}

/// The cursor a program draws itself: the only inverse cell without an
/// inverse neighbour.
fn painted_cursor<T: EventListener>(term: &Term<T>) -> Option<(Line, usize)> {
    let grid = term.grid();
    let cols = grid.columns();
    let mut found = None;
    for l in 0..grid.screen_lines() as i32 {
        let row = &grid[Line(l)];
        let inverse = |c: usize| row[Column(c)].flags.contains(Flags::INVERSE);
        for c in (0..cols).filter(|&c| inverse(c)) {
            if (c > 0 && inverse(c - 1)) || (c + 1 < cols && inverse(c + 1)) {
                continue;
            }
            if found.replace((Line(l), c)).is_some() {
                return None;
            }
        }
    }
    found
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Key {
    Type(char),
    Back,
    Left,
    Right,
    /// Anything else: what it does cannot be guessed.
    Other,
}

fn keys_of(input: &[u8]) -> Vec<Key> {
    match input {
        [0x7f] | [0x08] => return vec![Key::Back],
        b"\x1b[C" | b"\x1bOC" => return vec![Key::Right],
        b"\x1b[D" | b"\x1bOD" => return vec![Key::Left],
        _ => {}
    }
    let plain = |c: char| char_width(c).is_some_and(|w| w > 0) && !may_join(None, c);
    match std::str::from_utf8(input) {
        Ok(text) if !text.is_empty() && text.chars().all(plain) => {
            text.chars().map(Key::Type).collect()
        }
        _ => vec![Key::Other],
    }
}

#[derive(Debug, Clone, Copy)]
struct Sent {
    key: Key,
    at: u64,
}

/// A row with keys applied to it.
#[derive(Debug, Clone)]
struct Guess {
    row: Row,
    /// The columns the keys changed.
    changed: Option<(usize, usize)>,
}

impl Guess {
    fn touch(&mut self, from: usize, to: usize) {
        let (a, b) = self.changed.unwrap_or((from, to));
        self.changed = Some((a.min(from), b.max(to)));
    }

    /// Where the text that starts at `at` ends: the first two free cells.
    fn run_end(&self, at: usize) -> usize {
        let cells = &self.row.cells;
        (at..cells.len())
            .find(|&c| cells[c].free() && cells.get(c + 1).is_none_or(|n| n.free()))
            .unwrap_or(cells.len())
    }

    /// Apply a key; false when its effect cannot be guessed. Nothing left of
    /// `floor` (the prompt) is changed.
    fn apply(&mut self, key: Key, floor: usize) -> bool {
        let cols = self.row.cells.len();
        let at = self.row.cursor;
        match key {
            Key::Type(c) => {
                let w = char_width(c).unwrap_or(1).max(1);
                // the last column wraps, each program in its own way
                if at + w >= cols {
                    return false;
                }
                let end = self.run_end(at);
                if end > at {
                    // in the middle of text: the rest moves right
                    if end + w >= cols {
                        return false;
                    }
                    self.row.cells.drain(end..end + w);
                    for _ in 0..w {
                        self.row.cells.insert(at, Cell::BLANK);
                    }
                    self.touch(at, end + w);
                } else {
                    self.touch(at, at + w);
                }
                self.row.cells[at] = Cell {
                    ch: c,
                    faint: false,
                };
                if w == 2 {
                    self.row.cells[at + 1] = Cell {
                        ch: '\0',
                        faint: false,
                    };
                }
                self.row.cursor = at + w;
            }
            Key::Back => {
                let Some(to) = self.left_of(at, floor) else {
                    return false;
                };
                let end = self.run_end(at);
                let w = at - to;
                self.row.cells.drain(to..at);
                for _ in 0..w {
                    self.row.cells.insert(end - w, Cell::BLANK);
                }
                self.touch(to, end.max(at));
                self.row.cursor = to;
            }
            Key::Left => {
                let Some(to) = self.left_of(at, floor) else {
                    return false;
                };
                self.row.cursor = to;
            }
            Key::Right => {
                // at the end of the text it may take a suggestion
                if self.run_end(at) == at {
                    return false;
                }
                let wide = self.row.cells.get(at + 1).is_some_and(|c| c.ch == '\0');
                self.row.cursor = at + 1 + wide as usize;
            }
            Key::Other => return false,
        }
        self.row.cursor < cols
    }

    fn left_of(&self, at: usize, floor: usize) -> Option<usize> {
        let mut to = at.checked_sub(1)?;
        if self.row.cells[to].ch == '\0' {
            to = to.checked_sub(1)?;
        }
        (to >= floor).then_some(to)
    }

    /// Whether the program's row shows this, from the prompt's end to the end
    /// of the text at the cursor.
    fn is(&self, real: &Row, floor: usize) -> bool {
        let (from, to) = self.changed.unwrap_or((floor, floor));
        self.row.cursor == real.cursor
            && self
                .row
                .same(real, from.min(floor), to.max(self.run_end(self.row.cursor)))
    }
}

/// One cell the painter draws over the program's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OverCell {
    pub col: usize,
    /// `'\0'` for the second half of a wide character.
    pub ch: char,
}

/// What to draw over the cursor's row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Overlay {
    pub abs: u64,
    pub cells: Vec<OverCell>,
    /// Where the cursor goes…
    pub cursor: usize,
    /// …and where the program has it.
    pub cursor_was: usize,
    /// The program draws the cursor itself, as an inverse cell.
    pub painted: bool,
    /// The answer is late: underline the cells.
    pub late: bool,
}

impl Overlay {
    /// The program's row with the guess on it, in the look of the text left
    /// of the cursor.
    pub fn on(&self, row: &GridRow<GridCell>) -> GridRow<GridCell> {
        let mut out = row.clone();
        let look = GridCell {
            c: ' ',
            extra: None,
            flags: row[Column(self.cursor_was.saturating_sub(1))].flags
                & (Flags::BOLD | Flags::ITALIC),
            ..row[Column(self.cursor_was.saturating_sub(1))].clone()
        };
        if self.painted {
            // the program's own cursor moves with the text
            out[Column(self.cursor_was)].flags.remove(Flags::INVERSE);
        }
        for (n, over) in self.cells.iter().enumerate() {
            let mut cell = GridCell {
                c: over.ch,
                ..look.clone()
            };
            if over.ch == '\0' {
                cell.c = ' ';
                cell.flags = Flags::WIDE_CHAR_SPACER;
            } else {
                let wide = self
                    .cells
                    .get(n + 1)
                    .is_some_and(|next| next.ch == '\0' && next.col == over.col + 1);
                cell.flags.set(Flags::WIDE_CHAR, wide);
                cell.flags
                    .set(Flags::UNDERLINE, self.late && over.ch != ' ');
            }
            out[Column(over.col)] = cell;
        }
        if self.painted {
            out[Column(self.cursor)].flags.insert(Flags::INVERSE);
        }
        out
    }
}

/// The guesses of one pane.
#[derive(Debug, Default)]
pub struct Echo {
    /// The program's row the waiting keys start from.
    base: Option<Row>,
    waiting: VecDeque<Sent>,
    /// `waiting` starts at `base`'s cursor. Not so after a key whose effect
    /// is unknown, until the screen shows where the next ones landed.
    placed: bool,
    /// The program echoed a character on this row since the last key that
    /// was not guessed.
    trusted: bool,
    /// The leftmost column the cursor had on this row: the prompt's end.
    floor: usize,
    /// Nothing is placed before this: the answer to an unknown key is due.
    hold: u64,
    /// The screen has fitted no guess since then.
    bad: Option<u64>,
    /// The usual time from a key to its echo.
    delay: Option<f32>,
    slow: bool,
}

impl Echo {
    /// Forget the guesses and the trust (the measured delay stays).
    pub fn reset(&mut self) {
        *self = Echo {
            delay: self.delay,
            slow: self.slow,
            ..Echo::default()
        };
    }

    pub fn trusted(&self) -> bool {
        self.trusted
    }

    /// The usual time from a key to its echo, in ms.
    pub fn delay(&self) -> Option<f32> {
        self.delay
    }

    /// Keys without an answer yet.
    pub fn waiting(&self) -> usize {
        self.waiting.len()
    }

    /// `input` is about to be written to the program, whose cursor is on
    /// `row`.
    pub fn typed(&mut self, input: &[u8], row: Option<Row>, now: u64) {
        self.seen(row.as_ref(), now);
        if self.waiting.len() >= MAX_KEYS {
            self.reset();
        }
        for key in keys_of(input) {
            if self.waiting.is_empty() {
                self.start(row.clone(), now);
            }
            self.waiting.push_back(Sent { key, at: now });
        }
        self.cut();
    }

    /// Input that did not come as a key (a paste, a phone): its effect is
    /// not guessed.
    pub fn other_input(&mut self, now: u64) {
        self.waiting.push_back(Sent {
            key: Key::Other,
            at: now,
        });
        self.cut();
    }

    /// Nothing waits: the next key lands at the real cursor.
    fn start(&mut self, row: Option<Row>, now: u64) {
        self.bad = None;
        let Some(row) = row else {
            self.reset();
            return;
        };
        let kept = self.base.as_ref().is_some_and(|b| {
            b.beside(&row) && row.cursor >= self.floor && b.same(&row, 0, self.floor)
        });
        if !kept {
            self.floor = row.cursor;
        }
        // the program did something on its own since
        let untouched = kept
            && self
                .base
                .as_ref()
                .is_some_and(|b| b.cursor == row.cursor && b.same(&row, 0, row.cursor));
        self.trusted &= untouched;
        self.placed = now >= self.hold;
        self.base = Some(row);
    }

    /// The first waiting key whose effect is unknown ends the guess; when it
    /// is the very first, the ones after it have no known place.
    fn cut(&mut self) {
        while let Some(first) = self.waiting.front().copied() {
            let known = match (&self.base, self.placed) {
                (Some(base), true) => {
                    let mut guess = Guess {
                        row: base.clone(),
                        changed: None,
                    };
                    guess.apply(first.key, self.floor)
                }
                _ => first.key != Key::Other,
            };
            if known {
                return;
            }
            self.waiting.pop_front();
            self.lose(first.at);
        }
    }

    /// A key sent at `at` did something unknown.
    fn lose(&mut self, at: u64) {
        self.trusted = false;
        self.placed = false;
        self.bad = None;
        self.hold = self.hold.max(at + self.echoes(1.5).max(60));
    }

    fn echoes(&self, times: f32) -> u64 {
        (self.delay.unwrap_or(UNKNOWN_MS) * times) as u64
    }

    /// `base` with the first 0, 1, 2… waiting keys applied, up to the first
    /// whose effect is unknown.
    fn guesses(&self) -> Vec<Guess> {
        let Some(base) = &self.base else {
            return Vec::new();
        };
        let mut guess = Guess {
            row: base.clone(),
            changed: None,
        };
        let mut all = vec![guess.clone()];
        for sent in &self.waiting {
            if !guess.apply(sent.key, self.floor) {
                break;
            }
            all.push(guess.clone());
        }
        all
    }

    /// The program's screen may have changed.
    pub fn seen(&mut self, row: Option<&Row>, now: u64) {
        if self.waiting.is_empty() {
            return;
        }
        let Some(row) = row else {
            self.unfit(now);
            return;
        };
        if self
            .base
            .as_ref()
            .is_some_and(|b| b.alt != row.alt || b.cells.len() != row.cells.len())
        {
            self.reset();
            return;
        }
        if self.placed {
            self.confirm(row, now);
        }
        if !self.placed {
            self.place(row, now);
        }
        self.expire(now);
        self.cut();
    }

    /// Find how many of the waiting keys the program has answered.
    fn confirm(&mut self, row: &Row, now: u64) {
        let guesses = self.guesses();
        let beside = self.base.as_ref().is_some_and(|b| b.beside(row));
        let fits: Vec<usize> = (0..guesses.len())
            .filter(|&n| beside && guesses[n].is(row, self.floor))
            .collect();
        let Some(&least) = fits.first() else {
            self.unfit(now);
            return;
        };
        self.bad = None;
        // keys that undo each other fit twice: the later one only once its
        // answer is due
        let due = self.echoes(1.5);
        let done = fits
            .into_iter()
            .rev()
            .find(|&n| n == least || now.saturating_sub(self.waiting[n - 1].at) >= due)
            .unwrap_or(least);
        if done == 0 {
            return;
        }
        for (before, sent) in guesses.iter().zip(&self.waiting).take(done) {
            let Key::Type(c) = sent.key else {
                continue;
            };
            let at = before.row.cursor;
            // a field that masks what is typed shows these for any key, and
            // a cell that showed the character already proves nothing
            let masks = matches!(c, '*' | '•' | '●' | '·' | '∙' | '○');
            let new = self.base.as_ref().is_some_and(|b| {
                b.cells[at].ch != c || (b.cells[at].faint && !row.cells[at].faint)
            });
            if !masks && new {
                self.trusted = true;
            }
        }
        if matches!(self.waiting[done - 1].key, Key::Type(_)) {
            self.measured(now.saturating_sub(self.waiting[done - 1].at));
        }
        self.waiting.drain(..done);
        self.base = Some(row.clone());
    }

    fn measured(&mut self, ms: u64) {
        let ms = ms as f32;
        // one answer held up (the link stalled) is not the usual delay
        let delay = self
            .delay
            .map_or(ms, |d| d + (ms.min(d * 2.0 + 50.0) - d) / 4.0);
        self.delay = Some(delay);
        self.slow = delay > if self.slow { FAST_MS } else { SLOW_MS };
    }

    /// The screen shows none of the guesses.
    fn unfit(&mut self, now: u64) {
        let last_other = self.waiting.iter().rposition(|s| s.key == Key::Other);
        let since = *self.bad.get_or_insert(now);
        if last_other.is_none() && now.saturating_sub(since) < GRACE_MS {
            return;
        }
        let at = match last_other {
            Some(n) => {
                let at = self.waiting[n].at;
                self.waiting.drain(..=n);
                at
            }
            None => 0,
        };
        self.lose(at);
    }

    /// The waiting keys have no known place: find the last ones the screen
    /// shows left of the cursor. The rest follow there.
    fn place(&mut self, row: &Row, now: u64) {
        let half = self.echoes(0.5);
        let ends_with = |from: usize, to: usize| {
            let mut col = row.cursor;
            (from..to).rev().all(|n| {
                let Key::Type(c) = self.waiting[n].key else {
                    return false;
                };
                let w = char_width(c).unwrap_or(1).max(1);
                match col.checked_sub(w) {
                    Some(at) if row.cells[at].ch == c => {
                        col = at;
                        true
                    }
                    _ => false,
                }
            })
        };
        let shown = (1..=self.waiting.len()).rev().find(|&to| {
            self.waiting[to - 1].key != Key::Type(' ')
                && now.saturating_sub(self.waiting[to - 1].at) >= half
                && ends_with(to - 1, to)
        });
        if let Some(to) = shown {
            self.waiting.drain(..to);
            let from = row.cursor.saturating_sub(1);
            let kept = self.base.as_ref().is_some_and(|b| {
                b.beside(row) && row.cursor >= self.floor && b.same(row, 0, self.floor)
            });
            if !kept {
                self.floor = from;
            }
            self.base = Some(row.clone());
            self.placed = true;
            self.trusted = false;
            self.bad = None;
        } else if self
            .waiting
            .back()
            .is_none_or(|s| now.saturating_sub(s.at) >= self.echoes(2.0).max(120))
        {
            self.waiting.clear();
        }
    }

    fn life(&self) -> u64 {
        if self.trusted {
            EXPIRE_MS
        } else {
            self.echoes(EXPIRE_ECHOES).clamp(FORGET_MS, EXPIRE_MS)
        }
    }

    fn expire(&mut self, now: u64) {
        if self
            .waiting
            .front()
            .is_some_and(|s| now.saturating_sub(s.at) >= self.life())
        {
            self.waiting.clear();
            self.trusted = false;
            self.bad = None;
        }
    }

    fn late_after(&self) -> u64 {
        self.echoes(2.0).max(LATE_MS)
    }

    /// What to draw over the program's row now.
    pub fn overlay(&self, show: Show, now: u64) -> Option<Overlay> {
        let first = self.waiting.front()?;
        if !self.trusted || !self.placed || (show == Show::WhenSlow && !self.slow) {
            return None;
        }
        let base = self.base.as_ref()?;
        let last = self.guesses().pop()?;
        let cells: Vec<OverCell> = (0..base.cells.len())
            .filter(|&c| last.row.cells[c].ch != base.cells[c].ch)
            .map(|col| OverCell {
                col,
                ch: last.row.cells[col].ch,
            })
            .collect();
        (!cells.is_empty() || last.row.cursor != base.cursor).then_some(Overlay {
            abs: base.abs,
            cells,
            cursor: last.row.cursor,
            cursor_was: base.cursor,
            painted: base.painted,
            late: now.saturating_sub(first.at) >= self.late_after(),
        })
    }

    /// When the picture may change without output: call [`Echo::seen`] and
    /// repaint then.
    pub fn due(&self, now: u64) -> Option<u64> {
        let first = self.waiting.front()?;
        let late = first.at + self.late_after();
        [
            self.bad.map(|b| b + GRACE_MS),
            (late > now).then_some(late),
            Some(first.at + self.life()),
        ]
        .into_iter()
        .flatten()
        .min()
        .map(|t| t.max(now + 1))
    }
}

#[cfg(test)]
mod tests;
