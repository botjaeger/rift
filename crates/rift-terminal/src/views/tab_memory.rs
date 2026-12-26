//! *Tabs by memory*: every tab with what its programs use, the heaviest
//! first; Enter or a click goes to it.

use rift_core::{Color, Theme};
use rift_renderer::glyphon::Weight;
use rift_renderer::{FONT_SANS, Layer, TextEngine};

use super::components as ui;
use super::palette::{Item, MatchedItem, PaletteState, elide_to, placeholder};

const W: f32 = 580.0;
const HEAD_H: f32 = 44.0;
const ROW: f32 = 32.0;
const FOOT_H: f32 = 32.0;
const PAD: f32 = 16.0;
/// The columns, and the gap before each.
const MEMORY_W: f32 = 72.0;
const CPU_W: f32 = 52.0;
const GAP: f32 = 8.0;
/// Rows shown at most; the list follows the selection.
const MAX_ROWS: usize = 10;

/// A row's numbers as they are drawn.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Numbers {
    /// `2.1 GB`; `Remote` or `WSL` for a tab that is not measured.
    pub memory: String,
    pub cpu: String,
    pub measured: bool,
}

impl Numbers {
    /// What follows the tab's name for a screen reader.
    pub fn spoken(&self) -> String {
        match (self.measured, self.memory.as_str()) {
            (true, m) => format!(", {m} memory, {} CPU", self.cpu),
            (false, "" | "…") => String::new(),
            (false, kind) => format!(", {kind}, not measured"),
        }
    }
}

/// `item`'s numbers.
pub fn numbers(state: &PaletteState, item: &Item) -> Numbers {
    (state.memory.iter())
        .find(|(action, _)| *action == item.action)
        .map(|(_, n)| n.clone())
        .unwrap_or_default()
}

/// The list as a dialog over the dimmed window. Row targets go to
/// `row_hits`.
#[allow(clippy::too_many_arguments)]
pub fn render(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    state: &PaletteState,
    results: &[MatchedItem],
    w: f32,
    h: f32,
    blink_on: bool,
    row_hits: &mut Vec<([f32; 4], usize)>,
) {
    layer.rect([0.0, 0.0], [w, h], Color::BLACK.with_alpha(0.4), 0.0);
    let radius = super::confirm::card_radius();
    let modal_w = W.min((w - 32.0).max(240.0));
    let mx = ((w - modal_w) / 2.0).round();
    let my = super::tabbar::bar_h() + 20.0;
    let room = h - my - HEAD_H - FOOT_H - 8.0 - 16.0;
    let max_rows = ((room / ROW).max(1.0) as usize).min(MAX_ROWS);
    let shown = results.len().min(max_rows);
    let start = (state.selected + 1)
        .saturating_sub(max_rows)
        .min(results.len() - shown);
    // (one row's room for "No matching tabs")
    let list_h = shown.max(1) as f32 * ROW + 8.0;
    let modal_h = HEAD_H + list_h + FOOT_H;
    layer.shadow(
        [mx, my + 12.0],
        [modal_w, modal_h],
        Color::BLACK.with_alpha(0.55),
        radius,
        24.0,
    );
    layer.bordered(
        [mx, my],
        [modal_w, modal_h],
        theme.surface,
        theme.border,
        radius,
        1.0,
    );
    // a click on the dialog itself keeps it open (rows are found first)
    let cpu_r = mx + modal_w - PAD;
    let memory_r = cpu_r - CPU_W - GAP;
    let names_r = memory_r - MEMORY_W - GAP;
    let right = |layer: &mut Layer,
                 engine: &mut TextEngine,
                 text: &str,
                 size: f32,
                 x: f32,
                 (y, h): (f32, f32),
                 ink: Color| {
        let tw = ui::tnum_width(engine, text, size, Weight::NORMAL);
        layer.text(
            ui::tnum(engine, text, size, Weight::NORMAL),
            x - tw,
            ui::text_top(y, h, size),
            ink,
        );
    };

    // ── head: what is typed, else the title; the columns' names ──
    let head = (my, HEAD_H);
    let top = ui::text_top(my, HEAD_H, ui::UI_MD);
    let typed = !state.query.is_empty();
    let (text, ink) = if typed {
        (state.query.as_str(), theme.text_bright)
    } else {
        (placeholder(state.mode), theme.text_dim)
    };
    let text = if typed {
        super::editor::elide_head(text, names_r - mx - PAD - 4.0, |s| {
            engine.measure(s, ui::UI_MD, FONT_SANS, Weight::NORMAL)
        })
    } else {
        text.to_string()
    };
    let at = mx + PAD;
    layer.text(
        ui::sans(engine, &text, ui::UI_MD, Weight::NORMAL),
        at + if typed { 0.0 } else { 4.0 },
        top,
        ink,
    );
    if blink_on {
        let tw = if typed {
            engine.measure(&text, ui::UI_MD, FONT_SANS, Weight::NORMAL)
        } else {
            0.0
        };
        layer.rect(
            [at + tw + 1.0, my + HEAD_H / 2.0 - 8.0],
            [2.0, 16.0],
            theme.accent,
            0.0,
        );
    }
    right(
        layer,
        engine,
        "Memory",
        ui::UI_SM,
        memory_r,
        head,
        theme.text_dim,
    );
    right(layer, engine, "CPU", ui::UI_SM, cpu_r, head, theme.text_dim);
    layer.hline(mx + 1.0, my + HEAD_H, modal_w - 2.0, 1.0, theme.hairline());

    // ── rows ──
    let mut y = my + HEAD_H + 4.0;
    if results.is_empty() {
        layer.text(
            ui::sans(engine, "No matching tabs", ui::UI_MD, Weight::NORMAL),
            at,
            ui::text_top(y, ROW, ui::UI_MD),
            theme.text_dim,
        );
    }
    for (i, m) in results.iter().enumerate().skip(start).take(shown) {
        let r = [mx + 4.0, y, modal_w - 8.0, ROW];
        let selected = i == state.selected;
        ui::row(layer, theme, r, selected, false);
        row_hits.push((r, i));
        let room = names_r - at;
        let program_w = if m.item.id.is_empty() {
            0.0
        } else {
            GAP + engine.measure(&m.item.id, ui::UI_MD, FONT_SANS, Weight::NORMAL)
        };
        // a long name leaves the program its room, up to half
        let name_w = (room - program_w).max(room / 2.0);
        let name = elide_to(engine, &m.item.title, ui::UI_MD, FONT_SANS, name_w);
        let top = ui::text_top(y, ROW, ui::UI_MD);
        layer.text(
            ui::sans(engine, &name, ui::UI_MD, Weight::NORMAL),
            at,
            top,
            theme.text_bright,
        );
        let x = at + engine.measure(&name, ui::UI_MD, FONT_SANS, Weight::NORMAL) + GAP;
        if !m.item.id.is_empty() && names_r - x > 20.0 {
            let program = elide_to(engine, &m.item.id, ui::UI_MD, FONT_SANS, names_r - x);
            layer.text(
                ui::sans(engine, &program, ui::UI_MD, Weight::NORMAL),
                x,
                top,
                theme.text_dim,
            );
        }
        let n = numbers(state, &m.item);
        let ink = if n.measured {
            ui::row_ink(theme, selected)
        } else {
            theme.text_dim
        };
        right(layer, engine, &n.memory, ui::UI_MD, memory_r, (y, ROW), ink);
        right(layer, engine, &n.cpu, ui::UI_MD, cpu_r, (y, ROW), ink);
        y += ROW;
    }

    // ── foot: the keys, and the sum ──
    let fy = my + modal_h - FOOT_H;
    layer.hline(mx + 1.0, fy, modal_w - 2.0, 1.0, theme.hairline());
    let sum_w = ui::tnum_width(engine, &state.memory_total, ui::UI_SM, Weight::NORMAL);
    right(
        layer,
        engine,
        &state.memory_total,
        ui::UI_SM,
        cpu_r,
        (fy, FOOT_H),
        theme.text_dim,
    );
    let hints: &[(&[&str], &str)] = if results.is_empty() {
        &[(&["esc"], "close")]
    } else {
        &[
            (&["↑", "↓"], "navigate"),
            (&["⏎"], "go to tab"),
            (&["esc"], "close"),
        ]
    };
    super::completion::key_hints(
        layer,
        engine,
        theme,
        hints,
        at,
        fy + FOOT_H / 2.0,
        cpu_r - sum_w - 12.0,
    );
}

#[cfg(test)]
mod tests {
    use super::Numbers;

    #[test]
    fn a_reader_hears_the_numbers_or_why_there_are_none() {
        let n = |memory: &str, cpu: &str, measured| Numbers {
            memory: memory.into(),
            cpu: cpu.into(),
            measured,
        };
        assert_eq!(
            n("2.1 GB", "140%", true).spoken(),
            ", 2.1 GB memory, 140% CPU"
        );
        assert_eq!(n("Remote", "", false).spoken(), ", Remote, not measured");
        assert_eq!(n("…", "", false).spoken(), "");
    }
}
