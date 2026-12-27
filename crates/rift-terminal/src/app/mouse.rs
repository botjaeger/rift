//! The pointer: cursor shape, motion, wheel, right click, programs that track the mouse.

use super::*;

impl App {
    /// Pointer shape: a hand over anything clickable (buttons, tabs, menu
    /// and palette rows, ⌘-clickable links), resize arrows over split
    /// handles, the I-beam over text. Checks surfaces in `on_left` order.
    pub(super) fn update_cursor_icon(&mut self, window: &Window) {
        use winit::window::CursorIcon;
        let (mx, my) = self.win.mouse;
        let inside =
            |r: &[f32; 4]| mx >= r[0] && mx < r[0] + r[2] && my >= r[1] && my < r[1] + r[3];
        let hand = |on: bool| {
            if on {
                CursorIcon::Pointer
            } else {
                CursorIcon::Default
            }
        };
        let overlay = if self.win.pane_drag.as_ref().is_some_and(|d| d.live) {
            Some(CursorIcon::Grabbing)
        } else if self.win.confirm.is_some() {
            Some(hand(self.win.confirm_rects.iter().any(inside)))
        } else if self.ai_dialog_shown() {
            let act = (self.win.ai_dialog_hits.acts.iter()).find(|(r, _)| inside(r));
            Some(match act {
                Some((_, crate::views::ai_dialog::Act::Field)) => CursorIcon::Text,
                a => hand(a.is_some()),
            })
        } else if self.win.whats_new.open {
            let h = &self.win.whats_new_hits;
            Some(hand(inside(&h.close) || inside(&h.done)))
        } else if self.win.compare.open {
            Some(hand(inside(&self.win.compare_hits.close)))
        } else if self.win.notifications.open {
            let h = &self.win.notifications_hits;
            Some(hand(
                inside(&h.close)
                    || inside(&h.mark_read)
                    || h.chips.iter().any(|(r, _)| inside(r))
                    || h.rows.iter().any(|(r, _)| inside(r))
                    || !inside(&h.card)
                        && self.win.hits.iter().any(|x| {
                            matches!(x.target, ClickTarget::ToggleNotifications)
                                && x.contains(mx, my)
                        }),
            ))
        } else if self.win.ai_panel.open {
            let h = &self.win.ai_panel_hits;
            Some(hand(
                h.presses.iter().any(|(r, _)| inside(r))
                    || !inside(&h.card)
                        && self
                            .win
                            .hits
                            .iter()
                            .any(|x| x.target == ClickTarget::ToggleAiLimits && x.contains(mx, my)),
            ))
        } else if self.win.context_menu.open {
            Some(hand(
                self.win
                    .context_menu_hits
                    .iter()
                    .filter(|h| inside(&h.rect))
                    .filter_map(|h| self.win.context_menu.item(h.item, h.child))
                    .any(|item| item.enabled),
            ))
        } else if self.win.note_toast_hits.iter().any(|t| inside(&t.rect)) {
            Some(CursorIcon::Pointer)
        } else if let Some(t) = self.win.toast_hits.iter().find(|t| inside(&t.rect)) {
            // a hand over its button and ✕, an arrow over the message
            Some(hand(
                t.action.is_some_and(|r| inside(&r)) || t.close.is_some_and(|r| inside(&r)),
            ))
        } else if let Some(d) = self.win.tip_drawn.as_ref().filter(|d| {
            inside(&d.rect)
                && self
                    .win
                    .tip_shown
                    .as_ref()
                    .is_some_and(|t| t.action.is_some())
        }) {
            // an interactive hover card: a hand over its button
            Some(hand(d.action.as_ref().is_some_and(inside)))
        } else if let Some(ed) = &self.win.prompt_editor {
            Some(if ed.drag.as_ref().is_some_and(|d| d.live) {
                CursorIcon::Grabbing
            } else {
                hand(
                    self.win
                        .prompt_editor_layout
                        .hits
                        .iter()
                        .any(|(r, _)| inside(r)),
                )
            })
        } else if let Some(ed) = &self.win.toolbar_editor {
            Some(if ed.drag.as_ref().is_some_and(|d| d.live) {
                CursorIcon::Grabbing
            } else {
                hand(
                    self.win
                        .toolbar_editor_layout
                        .hits
                        .iter()
                        .any(|(r, _)| inside(r)),
                )
            })
        } else if self.win.chip_menu.is_some() {
            Some(hand(self.win.chip_menu_rows.iter().any(|(r, _)| inside(r))))
        } else if self.win.palette.open {
            Some(hand(
                self.win
                    .palette_row_hits
                    .iter()
                    .any(|(r, i)| *i != crate::views::palette::HIT_BODY && inside(r))
                    || self.win.hits.iter().any(|h| {
                        matches!(h.target, ClickTarget::PaletteMode(_)) && inside(&h.rect)
                    }),
            ))
        } else if self.win.search.open
            && (self.win.search_chips.iter().any(inside) || self.win.search_nav.iter().any(inside))
        {
            Some(CursorIcon::Pointer)
        } else if (!self.win.settings.open
            || (self.win.config_viewer && inside(&self.win.viewer_rect)))
            && let Some(icon) = self.panel_cursor(&inside)
        {
            Some(icon)
        } else {
            let hit = self.win.hits.iter().find(|h| h.contains(mx, my));
            match hit.map(|h| &h.target) {
                // a handle is the gutter between panes: tall = side by side
                Some(ClickTarget::HandleDrag(..)) => {
                    let r = hit.map(|h| h.rect).unwrap_or_default();
                    Some(if r[2] < r[3] {
                        CursorIcon::ColResize
                    } else {
                        CursorIcon::RowResize
                    })
                }
                Some(
                    ClickTarget::BlockChevron(..)
                    | ClickTarget::BlockCopy(..)
                    | ClickTarget::BlockMenu(..)
                    | ClickTarget::TrafficLight(_)
                    | ClickTarget::TabSelect(_)
                    | ClickTarget::TabClose(_)
                    | ClickTarget::TabNew
                    | ClickTarget::TabProfiles
                    | ClickTarget::Chip(..)
                    | ClickTarget::GhostKey(_)
                    | ClickTarget::GhostIgnore(_)
                    | ClickTarget::SettingsEditPrompt
                    | ClickTarget::SettingsEditToolbar
                    | ClickTarget::PaneMenu(_)
                    | ClickTarget::PaneSplit(_)
                    | ClickTarget::Welcome(_)
                    | ClickTarget::CompletionRow(_)
                    | ClickTarget::HistoryScope(_)
                    | ClickTarget::HistoryRow(_)
                    | ClickTarget::HistoryClose
                    | ClickTarget::SettingsOption(_)
                    | ClickTarget::SettingsReset(_)
                    | ClickTarget::SettingsOpenConfig
                    | ClickTarget::SettingsCopyVersion
                    | ClickTarget::SettingsUpdate
                    | ClickTarget::SettingsCheckUpdates
                    | ClickTarget::SettingsWhatsNew
                    | ClickTarget::SettingsPlaySound(_)
                    | ClickTarget::SettingsTestAlert(_)
                    | ClickTarget::SettingsRingBell
                    | ClickTarget::SettingsNotifyPermission
                    | ClickTarget::SettingsOpenFullDisk
                    | ClickTarget::SettingsRevealHelper
                    | ClickTarget::SettingsRestartHelper
                    | ClickTarget::UpdateChip
                    | ClickTarget::RemoteChip
                    | ClickTarget::RemotePair
                    | ClickTarget::RemoteViewOnly
                    | ClickTarget::RemotePairCancel
                    | ClickTarget::RemoteHistory
                    | ClickTarget::RemoteCopyLink
                    | ClickTarget::RemoteInstallTunnel
                    | ClickTarget::RemoteRelayRetry
                    | ClickTarget::RemoteRelaySettings
                    | ClickTarget::RemoteRevoke(_)
                    | ClickTarget::RemotePermission(..)
                    | ClickTarget::PaneClose(_)
                    | ClickTarget::ToggleExplorer
                    | ClickTarget::ToggleReview
                    | ClickTarget::ToggleNotifications
                    | ClickTarget::ToggleAiLimits
                    | ClickTarget::TogglePalette
                    | ClickTarget::ToggleSettings
                    | ClickTarget::ToolbarMore(_)
                    | ClickTarget::JumpToBlock(..)
                    | ClickTarget::JumpToBlockEnd(..)
                    | ClickTarget::Subshell(..)
                    | ClickTarget::Exited(..)
                    | ClickTarget::SettingsNav(_)
                    | ClickTarget::SettingsClose
                    | ClickTarget::SettingsToggle(_)
                    | ClickTarget::SettingsStep(..)
                    | ClickTarget::SettingsSegment(..)
                    | ClickTarget::SettingsCycle(_)
                    | ClickTarget::SettingsSlider(_)
                    | ClickTarget::SettingsTheme(_)
                    | ClickTarget::SettingsThemeFilter(_)
                    | ClickTarget::SettingsOpenThemes
                    | ClickTarget::SettingsKeybind(_)
                    | ClickTarget::SettingsKeybindReset(_)
                    | ClickTarget::SettingsKeybindResetAll
                    | ClickTarget::SettingsReloadConfig
                    | ClickTarget::Profile(..)
                    | ClickTarget::ProfileAdd
                    | ClickTarget::AiAccount(..)
                    | ClickTarget::AiAccountAdd
                    | ClickTarget::Collection(..),
                ) => Some(CursorIcon::Pointer),
                // a profile row moves under the hand that holds it
                Some(ClickTarget::ProfileRow(_)) if self.win.settings.profile_drag.is_some() => {
                    Some(CursorIcon::Grabbing)
                }
                Some(ClickTarget::AiAccountRow(_)) if self.win.settings.account_drag.is_some() => {
                    Some(CursorIcon::Grabbing)
                }
                Some(ClickTarget::ProfileRow(_) | ClickTarget::AiAccountRow(_)) => {
                    Some(CursorIcon::Grab)
                }
                Some(ClickTarget::RemoteRelay | ClickTarget::SettingsText(_)) => {
                    Some(CursorIcon::Text)
                }
                _ => None,
            }
        };
        // links show the hand without ⌘ (a click shows or opens them);
        // file paths too when a plain click opens them, else with ⌘ held
        let over_link = overlay.is_none()
            && self.win.tabs.get(self.win.active).is_some_and(|t| {
                t.panes.iter().any(|p| {
                    p.url_hits.iter().any(|(r, _)| {
                        mx >= r[0] && mx < r[0] + r[2] && my >= r[1] && my < r[1] + r[3]
                    })
                })
            });
        let over_path = overlay.is_none()
            && !over_link
            && (input::primary(self.win.modifiers)
                || (self.config.link_click.trim() == "open" && !self.win.modifiers.shift_key()))
            && self
                .pane_under_mouse()
                .is_some_and(|id| self.path_under_mouse(id).is_some());
        let icon = if let Some(icon) = overlay {
            icon
        } else if over_link || over_path {
            CursorIcon::Pointer
        } else if my > self.strip_h()
            && self.win.mouse.0 > self.rail_w()
            && !self.win.settings.open
            && !self.win.palette.open
        {
            CursorIcon::Text
        } else {
            CursorIcon::Default
        };
        if self.win.cursor_icon != icon {
            self.win.cursor_icon = icon;
            window.set_cursor(icon);
        }
    }

    pub(crate) fn on_cursor_moved(&mut self, pos: (f32, f32), window: &Window) {
        let from = std::mem::replace(&mut self.win.mouse, pos);
        // a press in the config.toml pane's text selects as it drags, and
        // one on a source line selects the lines it passes
        if self.win.viewer.edit_drag(pos.0, pos.1) || self.win.viewer.line_drag_to(pos.1) {
            window.request_redraw();
        }
        // a hidden tab strip slides in at the top edge (`tab_bar`)
        if self.track_strip(Some(pos)) {
            window.request_redraw();
        }
        self.update_cursor_icon(window);
        // tabs, welcome rows, pane controls and settings rows draw their
        // hover from the mouse at render time: repaint as soon as the pointer
        // enters or leaves one, not on the next unrelated frame
        let sig = self
            .win
            .hits
            .iter()
            .enumerate()
            .filter(|(_, h)| h.contains(pos.0, pos.1))
            .fold(0u64, |s, (i, _)| {
                s.wrapping_mul(31).wrapping_add(i as u64 + 1)
            });
        let inside = |r: &[f32; 4]| {
            pos.0 >= r[0] && pos.0 < r[0] + r[2] && pos.1 >= r[1] && pos.1 < r[1] + r[3]
        };
        let block = self.win.block_spans.iter().position(inside);
        let sig = sig
            .wrapping_mul(31)
            .wrapping_add(block.map_or(0, |i| i as u64 + 1) << 32);
        if sig != self.win.hover_sig {
            self.win.hover_sig = sig;
            self.win.hover_repaints += 1;
            window.request_redraw();
        }
        self.win.pointer_in = true;
        // Edit prompt / Edit toolbar: a press that travels starts a drag;
        // hover marks repaint
        if let Some(ed) = &mut self.win.prompt_editor {
            ed.moved(pos);
            window.request_redraw();
        } else if let Some(ed) = &mut self.win.toolbar_editor {
            ed.moved(pos);
            window.request_redraw();
        }
        // a hovered diff line shows its hunk's toolbar; a file-list row lights
        let lit = self.win.review.hover_index();
        self.win.review.pointer = Some(pos);
        if self.win.review.hover_index() != lit {
            window.request_redraw();
        }
        let tip = self
            .win
            .tips
            .iter()
            .find(|t| t.contains(pos.0, pos.1))
            .map(|t| t.rect);
        if tip != self.win.tip_hover.map(|(r, _)| r)
            || (tip.is_none() && self.win.tip_shown.is_some())
        {
            window.request_redraw();
        }
        if self.hand_link_drag() || self.win.mouse_report.is_some() {
            self.report_motion();
            return;
        }
        let idle = !self.modal_open()
            && !self.win.settings.open
            && !self.win.context_menu.open
            && self.win.chip_menu.is_none()
            && self.win.drag.is_none()
            && self.win.pending_sel.is_none()
            && self.win.editor_drag.is_none()
            && self.win.tab_drag.is_none()
            && self.win.pane_drag.is_none()
            && self.win.slider_drag.is_none();
        let popover = self.win.notifications.open || self.win.ai_panel.open;
        if idle && self.config.focus_follows_mouse && !popover {
            self.focus_pane_under(pos, window);
        }
        if idle && self.report_motion() {
            return;
        }
        if self.drag_scrollbar(pos.1) {
            window.request_redraw();
            return;
        }
        if let Some(drag) = &self.win.drag {
            let pos = match drag.axis {
                Axis::Horizontal => self.win.mouse.0,
                Axis::Vertical => self.win.mouse.1,
            };
            let (path, index, area) = (drag.path.clone(), drag.index, drag.area);
            if let Some(tab) = self.win.tabs.get_mut(self.win.active) {
                tab.root.drag_divider(&path, index, area, pos);
            }
            window.request_redraw();
        }
        // the chip picker's highlight follows the pointer at once (its rows
        // are not frame hits, so nothing else repaints them)
        if let Some(menu) = &mut self.win.chip_menu
            && let Some(&(_, i)) = self.win.chip_menu_rows.iter().find(|(r, _)| {
                pos.0 >= r[0] && pos.0 < r[0] + r[2] && pos.1 >= r[1] && pos.1 < r[1] + r[3]
            })
            && i != menu.selected
        {
            menu.selected = i;
            window.request_redraw();
        }
        if self.win.context_menu.open {
            let hits = &self.win.context_menu_hits;
            let menu = &mut self.win.context_menu;
            let over = context_menu::hit_at(hits, self.win.mouse);
            let crossing = over.is_some_and(|h| h.child.is_none())
                && menu
                    .sub
                    .is_some_and(|s| context_menu::heads_to_submenu(hits, s, from, self.win.mouse));
            // at rest on another row, the pointer means that row
            menu.settle = crossing.then(|| Instant::now() + context_menu::SETTLE);
            if !crossing && menu.point(over) {
                window.request_redraw();
            }
        }
        if self.win.pending_sel.is_some() {
            self.drag_selection();
        }
        if let Some(pane) = self.win.editor_drag {
            self.drag_editor(pane);
            window.request_redraw();
        }
        if self.win.pane_drag.is_some() {
            self.track_pane_drag();
            self.update_cursor_icon(window);
            window.request_redraw();
        }
        if let Some(TabDrag {
            index: i,
            start,
            press,
            ..
        }) = self.win.tab_drag
        {
            // drag a tab past a neighbour's midpoint to swap (Warp reorder);
            // the vertical rail reorders along y
            let vertical = self.config.tab_layout == rift_core::TabLayout::Vertical;
            let pos = self.tab_drag_coord();
            let (mx, my) = self.win.mouse;
            if let Some(d) = self.win.tab_drag.as_mut()
                && !d.live
                && ((pos - press).abs() > PANE_DRAG_SLOP
                    || (mx - d.at.0).hypot(my - d.at.1) > PANE_DRAG_SLOP)
            {
                d.live = true;
            }
            if self.win.tab_drag.is_some_and(|d| d.live) {
                window.request_redraw();
            }
            // pulled out of the strip (toward another window, or out of
            // every one): neighbours stay where they are
            let delta = if self.pointer_in_tab_bar() {
                pos - start
            } else {
                0.0
            };
            // shell tabs only: the Settings tab after them never swaps
            let n_tabs = self.win.tabs.len();
            let neighbour = self.win.hits.iter().find_map(|h| match h.target {
                ClickTarget::TabSelect(j)
                    if j < n_tabs
                        && ((delta > 0.0 && j == i + 1) || (delta < 0.0 && j + 1 == i)) =>
                {
                    Some((j, h.rect))
                }
                _ => None,
            });
            if let Some((j, r)) = neighbour {
                let mid = if vertical {
                    r[1] + r[3] / 2.0
                } else {
                    r[0] + r[2] / 2.0
                };
                if ((delta > 0.0 && pos > mid) || (delta < 0.0 && pos < mid))
                    && self.same_zone(i, j)
                {
                    self.win.tabs.swap(i, j);
                    self.win.active = j;
                    if let Some(d) = self.win.tab_drag.as_mut() {
                        d.index = j;
                        d.start = pos;
                    }
                    self.save_session();
                    window.request_redraw();
                }
            }
        }
        if let Some((id, rect)) = self.win.slider_drag {
            let t = ((self.win.mouse.0 - rect[0] - 8.0) / (rect[2] - 16.0)).clamp(0.0, 1.0);
            self.set_slider(id, t);
            window.request_redraw();
        }
        if self.drag_profile_row() || self.drag_account_row() {
            window.request_redraw();
        }
    }

    /// `focus_follows_mouse`: the split pane (or the file viewer's pane)
    /// under `pos` takes focus, as a click on it would, without selecting.
    fn focus_pane_under(&mut self, pos: (f32, f32), window: &Window) {
        let [vx, vy, vw, vh] = self.win.viewer_rect;
        if vw > 0.0 && pos.0 >= vx && pos.0 < vx + vw && pos.1 >= vy && pos.1 < vy + vh {
            if !self.win.viewer_focus {
                self.win.viewer_focus = true;
                window.request_redraw();
            }
            return;
        }
        let Some(id) = self.win.hits.iter().find_map(|h| match h.target {
            ClickTarget::PaneFocus(id) if h.contains(pos.0, pos.1) => Some(id),
            _ => None,
        }) else {
            return;
        };
        let viewer_had_focus = self.viewer_focused();
        let Some(tab) = self.win.tabs.get_mut(self.win.active) else {
            return;
        };
        if tab.active_pane == id && !viewer_had_focus {
            return;
        }
        if tab.active_pane != id
            && let Some(prev) = tab.active_mut()
        {
            prev.selected_block = None;
        }
        tab.active_pane = id;
        self.win.viewer_focus = false;
        window.request_redraw();
    }

    pub(crate) fn on_right_press(&mut self, window: &Window) {
        self.hide_tooltip(window);
        if self.win.chip_menu.take().is_some() {
            window.request_redraw();
            return;
        }
        if self.modal_open() {
            return;
        }
        if self.win.notifications.open {
            self.close_notifications();
            window.request_redraw();
            return;
        }
        if self.win.ai_panel.open {
            self.win.ai_panel.close();
            window.request_redraw();
            return;
        }
        if !self.win.context_menu.open
            && !self.win.settings.open
            && self.report_button(crate::mouse::RIGHT, true)
        {
            window.request_redraw();
            return;
        }
        // a review file header, hunk or line: "Send to Agent…"
        if !self.win.context_menu.open && self.open_review_send_menu() {
            window.request_redraw();
            return;
        }
        if self.over_maximized_review() {
            return;
        }
        let (mx, my) = self.win.mouse;
        // an explorer row: open, copy path / relative path, new file, reveal
        let explorer_row = self
            .win
            .explorer_hits
            .iter()
            .find(|(r, _)| mx >= r[0] && mx < r[0] + r[2] && my >= r[1] && my < r[1] + r[3])
            .and_then(|(_, h)| match h {
                ExplorerHit::Row(i) => Some(*i),
                _ => None,
            });
        if let Some(i) = explorer_row.filter(|_| self.win.explorer.open) {
            self.open_explorer_menu(i, self.win.mouse);
            window.request_redraw();
            return;
        }
        // tab bar: tab menu
        let tab_hit = self
            .win
            .hits
            .iter()
            .find(|h| h.contains(mx, my))
            .and_then(|h| match h.target {
                ClickTarget::TabSelect(i) | ClickTarget::TabClose(i) => Some(i),
                _ => None,
            });
        let group_hit = self
            .win
            .hits
            .iter()
            .find(|h| h.contains(mx, my))
            .and_then(|h| match h.target {
                ClickTarget::GroupHeader(id) => Some(id),
                _ => None,
            });
        if let Some(id) = group_hit {
            self.open_group_menu(id, self.win.mouse);
            window.request_redraw();
            return;
        }
        if let Some(i) = tab_hit {
            // below the tab, which stays in view
            let at = self
                .win
                .hits
                .iter()
                .find(|h| h.target == ClickTarget::TabSelect(i))
                .map_or(self.win.mouse, |h| (h.rect[0], h.rect[1] + h.rect[3] + 4.0));
            self.open_tab_menu(i, at);
            window.request_redraw();
            return;
        }
        // the + button: the profile menu under it (left click opens the
        // default profile)
        if let Some(plus) = self
            .win
            .hits
            .iter()
            .find(|h| h.contains(mx, my) && h.target == ClickTarget::TabNew)
            .map(|h| h.rect)
        {
            self.open_profile_menu((plus[0], plus[1] + plus[3] + 4.0));
            window.request_redraw();
            return;
        }
        // a toolbar button or the empty strip: Warp's "Rearrange toolbar
        // items"
        if my < self.strip_h()
            && self.win.hits.iter().any(|h| {
                h.contains(mx, my)
                    && matches!(
                        h.target,
                        ClickTarget::ToggleExplorer
                            | ClickTarget::ToggleReview
                            | ClickTarget::ReviewUnavailable
                            | ClickTarget::ToggleNotifications
                            | ClickTarget::ToggleAiLimits
                            | ClickTarget::TogglePalette
                            | ClickTarget::ToggleSettings
                            | ClickTarget::ToolbarMore(_)
                            | ClickTarget::WindowDrag
                    )
            })
        {
            self.win.context_menu = ContextMenuState::new(
                0,
                0,
                self.win.mouse,
                vec![MenuItem::new(
                    "Rearrange Toolbar Items",
                    MenuAction::RearrangeToolbar,
                )],
            );
            window.request_redraw();
            return;
        }
        // the Settings tab's page has no context menus
        if self.win.settings.open {
            return;
        }
        // resolve the block under the cursor via the frame row cache
        let target = self.win.tabs.get(self.win.active).and_then(|tab| {
            tab.panes.iter().find_map(|p| {
                let grid = p.last_grid?;
                if my < grid.y || p.rows.is_empty() {
                    return None;
                }
                let idx = crate::views::terminal::row_at_clamped(&p.rows, my)?;
                if mx < grid.x || mx > grid.right {
                    return None;
                }
                use crate::views::terminal::RowKind;
                let blocks = p.session.blocks.lock().unwrap();
                match p.rows[idx].kind {
                    RowKind::Pad | RowKind::Sep => None,
                    RowKind::Header(id) => Some((p.session.id, id)),
                    RowKind::Grid { abs, .. } => blocks
                        .iter()
                        .find(|b| {
                            b.suppressed_range().is_some()
                                && abs >= b.prompt_start
                                && abs < b.end.unwrap_or(u64::MAX)
                        })
                        .map(|b| (p.session.id, b.id)),
                }
            })
        });
        if let Some((pane_id, block)) = target {
            self.open_context_menu(pane_id, block, self.win.mouse);
            self.add_link_items(pane_id);
            window.request_redraw();
            return;
        }
        // anywhere else in a pane: terminal menu for the pane under the mouse
        let (lw, lh) = self.logical_size();
        let (rects, _) = self.pane_rects(lw, lh);
        if let Some(pr) = rects.iter().find(|r| {
            mx >= r.rect[0]
                && mx < r.rect[0] + r.rect[2]
                && my >= r.rect[1]
                && my < r.rect[1] + r.rect[3]
        }) {
            let id = pr.id;
            if let Some(tab) = self.win.tabs.get_mut(self.win.active) {
                tab.active_pane = id;
            }
            self.open_terminal_menu(id, self.win.mouse);
            self.add_link_items(id);
            window.request_redraw();
        }
    }

    pub(crate) fn on_wheel(&mut self, delta: MouseScrollDelta, window: &Window) {
        self.hide_tooltip(window);
        // the modal holds still; nothing scrolls under it
        if self.win.prompt_editor.is_some() || self.win.toolbar_editor.is_some() {
            return;
        }
        if self.ai_dialog_shown() {
            let px = match delta {
                MouseScrollDelta::LineDelta(_, y) => y * 3.0 * 20.0,
                MouseScrollDelta::PixelDelta(p) => p.y as f32,
            };
            if let Some(d) = self
                .win
                .ai_dialog
                .as_mut()
                .filter(|_| self.win.confirm.is_none())
            {
                // (the next frame keeps it inside the content)
                d.scroll.at -= px;
                window.request_redraw();
            }
            return;
        }
        // ⌘ + wheel zooms (`wheel_zoom`)
        if self.wheel_zoom(delta) {
            window.request_redraw();
            return;
        }
        use rift_pty::alacritty_terminal::term::TermMode;
        // the What's New body scrolls by pixels: trackpad deltas stay smooth
        // instead of snapping to whole lines
        if self.win.whats_new.open && self.win.confirm.is_none() {
            let px = match delta {
                MouseScrollDelta::LineDelta(_, y) => y * 3.0 * 24.0,
                MouseScrollDelta::PixelDelta(p) => p.y as f32,
            };
            // positive delta = wheel up = toward the top
            self.win.whats_new.scroll_by(-px);
            window.request_redraw();
            return;
        }
        if self.win.compare.open && self.win.confirm.is_none() {
            let rows = match delta {
                MouseScrollDelta::LineDelta(_, y) => (y * 3.0).round() as isize,
                MouseScrollDelta::PixelDelta(p) => (p.y / 18.0).round() as isize,
            };
            self.win.compare.scroll_by(-rows);
            window.request_redraw();
            return;
        }
        if let Some(menu) = &mut self.win.chip_menu {
            // by pixels: a trackpad's many small deltas move it smoothly
            // (rounding each to whole rows dropped most of them)
            let px = match delta {
                MouseScrollDelta::LineDelta(_, y) => y * crate::views::chip_menu::ChipMenu::NOTCH,
                MouseScrollDelta::PixelDelta(p) => p.y as f32,
            };
            let before = menu.scroll;
            menu.scroll_px(-px);
            if menu.scroll != before {
                window.request_redraw();
            }
            return;
        }
        if self.win.notifications.open && self.win.confirm.is_none() {
            let (mx, my) = self.win.mouse;
            let c = self.win.notifications_hits.card;
            if mx >= c[0] && mx < c[0] + c[2] && my >= c[1] && my < c[1] + c[3] {
                let px = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y * 3.0 * 20.0,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32,
                };
                self.win.notifications.scroll_by(-px);
                window.request_redraw();
                return;
            }
        }
        if self.win.ai_panel.open && self.win.confirm.is_none() {
            let (mx, my) = self.win.mouse;
            let c = self.win.ai_panel_hits.card;
            if mx >= c[0] && mx < c[0] + c[2] && my >= c[1] && my < c[1] + c[3] {
                let px = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y * 3.0 * 20.0,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32,
                };
                self.win.ai_panel.scroll_by(-px);
                window.request_redraw();
                return;
            }
        }
        // the viewer and side panels scroll by pixels too (config.toml
        // beside Settings as well)
        let config_viewer_under = self.win.config_viewer && {
            let ([x, y, w, h], (mx, my)) = (self.win.viewer_rect, self.win.mouse);
            mx >= x && mx < x + w && my >= y && my < y + h
        };
        if !self.win.palette.open
            && (!self.win.settings.open || config_viewer_under)
            && self.win.confirm.is_none()
        {
            let (mx, my) = self.win.mouse;
            let inside = |r: &[f32; 4]| {
                r[2] > 0.0 && mx >= r[0] && mx < r[0] + r[2] && my >= r[1] && my < r[1] + r[3]
            };
            let px = -match delta {
                MouseScrollDelta::LineDelta(_, y) => y * 3.0 * 20.0,
                MouseScrollDelta::PixelDelta(p) => p.y as f32,
            };
            let (ex_rect, rv_rect) = self.panel_rects();
            let handled = if self.win.viewer.is_open() && inside(&self.win.viewer_rect) {
                // sideways: a trackpad's x, or ⇧ + a mouse wheel
                let dx = -match delta {
                    MouseScrollDelta::LineDelta(x, _) => x * 3.0 * 20.0,
                    MouseScrollDelta::PixelDelta(p) => p.x as f32,
                };
                let (px, dx) = if self.win.modifiers.shift_key() && dx == 0.0 {
                    (0.0, px)
                } else {
                    (px, dx)
                };
                self.win.viewer.scroll_by(px);
                if dx != 0.0 {
                    self.win.viewer.scroll_x_by(dx, my);
                }
                true
            } else if inside(&ex_rect) {
                self.win.explorer.scroll_by(px);
                true
            } else if inside(&self.win.review.side_rect) {
                self.win.review.side_scroll_by(px);
                true
            } else if inside(&rv_rect) {
                // sideways: a trackpad's x, or ⇧ + a mouse wheel
                let dx = -match delta {
                    MouseScrollDelta::LineDelta(x, _) => x * 3.0 * 20.0,
                    MouseScrollDelta::PixelDelta(p) => p.x as f32,
                };
                let (px, dx) = if self.win.modifiers.shift_key() && dx == 0.0 {
                    (0.0, px)
                } else {
                    (px, dx)
                };
                self.win.review.scroll_by(px);
                if dx != 0.0 {
                    self.win.review.scroll_x_by(dx, my);
                }
                true
            } else {
                false
            };
            if handled {
                window.request_redraw();
                return;
            }
        }
        // a program a phone has: this gesture takes it back, no more
        let (dx, dy) = match delta {
            MouseScrollDelta::LineDelta(x, y) => (x, y),
            MouseScrollDelta::PixelDelta(p) => (p.x as f32, p.y as f32),
        };
        if (dx, dy) != (0.0, 0.0)
            && !self.win.settings.open
            && !self.win.palette.open
            && self.win.confirm.is_none()
            && !self.win.context_menu.open
            && self.mac_wheel_spent()
        {
            return;
        }
        // accumulate fractional deltas: trackpads emit many sub-line
        // pixel events that would each truncate to zero lines
        self.win.scroll_accum += match delta {
            MouseScrollDelta::LineDelta(_, y) => y * self.config.wheel_lines(),
            MouseScrollDelta::PixelDelta(p) => p.y as f32 / self.line_h,
        };
        let lines = self.win.scroll_accum as i32;
        self.win.scroll_accum -= lines as f32;
        // sideways goes only to a program that tracks the mouse (xterm's
        // buttons 66/67); positive: left
        self.win.scroll_accum_x += match delta {
            MouseScrollDelta::LineDelta(x, _) => x,
            MouseScrollDelta::PixelDelta(p) => p.x as f32 / self.line_h,
        };
        let cols = self.win.scroll_accum_x as i32;
        self.win.scroll_accum_x -= cols as f32;
        if cols != 0
            && !self.win.settings.open
            && !self.win.palette.open
            && self.win.confirm.is_none()
            && !self.win.context_menu.open
            && let Some(target) = self
                .pane_under_mouse()
                .or_else(|| self.win.tabs.get(self.win.active).map(|t| t.active_pane))
            && let Some(cell) = self
                .mouse_tracking(target)
                .and_then(|_| self.mouse_cell(target))
        {
            let button = if cols > 0 {
                crate::mouse::WHEEL_LEFT
            } else {
                crate::mouse::WHEEL_RIGHT
            };
            let count = cols.unsigned_abs().min(crate::mouse::MAX_WHEEL_EVENTS);
            let report = crate::mouse::Wheel::Report { button, count };
            self.apply_wheel(target, report, cell, self.win.modifiers);
        }
        if lines == 0 {
            return;
        }
        if self.win.settings.open {
            // over Recent connections the list scrolls a row at a time; at
            // its ends the page takes over
            let (mx, my) = self.win.mouse;
            let over_list = self
                .win
                .hits
                .iter()
                .any(|h| h.target == ClickTarget::RemoteHistoryList && h.contains(mx, my));
            if !(over_list && self.win.settings.scroll_history(lines.signum() as isize)) {
                self.win.settings.scroll_by(lines as f32);
            }
            window.request_redraw();
            return;
        }
        if self.win.palette.open || self.win.confirm.is_some() || self.win.context_menu.open {
            return;
        }
        // the wheel scrolls the pane under the pointer (Warp), not the focused one
        let Some(target) = self
            .pane_under_mouse()
            .or_else(|| self.win.tabs.get(self.win.active).map(|t| t.active_pane))
        else {
            return;
        };
        // mouse-tracking app: wheel reports at the pointer
        let cell = self
            .mouse_tracking(target)
            .and_then(|_| self.mouse_cell(target));
        let Some(mode) = self
            .win
            .tabs
            .get(self.win.active)
            .and_then(|t| t.pane(target))
            .map(|p| *p.session.term.lock().mode())
        else {
            return;
        };
        let wheel = crate::mouse::wheel(
            lines,
            cell.is_some(),
            mode.contains(TermMode::ALT_SCREEN),
            mode.contains(TermMode::ALTERNATE_SCROLL),
            mode.contains(TermMode::APP_CURSOR),
        );
        if self.apply_wheel(target, wheel, cell.unwrap_or_default(), self.win.modifiers) {
            window.request_redraw();
        }
    }

    /// Carry out `wheel` ([`crate::mouse::wheel`]) on pane `target`: wheel
    /// reports at `cell` with `mods` held, arrow keys, or its view. Shared by
    /// the desktop's wheel and a paired phone's `scroll`. True when the view
    /// moved (it wants a redraw).
    pub(super) fn apply_wheel(
        &mut self,
        target: PaneId,
        wheel: crate::mouse::Wheel,
        cell: (usize, usize),
        mods: ModifiersState,
    ) -> bool {
        use crate::mouse::Wheel;
        match wheel {
            Wheel::Report { button, count } => {
                let Some(mode) = self
                    .find_tab_of_pane(target)
                    .and_then(|(_, t)| t.pane(target))
                    .and_then(|p| p.mouse_mode())
                else {
                    return false;
                };
                for _ in 0..count {
                    self.send_mouse_with(target, mode, button, true, false, cell, mods);
                }
                false
            }
            Wheel::Arrows { seq, count } => {
                if let Some(p) = self
                    .find_tab_of_pane(target)
                    .and_then(|(_, t)| t.pane(target))
                {
                    // scrolling, not typing: a read-only pane still scrolls
                    for _ in 0..count {
                        p.session.write_scroll(seq);
                    }
                }
                false
            }
            Wheel::View(lines) => {
                let Some(pane) = self
                    .find_tab_of_pane(target)
                    .and_then(|(_, t)| t.pane_mut(target))
                else {
                    return false;
                };
                let moved = if lines > 0 {
                    pane.view_offset.saturating_add(lines as usize)
                } else {
                    pane.view_offset
                        .saturating_sub(lines.unsigned_abs() as usize)
                };
                // within what the last frame drew (as drawing clamps it), so
                // a pane drawn in no window (another tab) never scrolls past
                // its top
                pane.view_offset = match pane.last_grid {
                    Some(_) if pane.last_display_len > 0 => moved.min(pane.last_geom.max_offset()),
                    _ => moved,
                };
                true
            }
            Wheel::Nothing => false,
        }
    }

    /// Pane whose rect (in the active tab) contains the pointer.
    pub(super) fn pane_under_mouse(&self) -> Option<PaneId> {
        if self.over_maximized_review() {
            return None;
        }
        let (lw, lh) = self.logical_size();
        let (rects, _) = self.pane_rects(lw, lh);
        let (mx, my) = self.win.mouse;
        rects
            .iter()
            .find(|r| {
                mx >= r.rect[0]
                    && mx < r.rect[0] + r.rect[2]
                    && my >= r.rect[1]
                    && my < r.rect[1] + r.rect[3]
            })
            .map(|r| r.id)
    }

    /// Terminal mode of `pane` when its program tracks the mouse and
    /// reporting applies (Shift forces local selection, xterm-style).
    fn mouse_tracking(&self, pane: PaneId) -> Option<rift_pty::alacritty_terminal::term::TermMode> {
        if !self.config.mouse_reporting || self.win.modifiers.shift_key() {
            return None;
        }
        let p = self.win.tabs.get(self.win.active)?.pane(pane)?;
        // what shows is this window's picture: the program is on a phone
        p.mouse_mode().filter(|_| !p.on_phone())
    }

    /// 0-based screen cell under the pointer inside `pane`'s grid (None over
    /// history rows, block headers' gutters, or outside the grid).
    fn mouse_cell(&self, pane: PaneId) -> Option<(usize, usize)> {
        let p = self.win.tabs.get(self.win.active)?.pane(pane)?;
        let g = p.last_grid?;
        let (mx, my) = self.win.mouse;
        if mx < g.x || mx > g.right || my < g.y || my >= g.y + g.rows as f32 * g.line_h {
            return None;
        }
        let (point, _) = Self::grid_point_at(p, mx, my)?;
        (point.line.0 >= 0).then_some((point.column.0, point.line.0 as usize))
    }

    /// Write one mouse report to `pane`.
    fn send_mouse(
        &self,
        pane: PaneId,
        mode: rift_pty::alacritty_terminal::term::TermMode,
        button: u8,
        pressed: bool,
        motion: bool,
        cell: (usize, usize),
    ) {
        self.send_mouse_with(
            pane,
            mode,
            button,
            pressed,
            motion,
            cell,
            self.win.modifiers,
        );
    }

    /// [`Self::send_mouse`] with `mods` held instead of the keyboard's (a
    /// phone's wheel holds none), to `pane` in any tab of this window.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn send_mouse_with(
        &self,
        pane: PaneId,
        mode: rift_pty::alacritty_terminal::term::TermMode,
        button: u8,
        pressed: bool,
        motion: bool,
        cell: (usize, usize),
        mods: ModifiersState,
    ) {
        use rift_pty::alacritty_terminal::term::TermMode;
        let enc = crate::mouse::Encoding {
            sgr: mode.contains(TermMode::SGR_MOUSE),
            utf8: mode.contains(TermMode::UTF8_MOUSE),
        };
        if let Some(bytes) =
            crate::mouse::report(button, pressed, motion, mods, cell.0, cell.1, enc)
            && let Some(p) = self.win.tabs.iter().find_map(|t| t.pane(pane))
        {
            p.session.write_report(&bytes);
        }
    }

    /// Button press/release over a mouse-tracking program. Returns true when
    /// the event was reported (it then drives no local selection or menu).
    pub(super) fn report_button(&mut self, button: u8, pressed: bool) -> bool {
        use rift_pty::alacritty_terminal::term::TermMode;
        if !pressed {
            let Some((pane, held, cell)) = self.win.mouse_report else {
                return false;
            };
            if held != button {
                return false;
            }
            self.win.mouse_report = None;
            let mode = self
                .win
                .tabs
                .get(self.win.active)
                .and_then(|t| t.pane(pane))
                .map(|p| *p.session.term.lock().mode())
                .unwrap_or(TermMode::empty());
            if mode.intersects(TermMode::MOUSE_MODE) {
                let cell = self.mouse_cell(pane).unwrap_or(cell);
                self.send_mouse(pane, mode, button, false, false, cell);
            }
            return true;
        }
        if self.mac_press_used() {
            return true;
        }
        let Some(pane) = self.pane_under_mouse() else {
            return false;
        };
        let Some(mode) = self.mouse_tracking(pane) else {
            return false;
        };
        // a link takes the left click over a program that tracks the mouse
        // too (Claude Code, Codex), as in Warp: it shows or opens the link
        // (Shift still reports nothing and selects); so does an existing
        // file path when a click opens it (⌘, or `link_click = "open"`)
        if button == crate::mouse::LEFT
            && (self.url_under_mouse(pane).is_some()
                || ((input::primary(self.win.modifiers)
                    || self.config.link_click.trim() == "open")
                    && self.path_under_mouse(pane).is_some()))
        {
            // a drag from it still belongs to the program (`hand_link_drag`)
            self.win.link_drag = self
                .mouse_cell(pane)
                .map(|cell| (pane, cell, self.win.mouse));
            return false;
        }
        let Some(cell) = self.mouse_cell(pane) else {
            return false;
        };
        // the click still focuses the pane it lands in
        if let Some(tab) = self.win.tabs.get_mut(self.win.active) {
            if tab.active_pane != pane
                && let Some(prev) = tab.active_mut()
            {
                prev.selected_block = None;
            }
            tab.active_pane = pane;
            if let Some(p) = tab.pane_mut(pane) {
                p.clear_selection();
            }
        }
        self.send_mouse(pane, mode, button, true, false, cell);
        self.win.mouse_report = Some((pane, button, cell));
        true
    }

    /// A press held back on a link (`link_drag`) that moved past the drag
    /// threshold: the program gets the press at its cell, then the drag, as
    /// though the link were not there (Claude Code selects from it); the
    /// release no longer clicks the link. Returns true once handed over.
    pub(super) fn hand_link_drag(&mut self) -> bool {
        let Some((pane, cell, (ox, oy))) = self.win.link_drag else {
            return false;
        };
        let (mx, my) = self.win.mouse;
        if (mx - ox).abs() < DRAG_THRESHOLD && (my - oy).abs() < DRAG_THRESHOLD {
            return false;
        }
        self.win.link_drag = None;
        let Some(mode) = self.mouse_tracking(pane) else {
            return false;
        };
        self.win.link_press = None;
        self.send_mouse(pane, mode, crate::mouse::LEFT, true, false, cell);
        self.win.mouse_report = Some((pane, crate::mouse::LEFT, cell));
        true
    }

    /// Pointer motion over a mouse-tracking program: drag reports (modes
    /// 1002/1003) while a button is held, hover reports (1003) otherwise.
    /// Returns true when the motion belongs to the program.
    fn report_motion(&mut self) -> bool {
        use rift_pty::alacritty_terminal::term::TermMode;
        if let Some((pane, button, last)) = self.win.mouse_report {
            let mode = self
                .win
                .tabs
                .get(self.win.active)
                .and_then(|t| t.pane(pane))
                .map(|p| *p.session.term.lock().mode())
                .unwrap_or(TermMode::empty());
            if mode.intersects(TermMode::MOUSE_DRAG | TermMode::MOUSE_MOTION)
                && let Some(cell) = self.mouse_cell(pane)
                && cell != last
            {
                self.send_mouse(pane, mode, button, true, true, cell);
                self.win.mouse_report = Some((pane, button, cell));
            }
            return true;
        }
        let Some(pane) = self.pane_under_mouse() else {
            return false;
        };
        let Some(mode) = self.mouse_tracking(pane) else {
            return false;
        };
        if !mode.contains(TermMode::MOUSE_MOTION) {
            return false;
        }
        let Some(cell) = self.mouse_cell(pane) else {
            return false;
        };
        if self.win.mouse_hover_cell != Some((pane, cell)) {
            self.win.mouse_hover_cell = Some((pane, cell));
            self.send_mouse(pane, mode, crate::mouse::NONE, true, true, cell);
        }
        true
    }

    /// Right/middle button release (press routing lives in on_right_press).
    pub(crate) fn on_other_button(&mut self, button: u8, pressed: bool, window: &Window) {
        let overlay = self.modal_open() || self.win.settings.open || self.win.context_menu.open;
        if pressed && overlay {
            return;
        }
        if self.report_button(button, pressed) {
            window.request_redraw();
            return;
        }
        // middle-click pastes into the shell pane under the pointer, which
        // takes focus first (Warp)
        if button == crate::mouse::MIDDLE
            && pressed
            && self.config.middle_click_paste
            && let Some(id) = self.pane_under_mouse().filter(|id| *id != VIEWER_PANE)
        {
            if let Some(tab) = self.win.tabs.get_mut(self.win.active) {
                if tab.active_pane != id
                    && let Some(prev) = tab.active_mut()
                {
                    prev.selected_block = None;
                }
                tab.active_pane = id;
            }
            self.win.viewer_focus = false;
            self.paste_from_clipboard();
            window.request_redraw();
        }
    }
}
