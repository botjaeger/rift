//! One followed pane: alacritty's `Term` fed with the desktop's bytes.
//!
//! The phone's `Term` is the same vendored alacritty the desktop runs, fed
//! the same bytes at the same size, so its grid and scrollback are the
//! desktop's. Scrolling reads this grid; it never asks the computer.

use alacritty_terminal::event::VoidListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::{Config, Term, TermMode};
use alacritty_terminal::vte::ansi::Processor;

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
    /// Painted from a stored snapshot (snapshot.rs), not the computer's
    /// bytes: shown until the stream's repaint replaces it, and never
    /// stored again as if it were current.
    pub restored: bool,
}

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
        let config = Config {
            scrolling_history: rift_remote::stream_history_cap(desktop),
            ..Config::default()
        };
        let size = Size::bounded(cols, rows);
        Pane {
            term: Term::new(config, &size, VoidListener),
            parser: Processor::new(),
            generation: 0,
            held: Vec::new(),
            restored: false,
        }
    }

    /// Output bytes, in stream order.
    pub fn feed(&mut self, bytes: &[u8]) {
        if self.term.selection.is_some() {
            if self.held.len() + bytes.len() <= HOLD_MAX {
                self.held.extend_from_slice(bytes);
                return;
            }
            self.term.selection = None;
        }
        self.release();
        self.parser.advance(&mut self.term, bytes);
        self.generation += 1;
    }

    /// Applies the output held while a selection was up (a no-op while one
    /// still is).
    pub fn release(&mut self) {
        if self.held.is_empty() || self.term.selection.is_some() {
            return;
        }
        let held = std::mem::take(&mut self.held);
        self.parser.advance(&mut self.term, &held);
        self.generation += 1;
    }

    /// The desktop resized the pane (in stream order).
    pub fn resize(&mut self, cols: usize, rows: usize) {
        // stream order: what was held comes before the new size
        self.term.selection = None;
        self.release();
        // as the desktop resizes the pane (rift-pty's resize_grid): an alt
        // screen is cut or padded, so a program that redraws only what
        // changed leaves the same cells here as on the computer
        self.term.resize_keeping_alt(Size::bounded(cols, rows));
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
