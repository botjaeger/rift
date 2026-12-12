//! The visible rows of a [`Pane`] as a [`Scene`]: cell backgrounds,
//! decorations and the cursor as quads, the text as shaped rows.
//!
//! A row's text is shaped once and kept in the text engine's cache, keyed
//! by everything that shapes it, so a scroll only moves cached rows: no
//! shaping, no layout, no network.

use std::hash::{Hash, Hasher};

use alacritty_terminal::index::Column;
use alacritty_terminal::term::TermMode;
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
    /// A block's duration (the theme's `text_muted`), its ok mark
    /// (`success`), its failed mark, status and wash (`error`).
    pub muted: Color,
    pub success: Color,
    pub error: Color,
}

impl Palette {
    /// A palette from the desktop theme's tokens (protocol `Theme`), as
    /// hex colours separated by spaces: `fg bg accent text_dim selection`,
    /// the 16 ANSI colours, then `cursor` (21 tokens without it, from a
    /// desktop that does not send it: the cursor is the accent), then
    /// `text_muted success error` for the blocks (25 tokens; without them
    /// Dark Default's); none at all is the default. None when any is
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
            muted: colors.get(22).copied().unwrap_or(d.muted),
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
            muted: h("#828282"),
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

/// Cell geometry in points.
#[derive(Debug, Clone, PartialEq)]
pub struct Cells {
    pub font_size: f32,
    pub width: f32,
    pub height: f32,
    /// Space left of column 0 and above document row 0.
    pub pad: f32,
    /// Blank rows not drawn, and space above row 0 ([`fold`]).
    pub fold: Fold,
    /// The command blocks' layout ([`crate::chrome::layout`]): rows placed
    /// in their blocks, the text after the gutter.
    pub chrome: Option<std::sync::Arc<crate::chrome::Chrome>>,
}

/// Rows `start..start + len` drawn at no height, and `lead` points of
/// space above the document's first row: a full-screen program held tall
/// draws a short chat at the top of its thousand rows and its input box at
/// the bottom, blank rows between (Claude Code); the run is skipped so the
/// chat sits over the input box, and a document then shorter than the view
/// sits at the view's bottom (the Stitch "Claude short chat" screens).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Fold {
    pub start: usize,
    pub len: usize,
    pub lead: f32,
}

impl Fold {
    pub const NONE: Fold = Fold {
        start: 0,
        len: 0,
        lead: 0.0,
    };
}

impl Cells {
    pub fn new(engine: &mut TextEngine, font_size: f32) -> Cells {
        Cells {
            font_size,
            width: engine.mono_cell_width(font_size),
            height: (font_size * 1.4).round(),
            pad: 8.0,
            fold: Fold::NONE,
            chrome: None,
        }
    }

    /// Column 0's left edge: after the blocks' gutter when there are blocks.
    pub fn left(&self) -> f32 {
        if self.chrome.is_some() {
            crate::chrome::TEXT_X
        } else {
            self.pad
        }
    }

    /// Column `col`'s left edge in the document.
    pub fn col_x(&self, col: f32) -> f32 {
        self.left() + col * self.width
    }

    /// Row `row`'s top, in points from the document's top. A folded row
    /// sits where the row after the fold does, at no height.
    pub fn row_y(&self, row: usize) -> f32 {
        if let Some(c) = &self.chrome {
            return c.row_y(row);
        }
        let f = self.fold;
        let shown = if row < f.start {
            row
        } else if row < f.start + f.len {
            f.start
        } else {
            row - f.len
        };
        f.lead + self.pad + shown as f32 * self.height
    }

    /// The row at `y` points from the document's top (clamped to row 0
    /// above it; past the end it counts on).
    pub fn row_at(&self, y: f32) -> usize {
        if let Some(c) = &self.chrome {
            return c.row_at(y, self.pad);
        }
        let f = self.fold;
        let shown = ((y - f.lead - self.pad) / self.height).floor().max(0.0) as usize;
        if shown < f.start {
            shown
        } else {
            shown + f.len
        }
    }

    /// Whether row `row` is folded away (not drawn).
    pub fn folded(&self, row: usize) -> bool {
        if let Some(c) = &self.chrome {
            return c.hidden(row);
        }
        row >= self.fold.start && row < self.fold.start + self.fold.len
    }
}

/// The fold a view `view_h` points tall gives `pane` ([`Fold`]): only a
/// full-screen program held tall, only the last run of two or more blank
/// rows above its last row with text (an agent's input box and footer),
/// kept as one blank row.
pub fn fold(pane: &Pane, cells: &Cells, view_h: f32) -> Fold {
    if !pane.alt_screen() || pane.wheel_goes_to_program() {
        return Fold::NONE;
    }
    let total = pane.total_rows();
    let Some(last) = (0..total).rev().find(|&r| !pane.row_text(r).is_empty()) else {
        return Fold::NONE;
    };
    let mut r = last;
    let (a, b) = loop {
        // the next blank row up, then how far its run goes
        let Some(end) = (0..r).rev().find(|&i| pane.row_text(i).is_empty()) else {
            return Fold::NONE;
        };
        let start = (0..end)
            .rev()
            .find(|&i| !pane.row_text(i).is_empty())
            .map_or(0, |i| i + 1);
        if end > start {
            break (start, end + 1);
        }
        r = start;
    };
    let len = b - a - 1;
    let doc = cells.pad * 2.0 + (total - len) as f32 * cells.height;
    Fold {
        start: a + 1,
        len,
        lead: (view_h - doc).max(0.0),
    }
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

/// `ink`: columns whose text takes this colour (the current find match, on
/// the solid accent).
fn build_row(
    pane: &Pane,
    pal: &Palette,
    engine: &mut TextEngine,
    doc_row: usize,
    platform_emoji: bool,
    ink: Option<(std::ops::Range<usize>, Color)>,
    selected: Option<std::ops::Range<usize>>,
) -> RowDraw {
    let grid = pane.term.grid();
    let row = &grid[pane.line(doc_row)];
    let cols = pane.cols();
    let mut out = RowDraw {
        segments: vec![(0, Vec::new())],
        backs: Vec::new(),
        lines: Vec::new(),
        art: Vec::new(),
        emoji: Vec::new(),
    };
    let mut alone_next = false;
    for col in 0..cols {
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
        if flags.intersects(Flags::ALL_UNDERLINES) {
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
        return c.end() + cells.pad;
    }
    let f = cells.fold;
    f.lead + cells.pad * 2.0 + (pane.total_rows() - f.len) as f32 * cells.height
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
    /// Find's matches: tinted, the current one on the solid accent.
    pub find: Option<&'a Found>,
}

/// A find match's ground: the accent at this alpha at most (the current one
/// solid), less where the text on it would read below `FIND_CONTRAST`.
pub const FIND_TINT: f32 = 0.3;
/// The least contrast of a match's text on its ground (WCAG AA).
pub const FIND_CONTRAST: f32 = 4.5;

/// The ground of a match that is not the current one: the accent at
/// `FIND_TINT`, thinned in steps of 0.02 (to 0.1 at least) until the
/// palette's text reads on it (Solarized Dark's text is 5.6 on its own page).
pub fn find_tint(pal: &Palette) -> Color {
    let reads = |a: f32| pal.fg.contrast(pal.bg.mix(pal.accent, a)) >= FIND_CONTRAST;
    let alpha = (0..=10)
        .map(|step| FIND_TINT - step as f32 * 0.02)
        .find(|&a| reads(a))
        .unwrap_or(0.1);
    pal.accent.with_alpha(alpha)
}

/// The current match's text on the solid accent: the page's colour, moved
/// toward white or black where it reads below `FIND_CONTRAST`.
pub fn find_ink(pal: &Palette) -> Color {
    pal.bg.with_min_contrast(pal.accent, FIND_CONTRAST)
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
    } = view;
    let find = find.filter(|f| f.active());
    let cols = pane.cols();
    let selection = pane.selection();
    scene.clear();
    let total = pane.total_rows();
    let first = cells.row_at(scroll_y).min(total);
    let last = (cells.row_at(scroll_y + view_h) + 2).min(total);
    let cursor = pane.term.grid().cursor.point;
    let show_cursor = pane.term.mode().contains(TermMode::SHOW_CURSOR);
    let cursor_row = pane.history_rows() as i64 + cursor.line.0 as i64;
    let layer = scene.layer(0);
    layer.rect([0.0, 0.0], [view_w, view_h], pal.bg, 0.0);
    if let Some(chrome) = &cells.chrome {
        crate::chrome::draw_grounds(chrome, pal, scroll_y, view_w, view_h, scene);
    }
    let mut rows = Vec::with_capacity(last.saturating_sub(first));
    let (tint, current_ink) = (find_tint(pal), find_ink(pal));
    for r in (first..last).filter(|&r| !cells.folded(r)) {
        // a block's header stands for its prompt row (or above it)
        if let Some(b) = cells.chrome.as_ref().and_then(|c| c.header_at(r)) {
            crate::chrome::draw_header(b, pal, engine, cells, scroll_x, scroll_y, view_w, scene);
            if !b.inserted {
                continue;
            }
        }
        // the current match's text, on the solid accent, takes the page's colour
        let ink = find
            .and_then(|f| f.on_row(r).find(|(_, current)| *current))
            .and_then(|(m, _)| m.cols_on(r, cols))
            .map(|c| (c, current_ink));
        let selected = selection.and_then(|sel| pane.selected_cols(r, sel));
        rows.push((
            r,
            build_row(pane, pal, engine, r, emoji.enabled, ink, selected),
        ));
    }
    for (r, row) in rows {
        let y = cells.row_y(r) - scroll_y;
        let x = |col: usize| cells.col_x(col as f32) - scroll_x;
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
            if let Some(span) = m.cols_on(r, cols) {
                let ground = if current { pal.accent } else { tint };
                layer.rect(
                    [x(span.start), y],
                    [span.len() as f32 * cells.width, cells.height],
                    ground,
                    0.0,
                );
            }
        }
        if let Some(cols) = selection.and_then(|sel| pane.selected_cols(r, sel)) {
            layer.rect(
                [x(cols.start), y],
                [cols.len() as f32 * cells.width, cells.height],
                pal.selection,
                0.0,
            );
        }
        if show_cursor && r as i64 == cursor_row {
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
        let [sx, sy] = knob_at(cells, scroll_x, scroll_y, a, End::Start);
        let [ex, ey] = knob_at(cells, scroll_x, scroll_y, b, End::End);
        let layer = scene.layer(1);
        for (cx, cy) in [(sx, sy), (ex, ey)] {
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
pub fn knob_at(cells: &Cells, scroll_x: f32, scroll_y: f32, c: Cell, end: End) -> [f32; 2] {
    let (col, dy) = match end {
        End::Start => (c.col as f32, 0.0),
        End::End => (c.col as f32 + 1.0, cells.height),
    };
    [
        cells.col_x(col) - scroll_x,
        cells.row_y(c.row) + dy - scroll_y,
    ]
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

    fn palette(fg: &str, bg: &str, accent: &str) -> Palette {
        Palette {
            fg: Color::hex(fg).unwrap(),
            bg: Color::hex(bg).unwrap(),
            accent: Color::hex(accent).unwrap(),
            ..Palette::default()
        }
    }

    #[test]
    fn find_marks_keep_the_text_readable() {
        // Dark Default: the full tint, the page's colour on the accent
        let dark = palette("#ffffff", "#050505", "#19aad8");
        assert_eq!(find_tint(&dark).a, FIND_TINT);
        assert_eq!(find_ink(&dark), dark.bg);
        // Solarized Dark: its text reads 5.6 on its own page; the tint thins
        // until it reads 4.5, and the dark ink on the blue is pushed darker
        let sol = palette("#93a1a1", "#002b36", "#268bd2");
        let tint = find_tint(&sol);
        assert!(tint.a < FIND_TINT && tint.a >= 0.1, "{}", tint.a);
        let ground = sol.bg.mix(sol.accent, tint.a);
        assert!(sol.fg.contrast(ground) >= FIND_CONTRAST);
        assert!(find_ink(&sol).contrast(sol.accent) >= FIND_CONTRAST);
        assert!(sol.bg.contrast(sol.accent) < FIND_CONTRAST);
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
