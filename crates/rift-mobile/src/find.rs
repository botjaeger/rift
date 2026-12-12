//! Find in the terminal: every match of a query in the document (history,
//! then the screen), ignoring case, across rows a long line wrapped onto.
//! The view tints the matches and draws the current one solid; ↑ and ↓
//! step between them, oldest first.

use alacritty_terminal::index::Column;
use alacritty_terminal::term::cell::Flags;

use crate::select::Cell;
use crate::term::Pane;

/// Matches kept at most (one letter over a long history): the newest.
pub const MAX_MATCHES: usize = 10_000;

/// Longest query looked for, in characters (a pasted page finds nothing
/// faster than this).
pub const MAX_QUERY: usize = 256;

/// One match: its first and last cells (the last inclusive; a wide
/// character's spacer cell included).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Match {
    pub start: Cell,
    pub end: Cell,
}

impl Match {
    /// The match's columns on document row `row` as `first..last` (end
    /// exclusive), if it covers that row; `cols` is the pane's width.
    pub fn cols_on(&self, row: usize, cols: usize) -> Option<std::ops::Range<usize>> {
        if row < self.start.row || row > self.end.row {
            return None;
        }
        let first = if row == self.start.row {
            self.start.col
        } else {
            0
        };
        let last = if row == self.end.row {
            self.end.col + 1
        } else {
            cols
        };
        (first < last).then_some(first..last.min(cols))
    }
}

/// The view's find: the query, its matches and which one is current.
#[derive(Debug, Default)]
pub struct Found {
    query: String,
    pub matches: Vec<Match>,
    pub current: usize,
    /// The text of the current match's row: once history is full, new
    /// output drops its oldest rows and every row index moves up, so the
    /// row number alone no longer names the line.
    anchor: String,
}

impl Found {
    /// Look for `query` (none when empty): the current match is the newest,
    /// the one nearest the prompt.
    pub fn set(&mut self, pane: &Pane, query: &str) {
        self.query = query.chars().take(MAX_QUERY).collect();
        self.matches = search(pane, &self.query);
        self.current = self.matches.len().saturating_sub(1);
        self.mark(pane);
    }

    /// Look again after the document changed: the current match stays the
    /// one on the same line (its row, or a row above it once dropped
    /// history moved the rows up), else the one at the same index.
    pub fn refresh(&mut self, pane: &Pane) {
        if self.query.is_empty() {
            return;
        }
        let was = self.current();
        self.matches = search(pane, &self.query);
        let kept = was.and_then(|m| {
            // nearest first: usually the row it was on
            let below = self.matches.partition_point(|n| n.start.row <= m.start.row);
            self.matches[..below].iter().rposition(|n| {
                n.start.col == m.start.col && pane.row_text(n.start.row) == self.anchor
            })
        });
        self.current = kept.unwrap_or(self.current.min(self.matches.len().saturating_sub(1)));
        self.mark(pane);
    }

    fn mark(&mut self, pane: &Pane) {
        self.anchor = self
            .current()
            .map(|m| pane.row_text(m.start.row))
            .unwrap_or_default();
    }

    pub fn active(&self) -> bool {
        !self.query.is_empty()
    }

    pub fn clear(&mut self) {
        self.query.clear();
        self.matches.clear();
        self.current = 0;
        self.anchor.clear();
    }

    /// The next match (`delta` 1, toward the newest) or the previous (-1),
    /// round past either end.
    pub fn step(&mut self, delta: i32, pane: &Pane) {
        let n = self.matches.len();
        if n == 0 {
            return;
        }
        let d = delta.rem_euclid(n as i32) as usize;
        self.current = (self.current + d) % n;
        self.mark(pane);
    }

    pub fn current(&self) -> Option<Match> {
        self.matches.get(self.current).copied()
    }

    /// The matches that cover document row `row`, each with whether it is
    /// the current one.
    pub fn on_row(&self, row: usize) -> impl Iterator<Item = (Match, bool)> + '_ {
        // matches are in document order: the first one ending on or after the row
        let from = self.matches.partition_point(|m| m.end.row < row);
        self.matches[from..]
            .iter()
            .enumerate()
            .take_while(move |(_, m)| m.start.row <= row)
            .map(move |(i, m)| (*m, from + i == self.current))
    }
}

/// Every match of `query` in the pane's document, in order, ignoring case
/// (each character's simple lower case); a line a program wrapped onto the
/// next row is one line. At most the newest [`MAX_MATCHES`].
pub fn search(pane: &Pane, query: &str) -> Vec<Match> {
    let q: Vec<char> = query.chars().map(fold).collect();
    let mut out = Vec::new();
    if q.is_empty() {
        return out;
    }
    let cols = pane.cols();
    // the logical line so far: each character, its cell and its width
    let mut line: Vec<(char, Cell, usize)> = Vec::new();
    for row in 0..pane.total_rows() {
        let grid_row = &pane.term.grid()[pane.line(row)];
        for col in 0..cols {
            let cell = &grid_row[Column(col)];
            if cell
                .flags
                .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
            {
                continue;
            }
            // concealed text is never found (a count would give it away)
            let c = if cell.c == '\0' || cell.c == '\t' || cell.flags.contains(Flags::HIDDEN) {
                ' '
            } else {
                cell.c
            };
            let w = if cell.flags.contains(Flags::WIDE_CHAR) {
                2
            } else {
                1
            };
            line.push((fold(c), Cell { row, col }, w));
        }
        let wraps = cols > 0 && grid_row[Column(cols - 1)].flags.contains(Flags::WRAPLINE);
        if !wraps {
            find_in(&line, &q, &mut out);
            line.clear();
            // the cap holds while looking too (one letter over a long history)
            if out.len() >= 2 * MAX_MATCHES {
                out.drain(..out.len() - MAX_MATCHES);
            }
        }
    }
    find_in(&line, &q, &mut out);
    if out.len() > MAX_MATCHES {
        out.drain(..out.len() - MAX_MATCHES);
    }
    out
}

fn fold(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// The matches of `q` in one logical line (its trailing blanks left out),
/// none overlapping.
fn find_in(line: &[(char, Cell, usize)], q: &[char], out: &mut Vec<Match>) {
    let len = line
        .iter()
        .rposition(|(c, _, _)| *c != ' ')
        .map_or(0, |i| i + 1);
    let line = &line[..len];
    let mut i = 0;
    while i + q.len() <= line.len() {
        if line[i..i + q.len()].iter().zip(q).all(|(a, b)| a.0 == *b) {
            let (_, last, w) = line[i + q.len() - 1];
            out.push(Match {
                start: line[i].1,
                end: Cell {
                    row: last.row,
                    col: last.col + w - 1,
                },
            });
            i += q.len();
        } else {
            i += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pane(cols: usize, rows: usize, text: &str) -> Pane {
        let mut p = Pane::new(cols, rows);
        p.feed(text.as_bytes());
        p
    }

    #[test]
    fn every_match_in_order_ignoring_case() {
        let p = pane(40, 5, "code here\r\nno match\r\nCODE and Code");
        let m = search(&p, "code");
        let at: Vec<_> = m
            .iter()
            .map(|m| (m.start.row, m.start.col, m.end.col))
            .collect();
        assert_eq!(at, vec![(0, 0, 3), (2, 0, 3), (2, 9, 12)]);
        assert!(search(&p, "absent").is_empty());
        assert!(search(&p, "").is_empty());
    }

    #[test]
    fn a_match_in_history_far_above_the_screen_is_found() {
        let mut p = Pane::new(40, 10);
        p.feed(b"needle at the top\r\n");
        for i in 0..1000 {
            p.feed(format!("filler {i}\r\n").as_bytes());
        }
        assert!(p.history_rows() > 900);
        let m = search(&p, "needle");
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].start, Cell { row: 0, col: 0 });
        // the last of 1000 filler rows, near the bottom
        let last = search(&p, "filler 999");
        assert_eq!(last.len(), 1);
        assert_eq!(last[0].start.row, 1000);
    }

    #[test]
    fn a_match_across_a_wrapped_row_spans_both_rows() {
        // 10 columns: "01234567ab" fills row 0 and "abc" wraps to row 1
        let p = pane(10, 4, "01234567ababc");
        let m = search(&p, "abab");
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].start, Cell { row: 0, col: 8 });
        assert_eq!(m[0].end, Cell { row: 1, col: 1 });
        assert_eq!(m[0].cols_on(0, 10), Some(8..10));
        assert_eq!(m[0].cols_on(1, 10), Some(0..2));
        assert_eq!(m[0].cols_on(2, 10), None);
        // a hard line break is not a wrap
        assert!(search(&pane(10, 4, "abc\r\ndef"), "cd").is_empty());
    }

    #[test]
    fn concealed_text_is_never_found() {
        let p = pane(40, 3, "pin \x1b[8msecret\x1b[28m shown secret");
        let m = search(&p, "secret");
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].start.col, 17);
    }

    #[test]
    fn wide_characters_cover_both_their_cells() {
        let p = pane(20, 3, "a漢字b");
        let m = search(&p, "漢字");
        assert_eq!(m.len(), 1);
        assert_eq!((m[0].start.col, m[0].end.col), (1, 4));
        let m = search(&p, "字b");
        assert_eq!((m[0].start.col, m[0].end.col), (3, 5));
    }

    #[test]
    fn stepping_goes_round_and_starts_at_the_newest() {
        let p = pane(40, 5, "x x x");
        let mut f = Found::default();
        f.set(&p, "x");
        assert_eq!((f.matches.len(), f.current), (3, 2));
        f.step(1, &p);
        assert_eq!(f.current, 0, "past the newest: the oldest");
        f.step(-1, &p);
        assert_eq!(f.current, 2);
        f.step(-1, &p);
        assert_eq!(f.current, 1);
        let on: Vec<_> = f.on_row(0).map(|(m, cur)| (m.start.col, cur)).collect();
        assert_eq!(on, vec![(0, false), (2, true), (4, false)]);
        f.clear();
        assert!(!f.active());
        assert!(f.current().is_none());
        f.step(1, &p);
        assert_eq!(f.current, 0);
    }

    #[test]
    fn new_output_keeps_the_current_match_where_it_was() {
        let mut p = pane(40, 10, "one hit\r\ntwo hit\r\n");
        let mut f = Found::default();
        f.set(&p, "hit");
        f.step(-1, &p);
        assert_eq!(f.current().unwrap().start.row, 0);
        p.feed(b"three hit\r\n");
        f.refresh(&p);
        assert_eq!(f.matches.len(), 3);
        assert_eq!(f.current().unwrap().start.row, 0, "still the first");
        // nothing found any more: no current match
        p.feed(b"\x1b[2J\x1b[3J\x1b[H");
        f.refresh(&p);
        assert!(f.current().is_none());
    }

    #[test]
    fn the_current_match_stays_on_its_line_while_full_history_drops_rows() {
        let mut p = Pane::new(40, 10);
        let fill = crate::term::HISTORY + 2000;
        for i in 0..fill {
            p.feed(format!("line {i} hit\r\n").as_bytes());
        }
        let mut f = Found::default();
        f.set(&p, "hit");
        // back 100 matches from the newest
        for _ in 0..100 {
            f.step(-1, &p);
        }
        let was = p.row_text(f.current().unwrap().start.row);
        // more output: the oldest history rows go, every row moves up
        for i in 0..25 {
            p.feed(format!("more {i} hit\r\n").as_bytes());
        }
        f.refresh(&p);
        assert_eq!(p.row_text(f.current().unwrap().start.row), was);
    }

    #[test]
    fn only_the_newest_matches_are_kept() {
        let mut p = Pane::new(80, 10);
        for _ in 0..300 {
            p.feed(&[b'a'; 79]);
            p.feed(b"\r\n");
        }
        let m = search(&p, "a");
        assert_eq!(m.len(), MAX_MATCHES);
        assert_eq!(m.last().unwrap().start.row, 299);
    }
}
