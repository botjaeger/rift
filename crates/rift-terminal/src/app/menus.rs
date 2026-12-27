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
            self.win.context_menu = ContextMenuState::new(pane_id, block, pos, items);
            return;
        }
        let filter = pane.filter.get(block).map(|f| f.enabled);
        let rerun_ok = self.win.editor_active;
        let mut copies = Vec::new();
        // copies are masked while `mask_secrets` is on; this one is not
        if rift_core::secrets::active().is_some() {
            copies.push(
                MenuItem::new("Output Unmasked", MenuAction::CopyOutputUnmasked)
                    .enabled(has_output),
            );
        }
        copies.extend([
            MenuItem::new("As HTML", MenuAction::CopyHtml),
            MenuItem::new("As Markdown", MenuAction::CopyMarkdown),
            MenuItem::new("Working Directory", MenuAction::CopyCwd)
                .enabled(has_cwd)
                .sep(),
            MenuItem::new("Git Branch", MenuAction::CopyBranch).enabled(has_branch),
        ]);
        let mut more = vec![
            MenuItem::new("Send Output to Command…", MenuAction::PipeOutput)
                .enabled(has_output && rerun_ok),
        ];
        more.extend(self.block_menu_extras(pane_id, block, has_output, filter.is_some()));
        more.extend([
            MenuItem::new("Scroll to Top of Block", MenuAction::ScrollTopOfBlock).sep(),
            MenuItem::new("Scroll to Bottom of Block", MenuAction::ScrollBottomOfBlock),
        ]);
        let mut items = vec![
            MenuItem::new("Copy Command", MenuAction::CopyCommand),
            MenuItem::new("Copy Output", MenuAction::CopyOutput).enabled(has_output),
            MenuItem::new("Copy Both", MenuAction::CopyBoth).enabled(has_output),
            MenuItem::submenu("Copy Other", copies),
            MenuItem::new("Re-run Command", MenuAction::Rerun)
                .enabled(rerun_ok)
                .sep(),
            MenuItem::new(
                match filter {
                    Some(true) => "Turn Off Output Filter",
                    Some(false) => "Turn On Output Filter",
                    None => "Filter Output…",
                },
                MenuAction::FilterBlock,
            )
            .enabled(has_output),
            MenuItem::new(
                if bookmarked {
                    "Remove Bookmark"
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
            MenuItem::submenu("More", more).sep(),
        ];
        // `cat README.md` and the like: the file itself, rendered
        if self.printed_markdown(pane_id, block).is_some() {
            items.push(MenuItem::new("Open in Viewer", MenuAction::OpenInViewer).sep());
        }
        self.win.context_menu = ContextMenuState::new(pane_id, block, pos, items);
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
        let read_only = self.pane_read_only(pane_id);
        let mut more = vec![MenuItem::new("Export Output…", MenuAction::ExportBuffer)];
        if split {
            more.push(MenuItem::new("Move to New Tab", MenuAction::MoveToNewTab).sep());
        }
        more.push(
            MenuItem::new("Move to New Window", MenuAction::MovePaneToNewWindow)
                .enabled(self.can_move_pane(pane_id)),
        );
        more.push(
            MenuItem::new(
                if read_only {
                    "Allow Input"
                } else {
                    "Make Read-Only"
                },
                MenuAction::ToggleReadOnly,
            )
            .sep(),
        );
        more.push(MenuItem::new("Restart Pane", MenuAction::RestartPane));
        if self.config.sticky_command_header {
            let minimized = self.pane_ref(pane_id).is_some_and(|p| p.sticky_minimized);
            more.push(MenuItem::new(
                if minimized {
                    "Show Command Header"
                } else {
                    "Shrink Command Header"
                },
                MenuAction::ToggleStickyHeader,
            ));
        }
        let mut items = vec![
            MenuItem::new("Copy", MenuAction::Copy).enabled(has_sel),
            MenuItem::new("Paste", MenuAction::Paste).enabled(!read_only),
            MenuItem::new("Select All", MenuAction::SelectAll),
            MenuItem::new("Split Right", MenuAction::SplitRight).sep(),
            MenuItem::new("Split Down", MenuAction::SplitDown),
        ];
        if split {
            items.push(MenuItem::new("Maximize Pane", MenuAction::Maximize));
        }
        items.push(MenuItem::submenu("More", more).sep());
        items.push(MenuItem::new("Clear Blocks", MenuAction::ClearBlocks).sep());
        items.push(MenuItem::new("Close Pane", MenuAction::ClosePane));
        self.win.context_menu = ContextMenuState::new(pane_id, 0, pos, items);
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
                MenuItem::new("Copy Path", MenuAction::LinkCopy),
                MenuItem::new(
                    if cfg!(target_os = "macos") {
                        "Reveal in Finder"
                    } else {
                        "Show in File Manager"
                    },
                    MenuAction::LinkReveal,
                ),
            ]
        } else {
            vec![
                MenuItem::new("Open Link", MenuAction::LinkOpen),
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
        self.win.context_menu = ContextMenuState::new(VIEWER_PANE, 0, pos, items);
    }

    /// The CHANGES section's ⋮: what throws away work, one step further
    /// than Stage All. It asks first.
    pub(super) fn open_review_section_menu(&mut self) {
        let at = self
            .win
            .review_hits
            .iter()
            .find(|(_, h)| *h == ReviewHit::SectionMenu)
            .map(|(r, _)| (r[0], r[1] + r[3] + 4.0));
        let items = vec![MenuItem::new(
            "Discard All Changes…",
            MenuAction::ReviewDiscardAll,
        )];
        let pos = at.unwrap_or(self.win.mouse);
        self.win.context_menu = ContextMenuState::new(VIEWER_PANE, 0, pos, items);
    }

    /// The » button: the toolbar buttons a narrow window has no room for.
    pub(super) fn open_toolbar_more(&mut self, items: &[rift_core::ToolbarItem]) {
        let at = self
            .win
            .hits
            .iter()
            .find(|h| matches!(h.target, ClickTarget::ToolbarMore(_)))
            .map(|h| (h.rect[0], h.rect[1] + h.rect[3] + 4.0));
        // Settings has no repository to show changes of
        let no_review = self.win.settings.open;
        let items = items
            .iter()
            .map(|i| {
                MenuItem::new(i.menu_label(), MenuAction::Toolbar(*i))
                    .enabled(*i != rift_core::ToolbarItem::Review || !no_review)
            })
            .collect();
        let pos = at.unwrap_or(self.win.mouse);
        self.win.context_menu = ContextMenuState::new(0, 0, pos, items);
    }

    /// The file viewer's ⋮ menu.
    pub(super) fn open_viewer_menu(&mut self, pos: (f32, f32)) {
        let rendered_view = self.win.viewer.has_rendered();
        let mut items = vec![
            MenuItem::new("Insert Path", MenuAction::ViewerInsertPath),
            MenuItem::new("Copy Path", MenuAction::ViewerCopyPath),
            MenuItem::new("Copy Contents", MenuAction::ViewerCopyContents)
                .enabled(self.win.viewer.has_text()),
            MenuItem::new("Find in File…", MenuAction::ViewerFind).sep(),
        ];
        // the selected lines, else the line the viewer stands on
        self.win.send_source = self.viewer_send_source();
        items.push(
            MenuItem::new("Send to Agent…", MenuAction::SendToAgent)
                .enabled(self.win.send_source.is_some()),
        );
        if rendered_view {
            items.push(if self.win.viewer.rendered {
                MenuItem::new("Show Raw", MenuAction::ViewerRendered(false))
            } else if self.win.viewer.table.is_some() {
                MenuItem::new("Show Table", MenuAction::ViewerRendered(true))
            } else {
                MenuItem::new("Show Rendered", MenuAction::ViewerRendered(true))
            });
        }
        items.push(MenuItem::new("Close", MenuAction::ViewerClose).sep());
        self.win.context_menu = ContextMenuState::new(VIEWER_PANE, 0, pos, items);
    }

    /// Right-click a tab: rename, duplicate, pin, group, move, its color,
    /// close. The rest is in the Tab menu of the menu bar and the palette.
    pub(super) fn open_tab_menu(&mut self, tab: usize, pos: (f32, f32)) {
        let Some(t) = self.win.tabs.get(tab) else {
            return;
        };
        let n = self.win.tabs.len();
        let named = |c: Option<usize>, name: &'static str| {
            let now = match t.color {
                None => c.is_none(),
                Some(rift_core::tab_color::TabColor::Named(k)) => c == Some(k),
                Some(_) => false,
            };
            MenuItem::new(name, MenuAction::SetTabColor(tab, c)).radio(now)
        };
        let mut colors = vec![named(None, "No Color")];
        for (i, name) in ["Red", "Green", "Yellow", "Blue", "Magenta", "Cyan"]
            .into_iter()
            .enumerate()
        {
            colors.push(named(Some(i), name));
        }
        colors.push(MenuItem::new(
            "Custom Color…",
            MenuAction::CustomTabColor(tab),
        ));
        let mut items = vec![
            MenuItem::new("Rename…", MenuAction::RenameTab(tab)),
            MenuItem::new("Duplicate", MenuAction::DuplicateTab(tab)),
        ];
        items.extend(self.tab_group_items(tab));
        items.extend(self.move_tab_items(tab));
        items.push(MenuItem::swatches("Color", colors).sep());
        items.push(MenuItem::new("Close", MenuAction::CloseTab(tab)).sep());
        items.push(
            MenuItem::new("Close Other Tabs", MenuAction::CloseOtherTabs(tab)).enabled(n > 1),
        );
        self.win.context_menu = ContextMenuState {
            places: Some(self.menu_places()),
            ..ContextMenuState::new(0, 0, pos, items)
        };
    }

    /// The tabs and windows in order, as a tab's menu names them.
    fn menu_places(&self) -> (Vec<u64>, Vec<winit::window::WindowId>) {
        let tabs = self.win.tabs.iter().map(|t| t.uid).collect();
        (tabs, self.window_order.clone())
    }

    /// The open menu names tabs or windows that moved or went.
    pub(super) fn menu_is_stale(&self) -> bool {
        let places = &self.win.context_menu.places;
        places.as_ref().is_some_and(|p| *p != self.menu_places())
    }

    /// The pointer rested on a row on its way to the open submenu: that row
    /// takes the highlight. Returns when a pointer resting now settles.
    pub(super) fn settle_menu(&mut self, now: Instant) -> Option<Instant> {
        let due = self.win.context_menu.settle?;
        if now < due {
            return Some(due);
        }
        self.win.context_menu.settle = None;
        let over = context_menu::hit_at(&self.win.context_menu_hits, self.win.mouse);
        if self.win.context_menu.point(over)
            && let Some(w) = &self.win.window
        {
            w.request_redraw();
        }
        None
    }

    /// Keyboard in an open context menu: ↑/↓ move, → and ← open and leave a
    /// submenu (or go along the colors), Enter runs, Esc closes the submenu,
    /// then the menu.
    /// Returns false when the key should close the menu.
    pub(super) fn handle_menu_key(
        &mut self,
        event: &input::KeyPress,
        event_loop: &ActiveEventLoop,
    ) -> bool {
        use winit::keyboard::{Key, NamedKey};
        if self.menu_is_stale() {
            return false;
        }
        let menu = &mut self.win.context_menu;
        menu.settle = None;
        match event.logical_key {
            Key::Named(NamedKey::ArrowDown) | Key::Named(NamedKey::Tab) => menu.step(1),
            Key::Named(NamedKey::ArrowUp) => menu.step(-1),
            Key::Named(NamedKey::ArrowRight) => menu.sideways(1),
            Key::Named(NamedKey::ArrowLeft) => menu.sideways(-1),
            Key::Named(NamedKey::Escape) => return menu.escape(),
            Key::Named(NamedKey::Enter) => match menu.enter() {
                Some(MenuPick::Run(action)) => self.run_menu_action(action, event_loop),
                Some(MenuPick::Stay) => {}
                None => return false,
            },
            _ => return false,
        }
        true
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
            MenuAction::Toolbar(item) => {
                use rift_core::ToolbarItem;
                let action = match item {
                    ToolbarItem::Explorer => AppAction::ToggleExplorer,
                    ToolbarItem::AiLimits => AppAction::AiLimits,
                    ToolbarItem::Review => AppAction::ToggleReview,
                    ToolbarItem::Notifications => AppAction::AttentionCenter,
                    ToolbarItem::Palette => AppAction::TogglePalette,
                    ToolbarItem::Settings => AppAction::OpenSettings,
                };
                return self.handle_action(action, event_loop);
            }
            MenuAction::ReviewDiscardAll => return self.review_action(ReviewHit::RevertAll),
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
            MenuAction::JoinGroup(i, id) => return self.join_group(i, id),
            MenuAction::LeaveGroup(i) => return self.leave_group(i),
            MenuAction::ToggleGroup(id) => return self.toggle_group(id),
            MenuAction::RenameGroup(id) => return self.start_group_rename(id),
            MenuAction::Ungroup(id) => return self.ungroup(id),
            MenuAction::CloseGroup(id) => {
                return self.request_close(CloseScope::Group(id), event_loop);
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
            MenuAction::CloseTab(i) => {
                return self.request_close(CloseScope::Tab(self.tab_uid(i)), event_loop);
            }
            MenuAction::CloseOtherTabs(i) => {
                return self.request_close(CloseScope::OtherTabs(self.tab_uid(i)), event_loop);
            }
            MenuAction::CloseTabsRight(i) => {
                return self.request_close(CloseScope::TabsRight(self.tab_uid(i)), event_loop);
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
