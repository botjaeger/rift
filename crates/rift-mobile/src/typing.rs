//! Instant typing echo on the phone: what the person types shows at once
//! while the computer's answer is slow ([`rift_echo`], as on the desktop).
//!
//! A guess is paint. The stream, the stored snapshot and the text digest
//! never see one: only a view's look at the terminal ([`Shown`]) has it
//! on the grid, and takes it off again before the lock is given back.

use std::ops::{Deref, DerefMut};
use std::sync::MutexGuard;
use std::time::Instant;

use alacritty_terminal::grid::Row as GridRow;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::Cell as GridCell;
use rift_echo::{Echo, Overlay, Row, Show};
use rift_remote::{Key, KeyBase};

use crate::term::Pane;

/// A terminal's guesses.
#[derive(Default)]
pub struct Typing {
    echo: Echo,
    /// What a view draws over the cursor's row.
    guess: Option<Overlay>,
    /// When `guess` may change without output, in ms of [`Typing::now`].
    due: Option<u64>,
    /// The program's own row and cursor while the guess is on the grid.
    under: Option<Under>,
    start: Option<Instant>,
    /// Tests set the time.
    #[cfg(test)]
    clock: Option<u64>,
}

struct Under {
    line: Line,
    row: GridRow<GridCell>,
    cursor: Column,
}

impl Typing {
    fn now(&mut self) -> u64 {
        #[cfg(test)]
        if let Some(now) = self.clock {
            return now;
        }
        let start = self.start.get_or_insert_with(Instant::now);
        start.elapsed().as_millis() as u64
    }
}

/// The bytes the guesses know a key by; other keys do something unknown.
pub(crate) fn key_bytes(name: &str) -> Option<&'static [u8]> {
    let base = Key::parse(name)?;
    let bytes: &[u8] = match base.base {
        KeyBase::Backspace => b"\x7f",
        KeyBase::Left => b"\x1b[D",
        KeyBase::Right => b"\x1b[C",
        _ => return None,
    };
    (base == Key::plain(base.base)).then_some(bytes)
}

impl Pane {
    /// What was typed (`None`: input whose effect is unknown) is on its way
    /// to the program.
    pub fn typed(&mut self, input: Option<&[u8]>) {
        self.take_guess_off();
        let now = self.typing.now();
        match input.filter(|_| self.term.selection.is_none()) {
            Some(bytes) => {
                let row = Row::of(&self.term, self.scrolled);
                self.typing.echo.typed(bytes, row, now);
            }
            None => self.typing.echo.other_input(now),
        }
        self.guess_again(now);
    }

    /// The program's output is on the grid.
    pub(crate) fn typing_seen(&mut self) {
        if self.typing.echo.waiting() == 0 {
            return;
        }
        self.take_guess_off();
        let now = self.typing.now();
        // the screen stands still under a selection: it tells nothing
        if self.term.selection.is_none() {
            let row = Row::of(&self.term, self.scrolled);
            self.typing.echo.seen(row.as_ref(), now);
        }
        self.guess_again(now);
    }

    /// Another size: the row the guesses stand on is laid out again.
    pub(crate) fn typing_reset(&mut self) {
        self.take_guess_off();
        self.typing.echo.reset();
        self.guess_again(0);
    }

    fn guess_again(&mut self, now: u64) {
        let guess = self.typing.echo.overlay(Show::WhenSlow, now);
        self.typing.due = self.typing.echo.due(now);
        if guess != self.typing.guess {
            self.typing.guess = guess;
            // the views draw again, and lay the rows out again
            self.generation += 1;
        }
    }

    /// Once a frame: a guess turns late, or goes without an answer.
    pub fn typing_tick(&mut self) {
        if let Some(due) = self.typing.due
            && self.typing.now() >= due
        {
            self.typing_seen();
        }
    }

    /// The guess is on the grid now.
    pub(crate) fn guessing(&self) -> bool {
        self.typing.under.is_some()
    }

    fn put_guess_on(&mut self) {
        let Some(guess) = &self.typing.guess else {
            return;
        };
        if self.typing.under.is_some() || self.term.selection.is_some() {
            return;
        }
        let Some(line) = guess
            .abs
            .checked_sub(self.scrolled)
            .filter(|&l| l < self.screen_rows() as u64)
        else {
            return;
        };
        let cols = self.cols();
        if guess.cursor >= cols || guess.cells.iter().any(|c| c.col >= cols) {
            return;
        }
        let line = Line(line as i32);
        let grid = self.term.grid_mut();
        let row = guess.on(&grid[line]);
        let under = Under {
            line,
            row: std::mem::replace(&mut grid[line], row),
            cursor: grid.cursor.point.column,
        };
        if !guess.painted {
            grid.cursor.point.column = Column(guess.cursor);
        }
        self.typing.under = Some(under);
    }

    /// Before anything else changes the grid.
    pub(crate) fn take_guess_off(&mut self) {
        if let Some(under) = self.typing.under.take() {
            let grid = self.term.grid_mut();
            grid[under.line] = under.row;
            grid.cursor.point.column = under.cursor;
        }
    }
}

/// A terminal as a view shows it: with the guess, until dropped.
pub struct Shown<'a>(MutexGuard<'a, Pane>);

impl<'a> Shown<'a> {
    pub fn new(mut pane: MutexGuard<'a, Pane>) -> Shown<'a> {
        pane.put_guess_on();
        Shown(pane)
    }
}

impl Drop for Shown<'_> {
    fn drop(&mut self) {
        self.0.take_guess_off();
    }
}

impl Deref for Shown<'_> {
    type Target = Pane;
    fn deref(&self) -> &Pane {
        &self.0
    }
}

impl DerefMut for Shown<'_> {
    fn deref_mut(&mut self) -> &mut Pane {
        &mut self.0
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use alacritty_terminal::term::cell::Flags;

    /// A pane at a remote prompt whose program answers 200 ms after a key.
    fn slow() -> Mutex<Pane> {
        let mut p = Pane::new(30, 6);
        p.feed(b"me@server1:~$ ");
        at(&mut p, 1_000);
        p.typed(Some(b"l"));
        at(&mut p, 1_200);
        p.feed(b"l");
        Mutex::new(p)
    }

    fn at(p: &mut Pane, now: u64) {
        p.typing.clock = Some(now);
    }

    fn typed(pane: &Mutex<Pane>, now: u64, input: &[u8]) {
        let mut p = pane.lock().unwrap();
        at(&mut p, now);
        p.typed(Some(input));
    }

    fn shown(pane: &Mutex<Pane>) -> (String, usize) {
        let p = Shown::new(pane.lock().unwrap());
        (
            p.row_text(crate::view::cursor_row(&p)),
            p.term.grid().cursor.point.column.0,
        )
    }

    fn fed(pane: &Mutex<Pane>) -> (String, usize) {
        let p = pane.lock().unwrap();
        (
            p.row_text(crate::view::cursor_row(&p)),
            p.term.grid().cursor.point.column.0,
        )
    }

    #[test]
    fn a_view_shows_a_letter_before_its_answer_and_the_terminal_never_has_it() {
        let pane = slow();
        let digest = crate::view::digest(&pane.lock().unwrap());
        let before = pane.lock().unwrap().generation;
        typed(&pane, 1_300, b"s");
        assert!(pane.lock().unwrap().generation > before, "drawn again");
        assert_eq!(shown(&pane), ("me@server1:~$ ls".into(), 16));
        assert_eq!(fed(&pane), ("me@server1:~$ l".into(), 15));
        assert_eq!(crate::view::digest(&pane.lock().unwrap()), digest);
        // the answer: the program's own letter, nothing left over
        let mut p = pane.lock().unwrap();
        at(&mut p, 1_500);
        p.feed(b"s");
        drop(p);
        assert_eq!(shown(&pane), fed(&pane));
        assert_eq!(fed(&pane).0, "me@server1:~$ ls");
    }

    #[test]
    fn a_fast_link_a_password_and_an_unknown_key_show_no_guess() {
        let mut p = Pane::new(30, 6);
        p.feed(b"$ ");
        at(&mut p, 1_000);
        p.typed(Some(b"l"));
        at(&mut p, 1_010);
        p.feed(b"l");
        let quick = Mutex::new(p);
        typed(&quick, 1_300, b"s");
        assert_eq!(shown(&quick), fed(&quick));

        let secret = slow();
        {
            let mut p = secret.lock().unwrap();
            at(&mut p, 1_300);
            p.typed(None);
            at(&mut p, 1_500);
            p.feed(b"\r\nPassword: ");
        }
        for (n, key) in [b"h", b"u", b"s", b"h"].into_iter().enumerate() {
            typed(&secret, 2_500 + n as u64 * 300, key);
            let p = Shown::new(secret.lock().unwrap());
            assert_eq!(p.row_text(1), "Password:");
            assert!(!p.guessing());
        }
    }

    #[test]
    fn a_late_answer_underlines_the_guess_without_any_output() {
        let pane = slow();
        typed(&pane, 1_300, b"s");
        let underlined = |pane: &Mutex<Pane>| {
            let p = Shown::new(pane.lock().unwrap());
            p.term.grid()[Line(0)][Column(15)]
                .flags
                .contains(Flags::UNDERLINE)
        };
        assert!(!underlined(&pane));
        let before = {
            let mut p = pane.lock().unwrap();
            at(&mut p, 1_800);
            let before = p.generation;
            p.typing_tick();
            assert!(p.generation > before, "the view draws again");
            p.generation
        };
        assert!(underlined(&pane));
        // no answer at all: the guess goes
        let mut p = pane.lock().unwrap();
        at(&mut p, 7_000);
        p.typing_tick();
        assert!(p.generation > before);
        drop(p);
        assert_eq!(shown(&pane), fed(&pane));
    }

    #[test]
    fn output_let_go_under_a_views_look_is_not_undone() {
        let pane = slow();
        // selected, with output held back, and then let go while shown
        {
            let mut p = Shown::new(pane.lock().unwrap());
            p.select_word(crate::select::Cell { row: 0, col: 0 })
                .unwrap();
        }
        pane.lock().unwrap().feed(b"\r\nmore\r\n$ ");
        typed(&pane, 1_300, b"s");
        assert_eq!(shown(&pane), fed(&pane), "a selection holds the picture");
        Shown::new(pane.lock().unwrap()).clear_selection();
        let p = pane.lock().unwrap();
        assert_eq!((p.row_text(1), p.row_text(2)), ("more".into(), "$".into()));
        drop(p);

        // the guess is on the grid when output arrives under the same lock
        let pane = slow();
        typed(&pane, 1_300, b"s");
        let mut p = Shown::new(pane.lock().unwrap());
        assert!(p.guessing());
        p.feed(b"\x1b[2J\x1b[Hnew screen");
        drop(p);
        assert_eq!(fed(&pane), ("new screen".into(), 10));
        // and when the size changes
        typed(&pane, 2_000, b"x");
        Shown::new(pane.lock().unwrap()).resize(20, 4);
        assert_eq!(fed(&pane).0, "new screen");
    }

    #[test]
    fn a_wide_letter_and_backspace_are_guessed() {
        let pane = slow();
        typed(&pane, 1_300, "語".as_bytes());
        assert_eq!(shown(&pane), ("me@server1:~$ l語".into(), 17));
        typed(&pane, 1_310, key_bytes("backspace").unwrap());
        typed(&pane, 1_320, key_bytes("backspace").unwrap());
        assert_eq!(shown(&pane), ("me@server1:~$".into(), 14));
        assert_eq!(fed(&pane), ("me@server1:~$ l".into(), 15));
        for unknown in ["enter", "ctrl+left", "tab", "up", "nonsense"] {
            assert!(key_bytes(unknown).is_none(), "{unknown}");
        }
    }
}
