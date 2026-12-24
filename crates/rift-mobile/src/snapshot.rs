//! The last screen a pane showed, kept on the phone across a launch (the
//! UxReconnect board): its rows as text with their colours and styles, in
//! a small subset of the terminal's own language, fed back into a fresh
//! terminal to paint it before the computer answers.
//!
//! The format is a tag line, `RIFTSCR1 <cols> <rows>[ <marks>]`, then
//! `<marks>` bytes of the pane's blocks (the desktop's list format,
//! blocks.rs [`parse_list`], rows from the snapshot's first row; then,
//! after a `\n`, the ones the person picked, counted from the newest, split
//! by `,`: selected (`3`), its long lines set to wrap (`3w`) or not (`3s`);
//! last `a` and the count of the app's choices for all long lines, when it is
//! not 0),
//! then the rows: SGR
//! (`ESC [ … m`) and cursor moves (`ESC [ … H`), the cursor hidden
//! (`ESC [ ? 25 l`), printable text and `\r\n` between rows. A stored
//! snapshot is untrusted on the way back in: anything else in it (another
//! escape, a control character, a size past the bounds) and it is ignored.

use crate::blocks::parse_list;
use crate::term::Pane;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::vte::ansi::{Color, NamedColor};
use std::fmt::Write;

/// The tag (and version) a snapshot starts with: another one is ignored.
pub const TAG: &str = "RIFTSCR1";

/// The largest snapshot taken back in (a stored one is cut to the caller's
/// budget, at most this).
pub const MAX_BYTES: usize = 256 * 1024;

/// Picks of blocks a snapshot keeps at most.
const MAX_SELECTED: usize = 64;

/// The longest tag line.
const MAX_HEADER: usize = 32;

/// The SGR a cell's colours and styles take, from a reset.
fn sgr(cell: &Cell) -> String {
    let mut out = String::from("\x1b[0");
    let f = cell.flags;
    for (flag, code) in [
        (Flags::BOLD, "1"),
        (Flags::DIM, "2"),
        (Flags::ITALIC, "3"),
        (Flags::INVERSE, "7"),
        (Flags::HIDDEN, "8"),
        (Flags::STRIKEOUT, "9"),
    ] {
        if f.contains(flag) {
            out.push(';');
            out.push_str(code);
        }
    }
    if f.intersects(Flags::ALL_UNDERLINES) {
        out.push_str(";4");
    }
    color(&mut out, cell.fg, true);
    color(&mut out, cell.bg, false);
    out.push('m');
    out
}

fn color(out: &mut String, c: Color, fg: bool) {
    let (base, bright, ext) = if fg { (30, 90, 38) } else { (40, 100, 48) };
    match c {
        Color::Named(n) => {
            let i = n as usize;
            if i < 8 {
                let _ = write!(out, ";{}", base + i);
            } else if i < 16 {
                let _ = write!(out, ";{}", bright + i - 8);
            } else if let Some(d) = dim_index(n) {
                // a dim colour is the plain one, dimmed
                let _ = write!(out, ";2;{}", base + d);
            }
            // Foreground / Background and the rest: the default, as the reset left it
        }
        Color::Indexed(i) => {
            let _ = write!(out, ";{ext};5;{i}");
        }
        Color::Spec(rgb) => {
            let _ = write!(out, ";{ext};2;{};{};{}", rgb.r, rgb.g, rgb.b);
        }
    }
}

fn dim_index(n: NamedColor) -> Option<usize> {
    Some(match n {
        NamedColor::DimBlack => 0,
        NamedColor::DimRed => 1,
        NamedColor::DimGreen => 2,
        NamedColor::DimYellow => 3,
        NamedColor::DimBlue => 4,
        NamedColor::DimMagenta => 5,
        NamedColor::DimCyan => 6,
        NamedColor::DimWhite => 7,
        _ => return None,
    })
}

/// What a cell prints: its character and the marks on it, a control
/// character as a blank.
fn push_text(out: &mut String, cell: &Cell) {
    let printable = |c: char| !(c.is_control() || c == '\u{1b}');
    out.push(if printable(cell.c) { cell.c } else { ' ' });
    if let Some(z) = cell.zerowidth() {
        out.extend(z.iter().copied().filter(|&c| printable(c)));
    }
}

/// One document row: its cells to the last one with text or colour, each
/// change of style as SGR (the row starts from a reset).
fn row(pane: &Pane, line: Line) -> String {
    let grid = pane.term.grid();
    let r = &grid[line];
    let cols = grid.columns();
    let blank = |c: &Cell| {
        c.c == ' '
            && c.bg == Color::Named(NamedColor::Background)
            && !c.flags.intersects(Flags::INVERSE | Flags::ALL_UNDERLINES)
    };
    let end = (0..cols)
        .rev()
        .find(|&c| !blank(&r[Column(c)]))
        .map_or(0, |c| c + 1);
    let mut out = String::new();
    let mut style: Option<String> = None;
    for c in 0..end {
        let cell = &r[Column(c)];
        if cell
            .flags
            .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
        {
            continue;
        }
        let s = sgr(cell);
        if style.as_deref() != Some(&s) {
            out.push_str(&s);
            style = Some(s);
        }
        push_text(&mut out, cell);
    }
    if style.is_some() {
        out.push_str("\x1b[0m");
    }
    out
}

impl Pane {
    /// The pane's last rows (the screen, and the history above it while
    /// the budget lasts) as a snapshot of at most `max_bytes`; None while
    /// it holds nothing from the computer (never fed, or itself a restored
    /// snapshot: its time would be wrong).
    pub fn snapshot(&self, max_bytes: usize) -> Option<String> {
        if self.generation == 0 || self.restored {
            return None;
        }
        let max_bytes = max_bytes.min(MAX_BYTES);
        let total = self.total_rows();
        let now = std::time::Instant::now();
        // the blocks first (a quarter of the budget at most), then the rows
        let all = self
            .marks
            .format_list(self.oldest_abs(), u64::MAX, now, max_bytes / 4)
            .map_or(0, |m| m.len())
            + MAX_SELECTED.min(self.marks.list.len()) * 6;
        // the rows to the last one with anything in it (a program held
        // tall leaves hundreds of empty rows under its own)
        let mut rows: Vec<String> = Vec::new();
        let mut used = MAX_HEADER + 8 + all;
        let mut tail = true;
        let mut skipped = 0;
        for i in (0..total).rev() {
            let r = row(self, self.line(i));
            if tail && r.is_empty() {
                skipped += 1;
                continue;
            }
            tail = false;
            if used + r.len() + 2 > max_bytes {
                break;
            }
            used += r.len() + 2;
            rows.push(r);
        }
        if rows.is_empty() {
            return None;
        }
        rows.reverse();
        let screen = self.screen_rows().min(rows.len()).max(1);
        // the blocks on the rows kept: from the first one's row
        let first = self.row_abs(total - rows.len() - skipped);
        let to = first + rows.len() as u64;
        let marks = self
            .marks
            .format_list(first, to, now, max_bytes / 4)
            .map(|mut m| {
                // the blocks the person picked, as the list counts them
                // (the newest that fit its budget; `;` only splits them)
                let listed = m.split(';').count() - 1;
                let mut picked: Vec<String> = self
                    .marks
                    .list
                    .iter()
                    .rev()
                    .filter(|b| b.prompt < to)
                    .take_while(|b| b.prompt >= first)
                    .take(listed)
                    .enumerate()
                    .flat_map(|(i, b)| {
                        let wrap = b.wrap.map(|w| if w { "w" } else { "s" });
                        let kinds = [b.selected.then_some(""), wrap];
                        kinds.into_iter().flatten().map(move |k| format!("{i}{k}"))
                    })
                    .take(MAX_SELECTED)
                    .collect();
                if !picked.is_empty() {
                    if self.marks.asked() != 0 {
                        picked.push(format!("a{}", self.marks.asked()));
                    }
                    m.push('\n');
                    m.push_str(&picked.join(","));
                }
                m
            })
            .unwrap_or_default();
        let mut out = match marks.len() {
            0 => format!("{TAG} {} {screen}\n", self.cols()),
            n => format!("{TAG} {} {screen} {n}\n{marks}", self.cols()),
        };
        out.push_str("\x1b[?25l");
        out.push_str(&rows.join("\r\n"));
        Some(out)
    }

    /// The terminal a snapshot paints, or None when it is not one this
    /// version wrote or holds anything a snapshot never does.
    pub fn from_snapshot(data: &[u8]) -> Option<Pane> {
        if data.len() > MAX_BYTES {
            return None;
        }
        let nl = data.iter().take(MAX_HEADER).position(|&b| b == b'\n')?;
        let header = std::str::from_utf8(&data[..nl]).ok()?;
        let mut parts = header.split(' ');
        if parts.next()? != TAG {
            return None;
        }
        let cols: usize = parts.next()?.parse().ok()?;
        let rows: usize = parts.next()?.parse().ok()?;
        let marks: usize = match parts.next() {
            Some(n) => n.parse().ok()?,
            None => 0,
        };
        if parts.next().is_some()
            || cols == 0
            || rows == 0
            || cols > rift_remote::STREAM_MAX_COLS as usize
            || rows > rift_remote::STREAM_MAX_ROWS as usize
        {
            return None;
        }
        let rest = &data[nl + 1..];
        if marks > rest.len() {
            return None;
        }
        let (list, body) = rest.split_at(marks);
        let (list, picked) = match list.iter().position(|&b| b == b'\n') {
            Some(i) => (&list[..i], &list[i + 1..]),
            None => (list, &b""[..]),
        };
        let list = match list.len() {
            0 => Vec::new(),
            _ => parse_list(list)?,
        };
        let picked = std::str::from_utf8(picked).ok()?;
        let (picked, asked) = match picked.rsplit_once(",a") {
            Some((picked, n)) => (picked, n.parse().ok()?),
            None => (picked, 0),
        };
        let pick = |p: &str| {
            let n = p.trim_end_matches(['w', 's']);
            let wrap = match &p[n.len()..] {
                "" => None,
                "w" => Some(true),
                "s" => Some(false),
                _ => return None,
            };
            let n = n.parse().ok().filter(|&n: &usize| n < list.len())?;
            Some((n, wrap))
        };
        let picked: Vec<(usize, Option<bool>)> = match picked.len() {
            0 => Vec::new(),
            _ => picked.split(',').map(pick).collect::<Option<_>>()?,
        };
        if picked.len() > MAX_SELECTED {
            return None;
        }
        if !allowed(body) {
            return None;
        }
        let mut pane = Pane::new(cols, rows);
        pane.feed(body);
        // the blocks from the first row painted: absolute row 0 of a fresh
        // terminal (any the history no longer holds are left out)
        let oldest = pane.oldest_abs();
        pane.marks
            .on_list(list, 0, oldest, std::time::Instant::now());
        pane.marks.ask(asked);
        for (i, b) in pane.marks.list.iter_mut().rev().enumerate() {
            b.selected = picked.contains(&(i, None));
            b.wrap = picked
                .iter()
                .find(|p| p.0 == i && p.1.is_some())
                .and_then(|p| p.1);
        }
        pane.judge();
        pane.restored = true;
        Some(pane)
    }
}

/// Paints `data` into `held`, a view's terminal, until the computer's
/// repaint replaces it: only a snapshot this version wrote, and only into a
/// terminal nothing fed yet (never over live output). Whether it painted.
pub fn restore(held: &mut Pane, data: &[u8]) -> bool {
    if held.generation != 0 {
        return false;
    }
    let Some(restored) = Pane::from_snapshot(data) else {
        return false;
    };
    *held = restored;
    true
}

/// The body holds only what [`Pane::snapshot`] writes: UTF-8 text, `\r\n`,
/// SGR and cursor moves with numeric parameters, and the cursor hidden.
fn allowed(body: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(body) else {
        return false;
    };
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            0x1b => {
                if text[i..].starts_with("\x1b[?25l") {
                    i += 6;
                    continue;
                }
                if b.get(i + 1) != Some(&b'[') {
                    return false;
                }
                let mut j = i + 2;
                while j < b.len() && (b[j].is_ascii_digit() || b[j] == b';') && j - i < 64 {
                    j += 1;
                }
                if !matches!(b.get(j), Some(b'm' | b'H')) {
                    return false;
                }
                i = j + 1;
            }
            b'\r' | b'\n' => i += 1,
            c if c < 0x20 || c == 0x7f => return false,
            _ => i += 1,
        }
    }
    // C1 controls as characters (U+0080–U+009F) are escapes too
    !text.chars().any(|c| ('\u{80}'..='\u{9f}').contains(&c))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fed(cols: usize, rows: usize, bytes: &[u8]) -> Pane {
        let mut p = Pane::new(cols, rows);
        p.feed(bytes);
        p
    }

    fn texts(p: &Pane) -> Vec<String> {
        (0..p.total_rows()).map(|i| p.row_text(i)).collect()
    }

    #[test]
    fn a_snapshot_paints_the_same_rows_with_their_colours() {
        let p = fed(
            30,
            6,
            b"plain\r\n\x1b[1;31mbold red\x1b[0m and \x1b[38;2;10;20;30mrgb\x1b[0m\r\n\x1b[7minverse\x1b[0m",
        );
        let snap = p.snapshot(64 * 1024).expect("a fed pane has a snapshot");
        assert!(snap.starts_with("RIFTSCR1 30 3\n"), "{snap:?}");
        let back = Pane::from_snapshot(snap.as_bytes()).expect("its own snapshot comes back");
        assert!(back.restored);
        assert_eq!(back.cols(), 30);
        let want = ["plain", "bold red and rgb", "inverse"];
        assert_eq!(&texts(&back)[back.total_rows() - 3..], want);
        // the styles came with the text
        let grid = back.term.grid();
        let row1 = &grid[back.line(back.total_rows() - 2)];
        assert!(row1[Column(0)].flags.contains(Flags::BOLD));
        assert_eq!(row1[Column(0)].fg, Color::Named(NamedColor::Red));
        assert!(
            matches!(row1[Column(13)].fg, Color::Spec(rgb) if (rgb.r, rgb.g, rgb.b) == (10, 20, 30))
        );
        let row2 = &grid[back.line(back.total_rows() - 1)];
        assert!(row2[Column(0)].flags.contains(Flags::INVERSE));
        // a restored pane is never stored again as if it were current
        assert!(back.snapshot(64 * 1024).is_none());
    }

    #[test]
    fn nothing_from_the_computer_is_no_snapshot() {
        assert!(Pane::new(20, 5).snapshot(1024).is_none());
        // fed only blank rows
        assert!(fed(20, 5, b"\r\n\r\n").snapshot(1024).is_none());
    }

    #[test]
    fn the_budget_keeps_the_newest_rows() {
        let mut p = Pane::new(40, 10);
        for i in 0..400 {
            p.feed(format!("line {i:03} xxxxxxxxxxxxxxxxxxxxxxxxx\r\n").as_bytes());
        }
        p.feed(b"$ ");
        let snap = p.snapshot(2048).unwrap();
        assert!(snap.len() <= 2048, "{}", snap.len());
        let back = Pane::from_snapshot(snap.as_bytes()).unwrap();
        let t = texts(&back);
        assert_eq!(t.last().unwrap(), "$");
        assert!(t.iter().any(|r| r.starts_with("line 399")));
        assert!(
            !t.iter().any(|r| r.starts_with("line 000")),
            "the oldest rows went first"
        );
        // the history above the screen came back as history
        assert!(back.history_rows() > 0);
        assert_eq!(back.screen_rows(), 10);
    }

    #[test]
    fn a_program_held_tall_keeps_its_rows_not_the_empty_ones_under_them() {
        let mut p = Pane::new(30, 1000);
        p.feed(b"\x1b[?1049h\x1b[Htop row\x1b[2;1Hsecond");
        let snap = p.snapshot(64 * 1024).unwrap();
        let back = Pane::from_snapshot(snap.as_bytes()).unwrap();
        assert_eq!(back.screen_rows(), 2);
        assert_eq!(texts(&back), ["top row", "second"]);
    }

    #[test]
    fn anything_but_a_snapshot_of_this_version_is_ignored() {
        let good = fed(20, 4, b"\x1b[32mok\x1b[0m").snapshot(4096).unwrap();
        assert!(Pane::from_snapshot(good.as_bytes()).is_some());
        let bad = |s: &str| Pane::from_snapshot(s.as_bytes()).is_none();
        // another version, a broken or out-of-bounds size
        assert!(bad(&good.replacen("RIFTSCR1", "RIFTSCR0", 1)));
        assert!(bad("RIFTSCR1 20\nok"));
        assert!(bad("RIFTSCR1 0 4\nok"));
        assert!(bad("RIFTSCR1 20 4 9\nok"));
        assert!(bad("RIFTSCR1 99999 4\nok"));
        assert!(bad("RIFTSCR1 20 99999\nok"));
        assert!(bad("RIFTSCR1 -1 4\nok"));
        assert!(bad("no header at all"));
        // escapes a snapshot never writes: a title, the clipboard, the alt screen, a reset, DCS
        for body in [
            "\x1b]0;title\x07",
            "\x1b]52;c;aGk=\x07",
            "\x1b[?1049h",
            "\x1bc",
            "\x1bP1$r\x1b\\",
            "\x07",
            "\x1b[2J",
            "\u{9b}2J",
            "\x1b[31",
        ] {
            assert!(bad(&format!("RIFTSCR1 20 4\nok{body}")), "{body:?}");
        }
        // not UTF-8, too large
        let mut raw = b"RIFTSCR1 20 4\n".to_vec();
        raw.extend_from_slice(&[0xff, 0xfe]);
        assert!(Pane::from_snapshot(&raw).is_none());
        let huge = format!("RIFTSCR1 20 4\n{}", "x".repeat(MAX_BYTES));
        assert!(bad(&huge));
    }

    #[test]
    fn a_snapshot_paints_only_a_terminal_nothing_fed_yet() {
        let snap = fed(20, 4, b"stored").snapshot(4096).unwrap();
        let mut fresh = Pane::new(20, 4);
        assert!(restore(&mut fresh, snap.as_bytes()));
        assert_eq!(texts(&fresh).last().unwrap(), "stored");
        // twice: the first one already painted it
        assert!(!restore(&mut fresh, snap.as_bytes()));
        // live output is never painted over
        let mut live = fed(20, 4, b"live");
        assert!(!restore(&mut live, snap.as_bytes()));
        assert_eq!(texts(&live)[0], "live");
        // a snapshot that does not check out leaves the terminal as it was
        let mut empty = Pane::new(20, 4);
        assert!(!restore(&mut empty, b"RIFTSCR1 20 4\n\x1b]0;x\x07"));
        assert_eq!(empty.generation, 0);
    }

    #[test]
    fn a_restored_snapshot_shows_its_blocks() {
        let mut p = Pane::new(30, 4);
        p.feed(b"old\r\n".repeat(20).as_slice());
        let a = |s: &str| format!("\x1b]133;{s}\x07");
        let mut feed = String::new();
        for (cmd, out, exit) in [("ls", "a  b", 0), ("git, st;atus%", "fatal", 128)] {
            feed += &format!(
                "{}$ {}{cmd}\r\n{}{out}\r\n{}",
                a("A"),
                a("B"),
                a(&format!("C;{cmd}")),
                a(&format!("D;{exit}"))
            );
        }
        feed += &format!("{}$ {}", a("A"), a("B"));
        p.feed(feed.as_bytes());
        let id = p.marks.list[1].id;
        p.marks.toggle(id);
        let want = |p: &Pane| {
            p.marks
                .list
                .iter()
                .map(|b| {
                    let row = |r: u64| p.row_text((r - p.oldest_abs()) as usize);
                    (
                        b.command.clone(),
                        row(b.prompt),
                        b.output.map(row),
                        b.exit,
                        b.state,
                    )
                })
                .collect::<Vec<_>>()
        };
        let snap = p.snapshot(64 * 1024).unwrap();
        let back = Pane::from_snapshot(snap.as_bytes()).unwrap();
        assert_eq!(want(&back), want(&p), "{snap:?}");
        assert_eq!(back.marks.list.len(), 3);
        // the selection with them: a pane opened again keeps it
        let picked = |p: &Pane| p.marks.list.iter().map(|b| b.selected).collect::<Vec<_>>();
        assert_eq!(picked(&back), [false, true, false]);
        // and how the person switched their long lines, with the choice for
        // all it came after
        let mut q = Pane::from_snapshot(snap.as_bytes()).unwrap();
        q.marks.ask(7);
        let ids: Vec<u64> = q.marks.list.iter().map(|b| b.id).collect();
        q.marks.set_wrap(ids[1], true);
        q.marks.set_wrap(ids[2], false);
        q.restored = false;
        let mut again = Pane::from_snapshot(q.snapshot(64 * 1024).unwrap().as_bytes()).unwrap();
        let wrap = |p: &Pane| p.marks.list.iter().map(|b| b.wrap).collect::<Vec<_>>();
        assert_eq!(wrap(&again), [None, Some(true), Some(false)]);
        assert_eq!(picked(&again), [false, true, false]);
        assert!(!again.marks.ask(7) && again.marks.ask(8));
        assert_eq!(wrap(&again), [None; 3]);
        // a small budget keeps the newest rows and only their blocks
        let snap = p.snapshot(160).unwrap();
        assert!(snap.len() <= 160, "{}", snap.len());
        let back = Pane::from_snapshot(snap.as_bytes()).unwrap();
        let all = want(&p);
        assert!(
            !back.marks.list.is_empty() && back.marks.list.len() < all.len(),
            "{snap:?}"
        );
        assert_eq!(want(&back), all[all.len() - back.marks.list.len()..]);
        // a malformed list drops the snapshot, as a malformed body does
        let good = p.snapshot(64 * 1024).unwrap();
        let (head, rest) = good.split_once('\n').unwrap();
        let n: usize = head.rsplit(' ').next().unwrap().parse().unwrap();
        let broken = format!(
            "{head}\n{}{}",
            rest[..n].replacen(",d,", ",x,", 1),
            &rest[n..]
        );
        assert!(Pane::from_snapshot(broken.as_bytes()).is_none());
        let short = format!("{} 99999\n{}", &head[..head.rfind(' ').unwrap()], rest);
        assert!(Pane::from_snapshot(short.as_bytes()).is_none());
        // a selected block past the list, or not a number, drops it too
        for bad in ["9", "x", "1,", ""] {
            let list = rest[..n].replacen("\n1", &format!("\n{bad}"), 1);
            let head = format!("{} {}", &head[..head.rfind(' ').unwrap()], list.len());
            let s = format!("{head}\n{list}{}", &rest[n..]);
            let back = Pane::from_snapshot(s.as_bytes());
            if bad.is_empty() {
                assert!(back.is_some_and(|b| picked(&b) == [false; 3]), "{bad:?}");
            } else {
                assert!(back.is_none(), "{bad:?}");
            }
        }
        // a snapshot without blocks (an older one) still paints
        let plain = fed(20, 4, b"stored").snapshot(4096).unwrap();
        assert!(plain.starts_with("RIFTSCR1 20 1\n"), "{plain:?}");
        assert!(
            Pane::from_snapshot(plain.as_bytes())
                .unwrap()
                .marks
                .list
                .is_empty()
        );
    }

    #[test]
    fn wide_characters_and_marks_come_back_whole() {
        let p = fed(20, 3, "日本 e\u{301}".as_bytes());
        let back = Pane::from_snapshot(p.snapshot(4096).unwrap().as_bytes()).unwrap();
        assert_eq!(texts(&back).last().unwrap(), "日本 e\u{301}");
    }
}
