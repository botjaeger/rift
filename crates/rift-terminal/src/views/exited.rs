//! The bar over a pane whose program exited and stays (`close_on_exit`):
//! "Process exited with code N", Restart (⏎) and Close (⌘W).

use rift_core::{Color, Theme};
use rift_renderer::glyphon::Weight;
use rift_renderer::{FONT_SANS, Layer, TextEngine};

use crate::views::components::{self as ui, ButtonKind};
use crate::views::tabbar::make_text;

const H: f32 = 36.0;
const MARGIN: f32 = 10.0;

/// What the bar's buttons do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Restart,
    Close,
}

/// The code of a pane whose session service stopped answering: its shell
/// may still run there, and the bar offers to reconnect rather than
/// restart.
pub const LOST: i32 = i32::MIN;

/// The bar's message for exit `code` (-1: none known; [`LOST`]).
pub fn message(code: i32) -> String {
    if code == LOST {
        "Lost the session service; the shell may still be running".into()
    } else if code < 0 {
        "Process exited".into()
    } else {
        format!("Process exited with code {code}")
    }
}

/// The main button's label: Reconnect for a lost pane, else Restart.
pub fn restart_label(code: i32) -> &'static str {
    if code == LOST { "Reconnect" } else { "Restart" }
}

/// Exit `code` as a paired phone is told it (`topology`'s `ended`).
pub fn wire(code: i32) -> rift_remote::protocol::PaneEnded {
    rift_remote::protocol::PaneEnded {
        exit: (code >= 0).then_some(code),
        lost: code == LOST,
    }
}

/// Draw the bar over the bottom of `pane` and return the buttons' rects.
/// `close_keys` is the close shortcut (⌘W), shown on its button.
pub fn render(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    pane: [f32; 4],
    code: i32,
    close_keys: &str,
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
    // the hairline edge whatever the exit: the status text carries a
    // failure, never a coloured outline (DESIGN.md, Principles)
    layer.bordered([x, y], [w, H], theme.surface, theme.border, 6.0, 1.0);
    let mut hits = Vec::new();
    let by = y + (H - ui::BUTTON_H) / 2.0;
    // right to left: Close, Restart
    let mut close_b = ui::Button::new("Close", ButtonKind::Ghost);
    if !close_keys.is_empty() {
        close_b = close_b.key(close_keys);
    }
    let close_w = ui::button_width(engine, &close_b);
    let close_at = [x + w - 8.0 - close_w, by];
    let close_r = [close_at[0], by, close_w, ui::BUTTON_H];
    let close = ui::button(
        layer,
        engine,
        theme,
        close_at,
        &close_b,
        ui::State::at(close_r, mouse),
    );
    hits.push((close, Part::Close));
    let enter = rift_core::keybindings::cap_for("⏎", rift_core::keybindings::Platform::current());
    let restart_b = ui::Button::new(restart_label(code), ButtonKind::Primary).key(enter);
    let restart_w = ui::button_width(engine, &restart_b);
    let restart_at = [close[0] - 8.0 - restart_w, by];
    let restart_r = [restart_at[0], by, restart_w, ui::BUTTON_H];
    let restart = ui::button(
        layer,
        engine,
        theme,
        restart_at,
        &restart_b,
        ui::State::at(restart_r, mouse),
    );
    hits.push((restart, Part::Restart));
    let room = restart[0] - 12.0 - (x + 14.0);
    let text = super::palette::elide_to(engine, &message(code), 13.0, FONT_SANS, room);
    let b = make_text(engine, &text, 13.0, FONT_SANS, Weight::NORMAL);
    // a failure (or a lost service) reads in the error colour
    let ink = if code > 0 || code == LOST {
        theme.error
    } else {
        theme.text_bright
    };
    layer.text(b, x + 14.0, y + (H - 16.9) / 2.0, ink);
    hits
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_message_names_the_code_when_known() {
        assert_eq!(super::message(3), "Process exited with code 3");
        assert_eq!(super::message(0), "Process exited with code 0");
        assert_eq!(super::message(-1), "Process exited");
        assert!(super::message(super::LOST).starts_with("Lost the session service"));
        assert_eq!(super::restart_label(super::LOST), "Reconnect");
        assert_eq!(super::restart_label(1), "Restart");
    }

    #[test]
    fn a_phone_is_told_the_code_or_that_the_service_was_lost() {
        let said = |c| serde_json::to_string(&super::wire(c)).unwrap();
        assert_eq!(said(3), r#"{"exit":3}"#);
        assert_eq!(said(0), r#"{"exit":0}"#);
        assert_eq!(said(-1), r#"{"exit":null}"#);
        assert_eq!(said(super::LOST), r#"{"exit":null,"lost":true}"#);
    }
}
