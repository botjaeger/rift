//! ⌃Tab's most-recently-used tab switcher (`tab_switch_order = "mru"`):
//! a card of the window's tabs, last used first, while ⌃ is held (the
//! design's "Recent tabs"). A head names it and shows its chord; each row
//! shows the tab's status dot, its title, its directory with the last
//! command run there, and at the right end how long ago it was the active
//! tab (`2s ago`). The highlighted row (the tab releasing ⌃ switches
//! to) is a filled lift, no edge.

use rift_core::{Color, Theme};
use rift_renderer::glyphon::Weight;
use rift_renderer::{FONT_SANS, Layer, TextEngine, mono_family};

use super::components as ui;
use super::palette::{elide_to, sans};
use crate::tab_status::TabStatus;

const CARD_W: f32 = 448.0;
const ROW_H: f32 = 44.0;
const PAD: f32 = 8.0;
const HEAD_H: f32 = 36.0;
const TITLE: &str = "RECENT TABS (MRU)";

/// One row: the tab's title, its directory (may be empty), the last
/// command its focused pane ran (may be empty), its status, how that
/// command went (the idle dot's colour) and when the tab was last active.
pub struct Row {
    pub title: String,
    pub cwd: String,
    pub command: String,
    pub status: Option<TabStatus>,
    pub last_run: Option<crate::views::tabbar::LastRun>,
    pub ago: String,
}

/// Draw the card centred in the window over a scrim; the drawn rows
/// (index, rect).
pub fn render(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    rows: &[Row],
    highlight: usize,
    w: f32,
    h: f32,
) -> Vec<(usize, [f32; 4])> {
    // the window dims under the card, as under the palette
    layer.rect([0.0, 0.0], [w, h], Color::BLACK.with_alpha(0.4), 0.0);
    let card_w = CARD_W.min((w - 32.0).max(160.0));
    let top = crate::views::tabbar::bar_h() + 16.0;
    // as many rows as fit; the highlighted one stays in view
    let room = h - top - 16.0 - HEAD_H - PAD * 2.0;
    let max_rows = ((room / ROW_H).max(1.0) as usize).max(1);
    let shown = rows.len().min(max_rows);
    let start = (highlight + 1)
        .saturating_sub(max_rows)
        .min(rows.len().saturating_sub(shown));
    let card_h = HEAD_H + PAD * 2.0 + ROW_H * shown as f32;
    let x = ((w - card_w) / 2.0).round();
    // centred in the window, clear of the strip
    let y = ((h - card_h) / 2.0).max(top).round();
    layer.shadow(
        [x, y + 12.0],
        [card_w, card_h],
        Color::BLACK.with_alpha(0.55),
        6.0,
        24.0,
    );
    layer.bordered(
        [x, y],
        [card_w, card_h],
        theme.surface,
        theme.border,
        6.0,
        1.0,
    );
    // the head: the name, and the chord in a key cap at the right end
    layer.text(
        sans(engine, TITLE, 11.0, Weight::MEDIUM),
        x + 16.0,
        (y + (HEAD_H - 14.3) / 2.0).round(),
        theme.text_dim,
    );
    // ⌃Tab as this platform writes it (Ctrl+Tab off macOS)
    let platform = rift_core::keybindings::Platform::current();
    let chord = rift_core::keybindings::words_for("⌃Tab", platform);
    let cap_w = ui::kbd_width(engine, &chord);
    ui::kbd(
        layer,
        engine,
        theme,
        [x + card_w - 16.0 - cap_w, y + (HEAD_H - ui::KBD_H) / 2.0],
        &chord,
    );
    layer.hline(x + 1.0, y + HEAD_H, card_w - 2.0, 1.0, theme.hairline());
    let mut out = Vec::with_capacity(shown);
    let mut ry = y + HEAD_H + PAD;
    for (i, row) in rows.iter().enumerate().skip(start).take(shown) {
        let r = [x + PAD, ry, card_w - PAD * 2.0, ROW_H];
        let on = i == highlight;
        ui::row(layer, theme, r, on, false);
        // the status dot (a spinner while it works) in the lead column,
        // else the idle dot
        let dot = [r[0] + 16.0, ry + 15.0];
        match row.status {
            Some(st) => crate::views::tabbar::status_mark(layer, theme, st, 1.0, dot),
            None => layer.circle(dot, 8.0, super::rail::idle_color(theme, row.last_run)),
        }
        // when it was last the active tab, at the right end
        let mut end = r[0] + r[2] - 12.0;
        if !row.ago.is_empty() {
            let aw = engine.measure(&row.ago, 11.0, FONT_SANS, Weight::MEDIUM);
            end -= aw;
            layer.text(
                sans(engine, &row.ago, 11.0, Weight::MEDIUM),
                end,
                (ry + (ROW_H - 14.3) / 2.0).round(),
                theme.text_dim,
            );
            end -= 12.0;
        }
        let tx = r[0] + 30.0;
        let text_w = end - tx;
        let title = elide_to(engine, &row.title, 12.5, FONT_SANS, text_w);
        layer.text(
            sans(engine, &title, 12.5, Weight::NORMAL),
            tx,
            ry + 6.0,
            ui::row_ink(theme, on),
        );
        let detail = match (row.cwd.is_empty(), row.command.is_empty()) {
            (false, false) => format!("{} · {}", row.cwd, row.command),
            (false, true) => row.cwd.clone(),
            (true, false) => row.command.clone(),
            (true, true) => String::new(),
        };
        if !detail.is_empty() {
            let detail = elide_to(engine, &detail, 11.0, mono_family(), text_w);
            layer.text(
                super::palette::mono(engine, &detail, 11.0, Weight::NORMAL),
                tx,
                ry + 24.0,
                theme.text_muted,
            );
        }
        out.push((i, r));
        ry += ROW_H;
    }
    out
}
