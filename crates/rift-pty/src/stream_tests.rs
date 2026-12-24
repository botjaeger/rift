//! Tests of [`super`]: repaint round trips over esctest-like fixtures, and a
//! stream followed while the pane keeps writing and resizing.

use super::*;

const HISTORY: usize = 10_000;

/// Feed `bytes` to a pane-like replica, repaint it, feed the repaint to a
/// fresh one; the two must be equal.
fn round_trip_at(cols: usize, rows: usize, bytes: &[u8]) -> (Replica, Replica) {
    let mut a = Replica::new(cols, rows, HISTORY);
    a.feed(bytes);
    a.flush_sync();
    let rp = repaint(a.term(), MAX_REPAINT_HISTORY, a.parser().preceding);
    let mut b = Replica::new(cols, rows, HISTORY);
    b.feed(&rp);
    let d = differences(a.term(), b.term(), MAX_REPAINT_HISTORY);
    assert!(
        d.is_empty(),
        "repaint differs: {d:#?}\nrepaint: {:?}",
        String::from_utf8_lossy(&rp)
    );
    assert_eq!(a.parser().preceding, b.parser().preceding, "REP character");
    (a, b)
}

fn round_trip(bytes: &[u8]) -> (Replica, Replica) {
    round_trip_at(20, 6, bytes)
}

/// Both replicas take `more` alike after the round trip.
fn then_same(mut pair: (Replica, Replica), more: &[u8]) {
    pair.0.feed(more);
    pair.1.feed(more);
    let d = differences(pair.0.term(), pair.1.term(), MAX_REPAINT_HISTORY);
    assert!(d.is_empty(), "after {more:?}: {d:#?}");
}

#[test]
fn plain_text_and_history() {
    let mut s = String::new();
    for i in 1..=300 {
        s.push_str(&format!("line {i}\r\n"));
    }
    s.push_str("$ ");
    let pair = round_trip(s.as_bytes());
    assert_eq!(pair.1.term().grid().history_size(), 295);
    then_same(pair, b"more\r\n\x1b[3A\x1b[2Kx");
}

#[test]
fn wrapped_lines_keep_their_flags() {
    let long = "abcdefghij".repeat(7);
    let s = format!("{long}\r\nshort\r\n{long}");
    let pair = round_trip(s.as_bytes());
    // the resize reflows the wrapped lines the same way on both
    let (mut a, mut b) = pair;
    a.resize(13, 6);
    b.resize(13, 6);
    assert!(differences(a.term(), b.term(), MAX_REPAINT_HISTORY).is_empty());
}

#[test]
fn alternate_screen_over_its_saved_primary() {
    let s = "\x1b[31mred\x1b[0m prompt\r\nline two\x1b[5;3H\x1b[1mbold\
             \x1b[?1049h\x1b[44m\x1b[2J\x1b[1;1Htop bar\x1b[6;1H\x1b[7mstatus\x1b[0m\x1b[3;4Hcur";
    let pair = round_trip(s.as_bytes());
    assert!(pair.1.term().mode().contains(TermMode::ALT_SCREEN));
    // leaving it restores the primary and its cursor on both
    then_same(pair, b"\x1b[?1049lafter");
}

#[test]
fn alternate_screen_decsc_and_scroll_region() {
    let s = "x\x1b[?1049h\x1b[2;5r\x1b[4;2Hsaved\x1b[32m\x1b7\x1b[1;1Hhome\x1b[0m\x1b[3;1H";
    let pair = round_trip(s.as_bytes());
    then_same(pair, b"\x1b8z\n\n\n\nscrolls in region\x1b[?1049l");
}

#[test]
fn wide_characters_and_emoji() {
    let s = "日本語 👍🏽 🇯🇵 👨\u{200d}👩\u{200d}👧 e\u{301} ❤\u{fe0f} ☺\u{fe0e}\r\n\
             123456789012345678日本\r\n12345678901234567890";
    let pair = round_trip(s.as_bytes());
    then_same(pair, "\r\n漢字".as_bytes());
}

#[test]
fn a_wide_character_that_did_not_fit_leaves_a_leading_spacer() {
    let s = "1234567890123456789日x";
    let (a, b) = round_trip(s.as_bytes());
    let row = &a.term().grid()[Line(0)];
    assert!(
        row[Column(19)]
            .flags
            .contains(Flags::LEADING_WIDE_CHAR_SPACER)
    );
    then_same((a, b), b"y");
}

#[test]
fn the_last_row_wraps_into_a_row_scrolled_away() {
    // a line wraps across the bottom, then the screen scrolls down: the
    // last row keeps its wrap flag with nothing below
    let long = "abcdefghij".repeat(3);
    let s = format!("top\x1b[5;1H{long}\x1b[1T");
    let (a, b) = round_trip(s.as_bytes());
    assert!(
        a.term().grid()[Line(5)][Column(19)]
            .flags
            .contains(Flags::WRAPLINE)
    );
    then_same((a, b), b"\x1b[5;1Hwrapped\x1b[6;1Hx");
    // the row above wraps into it as well
    let s = format!("\x1b[4;1H{}\x1b[1T", "abcdefghij".repeat(5));
    round_trip(s.as_bytes());
    // and with wide characters at the edges
    let s = "\x1b[5;1H1234567890123456789日本\x1b[1T";
    round_trip(s.as_bytes());
    let s = "\x1b[4;1H1234567890123456789日1234567890123456789日x\x1b[1T";
    round_trip(s.as_bytes());
}

#[test]
fn characters_written_apart_stay_apart() {
    // a regional indicator, a skin tone and a lone VS16 each written after
    // a cursor motion: separate cells, not joined to what is left of them
    let s = "🇯\x1b[1;3H🇵\x1b[2;1H👍\x1b[2;3H🏽\x1b[3;1Ha\x1b[3;2H\u{fe0f}b";
    round_trip(s.as_bytes());
}

#[test]
fn every_sgr_attribute_and_colour() {
    let mut s = String::new();
    for (i, a) in [
        "1", "2", "3", "4", "4:2", "4:3", "4:4", "4:5", "5", "7", "8", "9", "1;3;4",
    ]
    .iter()
    .enumerate()
    {
        s.push_str(&format!("\x1b[0;{a}m{i}"));
    }
    s.push_str("\r\n");
    for c in 30..38 {
        s.push_str(&format!("\x1b[{c};{}mA", c + 10));
    }
    for c in 90..98 {
        s.push_str(&format!("\x1b[{c};{}mB", c + 10));
    }
    s.push_str("\r\n\x1b[0m");
    for i in [0, 7, 16, 100, 231, 255] {
        s.push_str(&format!("\x1b[38;5;{i};48;5;{}mC", 255 - i));
    }
    s.push_str("\x1b[38;2;1;2;3;48;2;250;128;0mT\x1b[4;58;2;9;8;7mU\x1b[58;5;99mV");
    s.push_str("\x1b[0m\r\n\x1b[41m\x1b[Kbce row\x1b[0m");
    // the pen stays set for what follows
    s.push_str("\x1b[1;35;48;5;22m");
    let pair = round_trip(s.as_bytes());
    then_same(pair, b"pen\x1b[K");
}

#[test]
fn scroll_region_and_origin_mode() {
    let s = "a\r\nb\r\nc\x1b[2;5r\x1b[?6h\x1b[2;3Hin";
    let pair = round_trip(s.as_bytes());
    assert!(pair.1.term().mode().contains(TermMode::ORIGIN));
    then_same(pair, b"\x1b[1;1Hhome\n\n\n\n\nscrolled");
}

#[test]
fn decsc_saved_cursor() {
    let s = "\x1b[3;7H\x1b[1;33m\x1b(0\x1b7\x1b(B\x1b[0m\x1b[1;1Hq";
    let pair = round_trip(s.as_bytes());
    then_same(pair, b"\x1b8qqq");
}

#[test]
fn decsc_in_origin_mode() {
    let s = "\x1b[2;5r\x1b[?6h\x1b[2;2H\x1b7\x1b[?6l\x1b[r\x1b[6;1Hend";
    let pair = round_trip(s.as_bytes());
    then_same(pair, b"\x1b8o\x1b[1;1Hh");
}

#[test]
fn pending_wrap_at_the_last_column() {
    let s = "\x1b[3;1H12345678901234567890";
    let (a, b) = round_trip(s.as_bytes());
    assert!(a.term().grid().cursor.input_needs_wrap);
    then_same((a, b), b"wrapped");
}

#[test]
fn pending_wrap_after_a_wide_character() {
    let s = "\x1b[2;1H123456789012345678日";
    let (a, b) = round_trip(s.as_bytes());
    assert!(a.term().grid().cursor.input_needs_wrap);
    then_same((a, b), b"w");
}

#[test]
fn line_drawing_charset_active() {
    // G0 line drawing, G1 UK, G1 invoked (SO)
    let s = "\x1b(0lqqk\x1b)A\x0e#\x0f#\x0e";
    let pair = round_trip(s.as_bytes());
    assert_eq!(pair.1.term().active_charset(), CharsetIndex::G1);
    then_same(pair, b"#\x0fqx");
}

#[test]
fn tab_stops_changed() {
    let s = "\x1b[3g\x1b[1;4H\x1bH\x1b[1;11H\x1bH\x1b[2;1H";
    let pair = round_trip(s.as_bytes());
    then_same(pair, b"\ta\tb\tc");
}

#[test]
fn mouse_focus_paste_and_key_modes() {
    for modes in [
        "\x1b[?1000h\x1b[?1006h",
        "\x1b[?1002h\x1b[?1005h",
        "\x1b[?1003h\x1b[?1004h\x1b[?2004h",
        "\x1b[?1h\x1b=\x1b[?25l\x1b[?7l\x1b[?1007l",
        "\x1b[4h\x1b[20h\x1b[?5h\x1b[5 q",
    ] {
        round_trip(format!("text{modes}").as_bytes());
    }
}

#[test]
fn insert_mode_applies_after_the_repaint() {
    let pair = round_trip(b"abcdef\x1b[1;2H\x1b[4h");
    then_same(pair, b"XY");
}

#[test]
fn hyperlinks() {
    let s = "\x1b]8;id=a1;https://example.com/a\x1b\\link\x1b]8;;\x1b\\ plain \
             \x1b]8;;https://example.com/b\x1b\\anon\x1b]8;;\x1b\\\r\n\
             \x1b]8;;https://example.com/c\x1b\\open";
    let pair = round_trip(s.as_bytes());
    then_same(pair, b" still linked\x1b]8;;\x1b\\ not");
}

#[test]
fn palette_overrides() {
    let s = "\x1b]4;1;rgb:ff/00/80\x1b\\\x1b]4;200;rgb:01/02/03\x07\
             \x1b]10;rgb:aa/bb/cc\x1b\\\x1b]11;rgb:11/22/33\x1b\\\x1b]12;rgb:de/ad/be\x1b\\x";
    round_trip(s.as_bytes());
}

#[test]
fn margins_protection_and_cursor_style() {
    let s = "\x1b[?69h\x1b[3;10s\x1b[1\"qguard\x1b[0\"q free\x1b[3 q";
    let pair = round_trip(s.as_bytes());
    then_same(pair, b"\x1b[1;1Hx\x1b[?69l");
}

#[test]
fn rep_repeats_the_same_character() {
    let pair = round_trip(b"ab\x1b[3;3Hq\x1b[1;1H");
    then_same(pair, b"\x1b[3b");
}

#[test]
fn a_large_history_is_cut_at_the_limit() {
    let mut s = String::new();
    for i in 0..6000 {
        s.push_str(&format!("{i}\r\n"));
    }
    let mut a = Replica::new(20, 6, HISTORY);
    a.feed(s.as_bytes());
    let rp = repaint(a.term(), MAX_REPAINT_HISTORY, None);
    let mut b = Replica::new(20, 6, HISTORY);
    b.feed(&rp);
    assert_eq!(b.term().grid().history_size(), MAX_REPAINT_HISTORY);
    assert!(differences(a.term(), b.term(), MAX_REPAINT_HISTORY).is_empty());
}

/// The negative control's subject: a mode the repaint must carry.
#[test]
fn a_dropped_mode_is_seen() {
    let mut a = Replica::new(20, 6, HISTORY);
    a.feed(b"x\x1b[?2004h");
    let mut b = Replica::new(20, 6, HISTORY);
    b.feed(b"x");
    assert!(!differences(a.term(), b.term(), 100).is_empty());
}

// ----------------------------------------------------------- live stream --

/// A tiny pane: a term behind the lock the reader uses, fed like
/// `session::feed` feeds it (bytes recorded under the term lock).
struct Pane {
    term: Arc<FairMutex<Term<VoidListener>>>,
    log: Arc<StreamLog>,
    parser: vte::ansi::Processor,
    scrolled: u64,
}

impl Pane {
    fn new(cols: usize, rows: usize) -> Pane {
        Pane {
            term: Arc::new(FairMutex::new(Term::new(
                replica_config(HISTORY),
                &crate::GridSize { cols, rows },
                VoidListener,
            ))),
            log: Arc::new(StreamLog::new()),
            parser: vte::ansi::Processor::new(),
            scrolled: 0,
        }
    }

    fn feed(&mut self, bytes: &[u8]) {
        let mut term = self.term.lock();
        let resize = |t: &mut Term<VoidListener>, rows: usize, cols: usize, _: &mut u64| {
            resize_grid(t, cols, rows);
        };
        let mut abs = AbsTerm {
            term: &mut term,
            scrolled: &mut self.scrolled,
            scrollback_cap: HISTORY,
            saw_clear_saved: false,
            on_resize: Some(&resize),
        };
        self.parser.advance(&mut abs, bytes);
        self.log.record(bytes);
        self.log.parser(ParserState::of(&self.parser));
    }

    fn resize(&mut self, cols: usize, rows: usize) {
        let mut term = self.term.lock();
        resize_grid(&mut term, cols, rows);
        self.log.resize(cols, rows);
    }

    fn flush_sync(&mut self) {
        let mut term = self.term.lock();
        let mut abs = AbsTerm {
            term: &mut term,
            scrolled: &mut self.scrolled,
            scrollback_cap: HISTORY,
            saw_clear_saved: false,
            on_resize: None,
        };
        if self.parser.sync_bytes_count() > 0 {
            self.parser.advance(&mut abs, SYNC_END);
            self.log.record(SYNC_END);
        }
        self.log.parser(ParserState::of(&self.parser));
    }
}

/// Deterministic pseudo-random numbers (xorshift).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }
}

/// TUI-like output: what a shell, `seq`, a pager and an agent's redraws
/// write (SGR, cursor motion, erases, regions, wide text, alternate screen,
/// synchronized updates, hyperlinks, line drawing).
fn tui_bytes(rng: &mut Rng, n: usize) -> Vec<u8> {
    let mut s = String::new();
    for _ in 0..n {
        let piece = match rng.below(24) {
            0 => format!("{}\r\n", rng.next() % 100_000),
            1 => format!("\x1b[{};{}H", rng.below(30) + 1, rng.below(90) + 1),
            2 => format!(
                "\x1b[{}m",
                rng.pick(&[
                    "0",
                    "1",
                    "2;3",
                    "4:3",
                    "7",
                    "38;5;208",
                    "48;2;10;20;30",
                    "31;42",
                    "39;49"
                ])
            ),
            3 => rng
                .pick(&[
                    "\x1b[K", "\x1b[1K", "\x1b[2K", "\x1b[J", "\x1b[2J", "\x1b[3J",
                ])
                .into(),
            4 => format!("\x1b[{}A\x1b[{}C", rng.below(4) + 1, rng.below(5)),
            5 => rng
                .pick(&[
                    "日本語の表示",
                    "👍🏽 ok",
                    "🇯🇵",
                    "e\u{301}",
                    "│ box ─┼─ │",
                    "✻ Thinking…",
                ])
                .into(),
            6 => rng
                .pick(&["\x1b[?1049h", "\x1b[?1049l", "\x1b[?47h", "\x1b[?47l"])
                .into(),
            7 => format!("\x1b[{};{}r", rng.below(5) + 1, rng.below(10) + 12),
            8 => "\x1b[r".into(),
            9 => "\x1b[?2026h".into(),
            10 => "\x1b[?2026l".into(),
            11 => "\x1b7".into(),
            12 => "\x1b8".into(),
            13 => format!(
                "\x1b]8;;https://x.test/{}\x1b\\link\x1b]8;;\x1b\\",
                rng.below(9)
            ),
            14 => rng.pick(&["\x1b(0lqk\x1b(B", "\x1b)0\x0eqq\x0f"]).into(),
            15 => format!("\x1b[{}S\x1b[{}T", rng.below(3), rng.below(2)),
            16 => format!(
                "\x1b[{}L\x1b[{}M\x1b[{}P\x1b[{}@",
                rng.below(2),
                rng.below(2),
                rng.below(3),
                rng.below(3)
            ),
            17 => "x".repeat(rng.below(200)),
            18 => format!("\x1b[{}b", rng.below(4) + 1),
            19 => rng
                .pick(&[
                    "\x1b[?1002h\x1b[?1006h",
                    "\x1b[?1000l",
                    "\x1b[?2004h",
                    "\x1b[?25l",
                    "\x1b[?25h",
                    "\x1b[4h",
                    "\x1b[4l",
                ])
                .into(),
            20 => "\t|\x08\x08".into(),
            21 => "\x1b]0;title\x07".into(),
            22 => "\x1bM\x1bD\x1bE".into(),
            _ => "plain words of output ".repeat(rng.below(4) + 1),
        };
        s.push_str(&piece);
    }
    s.into_bytes()
}

/// Apply what a follower hands out to a replica.
fn apply(b: &mut Replica, follower: &mut Follower<VoidListener>, pos: &mut u64) -> bool {
    loop {
        match follower.next(Duration::ZERO, 64_000) {
            Next::Events(events) => {
                for e in events {
                    match e {
                        Event::Bytes { seq, data } => {
                            assert_eq!(seq, *pos, "bytes out of order");
                            *pos += data.len() as u64;
                            b.feed(&data);
                        }
                        Event::Resize { seq, cols, rows } => {
                            assert_eq!(seq, *pos, "resize out of order");
                            b.resize(cols as usize, rows as usize);
                        }
                        Event::Owner(_) => {}
                    }
                }
            }
            Next::Idle => return true,
            Next::Lost => return false,
            Next::Closed => panic!("closed"),
        }
    }
}

/// Follow a pane while it writes and resizes; a phone that joined at a
/// random point (inside escape sequences, UTF-8 characters and
/// synchronized updates as the reads cut them) ends equal to the pane.
fn live(seed: u64) {
    let mut rng = Rng(seed);
    let mut pane = Pane::new(80, 24);
    let bytes = tui_bytes(&mut rng, 3000);
    // reads of random length, cut anywhere
    let mut chunks = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let n = (rng.below(700) + 1).min(bytes.len() - at);
        chunks.push(&bytes[at..at + n]);
        at += n;
    }
    let join = rng.below(chunks.len());
    // its own numbers: the seeds below keep the runs they were found with
    let mut timer = Rng(seed ^ 0x5bd1_e995);
    let mut follower = None;
    let mut phone: Option<Replica> = None;
    let mut pos = 0;
    for (i, chunk) in chunks.iter().enumerate() {
        if i == join {
            let mut f = pane.log.follow(pane.term.clone());
            let Some(Start::Fresh {
                seq,
                cols,
                rows,
                repaint,
                ..
            }) = f.start(None)
            else {
                panic!("fresh start expected")
            };
            let mut b = Replica::new(cols as usize, rows as usize, HISTORY);
            b.feed(&repaint);
            pos = seq;
            phone = Some(b);
            follower = Some(f);
        }
        if rng.below(40) == 0 {
            pane.resize(rng.below(60) + 40, rng.below(20) + 10);
        }
        pane.feed(chunk);
        // the desktop's 150 ms timeout, wherever a read left the update
        if timer.below(25) == 0 {
            pane.flush_sync();
        }
        if let (Some(b), Some(f)) = (phone.as_mut(), follower.as_mut())
            && rng.below(3) == 0
        {
            assert!(apply(b, f, &mut pos), "seed {seed}: lost");
        }
    }
    pane.flush_sync();
    let (mut b, mut f) = (phone.unwrap(), follower.unwrap());
    assert!(apply(&mut b, &mut f, &mut pos), "seed {seed}: lost");
    b.flush_sync();
    let d = differences(&*pane.term.lock(), b.term(), MAX_REPAINT_HISTORY);
    assert!(d.is_empty(), "seed {seed}, joined at chunk {join}: {d:#?}");
}

/// The desktop's timeout ended an update whose held bytes stop inside a
/// colour (OpenCode, a read cut it): the phone parses the end marker the
/// same way, so it never prints the colour's rest as text.
#[test]
fn an_update_timed_out_inside_a_sequence_ends_alike_on_the_phone() {
    let mut pane = Pane::new(40, 6);
    pane.feed(b"\x1b[?1049h\x1b[H");
    let mut f = pane.log.follow(pane.term.clone());
    let Some(Start::Fresh {
        seq,
        cols,
        rows,
        repaint,
        ..
    }) = f.start(None)
    else {
        panic!("fresh start expected")
    };
    let mut b = Replica::new(cols as usize, rows as usize, HISTORY);
    b.feed(&repaint);
    let mut pos = seq;
    pane.feed(b"\x1b[?2026h\x1b[2;1Hab\x1b[38;2;255;255;2");
    pane.flush_sync();
    pane.feed(b"55mcd\x1b[?2026l");
    assert!(apply(&mut b, &mut f, &mut pos));
    let d = differences(&*pane.term.lock(), b.term(), MAX_REPAINT_HISTORY);
    assert!(d.is_empty(), "{d:#?}");
}

#[test]
fn a_phone_joining_anywhere_ends_equal() {
    for seed in 1..=60 {
        live(seed * 7919);
    }
}

/// Seeds (× 7919) whose phone once ended different, by cause:
/// - 268, 314: a column change left a wrap flag or leading spacer inside a
///   row (the repaint cannot write one there);
/// - 410, 1394: a reflow left a pending wrap in the first column;
/// - 424, 627, 1055, 1061, 1192: an insertion or deletion split a wide
///   character or moved a leading spacer inside the row;
/// - 949: the alternate screen's cut left a wide character without its
///   spacer;
/// - 4125, 5919: a regional indicator joined a cell an erase had replaced;
/// - 4252, 8000, 8261: a pending wrap on a wrapped row's last cell, reached
///   by DECRC;
/// - 8781: a tab written onto a leading spacer;
/// - 3129, 4123, 6404, 8631, 9957: a character cluster still open where the
///   phone joined;
/// - 6250: a zero-width character for REP to repeat;
/// - 7070: a line-drawing character for REP to repeat;
/// - 4278, 7106: rewriting a wide character in the first column dropped the
///   leading spacer of the row above;
/// - 5689, 6733: found with the above.
#[test]
fn a_phone_joining_where_one_once_differed_ends_equal() {
    for seed in [
        268, 314, 410, 424, 627, 949, 1055, 1061, 1192, 1394, 3129, 4123, 4125, 4252, 4278, 5689,
        5919, 6250, 6404, 6733, 7070, 7106, 8000, 8261, 8631, 8781, 9957,
    ] {
        live(seed * 7919);
    }
}

#[test]
fn a_start_cuts_before_what_the_parser_holds() {
    // a sequence, a character and a synchronized update under way before
    // anyone followed: kept, and sent after the repaint
    for (before, after) in [
        (&b"hello \x1b[3"[..], &b"1mred"[..]),
        (
            "hi \u{65e5}".as_bytes().split_at(5).0,
            "\u{65e5}".as_bytes().split_at(2).1,
        ),
        (b"a\x1b[?2026h\x1b[2J\x1b[Hsync", b"ed\x1b[?2026l after"),
    ] {
        let mut pane = Pane::new(40, 10);
        pane.feed(before);
        let mut f = pane.log.follow(pane.term.clone());
        let begun = Instant::now();
        let Some(Start::Fresh { seq, repaint, .. }) = f.start(None) else {
            panic!()
        };
        assert!(begun.elapsed() < Duration::from_millis(500));
        let head = pane.log.inner.lock().unwrap().head;
        assert!(seq < head, "{before:?}");
        let mut b = Replica::new(40, 10, HISTORY);
        b.feed(&repaint);
        let mut pos = seq;
        pane.feed(after);
        assert!(apply(&mut b, &mut f, &mut pos));
        let d = differences(&*pane.term.lock(), b.term(), 100);
        assert!(d.is_empty(), "{before:?}: {d:#?}");
    }
}

#[test]
fn a_start_waits_out_a_sequence_longer_than_the_ring() {
    let mut pane = Pane::new(40, 10);
    pane.feed(b"hello \x1b]52;c;");
    pane.feed(&vec![b'A'; RING_BYTES + 10]);
    let mut f = pane.log.follow(pane.term.clone());
    // the ring lost the string's start: the start waits until the parser
    // ends it
    let writer = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        pane.feed(b"\x07red");
        pane
    });
    let begun = Instant::now();
    let Some(Start::Fresh { seq, repaint, .. }) = f.start(None) else {
        panic!()
    };
    let pane = writer.join().unwrap();
    assert!(begun.elapsed() >= Duration::from_millis(40));
    assert_eq!(seq, pane.log.inner.lock().unwrap().head);
    let mut b = Replica::new(40, 10, HISTORY);
    b.feed(&repaint);
    assert!(differences(&*pane.term.lock(), b.term(), 100).is_empty());
}

/// A pane that measures East Asian Ambiguous characters two cells wide
/// says so in its start; a phone's terminal measuring them so ends equal,
/// one measuring them narrow does not.
#[test]
fn a_start_says_how_ambiguous_characters_measure() {
    let mut pane = Pane::new(20, 4);
    pane.term.lock().set_ambiguous_wide(true);
    pane.feed("\u{b1}x".as_bytes());
    let mut f = pane.log.follow(pane.term.clone());
    let Some(Start::Fresh {
        cols,
        rows,
        ambiguous_wide,
        repaint,
        ..
    }) = f.start(None)
    else {
        panic!()
    };
    assert!(ambiguous_wide);
    pane.feed("\u{b1}y".as_bytes());
    for wide in [true, false] {
        let mut b = Replica::new(cols as usize, rows as usize, HISTORY);
        b.set_ambiguous_wide(wide);
        b.feed(&repaint);
        b.feed("\u{b1}y".as_bytes());
        let d = differences(&*pane.term.lock(), b.term(), HISTORY);
        assert_eq!(d.is_empty(), wide, "{d:?}");
    }
    let mut narrow = Pane::new(20, 4);
    let mut f = narrow.log.follow(narrow.term.clone());
    assert!(matches!(
        f.start(None),
        Some(Start::Fresh {
            ambiguous_wide: false,
            ..
        })
    ));
    narrow.feed(b"x");
}

#[test]
fn resume_lost_and_kept() {
    let mut pane = Pane::new(40, 10);
    let mut f = pane.log.follow(pane.term.clone());
    let Some(Start::Fresh { seq, repaint, .. }) = f.start(None) else {
        panic!()
    };
    let mut b = Replica::new(40, 10, HISTORY);
    b.feed(&repaint);
    let mut pos = seq;
    pane.feed(b"one\r\n");
    assert!(apply(&mut b, &mut f, &mut pos));
    pane.feed(b"two\r\n");
    pane.resize(30, 8);
    pane.feed(b"three\r\n");
    drop(f);
    // a reconnect within the minute resumes after what it applied
    let mut f = pane.log.follow(pane.term.clone());
    assert_eq!(
        f.start(Some(pos)),
        Some(Start::Resume {
            seq: pos,
            cols: 30,
            rows: 8,
            ambiguous_wide: false,
        })
    );
    assert!(apply(&mut b, &mut f, &mut pos));
    assert!(differences(&*pane.term.lock(), b.term(), 100).is_empty());
    // an offset the log never had starts fresh
    let mut g = pane.log.follow(pane.term.clone());
    assert!(matches!(g.start(Some(1)), Some(Start::Fresh { .. })));
    assert!(matches!(g.start(Some(pos + 10)), Some(Start::Fresh { .. })));
    // more than the ring holds: the follower is lost
    let big = vec![b'y'; RING_BYTES + 10];
    pane.feed(&big);
    assert_eq!(f.next(Duration::ZERO, 10), Next::Lost);
    // an invalidated log loses its followers too
    let Some(Start::Fresh { .. }) = f.start(None) else {
        panic!()
    };
    pane.log.invalidate();
    assert_eq!(f.next(Duration::ZERO, 10), Next::Lost);
    pane.log.close();
    drop(g);
    assert_eq!(f.start(None), None);
}

#[test]
fn nothing_is_kept_while_nobody_follows() {
    let mut pane = Pane::new(40, 10);
    pane.feed(b"before\r\n");
    assert!(!pane.log.active());
    assert!(pane.log.inner.lock().unwrap().ring.is_empty());
    let f = pane.log.follow(pane.term.clone());
    pane.feed(b"during\r\n");
    assert_eq!(pane.log.inner.lock().unwrap().ring.len(), 8);
    drop(f);
    // kept for the minute after the last follower
    pane.feed(b"after\r\n");
    assert!(pane.log.active());
    pane.log.inner.lock().unwrap().idle_since = Some(Instant::now() - KEEP_AFTER_LAST);
    pane.feed(b"later\r\n");
    assert!(!pane.log.active());
    assert!(pane.log.inner.lock().unwrap().ring.is_empty());
}

/// A recorded pane (`RIFT_PTY_TRACE`) replayed, a phone joining after every
/// `RIFT_REPLAY_EVERY`th chunk: each must end equal to the desktop.
/// `RIFT_REPLAY_TRACE=<file> cargo test -p rift-pty recorded -- --ignored`
#[test]
#[ignore = "needs a recorded trace"]
fn a_recorded_pane_joined_anywhere_ends_equal() {
    enum Step {
        Bytes(Vec<u8>),
        Resize(usize, usize),
    }
    let path = std::env::var("RIFT_REPLAY_TRACE").expect("RIFT_REPLAY_TRACE");
    let every: usize = std::env::var("RIFT_REPLAY_EVERY")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(250);
    let trace = std::fs::read(path).unwrap();
    let (mut steps, mut at, mut size) = (Vec::new(), 0, None);
    while at < trace.len() {
        let end = trace[at..].iter().position(|b| *b == b'\n').unwrap() + at;
        let head = std::str::from_utf8(&trace[at..end]).unwrap();
        at = end + 1;
        if let Some(n) = head.strip_prefix("--- chunk ") {
            let n: usize = n.parse().unwrap();
            steps.push(Step::Bytes(trace[at..at + n].to_vec()));
            at += n + 1;
        } else if let Some(s) = head.strip_prefix("--- resize ") {
            let (c, r) = s.split_once('x').unwrap();
            let (c, r) = (c.parse().unwrap(), r.parse().unwrap());
            size.get_or_insert((c, r));
            steps.push(Step::Resize(c, r));
        }
    }
    let (cols, rows) = size.unwrap_or((80, 24));
    let mut differed = Vec::new();
    for join in (0..steps.len()).step_by(every) {
        let mut a = Replica::new(cols, rows, HISTORY);
        let mut b: Option<Replica> = None;
        let mut phone: Option<(Term<VoidListener>, vte::ansi::Processor)> = None;
        for (i, step) in steps.iter().enumerate() {
            if i == join {
                a.flush_sync();
                let rp = repaint(a.term(), MAX_REPAINT_HISTORY, a.parser().preceding);
                let mut r = Replica::new(a.term().columns(), a.term().screen_lines(), HISTORY);
                r.feed(&rp);
                b = Some(r);
                let mut t = Term::new(
                    TermConfig {
                        scrolling_history: 5000,
                        ..TermConfig::default()
                    },
                    &crate::GridSize {
                        cols: a.term().columns(),
                        rows: a.term().screen_lines(),
                    },
                    VoidListener,
                );
                let mut pp = vte::ansi::Processor::new();
                pp.advance(&mut t, &rp);
                phone = Some((t, pp));
            }
            match step {
                Step::Bytes(bytes) => {
                    a.feed(bytes);
                    if let Some(b) = b.as_mut() {
                        b.feed(bytes);
                    }
                    if let Some((t, pp)) = phone.as_mut() {
                        pp.advance(t, bytes);
                    }
                }
                Step::Resize(c, r) => {
                    a.resize(*c, *r);
                    if let Some(b) = b.as_mut() {
                        b.resize(*c, *r);
                    }
                    if let Some((t, _)) = phone.as_mut() {
                        resize_grid(t, *c, *r);
                    }
                }
            }
        }
        let mut b = b.unwrap();
        a.flush_sync();
        b.flush_sync();
        let d = differences(a.term(), b.term(), MAX_REPAINT_HISTORY);
        if !d.is_empty() {
            eprintln!("joined at step {join}: {:#?}", &d[..d.len().min(6)]);
            differed.push(join);
        }
        let (t, _) = phone.unwrap();
        let (da, dp) = (
            text_digest(a.term(), MAX_REPAINT_HISTORY),
            text_digest(&t, MAX_REPAINT_HISTORY),
        );
        if da != dp {
            let d = differences(a.term(), &t, MAX_REPAINT_HISTORY);
            eprintln!("phone joined at step {join}: {:#?}", &d[..d.len().min(6)]);
            differed.push(join);
        }
    }
    assert!(
        differed.is_empty(),
        "joins that ended different: {differed:?}"
    );
}

/// A pane's recording (`RIFT_PTY_TRACE`) beside the stream its window sent
/// a phone (`RIFT_STREAM_TRACE`): the two terminals at every resize both
/// saw, to find where the stream leaves the pane. `RIFT_REPLAY_FIND=<digest>[,…]`
/// prints where the pane passes through digests a window or app logged.
/// `RIFT_REPLAY_TRACE=<pty> RIFT_REPLAY_STREAM=<stream> cargo test -p rift-pty followed_pane -- --ignored --nocapture`
#[test]
#[ignore = "needs a recorded pane and stream"]
fn a_recorded_followed_pane_beside_its_stream() {
    fn records(trace: &[u8]) -> Vec<(String, Vec<u8>)> {
        let mut out = Vec::new();
        let mut at = 0;
        while at < trace.len() {
            let end = trace[at..].iter().position(|b| *b == b'\n').unwrap() + at;
            let head = std::str::from_utf8(&trace[at..end])
                .unwrap()
                .trim_start_matches("--- ")
                .to_string();
            at = end + 1;
            let f: Vec<&str> = head.split(' ').collect();
            let n: usize = match f[0] {
                "chunk" => f[1].parse().unwrap(),
                "start" => f[4].parse().unwrap(),
                "bytes" => f[2].parse().unwrap(),
                _ => 0,
            };
            let b = trace[at..at + n].to_vec();
            if n > 0 {
                at += n + 1;
            }
            out.push((head, b));
        }
        out
    }
    let size = |s: &str| {
        let (c, r) = s.split_once('x').unwrap();
        (c.parse::<usize>().unwrap(), r.parse::<usize>().unwrap())
    };
    let pty = records(&std::fs::read(std::env::var("RIFT_REPLAY_TRACE").unwrap()).unwrap());
    let stream = records(&std::fs::read(std::env::var("RIFT_REPLAY_STREAM").unwrap()).unwrap());
    // the pane, cut at its resizes: (bytes before, size)
    let mut a = Replica::new(80, 24, HISTORY);
    let mut first = true;
    let mut pane_at = Vec::new();
    let mut fed = 0usize;
    for (head, b) in &pty {
        if let Some(s) = head.strip_prefix("resize ") {
            let (c, r) = size(s);
            if first {
                a = Replica::new(c, r, HISTORY);
                first = false;
            } else {
                a.resize(c, r);
            }
            pane_at.push(((c, r), fed, text_digest(a.term(), MAX_REPAINT_HISTORY)));
        } else {
            a.feed(b);
            fed += b.len();
            if let Ok(want) = std::env::var("RIFT_REPLAY_FIND") {
                let d = text_digest(a.term(), MAX_REPAINT_HISTORY);
                if want.split(',').any(|w| w == d) {
                    println!("pane {d} after {fed} bytes");
                }
            }
        }
    }
    a.flush_sync();
    let pane_end = text_digest(a.term(), MAX_REPAINT_HISTORY);
    let mut t: Option<(Term<VoidListener>, vte::ansi::Processor)> = None;
    let mut got = 0usize;
    let mut k = 0;
    for (head, b) in &stream {
        let f: Vec<&str> = head.split(' ').collect();
        match f[0] {
            "start" if f[3] == "0" => {
                let (c, r) = size(f[2]);
                let mut term = Term::new(
                    TermConfig {
                        scrolling_history: 5000,
                        ..TermConfig::default()
                    },
                    &crate::GridSize { cols: c, rows: r },
                    VoidListener,
                );
                let mut p = vte::ansi::Processor::new();
                p.advance(&mut term, b);
                t = Some((term, p));
            }
            "bytes" => {
                let (term, p) = t.as_mut().unwrap();
                p.advance(term, b);
                got += b.len();
            }
            "resize" => {
                let (c, r) = size(f[2]);
                let (term, _) = t.as_mut().unwrap();
                resize_grid(term, c, r);
                while k < pane_at.len() && pane_at[k].0 != (c, r) {
                    k += 1;
                }
                let d = text_digest(term, MAX_REPAINT_HISTORY);
                match pane_at.get(k) {
                    Some((_, fed, pd)) => {
                        println!("resize {c}x{r}: pane {pd} (fed {fed}) stream {d} (got {got})");
                    }
                    None => println!("resize {c}x{r}: not in the pane's recording"),
                }
                k += 1;
            }
            _ => {}
        }
    }
    let (term, _) = t.unwrap();
    println!(
        "end: pane {pane_end} stream {}",
        text_digest(&term, MAX_REPAINT_HISTORY)
    );
}

/// A repaint past [`MAX_REPAINT_BYTES`] (history coloured cell by cell)
/// carries fewer history rows: the window's frame to the gateway would
/// refuse it, and the phone would be told the pane is gone.
#[test]
fn a_repaint_too_big_for_a_frame_carries_fewer_history_rows() {
    let mut pane = Pane::new(100, 10);
    let mut row = String::new();
    for line in 0..MAX_REPAINT_HISTORY + 10 {
        row.clear();
        for col in 0..100usize {
            let (r, g, b) = (col as u8, line as u8, (col ^ line) as u8);
            let _ = write!(row, "\x1b[38;2;{r};{g};{b};48;2;{b};{r};{g}m\u{2580}");
        }
        row.push_str("\x1b[m\r\n");
        pane.feed(row.as_bytes());
    }
    let whole = repaint(&pane.term.lock(), MAX_REPAINT_HISTORY, None);
    assert!(whole.len() > MAX_REPAINT_BYTES, "{}", whole.len());
    let mut f = pane.log.follow(pane.term.clone());
    let Some(Start::Fresh { repaint, .. }) = f.start(None) else {
        panic!()
    };
    assert!(repaint.len() <= MAX_REPAINT_BYTES, "{}", repaint.len());
    let mut b = Replica::new(100, 10, HISTORY);
    b.feed(&repaint);
    let kept = b.term().grid().history_size();
    assert!(kept > MAX_REPAINT_HISTORY / 4, "{kept} history rows");
    assert!(differences(&*pane.term.lock(), b.term(), kept).is_empty());
}

/// A pane nobody follows keeps only the bytes its parser has not parsed:
/// once a long string (an image, a clipboard copy) ends, the room it took
/// is given back, not held by every such pane for good.
#[test]
fn a_quiet_pane_gives_its_ring_back_once_the_last_follower_is_gone_long_enough() {
    let mut pane = Pane::new(40, 10);
    pane.log.set_keep(Duration::from_millis(150));
    let f = pane.log.follow(pane.term.clone());
    for _ in 0..16 {
        pane.feed(&vec![b'x'; 64 << 10]);
    }
    assert!(pane.log.inner.lock().unwrap().ring.capacity() >= 1 << 20);
    drop(f);
    // the pane prints nothing more: the ring still goes once the time is up
    let deadline = Instant::now() + Duration::from_secs(5);
    while pane.log.active() {
        assert!(Instant::now() < deadline, "still recording");
        std::thread::sleep(Duration::from_millis(20));
    }
    let g = pane.log.inner.lock().unwrap();
    assert!(g.ring.capacity() <= IDLE_RING_ROOM, "{}", g.ring.capacity());
    assert!(!g.retire_pending);
}

#[test]
fn a_ring_nobody_follows_gives_back_the_room_a_long_string_took() {
    let mut pane = Pane::new(40, 10);
    pane.feed(b"\x1b]52;c;");
    for _ in 0..16 {
        pane.feed(&vec![b'A'; 64 << 10]);
    }
    assert!(
        pane.log.inner.lock().unwrap().ring.len() >= 1 << 20,
        "held while unparsed"
    );
    pane.feed(b"\x07done");
    let g = pane.log.inner.lock().unwrap();
    assert!(!g.active);
    assert_eq!(g.ring.len(), 0);
    assert!(g.ring.capacity() <= IDLE_RING_ROOM, "{}", g.ring.capacity());
}

/// An owner set before a resize is heard before it, also by a follower that
/// reads both at once: the phone knows whose size it is.
#[test]
fn an_owner_is_heard_before_the_resize_it_brings() {
    let mut pane = Pane::new(20, 4);
    let mut f = pane.log.follow(pane.term.clone());
    let Some(Start::Fresh { seq, .. }) = f.start(None) else {
        panic!()
    };
    pane.feed(b"hi");
    pane.log.set_owner(Owner::Computer);
    pane.resize(30, 6);
    let Next::Events(events) = f.next(Duration::ZERO, 100) else {
        panic!()
    };
    let at = |e: &Event| events.iter().position(|x| x == e);
    let resize = Event::Resize {
        seq: seq + 2,
        cols: 30,
        rows: 6,
    };
    let owner = at(&Event::Owner(Owner::Computer));
    assert!(owner.is_some() && owner < at(&resize), "{events:?}");
}

/// A follower hears who owns the full-screen program first thing after
/// every start (a resumed one too: it may have missed a change), then every
/// change once and at once, with the bytes in between. Only a first, fresh
/// start says nothing while there is no program.
#[test]
fn a_follower_hears_the_owner_after_a_start_and_on_every_change() {
    let mut pane = Pane::new(20, 4);
    let mut f = pane.log.follow(pane.term.clone());
    let owner = |f: &mut Follower<VoidListener>| match f.next(Duration::ZERO, 100) {
        Next::Events(e) => e,
        Next::Idle => Vec::new(),
        other => panic!("{other:?}"),
    };
    let Some(Start::Fresh { seq, .. }) = f.start(None) else {
        panic!()
    };
    assert_eq!(owner(&mut f), []);
    pane.log.set_owner(Owner::Phone("a".into()));
    pane.log.set_owner(Owner::Phone("a".into()));
    pane.feed(b"hi");
    assert_eq!(
        owner(&mut f),
        [
            Event::Owner(Owner::Phone("a".into())),
            Event::Bytes {
                seq,
                data: b"hi".to_vec()
            }
        ]
    );
    assert_eq!(owner(&mut f), [], "the same owner is no change");
    assert!(matches!(f.start(Some(seq + 2)), Some(Start::Resume { .. })));
    assert_eq!(owner(&mut f), [Event::Owner(Owner::Phone("a".into()))]);
    // a waiting follower is woken
    let log = pane.log.clone();
    let writer = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        log.set_owner(Owner::Computer);
    });
    let begun = Instant::now();
    assert_eq!(
        f.next(Duration::from_secs(5), 100),
        Next::Events(vec![Event::Owner(Owner::Computer)])
    );
    assert!(begun.elapsed() < Duration::from_secs(4));
    writer.join().unwrap();
    // it was told of a program that is gone by the next start: said
    pane.log.set_owner(Owner::NoProgram);
    assert!(matches!(f.start(None), Some(Start::Fresh { .. })));
    assert_eq!(owner(&mut f), [Event::Owner(Owner::NoProgram)]);
    // so is one that resumes a stream another follower began
    let mut g = pane.log.follow(pane.term.clone());
    assert!(matches!(g.start(Some(seq + 2)), Some(Start::Resume { .. })));
    assert_eq!(owner(&mut g), [Event::Owner(Owner::NoProgram)]);
}
