//! The left button (`on_left`): a release ends whatever was held; a press
//! goes to the topmost surface under the pointer. The order of the early
//! returns decides who gets a click. Settings and Remote access targets are
//! in `click_settings.rs`.

use super::*;

impl App {
    pub(crate) fn on_left(
        &mut self,
        state: ElementState,
        event_loop: &ActiveEventLoop,
        window: &Window,
    ) {
        // the button under the pointer shows it is pressed until the release
        let released = state == ElementState::Released;
        self.win.press_at = (!released).then_some(self.win.mouse);
        window.request_redraw();
        if released {
            self.release_left(event_loop, window);
            return;
        }
        if self.press_tip_card(window) {
            return;
        }
        self.hide_tooltip(window);
        if self.click_modal(event_loop, window)
            || self.click_floating(event_loop, window)
            || self.click_bars(window)
        {
            return;
        }
        let (mx, my) = self.win.mouse;
        // a click anywhere else leaves the tree's and the review panel's
        // keyboard focus, and one in a shell pane takes focus from the viewer
        // pane
        self.win.explorer.focused = false;
        self.win.review.drop_keys();
        self.win.review.commit_focus = false;
        if !self.win.settings.open && self.win.mouse.1 > self.strip_h() {
            self.win.viewer_focus = false;
        }
        // a program tracking the mouse (vim, tmux, htop) gets the click
        if !self.win.settings.open && self.report_button(crate::mouse::LEFT, true) {
            self.win.last_click = None;
            window.request_redraw();
            return;
        }
        let target = self
            .win
            .hits
            .iter()
            .find(|h| h.contains(mx, my))
            .map(|h| h.target.clone());
        self.end_edits_outside(&target);
        // an open select list: a click outside its options only closes it
        if self.win.settings.dropdown.is_some()
            && !matches!(target, Some(ClickTarget::SettingsOption(_)))
        {
            self.win.settings.dropdown = None;
            window.request_redraw();
            return;
        }
        // the tab strip leaves the Settings tab for a shell tab (its own
        // entry, after the shells, shows it again)
        if let Some(ClickTarget::TabSelect(i)) = target {
            if i >= self.win.tabs.len() {
                if self.win.settings.tab {
                    self.win.settings.open = true;
                }
                window.request_redraw();
                return;
            }
            self.win.settings.open = false;
        }
        match &target {
            Some(target) => {
                self.click_target(target, event_loop, window);
                window.request_redraw();
            }
            None => self.click_empty(window),
        }
    }

    /// The button came up: end the drag, selection or link press it held.
    fn release_left(&mut self, event_loop: &ActiveEventLoop, window: &Window) {
        if self.win.prompt_editor.is_some() || self.win.toolbar_editor.is_some() {
            self.arranger_release();
            window.request_redraw();
            return;
        }
        // a drag selecting in the config.toml pane, or over source
        // lines, ends
        if let Some(e) = self.win.viewer.edit.as_mut() {
            e.dragging = false;
        }
        self.win.viewer.line_drag = false;
        // a held Settings › Profiles row: dropped, or clicked
        if self.release_profile_row() || self.release_account_row() {
            window.request_redraw();
            return;
        }
        self.win.link_drag = None;
        if self.report_button(crate::mouse::LEFT, false) {
            window.request_redraw();
            return;
        }
        if self.win.drag.take().is_some() {
            self.save_session(); // divider position
        }
        if self.end_scrollbar_drag() {
            window.request_redraw();
            return;
        }
        // a tab released outside its strip: into another window, or out
        // into a window of its own (`tab_move`)
        if let Some(d) = self.win.tab_drag.take()
            && d.live
            && self.release_tab_drag(d, event_loop)
        {
            window.request_redraw();
            return;
        }
        if let Some(d) = self.win.pane_drag.take() {
            if d.live
                && let Some(target) = d.target
            {
                self.drop_pane(d.pane, d.from_tab, target);
            } else if d.live && d.from_tab != self.win.active && d.from_tab < self.win.tabs.len() {
                // released nowhere after opening another tab: back home
                self.switch_tab(d.from_tab);
            }
            self.update_cursor_icon(window);
            window.request_redraw();
            return;
        }
        if self.win.editor_drag.take().is_some() {
            return;
        }
        let pending = self.win.pending_sel.take();
        let selecting = pending.as_ref().is_some_and(|p| p.started);
        let link = self.win.link_press.take().filter(|_| !selecting);
        if let Some((pane, pressed)) = link {
            self.click_link(pane, &pressed);
            window.request_redraw();
        } else if let Some(p) = pending.filter(|p| !p.started && !p.focusing) {
            // Warp: a click (no drag) on a command's output selects its
            // block; not the click that focused its pane
            self.select_block_at(p.pane, p.abs);
            window.request_redraw();
        }
        if selecting
            && self.config.copy_on_select
            && let Some(text) = self.selection_text()
        {
            self.copy_to_clipboard(text);
        }
        if self
            .win
            .slider_drag
            .take()
            .is_some_and(|(id, _)| !id.starts_with("collection."))
        {
            self.save_config();
        }
    }

    /// The dialogs that take every click while open. True when one did.
    fn click_modal(&mut self, event_loop: &ActiveEventLoop, window: &Window) -> bool {
        let (mx, my) = self.win.mouse;
        let inside =
            |r: &[f32; 4]| mx >= r[0] && mx < r[0] + r[2] && my >= r[1] && my < r[1] + r[3];
        if self.win.confirm.is_some() {
            let unsaved = match &self.win.confirm {
                Some(ConfirmClose {
                    action: ConfirmAction::ConfigUnsaved(leave),
                    ..
                }) => Some(leave.clone()),
                _ => None,
            };
            let save_shut = self
                .win
                .viewer
                .edit
                .as_ref()
                .is_some_and(|e| e.errors() > 0);
            if inside(&self.win.confirm_rects[1]) {
                // Save stays shut while the text has errors
                if !(unsaved.is_some() && save_shut)
                    && let Some(c) = self.win.confirm.take()
                {
                    self.perform_confirmed(c.action, event_loop);
                }
            } else if inside(&self.win.confirm_rects[0]) {
                self.cancel_confirm();
            } else if let Some(leave) = unsaved.filter(|_| inside(&self.win.confirm_rects[2])) {
                // Discard
                self.win.confirm = None;
                self.answer_config_unsaved(false, leave, event_loop);
            }
            window.request_redraw();
            return true;
        }
        if self.win.prompt_editor.is_some() || self.win.toolbar_editor.is_some() {
            self.arranger_press();
            window.request_redraw();
            return true;
        }
        if self.ai_dialog_shown() {
            let act = self.win.ai_dialog_hits.acts.iter();
            if let Some(act) = act.clone().find(|(r, _)| inside(r)).map(|(_, a)| *a) {
                self.ai_dialog_act(act, event_loop);
            }
            window.request_redraw();
            return true;
        }
        if self.win.whats_new.open {
            let h = self.win.whats_new_hits;
            if inside(&h.close) || inside(&h.done) || !inside(&h.card) {
                self.win.whats_new.open = false;
            }
            window.request_redraw();
            return true;
        }
        if self.win.compare.open {
            let h = self.win.compare_hits;
            if inside(&h.close) || !inside(&h.card) {
                self.win.compare.close();
            }
            window.request_redraw();
            return true;
        }
        if self.win.notifications.open {
            let h = self.win.notifications_hits.clone();
            if inside(&h.close) {
                self.close_notifications();
            } else if inside(&h.mark_read) {
                self.mark_all_read();
            } else if let Some((_, f)) = h.chips.iter().find(|(r, _)| inside(r)) {
                self.win.notifications.set_filter(*f);
            } else if let Some((_, id)) = h.rows.iter().find(|(r, _)| inside(r)) {
                self.close_notifications();
                self.show_attention(*id);
            } else if !inside(&h.card) {
                // outside closes; the inbox button itself must not reopen it
                self.close_notifications();
            }
            window.request_redraw();
            return true;
        }
        if self.win.ai_panel.open {
            let h = &self.win.ai_panel_hits;
            if let Some((_, press)) = h.presses.iter().find(|(r, _)| inside(r)) {
                let press = press.clone();
                self.press_ai_panel(press, event_loop);
            } else if !inside(&h.card) {
                // outside closes; the gauge itself must not reopen it
                self.win.ai_panel.close();
            }
            window.request_redraw();
            return true;
        }
        false
    }

    /// Toasts, menus and the palette, which float over the page. True when
    /// one took the click.
    fn click_floating(&mut self, event_loop: &ActiveEventLoop, window: &Window) -> bool {
        let (mx, my) = self.win.mouse;
        let inside =
            |r: &[f32; 4]| mx >= r[0] && mx < r[0] + r[2] && my >= r[1] && my < r[1] + r[3];
        // an open menu is drawn over the toasts: its rows come first
        if self.win.context_menu.open {
            if let Some((i, _)) = self.win.rename {
                self.commit_rename(i);
            }
            let at = (mx, my);
            match context_menu::hit_at(&self.win.context_menu_hits, at) {
                // the tabs changed since the last frame: the row under the
                // pointer may name another tab
                Some(_) if self.menu_is_stale() => self.win.context_menu.close(),
                Some(h) => {
                    let pick = self.win.context_menu.pick(h.item, h.child);
                    if let context_menu::MenuPick::Run(action) = pick {
                        self.run_menu_action(action, event_loop);
                    }
                }
                None => self.win.context_menu.close(),
            }
            window.request_redraw();
            return true;
        }
        // status toasts: ✕ dismisses, the button acts, the chip eats the click
        if let Some(t) = self
            .win
            .toast_hits
            .iter()
            .find(|t| inside(&t.rect))
            .copied()
        {
            let (action, draft, payload) = self
                .win
                .toasts
                .iter()
                .find(|x| x.id == t.id)
                .map_or((None, None, None), |x| {
                    (x.action, x.draft.clone(), x.payload.clone())
                });
            if t.close.is_some_and(|r| inside(&r)) {
                self.win.toasts.retain(|x| x.id != t.id);
            } else if let (Some(r), Some(action)) = (t.action, action)
                && inside(&r)
            {
                self.win.toasts.retain(|x| x.id != t.id);
                match action {
                    ToastAction::CopyDraft => {
                        if let Some(text) = draft
                            && self.copy_to_clipboard(text)
                        {
                            self.toast_done("Draft copied".into());
                        }
                    }
                    ToastAction::CopyCommands => {
                        if let Some(text) = draft
                            && self.copy_to_clipboard(text)
                        {
                            self.toast_done("Install commands copied".into());
                        }
                    }
                    // the file beside the Settings page, as its own
                    // "Open config.toml" does
                    ToastAction::OpenConfig => {
                        if let Some(path) = rift_core::config::config_path() {
                            self.open_settings();
                            self.open_config_viewer(&path);
                        }
                    }
                    ToastAction::RetryCopy => {
                        if let Some((text, html)) = payload
                            && self.copy_rich_to_clipboard(text, html)
                        {
                            self.toast_done("Copied".into());
                        }
                    }
                    ToastAction::OpenPath => {
                        if let Some((path, _)) = payload {
                            self.open_viewer(std::path::Path::new(&path));
                        }
                    }
                }
            }
            window.request_redraw();
            return true;
        }
        // notification toasts float over everything below the modals
        if let Some(t) = self
            .win
            .note_toast_hits
            .iter()
            .find(|t| inside(&t.rect))
            .copied()
        {
            let note = self
                .win
                .app_notes
                .iter()
                .find(|n| n.id == t.id)
                .map(|n| n.action);
            self.win.note_toasts.retain(|(id, _)| *id != t.id);
            self.win.app_notes.retain(|n| n.id != t.id);
            if !inside(&t.close) {
                match note {
                    Some(AppNoteAction::Update) => {
                        self.handle_action(AppAction::UpdateRift, event_loop);
                    }
                    Some(AppNoteAction::WhatsNew) => {
                        self.handle_action(AppAction::WhatsNew, event_loop);
                    }
                    Some(AppNoteAction::Permissions) => {
                        self.win
                            .settings
                            .open_page(crate::views::settings::Page::Permissions);
                    }
                    Some(AppNoteAction::Sample) => {
                        self.toast("A real one restarts Rift into the update".into())
                    }
                    Some(AppNoteAction::None) => {}
                    None => self.show_attention(t.id),
                }
            }
            window.request_redraw();
            return true;
        }
        if let Some((i, _)) = &self.win.rename {
            // clicking anywhere commits the rename
            let i = *i;
            self.commit_rename(i);
        }
        if self.win.chip_menu.is_some() {
            match self.win.chip_menu_rows.iter().find(|(r, _)| inside(r)) {
                Some(&(_, i)) => self.apply_chip_menu(i),
                None if inside(&self.win.chip_menu_card) => {}
                None => self.win.chip_menu = None,
            }
            window.request_redraw();
            return true;
        }
        if self.win.palette.open {
            let chip = self.win.hits.iter().find_map(|h| match h.target {
                ClickTarget::PaletteMode(i) if h.contains(mx, my) => Some(i as usize),
                _ => None,
            });
            if let Some(mode) = chip.and_then(|i| crate::views::palette::MODES.get(i)) {
                self.open_palette(mode.0);
                window.request_redraw();
                return true;
            }
            let row = self
                .win
                .palette_row_hits
                .iter()
                .find(|(r, _)| mx >= r[0] && mx < r[0] + r[2] && my >= r[1] && my < r[1] + r[3])
                .map(|(_, i)| *i);
            match row {
                // the dialog's body (save, theme picker): a click stays
                Some(crate::views::palette::HIT_BODY) => {}
                Some(crate::views::palette::HIT_CANCEL) | None => self.win.palette.open = false,
                // the theme picker: a theme previews, Apply keeps it
                Some(crate::views::palette::HIT_APPLY) => {
                    let selected = self.win.palette.selected;
                    if let Some(m) = self.win.palette_results.get(selected) {
                        let action = m.item.action.clone();
                        self.run_palette_action(action, event_loop);
                    }
                }
                Some(i) if self.win.palette.mode == crate::views::palette::PaletteMode::Themes => {
                    self.win.palette.selected = i;
                }
                Some(i) => {
                    if let Some(m) = self.win.palette_results.get(i) {
                        let action = m.item.action.clone();
                        self.run_palette_action(action, event_loop);
                    }
                }
            }
            window.request_redraw();
            return true;
        }
        false
    }

    /// The find bar, the side panels and the viewer. True when one took the
    /// click.
    fn click_bars(&mut self, window: &Window) -> bool {
        let (mx, my) = self.win.mouse;
        let inside =
            |r: &[f32; 4]| mx >= r[0] && mx < r[0] + r[2] && my >= r[1] && my < r[1] + r[3];
        // find's previous / next / close buttons
        if self.win.search.open
            && !self.over_maximized_review()
            && let Some(i) = self.win.search_nav.iter().position(inside)
        {
            match i {
                0 | 1 => self.step_match(i == 0),
                _ => self.close_find(),
            }
            window.request_redraw();
            return true;
        }
        // find-bar toggles (the block filter's in filter mode), and the
        // "in block" chip that widens find to the pane
        if self.win.search.open
            && !self.over_maximized_review()
            && let Some(i) = self.win.search_chips.iter().position(inside)
        {
            if self.win.filter_editing {
                self.filter_chip(i);
            } else {
                match i {
                    0 => self.win.search.case_sensitive = !self.win.search.case_sensitive,
                    1 => self.win.search.regex = !self.win.search.regex,
                    _ => self.win.search.scope = None,
                }
                self.refresh_search(true);
            }
            window.request_redraw();
            return true;
        }
        // config.toml beside Settings: its clicks, and focus back to the
        // page on a click beside it
        if self.win.settings.open && self.win.config_viewer {
            if inside(&self.win.viewer_rect) && self.on_panel_click(inside) {
                self.win.last_click = None;
                window.request_redraw();
                return true;
            }
            self.win.viewer_focus = false;
        }
        if !self.win.settings.open && self.on_panel_click(inside) {
            self.win.last_click = None;
            window.request_redraw();
            return true;
        }
        false
    }

    /// A click beside an open field or recording ends it.
    fn end_edits_outside(&mut self, target: &Option<ClickTarget>) {
        // any click but another row ends a shortcut recording
        if !matches!(target, Some(ClickTarget::SettingsKeybind(_))) {
            self.win.settings.recording = None;
        }
        // a click outside the rail's search field lets it go (its query stays)
        if !matches!(target, Some(ClickTarget::RailSearch)) {
            self.win.rail.focused = false;
        }
        // a click outside the relay field ends its edit (saved when valid)
        if self.win.settings.remote.relay_edit.is_some()
            && !matches!(target, Some(ClickTarget::RemoteRelay))
        {
            self.commit_relay_edit();
        }
        // a click outside the edited text field ends its edit (saved when
        // valid; else dropped, and the reason shows)
        if let Some((editing, _)) = &self.win.settings.text_edit
            && *target != Some(ClickTarget::SettingsText(editing))
        {
            self.commit_text_edit(false);
        }
        // a click outside the history pane (and its command line) closes it
        if self.win.history.open
            && !matches!(
                target,
                Some(
                    ClickTarget::HistoryRow(_)
                        | ClickTarget::HistoryScope(_)
                        | ClickTarget::HistoryClose
                        | ClickTarget::Editor(_)
                )
            )
        {
            self.win.history.close();
        }
    }

    /// What a press on a named target does. Every target is listed here, so
    /// a new one does not compile until it has a home.
    fn click_target(
        &mut self,
        target: &ClickTarget,
        event_loop: &ActiveEventLoop,
        window: &Window,
    ) {
        match target {
            ClickTarget::Block(..)
            | ClickTarget::BlockDuration(..)
            | ClickTarget::BlockChevron(..)
            | ClickTarget::BlockCopy(..)
            | ClickTarget::BlockMenu(..)
            | ClickTarget::StickyRestore(..)
            | ClickTarget::JumpToBlock(..)
            | ClickTarget::JumpToBlockEnd(..)
            | ClickTarget::Scrollbar(..)
            | ClickTarget::Subshell(..) => self.click_blocks(target),
            ClickTarget::TabSelect(..)
            | ClickTarget::RailSearch
            | ClickTarget::RailFold
            | ClickTarget::RailPane(..)
            | ClickTarget::GroupHeader(..)
            | ClickTarget::TabClose(..)
            | ClickTarget::TabNew
            | ClickTarget::TabProfiles
            | ClickTarget::ToggleExplorer
            | ClickTarget::ToggleReview
            | ClickTarget::ReviewUnavailable
            | ClickTarget::ToggleNotifications
            | ClickTarget::ToggleAiLimits
            | ClickTarget::TogglePalette
            | ClickTarget::ToggleSettings
            | ClickTarget::ToolbarMore(_)
            | ClickTarget::UpdateChip
            | ClickTarget::RemoteChip
            | ClickTarget::AdminBadge
            | ClickTarget::TrafficLight(..)
            | ClickTarget::WindowDrag => self.click_strip(target, event_loop, window),
            ClickTarget::Chip(..)
            | ClickTarget::GhostKey(..)
            | ClickTarget::GhostIgnore(..)
            | ClickTarget::Editor(..)
            | ClickTarget::PaneFocus(..)
            | ClickTarget::PaneHeader(..)
            | ClickTarget::PaneMenu(..)
            | ClickTarget::PaneClose(..)
            | ClickTarget::Exited(..)
            | ClickTarget::PaletteMode(..)
            | ClickTarget::HistoryScope(..)
            | ClickTarget::HistoryClose
            | ClickTarget::HistoryRow(..)
            | ClickTarget::CompletionRow(..)
            | ClickTarget::Welcome(..)
            | ClickTarget::PaneSplit(..)
            | ClickTarget::HandleDrag(..) => self.click_panes(target, event_loop),
            ClickTarget::RemotePair
            | ClickTarget::RemoteViewOnly
            | ClickTarget::RemotePairCancel
            | ClickTarget::RemoteHistory
            | ClickTarget::RemoteInstallTunnel
            | ClickTarget::RemoteCopyLink
            | ClickTarget::RemoteRelay
            | ClickTarget::RemoteRelayRetry
            | ClickTarget::RemoteRelaySettings
            | ClickTarget::RemotePermission(..)
            | ClickTarget::RemoteRevoke(..) => self.click_remote(target),
            ClickTarget::SettingsNoop
            | ClickTarget::RemoteHistoryList
            | ClickTarget::SettingsNav(..)
            | ClickTarget::SettingsClose
            | ClickTarget::SettingsOption(..)
            | ClickTarget::SettingsReset(..)
            | ClickTarget::SettingsUpdate
            | ClickTarget::SettingsCheckUpdates
            | ClickTarget::SettingsWhatsNew
            | ClickTarget::SettingsPlaySound(..)
            | ClickTarget::SettingsTestAlert(..)
            | ClickTarget::SettingsNotifyPermission
            | ClickTarget::SettingsOpenFullDisk
            | ClickTarget::SettingsRevealHelper
            | ClickTarget::SettingsRestartHelper
            | ClickTarget::SettingsRingBell
            | ClickTarget::SettingsText(..)
            | ClickTarget::ProfileRow(..)
            | ClickTarget::Profile(..)
            | ClickTarget::ProfileAdd
            | ClickTarget::AiAccountRow(..)
            | ClickTarget::AiAccount(..)
            | ClickTarget::AiAccountAdd
            | ClickTarget::Collection(..)
            | ClickTarget::SettingsCopyVersion
            | ClickTarget::SettingsOpenConfig
            | ClickTarget::SettingsToggle(..)
            | ClickTarget::SettingsStep(..)
            | ClickTarget::SettingsEditPrompt
            | ClickTarget::SettingsEditToolbar
            | ClickTarget::SettingsSegment(..)
            | ClickTarget::SettingsCycle(..)
            | ClickTarget::SettingsSlider(..)
            | ClickTarget::SettingsKeybind(..)
            | ClickTarget::SettingsKeybindReset(..)
            | ClickTarget::SettingsKeybindResetAll
            | ClickTarget::SettingsReloadConfig
            | ClickTarget::SettingsThemeFilter(..)
            | ClickTarget::SettingsOpenThemes
            | ClickTarget::SettingsTheme(..) => self.click_settings(target, event_loop),
        }
    }

    /// A press on no target: the terminal's own text.
    fn click_empty(&mut self, window: &Window) {
        let (mx, my) = self.win.mouse;
        let active_pane = self.win.tabs.get(self.win.active).map(|t| t.active_pane);
        if let Some(id) = active_pane {
            let clicks = self.click_count();
            if self.reveal_secret_at(id, mx, my) {
                // a masked secret shows for a moment (`mask_secrets`)
                self.win.last_click = None;
            } else if self.try_open_url(id) {
                self.win.last_click = None;
            } else {
                self.press_selection(id, clicks);
                self.press_link(id, clicks);
            }
            window.request_redraw();
        }
    }

    /// Blocks, their headers and the scrollbar.
    fn click_blocks(&mut self, target: &ClickTarget) {
        match target {
            ClickTarget::Block(pane, id) | ClickTarget::BlockDuration(pane, id) => {
                // Warp: clicking a block selects it (again deselects);
                // ⌘-click toggles it in the selection, ⇧-click a range
                let (pane, id) = (*pane, *id);
                let same_pane = self
                    .win
                    .tabs
                    .get(self.win.active)
                    .is_some_and(|t| t.active_pane == pane);
                if !(same_pane && self.click_block_with_mods(pane, id))
                    && let Some(tab) = self.win.tabs.get_mut(self.win.active)
                {
                    if tab.active_pane != pane
                        && let Some(prev) = tab.active_mut()
                    {
                        prev.selected_block = None;
                    }
                    tab.active_pane = pane;
                    if let Some(p) = tab.pane_mut(pane) {
                        p.block_selection.clear();
                        p.selected_block = if p.selected_block == Some(id) {
                            None
                        } else {
                            Some(id)
                        };
                    }
                }
            }
            ClickTarget::BlockChevron(pane, id) => {
                if let Some((_, tab)) = self.find_tab_of_pane(*pane)
                    && let Some(p) = tab.pane(*pane)
                {
                    p.session.blocks.lock().unwrap().toggle_collapsed(*id);
                }
            }
            ClickTarget::BlockCopy(pane, id) => {
                let text = self
                    .find_tab_of_pane(*pane)
                    .and_then(|(_, tab)| tab.pane(*pane))
                    .and_then(|p| terminal::block_output_text(&p.session, *id))
                    .map(rift_core::secrets::mask_owned);
                match text {
                    Some(text) => {
                        if self.copy_to_clipboard(text) {
                            // the button turns into a check for a moment
                            self.win.copied = Some((*pane, *id, Instant::now()));
                            self.toast_done("Copied output".into());
                        }
                    }
                    None => self.toast("Nothing to copy: this command printed no output".into()),
                }
            }
            ClickTarget::BlockMenu(pane, id) => {
                // drops down from the ⋮ button
                let at = self
                    .win
                    .hits
                    .iter()
                    .find(|h| h.target == ClickTarget::BlockMenu(*pane, *id))
                    .map_or(self.win.mouse, |h| (h.rect[0], h.rect[1] + h.rect[3] + 2.0));
                self.open_context_menu(*pane, *id, at);
            }
            ClickTarget::StickyRestore(pane) => self.toggle_sticky_header(*pane),
            ClickTarget::JumpToBlock(pane, id) => {
                self.jump_to_block(*pane, *id);
            }
            ClickTarget::JumpToBlockEnd(pane, id) => {
                self.jump_to_block_end(*pane, *id);
            }
            ClickTarget::Scrollbar(pane) => self.press_scrollbar(*pane, self.win.mouse.1),
            ClickTarget::Subshell(pane, part) => self.answer_subshell(*pane, *part),
            // `click_target` names every target once
            _ => debug_assert!(false, "not one of the blocks targets: {target:?}"),
        }
    }

    /// The tab strip or rail, its buttons and the titlebar.
    fn click_strip(&mut self, target: &ClickTarget, event_loop: &ActiveEventLoop, window: &Window) {
        match target {
            // ⌘-click (Ctrl+click off macOS) / ⇧-click pick tabs for "Group tabs"
            ClickTarget::TabSelect(i)
                if *i < self.win.tabs.len()
                    && (input::primary(self.win.modifiers) || self.win.modifiers.shift_key()) =>
            {
                self.pick_tab(*i, self.win.modifiers.shift_key());
            }
            ClickTarget::RailSearch => self.win.rail.focused = true,
            ClickTarget::RailFold => self.toggle_rail_fold(),
            ClickTarget::RailPane(id) => self.focus_rail_pane(*id),
            ClickTarget::GroupHeader(id) => {
                if self.click_count() == 2 {
                    // the first click of the pair folded it: undo that
                    self.toggle_group(*id);
                    self.start_group_rename(*id);
                } else {
                    self.toggle_group(*id);
                }
            }
            ClickTarget::TabSelect(i) => {
                let i = *i;
                self.drop_picks();
                if i < self.win.tabs.len() {
                    // double-click renames (Warp); a press arms drag-reorder
                    if self.click_count() == 2 {
                        self.start_rename(i);
                    }
                    if i != self.win.active {
                        self.switch_tab(i);
                    }
                    let pos = self.tab_drag_coord();
                    let vertical = self.config.tab_layout == rift_core::TabLayout::Vertical;
                    let grab = self
                        .win
                        .hits
                        .iter()
                        .find(|h| h.target == ClickTarget::TabSelect(i))
                        .map(|h| pos - if vertical { h.rect[1] } else { h.rect[0] })
                        .unwrap_or(0.0);
                    self.win.tab_drag = Some(TabDrag {
                        index: i,
                        origin: i,
                        start: pos,
                        press: pos,
                        grab,
                        live: false,
                        at: self.win.mouse,
                    });
                }
            }
            ClickTarget::TabClose(i) => {
                // closing a tab closes all its panes (warns if busy)
                self.request_close(CloseScope::Tab(self.tab_uid(*i)), event_loop);
            }
            ClickTarget::TabNew => self.spawn_new_tab(),
            ClickTarget::TabProfiles => {
                let at = self
                    .win
                    .hits
                    .iter()
                    .find(|h| h.target == ClickTarget::TabProfiles)
                    .map(|h| (h.rect[0], h.rect[1] + h.rect[3] + 4.0));
                self.open_profile_menu(at.unwrap_or(self.win.mouse));
            }
            ClickTarget::ToggleExplorer => {
                self.handle_action(AppAction::ToggleExplorer, event_loop)
            }
            ClickTarget::ToggleReview => self.handle_action(AppAction::ToggleReview, event_loop),
            // dimmed on the Settings tab: its tooltip says why
            ClickTarget::ReviewUnavailable => {}
            ClickTarget::ToggleNotifications => {
                self.handle_action(AppAction::AttentionCenter, event_loop)
            }
            ClickTarget::ToggleAiLimits => self.handle_action(AppAction::AiLimits, event_loop),
            ClickTarget::TogglePalette => self.handle_action(AppAction::TogglePalette, event_loop),
            ClickTarget::ToggleSettings => self.handle_action(AppAction::OpenSettings, event_loop),
            ClickTarget::ToolbarMore(items) => self.open_toolbar_more(items),
            ClickTarget::UpdateChip => self.handle_action(AppAction::UpdateRift, event_loop),
            ClickTarget::RemoteChip => {
                self.win
                    .settings
                    .open_page(crate::views::settings::Page::Remote);
                self.poll_remote(true);
            }
            // the admin shield only explains itself (its tooltip)
            ClickTarget::AdminBadge => {}
            ClickTarget::TrafficLight(i) => match i {
                0 => self.request_close(CloseScope::Window, event_loop),
                _ if self.headless => {}
                1 => window.set_minimized(true),
                _ => window.set_maximized(!window.is_maximized()),
            },
            // the empty strip: a double-click zooms the window (the titlebar's
            // own gesture), a press drags it
            // (the drop-down hotkey window stays where it hangs)
            ClickTarget::WindowDrag if !self.headless && self.win.dropdown.is_none() => {
                if self.click_count() == 2 {
                    window.set_maximized(!window.is_maximized());
                } else {
                    let _ = window.drag_window();
                }
            }
            ClickTarget::WindowDrag => {}
            // `click_target` names every target once
            _ => debug_assert!(false, "not one of the strip targets: {target:?}"),
        }
    }

    /// Panes, their command line, history and the welcome list.
    fn click_panes(&mut self, target: &ClickTarget, event_loop: &ActiveEventLoop) {
        match target {
            ClickTarget::Chip(pane, rift_core::PromptChip::GitDiff) => {
                // opens the review of that pane's repository (focused first);
                // a second click closes it, like the tab bar's button
                if let Some(tab) = self.win.tabs.get_mut(self.win.active) {
                    tab.active_pane = *pane;
                }
                self.handle_action(AppAction::ToggleReview, event_loop)
            }
            ClickTarget::Chip(pane, rift_core::PromptChip::GithubPr) => {
                let url = self
                    .win
                    .tabs
                    .get(self.win.active)
                    .and_then(|t| t.pane(*pane))
                    .and_then(|p| p.pr.as_ref())
                    .map(|pr| pr.url.clone());
                if let Some(url) = url {
                    self.open_target(&url);
                }
            }
            ClickTarget::Chip(pane, chip) => {
                if let Some(kind) = crate::views::chip_menu::ChipKind::of(*chip) {
                    self.open_chip_menu(*pane, kind);
                }
            }
            ClickTarget::GhostKey(pane) => self.open_accept_key_menu(*pane),
            ClickTarget::GhostIgnore(pane) => self.ignore_ghost(*pane),
            ClickTarget::Editor(pane) => {
                let pane = *pane;
                let clicks = self.click_count();
                self.click_editor(pane, clicks);
                self.win.editor_drag = Some(pane);
            }
            ClickTarget::PaneFocus(id) => {
                let id = *id;
                let mut focusing = false;
                if let Some(tab) = self.win.tabs.get_mut(self.win.active) {
                    if tab.active_pane != id
                        && let Some(prev) = tab.active_mut()
                    {
                        prev.selected_block = None;
                        focusing = true;
                    }
                    tab.active_pane = id;
                }
                let clicks = self.click_count();
                if self.try_open_url(id) {
                    self.win.last_click = None;
                } else {
                    self.press_selection(id, clicks);
                    // a click that focuses another pane only focuses it
                    if let Some(p) = self.win.pending_sel.as_mut() {
                        p.focusing = focusing;
                    }
                    self.press_link(id, clicks);
                }
            }
            ClickTarget::PaneHeader(id) => {
                // focus the pane; dragging the bar past the slop moves it
                let id = *id;
                if let Some(tab) = self.win.tabs.get_mut(self.win.active) {
                    if tab.active_pane != id
                        && let Some(prev) = tab.active_mut()
                    {
                        prev.selected_block = None;
                    }
                    tab.active_pane = id;
                }
                self.win.pane_drag = Some(PaneDrag {
                    pane: id,
                    from_tab: self.win.active,
                    press: self.win.mouse,
                    live: false,
                    target: None,
                    hover_tab: None,
                });
            }
            ClickTarget::PaneMenu(id) => {
                let id = *id;
                if let Some(tab) = self.win.tabs.get_mut(self.win.active) {
                    tab.active_pane = id;
                }
                // drops down from the ⋮ button
                let at = self
                    .win
                    .hits
                    .iter()
                    .find(|h| h.target == ClickTarget::PaneMenu(id))
                    .map_or(self.win.mouse, |h| (h.rect[0], h.rect[1] + h.rect[3] + 4.0));
                self.open_terminal_menu(id, at);
            }
            ClickTarget::PaneClose(id) => {
                self.request_close(CloseScope::Pane(*id), event_loop);
            }
            ClickTarget::Exited(id, part) => match part {
                crate::views::exited::Part::Restart => self.restart_pane(*id),
                crate::views::exited::Part::Close => {
                    self.request_close(CloseScope::Pane(*id), event_loop)
                }
            },
            ClickTarget::PaletteMode(i) => {
                if let Some(m) = crate::views::palette::MODES.get(*i as usize) {
                    self.open_palette(m.0);
                }
            }
            ClickTarget::HistoryScope(scope) => {
                self.win.history.set_scope(*scope);
                self.search_results_if_wanted();
            }
            ClickTarget::HistoryClose => self.win.history.close(),
            // a found run: a click previews it, a second puts it on the
            // command line (it never runs from a click)
            ClickTarget::HistoryRow(i)
                if self.win.history.scope == crate::views::history::Scope::Results =>
            {
                if self.win.history.selected == *i && self.click_count() >= 2 {
                    self.take_history(HistoryUse::Edit);
                } else {
                    self.win.history.selected = *i;
                }
            }
            ClickTarget::HistoryRow(i) => {
                // a click picks the row onto the command line; a second runs it
                if self.win.history.selected == *i && self.click_count() >= 2 {
                    self.take_history(HistoryUse::Run);
                } else {
                    self.win.history.selected = *i;
                    self.take_history(HistoryUse::Edit);
                }
            }
            ClickTarget::CompletionRow(i) => {
                self.win.completion.selected = *i;
                self.accept_selected();
                self.blink_epoch = Instant::now();
            }
            ClickTarget::Welcome(i) => match i {
                0 => self.handle_action(AppAction::SplitRight, event_loop),
                1 => self.handle_action(AppAction::TogglePalette, event_loop),
                2 => self.open_history(),
                3 => self.handle_action(AppAction::ToggleExplorer, event_loop),
                _ => self.handle_action(AppAction::OpenSettings, event_loop),
            },
            ClickTarget::PaneSplit(id) => {
                if let Some(tab) = self.win.tabs.get_mut(self.win.active) {
                    tab.active_pane = *id;
                }
                self.win.viewer_focus = false;
                self.split_active(Axis::Horizontal);
            }
            ClickTarget::HandleDrag(path, index) => {
                // a double-click gives the split's panes equal shares (Warp)
                if self.click_count() == 2 {
                    if let Some(tab) = self.win.tabs.get_mut(self.win.active)
                        && tab.root.equalize(path)
                    {
                        self.save_session_file();
                    }
                } else {
                    // drag: find the split node's area from the current layout
                    let (lw, lh) = self.logical_size();
                    let (_, handles) = self.pane_rects(lw, lh);
                    if let Some(hr) = handles
                        .iter()
                        .find(|h| &h.path == path && h.index == *index)
                    {
                        self.win.drag = Some(DragState {
                            path: path.clone(),
                            index: *index,
                            axis: hr.axis,
                            area: hr.area,
                        });
                    }
                }
            }
            // `click_target` names every target once
            _ => debug_assert!(false, "not one of the panes targets: {target:?}"),
        }
    }
}
