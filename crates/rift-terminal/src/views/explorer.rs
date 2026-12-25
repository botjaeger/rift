//! File explorer: a left panel with the active pane's project as a lazily
//! expanded tree (`rift_core::fs_tree`), tinted by git status from the
//! review model. Click a folder to expand it, a file to open it in the
//! viewer; ⌥-click inserts the path into the command line.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use rift_core::fs_tree::{self, Listing};
use rift_core::{Color, Theme};
use rift_renderer::glyphon::{TextBounds, Weight};
use rift_renderer::{FONT_SANS, Layer, TextEngine};

use crate::views::components as ui;
use crate::views::icons::{self, Icon};

pub const EXPLORER_W: f32 = 260.0;
/// The panel's title row (spec: `h-8`, a pane card head).
pub const HEADER_H: f32 = 32.0;
/// The folder-and-branch row under it (`py-2`, 12 px mono).
const SUB_H: f32 = 32.0;
/// A tree row's pitch: a 28 px row (`h-7`) and 2 px between rows.
pub const ROW_H: f32 = 30.0;
const ROW_FILL: f32 = 28.0;
/// Space around the rows inside the body (`py-1.5 px-1.5`).
const LIST_PAD: f32 = 6.0;
/// One tree level (a file inside a folder: `pl-5` → `pl-7`).
const INDENT: f32 = 8.0;
/// A folder row's chevron and a file row's icon, from the row's left.
const DIR_X: f32 = 8.0;
const FILE_X: f32 = 20.0;
const ICON_GAP: f32 = 6.0;
/// The chrome's side inset (`px-chrome-x`).
const CHROME_X: f32 = 12.0;
/// The title's size (`title-pane`).
const TITLE: f32 = 12.0;

#[derive(Default)]
pub struct ExplorerState {
    pub open: bool,
    /// The panel sits right of the panes (its button's side): the classic
    /// edge line goes on its left.
    pub on_right: bool,
    /// Keyboard focus is in the tree (arrows, Enter, Esc).
    pub focused: bool,
    pub root: Option<PathBuf>,
    last_cwd: Option<PathBuf>,
    repo: Option<git2::Repository>,
    pub expanded: HashSet<PathBuf>,
    children: HashMap<PathBuf, Listing>,
    /// Pages of `fs_tree::MAX_ENTRIES` entries each folder shows (default 1);
    /// the "Show more" row adds one.
    pages: HashMap<PathBuf, usize>,
    pub selected: Option<PathBuf>,
    /// Vertical scroll (logical px, ≥ 0).
    pub scroll: f32,
    pub view_h: f32,
    /// Visible tree of the last frame, in order: files and folders only
    /// (indices of `ExplorerHit::Row`).
    pub rows: Vec<Row>,
    /// What the body draws, top to bottom: `rows` interleaved with notices.
    lines: Vec<Line>,
    /// Git status per repository-relative path, and folders holding
    /// changes (from the review model).
    statuses: HashMap<String, char>,
    dirty_dirs: HashSet<String>,
    /// List dotfiles (`explorer_hidden_files`).
    show_hidden: bool,
    /// The repository's current branch, beside the folder (none outside a
    /// repository or on a detached head).
    branch: Option<String>,
    /// What the review says of a repository this panel cannot read itself
    /// (inside WSL).
    known: Option<Known>,
}

/// A repository's branch and ignored files, from its review.
struct Known {
    root: PathBuf,
    branch: Option<String>,
    ignored: HashSet<String>,
}

#[derive(Debug, Clone)]
pub struct Row {
    pub path: PathBuf,
    pub name: String,
    pub depth: usize,
    pub is_dir: bool,
    /// The "Show more" row closing a cut listing; `path` is `MORE_NAME`
    /// inside the folder it extends.
    pub more: bool,
}

/// File name of a "Show more" row: a NUL cannot be in a real name.
const MORE_NAME: &str = "\0more";

/// One drawn line of the tree body.
#[derive(Debug, Clone, PartialEq)]
enum Line {
    /// Index into `rows`.
    Row(usize),
    /// A muted, non-actionable line: a folder that could not be read
    /// (the read error), or a listing cut at `fs_tree::MAX_ENTRIES`.
    Notice { depth: usize, text: String },
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExplorerHit {
    Row(usize),
    Refresh,
    Collapse,
    Close,
}

impl ExplorerState {
    /// Point the tree at the project containing `cwd`; a new root resets it.
    /// True when the root changed.
    pub fn follow(&mut self, cwd: &Path) -> bool {
        if self.last_cwd.as_deref() == Some(cwd) {
            return false;
        }
        self.last_cwd = Some(cwd.to_path_buf());
        let root = fs_tree::root_for(cwd);
        if self.root.as_deref() == Some(root.as_path()) {
            return false;
        }
        self.root = Some(root);
        self.read_repo();
        self.expanded.clear();
        self.children.clear();
        self.pages.clear();
        self.selected = None;
        self.scroll = 0.0;
        true
    }

    pub fn set_statuses(&mut self, statuses: HashMap<String, char>, dirty_dirs: HashSet<String>) {
        self.statuses = statuses;
        self.dirty_dirs = dirty_dirs;
    }

    /// Re-read every listing (after a command, a git write, ↻).
    pub fn refresh(&mut self) {
        self.children.clear();
        self.read_repo();
    }

    fn read_repo(&mut self) {
        if let Some(root) = &self.root {
            self.repo = fs_tree::repo_for(root);
            self.branch = branch_of(self.repo.as_ref()).or_else(|| {
                self.known
                    .as_ref()
                    .filter(|k| k.root == *root)?
                    .branch
                    .clone()
            });
        }
    }

    /// Take from `review` what this panel cannot read of its repository.
    pub fn set_known(&mut self, review: &rift_core::review::Review) {
        self.known = review.ignored.clone().map(|ignored| Known {
            root: review.root.clone(),
            // a detached head is no branch
            branch: review
                .branches
                .as_ref()
                .is_some_and(|(_, all)| all.contains(&review.branch))
                .then(|| review.branch.clone()),
            ignored,
        });
    }

    /// The root folder itself could not be read: why ("Permission denied").
    pub fn root_error(&self) -> Option<&str> {
        match self.lines.as_slice() {
            [Line::Notice { depth: 0, text }] if self.rows.is_empty() && self.root.is_some() => {
                Some(text)
            }
            _ => None,
        }
    }

    /// Show or hide dotfiles; a change re-reads the listings.
    pub fn set_show_hidden(&mut self, show: bool) {
        if self.show_hidden != show {
            self.show_hidden = show;
            self.children.clear();
            // a hidden selection would leave the keyboard on no row
            if !show
                && let (Some(root), Some(sel)) = (&self.root, &self.selected)
                && sel
                    .strip_prefix(root)
                    .is_ok_and(|rel| rel.iter().any(|c| c.to_string_lossy().starts_with('.')))
            {
                self.selected = None;
            }
        }
    }

    fn listing(&mut self, dir: &Path) -> &Listing {
        if !self.children.contains_key(dir) {
            let limit = self.pages.get(dir).copied().unwrap_or(1) * fs_tree::MAX_ENTRIES;
            let known = self.known.as_ref().filter(|k| dir.starts_with(&k.root));
            let list = match known {
                Some(k) => {
                    fs_tree::listing_known(dir, &k.root, &k.ignored, self.show_hidden, limit)
                }
                None => fs_tree::listing_limit(dir, self.repo.as_ref(), self.show_hidden, limit),
            };
            self.children.insert(dir.to_path_buf(), list);
        }
        &self.children[dir]
    }

    /// Flatten the expanded tree into `rows` (files and folders) and `lines`
    /// (what is drawn, top to bottom: rows plus notices).
    pub fn rebuild_rows(&mut self) {
        let mut rows = Vec::new();
        let mut lines = Vec::new();
        if let Some(root) = self.root.clone() {
            self.walk(&root, 0, &mut rows, &mut lines);
        }
        self.rows = rows;
        self.lines = lines;
    }

    fn walk(&mut self, dir: &Path, depth: usize, rows: &mut Vec<Row>, lines: &mut Vec<Line>) {
        let Listing {
            entries,
            error,
            truncated,
            scan_capped,
        } = self.listing(dir).clone();
        if let Some(error) = error {
            // "Permission denied (os error 13)" → "Permission denied"
            let text = match error.find(" (os error") {
                Some(cut) => error[..cut].to_string(),
                None => error,
            };
            lines.push(Line::Notice { depth, text });
            return;
        }
        for e in entries {
            let open = e.is_dir && self.expanded.contains(&e.path);
            lines.push(Line::Row(rows.len()));
            rows.push(Row {
                path: e.path.clone(),
                name: e.name,
                depth,
                is_dir: e.is_dir,
                more: false,
            });
            if open {
                self.walk(&e.path, depth + 1, rows, lines);
            }
        }
        if truncated {
            // a real row: arrows, Enter and a click all reach it
            lines.push(Line::Row(rows.len()));
            rows.push(Row {
                path: dir.join(MORE_NAME),
                name: format!("Show {} more entries", fs_tree::MAX_ENTRIES),
                depth,
                is_dir: false,
                more: true,
            });
        }
        if scan_capped && !truncated {
            lines.push(Line::Notice {
                depth,
                text: format!("Only the first {} entries are listed", fs_tree::MAX_SCAN),
            });
        }
    }

    /// Show one more page of the folder a "Show more" row closes.
    pub fn show_more(&mut self, more_row: &Path) {
        if let Some(dir) = more_row.parent() {
            let pages = self.pages.entry(dir.to_path_buf()).or_insert(1);
            *pages += 1;
            let first_new = (*pages - 1) * fs_tree::MAX_ENTRIES;
            self.children.remove(dir);
            // the selection moves to the first entry the page revealed
            if let Some(e) = self.listing(dir).entries.get(first_new) {
                self.selected = Some(e.path.clone());
            }
        }
    }

    /// Text of the notice lines (unreadable or cut folders), top to bottom.
    pub fn notices(&self) -> impl Iterator<Item = &str> {
        self.lines.iter().filter_map(|l| match l {
            Line::Notice { text, .. } => Some(text.as_str()),
            Line::Row(_) => None,
        })
    }

    /// Drawn position of file row `i` (rows and notices interleave).
    fn line_of(&self, i: usize) -> usize {
        self.lines
            .iter()
            .position(|l| *l == Line::Row(i))
            .unwrap_or(i)
    }

    pub fn toggle(&mut self, path: &Path) {
        if !self.expanded.remove(path) {
            self.expanded.insert(path.to_path_buf());
        }
    }

    pub fn collapse_all(&mut self) {
        self.expanded.clear();
        self.scroll = 0.0;
    }

    pub fn scroll_by(&mut self, px: f32) {
        let max = (self.lines.len() as f32 * ROW_H - self.view_h + 2.0 * LIST_PAD).max(0.0);
        self.scroll = (self.scroll + px).clamp(0.0, max);
    }

    fn selected_index(&self) -> Option<usize> {
        let sel = self.selected.as_ref()?;
        self.rows.iter().position(|r| &r.path == sel)
    }

    /// Arrow-key move; keeps the selection on screen.
    pub fn move_selection(&mut self, delta: isize) {
        if self.rows.is_empty() {
            return;
        }
        let next = match self.selected_index() {
            Some(i) => (i as isize + delta).clamp(0, self.rows.len() as isize - 1) as usize,
            None => 0,
        };
        self.selected = Some(self.rows[next].path.clone());
        self.reveal(next);
    }

    fn reveal(&mut self, i: usize) {
        // rows start 4 px below the body's top (see `render`)
        let top = LIST_PAD + self.line_of(i) as f32 * ROW_H;
        if top < self.scroll {
            self.scroll = top - LIST_PAD;
        } else if top + ROW_H > self.scroll + self.view_h {
            self.scroll = top + ROW_H - self.view_h;
        }
    }

    /// ← on a selection: collapse it, or jump to its parent folder.
    pub fn left(&mut self) {
        let Some(i) = self.selected_index() else {
            return;
        };
        let row = self.rows[i].clone();
        if row.is_dir && self.expanded.remove(&row.path) {
            return;
        }
        if let Some(parent) = row.path.parent()
            && let Some(p) = self.rows.iter().position(|r| r.path == parent)
        {
            self.selected = Some(parent.to_path_buf());
            self.reveal(p);
        }
    }

    /// → on a folder: expand it.
    pub fn right(&mut self) {
        if let Some(i) = self.selected_index()
            && self.rows[i].is_dir
        {
            self.expanded.insert(self.rows[i].path.clone());
        }
    }

    pub fn selected_row(&self) -> Option<&Row> {
        self.rows.get(self.selected_index()?)
    }
}

/// The branch `repo` is on.
fn branch_of(repo: Option<&git2::Repository>) -> Option<String> {
    let head = repo?.head().ok()?;
    if !head.is_branch() {
        return None;
    }
    head.shorthand().ok().map(str::to_string)
}

/// Git status color (meaning, not decoration).
pub fn status_color(theme: &Theme, status: char) -> Color {
    match status {
        'A' | '?' => theme.success,
        'D' | 'U' => theme.error,
        _ => theme.warning,
    }
}

/// Draw the panel into `rect` = [x, y, w, h]; returns click targets.
/// `framed`: the caller drew its card (the cards layout); Classic docks it
/// flush with a 1 px edge toward the panes.
#[allow(clippy::too_many_arguments)]
pub fn render(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    state: &mut ExplorerState,
    rect: [f32; 4],
    framed: bool,
) -> Vec<([f32; 4], ExplorerHit)> {
    let [x, y, w, h] = rect;
    let mut hits = Vec::new();
    if !framed {
        layer.rect([x, y], [w, h], theme.card(), 0.0);
        let edge = if state.on_right { x } else { x + w - 1.0 };
        layer.rect([edge, y], [1.0, h], theme.border, 0.0);
    }
    // the edge line's side stays clear of the content
    let (x, w) = if framed {
        (x, w)
    } else if state.on_right {
        (x + 1.0, w - 1.0)
    } else {
        (x, w - 1.0)
    };
    state.rebuild_rows();
    let loading = state.root.is_none();
    let root_error = state.root_error().map(str::to_string);

    // ── header: icon, "Files", collapse all, refresh, close ──
    let cy = y + HEADER_H / 2.0;
    let px = x + CHROME_X;
    if loading {
        super::glyphs::draw_spinner(layer, [px + 6.0, cy], 14.0, theme.accent);
    } else if root_error.is_some() {
        icons::draw(layer, Icon::Lock, [px + 6.0, cy], 12.0, theme.error);
    } else {
        icons::draw(layer, Icon::Folder, [px + 6.0, cy], 12.0, theme.text_dim);
    }
    layer.text(
        ui::sans(engine, "Files", TITLE, Weight::MEDIUM),
        px + 20.0,
        ui::text_top(y, HEADER_H, TITLE),
        theme.text_bright,
    );
    let close_c = [x + w - CHROME_X - ui::ICON_BUTTON / 2.0, cy];
    let mut buttons = vec![(Icon::Close, ExplorerHit::Close)];
    if !loading && root_error.is_none() {
        buttons.push((Icon::Refresh, ExplorerHit::Refresh));
        if !state.expanded.is_empty() {
            buttons.push((Icon::ChevronUp, ExplorerHit::Collapse));
        }
    }
    for (k, (icon, hit)) in buttons.into_iter().enumerate() {
        let c = [close_c[0] - k as f32 * (ui::ICON_BUTTON + 4.0), cy];
        let r = ui::icon_button(layer, theme, c, icon, 12.0, ui::State::default());
        hits.push((r, hit));
    }
    layer.hline(x, y + HEADER_H, w, 1.0, theme.hairline());

    // ── where: the folder and its branch ──
    let sub_y = y + HEADER_H + 1.0;
    let mono = rift_renderer::mono_family();
    let branch = if loading {
        Some(("Reading…".to_string(), theme.accent))
    } else if root_error.is_none() {
        state.branch.clone().map(|b| (b, theme.text_muted))
    } else {
        None
    };
    let branch_w = branch.as_ref().map_or(0.0, |(b, _)| {
        engine.measure(b, ui::UI_XS, FONT_SANS, Weight::MEDIUM)
    });
    let where_ = state
        .root
        .as_deref()
        .or(state.last_cwd.as_deref())
        .map(|p| super::editor::shorten_cwd(&p.to_string_lossy()))
        .unwrap_or_default();
    let room = (w - 2.0 * CHROME_X - branch_w - 8.0).max(0.0);
    let where_ = super::editor::elide_head(&where_, room, |t| {
        engine.measure(t, ui::UI_SM, mono, Weight::NORMAL)
    });
    layer.text(
        ui::mono(engine, &where_, ui::UI_SM, Weight::NORMAL),
        px,
        ui::text_top(sub_y, SUB_H, ui::UI_SM),
        theme.text_dim,
    );
    if let Some((b, ink)) = &branch {
        layer.text(
            ui::sans(engine, b, ui::UI_XS, Weight::MEDIUM),
            (x + w - CHROME_X - branch_w).round(),
            ui::text_top(sub_y, SUB_H, ui::UI_XS),
            *ink,
        );
    }
    layer.hline(x, sub_y + SUB_H, w, 1.0, theme.hairline());

    let body_top = sub_y + SUB_H + 1.0;
    let body_h = (y + h - body_top).max(0.0);
    state.view_h = body_h;
    let body = [x, body_top, w, body_h];

    // ── states the tree cannot show ──
    if loading {
        // the shell has not reported its folder yet: 20 px skeleton rows
        for (k, (indent, bw)) in [
            (0.0, 173.0),
            (16.0, 153.0),
            (0.0, 184.0),
            (0.0, 115.0),
            (0.0, 138.0),
        ]
        .into_iter()
        .enumerate()
        {
            let ry = body_top + LIST_PAD + 6.0 + k as f32 * ROW_H;
            if ry + 20.0 > y + h {
                break;
            }
            let bw = f32::min(bw, w - 2.0 * CHROME_X - indent);
            let pulse = 0.7 + 0.3 * (super::glyphs::anim_secs() * std::f32::consts::PI).sin();
            layer.rect(
                [px + indent, ry],
                [bw, 20.0],
                theme.band().with_alpha(theme.band().a * pulse),
                ui::RADIUS,
            );
        }
        return hits;
    }
    if let Some(error) = root_error {
        let retry = ui::Button::new("Retry", ui::ButtonKind::Secondary).icon(Icon::Refresh);
        let message = format!("{error} reading this directory.");
        if let Some(r) = ui::empty_state(
            layer,
            engine,
            theme,
            body,
            Icon::Alert,
            theme.error,
            "Folder can't be read",
            &message,
            Some(&retry),
        ) {
            hits.push((r, ExplorerHit::Refresh));
        }
        return hits;
    }
    if state.lines.is_empty() {
        ui::empty_state(
            layer,
            engine,
            theme,
            body,
            Icon::Folder,
            theme.text_dim,
            "Empty folder",
            "This directory has no files or subdirectories yet.",
            None,
        );
        return hits;
    }

    // ── tree: only rows on screen are shaped ──
    state.scroll_by(0.0);
    let bounds = TextBounds {
        left: x as i32,
        top: body_top as i32,
        right: (x + w - 8.0) as i32,
        bottom: (y + h) as i32,
    };
    let root = state.root.clone().unwrap_or_default();
    let first = (state.scroll / ROW_H).floor() as usize;
    let last = ((state.scroll + body_h) / ROW_H).ceil() as usize + 1;
    // rows scrolled half under the header are cut at the body's edge
    layer.set_clip(Some(([x, body_top, w, body_h], 0.0)));
    let rx = x + LIST_PAD;
    let rw = w - 2.0 * LIST_PAD;
    let status_right = rx + rw - 8.0;
    for (li, line) in state.lines.iter().enumerate().take(last).skip(first) {
        let ry = body_top + LIST_PAD + li as f32 * ROW_H - state.scroll;
        let ty = ui::text_top(ry, ROW_FILL, ui::UI_SM);
        let cy = ry + ROW_FILL / 2.0;
        let i = match line {
            Line::Row(i) => *i,
            // muted, no hit: never actionable as a file
            Line::Notice { depth, text, .. } => {
                layer.text_clipped(
                    ui::sans(engine, text, ui::UI_SM, Weight::NORMAL),
                    rx + FILE_X + *depth as f32 * INDENT,
                    ty,
                    theme.text_muted,
                    bounds,
                );
                continue;
            }
        };
        let row = &state.rows[i];
        let row_rect = [rx, ry, rw, ROW_FILL];
        let selected = state.selected.as_ref() == Some(&row.path);
        if selected {
            // quads can't be clipped: keep the row inside the body; the
            // shared selected row, the hover fill while the tree is unfocused
            let top = ry.max(body_top);
            let bottom = (ry + ROW_FILL).min(y + h);
            if bottom > top {
                let r = [rx, top, rw, bottom - top];
                ui::row(layer, theme, r, state.focused, !state.focused);
            }
        }
        let key = fs_tree::rel_key(&root, &row.path).unwrap_or_default();
        let status = state.statuses.get(&key).copied();
        let dirty = row.is_dir && state.dirty_dirs.contains(&key);
        let indent = row.depth as f32 * INDENT;
        let push_hit = |hits: &mut Vec<([f32; 4], ExplorerHit)>| {
            if ry + ROW_FILL > body_top {
                let top = ry.max(body_top);
                hits.push((
                    [row_rect[0], top, row_rect[2], ry + ROW_FILL - top],
                    ExplorerHit::Row(i),
                ));
            }
        };
        if row.more {
            // "Show more": an accent action line, no file icon
            layer.text_clipped(
                ui::sans(engine, &row.name, ui::UI_SM, Weight::MEDIUM),
                rx + FILE_X + indent,
                ty,
                theme.accent,
                bounds,
            );
            push_hit(&mut hits);
            continue;
        }
        let name_color = match status {
            Some(s) => status_color(theme, s),
            None if row.is_dir || selected => theme.text_bright,
            None => theme.text_ui,
        };
        let icon_visible = cy - 6.0 >= body_top && cy + 6.0 <= y + h;
        // a folder: chevron, folder icon; a file: its icon at the file inset
        let icon_x = if row.is_dir {
            if icon_visible {
                icons::draw(
                    layer,
                    if state.expanded.contains(&row.path) {
                        Icon::ChevronDown
                    } else {
                        Icon::ChevronRight
                    },
                    [rx + DIR_X + indent + 6.0, cy],
                    11.0,
                    theme.text_dim,
                );
            }
            rx + DIR_X + indent + 12.0 + ICON_GAP
        } else {
            rx + FILE_X + indent
        };
        if icon_visible {
            icons::draw(
                layer,
                if row.is_dir { Icon::Folder } else { Icon::File },
                [icon_x + 6.0, cy],
                12.0,
                if row.is_dir {
                    theme.ansi[4]
                } else if status.is_some() {
                    name_color
                } else {
                    theme.text_dim
                },
            );
        }
        layer.text_clipped(
            ui::mono(engine, &row.name, ui::UI_SM, Weight::NORMAL),
            icon_x + 12.0 + ICON_GAP,
            ty,
            name_color,
            bounds,
        );
        if let Some(s) = status {
            let letter = if s == '?' { 'U' } else { s }.to_string();
            let lw = engine.measure(&letter, ui::UI_XS, mono, Weight::NORMAL);
            layer.text_clipped(
                ui::mono(engine, &letter, ui::UI_XS, Weight::NORMAL),
                (status_right - lw).round(),
                ui::text_top(ry, ROW_FILL, ui::UI_XS),
                status_color(theme, s),
                bounds,
            );
        } else if dirty && cy - 3.0 > body_top && cy + 3.0 < y + h {
            layer.circle([status_right - 3.0, cy], 6.0, theme.warning);
        }
        push_hit(&mut hits);
    }
    layer.set_clip(None);
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rift-explorer-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn state_at(root: &Path) -> ExplorerState {
        let mut s = ExplorerState::default();
        s.follow(root);
        // a scratch dir under /tmp is never inside a repository, but pin it
        s.root = Some(root.to_path_buf());
        s.repo = None;
        s
    }

    #[cfg(unix)]
    #[test]
    fn an_unreadable_folder_shows_its_error_not_an_empty_folder() {
        use std::os::unix::fs::PermissionsExt;
        let root = scratch("denied");
        let locked = root.join("locked");
        std::fs::create_dir(&locked).unwrap();
        std::fs::write(root.join("a.txt"), "").unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
        let readable = std::fs::read_dir(&locked).is_ok(); // root ignores modes
        let mut s = state_at(&root);
        s.toggle(&locked);
        s.rebuild_rows();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
        let _ = std::fs::remove_dir_all(&root);
        if readable {
            return;
        }
        let names: Vec<_> = s.rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["locked", "a.txt"], "notices are not file rows");
        assert_eq!(s.notices().collect::<Vec<_>>(), ["Permission denied"]);
        // drawn right under the folder, before its sibling
        assert_eq!(
            s.lines[1],
            Line::Notice {
                depth: 1,
                text: "Permission denied".into()
            }
        );
        assert_eq!(s.line_of(1), 2, "a.txt sits below the notice");
    }

    #[test]
    fn a_cut_listing_ends_with_a_show_more_row_that_reaches_every_entry() {
        let root = scratch("cut");
        let total = fs_tree::MAX_ENTRIES + 1;
        for i in 0..total {
            std::fs::write(root.join(format!("f{i:05}")), "").unwrap();
        }
        let mut s = state_at(&root);
        s.rebuild_rows();
        // MAX_ENTRIES files plus the action row, which is selectable
        assert_eq!(s.rows.len(), fs_tree::MAX_ENTRIES + 1);
        let more = s.rows.last().unwrap().clone();
        assert!(more.more && !more.is_dir);
        assert_eq!(s.notices().count(), 0);
        s.show_more(&more.path);
        s.rebuild_rows();
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(s.rows.len(), total, "no more row once every entry shows");
        assert!(s.rows.iter().all(|r| !r.more));
        assert_eq!(s.rows.last().unwrap().name, format!("f{:05}", total - 1));
        assert_eq!(
            s.selected_row().unwrap().name,
            format!("f{:05}", fs_tree::MAX_ENTRIES),
            "selection lands on the first revealed entry"
        );
    }

    #[test]
    fn arrow_keys_reach_the_show_more_row() {
        let root = scratch("keys");
        for i in 0..=fs_tree::MAX_ENTRIES {
            std::fs::write(root.join(format!("f{i:05}")), "").unwrap();
        }
        let mut s = state_at(&root);
        s.rebuild_rows();
        let _ = std::fs::remove_dir_all(&root);
        s.view_h = 400.0;
        for _ in 0..=fs_tree::MAX_ENTRIES {
            s.move_selection(1);
        }
        assert!(s.selected_row().unwrap().more);
        // the selected row is whole on screen (rows draw LIST_PAD below the top)
        let line = s.line_of(s.selected_index().unwrap()) as f32;
        let bottom = LIST_PAD + line * ROW_H + ROW_H - s.scroll;
        assert!(
            bottom <= s.view_h,
            "row ends at {bottom}, view is {}",
            s.view_h
        );
        // and moving back up to the first row shows its top
        for _ in 0..=fs_tree::MAX_ENTRIES {
            s.move_selection(-1);
        }
        assert!(
            LIST_PAD - s.scroll >= 0.0,
            "first row cut: scroll {}",
            s.scroll
        );
    }

    #[test]
    fn a_full_listing_has_no_notice() {
        let root = scratch("plain");
        std::fs::write(root.join("a"), "").unwrap();
        let mut s = state_at(&root);
        s.rebuild_rows();
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(s.rows.len(), 1);
        assert_eq!(s.notices().count(), 0);
    }
}
