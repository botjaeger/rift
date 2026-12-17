//! Touch selection on the terminal, in document coordinates (row 0 is the
//! oldest history row): a hold selects the word under the finger, the two
//! handles move its ends, and the text comes from alacritty's own
//! selection (wide characters, wrapped lines and trailing blanks as the
//! desktop copies them).

use alacritty_terminal::index::{Column, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionRange, SelectionType};
use alacritty_terminal::term::cell::Flags;
use rift_renderer::links::{Rows, urls_on_row};

use crate::term::Pane;

/// A cell of the document: row from the top of history, column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Cell {
    pub row: usize,
    pub col: usize,
}

/// Which end a handle moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Start,
    End,
}

impl Pane {
    fn point(&self, c: Cell) -> Point {
        Point::new(
            self.line(c.row),
            Column(c.col.min(self.cols().saturating_sub(1))),
        )
    }

    fn cell(&self, p: Point) -> Cell {
        Cell {
            row: (p.line.0 + self.history_rows() as i32).max(0) as usize,
            col: p.column.0,
        }
    }

    /// Select the word (the desktop's semantic unit) at `c`; returns its
    /// ends, or None on a blank cell past the text.
    pub fn select_word(&mut self, c: Cell) -> Option<(Cell, Cell)> {
        if c.row >= self.total_rows() {
            return None;
        }
        let p = self.point(c);
        let word = Selection::new(SelectionType::Semantic, p, Side::Left);
        let range = word.to_range(&self.term)?;
        // a simple selection between the word's ends, so handles can move it
        self.set_range(range);
        let (a, b) = (self.cell(range.start), self.cell(range.end));
        let text = self.selected_text().unwrap_or_default();
        if text.trim().is_empty() {
            self.clear_selection();
            return None;
        }
        Some((a, b))
    }

    fn set_range(&mut self, r: SelectionRange) {
        let mut s = Selection::new(SelectionType::Simple, r.start, Side::Left);
        s.update(r.end, Side::Right);
        self.term.selection = Some(s);
    }

    /// Move one end of the selection to `c` (the ends swap when a handle
    /// passes the other). Returns the new ends.
    pub fn move_end(&mut self, end: End, c: Cell) -> Option<(Cell, Cell)> {
        let (a, b) = self.selection()?;
        let c = Cell {
            row: c.row.min(self.total_rows().saturating_sub(1)),
            col: c.col.min(self.cols().saturating_sub(1)),
        };
        let (mut a, mut b) = match end {
            End::Start => (c, b),
            End::End => (a, c),
        };
        if a > b {
            std::mem::swap(&mut a, &mut b);
        }
        self.set_range(SelectionRange::new(self.point(a), self.point(b), false));
        Some((a, b))
    }

    /// Select every row of the document.
    pub fn select_all(&mut self) -> Option<(Cell, Cell)> {
        let last = self.total_rows().checked_sub(1)?;
        let end = Cell {
            row: last,
            col: self.cols().saturating_sub(1),
        };
        self.set_range(SelectionRange::new(
            self.point(Cell { row: 0, col: 0 }),
            self.point(end),
            false,
        ));
        self.selection()
    }

    /// The selection's first and last cells.
    pub fn selection(&self) -> Option<(Cell, Cell)> {
        let r = self.term.selection.as_ref()?.to_range(&self.term)?;
        Some((self.cell(r.start), self.cell(r.end)))
    }

    pub fn selected_text(&self) -> Option<String> {
        self.term.selection_to_string()
    }

    pub fn clear_selection(&mut self) {
        self.term.selection = None;
        self.release();
    }

    /// The selected columns of document row `row` as `first..last` (end
    /// exclusive), if any.
    pub fn selected_cols(
        &self,
        row: usize,
        (a, b): (Cell, Cell),
    ) -> Option<std::ops::Range<usize>> {
        if row < a.row || row > b.row {
            return None;
        }
        let first = if row == a.row { a.col } else { 0 };
        let last = if row == b.row { b.col + 1 } else { self.cols() };
        (first < last).then_some(first..last)
    }

    /// The link under `c`.
    pub fn link_at(&self, c: Cell) -> Option<String> {
        self.links_on(c.row)
            .into_iter()
            .find(|(cols, _)| cols.contains(&c.col))
            .map(|(_, url)| url)
    }

    /// The links on document row `row`, each with the columns it takes there
    /// and its whole address: OSC 8 hyperlinks, then http(s) URLs in the text
    /// by the desktop's rules (`rift_renderer::links`: one wrapped onto the
    /// next rows, by the terminal or by the program itself, is one link).
    pub fn links_on(&self, row: usize) -> Vec<(std::ops::Range<usize>, String)> {
        if row >= self.total_rows() {
            return Vec::new();
        }
        let cells = &self.term.grid()[self.line(row)];
        let mut out: Vec<(std::ops::Range<usize>, String)> = Vec::new();
        for col in 0..self.cols() {
            let Some(link) = cells[Column(col)].hyperlink() else {
                continue;
            };
            match out.last_mut() {
                Some((cols, uri)) if cols.end == col && uri == link.uri() => cols.end += 1,
                _ => out.push((col..col + 1, link.uri().to_string())),
            }
        }
        out.extend(
            urls_on_row(self, row as u64)
                .into_iter()
                .map(|(col, len, url)| (col..col + len, url)),
        );
        out
    }
}

impl Rows for Pane {
    fn cols(&self) -> usize {
        Pane::cols(self)
    }

    fn chars(&self, row: u64) -> Option<String> {
        let row = usize::try_from(row)
            .ok()
            .filter(|r| *r < self.total_rows())?;
        let cells = &self.term.grid()[self.line(row)];
        Some((0..Pane::cols(self)).map(|c| cells[Column(c)].c).collect())
    }

    fn wraps(&self, row: u64) -> Option<bool> {
        let row = usize::try_from(row)
            .ok()
            .filter(|r| *r < self.total_rows())?;
        let last = Pane::cols(self).checked_sub(1)?;
        Some(
            self.term.grid()[self.line(row)][Column(last)]
                .flags
                .contains(Flags::WRAPLINE),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pane(text: &str) -> Pane {
        let mut p = Pane::new(40, 4);
        p.feed(text.as_bytes());
        p
    }

    #[test]
    fn a_hold_selects_the_word_and_handles_move_its_ends() {
        let mut p = pane("cargo build --release\r\nsecond line here");
        let (a, b) = p.select_word(Cell { row: 0, col: 7 }).expect("a word");
        assert_eq!((a.col, b.col), (6, 10));
        assert_eq!(p.selected_text().as_deref(), Some("build"));
        // the end handle onto the next row
        p.move_end(End::End, Cell { row: 1, col: 5 });
        assert_eq!(
            p.selected_text().as_deref(),
            Some("build --release\nsecond")
        );
        // the start handle past the end swaps the ends
        let (a, b) = p.move_end(End::Start, Cell { row: 1, col: 10 }).unwrap();
        assert!(a <= b);
        assert_eq!(p.selected_cols(1, (a, b)), Some(a.col..b.col + 1));
        assert_eq!(p.selected_cols(0, (a, b)), None);
    }

    #[test]
    fn output_waits_while_a_selection_is_up_then_lands_in_order() {
        let mut p = pane("alpha beta");
        p.select_word(Cell { row: 0, col: 1 }).expect("a word");
        let before = p.generation;
        p.feed(b"\r\nsecond");
        p.feed(b" line");
        assert_eq!(p.row_text(1), "", "the screen stands still");
        assert_eq!(p.generation, before);
        assert_eq!(p.selected_text().as_deref(), Some("alpha"));
        p.clear_selection();
        assert_eq!(p.row_text(1), "second line");
        assert!(p.generation > before);
        // no selection: output goes straight in
        p.feed(b"!");
        assert_eq!(p.row_text(1), "second line!");
    }

    #[test]
    fn a_resize_keeps_stream_order_with_held_output() {
        let mut p = pane("alpha beta");
        p.select_word(Cell { row: 0, col: 1 }).expect("a word");
        p.feed(b"\r\nlater");
        p.resize(30, 4);
        assert!(p.selection().is_none());
        assert_eq!(p.row_text(1), "later");
    }

    #[test]
    fn a_hold_on_blank_selects_nothing() {
        let mut p = pane("hi");
        assert!(p.select_word(Cell { row: 0, col: 20 }).is_none());
        assert!(p.selection().is_none());
        assert!(p.select_word(Cell { row: 99, col: 0 }).is_none());
    }

    #[test]
    fn all_selects_every_row() {
        let mut p = pane("one\r\ntwo");
        p.select_all();
        let text = p.selected_text().unwrap();
        assert!(text.starts_with("one\ntwo"), "{text:?}");
    }

    #[test]
    fn links_are_found_by_hyperlink_and_by_text() {
        let p = pane(
            "see https://example.com/a?b=1). and \x1b]8;;https://rift.dev/x\x1b\\here\x1b]8;;\x1b\\",
        );
        assert_eq!(
            p.link_at(Cell { row: 0, col: 10 }).as_deref(),
            Some("https://example.com/a?b=1")
        );
        assert_eq!(p.link_at(Cell { row: 0, col: 1 }), None);
        let here = p.row_text(0).find("here").unwrap();
        assert_eq!(
            p.link_at(Cell { row: 0, col: here }).as_deref(),
            Some("https://rift.dev/x")
        );
    }

    #[test]
    fn a_wrapped_link_is_whole_from_each_of_its_rows() {
        // the program's own wrap (Claude Code: the last digit alone, indented)
        let own = pane("* https://example.com/projects/123456789\r\n  0\r\ndone");
        // the terminal's
        let soft = pane("go to https://example.com/projects/1234567890 now");
        let url = Some("https://example.com/projects/1234567890".to_string());
        assert_eq!(own.link_at(Cell { row: 0, col: 9 }), url);
        assert_eq!(own.link_at(Cell { row: 1, col: 2 }), url);
        assert_eq!(own.links_on(2), vec![]);
        assert_eq!(soft.link_at(Cell { row: 0, col: 39 }), url);
        assert_eq!(soft.link_at(Cell { row: 1, col: 4 }), url);
        assert_eq!(soft.link_at(Cell { row: 1, col: 7 }), None);
    }

    #[test]
    fn a_link_after_wide_characters_is_where_it_is_drawn() {
        let p = pane("日本 https://a.b/c");
        assert_eq!(p.links_on(0)[0].0, 5..18);
    }
}
