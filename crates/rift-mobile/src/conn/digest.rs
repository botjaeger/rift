//! A terminal's text and its digest, exactly as the desktop's `dump` prints
//! `term_digest` (`rift_pty::stream::text_lines` / `text_digest`): equal
//! terminals have equal digests, so a phone's copy is checked against the
//! window's.

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::{Term, TermMode};

/// History rows compared (the repaint's limit).
pub const HISTORY: usize = rift_remote::STREAM_HISTORY;

/// The last `history` history rows and the screen (trailing blanks cut,
/// `⏎` after a row that wraps), then the cursor and which screen shows.
pub fn text_lines<L>(term: &Term<L>, history: usize) -> Vec<String> {
    let grid = term.grid();
    let cols = grid.columns();
    let from = -(grid.history_size().min(history) as i32);
    let mut out: Vec<String> = (from..grid.screen_lines() as i32)
        .map(|l| {
            let row = &grid[Line(l)];
            let mut s: String = (0..cols)
                .filter(|&c| !row[Column(c)].flags.contains(Flags::WIDE_CHAR_SPACER))
                .map(|c| {
                    let cell = &row[Column(c)];
                    if cell.flags.contains(Flags::LEADING_WIDE_CHAR_SPACER) {
                        " ".to_string()
                    } else {
                        cell_text(cell)
                    }
                })
                .collect::<String>()
                .trim_end()
                .to_string();
            if row[Column(cols - 1)].flags.contains(Flags::WRAPLINE) {
                s.push('⏎');
            }
            s
        })
        .collect();
    let c = grid.cursor.point;
    out.push(format!(
        "cursor {},{} alt={} size {}x{}",
        c.line.0,
        c.column.0,
        term.mode().contains(TermMode::ALT_SCREEN),
        cols,
        grid.screen_lines()
    ));
    out
}

/// FNV-1a over [`text_lines`], hex.
pub fn text_digest<L>(term: &Term<L>, history: usize) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for line in text_lines(term, history) {
        for b in line.bytes().chain(std::iter::once(b'\n')) {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{h:016x}")
}

fn cell_text(c: &Cell) -> String {
    let mut s = String::new();
    s.push(c.c);
    if let Some(z) = c.zerowidth() {
        s.extend(z.iter());
    }
    s
}
