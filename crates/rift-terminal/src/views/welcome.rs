//! Welcome list on a fresh session: what the shell is, then five ways in
//! (split, palette, history, explorer, settings) with their shortcuts. It
//! shows until the pane's first command runs.

use rift_core::{Color, Theme};
use rift_renderer::glyphon::Weight;
use rift_renderer::{FONT_SANS, Layer, TextEngine};

use crate::views::components as ui;
use crate::views::icons::{self, Icon};

/// One entry: icon, name, what it is for, shortcut chips.
pub struct Entry {
    pub icon: Icon,
    pub title: &'static str,
    pub detail: &'static str,
    pub keys: Vec<String>,
}

/// The app icon (DESIGN.md "App icon"): a `#232326` tile with the `❯` in
/// `#569cd6` and a block cursor in `#d4d4d4`, from the 1024-unit icon grid
/// (tile 100–924). These are the icon's own colours, the same in every theme
/// (the Dock and the bundles carry them). At 48 px and below it has no
/// hairline, as the icon does.
pub fn logo(layer: &mut Layer, at: [f32; 2], size: f32) {
    const TILE: Color = Color::rgba(
        0x23 as f32 / 255.0,
        0x23 as f32 / 255.0,
        0x26 as f32 / 255.0,
        1.0,
    );
    const CHEVRON: Color = Color::rgba(
        0x56 as f32 / 255.0,
        0x9c as f32 / 255.0,
        0xd6 as f32 / 255.0,
        1.0,
    );
    const CURSOR: Color = Color::rgba(
        0xd4 as f32 / 255.0,
        0xd4 as f32 / 255.0,
        0xd4 as f32 / 255.0,
        1.0,
    );
    let s = size / 824.0;
    let p = |gx: f32, gy: f32| [at[0] + (gx - 100.0) * s, at[1] + (gy - 100.0) * s];
    if size > 48.0 {
        layer.bordered(
            at,
            [size, size],
            TILE,
            Color::WHITE.with_alpha(0.1),
            185.0 * s,
            1.0,
        );
    } else {
        layer.rect(at, [size, size], TILE, 185.0 * s);
    }
    let stroke = 96.0 * s;
    layer.line(p(336.0, 360.0), p(506.0, 512.0), stroke, CHEVRON);
    layer.line(p(506.0, 512.0), p(336.0, 664.0), stroke, CHEVRON);
    let c0 = p(596.0, 372.0);
    let c1 = p(736.0, 652.0);
    layer.rect(c0, [c1[0] - c0[0], c1[1] - c0[1]], CURSOR, 16.0 * s);
}

const WIDTH: f32 = 560.0;
const ROW_H: f32 = ui::ROW_H_TALL;
/// Space between rows (spec: `gap-1`).
const ROW_GAP: f32 = 4.0;
/// The card's padding (spec `card-pad`).
const PAD: f32 = 16.0;
/// The header: the 40 px logo tile, then 20 px to the first row.
const HEAD_H: f32 = 40.0;
const HEAD_GAP: f32 = 20.0;

/// The height the card needs (border included); callers skip it when the
/// pane is shorter.
pub fn height(entries: usize) -> f32 {
    let rows = entries as f32 * ROW_H + entries.saturating_sub(1) as f32 * ROW_GAP;
    2.0 + 2.0 * PAD + HEAD_H + HEAD_GAP + rows
}

/// Draw the quick-actions card (spec: an outlined card, 560 px, the pane
/// ground, radius 8 in Cards and 4 in Classic) centred in `area` (the pane
/// above its command line) and return each row's rect, in `entries` order.
#[allow(clippy::too_many_arguments)]
pub fn render(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    area: [f32; 4],
    subtitle: &str,
    entries: &[Entry],
    mouse: Option<(f32, f32)>,
    cards: bool,
) -> Vec<[f32; 4]> {
    let cw = WIDTH.min(area[2] - 32.0);
    let total = height(entries.len());
    let cx = (area[0] + (area[2] - cw) / 2.0).round();
    let cy = (area[1] + ((area[3] - total) / 2.0).max(16.0)).round();
    // the pane ground, opaque enough to read over a background image or a
    // translucent window
    layer.bordered(
        [cx, cy],
        [cw, total],
        theme.bg.with_alpha(0.94),
        theme.border,
        if cards { 8.0 } else { ui::RADIUS },
        1.0,
    );
    let x = cx + 1.0 + PAD;
    let w = cw - 2.0 - 2.0 * PAD;
    let mut y = cy + 1.0 + PAD;

    // header: the Rift logo, "New session", the shell and where it is
    logo(layer, [x, y], HEAD_H);
    let tx = x + HEAD_H + 14.0;
    layer.text(
        ui::sans(engine, "New session", 17.0, Weight::SEMIBOLD),
        tx,
        y + 1.0,
        theme.text_bright,
    );
    let mono = rift_renderer::mono_family();
    let sub = super::palette::elide_to(engine, subtitle, 12.0, mono, x + w - tx);
    layer.text(
        ui::mono(engine, &sub, 12.0, Weight::NORMAL),
        tx,
        y + 23.0,
        theme.text_dim,
    );
    y += HEAD_H + HEAD_GAP;

    let mut rects = Vec::with_capacity(entries.len());
    for e in entries {
        let r = [x, y, w, ROW_H];
        let hot = mouse.is_some_and(|(mx, my)| {
            mx >= r[0] && mx < r[0] + r[2] && my >= r[1] && my < r[1] + r[3]
        });
        ui::row(layer, theme, r, false, hot);
        let my = y + ROW_H / 2.0;
        // the action's icon on a 24 px bordered tile
        let ix = x + 8.0;
        layer.bordered(
            [ix, my - 12.0],
            [24.0, 24.0],
            theme.surface,
            theme.border,
            ui::RADIUS,
            1.0,
        );
        icons::draw(layer, e.icon, [ix + 12.0, my], 13.0, theme.text_dim);
        let lx = ix + 24.0 + 12.0;
        layer.text(
            ui::sans(engine, e.title, ui::UI_MD, Weight::MEDIUM),
            lx,
            ui::text_top(y, ROW_H, ui::UI_MD),
            theme.text_bright,
        );
        // shortcut chips at the right, the description between
        let mut kx = x + w - 8.0;
        for k in e.keys.iter().rev() {
            kx -= ui::kbd_width(engine, k);
            ui::kbd(layer, engine, theme, [kx, my - ui::KBD_H / 2.0], k);
            kx -= 4.0;
        }
        let dx = lx + engine.measure(e.title, ui::UI_MD, FONT_SANS, Weight::MEDIUM) + 12.0;
        let room = kx - 8.0 - dx;
        if room > 40.0 {
            let d = super::palette::elide_to(engine, e.detail, ui::UI_SM, FONT_SANS, room);
            layer.text(
                ui::sans(engine, &d, ui::UI_SM, Weight::NORMAL),
                dx,
                ui::text_top(y, ROW_H, ui::UI_SM),
                theme.text_dim,
            );
        }
        rects.push(r);
        y += ROW_H + ROW_GAP;
    }
    rects
}
