//! `AppAction`s: every keymap and menu command.

use super::*;

impl App {
    /// Zero the "Time on this tab" of the tab holding `pane`.
    pub(super) fn reset_tab_timer_of(&mut self, pane: PaneId) {
        let mode = self.config.elapsed_counts;
        if let Some((_, tab)) = self.find_tab_of_pane(pane) {
            tab.reset_clock(mode, Instant::now());
            self.save_session();
        }
    }

    pub(super) fn handle_action(&mut self, action: AppAction, event_loop: &ActiveEventLoop) {
        // a tab switched since the last frame: its panels first, so a toggle
        // acts on the tab now active
        self.sync_tab_panels();
        match action {
            AppAction::NewTab => self.spawn_new_tab(),
            AppAction::ClosePane => {
                // ⌘W on the viewer pane closes the viewer
                if self.viewer_focused() {
                    self.close_viewer_pane();
                } else if let Some(tab) = self.win.tabs.get(self.win.active) {
                    self.request_close(CloseScope::Pane(tab.active_pane), event_loop);
                }
            }
            AppAction::CloseWindow => self.request_close(CloseScope::Window, event_loop),
            AppAction::Quit => self.request_close(CloseScope::App, event_loop),
            AppAction::CloseTabsRight => {
                self.run_menu_action(MenuAction::CloseTabsRight(self.win.active), event_loop);
            }
            AppAction::DuplicateTab => {
                self.run_menu_action(MenuAction::DuplicateTab(self.win.active), event_loop);
            }
            AppAction::GroupTab => self.group_tabs(self.win.active),
            AppAction::MoveTabToNewWindow => {
                self.run_menu_action(MenuAction::MoveTabToNewWindow(self.win.active), event_loop);
            }
            AppAction::CloseOtherTabs => {
                self.request_close(
                    CloseScope::OtherTabs(self.tab_uid(self.win.active)),
                    event_loop,
                );
            }
            AppAction::NewWindow => self.open_new_window(event_loop),
            AppAction::Minimize => {
                if let Some(w) = self.shown_window() {
                    w.set_minimized(true);
                }
            }
            AppAction::HideApp => {
                // a headless run has nothing on screen to hide
                #[cfg(target_os = "macos")]
                if !self.headless {
                    use winit::platform::macos::ActiveEventLoopExtMacOS;
                    event_loop.hide_application();
                }
                #[cfg(not(target_os = "macos"))]
                if let Some(w) = self.shown_window() {
                    w.set_minimized(true);
                }
            }
            AppAction::ToggleFullscreen => {
                if let Some(w) = self.shown_window() {
                    let full = w.fullscreen().is_some();
                    w.set_fullscreen(
                        (!full).then_some(winit::window::Fullscreen::Borderless(None)),
                    );
                }
            }
            AppAction::RenameTab => {
                self.start_rename(self.win.active);
            }
            AppAction::RenameWindow => self.start_rename_window(),
            AppAction::ToggleAlwaysOnTop => self.toggle_always_on_top(),
            AppAction::OpacityIncrease => self.step_window_opacity(1),
            AppAction::OpacityDecrease => self.step_window_opacity(-1),
            AppAction::OpacityReset => self.step_window_opacity(0),
            AppAction::ToggleSyncInputs => {
                if let Some(t) = self.win.tabs.get_mut(self.win.active) {
                    t.sync_inputs = !t.sync_inputs;
                }
            }
            AppAction::PinTab => self.toggle_pin(self.win.active),
            AppAction::FocusRailSearch => self.focus_rail_search(event_loop),
            AppAction::ToggleRailPanes => self.win.rail.panes = !self.win.rail.panes,
            AppAction::ToggleRailFold => self.toggle_rail_fold(),
            AppAction::ToggleReadOnly => {
                if let Some(id) = self.active_pane_id() {
                    self.toggle_read_only(id);
                }
            }
            AppAction::RestartPane => {
                if let Some(id) = self.active_pane_id() {
                    self.request_restart(id);
                }
            }
            AppAction::ResetTabTimer => {
                let mode = self.config.elapsed_counts;
                if let Some(t) = self.win.tabs.get_mut(self.win.active) {
                    t.reset_clock(mode, Instant::now());
                    self.save_session();
                }
            }
            AppAction::FilterBlock => {
                if let Some((pane_id, block)) = self.selected_or_last_block() {
                    self.toggle_block_filter(pane_id, block);
                }
            }
            // the menu's Select All while find has the keys
            AppAction::SelectAll if self.win.search.open && !self.win.filter_editing => {
                self.select_search_query();
            }
            // the file viewer: every line (config.toml: the whole buffer)
            AppAction::SelectAll if self.viewer_focused() => {
                if let Some(e) = self.win.viewer.edit.as_mut() {
                    e.buffer.select_all();
                } else {
                    self.win.viewer.select_all();
                }
            }
            AppAction::SelectAll if self.win.settings.open => self.select_settings_text(),
            AppAction::SelectAll => self.select_all(),
            AppAction::SaveLaunchConfig => self.save_current_layout(),
            AppAction::SessionSwitcher => {
                self.open_palette(crate::views::palette::PaletteMode::Sessions);
                // its own modal (spec: Session switcher), not the palette's tab
                self.win.palette.switcher = true;
                self.win.palette.switcher_key = self
                    .keymap
                    .preferred("session_switcher")
                    .map(|b| b.label())
                    .unwrap_or_default();
            }
            AppAction::TabsByMemory => {
                self.open_palette(crate::views::palette::PaletteMode::TabMemory);
            }
            AppAction::PipeBlockOutput => self.open_pipe(),
            AppAction::NewWorktreeTab => self.open_new_worktree(),
            AppAction::ToggleTabLayout => {
                self.config.tab_layout = match self.config.tab_layout {
                    rift_core::TabLayout::Horizontal => rift_core::TabLayout::Vertical,
                    rift_core::TabLayout::Vertical => rift_core::TabLayout::Horizontal,
                };
                self.save_config();
                self.apply_config();
            }
            AppAction::HintMode => self.start_hints(),
            AppAction::RichInput => self.toggle_rich_input(),
            AppAction::AttentionCenter => {
                if self.win.notifications.open {
                    self.close_notifications();
                } else {
                    self.open_notifications();
                }
            }
            AppAction::AiLimits => {
                if self.win.ai_panel.open {
                    self.win.ai_panel.close();
                } else {
                    self.open_ai_panel();
                }
            }
            AppAction::ClearTranscripts => self.clear_transcripts(),
            AppAction::ClearIgnoredSuggestions => {
                let n = self.ignored.clear();
                self.toast_done(format!(
                    "{n} ignored suggestion{} will show again",
                    if n == 1 { "" } else { "s" }
                ));
                if self.win.editor_active {
                    self.update_completions();
                }
            }
            AppAction::TabNext | AppAction::TabPrev
                if self.tab_switch_mru(action == AppAction::TabNext) => {}
            AppAction::UserAction(i) => self.run_user_action(i as usize, event_loop),
            AppAction::MarkMode => self.start_mark_mode(),
            AppAction::InsertLastArgument | AppAction::SubwordLeft | AppAction::SubwordRight => {
                if self.win.editor_active {
                    self.handle_editor_key(match action {
                        AppAction::InsertLastArgument => EditorKey::InsertLastArg,
                        AppAction::SubwordLeft => EditorKey::SubwordLeft,
                        _ => EditorKey::SubwordRight,
                    });
                }
            }
            // the shown tabs only: a folded group's are skipped
            AppAction::TabNext => {
                if let Some(i) = self.shown_tab_from_active(1) {
                    self.switch_tab(i);
                }
            }
            AppAction::TabPrev => {
                if let Some(i) = self.shown_tab_from_active(-1) {
                    self.switch_tab(i);
                }
            }
            AppAction::NewTabProfile(n) => self.open_profile_at(n as usize - 1),
            AppAction::TabSelect(n) => {
                // Warp: ⌘9 = last tab; out-of-range numbers are no-ops. The
                // strip's entries count (pinned first, a folded group's
                // skipped, the Settings tab last): its number shows it, a
                // shell tab's leaves it, the one under it included
                match self.nth_strip_slot(n) {
                    Some(Some(idx)) if idx != self.win.active || self.win.settings.open => {
                        self.switch_tab(idx);
                    }
                    Some(None) => self.win.settings.open = true,
                    _ => {}
                }
            }
            AppAction::MoveTabLeft | AppAction::MoveTabRight => self.shift_tab(action),
            AppAction::ReopenClosedTab => {
                if let Some(closed) = self.win.closed_tabs.pop() {
                    self.reopen_closed_tab(closed);
                }
            }
            AppAction::ScrollUp | AppAction::ScrollDown => {
                let delta = if action == AppAction::ScrollUp {
                    10i64
                } else {
                    -10
                };
                if let Some(tab) = self.win.tabs.get_mut(self.win.active)
                    && let Some(pane) = tab.active_mut()
                {
                    pane.view_offset = (pane.view_offset as i64 + delta).max(0) as usize;
                }
            }
            AppAction::SplitRight => self.split_active(Axis::Horizontal),
            AppAction::SplitDown => self.split_active(Axis::Vertical),
            AppAction::TogglePalette => {
                if self.win.palette.open {
                    self.win.palette.open = false;
                } else {
                    self.open_palette(crate::views::palette::PaletteMode::Commands);
                }
            }
            AppAction::InspectCommand => self.toggle_inspector(),
            AppAction::AddCursorAbove
            | AppAction::AddCursorBelow
            | AppAction::AddNextOccurrence => self.add_caret(action),
            AppAction::OpenSettings => {
                if self.win.settings.open {
                    self.win.settings.open = false;
                } else {
                    self.open_settings();
                }
            }
            AppAction::BookmarkToggle => {
                // selected block wins; else the most recent finished block
                if let Some((pane_id, id)) = self.selected_or_last_block()
                    && let Some(pane) = self
                        .win
                        .tabs
                        .get(self.win.active)
                        .and_then(|t| t.pane(pane_id))
                {
                    pane.session.blocks.lock().unwrap().toggle_bookmark(id);
                }
            }
            AppAction::BookmarkPrev | AppAction::BookmarkClosestPrev => self.jump_bookmark(-1),
            AppAction::BookmarkNext | AppAction::BookmarkClosestNext => self.jump_bookmark(1),
            // the file viewer: its selected lines, else the whole file
            AppAction::Copy if self.viewer_focused() => self.copy_viewer(true),
            AppAction::Copy => {
                if !self.copy_text() {
                    return;
                }
            }
            AppAction::Paste => self.paste_from_clipboard(),
            // with a file open, Find searches the file, not the terminal
            AppAction::Search if self.viewer_focused() => {
                if self.win.viewer.find.is_some() {
                    self.win.viewer.find = None;
                } else {
                    self.win.viewer.open_find();
                }
                self.blink_epoch = Instant::now();
            }
            AppAction::Search => {
                if self.win.search.open {
                    self.win.search.close();
                } else {
                    self.win.search.open = true;
                    self.scope_find_to_selection();
                    self.refresh_search(true);
                    self.blink_epoch = Instant::now();
                }
            }
            AppAction::FocusLeft
            | AppAction::FocusRight
            | AppAction::FocusUp
            | AppAction::FocusDown => self.focus_pane(action),
            AppAction::ClearBlocks => {
                if let Some(pane) = self
                    .win
                    .tabs
                    .get_mut(self.win.active)
                    .and_then(|t| t.active_mut())
                    && !pane.alt_screen
                {
                    pane.session.clear_screen_and_blocks();
                    pane.view_offset = 0;
                    pane.last_display_len = 0;
                    pane.selected_block = None;
                    self.win.search.set_matches(terminal::Found::default());
                }
            }
            AppAction::FontIncrease | AppAction::FontDecrease | AppAction::FontReset => {
                self.config.font_size = match action {
                    AppAction::FontIncrease => (self.config.font_size() + 1.0).clamp(8.0, 28.0),
                    AppAction::FontDecrease => (self.config.font_size() - 1.0).clamp(8.0, 28.0),
                    _ => DEFAULT_FONT_SIZE,
                };
                self.save_config();
                self.apply_config();
            }
            AppAction::FocusInput => {
                if let Some(pane) = self
                    .win
                    .tabs
                    .get_mut(self.win.active)
                    .and_then(|t| t.active_mut())
                {
                    pane.view_offset = 0;
                    pane.selected_block = None;
                }
                self.blink_epoch = Instant::now();
            }
            // End at the end of the command line takes the ghost text too
            AppAction::ScrollBottom
                if self.win.editor_active && self.accept_ghost(GhostPart::All) =>
            {
                if let Some(pane) = self
                    .win
                    .tabs
                    .get_mut(self.win.active)
                    .and_then(|t| t.active_mut())
                {
                    pane.view_offset = 0;
                }
            }
            AppAction::AcceptAutosuggestion => {
                if self.win.editor_active {
                    self.accept_ghost(GhostPart::All);
                }
            }
            AppAction::ScrollPageUp
            | AppAction::ScrollPageDown
            | AppAction::ScrollTop
            | AppAction::ScrollBottom => self.scroll_page(action),
            AppAction::OpenKeybindings => {
                self.win
                    .settings
                    .open_page(crate::views::settings::Page::Keybindings);
            }
            AppAction::OpenAbout => {
                self.win.palette.open = false;
                self.win.context_menu.close();
                self.win
                    .settings
                    .open_page(crate::views::settings::Page::About);
            }
            AppAction::CheckForUpdates => {
                self.win.palette.open = false;
                self.check_for_updates_now();
            }
            AppAction::InstallCli => {
                self.win.palette.open = false;
                self.install_cli();
            }
            AppAction::UpdateRift => {
                self.win.palette.open = false;
                self.win.context_menu.close();
                self.update_rift();
            }
            AppAction::ThemePicker => self.open_theme_picker(),
            AppAction::CycleTabColor => self.cycle_tab_color(),
            AppAction::SetTabColor => self.open_tab_color_prompt(self.win.active),
            AppAction::ToggleStickyHeader => {
                if let Some(id) = self.active_pane_id() {
                    self.toggle_sticky_header(id);
                }
            }
            AppAction::ToggleExplorer => {
                self.win.explorer.open = !self.win.explorer.open;
                self.win.explorer.focused = self.win.explorer.open;
                if self.win.explorer.focused {
                    self.win.review.drop_keys();
                }
                if self.win.explorer.open {
                    self.follow_explorer();
                    self.request_review();
                }
            }
            AppAction::ToggleReview => self.toggle_review(),
            AppAction::FocusReview => {
                self.win.palette.open = false;
                if !self.win.review.open {
                    self.handle_action(AppAction::ToggleReview, event_loop);
                }
                if self.review_visible() {
                    self.win.explorer.focused = false;
                    self.win.viewer_focus = false;
                    self.win.review.take_keys();
                } else if self.win.review.open {
                    self.toast("Window too narrow for the review panel: widen it".into());
                }
            }
            AppAction::WhatsNew => {
                // a modal over the tab on screen: from Settings it opens over
                // the Settings tab, not over the terminal tab behind it
                self.win.palette.open = false;
                self.win.context_menu.close();
                self.win.whats_new.open();
                rift_core::changelog::mark_seen();
            }
            AppAction::MaximizePane => {
                if let Some(tab) = self.win.tabs.get_mut(self.win.active)
                    && tab.is_split()
                {
                    tab.zoomed = if tab.zoomed.is_some() {
                        None
                    } else {
                        Some(tab.active_pane)
                    };
                }
            }
            AppAction::ResizePaneLeft
            | AppAction::ResizePaneRight
            | AppAction::ResizePaneUp
            | AppAction::ResizePaneDown => self.resize_pane(action),
            AppAction::EqualizePanes => {
                if let Some(tab) = self.win.tabs.get_mut(self.win.active)
                    && tab.root.equalize_all()
                {
                    self.save_session_file();
                }
            }
            AppAction::SelectBlockPrev => self.select_block(-1),
            AppAction::SelectBlockNext => self.select_block(1),
            AppAction::CopyBlockCommand => {
                // a multi-block selection copies every selected command
                if let Some((pane_id, block)) = self.selected_or_last_block()
                    && !self.run_block_tool(MenuAction::CopyCommand, pane_id, block)
                    && let Some(cmd) = self.block_command(pane_id, block)
                {
                    self.copy_to_clipboard(cmd);
                }
            }
            AppAction::CopyBlockOutput => self.copy_block_output(),

            AppAction::Reinput => {
                if !self.reinput_block() {
                    return;
                }
            }

            AppAction::BlockMenu => self.open_block_menu(),
        }
        if let Some(w) = &self.win.window {
            w.request_redraw();
        }
    }

    /// Select the command line, else the pane's whole text.
    fn select_all(&mut self) {
        let editor_active = self.win.editor_active;
        if let Some(pane) = self
            .win
            .tabs
            .get_mut(self.win.active)
            .and_then(|t| t.active_mut())
        {
            if editor_active && !pane.editor.buffer.is_empty() {
                pane.editor.select_all();
            } else {
                // select the whole scrollback + screen
                let mut term = pane.session.term.lock();
                use rift_pty::alacritty_terminal::grid::Dimensions;
                let top = ALine(-(term.grid().history_size() as i32));
                // down to the last row holding text: the screen's
                // empty rows below the prompt are not copied
                let mut bottom = ALine(term.grid().screen_lines() as i32 - 1);
                while bottom > top && term.grid()[bottom].is_clear() {
                    bottom -= 1;
                }
                let right = ACol(term.grid().columns().saturating_sub(1));
                let mut sel = Selection::new(
                    SelectionType::Simple,
                    APoint::new(top, ACol(0)),
                    ASide::Left,
                );
                sel.update(APoint::new(bottom, right), ASide::Right);
                term.selection = Some(sel);
                drop(term);
                pane.has_selection = true;
            }
        }
    }

    /// Move the tab one place, within its zone.
    fn shift_tab(&mut self, action: AppAction) {
        let n = self.win.tabs.len();
        let target = if action == AppAction::MoveTabLeft {
            self.win.active.checked_sub(1)
        } else {
            (self.win.active + 1 < n).then_some(self.win.active + 1)
        };
        // within its zone: pinned or not, and its group
        if let Some(t) = target.filter(|t| self.same_zone(self.win.active, *t)) {
            self.win.tabs.swap(self.win.active, t);
            self.win.active = t;
            self.save_session();
        }
    }

    /// Copy the command line's selection, the terminal's, or the last output.
    /// False when nothing on screen changed since the copy.
    fn copy_text(&mut self) -> bool {
        let editor_sel = self
            .win
            .tabs
            .get(self.win.active)
            .and_then(|t| t.active())
            .filter(|_| self.win.editor_active)
            .and_then(|p| p.editor.selected_text().map(str::to_string));
        if let Some(text) = editor_sel {
            self.copy_to_clipboard(text);
            return false;
        }
        if let Some(text) = self.selection_text() {
            self.copy_to_clipboard(text);
            if let Some(w) = &self.win.window {
                w.request_redraw();
            }
            return false;
        }
        // no selection: copy the last finished block's output
        let text = self
            .win
            .tabs
            .get(self.win.active)
            .and_then(|t| t.active())
            .and_then(|p| {
                let id = p
                    .session
                    .blocks
                    .lock()
                    .unwrap()
                    .iter()
                    .rev()
                    .find(|b| b.output_range().is_some())
                    .map(|b| b.id)?;
                terminal::block_output_text(&p.session, id)
            })
            .map(rift_core::secrets::mask_owned);
        if let Some(text) = text {
            self.copy_to_clipboard(text);
        }
        true
    }

    /// Focus the pane beside this one.
    fn focus_pane(&mut self, action: AppAction) {
        let dir = match action {
            AppAction::FocusLeft => (-1.0, 0.0),
            AppAction::FocusRight => (1.0, 0.0),
            AppAction::FocusUp => (0.0, -1.0),
            _ => (0.0, 1.0),
        };
        // navigating unzooms first, then moves within the real layout
        if let Some(tab) = self.win.tabs.get_mut(self.win.active) {
            tab.zoomed = None;
        }
        let (lw, lh) = self.logical_size();
        let (rects, _) = self.pane_rects(lw, lh);
        let from_viewer = self.viewer_focused();
        if let Some(tab) = self.win.tabs.get_mut(self.win.active) {
            let from = if from_viewer {
                VIEWER_PANE
            } else {
                tab.active_pane
            };
            match focus_neighbor(&rects, from, dir) {
                // the viewer pane takes focus without being a shell
                Some(VIEWER_PANE) => self.win.viewer_focus = true,
                Some(next) => {
                    if let Some(prev) = tab.active_mut() {
                        prev.selected_block = None;
                    }
                    tab.active_pane = next;
                    self.win.viewer_focus = false;
                }
                None => {}
            }
        }
    }

    /// Scroll the pane by a page or to an end.
    fn scroll_page(&mut self, action: AppAction) {
        if let Some(pane) = self
            .win
            .tabs
            .get_mut(self.win.active)
            .and_then(|t| t.active_mut())
        {
            // a page = the display lines one viewport shows
            let geom = &pane.last_geom;
            let max_off = geom.max_offset();
            let page = geom.page(pane.view_offset);
            pane.view_offset = match action {
                AppAction::ScrollPageUp => (pane.view_offset + page).min(max_off),
                AppAction::ScrollPageDown => pane.view_offset.saturating_sub(page),
                AppAction::ScrollTop => max_off,
                _ => 0,
            };
        }
    }

    /// Open or close the Changes panel.
    fn toggle_review(&mut self) {
        let too_narrow = |app: &Self| {
            app.win.review.open
                && !app.win.review.maximized
                && app.panel_widths(app.logical_size().0).1 == 0.0
        };
        // open but auto-hidden: closing it would change nothing
        // visible, so say why it is not showing instead
        // from the Settings tab (the menu bar), as its keys do: leave
        // it for the shell tab, whose repository the panel shows
        if self.win.settings.open {
            self.win.settings.open = false;
            self.win.settings.focus = None;
        }
        if too_narrow(self) {
            self.toast("Window too narrow for the review panel: widen it".into());
        } else {
            self.win.review.open = !self.win.review.open;
            self.win.review.maximized = false;
            self.win.review.drop_keys();
            if self.win.review.open {
                self.win.review.notice = None;
                self.request_review();
                if too_narrow(self) {
                    self.toast("Window too narrow for the review panel: widen it".into());
                }
            }
        }
    }

    /// Move the divider beside the pane.
    fn resize_pane(&mut self, action: AppAction) {
        // Warp: the divider beside the pane moves 10 px that way
        let step = crate::pane::RESIZE_STEP;
        let (axis, delta) = match action {
            AppAction::ResizePaneLeft => (Axis::Horizontal, -step),
            AppAction::ResizePaneRight => (Axis::Horizontal, step),
            AppAction::ResizePaneUp => (Axis::Vertical, -step),
            _ => (Axis::Vertical, step),
        };
        let (lw, lh) = self.logical_size();
        let area = self.pane_area(lw, lh);
        if let Some(tab) = self.win.tabs.get_mut(self.win.active)
            && tab.zoomed.is_none()
            && tab.root.resize_pane(area, tab.active_pane, axis, delta)
        {
            self.save_session_file();
        }
    }

    fn copy_block_output(&mut self) {
        if let Some((pane_id, block)) = self.selected_or_last_block()
            && !self.run_block_tool(MenuAction::CopyOutput, pane_id, block)
        {
            let text = self
                .win
                .tabs
                .get(self.win.active)
                .and_then(|t| t.pane(pane_id))
                .and_then(|p| terminal::block_output_text(&p.session, block))
                .map(rift_core::secrets::mask_owned);
            if let Some(text) = text {
                self.copy_to_clipboard(text);
            }
        }
    }

    /// Put a block's command back on the command line.
    /// False when the pane is read-only.
    fn reinput_block(&mut self) -> bool {
        if let Some(id) = self.active_pane_id()
            && self.refuse_read_only(id)
        {
            return false;
        }
        if self.win.editor_active
            && let Some((pane_id, block)) = self.selected_or_last_block()
            && let Some(cmd) = self.block_command(pane_id, block)
            && let Some(pane) = self
                .win
                .tabs
                .get_mut(self.win.active)
                .and_then(|t| t.active_mut())
        {
            pane.editor.clear();
            pane.editor.insert(&cmd);
            pane.selected_block = None;
            pane.view_offset = 0;
            self.update_completions();
            self.blink_epoch = Instant::now();
        }
        true
    }

    /// Open the selected block's menu from the keyboard.
    fn open_block_menu(&mut self) {
        if let Some((pane_id, block)) = self.selected_or_last_block() {
            let anchor = self
                .win
                .tabs
                .get(self.win.active)
                .and_then(|t| t.pane(pane_id))
                .and_then(|p| {
                    let y = p.rows.iter().find_map(|r| match r.kind {
                        crate::views::terminal::RowKind::Header(id) if id == block => {
                            Some(r.y + r.h)
                        }
                        _ => None,
                    })?;
                    let g = p.last_grid?;
                    Some((g.x + 24.0, y))
                });
            match anchor {
                Some(pos) => self.open_context_menu(pane_id, block, pos),
                None => {
                    // header offscreen: bring it into view, anchor at
                    // the viewport top (rows cache refreshes next frame)
                    self.jump_to_block(pane_id, block);
                    let pos = self
                        .win
                        .tabs
                        .get(self.win.active)
                        .and_then(|t| t.pane(pane_id))
                        .and_then(|p| p.last_grid)
                        .map(|g| (g.x + 24.0, g.y + g.line_h))
                        .unwrap_or(self.win.mouse);
                    self.open_context_menu(pane_id, block, pos);
                }
            }
        }
    }

    /// Switch to tab `idx`, clearing transient state on the pane being left.
    pub(super) fn switch_tab(&mut self, idx: usize) {
        self.win.settings.open = false;
        if let Some(pane) = self
            .win
            .tabs
            .get_mut(self.win.active)
            .and_then(|t| t.active_mut())
        {
            pane.selected_block = None;
        }
        self.win.active = idx;
        self.win.tabs[idx].clear_activity();
        self.sync_tab_panels();
        self.save_session();
    }

    /// Make the menu bar say what the window in front shows: Show or Hide,
    /// and dimmed items that can do nothing.
    #[cfg(target_os = "macos")]
    pub(super) fn sync_menu_bar(&mut self) {
        if self.menubar.is_none() || !self.win.focused {
            return;
        }
        let win = &self.win;
        let tab = win.tabs.get(win.active);
        let state = crate::menubar::MenuState {
            files: win.explorer.open,
            changes: win.review.open,
            notifications: win.notifications.open,
            ai_limits: win.ai_panel.open,
            full_screen: (win.window.as_ref()).is_some_and(|w| w.fullscreen().is_some()),
            on_top: win.on_top,
            finding: win.search.open || win.viewer.find.is_some(),
            tabs: win.tabs.len(),
            tab: win.active,
            pinned: tab.is_some_and(|t| t.pinned),
            split: tab.is_some_and(|t| t.is_split()),
            panes: tab.is_some_and(|t| t.root.is_split()),
            settings: win.settings.open,
            maximized: tab.is_some_and(|t| t.zoomed.is_some()),
            sync: tab.is_some_and(|t| t.sync_inputs),
            movable: self.can_move_tab(win.active, true, false),
            color: tab.and_then(|t| match t.color {
                None => Some(None),
                Some(rift_core::tab_color::TabColor::Named(k)) => Some(Some(k)),
                Some(_) => None,
            }),
            groups: (win.groups.list.iter())
                .filter(|g| tab.is_some_and(|t| t.group != Some(g.id)))
                .map(|g| (g.id, g.name.clone()))
                .collect(),
            closed_tabs: !win.closed_tabs.is_empty(),
            blocks: tab
                .and_then(|t| t.active())
                .is_some_and(|p| p.session.blocks.lock().unwrap().last().is_some()),
            clears: tab.and_then(|t| t.active()).is_some_and(|p| !p.alt_screen),
        };
        if let Some((bar, _)) = self.menubar.as_mut() {
            bar.show(state);
        }
    }

    /// A menu bar item: replay its chord through `on_key` (identical to the
    /// shortcut); an action with no binding runs directly.
    #[cfg(target_os = "macos")]
    pub(super) fn run_menu_command(&mut self, id: &str, event_loop: &ActiveEventLoop) {
        use crate::menubar::{MenuCommand, chord_for};
        if id == crate::status_item::QUIT_COMPLETELY {
            // the usual quit (it still warns about running commands and
            // connected phones), the helpers included
            self.quit_completely = true;
            self.request_close(CloseScope::App, event_loop);
            if let Some(w) = &self.win.window {
                w.request_redraw();
            }
            return;
        }
        // the menu bar icon's items act on Rift from another app
        if id.starts_with(crate::status_item::PREFIX) {
            crate::status_item::activate();
        }
        let id = id.strip_prefix(crate::status_item::PREFIX).unwrap_or(id);
        let Some(cmd) = MenuCommand::from_id(id) else {
            return;
        };
        let Some(window) = self.win.window.clone() else {
            return;
        };
        let chord = match &cmd {
            MenuCommand::Action(a) => chord_for(&self.keymap, a),
            MenuCommand::Chord(c) => Some(c.clone()),
            MenuCommand::TabColor(_) | MenuCommand::JoinGroup(_) => None,
        };
        if let Some((bar, _)) = self.menubar.as_mut() {
            bar.stale();
        }
        let tab = self.win.active;
        // a question on screen takes every command, as it takes every key
        // (`on_key` sees to the ones with a shortcut; the palette closes)
        let asked = self.modal_open() && !self.win.palette.open;
        if asked && chord.is_none() {
            return;
        }
        if let MenuCommand::TabColor(c) = cmd {
            self.run_menu_action(MenuAction::SetTabColor(tab, c), event_loop);
        } else if let MenuCommand::JoinGroup(id) = cmd {
            self.join_group(tab, id);
        } else if let Some((press, mods)) = chord.as_deref().and_then(crate::script::key_press) {
            let saved = self.win.modifiers;
            self.win.modifiers = mods;
            self.on_key(&press, event_loop, &window);
            self.win.modifiers = saved;
        } else if let MenuCommand::Action(a) = cmd
            && let Some(action) = input::action_from_name(&a)
        {
            self.handle_action(action, event_loop);
        }
        window.request_redraw();
    }
}
