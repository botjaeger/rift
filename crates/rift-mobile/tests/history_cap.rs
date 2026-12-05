//! The phone's terminal keeps as much history as the desktop's pane
//! (`stream_start`'s `scrollback`, `term::history_cap`): a resize that
//! pushes rows into history and pulls them back out at the cap drops the
//! same rows on both, so the compared rows stay equal.

use rift_mobile::Pane;
use rift_mobile::conn::digest::{HISTORY, text_digest};
use rift_pty::alacritty_terminal::event::VoidListener;
use rift_pty::alacritty_terminal::term::Term;
use rift_pty::alacritty_terminal::vte::ansi::Processor;
use rift_pty::stream::{replica_config, resize_grid};

/// A desktop pane keeping `scrollback` rows and the phone told so, both fed
/// past the cap, then shrunk by ten rows and grown back.
fn round_trip(scrollback: usize) -> (String, String) {
    let (cols, rows) = (60, 40);
    let mut desktop = Term::new(
        replica_config(scrollback),
        &rift_pty::GridSize { cols, rows },
        VoidListener,
    );
    let mut parser: Processor = Processor::new();
    let mut phone = Pane::with_scrollback(cols, rows, Some(scrollback as u32));
    let mut bytes = Vec::new();
    for i in 0..scrollback + HISTORY + 2000 {
        bytes.extend_from_slice(format!("line {i}\r\n").as_bytes());
    }
    parser.advance(&mut desktop, &bytes);
    phone.feed(&bytes);
    for r in [rows - 10, rows] {
        resize_grid(&mut desktop, cols, r);
        phone.resize(cols, r);
    }
    (
        text_digest(&desktop, HISTORY),
        text_digest(&phone.term, HISTORY),
    )
}

#[test]
fn a_resize_at_the_cap_keeps_the_phones_rows_the_desktops() {
    // the default (more than the phone keeps), one just past the compared
    // rows, and one below them
    for scrollback in [10_000, HISTORY + 4, 1000] {
        let (desktop, phone) = round_trip(scrollback);
        assert_eq!(desktop, phone, "scrollback {scrollback}");
    }
}

#[test]
fn the_phone_keeps_the_desktops_history_up_to_its_most() {
    use rift_remote::stream_history_cap as history_cap;
    let most = HISTORY + rift_remote::STREAM_MAX_ROWS as usize;
    assert_eq!(history_cap(None), most);
    assert_eq!(history_cap(Some(1000)), 1000);
    assert_eq!(history_cap(Some(0)), 0);
    assert_eq!(history_cap(Some(u32::MAX)), most);
}
