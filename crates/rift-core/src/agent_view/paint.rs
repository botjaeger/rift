//! The rows of a feed written to a terminal. Each row is printed once and
//! then stays; only rows from the first changed one on are written again,
//! with the cursor moved up to it. A change above the screen cannot be
//! reached, so there the whole view is written again.

use super::feed::Feed;
use super::render::{MIN_COLS, Page, Size};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

/// What to write to the terminal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Paint {
    Nothing,
    /// Goes after what was written before.
    Update(Vec<u8>),
    /// Clears the screen and the scrollback, then has everything.
    Repaint(Vec<u8>),
}

#[derive(Debug)]
struct Drawn {
    uid: u64,
    rev: u32,
    rows: Vec<String>,
    /// One hash a row.
    marks: Vec<u64>,
}

/// Keeps one terminal showing one feed.
#[derive(Debug)]
pub struct Painter {
    size: Size,
    /// The items' rows as last laid out.
    items: Vec<Drawn>,
    /// The rows in the terminal; `None` before the first paint.
    shown: Option<Vec<u64>>,
    /// The screen row the cursor is in: that of the last row.
    cursor: usize,
}

impl Painter {
    pub fn new(size: Size) -> Painter {
        Painter {
            size,
            items: Vec::new(),
            shown: None,
            cursor: 0,
        }
    }

    pub fn size(&self) -> Size {
        self.size
    }

    /// The terminal has another size: the next paint is a repaint.
    pub fn resize(&mut self, size: Size) {
        if size != self.size {
            *self = Painter::new(size);
        }
    }

    /// The terminal lost what it showed: the next paint is a repaint.
    pub fn reset(&mut self) {
        self.shown = None;
    }

    /// Bring the terminal up to date. Afterwards it has the rows of
    /// [`super::render()`] and the cursor after the last one. When the view
    /// got shorter, empty rows stay below it until new ones fill them.
    pub fn paint(&mut self, feed: &Feed) -> Paint {
        self.lay_out(feed);
        let page = Page::new(self.size);
        let (head, tail) = (page.head(feed), page.tail(feed));
        let (head_marks, tail_marks) = (marks(&head), marks(&tail));
        let mut rows: Vec<&String> = Vec::new();
        let mut new: Vec<u64> = Vec::new();
        rows.extend(&head);
        new.extend(&head_marks);
        for item in &self.items {
            rows.extend(&item.rows);
            new.extend(&item.marks);
        }
        rows.extend(&tail);
        new.extend(&tail_marks);
        if rows.first().is_some_and(|r| r.is_empty()) {
            rows.remove(0);
            new.remove(0);
        }

        let height = self.size.rows.max(1);
        let old = self.shown.as_deref();
        let paint = match old {
            Some(old) if old == new => Paint::Nothing,
            Some(old) if !old.is_empty() && !new.is_empty() && self.size.cols >= MIN_COLS => {
                let same = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
                // the last row is written again when only rows below it go
                let from = same.min(new.len() - 1);
                let last = old.len() - 1;
                let up = last.saturating_sub(from);
                if up > self.cursor {
                    Paint::Repaint(repaint(&rows))
                } else {
                    let mut out = String::from("\x1b[?2026h\r");
                    if from > last {
                        out.push('\n');
                        self.cursor += 1;
                    } else {
                        if up > 0 {
                            out.push_str(&format!("\x1b[{up}A"));
                        }
                        out.push_str("\x1b[J");
                        self.cursor -= up;
                    }
                    push_rows(&mut out, &rows[from..]);
                    out.push_str("\x1b[?2026l");
                    self.cursor = (self.cursor + new.len() - from - 1).min(height - 1);
                    self.shown = Some(new);
                    return Paint::Update(out.into_bytes());
                }
            }
            _ => Paint::Repaint(repaint(&rows)),
        };
        if matches!(paint, Paint::Repaint(_)) {
            self.cursor = new.len().saturating_sub(1).min(height - 1);
            self.shown = Some(new);
        }
        paint
    }

    /// Lay out the items that are new or changed.
    fn lay_out(&mut self, feed: &Feed) {
        let page = Page::new(self.size);
        let old = std::mem::take(&mut self.items);
        let mut old: HashMap<u64, Drawn> = old.into_iter().map(|d| (d.uid, d)).collect();
        for item in feed.items() {
            let known = old.remove(&item.uid).filter(|d| d.rev == item.rev);
            self.items.push(known.unwrap_or_else(|| {
                let rows = page.item(item);
                Drawn {
                    uid: item.uid,
                    rev: item.rev,
                    marks: marks(&rows),
                    rows,
                }
            }));
        }
    }
}

fn marks(rows: &[String]) -> Vec<u64> {
    let mark = |row: &String| {
        let mut h = DefaultHasher::new();
        row.hash(&mut h);
        h.finish()
    };
    rows.iter().map(mark).collect()
}

fn push_rows(out: &mut String, rows: &[&String]) {
    for (n, row) in rows.iter().enumerate() {
        if n > 0 {
            out.push_str("\r\n");
        }
        out.push_str(row);
    }
}

fn repaint(rows: &[&String]) -> Vec<u8> {
    // the clear of the screen may move it to the scrollback: that goes last
    let mut out = String::from("\x1b[?2026h\x1b[0m\x1b[2J\x1b[3J\x1b[H");
    push_rows(&mut out, rows);
    out.push_str("\x1b[?2026l");
    out.into_bytes()
}
