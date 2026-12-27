//! The shared controls of the desktop spec (Stitch redesign, "4. Shared
//! Components"): one home for each, used by every view. Buttons (Primary,
//! Secondary, Destructive, Ghost, Icon), inputs, the segmented control, key
//! caps, status chips, badges, the toggle and list rows with the one
//! selected-row treatment. Colours come from theme roles only.
//!
//! Selection never draws a coloured side stripe, ring or outline: a selected
//! row is the `selected` fill, radius 4, bright text (owner ruling
//! 2026-12-11). The only ring is keyboard focus ([`focus_ring`]).

use rift_core::{Color, Theme};
use rift_renderer::glyphon::cosmic_text::{FeatureTag, FontFeatures};
use rift_renderer::glyphon::{Attrs, Buffer, Family, Metrics, Shaping, Weight};
use rift_renderer::{FONT_SANS, Layer, TextEngine, mono_family};

use crate::views::icons::{self, Icon};

/// A button's height (spec: h 28).
pub const BUTTON_H: f32 = 28.0;
/// A button's side padding (spec: px 12).
pub const BUTTON_PAD: f32 = 12.0;
/// Radius of controls: buttons, inputs, chips, rows, menus (spec `sm`).
pub const RADIUS: f32 = 4.0;
/// Radius of key caps and segmented pills (spec `xs`).
pub const RADIUS_XS: f32 = 3.0;
/// An icon button's square (spec: 24 × 24).
pub const ICON_BUTTON: f32 = 24.0;
/// A text input's height (spec: h 32).
pub const INPUT_H: f32 = 32.0;
/// The segmented control's padding around its pills (spec: 2 px).
pub const SEGMENT_PAD: f32 = 2.0;
/// A segmented pill's height (spec: h 24); the control is 28.
pub const SEGMENT_H: f32 = 24.0;
/// A segmented pill's side padding (`px-2.5`).
pub const SEGMENT_PAD_X: f32 = 10.0;
/// A key cap's side padding (spec: 6 px).
pub const KBD_PAD: f32 = 6.0;
/// A key cap's height (11 px text, `py-0.5`).
pub const KBD_H: f32 = 18.0;
/// A status chip's side padding (spec: 8 px).
pub const CHIP_PAD: f32 = 8.0;
/// A status chip's or badge's height.
pub const CHIP_H: f32 = 20.0;
/// A badge's side padding.
pub const BADGE_PAD: f32 = 6.0;
/// The toggle's track (`w-9 h-5`) and knob (`w-4`, `p-0.5`).
pub const TOGGLE_W: f32 = 36.0;
pub const TOGGLE_H: f32 = 20.0;
const KNOB: f32 = 16.0;
/// A list row's height: 32–36 (menus 32, palette and lists 36).
pub const ROW_H: f32 = 32.0;
pub const ROW_H_TALL: f32 = 36.0;

/// Type scale (spec "Type Scale"): `ui-md` 13, `ui-sm` 12, `ui-xs` 11.
pub const UI_MD: f32 = 13.0;
pub const UI_SM: f32 = 12.0;
pub const UI_XS: f32 = 11.0;

/// One line of Geist (the interface font).
pub fn sans(engine: &mut TextEngine, text: &str, size: f32, weight: Weight) -> Buffer {
    let mut buf = Buffer::new(&mut engine.font_system, Metrics::new(size, size * 1.35));
    buf.set_text(
        &mut engine.font_system,
        text,
        &Attrs::new().family(Family::Name(FONT_SANS)).weight(weight),
        Shaping::Advanced,
        None,
    );
    buf
}

/// One line of the terminal font.
pub fn mono(engine: &mut TextEngine, text: &str, size: f32, weight: Weight) -> Buffer {
    let mut buf = Buffer::new(&mut engine.font_system, Metrics::new(size, size * 1.35));
    buf.set_text(
        &mut engine.font_system,
        text,
        &Attrs::new()
            .family(Family::Name(mono_family()))
            .weight(weight),
        Shaping::Advanced,
        None,
    );
    buf
}

fn tnum_attrs(weight: Weight) -> Attrs<'static> {
    let mut features = FontFeatures::new();
    features.enable(FeatureTag::new(b"tnum"));
    Attrs::new()
        .family(Family::Name(FONT_SANS))
        .weight(weight)
        .font_features(features)
}

/// One line of Geist with tabular numerals (spec: counts and durations), so
/// a ticking count does not shift what follows it.
pub fn tnum(engine: &mut TextEngine, text: &str, size: f32, weight: Weight) -> Buffer {
    let mut buf = Buffer::new(&mut engine.font_system, Metrics::new(size, size * 1.35));
    buf.set_text(
        &mut engine.font_system,
        text,
        &tnum_attrs(weight),
        Shaping::Advanced,
        None,
    );
    buf
}

/// Width of [`tnum`] text.
pub fn tnum_width(engine: &mut TextEngine, text: &str, size: f32, weight: Weight) -> f32 {
    let buf = tnum(engine, text, size, weight);
    buf.layout_runs().map(|r| r.line_w).fold(0.0f32, f32::max)
}

/// A tint toward the text colour (white on dark themes, black on light
/// ones) at `alpha`: hover and pressed overlays that read on any fill.
pub fn lift(theme: &Theme, alpha: f32) -> Color {
    if theme.is_light() {
        Color::BLACK.with_alpha(alpha)
    } else {
        Color::WHITE.with_alpha(alpha)
    }
}

/// Text on a solid status or accent fill (`on-accent`, `on-error`): the
/// theme's dark or light extreme, whichever reads better on `fill`.
pub fn on_color(theme: &Theme, fill: Color) -> Color {
    let (dark, light) = if theme.is_light() {
        (theme.fg, theme.bg)
    } else {
        (theme.bg, theme.fg)
    };
    if dark.contrast(fill) >= light.contrast(fill) {
        dark
    } else {
        light
    }
}

/// Text centred vertically in a box `h` tall starting at `y`, for a
/// one-line buffer of `size`.
pub fn text_top(y: f32, h: f32, size: f32) -> f32 {
    y + (h - size * 1.35) / 2.0
}

fn contains(r: [f32; 4], p: Option<(f32, f32)>) -> bool {
    p.is_some_and(|(x, y)| x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3])
}

/// A control's interaction state.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct State {
    pub hover: bool,
    pub pressed: bool,
    pub disabled: bool,
    /// Keyboard focus: a 1 px accent ring.
    pub focus: bool,
}

impl State {
    /// Hovered when the pointer is inside `rect`.
    pub fn at(rect: [f32; 4], mouse: Option<(f32, f32)>) -> Self {
        Self {
            hover: contains(rect, mouse),
            ..Self::default()
        }
    }

    pub fn hovered(hover: bool) -> Self {
        Self {
            hover,
            ..Self::default()
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn focused(mut self, focus: bool) -> Self {
        self.focus = focus;
        self
    }
}

thread_local! {
    /// Where the left button went down and where the pointer is now, while
    /// it is held ([`set_press`]).
    static PRESS: std::cell::Cell<Option<Press>> = const { std::cell::Cell::new(None) };
}

type Press = ((f32, f32), (f32, f32));

/// The held left button for the frame about to be drawn: every button of
/// this module reads it, so no view passes a pressed state along.
pub fn set_press(press: Option<Press>) {
    PRESS.with(|p| p.set(press));
}

/// The left button went down on `r` and the pointer is still on it.
pub fn is_pressed(r: [f32; 4]) -> bool {
    PRESS
        .with(|p| p.get())
        .is_some_and(|(from, at)| contains(r, Some(from)) && contains(r, Some(at)))
}

/// The pressed fill of an icon button or a choice, a step past selected.
fn press_fill(layer: &mut Layer, theme: &Theme, r: [f32; 4]) {
    layer.rect([r[0], r[1]], [r[2], r[3]], theme.selected(), RADIUS);
    layer.rect([r[0], r[1]], [r[2], r[3]], lift(theme, 0.10), RADIUS);
}

/// The keyboard focus ring (spec: 1 px accent), 2 px outside `rect`.
pub fn focus_ring(layer: &mut Layer, theme: &Theme, rect: [f32; 4]) {
    layer.bordered(
        [rect[0] - 2.0, rect[1] - 2.0],
        [rect[2] + 4.0, rect[3] + 4.0],
        Color::TRANSPARENT,
        theme.accent,
        RADIUS + 2.0,
        1.0,
    );
}

/// A button's look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    /// The accent fill, `on-accent` text.
    Primary,
    /// The `selected` fill with a border, `text_ui`.
    Secondary,
    /// The error fill, `on-error` text.
    Destructive,
    /// Destructive but quiet: error text on a 15 % error wash (25 % on
    /// hover), as the spec's toast Retry and a paired phone's Revoke.
    QuietDestructive,
    /// Quiet in the accent: accent text on a 15 % accent wash (25 % on
    /// hover), as the spec's toast Open.
    QuietAccent,
    /// No fill until hovered, `text_dim` → `text_ui`.
    Ghost,
    /// A choice that is on (a picked option among buttons): the selected
    /// row treatment, bright text. Never a ring.
    Selected,
}

/// What a button says: a label, an optional leading icon (Retry's ↻, Copy's
/// copy) and an optional trailing key cap (`esc`, `⏎`). An icon alone is an
/// [`icon_button`].
#[derive(Clone, Copy, Debug)]
pub struct Button<'a> {
    pub label: &'a str,
    pub kind: ButtonKind,
    pub key: Option<&'a str>,
    pub icon: Option<Icon>,
}

impl<'a> Button<'a> {
    pub fn new(label: &'a str, kind: ButtonKind) -> Self {
        Self {
            label,
            kind,
            key: None,
            icon: None,
        }
    }

    pub fn key(mut self, key: &'a str) -> Self {
        self.key = Some(key);
        self
    }

    /// The same button without its key hint (no room for it).
    pub fn without_key(mut self) -> Self {
        self.key = None;
        self
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }
}

/// A button's leading icon: its size and the gap to the label (`gap-1.5`).
const BUTTON_ICON: f32 = 13.0;
const BUTTON_ICON_GAP: f32 = 6.0;

const BUTTON_GAP: f32 = 8.0;
/// A key cap inside a button: `px-1`.
const BUTTON_KBD_PAD: f32 = 4.0;

/// Width of a [`button`].
pub fn button_width(engine: &mut TextEngine, b: &Button) -> f32 {
    let mut w = BUTTON_PAD * 2.0 + engine.measure(b.label, UI_MD, FONT_SANS, Weight::MEDIUM);
    if b.icon.is_some() {
        w += BUTTON_ICON + BUTTON_ICON_GAP;
    }
    if let Some(k) = b.key {
        w += BUTTON_GAP + kbd_width_pad(engine, k, BUTTON_KBD_PAD);
    }
    w.round()
}

/// The fill, border and ink of a button of `kind` in `st`.
fn button_colors(theme: &Theme, kind: ButtonKind, st: State) -> (Color, Color, Color) {
    let hover = st.hover && !st.disabled;
    let press = st.pressed && !st.disabled;
    let (fill, edge, ink) = match kind {
        ButtonKind::Primary => (
            theme.accent,
            Color::TRANSPARENT,
            on_color(theme, theme.accent),
        ),
        ButtonKind::Destructive => (
            theme.error,
            Color::TRANSPARENT,
            on_color(theme, theme.error),
        ),
        ButtonKind::Secondary => (
            if hover {
                theme.surface
            } else {
                theme.selected()
            },
            theme.border,
            theme.text_ui,
        ),
        ButtonKind::Ghost => (
            if hover {
                theme.selected()
            } else {
                Color::TRANSPARENT
            },
            Color::TRANSPARENT,
            if hover { theme.text_ui } else { theme.text_dim },
        ),
        ButtonKind::QuietDestructive => (
            theme.error.with_alpha(if hover { 0.25 } else { 0.15 }),
            Color::TRANSPARENT,
            theme.error,
        ),
        ButtonKind::QuietAccent => (
            theme.accent.with_alpha(if hover { 0.25 } else { 0.15 }),
            Color::TRANSPARENT,
            theme.accent,
        ),
        ButtonKind::Selected => (theme.selected(), theme.border, theme.text_bright),
    };
    // solid fills lighten a step on hover (spec: `hover:opacity-90`)
    let fill = match kind {
        ButtonKind::Primary | ButtonKind::Destructive if hover => fill.with_alpha(0.9),
        _ => fill,
    };
    let fill = if press {
        fill.mix(theme.bg, 0.25)
    } else {
        fill
    };
    if st.disabled {
        // a button that cannot act has no colour of its own: a pale accent
        // still reads as the one to press
        if !matches!(kind, ButtonKind::Secondary | ButtonKind::Ghost) {
            return (theme.band(), theme.border, theme.text_dim.with_alpha(0.6));
        }
        // spec: 50 % opacity
        (
            fill.with_alpha(fill.a * 0.5),
            edge.with_alpha(edge.a * 0.5),
            ink.with_alpha(0.5),
        )
    } else {
        (fill, edge, ink)
    }
}

/// A 28 px button at `at` (top left), as the spec draws it: its rect.
pub fn button(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    at: [f32; 2],
    b: &Button,
    mut st: State,
) -> [f32; 4] {
    let w = button_width(engine, b);
    let r = [at[0].round(), at[1].round(), w, BUTTON_H];
    st.pressed |= is_pressed(r);
    let (fill, edge, ink) = button_colors(theme, b.kind, st);
    layer.bordered([r[0], r[1]], [r[2], r[3]], fill, edge, RADIUS, 1.0);
    let cy = r[1] + BUTTON_H / 2.0;
    let mut lx = r[0] + BUTTON_PAD;
    if let Some(icon) = b.icon {
        icons::draw(layer, icon, [lx + BUTTON_ICON / 2.0, cy], BUTTON_ICON, ink);
        lx += BUTTON_ICON + BUTTON_ICON_GAP;
    }
    layer.text(
        sans(engine, b.label, UI_MD, Weight::MEDIUM),
        lx,
        text_top(r[1], BUTTON_H, UI_MD),
        ink,
    );
    let x = lx + engine.measure(b.label, UI_MD, FONT_SANS, Weight::MEDIUM);
    if let Some(k) = b.key {
        let on_solid = matches!(b.kind, ButtonKind::Primary | ButtonKind::Destructive);
        let (cap_fill, cap_edge, cap_ink) = if on_solid {
            (ink.with_alpha(0.15 * ink.a), Color::TRANSPARENT, ink)
        } else {
            (theme.band(), theme.border, theme.text_dim)
        };
        kbd_styled(
            layer,
            engine,
            [x + BUTTON_GAP, cy - KBD_H / 2.0],
            k,
            BUTTON_KBD_PAD,
            (cap_fill, cap_edge, cap_ink),
        );
    }
    if st.focus && !st.disabled {
        focus_ring(layer, theme, r);
    }
    r
}

/// A 24 × 24 icon button centred on `c`: dim, `text_ui` on the selected
/// fill when hovered. Its rect.
pub fn icon_button(
    layer: &mut Layer,
    theme: &Theme,
    c: [f32; 2],
    icon: Icon,
    size: f32,
    st: State,
) -> [f32; 4] {
    let r = [
        (c[0] - ICON_BUTTON / 2.0).round(),
        (c[1] - ICON_BUTTON / 2.0).round(),
        ICON_BUTTON,
        ICON_BUTTON,
    ];
    let press = (st.pressed || is_pressed(r)) && !st.disabled;
    let hover = (st.hover || press) && !st.disabled;
    if press {
        press_fill(layer, theme, r);
    } else if hover {
        layer.rect([r[0], r[1]], [r[2], r[3]], theme.selected(), RADIUS);
    }
    let ink = if st.disabled {
        theme.text_dim.with_alpha(0.5)
    } else if hover {
        theme.text_ui
    } else {
        theme.text_dim
    };
    icons::draw(layer, icon, c, size, ink);
    if st.focus && !st.disabled {
        focus_ring(layer, theme, r);
    }
    r
}

/// A text input's box (spec: h 32, card fill, 1 px border, r 4; focus:
/// accent border). `invalid`: an error border and the message in error
/// text 4 px below the box. The caller draws the input's own text.
pub fn input(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    r: [f32; 4],
    st: State,
    invalid: Option<&str>,
) {
    let edge = if invalid.is_some() {
        theme.error
    } else if st.focus {
        theme.accent
    } else if st.hover {
        theme.text_muted.with_alpha(0.5)
    } else {
        theme.border
    };
    let fill = if st.disabled {
        theme.card().with_alpha(0.5)
    } else {
        theme.card()
    };
    layer.bordered([r[0], r[1]], [r[2], r[3]], fill, edge, RADIUS, 1.0);
    if let Some(msg) = invalid {
        layer.text(
            sans(engine, msg, UI_SM, Weight::NORMAL),
            r[0],
            r[1] + r[3] + 4.0,
            theme.error,
        );
    }
}

/// Width of a [`segmented`] control.
pub fn segmented_width(engine: &mut TextEngine, options: &[&str]) -> f32 {
    let pills: f32 = options.iter().map(|o| segment_w(engine, o)).sum();
    (pills + 2.0 * SEGMENT_PAD).round()
}

fn segment_w(engine: &mut TextEngine, o: &str) -> f32 {
    (engine.measure(o, UI_XS, FONT_SANS, Weight::MEDIUM) + 2.0 * SEGMENT_PAD_X).round()
}

/// The segmented control at `at` (top left; 28 tall): a card box with
/// 2 px padding around 24 px pills; the active one the selected fill with
/// bright text, the others dim. `hover` is the pill under the pointer.
/// Returns each pill's rect.
pub fn segmented(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    at: [f32; 2],
    options: &[&str],
    active: usize,
    hover: Option<usize>,
) -> Vec<[f32; 4]> {
    let w = segmented_width(engine, options);
    let h = SEGMENT_H + 2.0 * SEGMENT_PAD;
    let (x0, y0) = (at[0].round(), at[1].round());
    layer.bordered([x0, y0], [w, h], theme.card(), theme.border, RADIUS, 1.0);
    let rects = segment_rects(engine, at, options);
    for (i, (o, &r)) in options.iter().zip(&rects).enumerate() {
        let pw = r[2];
        let on = i == active;
        if on {
            layer.rect([r[0], r[1]], [r[2], r[3]], theme.selected(), RADIUS_XS);
        } else if hover == Some(i) {
            layer.rect([r[0], r[1]], [r[2], r[3]], theme.band(), RADIUS_XS);
        }
        let (ink, weight) = if on {
            (theme.text_bright, Weight::MEDIUM)
        } else if hover == Some(i) {
            (theme.text_ui, Weight::NORMAL)
        } else {
            (theme.text_dim, Weight::NORMAL)
        };
        let tw = engine.measure(o, UI_XS, FONT_SANS, weight);
        layer.text(
            sans(engine, o, UI_XS, weight),
            (r[0] + (pw - tw) / 2.0).round(),
            text_top(r[1], SEGMENT_H, UI_XS),
            ink,
        );
    }
    rects
}

/// The pills of a [`segmented`] control at `at`, without drawing it
/// (targets for one scrolled out of view).
pub fn segment_rects(engine: &mut TextEngine, at: [f32; 2], options: &[&str]) -> Vec<[f32; 4]> {
    let (x0, y0) = (at[0].round(), at[1].round());
    let mut x = x0 + SEGMENT_PAD;
    options
        .iter()
        .map(|o| {
            let pw = segment_w(engine, o);
            let r = [x, y0 + SEGMENT_PAD, pw, SEGMENT_H];
            x += pw;
            r
        })
        .collect()
}

fn kbd_width_pad(engine: &mut TextEngine, text: &str, pad: f32) -> f32 {
    (engine.measure(text, UI_XS, mono_family(), Weight::NORMAL) + 2.0 * pad)
        .max(KBD_H)
        .round()
}

/// Width of a [`kbd`] cap.
pub fn kbd_width(engine: &mut TextEngine, text: &str) -> f32 {
    kbd_width_pad(engine, text, KBD_PAD)
}

fn kbd_styled(
    layer: &mut Layer,
    engine: &mut TextEngine,
    at: [f32; 2],
    text: &str,
    pad: f32,
    (fill, edge, ink): (Color, Color, Color),
) -> f32 {
    let w = kbd_width_pad(engine, text, pad);
    let (x, y) = (at[0].round(), at[1].round());
    layer.bordered([x, y], [w, KBD_H], fill, edge, RADIUS_XS, 1.0);
    let tw = engine.measure(text, UI_XS, mono_family(), Weight::NORMAL);
    layer.text(
        mono(engine, text, UI_XS, Weight::NORMAL),
        (x + (w - tw) / 2.0).round(),
        text_top(y, KBD_H, UI_XS),
        ink,
    );
    w
}

/// A key cap at `at` (top left; 18 tall): the band fill, a 1 px border,
/// radius 3, dim mono text. Its width.
pub fn kbd(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    at: [f32; 2],
    text: &str,
) -> f32 {
    kbd_styled(
        layer,
        engine,
        at,
        text,
        KBD_PAD,
        (theme.band(), theme.border, theme.text_dim),
    )
}

/// A key cap with its own ink (a selected row's caps read brighter).
pub fn kbd_ink(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    at: [f32; 2],
    text: &str,
    ink: Color,
) -> f32 {
    kbd_styled(
        layer,
        engine,
        at,
        text,
        KBD_PAD,
        (theme.band(), theme.border, ink),
    )
}

/// A keymap glyph as its cap reads here (⏎ is "Enter" off macOS).
fn cap_text(key: &str) -> &str {
    rift_core::keybindings::cap_for(key, rift_core::keybindings::Platform::current())
}

/// Width of a [`key_cap`] for `key`.
pub fn key_cap_width(engine: &mut TextEngine, key: &str) -> f32 {
    kbd_width(engine, cap_text(key))
}

/// A key cap for the keymap glyph `key`, its left edge at `x`, centred on
/// `cy`: its width.
pub fn key_cap(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    key: &str,
    x: f32,
    cy: f32,
) -> f32 {
    kbd(layer, engine, theme, [x, cy - KBD_H / 2.0], cap_text(key))
}

/// A [`key_cap`] with its own ink.
pub fn key_cap_ink(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    key: &str,
    x: f32,
    cy: f32,
    ink: Color,
) -> f32 {
    kbd_ink(
        layer,
        engine,
        theme,
        [x, cy - KBD_H / 2.0],
        cap_text(key),
        ink,
    )
}

/// A key cap in the error colour (edge and ink): a shortcut two actions
/// claim. `text` as shown (already capped). Its width.
pub fn kbd_alert(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    at: [f32; 2],
    text: &str,
) -> f32 {
    kbd_styled(
        layer,
        engine,
        at,
        text,
        KBD_PAD,
        (theme.band(), theme.error, theme.error),
    )
}

/// Width of a [`status_chip`].
pub fn status_chip_width(engine: &mut TextEngine, text: &str, icon: bool) -> f32 {
    (tnum_width(engine, text, UI_XS, Weight::MEDIUM)
        + 2.0 * CHIP_PAD
        + if icon { 12.0 + 4.0 } else { 0.0 })
    .round()
}

/// A status chip at `at` (top left; 20 tall): `tone` text on a 15 % wash
/// of it, radius 4, tabular numerals, an optional leading icon. Its width.
pub fn status_chip(
    layer: &mut Layer,
    engine: &mut TextEngine,
    at: [f32; 2],
    text: &str,
    icon: Option<Icon>,
    tone: Color,
) -> f32 {
    let w = status_chip_width(engine, text, icon.is_some());
    let (x, y) = (at[0].round(), at[1].round());
    layer.rect([x, y], [w, CHIP_H], tone.with_alpha(0.15), RADIUS);
    let mut tx = x + CHIP_PAD;
    if let Some(icon) = icon {
        icons::draw(layer, icon, [tx + 6.0, y + CHIP_H / 2.0], 12.0, tone);
        tx += 16.0;
    }
    layer.text(
        tnum(engine, text, UI_XS, Weight::MEDIUM),
        tx,
        text_top(y, CHIP_H, UI_XS),
        tone,
    );
    w
}

/// Width of a [`badge`].
pub fn badge_width(engine: &mut TextEngine, text: &str) -> f32 {
    (tnum_width(engine, text, UI_XS, Weight::MEDIUM) + 2.0 * BADGE_PAD)
        .max(CHIP_H - 4.0)
        .round()
}

/// A badge (a count, a short tag) at `at` (top left; 16 tall): full
/// radius, `tone` text on a 15 % wash. Its width.
pub fn badge(
    layer: &mut Layer,
    engine: &mut TextEngine,
    at: [f32; 2],
    text: &str,
    tone: Color,
) -> f32 {
    let h = CHIP_H - 4.0;
    let w = badge_width(engine, text);
    let (x, y) = (at[0].round(), at[1].round());
    layer.rect([x, y], [w, h], tone.with_alpha(0.15), h / 2.0);
    let tw = tnum_width(engine, text, UI_XS, Weight::MEDIUM);
    layer.text(
        tnum(engine, text, UI_XS, Weight::MEDIUM),
        (x + (w - tw) / 2.0).round(),
        text_top(y, h, UI_XS),
        tone,
    );
    w
}

/// The toggle at `at` (top left; 36 × 20): the accent track with an
/// `on-accent` knob at the right when on; a lifted track, knob left, off.
/// Its rect.
pub fn toggle(layer: &mut Layer, theme: &Theme, at: [f32; 2], on: bool, st: State) -> [f32; 4] {
    let r = [at[0].round(), at[1].round(), TOGGLE_W, TOGGLE_H];
    let track = if on {
        theme.accent
    } else if st.hover {
        lift(theme, 0.20)
    } else {
        lift(theme, 0.14)
    };
    let knob = if on {
        on_color(theme, theme.accent)
    } else if theme.is_light() {
        theme.bg
    } else {
        theme.text_ui
    };
    let a = if st.disabled { 0.5 } else { 1.0 };
    layer.rect(
        [r[0], r[1]],
        [r[2], r[3]],
        track.with_alpha(track.a * a),
        TOGGLE_H / 2.0,
    );
    let pad = (TOGGLE_H - KNOB) / 2.0;
    let kx = if on {
        r[0] + TOGGLE_W - pad - KNOB
    } else {
        r[0] + pad
    };
    layer.circle(
        [kx + KNOB / 2.0, r[1] + TOGGLE_H / 2.0],
        KNOB,
        knob.with_alpha(knob.a * a),
    );
    if st.focus && !st.disabled {
        focus_ring(layer, theme, r);
    }
    r
}

/// Side of a [`checkbox`].
pub const CHECKBOX: f32 = 16.0;

/// A check box at `at` (spec, Settings: 16 px, radius 3, a 1.5 px
/// `text_muted` edge; checked an `accent` fill with a check on it; the
/// hover fill while hovered). Returns its rect.
pub fn checkbox(layer: &mut Layer, theme: &Theme, at: [f32; 2], on: bool, hover: bool) -> [f32; 4] {
    let r = [at[0], at[1], CHECKBOX, CHECKBOX];
    if on {
        layer.rect(at, [CHECKBOX, CHECKBOX], theme.accent, RADIUS_XS);
        icons::draw(
            layer,
            Icon::Check,
            [at[0] + CHECKBOX / 2.0, at[1] + CHECKBOX / 2.0],
            12.0,
            on_color(theme, theme.accent),
        );
    } else {
        layer.bordered(
            at,
            [CHECKBOX, CHECKBOX],
            if hover {
                hover_fill(theme)
            } else {
                Color::TRANSPARENT
            },
            theme.text_muted,
            RADIUS_XS,
            1.5,
        );
    }
    r
}

/// A choice among chips or tabs (palette modes, notification filters) at
/// `r`: the picked one the selected fill with a 1 px border, radius 4; the
/// hovered one the hover fill. Its ink: bright picked, dim otherwise.
pub fn choice(layer: &mut Layer, theme: &Theme, r: [f32; 4], on: bool, hover: bool) -> Color {
    if is_pressed(r) {
        press_fill(layer, theme, r);
        theme.text_bright
    } else if on {
        layer.bordered(
            [r[0], r[1]],
            [r[2], r[3]],
            theme.selected(),
            theme.border,
            RADIUS,
            1.0,
        );
        theme.text_bright
    } else if hover {
        layer.rect([r[0], r[1]], [r[2], r[3]], hover_fill(theme), RADIUS);
        theme.text_ui
    } else {
        theme.text_dim
    }
}

/// A list row's hover fill (spec: `hover:bg-band`).
pub fn hover_fill(theme: &Theme) -> Color {
    theme.band()
}

/// The one selected-row treatment (spec: `selected` fill, radius 4) or the
/// hover fill, behind a list, menu or nav row at `r`. No side stripe.
pub fn row(layer: &mut Layer, theme: &Theme, r: [f32; 4], selected: bool, hover: bool) {
    if selected {
        layer.rect([r[0], r[1]], [r[2], r[3]], theme.selected(), RADIUS);
    } else if hover {
        layer.rect([r[0], r[1]], [r[2], r[3]], hover_fill(theme), RADIUS);
    }
}

/// A row's text: bright when selected, `text_ui` otherwise.
pub fn row_ink(theme: &Theme, selected: bool) -> Color {
    if selected {
        theme.text_bright
    } else {
        theme.text_ui
    }
}

/// A row's leading icon: the accent when selected (spec: "optional accent
/// icon"), dim otherwise.
pub fn row_icon_ink(theme: &Theme, selected: bool) -> Color {
    if selected {
        theme.accent
    } else {
        theme.text_dim
    }
}

/// The circled `!` of an error state (spec: `error` symbol), `size` px
/// across, centred on `c`.
pub fn alert_circle(layer: &mut Layer, c: [f32; 2], size: f32, ink: Color) {
    let r = size / 2.0;
    layer.bordered(
        [c[0] - r, c[1] - r],
        [size, size],
        Color::TRANSPARENT,
        ink,
        r,
        (size / 11.0).max(1.0),
    );
    icons::draw(layer, Icon::Alert, c, size * 0.8, ink);
}

/// A status colour as text on `ground`: a theme keeps `warning` at 3:1,
/// enough for a dot or an icon, and text needs 4.5:1 (`error` and `success`
/// have it already).
pub fn status_text(ink: Color, ground: Color) -> Color {
    ink.with_min_contrast(ground.with_alpha(1.0), 4.5)
}

/// Words of `text` in lines no wider than `max` at `size` (sans).
pub fn wrap_words(engine: &mut TextEngine, text: &str, size: f32, max: f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let next = if line.is_empty() {
            word.to_string()
        } else {
            format!("{line} {word}")
        };
        if !line.is_empty() && engine.measure(&next, size, FONT_SANS, Weight::NORMAL) > max {
            lines.push(std::mem::take(&mut line));
            line = word.to_string();
        } else {
            line = next;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// A panel's empty or error state (spec: Files · empty / error, Changes ·
/// empty / error): a 16 px icon in `icon_ink`, a 13 px title, a 12 px dim
/// message wrapped to 220 px, and an optional Secondary button (Retry), all
/// centred in `area` = [x, y, w, h]. The button's rect when there is one.
#[allow(clippy::too_many_arguments)]
pub fn empty_state(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    area: [f32; 4],
    icon: Icon,
    icon_ink: Color,
    title: &str,
    message: &str,
    action: Option<&Button>,
) -> Option<[f32; 4]> {
    const ICON: f32 = 16.0;
    const MSG_LINE: f32 = 16.0;
    let [x, y, w, h] = area;
    let lines = wrap_words(engine, message, UI_SM, (w - 32.0).clamp(0.0, 220.0));
    let action_h = action.map_or(0.0, |_| 16.0 + BUTTON_H);
    let total = ICON + 8.0 + 18.0 + 6.0 + lines.len() as f32 * MSG_LINE + action_h;
    let mut cy = (y + (h - total) / 2.0).round();
    let mid = x + w / 2.0;
    if matches!(icon, Icon::Alert) {
        alert_circle(layer, [mid, cy + ICON / 2.0], ICON, icon_ink);
    } else {
        icons::draw(layer, icon, [mid, cy + ICON / 2.0], ICON, icon_ink);
    }
    cy += ICON + 8.0;
    let tw = engine.measure(title, UI_MD, FONT_SANS, Weight::MEDIUM);
    layer.text(
        sans(engine, title, UI_MD, Weight::MEDIUM),
        (mid - tw / 2.0).round(),
        cy,
        theme.text_bright,
    );
    cy += 18.0 + 6.0;
    for l in &lines {
        let lw = engine.measure(l, UI_SM, FONT_SANS, Weight::NORMAL);
        layer.text(
            sans(engine, l, UI_SM, Weight::NORMAL),
            (mid - lw / 2.0).round(),
            cy,
            theme.text_dim,
        );
        cy += MSG_LINE;
    }
    action.map(|b| {
        let bw = button_width(engine, b);
        button(
            layer,
            engine,
            theme,
            [mid - bw / 2.0, cy + 16.0],
            b,
            State::default(),
        )
    })
}

/// A small button's height (spec: toast Open / Retry, `h-6`).
pub const BUTTON_SM_H: f32 = 24.0;
const BUTTON_SM_PAD: f32 = 10.0;

/// Width of a [`small_button`].
pub fn small_button_width(engine: &mut TextEngine, label: &str) -> f32 {
    (BUTTON_SM_PAD * 2.0 + engine.measure(label, UI_XS, FONT_SANS, Weight::MEDIUM)).round()
}

/// A 24 px button at `at` (top left) with an 11 px medium label, in the
/// colours of `kind` (toasts: Open is [`ButtonKind::QuietAccent`], Retry
/// [`ButtonKind::QuietDestructive`]). Its rect.
pub fn small_button(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    at: [f32; 2],
    label: &str,
    kind: ButtonKind,
    st: State,
) -> [f32; 4] {
    let w = small_button_width(engine, label);
    let r = [at[0].round(), at[1].round(), w, BUTTON_SM_H];
    let (fill, edge, ink) = button_colors(theme, kind, st);
    layer.bordered([r[0], r[1]], [r[2], r[3]], fill, edge, RADIUS, 1.0);
    layer.text(
        sans(engine, label, UI_XS, Weight::MEDIUM),
        r[0] + BUTTON_SM_PAD,
        text_top(r[1], BUTTON_SM_H, UI_XS),
        ink,
    );
    if st.focus && !st.disabled {
        focus_ring(layer, theme, r);
    }
    r
}

/// An overlay's empty state (spec §5: palette, history, notifications,
/// switcher): a 17 px muted icon, a 13 px bright title and a 12 px dim
/// one-line hint (wrapped to the area), centred in `area` = [x, y, w, h].
pub fn overlay_empty(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    area: [f32; 4],
    icon: Icon,
    title: &str,
    message: &str,
) {
    const ICON: f32 = 17.0;
    const MSG_LINE: f32 = 16.0;
    let [x, y, w, h] = area;
    let lines = wrap_words(engine, message, UI_SM, (w - 48.0).max(40.0));
    let total = ICON + 8.0 + 18.0 + 4.0 + lines.len() as f32 * MSG_LINE;
    let mut cy = (y + (h - total) / 2.0).round();
    let mid = x + w / 2.0;
    icons::draw(layer, icon, [mid, cy + ICON / 2.0], ICON, theme.text_muted);
    cy += ICON + 8.0;
    let tw = engine.measure(title, UI_MD, FONT_SANS, Weight::MEDIUM);
    layer.text(
        sans(engine, title, UI_MD, Weight::MEDIUM),
        (mid - tw / 2.0).round(),
        cy,
        theme.text_bright,
    );
    cy += 18.0 + 4.0;
    for l in &lines {
        let lw = engine.measure(l, UI_SM, FONT_SANS, Weight::NORMAL);
        layer.text(
            sans(engine, l, UI_SM, Weight::NORMAL),
            (mid - lw / 2.0).round(),
            cy,
            theme.text_dim,
        );
        cy += MSG_LINE;
    }
}

/// Height [`overlay_empty`] needs for `message` in an area `w` wide, with
/// 24 px above and below.
pub fn overlay_empty_height(engine: &mut TextEngine, w: f32, message: &str) -> f32 {
    let lines = wrap_words(engine, message, UI_SM, (w - 48.0).max(40.0)).len();
    48.0 + 17.0 + 8.0 + 18.0 + 4.0 + lines as f32 * 16.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_disabled_button_has_no_colour_of_its_own() {
        let theme = Theme::default();
        let off = |kind| button_colors(&theme, kind, State::default().disabled(true));
        for kind in [
            ButtonKind::Primary,
            ButtonKind::Destructive,
            ButtonKind::QuietDestructive,
            ButtonKind::QuietAccent,
        ] {
            assert_eq!(off(kind).0, theme.band());
        }
        // the quiet kinds fade
        let on = button_colors(&theme, ButtonKind::Secondary, State::default());
        assert!((off(ButtonKind::Secondary).0.a - on.0.a * 0.5).abs() < 1e-6);
        assert!((off(ButtonKind::Ghost).2.a - 0.5).abs() < 1e-6);
    }

    #[test]
    fn on_color_reads_on_its_fill() {
        for theme in [
            Theme::default(),
            rift_core::theme::builtin::light_default(),
            rift_core::theme::builtin::dark_default(),
        ] {
            for fill in [theme.accent, theme.error, theme.success] {
                let ink = on_color(&theme, fill);
                assert!(ink.contrast(fill) >= 3.0, "{ink:?} on {fill:?}");
            }
        }
    }

    /// Every view source (`src/views/**`, `src/app.rs`, `src/app/**`)
    /// without its tests: (path relative to `src`, text).
    fn view_sources() -> Vec<(String, String)> {
        let mut files = crate::source_scan::files();
        files.retain(|(f, _)| f == "app.rs" || f.starts_with("app/") || f.starts_with("views/"));
        for (_, text) in &mut files {
            // comment lines blanked (kept as lines: line numbers hold)
            *text = crate::source_scan::without_tests(text)
                .lines()
                .map(|l| {
                    if l.trim_start().starts_with("//") {
                        ""
                    } else {
                        l
                    }
                })
                .collect::<Vec<_>>()
                .join("\n");
        }
        files
    }

    /// The top-level arguments of the call whose `(` is at `open`, and the
    /// index of its `)`.
    fn call_args(src: &str, open: usize) -> (Vec<String>, usize) {
        let mut depth = 0;
        let mut cur = String::new();
        let mut out = Vec::new();
        for (j, ch) in src[open..].char_indices() {
            match ch {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                out.push(cur.trim().to_string());
                return (out, open + j);
            }
            if ch == ',' && depth == 1 {
                out.push(cur.trim().to_string());
                cur.clear();
            } else if !(depth == 1 && j == 0) {
                cur.push(ch);
            }
        }
        (out, src.len())
    }

    /// Owner ruling 2026-12-11 (DESIGN.md, Principles): no coloured side
    /// stripe, left border, ring or outline marks a state or a selection;
    /// a selected row is the `selected` fill (`row` / `choice`), and the
    /// only ring is keyboard focus (`focus_ring`). This scans every view
    /// for a thin (≤ 3 px) rect, a rule or a bordered box in a state colour
    /// (`accent`, `success`, `error`, `warning`, `focus()`, `working()`,
    /// directly or through a `let`), and fails on any not allowlisted
    /// below with its reason. A new stripe or ring fails here.
    #[test]
    fn no_side_stripe_or_ring_marks_a_state() {
        // (file, text inside the call, why it is not a state marker)
        const ALLOWED: &[(&str, &str, &str)] = &[
            (
                "views/components.rs",
                "RADIUS + 2.0",
                "focus_ring itself: keyboard focus",
            ),
            (
                "views/components.rs",
                "fill, edge, RADIUS",
                "input(): the focused field's border is keyboard focus, error its invalid state (spec)",
            ),
            (
                "views/tabbar.rs",
                "CARD_TAB_H - 8.0",
                "drop caret of a dragged pill",
            ),
            (
                "views/tabbar.rs",
                "bar - 12.0",
                "drop caret of a dragged tab",
            ),
            (
                "views/tabbar.rs",
                "[tw, 2.0], theme.accent",
                "Classic active tab's 2 px top edge (DESIGN.md, Components: Tabs)",
            ),
            (
                "views/tabbar.rs",
                "[title_w, 2.0], theme.accent",
                "Classic dot style's underline under the active title (DESIGN.md, Components: Tabs)",
            ),
            (
                "views/tabbar.rs",
                "[1.5, 16.0], theme.accent",
                "text caret of the rename field",
            ),
            (
                "views/tabbar.rs",
                "theme.bg,\n            theme.accent",
                "inline rename field: a focused text input",
            ),
            (
                "views/tabbar.rs",
                "fill,\n        color,",
                "update / remote chip outline (DESIGN.md, Update chip)",
            ),
            ("views/rail.rs", "[1.5, 14.0], theme.accent", "text caret"),
            (
                "views/tabbar.rs",
                "PROGRESS_H], color",
                "a tab's progress bar (OSC 9;4), not a selection",
            ),
            ("views/rail.rs", "[1.5, 15.0], theme.accent", "text caret"),
            (
                "views/rail.rs",
                "if search.focused",
                "rail search field: a focused text input",
            ),
            (
                "views/rail.rs",
                "(w + 12.0).max(60.0)",
                "group rename field: a focused text input",
            ),
            (
                "views/rail.rs",
                "[fw, 20.0]",
                "tab rename field: a focused text input",
            ),
            ("views/palette.rs", "qsize * 1.2", "text caret"),
            ("views/palette.rs", "ui::INPUT_H - 16.0", "text caret"),
            (
                "views/palette.rs",
                "theme.error,",
                "invalid query field (its message goes under it)",
            ),
            (
                "views/viewer.rs",
                "[2.0, 16.0]",
                "text caret of the viewer's find field",
            ),
            ("views/chip_menu.rs", "[2.0, 16.0]", "text caret"),
            ("views/tab_memory.rs", "[2.0, 16.0]", "text caret"),
            ("views/review_panel.rs", "[1.5, 15.0]", "text caret"),
            ("views/settings.rs", "[1.5, 16.0]", "text caret"),
            (
                "views/settings.rs",
                "t.bg, t.accent",
                "a theme's swatch: its ground ringed in its accent",
            ),
            (
                "views/settings.rs",
                "bg, accent, 3.0",
                "a theme's swatch: its ground ringed in its accent",
            ),
            (
                "views/settings.rs",
                "theme.focus()",
                "mini layout picture: the focused pane card's border",
            ),
            (
                "views/settings.rs",
                "[tw, 1.5], theme.accent",
                "mini tab picture: Classic active tab's top edge",
            ),
            (
                "views/settings.rs",
                "[tab_w, 1.5], t.accent",
                "theme card's mini window: its active tab's top edge",
            ),
            (
                "views/settings.rs",
                "[form.card_w, 2.0]",
                "drop caret of a dragged profile or AI account",
            ),
            (
                "views/ai_dialog.rs",
                "[1.5, 16.0], theme.accent",
                "text caret",
            ),
            (
                "views/arranger.rs",
                "[2.0, ih + 6.0]",
                "drop bar of a dragged item (DESIGN.md, Arranger dialog)",
            ),
            (
                "views/hints.rs",
                "theme.warning.with_alpha(0.8)",
                "hint mode underlines the hinted text",
            ),
            (
                "views/editor.rs",
                "[seg, 1.3]",
                "the squiggle under a misspelt command",
            ),
            (
                "views/editor.rs",
                "theme.accent.with_alpha(0.35)",
                "the Did you mean chip",
            ),
            (
                "views/pane_header.rs",
                "[w, 2.0], theme.accent",
                "the focused pane of a Classic split: keyboard focus (DESIGN.md, Cards layout)",
            ),
            (
                "views/pane_header.rs",
                "theme.accent.with_alpha(0.16)",
                "drop zone under a dragged pane",
            ),
            (
                "views/search.rs",
                "[bar_w, 1.0]",
                "the find bar is the query input: an invalid regex edges it in error, like ui::input",
            ),
            (
                "views/search.rs",
                "[1.0, bar_h]",
                "find bar edge, error while the query is invalid (spec find-error)",
            ),
            (
                "views/search.rs",
                "edge,",
                "find bar edge, error while the query is invalid (spec find-error)",
            ),
            ("views/search.rs", "caret", "text caret"),
            (
                "app/scene/panes.rs",
                "theme.card_fill(), edge",
                "the focused pane card of a split: keyboard focus (owner ruling 2026-12-13)",
            ),
            (
                "app/scene/surfaces.rs",
                "[rect[2], 2.0], theme.accent",
                "the focused viewer pane of a Classic split: keyboard focus, as in views/pane_header.rs",
            ),
            (
                "app/scene/surfaces.rs",
                "[tw, 1.5], theme.accent",
                "underline of text an input method is composing",
            ),
            (
                "app/scene/surfaces.rs",
                "[g.cell_w, g.line_h]",
                "mark mode's block cursor",
            ),
        ];
        let state = regex::Regex::new(
            r"\baccent\b|\bsuccess\b|\berror\b|\bwarning\b|focus\(\)|working\(\)",
        )
        .unwrap();
        let call = regex::Regex::new(r"\.(rect|bordered|hline)\(").unwrap();
        let constant = regex::Regex::new(r"const (\w+): f32 = ([0-9.]+);").unwrap();
        let mut found = Vec::new();
        let mut used = vec![false; ALLOWED.len()];
        for (file, src) in view_sources() {
            let consts: std::collections::HashMap<&str, f32> = constant
                .captures_iter(&src)
                .filter_map(|c| Some((c.get(1)?.as_str(), c.get(2)?.as_str().parse().ok()?)))
                .collect();
            let thin = |t: &str| {
                let t = t.trim();
                t.parse::<f32>()
                    .ok()
                    .or_else(|| consts.get(t).copied())
                    .is_some_and(|v| v <= 3.0)
            };
            for m in call.captures_iter(&src) {
                let whole = m.get(0).unwrap();
                let (args, close) = call_args(&src, whole.end() - 1);
                let text = &src[whole.start()..close];
                // a colour argument in a state colour, or a `let` naming one
                let stated = |c: &str| {
                    if state.is_match(c) {
                        return true;
                    }
                    if !c.chars().all(|ch| ch.is_alphanumeric() || ch == '_') || c.is_empty() {
                        return false;
                    }
                    let before = &src[..whole.start()];
                    let decl = [format!("let {c} ="), format!("let mut {c} =")];
                    decl.iter()
                        .filter_map(|d| before.rfind(d.as_str()))
                        .max()
                        .is_some_and(|at| {
                            let end = before[at..].find(';').map_or(before.len(), |e| at + e);
                            state.is_match(&before[at..end])
                        })
                };
                let hit = match (&m[1], args.as_slice()) {
                    ("rect", [_, size, color, ..]) => {
                        let parts: Vec<&str> = size
                            .trim_start_matches('[')
                            .trim_end_matches(']')
                            .split(',')
                            .collect();
                        parts.len() == 2 && parts.iter().any(|p| thin(p)) && stated(color)
                    }
                    ("bordered", [_, _, _, border, ..]) => stated(border),
                    ("hline", [_, _, _, _, color, ..]) => stated(color),
                    _ => false,
                };
                if !hit {
                    continue;
                }
                let squeeze = |t: &str| t.split_whitespace().collect::<String>();
                let flat = squeeze(text);
                match ALLOWED
                    .iter()
                    .position(|(f, needle, _)| file == *f && flat.contains(&squeeze(needle)))
                {
                    Some(i) => used[i] = true,
                    None => {
                        let line = src[..whole.start()].lines().count();
                        found.push(format!("{file}:{line}: {}", text.replace('\n', " ")));
                    }
                }
            }
        }
        assert!(
            found.is_empty(),
            "a thin state-coloured rect or ring (no stripes, no rings: use ui::row / \
             ui::choice / ui::focus_ring, or allowlist it with its reason):\n{}",
            found.join("\n")
        );
        let stale: Vec<_> = ALLOWED
            .iter()
            .zip(&used)
            .filter(|(_, u)| !**u)
            .map(|((f, n, _), _)| format!("{f}: {n:?}"))
            .collect();
        assert!(
            stale.is_empty(),
            "allowlist entries that match nothing:\n{}",
            stale.join("\n")
        );
    }

    /// One home per control (DESIGN.md, Components): a view never defines
    /// its own button, chip, badge, toggle, switch, key cap, pill, check box
    /// or segmented helper that draws quads without the shared component.
    /// A helper named for one of those that draws (`rect`, `bordered`,
    /// `circle`) and calls none of this module's controls fails here unless
    /// allowlisted with its reason.
    #[test]
    fn no_view_draws_a_private_twin_of_a_shared_control() {
        const ALLOWED: &[(&str, &str, &str)] = &[
            (
                "views/tabbar.rs",
                "draw_pill",
                "a tab group's pill in the group's own colour",
            ),
            (
                "views/tabbar.rs",
                "chrome_chip",
                "the update / remote outline chip (DESIGN.md, Update chip)",
            ),
            (
                "views/tabbar.rs",
                "admin_badge",
                "a shield and a word with a divider, no chip",
            ),
            (
                "views/editor.rs",
                "draw_chip",
                "prompt chips keep their own chip look (DESIGN.md, Arranger dialog)",
            ),
            (
                "views/notifications.rs",
                "badge",
                "an agent or kind avatar disc, not a text badge",
            ),
        ];
        const WORDS: &[&str] = &[
            "button",
            "btn",
            "chip",
            "badge",
            "toggle",
            "switch",
            "kbd",
            "keycap",
            "cap",
            "pill",
            "checkbox",
            "segment",
            "segmented",
        ];
        let def =
            regex::Regex::new(r"(?m)^\s*(?:pub(?:\([a-z]+\))? )?fn ([a-z_0-9]+)\s*[<(]").unwrap();
        let draws = regex::Regex::new(r"\.(rect|bordered|circle)\(").unwrap();
        let shared = regex::Regex::new(
            r"\b(?:ui|components)::(?:button|icon_button|small_button|kbd|kbd_ink|key_cap|key_cap_ink|kbd_alert|status_chip|badge|toggle|checkbox|choice|row|input|segmented|focus_ring)\(",
        )
        .unwrap();
        let mut found = Vec::new();
        let mut used = vec![false; ALLOWED.len()];
        for (file, src) in view_sources() {
            if file == "views/components.rs" {
                continue;
            }
            for c in def.captures_iter(&src) {
                let name = &c[1];
                if !name.split('_').any(|p| WORDS.contains(&p)) {
                    continue;
                }
                let start = c.get(0).unwrap().end();
                let Some(open) = src[start..].find('{').map(|i| start + i) else {
                    continue;
                };
                let mut depth = 0;
                let mut end = src.len();
                for (j, ch) in src[open..].char_indices() {
                    match ch {
                        '{' => depth += 1,
                        '}' => {
                            depth -= 1;
                            if depth == 0 {
                                end = open + j;
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                let body = &src[open..end];
                if !draws.is_match(body) || shared.is_match(body) {
                    continue;
                }
                match ALLOWED
                    .iter()
                    .position(|(f, n, _)| file == *f && name == *n)
                {
                    Some(i) => used[i] = true,
                    None => {
                        let line = src[..start].lines().count();
                        found.push(format!("{file}:{line}: fn {name}"));
                    }
                }
            }
        }
        assert!(
            found.is_empty(),
            "a view's own control helper (use views/components.rs, or allowlist it with its reason):\n{}",
            found.join("\n")
        );
        let stale: Vec<_> = ALLOWED
            .iter()
            .zip(&used)
            .filter(|(_, u)| !**u)
            .map(|((f, n, _), _)| format!("{f}: {n}"))
            .collect();
        assert!(
            stale.is_empty(),
            "allowlist entries that match nothing:\n{}",
            stale.join("\n")
        );
    }

    #[test]
    fn hover_changes_only_ghost_and_secondary_fills() {
        let theme = Theme::default();
        let st = State::hovered(true);
        assert_ne!(
            button_colors(&theme, ButtonKind::Ghost, st).0,
            button_colors(&theme, ButtonKind::Ghost, State::default()).0
        );
        assert_ne!(
            button_colors(&theme, ButtonKind::Secondary, st).0,
            button_colors(&theme, ButtonKind::Secondary, State::default()).0
        );
    }
}
