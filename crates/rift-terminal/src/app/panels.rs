//! The Files and Changes panels of a tab: their data, clicks and keys.

use super::*;

impl App {
    /// Ask for the active tab's panes' git status (and Docker Compose
    /// state, when that chip is on) after a `cd` or a finished command.
    pub(super) fn request_git(&mut self) {
        let mut changed = false;
        let now = Instant::now();
        let due = |at: Option<Instant>, every: Duration| at.is_none_or(|t| now - t >= every);
        // while the window is in use, or a phone is connected, the tabs are
        // asked again on a beat: an agent or an editor changes files with no
        // command ending, and the phone's chips read this status
        let phones = self.phone_connected();
        let watched = status_watched(self.win.focused, phones);
        let git_due = watched && due(self.win.git_polled, GIT_POLL);
        let docker_due = watched && due(self.win.docker_polled, DOCKER_POLL);
        let active_tab = self.win.active;
        let Some(active) = self.win.tabs.get(active_tab).map(|t| t.active_pane) else {
            return;
        };
        let refocused = self.win.status_pane != Some(active);
        let docker = self
            .config
            .prompt_chips
            .contains(&rift_core::PromptChip::Docker);
        for pane in self
            .win
            .tabs
            .iter_mut()
            .enumerate()
            .filter(|(ti, _)| status_tab_watched(phones, *ti, active_tab))
            .flat_map(|(_, t)| t.panes.iter_mut())
        {
            let cwd = pane.work_dir();
            let blocks = pane
                .session
                .blocks
                .lock()
                .unwrap()
                .last()
                .map_or(0, |b| b.id);
            // the agent in it may have moved to another worktree
            if (git_due || pane.last_git_block != blocks || refocused && pane.session.id == active)
                && let Some(worker) = &self.agent_dirs
                && let Some(ask) = agent_dir::ask(pane)
            {
                worker.request(ask);
            }
            let Some(cwd) = cwd else {
                // a directory on another host (ssh): the local repo's
                // branch and compose project no longer describe it
                if pane
                    .session
                    .cwd_remote
                    .load(std::sync::atomic::Ordering::Relaxed)
                    && (pane.last_git_cwd.is_some() || pane.git.is_some())
                {
                    pane.last_git_cwd = None;
                    pane.git = None;
                    pane.pr = None;
                    pane.docker = None;
                    changed = true;
                }
                continue;
            };
            let moved = pane.last_git_cwd.as_deref() != Some(cwd.as_str());
            let focused_now = refocused && pane.session.id == active;
            let event = moved || pane.last_git_block != blocks || focused_now;
            if event || git_due {
                pane.last_git_block = blocks;
                if let Some(worker) = &self.git {
                    worker.request(pane.session.id, cwd.clone().into());
                }
            }
            if docker
                && (event || docker_due)
                && let Some(worker) = &self.docker_worker
            {
                worker.request(pane.session.id, cwd.clone().into());
            }
            if moved {
                pane.last_git_cwd = Some(cwd);
                changed = true;
            }
        }
        self.win.status_pane = Some(active);
        if git_due {
            self.win.git_polled = Some(now);
        }
        if docker_due {
            self.win.docker_polled = Some(now);
        }
        if changed {
            self.save_session();
        }
    }

    /// When the focused window's next status poll is due (none while no
    /// window of Rift is in use).
    pub(super) fn status_poll_due(&self) -> Option<Instant> {
        let next = |at: Option<Instant>, every: Duration| at.map_or(Instant::now(), |t| t + every);
        status_watched(self.win.focused, self.phone_connected()).then(|| {
            next(self.win.git_polled, GIT_POLL).min(next(self.win.docker_polled, DOCKER_POLL))
        })
    }

    /// Reload the review model on a background thread: the top bar's
    /// `+added −removed` button, the review panel and the explorer's git
    /// colors all read it. The newest request wins.
    pub(super) fn request_review(&mut self) {
        let Some(cwd) = self
            .win
            .tabs
            .get(self.win.active)
            .and_then(|t| t.active())
            .and_then(|p| p.work_dir())
        else {
            return;
        };
        // unique across windows: the answer finds its window by it
        self.review_generation += 1;
        self.win.review.generation = self.review_generation;
        // another repository's changes are never shown for this one while
        // its own load
        if self
            .win
            .review
            .model()
            .is_none_or(|m| !std::path::Path::new(&cwd).starts_with(&m.root))
        {
            self.win.review.load = crate::views::review_panel::Load::Loading;
        }
        let generation = self.win.review.generation;
        let proxy = self.proxy.clone();
        // the base chosen per repository this session (Uncommitted if none)
        let bases = self.review_bases.clone();
        std::thread::Builder::new()
            .name("review".into())
            .spawn(move || {
                let result = rift_core::review::load_against(std::path::Path::new(&cwd), |root| {
                    bases.get(root).cloned().unwrap_or_default()
                });
                let _ = proxy.send_event(UserEvent::ReviewLoaded(generation, result));
            })
            .ok();
    }

    /// Reload the review model when the active pane's directory changes
    /// (a `cd`, another tab or pane).
    pub(super) fn follow_review(&mut self) {
        let cwd = self
            .win
            .tabs
            .get(self.win.active)
            .and_then(|t| t.active())
            .and_then(|p| p.work_dir());
        if cwd.is_some() && cwd != self.win.review_cwd {
            self.win.review_cwd = cwd;
            self.request_review();
        }
    }

    /// Point the explorer at the active pane's project (on cwd change).
    /// The side panels belong to a tab: when another tab became the active
    /// one, keep the explorer and review panel as the tab left had them and
    /// show the new tab's (a new tab: both closed).
    pub(super) fn sync_tab_panels(&mut self) {
        let shown = crate::state::TabPanels {
            explorer: self.win.explorer.open,
            review: self.win.review.open,
            review_maximized: self.win.review.maximized,
        };
        // kept current on every call, so a tab dragged to another window
        // takes its panels along
        if let Some(had) = self.win.panels_tab
            && let Some(t) = self.win.tabs.iter_mut().find(|t| t.uid == had)
        {
            t.panels = shown;
        }
        let current = self.win.tabs.get(self.win.active).map(|t| t.uid);
        if current == self.win.panels_tab {
            return;
        }
        self.win.panels_tab = current;
        let Some(tab) = self.win.tabs.get(self.win.active) else {
            return;
        };
        let p = tab.panels;
        if p == shown {
            return;
        }
        self.win.explorer.open = p.explorer;
        if !p.explorer {
            self.win.explorer.focused = false;
        }
        if self.win.review.open != p.review {
            self.win.review.drop_keys();
        }
        self.win.review.open = p.review;
        self.win.review.maximized = p.review_maximized;
        if p.explorer {
            self.follow_explorer();
        }
        if p.explorer || p.review {
            self.request_review();
        }
    }

    pub(super) fn follow_explorer(&mut self) {
        if !self.win.explorer.open {
            return;
        }
        let cwd = self
            .win
            .tabs
            .get(self.win.active)
            .and_then(|t| t.active())
            .and_then(|p| p.work_dir());
        if let Some(cwd) = cwd
            && self.win.explorer.follow(std::path::Path::new(&cwd))
        {
            self.request_review();
        }
    }

    /// XTWINOPS from `pane`'s program (xterm's window operations; DECCOLM
    /// and DECSLPP arrive as a character resize): move, resize, iconify,
    /// maximize and fullscreen the window, or report its state. Sizes in
    /// characters and pixels are the pane's text area: the window grows or
    /// shrinks by the difference. Pixels are device pixels, the unit
    /// `CSI 14 t` reports in.
    pub(super) fn window_op(&mut self, pane: PaneId, params: &[Option<u16>]) {
        use winit::dpi::PhysicalSize;
        let Some(window) = self.win.window.clone() else {
            return;
        };
        let Some((_, tab)) = self.find_tab_of_pane(pane) else {
            return;
        };
        let Some(p) = tab.pane(pane) else {
            return;
        };
        // the pane as laid out (the grid the window currently gives it)
        let Some(grid) = p.last_grid else {
            return;
        };
        let text_area = p.text_area;
        let layout_window = p.layout_window;
        let (term_rows, term_cols) = {
            use rift_pty::alacritty_terminal::grid::Dimensions;
            let term = p.session.term.lock();
            (term.screen_lines(), term.columns())
        };
        let scale = window.scale_factor();
        let cell = (self.cell_w as f64 * scale, self.line_h as f64 * scale);
        let inner = window.inner_size();
        let outer = window.outer_size();
        let screen = window.current_monitor().map(|m| m.size()).unwrap_or(outer);
        let (inner_w, inner_h) = (inner.width as f64, inner.height as f64);
        // the window's chrome around the space the pane's grid gets, as of
        // the last layout (the window may have changed since)
        let chrome = (
            (layout_window.0 - text_area.0) as f64 * scale,
            (layout_window.1 - text_area.1) as f64 * scale,
        );
        let max_text = (
            screen.width as f64 - chrome.0,
            screen.height as f64 - chrome.1,
        );
        let _ = (inner_w, inner_h);
        let arg = |i: usize| params.get(i).copied().flatten();
        let mut out: Option<String> = None;
        // half a cell more than the exact size: the grid takes whole cells,
        // so rounding either way still lands on the requested count
        let resize_text = |w: f64, h: f64| {
            let size = PhysicalSize::new(
                (w + chrome.0 + cell.0 / 2.0).round(),
                (h + chrome.1 + cell.1 / 2.0).round(),
            );
            crate::win_frame::request_inner_size(&window, size);
        };
        match arg(0).unwrap_or(0) {
            1 => {
                window.set_minimized(false);
                self.win.iconified = false;
            }
            2 => {
                window.set_minimized(true);
                self.win.iconified = true;
            }
            // positions are in points: they round-trip exactly on any scale
            3 => {
                let x = arg(1).unwrap_or(0) as f64;
                let y = arg(2).unwrap_or(0) as f64;
                window.set_outer_position(winit::dpi::LogicalPosition::new(x, y));
                self.win.window_pos = Some((x, y));
            }
            // the window in pixels (what `CSI 14;2 t` reports): omitted keeps,
            // 0 = the screen
            4 => {
                let h = match arg(1) {
                    None => inner.height,
                    Some(0) => screen.height,
                    Some(h) => h as u32,
                };
                let w = match arg(2) {
                    None => inner.width,
                    Some(0) => screen.width,
                    Some(w) => w as u32,
                };
                crate::win_frame::request_inner_size(&window, PhysicalSize::new(w, h));
            }
            5 => window.focus_window(),
            7 => window.request_redraw(),
            // text area in characters: omitted keeps, 0 = the screen. The
            // term already took the size inline; the laid-out grid can still
            // be a resize behind, so "keep" reads the term.
            8 => {
                let rows = match arg(1) {
                    None => term_rows as f64,
                    Some(0) => (max_text.1 / cell.1).floor(),
                    Some(r) => r as f64,
                };
                let cols = match arg(2) {
                    None => term_cols as f64,
                    Some(0) => (max_text.0 / cell.0).floor(),
                    Some(c) => c as f64,
                };
                resize_text(cols * cell.0, rows * cell.1);
            }
            // maximize: 0 restore, 1 both ways, 2 vertically, 3 horizontally
            9 => match arg(1).unwrap_or(0) {
                0 => {
                    window.set_maximized(false);
                    if let Some(size) = self.win.restore_size.take() {
                        crate::win_frame::request_inner_size(&window, size);
                    }
                }
                n => {
                    self.win
                        .restore_size
                        .get_or_insert(window.inner_size().to_logical(scale));
                    let frame = (outer.width - inner.width, outer.height - inner.height);
                    let size = match n {
                        2 => PhysicalSize::new(inner.width, screen.height - frame.1),
                        3 => PhysicalSize::new(screen.width - frame.0, inner.height),
                        _ => PhysicalSize::new(screen.width - frame.0, screen.height - frame.1),
                    };
                    crate::win_frame::request_inner_size(&window, size);
                }
            },
            // fullscreen: 0 leave, 1 enter, 2 toggle
            10 => {
                let on = match arg(1).unwrap_or(0) {
                    0 => false,
                    1 => true,
                    _ => !self.win.fullscreen_op,
                };
                self.win.fullscreen_op = on;
                if self.headless {
                    // a hidden window has no fullscreen space: cover the screen
                    if on {
                        self.win
                            .restore_size
                            .get_or_insert(window.inner_size().to_logical(scale));
                        crate::win_frame::request_inner_size(&window, screen);
                    } else if let Some(size) = self.win.restore_size.take() {
                        crate::win_frame::request_inner_size(&window, size);
                    }
                } else {
                    window
                        .set_fullscreen(on.then_some(winit::window::Fullscreen::Borderless(None)));
                }
            }
            11 => {
                let iconified = window.is_minimized().unwrap_or(self.win.iconified);
                out = Some(format!("\x1b[{}t", if iconified { 2 } else { 1 }));
            }
            13 => {
                let (x, y) = window
                    .outer_position()
                    .ok()
                    .map(|p| {
                        let p: winit::dpi::LogicalPosition<f64> = p.to_logical(scale);
                        (p.x, p.y)
                    })
                    .or(self.win.window_pos)
                    .unwrap_or((0.0, 0.0));
                let (x, y) = if arg(1) == Some(2) {
                    (x + grid.x as f64, y + grid.y as f64)
                } else {
                    (x, y)
                };
                out = Some(format!("\x1b[3;{};{}t", x.round() as i64, y.round() as i64));
            }
            // 14;2: the whole window
            14 => out = Some(format!("\x1b[4;{};{}t", outer.height, outer.width)),
            15 => out = Some(format!("\x1b[5;{};{}t", screen.height, screen.width)),
            19 => {
                out = Some(format!(
                    "\x1b[9;{};{}t",
                    (max_text.1 / cell.1).floor() as i64,
                    (max_text.0 / cell.0).floor() as i64
                ))
            }
            _ => {}
        }
        if let Some(text) = out
            && let Some((_, tab)) = self.find_tab_of_pane(pane)
            && let Some(p) = tab.pane(pane)
        {
            p.session.write_report(text.as_bytes());
        }
    }

    /// Run a review-panel write, then reload. Revert asks first.
    pub(super) fn review_action(&mut self, hit: ReviewHit) {
        use rift_core::review::Op;
        if hit == ReviewHit::Maximize {
            self.win.review.maximized = !self.win.review.maximized;
            return;
        }
        if hit == ReviewHit::Close {
            self.win.review.open = false;
            self.win.review.maximized = false;
            self.win.review.drop_keys();
            return;
        }
        // (the base chip works while a branch review failed to load)
        if hit == ReviewHit::Base {
            self.open_review_base_picker();
            return;
        }
        if hit != ReviewHit::CommitField {
            self.win.review.commit_focus = false;
        }
        let Some(model) = self.win.review.model().cloned() else {
            return;
        };
        if model.base.is_some()
            && matches!(
                hit,
                ReviewHit::Stage(..)
                    | ReviewHit::Unstage(..)
                    | ReviewHit::Revert(..)
                    | ReviewHit::StageAll
                    | ReviewHit::UnstageAll
                    | ReviewHit::RevertAll
            )
        {
            self.toast(crate::views::review_panel::READ_ONLY_REASON.into());
            return;
        }
        let root = model.root.clone();
        let ops: ReviewOps = match hit {
            ReviewHit::Menu(path) => {
                self.open_review_menu(path, self.win.mouse);
                return;
            }
            ReviewHit::SectionMenu => {
                self.open_review_section_menu();
                return;
            }
            ReviewHit::Refresh => {
                self.win.review.notice = None;
                self.win.explorer.refresh();
                self.request_review();
                return;
            }
            ReviewHit::ToggleSection(staged) => {
                if !self.win.review.collapsed_sections.remove(&staged) {
                    self.win.review.collapsed_sections.insert(staged);
                }
                return;
            }
            ReviewHit::ToggleFile(staged, path) => {
                let key = (staged, path);
                if !self.win.review.expanded.remove(&key) {
                    self.win.review.expanded.insert(key);
                }
                return;
            }
            ReviewHit::Reveal(staged, path, gap) => {
                self.win.review.reveal(staged, &path, gap);
                return;
            }
            ReviewHit::Open(path) => {
                let choice = self.config.file_editor.clone();
                // the viewer opens among the panes the maximized panel covers
                if choice.trim() == rift_core::editors::RIFT {
                    self.win.review.maximized = false;
                }
                self.open_file_in(&root.join(&path), &choice);
                return;
            }
            ReviewHit::Jump(staged, path) => {
                self.win.review.jump(staged, &path);
                return;
            }
            ReviewHit::Copy(staged, path, id) => {
                let files = if staged {
                    &model.staged
                } else {
                    &model.unstaged
                };
                if let Some(patch) = files
                    .iter()
                    .find(|f| f.path == path)
                    .and_then(|f| crate::views::review_panel::hunk_patch(f, &id))
                    && self.copy_to_clipboard(patch)
                {
                    self.toast_done("Hunk copied".into());
                }
                return;
            }
            ReviewHit::Maximize | ReviewHit::Base | ReviewHit::Close => return,
            ReviewHit::CommitField => {
                self.win.review.commit_focus = true;
                self.win.review.drop_keys();
                return;
            }
            ReviewHit::Commit => return self.review_commit(),
            ReviewHit::Push => return self.review_push(),
            ReviewHit::Send(staged, path, hunk) => {
                return self.send_review_to_agent(staged, &path, hunk);
            }
            ReviewHit::Stage(path, hunk) => vec![(Op::Stage, path, hunk)],
            ReviewHit::Unstage(path, hunk) => vec![(Op::Unstage, path, hunk)],
            ReviewHit::StageAll => model
                .unstaged
                .iter()
                .map(|f| (Op::Stage, f.path.clone(), None))
                .collect(),
            ReviewHit::UnstageAll => model
                .staged
                .iter()
                .map(|f| (Op::Unstage, f.path.clone(), None))
                .collect(),
            ReviewHit::Revert(path, hunk) => {
                let what = match hunk {
                    Some(id) => format!(
                        "{path} · lines {}–{}",
                        id.new_start,
                        id.new_start + id.new_lines.saturating_sub(1)
                    ),
                    None => path.clone(),
                };
                self.win.confirm = Some(ConfirmClose::new(
                    ConfirmAction::Revert {
                        root,
                        paths: vec![path],
                        hunk,
                    },
                    vec![what],
                ));
                return;
            }
            ReviewHit::RevertAll => {
                // a new folder is never deleted (it may be a nested
                // repository): leave it out so the rest still go
                let paths: Vec<String> = model
                    .unstaged
                    .iter()
                    .map(|f| f.path.clone())
                    .filter(|p| !root.join(p).is_dir())
                    .collect();
                if paths.is_empty() {
                    return;
                }
                // the dialog names the first few; the count says the rest
                const SHOWN: usize = 8;
                let mut commands: Vec<String> = paths.iter().take(SHOWN).cloned().collect();
                if paths.len() > SHOWN {
                    commands.push(format!("and {} more", paths.len() - SHOWN));
                }
                self.win.confirm = Some(ConfirmClose::new(
                    ConfirmAction::Revert {
                        root,
                        paths,
                        hunk: None,
                    },
                    commands,
                ));
                return;
            }
        };
        self.queue_review_write(root, ops);
    }

    /// Run review-panel writes (stage, unstage, revert) on the one review
    /// writer thread: repository writes stay in order and never block input
    /// or rendering. The result arrives as `UserEvent::ReviewWritten`.
    pub(super) fn queue_review_write(&mut self, root: std::path::PathBuf, ops: ReviewOps) {
        if self.review_writer.is_none() {
            let (tx, rx) = std::sync::mpsc::channel::<ReviewWrite>();
            let proxy = self.proxy.clone();
            let spawned = std::thread::Builder::new()
                .name("review-write".into())
                .spawn(move || {
                    for (asker, root, ops) in rx {
                        let result = ops.into_iter().try_for_each(|(op, path, hunk)| {
                            rift_core::review::apply(&root, op, &path, hunk)
                        });
                        let _ =
                            proxy.send_event(UserEvent::ReviewWritten(asker, root, result.err()));
                    }
                });
            if let Err(e) = spawned {
                self.win.review.notice = Some(format!("could not start the review writer: {e}"));
                return;
            }
            self.review_writer = Some(tx);
        }
        if let Some(tx) = &self.review_writer
            && tx.send((self.win_id(), root, ops)).is_err()
        {
            self.review_writer = None;
            self.win.review.notice = Some("the review writer stopped; try again".into());
        }
    }

    /// Pointer over the viewer and side panels: a hand on buttons, review
    /// rows and tree rows, the arrow elsewhere. `None` outside them.
    pub(super) fn panel_cursor(
        &self,
        inside: &impl Fn(&[f32; 4]) -> bool,
    ) -> Option<winit::window::CursorIcon> {
        use winit::window::CursorIcon;
        let hand = |on: bool| {
            if on {
                CursorIcon::Pointer
            } else {
                CursorIcon::Default
            }
        };
        if self.win.viewer.is_open() && inside(&self.win.viewer_rect) {
            return Some(hand(self.win.viewer_hits.iter().any(|(r, _)| inside(r))));
        }
        let (ex_rect, rv_rect) = self.panel_rects();
        if ex_rect[2] > 0.0 && inside(&ex_rect) {
            return Some(hand(self.win.explorer_hits.iter().any(|(r, _)| inside(r))));
        }
        if rv_rect[2] > 0.0 && inside(&rv_rect) {
            return Some(hand(self.win.review_hits.iter().any(|(r, _)| inside(r))));
        }
        None
    }

    /// A left click on the viewer or a side panel; true when it was theirs.
    pub(super) fn on_panel_click(&mut self, inside: impl Fn(&[f32; 4]) -> bool) -> bool {
        if self.win.viewer.is_open() {
            if let Some(hit) = self
                .win
                .viewer_hits
                .iter()
                .find(|(r, _)| inside(r))
                .map(|(_, h)| h.clone())
            {
                self.win.viewer_focus = true;
                match hit {
                    ViewerHit::Close => self.close_viewer_pane(),
                    ViewerHit::Save => {
                        self.save_config_pane();
                    }
                    ViewerHit::Dismiss | ViewerHit::Reload => self.win.viewer.revert(),
                    ViewerHit::KeepMine => {
                        if let Some(e) = self.win.viewer.edit.as_mut() {
                            e.conflict = false;
                        }
                    }
                    ViewerHit::Status => self.win.viewer.jump_next_problem(),
                    // a gutter dot: the caret to its line
                    ViewerHit::Lint(line) => self.win.viewer.caret_to_line(line),
                    ViewerHit::Mode(rendered) => self.win.viewer.set_rendered(rendered),
                    ViewerHit::Menu => {
                        // drops down from the ⋮ button
                        let at = self
                            .win
                            .viewer_hits
                            .iter()
                            .find(|(_, h)| *h == ViewerHit::Menu)
                            .map_or(self.win.mouse, |(r, _)| (r[0], r[1] + r[3] + 4.0));
                        self.open_viewer_menu(at);
                    }
                    ViewerHit::RunCode(block) => self.ask_run_code_block(block),
                    ViewerHit::Copy => self.copy_viewer(false),
                    ViewerHit::OpenExternal => {
                        if let Some(path) = self.win.viewer.path.clone() {
                            self.open_target_external(&path.to_string_lossy());
                        }
                    }
                }
                return true;
            }
            if inside(&self.win.viewer_rect) {
                self.win.viewer_focus = true;
                // config.toml: the caret where it was pressed (⇧ extends;
                // a drag selects)
                let (mx, my) = self.win.mouse;
                if self.win.viewer.edit.is_some() {
                    let extend = self.win.modifiers.shift_key();
                    self.win.viewer.edit_press(mx, my, extend);
                    return true;
                }
                // a source line: select it (⇧ extends; a drag selects on)
                if let Some(line) = self.win.viewer.line_at(self.win.mouse.1) {
                    let extend = self.win.modifiers.shift_key();
                    self.win.viewer.select(line, extend);
                    self.win.viewer.line_drag = true;
                    return true;
                }
                // its header bar is the pane's title bar: drag to move
                let [x, y, w, _] = self.win.viewer_rect;
                // (beside Settings it is no pane: nothing to move)
                if !self.win.config_viewer && inside(&[x, y, w, crate::views::viewer::HEADER_H]) {
                    self.win.pane_drag = Some(PaneDrag {
                        pane: VIEWER_PANE,
                        from_tab: self.win.active,
                        press: self.win.mouse,
                        live: false,
                        target: None,
                        hover_tab: None,
                    });
                }
                return true;
            }
        }
        let (ex_rect, rv_rect) = self.panel_rects();
        if ex_rect[2] > 0.0 && inside(&ex_rect) {
            self.win.explorer.focused = true;
            self.win.review.drop_keys();
            self.win.review.commit_focus = false;
            let hit = self
                .win
                .explorer_hits
                .iter()
                .find(|(r, _)| inside(r))
                .map(|(_, h)| h.clone());
            match hit {
                Some(ExplorerHit::Row(i)) => {
                    if let Some(row) = self.win.explorer.rows.get(i).cloned() {
                        self.win.explorer.selected = Some(row.path.clone());
                        if row.more {
                            self.win.explorer.show_more(&row.path);
                        } else if self.win.modifiers.alt_key() {
                            self.drop_file(&row.path);
                        } else if row.is_dir {
                            self.win.explorer.toggle(&row.path);
                        } else {
                            let choice = self.config.file_editor.clone();
                            self.open_file_in(&row.path, &choice);
                        }
                    }
                }
                Some(ExplorerHit::Refresh) => {
                    self.win.explorer.refresh();
                    self.request_review();
                }
                Some(ExplorerHit::Collapse) => self.win.explorer.collapse_all(),
                Some(ExplorerHit::Close) => {
                    self.win.explorer.open = false;
                    self.win.explorer.focused = false;
                }
                None => {}
            }
            return true;
        }
        if rv_rect[2] > 0.0 && inside(&rv_rect) {
            if let Some(hit) = self
                .win
                .review_hits
                .iter()
                .find(|(r, _)| inside(r))
                .map(|(_, h)| h.clone())
            {
                self.review_action(hit);
            }
            return true;
        }
        false
    }

    /// Keys while the review panel has the keyboard (⌥⌘G): ↑ ↓ / j k (and
    /// Tab / ⇧Tab) move between sections, files and the hunks of expanded
    /// files, Home / End jump, ← → / h l fold and unfold, Enter or Space
    /// folds, s stages, u unstages, r reverts (it asks first), o opens the
    /// file, c copies the hunk, Esc gives the keys back. Any other plain key
    /// leaves the panel and goes on to the command line (maximized, where
    /// nothing is under it, the panel keeps the keys). False when the key is
    /// not the panel's.
    pub(super) fn handle_review_nav_key(&mut self, event: &input::KeyPress) -> bool {
        use crate::views::review_panel::StopAct;
        use winit::keyboard::{Key, NamedKey};
        let mods = self.win.modifiers;
        // ⌘C copies what `c` does (the focused hunk), not the terminal's
        // text under the panel
        let copy = input::app_action(event, mods, &self.keymap) == Some(AppAction::Copy);
        // other app shortcuts pass; the panel keeps the keys
        if !copy && (mods.super_key() || mods.control_key() || mods.alt_key()) {
            return false;
        }
        let maximized = self.review_maximized();
        let r = &mut self.win.review;
        let act = match &event.logical_key {
            _ if copy => Some(StopAct::Copy),
            Key::Named(NamedKey::Escape) => {
                r.drop_keys();
                return true;
            }
            Key::Named(NamedKey::ArrowDown) => {
                r.move_focus(1);
                return true;
            }
            Key::Named(NamedKey::ArrowUp) => {
                r.move_focus(-1);
                return true;
            }
            Key::Named(NamedKey::Tab) => {
                r.move_focus(if mods.shift_key() { -1 } else { 1 });
                return true;
            }
            Key::Named(NamedKey::Home) => {
                r.move_focus(-1_000_000);
                return true;
            }
            Key::Named(NamedKey::End) => {
                r.move_focus(1_000_000);
                return true;
            }
            Key::Named(NamedKey::ArrowLeft) => {
                r.focus_left();
                return true;
            }
            Key::Named(NamedKey::ArrowRight) => {
                r.focus_right();
                return true;
            }
            key if press_key(key) => {
                if !event.repeat {
                    r.focus_toggle();
                }
                return true;
            }
            Key::Character(c) => match c.to_lowercase().as_str() {
                "j" => {
                    r.move_focus(1);
                    return true;
                }
                "k" => {
                    r.move_focus(-1);
                    return true;
                }
                "h" => {
                    r.focus_left();
                    return true;
                }
                "l" => {
                    r.focus_right();
                    return true;
                }
                "s" => Some(StopAct::Stage),
                "u" => Some(StopAct::Unstage),
                "r" => Some(StopAct::Revert),
                "o" => Some(StopAct::Open),
                "c" => Some(StopAct::Copy),
                "a" => Some(StopAct::Send),
                _ => None,
            },
            _ => None,
        };
        let Some(act) = act else {
            if !maximized {
                r.drop_keys();
            }
            return false;
        };
        // a held key must not repeat a write
        if !event.repeat {
            if r.read_only() && matches!(act, StopAct::Stage | StopAct::Unstage | StopAct::Revert) {
                self.toast(crate::views::review_panel::READ_ONLY_REASON.into());
                return true;
            }
            let r = &mut self.win.review;
            r.sync_focus();
            if let Some(hit) = r.focus_hit(act) {
                self.review_action(hit);
            }
        }
        true
    }

    /// Maximized review keys: Esc restores the panel beside the panes;
    /// arrows, Page Up/Down, Space, Home/End scroll (← → sideways, the file
    /// under the pointer). False for anything else.
    pub(super) fn handle_review_key(&mut self, event: &input::KeyPress) -> bool {
        use winit::keyboard::{Key, NamedKey};
        if self.win.review.keyed && self.handle_review_nav_key(event) {
            return true;
        }
        let page = (self.win.review.view_h - 40.0).max(40.0);
        let y = self.win.mouse.1;
        match &event.logical_key {
            Key::Named(NamedKey::Escape) => self.win.review.maximized = false,
            Key::Named(NamedKey::ArrowDown) => self.win.review.scroll_by(40.0),
            Key::Named(NamedKey::ArrowUp) => self.win.review.scroll_by(-40.0),
            Key::Named(NamedKey::ArrowRight) => self.win.review.scroll_x_by(40.0, y),
            Key::Named(NamedKey::ArrowLeft) => self.win.review.scroll_x_by(-40.0, y),
            Key::Named(NamedKey::PageDown | NamedKey::Space) => self.win.review.scroll_by(page),
            Key::Named(NamedKey::PageUp) => self.win.review.scroll_by(-page),
            Key::Named(NamedKey::Home) => self.win.review.scroll_by(f32::NEG_INFINITY),
            Key::Named(NamedKey::End) => self.win.review.scroll_by(f32::INFINITY),
            _ => return false,
        }
        true
    }

    /// Tree keys while the explorer has focus: ↑↓ move, ← collapse or go
    /// to the parent, → expand, Enter opens (⌥Enter inserts the path), Esc
    /// hands focus back to the terminal, ⌘C copies the selected row's path
    /// (as its menu's Copy path). False for anything else.
    pub(super) fn handle_explorer_key(&mut self, event: &input::KeyPress) -> bool {
        use winit::keyboard::{Key, NamedKey};
        if input::app_action(event, self.win.modifiers, &self.keymap) == Some(AppAction::Copy) {
            if !event.released
                && !event.repeat
                && let Some(row) = self.win.explorer.selected_row().cloned()
                && self.copy_to_clipboard(row.path.to_string_lossy().into_owned())
            {
                self.toast_done("Path copied".into());
            }
            return true;
        }
        match &event.logical_key {
            Key::Named(NamedKey::ArrowDown) => self.win.explorer.move_selection(1),
            Key::Named(NamedKey::ArrowUp) => self.win.explorer.move_selection(-1),
            Key::Named(NamedKey::ArrowLeft) => self.win.explorer.left(),
            Key::Named(NamedKey::ArrowRight) => self.win.explorer.right(),
            Key::Named(NamedKey::Escape) => self.win.explorer.focused = false,
            Key::Named(NamedKey::Enter) => {
                let Some(row) = self.win.explorer.selected_row().cloned() else {
                    return true;
                };
                if row.more {
                    self.win.explorer.show_more(&row.path);
                } else if self.win.modifiers.alt_key() {
                    self.win.explorer.focused = false;
                    self.drop_file(&row.path);
                } else if row.is_dir {
                    self.win.explorer.toggle(&row.path);
                } else {
                    let choice = self.config.file_editor.clone();
                    self.open_file_in(&row.path, &choice);
                }
            }
            _ => return false,
        }
        true
    }
}
