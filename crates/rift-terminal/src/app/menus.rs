//! Context menus: what each one offers and what its rows do.

use super::*;

impl App {
    /// Open the block context menu at `pos` (mouse position for right-click,
    /// header anchor for ⌃M).
    pub(super) fn open_context_menu(
        &mut self,
        pane_id: PaneId,
        block: rift_core::BlockId,
        pos: (f32, f32),
    ) {
        let Some(pane) = self
            .win
            .tabs
            .get(self.win.active)
            .and_then(|t| t.pane(pane_id))
        else {
            return;
        };
        let (collapsed, bookmarked, has_output, has_cwd, has_branch) = {
            let blocks = pane.session.blocks.lock().unwrap();
            let Some(b) = blocks.iter().find(|b| b.id == block) else {
                return;
            };
            (
                b.collapsed,
                b.bookmarked,
                b.output_range().is_some(),
                b.cwd.is_some(),
                b.branch.is_some(),
            )
        };
        if let Some(items) = self.multi_block_menu(pane_id, block) {
            self.win.context_menu = ContextMenuState {
                open: true,
                pane: pane_id,
                block,
                pos,
                items,
                selected: None,
            };
            return;
        }
        let filter = pane.filter.get(block).map(|f| f.enabled);
        let rerun_ok = self.win.editor_active;
        // copies are masked while `mask_secrets` is on; this one is not
        let unmasked = rift_core::secrets::active().is_some().then(|| {
            MenuItem::new("Copy output unmasked", MenuAction::CopyOutputUnmasked)
                .enabled(has_output)
        });
        let mut items = vec![
            MenuItem::new("Copy command", MenuAction::CopyCommand),
            MenuItem::new("Copy output", MenuAction::CopyOutput).enabled(has_output),
        ];
        items.extend(unmasked);
        items.extend([
            MenuItem::new("Copy both", MenuAction::CopyBoth).enabled(has_output),
            // every copy sits in this group: the formatted ones beside Copy both
            MenuItem::new("Copy as HTML", MenuAction::CopyHtml),
            MenuItem::new("Copy as Markdown", MenuAction::CopyMarkdown),
            MenuItem::new("Copy working directory", MenuAction::CopyCwd).enabled(has_cwd),
            MenuItem::new("Copy git branch", MenuAction::CopyBranch).enabled(has_branch),
            MenuItem::new("Re-run command", MenuAction::Rerun)
                .enabled(rerun_ok)
                .sep(),
            MenuItem::new(
                match filter {
                    Some(true) => "Turn off output filter",
                    Some(false) => "Turn on output filter",
                    None => "Filter output…",
                },
                MenuAction::FilterBlock,
            )
            .enabled(has_output),
            MenuItem::new("Send output to command…", MenuAction::PipeOutput)
                .enabled(has_output && rerun_ok),
            MenuItem::new(
                if bookmarked {
                    "Remove bookmark"
                } else {
                    "Bookmark"
                },
                MenuAction::ToggleBookmark,
            ),
            MenuItem::new(
                if collapsed { "Expand" } else { "Collapse" },
                MenuAction::ToggleCollapse,
            )
            .enabled(has_output),
            MenuItem::new("Scroll to top of block", MenuAction::ScrollTopOfBlock).sep(),
            MenuItem::new("Scroll to bottom of block", MenuAction::ScrollBottomOfBlock),
        ]);
        // later rows go below the existing ones: keyboard paths count rows
        items.extend(self.block_menu_extras(pane_id, block, has_output, filter.is_some()));
        // `cat README.md` and the like: the file itself, rendered
        if self.printed_markdown(pane_id, block).is_some() {
            items.push(MenuItem::new("Open in viewer", MenuAction::OpenInViewer).sep());
        }
        self.win.context_menu = ContextMenuState {
            open: true,
            pane: pane_id,
            block,
            pos,
            items,
            selected: None,
        };
    }

    /// Right-click outside any block: clipboard, splits, clear, close.
    pub(super) fn open_terminal_menu(&mut self, pane_id: PaneId, pos: (f32, f32)) {
        let has_sel = self
            .win
            .tabs
            .get(self.win.active)
            .and_then(|t| t.pane(pane_id))
            .is_some_and(|p| p.has_selection);
        let split = self
            .win
            .tabs
            .get(self.win.active)
            .is_some_and(|t| t.is_split());
        let mut items = vec![
            MenuItem::new("Copy", MenuAction::Copy).enabled(has_sel),
            MenuItem::new("Paste", MenuAction::Paste),
            MenuItem::new("Select all", MenuAction::SelectAll),
            MenuItem::new("Export buffer…", MenuAction::ExportBuffer),
            MenuItem::new("Split pane right", MenuAction::SplitRight).sep(),
            MenuItem::new("Split pane down", MenuAction::SplitDown),
        ];
        if split {
            items.push(MenuItem::new("Maximize pane", MenuAction::Maximize));
            items.push(MenuItem::new("Move to new tab", MenuAction::MoveToNewTab));
        }
        items.push(
            MenuItem::new("Move to new window", MenuAction::MovePaneToNewWindow)
                .enabled(self.can_move_pane(pane_id)),
        );
        let read_only = self.pane_read_only(pane_id);
        items.push(
            MenuItem::new(
                if read_only {
                    "Allow input"
                } else {
                    "Make read-only"
                },
                MenuAction::ToggleReadOnly,
            )
            .sep(),
        );
        items.push(MenuItem::new("Restart pane", MenuAction::RestartPane));
        if self.config.sticky_command_header {
            let minimized = self.pane_ref(pane_id).is_some_and(|p| p.sticky_minimized);
            items.push(MenuItem::new(
                if minimized {
                    "Show sticky command header"
                } else {
                    "Minimize sticky command header"
                },
                MenuAction::ToggleStickyHeader,
            ));
        }
        items.push(MenuItem::new("Clear blocks", MenuAction::ClearBlocks).sep());
        items.push(MenuItem::new("Close pane", MenuAction::ClosePane));
        self.win.context_menu = ContextMenuState {
            open: true,
            pane: pane_id,
            block: 0,
            pos,
            items,
            selected: None,
        };
    }

    /// A right-click on a link or an existing file path in output: its own
    /// rows (open, copy, reveal) above the menu that opened.
    pub(super) fn add_link_items(&mut self, pane_id: PaneId) {
        let found = match self.url_under_mouse(pane_id) {
            Some(url) if Self::openable_url(&url) => Some((url, None, false)),
            Some(_) => None,
            None => self
                .path_under_mouse(pane_id)
                .map(|(path, at)| (path, at, true)),
        };
        self.win.link_menu = found;
        let Some((_, _, is_path)) = self.win.link_menu else {
            return;
        };
        let mut items = if is_path {
            vec![
                MenuItem::new("Open", MenuAction::LinkOpen),
                MenuItem::new("Copy path", MenuAction::LinkCopy),
                MenuItem::new(
                    if cfg!(target_os = "macos") {
                        "Reveal in Finder"
                    } else {
                        "Show in file manager"
                    },
                    MenuAction::LinkReveal,
                ),
            ]
        } else {
            vec![
                MenuItem::new("Open link", MenuAction::LinkOpen),
                MenuItem::new("Copy URL", MenuAction::LinkCopy),
            ]
        };
        let menu = &mut self.win.context_menu.items;
        if let Some(first) = menu.first_mut() {
            first.separator = true;
        }
        items.append(menu);
        *menu = items;
    }

    /// An unstaged file row's ⋮ in code review (also its right-click): open,
    /// stage, and discard, which asks first (`ReviewHit::Revert`).
    pub(super) fn open_review_menu(&mut self, path: String, pos: (f32, f32)) {
        let items = Self::review_file_items();
        self.win.review_menu = Some(path);
        self.win.context_menu = ContextMenuState {
            open: true,
            pane: VIEWER_PANE,
            block: 0,
            pos,
            items,
            selected: None,
        };
    }

    /// The file viewer's ⋮ menu.
    pub(super) fn open_viewer_menu(&mut self, pos: (f32, f32)) {
        let rendered_view = self.win.viewer.has_rendered();
        let mut items = vec![
            MenuItem::new("Insert path", MenuAction::ViewerInsertPath),
            MenuItem::new("Copy path", MenuAction::ViewerCopyPath),
            MenuItem::new("Copy contents", MenuAction::ViewerCopyContents)
                .enabled(self.win.viewer.has_text()),
            MenuItem::new("Find in file", MenuAction::ViewerFind).sep(),
        ];
        // the selected lines, else the line the viewer stands on
        self.win.send_source = self.viewer_send_source();
        items.push(
            MenuItem::new("Send to agent…", MenuAction::SendToAgent)
                .enabled(self.win.send_source.is_some()),
        );
        if rendered_view {
            items.push(if self.win.viewer.rendered {
                MenuItem::new("Show raw", MenuAction::ViewerRendered(false))
            } else if self.win.viewer.table.is_some() {
                MenuItem::new("Show table", MenuAction::ViewerRendered(true))
            } else {
                MenuItem::new("Show rendered", MenuAction::ViewerRendered(true))
            });
        }
        items.push(MenuItem::new("Close", MenuAction::ViewerClose).sep());
        self.win.context_menu = ContextMenuState {
            open: true,
            pane: VIEWER_PANE,
            block: 0,
            pos,
            items,
            selected: None,
        };
    }

    /// Right-click a tab: rename, duplicate, color, sync, close variants.
    pub(super) fn open_tab_menu(&mut self, tab: usize, pos: (f32, f32)) {
        let Some(t) = self.win.tabs.get(tab) else {
            return;
        };
        let n = self.win.tabs.len();
        let split = t.is_split();
        let sync = t.sync_inputs;
        let mut items = vec![
            MenuItem::new("Rename tab", MenuAction::RenameTab(tab)),
            MenuItem::new("Duplicate tab", MenuAction::DuplicateTab(tab)),
            MenuItem::new(
                if sync {
                    "Stop synchronizing inputs"
                } else {
                    "Synchronize inputs in panes"
                },
                MenuAction::ToggleSync(tab),
            )
            .enabled(split || sync),
        ];
        for (i, name) in ["Red", "Green", "Yellow", "Blue", "Magenta", "Cyan"]
            .into_iter()
            .enumerate()
        {
            let item = MenuItem::new(name, MenuAction::SetTabColor(tab, Some(i)));
            items.push(if i == 0 { item.sep() } else { item });
        }
        items.push(MenuItem::new(
            "Custom color…",
            MenuAction::CustomTabColor(tab),
        ));
        items.push(
            MenuItem::new("No color", MenuAction::SetTabColor(tab, None))
                .enabled(t.color.is_some()),
        );
        items.extend(self.tab_group_items(tab));
        items.extend(self.move_tab_items(tab));
        items.push(MenuItem::new("Close tab", MenuAction::CloseTab(tab)).sep());
        items.push(
            MenuItem::new("Close other tabs", MenuAction::CloseOtherTabs(tab)).enabled(n > 1),
        );
        items.push(
            MenuItem::new("Close tabs to the right", MenuAction::CloseTabsRight(tab))
                .enabled(tab + 1 < n),
        );
        self.win.context_menu = ContextMenuState {
            open: true,
            pane: 0,
            block: 0,
            pos,
            items,
            selected: None,
        };
    }

    /// Keyboard in an open context menu: ↑/↓ move, Enter runs, Esc closes.
    /// Returns false when the key should close the menu.
    pub(super) fn handle_menu_key(
        &mut self,
        event: &input::KeyPress,
        event_loop: &ActiveEventLoop,
    ) -> bool {
        use winit::keyboard::{Key, NamedKey};
        match event.logical_key {
            Key::Named(NamedKey::ArrowDown) | Key::Named(NamedKey::Tab) => {
                self.win.context_menu.step(1);
                true
            }
            Key::Named(NamedKey::ArrowUp) => {
                self.win.context_menu.step(-1);
                true
            }
            Key::Named(NamedKey::Enter) => {
                if let Some(i) = self.win.context_menu.selected
                    && let Some(item) = self.win.context_menu.items.get(i)
                    && item.enabled
                {
                    let action = item.action;
                    self.run_menu_action(action, event_loop);
                    return true;
                }
                false
            }
            _ => false,
        }
    }

    pub(super) fn run_menu_action(&mut self, action: MenuAction, event_loop: &ActiveEventLoop) {
        let pane_id = self.win.context_menu.pane;
        let block = self.win.context_menu.block;
        self.win.context_menu.close();
        let editor_active = self.win.editor_active;
        // multi-block selection, copy formats, export, compare
        if self.run_block_tool(action, pane_id, block) || self.run_explorer_menu(action) {
            return;
        }

        // actions that are not about one block
        match action {
            MenuAction::CustomTabColor(i) => return self.open_tab_color_prompt(i),
            MenuAction::ToggleStickyHeader => return self.toggle_sticky_header(pane_id),
            MenuAction::OpenInViewer => return self.open_printed_markdown(pane_id, block),
            MenuAction::Copy => return self.handle_action(AppAction::Copy, event_loop),
            MenuAction::Paste => return self.handle_action(AppAction::Paste, event_loop),
            MenuAction::SelectAll => return self.handle_action(AppAction::SelectAll, event_loop),
            MenuAction::OpenSettings => {
                return self.handle_action(AppAction::OpenSettings, event_loop);
            }
            MenuAction::OpenPalette => {
                return self.handle_action(AppAction::TogglePalette, event_loop);
            }
            MenuAction::OpenAbout => return self.handle_action(AppAction::OpenAbout, event_loop),
            MenuAction::AcceptKey(key) => return self.pick_accept_key(key),
            MenuAction::SplitRight => return self.handle_action(AppAction::SplitRight, event_loop),
            MenuAction::SplitDown => return self.handle_action(AppAction::SplitDown, event_loop),
            MenuAction::ClearBlocks => {
                return self.handle_action(AppAction::ClearBlocks, event_loop);
            }
            MenuAction::Maximize => {
                if let Some(tab) = self.win.tabs.get_mut(self.win.active) {
                    tab.active_pane = pane_id;
                }
                return self.handle_action(AppAction::MaximizePane, event_loop);
            }
            MenuAction::MoveToNewTab => {
                let from = self.win.active;
                return self.drop_pane(pane_id, from, PaneDrop::NewTab);
            }
            MenuAction::MovePaneToNewWindow => {
                return self.move_pane_to_new_window(pane_id, event_loop);
            }
            MenuAction::MoveTabToNewWindow(i) => {
                let frame = self.cascade_frame();
                self.move_tab(i, tab_move::MoveTo::NewWindow(frame), event_loop);
                return;
            }
            MenuAction::MoveTabToWindow(i, k) => {
                if let Some(id) = self.window_order.get(k).copied() {
                    self.move_tab(i, tab_move::MoveTo::Window(id, None), event_loop);
                }
                return;
            }
            MenuAction::ClosePane => {
                return self.request_close(CloseScope::Pane(pane_id), event_loop);
            }
            MenuAction::ToggleReadOnly => return self.toggle_read_only(pane_id),
            MenuAction::RestartPane => return self.request_restart(pane_id),
            MenuAction::ViewerInsertPath => {
                if let Some(p) = self.win.viewer.path.clone() {
                    self.win.viewer.close();
                    self.drop_file(&p);
                }
                return;
            }
            MenuAction::LinkOpen => {
                if let Some((target, at, _)) = self.win.link_menu.take() {
                    self.open_target_at(&target, at);
                }
                return;
            }
            MenuAction::LinkCopy => {
                if let Some((target, _, _)) = self.win.link_menu.take()
                    && self.copy_to_clipboard(target)
                {
                    self.toast_done("Copied".into());
                }
                return;
            }
            MenuAction::LinkReveal => {
                if let Some((path, _, true)) = self.win.link_menu.take() {
                    let path = std::path::PathBuf::from(path);
                    if self.headless {
                        // a file manager window would take the user's focus
                        self.toast(format!("Headless: not revealing {}", path.display()));
                    } else if let Err(e) = reveal_external(&path) {
                        self.toast_error(format!("Could not reveal {}: {e}", path.display()));
                    }
                }
                return;
            }
            MenuAction::ViewerCopyPath => {
                if let Some(p) = self.win.viewer.path.clone()
                    && self.copy_to_clipboard(p.to_string_lossy().into_owned())
                {
                    // as the explorer's Copy path
                    self.toast_done("Path copied".into());
                }
                return;
            }
            MenuAction::ViewerCopyContents => {
                self.copy_viewer(false);
                return;
            }
            MenuAction::ViewerFind => {
                self.win.viewer.open_find();
                self.win.viewer_focus = true;
                return;
            }
            MenuAction::ViewerRendered(on) => {
                self.win.viewer.set_rendered(on);
                return;
            }
            MenuAction::ViewerClose => {
                self.win.viewer.close();
                return;
            }
            MenuAction::SendToAgent => return self.pick_send_target(),
            MenuAction::ReviewOpen | MenuAction::ReviewStage | MenuAction::ReviewDiscard => {
                if let Some(path) = self.win.review_menu.take() {
                    self.review_action(match action {
                        MenuAction::ReviewOpen => ReviewHit::Open(path),
                        MenuAction::ReviewStage => ReviewHit::Stage(path, None),
                        _ => ReviewHit::Revert(path, None),
                    });
                }
                return;
            }
            MenuAction::RearrangeToolbar => self.open_toolbar_editor(),
            MenuAction::RenameTab(i) => {
                self.start_rename(i);
                return;
            }
            MenuAction::DuplicateTab(i) => {
                let Some(source) = self.win.tabs.get(i).and_then(|t| t.active()) else {
                    return;
                };
                let cwd = source.session.local_cwd().map(std::path::PathBuf::from);
                // the same profile (as it reads now), refused when it no
                // longer opens
                let launch = source.launch.clone();
                let resolved = match self.resolve_launch(&launch) {
                    Ok(r) => r,
                    Err(e) => {
                        self.toast_error(e.to_string());
                        return;
                    }
                };
                // the copy looks like its source: the profile's title and
                // color, then the source tab's own ones on top
                let (title, color) = (
                    self.win.tabs[i].custom_title.clone(),
                    self.win.tabs[i].color,
                );
                self.next_launch = Some(launch);
                self.spawn_tab_at(cwd.filter(|p| p.is_dir()));
                self.style_active_tab(&resolved);
                let tab = &mut self.win.tabs[self.win.active];
                tab.custom_title = title.or(tab.custom_title.take());
                tab.color = color.or(tab.color);
                // keep the copy next to its source
                let new = self.win.tabs.len() - 1;
                if i + 1 < new {
                    let tab = self.win.tabs.remove(new);
                    self.win.tabs.insert(i + 1, tab);
                    self.win.active = i + 1;
                }
                self.join_group_of(i, self.win.active);
                self.save_session();
                return;
            }
            MenuAction::PinTab(i) => return self.toggle_pin(i),
            MenuAction::GroupTabs(i) => return self.group_tabs(i),
            MenuAction::LeaveGroup(i) => return self.leave_group(i),
            MenuAction::ToggleGroup(id) => return self.toggle_group(id),
            MenuAction::RenameGroup(id) => return self.start_group_rename(id),
            MenuAction::Ungroup(id) => return self.ungroup(id),
            MenuAction::CloseGroup(id) => {
                return self.request_close(CloseScope::Group(id), event_loop);
            }
            MenuAction::ToggleSync(i) => {
                if let Some(t) = self.win.tabs.get_mut(i) {
                    t.sync_inputs = !t.sync_inputs;
                }
                return;
            }
            MenuAction::SetTabColor(i, c) => {
                if let Some(t) = self.win.tabs.get_mut(i) {
                    t.color = c.map(rift_core::tab_color::TabColor::Named);
                }
                self.save_session();
                return;
            }
            MenuAction::NewTabProfile(i) => {
                self.open_profile_at(i);
                return;
            }
            MenuAction::CloseTab(i) => return self.request_close(CloseScope::Tab(i), event_loop),
            MenuAction::CloseOtherTabs(i) => {
                return self.request_close(CloseScope::OtherTabs(i), event_loop);
            }
            MenuAction::CloseTabsRight(i) => {
                // close from the end so indices stay valid
                for t in (i + 1..self.win.tabs.len()).rev() {
                    self.request_close(CloseScope::Tab(t), event_loop);
                    if self.win.confirm.is_some() {
                        break;
                    }
                }
                return;
            }
            MenuAction::FilterBlock => {
                self.toggle_block_filter(pane_id, block);
                return;
            }
            MenuAction::PipeOutput => {
                if let Some(p) = self
                    .win
                    .tabs
                    .get_mut(self.win.active)
                    .and_then(|t| t.pane_mut(pane_id))
                {
                    p.selected_block = Some(block);
                }
                self.open_pipe();
                return;
            }
            _ => {}
        }

        // gather everything under a short borrow, then act on self
        let mut to_copy: Option<String> = None;
        let mut jump_top = false;
        let mut jump_bottom = false;
        let mut rerun: Option<String> = None;
        {
            let Some(pane) = self
                .win
                .tabs
                .get_mut(self.win.active)
                .and_then(|t| t.pane_mut(pane_id))
            else {
                return;
            };
            let (command, cwd, branch) = pane
                .session
                .blocks
                .lock()
                .unwrap()
                .iter()
                .find(|b| b.id == block)
                .map(|b| (b.command.clone(), b.cwd.clone(), b.branch.clone()))
                .unwrap_or_default();
            // copies are masked while `mask_secrets` is on (as shown)
            let mask = rift_core::secrets::mask_owned;
            match action {
                MenuAction::CopyCommand => to_copy = Some(mask(command)),
                MenuAction::CopyCwd => to_copy = cwd,
                MenuAction::CopyBranch => to_copy = branch,
                MenuAction::ScrollTopOfBlock => jump_top = true,
                MenuAction::ScrollBottomOfBlock => jump_bottom = true,
                MenuAction::CopyOutput => {
                    to_copy = terminal::block_output_text(&pane.session, block).map(mask);
                }
                MenuAction::CopyOutputUnmasked => {
                    to_copy = terminal::block_output_text(&pane.session, block);
                }
                MenuAction::CopyBoth => {
                    let output =
                        terminal::block_output_text(&pane.session, block).unwrap_or_default();
                    to_copy = Some(mask(format!("{command}\n{output}")));
                }
                MenuAction::Rerun => {
                    if !command.is_empty() && editor_active {
                        rerun = Some(command);
                    }
                }
                MenuAction::ToggleBookmark => {
                    pane.session.blocks.lock().unwrap().toggle_bookmark(block);
                }
                MenuAction::ToggleCollapse => {
                    pane.session.blocks.lock().unwrap().toggle_collapsed(block);
                }
                _ => {}
            }
        }
        if let Some(cmd) = rerun {
            self.submit_to(pane_id, &cmd);
        }
        if let Some(text) = to_copy {
            self.copy_to_clipboard(text);
        }
        if jump_top {
            self.jump_to_block(pane_id, block);
        }
        if jump_bottom {
            self.jump_to_block_end(pane_id, block);
        }
    }
}
