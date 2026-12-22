//! Command blocks drawn over the pane's rows, in the desktop's block anatomy
//! (DESIGN.md § Block anatomy; the "Blocks" boards): a 1 pt hairline over
//! each block, then the command on a band at least 28 pt tall, wrapped to
//! the view, after its gutter mark (a green `❯` after exit 0, a red ✕ after
//! a failure or ⌃C, an accent ring while it runs, a dim `❯` with no status);
//! at the first row's right end what it came to (`exit 1 · 4.80s`, `^C 130
//! · 1.20s`, the duration; the elapsed time in the accent while it runs);
//! the output below; a failed or interrupted block on the error wash. A
//! full-screen program's block that left no rows says so in one dim line.
//! A selected block is a shade lighter with an accent "Selected". A
//! full-screen program's own screen draws no block chrome.
//!
//! [`layout`] places the rows: a block's prompt rows give way to its header
//! (the shell's prompt is not drawn, as on the desktop; nor is the open
//! prompt at the end, where the phone's command line is the input), its
//! output follows;
//! [`Chrome::row_y`] / [`Chrome::row_at`] map document rows to points and
//! back, so selection, find and scrolling follow the layout. Within a
//! header, [`Chrome::spot`] / [`Chrome::cell_at`] map the command as drawn
//! to the cells the shell echoed it in.

use std::hash::{Hash, Hasher};
use std::ops::Range;

use alacritty_terminal::index::Column;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::width::char_width;
use rift_color::Color;
use rift_renderer::glyphon::{Attrs, Buffer, Family, Metrics, Shaping, Weight};
use rift_renderer::{FONT_SANS, Scene, TextEngine, mono_family, text_color};

use crate::blocks::State;
use crate::render::{Cells, Marked, PAD_X, Palette};
use crate::select::Cell;
use crate::term::Pane;

/// Space between a block's hairline and its band (the desktop's
/// `BLOCK_GAP`), and under its output (`--md`).
pub const PAD_TOP: f32 = 4.0;
pub const PAD_BOTTOM: f32 = 12.0;
/// The band's least height (the desktop's `HEADER_MIN`): the command's rows
/// sit in its middle, with at least `BAND_PAD_MIN` above and under them.
pub const BAND_MIN: f32 = 28.0;
const BAND_PAD_MIN: f32 = 4.0;
/// The band's shade (`band`: the ground 7 % toward the text) and a selected
/// block's (`selected_band`, 10 %).
pub const BAND: f32 = 0.07;
pub const SELECTED_BAND: f32 = 0.10;
/// The error wash behind a failed or interrupted block: `error` at 10 %.
pub const WASH: f32 = 0.10;
/// What a full-screen program's block says when it left no rows.
pub const FULL_SCREEN: &str = "full screen · no output kept";
/// Cells the elapsed time of a running block keeps free (`2m 05s` and
/// more).
const LIVE_CELLS: usize = 7;
/// Between the command and the end column (`--md`), and between the end
/// column's parts.
pub const END_GAP: f32 = 12.0;
pub const PART_GAP: f32 = 6.0;
/// What stands before the command, and the cells it takes.
const LEAD: &str = "❯ ";
const LEAD_CELLS: usize = 2;
/// A command keeps at least this many cells beside the end column; with
/// less room the end column goes on a row of its own under it.
const MIN_COMMAND: usize = 10;
/// The ring's and the ✕'s box against the text size (14 at 13).
const MARK: f32 = 14.0 / 13.0;
/// "Selected"'s text size against the terminal's.
const SELECTED_SCALE: f32 = 0.88;
/// The hairline: the dim colour at 28 %.
pub const HAIRLINE: f32 = 0.28;
/// The selected block's lift: the ground moved this far toward the text.
pub const LIFT: f32 = 0.07;
/// "Selected", before the rest of the end column.
pub const SELECTED: &str = "Selected";
/// Prompt rows looked through for a command's echo, at most.
const ECHO_ROWS: usize = 64;

/// A run of document rows of one height, from `y`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Seg {
    row: usize,
    y: f32,
    h: f32,
    n: usize,
}

/// One row of a header: the command's bytes on it and the column they start
/// at (after the `❯ ` on the first).
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub bytes: Range<usize>,
    pub col: usize,
}

/// How a placed block is drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub id: u64,
    pub state: State,
    pub selected: bool,
    /// The hairline above it (none above the document's first block, nor
    /// over the space above a fresh screen).
    pub hairline: bool,
    /// Its top (the hairline's) and bottom, in document points.
    pub top: f32,
    pub bottom: f32,
    /// Its prompt's and its output's first document rows.
    pub row: usize,
    pub out: usize,
    /// Where the shell said the command begins (133;B), if it did.
    input: Option<Cell>,
    /// A header stands for its prompt rows (at a prompt they show as they
    /// are).
    pub header: bool,
    /// The header stands above its row instead of in place of it: the
    /// desktop's block starts its output on its prompt's row (a command it
    /// split from its echo), so no row is the prompt's.
    pub inserted: bool,
    pub header_y: f32,
    pub header_h: f32,
    /// The band the command's rows sit on: its top and height.
    pub band_y: f32,
    pub band_h: f32,
    /// The command's rows; the end column is beside the first, or (`below`,
    /// a narrow view) on a row of its own under the last.
    pub lines: Vec<Line>,
    pub below: bool,
    pub command: String,
    /// The exit code of a failed or interrupted command, and the duration of
    /// a done one.
    pub code: Option<i32>,
    pub took: Option<String>,
    /// It ended with exit 0 (the green mark); a done block with no status
    /// has none.
    pub ok: bool,
    /// When a running block started, on the phone's clock.
    pub started: Option<std::time::Instant>,
    /// The top of the line a full-screen program's block says it left no
    /// rows with.
    pub note_y: Option<f32>,
}

/// What the end column is made of, left to right.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Part<'a> {
    Selected,
    /// `exit 1` or `^C 130`, in the error colour.
    Code(i32),
    /// The muted `·` between the code and the duration.
    Dot,
    Took(&'a str),
    /// A running block's elapsed time, in the accent (drawn from its start).
    Live,
}

/// What the end column says of exit `code`: `exit 1`, `^C 130` after ⌃C.
pub fn code_label(code: i32) -> String {
    if code == crate::blocks::EXIT_INTERRUPTED {
        format!("^C {code}")
    } else {
        format!("exit {code}")
    }
}

/// The end column's parts and their widths.
fn parts<'a>(
    selected: bool,
    state: State,
    code: Option<i32>,
    took: Option<&'a str>,
    cells: &Cells,
) -> [Option<(Part<'a>, f32)>; 5] {
    let w = |n: usize| n as f32 * cells.width;
    [
        // "Selected" in Geist, at most 0.55 em a letter
        selected.then(|| {
            let em = cells.font_size * SELECTED_SCALE;
            (Part::Selected, SELECTED.len() as f32 * em * 0.55)
        }),
        code.map(|c| (Part::Code(c), w(code_label(c).chars().count()))),
        code.filter(|_| took.is_some()).map(|_| (Part::Dot, w(1))),
        took.map(|t| (Part::Took(t), w(t.chars().count()))),
        (state == State::Running).then(|| (Part::Live, w(LIVE_CELLS))),
    ]
}

impl Placed {
    /// The end column's parts with their left edges and widths, at the right
    /// edge of a view `view_w` points wide.
    pub fn end(&self, cells: &Cells, view_w: f32) -> Vec<(Part<'_>, f32, f32)> {
        let mut x = view_w - PAD_X;
        let mut out = Vec::new();
        let all = parts(
            self.selected,
            self.state,
            self.code,
            self.took.as_deref(),
            cells,
        );
        for (part, w) in all.into_iter().rev().flatten() {
            x -= w;
            out.push((part, x, w));
            x -= PART_GAP;
        }
        out.reverse();
        out
    }

    /// What a screen reader says of the header: the command, then what it
    /// came to.
    pub fn label(&self) -> String {
        let mut said = vec![self.command.clone()];
        if self.selected {
            said.push(SELECTED.to_lowercase());
        }
        if self.state == State::Running {
            said.push("running".into());
        }
        match self.code {
            Some(crate::blocks::EXIT_INTERRUPTED) => said.push("interrupted".into()),
            Some(code) => said.push(format!("failed, exit code {code}")),
            None => {}
        }
        said.extend(self.took.clone());
        if self.note_y.is_some() {
            said.push(FULL_SCREEN.replace(" · ", ", "));
        }
        said.retain(|s| !s.is_empty());
        said.join(", ")
    }

    /// The row the end column is on, from the header's top.
    fn end_line(&self) -> usize {
        if self.below { self.lines.len() } else { 0 }
    }

    /// The command's characters as drawn, each with the cell the shell
    /// echoed it in; None when the prompt rows do not hold the command.
    fn glyphs(&self, pane: &Pane) -> Option<Vec<Glyph>> {
        if !self.header || self.inserted || self.command.is_empty() {
            return None;
        }
        let mut echo: Vec<(char, Cell)> = Vec::new();
        let cols = pane.cols();
        for row in self.row..self.out.min(self.row + ECHO_ROWS).min(pane.total_rows()) {
            let cells = &pane.term.grid()[pane.line(row)];
            for col in 0..cols {
                let c = &cells[Column(col)];
                if !c
                    .flags
                    .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
                {
                    echo.push((c.c, Cell { row, col }));
                }
            }
        }
        // a mark drawn over its base character has no cell of its own
        let typed: Vec<(usize, char)> = self
            .command
            .char_indices()
            .filter(|(_, c)| cells_of(*c) > 0)
            .collect();
        if typed.is_empty() {
            return None;
        }
        let same = |at: usize| {
            echo.get(at..at + typed.len())
                .is_some_and(|e| e.iter().zip(&typed).all(|(e, t)| e.0 == t.1))
        };
        let input = self
            .input
            .map(|i| echo.partition_point(|(_, c)| *c < i))
            .filter(|&at| same(at));
        let at = input.or_else(|| {
            let last = echo.len().checked_sub(typed.len())?;
            (0..=last).rev().find(|&at| same(at))
        })?;
        let mut out = Vec::with_capacity(typed.len());
        for (line, l) in self.lines.iter().enumerate() {
            let mut col = l.col;
            while let Some(&(byte, c)) = typed.get(out.len())
                && byte < l.bytes.end
            {
                let w = cells_of(c);
                out.push(Glyph {
                    byte,
                    cell: echo[at + out.len()].1,
                    line,
                    col,
                    w,
                });
                col += w;
            }
        }
        Some(out)
    }
}

/// One character of a command: where it starts in it, the document cell it
/// was echoed in, and its row and columns in the header.
#[derive(Debug, Clone, Copy)]
struct Glyph {
    byte: usize,
    cell: Cell,
    line: usize,
    col: usize,
    w: usize,
}

fn cells_of(c: char) -> usize {
    char_width(c).unwrap_or(0)
}

/// `command` after the gutter mark in rows `cols` cells wide, every row
/// starting past the mark: broken after a space, or within a word longer
/// than a row; a space at a row's end hangs.
fn wrap(command: &str, cols: usize) -> Vec<Line> {
    let whole = |col| Line {
        bytes: 0..command.len(),
        col,
    };
    let mut lines = vec![whole(LEAD_CELLS)];
    if command.is_ascii() && command.len() + LEAD_CELLS <= cols {
        return lines;
    }
    // the column reached, and the last space passed: the byte after it and
    // the column there
    let mut x = LEAD_CELLS;
    let mut space: Option<(usize, usize)> = None;
    for (i, c) in command.char_indices() {
        let w = cells_of(c);
        if c == ' ' {
            x += 1;
            space = Some((i + 1, x));
            continue;
        }
        while w > 0 && x + w > cols {
            let line = lines.last_mut().expect("one line");
            let (at, from) = space.take().unwrap_or((i, x));
            if at == line.bytes.start {
                break;
            }
            line.bytes.end = at;
            lines.push(Line {
                bytes: at..command.len(),
                col: LEAD_CELLS,
            });
            x = LEAD_CELLS + x - from;
        }
        x += w;
    }
    lines
}

/// The block layout of a pane's primary screen.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Chrome {
    segs: Vec<Seg>,
    pub blocks: Vec<Placed>,
    /// The document's last row's bottom, and the space under it too.
    end: f32,
    foot: f32,
    /// The space above output shorter than the view: its top, its height and
    /// the row under it.
    gap: (f32, f32, usize),
    rows: usize,
    height: f32,
}

impl Chrome {
    /// Row `row`'s top, in points from the document's top.
    pub fn row_y(&self, row: usize) -> f32 {
        if row >= self.rows {
            return self.end + (row - self.rows) as f32 * self.height;
        }
        let i = self.segs.partition_point(|s| s.row <= row) - 1;
        let s = self.segs[i];
        s.y + (row - s.row) as f32 * s.h
    }

    /// How tall row `row` is drawn: a header's rows, 0 for a hidden one.
    pub fn row_h(&self, row: usize) -> f32 {
        if row >= self.rows {
            return self.height;
        }
        self.segs[self.segs.partition_point(|s| s.row <= row) - 1].h
    }

    /// Whether `y` is in the space above output shorter than the view.
    pub fn blank_at(&self, y: f32) -> bool {
        let (top, gap, _) = self.gap;
        y >= top && y < top + gap
    }

    /// The row at `y` points (a block's padding belongs to its nearest row,
    /// the space above short output to the row under it).
    pub fn row_at(&self, y: f32) -> usize {
        if self.blank_at(y) {
            return self.gap.2;
        }
        if y >= self.end {
            return self.rows + ((y - self.end) / self.height).floor() as usize;
        }
        // the last run starting at or above y with rows of a height
        let i = self.segs.partition_point(|s| s.y <= y);
        let Some(s) = self.segs[..i].iter().rev().find(|s| s.h > 0.0) else {
            return 0;
        };
        s.row + (((y - s.y) / s.h).floor().max(0.0) as usize).min(s.n - 1)
    }

    /// A prompt row under a header: not drawn.
    pub fn hidden(&self, row: usize) -> bool {
        if row >= self.rows {
            return false;
        }
        let i = self.segs.partition_point(|s| s.row <= row) - 1;
        self.segs[i].h == 0.0
    }

    /// The last block that begins at or above document row `row`.
    fn block_at(&self, row: usize) -> Option<&Placed> {
        let i = self.blocks.partition_point(|b| b.row <= row);
        self.blocks[..i].last()
    }

    /// The block whose header stands at document row `row`.
    pub fn header_at(&self, row: usize) -> Option<&Placed> {
        self.block_at(row).filter(|b| b.header && b.row == row)
    }

    /// The document's rows: to the last one in use.
    pub fn rows(&self) -> usize {
        self.rows
    }

    /// The document's height.
    pub fn doc_height(&self) -> f32 {
        self.foot
    }

    /// Whether a running block's ring is drawn between `top` and `bottom`
    /// (document points).
    pub fn ring_shows(&self, top: f32, bottom: f32) -> bool {
        let shows = |b: &Placed| b.header_y < bottom && b.header_y + b.header_h > top;
        let last = self.blocks.last();
        last.is_some_and(|b| b.header && b.state == State::Running && shows(b))
    }

    /// The block whose header (its band) is under document point `y`.
    pub fn header_under(&self, y: f32) -> Option<&Placed> {
        let i = self.blocks.partition_point(|b| b.top <= y);
        self.blocks[..i]
            .last()
            .filter(|b| b.header && y < b.band_y + b.band_h)
    }

    /// Where a header draws cell `cell` (its left edge, or `after` it), in
    /// points from the view's left and the document's top: a header wraps to
    /// the view and never scrolls sideways. A cell of the shell's own prompt
    /// is at the command's start, one past the command at its end. None for
    /// a cell that is not under a header.
    pub fn spot(&self, pane: &Pane, cells: &Cells, cell: Cell, after: bool) -> Option<[f32; 2]> {
        let b = self
            .block_at(cell.row)
            .filter(|b| b.header && !b.inserted && cell.row < b.out)?;
        let glyphs = b.glyphs(pane).unwrap_or_default();
        let i = glyphs.partition_point(|g| g.cell <= cell);
        let (line, col) = match glyphs.get(i.saturating_sub(1)) {
            None => (0, LEAD_CELLS),
            Some(g) if i == 0 => (g.line, g.col),
            // past the command
            Some(g) if i == glyphs.len() && cell.col + 1 > g.cell.col + g.w => {
                (g.line, g.col + g.w)
            }
            Some(g) if i == glyphs.len() && cell.row > g.cell.row => (g.line, g.col + g.w),
            Some(g) => (g.line, g.col + if after { g.w } else { 0 }),
        };
        Some([
            PAD_X + col as f32 * cells.width,
            b.header_y + line as f32 * cells.height,
        ])
    }

    /// The cell a header draws at `x` points from the view's left and `y`
    /// from the document's top; None off the headers.
    pub fn cell_at(&self, pane: &Pane, cells: &Cells, x: f32, y: f32) -> Option<Cell> {
        let b = self.header_under(y).filter(|b| y >= b.band_y)?;
        let glyphs = b.glyphs(pane)?;
        // the band's space over and under the rows belongs to the nearest
        let line = ((y - b.header_y) / cells.height).floor().max(0.0) as usize;
        let line = line.min(b.lines.len() - 1);
        let col = ((x - PAD_X) / cells.width).floor().max(0.0) as usize;
        let from = glyphs.partition_point(|g| g.line < line);
        let to = glyphs.partition_point(|g| g.line <= line);
        let i = from + glyphs[from..to].partition_point(|g| g.col <= col);
        let g = glyphs[i.saturating_sub(1).max(from).min(glyphs.len() - 1)];
        let past = col.saturating_sub(g.col);
        Some(if past >= g.w && to == glyphs.len() {
            // right of the command: the cells after it
            Cell {
                row: g.cell.row,
                col: (g.cell.col + past).min(pane.cols().saturating_sub(1)),
            }
        } else {
            g.cell
        })
    }

    /// Output shorter than the view sits at the view's bottom: the space
    /// left goes above the rows from `fresh` on (0: above the document; the
    /// first row of a screen that started afresh: its history stays out of
    /// sight above it).
    fn rest(&mut self, fresh: usize, view_h: f32) {
        let fresh = if fresh < self.rows { fresh } else { 0 };
        let first = self.blocks.partition_point(|b| b.row < fresh);
        let top = match self.blocks.get(first) {
            _ if fresh == 0 => 0.0,
            Some(b) if b.row == fresh => b.top,
            _ => self.row_y(fresh),
        };
        let gap = view_h - (self.foot - top);
        if gap <= 0.0 {
            return;
        }
        let i = self.segs.partition_point(|s| s.row < fresh);
        if let Some(s) = i.checked_sub(1).map(|i| self.segs[i])
            && s.row + s.n > fresh
        {
            // the run of rows parts there
            let n = fresh - s.row;
            self.segs[i - 1].n = n;
            self.segs.insert(
                i,
                Seg {
                    row: fresh,
                    y: s.y + n as f32 * s.h,
                    h: s.h,
                    n: s.n - n,
                },
            );
        }
        for s in &mut self.segs[i..] {
            s.y += gap;
        }
        for b in &mut self.blocks[..first] {
            if b.bottom > top {
                b.bottom += gap;
            }
        }
        for b in &mut self.blocks[first..] {
            b.top += gap;
            b.bottom += gap;
            b.header_y += gap;
            b.band_y += gap;
            if let Some(n) = &mut b.note_y {
                *n += gap;
            }
            b.hairline &= b.row != fresh;
        }
        self.end += gap;
        self.foot += gap;
        self.gap = (top, gap, fresh);
    }
}

/// The block layout for `pane` in a view `view_w` by `view_h` points; none
/// on the alternate screen or with no blocks (a shell without integration
/// draws as before).
pub fn layout(pane: &Pane, cells: &Cells, [view_w, view_h]: [f32; 2]) -> Option<Chrome> {
    if pane.alt_screen() || pane.marks.list.is_empty() {
        return None;
    }
    let total = crate::render::used_rows(pane);
    let oldest = pane.oldest_abs();
    let doc = |abs: u64| abs.checked_sub(oldest).map(|r| (r as usize).min(total));
    let h = cells.height;
    let mut c = Chrome {
        rows: total,
        height: h,
        ..Chrome::default()
    };
    let mut y = 0.0;
    let mut row = 0usize;
    let raw = |c: &mut Chrome, y: &mut f32, from: usize, to: usize| {
        if to > from {
            if *y == 0.0 {
                // rows before any block: the plain output's inset
                *y = cells.pad;
            }
            c.segs.push(Seg {
                row: from,
                y: *y,
                h,
                n: to - from,
            });
            *y += (to - from) as f32 * h;
        }
    };
    let list = &pane.marks.list;
    for (i, b) in list.iter().enumerate() {
        let Some(p) = doc(b.prompt) else { continue };
        if p < row || p >= total {
            continue;
        }
        // where the next block starts bounds this one's rows
        let next = list
            .range(i + 1..)
            .find_map(|n| doc(n.prompt))
            .unwrap_or(total)
            .max(p);
        raw(&mut c, &mut y, row, p);
        let top = y;
        let output = b.output.and_then(doc).filter(|_| b.state != State::Prompt);
        let open = output.is_none() && i + 1 == list.len();
        let hairline = !open && (!c.blocks.is_empty() || p > 0);
        if hairline {
            y += 1.0;
        }
        let Some(o) = output else {
            let header_y = y;
            if open {
                // the open prompt at the end: the command line under the
                // view is the input, so its rows (to the one input starts
                // on) are not drawn; what a program printed under it shows
                let to = b
                    .input
                    .and_then(|(abs, _)| doc(abs))
                    .map_or(p + 1, |r| r + 1)
                    .clamp(p, next);
                if to > p {
                    c.segs.push(Seg {
                        row: p,
                        y,
                        h: 0.0,
                        n: to - p,
                    });
                }
                raw(&mut c, &mut y, to, next);
            } else {
                // a prompt left behind (an empty Enter), as it is
                y += PAD_TOP;
                raw(&mut c, &mut y, p, next);
                y += PAD_BOTTOM;
            }
            c.blocks.push(Placed {
                id: b.id,
                state: b.state,
                selected: false,
                hairline,
                top,
                bottom: y,
                row: p,
                out: p,
                input: None,
                header: false,
                inserted: false,
                header_y,
                header_h: 0.0,
                band_y: header_y,
                band_h: 0.0,
                lines: Vec::new(),
                below: false,
                command: String::new(),
                code: None,
                took: None,
                ok: false,
                started: None,
                note_y: None,
            });
            row = next;
            continue;
        };
        y += PAD_TOP;
        // output on the prompt's own row: the header goes above that row
        let inserted = o <= p;
        let o = if inserted {
            p
        } else {
            o.clamp(p + 1, next.max(p + 1)).min(total)
        };
        let end = match b.state {
            State::Done => b.end.and_then(doc).unwrap_or(next),
            _ => next,
        }
        .clamp(o, next.max(o));
        let code = b.exit.filter(|_| b.failed() || b.interrupted());
        let took = b.took();
        let end_w: f32 = parts(b.selected, b.state, code, took.as_deref(), cells)
            .iter()
            .flatten()
            .map(|(_, w)| w + PART_GAP)
            .sum::<f32>()
            - PART_GAP;
        let fits = |w: f32| ((w / cells.width + 0.001).floor().max(1.0)) as usize;
        let avail = view_w - 2.0 * PAD_X;
        let beside = fits(avail - end_w - END_GAP);
        let below = beside < MIN_COMMAND;
        let lines = wrap(&b.command, if below { fits(avail) } else { beside });
        let header_h = (lines.len() + usize::from(below)) as f32 * h;
        let band_h = (header_h + 2.0 * BAND_PAD_MIN).max(BAND_MIN);
        let band_y = y;
        // the prompt row's run is the whole band: a tap on it is the header
        if !inserted {
            c.segs.push(Seg {
                row: p,
                y,
                h: band_h,
                n: 1,
            });
        }
        let header_y = y + (band_h - header_h) / 2.0;
        y += band_h;
        if o > p + 1 {
            c.segs.push(Seg {
                row: p + 1,
                y,
                h: 0.0,
                n: o - p - 1,
            });
        }
        raw(&mut c, &mut y, o, end);
        // a full-screen program that left no rows: one line says so
        let note_y = (b.full && b.state == State::Done && end <= o).then(|| {
            let at = y;
            y += h;
            at
        });
        y += PAD_BOTTOM;
        c.blocks.push(Placed {
            id: b.id,
            state: b.state,
            selected: b.selected,
            hairline,
            top,
            bottom: y,
            row: p,
            out: o,
            input: b
                .input
                .and_then(|(abs, col)| doc(abs).map(|row| Cell { row, col })),
            header: true,
            inserted,
            header_y,
            header_h,
            band_y,
            band_h,
            lines,
            below,
            command: b.command.clone(),
            code,
            took,
            ok: b.state == State::Done && b.exit == Some(0),
            started: b.started.filter(|_| b.state == State::Running),
            note_y,
        });
        row = end;
    }
    let tail = row < total;
    raw(&mut c, &mut y, row, total);
    c.end = y;
    c.foot = if tail { y + cells.pad } else { y };
    c.rest(pane.fresh_row(), view_h);
    Some(c)
}

/// The derived block colours of a palette.
pub struct Ink {
    pub hairline: Color,
    pub lift: Color,
    pub band: Color,
    pub selected_band: Color,
    pub wash: Color,
}

pub fn ink(pal: &Palette) -> Ink {
    Ink {
        hairline: pal.dim.with_alpha(HAIRLINE),
        lift: pal.bg.mix(pal.fg, LIFT),
        band: pal.bg.mix(pal.fg, BAND),
        selected_band: pal.bg.mix(pal.fg, SELECTED_BAND),
        wash: pal.error.with_alpha(WASH),
    }
}

/// Grounds behind the blocks in view: the selected lift or the error wash,
/// the hairlines, the command bands (full width, under the text).
pub fn draw_grounds(
    chrome: &Chrome,
    pal: &Palette,
    scroll_y: f32,
    view_w: f32,
    view_h: f32,
    scene: &mut Scene,
) {
    let ink = ink(pal);
    let layer = scene.layer(0);
    for b in chrome
        .blocks
        .iter()
        .filter(|b| b.bottom > scroll_y && b.top < scroll_y + view_h)
    {
        let (top, bottom) = (b.top - scroll_y, b.bottom - scroll_y);
        if b.selected {
            layer.rect([0.0, top], [view_w, bottom - top], ink.lift, 0.0);
        } else if b.code.is_some() {
            layer.rect([0.0, top], [view_w, bottom - top], ink.wash, 0.0);
        }
        if b.hairline {
            layer.rect([0.0, top], [view_w, 1.0], ink.hairline, 0.0);
        }
        if b.header {
            let band = if b.selected {
                ink.selected_band
            } else {
                ink.band
            };
            layer.rect([0.0, b.band_y - scroll_y], [view_w, b.band_h], band, 0.0);
        }
    }
}

/// The line a full-screen program's block says it left no rows with, for
/// the blocks in view.
pub fn draw_notes(
    chrome: &Chrome,
    pal: &Palette,
    engine: &mut TextEngine,
    cells: &Cells,
    scroll_y: f32,
    view_h: f32,
    scene: &mut Scene,
) {
    for y in chrome
        .blocks
        .iter()
        .filter_map(|b| b.note_y.map(|y| y - scroll_y))
        .filter(|y| *y + cells.height > 0.0 && *y < view_h)
    {
        let buf = shaped_text(
            engine,
            &[(FULL_SCREEN, pal.dim)],
            cells.font_size,
            cells.height,
            mono_family(),
            400,
        );
        scene.layer(0).text(buf, PAD_X, y, pal.dim);
    }
}

fn shaped_text(
    engine: &mut TextEngine,
    runs: &[(&str, Color)],
    size: f32,
    line: f32,
    family: &'static str,
    weight: u16,
) -> std::sync::Arc<Buffer> {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    11u8.hash(&mut h); // cache-key namespace: block headers
    (size.to_bits(), line.to_bits(), family, weight).hash(&mut h);
    for (t, c) in runs {
        t.hash(&mut h);
        for v in [c.r, c.g, c.b, c.a] {
            v.to_bits().hash(&mut h);
        }
    }
    engine.shaped(h.finish(), |fs| {
        let mut buf = Buffer::new(fs, Metrics::new(size, line));
        buf.set_size(fs, None, Some(line));
        let base = Attrs::new()
            .family(Family::Name(family))
            .weight(Weight(weight));
        let rich: Vec<(&str, Attrs)> = runs
            .iter()
            .map(|(t, c)| (*t, base.clone().color(text_color(*c))))
            .collect();
        buf.set_rich_text(fs, rich, &base, Shaping::Advanced, None);
        buf
    })
}

/// The gutter mark a header's first row starts with: `❯` green after exit
/// 0, dim with no status; None where geometry draws it (the ✕ after a
/// failure or ⌃C, the ring while it runs).
fn lead_ink(b: &Placed, pal: &Palette) -> Option<Color> {
    if b.code.is_some() || b.state == State::Running {
        None
    } else if b.ok {
        Some(pal.success)
    } else {
        Some(pal.dim)
    }
}

/// The text of a header's row `line`: the gutter (its `❯`, or the room a
/// drawn mark takes), then the command in the text colour, or (`marked`,
/// by byte) in a mark's ink.
fn line_runs<'a>(
    b: &'a Placed,
    line: usize,
    pal: &Palette,
    marked: &[(usize, Color)],
) -> Vec<(&'a str, Color)> {
    let l = &b.lines[line];
    let mut runs = Vec::new();
    match lead_ink(b, pal) {
        Some(ink) if line == 0 => runs.push((LEAD, ink)),
        _ => runs.push(("  ", pal.fg)),
    }
    let plain = command_runs(b, pal);
    let mut from = l.bytes.start;
    let on_line = |m: &&(usize, Color)| l.bytes.contains(&m.0);
    for &(at, ink) in marked.iter().filter(on_line) {
        let next = b.command[at..].chars().next().map_or(0, char::len_utf8);
        plain(&mut runs, from, at);
        runs.push((&b.command[at..at + next], ink));
        from = at + next;
    }
    plain(&mut runs, from, l.bytes.end);
    runs
}

/// The command's bytes `from..to` unmarked: the program (its first word)
/// in the accent, as the desktop's header draws it, the rest in the text
/// colour.
fn command_runs<'a>(
    b: &'a Placed,
    pal: &Palette,
) -> impl Fn(&mut Vec<(&'a str, Color)>, usize, usize) {
    let program = b.command.find(' ').unwrap_or(b.command.len());
    let (accent, fg) = (pal.accent, pal.fg);
    move |runs, from, to| {
        let split = program.clamp(from, to.max(from));
        if from < split {
            runs.push((&b.command[from..split], accent));
        }
        if split < to {
            runs.push((&b.command[split..to], fg));
        }
    }
}

/// `runs` as pieces, each with the column it starts at: a wide character, or
/// one the terminal font lacks (`alone`), is a piece of its own, so a glyph
/// from a fallback font never shifts the text after it off its cells.
fn pieces<'a>(
    runs: &[(&'a str, Color)],
    mut alone: impl FnMut(char) -> bool,
) -> Vec<(usize, Vec<(&'a str, Color)>)> {
    let mut out = vec![(0, Vec::new())];
    let (mut col, mut closed) = (0, false);
    for &(text, color) in runs {
        let mut from = 0;
        for (i, c) in text.char_indices() {
            let w = cells_of(c);
            if w == 0 {
                // a mark stays with the character it is drawn over
                continue;
            }
            let own = w > 1 || alone(c);
            if own || closed {
                if from < i {
                    out.last_mut()
                        .expect("one piece")
                        .1
                        .push((&text[from..i], color));
                }
                out.push((col, Vec::new()));
                from = i;
            }
            closed = own;
            col += w;
        }
        if from < text.len() {
            out.last_mut()
                .expect("one piece")
                .1
                .push((&text[from..], color));
        }
    }
    out.retain(|(_, runs)| !runs.is_empty());
    out
}

/// A header: the command's rows with find's and the selection's marks, and
/// the end column. `turn`: how far round a running block's ring is (0..1).
#[allow(clippy::too_many_arguments)]
pub fn draw_header(
    b: &Placed,
    pane: &Pane,
    pal: &Palette,
    engine: &mut TextEngine,
    cells: &Cells,
    marks: &Marked<'_>,
    scroll_y: f32,
    view_w: f32,
    turn: f32,
    scene: &mut Scene,
) {
    let y = b.header_y - scroll_y;
    let h = cells.height;
    let size = cells.font_size;
    // what is found or selected in the command, where the header draws it
    let mut inks = Vec::new();
    if marks.any() {
        // each as runs (row, first column, columns, colour): a translucent
        // ground has no seams between its characters
        let mut runs: [Vec<(usize, usize, usize, Color)>; 2] = Default::default();
        for g in b.glyphs(pane).unwrap_or_default() {
            for (runs, ground) in runs.iter_mut().zip(marks.grounds(pane, pal, g.cell)) {
                let Some(ground) = ground else { continue };
                match runs.last_mut() {
                    Some((line, col, n, c))
                        if *line == g.line && *col + *n == g.col && *c == ground =>
                    {
                        *n += g.w
                    }
                    _ => runs.push((g.line, g.col, g.w, ground)),
                }
            }
            if let Some(ink) = marks.ink(pane, pal, g.cell) {
                inks.push((g.byte, ink));
            }
        }
        for (line, col, n, ground) in runs.into_iter().flatten() {
            let at = [PAD_X + col as f32 * cells.width, y + line as f32 * h];
            let size = [n as f32 * cells.width, h];
            scene.layer(0).rect(at, size, ground, 0.0);
        }
    }
    for line in 0..b.lines.len() {
        let runs = line_runs(b, line, pal, &inks);
        let alone = |c: char| !c.is_ascii() && !engine.family_covers(mono_family(), c);
        for (col, runs) in pieces(&runs, alone) {
            let buf = shaped_text(engine, &runs, size, h, mono_family(), 500);
            let x = PAD_X + col as f32 * cells.width;
            scene.layer(0).text(buf, x, y + line as f32 * h, pal.fg);
        }
    }
    // the gutter mark drawn as geometry, so every font draws it, in the
    // first cell: the ring while it runs, the ✕ after a failure or ⌃C
    let k = size * MARK / 14.0;
    let (cx, mid) = (PAD_X + cells.width / 2.0, y + h / 2.0);
    let layer = scene.layer(0);
    if b.state == State::Running {
        // three quarters round
        let r = 5.0 * k;
        let steps = 24;
        let at = |i: usize| {
            let a = (i as f32 / steps as f32 * 1.5 - 0.5 + turn * 2.0) * std::f32::consts::PI;
            [cx + r * a.cos(), mid + r * a.sin()]
        };
        for i in 0..steps {
            layer.line(at(i), at(i + 1), 1.2 * k, pal.accent);
        }
    } else if b.code.is_some() {
        let d = 3.5 * k;
        let stroke = 1.2 * k;
        layer.line([cx - d, mid - d], [cx + d, mid + d], stroke, pal.error);
        layer.line([cx - d, mid + d], [cx + d, mid - d], stroke, pal.error);
    }
    let y = y + b.end_line() as f32 * h;
    for (part, x, w) in b.end(cells, view_w) {
        let layer = scene.layer(0);
        let (text, color) = match part {
            Part::Selected => {
                let size = size * SELECTED_SCALE;
                let buf = shaped_text(engine, &[(SELECTED, pal.accent)], size, h, FONT_SANS, 500);
                layer.text(buf, x, y, pal.accent);
                continue;
            }
            Part::Code(c) => (code_label(c), pal.error),
            Part::Dot => ("·".to_string(), pal.dim),
            Part::Took(t) => (t.to_string(), pal.dim),
            Part::Live => {
                // its room is the widest time it shows: the text keeps to
                // the right edge
                let Some(at) = b.started else { continue };
                let text = crate::blocks::format_duration(at.elapsed());
                let x = x + w - text.chars().count() as f32 * cells.width;
                let buf = shaped_text(engine, &[(&text, pal.accent)], size, h, mono_family(), 400);
                layer.text(buf, x, y, pal.accent);
                continue;
            }
        };
        let buf = shaped_text(engine, &[(&text, color)], size, h, mono_family(), 400);
        layer.text(buf, x, y, color);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::render::{Fold, PAD_Y};

    fn cells() -> Cells {
        Cells {
            font_size: 12.5,
            width: 7.5,
            height: 18.0,
            pad: PAD_Y,
            fold: Fold::NONE,
            chrome: None,
        }
    }

    /// A view short enough that every document here is taller.
    const SHORT: [f32; 2] = [390.0, 40.0];

    /// One done command.
    fn ran(p: &mut Pane, prompt: &str, command: &str, out: &str, exit: i32) {
        let url: String = command.bytes().map(|b| format!("%{b:02X}")).collect();
        p.feed(
            format!(
                "\x1b]133;A\x07{prompt}\x1b]133;B\x07{command}\r\n\x1b]133;C;cmdline_url={url}\x07{out}\x1b]133;D;{exit}\x07"
            )
            .as_bytes(),
        );
    }

    /// The screen's eight blocks, fed as a shell with Rift's hooks sends
    /// them; `select` picks the fifth.
    pub(crate) fn fed(blocks: usize, select: bool) -> Pane {
        let mut p = Pane::new(60, 30);
        let cmds = [
            ("echo ok", "ok", 0),
            ("ls", "Cargo.toml  src/  tests/", 0),
            ("git pull", "Already up to date.", 0),
            ("cargo biuld", "error: no such command: `biuld`", 1),
            ("git status", "On branch main · nothing to commit", 0),
            ("rg TODO", "src/auth.rs:42: // TODO: rotate key", 0),
            ("sleep 40", "^C", 130),
        ];
        for i in 0..blocks {
            let (c, out, exit) = cmds[i % cmds.len()];
            let url = c.replace(' ', "%20");
            p.feed(
                format!(
                    "\x1b]133;A\x07~/code/project1 % \x1b]133;B\x07{c}\r\n\x1b]133;C;cmdline_url={url}\x07{out}\r\n\x1b]133;D;{exit}\x07"
                )
                .as_bytes(),
            );
        }
        p.feed(b"\x1b]133;A\x07~/code/project1 % \x1b]133;B\x07cargo test\r\n\x1b]133;C;cmdline_url=cargo%20test\x07Running unittests src/lib.rs...\r\n");
        if select {
            let id = p.marks.list[4.min(p.marks.list.len() - 1)].id;
            p.marks.toggle(id);
        }
        p
    }

    fn kinds(b: &Placed) -> Vec<Part<'_>> {
        b.end(&cells(), 390.0).into_iter().map(|p| p.0).collect()
    }

    #[test]
    fn every_state_ends_its_header_as_on_the_board() {
        let p = fed(7, true);
        let c = layout(&p, &cells(), SHORT).expect("blocks");
        assert_eq!(c.blocks.len(), 8);
        let b = &c.blocks;
        let took = |i: usize| Part::Took(b[i].took.as_deref().unwrap());
        // a success: its duration alone; failed: `exit 1 · ` first
        assert_eq!(kinds(&b[0]), [took(0)]);
        assert_eq!(kinds(&b[3]), [Part::Code(1), Part::Dot, took(3)]);
        // selected; interrupted (`^C 130 · `); running (its elapsed time)
        assert_eq!(kinds(&b[4]), [Part::Selected, took(4)]);
        assert_eq!(kinds(&b[6]), [Part::Code(130), Part::Dot, took(6)]);
        assert_eq!(kinds(&b[7]), [Part::Live]);
        assert_eq!(code_label(1), "exit 1");
        assert_eq!(code_label(130), "^C 130");
        // the gutter: green ❯ after exit 0; the ✕ and the ring are drawn
        let pal = Palette::default();
        assert_eq!(lead_ink(&b[0], &pal), Some(pal.success));
        assert_eq!(lead_ink(&b[3], &pal), None);
        assert_eq!(lead_ink(&b[6], &pal), None);
        assert_eq!(lead_ink(&b[7], &pal), None);
        // its ring turns only while it is in view
        let (top, under) = (b[7].header_y, b[7].header_y + b[7].header_h);
        assert!(c.ring_shows(top - 5.0, under + 5.0));
        assert!(!c.ring_shows(0.0, top), "scrolled above it");
        assert!(!c.ring_shows(under, under + 50.0), "scrolled past it");
        assert!(!b[0].hairline && b[1].hairline, "a hairline between blocks");
        // the column ends 12 pt from the right, its parts 6 pt apart
        let end = b[3].end(&cells(), 390.0);
        let (_, x, w) = *end.last().unwrap();
        assert_eq!(x + w, 390.0 - 12.0);
        assert_eq!(end[1].1 - (end[0].1 + end[0].2), PART_GAP);
        // the shell's prompt is not drawn: the header stands for its rows
        for b in b {
            assert!(b.header && !c.hidden(b.row));
            assert!(p.row_text(b.row).contains("% "));
        }
    }

    #[test]
    fn every_command_has_a_band_and_a_failed_or_interrupted_one_the_wash() {
        let pal = Palette::default();
        let rects = |select: bool| {
            let p = fed(7, select);
            let c = layout(&p, &cells(), SHORT).unwrap();
            let mut scene = Scene::default();
            draw_grounds(&c, &pal, 0.0, 390.0, 5000.0, &mut scene);
            let quads = &scene.layer(0).quads;
            (
                quads.iter().filter(|q| q.size[1] == 1.0).count(),
                quads.iter().filter(|q| q.size[1] == BAND_MIN).count(),
                quads.iter().filter(|q| q.size[1] > BAND_MIN).count(),
            )
        };
        // seven hairlines, eight bands; `cargo biuld` failed and `sleep 40`
        // was interrupted: the wash behind both
        assert_eq!(rects(false), (7, 8, 2));
        assert_eq!(rects(true), (7, 8, 3), "the selected one's lift");
        let i = ink(&pal);
        assert_eq!(i.band, pal.bg.mix(pal.fg, 0.07));
        assert_eq!(i.wash, pal.error.with_alpha(0.10));
    }

    #[test]
    fn a_header_is_its_mark_the_program_in_the_accent_and_the_rest() {
        let pal = Palette::default();
        let p = fed(1, false);
        let c = layout(&p, &cells(), SHORT).unwrap();
        assert_eq!(
            line_runs(&c.blocks[0], 0, &pal, &[]),
            [("❯ ", pal.success), ("echo", pal.accent), (" ok", pal.fg)]
        );
        // a mark's ink on one character of it
        assert_eq!(
            line_runs(&c.blocks[0], 0, &pal, &[(5, pal.error)]),
            [
                ("❯ ", pal.success),
                ("echo", pal.accent),
                (" ", pal.fg),
                ("o", pal.error),
                ("k", pal.fg)
            ]
        );
    }

    #[test]
    fn the_open_prompt_at_the_end_is_not_drawn() {
        let mut p = fed(2, false);
        p.feed(b"\r\n\x1b]133;D;0\x07\x1b]133;A\x07~/code/project1 % ");
        let c = layout(&p, &cells(), SHORT).unwrap();
        let last = c.blocks.last().unwrap();
        assert_eq!(last.state, State::Prompt);
        assert!(!last.header && !last.hairline);
        assert!(c.hidden(last.row), "its rows are not drawn");
        assert_eq!(last.bottom, last.top, "and take no room");
        assert_eq!(c.doc_height(), c.blocks[c.blocks.len() - 2].bottom);
    }

    #[test]
    fn a_full_screen_programs_block_says_it_left_no_rows() {
        let mut p = Pane::new(60, 30);
        p.feed(b"\x1b]133;A\x07$ \x1b]133;B\x07claude\r\n\x1b]133;C;cmdline_url=claude\x07\x1b[?1049hTUI\x1b[?1049l\x1b]133;D;0\x07");
        // a plain command with no output says nothing
        ran(&mut p, "$ ", "true", "", 0);
        let c = layout(&p, &cells(), SHORT).unwrap();
        let b = &c.blocks;
        assert!(b[0].note_y.is_some(), "claude: full screen, no rows");
        assert!(b[1].note_y.is_none());
        // the line sits under the band, the block's padding under it
        let n = b[0].note_y.unwrap();
        assert_eq!(n, b[0].band_y + b[0].band_h);
        assert_eq!(b[0].bottom, n + cells().height + PAD_BOTTOM);
        assert!(b[0].label().ends_with("full screen, no output kept"));
    }

    #[test]
    fn a_fallback_fonts_glyph_never_shifts_the_command_after_it() {
        let (a, b) = (
            Color::hex("#111111").unwrap(),
            Color::hex("#222222").unwrap(),
        );
        // wide characters and one the font lacks (here ✓) stand alone, a
        // combining mark stays on its letter, a mark's ink splits no piece
        let runs = [("❯ ", a), ("ab漢字 e\u{301}", b), ("f", a), ("✓g", b)];
        assert_eq!(
            pieces(&runs, |c| c == '✓'),
            [
                (0, vec![("❯ ", a), ("ab", b)]),
                (4, vec![("漢", b)]),
                (6, vec![("字", b)]),
                (8, vec![(" e\u{301}", b), ("f", a)]),
                (11, vec![("✓", b)]),
                (12, vec![("g", b)]),
            ]
        );
        assert!(pieces(&[], |_| false).is_empty());
    }

    #[test]
    fn a_header_says_its_command_and_what_it_came_to() {
        let p = fed(7, true);
        let c = layout(&p, &cells(), SHORT).unwrap();
        let took = |i: usize| c.blocks[i].took.clone().unwrap();
        let said = |i: usize| c.blocks[i].label();
        assert_eq!(said(0), format!("echo ok, {}", took(0)));
        assert_eq!(
            said(3),
            format!("cargo biuld, failed, exit code 1, {}", took(3))
        );
        assert_eq!(said(4), format!("git status, selected, {}", took(4)));
        assert_eq!(said(6), format!("sleep 40, interrupted, {}", took(6)));
        assert_eq!(said(7), "cargo test, running");
    }

    #[test]
    fn rows_map_to_points_and_back_through_the_blocks() {
        let p = fed(20, false);
        let c = layout(&p, &cells(), SHORT).unwrap();
        let mut last = -1.0;
        for r in 0..c.rows() {
            let y = c.row_y(r);
            assert!(y >= last, "row {r} at {y} above {last}");
            last = y;
            if !c.hidden(r) {
                assert_eq!(c.row_at(y + 1.0), r, "row {r}");
            }
        }
        // the first block starts the document, 4 pt over its band, the
        // command's row in the band's middle
        assert_eq!(c.blocks[0].top, 0.0);
        assert_eq!(c.blocks[0].band_y, 4.0);
        assert_eq!(c.blocks[0].header_y, 4.0 + 5.0);
        // a block: hairline, 4 pt, the 28 pt band, output right under it, 12 pt
        let b = &c.blocks[1];
        assert_eq!(b.band_y - b.top, 1.0 + 4.0);
        assert_eq!(b.band_h, 28.0);
        assert_eq!(c.row_y(b.out) - b.band_y, 28.0);
        assert_eq!(b.bottom - b.top, 1.0 + 4.0 + 28.0 + 18.0 + 12.0);
        assert_eq!(c.header_under(b.band_y + 1.0).map(|h| h.id), Some(b.id));
        assert_eq!(c.header_under(b.header_y + 2.0).map(|h| h.id), Some(b.id));
        assert!(c.header_under(c.row_y(b.out) + 1.0).is_none());
        // the document ends with its last block
        assert_eq!(c.doc_height(), c.blocks.last().unwrap().bottom);
    }

    #[test]
    fn a_long_command_wraps_whole_beside_the_end_column() {
        let long = "cargo build --release --workspace --all-targets --features abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyz";
        let wide_chars = "echo 漢字漢字漢字漢字漢字漢字漢字漢字漢字漢字漢字漢字 done";
        for command in [long, wide_chars, "x", "a  b", &"y".repeat(200)] {
            for font in [6.6, 11.0, 12.5, 22.0] {
                let cs = Cells {
                    font_size: font,
                    width: font * 0.6,
                    height: (font * 1.4).round(),
                    ..cells()
                };
                let mut p = Pane::new(60, 30);
                ran(&mut p, "$ ", command, "out\r\n", 101);
                let id = p.marks.list[0].id;
                p.marks.toggle(id);
                let c = layout(&p, &cs, SHORT).unwrap();
                let b = &c.blocks[0];
                // nothing is cut: the rows hold every character, in order
                let shown: String = b.lines.iter().map(|l| &command[l.bytes.clone()]).collect();
                assert_eq!(shown, command, "{font}");
                let rows = b.lines.len() + usize::from(b.below);
                assert_eq!(b.header_h, rows as f32 * cs.height);
                // the band holds the rows, 4 pt or more over and under them
                assert!(b.band_h >= BAND_MIN && b.band_h >= b.header_h + 8.0);
                assert!(b.header_y >= b.band_y + 4.0);
                assert!(b.header_y + b.header_h <= b.band_y + b.band_h - 4.0 + 0.01);
                assert_eq!(c.row_y(b.out), b.band_y + b.band_h);
                // and none is drawn under the end column, nor past the inset
                let end = b.end(&cs, 390.0)[0].1;
                let limit = if b.below {
                    390.0 - PAD_X
                } else {
                    end - END_GAP
                };
                for l in &b.lines {
                    let text = command[l.bytes.clone()].trim_end();
                    let w: usize = l.col + text.chars().map(cells_of).sum::<usize>();
                    let right = PAD_X + w as f32 * cs.width;
                    assert!(
                        right <= limit + 0.1,
                        "{text:?} at {font}: {right} > {limit}"
                    );
                }
            }
        }
        // broken after a space where there is one
        let words: Vec<_> = wrap("aaaa bbbb cccc", 8)
            .into_iter()
            .map(|l| (l.bytes, l.col))
            .collect();
        // every row starts past the gutter mark
        assert_eq!(words, [(0..5, 2), (5..10, 2), (10..14, 2)]);
    }

    #[test]
    fn a_header_maps_its_command_to_the_cells_the_shell_echoed() {
        let command = "git commit -m 'a long message that wraps' --no-edit https://example.com/x";
        // 30 columns: the echo after the prompt wraps over several rows; the
        // marks with the shell's 133;B, and without it (the desktop's list)
        for listed in [false, true] {
            let mut p = Pane::new(30, 30);
            ran(&mut p, "~/code/project1 % ", command, "done\r\n", 0);
            if listed {
                p.marks.list[0].input = None;
            }
            let cs = cells();
            let c = layout(&p, &cs, SHORT).unwrap();
            let b = &c.blocks[0];
            assert!(b.lines.len() > 1 && b.out > 2);
            let glyphs = b.glyphs(&p).expect("the echo");
            assert_eq!(glyphs.len(), command.len());
            for g in &glyphs {
                let grid = &p.term.grid()[p.line(g.cell.row)][Column(g.cell.col)];
                assert_eq!(command[g.byte..].chars().next(), Some(grid.c));
                let [x, y] = c.spot(&p, &cs, g.cell, false).unwrap();
                assert_eq!(x, PAD_X + g.col as f32 * cs.width);
                assert_eq!(y, b.header_y + g.line as f32 * cs.height);
                assert_eq!(c.cell_at(&p, &cs, x + 1.0, y + 1.0), Some(g.cell));
            }
            // the prompt's cells are at the command's start, the mark its first
            let first = c.spot(&p, &cs, glyphs[0].cell, false);
            assert_eq!(c.spot(&p, &cs, Cell { row: 0, col: 3 }, false), first);
            let at = c.cell_at(&p, &cs, PAD_X, b.header_y + 1.0);
            assert_eq!(at, Some(glyphs[0].cell));
            // a word held in the header is that word, a link in it opens
            let on = |word: &str| {
                let g = glyphs[command.find(word).unwrap() + 9];
                let (x, y) = (g.col as f32 * cs.width + PAD_X, g.line as f32 * cs.height);
                c.cell_at(&p, &cs, x + 1.0, b.header_y + y + 1.0).unwrap()
            };
            let link = on("https://example.com/x");
            if p.row_text(link.row).contains("https://example.com/x") {
                let url = p.link_at(link);
                assert_eq!(url.as_deref(), Some("https://example.com/x"));
            }
            let mut q = p;
            q.select_word(glyphs[5].cell).unwrap();
            assert_eq!(q.selected_text().as_deref(), Some("commit"));
        }
    }

    #[test]
    fn the_alternate_screen_and_a_plain_shell_draw_no_blocks() {
        let mut p = fed(3, false);
        assert!(layout(&p, &cells(), SHORT).is_some());
        p.feed(b"\x1b[?1049h\x1b[Hvim");
        assert!(layout(&p, &cells(), SHORT).is_none());
        let mut plain = Pane::new(40, 10);
        plain.feed(b"$ ls\r\nfile\r\n$ ");
        assert!(layout(&plain, &cells(), SHORT).is_none());
    }

    #[test]
    fn a_block_whose_output_starts_on_its_prompt_row_puts_its_header_above_it() {
        // the desktop split a command from its echo (a background block,
        // not listed): the listed block's prompt and output share a row
        let mut p = Pane::new(40, 10);
        p.feed_repaint(b"~ % ls\r\na  b\r\n~ % \x1b]6974;1;1,1,2,0,3,d,ls;2,,,,0,p,\x1b\\");
        let c = layout(&p, &cells(), SHORT).unwrap();
        let b = c.header_at(1).unwrap();
        assert!(b.inserted);
        // the output row shows, under the header; the echo above stays raw
        assert!(!c.hidden(1) && !c.hidden(0));
        assert!(c.row_y(1) >= b.header_y + b.header_h);
        assert!(c.row_y(0) < b.top);
        assert_eq!(c.row_at(c.row_y(1) + 1.0), 1);
        // a prompt with a row of its own is replaced by its header
        let q = fed(1, false);
        let c = layout(&q, &cells(), SHORT).unwrap();
        assert!(!c.blocks[0].inserted);
        assert!(c.hidden(0) || c.header_at(0).is_some());
    }

    #[test]
    fn the_hairline_is_the_dim_colour_at_28_percent() {
        for dim in ["#9b9b9b", "#52525b"] {
            let dim = Color::hex(dim).unwrap();
            let pal = Palette {
                dim,
                ..Palette::default()
            };
            assert_eq!(ink(&pal).hairline, dim.with_alpha(0.28));
        }
    }

    #[test]
    fn a_fresh_streams_pane_keeps_the_selected_blocks() {
        let selected = |p: &Pane| {
            p.marks
                .list
                .iter()
                .enumerate()
                .filter(|(_, b)| b.selected)
                .map(|(i, _)| i)
                .collect::<Vec<_>>()
        };
        // the fifth (git status) selected; the new pane is built anew
        let old = fed(7, true);
        let mut new = fed(7, false);
        new.marks.carry_selection(&old.marks);
        assert_eq!(selected(&new), vec![4]);
        // `echo ok` ran twice: the older one stays the one selected
        let mut old = fed(8, false);
        let id = old.marks.list[0].id;
        old.marks.toggle(id);
        let mut new = fed(8, false);
        new.marks.carry_selection(&old.marks);
        assert_eq!(selected(&new), vec![0]);
        // nothing selected: nothing changes
        let mut new = fed(8, false);
        new.marks.carry_selection(&fed(8, false).marks);
        assert!(selected(&new).is_empty());
    }
}
