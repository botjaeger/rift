//! The visible rows of a [`Pane`] as a [`Scene`]: cell backgrounds,
//! decorations and the cursor as quads, the text as shaped rows.
//!
//! A row's text is shaped once and kept in the text engine's cache, keyed
//! by everything that shapes it, so a scroll only moves cached rows: no
//! shaping, no layout, no network.

use std::hash::{Hash, Hasher};

use alacritty_terminal::index::Column;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::vte::ansi::{self, NamedColor};
use rift_color::Color;
use rift_renderer::TextEngine;
use rift_renderer::box_drawing::{self, Shape};
use rift_renderer::glyphon::{Attrs, Buffer, Family, Metrics, Shaping, Style, Weight};
use rift_renderer::{Scene, Sprite, block_element, mono_family, text_color};

use crate::emoji::EmojiCache;
use crate::find::Found;
use crate::select::{Cell, End};

use crate::term::Pane;
use crate::wrap::Piece;

/// The terminal's colours: the desktop's theme (its `theme` message), with
/// the program's own OSC 4/10/11/12 changes applied per cell.
#[derive(Debug, Clone)]
pub struct Palette {
    pub fg: Color,
    pub bg: Color,
    /// The terminal cursor (the theme's `cursor`, as the desktop draws it).
    pub cursor: Color,
    /// The phone's own marks on the terminal: selection handles, the
    /// loupe's caret (the theme's `accent`).
    pub accent: Color,
    pub dim: Color,
    /// Selected cells' ground (the theme's `selection`).
    pub selection: Color,
    pub ansi: [Color; 16],
    /// A running block's ring (`success`); a failed one's mark and exit code
    /// (`error`).
    pub success: Color,
    pub error: Color,
}

impl Palette {
    /// A palette from the desktop theme's tokens (protocol `Theme`), as
    /// hex colours separated by spaces: `fg bg accent text_dim selection`,
    /// the 16 ANSI colours, then `cursor` (21 tokens without it, from a
    /// desktop that does not send it: the cursor is the accent), then
    /// `text_muted success error` for the blocks (25 tokens, the first of
    /// them not drawn; without them Dark Default's); none at all is the default. None when any is
    /// missing or malformed.
    pub fn from_tokens(s: &str) -> Option<Palette> {
        let colors: Vec<Color> = s
            .split_whitespace()
            .map(Color::hex)
            .collect::<Result<_, _>>()
            .ok()?;
        if colors.is_empty() {
            // no theme: the default
            return Some(Palette::default());
        }
        if ![21, 22, 25].contains(&colors.len()) {
            return None;
        }
        let d = Palette::default();
        Some(Palette {
            success: colors.get(23).copied().unwrap_or(d.success),
            error: colors.get(24).copied().unwrap_or(d.error),
            fg: colors[0],
            bg: colors[1],
            cursor: colors.get(21).copied().unwrap_or(colors[2]),
            accent: colors[2],
            dim: colors[3],
            selection: colors[4],
            ansi: colors[5..21].try_into().ok()?,
        })
    }
}

impl Default for Palette {
    /// Rift's Dark Default (crates/rift-core/src/theme/dark-default.toml).
    fn default() -> Palette {
        let h = |s: &str| Color::hex(s).expect("builtin colour");
        Palette {
            fg: h("#ffffff"),
            bg: h("#050505"),
            cursor: h("#19aad8"),
            accent: h("#19aad8"),
            dim: h("#9b9b9b"),
            selection: h("#76a7fa66"),
            success: h("#1ca05a"),
            error: h("#ff8272"),
            ansi: [
                "#616161", "#ff8272", "#b4fa72", "#fefdc2", "#a5d5fe", "#ff8ffd", "#d0d1fe",
                "#f1f1f1", "#8e8e8e", "#ffc4bd", "#d6fcb9", "#fefdd5", "#c1e3fe", "#ffb1fe",
                "#e5e6fe", "#feffff",
            ]
            .map(h),
        }
    }
}

/// Space above and under plain output, and left and right of all text (its
/// blocks' too, so both share an edge).
pub const PAD_Y: f32 = 8.0;
pub const PAD_X: f32 = 12.0;

/// Cell geometry in points.
#[derive(Debug, Clone, PartialEq)]
pub struct Cells {
    pub font_size: f32,
    pub width: f32,
    pub height: f32,
    /// Space above the document's first row and under its last.
    pub pad: f32,
    /// Blank rows not drawn, and space above the rows ([`fold`]).
    pub fold: Fold,
    /// The primary screen's layout ([`crate::chrome::place_as`]): its rows
    /// wrapped to the view, in their blocks. None on the alternate screen,
    /// whose rows are drawn as they are.
    pub chrome: Option<std::sync::Arc<crate::chrome::Chrome>>,
}

/// Rows `start..start + len`, drawn at no height.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Gap {
    pub start: usize,
    pub len: usize,
}

/// Most gaps a document folds (the ones nearest its end).
pub const MAX_GAPS: usize = 8;
/// A blank run this long anywhere is the space a program spreads its parts
/// with over a thousand rows, not part of what it says.
const SPREAD: usize = 40;

/// The rows of a full-screen program not drawn (`gaps`, top to bottom, the
/// unused ones empty), and `lead` points of space above the first row.
///
/// A full-screen program held tall lays itself out over its thousand rows: a
/// short chat at the top and the input box at the bottom (Claude Code), or a
/// start page centred with hundreds of blank rows above it (OpenCode). Those
/// runs are skipped so its parts sit together, and a document then shorter
/// than the view sits at the view's bottom.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Fold {
    pub gaps: [Gap; MAX_GAPS],
    pub lead: f32,
}

impl Fold {
    pub const NONE: Fold = Fold {
        gaps: [Gap { start: 0, len: 0 }; MAX_GAPS],
        lead: 0.0,
    };

    /// The gaps in use, top to bottom.
    pub fn gaps(&self) -> impl Iterator<Item = Gap> + '_ {
        self.gaps.iter().copied().filter(|g| g.len > 0)
    }

    /// How many rows are folded away.
    pub fn folded_rows(&self) -> usize {
        self.gaps().map(|g| g.len).sum()
    }
}

impl Cells {
    pub fn new(engine: &mut TextEngine, font_size: f32) -> Cells {
        Cells {
            font_size,
            width: engine.mono_cell_width(font_size),
            height: (font_size * 1.4).round(),
            pad: PAD_Y,
            fold: Fold::NONE,
            chrome: None,
        }
    }

    /// Column `col`'s left edge in the document.
    pub fn col_x(&self, col: f32) -> f32 {
        PAD_X + col * self.width
    }

    /// The document's width for a pane `cols` wide.
    pub fn doc_width(&self, cols: usize) -> f32 {
        self.col_x(cols as f32) + PAD_X
    }

    /// The document's rows: the pane's, without the blank ones under a
    /// shell's last row in use.
    pub fn rows(&self, pane: &Pane) -> usize {
        match &self.chrome {
            Some(c) => c.rows(),
            None => pane.total_rows(),
        }
    }

    /// The columns a row is drawn in: the view's on the primary screen, the
    /// pane's on the alternate one.
    pub fn cols(&self, pane: &Pane) -> usize {
        self.chrome.as_ref().map_or(pane.cols(), |c| c.cols())
    }

    /// How far the rows are moved sideways: rows wrapped to the view never
    /// are.
    pub fn sideways(&self, scroll_x: f32) -> f32 {
        if self.chrome.is_some() { 0.0 } else { scroll_x }
    }

    /// Row `row`'s top, in points from the document's top. A folded row
    /// sits where the row after the fold does, at no height.
    pub fn row_y(&self, row: usize) -> f32 {
        if let Some(c) = &self.chrome {
            return c.row_y(row);
        }
        let f = self.fold;
        let hidden: usize = f
            .gaps()
            .map(|g| row.saturating_sub(g.start).min(g.len))
            .sum();
        f.lead + self.pad + (row - hidden) as f32 * self.height
    }

    /// The row at `y` points from the document's top (clamped to row 0
    /// above it; past the end it counts on).
    pub fn row_at(&self, y: f32) -> usize {
        if let Some(c) = &self.chrome {
            return c.row_at(y);
        }
        let f = self.fold;
        let y = y - f.lead - self.pad;
        let mut row = (y / self.height).floor().max(0.0) as usize;
        for g in f.gaps() {
            if row >= g.start {
                row += g.len;
            }
        }
        row
    }

    /// How tall row `row` is drawn (0: folded away).
    pub fn row_h(&self, row: usize) -> f32 {
        match &self.chrome {
            Some(c) => c.row_h(row),
            None if self.folded(row) => 0.0,
            None => self.height,
        }
    }

    /// Whether `y` is in the space above a document shorter than the view.
    pub fn blank_at(&self, y: f32) -> bool {
        if let Some(c) = &self.chrome {
            return c.blank_at(y);
        }
        y >= 0.0 && y < self.fold.lead
    }

    /// The cell drawn at a point ([`Cells::cell_at`] takes the nearest one):
    /// None in the space above short output, and on a header whose command is
    /// not on its rows.
    pub fn cell_on(&self, pane: &Pane, x: f32, y: f32, scroll_x: f32) -> Option<Cell> {
        if self.blank_at(y) {
            return None;
        }
        if let Some(c) = &self.chrome
            && c.header_under(y).is_some_and(|b| y >= b.band_y)
        {
            return c.cell_at(pane, self, x, y);
        }
        Some(self.cell_at(pane, x, y, scroll_x))
    }

    /// Where `cell` is drawn (its left edge, or `after` it), in points from
    /// the view's left (the view `scroll_x` into the document) and the
    /// document's top. A row past the document's last is at that one's end.
    pub fn spot(&self, pane: &Pane, cell: Cell, after: bool, scroll_x: f32) -> [f32; 2] {
        let last = self.rows(pane).saturating_sub(1);
        if let Some(c) = &self.chrome
            && let Some(at) = c.spot(pane, self, cell, after)
        {
            return at;
        }
        let col = if cell.row > last {
            self.cols(pane)
        } else if let Some(c) = &self.chrome {
            return c.wrapped_spot(pane, self, cell, after);
        } else {
            cell.col + usize::from(after)
        };
        [
            self.col_x(col as f32) - self.sideways(scroll_x),
            self.row_y(cell.row.min(last)),
        ]
    }

    /// The cell at `x` points from the view's left and `y` from the
    /// document's top, within the document.
    pub fn cell_at(&self, pane: &Pane, x: f32, y: f32, scroll_x: f32) -> Cell {
        if let Some(c) = &self.chrome
            && let Some(cell) = c
                .cell_at(pane, self, x, y)
                .or_else(|| c.wrapped_at(pane, self, x, y))
        {
            return cell;
        }
        let col = ((x + scroll_x - PAD_X) / self.width).floor().max(0.0) as usize;
        Cell {
            row: self.row_at(y).min(self.rows(pane).saturating_sub(1)),
            col: col.min(pane.cols().saturating_sub(1)),
        }
    }

    /// Whether row `row` is folded away (not drawn).
    pub fn folded(&self, row: usize) -> bool {
        if let Some(c) = &self.chrome {
            return c.hidden(row);
        }
        let mut gaps = self.fold.gaps();
        gaps.any(|g| (g.start..g.start + g.len).contains(&row))
    }
}

/// The document's rows: to the last one in use on the primary screen, all of
/// a full-screen program's.
pub fn used_rows(pane: &Pane) -> usize {
    if pane.alt_screen() {
        pane.total_rows()
    } else {
        crate::view::last_used_row(pane) + 1
    }
}

/// The fold a view `view_h` points tall gives `pane` ([`Fold`]): of a
/// full-screen program only when held tall, the last run of two or more
/// blank rows above its last row with text (an agent's input box and footer)
/// and every run of `SPREAD` or more, each kept as one blank row.
pub fn fold(pane: &Pane, cells: &Cells, view_h: f32) -> Fold {
    if !pane.alt_screen() || pane.wheel_goes_to_program() {
        return Fold::NONE;
    }
    let total = pane.total_rows();
    let Some(last) = (0..total).rev().find(|&r| !pane.row_blank(r)) else {
        return Fold::NONE;
    };
    let mut f = Fold::NONE;
    // from the end up, so the newest gaps are the ones kept
    let mut free = MAX_GAPS;
    let mut r = last;
    while free > 0 {
        // the next blank row up, then how far its run goes
        let Some(end) = (0..r).rev().find(|&i| pane.row_blank(i)) else {
            break;
        };
        let start = (0..end)
            .rev()
            .find(|&i| !pane.row_blank(i))
            .map_or(0, |i| i + 1);
        let least = if free == MAX_GAPS { 1 } else { SPREAD - 1 };
        if end - start >= least {
            free -= 1;
            f.gaps[free] = Gap {
                start: start + 1,
                len: end - start,
            };
        }
        r = start;
    }
    if free == MAX_GAPS {
        return Fold::NONE;
    }
    let doc = cells.pad * 2.0 + (total - f.folded_rows()) as f32 * cells.height;
    f.lead = (view_h - doc).max(0.0);
    f
}

fn rgb(c: ansi::Rgb) -> Color {
    Color::rgba(
        c.r as f32 / 255.0,
        c.g as f32 / 255.0,
        c.b as f32 / 255.0,
        1.0,
    )
}

fn cube(v: u8) -> f32 {
    if v == 0 {
        0.0
    } else {
        (55 + 40 * v as u16) as f32 / 255.0
    }
}

/// Colour `c` as this pane shows it.
fn resolve(pane: &Pane, pal: &Palette, c: ansi::Color) -> Color {
    let colors = pane.term.colors();
    match c {
        ansi::Color::Spec(v) => rgb(v),
        ansi::Color::Indexed(i) => {
            if let Some(v) = colors[i as usize] {
                return rgb(v);
            }
            match i {
                0..=15 => pal.ansi[i as usize],
                16..=231 => {
                    let i = i - 16;
                    Color::rgba(cube(i / 36), cube((i % 36) / 6), cube(i % 6), 1.0)
                }
                _ => {
                    let g = (8 + 10 * (i as u16 - 232)) as f32 / 255.0;
                    Color::rgba(g, g, g, 1.0)
                }
            }
        }
        ansi::Color::Named(n) => {
            if let Some(v) = colors[n as usize] {
                return rgb(v);
            }
            use NamedColor::*;
            match n {
                Foreground | BrightForeground => pal.fg,
                Background => pal.bg,
                Cursor => pal.cursor,
                DimForeground => pal.dim,
                n => {
                    let i = n as usize;
                    // Black..BrightWhite are 0..=15; DimBlack.. follow after
                    // the specials: map them onto the normal eight
                    if i < 16 {
                        pal.ansi[i]
                    } else {
                        pal.ansi[(i - DimBlack as usize) % 8]
                    }
                }
            }
        }
    }
}

/// One styled piece of a row's text.
struct Span {
    text: String,
    fg: Color,
    bold: bool,
    italic: bool,
    /// The font for a glyph the terminal font lacks, when its presentation
    /// picks one (an emoji that defaults to text, VS15/VS16); None lets
    /// fallback choose.
    family: Option<&'static str>,
}

#[cfg(target_vendor = "apple")]
const EMOJI_FAMILY: &str = "Apple Color Emoji";
#[cfg(not(target_vendor = "apple"))]
const EMOJI_FAMILY: &str = "Noto Color Emoji";
#[cfg(target_vendor = "apple")]
const TEXT_FAMILIES: &[&str] = &["Apple Symbols", "STIX Two Math", "Menlo"];
#[cfg(not(target_vendor = "apple"))]
const TEXT_FAMILIES: &[&str] = &["Noto Sans Symbols", "Noto Sans Symbols 2", "Noto Sans Math"];

/// How `c` draws, as the desktop decides it (`resolve_presentation`): VS16
/// or an emoji that defaults to emoji (⌚) takes the colour font; VS15 or an
/// emoji that defaults to text (⏺, ☀, ✔) takes the first symbol font that
/// has it, as in Warp and iTerm2; fallback alone would reach the colour
/// font first.
fn presentation_family(
    engine: &mut TextEngine,
    c: char,
    zerowidth: Option<&[char]>,
) -> Option<&'static str> {
    use alacritty_terminal::term::width;
    let vs16 = zerowidth.is_some_and(|z| z.contains(&'\u{fe0f}'));
    let vs15 = zerowidth.is_some_and(|z| z.contains(&'\u{fe0e}'));
    if vs16 || (!vs15 && !c.is_ascii() && width::emoji_default(c)) {
        return Some(EMOJI_FAMILY);
    }
    let wants_text = vs15
        || (!c.is_ascii()
            && width::text_default_emoji(c)
            && !engine.family_covers(mono_family(), c));
    if !wants_text {
        return None;
    }
    TEXT_FAMILIES
        .iter()
        .copied()
        .find(|f| engine.family_covers(f, c))
}

/// What draws one row: shaped text pieces placed at their first column,
/// background runs and decorations.
struct RowDraw {
    /// (first column, spans): a run starts at its column so a glyph from a
    /// fallback font (wider than a cell) never shifts the text after it.
    segments: Vec<(usize, Vec<Span>)>,
    /// (first column, columns, colour)
    backs: Vec<(usize, usize, Color)>,
    /// (first column, columns, colour, strike)
    lines: Vec<(usize, usize, Color, bool)>,
    /// (column, character, colour): box drawing, Powerline and block
    /// elements, drawn as geometry from edge to edge of the cell so frames
    /// join up between rows (the desktop's `box_drawing` and
    /// `block_element`)
    art: Vec<(usize, char, Color)>,
    /// (column, columns, cluster): colour emoji the platform draws
    /// ([`EmojiCache`], Android)
    emoji: Vec<(usize, usize, String)>,
}

/// ⏺, Claude Code's status mark on macOS desktops, in the colour the program
/// gives it.
const RECORD: char = '\u{23FA}';

/// Whether ⏺ is drawn as a circle: no font on this phone has its text
/// glyph (Android has only the colour emoji, which would lose the
/// program's colour).
fn drawn_record(engine: &mut TextEngine, c: char) -> bool {
    c == RECORD
        && !engine.family_covers(mono_family(), c)
        && !TEXT_FAMILIES.iter().any(|f| engine.family_covers(f, c))
}

/// Whether `c` is drawn as geometry rather than a glyph.
fn is_art(c: char) -> bool {
    let cp = c as u32;
    (0x2500..=0x257F).contains(&cp) || (0xE0B0..=0xE0BF).contains(&cp) || block_element(c).is_some()
}

/// Whether a cluster the terminal font lacks draws as colour emoji: its
/// presentation picked the emoji font, or it wants its text glyph and no
/// symbol font has one (fallback would reach the emoji font).
fn wants_color_emoji(engine: &mut TextEngine, c: char, family: Option<&'static str>) -> bool {
    use alacritty_terminal::term::width;
    family == Some(EMOJI_FAMILY)
        || (family.is_none()
            && !c.is_ascii()
            && (width::emoji_default(c) || width::text_default_emoji(c))
            && !engine.family_covers(mono_family(), c))
}

/// A link's text and underline: the accent, as on the desktop, lifted where a
/// program's own ground under it would swallow it.
fn link_ink(pal: &Palette, bg: Color) -> Color {
    pal.accent.with_min_contrast(bg, SELECTION_CONTRAST)
}

/// The cells `piece` of a row. `ink`: columns whose text takes this colour
/// (the current find match, on its solid ground).
#[allow(clippy::too_many_arguments)]
fn build_row(
    pane: &Pane,
    pal: &Palette,
    engine: &mut TextEngine,
    piece: &Piece,
    links: &[(std::ops::Range<usize>, String)],
    platform_emoji: bool,
    ink: Option<(std::ops::Range<usize>, Color)>,
    selected: Option<std::ops::Range<usize>>,
) -> RowDraw {
    let grid = pane.term.grid();
    let row = &grid[pane.line(piece.row)];
    let mut out = RowDraw {
        segments: vec![(piece.cols.start, Vec::new())],
        backs: Vec::new(),
        lines: Vec::new(),
        art: Vec::new(),
        emoji: Vec::new(),
    };
    let mut alone_next = false;
    for col in piece.cols.clone() {
        let cell = &row[Column(col)];
        let flags = cell.flags;
        if flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
            continue;
        }
        let mut fg = resolve(pane, pal, cell.fg);
        let mut bg = resolve(pane, pal, cell.bg);
        if flags.contains(Flags::INVERSE) {
            std::mem::swap(&mut fg, &mut bg);
        }
        if flags.contains(Flags::DIM) {
            fg = fg.mix(bg, 0.34);
        }
        let link = links.iter().any(|(c, _)| c.contains(&col));
        if link {
            fg = link_ink(pal, bg);
        }
        let hidden = flags.contains(Flags::HIDDEN);
        let ink = ink.as_ref().filter(|(c, _)| c.contains(&col)).map(|i| i.1);
        let selected = selected.as_ref().is_some_and(|c| c.contains(&col));
        fg = cell_ink(pal, fg, bg, hidden, ink, selected);
        let span_cols = if flags.contains(Flags::WIDE_CHAR) {
            2
        } else {
            1
        };
        if bg != pal.bg {
            match out.backs.last_mut() {
                Some((c0, n, b)) if *c0 + *n == col && *b == bg => *n += span_cols,
                _ => out.backs.push((col, span_cols, bg)),
            }
        }
        if link || flags.intersects(Flags::ALL_UNDERLINES) {
            out.lines.push((col, span_cols, fg, false));
        }
        if flags.contains(Flags::STRIKEOUT) {
            out.lines.push((col, span_cols, fg, true));
        }
        // concealed: no glyph at all (a colour emoji ignores its ink)
        let mut c = if hidden { ' ' } else { cell.c };
        if !hidden && (is_art(c) || drawn_record(engine, c)) {
            out.art.push((col, c, fg));
            c = ' ';
        }
        // a wide glyph, or one the terminal font lacks, is a run of its own
        let alone = span_cols == 2 || (c > '\u{7f}' && !engine.family_covers(mono_family(), c));
        if alone || alone_next {
            out.segments.push((col, Vec::new()));
        }
        alone_next = alone;
        let bold = flags.contains(Flags::BOLD);
        let italic = flags.contains(Flags::ITALIC);
        let segment = &mut out.segments.last_mut().expect("one segment").1;
        let mut text = String::new();
        text.push(if c == '\0' || c == '\t' { ' ' } else { c });
        if let Some(z) = cell.zerowidth().filter(|_| !hidden) {
            text.extend(z);
        }
        let family = if alone {
            presentation_family(engine, c, cell.zerowidth())
        } else {
            None
        };
        if platform_emoji && alone && wants_color_emoji(engine, c, family) {
            out.emoji.push((col, span_cols, text));
            alone_next = true;
            continue;
        }
        match segment.last_mut() {
            Some(s) if s.fg == fg && s.bold == bold && s.italic == italic && !alone => {
                s.text.push_str(&text)
            }
            _ => segment.push(Span {
                text,
                fg,
                bold,
                italic,
                family,
            }),
        }
    }
    // trailing blanks draw nothing
    for (_, spans) in &mut out.segments {
        while let Some(last) = spans.last_mut() {
            let trimmed = last.text.trim_end_matches(' ').len();
            if trimmed == 0 {
                spans.pop();
            } else {
                last.text.truncate(trimmed);
                break;
            }
        }
    }
    out.segments.retain(|(_, s)| !s.is_empty());
    out
}

fn shape(engine: &mut TextEngine, spans: &[Span], cells: &Cells) -> std::sync::Arc<Buffer> {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    7u8.hash(&mut h); // cache-key namespace: phone terminal rows
    cells.font_size.to_bits().hash(&mut h);
    cells.height.to_bits().hash(&mut h);
    mono_family().hash(&mut h);
    for s in spans {
        s.text.hash(&mut h);
        (s.bold, s.italic, s.family).hash(&mut h);
        for v in [s.fg.r, s.fg.g, s.fg.b, s.fg.a] {
            v.to_bits().hash(&mut h);
        }
    }
    engine.shaped(h.finish(), |fs| {
        let mut buf = Buffer::new(fs, Metrics::new(cells.font_size, cells.height));
        buf.set_size(fs, None, Some(cells.height));
        let base = Attrs::new().family(Family::Name(mono_family()));
        let rich: Vec<(&str, Attrs)> = spans
            .iter()
            .map(|s| {
                let mut a = base.clone().color(text_color(s.fg));
                if s.bold {
                    a = a.weight(Weight::BOLD);
                }
                if s.italic {
                    a = a.style(Style::Italic);
                }
                if let Some(f) = s.family {
                    a = a.family(Family::Name(f));
                }
                (s.text.as_str(), a)
            })
            .collect();
        buf.set_rich_text(fs, rich, &base, Shaping::Advanced, None);
        buf
    })
}

/// The document's height in points.
pub fn content_height(pane: &Pane, cells: &Cells) -> f32 {
    if let Some(c) = &cells.chrome {
        return c.doc_height();
    }
    let f = cells.fold;
    f.lead + cells.pad * 2.0 + (pane.total_rows() - f.folded_rows()) as f32 * cells.height
}

/// The part of the document a view shows, in points.
#[derive(Debug, Clone, Copy)]
pub struct Viewport<'a> {
    /// How far the view's top is down the document.
    pub scroll_y: f32,
    pub width: f32,
    pub height: f32,
    /// Device pixels per point (box drawing lands on device pixels).
    pub scale: f32,
    /// How far the view's left edge is into a pane wider than the view.
    pub scroll_x: f32,
    /// Draw the selection's two handles.
    pub handles: bool,
    /// A handle being dragged: the loupe over the finger at this point
    /// (view coordinates) showing this cell.
    pub loupe: Option<([f32; 2], Cell)>,
    /// Find's matches: tinted, the current one on the solid yellow.
    pub find: Option<&'a Found>,
    /// How far round a running block's ring is (0..1).
    pub turn: f32,
}

/// A find match's ground: the theme's yellow at this alpha at most (the current one
/// solid), less where the text on it would read below `FIND_CONTRAST`.
pub const FIND_TINT: f32 = 0.3;
/// The least contrast of a match's text on its ground (WCAG AA).
pub const FIND_CONTRAST: f32 = 4.5;

/// A find match's colour: the theme's yellow, apart from links and the selection.
pub fn find_ground(pal: &Palette) -> Color {
    pal.ansi[3]
}

/// The ground of a match that is not the current one: the yellow at
/// `FIND_TINT`, thinned in steps of 0.02 (to 0.1 at least) until the
/// palette's text reads on it (Solarized Dark's text is 5.6 on its own page).
pub fn find_tint(pal: &Palette) -> Color {
    let reads = |a: f32| pal.fg.contrast(pal.bg.mix(find_ground(pal), a)) >= FIND_CONTRAST;
    let alpha = (0..=10)
        .map(|step| FIND_TINT - step as f32 * 0.02)
        .find(|&a| reads(a))
        .unwrap_or(0.1);
    find_ground(pal).with_alpha(alpha)
}

/// The current match's text on its solid yellow: the page's colour, moved
/// toward white or black where it reads below `FIND_CONTRAST`.
pub fn find_ink(pal: &Palette) -> Color {
    pal.bg.with_min_contrast(find_ground(pal), FIND_CONTRAST)
}

/// A cell's text colour: `fg` on its ground `bg`; the current find match's
/// `ink`, or lifted to read on the selection (`selected`). Concealed text
/// (`hidden`) takes its ground's colour everywhere: a match or a selection
/// never shows it.
pub fn cell_ink(
    pal: &Palette,
    fg: Color,
    bg: Color,
    hidden: bool,
    ink: Option<Color>,
    selected: bool,
) -> Color {
    match ink {
        _ if hidden => bg,
        Some(ink) => ink,
        None if selected => selected_ink(pal, fg, bg),
        None => fg,
    }
}

/// The least contrast of selected text on the selection's tint (WCAG AA).
pub const SELECTION_CONTRAST: f32 = 4.5;

/// What a selected cell's text is drawn on: the theme's `selection`, at its
/// own alpha, over the cell's ground (`under`), as one opaque colour.
pub fn selection_ground(pal: &Palette, under: Color) -> Color {
    under
        .with_alpha(1.0)
        .mix(pal.selection.with_alpha(1.0), pal.selection.a)
}

/// A selected cell's text: its own colour where it reads on the selection's
/// tint over the cell's ground (`under`), else lifted until it does.
pub fn selected_ink(pal: &Palette, fg: Color, under: Color) -> Color {
    fg.with_min_contrast(selection_ground(pal, under), SELECTION_CONTRAST)
}

/// What is found and selected in the pane, for the headers that draw a
/// command away from its cells.
pub struct Marked<'a> {
    pub find: Option<&'a Found>,
    pub selection: Option<(Cell, Cell)>,
    pub cols: usize,
    pub tint: Color,
    pub current_ink: Color,
}

impl Marked<'_> {
    pub fn any(&self) -> bool {
        self.find.is_some() || self.selection.is_some()
    }

    /// The match covering `cell`: whether it is the current one.
    fn found(&self, cell: Cell) -> Option<bool> {
        self.find?
            .on_row(cell.row)
            .filter(|(m, _)| {
                m.cols_on(cell.row, self.cols)
                    .is_some_and(|c| c.contains(&cell.col))
            })
            .map(|(_, current)| current)
            .last()
    }

    fn selected(&self, pane: &Pane, cell: Cell) -> bool {
        self.selection
            .and_then(|sel| pane.selected_cols(cell.row, sel))
            .is_some_and(|c| c.contains(&cell.col))
    }

    /// The grounds under `cell`: a match's, then the selection's.
    pub fn grounds(&self, pane: &Pane, pal: &Palette, cell: Cell) -> [Option<Color>; 2] {
        [
            self.found(cell)
                .map(|current| if current { find_ground(pal) } else { self.tint }),
            self.selected(pane, cell).then_some(pal.selection),
        ]
    }

    /// The text colour a mark gives `cell`, if any.
    pub fn ink(&self, pane: &Pane, pal: &Palette, cell: Cell) -> Option<Color> {
        let current = self.found(cell) == Some(true);
        let ink = current.then_some(self.current_ink);
        let selected = self.selected(pane, cell);
        (current || selected).then(|| cell_ink(pal, pal.fg, pal.bg, false, ink, selected))
    }
}

/// Diameter of a selection handle's knob, in points.
pub const KNOB: f32 = 18.0;
/// The loupe's size in points and its text size.
const LOUPE: [f32; 2] = [150.0, 46.0];
const LOUPE_FONT: f32 = 22.0;

/// Draw the rows of `pane` that show in `view`. Returns the rows drawn.
pub fn draw(
    pane: &Pane,
    pal: &Palette,
    engine: &mut TextEngine,
    cells: &Cells,
    view: Viewport<'_>,
    emoji: &mut EmojiCache,
    scene: &mut Scene,
) -> std::ops::Range<usize> {
    let Viewport {
        scroll_y,
        width: view_w,
        height: view_h,
        scale,
        scroll_x,
        handles,
        loupe,
        find,
        turn,
    } = view;
    let find = find.filter(|f| f.active());
    let cols = pane.cols();
    let selection = pane.selection();
    scene.clear();
    let total = pane.total_rows();
    let first = cells.row_at(scroll_y).min(total);
    let last = (cells.row_at(scroll_y + view_h) + 2).min(total);
    let cursor = pane.term.grid().cursor.point;
    let show_cursor = pane.cursor_shown() && !pane.untouched();
    let cursor_row = pane.history_rows() as i64 + cursor.line.0 as i64;
    let layer = scene.layer(0);
    layer.rect([0.0, 0.0], [view_w, view_h], pal.bg, 0.0);
    if let Some(chrome) = &cells.chrome {
        crate::chrome::draw_grounds(chrome, pal, scroll_y, view_w, view_h, scene);
        crate::chrome::draw_notes(chrome, pal, engine, cells, scroll_y, view_h, scene);
    }
    let mut rows = Vec::with_capacity(last.saturating_sub(first));
    let (tint, current_ink) = (find_tint(pal), find_ink(pal));
    let marks = Marked {
        find,
        selection,
        cols,
        tint,
        current_ink,
    };
    // what is drawn: a view's rows as wrapped, each block's header in place
    // of its prompt row (or above it); a full-screen program's as they are
    let bottom = scroll_y + view_h;
    let stuck = cells.chrome.as_ref().and_then(|c| c.stuck(scroll_y));
    let mut header = |b: &crate::chrome::Placed, scroll_y: f32, on: usize, scene: &mut Scene| {
        crate::chrome::draw_header(
            b, pane, pal, engine, cells, &marks, scroll_y, view_w, turn, on, scene,
        );
    };
    let drawn = match &cells.chrome {
        Some(c) => {
            for b in c.blocks.iter().filter(|b| b.header) {
                let kept = stuck.is_some_and(|s| s.id == b.id);
                if !kept && b.header_y < bottom && b.header_y + b.header_h > scroll_y {
                    header(b, scroll_y, 0, scene);
                }
            }
            // over the rows that scroll under it, as the fades are
            crate::chrome::draw_fades(c, pane, pal, scroll_y, view_h, scene.layer(1));
            if let Some(b) = stuck {
                let top = scroll_y - b.down(scroll_y);
                crate::chrome::draw_band(b, pal, b.band_y - top, view_w, scene.layer(1));
                header(b, top, 1, scene);
            }
            c.drawn(pane, scroll_y, bottom)
        }
        None => (first..last)
            .filter(|&r| !cells.folded(r))
            .map(|row| {
                let cols = 0..cols;
                (cells.row_y(row), vec![Piece { row, cols, at: 0 }])
            })
            .collect(),
    };
    // a row over several drawn ones has its links looked up once
    let mut links = (usize::MAX, Vec::new());
    for (y, piece) in drawn
        .into_iter()
        .flat_map(|(y, pieces)| pieces.into_iter().map(move |p| (y, p)))
    {
        let r = piece.row;
        if links.0 != r {
            links = (r, pane.links_on(r));
        }
        // the current match's text, on its solid ground, takes the page's colour
        let ink = find
            .and_then(|f| f.on_row(r).find(|(_, current)| *current))
            .and_then(|(m, _)| m.cols_on(r, cols))
            .map(|c| (c, current_ink));
        let selected = selection.and_then(|sel| pane.selected_cols(r, sel));
        let row = build_row(
            pane,
            pal,
            engine,
            &piece,
            &links.1,
            emoji.enabled,
            ink,
            selected,
        );
        rows.push((y, piece, row));
    }
    for (y, piece, row) in rows {
        let (r, y) = (piece.row, y - scroll_y);
        let side = match &cells.chrome {
            Some(c) => c.side_at(pane, r),
            None => scroll_x,
        };
        let x = |col: usize| {
            let at = piece.at + col - piece.cols.start;
            cells.col_x(at as f32) - side
        };
        // the part of a row's columns on this drawn row
        let here = |cols: std::ops::Range<usize>| {
            let part = cols.start.max(piece.cols.start)..cols.end.min(piece.cols.end);
            Some(part).filter(|p| !p.is_empty())
        };
        let layer = scene.layer(0);
        for (c0, n, color) in &row.backs {
            layer.rect(
                [x(*c0), y],
                [*n as f32 * cells.width, cells.height],
                *color,
                0.0,
            );
        }
        for (m, current) in find.into_iter().flat_map(|f| f.on_row(r)) {
            if let Some(span) = m.cols_on(r, cols).and_then(here) {
                let ground = if current { find_ground(pal) } else { tint };
                layer.rect(
                    [x(span.start), y],
                    [span.len() as f32 * cells.width, cells.height],
                    ground,
                    0.0,
                );
            }
        }
        let selected = selection.and_then(|sel| pane.selected_cols(r, sel));
        if let Some(cols) = selected.and_then(here) {
            layer.rect(
                [x(cols.start), y],
                [cols.len() as f32 * cells.width, cells.height],
                pal.selection,
                0.0,
            );
        }
        if show_cursor && r as i64 == cursor_row && piece.cols.contains(&cursor.column.0) {
            layer.rect(
                [x(cursor.column.0), y],
                [cells.width, cells.height],
                pal.cursor.with_alpha(0.75),
                0.0,
            );
        }
        for (c0, n, color, strike) in &row.lines {
            let ly = if *strike {
                y + cells.height * 0.5
            } else {
                y + cells.height - 2.0
            };
            layer.hline(x(*c0), ly, *n as f32 * cells.width, 1.0, *color);
        }
        for &(col, ch, ink) in &row.art {
            let cx = x(col);
            if ch == RECORD {
                let d = cells.width.min(cells.height) * 0.9;
                layer.circle([cx + cells.width / 2.0, y + cells.height / 2.0], d, ink);
            } else if let Some((parts, alpha)) = block_element(ch) {
                let ink = ink.with_alpha(ink.a * alpha);
                // half a pixel of overlap hides the seams (opaque ink only)
                let pad = if alpha >= 1.0 { 0.5 } else { 0.0 };
                for [x0, y0, x1, y1] in parts {
                    layer.rect(
                        [cx + x0 * cells.width, y + y0 * cells.height],
                        [
                            (x1 - x0) * cells.width + pad,
                            (y1 - y0) * cells.height + pad,
                        ],
                        ink,
                        0.0,
                    );
                }
            } else if let Some(shapes) = box_drawing::shapes(
                ch,
                [cx, y, cells.width, cells.height],
                cells.font_size,
                scale,
                ink.a >= 1.0,
            ) {
                for s in shapes {
                    match s {
                        Shape::Rect(pos, size) => layer.rect(pos, size, ink, 0.0),
                        Shape::Line(a, b, w) => layer.line(a, b, w, ink),
                    }
                }
            }
        }
        for (c0, spans) in &row.segments {
            let buf = shape(engine, spans, cells);
            scene.layer(0).text(buf, x(*c0), y, pal.fg);
        }
        // colour emoji from the platform: the glyph's em is the font size,
        // centred in its cells
        let px = (cells.font_size * scale).round().max(1.0) as u32;
        for (col, n, text) in &row.emoji {
            let Some((key, rgba, size)) = emoji.get(text, px) else {
                continue;
            };
            let (w, h) = (size[0] as f32 / scale, size[1] as f32 / scale);
            let cw = *n as f32 * cells.width;
            let rect = [x(*col) + (cw - w) / 2.0, y + (cells.height - h) / 2.0, w, h];
            scene.layer(0).sprites.push(Sprite {
                key,
                rgba,
                size,
                rect,
                src: [0.0, 0.0, size[0] as f32, size[1] as f32],
                clip: [0.0, 0.0, view_w, view_h],
                under_text: false,
            });
        }
    }
    if let Some((a, b)) = selection.filter(|_| handles) {
        let [sx, sy] = knob_at(pane, cells, scroll_x, scroll_y, a, End::Start);
        let [ex, ey] = knob_at(pane, cells, scroll_x, scroll_y, b, End::End);
        let layer = scene.layer(1);
        // one whose row is under the header kept at the top shows no knob
        let top = cells.chrome.as_ref().map_or(0.0, |c| c.stuck_h(scroll_y));
        for (cx, cy) in [(sx, sy), (ex, ey)]
            .into_iter()
            .filter(|k| top == 0.0 || k.1 >= top)
        {
            layer.circle([cx, cy], KNOB, Color::rgba(0.0, 0.0, 0.0, 0.85));
            layer.circle([cx, cy], KNOB - 4.0, pal.accent);
        }
    }
    if let Some((at, cell)) = loupe {
        draw_loupe(pane, pal, engine, at, cell, view_w, scene);
    }
    first..last
}

/// Where a handle's knob sits (view coordinates): the first cell's
/// top-left corner, the last cell's bottom-right.
pub fn knob_at(
    pane: &Pane,
    cells: &Cells,
    scroll_x: f32,
    scroll_y: f32,
    c: Cell,
    end: End,
) -> [f32; 2] {
    let [x, y] = cells.spot(pane, c, end == End::End, scroll_x);
    let dy = if end == End::End { cells.height } else { 0.0 };
    [x, y + dy - scroll_y]
}

/// The loupe: the dragged row magnified in a rounded box above the finger,
/// with a caret at the handle's cell.
fn draw_loupe(
    pane: &Pane,
    pal: &Palette,
    engine: &mut TextEngine,
    at: [f32; 2],
    cell: Cell,
    view_w: f32,
    scene: &mut Scene,
) {
    let [w, h] = LOUPE;
    let left = (at[0] - w / 2.0).clamp(4.0, (view_w - w - 4.0).max(4.0));
    let top = (at[1] - h - 36.0).max(4.0);
    let layer = scene.layer(2);
    layer.shadow(
        [left, top],
        [w, h],
        Color::rgba(0.0, 0.0, 0.0, 0.5),
        10.0,
        8.0,
    );
    layer.bordered(
        [left, top],
        [w, h],
        pal.bg,
        pal.dim.with_alpha(0.5),
        10.0,
        1.0,
    );
    let cw = engine.mono_cell_width(LOUPE_FONT);
    let fit = ((w - 16.0) / cw).floor().max(1.0) as usize;
    let text: Vec<char> = pane.row_text(cell.row).chars().collect();
    let first = cell.col.saturating_sub(fit / 2);
    let shown: String = text.iter().skip(first).take(fit).collect();
    let spans = [Span {
        text: shown,
        fg: pal.fg,
        bold: false,
        italic: false,
        family: None,
    }];
    let loupe_cells = Cells {
        font_size: LOUPE_FONT,
        width: cw,
        height: h,
        pad: 0.0,
        fold: Fold::NONE,
        chrome: None,
    };
    let buf = shape(engine, &spans, &loupe_cells);
    layer.text(buf, left + 8.0, top, pal.fg);
    let caret_x = left + 8.0 + (cell.col - first) as f32 * cw;
    layer.rect([caret_x, top + 9.0], [2.0, h - 18.0], pal.accent, 1.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn palette(fg: &str, bg: &str, yellow: &str) -> Palette {
        let mut ansi = Palette::default().ansi;
        ansi[3] = Color::hex(yellow).unwrap();
        Palette {
            fg: Color::hex(fg).unwrap(),
            bg: Color::hex(bg).unwrap(),
            ansi,
            ..Palette::default()
        }
    }

    #[test]
    fn find_marks_keep_the_text_readable() {
        // Dark Default: the full tint, the page's colour on the yellow
        let dark = palette("#ffffff", "#050505", "#e5a01a");
        assert_eq!(find_tint(&dark).a, FIND_TINT);
        assert_eq!(find_ink(&dark), dark.bg);
        // Solarized Dark with a deeper yellow: its text reads 5.6 on its own page; the tint thins
        // until it reads 4.5, and the dark ink on the yellow is pushed darker
        let sol = palette("#93a1a1", "#002b36", "#a07800");
        let tint = find_tint(&sol);
        assert!(tint.a < FIND_TINT && tint.a >= 0.1, "{}", tint.a);
        let ground = sol.bg.mix(find_ground(&sol), tint.a);
        assert!(sol.fg.contrast(ground) >= FIND_CONTRAST);
        assert!(find_ink(&sol).contrast(find_ground(&sol)) >= FIND_CONTRAST);
        assert!(sol.bg.contrast(find_ground(&sol)) < FIND_CONTRAST);
    }

    #[test]
    fn a_link_is_the_accent_and_reads_on_any_ground() {
        let pal = Palette::default();
        assert_eq!(link_ink(&pal, pal.bg), pal.accent);
        for ground in [pal.accent, pal.fg, pal.ansi[4]] {
            assert!(link_ink(&pal, ground).contrast(ground) >= SELECTION_CONTRAST);
        }
    }

    /// A text engine on this machine's GPU, without a window; None on a
    /// machine with none (the Linux containers).
    fn engine() -> Option<TextEngine> {
        fn now<T>(f: impl Future<Output = T>) -> T {
            let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
            match std::pin::pin!(f).poll(&mut cx) {
                std::task::Poll::Ready(v) => v,
                std::task::Poll::Pending => panic!("wgpu answers at once off the web"),
            }
        }
        let desc = wgpu::InstanceDescriptor::new_without_display_handle();
        let instance = wgpu::Instance::new(desc);
        let adapter = now(instance.request_adapter(&Default::default())).ok()?;
        let (device, queue) = now(adapter.request_device(&Default::default())).ok()?;
        let format = wgpu::TextureFormat::Bgra8Unorm;
        Some(TextEngine::new(&device, &queue, format))
    }

    /// What a frame of `pane`, 144 points wide (20 cells of 6 points), draws.
    fn frame(pane: &Pane, engine: &mut TextEngine) -> Scene {
        frame_at(pane, engine, None)
    }

    /// `frame`, with the document's `scroll_y` at the view's top.
    fn frame_at(pane: &Pane, engine: &mut TextEngine, scroll_y: Option<f32>) -> Scene {
        let mut cells = Cells {
            font_size: 10.0,
            width: 6.0,
            height: 10.0,
            pad: PAD_Y,
            fold: Fold::NONE,
            chrome: None,
        };
        let size = [144.0, 100.0];
        cells.chrome = crate::chrome::place(pane, &cells, size).map(std::sync::Arc::new);
        let mut scene = Scene::default();
        let view = Viewport {
            scroll_y: scroll_y.unwrap_or_else(|| crate::view::follow_offset(pane, &cells, size[1])),
            width: size[0],
            height: size[1],
            scale: 3.0,
            // the primary screen never moves sideways
            scroll_x: 50.0,
            handles: false,
            loupe: None,
            find: None,
            turn: 0.0,
        };
        let mut emoji = EmojiCache::default();
        let pal = Palette::default();
        draw(pane, &pal, engine, &cells, view, &mut emoji, &mut scene);
        scene
    }

    #[test]
    fn a_wrapped_rows_parts_are_drawn_where_they_wrap() {
        let Some(mut engine) = engine() else {
            eprintln!("no GPU adapter: nothing drawn");
            return;
        };
        let mut p = Pane::new(80, 10);
        // "alphabet beta gamma " | "red words on and 漢" with a ground and an
        // underline that cross the break, and a box character on the second row
        p.feed(b"\x1b[?25lalphabet beta \x1b[44;4mgamma red\x1b[0m \x1b[31mwords\x1b[0m ");
        p.feed("漢 │".as_bytes());
        p.select_word(Cell { row: 0, col: 14 }).unwrap();
        p.move_end(End::End, Cell { row: 0, col: 22 }).unwrap();
        let pal = Palette::default();
        let mut scene = frame(&p, &mut engine);
        let layer = scene.layer(0);
        let texts: Vec<_> = layer
            .texts
            .iter()
            .map(|t| {
                let text: String = t.buffer.lines.iter().map(|l| l.text()).collect();
                (text, t.left, t.top)
            })
            .collect();
        // each part starts at the left inset, the wide character on its cell
        assert_eq!(
            texts,
            [
                ("alphabet beta gamma".to_string(), 12.0, 72.0),
                ("red words".to_string(), 12.0, 82.0),
                ("漢".to_string(), 12.0 + 60.0, 82.0),
            ]
        );
        let rects = |color: Color| -> Vec<_> {
            let color = rift_renderer::color::to_vec4(color);
            let of = layer.quads.iter().filter(|q| q.color == color);
            of.map(|q| (q.pos, q.size)).collect()
        };
        // the ground and the selection on both parts, to the hanging space
        let parts = [([96.0, 72.0], [36.0, 10.0]), ([12.0, 82.0], [18.0, 10.0])];
        assert_eq!(rects(pal.ansi[4]), parts);
        assert_eq!(rects(pal.selection), parts);
        // nothing is drawn past the text's right edge
        let right = |q: &rift_renderer::Quad| q.pos[0] + q.size[0];
        assert!(layer.quads[1..].iter().all(|q| right(q) <= 132.5));
        // the box character's two halves, in its own cell on the second row
        let line = |q: &&rift_renderer::Quad| q.pos[0] >= 90.0 && q.pos[1] >= 82.0;
        assert_eq!(layer.quads.iter().filter(line).count(), 2);
    }

    #[test]
    fn a_table_is_drawn_moved_with_fades_and_its_header_kept_over_it() {
        let Some(mut engine) = engine() else {
            eprintln!("no GPU adapter: nothing drawn");
            return;
        };
        let mut p = Pane::new(400, 40);
        p.feed(b"\x1b[?25l\x1b]133;A\x07$ \x1b]133;B\x07ps\r\n\x1b]133;C;cmdline_url=ps\x07");
        // a second column off to the side, and a third far past it
        for i in 0..40 {
            let row = format!(
                "{:<30}{:<200}end{i}\r\n",
                format!("r{i}"),
                format!("mid{i}")
            );
            p.feed(row.as_bytes());
        }
        p.feed(b"\x1b]133;D;0\x07");
        let id = p.marks.list[0].id;
        // the texts of layer `on`, and the edges its fades are at
        let texts = |s: &mut Scene, on: usize| -> Vec<(String, f32)> {
            let of = |t: &rift_renderer::TextItem| {
                let text: String = t.buffer.lines.iter().map(|l| l.text()).collect();
                (text, t.left)
            };
            s.layer(on).texts.iter().map(of).collect()
        };
        let fades = |s: &mut Scene| -> Vec<f32> {
            let of = |q: &&rift_renderer::Quad| q.size[0] == 28.0 && q.size[1] > 20.0;
            let quads = &s.layer(1).quads;
            quads.iter().filter(of).map(|q| q.pos[0]).collect()
        };
        for (side, at) in [(0.0, &[116.0][..]), (25.0, &[0.0, 116.0]), (1000.0, &[0.0])] {
            p.marks.set_side(id, side);
            let mut scene = frame_at(&p, &mut engine, Some(150.0));
            assert_eq!(fades(&mut scene), at, "{side}");
            // over the rows, the header in its place: it does not move
            let header = texts(&mut scene, 1);
            assert!(
                header
                    .iter()
                    .any(|(t, x)| t.contains("ps") && (0.0..60.0).contains(x))
            );
            let rows = texts(&mut scene, 0);
            // where the cell `what` starts at is
            let find = |what: &str| {
                let at = |(t, x): &(String, f32)| Some(x + t.find(what)? as f32 * 6.0);
                rows.iter().find_map(at)
            };
            match side as usize {
                0 => assert_eq!(find("r1"), Some(12.0)),
                25 => assert_eq!(find("mid1"), Some(12.0 + 5.0 * 6.0)),
                // the last cell at the right inset
                _ => assert_eq!(find("end1"), Some(132.0 - 5.0 * 6.0)),
            }
            // a row's cells far from the view are not shaped
            assert_eq!(find("end1").is_some(), side == 1000.0);
        }
        // at its own place the header is with the rows
        let mut scene = frame_at(&p, &mut engine, Some(0.0));
        assert!(texts(&mut scene, 1).is_empty());
        assert!(texts(&mut scene, 0).iter().any(|(t, _)| t.contains("ps")));
        // wrapped, no edge fades
        p.marks.set_wrap(id, true);
        assert!(fades(&mut frame_at(&p, &mut engine, Some(150.0))).is_empty());
    }

    #[test]
    fn concealed_text_stays_unseen_on_a_match_or_a_selection() {
        let pal = Palette::default();
        let ink = find_ink(&pal);
        for (ink, selected) in [
            (None, false),
            (Some(ink), false),
            (None, true),
            (Some(ink), true),
        ] {
            assert_eq!(cell_ink(&pal, pal.fg, pal.bg, true, ink, selected), pal.bg);
        }
        assert_eq!(cell_ink(&pal, pal.fg, pal.bg, false, Some(ink), true), ink);
        assert_eq!(cell_ink(&pal, pal.fg, pal.bg, false, None, false), pal.fg);
    }

    #[test]
    fn selected_text_reads_on_the_selection() {
        // Dark Default: #76a7fa at 40 % over the page
        let dark = Palette::default();
        let ground = selection_ground(&dark, dark.bg);
        assert!((ground.a - 1.0).abs() < f32::EPSILON);
        // the dim text and the ANSI greys fall short on it as they are...
        assert!(dark.dim.contrast(ground) < SELECTION_CONTRAST);
        assert!(dark.ansi[8].contrast(ground) < SELECTION_CONTRAST);
        // ...and every colour the pane draws reads once selected
        for fg in [dark.fg, dark.dim, dark.accent]
            .into_iter()
            .chain(dark.ansi)
        {
            let ink = selected_ink(&dark, fg, dark.bg);
            assert!(
                ink.contrast(ground) >= SELECTION_CONTRAST,
                "{fg:?} -> {ink:?}"
            );
        }
        // a colour that already reads keeps itself
        assert_eq!(selected_ink(&dark, dark.fg, dark.bg), dark.fg);
        // a cell with its own ground (a red background) is judged on that
        let red = Color::hex("#ff0000").unwrap();
        let ink = selected_ink(&dark, dark.fg, red);
        assert!(ink.contrast(selection_ground(&dark, red)) >= SELECTION_CONTRAST);
    }

    #[test]
    fn a_palette_comes_from_the_theme_tokens() {
        // Dracula's tokens as the protocol fixture sends them
        let p = Palette::from_tokens(
            "f8f8f2 282a36 bd93f9 a4a7c1 44475a 21222c ff5555 50fa7b f1fa8c bd93f9 \
             ff79c6 8be9fd f8f8f2 6272a4 ff6e6e 69ff94 ffffa5 d6acff ff92df a4ffff ffffff",
        )
        .expect("21 tokens");
        assert_eq!(p.bg, Color::hex("282a36").unwrap());
        assert_eq!(p.selection, Color::hex("44475a").unwrap());
        assert_eq!(p.ansi[15], Color::hex("ffffff").unwrap());
        // no `cursor` from an older desktop: the cursor is the accent
        assert_eq!(p.cursor, Color::hex("bd93f9").unwrap());
        let with_cursor = Palette::from_tokens(
            "f8f8f2 282a36 bd93f9 a4a7c1 44475a 21222c ff5555 50fa7b f1fa8c bd93f9 \
             ff79c6 8be9fd f8f8f2 6272a4 ff6e6e 69ff94 ffffa5 d6acff ff92df a4ffff ffffff \
             f8f8f2",
        )
        .expect("22 tokens");
        assert_eq!(with_cursor.cursor, Color::hex("f8f8f2").unwrap());
        assert_eq!(with_cursor.accent, Color::hex("bd93f9").unwrap());
        assert!(Palette::from_tokens("f8f8f2 282a36").is_none(), "too few");
        let bad = "zz ".repeat(21);
        assert!(Palette::from_tokens(&bad).is_none(), "malformed");
        let none = Palette::from_tokens(" ").expect("no theme");
        assert_eq!(none.bg, Palette::default().bg, "no theme is the default");
    }
}
