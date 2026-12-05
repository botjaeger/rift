//! The phone's `term_digest` (`conn::digest`) is a copy of the desktop's
//! (`rift_pty::stream::text_lines` / `text_digest`): the crate cannot use
//! the desktop's, so the two are held equal here over content that
//! exercises every rule (wide characters, leading spacers, wrapped rows,
//! combining marks, history, the alternate screen).

use rift_mobile::Pane;
use rift_mobile::conn::digest;

#[test]
fn the_phones_digest_is_the_desktops() {
    let mut p = Pane::new(12, 4);
    let mut bytes = String::new();
    for i in 0..40 {
        bytes.push_str(&format!("line {i} e\u{301}\r\n"));
    }
    // wraps, a wide character that does not fit (leading spacer), emoji
    bytes.push_str("abcdefghijk\u{65e5}\u{672c} \u{1f600}x\r\n");
    bytes.push_str("0123456789abcdefghij");
    p.feed(bytes.as_bytes());
    let check = |p: &Pane, what: &str| {
        assert_eq!(
            digest::text_lines(&p.term, digest::HISTORY),
            rift_pty::stream::text_lines(&p.term, digest::HISTORY),
            "{what}"
        );
        assert_eq!(
            digest::text_digest(&p.term, digest::HISTORY),
            rift_pty::stream::text_digest(&p.term, digest::HISTORY),
            "{what}"
        );
    };
    check(&p, "primary");
    for history in [0, 3] {
        assert_eq!(
            digest::text_digest(&p.term, history),
            rift_pty::stream::text_digest(&p.term, history),
            "history {history}"
        );
    }
    p.feed(b"\x1b[?1049h\x1b[2;3Hfull screen");
    check(&p, "alternate screen");
}
