//! Items as rows of terminal text, in the look Claude Code has in a
//! terminal: `> prompt`, `● text`, `● Tool(argument)` with `⎿  result`
//! below. Words wrap at the given width under the text they belong to; code
//! and diffs wrap by character. A row holds SGR codes of the 16 theme
//! colours and links to web pages, nothing else that a terminal acts on, and
//! ends in the default style.

use super::feed::{Body, Feed, Item};
use super::tool::{DiffLine, Tool, ToolState};
use crate::code_highlight::{self, Kind};
use crate::markdown::{self, Block, Span};
use alacritty_terminal::term::width::{Cluster, Placement};
use std::path::Path;

/// Narrower than this the rows stay this wide.
pub const MIN_COLS: usize = 20;
/// The cells of a list's or a code line's own indent, at most this part.
const INDENT_PART: usize = 3;
const MAX_URL: usize = 2048;
/// The rows of a message that waits for the agent.
const QUEUED_ROWS: usize = 3;

const RED: u8 = 1;
const GREEN: u8 = 2;
const YELLOW: u8 = 3;
const MAGENTA: u8 = 5;
const CYAN: u8 = 6;

/// The screen the rows are for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub cols: usize,
    pub rows: usize,
    /// The terminal draws ambiguous characters two cells wide
    /// (`ambiguous_width = "wide"`).
    pub ambiguous_wide: bool,
}

impl Size {
    pub fn new(cols: usize, rows: usize) -> Size {
        Size {
            cols,
            rows,
            ambiguous_wide: false,
        }
    }
}

/// The whole feed: rows with `\r\n` between them, none after the last.
pub fn render(feed: &Feed, size: Size) -> Vec<u8> {
    let page = Page::new(size);
    let mut rows = page.head(feed);
    for item in feed.items() {
        rows.extend(page.item(item));
    }
    rows.extend(page.tail(feed));
    trim_first(&mut rows);
    rows.join("\r\n").into_bytes()
}

/// Each item starts with an empty row; the first of the view has none.
pub(crate) fn trim_first(rows: &mut Vec<String>) {
    if rows.first().is_some_and(String::is_empty) {
        rows.remove(0);
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Look {
    fg: Option<u8>,
    bold: bool,
    dim: bool,
    italic: bool,
    underline: bool,
}

impl Look {
    const PLAIN: Look = Look {
        fg: None,
        bold: false,
        dim: false,
        italic: false,
        underline: false,
    };
    const DIM: Look = Look {
        dim: true,
        ..Look::PLAIN
    };
    const BOLD: Look = Look {
        bold: true,
        ..Look::PLAIN
    };

    const fn color(fg: u8) -> Look {
        Look {
            fg: Some(fg),
            ..Look::PLAIN
        }
    }

    fn sgr(self) -> String {
        let mut out = String::from("\x1b[0");
        for (on, code) in [
            (self.bold, ";1"),
            (self.dim, ";2"),
            (self.italic, ";3"),
            (self.underline, ";4"),
        ] {
            if on {
                out.push_str(code);
            }
        }
        if let Some(fg) = self.fg {
            out.push_str(&format!(";3{fg}"));
        }
        out.push('m');
        out
    }
}

/// A run of text in one style.
#[derive(Debug, Clone, Default)]
struct Run {
    text: String,
    look: Look,
    url: Option<String>,
}

fn run(text: impl Into<String>, look: Look) -> Run {
    Run {
        text: text.into(),
        look,
        url: None,
    }
}

/// What stays on one row: a character with all that joins it.
struct Glyph {
    text: String,
    width: usize,
    /// Index of its run.
    run: usize,
}

impl Glyph {
    fn blank(&self) -> bool {
        self.text == " "
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wrap {
    Word,
    Char,
}

pub(crate) struct Page {
    cols: usize,
    ambiguous_wide: bool,
}

impl Page {
    pub(crate) fn new(size: Size) -> Page {
        Page {
            cols: size.cols.max(MIN_COLS),
            ambiguous_wide: size.ambiguous_wide,
        }
    }

    /// The rows above the items.
    pub(crate) fn head(&self, feed: &Feed) -> Vec<String> {
        if !feed.earlier() {
            return Vec::new();
        }
        let text = run("… Earlier steps are not shown", Look::DIM);
        self.wrap(&[text], self.cols, 2, Wrap::Word)
    }

    /// The rows below the items.
    pub(crate) fn tail(&self, feed: &Feed) -> Vec<String> {
        if !feed.running() {
            return Vec::new();
        }
        let line = run("✻ Working…", Look::color(YELLOW));
        let mut rows = vec![String::new()];
        rows.extend(self.wrap(&[line], self.cols, 2, Wrap::Word));
        for text in feed.queued() {
            let mut lines = self.lines(text, self.cols - 2, Look::DIM);
            if lines.len() > QUEUED_ROWS {
                lines.truncate(QUEUED_ROWS - 1);
                lines.push(styled("…", Look::DIM));
            }
            lines.push(styled("(queued)", Look::DIM));
            rows.push(String::new());
            rows.extend(self.under(lines, run("> ", Look::DIM)));
        }
        rows
    }

    /// An item's rows with an empty one before them; none when it has
    /// nothing to show.
    pub(crate) fn item(&self, item: &Item) -> Vec<String> {
        let inner = self.cols - 2;
        let mut rows = match &item.body {
            Body::Prompt(text) => {
                let rows = self.lines(text, inner, Look::DIM);
                self.under(rows, run("> ", Look::DIM))
            }
            Body::Message(m) => {
                let rows = self.markdown(&m.text(), inner);
                self.under(rows, run("● ", Look::PLAIN))
            }
            Body::Note { text, error, .. } => {
                let look = if *error { Look::color(RED) } else { Look::DIM };
                let rows = self.lines(text, inner, look);
                self.under(rows, run("● ", look))
            }
            Body::Tool { tool, .. } => self.tool(tool),
        };
        while rows.last().is_some_and(String::is_empty) {
            rows.pop();
        }
        if rows.is_empty() {
            return rows;
        }
        // the answer of the user's own command stays with the command
        if matches!(&item.body, Body::Tool { tool, .. } if tool.name.is_empty()) {
            return rows;
        }
        let mut out = vec![String::new()];
        out.extend(rows);
        out
    }

    // ------------------------------------------------------------- tools --

    fn tool(&self, tool: &Tool) -> Vec<String> {
        let mark = match tool.state {
            ToolState::Done => Look::color(GREEN),
            ToolState::Failed => Look::color(RED),
            _ => Look::DIM,
        };
        let mut head = vec![run("● ", mark), run(&tool.name, Look::BOLD)];
        if !tool.arg.is_empty() {
            head.push(run(format!("({})", tool.arg), Look::PLAIN));
        }
        let mut rows = match tool.name.as_str() {
            "" => Vec::new(),
            _ => self.wrap(&head, self.cols, 4, Wrap::Word),
        };

        let (r, width) = (&tool.result, self.cols - 5);
        let text = if tool.state == ToolState::Failed {
            Look::color(RED)
        } else {
            Look::PLAIN
        };
        let mut below = Vec::new();
        let empty = r.summary.is_empty() && r.lines.is_empty() && r.diff.is_empty();
        let state = match tool.state {
            ToolState::Running => "Running…",
            ToolState::Waiting => "Waiting for your answer…",
            ToolState::Ended => "No result",
            _ if empty => "Done",
            _ => "",
        };
        if !state.is_empty() {
            below = self.wrap(&[run(state, Look::DIM)], width, 0, Wrap::Word);
        } else if !r.summary.is_empty() {
            below = self.wrap(&[run(&r.summary, text)], width, 2, Wrap::Word);
        }
        for line in &r.lines {
            below.extend(self.code_line(&[run(expand_tabs(line), text)], width));
        }
        below.extend(self.diff(&r.diff, width));
        if r.hidden > 0 {
            let s = if r.hidden == 1 { "" } else { "s" };
            let more = run(format!("… +{} line{s}", r.hidden), Look::DIM);
            below.extend(self.wrap(&[more], width, 0, Wrap::Word));
        }
        rows.extend(self.under(below, run("  ⎿  ", Look::DIM)));
        rows
    }

    fn diff(&self, lines: &[DiffLine], width: usize) -> Vec<String> {
        let last = lines.iter().filter_map(|l| match l {
            DiffLine::Same(n, _) | DiffLine::Removed(n, _) | DiffLine::Added(n, _) => *n,
            _ => None,
        });
        let digits = last.max().map_or(0, |n| n.to_string().len());
        let mut out = Vec::new();
        for line in lines {
            let (n, sign, text, look) = match line {
                DiffLine::Gap => {
                    out.extend(self.wrap(&[run("...", Look::DIM)], width, 0, Wrap::Word));
                    continue;
                }
                DiffLine::File(path) => {
                    out.extend(self.wrap(&[run(path, Look::BOLD)], width, 2, Wrap::Word));
                    continue;
                }
                DiffLine::Same(n, t) => (n, ' ', t, Look::PLAIN),
                DiffLine::Removed(n, t) => (n, '-', t, Look::color(RED)),
                DiffLine::Added(n, t) => (n, '+', t, Look::color(GREEN)),
            };
            let n = n.map(|n| n.to_string()).unwrap_or_default();
            let number = match digits {
                0 => String::new(),
                _ => format!("{n:>digits$} "),
            };
            let dim = if sign == ' ' { Look::DIM } else { look };
            let runs = [
                run(number, dim),
                run(sign.to_string(), look),
                run(expand_tabs(text), look),
            ];
            let hang = if digits == 0 { 1 } else { digits + 2 };
            out.extend(self.wrap(&runs, width, hang, Wrap::Char));
        }
        out
    }

    // ---------------------------------------------------------- markdown --

    fn markdown(&self, text: &str, width: usize) -> Vec<String> {
        let lines: Vec<String> = text.lines().map(String::from).collect();
        let mut out: Vec<String> = Vec::new();
        let mut after_item = false;
        for block in markdown::parse(&lines) {
            let is_item = matches!(block, Block::Item { .. });
            let rows = self.block(&block, width);
            if rows.is_empty() {
                continue;
            }
            if !out.is_empty() && !(is_item && after_item) {
                out.push(String::new());
            }
            out.extend(rows);
            after_item = is_item;
        }
        out
    }

    fn block(&self, block: &Block, width: usize) -> Vec<String> {
        match block {
            Block::Heading { level, spans, .. } => {
                let look = Look {
                    underline: *level == 1,
                    ..Look::BOLD
                };
                self.wrap(&runs(spans, look), width, 0, Wrap::Word)
            }
            Block::Paragraph { spans, .. } => {
                self.wrap(&runs(spans, Look::PLAIN), width, 0, Wrap::Word)
            }
            Block::Quote(spans) => {
                let look = Look {
                    italic: true,
                    ..Look::DIM
                };
                let rows = self.wrap(&runs(spans, look), width - 2, 0, Wrap::Word);
                self.under(rows, run("  ", Look::PLAIN))
            }
            Block::Item {
                depth,
                marker,
                spans,
            } => {
                let marker = if marker == "•" { "-" } else { marker };
                let indent = (depth * 2).min(width / INDENT_PART);
                let lead = format!("{}{marker} ", " ".repeat(indent));
                let hang = self.width(&lead).min(width / 2);
                let mut all = vec![run(lead, Look::PLAIN)];
                all.extend(runs(spans, Look::PLAIN));
                self.wrap(&all, width, hang, Wrap::Word)
            }
            Block::Code { lang, lines } => self.code(lang, lines, width),
            Block::Rule => vec![styled("---", Look::DIM)],
            Block::Table { header, rows, .. } => self.table(header, rows, width),
        }
    }

    fn code(&self, lang: &str, lines: &[String], width: usize) -> Vec<String> {
        let lang = code_highlight::lang_for(Path::new(&format!("x.{}", extension(lang))));
        let mut state = code_highlight::State::default();
        let mut out = Vec::new();
        for line in lines {
            let line = expand_tabs(line);
            let mut runs = Vec::new();
            let mut at = 0;
            for (range, kind) in code_highlight::line(lang, &mut state, &line) {
                let look = match kind {
                    Kind::Keyword => Look::color(MAGENTA),
                    Kind::String => Look::color(GREEN),
                    Kind::Number => Look::color(YELLOW),
                    Kind::Comment => Look::DIM,
                };
                runs.push(run(&line[at..range.start], Look::PLAIN));
                runs.push(run(&line[range.clone()], look));
                at = range.end;
            }
            runs.push(run(&line[at..], Look::PLAIN));
            out.extend(self.code_line(&runs, width));
        }
        out
    }

    /// A line of code: a wrapped part goes a little under its own indent.
    fn code_line(&self, runs: &[Run], width: usize) -> Vec<String> {
        let text = runs.iter().flat_map(|r| r.text.chars());
        let indent = text.take_while(|c| *c == ' ').count();
        self.wrap(
            runs,
            width,
            (indent + 2).min(width / INDENT_PART),
            Wrap::Char,
        )
    }

    /// Columns when they fit, otherwise each row as `header: value` lines.
    fn table(&self, header: &[Vec<Span>], rows: &[Vec<Vec<Span>>], width: usize) -> Vec<String> {
        let flat = |spans: &[Span], look: Look| {
            let mut runs = runs(spans, look);
            for r in &mut runs {
                r.text = r.text.replace('\n', " ");
            }
            runs
        };
        let cells = |runs: &[Run]| {
            let text: String = runs.iter().map(|r| r.text.as_str()).collect();
            self.width(&text)
        };
        let count = rows
            .iter()
            .map(Vec::len)
            .max()
            .unwrap_or(0)
            .max(header.len());
        let mut widths = vec![0; count];
        for row in std::iter::once(header).chain(rows.iter().map(Vec::as_slice)) {
            for (w, cell) in widths.iter_mut().zip(row) {
                *w = (*w).max(cells(&flat(cell, Look::PLAIN)));
            }
        }
        let mut out = Vec::new();
        if widths.iter().sum::<usize>() + 2 * count.saturating_sub(1) <= width {
            let mut line = |row: &[Vec<Span>], look: Look| {
                let mut all = Vec::new();
                for (n, w) in widths.iter().enumerate() {
                    let cell = row.get(n).map(|c| flat(c, look)).unwrap_or_default();
                    let pad = if n + 1 == count {
                        0
                    } else {
                        w + 2 - cells(&cell)
                    };
                    all.extend(cell);
                    all.push(run(" ".repeat(pad), Look::PLAIN));
                }
                // one row: it fits
                out.extend(self.wrap(&all, width, 0, Wrap::Char).into_iter().take(1));
            };
            line(header, Look::BOLD);
            let rules: Vec<Vec<Span>> = widths
                .iter()
                .map(|w| markdown::inline(&"─".repeat(*w)))
                .collect();
            line(&rules, Look::DIM);
            for row in rows {
                line(row, Look::PLAIN);
            }
            return out;
        }
        for row in rows {
            if !out.is_empty() {
                out.push(String::new());
            }
            for (n, cell) in row.iter().enumerate() {
                let mut all = header
                    .get(n)
                    .map(|h| flat(h, Look::BOLD))
                    .unwrap_or_default();
                if cells(&all) > 0 {
                    all.push(run(": ", Look::BOLD));
                }
                all.extend(flat(cell, Look::PLAIN));
                out.extend(self.wrap(&all, width, 2, Wrap::Word));
            }
        }
        out
    }

    // -------------------------------------------------------------- rows --

    /// Plain text, each of its lines wrapped.
    fn lines(&self, text: &str, width: usize, look: Look) -> Vec<String> {
        let text = text.trim_end();
        if text.trim().is_empty() {
            return Vec::new();
        }
        text.lines()
            .flat_map(|l| self.wrap(&linked(&expand_tabs(l), look), width, 0, Wrap::Word))
            .collect()
    }

    /// `rows` with `lead` before the first and as many blanks before the
    /// others.
    fn under(&self, rows: Vec<String>, lead: Run) -> Vec<String> {
        let blanks = " ".repeat(self.width(&lead.text));
        let lead = styled(&lead.text, lead.look);
        rows.into_iter()
            .enumerate()
            .map(|(n, row)| match n {
                0 => format!("{lead}{row}"),
                _ if row.is_empty() => row,
                _ => format!("{blanks}{row}"),
            })
            .collect()
    }

    fn cluster(&self) -> Cluster {
        let mut cluster = Cluster::default();
        cluster.set_ambiguous_wide(self.ambiguous_wide);
        cluster
    }

    fn width(&self, text: &str) -> usize {
        let runs = [run(text, Look::PLAIN)];
        self.glyphs(&runs).iter().map(|g| g.width).sum()
    }

    /// The runs' text in pieces that never part, measured as the terminal
    /// does. A newline is a glyph of its own, other controls are dropped.
    fn glyphs(&self, runs: &[Run]) -> Vec<Glyph> {
        let mut out: Vec<Glyph> = Vec::new();
        let mut cluster = self.cluster();
        for (n, r) in runs.iter().enumerate() {
            for c in r.text.chars() {
                if c == '\n' {
                    cluster = self.cluster();
                    out.push(Glyph {
                        text: "\n".into(),
                        width: 0,
                        run: n,
                    });
                    continue;
                }
                let Some(placement) = cluster.next(c) else {
                    continue;
                };
                let joined = out.last_mut().filter(|g| g.text != "\n");
                match (placement, joined) {
                    (Placement::New(width), _) => out.push(Glyph {
                        text: c.into(),
                        width,
                        run: n,
                    }),
                    // nothing to join at the start of a row
                    (_, None) => {}
                    (p, Some(g)) => {
                        g.text.push(c);
                        match p {
                            Placement::JoinWiden => g.width = 2,
                            Placement::JoinNarrow => g.width = 1,
                            _ => {}
                        }
                    }
                }
            }
        }
        out
    }

    /// Rows of at most `width` cells; all but the first start with `hang`
    /// blanks. Blanks at the end of a row are left out.
    fn wrap(&self, runs: &[Run], width: usize, hang: usize, how: Wrap) -> Vec<String> {
        let glyphs = self.glyphs(runs);
        let hang = hang.min(width.saturating_sub(2));
        let mut rows = Vec::new();
        let mut row = Row::default();
        let mut i = 0;
        while i < glyphs.len() {
            if glyphs[i].text == "\n" {
                rows.push(row.end(runs, &glyphs));
                row = Row::hanging(hang);
                i += 1;
                continue;
            }
            // the next piece that stays together
            let end = match how {
                Wrap::Char => i + 1,
                Wrap::Word => word_end(&glyphs, i),
            };
            let piece: usize = glyphs[i..end].iter().map(|g| g.width).sum();
            if row.width + piece <= width {
                row.add(&glyphs[i..end], i);
                i = end;
                continue;
            }
            if glyphs[i].blank() && how == Wrap::Word {
                // blanks at the break
                while i < glyphs.len() && glyphs[i].blank() {
                    i += 1;
                }
                if i < glyphs.len() && glyphs[i].text != "\n" {
                    rows.push(row.end(runs, &glyphs));
                    row = Row::hanging(hang);
                }
                continue;
            }
            if row.used {
                rows.push(row.end(runs, &glyphs));
                row = Row::hanging(hang);
                if hang + piece <= width {
                    continue;
                }
            }
            // longer than a row: part it
            while i < end {
                if row.width + glyphs[i].width > width && row.used {
                    rows.push(row.end(runs, &glyphs));
                    row = Row::hanging(hang);
                }
                row.add(&glyphs[i..=i], i);
                i += 1;
            }
        }
        rows.push(row.end(runs, &glyphs));
        rows
    }
}

/// End of the word at `i`: one blank, one wide character (CJK text breaks
/// between any two), or everything up to the next of those.
fn word_end(glyphs: &[Glyph], i: usize) -> usize {
    let single = |g: &Glyph| g.blank() || g.text == "\n" || g.width == 2;
    if single(&glyphs[i]) {
        return i + 1;
    }
    let more = glyphs[i..].iter().take_while(|g| !single(g)).count();
    i + more
}

#[derive(Default)]
struct Row {
    hang: usize,
    width: usize,
    /// Holds something but its indent.
    used: bool,
    glyphs: std::ops::Range<usize>,
}

impl Row {
    fn hanging(hang: usize) -> Row {
        Row {
            hang,
            width: hang,
            ..Row::default()
        }
    }

    fn add(&mut self, glyphs: &[Glyph], at: usize) {
        if !self.used {
            self.glyphs = at..at;
        }
        self.used = true;
        self.glyphs.end = at + glyphs.len();
        self.width += glyphs.iter().map(|g| g.width).sum::<usize>();
    }

    fn end(&self, runs: &[Run], glyphs: &[Glyph]) -> String {
        let glyphs = &glyphs[self.glyphs.clone()];
        let shown = glyphs.iter().rposition(|g| !g.blank()).map_or(0, |p| p + 1);
        let mut out = String::new();
        if shown > 0 {
            out.push_str(&" ".repeat(self.hang));
        }
        let (mut look, mut url) = (Look::PLAIN, None);
        for g in &glyphs[..shown] {
            let run = &runs[g.run];
            if run.url.as_deref() != url {
                if url.is_some() {
                    out.push_str("\x1b]8;;\x1b\\");
                }
                url = run.url.as_deref();
                if let Some(url) = url {
                    out.push_str(&format!("\x1b]8;;{url}\x1b\\"));
                }
            }
            if run.look != look {
                look = run.look;
                out.push_str(&look.sgr());
            }
            out.push_str(&g.text);
        }
        if url.is_some() {
            out.push_str("\x1b]8;;\x1b\\");
        }
        if look != Look::PLAIN {
            out.push_str("\x1b[0m");
        }
        out
    }
}

fn styled(text: &str, look: Look) -> String {
    if look == Look::PLAIN {
        return text.to_string();
    }
    format!("{}{text}\x1b[0m", look.sgr())
}

/// Markdown spans as runs on top of `base`.
fn runs(spans: &[Span], base: Look) -> Vec<Run> {
    let mut out = Vec::new();
    for span in spans {
        let mut look = base;
        look.bold |= span.style.bold;
        look.italic |= span.style.italic;
        look.dim |= span.style.strike;
        look.underline |= span.style.link;
        if span.style.code {
            look.fg = Some(CYAN);
        }
        let text = span.text.replace('\t', " ");
        match span.url.as_deref().filter(|u| web_url(u)) {
            Some(url) => out.push(Run {
                text,
                look,
                url: Some(url.to_string()),
            }),
            None if span.style.code => out.push(run(text, look)),
            None => out.extend(linked(&text, look)),
        }
    }
    out
}

/// `text` with its web addresses as links, so that one that wraps still
/// opens as a whole.
fn linked(text: &str, look: Look) -> Vec<Run> {
    let mut out = Vec::new();
    let (mut done, mut from, mut end) = (0, 0, 0);
    while let Some(p) = text[from..].find("http") {
        let at = from + p;
        from = at + 4;
        // (each run of link characters is read once: a text may be all "http")
        if at >= end {
            end = text[at..]
                .find(|c: char| c.is_whitespace() || "<>\"'`".contains(c) || !c.is_ascii())
                .map_or(text.len(), |e| at + e);
        }
        if end - at > MAX_URL {
            continue;
        }
        let mut url = text[at..end].trim_end_matches(['.', ',', ';', ':', '!', '?', '*', '_']);
        if url.ends_with(')') && !url.contains('(') {
            url = url.trim_end_matches(')');
        }
        if !web_url(url) {
            continue;
        }
        out.push(run(&text[done..at], look));
        out.push(Run {
            text: url.to_string(),
            look,
            url: Some(url.to_string()),
        });
        (done, from) = (at + url.len(), at + url.len());
    }
    out.push(run(&text[done..], look));
    out
}

/// An address a link may have: http(s), printable ASCII.
fn web_url(url: &str) -> bool {
    let host = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"));
    host.is_some_and(|h| h.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '['))
        && url.len() <= MAX_URL
        && url.bytes().all(|b| b.is_ascii_graphic())
}

/// Tabs as blanks up to the next multiple of 4.
fn expand_tabs(line: &str) -> String {
    if !line.contains('\t') {
        return line.to_string();
    }
    let mut out = String::with_capacity(line.len() + 16);
    let mut col = 0;
    for c in line.chars() {
        if c == '\t' {
            let n = 4 - col % 4;
            out.push_str(&"    "[..n]);
            col += n;
        } else {
            out.push(c);
            col += 1;
        }
    }
    out
}

/// The file extension of a fence's info word.
fn extension(lang: &str) -> &str {
    match lang {
        "rust" => "rs",
        "python" => "py",
        "javascript" => "js",
        "typescript" => "ts",
        "ruby" => "rb",
        "shell" | "console" | "shell-session" => "sh",
        "golang" => "go",
        "kotlin" => "kt",
        "c++" => "cpp",
        "csharp" | "c#" => "cs",
        lang => lang,
    }
}
