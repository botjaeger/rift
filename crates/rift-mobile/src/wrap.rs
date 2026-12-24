//! The primary screen wrapped to the phone's width as it is drawn. The grid
//! keeps the computer's columns (its bytes, sizes, digest, selection and
//! find count in them); only the drawn rows differ.
//!
//! A logical line (grid rows chained by WRAPLINE) is wrapped again as a
//! whole, so a line the computer wrapped has no ragged rows here. One grid
//! row can take several drawn rows, and one drawn row can hold cells of
//! several grid rows. A drawn row breaks after a space, the spaces at the
//! break hang; a longer word breaks inside, never within a wide character.
//! Blank cells at a line's end take no rows of their own. A line of one
//! repeated rule character is cut to the width.
//!
//! A block whose long lines do not wrap ([`Wrap::add`]'s `flat`) has one drawn
//! row for each logical line, as wide as its widest one; chrome.rs moves them
//! sideways.
//!
//! [`Wrap`] keeps the cell each drawn row starts at. Everything else (which
//! cells it shows, where a cell is on it) is counted from there.

use alacritty_terminal::index::Column;
use alacritty_terminal::term::cell::{Cell as GridCell, Flags};

use crate::select::Cell;
use crate::term::Pane;

/// A line of only one of these is a rule: cut to the width, not wrapped.
const RULES: [char; 7] = ['─', '━', '═', '-', '=', '_', '*'];

/// The parts an unwrapped row is drawn in, in columns: the same ones as it
/// moves sideways, so its shaped text is kept.
const PART: usize = 64;

/// Some cells of one grid row on one drawn row.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub row: usize,
    /// The grid's columns.
    pub cols: std::ops::Range<usize>,
    /// The drawn column of the first of them.
    pub at: usize,
}

/// The drawn rows of a pane's primary screen.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Wrap {
    /// The phone's columns.
    cols: usize,
    /// The grid cell (row, column) each drawn row starts at, in order.
    starts: Vec<(u32, u32)>,
    /// The drawn row that holds each grid row's first cell.
    first: Vec<u32>,
    /// The runs of unwrapped rows: the first, one past the last, and their
    /// columns.
    flat: Vec<(usize, usize, usize)>,
}

fn grid_cell(pane: &Pane, at: Cell) -> &GridCell {
    &pane.term.grid()[pane.line(at.row)][Column(at.col)]
}

/// The cells of grid row `row` that take room: not the blank one before a
/// wide character that did not fit.
fn len(pane: &Pane, row: usize) -> usize {
    let cols = pane.cols();
    let last = Cell { row, col: cols - 1 };
    let spacer = grid_cell(pane, last)
        .flags
        .contains(Flags::LEADING_WIDE_CHAR_SPACER);
    cols - usize::from(spacer)
}

/// The cell `n` cells on in the logical line that ends with row `last`
/// (past its last cell it counts on).
fn forward(pane: &Pane, at: Cell, n: usize, last: usize) -> Cell {
    let Cell { mut row, col } = at;
    let mut col = col + n;
    while row < last {
        let l = len(pane, row);
        if col < l {
            break;
        }
        col -= l;
        row += 1;
    }
    Cell { row, col }
}

fn back(pane: &Pane, at: Cell) -> Cell {
    if at.col > 0 {
        return Cell {
            col: at.col - 1,
            ..at
        };
    }
    let row = at.row.saturating_sub(1);
    Cell {
        row,
        col: len(pane, row) - 1,
    }
}

/// A blank a line can break after.
fn space(c: &GridCell) -> bool {
    matches!(c.c, ' ' | '\t' | '\0')
        && !c.flags.contains(Flags::WIDE_CHAR_SPACER)
        && c.zerowidth().is_none()
}

/// The last cell from `from` to `to` (both in it) that `found` takes. Reads a
/// row at a time: a full history is looked through on every output.
fn last_cell(pane: &Pane, from: Cell, to: Cell, found: impl Fn(&GridCell) -> bool) -> Option<Cell> {
    (from.row..=to.row).rev().find_map(|row| {
        let first = if row == from.row { from.col } else { 0 };
        let end = if row == to.row {
            to.col + 1
        } else {
            len(pane, row)
        };
        let cells = &pane.term.grid()[pane.line(row)];
        let col = (first..end).rev().find(|&c| found(&cells[Column(c)]))?;
        Some(Cell { row, col })
    })
}

impl Wrap {
    pub fn new(cols: usize) -> Wrap {
        Wrap {
            // room for a wide character
            cols: cols.max(2),
            ..Wrap::default()
        }
    }

    pub fn cols(&self) -> usize {
        self.cols
    }

    /// Drawn rows so far.
    pub fn len(&self) -> usize {
        self.starts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.starts.is_empty()
    }

    /// The columns drawn row `line` has: the phone's, or for an unwrapped
    /// one those of its run's widest line.
    pub fn cols_of(&self, line: usize) -> usize {
        let i = self.flat.partition_point(|f| f.0 <= line);
        let run = self.flat[..i].last().filter(|f| line < f.1);
        run.map_or(self.cols, |f| f.2)
    }

    /// Wraps grid rows `from..to`, after the ones already here (rows between
    /// are drawn some other way); `flat`: a drawn row for each line, however
    /// long. A line that crosses either end breaks there. Returns the cells
    /// of the widest line, rules aside.
    pub fn add(&mut self, pane: &Pane, from: usize, to: usize, flat: bool) -> usize {
        let run = self.starts.len();
        let (mut widest, mut cols) = (0, self.cols);
        self.first.resize(from, self.starts.len() as u32);
        let cursor = pane.cursor_shown().then(|| Cell {
            row: crate::view::cursor_row(pane),
            col: pane.term.grid().cursor.point.column.0,
        });
        let wraps = |row: usize| {
            let last = Cell {
                row,
                col: pane.cols() - 1,
            };
            grid_cell(pane, last).flags.contains(Flags::WRAPLINE)
        };
        let mut row = from;
        while row < to {
            let mut last = row;
            while last + 1 < to && wraps(last) {
                last += 1;
            }
            let cursor = cursor.filter(|c| (row..=last).contains(&c.row));
            let (text, end) = self.line(pane, row, last, cursor, flat);
            widest = widest.max(text);
            cols = cols.max(end);
            row = last + 1;
        }
        if flat && self.starts.len() > run {
            self.flat.push((run, self.starts.len(), cols));
        }
        widest
    }

    /// Wraps the logical line on grid rows `row..=last`. Returns its text's
    /// cells (0 for a rule), and those with its cursor.
    fn line(
        &mut self,
        pane: &Pane,
        row: usize,
        last: usize,
        cursor: Option<Cell>,
        flat: bool,
    ) -> (usize, usize) {
        let mut at = Cell { row, col: 0 };
        // its last cell with text, the first one with the line blank
        let end = Cell {
            row: last,
            col: len(pane, last) - 1,
        };
        let end = last_cell(pane, at, end, |c| !space(c)).unwrap_or(at);
        let rule = self.is_rule(pane, at, end, last);
        let line = self.starts.len();
        let text = end;
        // the cursor takes a cell of its own, so it goes on to the next row
        // as in a terminal
        let end = cursor.filter(|_| !rule).map_or(end, |c| end.max(c));
        loop {
            let n = self.starts.len() as u32;
            self.starts.push((at.row as u32, at.col as u32));
            let next = Some(forward(pane, at, self.cols, last));
            let next = next.filter(|n| !rule && !flat && *n <= end);
            let next = next.map(|over| self.break_at(pane, at, over, last, cursor));
            // the grid rows that start on this drawn row
            let here = |row: usize| next.map_or(row <= last, |n| Cell { row, col: 0 } < n);
            while here(self.first.len()) {
                self.first.push(n);
            }
            match next {
                Some(next) => at = next,
                None => break,
            }
        }
        if rule {
            return (0, 0);
        }
        [text, end].map(|c| self.col_of(pane, line, c) + 1).into()
    }

    /// Where the drawn row after the one from `at` starts, `over` being the
    /// first cell that does not fit on it.
    fn break_at(
        &self,
        pane: &Pane,
        at: Cell,
        over: Cell,
        last: usize,
        cursor: Option<Cell>,
    ) -> Cell {
        let blank = |c: Cell| space(grid_cell(pane, c)) && cursor != Some(c);
        if blank(over) {
            // the spaces at the break hang (the line's last cell is no space)
            let mut next = over;
            while blank(next) {
                next = forward(pane, next, 1, last);
            }
            return next;
        }
        if let Some(after) = last_cell(pane, at, back(pane, over), space) {
            return forward(pane, after, 1, last);
        }
        // inside the word, a wide character whole
        let half = grid_cell(pane, over)
            .flags
            .contains(Flags::WIDE_CHAR_SPACER);
        if half { back(pane, over) } else { over }
    }

    /// Whether the line from `at` to `end` is one rule character repeated.
    fn is_rule(&self, pane: &Pane, at: Cell, end: Cell, last: usize) -> bool {
        let c = grid_cell(pane, at).c;
        if !RULES.contains(&c) {
            return false;
        }
        let mut cell = at;
        while cell <= end {
            let g = grid_cell(pane, cell);
            if g.c != c && !g.flags.contains(Flags::WIDE_CHAR_SPACER) {
                return false;
            }
            cell = forward(pane, cell, 1, last);
        }
        true
    }

    fn start(&self, line: usize) -> Cell {
        let (row, col) = self.starts[line];
        Cell {
            row: row as usize,
            col: col as usize,
        }
    }

    /// The drawn row that holds grid row `row`'s first cell.
    pub fn first(&self, row: usize) -> usize {
        self.first[row] as usize
    }

    /// The grid row a drawn row starts in.
    pub fn row(&self, line: usize) -> usize {
        self.starts[line].0 as usize
    }

    /// The drawn row that holds `cell`.
    pub fn line_of(&self, cell: Cell) -> usize {
        let at = (cell.row as u32, cell.col as u32);
        self.starts.partition_point(|s| *s <= at).saturating_sub(1)
    }

    /// `cell`'s drawn column on drawn row `line` (past the width: cells that
    /// hang there, or a rule's cut ones).
    pub fn col_of(&self, pane: &Pane, line: usize, cell: Cell) -> usize {
        let at = self.start(line);
        let whole: usize = (at.row..cell.row).map(|r| len(pane, r)).sum();
        (whole + cell.col).saturating_sub(at.col)
    }

    /// The last grid cell of drawn row `line`; `last`: the last grid row
    /// wrapped with it.
    pub fn end(&self, pane: &Pane, line: usize, last: usize) -> Cell {
        match self.starts.get(line + 1) {
            Some(&(row, _)) if row as usize <= last => back(pane, self.start(line + 1)),
            _ => Cell {
                row: last,
                col: pane.cols() - 1,
            },
        }
    }

    /// The grid cell at drawn column `col` of drawn row `line`, the nearest
    /// one past its ends.
    pub fn cell(&self, pane: &Pane, line: usize, col: usize, last: usize) -> Cell {
        let end = self.end(pane, line, last);
        forward(
            pane,
            self.start(line),
            col.min(self.cols_of(line) - 1),
            end.row,
        )
        .min(end)
    }

    /// The cells drawn on row `line`, a run for each grid row it holds.
    pub fn pieces(&self, pane: &Pane, line: usize, last: usize) -> Vec<Piece> {
        self.pieces_in(pane, line, last, 0..self.cols_of(line))
    }

    /// The pieces of row `line` with a cell in its columns `shown`, cut into
    /// parts of `PART` columns when it is unwrapped.
    pub fn parts(
        &self,
        pane: &Pane,
        line: usize,
        last: usize,
        shown: std::ops::Range<usize>,
    ) -> Vec<Piece> {
        let cols = self.cols_of(line);
        if cols == self.cols {
            return self.pieces(pane, line, last);
        }
        let first = shown.start / PART;
        // a wide character cut by the last part's edge is in the next one
        let end = shown.end.min(cols).div_ceil(PART);
        let mut out = Vec::new();
        for part in first..end.max(first + 1) {
            out.extend(self.pieces_in(
                pane,
                line,
                last,
                part * PART..((part + 1) * PART).min(cols),
            ));
        }
        out
    }

    fn pieces_in(
        &self,
        pane: &Pane,
        line: usize,
        last: usize,
        cols: std::ops::Range<usize>,
    ) -> Vec<Piece> {
        let end = self.end(pane, line, last);
        let mut out = Vec::new();
        let (mut cell, mut at) = (self.start(line), 0);
        if cols.start > 0 {
            (cell, at) = (forward(pane, cell, cols.start, last), cols.start);
            if cell <= end
                && grid_cell(pane, cell)
                    .flags
                    .contains(Flags::WIDE_CHAR_SPACER)
            {
                (cell, at) = (back(pane, cell), at - 1);
            }
        }
        while cell.row <= end.row && at < cols.end {
            let to = if cell.row == end.row {
                end.col + 1
            } else {
                len(pane, cell.row)
            };
            let mut to = to.min(cell.col + cols.end - at);
            // a wide character that is cut in half does not show
            let cut = to > cell.col
                && to < pane.cols()
                && at + to - cell.col == cols.end
                && grid_cell(
                    pane,
                    Cell {
                        col: to - 1,
                        ..cell
                    },
                )
                .flags
                .contains(Flags::WIDE_CHAR);
            to -= usize::from(cut);
            if to > cell.col {
                out.push(Piece {
                    row: cell.row,
                    cols: cell.col..to,
                    at,
                });
                at += to - cell.col;
            }
            if cut {
                break;
            }
            cell = Cell {
                row: cell.row + 1,
                col: 0,
            };
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `out` on a screen `cols` wide, without its cursor.
    fn fed(cols: usize, out: &str) -> Pane {
        let mut p = Pane::new(cols, 10);
        p.feed(b"\x1b[?25l");
        p.feed(out.as_bytes());
        p
    }

    fn wrapped(p: &Pane, cols: usize) -> Wrap {
        let mut w = Wrap::new(cols);
        w.add(p, 0, crate::render::used_rows(p), false);
        w
    }

    /// The drawn rows as text, a wide character's second cell left out.
    fn lines(p: &Pane, cols: usize) -> Vec<String> {
        let w = wrapped(p, cols);
        let last = w.first.len() - 1;
        let text = |line| {
            let mut s = String::new();
            for piece in w.pieces(p, line, last) {
                for col in piece.cols {
                    let c = grid_cell(
                        p,
                        Cell {
                            row: piece.row,
                            col,
                        },
                    );
                    if !c.flags.contains(Flags::WIDE_CHAR_SPACER) {
                        s.push(c.c);
                        s.extend(c.zerowidth().into_iter().flatten());
                    }
                }
            }
            s.trim_end().to_string()
        };
        (0..w.len()).map(text).collect()
    }

    #[test]
    fn a_line_breaks_after_a_space_or_inside_a_long_word() {
        let p = fed(40, "one two three four\r\nabcdefghijklmnop q\r\n\r\nend");
        assert_eq!(
            lines(&p, 10),
            ["one two", "three four", "abcdefghij", "klmnop q", "", "end"]
        );
        // the word that ends at the edge stays, every space after it hangs
        let p = fed(40, "0123456789     next");
        assert_eq!(lines(&p, 10), ["0123456789", "next"]);
        assert_eq!(lines(&p, 40), ["0123456789     next"]);
    }

    #[test]
    fn a_line_the_computer_wrapped_is_wrapped_again_as_one() {
        // 20 columns: "the quick brown fox " | "jumps over the lazy " | "dog"
        let p = fed(20, "the quick brown fox jumps over the lazy dog\r\nnext");
        assert_eq!(p.row_text(1), "jumps over the lazy");
        assert_eq!(
            lines(&p, 16),
            ["the quick brown", "fox jumps over", "the lazy dog", "next"]
        );
        // wider than the computer's: one drawn row holds cells of three
        assert_eq!(
            lines(&p, 50),
            ["the quick brown fox jumps over the lazy dog", "next"]
        );
        let w = wrapped(&p, 50);
        assert_eq!(w.first, [0, 0, 0, 1]);
        let rows: Vec<_> = w.pieces(&p, 0, 3).iter().map(|p| (p.row, p.at)).collect();
        assert_eq!(rows, [(0, 0), (1, 20), (2, 40)]);
    }

    #[test]
    fn blank_cells_at_a_lines_end_take_no_rows() {
        // printed blanks past the text, and the ground a program filled a row
        // with: the drawn row shows it to its edge
        let p = fed(
            40,
            "ab                              \r\n\x1b[44mcd\x1b[K\x1b[0m\r\nend",
        );
        assert_eq!(lines(&p, 10), ["ab", "cd", "end"]);
        let w = wrapped(&p, 10);
        assert_eq!(w.pieces(&p, 1, 2)[0].cols, 0..10);
    }

    #[test]
    fn wide_characters_and_emoji_stay_whole_at_a_break() {
        let p = fed(40, "漢字漢字漢字漢字");
        assert_eq!(lines(&p, 7), ["漢字漢", "字漢字", "漢字"]);
        let p = fed(40, "ab 🦀🦀🦀🦀 x");
        assert_eq!(lines(&p, 6), ["ab", "🦀🦀🦀", "🦀 x"]);
        // the computer's own break left a blank cell before a wide character:
        // no part of the line
        let p = fed(9, "漢字漢字漢字漢字");
        assert!(
            grid_cell(&p, Cell { row: 0, col: 8 })
                .flags
                .contains(Flags::LEADING_WIDE_CHAR_SPACER)
        );
        assert_eq!(lines(&p, 12), ["漢字漢字漢字", "漢字"]);
        let w = wrapped(&p, 12);
        let ten = Cell { row: 1, col: 0 };
        assert_eq!((w.line_of(ten), w.col_of(&p, 0, ten)), (0, 8));
        assert_eq!(w.cell(&p, 0, 8, 1), ten);
    }

    #[test]
    fn a_combining_mark_stays_with_its_letter() {
        let p = fed(40, "abcde\u{301}fgh");
        assert_eq!(lines(&p, 5), ["abcde\u{301}", "fgh"]);
        // a blank with a mark over it is no place to break
        let p = fed(40, "ab \u{301}cdef");
        assert_eq!(lines(&p, 5), ["ab \u{301}cd", "ef"]);
    }

    #[test]
    fn a_progress_bar_redrawn_in_place_keeps_its_rows() {
        let mut p = fed(40, "");
        let mut seen = Vec::new();
        for done in [3, 9, 18] {
            let bar = format!("\r[{:<18}] {:>3}%", "#".repeat(done), done * 5);
            p.feed(bar.as_bytes());
            seen.push(lines(&p, 26).len());
        }
        assert_eq!(seen, [1, 1, 1]);
        assert_eq!(lines(&p, 12).len(), 3, "[########### | #######] | 90%");
        p.feed(b"\r\x1b[Kdone");
        assert_eq!(lines(&p, 12), ["done"]);
    }

    #[test]
    fn a_table_row_breaks_between_its_columns() {
        let p = fed(
            60,
            "NAME        READY   STATUS    AGE\r\nweb-1       1/1     Running   3d",
        );
        assert_eq!(
            lines(&p, 24),
            [
                "NAME        READY",
                "STATUS    AGE",
                "web-1       1/1",
                "Running   3d"
            ]
        );
    }

    #[test]
    fn a_rule_is_cut_to_the_width() {
        for c in RULES {
            let p = fed(60, &format!("{}\r\nx", c.to_string().repeat(50)));
            assert_eq!(lines(&p, 10), [c.to_string().repeat(10), "x".into()], "{c}");
        }
        // over two of the computer's rows; and with a word in it, no rule
        let p = fed(20, &"─".repeat(33));
        assert_eq!(lines(&p, 10), ["─".repeat(10)]);
        let p = fed(60, "---------- title ----------");
        assert_eq!(lines(&p, 10), ["----------", "title", "----------"]);
        let p = fed(60, "............");
        assert_eq!(lines(&p, 10), ["..........", ".."]);
    }

    #[test]
    fn the_cursor_has_a_cell_of_its_own() {
        // typed to the edge: the cursor goes on to the next drawn row
        let mut p = Pane::new(40, 10);
        p.feed(b"0123456789");
        assert_eq!(wrapped(&p, 10).len(), 2);
        p.feed(b"\x1b[?25l");
        assert_eq!(wrapped(&p, 10).len(), 1);
        // at the start of the line it changes nothing
        p.feed(b"\x1b[?25h\r");
        assert_eq!(wrapped(&p, 10).len(), 1);
    }

    /// Every cell of every line is on the drawn row and column it is found at.
    #[test]
    fn cells_map_to_drawn_rows_and_back() {
        let text = "漢字 mixed with words and averyveryverylongword 🦀 tail\r\n\r\nshort\r\n";
        for grid in [9, 20, 60] {
            let p = fed(grid, &text.repeat(3));
            for cols in [2, 7, 24, 80] {
                let w = wrapped(&p, cols);
                let last = w.first.len() - 1;
                for line in 0..w.len() {
                    for piece in w.pieces(&p, line, last) {
                        for col in piece.cols.clone() {
                            let cell = Cell {
                                row: piece.row,
                                col,
                            };
                            let at = piece.at + col - piece.cols.start;
                            assert_eq!(w.line_of(cell), line);
                            assert_eq!(w.col_of(&p, line, cell), at);
                            assert_eq!(w.cell(&p, line, at, last), cell);
                        }
                    }
                }
                for row in 0..=last {
                    assert_eq!(w.first(row), w.line_of(Cell { row, col: 0 }));
                }
            }
        }
    }

    /// The layout's cost for a full history (release build):
    /// `cargo test --release -p rift-mobile wrap_cost -- --ignored --nocapture`
    #[test]
    #[ignore = "a measurement"]
    fn wrap_cost() {
        let words = "the quick brown fox jumps over the lazy dog, ";
        for (name, text) in [
            ("words", words.repeat(5)[..200].to_string()),
            ("one word", "x".repeat(200)),
            ("short", "short".to_string()),
        ] {
            let mut p = Pane::with_scrollback(200, 50, Some(5000));
            p.feed(format!("{text}\r\n").repeat(5100).as_bytes());
            let mut ms = Vec::new();
            let mut drawn = 0;
            for _ in 0..50 {
                let t = std::time::Instant::now();
                let w = wrapped(&p, 55);
                ms.push(t.elapsed().as_secs_f64() * 1000.0);
                drawn = w.len();
            }
            ms.sort_by(f64::total_cmp);
            println!(
                "{name}: {} rows, {drawn} drawn, median {:.2} ms, worst {:.2} ms",
                p.total_rows(),
                ms[25],
                ms[49]
            );
        }
    }

    #[test]
    fn an_unwrapped_line_is_one_row_and_drawn_in_parts() {
        let text = format!(
            "{}漢{}tail\r\nshort\r\n",
            "x".repeat(63),
            "word ".repeat(388)
        );
        for grid in [100, 3000] {
            let p = fed(grid, &text);
            let rows = crate::render::used_rows(&p);
            let mut w = Wrap::new(20);
            assert_eq!(w.add(&p, 0, rows, true), 2009);
            // (and the blank one the cursor is on)
            assert_eq!(w.len(), 3);
            assert_eq!((w.cols(), w.cols_of(0), w.cols_of(1)), (20, 2009, 2009));
            // the parts in view alone, each cell once, a wide one whole
            for from in [0, 60, 1980] {
                let mut cells = Vec::new();
                for piece in w.parts(&p, 0, rows - 1, from..from + 22) {
                    assert!(piece.cols.len() <= PART + 1);
                    let at = |col| piece.at + col - piece.cols.start;
                    cells.extend(piece.cols.clone().map(at));
                }
                let mut once = cells.clone();
                once.dedup();
                assert_eq!(cells, once, "{from}");
                assert!(
                    (from..(from + 22).min(2009)).all(|c| cells.contains(&c)),
                    "{from}"
                );
                assert!(cells.len() <= 3 * PART, "{}", cells.len());
            }
            for at in [0, 62, 65, 1999, 2003, 2008] {
                let cell = w.cell(&p, 0, at, rows - 1);
                assert_eq!((w.line_of(cell), w.col_of(&p, 0, cell)), (0, at));
            }
        }
    }
}
