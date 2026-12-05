//! Touch selection on the terminal, in document coordinates (row 0 is the
//! oldest history row): a hold selects the word under the finger, the two
//! handles move its ends, and the text comes from alacritty's own
//! selection (wide characters, wrapped lines and trailing blanks as the
//! desktop copies them).

use alacritty_terminal::index::{Column, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionRange, SelectionType};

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

    /// The link under `c`: an OSC 8 hyperlink, else an http(s) URL in the
    /// row's text.
    pub fn link_at(&self, c: Cell) -> Option<String> {
        if c.row >= self.total_rows() {
            return None;
        }
        let p = self.point(c);
        if let Some(link) = self.term.grid()[p].hyperlink() {
            return Some(link.uri().to_string());
        }
        url_at(&self.row_text(c.row), c.col)
    }
}

/// The http(s) URL covering column `col` of `text` (one char per column
/// for the ASCII a URL is made of), without trailing punctuation.
pub fn url_at(text: &str, col: usize) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    let is_url_char = |c: char| c.is_ascii_alphanumeric() || "-._~:/?#[]@!$&'()*+,;=%".contains(c);
    if col >= chars.len() || !is_url_char(chars[col]) {
        return None;
    }
    let mut start = col;
    while start > 0 && is_url_char(chars[start - 1]) {
        start -= 1;
    }
    let mut end = col + 1;
    while end < chars.len() && is_url_char(chars[end]) {
        end += 1;
    }
    let word: String = chars[start..end].iter().collect();
    let at = word.find("https://").or_else(|| word.find("http://"))?;
    // the URL starts at its scheme; the touch must be on or after it
    if start + word[..at].chars().count() > col {
        return None;
    }
    let url = word[at..].trim_end_matches(['.', ',', ';', ':', '!', '?', '\'', ')', ']']);
    (url.len() > "https://".len()).then(|| url.to_string())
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
        assert_eq!(
            url_at("xhttps://a.b", 0),
            None,
            "the touch is before the scheme"
        );
        assert_eq!(url_at("https://", 3), None, "a bare scheme");
    }
}
