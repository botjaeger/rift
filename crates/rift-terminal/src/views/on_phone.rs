//! The bar over a pane whose full-screen program a paired phone has
//! (`pane_owner`): the window shows its own last picture under it, and a
//! key, a click or a scroll takes the program back.

use rift_core::{Color, Theme};
use rift_renderer::glyphon::Weight;
use rift_renderer::{FONT_SANS, Layer, TextEngine};

use crate::views::tabbar::make_text;

/// What the bar, the accessibility tree and `dump` say.
pub const TEXT: &str = "In use on your phone";

/// What the bar takes of the pane's bottom.
pub const TAKES: f32 = MARGIN + H;

// as the bar of an exited pane (`views::exited`)
const H: f32 = 36.0;
const MARGIN: f32 = 10.0;
const PAD: f32 = 14.0;
const SIZE: f32 = 13.0;

/// Draw the bar over the bottom of `pane`; its rect (`None`: no room).
pub fn render(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    pane: [f32; 4],
) -> Option<[f32; 4]> {
    let [px, py, pw, ph] = pane;
    let room = pw - 2.0 * (MARGIN + PAD);
    if room < 40.0 || ph < H + 2.0 * MARGIN {
        return None;
    }
    let text = super::palette::elide_to(engine, TEXT, SIZE, FONT_SANS, room);
    let w = engine.measure(&text, SIZE, FONT_SANS, Weight::NORMAL) + 2.0 * PAD;
    let text = make_text(engine, &text, SIZE, FONT_SANS, Weight::NORMAL);
    let (x, y) = (px + (pw - w) / 2.0, py + ph - MARGIN - H);
    layer.shadow(
        [x, y + 4.0],
        [w, H],
        Color::BLACK.with_alpha(0.45),
        6.0,
        10.0,
    );
    layer.bordered([x, y], [w, H], theme.surface, theme.border, 6.0, 1.0);
    layer.text(text, x + PAD, y + (H - SIZE * 1.3) / 2.0, theme.text_bright);
    Some([x, y, w, H])
}
