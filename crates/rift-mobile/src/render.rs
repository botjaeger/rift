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
}

impl Palette {
    /// A palette from the desktop theme's tokens (protocol `Theme`), as
    /// hex colours separated by spaces: `fg bg accent text_dim selection`,
    /// the 16 ANSI colours, then `cursor` (21 tokens without it, from a
    /// desktop that does not send it: the cursor is the accent); none at
    /// all is the default. None when any is missing or malformed.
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
        if colors.len() != 21 && colors.len() != 22 {
            return None;
        }
        Some(Palette {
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
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cells {
    pub font_size: f32,
    pub width: f32,
    pub height: f32,
    /// Space left of column 0 and above document row 0.
    pub pad: f32,
}

impl Cells {
    pub fn new(engine: &mut TextEngine, font_size: f32) -> Cells {
        Cells {
            font_size,
            width: engine.mono_cell_width(font_size),
            height: (font_size * 1.4).round(),
            pad: 8.0,
        }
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

fn build_row(
    pane: &Pane,
    pal: &Palette,
    engine: &mut TextEngine,
    doc_row: usize,
    platform_emoji: bool,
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
        if flags.contains(Flags::HIDDEN) {
            fg = bg;
        }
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
        let mut c = cell.c;
        if !flags.contains(Flags::HIDDEN) && (is_art(c) || drawn_record(engine, c)) {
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
        if let Some(z) = cell.zerowidth() {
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
    cells.pad * 2.0 + pane.total_rows() as f32 * cells.height
}

/// The part of the document a view shows, in points.
#[derive(Debug, Clone, Copy)]
pub struct Viewport {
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
    view: Viewport,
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
    } = view;
    let selection = pane.selection();
    scene.clear();
    let total = pane.total_rows();
    let top = (scroll_y - cells.pad).max(0.0);
    let first = ((top / cells.height).floor() as usize).min(total);
    let last = (((scroll_y + view_h - cells.pad) / cells.height)
        .ceil()
        .max(0.0) as usize
        + 1)
    .min(total);
    let cursor = pane.term.grid().cursor.point;
    let show_cursor = pane.term.mode().contains(TermMode::SHOW_CURSOR);
    let cursor_row = pane.history_rows() as i64 + cursor.line.0 as i64;
    let layer = scene.layer(0);
    layer.rect([0.0, 0.0], [view_w, view_h], pal.bg, 0.0);
    let mut rows = Vec::with_capacity(last.saturating_sub(first));
    for r in first..last {
        rows.push((r, build_row(pane, pal, engine, r, emoji.enabled)));
    }
    for (r, row) in rows {
        let y = cells.pad + r as f32 * cells.height - scroll_y;
        let x = |col: usize| cells.pad + col as f32 * cells.width - scroll_x;
        let layer = scene.layer(0);
        for (c0, n, color) in &row.backs {
            layer.rect(
                [x(*c0), y],
                [*n as f32 * cells.width, cells.height],
                *color,
                0.0,
            );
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
        cells.pad + col * cells.width - scroll_x,
        cells.pad + c.row as f32 * cells.height + dy - scroll_y,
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
    };
    let buf = shape(engine, &spans, &loupe_cells);
    layer.text(buf, left + 8.0, top, pal.fg);
    let caret_x = left + 8.0 + (cell.col - first) as f32 * cw;
    layer.rect([caret_x, top + 9.0], [2.0, h - 18.0], pal.accent, 1.0);
}

#[cfg(test)]
mod tests {
    use super::*;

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
