//! The dialogs of Settings › AI limits: which account to add, OpenCode's
//! key, the wait for a sign-in and why one failed. One card, the confirm
//! dialog's (`confirm::shell`), with what [`view`] says for each state.
//!
//! The key is a password: nothing here prints it, and it is drawn as dots.

use rift_core::Theme;
use rift_core::ai_limits::Provider;
use rift_renderer::glyphon::Weight;
use rift_renderer::{FONT_SANS, Layer, TextEngine};

use crate::ai_limits::{SignIn, Step};
use crate::views::components::{self as ui, Button, ButtonKind};
use crate::views::confirm;

/// What a control of the dialog does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Act {
    Cancel,
    /// Add the sign-in the tool has.
    Current(Provider),
    /// Sign in with another account, beside the tool's.
    New(Provider),
    /// OpenCode: go on to its key.
    EnterKey,
    /// The page that makes a key.
    GetKey,
    /// The key's field.
    Field,
    AddKey,
    ShowTab,
    OpenPage,
    Retry,
}

/// How the account is added: "Try again" does the same again.
#[derive(Clone, PartialEq)]
pub enum Attempt {
    Current(Provider),
    New(Provider),
    /// A new account's key, or the new key of the account `.0`.
    Key(Option<String>),
    /// Sign in again to the account `.0`.
    Again(String),
}

#[derive(Clone, PartialEq)]
pub enum Stage {
    Pick,
    /// OpenCode's key, for a new account or for the account `.0`.
    Key(Option<String>),
    /// An attempt runs or failed: `AiLimits::sign_in` says how it stands.
    SignIn,
}

pub struct AiDialog {
    pub stage: Stage,
    /// The control the keyboard stands on; none: ⏎ presses the main button.
    pub focus: Option<Act>,
    pub attempt: Option<Attempt>,
    /// The key as typed so far.
    pub key: String,
    /// ⌘A selected the whole key.
    pub key_selected: bool,
    pub scroll: Scroll,
}

/// The content's scroll in a window too short for all of it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Scroll {
    /// Logical px, ≥ 0.
    pub at: f32,
    /// Scroll the focused control into view with the next frame.
    pub reveal: bool,
}

impl AiDialog {
    pub fn new(stage: Stage) -> AiDialog {
        AiDialog {
            focus: matches!(stage, Stage::Key(_)).then_some(Act::Field),
            stage,
            attempt: None,
            key: String::new(),
            key_selected: false,
            // (the key's field shows first, also in a short window)
            scroll: Scroll {
                at: 0.0,
                reveal: true,
            },
        }
    }
}

/// A tool of "Add an account" and its buttons.
pub struct Choice {
    pub name: &'static str,
    pub how: &'static str,
    pub buttons: Vec<(&'static str, Act)>,
}

/// What a dialog shows.
pub struct View {
    pub title: String,
    pub text: String,
    pub choices: Vec<Choice>,
    /// The key's field: (characters typed, all of them selected).
    pub field: Option<(usize, bool)>,
    /// A button at the footer's left.
    pub extra: Option<(&'static str, Act)>,
    /// The main button (⏎) and whether it can be pressed.
    pub main: Option<(&'static str, Act, bool)>,
}

impl View {
    /// Every control in keyboard order.
    pub fn acts(&self) -> Vec<Act> {
        let mut out: Vec<Act> = self
            .choices
            .iter()
            .flat_map(|c| c.buttons.iter().map(|b| b.1))
            .collect();
        out.extend(self.field.map(|_| Act::Field));
        out.extend(self.extra.map(|b| b.1));
        out.push(Act::Cancel);
        out.extend(self.main.filter(|b| b.2).map(|b| b.1));
        out
    }

    /// The control's name for a screen reader.
    pub fn name(&self, act: Act) -> String {
        for c in &self.choices {
            if let Some((label, _)) = c.buttons.iter().find(|b| b.1 == act) {
                return format!("{}: {label}", c.name);
            }
        }
        let label = match act {
            Act::Field => FIELD,
            Act::Cancel => "Cancel",
            _ => (self.extra.filter(|b| b.1 == act).map(|b| b.0))
                .or(self.main.filter(|b| b.1 == act).map(|b| b.0))
                .unwrap_or_default(),
        };
        label.into()
    }
}

/// The name of the key's field.
pub const FIELD: &str = "API key";

fn choices() -> Vec<Choice> {
    let two = |p| {
        vec![
            ("Use current sign-in", Act::Current(p)),
            ("Sign in…", Act::New(p)),
        ]
    };
    let one = |p: Provider, how, buttons| Choice {
        name: p.name(),
        how,
        buttons,
    };
    use Provider::*;
    vec![
        one(Claude, "Through Claude Code", two(Claude)),
        one(ChatGpt, "Through Codex", two(ChatGpt)),
        one(OpenCode, "With an API key", vec![("Add…", Act::EnterKey)]),
        one(
            Antigravity,
            "Uses the sign-in of its command-line tool",
            vec![("Add", Act::Current(Antigravity))],
        ),
    ]
}

/// The name a sign-in goes by: Claude's is the one of Claude Code.
fn signs_in_to(p: Provider) -> &'static str {
    match p {
        Provider::Claude => p.tool(),
        p => p.name(),
    }
}

/// What the dialog shows; `None` when its attempt is over.
pub fn view(d: &AiDialog, sign_in: Option<&SignIn>) -> Option<View> {
    let plain = |title: String, text: String| View {
        title,
        text,
        choices: Vec::new(),
        field: None,
        extra: None,
        main: None,
    };
    Some(match &d.stage {
        Stage::Pick => View {
            choices: choices(),
            ..plain("Add an account".into(), String::new())
        },
        Stage::Key(again) => View {
            field: Some((d.key.chars().count(), d.key_selected)),
            extra: Some(("Get a key", Act::GetKey)),
            main: Some((
                if again.is_some() { "Save" } else { "Add" },
                Act::AddKey,
                !d.key.trim().is_empty(),
            )),
            ..plain(
                match again {
                    Some(_) => "New key for OpenCode".into(),
                    None => "Add OpenCode".into(),
                },
                "Rift keeps the key on this computer and uses it only to read your limits.".into(),
            )
        },
        Stage::SignIn => {
            let s = sign_in?;
            let title = match &d.attempt {
                Some(Attempt::New(_) | Attempt::Again(_)) => {
                    format!("Sign in to {}", signs_in_to(s.provider))
                }
                _ => format!("Add {}", s.provider.name()),
            };
            match &s.step {
                Step::Checking => plain(title, format!("Asking {}…", s.provider.tool())),
                Step::Tab(_) => View {
                    main: Some(("Show tab", Act::ShowTab, true)),
                    ..plain(
                        title,
                        format!(
                            "{} is open in a new tab. Sign in there with the account to {}; \
                             your current sign-in stays as it is. This closes by itself.",
                            s.provider.tool(),
                            match &d.attempt {
                                Some(Attempt::Again(_)) => "show",
                                _ => "add",
                            }
                        ),
                    )
                },
                Step::Browser(_) => View {
                    main: Some(("Open the page again", Act::OpenPage, true)),
                    ..plain(
                        title,
                        "The page is open in your browser. This closes by itself.".into(),
                    )
                },
                Step::Failed { title, text } => View {
                    main: Some(("Try again", Act::Retry, true)),
                    ..plain(title.clone(), text.clone())
                },
                Step::Done(_) => return None,
            }
        }
    })
}

/// Click targets of the last frame.
#[derive(Default, Clone)]
pub struct Hits {
    pub card: [f32; 4],
    pub acts: Vec<([f32; 4], Act)>,
}

const CHOICE_H: f32 = 52.0;
/// The buttons under the tool's name, where both do not fit in one line.
const STACK_H: f32 = ui::BUTTON_H + 8.0;

#[allow(clippy::too_many_arguments)]
pub fn render(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    view: &View,
    focus: Option<Act>,
    scroll: &mut Scroll,
    size: [f32; 2],
    mouse: (f32, f32),
    blink_on: bool,
) -> Hits {
    let inner_w = confirm::inner_width(size[0]);
    let text = ui::wrap_words(engine, &view.text, ui::UI_MD, inner_w);
    let text = if view.text.is_empty() {
        Vec::new()
    } else {
        text
    };
    let stacked: Vec<bool> = (view.choices.iter())
        .map(|c| {
            let name = engine.measure(c.name, ui::UI_MD, FONT_SANS, Weight::MEDIUM);
            let buttons = c.buttons.iter().map(|(label, _)| {
                8.0 + ui::button_width(engine, &Button::new(label, ButtonKind::Secondary))
            });
            name + buttons.sum::<f32>() > inner_w
        })
        .collect();
    let row_h = |i: usize| CHOICE_H + if stacked[i] { STACK_H } else { 0.0 };
    let body_h = 24.0
        + text.len() as f32 * 19.0
        + if view.choices.is_empty() {
            0.0
        } else {
            4.0 + (0..stacked.len()).map(row_h).sum::<f32>()
        }
        + view.field.map_or(0.0, |_| 14.0 + 18.0 + 4.0 + ui::INPUT_H);
    let s = confirm::shell(layer, engine, theme, &view.title, size, body_h);
    let mut hits = Hits {
        card: s.card,
        acts: Vec::new(),
    };
    let on = |act: Act| focus == Some(act);
    // what does not fit scrolls between the title and the footer
    let hidden = s.cut.map_or(0.0, |c| s.top + body_h + 8.0 - c[1] - c[3]);
    let content = s.top + 26.0;
    if std::mem::take(&mut scroll.reveal)
        && let Some(c) = s.cut
    {
        let rows = view.choices.iter().enumerate();
        let mut top = content + 2.0;
        for (i, choice) in rows {
            if choice.buttons.iter().any(|b| focus == Some(b.1)) {
                // (a row taller than the view shows its foot, the buttons)
                let foot = top + row_h(i) - c[1] - c[3];
                scroll.at = scroll.at.min(top - c[1]).max(foot);
            }
            top += row_h(i);
        }
        if focus == Some(Act::Field) {
            scroll.at = hidden;
        }
    }
    scroll.at = scroll.at.clamp(0.0, hidden.max(0.0));
    let seen = |r: [f32; 4]| {
        let Some(c) = s.cut else { return Some(r) };
        let (top, bottom) = (r[1].max(c[1]), (r[1] + r[3]).min(c[1] + c[3]));
        (bottom > top).then_some([r[0], top, r[2], bottom - top])
    };
    let over = |r| seen(r).is_some_and(|r| ui::State::at(r, Some(mouse)).hover);
    layer.set_clip(s.cut.map(|r| (r, 0.0)));
    let first_text = layer.texts.len();
    let mut ty = content - scroll.at;
    for line in &text {
        layer.text(
            ui::sans(engine, line, ui::UI_MD, Weight::NORMAL),
            s.x,
            ty,
            theme.text_dim,
        );
        ty += 19.0;
    }
    if !view.choices.is_empty() {
        ty += 2.0;
    }
    let last = view.choices.len().saturating_sub(1);
    for (i, c) in view.choices.iter().enumerate() {
        let mut bx = s.x + inner_w;
        let by = ty + (CHOICE_H - ui::BUTTON_H) / 2.0 + if stacked[i] { STACK_H } else { 0.0 };
        // the last button is the rightmost
        for (label, act) in c.buttons.iter().rev() {
            let b = Button::new(label, ButtonKind::Secondary);
            let bw = ui::button_width(engine, &b);
            bx -= bw;
            let st = ui::State::hovered(over([bx, by, bw, ui::BUTTON_H])).focused(on(*act));
            let r = ui::button(layer, engine, theme, [bx, by], &b, st);
            hits.acts.extend(seen(r).map(|r| (r, *act)));
            bx -= 8.0;
        }
        layer.text(
            ui::sans(engine, c.name, ui::UI_MD, Weight::MEDIUM),
            s.x,
            ty + 9.0,
            theme.text_bright,
        );
        let bx = if stacked[i] { s.x + inner_w } else { bx };
        let how = super::palette::elide_to(engine, c.how, ui::UI_SM, FONT_SANS, bx - s.x);
        layer.text(
            ui::sans(engine, &how, ui::UI_SM, Weight::NORMAL),
            s.x,
            ty + 28.0,
            theme.text_dim,
        );
        ty += row_h(i);
        if i < last {
            layer.hline(s.x, ty - 1.0, inner_w, 1.0, theme.hairline());
        }
    }
    if let Some((typed, selected)) = view.field {
        ty += 14.0;
        layer.text(
            ui::sans(engine, FIELD, ui::UI_SM, Weight::NORMAL),
            s.x,
            ty,
            theme.text_dim,
        );
        ty += 18.0 + 4.0;
        let r = [s.x, ty, inner_w, ui::INPUT_H];
        let st = ui::State::hovered(over(r)).focused(on(Act::Field));
        ui::input(layer, engine, theme, r, st, None);
        // dots, as many as fit: the caret is at their end
        let dot = engine.measure("•", ui::UI_MD, FONT_SANS, Weight::NORMAL);
        let fits = ((r[2] - 24.0) / dot.max(1.0)) as usize;
        let dots = "•".repeat(typed.min(fits));
        let w = engine.measure(&dots, ui::UI_MD, FONT_SANS, Weight::NORMAL);
        let tx = r[0] + 10.0;
        if selected && typed > 0 {
            layer.rect(
                [tx - 1.0, r[1] + 7.0],
                [w + 2.0, 18.0],
                theme.selection,
                2.0,
            );
        }
        if typed > 0 {
            layer.text(
                ui::sans(engine, &dots, ui::UI_MD, Weight::NORMAL),
                tx,
                ui::text_top(r[1], r[3], ui::UI_MD),
                theme.text_bright,
            );
        }
        if on(Act::Field) && blink_on {
            layer.rect([tx + w, r[1] + 8.0], [1.5, 16.0], theme.accent, 0.0);
        }
        hits.acts.extend(seen(r).map(|r| (r, Act::Field)));
    }
    confirm::end_cut(layer, s.cut, first_text);
    if let Some(c) = s.cut
        && hidden > 0.0
    {
        let thumb = (c[3] * c[3] / (c[3] + hidden)).max(24.0).min(c[3]);
        let y = c[1] + (c[3] - thumb) * (scroll.at / hidden);
        let x = c[0] + c[2] - 6.0;
        layer.rect([x, y], [3.0, thumb], theme.text_muted.with_alpha(0.5), 1.5);
    }

    // the footer: Cancel (esc) and the main button (⏎) at the right, as in
    // every confirm dialog
    let platform = rift_core::keybindings::Platform::current();
    let esc = rift_core::keybindings::cap_for("esc", platform);
    let enter = rift_core::keybindings::cap_for("⏎", platform);
    let cancel = Button::new("Cancel", ButtonKind::Secondary).key(esc);
    let main = view.main.map(|(label, act, ready)| {
        let b = Button::new(label, ButtonKind::Primary).key(enter);
        (b, act, ready)
    });
    let extra = view
        .extra
        .map(|(label, act)| (Button::new(label, ButtonKind::Secondary), act));
    let all = [
        Some(&cancel),
        main.as_ref().map(|m| &m.0),
        extra.as_ref().map(|e| &e.0),
    ];
    let hints = confirm::hints_fit(engine, all.into_iter().flatten(), inner_w);
    let mut bx = s.x + inner_w;
    let mut foot = |layer: &mut Layer, bx: &mut f32, b: Button, act: Act, off: bool, ring: bool| {
        let b = if hints { b } else { b.without_key() };
        let bw = ui::button_width(engine, &b);
        *bx -= bw;
        let r = [*bx, s.foot, bw, ui::BUTTON_H];
        let st = ui::State::at(r, Some(mouse)).disabled(off).focused(ring);
        let r = ui::button(layer, engine, theme, [r[0], r[1]], &b, st);
        if !off {
            hits.acts.push((r, act));
        }
        *bx -= 8.0;
    };
    if let Some((b, act, ready)) = main {
        // (⏎ presses it from the key's field too)
        let ring = on(act) || focus.is_none();
        foot(layer, &mut bx, b, act, !ready, ring);
    }
    foot(layer, &mut bx, cancel, Act::Cancel, false, on(Act::Cancel));
    if let Some((b, act)) = extra {
        foot(layer, &mut bx, b, act, false, on(act));
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_tool_offers_its_ways_and_the_keyboard_reaches_them() {
        let v = view(&AiDialog::new(Stage::Pick), None).unwrap();
        use Provider::*;
        assert_eq!(
            v.acts(),
            [
                Act::Current(Claude),
                Act::New(Claude),
                Act::Current(ChatGpt),
                Act::New(ChatGpt),
                Act::EnterKey,
                Act::Current(Antigravity),
                Act::Cancel
            ]
        );
        assert_eq!(v.name(Act::New(ChatGpt)), "ChatGPT: Sign in…");
    }

    #[test]
    fn a_key_can_be_added_once_something_is_typed() {
        let mut d = AiDialog::new(Stage::Key(None));
        assert_eq!(d.focus, Some(Act::Field));
        let v = view(&d, None).unwrap();
        assert_eq!(v.acts(), [Act::Field, Act::GetKey, Act::Cancel]);
        d.key = "  ".into();
        assert!(!view(&d, None).unwrap().acts().contains(&Act::AddKey));
        d.key = "sk-1".into();
        assert_eq!(
            view(&d, None).unwrap().acts(),
            [Act::Field, Act::GetKey, Act::Cancel, Act::AddKey]
        );
    }

    #[test]
    fn a_sign_in_shows_where_it_stands() {
        let mut d = AiDialog::new(Stage::SignIn);
        d.attempt = Some(Attempt::New(Provider::ChatGpt));
        let at = |step| SignIn {
            provider: Provider::ChatGpt,
            step,
        };
        let v = view(&d, Some(&at(Step::Browser("https://example.com/1".into())))).unwrap();
        assert_eq!(v.title, "Sign in to ChatGPT");
        assert!(!v.text.contains("example.com"));
        assert_eq!(v.main.unwrap().1, Act::OpenPage);
        let failed = Step::Failed {
            title: "Could not sign in to ChatGPT".into(),
            text: "The port is busy.".into(),
        };
        let v = view(&d, Some(&at(failed))).unwrap();
        assert_eq!(v.title, "Could not sign in to ChatGPT");
        assert_eq!(v.main.unwrap().1, Act::Retry);
        assert!(view(&d, Some(&at(Step::Done("a1".into())))).is_none());
        assert!(view(&d, None).is_none());
    }

    #[test]
    fn every_control_can_be_reached_in_a_small_window() {
        let Some(mut engine) = crate::views::ai_limits::tests::engine() else {
            return;
        };
        let theme = Theme::default();
        for size in [
            [320.0, 200.0],
            [360.0, 260.0],
            [1000.0, 260.0],
            [1000.0, 700.0],
        ] {
            for stage in [Stage::Pick, Stage::Key(None)] {
                let mut d = AiDialog::new(stage);
                d.key = "sk-1".into();
                let v = view(&d, None).unwrap();
                for act in v.acts() {
                    d.scroll.reveal = true;
                    let mut layer = Layer::default();
                    let hits = render(
                        &mut layer,
                        &mut engine,
                        &theme,
                        &v,
                        Some(act),
                        &mut d.scroll,
                        size,
                        (0.0, 0.0),
                        true,
                    );
                    let [cx, cy, cw, ch] = hits.card;
                    assert!(cy >= 8.0 && cy + ch <= size[1] - 7.0, "{size:?}");
                    let at = hits.acts.iter().find(|(_, a)| *a == act);
                    let r = at.unwrap_or_else(|| panic!("{act:?} hidden in {size:?}")).0;
                    assert!(r[3] >= ui::BUTTON_H, "{act:?} cut in {size:?}: {r:?}");
                    for (i, (a, _)) in hits.acts.iter().enumerate() {
                        assert!(a[0] >= cx && a[0] + a[2] <= cx + cw, "{size:?}: {a:?}");
                        for (b, _) in &hits.acts[i + 1..] {
                            let apart = a[0] + a[2] <= b[0]
                                || b[0] + b[2] <= a[0]
                                || a[1] + a[3] <= b[1]
                                || b[1] + b[3] <= a[1];
                            assert!(apart, "{size:?}: {a:?} over {b:?}");
                        }
                    }
                }
            }
        }
    }
}
