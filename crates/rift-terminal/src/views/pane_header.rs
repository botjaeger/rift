//! Head of a pane (the cards design's 32 px card head; Classic's 28 px bar,
//! drawn only while the tab is split): the status mark (the accent spinner
//! while a command runs, else the terminal mark), the title (bright on the
//! focused pane, dim elsewhere) and, on the focused pane of a split, an
//! accent "Focused" pill. Cards follow the title with its folder; Classic
//! sets the folder at the right end and marks the focused pane with a 2 px
//! accent top rule. Split / ⋮ (pane menu) / × sit on the right (Cards: on
//! every pane of a split, else focused or hovered; Classic: hovered).
//! Pressing the bar and dragging moves the pane (see `App::drop_pane`); the
//! drop zone and the dragged chip are drawn here too.

use rift_core::{Color, Theme};
use rift_pty::PaneId;
use rift_renderer::glyphon::Weight;
use rift_renderer::{FONT_SANS, Layer, TextEngine, mono_family};

use crate::state::{ClickTarget, Hit};
use crate::views::components as ui;
use crate::views::glyphs;
use crate::views::icons::{self, Icon};

const TITLE_SIZE: f32 = 12.0;
/// The head's side padding (the design's `chrome-x`).
const PAD: f32 = 12.0;
/// Classic's folder at the right end (mono).
const DETAIL_SIZE: f32 = 11.0;
const FOCUSED: &str = "Focused";
/// Narrowest title the "Focused" pill leaves beside it.
const MIN_TITLE_W: f32 = 48.0;
/// Hit square of the header buttons.
const BUTTON: f32 = 24.0;

/// What a pane's head drew (the state dump): the "Focused" pill, the
/// Classic accent top rule, the buttons.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Head {
    pub pill: bool,
    /// Some of the title drew (a narrow pane drops the pill before it).
    pub title: bool,
    pub rule: bool,
    pub buttons: bool,
}

/// Draw the bar over `rect` (the pane's top `rect[3]` px) and report its
/// targets: the buttons first, then the whole bar as the drag handle.
/// `draggable` is true for the panes of a split: only they carry the
/// "Focused" pill (the focused one) and drag.
#[allow(clippy::too_many_arguments)]
pub fn render(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    rect: [f32; 4],
    title: &str,
    detail: &str,
    active: bool,
    running: bool,
    read_only: bool,
    mouse: Option<(f32, f32)>,
    id: PaneId,
    cards: bool,
    draggable: bool,
    hits: &mut Vec<Hit>,
) -> Head {
    let [x, y, w, h] = rect;
    let split = draggable;
    let mut head = Head::default();
    let cy = y + h / 2.0;
    let over = |r: [f32; 4]| {
        mouse.is_some_and(|(mx, my)| {
            mx >= r[0] && mx < r[0] + r[2] && my >= r[1] && my < r[1] + r[3]
        })
    };
    let hovered = over(rect);

    // a hairline under the head (cards: inside the card's border); the
    // focused pane of a Classic split carries a 2 px accent top rule
    layer.rect(
        [x + if cards { 1.0 } else { 0.0 }, y + h - 1.0],
        [w - if cards { 2.0 } else { 0.0 }, 1.0],
        theme.hairline(),
        0.0,
    );
    if !cards && split && active {
        layer.rect([x, y], [w, 2.0], theme.accent, 0.0);
        head.rule = true;
    }
    // the status slot: the accent spinner while a command runs, else the
    // terminal mark (a lock on a read-only pane)
    let mark_c = [x + PAD + 7.0, cy];
    if running {
        glyphs::draw_spinner(layer, mark_c, 13.0, theme.accent);
    } else {
        icons::draw(
            layer,
            if read_only {
                Icon::Lock
            } else {
                Icon::Terminal
            },
            mark_c,
            14.0,
            theme.text_dim,
        );
    }

    // split, ⋮ and × at the right edge. Cards: on every pane of a split,
    // else while focused or hovered; Classic: while hovered (the folder
    // holds the place otherwise)
    let close = [x + w - 4.0 - BUTTON, cy - BUTTON / 2.0, BUTTON, BUTTON];
    let menu = [close[0] - 2.0 - BUTTON, close[1], BUTTON, BUTTON];
    let split_btn = [menu[0] - 2.0 - BUTTON, close[1], BUTTON, BUTTON];
    let buttons = hovered || (cards && (split || active));
    head.buttons = buttons;
    if buttons {
        for (r, icon, size, target) in [
            (
                split_btn,
                Icon::SplitRight,
                14.0,
                ClickTarget::PaneSplit(id),
            ),
            (menu, Icon::More, 14.0, ClickTarget::PaneMenu(id)),
            (close, Icon::Close, 11.0, ClickTarget::PaneClose(id)),
        ] {
            let c = [r[0] + BUTTON / 2.0, cy];
            ui::icon_button(layer, theme, c, icon, size, ui::State::hovered(over(r)));
            hits.push(Hit { rect: r, target });
        }
    }
    let right_end = if buttons {
        split_btn[0] - 6.0
    } else {
        x + w - PAD
    };

    // Classic: the folder, mono and muted, at the right end while the
    // buttons are away
    let mut room_end = right_end;
    if !cards && !buttons && !detail.is_empty() {
        let dw = engine.measure(detail, DETAIL_SIZE, mono_family(), Weight::NORMAL);
        if dw <= (room_end - x) * 0.45 {
            room_end -= dw;
            layer.text(
                ui::mono(engine, detail, DETAIL_SIZE, Weight::NORMAL),
                (room_end).round(),
                ui::text_top(y, h, DETAIL_SIZE).round(),
                theme.text_muted,
            );
            room_end -= 12.0;
        }
    }

    // the title after the mark, bright on the focused pane, dim elsewhere;
    // the focused pane of a split gets the "Focused" pill after it
    let start = x + PAD + 14.0 + 8.0;
    // the pill only where it leaves the title some room: a narrow pane
    // drops the pill first and keeps its (elided) title
    let pill_w = Some(ui::solid_chip_width(engine, FOCUSED))
        .filter(|pw| split && active && room_end - start >= pw + 8.0 + MIN_TITLE_W)
        .unwrap_or(0.0);
    let room = (room_end - start - if pill_w > 0.0 { pill_w + 8.0 } else { 0.0 }).max(0.0);
    let measure =
        |engine: &mut TextEngine, s: &str| engine.measure(s, TITLE_SIZE, FONT_SANS, Weight::MEDIUM);
    let label = super::editor::elide_head(title, room, |s| measure(engine, s));
    let tw = if label.is_empty() {
        0.0
    } else {
        measure(engine, &label)
    };
    let color = if active {
        theme.text_bright
    } else {
        theme.text_dim
    };
    let ty = ui::text_top(y, h, TITLE_SIZE).round();
    if room > 0.0 && !label.is_empty() {
        layer.text(
            ui::sans(engine, &label, TITLE_SIZE, Weight::MEDIUM),
            start.round(),
            ty,
            color,
        );
        head.title = true;
    }
    let mut lx = start + tw;
    if pill_w > 0.0 {
        let px = (lx + if tw > 0.0 { 8.0 } else { 0.0 }).round();
        let py = (cy - ui::CHIP_H / 2.0).round();
        lx = px + ui::solid_chip(layer, engine, theme, [px, py], FOCUSED, theme.accent);
        head.pill = true;
    }
    // cards: the muted detail (the folder) follows when it fits whole
    if cards && !detail.is_empty() && label == title {
        let dx = lx + 8.0;
        let dw = engine.measure(detail, TITLE_SIZE, FONT_SANS, Weight::NORMAL);
        if dx + dw <= room_end {
            layer.text(
                ui::sans(engine, detail, TITLE_SIZE, Weight::NORMAL),
                dx.round(),
                ty,
                theme.text_muted,
            );
        }
    }
    if draggable {
        hits.push(Hit {
            rect,
            target: ClickTarget::PaneHeader(id),
        });
    }
    head
}

/// The drop zone under a dragged pane: an accent wash and edge, with what
/// the drop does (`Split right`, `Swap`, `New tab`) on a pill in its middle.
pub fn drop_zone(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    zone: [f32; 4],
    label: &str,
) {
    let [zx, zy, zw, zh] = zone;
    layer.bordered(
        [zx + 1.0, zy + 1.0],
        [zw - 2.0, zh - 2.0],
        theme.accent.with_alpha(0.16),
        theme.accent,
        0.0,
        1.5,
    );
    if label.is_empty() {
        return;
    }
    let tw = engine.measure(label, 12.0, FONT_SANS, Weight::SEMIBOLD);
    let (pw, ph) = (tw + 20.0, 24.0);
    if pw > zw - 8.0 || ph > zh - 8.0 {
        return;
    }
    let (px, py) = (zx + (zw - pw) / 2.0, zy + (zh - ph) / 2.0);
    layer.rect([px, py], [pw, ph], theme.accent, 4.0);
    layer.text(
        ui::sans(engine, label, 12.0, Weight::SEMIBOLD),
        (px + 10.0).round(),
        ui::text_top(py, ph, 12.0).round(),
        ui::on_color(theme, theme.accent),
    );
}

/// The chip that follows the pointer while a pane is dragged: a grip, the
/// pane's icon and its title, kept inside the window.
#[allow(clippy::too_many_arguments)]
pub fn drag_ghost(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    title: &str,
    viewer: bool,
    at: (f32, f32),
    w: f32,
    h: f32,
) {
    let (gw, gh) = (220.0, 34.0);
    let x = at.0.min(w - gw - 4.0).max(4.0);
    let y = at.1.min(h - gh - 4.0).max(4.0);
    layer.shadow([x, y], [gw, gh], Color::BLACK.with_alpha(0.55), 4.0, 14.0);
    layer.bordered([x, y], [gw, gh], theme.surface, theme.border, 4.0, 1.0);
    let cy = y + gh / 2.0;
    icons::draw(layer, Icon::Grip, [x + 17.0, cy], 14.0, theme.text_dim);
    icons::draw(
        layer,
        if viewer { Icon::File } else { Icon::Terminal },
        [x + 35.0, cy],
        14.0,
        theme.accent,
    );
    let room = gw - 52.0 - 10.0;
    let measure =
        |engine: &mut TextEngine, s: &str| engine.measure(s, TITLE_SIZE, FONT_SANS, Weight::NORMAL);
    let label = super::editor::elide_head(title, room, |s| measure(engine, s));
    layer.text(
        ui::sans(engine, &label, TITLE_SIZE, Weight::NORMAL),
        x + 50.0,
        ui::text_top(y, gh, TITLE_SIZE).round(),
        theme.text_ui,
    );
}
