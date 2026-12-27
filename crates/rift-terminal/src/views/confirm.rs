use rift_core::{Color, Theme};
use rift_renderer::glyphon::{Attrs, Buffer, Family, Metrics, Shaping, TextBounds, Weight};
use rift_renderer::{FONT_SANS, Layer, TextEngine, mono_family};

use crate::views::components::{self as ui, ButtonKind, lift};
use crate::views::icons::{self, Icon};

fn text(
    engine: &mut TextEngine,
    value: &str,
    size: f32,
    family: &'static str,
    weight: Weight,
) -> Buffer {
    let mut buffer = Buffer::new(&mut engine.font_system, Metrics::new(size, size * 1.35));
    buffer.set_text(
        &mut engine.font_system,
        value,
        &Attrs::new().family(Family::Name(family)).weight(weight),
        Shaping::Advanced,
        None,
    );
    buffer
}

/// Longest prefix of `value` (plus `…`) that fits `max_w`.
fn elide(
    engine: &mut TextEngine,
    value: &str,
    size: f32,
    family: &'static str,
    max_w: f32,
) -> String {
    if engine.measure(value, size, family, Weight::NORMAL) <= max_w {
        return value.to_string();
    }
    let mut out = value.to_string();
    while out.pop().is_some() {
        let candidate = format!("{}…", out.trim_end());
        if engine.measure(&candidate, size, family, Weight::NORMAL) <= max_w {
            return candidate;
        }
    }
    String::new()
}

/// Greedy word wrap of `value` into lines no wider than `max_w`.
fn wrap(engine: &mut TextEngine, value: &str, size: f32, max_w: f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in value.split_whitespace() {
        let next = if cur.is_empty() {
            word.to_string()
        } else {
            format!("{cur} {word}")
        };
        if cur.is_empty() || engine.measure(&next, size, FONT_SANS, Weight::NORMAL) <= max_w {
            cur = next;
        } else {
            lines.push(std::mem::replace(&mut cur, word.to_string()));
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

/// What a status toast reports (drives its icon and how long it stays).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ToastKind {
    /// It worked (copied, saved).
    Done,
    /// It failed: stays until dismissed.
    Error,
    Info,
    /// A paired phone did something here.
    Phone,
}

/// One toast as drawn.
pub struct ToastView<'a> {
    pub id: u64,
    pub kind: ToastKind,
    pub text: &'a str,
    /// Its button's label (Open config.toml, …).
    pub action: Option<&'a str>,
    /// Shows ✕ (an error stays until dismissed).
    pub sticky: bool,
}

/// Click targets of one toast.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ToastHit {
    pub id: u64,
    pub rect: [f32; 4],
    pub action: Option<[f32; 4]>,
    pub close: Option<[f32; 4]>,
}

/// A toast's height (spec: `h-9`); they stack 6 px apart.
pub const TOAST_H: f32 = 36.0;

/// The layout's card radius: 8 in Cards, 4 in Classic (spec: overlay shells).
pub fn card_radius() -> f32 {
    if crate::views::terminal::CARDS.load(std::sync::atomic::Ordering::Relaxed) {
        8.0
    } else {
        ui::RADIUS
    }
}

/// Status toasts at the bottom right of the pane they are about (spec:
/// Toast · success, Dialog · error): the surface with a 1 px border (the
/// error colour on a failure), a 20 px status disc, 12 px bright text, the
/// action as a small quiet button (Retry: quiet destructive; Open and the
/// rest: quiet accent) and ✕ on a toast that stays. Right-aligned at
/// `right`, stacked up from `bottom`, the newest lowest; none wider than
/// `max_w`. `items` is newest first.
pub fn toasts(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    items: &[ToastView],
    right: f32,
    bottom: f32,
    max_w: f32,
) -> Vec<ToastHit> {
    const SIZE: f32 = ui::UI_SM;
    const DISC: f32 = 20.0;
    const PAD: f32 = 12.0;
    const GAP: f32 = 10.0;
    const CLOSE: f32 = 20.0;
    let radius = card_radius();
    let mut hits = Vec::new();
    let mut y = bottom - TOAST_H;
    for t in items {
        let (icon, color) = match t.kind {
            ToastKind::Done => (Icon::Check, theme.success),
            ToastKind::Error => (Icon::Alert, theme.error),
            ToastKind::Info => (Icon::Info, theme.accent),
            ToastKind::Phone => (Icon::Phone, theme.accent),
        };
        let action_w = t
            .action
            .map_or(0.0, |a| ui::small_button_width(engine, a) + GAP);
        let close_w = if t.sticky { CLOSE + GAP } else { 0.0 };
        // pad, disc, gap … text … action, ✕, pad
        let chrome = PAD + DISC + GAP + action_w + close_w + PAD;
        let text_w = engine.measure(t.text, SIZE, FONT_SANS, Weight::NORMAL);
        // +2: the elision measures a hair wider than the plain text
        let w = (chrome + text_w + 2.0).min(max_w.max(chrome + 40.0)).ceil();
        let x = (right - w).round();
        let y0 = y.round();
        layer.shadow(
            [x, y0 + 6.0],
            [w, TOAST_H],
            Color::BLACK.with_alpha(0.5),
            radius,
            16.0,
        );
        // every toast has the hairline edge: an error is carried by its
        // icon and text, never a coloured outline (DESIGN.md, Principles)
        layer.bordered(
            [x, y0],
            [w, TOAST_H],
            theme.surface,
            theme.border,
            radius,
            1.0,
        );
        let cy = y0 + TOAST_H / 2.0;
        let c = [x + PAD + DISC / 2.0, cy];
        layer.circle(c, DISC, color.with_alpha(0.15));
        icons::draw(layer, icon, c, 11.0, color);
        let tx = x + PAD + DISC + GAP;
        let room = w - chrome;
        let shown = elide(engine, t.text, SIZE, FONT_SANS, room);
        layer.text(
            text(engine, &shown, SIZE, FONT_SANS, Weight::NORMAL),
            tx,
            ui::text_top(y0, TOAST_H, SIZE),
            theme.text_bright,
        );
        let mut hit = ToastHit {
            id: t.id,
            rect: [x, y0, w, TOAST_H],
            action: None,
            close: None,
        };
        let mut ax = tx + room + GAP;
        if let Some(a) = t.action {
            let kind = if t.kind == ToastKind::Error {
                ButtonKind::QuietDestructive
            } else {
                ButtonKind::QuietAccent
            };
            let r = ui::small_button(
                layer,
                engine,
                theme,
                [ax, cy - ui::BUTTON_SM_H / 2.0],
                a,
                kind,
                ui::State::default(),
            );
            hit.action = Some(r);
            ax += action_w;
        }
        if t.sticky {
            let cr = [ax, cy - CLOSE / 2.0, CLOSE, CLOSE];
            icons::draw(
                layer,
                Icon::Close,
                [cr[0] + CLOSE / 2.0, cy],
                10.0,
                theme.text_dim,
            );
            hit.close = Some(cr);
        }
        hits.push(hit);
        y -= TOAST_H + 6.0;
    }
    hits
}

/// Contents of the confirm modal.
pub struct Dialog<'a> {
    pub title: &'a str,
    pub description: String,
    pub note: &'a str,
    /// Up to three are listed (running commands, pasted lines).
    pub lines: &'a [String],
    /// Shown for a blank entry in `lines`.
    pub empty_line: &'a str,
    pub confirm_label: &'a str,
    /// The dismiss button (Esc): "Cancel", or "Later" for an update.
    pub cancel_label: &'a str,
    /// The confirm button destroys something: red text instead of the accent
    /// fill, and no ⏎ (Enter does not press it).
    pub destructive: bool,
    /// `lines` are running processes: each row gets the program's badge
    /// (a coding agent's brand disc, else a terminal mark) and the agent's
    /// name, instead of plain code lines.
    pub processes: bool,
    /// The focus ring on [dismiss, confirm] (the keyboard moved there).
    pub rings: [bool; 2],
    /// A third button at the footer's left (Discard; ⌘⌫).
    pub extra_label: Option<&'a str>,
    /// The confirm button is shown but does nothing (Save while the text
    /// has errors).
    pub confirm_disabled: bool,
}

const ROW_PROCESS: f32 = 36.0;
const ROW_CODE: f32 = 20.0;
const FOOTER_H: f32 = 56.0;
/// The card's inner padding.
const PAD: f32 = 22.0;

fn modal_width(w: f32) -> f32 {
    460.0_f32.min((w - 32.0).max(160.0))
}

/// Width of a dialog's text in a window `w` wide.
pub fn inner_width(w: f32) -> f32 {
    modal_width(w) - 2.0 * PAD
}

/// Where a dialog's content goes ([`shell`]).
pub struct Shell {
    pub card: [f32; 4],
    /// Left edge of the content, and the title's top (the text under it
    /// starts 26 px lower).
    pub x: f32,
    pub top: f32,
    /// Top of the footer's buttons.
    pub foot: f32,
    /// What shows of the content, `[x, y, w, h]`, when the window is too
    /// short for all of it: the footer's buttons always stay in view.
    pub cut: Option<[f32; 4]>,
}

/// The title's band above what [`Shell::cut`] cuts.
const TITLE_H: f32 = 24.0;

/// Whether a footer's buttons fit side by side in `inner_w` with their key
/// hints; in a narrow window they go without.
pub fn hints_fit<'a>(
    engine: &mut TextEngine,
    buttons: impl IntoIterator<Item = &'a ui::Button<'a>>,
    inner_w: f32,
) -> bool {
    let widths = buttons
        .into_iter()
        .map(|b| ui::button_width(engine, b) + 8.0);
    widths.sum::<f32>() - 8.0 <= inner_w
}

/// Cut the text drawn from `first_text` on at the content's edge, and end
/// the clip of the shapes that the caller set to the same edge.
pub fn end_cut(layer: &mut Layer, cut: Option<[f32; 4]>, first_text: usize) {
    let Some([x, y, w, h]) = cut else { return };
    layer.set_clip(None);
    for t in &mut layer.texts[first_text..] {
        t.bounds = Some(TextBounds {
            left: x as i32,
            top: y as i32,
            right: (x + w) as i32,
            bottom: (y + h) as i32,
        });
    }
}

/// The dimmed window, the card with its title, and the footer bar (a
/// hairline, a slightly sunken strip). `body_h` counts the title (24 px).
pub fn shell(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    title: &str,
    [w, h]: [f32; 2],
    body_h: f32,
) -> Shell {
    layer.rect([0.0, 0.0], [w, h], Color::BLACK.with_alpha(0.45), 0.0);
    let modal_w = modal_width(w);
    let full_h = PAD + body_h + PAD + FOOTER_H;
    let modal_h = full_h.min((h - 16.0).max(PAD + TITLE_H + FOOTER_H));
    let x = ((w - modal_w) / 2.0).round();
    let y = ((h - modal_h) / 2.0).max(8.0).round();
    layer.shadow(
        [x, y + 16.0],
        [modal_w, modal_h],
        Color::BLACK.with_alpha(0.5),
        12.0,
        32.0,
    );
    layer.bordered(
        [x, y],
        [modal_w, modal_h],
        theme.surface,
        theme.border,
        12.0,
        1.0,
    );
    let title = elide(engine, title, 16.0, FONT_SANS, inner_width(w));
    layer.text(
        text(engine, &title, 16.0, FONT_SANS, Weight::SEMIBOLD),
        x + PAD,
        y + PAD,
        theme.text_bright,
    );
    let fy = y + modal_h - FOOTER_H;
    layer.set_clip(Some((
        [x + 1.0, y + 1.0, modal_w - 2.0, modal_h - 2.0],
        11.0,
    )));
    layer.rect([x, fy], [modal_w, FOOTER_H], theme.card(), 0.0);
    layer.set_clip(None);
    layer.hline(x + 1.0, fy, modal_w - 2.0, 1.0, theme.hairline());
    Shell {
        card: [x, y, modal_w, modal_h],
        x: x + PAD,
        top: y + PAD,
        foot: fy + (FOOTER_H - ui::BUTTON_H) / 2.0,
        cut: (full_h > modal_h).then(|| {
            let top = y + PAD + TITLE_H;
            [x + 1.0, top, modal_w - 2.0, (fy - top).max(0.0)]
        }),
    }
}

/// Confirmation modal (close with running processes, multiline paste,
/// revert, remote install, update): title and description, the affected lines in
/// an inset list, then a footer bar with Cancel (esc) and the confirm
/// button (⏎). Returns [cancel, confirm, extra button] hit rects (the extra
/// button's is empty without one).
pub fn render(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    dialog: &Dialog,
    w: f32,
    h: f32,
    scale: f32,
) -> [[f32; 4]; 3] {
    use rift_core::notifications::Agent;
    let commands = dialog.lines;
    let shown = commands.len().min(3);
    let more = commands.len() > shown;
    let inner_w = inner_width(w);
    let desc_lines = wrap(engine, &dialog.description, 13.0, inner_w);
    let note_lines = wrap(engine, dialog.note, 12.0, inner_w);
    let row_h = if dialog.processes {
        ROW_PROCESS
    } else {
        ROW_CODE
    };
    let list_h = if shown > 0 {
        let pad_y = if dialog.processes { 0.0 } else { 16.0 };
        pad_y + shown as f32 * row_h + if more { 26.0 } else { 0.0 }
    } else {
        0.0
    };
    let body_h = 24.0
        + desc_lines.len() as f32 * 19.0
        + if note_lines.is_empty() {
            0.0
        } else {
            4.0 + note_lines.len() as f32 * 17.0
        }
        + if list_h > 0.0 { 16.0 + list_h } else { 0.0 };
    let shell = shell(layer, engine, theme, dialog.title, [w, h], body_h);
    let card = shell.card;
    layer.set_clip(shell.cut.map(|r| (r, 0.0)));
    let first_text = layer.texts.len();

    // description, note
    let tx = shell.x;
    let mut ty = shell.top + 26.0;
    for line in &desc_lines {
        layer.text(
            text(engine, line, 13.0, FONT_SANS, Weight::NORMAL),
            tx,
            ty,
            theme.text_dim,
        );
        ty += 19.0;
    }
    if !note_lines.is_empty() {
        ty += 4.0;
        for line in &note_lines {
            layer.text(
                text(engine, line, 12.0, FONT_SANS, Weight::NORMAL),
                tx,
                ty,
                theme.text_dim,
            );
            ty += 17.0;
        }
    }

    // the affected lines, in an inset list
    if shown > 0 {
        ty += 16.0;
        let list = [tx, ty, inner_w, list_h];
        layer.bordered(
            [list[0], list[1]],
            [list[2], list[3]],
            theme.bg.with_alpha(0.6),
            theme.border,
            8.0,
            1.0,
        );
        let mut ry = ty + if dialog.processes { 0.0 } else { 8.0 };
        for (i, command) in commands.iter().take(shown).enumerate() {
            let label = if command.trim().is_empty() {
                dialog.empty_line
            } else {
                command.trim()
            };
            if dialog.processes {
                if i > 0 {
                    layer.hline(tx + 1.0, ry, inner_w - 2.0, 1.0, theme.hairline());
                }
                let cy = ry + ROW_PROCESS / 2.0;
                let ic = [tx + 12.0 + 10.0, cy];
                let agent = Agent::from_command(label);
                match agent {
                    Some(a) => {
                        super::notifications::agent_disc(layer, engine, a, ic, 20.0, scale, card)
                    }
                    None => {
                        layer.circle(ic, 20.0, lift(theme, 0.08));
                        icons::draw(layer, Icon::Terminal, ic, 12.0, theme.text_dim);
                    }
                }
                let name_w = agent.map_or(0.0, |a| {
                    let nw = engine.measure(a.name(), 12.0, FONT_SANS, Weight::NORMAL);
                    layer.text(
                        text(engine, a.name(), 12.0, FONT_SANS, Weight::NORMAL),
                        tx + inner_w - 12.0 - nw,
                        cy - 8.0,
                        theme.text_dim,
                    );
                    nw + 12.0
                });
                let cmd_x = tx + 42.0;
                let clipped = elide(
                    engine,
                    label,
                    12.5,
                    mono_family(),
                    inner_w - 42.0 - 12.0 - name_w,
                );
                layer.text(
                    text(engine, &clipped, 12.5, mono_family(), Weight::NORMAL),
                    cmd_x,
                    cy - 8.5,
                    theme.text_bright,
                );
            } else {
                let clipped = elide(engine, label, 12.0, mono_family(), inner_w - 24.0);
                layer.text(
                    text(engine, &clipped, 12.0, mono_family(), Weight::NORMAL),
                    tx + 12.0,
                    ry + 2.0,
                    theme.text_ui,
                );
            }
            ry += row_h;
        }
        if more {
            if dialog.processes {
                layer.hline(tx + 1.0, ry, inner_w - 2.0, 1.0, theme.hairline());
            }
            let more = format!("and {} more…", commands.len() - shown);
            layer.text(
                text(engine, &more, 12.0, FONT_SANS, Weight::NORMAL),
                tx + 12.0,
                ry + 5.0,
                theme.text_dim,
            );
        }
    }

    end_cut(layer, shell.cut, first_text);

    // the footer's buttons, on the right
    let by = shell.foot;
    // ⏎ and esc read Enter and Esc off macOS
    let platform = rift_core::keybindings::Platform::current();
    let enter_key = rift_core::keybindings::cap_for("⏎", platform);
    let esc_key = rift_core::keybindings::cap_for("esc", platform);
    let cancel_b = ui::Button::new(dialog.cancel_label, ButtonKind::Secondary).key(esc_key);
    let confirm_b = ui::Button::new(
        dialog.confirm_label,
        if dialog.destructive {
            ButtonKind::QuietDestructive
        } else {
            ButtonKind::Primary
        },
    );
    let confirm_b = if dialog.destructive {
        confirm_b
    } else {
        confirm_b.key(enter_key)
    };
    // the third button (Discard) goes at the footer's left
    let hint = &rift_core::keybindings::primary_hint("backspace");
    let extra_b =
        (dialog.extra_label).map(|label| ui::Button::new(label, ButtonKind::Secondary).key(hint));
    let all = [Some(&cancel_b), Some(&confirm_b), extra_b.as_ref()];
    let hints = hints_fit(engine, all.into_iter().flatten(), inner_w);
    let (cancel_b, confirm_b, extra_b) = if hints {
        (cancel_b, confirm_b, extra_b)
    } else {
        let bare = extra_b.map(ui::Button::without_key);
        (cancel_b.without_key(), confirm_b.without_key(), bare)
    };
    let confirm_w = ui::button_width(engine, &confirm_b);
    let cancel_w = ui::button_width(engine, &cancel_b);
    let confirm_x = tx + inner_w - confirm_w;
    let cancel_x = confirm_x - 8.0 - cancel_w;
    // keyboard focus: the shared 1 px accent ring
    let cancel = ui::button(
        layer,
        engine,
        theme,
        [cancel_x, by],
        &cancel_b,
        ui::State::default().focused(dialog.rings[0]),
    );
    let confirm = ui::button(
        layer,
        engine,
        theme,
        [confirm_x, by],
        &confirm_b,
        ui::State::default()
            .disabled(dialog.confirm_disabled)
            .focused(dialog.rings[1]),
    );

    let mut check = [0.0; 4];
    if let Some(extra) = extra_b {
        check = ui::button(layer, engine, theme, [tx, by], &extra, ui::State::default());
    }

    [cancel, confirm, check]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_buttons_stay_in_the_smallest_window() {
        let Some(mut engine) = crate::views::ai_limits::tests::engine() else {
            return;
        };
        let lines = vec!["cargo build".to_string(); 5];
        let [w, h] = [320.0, 200.0];
        for processes in [true, false] {
            let dialog = Dialog {
                title: "Save changes to config.toml?",
                description: "Your edits in the config.toml pane are not saved.".into(),
                note: "Discard drops them; Cancel keeps editing.",
                lines: &lines,
                empty_line: "",
                confirm_label: "Save",
                cancel_label: "Cancel",
                destructive: false,
                processes,
                rings: [false; 2],
                extra_label: Some("Discard"),
                confirm_disabled: false,
            };
            let mut layer = Layer::default();
            let theme = Theme::default();
            let [cancel, confirm, extra] =
                render(&mut layer, &mut engine, &theme, &dialog, w, h, 1.0);
            for r in [cancel, confirm, extra] {
                assert!(r[1] + r[3] <= h - 8.0, "{r:?} is under the window's edge");
                assert!(r[0] >= 16.0 && r[0] + r[2] <= w - 16.0, "{r:?}");
            }
            assert!(extra[0] + extra[2] <= cancel[0] && cancel[0] + cancel[2] <= confirm[0]);
        }
    }
}
