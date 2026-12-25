use super::*;
use alacritty_terminal::event::VoidListener;
use alacritty_terminal::term::Config;

struct Dims(usize, usize);

impl Dimensions for Dims {
    fn total_lines(&self) -> usize {
        self.1
    }
    fn screen_lines(&self) -> usize {
        self.1
    }
    fn columns(&self) -> usize {
        self.0
    }
}

/// How the program at the far end answers a key.
type Program = Box<dyn FnMut(&[u8]) -> Vec<u8>>;

/// A terminal, a link that takes `rtt` ms there and back, and a program.
struct Link {
    term: Term<VoidListener>,
    parser: alacritty_terminal::vte::ansi::Processor,
    echo: Echo,
    now: u64,
    rtt: u64,
    program: Program,
    /// Output under way: when it arrives.
    coming: VecDeque<(u64, Vec<u8>)>,
    /// Every picture that was shown: the time and the row as painted.
    shown: Vec<(u64, String)>,
}

impl Link {
    fn new(rtt: u64, start: &str, program: Program) -> Link {
        let mut link = Link {
            term: Term::new(Config::default(), &Dims(40, 10), VoidListener),
            parser: Default::default(),
            echo: Echo::default(),
            now: 1_000,
            rtt,
            program,
            coming: VecDeque::new(),
            shown: Vec::new(),
        };
        link.parser.advance(&mut link.term, start.as_bytes());
        link
    }

    fn row(&self) -> Option<Row> {
        Row::of(&self.term, 0)
    }

    fn key(&mut self, input: &str) {
        self.echo.typed(input.as_bytes(), self.row(), self.now);
        let answer = (self.program)(input.as_bytes());
        if !answer.is_empty() {
            self.coming.push_back((self.now + self.rtt, answer));
        }
        self.paint();
    }

    /// Type each character `gap` ms after the last.
    fn text(&mut self, text: &str, gap: u64) {
        for c in text.chars() {
            self.key(&c.to_string());
            self.pass(gap);
        }
    }

    fn pass(&mut self, ms: u64) {
        for _ in 0..ms {
            self.now += 1;
            while self.coming.front().is_some_and(|(at, _)| *at <= self.now) {
                let (_, bytes) = self.coming.pop_front().unwrap();
                self.parser.advance(&mut self.term, &bytes);
            }
            let row = self.row();
            self.echo.seen(row.as_ref(), self.now);
            self.paint();
        }
    }

    /// The cursor's row as painted, with `|` at the cursor.
    fn picture(&self) -> String {
        let Some(row) = self.row() else {
            return String::new();
        };
        let mut cells: Vec<char> = row.cells.iter().map(|c| c.ch).collect();
        let mut cursor = row.cursor;
        if let Some(o) = self.echo.overlay(Show::Always, self.now)
            && o.abs == row.abs
        {
            for c in o.cells {
                cells[c.col] = c.ch;
            }
            cursor = o.cursor;
        }
        let mut out = String::new();
        for (n, c) in cells.iter().enumerate() {
            if n == cursor {
                out.push('|');
            }
            if *c != '\0' {
                out.push(*c);
            }
        }
        out.trim_end().to_string()
    }

    fn paint(&mut self) {
        let picture = self.picture();
        if self.shown.last().is_none_or(|(_, p)| *p != picture) {
            self.shown.push((self.now, picture));
        }
    }

    fn ever(&self, text: &str) -> bool {
        self.shown.iter().any(|(_, p)| p.contains(text))
    }
}

/// A line editor as readline draws it: the text after the prompt is written
/// again from the start on each key.
fn editor(prompt: &'static str) -> Program {
    let (mut line, mut at) = (Vec::<char>::new(), 0usize);
    Box::new(move |input| {
        match input {
            b"\x7f" if at > 0 => {
                at -= 1;
                line.remove(at);
            }
            b"\x1b[D" => at = at.saturating_sub(1),
            b"\x1b[C" => at = (at + 1).min(line.len()),
            b"\r" => {
                line.clear();
                at = 0;
                return format!("\r\n{prompt}").into_bytes();
            }
            b"\x1b[A" => {
                line = "git status".chars().collect();
                at = line.len();
            }
            _ => {
                for c in std::str::from_utf8(input).unwrap().chars() {
                    if !c.is_control() {
                        line.insert(at, c);
                        at += 1;
                    }
                }
            }
        }
        let text: String = line.iter().collect();
        let back: usize = line[at..].iter().map(|c| char_width(*c).unwrap()).sum();
        let mut out = format!("\r{prompt}{text}\x1b[K");
        if back > 0 {
            out.push_str(&format!("\x1b[{back}D"));
        }
        out.into_bytes()
    })
}

fn shell(rtt: u64) -> Link {
    Link::new(rtt, "$ ", editor("$ "))
}

#[test]
fn a_letter_shows_at_once_after_the_first_echo() {
    let mut l = shell(300);
    l.key("e");
    assert_eq!(l.picture(), "$ |", "not trusted yet");
    l.pass(310);
    assert_eq!(l.picture(), "$ e|");
    l.key("c");
    assert_eq!(l.picture(), "$ ec|");
    l.key("h");
    l.key("o");
    assert_eq!(l.picture(), "$ echo|");
    l.key("\x7f");
    assert_eq!(l.picture(), "$ ech|");
    l.pass(600);
    assert_eq!(l.picture(), "$ ech|");
    assert_eq!(l.echo.waiting(), 0);
    assert!(l.echo.delay().unwrap() > 290.0);
}

#[test]
fn fast_typing_never_shows_a_wrong_row() {
    for rtt in [0, 5, 50, 150, 300, 900] {
        for gap in [1, 7, 40, 90, 200] {
            let mut l = shell(rtt);
            let line = "hello all, little llama";
            l.text(line, gap);
            l.pass(1_200);
            assert_eq!(l.picture(), format!("$ {line}|"));
            for (at, p) in &l.shown {
                let p = p.replace('|', "");
                let p = p.strip_prefix("$ ").unwrap_or("");
                assert!(line.starts_with(p), "{rtt}/{gap} at {at}: {p:?}");
            }
            // each picture only grew
            let lens: Vec<usize> = l.shown.iter().map(|(_, p)| p.len()).collect();
            assert!(lens.is_sorted(), "{rtt}/{gap}: {:?}", l.shown);
        }
    }
}

#[test]
fn a_password_never_shows() {
    let quiet: Program = Box::new(|input| match input {
        b"\r" => b"\r\n$ ".to_vec(),
        _ => Vec::new(),
    });
    let mut l = Link::new(200, "Password: ", quiet);
    l.text("hunter2", 60);
    l.pass(6_000);
    l.text("again", 300);
    assert!(
        l.shown.iter().all(|(_, p)| p == "Password: |"),
        "{:?}",
        l.shown
    );
}

#[test]
fn a_masked_field_never_shows_what_is_typed() {
    let stars: Program = Box::new(|_| b"*".to_vec());
    let mut l = Link::new(200, "Password: ", stars);
    // a password with the mask's own character in it
    l.text("a*b*cdefg*h", 90);
    l.pass(1_000);
    for (_, p) in &l.shown {
        let typed = p.trim_start_matches("Password: ").replace(['*', '|'], "");
        assert_eq!(typed, "", "{p:?}");
    }
}

#[test]
fn a_password_prompt_after_a_trusted_line_starts_without_trust() {
    let mut line = editor("$ ");
    let mut asks = false;
    let sudo: Program = Box::new(move |input| {
        if input == b"\r" {
            asks = true;
            return b"\r\n[sudo] password for rift: ".to_vec();
        }
        if asks { Vec::new() } else { line(input) }
    });
    let mut l = Link::new(150, "$ ", sudo);
    l.text("sudo ls", 80);
    l.key("\r");
    // the password is typed before the prompt arrives, its first character
    // the prompt's own last ones
    l.text(": trombone", 40);
    l.pass(3_000);
    assert!(l.ever("$ sudo ls"));
    for (_, p) in l.shown.iter().filter(|(_, p)| p.contains("password")) {
        assert_eq!(p, "[sudo] password for rift: |");
    }
    assert!(!l.ever("trom"));
}

#[test]
fn keys_typed_ahead_of_the_next_prompt_find_their_place() {
    let mut l = shell(200);
    l.text("ls", 50);
    l.key("\r");
    l.text("cd /tmp/llama", 45);
    l.pass(1_000);
    assert_eq!(l.picture(), "$ cd /tmp/llama|");
    for (_, p) in &l.shown {
        let p = p.replace('|', "");
        let p = p.strip_prefix("$ ").unwrap_or("");
        assert!(
            "ls".starts_with(p) || "cd /tmp/llama".starts_with(p),
            "{p:?}"
        );
    }
    // and the later letters were ahead of their echo
    let shown = l.shown.iter().find(|(_, p)| p.contains("llama")).unwrap().0;
    let echoed = l.now - 1_000 - 45 + 200;
    assert!(shown < echoed, "{shown} {echoed}");
}

#[test]
fn editing_in_the_middle_moves_the_rest() {
    let mut l = shell(200);
    l.text("ab cd", 60);
    l.pass(500);
    for _ in 0..3 {
        l.key("\x1b[D");
    }
    assert_eq!(l.picture(), "$ ab| cd");
    l.key("x");
    assert_eq!(l.picture(), "$ abx| cd");
    l.key("\x7f");
    l.key("\x7f");
    assert_eq!(l.picture(), "$ a| cd");
    l.key("\x1b[C");
    assert_eq!(l.picture(), "$ a |cd");
    l.pass(800);
    assert_eq!(l.picture(), "$ a |cd");
    assert_eq!(l.echo.waiting(), 0);
}

#[test]
fn backspace_stops_at_the_prompt() {
    let mut l = shell(200);
    l.text("a", 300);
    for _ in 0..4 {
        l.key("\x7f");
    }
    assert_eq!(l.picture(), "$ |");
    l.pass(1_000);
    assert!(
        l.shown.iter().all(|(_, p)| p.starts_with("$ ")),
        "{:?}",
        l.shown
    );
}

#[test]
fn a_recalled_line_is_left_to_the_program() {
    let mut l = shell(200);
    l.text("ls", 250);
    l.key("\x1b[A");
    assert_eq!(l.picture(), "$ ls|");
    l.pass(400);
    assert_eq!(l.picture(), "$ git status|");
    l.key("x");
    assert_eq!(l.picture(), "$ git status|", "trust starts again");
    l.pass(250);
    l.key("y");
    assert_eq!(l.picture(), "$ git statusxy|");
}

#[test]
fn a_wrong_guess_goes_away_with_the_answer() {
    // a program that shows capitals for the letters after the third
    let mut n = 0;
    let odd: Program = Box::new(move |input| {
        n += 1;
        if n > 3 {
            input.to_ascii_uppercase()
        } else {
            input.to_vec()
        }
    });
    let mut l = Link::new(200, "> ", odd);
    l.text("abc", 250);
    l.key("d");
    assert_eq!(l.picture(), "> abcd|");
    l.pass(200 + GRACE_MS + 2);
    assert_eq!(l.picture(), "> abcD|");
    assert!(!l.echo.trusted());
    l.key("e");
    assert_eq!(l.picture(), "> abcD|");
}

#[test]
fn a_letter_without_an_answer_goes_away() {
    let mut n = 0;
    let stops: Program = Box::new(move |input| {
        n += 1;
        if n > 2 { Vec::new() } else { input.to_vec() }
    });
    let mut l = Link::new(100, "> ", stops);
    l.text("ab", 200);
    l.key("c");
    assert_eq!(l.picture(), "> abc|");
    let o = l.echo.overlay(Show::Always, l.now).unwrap();
    assert!(!o.late);
    l.pass(LATE_MS + 1);
    assert!(l.echo.overlay(Show::Always, l.now).unwrap().late);
    l.pass(EXPIRE_MS);
    assert_eq!(l.picture(), "> ab|");
}

#[test]
fn vim_commands_show_nothing() {
    // normal mode over "hello": `l` moves, `x` deletes, letters are not shown
    let start = "\x1b[?1049h\x1b[Hhello world\x1b[1;1H";
    let mut col = 0usize;
    let mut text = "hello world".to_string();
    let vim: Program = Box::new(move |input| match input {
        b"l" => {
            col += 1;
            format!("\x1b[1;{}H", col + 1).into_bytes()
        }
        b"x" => {
            text.remove(col);
            format!("\x1b[1;1H{text}\x1b[K\x1b[1;{}H", col + 1).into_bytes()
        }
        _ => Vec::new(),
    });
    let mut l = Link::new(150, start, vim);
    l.text("lllllxjklxx", 70);
    l.pass(1_000);
    for (_, p) in &l.shown {
        let p = p.replace('|', "");
        assert!(
            [
                "hello world",
                "helloworld",
                "hellowrld",
                "helloworl",
                "hellowld"
            ]
            .contains(&p.as_str())
                || p.starts_with("hello"),
            "{p:?}"
        );
        assert!(
            !p.contains('j') && !p.contains('k') && !p.contains('x'),
            "{p:?}"
        );
    }
}

#[test]
fn the_last_column_and_the_wrap_are_left_to_the_program() {
    let mut l = Link::new(200, "$ ", Box::new(|i| i.to_vec()));
    let long: String = ('a'..='z').chain('a'..='z').collect();
    l.text(&long, 40);
    l.pass(1_000);
    let row = l.row().unwrap();
    assert_eq!(row.abs, 1);
    for (_, p) in &l.shown {
        let p = p.replace('|', "");
        let p = p.trim_start_matches("$ ");
        assert!(long.contains(p), "{p:?}");
    }
    assert_eq!(l.picture(), format!("{}|", &long[38..]));
}

#[test]
fn wide_letters_take_two_cells() {
    let mut l = shell(200);
    l.text("a", 250);
    l.key("漢");
    l.key("字");
    assert_eq!(l.picture(), "$ a漢字|");
    let o = l.echo.overlay(Show::Always, l.now).unwrap();
    assert_eq!((o.cursor, o.cells.len()), (7, 4));
    l.key("\x7f");
    assert_eq!(l.picture(), "$ a漢|");
    l.pass(400);
    assert_eq!(l.picture(), "$ a漢|");
    // a mark that joins the letter before it is not guessed
    l.key("\u{301}");
    assert_eq!(l.picture(), "$ a漢|");
}

#[test]
fn a_suggestion_past_the_cursor_is_written_over() {
    let start = "$ g\x1b[90mit status\x1b[0m\x1b[4G";
    let mut l = Link::new(200, start, Box::new(|i| i.to_vec()));
    l.key("i");
    l.pass(210);
    l.key("t");
    assert_eq!(l.picture(), "$ git| status");
}

#[test]
fn a_box_around_the_input_stays_where_it_is() {
    let start = "\x1b[?25l\x1b[2;1H│ > \x1b[7m \x1b[27m                   │";
    let mut at = 5;
    let agent: Program = Box::new(move |input| {
        let out = format!(
            "\x1b[2;{at}H{}\x1b[7m \x1b[27m\x1b[8;1H",
            std::str::from_utf8(input).unwrap()
        );
        at += 1;
        out.into_bytes()
    });
    let mut l = Link::new(200, start, agent);
    l.text("fix", 250);
    l.key("e");
    l.key("d");
    assert_eq!(
        l.picture(),
        "│ > fixed|                  │".replacen("                  │", "               │", 1)
    );
    let o = l.echo.overlay(Show::Always, l.now).unwrap();
    assert!(o.painted && o.cursor == 9 && o.cursor_was == 7);
}

#[test]
fn a_resize_or_another_screen_forgets_the_guesses() {
    let mut l = shell(200);
    l.text("ab", 250);
    l.key("c");
    assert_eq!(l.picture(), "$ abc|");
    l.term.resize(Dims(60, 10));
    let row = l.row();
    l.echo.seen(row.as_ref(), l.now);
    assert_eq!((l.echo.waiting(), l.echo.trusted()), (0, false));

    let mut l = shell(200);
    l.text("ab", 250);
    l.key("c");
    l.parser.advance(&mut l.term, b"\x1b[?1049h");
    let row = l.row();
    l.echo.seen(row.as_ref(), l.now);
    assert_eq!((l.echo.waiting(), l.echo.trusted()), (0, false));
}

#[test]
fn guesses_show_only_while_the_echo_is_slow() {
    for (rtt, slow) in [(5, false), (25, false), (50, true), (300, true)] {
        let mut l = shell(rtt);
        l.text("abc", rtt + 20);
        l.key("d");
        assert_eq!(
            l.echo.overlay(Show::WhenSlow, l.now).is_some(),
            slow,
            "{rtt}"
        );
        assert!(l.echo.overlay(Show::Always, l.now).is_some());
        // a link that got faster: shown until it is well below
        l.pass(rtt + 1);
        l.rtt = 1;
        for _ in 0..20 {
            l.key("e");
            l.pass(5);
        }
        l.key("f");
        assert!(l.echo.overlay(Show::WhenSlow, l.now).is_none(), "{rtt}");
    }
}

#[test]
fn a_paste_ends_the_trust() {
    let mut l = shell(200);
    l.text("ab", 250);
    l.echo.other_input(l.now);
    l.coming.push_back((l.now + 200, b"pasted".to_vec()));
    l.key("c");
    assert_eq!(l.picture(), "$ ab|");
}

#[test]
fn the_next_look_is_due_while_keys_wait() {
    let mut l = shell(200);
    assert_eq!(l.echo.due(l.now), None);
    l.text("a", 250);
    assert_eq!(l.echo.due(l.now), None);
    l.key("b");
    assert!(l.echo.due(l.now).is_some_and(|t| t > l.now));
}

/// A real session over ssh with a delay on the link (`scripts/typing-echo/`):
/// each key as it was written and each piece of output as it arrived.
struct Recording {
    name: String,
    delay: u64,
    events: Vec<(u64, bool, Vec<u8>)>,
}

fn recordings() -> Vec<Recording> {
    let dir = std::env::var_os("RIFT_ECHO_RECORDINGS").map_or_else(
        || std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures"),
        Into::into,
    );
    let mut all: Vec<Recording> = std::fs::read_dir(dir)
        .unwrap()
        .map(|f| f.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "jsonl"))
        .map(|path| {
            let name = path.file_stem().unwrap().to_str().unwrap().to_string();
            let events = std::fs::read_to_string(&path)
                .unwrap()
                .lines()
                .map(|l| {
                    let (at, kind, text): (u64, String, String) = serde_json::from_str(l).unwrap();
                    // output is bytes written as latin-1
                    let bytes = if kind == "out" {
                        text.chars().map(|c| c as u8).collect()
                    } else {
                        text.into_bytes()
                    };
                    (at, kind == "key", bytes)
                })
                .collect();
            Recording {
                delay: name.rsplit('-').next().unwrap().parse().unwrap(),
                name,
                events,
            }
        })
        .collect();
    all.sort_by(|a, b| a.name.cmp(&b.name));
    all
}

/// What a replay showed.
#[derive(Default)]
struct Shown {
    /// Letters guessed before the program showed them.
    early: usize,
    /// Characters typed.
    typed: usize,
    /// Guessed cells the program never drew: row, column, what, from, to.
    wrong: Vec<(u64, usize, char, u64, u64)>,
    /// Text of every row while a guess was on it.
    rows: Vec<String>,
}

fn replay(rec: &Recording) -> Shown {
    let mut term = Term::new(Config::default(), &Dims(80, 24), VoidListener);
    let mut parser: alacritty_terminal::vte::ansi::Processor = Default::default();
    let mut echo = Echo::default();
    let mut out = Shown::default();
    // cells shown as guesses and not drawn by the program yet
    let mut open: std::collections::HashMap<(u64, usize, char), (u64, u64)> = Default::default();
    let end = rec.events.last().unwrap().0 + 6_000;
    let mut next = 0;
    for now in 0..end {
        while let Some((_, key, bytes)) = rec.events.get(next).filter(|e| e.0 <= now) {
            let scrolled = term.grid().history_size() as u64;
            if *key {
                out.typed += keys_of(bytes)
                    .iter()
                    .filter(|k| matches!(k, Key::Type(_)))
                    .count();
                echo.typed(bytes, Row::of(&term, scrolled), now);
            } else {
                parser.advance(&mut term, bytes);
            }
            next += 1;
        }
        let scrolled = term.grid().history_size() as u64;
        let row = Row::of(&term, scrolled);
        echo.seen(row.as_ref(), now);
        let grid = term.grid();
        open.retain(|&(abs, col, ch), _| {
            let real = (abs >= scrolled)
                .then(|| cell_of(&grid[Line((abs - scrolled) as i32)][Column(col)]).ch);
            let drawn = real == Some(ch);
            out.early += drawn as usize;
            !drawn
        });
        if let (Some(o), Some(row)) = (echo.overlay(Show::WhenSlow, now), row) {
            assert_eq!(o.abs, row.abs, "{} at {now}", rec.name);
            for c in &o.cells {
                if row.cells[c.col].ch != c.ch {
                    open.entry((o.abs, c.col, c.ch)).or_insert((now, now)).1 = now;
                }
            }
            let text: String = row.cells.iter().map(|c| c.ch).collect();
            if out.rows.last() != Some(&text) {
                out.rows.push(text);
            }
        }
    }
    out.wrong = open
        .into_iter()
        // a blank or a moved letter is no wrong letter: it was typed over
        .map(|((abs, col, ch), (from, to))| (abs, col, ch, from, to))
        .collect();
    out.wrong.sort_by_key(|w| w.3);
    out
}

#[test]
fn real_sessions_over_a_slow_link_show_no_wrong_letter_that_stays() {
    for rec in recordings() {
        let shown = replay(&rec);
        eprintln!(
            "{:<11} typed {:>3} early {:>3} wrong {:>2} {:?}",
            rec.name,
            shown.typed,
            shown.early,
            shown.wrong.len(),
            shown.wrong
        );
        // a prompt that asks for a secret (bash's prompt
        // follows `read -s` on the same row)
        for row in &shown.rows {
            let asks = ["Password:", "[sudo]", "Current password", "New password"];
            assert!(
                !asks.iter().any(|a| row.starts_with(a)) || row.contains("~$ "),
                "{}: {row}",
                rec.name
            );
        }
        // a wrong guess is gone with the answer, one trip of the link later
        for &(.., from, to) in &shown.wrong {
            assert!(
                to - from <= rec.delay + 100,
                "{}: {:?}",
                rec.name,
                shown.wrong
            );
        }
        assert!(
            shown.wrong.len() * 20 <= shown.typed,
            "{}: {:?}",
            rec.name,
            shown.wrong
        );
        // and line editors show most letters ahead of their echo
        if ["bash", "psql"].iter().any(|n| rec.name.starts_with(n)) {
            assert!(
                shown.early * 2 > shown.typed,
                "{}: {}",
                rec.name,
                shown.early
            );
        }
    }
}
