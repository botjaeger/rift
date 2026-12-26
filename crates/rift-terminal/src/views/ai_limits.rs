//! The AI limits popover: every account with its limits, dropped from the
//! toolbar's gauge as the notifications drop from the inbox. What the
//! numbers mean and each text come from `rift_core::ai_limits`; this file
//! only places them.
//!
//! One row for a limit: its name, a bar filled with the used part, a mark
//! where even use would be, the percentage and the reset. An account whose
//! sign-in expired says so instead of its old limits, with "Sign in again".

use std::time::{Duration, Instant};

use rift_core::ai_limits::{Problem, Provider, Texts, Window, age_text};
use rift_core::{Color, Theme};
use rift_renderer::glyphon::{TextBounds, Weight};
use rift_renderer::{FONT_SANS, Layer, TextEngine};

use crate::ai_limits::Entry;
use crate::views::components::{self as ui, Button, ButtonKind};
use crate::views::icons::Icon;
use crate::views::palette::elide_to;

const CARD_W: f32 = 420.0;
const HEADER_H: f32 = 46.0;
/// The list scrolls beyond this height (the header not counted).
const LIST_MAX_H: f32 = 410.0;
const PAD_X: f32 = 16.0;
const PAD_TOP: f32 = 4.0;
const PAD_BOTTOM: f32 = 10.0;
const ACCOUNT_PAD_TOP: f32 = 8.0;
const ACCOUNT_PAD_BOTTOM: f32 = 2.0;
const ROW_LINE_H: f32 = 24.0;
const COL_GAP: f32 = 10.0;
/// The limit's name takes what the longest one in the panel needs, in here.
const NAME_W: (f32, f32) = (42.0, 110.0);
const PERCENT_W: f32 = 62.0;
const RESET_W: f32 = 132.0;
/// A bar shorter than this gives the reset time's column its spare room.
const BAR_MIN_W: f32 = 60.0;
/// A bar shorter than this says nothing: it is left out.
const BAR_USE_W: f32 = 16.0;
const BAR_H: f32 = 4.0;
const RUNS_OUT_H: f32 = 20.0;
/// A sentence instead of limits, and with a button beside it.
const TEXT_LINE_H: f32 = 18.0;
pub const EMPTY_TEXT: &str = "Add an account to see how much of its plan is used.";
pub const ADD_LABEL: &str = "Add account…";

/// What a control of the panel does.
#[derive(Debug, Clone, PartialEq)]
pub enum Press {
    Close,
    /// Settings › AI limits.
    Manage,
    Add,
    /// Sign in again to this account.
    Again(String),
}

impl Press {
    /// The control's name; `entries` name the account of a "Sign in again".
    pub fn label(&self, entries: &[Entry]) -> String {
        match self {
            Press::Close => "Close".into(),
            Press::Manage => "Manage accounts".into(),
            Press::Add => ADD_LABEL.into(),
            Press::Again(id) => match entries.iter().find(|e| e.account.id == *id) {
                Some(e) => {
                    format!("{}, {}", again_label(e.account.provider), e.account.label())
                }
                None => "Sign in again".into(),
            },
        }
    }
}

/// Every control in keyboard order, the ones scrolled out of view too.
pub fn presses(entries: &[Entry]) -> Vec<Press> {
    let mut out = vec![if entries.is_empty() {
        Press::Add
    } else {
        Press::Manage
    }];
    out.extend(
        entries
            .iter()
            .filter(|e| expired(e))
            .map(|e| Press::Again(e.account.id.clone())),
    );
    out.push(Press::Close);
    out
}

/// Only a new sign-in brings this account's limits back.
fn expired(e: &Entry) -> bool {
    e.reading.problem == Some(Problem::SignIn)
}

/// "Sign in again", or a new key for an account that has one.
pub fn again_label(provider: Provider) -> &'static str {
    match provider {
        Provider::OpenCode => "Change key",
        _ => "Sign in again",
    }
}

/// One account as a screen reader says it.
pub fn spoken(e: &Entry, texts: &Texts, now: u64) -> String {
    let mut parts = vec![e.account.label()];
    if !expired(e) {
        for w in &e.reading.windows {
            let mut s = format!("{} {}", w.name, texts.percent(w, now));
            for extra in [Some(texts.reset(w, now)), texts.runs_out(w, now)] {
                if let Some(x) = extra.filter(|x| !x.is_empty()) {
                    s.push_str(&format!(", {x}"));
                }
            }
            parts.push(s);
        }
    }
    // (the joint below brings the full stop)
    parts.extend(e.sentence().map(|s| s.trim_end_matches('.').to_string()));
    if e.reading.at > 0 {
        parts.push(age_text(e.reading.at, now));
    }
    parts.join(". ")
}

/// Seconds until a text of the panel changes: an age, a time left.
fn next_change(entries: &[Entry], now: u64) -> u64 {
    let ages = entries
        .iter()
        .filter(|e| e.reading.at > 0)
        .map(|e| 60 - now.saturating_sub(e.reading.at) % 60);
    let resets = entries
        .iter()
        .flat_map(|e| &e.reading.windows)
        .filter_map(|w| w.resets_at?.checked_sub(now))
        .filter(|left| *left > 0)
        .map(|left| left % 60 + 1);
    ages.chain(resets).min().unwrap_or(60).clamp(1, 60)
}

#[derive(Default)]
pub struct AiPanel {
    pub open: bool,
    /// Vertical scroll of the list (logical px, ≥ 0).
    pub scroll: f32,
    pub content_h: f32,
    pub view_h: f32,
    /// The control the keyboard stands on.
    pub focus: Option<Press>,
    /// Scroll the focused control into view with the next frame.
    reveal: bool,
    /// When a text in it changes: the next repaint.
    pub redraw_at: Option<Instant>,
}

impl AiPanel {
    pub fn open(&mut self) {
        *self = AiPanel {
            open: true,
            ..AiPanel::default()
        };
    }

    pub fn close(&mut self) {
        self.open = false;
        self.focus = None;
        self.redraw_at = None;
    }

    /// Scroll by `px` (> 0 = down), clamped to the content.
    pub fn scroll_by(&mut self, px: f32) {
        let max = (self.content_h - self.view_h).max(0.0);
        self.scroll = (self.scroll + px).clamp(0.0, max);
    }

    /// Tab / ⇧Tab: the next control of `all`, around the ends.
    pub fn move_focus(&mut self, all: &[Press], back: bool) {
        let n = all.len();
        let at = self
            .focus
            .as_ref()
            .and_then(|f| all.iter().position(|p| p == f));
        let next = match (at, back) {
            (None, false) => 0,
            (None, true) => n - 1,
            (Some(i), false) => (i + 1) % n,
            (Some(i), true) => (i + n - 1) % n,
        };
        self.focus = all.get(next).cloned();
        self.reveal = true;
    }
}

/// Click targets of the last frame.
#[derive(Default, Clone)]
pub struct AiHits {
    pub card: [f32; 4],
    pub presses: Vec<([f32; 4], Press)>,
    /// (rect, account id) of the accounts in view.
    pub accounts: Vec<([f32; 4], String)>,
}

/// Sizes that every row shares.
struct Columns {
    name: f32,
    bar: f32,
    percent: f32,
    reset: f32,
}

fn columns(
    engine: &mut TextEngine,
    entries: &[Entry],
    texts: &Texts,
    now: u64,
    inner: f32,
) -> Columns {
    let mut widest = [0.0f32; 3];
    for w in entries
        .iter()
        .filter(|e| !expired(e))
        .flat_map(|e| &e.reading.windows)
    {
        let cells = [w.name.clone(), texts.percent(w, now), texts.reset(w, now)];
        for (max, text) in widest.iter_mut().zip(&cells) {
            *max = max.max(ui::tnum_width(engine, text, ui::UI_MD, Weight::NORMAL));
        }
    }
    let name = widest[0].ceil().clamp(NAME_W.0, NAME_W.1);
    let percent = widest[1].ceil().max(PERCENT_W);
    let mut name = name;
    let bar = |reset: f32| inner - name - percent - reset - 3.0 * COL_GAP;
    let mut reset = widest[2].ceil().max(RESET_W);
    if bar(reset) < BAR_MIN_W {
        reset = widest[2].ceil();
    }
    let mut bar = bar(reset);
    if bar < BAR_USE_W {
        // too narrow for a bar: the name takes its room, or gives some up
        bar = 0.0;
        name = (inner - percent - reset - 2.0 * COL_GAP).max(0.0);
    }
    Columns {
        name,
        bar,
        percent,
        reset,
    }
}

fn account_h(e: &Entry, texts: &Texts, now: u64, text_lines: usize) -> f32 {
    let mut h = ACCOUNT_PAD_TOP + ROW_LINE_H + ACCOUNT_PAD_BOTTOM;
    if !expired(e) {
        for w in &e.reading.windows {
            h += ROW_LINE_H;
            if texts.runs_out(w, now).is_some() {
                h += RUNS_OUT_H;
            }
        }
    }
    h + sentence_h(e, text_lines)
}

/// Height of the sentence and the button beside it, with 2 px above and
/// 6 px below.
fn sentence_h(e: &Entry, lines: usize) -> f32 {
    if lines == 0 {
        return 0.0;
    }
    let text = lines as f32 * TEXT_LINE_H;
    8.0 + if expired(e) {
        text.max(ui::BUTTON_H)
    } else {
        text
    }
}

/// `name` in `max` px: a long one keeps its last word, which tells the
/// limits of one group apart ("Claude and… 5-hour").
fn short_name(engine: &mut TextEngine, name: &str, max: f32) -> String {
    let mut width = |s: &str| engine.measure(s, ui::UI_MD, FONT_SANS, Weight::NORMAL);
    match name.rsplit_once(' ') {
        Some((group, last)) if width(name) > max => {
            let last = format!(" {last}");
            let room = max - width(&last);
            let group = elide_to(engine, group, ui::UI_MD, FONT_SANS, room);
            elide_to(engine, &(group + &last), ui::UI_MD, FONT_SANS, max)
        }
        _ => elide_to(engine, name, ui::UI_MD, FONT_SANS, max),
    }
}

/// One limit at `(x, y)`; returns its height.
#[allow(clippy::too_many_arguments)]
fn limit_row(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    w: &Window,
    texts: &Texts,
    now: u64,
    cols: &Columns,
    [x, y]: [f32; 2],
) -> f32 {
    let near = w.near(now);
    let warm = ui::status_text(theme.warning, theme.surface);
    let mut cell = |layer: &mut Layer, text: &str, left: f32, width: f32, right: bool, ink| {
        let tw = ui::tnum_width(engine, text, ui::UI_MD, Weight::NORMAL);
        let left = if right { left + width - tw } else { left };
        layer.text(
            ui::tnum(engine, text, ui::UI_MD, Weight::NORMAL),
            left,
            ui::text_top(y, ROW_LINE_H, ui::UI_MD),
            ink,
        );
    };
    let bar_x = x + cols.name + COL_GAP;
    let percent_x = bar_x
        + if cols.bar > 0.0 {
            cols.bar + COL_GAP
        } else {
            0.0
        };
    let reset_x = percent_x + cols.percent + COL_GAP;
    cell(
        layer,
        &texts.percent(w, now),
        percent_x,
        cols.percent,
        true,
        if near { warm } else { theme.text_ui },
    );
    cell(
        layer,
        &texts.reset(w, now),
        reset_x,
        cols.reset,
        true,
        theme.text_dim,
    );
    let name = short_name(engine, &w.name, cols.name + 0.5);
    layer.text(
        ui::tnum(engine, &name, ui::UI_MD, Weight::NORMAL),
        x,
        ui::text_top(y, ROW_LINE_H, ui::UI_MD),
        theme.text_dim,
    );
    if cols.bar > 0.0 {
        let by = (y + (ROW_LINE_H - BAR_H) / 2.0).round();
        let r = BAR_H / 2.0;
        layer.rect([bar_x, by], [cols.bar, BAR_H], ui::lift(theme, 0.08), r);
        let used = cols.bar * (w.used_at(now) / 100.0) as f32;
        if used > 0.0 {
            let fill = if near { theme.warning } else { theme.text_ui };
            // never thinner than its round ends
            layer.rect([bar_x, by], [used.max(BAR_H), BAR_H], fill, r);
        }
        if let Some(p) = texts.pace(w, now) {
            let px = bar_x + cols.bar * p as f32 - 1.0;
            layer.rect(
                [px.round(), by - 4.0],
                [2.0, BAR_H + 8.0],
                theme.text_muted,
                1.0,
            );
        }
    }
    let Some(out) = texts.runs_out(w, now) else {
        return ROW_LINE_H;
    };
    let out_w = ui::tnum_width(engine, &out, ui::UI_SM, Weight::NORMAL);
    let line = ui::tnum(engine, &out, ui::UI_SM, Weight::NORMAL);
    layer.text(
        line,
        // under the bar, or as far left as its end needs
        bar_x.min(reset_x + cols.reset - out_w).max(x),
        ui::text_top(y + ROW_LINE_H, 16.0, ui::UI_SM),
        warm,
    );
    ROW_LINE_H + RUNS_OUT_H
}

/// What the panel shows: the accounts, how they are written, and when.
pub struct Shown<'a> {
    pub entries: &'a [Entry],
    pub texts: Texts,
    pub now: u64,
}

/// Draw the panel with its right edge at `anchor_right` and its top at
/// `top`, kept inside the `[w, h]` window.
#[allow(clippy::too_many_arguments)]
pub fn render(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    state: &mut AiPanel,
    shown: &Shown,
    anchor_right: f32,
    top: f32,
    [w, h]: [f32; 2],
    mouse: (f32, f32),
) -> AiHits {
    let &Shown {
        entries,
        ref texts,
        now,
    } = shown;
    state.redraw_at = Some(Instant::now() + Duration::from_secs(next_change(entries, now)));
    let card_w = CARD_W.min(w - 16.0);
    let x = (anchor_right - card_w)
        .clamp(8.0, (w - card_w - 8.0).max(8.0))
        .round();
    let y = top.round();
    let inner = card_w - 2.0 * PAD_X;
    let cols = columns(engine, entries, texts, now, inner);

    // each account's sentence, wrapped beside its button
    let mut lines: Vec<Vec<String>> = Vec::with_capacity(entries.len());
    for e in entries {
        let room = if expired(e) {
            let b = Button::new(again_label(e.account.provider), ButtonKind::Secondary);
            inner - ui::button_width(engine, &b) - 16.0
        } else {
            inner
        };
        lines.push(match e.sentence() {
            Some(s) => ui::wrap_words(engine, &s, ui::UI_MD, room),
            None => Vec::new(),
        });
    }
    let heights: Vec<f32> = entries
        .iter()
        .zip(&lines)
        .map(|(e, l)| account_h(e, texts, now, l.len()))
        .collect();
    let empty = ui::wrap_words(engine, EMPTY_TEXT, ui::UI_MD, inner);
    let content_h = PAD_TOP
        + PAD_BOTTOM
        + if entries.is_empty() {
            12.0 + empty.len() as f32 * TEXT_LINE_H + 12.0 + ui::BUTTON_H + 6.0
        } else {
            heights.iter().sum::<f32>()
        };
    let room = (h - y - 12.0 - HEADER_H - 1.0).max(80.0);
    let view_h = content_h.min(LIST_MAX_H).min(room);
    let card = [x, y, card_w, HEADER_H + view_h + 1.0];
    let list_top = y + HEADER_H;
    state.content_h = content_h;
    state.view_h = view_h;
    if std::mem::take(&mut state.reveal)
        && let Some(Press::Again(id)) = &state.focus
        && let Some(i) = entries.iter().position(|e| e.account.id == *id)
    {
        let from = PAD_TOP + heights[..i].iter().sum::<f32>();
        let to = from + heights[i];
        state.scroll = state.scroll.clamp((to - view_h).min(from), from);
    }
    state.scroll = state.scroll.clamp(0.0, (content_h - view_h).max(0.0));

    layer.shadow(
        [x, y + 8.0],
        [card[2], card[3]],
        Color::BLACK.with_alpha(0.55),
        8.0,
        18.0,
    );
    layer.bordered(
        [x, y],
        [card[2], card[3]],
        theme.surface,
        theme.border,
        8.0,
        1.0,
    );

    // ── header: title, "Manage accounts", ✕ ──
    layer.text(
        ui::sans(engine, "AI limits", ui::UI_MD, Weight::SEMIBOLD),
        x + PAD_X,
        ui::text_top(y + 12.0, 24.0, ui::UI_MD),
        theme.text_bright,
    );
    let on = |p: &Press| state.focus.as_ref() == Some(p);
    let close = [x + card_w - 12.0 - 24.0, y + 12.0, 24.0, 24.0];
    ui::icon_button(
        layer,
        theme,
        [close[0] + 12.0, close[1] + 12.0],
        Icon::Close,
        11.0,
        ui::State::at(close, Some(mouse)).focused(on(&Press::Close)),
    );
    let mut presses = vec![(close, Press::Close)];
    if !entries.is_empty() {
        let text = "Manage accounts";
        let tw = engine.measure(text, ui::UI_XS, FONT_SANS, Weight::NORMAL);
        let r = [close[0] - 8.0 - tw, y + 12.0, tw, 24.0];
        let hover = ui::State::at(r, Some(mouse)).hover;
        layer.text(
            ui::sans(engine, text, ui::UI_XS, Weight::NORMAL),
            r[0],
            ui::text_top(r[1], 24.0, ui::UI_XS),
            if hover { theme.text_ui } else { theme.text_dim },
        );
        if on(&Press::Manage) {
            ui::focus_ring(layer, theme, [r[0] - 2.0, r[1] + 2.0, tw + 4.0, 20.0]);
        }
        presses.push((r, Press::Manage));
    }
    layer.hline(x + 1.0, list_top - 1.0, card_w - 2.0, 1.0, theme.hairline());

    // ── the list, cut at the card's edge ──
    let view = [x + 1.0, list_top, card_w - 2.0, view_h];
    layer.set_clip(Some((view, 7.0)));
    let first_text = layer.texts.len();
    let mut accounts = Vec::new();
    let tx = x + PAD_X;
    let in_view = |r: [f32; 4]| {
        let top = r[1].max(list_top);
        let bottom = (r[1] + r[3]).min(list_top + view_h);
        (bottom > top).then_some([r[0], top, r[2], bottom - top])
    };
    if entries.is_empty() {
        let mut ty = list_top + PAD_TOP + 12.0 - state.scroll;
        for l in &empty {
            layer.text(
                ui::sans(engine, l, ui::UI_MD, Weight::NORMAL),
                tx,
                ui::text_top(ty, TEXT_LINE_H, ui::UI_MD),
                theme.text_dim,
            );
            ty += TEXT_LINE_H;
        }
        let b = Button::new(ADD_LABEL, ButtonKind::Secondary);
        let r = [tx, ty + 12.0, ui::button_width(engine, &b), ui::BUTTON_H];
        let st = ui::State::at(r, Some(mouse)).focused(on(&Press::Add));
        let r = ui::button(layer, engine, theme, [r[0], r[1]], &b, st);
        presses.extend(in_view(r).map(|r| (r, Press::Add)));
    }
    let mut ay = list_top + PAD_TOP - state.scroll;
    for ((e, sentence), height) in entries.iter().zip(&lines).zip(&heights) {
        let rect = [x + 1.0, ay, card_w - 2.0, *height];
        ay += height;
        let Some(seen) = in_view(rect) else {
            continue;
        };
        accounts.push((seen, e.account.id.clone()));
        let mut ry = rect[1] + ACCOUNT_PAD_TOP;
        // provider, address, how old the answer is
        let name = e.account.provider.name();
        let name_w = engine.measure(name, ui::UI_MD, FONT_SANS, Weight::MEDIUM);
        let line_top = ui::text_top(ry, ROW_LINE_H, ui::UI_MD);
        layer.text(
            ui::sans(engine, name, ui::UI_MD, Weight::MEDIUM),
            tx,
            line_top,
            theme.text_bright,
        );
        let mut who_w = inner - name_w - 8.0;
        if e.reading.at > 0 {
            let age = age_text(e.reading.at, now);
            let age_w = ui::tnum_width(engine, &age, ui::UI_SM, Weight::NORMAL);
            layer.text(
                ui::tnum(engine, &age, ui::UI_SM, Weight::NORMAL),
                tx + inner - age_w,
                ui::text_top(ry, ROW_LINE_H, ui::UI_SM),
                theme.text_muted,
            );
            who_w -= age_w + 8.0;
        }
        let who = elide_to(engine, &e.account.who, ui::UI_MD, FONT_SANS, who_w);
        layer.text(
            ui::sans(engine, &who, ui::UI_MD, Weight::NORMAL),
            tx + name_w + 8.0,
            line_top,
            theme.text_dim,
        );
        ry += ROW_LINE_H;
        if !expired(e) {
            for w in &e.reading.windows {
                ry += limit_row(layer, engine, theme, w, texts, now, &cols, [tx, ry]);
            }
        }
        if sentence.is_empty() {
            continue;
        }
        let text_h = sentence.len() as f32 * TEXT_LINE_H;
        let row_h = sentence_h(e, sentence.len()) - 8.0;
        let mut ty = ry + 2.0 + (row_h - text_h) / 2.0;
        for l in sentence {
            layer.text(
                ui::sans(engine, l, ui::UI_MD, Weight::NORMAL),
                tx,
                ui::text_top(ty, TEXT_LINE_H, ui::UI_MD),
                theme.text_dim,
            );
            ty += TEXT_LINE_H;
        }
        if expired(e) {
            let press = Press::Again(e.account.id.clone());
            let b = Button::new(again_label(e.account.provider), ButtonKind::Secondary);
            let bw = ui::button_width(engine, &b);
            let r = [
                tx + inner - bw,
                ry + 2.0 + (row_h - ui::BUTTON_H) / 2.0,
                bw,
                ui::BUTTON_H,
            ];
            let over = in_view(r).is_some_and(|r| ui::State::at(r, Some(mouse)).hover);
            let st = ui::State::hovered(over).focused(on(&press));
            let r = ui::button(layer, engine, theme, [r[0], r[1]], &b, st);
            presses.extend(in_view(r).map(|r| (r, press)));
        }
    }
    let bounds = TextBounds {
        left: x as i32,
        top: list_top as i32,
        right: (x + card_w) as i32,
        bottom: (list_top + view_h) as i32,
    };
    for t in &mut layer.texts[first_text..] {
        t.bounds = Some(bounds);
    }
    layer.set_clip(None);

    // the bar while there is more than fits
    if content_h > view_h {
        let track = view_h - 12.0;
        let thumb = (track * view_h / content_h).max(24.0);
        let ty = list_top + 6.0 + (track - thumb) * (state.scroll / (content_h - view_h));
        layer.rect(
            [x + card_w - 7.0, ty],
            [3.0, thumb],
            theme.text_muted.with_alpha(0.5),
            1.5,
        );
    }
    AiHits {
        card,
        presses,
        accounts,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use rift_core::ai_limits::{Account, Display, Reading};

    fn entry(id: &str, problem: Option<Problem>, windows: &[(&str, f64)]) -> Entry {
        Entry {
            account: Account {
                id: id.into(),
                provider: Provider::Claude,
                who: "me@example.com".into(),
                home: None,
            },
            reading: Reading {
                at: 1_000_000,
                windows: windows
                    .iter()
                    .map(|(name, used)| Window {
                        name: (*name).into(),
                        minutes: Some(300),
                        used: *used,
                        resets_at: Some(1_009_000),
                    })
                    .collect(),
                problem,
            },
        }
    }

    /// A text engine on this machine's GPU, without a window; None on a
    /// machine with none (the Linux containers).
    pub(crate) fn engine() -> Option<TextEngine> {
        fn now<T>(f: impl Future<Output = T>) -> T {
            let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
            match std::pin::pin!(f).poll(&mut cx) {
                std::task::Poll::Ready(v) => v,
                std::task::Poll::Pending => panic!("wgpu answers at once"),
            }
        }
        let desc = wgpu::InstanceDescriptor::new_without_display_handle();
        let instance = wgpu::Instance::new(desc);
        let adapter = now(instance.request_adapter(&Default::default())).ok()?;
        let (device, queue) = now(adapter.request_device(&Default::default())).ok()?;
        let format = wgpu::TextureFormat::Bgra8Unorm;
        Some(TextEngine::new(&device, &queue, format))
    }

    fn draw(
        engine: &mut TextEngine,
        state: &mut AiPanel,
        entries: &[Entry],
        size: [f32; 2],
        right: f32,
    ) -> (Layer, AiHits) {
        draw_in(&Theme::default(), engine, state, entries, size, right)
    }

    fn draw_in(
        theme: &Theme,
        engine: &mut TextEngine,
        state: &mut AiPanel,
        entries: &[Entry],
        size: [f32; 2],
        right: f32,
    ) -> (Layer, AiHits) {
        let mut layer = Layer::default();
        let shown = Shown {
            entries,
            texts: Texts::new(Display::default()),
            now: 1_000_100,
        };
        let hits = render(
            &mut layer,
            engine,
            theme,
            state,
            &shown,
            right,
            40.0,
            size,
            (0.0, 0.0),
        );
        (layer, hits)
    }

    #[test]
    fn the_card_stays_in_the_window_wherever_its_button_is() {
        let Some(mut engine) = engine() else { return };
        let entries = [entry("a", None, &[("5-hour", 62.0), ("7-day Fable", 4.0)])];
        for (size, right) in [
            ([1000.0, 700.0], 900.0),
            ([1000.0, 700.0], 40.0),
            ([320.0, 240.0], 310.0),
        ] {
            let (_, hits) = draw(&mut engine, &mut AiPanel::default(), &entries, size, right);
            let [x, y, w, h] = hits.card;
            assert!(x >= 8.0 && x + w <= size[0] - 8.0, "{:?}", hits.card);
            assert!(y + h <= size[1] - 11.0, "{:?}", hits.card);
        }
    }

    #[test]
    fn a_long_list_scrolls_and_its_buttons_stay_inside() {
        let Some(mut engine) = engine() else { return };
        let entries: Vec<Entry> = (0..20)
            .map(|i| entry(&format!("a{i}"), Some(Problem::SignIn), &[]))
            .collect();
        let mut state = AiPanel::default();
        let (_, hits) = draw(&mut engine, &mut state, &entries, [1000.0, 900.0], 900.0);
        assert_eq!(state.view_h, LIST_MAX_H);
        assert!(state.content_h > state.view_h);
        let bottom = hits.card[1] + hits.card[3];
        assert!(hits.accounts.len() < 20);
        assert!(hits.presses.iter().all(|(r, _)| r[1] + r[3] <= bottom));
        // ⇧Tab from the start: ✕, then the last account's button, scrolled to
        let all = presses(&entries);
        assert_eq!(all.len(), 22);
        state.move_focus(&all, true);
        assert_eq!(state.focus, Some(Press::Close));
        state.move_focus(&all, true);
        let last = Press::Again("a19".into());
        assert_eq!(state.focus.as_ref(), Some(&last));
        let (_, hits) = draw(&mut engine, &mut state, &entries, [1000.0, 900.0], 900.0);
        assert!(hits.presses.iter().any(|(_, p)| *p == last));
        assert_eq!(state.scroll, state.content_h - state.view_h - PAD_BOTTOM);
    }

    #[test]
    fn a_limit_near_its_end_is_drawn_in_the_warning_colour() {
        let theme = Theme::default();
        let Some(mut engine) = engine() else { return };
        let mut warm = |used: f64| {
            let e = [entry("a", None, &[("5-hour", used)])];
            let (layer, _) = draw(
                &mut engine,
                &mut AiPanel::default(),
                &e,
                [1000.0, 700.0],
                900.0,
            );
            let mut probe = Layer::default();
            probe.rect([0.0; 2], [1.0; 2], theme.warning, 0.0);
            layer.quads.iter().any(|q| q.color == probe.quads[0].color)
        };
        assert!(!warm(89.6));
        assert!(warm(90.0));
    }

    #[test]
    fn an_account_says_why_it_has_no_limits() {
        let texts = Texts::new(Display::default());
        let old = entry("a", Some(Problem::SignIn), &[("5-hour", 95.0)]);
        let s = spoken(&old, &texts, 1_000_100);
        assert!(s.contains("The sign-in has expired."), "{s}");
        assert!(!s.contains("5-hour") && !s.contains(".."), "{s}");
        // an unanswered question keeps the last limits
        let s = spoken(
            &entry("a", Some(Problem::NoAnswer), &[("5-hour", 12.0)]),
            &texts,
            1_000_100,
        );
        assert!(s.contains("5-hour 12% used") && s.contains("did not answer"));
        assert!(spoken(&entry("a", None, &[]), &texts, 1_000_100).contains("No limits yet."));
    }

    #[test]
    fn the_panel_repaints_when_a_text_changes() {
        let e = [entry("a", None, &[("5-hour", 12.0)])];
        // read 100 s ago: its age changes in 20 s; the reset is 8900 s off
        assert_eq!(next_change(&e, 1_000_100), 20);
        assert_eq!(next_change(&e, 1_000_119), 1);
        assert_eq!(next_change(&[], 1), 60);
    }

    #[test]
    fn a_narrow_panel_keeps_every_text_inside() {
        let Some(mut engine) = engine() else { return };
        let limits = [("5-hour", 95.0), ("Gemini and other models weekly", 100.0)];
        for w in [320.0, 340.0, 360.0, 400.0, 480.0, 1000.0] {
            let e = [entry("a", None, &limits)];
            let size = [w, 700.0];
            let (layer, hits) = draw(&mut engine, &mut AiPanel::default(), &e, size, w - 8.0);
            let right = hits.card[0] + hits.card[2] - PAD_X;
            for t in &layer.texts {
                let long = (t.buffer.layout_runs()).fold(0.0f32, |m, r| m.max(r.line_w));
                assert!(t.left >= hits.card[0] + PAD_X, "{w}: starts at {}", t.left);
                // (the ✕ and "Manage accounts" keep the header's own edge)
                assert!(t.left + long <= right + 1.0, "{w}: {} + {long}", t.left);
            }
        }
    }

    #[test]
    fn the_warning_is_readable_in_every_theme() {
        let Some(mut engine) = engine() else { return };
        for name in rift_core::theme::BUILTIN_NAMES {
            let theme = rift_core::theme::load_by_name(name);
            let e = [entry("a", None, &[("5-hour", 95.0)])];
            let size = [1000.0, 700.0];
            let mut state = AiPanel::default();
            let (layer, _) = draw_in(&theme, &mut engine, &mut state, &e, size, 900.0);
            let plain = [
                theme.text_bright,
                theme.text_ui,
                theme.text_dim,
                theme.text_muted,
            ]
            .map(rift_renderer::scene::text_color);
            let warm: Vec<_> = (layer.texts.iter().map(|t| t.color))
                .filter(|c| !plain.contains(c))
                .collect();
            assert!(!warm.is_empty(), "{name}: no text in the warning colour");
            for c in warm {
                let ink = Color::hex(&format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())).unwrap();
                let on = ink.contrast(theme.surface.with_alpha(1.0));
                assert!(on >= 4.45, "{name}: {on:.2}");
            }
            // the toolbar button's dot
            let on = theme.warning.contrast(theme.bg_chrome.with_alpha(1.0));
            assert!(on >= 3.0, "{name}: dot {on:.2}");
        }
    }
}
