//! The vertical tab rail (`tab_layout = "vertical"`, 240 px: a card in the
//! cards layout, docked in Classic): a "Tabs" head with its + (a new tab), a
//! search field over the rows (status, title, the last command's time or
//! exit status or the changes; directory, branch), a pinned section,
//! group header rows, one row per tab (or also one per pane of a split
//! tab, the "panes" view), each with its repository's `+added −removed`
//! and pull request. The app builds the rows (`app::rail`); this draws
//! them and reports their targets.

use rift_core::{Color, TabCloseButton, Theme};
use rift_pty::PaneId;
use rift_renderer::glyphon::Weight;
use rift_renderer::{FONT_SANS, Layer, TextEngine, mono_family};

use crate::state::{ClickTarget, Hit};
use crate::tab_status::{Status, TabStatus};
use crate::views::components as ui;
use crate::views::glyphs;
use crate::views::icons::{self, Icon};
use crate::views::tabbar::{
    GroupHeader, LastRun, RAIL_FOLDED_W, RAIL_W, TabInfo, bar_h, draw_progress, elide, elide_start,
    make_text, status_mark,
};

/// One row of the rail.
#[derive(Debug, Clone)]
pub enum RailRow {
    /// A section label ("Pinned").
    Section(&'static str),
    Group(GroupHeader),
    /// Tab `.0` (index into the tabs).
    Tab(usize),
    Pane(PaneRow),
    /// The search matched nothing.
    NoMatch,
}

/// A pane of a split tab in the panes view.
#[derive(Debug, Clone)]
pub struct PaneRow {
    pub id: PaneId,
    pub title: String,
    /// The pane holds the focus of the active tab.
    pub active: bool,
    pub running: bool,
    pub read_only: bool,
    /// Its repository's uncommitted `(added, removed)` lines.
    pub diff: Option<(usize, usize)>,
    /// Its branch's pull request number.
    pub pr: Option<u64>,
}

/// The search field's state.
#[derive(Debug, Clone, Copy)]
pub struct Search<'a> {
    pub query: &'a str,
    pub focused: bool,
    /// The rail is folded to its tiles (`toggle_rail_fold`).
    pub folded: bool,
    /// The shortcut that focuses the field (`focus_rail_search`), shown
    /// at its right end while it is empty.
    pub shortcut: Option<&'a str>,
}

const ROW_H: f32 = 54.0;
/// A row's box sits this far in from the rail's edges.
const ROW_INSET: f32 = 6.0;
const PIN_ROW_H: f32 = 32.0;
const GROUP_ROW_H: f32 = 28.0;
const PANE_ROW_H: f32 = 28.0;
const SECTION_H: f32 = 24.0;
const NO_MATCH_H: f32 = 44.0;
/// Height of a "+N above" / "+N more" line.
const MORE_H: f32 = 28.0;
const SEARCH_H: f32 = 28.0;
/// The "Tabs" head over the search field.
const HEAD_H: f32 = 32.0;

fn row_h(row: &RailRow, tabs: &[TabInfo]) -> f32 {
    match row {
        RailRow::Section(_) => SECTION_H,
        RailRow::Group(_) => GROUP_ROW_H,
        RailRow::Tab(i) if tabs.get(*i).is_some_and(|t| t.marks.pinned) => PIN_ROW_H,
        RailRow::Tab(_) => ROW_H,
        RailRow::Pane(_) => PANE_ROW_H,
        RailRow::NoMatch => NO_MATCH_H,
    }
}

/// The rows that fit `avail` px: all of them, else a run that holds row
/// `active`, from the top while it fits there, else ending at it; room is
/// kept for the "+N above" / "+N more" lines of `more_h` each.
pub fn window(heights: &[f32], active: usize, avail: f32, more_h: f32) -> std::ops::Range<usize> {
    let n = heights.len();
    if heights.iter().sum::<f32>() <= avail || n == 0 {
        return 0..n;
    }
    let active = active.min(n - 1);
    // from the top, room for "+N more"
    let mut used = 0.0;
    let mut end = 0;
    while end < n && used + heights[end] <= avail - more_h {
        used += heights[end];
        end += 1;
    }
    if active < end {
        return 0..end.max(1);
    }
    // ending at the active row, room for both lines
    let mut start = active + 1;
    let mut used = 0.0;
    while start > 0 && used + heights[start - 1] <= avail - 2.0 * more_h {
        used += heights[start - 1];
        start -= 1;
    }
    start.min(active)..active + 1
}

/// The marker an overflow line carries: the most urgent status among the
/// `hidden` tabs (as their own, so it reads as a dot, not a ring).
fn hidden_marker(hidden: &[&TabInfo]) -> Option<Status> {
    hidden
        .iter()
        .filter_map(|t| t.status)
        .map(|s| s.status)
        .max()
}

/// `text` in the mono face cut to `max_w` px: its end kept behind `…`
/// (`from_start`, a path), else its start before `…` (one cell per char).
fn mono_elide(
    engine: &mut TextEngine,
    text: &str,
    size: f32,
    max_w: f32,
    from_start: bool,
) -> String {
    let cell = engine
        .measure("0", size, mono_family(), Weight::NORMAL)
        .max(1.0);
    let fits = (max_w / cell).floor().max(0.0) as usize;
    let n = text.chars().count();
    if n <= fits {
        return text.to_string();
    }
    if fits < 2 {
        return String::new();
    }
    if from_start {
        let tail: String = text.chars().skip(n - (fits - 1)).collect();
        format!("…{tail}")
    } else {
        let head: String = text.chars().take(fits - 1).collect();
        format!("{head}…")
    }
}

fn inside(r: [f32; 4], p: Option<(f32, f32)>) -> bool {
    p.is_some_and(|(x, y)| x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3])
}

/// The right end of a tab row's first line, as text and colour: a command
/// still running and for how long (accent), else a last command that
/// failed (`exit 1`, error), else nothing (the changes and the pull request
/// follow).
pub fn run_side(theme: &Theme, tab: &TabInfo) -> Option<(String, Color)> {
    match tab.last_run? {
        LastRun::Running(d) => Some((super::terminal::format_duration(d), theme.accent)),
        run => run
            .failed()
            .map(|code| (format!("exit {code}"), theme.error)),
    }
}

/// A tab's idle dot (no status to show; the rail, ⌃Tab's switcher): its
/// last command running (accent), failed (error) or ended well (success),
/// else muted.
pub(crate) fn idle_color(theme: &Theme, last_run: Option<LastRun>) -> Color {
    match last_run {
        Some(LastRun::Running(_)) => theme.accent,
        Some(run) if run.failed().is_some() => theme.error,
        Some(_) => theme.success,
        None => theme.text_muted,
    }
}

/// `lead` (the run's time or exit), else `+a −d`, then `#n`, right-aligned
/// so they end at `right` on the line at `y`; returns where they start
/// (`right` when there is nothing).
#[allow(clippy::too_many_arguments)]
fn draw_stats(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    lead: Option<(String, Color)>,
    diff: Option<(usize, usize)>,
    pr: Option<u64>,
    right: f32,
    y: f32,
) -> f32 {
    let mut parts: Vec<(String, Color)> = Vec::new();
    if let Some(lead) = lead {
        parts.push(lead);
    } else if let Some((a, d)) = diff.filter(|(a, d)| a + d > 0) {
        parts.push((format!("+{a}"), theme.success));
        parts.push((format!("−{d}"), theme.error));
    }
    if let Some(n) = pr {
        parts.push((format!("#{n}"), theme.accent));
    }
    let mut x = right;
    for (text, color) in parts.iter().rev() {
        let w = engine.measure(text, 11.0, mono_family(), Weight::MEDIUM);
        x -= w;
        let b = make_text(engine, text, 11.0, mono_family(), Weight::MEDIUM);
        layer.text(b, x, y, *color);
        x -= 5.0;
    }
    if parts.is_empty() { right } else { x }
}

/// Draw the rail under the chrome strip and report its targets.
#[allow(clippy::too_many_arguments)]
pub fn render(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    tabs: &[TabInfo],
    rows: &[RailRow],
    active: usize,
    search: Search,
    h: f32,
    cards: bool,
    blink_on: bool,
    close_button: TabCloseButton,
    mouse: Option<(f32, f32)>,
    hits: &mut Vec<Hit>,
) {
    if search.folded {
        render_folded(layer, engine, theme, tabs, active, h, mouse, hits);
        return;
    }
    // Cards: a card hung from the strip, the card gap from the window's
    // edges and the panes; Classic: docked, a border hairline at its edge
    let (x0, x1) = if cards {
        (crate::pane::CARD_GAP, RAIL_W)
    } else {
        (0.0, RAIL_W - 1.0)
    };
    if cards {
        layer.bordered(
            [x0, bar_h()],
            [x1 - x0, h - bar_h() - crate::pane::CARD_GAP],
            theme.card_fill(),
            theme.border,
            crate::pane::CARD_RADIUS,
            1.0,
        );
    } else {
        layer.rect(
            [0.0, bar_h()],
            [RAIL_W, h - bar_h()],
            theme.ground(theme.bg_chrome),
            0.0,
        );
        layer.rect(
            [RAIL_W - 1.0, bar_h()],
            [1.0, h - bar_h()],
            theme.border,
            0.0,
        );
    }

    // the fold button at the rail's end of the top strip (herdr's place),
    // then the search field across the rail
    fold_button(
        layer,
        theme,
        [
            RAIL_W - 8.0 - FOLD_BTN,
            (bar_h() - FOLD_BTN) / 2.0,
            FOLD_BTN,
            FOLD_BTN,
        ],
        Icon::Sidebar,
        mouse,
        hits,
    );
    // the head: "Tabs" and its + (a new tab), a hairline under it
    let head_y = bar_h();
    let b = make_text(engine, "Tabs", 12.0, FONT_SANS, Weight::MEDIUM);
    layer.text(b, x0 + 12.0, head_y + 8.0, theme.text_bright);
    let plus_c = [x1 - 8.0 - 12.0, head_y + HEAD_H / 2.0];
    let plus_over = mouse
        .is_some_and(|(mx, my)| (mx - plus_c[0]).abs() <= 12.0 && (my - plus_c[1]).abs() <= 12.0);
    let plus = ui::icon_button(
        layer,
        theme,
        plus_c,
        Icon::Plus,
        12.0,
        ui::State::hovered(plus_over),
    );
    hits.push(Hit {
        rect: plus,
        target: ClickTarget::TabNew,
    });
    layer.rect(
        [x0 + if cards { 1.0 } else { 0.0 }, head_y + HEAD_H - 1.0],
        [x1 - x0 - if cards { 2.0 } else { 0.0 }, 1.0],
        theme.hairline(),
        0.0,
    );
    let field = [x0 + 8.0, head_y + HEAD_H + 8.0, x1 - x0 - 16.0, SEARCH_H];
    layer.bordered(
        [field[0], field[1]],
        [field[2], field[3]],
        Color::TRANSPARENT,
        if search.focused {
            theme.accent
        } else {
            theme.border
        },
        6.0,
        1.0,
    );
    icons::draw(
        layer,
        Icon::Search,
        [field[0] + 13.0, field[1] + SEARCH_H / 2.0],
        12.0,
        theme.text_dim,
    );
    let tx = field[0] + 24.0;
    let room = field[0] + field[2] - 6.0 - tx;
    if search.query.is_empty() {
        let b = make_text(engine, "Search tabs", 12.0, FONT_SANS, Weight::NORMAL);
        layer.text(b, tx, field[1] + 6.0, theme.text_muted);
        // the shortcut that gets here, at the field's right end
        if let Some(key) = search.shortcut.filter(|_| !search.focused) {
            let kw = engine.measure(key, 10.5, mono_family(), Weight::NORMAL);
            let b = make_text(engine, key, 10.5, mono_family(), Weight::NORMAL);
            layer.text(
                b,
                field[0] + field[2] - 8.0 - kw,
                field[1] + 7.5,
                theme.text_muted,
            );
        }
        if search.focused && blink_on {
            layer.rect([tx - 1.0, field[1] + 6.0], [1.5, 14.0], theme.accent, 0.0);
        }
    } else {
        let shown = elide(engine, search.query, 12.0, room);
        let b = make_text(engine, &shown, 12.0, FONT_SANS, Weight::NORMAL);
        layer.text(b, tx, field[1] + 6.0, theme.text_bright);
        if search.focused && blink_on {
            let w = engine.measure(&shown, 12.0, FONT_SANS, Weight::NORMAL);
            layer.rect(
                [tx + w + 1.0, field[1] + 6.0],
                [1.5, 14.0],
                theme.accent,
                0.0,
            );
        }
    }
    hits.push(Hit {
        rect: field,
        target: ClickTarget::RailSearch,
    });

    let top = field[1] + SEARCH_H + 6.0;
    let avail = (h - 36.0 - top).max(0.0);
    let heights: Vec<f32> = rows.iter().map(|r| row_h(r, tabs)).collect();
    let active_row = rows
        .iter()
        .position(|r| matches!(r, RailRow::Tab(i) if *i == active))
        .unwrap_or(0);
    let win = window(&heights, active_row, avail, MORE_H);
    let tabs_in = |range: &[RailRow]| -> Vec<usize> {
        range
            .iter()
            .filter_map(|r| match r {
                RailRow::Tab(i) => Some(*i),
                _ => None,
            })
            .collect()
    };
    let mut y = top;
    let above = tabs_in(&rows[..win.start]);
    if win.start > 0 && !above.is_empty() {
        let hidden: Vec<&TabInfo> = above.iter().filter_map(|i| tabs.get(*i)).collect();
        overflow(
            layer,
            engine,
            theme,
            &format!("+{} above", above.len()),
            &hidden,
            [x0, x1],
            y,
            *above.last().unwrap_or(&0),
            hits,
        );
        y += MORE_H;
    }
    for (k, row) in rows.iter().enumerate().take(win.end).skip(win.start) {
        let rh = heights[k];
        match row {
            RailRow::Section(label) => {
                let b = make_text(engine, label, 11.0, FONT_SANS, Weight::MEDIUM);
                layer.text(b, x0 + 16.0, y + 7.0, theme.text_muted);
            }
            RailRow::NoMatch => {
                let b = make_text(engine, "No tabs match", 12.0, FONT_SANS, Weight::NORMAL);
                layer.text(b, x0 + 14.0, y + 12.0, theme.text_muted);
            }
            RailRow::Group(g) => {
                group_row(layer, engine, theme, g, [x0, x1], y, blink_on, mouse, hits)
            }
            RailRow::Pane(p) => pane_row(layer, engine, theme, p, [x0, x1], y, mouse, hits),
            RailRow::Tab(i) => {
                if let Some(tab) = tabs.get(*i) {
                    tab_row(
                        layer,
                        engine,
                        theme,
                        tab,
                        *i,
                        *i == active,
                        [x0, y, x1 - x0, rh],
                        cards,
                        blink_on,
                        close_button,
                        mouse.is_some_and(|(mx, my)| {
                            (x0..x1).contains(&mx) && (y..y + rh).contains(&my)
                        }),
                        hits,
                    );
                }
            }
        }
        y += rh;
    }
    let below = tabs_in(&rows[win.end..]);
    if !below.is_empty() {
        let hidden: Vec<&TabInfo> = below.iter().filter_map(|i| tabs.get(*i)).collect();
        overflow(
            layer,
            engine,
            theme,
            &format!("+{} more · palette lists all", below.len()),
            &hidden,
            [x0, x1],
            y,
            below[0],
            hits,
        );
    }
}

/// The fold button's side, and the folded rail's tile and its step.
const FOLD_BTN: f32 = 26.0;
const TILE: f32 = 32.0;
const TILE_STEP: f32 = 38.0;

/// The rail's fold (or unfold) button in `r`: a hover lift, its icon.
fn fold_button(
    layer: &mut Layer,
    theme: &Theme,
    r: [f32; 4],
    icon: Icon,
    mouse: Option<(f32, f32)>,
    hits: &mut Vec<Hit>,
) {
    ui::icon_button(
        layer,
        theme,
        [r[0] + r[2] / 2.0, r[1] + r[3] / 2.0],
        icon,
        15.0,
        ui::State::at(r, mouse),
    );
    hits.push(Hit {
        rect: r,
        target: ClickTarget::RailFold,
    });
}

/// The folded rail (herdr's): a tile per tab (its colour, its status, the
/// active one raised; its tooltip names it), and » at the bottom unfolds
/// it (new tabs come from the strip's + as with the rail open). Tabs past the room are left out around
/// the active one; the palette and ⌘1–9 still reach them.
#[allow(clippy::too_many_arguments)]
fn render_folded(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    tabs: &[TabInfo],
    active: usize,
    h: f32,
    mouse: Option<(f32, f32)>,
    hits: &mut Vec<Hit>,
) {
    let w = RAIL_FOLDED_W;
    layer.rect(
        [0.0, bar_h()],
        [w, h - bar_h()],
        theme.ground(theme.bg_chrome),
        0.0,
    );
    layer.rect([w - 1.0, bar_h()], [1.0, h - bar_h()], theme.border, 0.0);
    let cx = ((w - 1.0) / 2.0).round();
    // » unfolds, at the bottom
    let unfold = [cx - FOLD_BTN / 2.0, h - 8.0 - FOLD_BTN, FOLD_BTN, FOLD_BTN];
    fold_button(layer, theme, unfold, Icon::ChevronsRight, mouse, hits);

    let top = bar_h() + 8.0;
    let room = ((unfold[1] - 8.0 - top) / TILE_STEP).floor().max(0.0) as usize;
    let shown: Vec<usize> = (0..tabs.len()).filter(|&i| !tabs[i].marks.hidden).collect();
    let pos = shown.iter().position(|&i| i == active).unwrap_or(0);
    let start = if shown.len() <= room {
        0
    } else {
        pos.saturating_sub(room / 2).min(shown.len() - room)
    };
    let mut y = top;
    for &i in shown.iter().skip(start).take(room) {
        let tab = &tabs[i];
        let r = [cx - TILE / 2.0, y, TILE, TILE];
        let on = i == active;
        if on {
            // the current tab: the selected fill, no edge
            layer.rect([r[0], r[1]], [r[2], r[3]], theme.selected(), 7.0);
        } else if inside(r, mouse) {
            layer.rect(
                [r[0], r[1]],
                [r[2], r[3]],
                theme.text_ui.with_alpha(0.06),
                7.0,
            );
        }
        // the tab's colour (else its group's) as a square, as herdr marks
        // a space; a plain tab shows what it is
        let c = [r[0] + TILE / 2.0, r[1] + TILE / 2.0];
        match tab.color.or(tab.marks.group_color) {
            Some(color) => layer.rect([c[0] - 7.0, c[1] - 7.0], [14.0, 14.0], color, 4.0),
            None => {
                let icon = if tab.settings {
                    Icon::Settings
                } else if tab.marks.read_only {
                    Icon::Lock
                } else {
                    Icon::Terminal
                };
                let ink = if on {
                    theme.text_bright
                } else {
                    theme.text_dim
                };
                icons::draw(layer, icon, c, 14.0, ink);
            }
        }
        if let Some(st) = tab.status {
            // the dot at the tile's top-right corner, ringed by the rail
            let d = [r[0] + TILE - 6.0, r[1] + 6.0];
            layer.circle(d, 10.0, theme.ground(theme.bg_chrome));
            status_mark(layer, theme, st, tab.pulse, d);
        }
        if let Some(p) = tab.progress {
            draw_progress(layer, theme, r[0] + 4.0, r[1] + TILE, TILE - 8.0, p);
        }
        hits.push(Hit {
            rect: r,
            target: ClickTarget::TabSelect(i),
        });
        y += TILE_STEP;
    }
    let _ = engine;
}

/// A group's header row: a colour bar, its name and tab count, and a
/// chevron that says whether it is open.
#[allow(clippy::too_many_arguments)]
fn group_row(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    g: &GroupHeader,
    [x0, x1]: [f32; 2],
    y: f32,
    blink_on: bool,
    mouse: Option<(f32, f32)>,
    hits: &mut Vec<Hit>,
) {
    let row = [x0, y, x1 - x0, GROUP_ROW_H];
    if inside(row, mouse) {
        layer.rect(
            [row[0], row[1]],
            [row[2], row[3]],
            theme.text_ui.with_alpha(0.05),
            0.0,
        );
    }
    let mid = y + GROUP_ROW_H / 2.0;
    super::chevron(
        layer,
        [x0 + 14.0, mid],
        3.5,
        if g.collapsed {
            super::Dir::Right
        } else {
            super::Dir::Down
        },
        1.5,
        theme.text_dim,
    );
    layer.rect([x0 + 24.0, mid - 6.0], [3.0, 12.0], g.color, 1.5);
    // up to the count; a name being typed shows its end, where the caret is
    let room = row[2] - 12.0 - 30.0 - 34.0;
    let label = match &g.editing {
        Some(e) => elide_start(engine, e, 12.0, room - 12.0),
        None => elide(engine, &g.name, 12.0, room),
    };
    let b = make_text(engine, &label, 12.0, FONT_SANS, Weight::MEDIUM);
    layer.text(b, x0 + 34.0, mid - 8.0, theme.text_bright);
    if g.editing.is_some() {
        let w = engine.measure(&label, 12.0, FONT_SANS, Weight::MEDIUM);
        layer.bordered(
            [x0 + 30.0, mid - 10.0],
            [(w + 12.0).max(60.0), 20.0],
            Color::TRANSPARENT,
            theme.accent,
            4.0,
            1.0,
        );
        if blink_on {
            layer.rect(
                [x0 + 34.0 + w + 1.0, mid - 7.0],
                [1.5, 14.0],
                theme.accent,
                0.0,
            );
        }
    }
    let count = g.count.to_string();
    let cw = engine.measure(&count, 11.0, FONT_SANS, Weight::MEDIUM);
    let b = make_text(engine, &count, 11.0, FONT_SANS, Weight::MEDIUM);
    layer.text(b, x1 - 12.0 - cw, mid - 7.0, theme.text_muted);
    hits.push(Hit {
        rect: row,
        target: ClickTarget::GroupHeader(g.id),
    });
}

/// A pane row of the panes view, indented under its tab.
#[allow(clippy::too_many_arguments)]
fn pane_row(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    p: &PaneRow,
    [x0, x1]: [f32; 2],
    y: f32,
    mouse: Option<(f32, f32)>,
    hits: &mut Vec<Hit>,
) {
    let row = [x0, y, x1 - x0, PANE_ROW_H];
    // the focused pane: the selected fill (no edge), indented under its tab
    if p.active {
        ui::row(
            layer,
            theme,
            [x0 + 24.0, y + 2.0, x1 - x0 - 30.0, PANE_ROW_H - 4.0],
            true,
            false,
        );
    } else if inside(row, mouse) {
        layer.rect(
            [row[0], row[1]],
            [row[2], row[3]],
            theme.text_ui.with_alpha(0.05),
            0.0,
        );
    }
    let mid = y + PANE_ROW_H / 2.0;
    let mut cx = x0 + 36.0;
    let ink = if p.active {
        theme.text_bright
    } else {
        theme.text_dim
    };
    if p.running {
        glyphs::draw_spinner(layer, [cx + 5.0, mid], 10.0, ink);
        cx += 16.0;
    } else if p.read_only {
        icons::draw(layer, Icon::Lock, [cx + 5.0, mid], 11.0, ink);
        cx += 16.0;
    }
    // the change counts on the current row only: every row of one
    // repository would repeat them
    let diff = p.diff.filter(|_| p.active);
    let stats_x = draw_stats(layer, engine, theme, None, diff, p.pr, x1 - 10.0, mid - 7.0);
    let title = elide(engine, &p.title, 11.5, stats_x - 6.0 - cx);
    let b = make_text(engine, &title, 11.5, FONT_SANS, Weight::NORMAL);
    layer.text(b, cx, mid - 7.5, ink);
    hits.push(Hit {
        rect: row,
        target: ClickTarget::RailPane(p.id),
    });
}

/// One tab's row (filled while current, no edge): its status dot (or what
/// it is: settings, sync, lock, pin), title, and at the right end the
/// current tab's repository `+added −removed` and pull request, where ×
/// shows on hover; under it the directory (mono) and, at the right end,
/// the pane count and branch. Cards: a rounded box inset in the rail's
/// card; Classic: full-width rows over a hairline. A pinned tab's row is
/// one line.
#[allow(clippy::too_many_arguments)]
fn tab_row(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    tab: &TabInfo,
    i: usize,
    is_active: bool,
    row: [f32; 4],
    cards: bool,
    blink_on: bool,
    close_button: TabCloseButton,
    hovered: bool,
    hits: &mut Vec<Hit>,
) {
    let compact = tab.marks.pinned;
    // a grouped tab sits indented under its header, its group's colour
    // along its box's left edge
    let indent = if tab.marks.group_color.is_some() {
        16.0
    } else {
        0.0
    };
    let inset = if cards { ROW_INSET } else { 0.0 };
    let bx = row[0] + inset + indent;
    let boxr = [
        bx,
        row[1] + if cards { 1.0 } else { 0.0 },
        row[0] + row[2] - inset - bx,
        row[3] - if cards { 2.0 } else { 1.0 },
    ];
    // picked for "Group tabs": selected, as the current tab
    ui::row(layer, theme, boxr, is_active || tab.marks.picked, hovered);
    if !cards {
        layer.rect(
            [row[0], row[1] + row[3] - 1.0],
            [row[2], 1.0],
            theme.hairline(),
            0.0,
        );
    }
    if let Some(c) = tab.marks.group_color.or(tab.color) {
        layer.rect([boxr[0], boxr[1]], [2.0, boxr[3]], c, 1.0);
    }
    let pad = if cards { 10.0 } else { 12.0 };
    let lx = bx + pad;
    let right = boxr[0] + boxr[2] - pad;
    let line1 = if compact {
        row[1] + (PIN_ROW_H - 17.0) / 2.0
    } else {
        row[1] + 9.0
    };
    let ink = if is_active {
        theme.text_ui
    } else {
        theme.text_dim
    };
    // the lead mark: the status dot, else what the tab is
    let mark_c = [lx + 4.0, line1 + 8.5];
    let icon = if tab.settings {
        Some((Icon::Settings, ink))
    } else if tab.sync {
        Some((Icon::Sync, theme.accent))
    } else if tab.marks.read_only {
        Some((Icon::Lock, ink))
    } else if compact {
        Some((Icon::Bookmark, ink))
    } else {
        None
    };
    match (tab.status, icon) {
        (Some(st), _) => status_mark(layer, theme, st, tab.pulse, mark_c),
        (None, Some((icon, icon_color))) => icons::draw(layer, icon, mark_c, 12.0, icon_color),
        // nothing to report: the idle dot, coloured by the last command
        (None, None) => layer.circle(mark_c, 8.0, idle_color(theme, tab.last_run)),
    }
    let cx = lx + 14.0;

    // the right end of the first line: the × on hover, a held ⌘'s number,
    // else the current tab's changes and the pull request
    let shows_close = super::tabbar::shows_close(close_button, tab, hovered);
    let close_x = right - 10.0;
    let stats_x = if let Some(h) = &tab.hint {
        let w = engine.measure(h, 11.0, FONT_SANS, Weight::MEDIUM) + 8.0;
        layer.rect(
            [right - w, line1],
            [w, 16.0],
            theme.text_ui.with_alpha(0.09),
            3.0,
        );
        let b = make_text(engine, h, 11.0, FONT_SANS, Weight::MEDIUM);
        layer.text(b, right - w + 4.0, line1 + 0.8, ink);
        right - w
    } else if shows_close {
        super::close_icon(
            layer,
            [close_x + 5.0, line1 + 7.0],
            3.5,
            theme
                .text_muted
                .with_alpha(if is_active { 1.0 } else { 0.7 }),
        );
        hits.push(Hit {
            rect: [close_x - 4.0, line1 - 3.0, 18.0, 20.0],
            target: if tab.settings {
                ClickTarget::SettingsClose
            } else {
                ClickTarget::TabClose(i)
            },
        });
        close_x
    } else {
        let diff = tab
            .marks
            .diff
            .filter(|(a, d)| is_active && !compact && a + d > 0);
        let lead = run_side(theme, tab).filter(|_| !compact);
        draw_stats(
            layer,
            engine,
            theme,
            lead,
            diff,
            tab.marks.pr,
            right,
            line1 + 1.5,
        )
    };

    let title_color = if is_active {
        theme.text_bright
    } else {
        theme.text_ui
    };
    if let Some(edit) = &tab.editing {
        let fw = (stats_x - 4.0 - cx).max(40.0);
        layer.bordered(
            [cx - 4.0, line1 - 2.0],
            [fw, 20.0],
            theme.bg,
            theme.accent,
            4.0,
            1.0,
        );
        // a name wider than the field shows its end, where the caret is
        let edit = &elide_start(engine, edit, 12.5, fw - 12.0);
        let tw = engine.measure(edit, 12.5, FONT_SANS, Weight::NORMAL);
        if tab.editing_selected && !edit.is_empty() {
            layer.rect([cx - 1.0, line1], [tw + 2.0, 16.0], theme.selection, 2.0);
        }
        if !edit.is_empty() {
            let b = make_text(engine, edit, 12.5, FONT_SANS, Weight::NORMAL);
            layer.text(b, cx, line1, theme.text_bright);
        }
        if blink_on {
            layer.rect([cx + tw + 1.0, line1 + 1.0], [1.5, 15.0], theme.accent, 0.0);
        }
    } else {
        let title = elide(engine, &tab.title, 12.5, stats_x - 8.0 - cx);
        let b = make_text(engine, &title, 12.5, FONT_SANS, Weight::NORMAL);
        layer.text(b, cx, line1, title_color);
    }

    if !compact {
        // second line: the directory (mono, muted) on the left; the pane
        // count and the branch at the right end
        let (mut dir, branch) = match tab.subtitle.rsplit_once(" · ") {
            Some((d, b)) => (d.to_string(), b.to_string()),
            None => (tab.subtitle.clone(), String::new()),
        };
        if tab.sync {
            dir.push_str(" · synced");
        }
        let line2 = line1 + 19.0;
        let mut rx = right;
        if !branch.is_empty() {
            let b = mono_elide(engine, &branch, 11.0, (right - lx) * 0.45, false);
            let bw = engine.measure(&b, 11.0, mono_family(), Weight::NORMAL);
            rx -= bw;
            let t = make_text(engine, &b, 11.0, mono_family(), Weight::NORMAL);
            layer.text(t, rx, line2, theme.text_dim);
            rx -= 8.0;
        }
        if tab.panes > 1 {
            let p = format!("{} panes", tab.panes);
            let pw = engine.measure(&p, 11.0, FONT_SANS, Weight::NORMAL);
            rx -= pw;
            let b = make_text(engine, &p, 11.0, FONT_SANS, Weight::NORMAL);
            layer.text(b, rx, line2, theme.text_muted);
            rx -= 8.0;
        }
        let dir = mono_elide(engine, &dir, 11.0, rx - lx, true);
        if !dir.is_empty() {
            let b = make_text(engine, &dir, 11.0, mono_family(), Weight::NORMAL);
            layer.text(b, lx, line2, theme.text_muted);
        }
    }

    if let Some(p) = tab.progress {
        draw_progress(layer, theme, row[0], row[1] + row[3], row[2], p);
    }
    hits.push(Hit {
        rect: row,
        target: ClickTarget::TabSelect(i),
    });
}

/// One overflow line: the hidden tabs' marker (same badge as a row), the
/// label, and a hit that selects the nearest hidden tab so the window
/// slides toward it.
#[allow(clippy::too_many_arguments)]
fn overflow(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    text: &str,
    hidden: &[&TabInfo],
    [x0, x1]: [f32; 2],
    y: f32,
    nearest: usize,
    hits: &mut Vec<Hit>,
) {
    let row = [x0 + 6.0, y, x1 - x0 - 12.0, MORE_H - 4.0];
    let (mx, cy) = (row[0] + 17.5, y + 12.0);
    let mut tx = x0 + 16.0;
    if let Some(status) = hidden_marker(hidden) {
        let st = TabStatus {
            status,
            own: true,
            pane: 0,
        };
        status_mark(layer, theme, st, 1.0, [mx, cy]);
        tx += 20.0;
    }
    let b = make_text(engine, text, 11.0, FONT_SANS, Weight::NORMAL);
    layer.text(b, tx, y + 5.0, theme.text_muted);
    hits.push(Hit {
        rect: row,
        target: ClickTarget::TabSelect(nearest),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uniform(n: usize, active: usize, fits: usize) -> std::ops::Range<usize> {
        // `fits` rows of 10 px fit, with room for the overflow lines (4 px)
        window(&vec![10.0; n], active, fits as f32 * 10.0 + 8.0, 4.0)
    }

    #[test]
    fn the_window_keeps_the_active_row_visible() {
        assert_eq!(uniform(8, 0, 4), 0..4);
        assert_eq!(uniform(8, 3, 4), 0..4);
        let w = uniform(8, 7, 4);
        assert!(w.contains(&7) && w.end == 8, "{w:?}");
        for active in 0..8 {
            let w = uniform(8, active, 3);
            assert!(w.contains(&active), "active {active} in {w:?}");
        }
    }

    #[test]
    fn the_window_shows_everything_that_fits() {
        assert_eq!(window(&[10.0, 10.0, 10.0], 2, 30.0, 4.0), 0..3);
        assert_eq!(window(&[], 0, 30.0, 4.0), 0..0);
        // no room at all still shows the active row
        assert_eq!(window(&[10.0; 5], 3, 0.0, 4.0), 3..4);
        // a stale active index past the end clamps
        assert!(window(&[10.0; 5], 9, 24.0, 4.0).contains(&4));
        // rows of different heights
        let w = window(&[54.0, 28.0, 54.0, 54.0, 54.0], 4, 120.0, 28.0);
        assert!(w.contains(&4), "{w:?}");
    }

    fn tab(status: Option<Status>) -> TabInfo {
        let mut t = TabInfo::plain("");
        t.status = status.map(|status| TabStatus {
            status,
            own: false,
            pane: 1,
        });
        t
    }

    #[test]
    fn overflow_marker_is_the_most_urgent_hidden_status() {
        let (a, b, c) = (
            tab(Some(Status::Done)),
            tab(Some(Status::NeedsYou)),
            tab(Some(Status::Failed)),
        );
        assert_eq!(hidden_marker(&[&a, &b, &c]), Some(Status::NeedsYou));
        let (d, e) = (tab(Some(Status::Activity)), tab(None));
        assert_eq!(hidden_marker(&[&d, &e]), Some(Status::Activity));
        assert_eq!(hidden_marker(&[&e]), None);
    }
}
