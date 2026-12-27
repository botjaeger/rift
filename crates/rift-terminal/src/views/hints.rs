use rift_core::{Color, Theme};
use rift_renderer::glyphon::{Attrs, Buffer, Family, Metrics, Shaping, Weight};
use rift_renderer::{FONT_SANS, Layer, TextEngine, mono_family};

use crate::views::components as ui;

/// A label badge's height (spec: Hint mode, `w-4 h-4`).
const BADGE: f32 = 16.0;
/// The "Hint mode esc" pill's height (spec: `h-6`).
const PILL_H: f32 = 24.0;

/// Hint mode (⇧⌘H): a warning badge just left of each target, an
/// underline under links and paths (block headers are already a visible
/// target), and a "Hint mode esc" pill centred in the tab strip (spec:
/// Hint mode). Labels that no longer match what was typed are hidden; the
/// typed prefix of the rest is dimmed. `strip_h`: the tab strip's height
/// (0 while it is hidden: the pill then sits at the window's top).
pub fn render(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    items: &[(&str, [f32; 4], bool)],
    typed: &str,
    w: f32,
    strip_h: f32,
) {
    let ink = ui::on_color(theme, theme.warning);
    // every plate first, then the labels: a shadow after a text starts a new
    // sheet (`Layer::raise`), and a page of links would make hundreds
    let mut labels = Vec::new();
    for (label, rect, underline) in items {
        if !label.starts_with(typed) {
            continue;
        }
        if *underline {
            layer.rect(
                [rect[0], rect[1] + rect[3] - 2.0],
                [rect[2], 1.5],
                theme.warning.with_alpha(0.8),
                0.0,
            );
        }
        let bw = (label.chars().count() as f32 * 7.0 + 6.0).max(BADGE);
        let x = (rect[0] - bw - 3.0).max(0.0).round();
        let y = (rect[1] + (rect[3] - BADGE) / 2.0).round();
        layer.shadow(
            [x, y + 1.0],
            [bw, BADGE],
            Color::BLACK.with_alpha(0.35),
            2.0,
            3.0,
        );
        layer.rect([x, y], [bw, BADGE], theme.warning, 2.0);
        let mut buf = Buffer::new(&mut engine.font_system, Metrics::new(ui::UI_XS, BADGE));
        let rest = &label[typed.len()..];
        let spans: Vec<(&str, Attrs)> = [(typed, ink.with_alpha(0.45)), (rest, ink)]
            .into_iter()
            .filter(|(s, _)| !s.is_empty())
            .map(|(s, c)| {
                (
                    s,
                    Attrs::new()
                        .family(Family::Name(mono_family()))
                        .weight(Weight::SEMIBOLD)
                        .color(rift_renderer::text_color(c)),
                )
            })
            .collect();
        buf.set_rich_text(
            &mut engine.font_system,
            spans,
            &Attrs::new().family(Family::Name(mono_family())),
            Shaping::Advanced,
            None,
        );
        let tw = engine.measure(label, ui::UI_XS, mono_family(), Weight::SEMIBOLD);
        labels.push((buf, (x + (bw - tw) / 2.0).round(), y));
    }
    for (buf, x, y) in labels {
        layer.text(buf, x, y, ink);
    }

    // the mode pill: what is on, and how to leave it
    let title = "Hint mode";
    let key = "esc";
    let tw = engine.measure(title, ui::UI_XS, FONT_SANS, Weight::MEDIUM);
    let kw = engine.measure(key, ui::UI_XS, mono_family(), Weight::NORMAL);
    let pw = (8.0 + tw + 6.0 + kw + 8.0).round();
    let px = ((w - pw) / 2.0).round();
    let py = if strip_h > 0.0 {
        ((strip_h - PILL_H) / 2.0).round()
    } else {
        8.0
    };
    // an opaque base first: the pill covers whatever the strip has there
    layer.rect([px, py], [pw, PILL_H], theme.surface, ui::RADIUS);
    layer.bordered(
        [px, py],
        [pw, PILL_H],
        theme.warning.with_alpha(0.15),
        // the mode reads in the warning wash and text, not an outline
        theme.border,
        ui::RADIUS,
        1.0,
    );
    let ty = ui::text_top(py, PILL_H, ui::UI_XS);
    layer.text(
        ui::sans(engine, title, ui::UI_XS, Weight::MEDIUM),
        px + 8.0,
        ty,
        theme.warning,
    );
    layer.text(
        ui::mono(engine, key, ui::UI_XS, Weight::NORMAL),
        px + 8.0 + tw + 6.0,
        ty,
        theme.warning,
    );
}

/// Mark mode's bar's height (spec: Mark mode, the strip over the command
/// line).
pub const MARK_BAR_H: f32 = 36.0;

/// Mark mode's bar across the pane, right above the command line (spec:
/// Mark mode): the accent "MARK MODE" tag, where the cursor is or what is
/// selected, and the keys at the right edge. `rect`: the bar's rect.
pub fn mark_bar(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    rect: [f32; 4],
    status: &str,
) {
    let [x, y, w, h] = rect;
    layer.rect([x, y], [w, h], theme.band(), 0.0);
    layer.hline(x, y, w, 1.0, theme.hairline());
    let cy = y + h / 2.0;
    let pad = 16.0;
    // the tag
    let tag = "MARK MODE";
    let tw = engine.measure(tag, ui::UI_XS, mono_family(), Weight::SEMIBOLD);
    let tag_r = [x + pad, cy - 9.0, tw + 12.0, 18.0];
    layer.rect(
        [tag_r[0], tag_r[1]],
        [tag_r[2], tag_r[3]],
        theme.accent,
        2.0,
    );
    layer.text(
        ui::mono(engine, tag, ui::UI_XS, Weight::SEMIBOLD),
        tag_r[0] + 6.0,
        ui::text_top(tag_r[1], tag_r[3], ui::UI_XS),
        ui::on_color(theme, theme.accent),
    );
    // the keys, right-aligned (the real ones: mark_mode_key)
    let hints: [(&[&str], &str); 4] = [
        (&["h/j/k/l"], "Move"),
        (&["⇧"], "Select"),
        (&["⏎"], "Copy"),
        (&["Esc"], "Exit"),
    ];
    let label_w =
        |engine: &mut TextEngine, s: &str| engine.measure(s, 11.5, FONT_SANS, Weight::NORMAL);
    let mut total = 0.0;
    for (keys, label) in &hints {
        let keys_w: f32 = keys
            .iter()
            .map(|k| ui::key_cap_width(engine, k) + 4.0)
            .sum();
        total += keys_w + 2.0 + label_w(engine, label) + 16.0;
    }
    total -= 16.0;
    let status_x = tag_r[0] + tag_r[2] + 8.0;
    let keys_x = (x + w - pad - total).max(status_x);
    super::completion::key_hints(layer, engine, theme, &hints, keys_x, cy, x + w - pad);
    // where the cursor is, between the tag and the keys
    let text = super::palette::elide_to(
        engine,
        status,
        ui::UI_XS,
        FONT_SANS,
        (keys_x - 16.0 - status_x).max(0.0),
    );
    layer.text(
        ui::sans(engine, &text, ui::UI_XS, Weight::NORMAL),
        status_x,
        ui::text_top(y, h, ui::UI_XS),
        theme.text_dim,
    );
}
