use rift_core::{Color, Theme};
use rift_renderer::glyphon::{Attrs, Buffer, Family, Metrics, Shaping, TextBounds, Weight};
use rift_renderer::{FONT_SANS, Layer, TextEngine, mono_family};

use crate::views::components as ui;

/// ⌃⇧F search overlay state.
#[derive(Default)]
pub struct SearchState {
    pub open: bool,
    pub query: String,
    /// (abs line, char col) anchors, oldest first: the newest
    /// [`MATCH_CAP`] matches only.
    pub matches: Vec<(u64, usize)>,
    /// Every match in the pane, including older ones past the cap.
    pub total: usize,
    pub current: usize,
    /// "Aa" toggle: match case exactly (⌥C).
    pub case_sensitive: bool,
    /// ".*" toggle: the query is a regular expression (⌥R).
    pub regex: bool,
    /// Why the regex does not compile (shown instead of the counter).
    pub error: Option<String>,
    /// ⌘A selected the whole query: typing replaces it, Backspace clears it.
    pub all_selected: bool,
    /// Find limited to one block (it was selected when find opened): its
    /// id and command. Deselecting it, or the chip's ×, widens to the pane.
    pub scope: Option<(rift_core::BlockId, String)>,
    /// Matches in output lines a block filter hides (not navigable): said
    /// in the counter, so a find that "finds nothing" is not silent.
    pub hidden: usize,
}

impl SearchState {
    pub fn close(&mut self) {
        self.open = false;
        self.all_selected = false;
        self.query.clear();
        self.matches.clear();
        self.total = 0;
        self.current = 0;
        self.error = None;
        self.scope = None;
        self.hidden = 0;
    }

    /// Store a fresh result; selects the newest match.
    pub fn set_matches(&mut self, found: crate::views::terminal::Found) {
        self.total = found.total;
        self.matches = found.anchors;
        self.current = self.matches.len().saturating_sub(1);
    }

    /// (1-based position among all matches, total). The kept window is
    /// the newest matches, so the oldest kept one is `total - kept + 1`.
    pub fn position(&self) -> Option<(usize, usize)> {
        if self.matches.is_empty() {
            return None;
        }
        let total = self.total.max(self.matches.len());
        Some((total - self.matches.len() + self.current + 1, total))
    }

    /// Compile the query with the current toggles (records a regex error).
    pub fn matcher(&mut self) -> Option<crate::views::terminal::Matcher> {
        match crate::views::terminal::Matcher::new(&self.query, self.case_sensitive, self.regex) {
            Ok(m) => {
                self.error = None;
                m
            }
            Err(e) => {
                self.error = Some(e);
                None
            }
        }
    }

    pub fn next(&mut self) {
        if !self.matches.is_empty() {
            self.current = (self.current + 1) % self.matches.len();
        }
    }

    pub fn prev(&mut self) {
        if !self.matches.is_empty() {
            self.current = (self.current + self.matches.len() - 1) % self.matches.len();
        }
    }

    pub fn current_anchor(&self) -> Option<(u64, usize)> {
        self.matches.get(self.current).copied()
    }
}

/// Most anchors kept per search (the newest ones; older matches are
/// counted but not navigable).
pub const MATCH_CAP: usize = 500;

/// Counter text for find mode (`3 of 12`, `0 results`, placeholder). The
/// number is the match's position among ALL matches, so with 600 matches
/// and 500 kept, navigation runs 101 of 600 ..= 600 of 600. An invalid
/// regex finds nothing: `0 results` (its message goes under the bar).
pub fn counter(state: &SearchState) -> String {
    if state.error.is_some() {
        return "0 results".to_string();
    }
    let shown = match state.position() {
        Some((n, total)) => format!("{n} of {total}"),
        None if state.query.is_empty() => return String::new(),
        None => "0 results".to_string(),
    };
    match state.hidden {
        0 => shown,
        n => format!("{shown} · {n} hidden by the filter"),
    }
}

/// Left shift of the query text so its end (the caret) stays inside a
/// viewport `avail` px wide; `text_w` includes the caret.
pub fn query_scroll(text_w: f32, avail: f32) -> f32 {
    (text_w - avail.max(0.0)).max(0.0)
}

/// The find bar's padding, row and the gap between its parts (spec: Find ·
/// idle, `p-2.5`, 24 px controls, `gap-2`).
const PAD: f32 = 10.0;
const ROW: f32 = 24.0;
const GAP: f32 = 8.0;
/// The query's width (spec: `w-44`).
const QUERY_W: f32 = 176.0;

/// The find bar (spec: Find · idle / error): Cards an inset card at the
/// top right of the pane, Classic docked to the pane's top-right corner.
/// The magnifier, the query, the tabular counter (`1 of 3`), a divider, the
/// toggles (`Aa`, `.*`; on: the accent fill), then previous / next / close.
/// `error`: the bar's border, magnifier and counter in the error colour and
/// the message on a second line (`Invalid regex: …`). Also hosts the
/// block-filter input (`label` = Some: a funnel, the filter's toggles
/// `Aa .* ! ±N`, no navigation). `scope` = find limited to a block: an "in
/// block: COMMAND ×" chip after the magnifier. Returns the toggle rects in
/// `toggles` order, then the scope chip's; and with `nav` the previous /
/// next / close buttons' rects (empty without). `selected`: the whole
/// query is selected (⌘A). `at`: inline in that rect (a block filter's
/// row under its block's header), full width on the selected band with a
/// hairline under it; `None` floats (Cards) or docks (Classic) the bar.
#[allow(clippy::too_many_arguments)]
pub fn render(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    query: &str,
    counter: &str,
    error: Option<&str>,
    label: Option<&str>,
    w: f32,
    // where the panes start (the tab strip's height, 0 while `tab_bar` hides it)
    top: f32,
    blink_on: bool,
    toggles: &[(&str, bool)],
    selected: bool,
    scope: Option<&str>,
    nav: bool,
    at: Option<[f32; 4]>,
) -> (Vec<[f32; 4]>, Vec<[f32; 4]>) {
    let cards = crate::views::terminal::CARDS.load(std::sync::atomic::Ordering::Relaxed);
    let filter = label.is_some();
    let scope = scope.map(|cmd| {
        let cmd: String = if cmd.chars().count() > 22 {
            cmd.chars().take(21).chain(['…']).collect()
        } else {
            cmd.to_string()
        };
        format!("in block: {cmd}")
    });
    let scope_w = scope.as_deref().map_or(0.0, |s| {
        engine.measure(s, 11.0, FONT_SANS, Weight::MEDIUM) + 26.0
    });
    let toggle_w = |t: &str| if t.chars().count() > 2 { 32.0 } else { ROW };
    let toggles_w: f32 = toggles.iter().map(|(t, _)| toggle_w(t) + GAP).sum();
    let counter_w = if counter.is_empty() {
        0.0
    } else {
        ui::tnum_width(engine, counter, ui::UI_XS, Weight::NORMAL) + GAP
    };
    let nav_w = if nav { 3.0 * (ROW + GAP) } else { 0.0 };
    // icon, query, counter, divider, toggles, navigation
    let bar_w = (PAD
        + 14.0
        + GAP
        + scope_w
        + QUERY_W
        + GAP
        + counter_w
        + 1.0
        + GAP
        + toggles_w
        + nav_w
        + PAD
        - GAP)
        .min(w - 24.0)
        .round();
    let bar_w = at.map_or(bar_w, |r| r[2]);
    let error_h = if error.is_some() { 6.0 + 16.0 } else { 0.0 };
    let bar_h = PAD + ROW + error_h + PAD;
    // Cards: inset under the pane's head; Classic: in the pane's corner
    let (x, y, radius) = if let Some(r) = at {
        (r[0], r[1], 0.0)
    } else if cards {
        (w - 6.0 - 12.0 - bar_w, top + 6.0 + 32.0 + 6.0, 8.0)
    } else {
        (w - bar_w, top, 0.0)
    };
    let (x, y) = (x.round(), y.round());
    let edge = if error.is_some() {
        theme.error
    } else {
        theme.border
    };
    if at.is_some() {
        // inline: the selected band, a hairline under it
        layer.rect([x, y], [bar_w, bar_h], theme.selected_band(), 0.0);
        layer.rect([x, y + bar_h - 1.0], [bar_w, 1.0], edge, 0.0);
    } else if cards {
        layer.shadow(
            [x, y + 6.0],
            [bar_w, bar_h],
            Color::BLACK.with_alpha(0.5),
            radius,
            14.0,
        );
        layer.bordered([x, y], [bar_w, bar_h], theme.surface, edge, radius, 1.0);
    } else {
        // docked: the surface with a left and a bottom border
        layer.rect([x, y], [bar_w, bar_h], theme.surface, 0.0);
        layer.rect([x, y], [1.0, bar_h], edge, 0.0);
        layer.rect([x, y + bar_h - 1.0], [bar_w, 1.0], edge, 0.0);
    }
    let cy = y + PAD + ROW / 2.0;
    let tone = if error.is_some() {
        theme.error
    } else if filter {
        theme.accent
    } else {
        theme.text_dim
    };
    // the magnifier (a funnel for the block filter)
    let icon = if filter {
        super::icons::Icon::Filter
    } else {
        super::icons::Icon::Search
    };
    super::icons::draw(layer, icon, [x + PAD + 7.0, cy], 14.0, tone);
    let mut qx = x + PAD + 14.0 + GAP;
    // find limited to the selected block: its chip; a click widens
    let mut scope_rect = None;
    if let Some(text) = &scope {
        let r = [qx, cy - 11.0, scope_w - GAP, 22.0];
        layer.rect(
            [r[0], r[1]],
            [r[2], r[3]],
            theme.accent.with_alpha(0.15),
            ui::RADIUS,
        );
        layer.text(
            ui::sans(engine, text, 11.0, Weight::MEDIUM),
            r[0] + 6.0,
            ui::text_top(r[1], r[3], 11.0),
            theme.accent,
        );
        super::close_icon(layer, [r[0] + r[2] - 9.0, cy], 3.0, theme.accent);
        scope_rect = Some(r);
        qx += scope_w;
    }

    // from the right: close, next, previous; toggles; divider; counter
    let mut right = x + bar_w - PAD;
    let mut nav_rects = Vec::new();
    if nav {
        use super::icons::Icon;
        // nothing found: previous and next are disabled
        let found = counter.contains(" of ");
        for icon in [Icon::Close, Icon::ChevronDown, Icon::ChevronUp] {
            let r = [right - ROW, cy - ROW / 2.0, ROW, ROW];
            ui::icon_button(
                layer,
                theme,
                [r[0] + ROW / 2.0, cy],
                icon,
                if icon == Icon::Close { 11.0 } else { 14.0 },
                ui::State::default().disabled(icon != Icon::Close && !found),
            );
            nav_rects.push(r);
            right = r[0] - GAP;
        }
        nav_rects.reverse(); // previous, next, close
    }
    let mut rects = Vec::new();
    for (text, on) in toggles.iter().rev().copied() {
        let tw_box = toggle_w(text);
        let r = [right - tw_box, cy - ROW / 2.0, tw_box, ROW];
        let ink = if on {
            layer.rect([r[0], r[1]], [r[2], r[3]], theme.accent, ui::RADIUS);
            ui::on_color(theme, theme.accent)
        } else {
            theme.text_dim
        };
        let weight = if on { Weight::MEDIUM } else { Weight::NORMAL };
        let tw = engine.measure(text, ui::UI_XS, mono_family(), weight);
        layer.text(
            ui::mono(engine, text, ui::UI_XS, weight),
            (r[0] + (r[2] - tw) / 2.0).round(),
            ui::text_top(r[1], ROW, ui::UI_XS),
            ink,
        );
        rects.push(r);
        right = r[0] - GAP;
    }
    rects.reverse(); // left to right, as given
    rects.extend(scope_rect);
    // the divider between the counter and the controls
    layer.rect([right, cy - 8.0], [1.0, 16.0], theme.border, 0.0);
    right -= GAP;

    // counter: tabular, the error colour when nothing can be found
    if !counter.is_empty() {
        let cw = ui::tnum_width(engine, counter, ui::UI_XS, Weight::NORMAL);
        let zero = counter.starts_with("0 ");
        let ink = if error.is_some() || zero {
            theme.error
        } else {
            theme.text_dim
        };
        layer.text(
            ui::tnum(engine, counter, ui::UI_XS, Weight::NORMAL),
            right - cw,
            ui::text_top(cy - ROW / 2.0, ROW, ui::UI_XS),
            ink,
        );
        right -= cw + GAP;
    }

    // query + caret, clipped to the space left of the counter; long
    // queries scroll left so the caret (always at the end) stays visible
    let q_right = right;
    let avail = (q_right - qx).max(0.0);
    let qsize = 13.0;
    let qw = engine.measure(query, qsize, mono_family(), Weight::NORMAL);
    let scroll = query_scroll(qw + 3.0, avail);
    if selected && !query.is_empty() {
        let left = (qx - scroll).max(qx);
        let width = (qx - scroll + qw).min(q_right) - left;
        if width > 0.0 {
            layer.rect([left, cy - 9.0], [width, 18.0], theme.selection, 2.0);
        }
    }
    if !query.is_empty() {
        let mut buf = Buffer::new(&mut engine.font_system, Metrics::new(qsize, 18.0));
        buf.set_text(
            &mut engine.font_system,
            query,
            &Attrs::new().family(Family::Name(mono_family())),
            Shaping::Advanced,
            None,
        );
        layer.text_clipped(
            buf,
            qx - scroll,
            cy - 9.0,
            theme.text_bright,
            TextBounds {
                left: qx.floor() as i32,
                top: y as i32,
                right: q_right.ceil() as i32,
                bottom: (y + bar_h) as i32,
            },
        );
    }
    if blink_on && avail > 0.0 {
        let caret = if error.is_some() {
            theme.error
        } else {
            theme.accent
        };
        layer.rect([qx + qw - scroll + 1.0, cy - 8.0], [2.0, 16.0], caret, 0.0);
    }

    // the error under the query (spec: Find · error)
    if let Some(msg) = error {
        let ey = y + PAD + ROW + 6.0;
        let ex = x + PAD + 24.0;
        super::icons::draw(
            layer,
            super::icons::Icon::Alert,
            [ex + 5.0, ey + 8.0],
            11.0,
            theme.error,
        );
        let text = super::palette::elide_to(
            engine,
            msg,
            ui::UI_XS,
            FONT_SANS,
            x + bar_w - PAD - (ex + 16.0),
        );
        layer.text(
            ui::sans(engine, &text, ui::UI_XS, Weight::NORMAL),
            ex + 16.0,
            ey + 1.0,
            theme.error,
        );
    }
    (rects, nav_rects)
}

/// A regex error as the bar's message: `Invalid regex: unclosed character
/// class` (the parser's wording, its first line, without the pattern dump).
pub fn error_message(error: &str) -> String {
    let last = error
        .lines()
        .rev()
        .find(|l| l.trim_start().starts_with("error:"))
        .map(|l| l.trim_start().trim_start_matches("error:").trim())
        .unwrap_or_else(|| error.lines().next().unwrap_or(error).trim());
    format!("Invalid regex: {last}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::terminal::Found;

    #[test]
    fn regex_error_reads_as_one_line() {
        let e = crate::views::terminal::Matcher::new("(hello[", false, true)
            .err()
            .expect("an unclosed class does not compile");
        assert_eq!(error_message(&e), "Invalid regex: unclosed character class");
        assert_eq!(error_message("bad"), "Invalid regex: bad");
    }

    #[test]
    fn query_scroll_keeps_caret_visible() {
        assert_eq!(query_scroll(50.0, 200.0), 0.0);
        assert_eq!(query_scroll(200.0, 200.0), 0.0);
        assert_eq!(query_scroll(260.0, 200.0), 60.0);
        // no room at all: the whole text scrolls out
        assert_eq!(query_scroll(40.0, -5.0), 40.0);
        // caret end after the shift sits at the viewport's right edge
        let (w, avail) = (731.5, 120.0);
        assert_eq!(w - query_scroll(w, avail), avail);
    }

    #[test]
    fn counter_reports_position_among_all_matches() {
        let mut s = SearchState {
            query: "hit".into(),
            ..Default::default()
        };
        assert_eq!(counter(&s), "0 results");
        s.set_matches(Found {
            anchors: (100..600).map(|i| (i, 0)).collect(),
            total: 600,
        });
        assert_eq!(counter(&s), "600 of 600");
        s.current = 0;
        assert_eq!(counter(&s), "101 of 600");
        s.set_matches(Found {
            anchors: vec![(1, 0), (2, 0)],
            total: 2,
        });
        assert_eq!(counter(&s), "2 of 2");
        // matches a block filter hides are said, never silently missing
        s.hidden = 3;
        assert_eq!(counter(&s), "2 of 2 · 3 hidden by the filter");
        s.set_matches(Found::default());
        assert_eq!(counter(&s), "0 results · 3 hidden by the filter");
        s.error = Some("unclosed character class".into());
        assert_eq!(counter(&s), "0 results", "an invalid regex finds nothing");
        s.close();
        assert_eq!(counter(&s), "");
    }
}
