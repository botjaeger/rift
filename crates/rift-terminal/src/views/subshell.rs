//! The subshell offer (Warp "Warpify subshell"): a bar at the bottom of a
//! pane whose command started a subshell Rift's hooks do not reach
//! (`crate::subshell`): enable them there (⌘⏎), never ask for this command
//! again, or dismiss.

use rift_core::{Color, Theme};
use rift_renderer::glyphon::Weight;
use rift_renderer::{FONT_SANS, Layer, TextEngine};

use crate::views::components::{self as ui, ButtonKind};
use crate::views::icons::Icon;
use crate::views::tabbar::make_text;

const H: f32 = 36.0;
const MARGIN: f32 = 10.0;

/// What the bar's controls do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Enable,
    Never,
    Dismiss,
}

/// Draw the bar over the bottom of `pane` (its grid area) and return the
/// controls' rects.
pub fn render(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    pane: [f32; 4],
    enable_keys: &str,
    mouse: Option<(f32, f32)>,
) -> Vec<([f32; 4], Part)> {
    let [px, py, pw, ph] = pane;
    let w = (pw - 2.0 * MARGIN).min(640.0);
    if w < 200.0 || ph < H + 2.0 * MARGIN {
        return Vec::new();
    }
    let (x, y) = (px + (pw - w) / 2.0, py + ph - MARGIN - H);
    layer.shadow(
        [x, y + 4.0],
        [w, H],
        Color::BLACK.with_alpha(0.45),
        6.0,
        10.0,
    );
    // opaque over the rows under it, whatever the window's opacity
    layer.bordered([x, y], [w, H], theme.surface, theme.border, 6.0, 1.0);
    let mut hits = Vec::new();
    // right to left: ✕, Don't ask again, Enable
    let by = y + (H - ui::BUTTON_H) / 2.0;
    let close = [x + w - 8.0 - 24.0, y + (H - 24.0) / 2.0, 24.0, 24.0];
    ui::icon_button(
        layer,
        theme,
        [close[0] + 12.0, close[1] + 12.0],
        Icon::Close,
        11.0,
        ui::State::at(close, mouse),
    );
    hits.push((close, Part::Dismiss));
    let never_b = ui::Button::new("Don't ask again", ButtonKind::Ghost);
    let never_w = ui::button_width(engine, &never_b);
    let never_at = [close[0] - 6.0 - never_w, by];
    let never_r = [never_at[0], by, never_w, ui::BUTTON_H];
    let never = ui::button(
        layer,
        engine,
        theme,
        never_at,
        &never_b,
        ui::State::at(never_r, mouse),
    );
    hits.push((never, Part::Never));
    let mut enable_b = ui::Button::new("Enable", ButtonKind::Primary);
    if !enable_keys.is_empty() {
        enable_b = enable_b.key(enable_keys);
    }
    let enable_w = ui::button_width(engine, &enable_b);
    let enable_at = [never[0] - 8.0 - enable_w, by];
    let enable_r = [enable_at[0], by, enable_w, ui::BUTTON_H];
    let enable = ui::button(
        layer,
        engine,
        theme,
        enable_at,
        &enable_b,
        ui::State::at(enable_r, mouse),
    );
    hits.push((enable, Part::Enable));
    // the question, cut to the room left of the buttons
    let room = enable[0] - 12.0 - (x + 14.0);
    let text = super::palette::elide_to(
        engine,
        "Use Rift's blocks and editor in this subshell?",
        13.0,
        FONT_SANS,
        room,
    );
    let b = make_text(engine, &text, 13.0, FONT_SANS, Weight::NORMAL);
    layer.text(b, x + 14.0, y + (H - 16.9) / 2.0, theme.text_bright);
    hits
}
