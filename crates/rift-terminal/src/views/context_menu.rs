use rift_core::{BlockId, Color, Theme};
use rift_pty::PaneId;
use rift_renderer::glyphon::Weight;
use rift_renderer::{FONT_SANS, Layer, TextEngine};

use crate::views::components::{self as ui, sans};
use crate::views::icons::{self, Icon};

/// Context-menu actions: block actions (right-click a block / ⌃M), tab
/// actions (right-click a tab) and terminal actions (right-click elsewhere).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MenuAction {
    CopyCommand,
    CopyOutput,
    /// The output with its secrets as printed (`mask_secrets` on: copies
    /// are masked otherwise).
    CopyOutputUnmasked,
    CopyBoth,
    CopyCwd,
    CopyBranch,
    Rerun,
    ToggleBookmark,
    ToggleCollapse,
    ScrollTopOfBlock,
    ScrollBottomOfBlock,
    FilterBlock,
    /// Send the block's output to a new command's stdin.
    PipeOutput,
    /// Forget the block's output filter (query and toggles).
    ClearFilter,
    /// Command and output as HTML with the theme's colors (+ plain text).
    CopyHtml,
    /// Command and fenced output as Markdown.
    CopyMarkdown,
    /// Write the block's output to a file.
    SaveOutput,
    /// Compare with the previous finished run of the same command, in the
    /// same directory, in this pane.
    ComparePrevious,
    // a multi-block selection
    /// Put the selected blocks' commands into the input, one per line.
    ReinputCommands,
    /// Compare the two selected blocks' outputs.
    CompareSelected,
    // terminal area
    /// Write the pane's whole buffer (scrollback and screen) to a file.
    ExportBuffer,
    Copy,
    Paste,
    SelectAll,
    SplitRight,
    SplitDown,
    ClearBlocks,
    ClosePane,
    Maximize,
    /// The pane leaves its split for a tab of its own.
    MoveToNewTab,
    /// The pane leaves for a window of its own (shells keep running).
    MovePaneToNewWindow,
    /// Refuse (or allow again) input into the pane.
    ToggleReadOnly,
    /// Start the pane's program again in place.
    RestartPane,
    /// The » button's menu: a toolbar button without room.
    Toolbar(rift_core::ToolbarItem),
    /// The toolbar: Settings › Appearance › Toolbar.
    RearrangeToolbar,
    /// A row that only holds others (a submenu, the colour row).
    Submenu,
    // tab bar (payload: tab index)
    RenameTab(usize),
    DuplicateTab(usize),
    SetTabColor(usize, Option<usize>),
    CloseTab(usize),
    CloseOtherTabs(usize),
    CloseTabsRight(usize),
    /// Pin or unpin the tab.
    PinTab(usize),
    /// Group the tab with the picked ones.
    GroupTabs(usize),
    /// The tab (and the picked ones) joins a group that exists.
    JoinGroup(usize, u64),
    /// The tab leaves its group.
    LeaveGroup(usize),
    // tab group header (payload: group id)
    ToggleGroup(u64),
    RenameGroup(u64),
    Ungroup(u64),
    CloseGroup(u64),
    /// The + button's menu: open profile `.0` (index into the profiles
    /// listed when the menu opened).
    NewTabProfile(usize),
    /// The + button's menu, below its divider.
    OpenSettings,
    OpenPalette,
    OpenAbout,
    /// The tab leaves for a window of its own.
    MoveTabToNewWindow(usize),
    /// The tab moves to another window (tab, that window's place in
    /// opening order).
    MoveTabToWindow(usize, usize),
    // file viewer ⋮
    ViewerInsertPath,
    ViewerCopyPath,
    ViewerCopyContents,
    ViewerFind,
    ViewerRendered(bool),
    ViewerClose,
    // a code review file row's ⋮ (`WindowState::review_menu`: its path);
    // ReviewDiscard is its "Discard Changes…"
    ReviewOpen,
    ReviewStage,
    ReviewDiscard,
    /// The CHANGES section's ⋮: every unstaged change.
    ReviewDiscardAll,
    /// "Send to Agent…" for the code picked when the menu opened (a review
    /// hunk or file, the viewer's lines).
    SendToAgent,
    // a link or file path right-clicked in output (`WindowState::link_menu`)
    LinkOpen,
    LinkCopy,
    LinkReveal,
    /// Ask for tab `.0`'s colour (a name or any `#rrggbb`).
    CustomTabColor(usize),
    /// The pane's sticky command header: minimized ↔ shown.
    ToggleStickyHeader,
    /// A block that printed a Markdown file (`cat README.md`): open that
    /// file in the viewer.
    OpenInViewer,
    // an explorer row right-clicked (`WindowState::explorer_menu`)
    ExplorerOpen,
    ExplorerCopyPath,
    ExplorerCopyRelativePath,
    ExplorerNewFile,
    ExplorerReveal,
    /// The ghost text's hint chip: the key that accepts it.
    AcceptKey(crate::views::editor::AcceptKey),
}

pub struct MenuItem {
    /// Fixed text, or a row built from live state ("Window 2: …").
    pub label: std::borrow::Cow<'static, str>,
    pub action: MenuAction,
    pub enabled: bool,
    /// Draw a divider above this row.
    pub separator: bool,
    /// A bold label (the default profile).
    pub bold: bool,
    /// A Nerd Font glyph in the icon column instead of the action's icon.
    pub glyph: Option<char>,
    /// A program's own icon there instead (Windows: a shell's `.exe`,
    /// `crate::shell_icon`); it wins over `glyph`.
    pub image: Option<crate::shell_icon::Icon>,
    /// One of a choice (a radio item): `Some(true)` is the current one, a
    /// check in the icon column.
    pub radio: Option<bool>,
    /// The rows of its submenu.
    pub children: Vec<MenuItem>,
    /// `children` are colour swatches, drawn in the row itself.
    pub swatches: bool,
}

impl MenuItem {
    pub fn new(label: impl Into<std::borrow::Cow<'static, str>>, action: MenuAction) -> Self {
        MenuItem {
            label: label.into(),
            action,
            enabled: true,
            separator: false,
            bold: false,
            glyph: None,
            image: None,
            radio: None,
            children: Vec::new(),
            swatches: false,
        }
    }

    /// A row that opens `children` beside the menu.
    pub fn submenu(
        label: impl Into<std::borrow::Cow<'static, str>>,
        children: Vec<MenuItem>,
    ) -> Self {
        MenuItem {
            children,
            ..Self::new(label, MenuAction::Submenu)
        }
    }

    /// One row of colour swatches.
    pub fn swatches(
        label: impl Into<std::borrow::Cow<'static, str>>,
        children: Vec<MenuItem>,
    ) -> Self {
        MenuItem {
            swatches: true,
            ..Self::submenu(label, children)
        }
    }

    pub fn image(mut self, image: Option<crate::shell_icon::Icon>) -> Self {
        self.image = image;
        self
    }

    pub fn radio(mut self, checked: bool) -> Self {
        self.radio = Some(checked);
        self
    }

    pub fn bold(mut self, on: bool) -> Self {
        self.bold = on;
        self
    }

    pub fn glyph(mut self, glyph: Option<char>) -> Self {
        self.glyph = glyph;
        self
    }

    pub fn enabled(mut self, on: bool) -> Self {
        self.enabled = on;
        self
    }

    pub fn sep(mut self) -> Self {
        self.separator = true;
        self
    }
}

#[derive(Default)]
pub struct ContextMenuState {
    pub open: bool,
    pub pane: PaneId,
    pub block: BlockId,
    pub pos: (f32, f32),
    pub items: Vec<MenuItem>,
    pub selected: Option<usize>,
    /// The selected row's child (a submenu's row, a colour swatch).
    pub child: Option<usize>,
    /// The row whose submenu is open.
    pub sub: Option<usize>,
    /// The pointer crosses other rows on its way to the open submenu: when
    /// it means the row it is on after all.
    pub settle: Option<std::time::Instant>,
    /// The tabs and windows, in order, that the rows name by their place (a
    /// tab's menu). The menu closes when they change.
    pub places: Option<(Vec<u64>, Vec<winit::window::WindowId>)>,
}

/// How long the pointer may rest on its way to an open submenu.
pub const SETTLE: std::time::Duration = std::time::Duration::from_millis(250);

/// One drawn target of the open menu: item `item`, or its child.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MenuHit {
    pub rect: [f32; 4],
    pub item: usize,
    pub child: Option<usize>,
}

impl MenuHit {
    pub fn contains(&self, (x, y): (f32, f32)) -> bool {
        let r = self.rect;
        x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]
    }
}

/// The hit under the pointer: an open submenu covers the rows under it.
pub fn hit_at(hits: &[MenuHit], at: (f32, f32)) -> Option<MenuHit> {
    hits.iter().rev().find(|h| h.contains(at)).copied()
}

/// What Enter or a click on a row did.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MenuPick {
    Run(MenuAction),
    /// A submenu opened (or a row that does nothing was hit).
    Stay,
}

/// Drop the rows that can do nothing now, and submenus left empty. Copy and
/// Paste stay, dimmed: people look for them at their place. A dropped row's
/// divider goes to the row after it.
fn tidy(items: Vec<MenuItem>) -> Vec<MenuItem> {
    let mut out: Vec<MenuItem> = Vec::with_capacity(items.len());
    let mut divider = false;
    for mut item in items {
        let nested = item.action == MenuAction::Submenu;
        item.children = tidy(std::mem::take(&mut item.children));
        divider |= item.separator;
        let keeps_place = matches!(item.action, MenuAction::Copy | MenuAction::Paste);
        if (nested && item.children.is_empty()) || (!item.enabled && !keeps_place) {
            continue;
        }
        item.separator = std::mem::take(&mut divider) && !out.is_empty();
        out.push(item);
    }
    out
}

impl ContextMenuState {
    /// The open menu of `items`, without the rows that can do nothing.
    pub fn new(pane: PaneId, block: BlockId, pos: (f32, f32), items: Vec<MenuItem>) -> Self {
        Self {
            open: true,
            pane,
            block,
            pos,
            items: tidy(items),
            ..Default::default()
        }
    }

    pub fn close(&mut self) {
        *self = Self::default();
    }

    /// The row (or the child of it) that `hit` names.
    pub fn item(&self, item: usize, child: Option<usize>) -> Option<&MenuItem> {
        let row = self.items.get(item)?;
        match child {
            Some(c) => row.children.get(c),
            None => Some(row),
        }
    }

    /// The pointer is on `hit` (none: on no row). True when that changed
    /// what the menu shows.
    pub fn point(&mut self, hit: Option<MenuHit>) -> bool {
        let before = (self.selected, self.child, self.sub);
        match hit {
            Some(h) => {
                self.selected = Some(h.item);
                self.child = h.child;
                self.sub = self.opens(h.item).then_some(h.item);
            }
            // off the menu: an open submenu keeps its row
            None => {
                self.selected = self.sub;
                self.child = None;
            }
        }
        before != (self.selected, self.child, self.sub)
    }

    fn opens(&self, item: usize) -> bool {
        self.items
            .get(item)
            .is_some_and(|i| !i.children.is_empty() && !i.swatches)
    }

    /// Press row `item` (or its child).
    pub fn pick(&mut self, item: usize, child: Option<usize>) -> MenuPick {
        if child.is_none() && self.opens(item) {
            self.selected = Some(item);
            self.sub = Some(item);
            return MenuPick::Stay;
        }
        match self.item(item, child) {
            Some(i) if i.enabled && i.action != MenuAction::Submenu => MenuPick::Run(i.action),
            _ => MenuPick::Stay,
        }
    }

    /// Enter: press what the keyboard is on; none when nothing is selected.
    pub fn enter(&mut self) -> Option<MenuPick> {
        let item = self.selected?;
        if self.child.is_none() && self.opens(item) {
            self.sideways(1);
            return Some(MenuPick::Stay);
        }
        Some(self.pick(item, self.child))
    }

    /// ↑ / ↓: the next enabled row in `dir`, in the open submenu when the
    /// keyboard is in it.
    pub fn step(&mut self, dir: i64) {
        if let (Some(i), Some(c)) = (self.selected, self.child)
            && self.sub == Some(i)
        {
            self.child = next(&self.items[i].children, Some(c), dir);
            return;
        }
        self.sub = None;
        self.selected = next(&self.items, self.selected, dir);
        // a colour row is entered at its current colour
        self.child = self
            .selected
            .and_then(|i| self.items.get(i))
            .filter(|i| i.swatches)
            .map(|i| {
                let on = i.children.iter().position(|c| c.radio == Some(true));
                on.unwrap_or(0)
            });
    }

    /// Esc: leave the open submenu. False when none is open: the menu
    /// itself closes.
    pub fn escape(&mut self) -> bool {
        let open = self.sub.take().is_some();
        if open {
            self.child = None;
        }
        open
    }

    /// ← / →: into and out of a submenu, or along a colour row.
    pub fn sideways(&mut self, dir: i64) {
        let Some(i) = self.selected else { return };
        if self.items.get(i).is_some_and(|x| x.swatches) {
            self.child = next(&self.items[i].children, self.child, dir);
        } else if dir > 0 && self.opens(i) && self.child.is_none() {
            self.sub = Some(i);
            self.child = next(&self.items[i].children, None, 1);
        } else if dir < 0 && self.sub == Some(i) {
            self.sub = None;
            self.child = None;
        }
    }
}

/// The next enabled row of `items` from `at` in `dir`, wrapping.
fn next(items: &[MenuItem], at: Option<usize>, dir: i64) -> Option<usize> {
    let n = items.len() as i64;
    let mut i = match at {
        Some(s) => s as i64,
        None if dir > 0 => -1,
        None => n,
    };
    for _ in 0..n {
        i = (i + dir).rem_euclid(n);
        if items[i as usize].enabled {
            return Some(i as usize);
        }
    }
    at
}

/// Whether the pointer going from `from` to `to` is on its way to the open
/// submenu (its rows are the hits with a child): it crosses other rows of the
/// menu there, which must not close it.
pub fn heads_to_submenu(hits: &[MenuHit], sub: usize, from: (f32, f32), to: (f32, f32)) -> bool {
    let rows = hits.iter().filter(|h| h.item == sub && h.child.is_some());
    let (mut top, mut bottom, mut left, mut right) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for h in rows {
        top = top.min(h.rect[1]);
        bottom = bottom.max(h.rect[1] + h.rect[3]);
        left = left.min(h.rect[0]);
        right = right.max(h.rect[0] + h.rect[2]);
    }
    if top > bottom {
        return false;
    }
    let edge = if from.0 < left { left } else { right };
    let way = edge - from.0;
    let moved = to.0 - from.0;
    // toward it, and the line on from here meets its side
    if way == 0.0 || moved * way <= 0.0 {
        return false;
    }
    let y = from.1 + (to.1 - from.1) * (way / moved);
    (top - ROW_H..=bottom + ROW_H).contains(&y)
}

/// Spec: context menu, at least 200 px wide, 32 px rows.
pub const MENU_W: f32 = 200.0;
/// The widest a menu grows for a long label and its shortcut; past it a
/// label (a profile's name) ends in … before the shortcut.
const MENU_MAX_W: f32 = 320.0;
pub const ROW_H: f32 = 32.0;
const SEP_H: f32 = 9.0;
/// A colour swatch's cell in the tab menu's colour row, and its disc.
const SWATCH_W: f32 = 26.0;
const SWATCH: f32 = 12.0;

/// The row icon of an action, in the menus with an icon column (the +
/// button's: its profiles carry glyphs).
fn icon(action: MenuAction) -> Option<Icon> {
    Some(match action {
        MenuAction::NewTabProfile(_) => Icon::Terminal,
        MenuAction::OpenSettings => Icon::Settings,
        MenuAction::OpenPalette => Icon::Search,
        MenuAction::OpenAbout => Icon::Info,
        MenuAction::Toolbar(item) => return super::tabbar::toolbar_icon(item),
        _ => return None,
    })
}

/// The keymap actions that open the first nine profiles, in menu order.
pub const PROFILE_ACTIONS: [&str; 9] = [
    "new_tab_profile_1",
    "new_tab_profile_2",
    "new_tab_profile_3",
    "new_tab_profile_4",
    "new_tab_profile_5",
    "new_tab_profile_6",
    "new_tab_profile_7",
    "new_tab_profile_8",
    "new_tab_profile_9",
];

/// Keymap actions whose shortcut a row shows (`Keymap::preferred`): the +
/// button's menu only. A right-click menu shows none; they are in the menu
/// bar, the palette and Settings.
fn shortcut_actions(action: MenuAction) -> &'static [&'static str] {
    match action {
        MenuAction::NewTabProfile(i) => PROFILE_ACTIONS
            .get(i)
            .map(std::slice::from_ref)
            .unwrap_or(&[]),
        MenuAction::OpenSettings => &["open_settings"],
        MenuAction::OpenPalette => &["palette"],
        MenuAction::OpenAbout => &["open_about"],
        _ => &[],
    }
}

/// Rows that throw work away read in the error color. Closing does not: a
/// closed tab comes back with Reopen Closed Tab.
fn destructive(action: MenuAction) -> bool {
    matches!(
        action,
        MenuAction::ReviewDiscard | MenuAction::ReviewDiscardAll
    )
}

/// Whether a menu keeps the icon column: a check, a glyph or a program's
/// icon stands in it.
fn has_icons(items: &[MenuItem]) -> bool {
    items
        .iter()
        .any(|i| i.radio.is_some() || i.glyph.is_some() || i.image.is_some())
        || items.iter().any(|i| {
            matches!(
                i.action,
                MenuAction::NewTabProfile(_) | MenuAction::Toolbar(_)
            )
        })
}

/// A menu's card: where it goes and how tall its rows are.
struct Card {
    rect: [f32; 4],
    row_h: f32,
    sep_h: f32,
    font: f32,
    /// Where the labels start in a row.
    inset: f32,
    shortcuts: Vec<(Option<String>, f32)>,
}

fn weight(item: &MenuItem) -> Weight {
    if item.bold {
        Weight::BOLD
    } else {
        Weight::NORMAL
    }
}

/// Measure the menu of `items`; its corner is still to be placed.
fn measure(
    engine: &mut TextEngine,
    items: &[MenuItem],
    keymap: &rift_core::Keymap,
    [w, h]: [f32; 2],
) -> Card {
    let seps = items.iter().filter(|i| i.separator).count() as f32;
    // rows (and separators) shrink together so a tall menu still fits the
    // window and every item stays reachable
    let natural_h = items.len() as f32 * ROW_H + seps * SEP_H;
    let scale = ((h - 16.0 - 8.0) / natural_h.max(1.0)).clamp(0.5, 1.0);
    let (row_h, sep_h) = (ROW_H * scale, SEP_H * scale);
    let font = if row_h < 24.0 { 12.0 } else { 13.0 };
    let inset = if has_icons(items) { 32.0 } else { 12.0 };
    // each row's shortcut from the live keymap, and its column's width
    let shortcuts: Vec<(Option<String>, f32)> = items
        .iter()
        .map(|item| {
            let keys = shortcut_actions(item.action)
                .iter()
                .find_map(|a| keymap.preferred(a).map(|b| b.label()));
            let kw = keys
                .as_ref()
                .map(|k| engine.measure(k, 11.5, FONT_SANS, Weight::NORMAL) + 12.0)
                // the chevron of a submenu
                .unwrap_or(if item.children.is_empty() { 0.0 } else { 20.0 });
            (keys, kw)
        })
        .collect();
    // wide enough for every label beside its shortcut, within the cap
    let natural_w = items
        .iter()
        .zip(&shortcuts)
        .map(|(item, (_, kw))| {
            if item.swatches {
                return item.children.len() as f32 * SWATCH_W + 16.0;
            }
            engine.measure(&item.label, font, FONT_SANS, weight(item)) + inset + 10.0 + kw + 8.0
        })
        .fold(MENU_W, f32::max);
    let menu_w = natural_w.min(MENU_MAX_W).min((w - 16.0).max(MENU_W));
    let menu_h = items.len() as f32 * row_h + seps * sep_h + 8.0;
    Card {
        rect: [0.0, 0.0, menu_w, menu_h],
        row_h,
        sep_h,
        font,
        inset,
        shortcuts,
    }
}

/// Draw the menu and its open submenu: the label, a check or a glyph where a
/// menu has them, the shortcut in the + button's menu, › on a submenu's row.
/// Returns every drawn target; the submenu's come last.
pub fn render(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    state: &ContextMenuState,
    keymap: &rift_core::Keymap,
    w: f32,
    h: f32,
) -> Vec<MenuHit> {
    let mut card = measure(engine, &state.items, keymap, [w, h]);
    let [_, _, menu_w, menu_h] = card.rect;
    card.rect[0] = state.pos.0.min(w - menu_w - 8.0).max(8.0);
    card.rect[1] = state.pos.1.min(h - menu_h - 8.0).max(8.0);
    let selected = |i: usize, c: Option<usize>| state.selected == Some(i) && c == state.child;
    let mut hits = Vec::new();
    draw_card(layer, engine, theme, &state.items, &card, &mut |i, rect| {
        hits.push(MenuHit {
            rect,
            item: i,
            child: None,
        });
        // the row of an open submenu stays lit while the pointer is in it
        selected(i, None) || state.sub == Some(i)
    });
    // the colour row's swatches
    for (i, item) in state.items.iter().enumerate().filter(|(_, i)| i.swatches) {
        let row = hits[i].rect;
        for (c, swatch) in item.children.iter().enumerate() {
            let cell = [
                row[0] + 4.0 + c as f32 * SWATCH_W,
                row[1] + (row[3] - SWATCH_W) / 2.0,
                SWATCH_W,
                SWATCH_W,
            ];
            let on = swatch.radio == Some(true);
            ui::row(layer, theme, cell, on || selected(i, Some(c)), false);
            let mid = [cell[0] + SWATCH_W / 2.0, cell[1] + SWATCH_W / 2.0];
            match swatch.action {
                MenuAction::SetTabColor(_, Some(k)) => {
                    layer.circle(mid, SWATCH, tab_color(theme, k));
                }
                MenuAction::SetTabColor(_, None) => {
                    let r = [mid[0] - SWATCH / 2.0, mid[1] - SWATCH / 2.0];
                    let size = [SWATCH, SWATCH];
                    layer.bordered(r, size, theme.surface, theme.text_dim, SWATCH / 2.0, 1.5);
                }
                _ => icons::draw(layer, Icon::Plus, mid, 12.0, theme.text_dim),
            }
            hits.push(MenuHit {
                rect: cell,
                item: i,
                child: Some(c),
            });
        }
    }
    // the open submenu, beside its row: on the right, else on the left
    if let Some((p, item)) = state.sub.and_then(|p| Some((p, state.items.get(p)?))) {
        let [mx, _, mw, _] = card.rect;
        let row = hits[p].rect;
        let mut sub = measure(engine, &item.children, keymap, [w, h]);
        let [_, _, sw, sh] = sub.rect;
        let right = mx + mw + 2.0;
        sub.rect[0] = if right + sw + 8.0 <= w {
            right
        } else {
            (mx - 2.0 - sw).max(8.0).min(w - sw - 8.0)
        };
        sub.rect[1] = (row[1] - 4.0).min(h - sh - 8.0).max(8.0);
        draw_card(
            layer,
            engine,
            theme,
            &item.children,
            &sub,
            &mut |c, rect| {
                hits.push(MenuHit {
                    rect,
                    item: p,
                    child: Some(c),
                });
                selected(p, Some(c))
            },
        );
    }
    hits
}

/// One menu card with its rows. `row` gets each row's index and rect and says
/// whether it is selected.
fn draw_card(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    items: &[MenuItem],
    card: &Card,
    row: &mut dyn FnMut(usize, [f32; 4]) -> bool,
) {
    let [x, y, menu_w, menu_h] = card.rect;
    let (row_h, font) = (card.row_h, card.font);
    layer.shadow(
        [x, y + 6.0],
        [menu_w, menu_h],
        Color::BLACK.with_alpha(if theme.is_light() { 0.25 } else { 0.5 }),
        4.0,
        14.0,
    );
    let edge = theme.border;
    layer.bordered([x, y], [menu_w, menu_h], theme.surface, edge, 4.0, 1.0);

    let mut ry = y + 4.0;
    for (i, item) in items.iter().enumerate() {
        if item.separator {
            layer.hline(x + 8.0, ry + card.sep_h / 2.0, menu_w - 16.0, 1.0, edge);
            ry += card.sep_h;
        }
        let rect = [x + 4.0, ry, menu_w - 8.0, row_h];
        ry += row_h;
        let selected = row(i, rect) && item.enabled && !item.swatches;
        if item.swatches {
            continue;
        }
        ui::row(layer, theme, rect, selected, false);
        let color = if !item.enabled {
            theme.text_muted.with_alpha(0.6)
        } else if destructive(item.action) {
            theme.error
        } else {
            ui::row_ink(theme, selected)
        };
        let cy = rect[1] + row_h / 2.0;
        let mark = [rect[0] + 16.0, cy];
        if item.radio == Some(true) {
            icons::draw(layer, Icon::Check, mark, 14.0, theme.accent);
        } else if let Some((key, rgba)) = &item.image {
            let px = crate::shell_icon::PX;
            layer.sprites.push(rift_renderer::Sprite {
                key: *key,
                rgba: rgba.clone(),
                size: [px, px],
                rect: [rect[0] + 8.0, cy - 8.0, 16.0, 16.0],
                src: [0.0, 0.0, px as f32, px as f32],
                clip: rect,
                under_text: true,
            });
        } else if let Some(g) = item.glyph {
            crate::views::glyphs::draw(layer, engine, g, mark, 14.0, theme.text_dim);
        } else if let Some(icon) = icon(item.action) {
            icons::draw(layer, icon, mark, 14.0, theme.text_dim);
        } else if item.action == MenuAction::Toolbar(rift_core::ToolbarItem::Review) {
            super::tabbar::draw_plus_minus(layer, mark, theme.text_dim);
        }
        let (keys, kw) = &card.shortcuts[i];
        // a long label (a profile's name) ends in … before the shortcut
        // (half a pixel more: the widest label fits its menu exactly, and
        // rounding must not cut it)
        let room = rect[2] - card.inset - 10.0 - kw + 0.5;
        let label = super::palette::elide_to(engine, &item.label, font, FONT_SANS, room);
        layer.text(
            sans(engine, &label, font, weight(item)),
            rect[0] + card.inset,
            rect[1] + (row_h - font * 1.35) / 2.0,
            color,
        );
        if !item.children.is_empty() {
            let c = [rect[0] + rect[2] - 14.0, cy];
            icons::draw(layer, Icon::ChevronRight, c, 12.0, theme.text_dim);
        }
        if let Some(keys) = keys {
            layer.text(
                sans(engine, keys, 11.5, Weight::NORMAL),
                rect[0] + rect[2] - 10.0 - (kw - 12.0),
                cy - 7.8,
                theme.text_dim,
            );
        }
    }
}

/// Render color of tab color `i` (see `state::TAB_COLORS`), from the theme's
/// bright ANSI palette so it follows the theme.
pub fn tab_color(theme: &Theme, i: usize) -> Color {
    // red green yellow blue magenta cyan → ANSI 9..=14
    theme.ansi[9 + i.min(5)]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menu() -> ContextMenuState {
        let swatch = |k| MenuItem::new("c", MenuAction::SetTabColor(0, k));
        ContextMenuState::new(
            0,
            0,
            (0.0, 0.0),
            vec![
                MenuItem::new("Copy", MenuAction::Copy).enabled(false),
                MenuItem::new("Restart Pane", MenuAction::RestartPane)
                    .enabled(false)
                    .sep(),
                MenuItem::new("Close Pane", MenuAction::ClosePane),
                MenuItem::submenu(
                    "More",
                    vec![
                        MenuItem::new("a", MenuAction::ExportBuffer),
                        MenuItem::new("b", MenuAction::SelectAll),
                    ],
                ),
                MenuItem::submenu("Empty", vec![]),
                MenuItem::swatches(
                    "Color",
                    vec![swatch(None), swatch(Some(0)).radio(true), swatch(Some(1))],
                ),
            ],
        )
    }

    #[test]
    fn rows_that_do_nothing_go_away_and_leave_their_divider() {
        let m = menu();
        let labels: Vec<_> = m.items.iter().map(|i| i.label.as_ref()).collect();
        assert_eq!(labels, ["Copy", "Close Pane", "More", "Color"]);
        assert!(!m.items[0].enabled, "Copy keeps its place, dimmed");
        assert!(m.items[1].separator);
    }

    #[test]
    fn the_keyboard_goes_through_a_submenu_and_a_colour_row() {
        let mut m = menu();
        assert_eq!(m.enter(), None);
        m.step(1);
        assert_eq!(m.selected, Some(1), "past the dimmed Copy");
        assert_eq!(m.enter(), Some(MenuPick::Run(MenuAction::ClosePane)));
        m.step(1);
        // Enter on a submenu's row goes into it
        assert_eq!(m.enter(), Some(MenuPick::Stay));
        assert_eq!((m.sub, m.child), (Some(2), Some(0)));
        m.step(-1);
        assert_eq!(m.child, Some(1), "↑ wraps inside the submenu");
        assert_eq!(m.enter(), Some(MenuPick::Run(MenuAction::SelectAll)));
        m.sideways(-1);
        assert_eq!((m.selected, m.sub, m.child), (Some(2), None, None));
        m.step(1);
        assert_eq!((m.selected, m.child), (Some(3), Some(1)), "at its colour");
        m.sideways(1);
        assert_eq!(
            m.enter(),
            Some(MenuPick::Run(MenuAction::SetTabColor(0, Some(1))))
        );
        m.step(1);
        assert_eq!((m.selected, m.child), (Some(1), None));
    }

    #[test]
    fn escape_leaves_the_submenu_before_the_menu() {
        let mut m = menu();
        m.selected = Some(2);
        m.sideways(1);
        assert_eq!((m.sub, m.child), (Some(2), Some(0)));
        assert!(m.escape());
        assert_eq!((m.selected, m.sub, m.child), (Some(2), None, None));
        assert!(m.open && !m.escape(), "the next Esc is the menu's");
        // a colour row is no submenu
        m.step(1);
        assert_eq!(m.child, Some(1));
        assert!(!m.escape());
    }

    #[test]
    fn the_pointer_reaches_an_open_submenu_across_other_rows() {
        let row = |y, item, child, x| MenuHit {
            rect: [x, y, 100.0, 32.0],
            item,
            child,
        };
        let hits = [
            row(0.0, 0, None, 0.0),
            row(32.0, 1, None, 0.0),
            row(0.0, 0, Some(0), 104.0),
            row(32.0, 0, Some(1), 104.0),
        ];
        let from = (50.0, 16.0);
        assert!(heads_to_submenu(&hits, 0, from, (60.0, 20.0)));
        // straight down, or away from it: the row under the pointer wins
        assert!(!heads_to_submenu(&hits, 0, from, (50.0, 40.0)));
        assert!(!heads_to_submenu(&hits, 0, from, (40.0, 20.0)));
        assert!(!heads_to_submenu(&hits, 0, from, (51.0, 60.0)));
    }

    #[test]
    fn a_submenu_stays_in_the_window_on_either_side() {
        let Some(mut engine) = crate::views::ai_limits::tests::engine() else {
            return;
        };
        let theme = Theme::default();
        let keymap = rift_core::Keymap::from_overrides(&Default::default());
        for (w, x) in [(900.0, 100.0), (900.0, 880.0), (320.0, 60.0)] {
            let mut m = menu();
            m.pos = (x, 380.0);
            m.point(Some(MenuHit {
                rect: [0.0; 4],
                item: 2,
                child: None,
            }));
            let mut layer = Layer::default();
            let hits = render(&mut layer, &mut engine, &theme, &m, &keymap, w, 400.0);
            assert_eq!(hits.len(), 4 + 3 + 2);
            for h in &hits {
                let r = h.rect;
                assert!(r[0] >= 8.0 && r[0] + r[2] <= w - 8.0, "{w}: {r:?}");
                assert!(r[1] >= 8.0 && r[1] + r[3] <= 392.0, "{w}: {r:?}");
            }
        }
    }
}
