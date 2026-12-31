//! `dump`: the app's state as text, for scripted checks.

use super::*;
use std::fmt::Write as _;

impl App {
    pub(super) fn dump_state(&mut self) -> String {
        let mut out = String::new();
        self.dump_windows(&mut out);
        self.dump_strip_and_panes(&mut out);
        self.dump_editor_and_menus(&mut out);
        self.dump_settings(&mut out);
        self.dump_review(&mut out);
        self.dump_chips_and_viewer(&mut out);
        self.dump_dialogs(&mut out);
        self.dump_notices(&mut out);
        self.dump_tabs(&mut out);
        self.dump_rest(&mut out);
        out
    }

    /// Every window, then this one's own state.
    fn dump_windows(&mut self, out: &mut String) {
        // every window (opening order); the rest of the dump is this one's
        let _ = writeln!(
            out,
            "windows={} window={} focused_window={:?} dock_badge={:?}",
            self.window_count(),
            self.window_index(),
            self.focused_window
                .and_then(|id| self.window_order.iter().position(|w| *w == id)),
            self.dock_badge
        );
        for (i, w) in self.windows_in_order().into_iter().enumerate() {
            let titles: Vec<String> = w.tabs.iter().map(|t| t.display_title()).collect();
            let panes: Vec<PaneId> = w
                .tabs
                .iter()
                .flat_map(|t| t.panes.iter().map(|p| p.session.id))
                .collect();
            let _ = writeln!(
                out,
                "window {i}: tabs={} active={} panes={panes:?} titles={titles:?} {}",
                w.tabs.len(),
                w.active,
                Self::window_kind_dump(w)
            );
        }
        let _ = writeln!(out, "editor_anchor={:?}", self.win.editor_anchor);
        let _ = writeln!(
            out,
            "theme_bg={:?} control_api={}",
            self.theme.bg, self.config.control_api
        );
        let _ = writeln!(out, "attention_requests={}", self.attention_requests);
        let _ = writeln!(out, "bell_flash={}", self.win.bell_flash.is_some());
        let _ = writeln!(out, "{}", self.window_opts_dump());
        let _ = writeln!(
            out,
            "remote_access={} control_level={:?} gateway={:?} gateway_pid={:?} clients={:?} remote_chip={:?} chip_age_ms={:?} remote_notices={} pairing={:?} pairing_wait={} view_only={} devices={:?}",
            self.config.remote_access,
            self.control_level(),
            self.win.settings.remote.gateway.text(),
            self.remote.status.as_ref().map(|s| s.pid),
            self.remote
                .status
                .iter()
                .flat_map(|s| s.clients.iter().map(|c| c.name.clone()))
                .collect::<Vec<_>>(),
            self.remote_chip(),
            self.remote.chip_changed.map(|t| t.elapsed().as_millis()),
            self.remote.notices,
            self.win.settings.remote.pairing.as_ref().map(|p| &p.url),
            self.win.settings.remote.pairing_wait,
            self.win.settings.remote.view_only,
            self.win
                .settings
                .remote
                .devices
                .iter()
                .map(|d| format!("{} ({})", d.name, d.detail))
                .collect::<Vec<_>>(),
        );
        let _ = writeln!(
            out,
            "remote_relay={:?} relay_line={:?} relay_reason={:?} relay_open={} relay_edit={:?} clients_via={:?} chip_tip={:?} device_access={:?} history={:?}",
            self.config.remote_relay,
            self.win.settings.remote.relay.text(),
            self.win.settings.remote.relay.reason(),
            self.win.settings.remote.relay_open,
            self.win.settings.remote.relay_edit,
            self.remote
                .status
                .iter()
                .flat_map(|s| s
                    .clients
                    .iter()
                    .map(|c| format!("{}:{}", c.name, c.via.as_str())))
                .collect::<Vec<_>>(),
            self.remote_chip()
                .map(|_| format!("Connected: {}", self.remote_clients_text())),
            self.win
                .settings
                .remote
                .devices
                .iter()
                .map(|d| {
                    format!(
                        "{}={}",
                        d.name,
                        if d.view_only { "view" } else { "operate" }
                    )
                })
                .collect::<Vec<_>>(),
            self.win
                .settings
                .remote
                .history
                .iter()
                .map(|h| format!("{} ({})", h.name, h.detail))
                .collect::<Vec<_>>(),
        );
        let _ = writeln!(
            out,
            "tabs={} active={} editor_active={} any_running={} mouse=({:.0},{:.0}) mouse_cursor={:?}",
            self.win.tabs.len(),
            self.win.active,
            self.win.editor_active,
            self.win.any_running,
            self.win.mouse.0,
            self.win.mouse.1,
            self.win.cursor_icon
        );
        let _ = writeln!(
            out,
            "welcome_rows={}",
            self.win
                .hits
                .iter()
                .filter(|h| matches!(h.target, ClickTarget::Welcome(_)))
                .count()
        );
    }

    /// The tabs drawn, the pane heads and the frame's timing.
    fn dump_strip_and_panes(&mut self, out: &mut String) {
        // the tabs drawn last frame (strip or rail), which carry a ×, the
        // rail's width and the unfocused panes washed
        let tab_slots = self
            .win
            .hits
            .iter()
            .filter(|h| matches!(h.target, ClickTarget::TabSelect(_)))
            .count();
        let tab_close: Vec<String> = self
            .win
            .hits
            .iter()
            .filter_map(|h| match h.target {
                ClickTarget::TabClose(i) => Some(i.to_string()),
                ClickTarget::SettingsClose => Some("settings".into()),
                _ => None,
            })
            .collect();
        let _ = writeln!(
            out,
            "tab_slots={tab_slots} tab_close={tab_close:?} rail_w={} dimmed_panes={}",
            self.rail_w(),
            self.win.dimmed_panes
        );
        let heads: Vec<String> = self
            .win
            .pane_heads
            .iter()
            .map(|(id, h)| {
                format!(
                    "{id}:edge={}:buttons={}:title={}",
                    h.edge, h.buttons, h.title
                )
            })
            .collect();
        let _ = writeln!(out, "pane_heads={heads:?}");
        if let Some(p) = self.active_pane_id().and_then(|id| {
            let (_, tab) = self.find_tab_of_pane(id)?;
            tab.pane_mut(id)
        }) {
            let _ = writeln!(out, "typing_echo {}", p.typing_dump());
        }
        let _ = writeln!(
            out,
            "font_size={} line_height={} theme={:?} cursor={:?}",
            self.font_size, self.config.line_height, self.config.theme, self.config.cursor_style
        );
        // how long building a frame's scene took (performance checks)
        let _ = writeln!(out, "{}", scene_timing::dump());
        let _ = writeln!(
            out,
            "palette={} mode={:?} query={:?} selected={} results={} loading={}/{}",
            self.win.palette.open,
            self.win.palette.mode,
            self.win.palette.query,
            self.win.palette.selected,
            self.win.palette_results.len(),
            self.win.windows_loading,
            self.win.detached_loading
        );
    }

    /// Appearance, the command line, its menus, tooltips and hints.
    fn dump_editor_and_menus(&mut self, out: &mut String) {
        // Tier 3 appearance: the picker's preview, gradients, tab colours
        // as shown (own or a directory rule), sticky headers minimized,
        // the viewer's Run buttons
        let _ = writeln!(
            out,
            "theme_preview={} theme_light={:?} appearance={:?} shown_theme={:?} display={:?} ground_alpha={} text_muted={} hairline={} bg_gradient={} accent_gradient={} tab_tints={:?} sticky_minimized={:?} sticky_tab={:?} viewer_runs={:?} explorer_rows={:?}",
            self.win.theme_preview.is_some(),
            self.config.theme_light,
            self.config.appearance(),
            self.config.shown_theme(self.os_light),
            self.display,
            self.theme.ground_alpha,
            self.theme.text_muted.to_hex(),
            self.theme.hairline().to_hex(),
            self.theme.bg_gradient.is_some(),
            self.theme.accent_gradient.is_some(),
            self.win
                .tabs
                .iter()
                .map(|t| self.shown_tab_color(t).map(|c| c.to_config()))
                .collect::<Vec<_>>(),
            self.win
                .tabs
                .iter()
                .flat_map(|t| t.panes.iter())
                .filter(|p| p.sticky_minimized)
                .map(|p| p.session.id)
                .collect::<Vec<_>>(),
            self.win
                .hits
                .iter()
                .filter(|h| matches!(h.target, ClickTarget::StickyRestore(_)))
                .map(|h| format!(
                    "{:.0},{:.0},{:.0},{:.0}",
                    h.rect[0], h.rect[1], h.rect[2], h.rect[3]
                ))
                .collect::<Vec<_>>(),
            self.win
                .viewer_hits
                .iter()
                .filter_map(|(r, h)| match h {
                    ViewerHit::RunCode(i) => Some(format!(
                        "{i}@{:.0},{:.0},{:.0},{:.0}",
                        r[0], r[1], r[2], r[3]
                    )),
                    _ => None,
                })
                .collect::<Vec<_>>(),
            self.win
                .explorer_hits
                .iter()
                .filter_map(|(r, h)| match h {
                    ExplorerHit::Row(i) => self.win.explorer.rows.get(*i).map(|row| {
                        format!(
                            "{}@{:.0},{:.0},{:.0},{:.0}",
                            row.name, r[0], r[1], r[2], r[3]
                        )
                    }),
                    _ => None,
                })
                .collect::<Vec<_>>(),
        );
        let _ = writeln!(
            out,
            "settings={} page={:?} search={} query={:?} matches={} total={} current={} hidden={} menu={} completion={} ghost={:?} items={} tooltip={:?}",
            self.win.settings.open,
            self.win.settings.page,
            self.win.search.open,
            self.win.search.query,
            self.win.search.matches.len(),
            self.win.search.total,
            self.win.search.current,
            self.win.search.hidden,
            self.win.context_menu.open,
            self.win.completion.open,
            self.win.completion.ghost,
            self.win.completion.items.len(),
            self.win.tip_shown.as_ref().map(|t| format!(
                "{} {} {}",
                t.text,
                t.detail.as_deref().unwrap_or(""),
                t.body
                    .as_deref()
                    .map(|b| format!("| {b}"))
                    .unwrap_or_default()
            )
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" "))
        );
        // the menu rows: `insert(source)` (a hint shows its text)
        let _ = writeln!(
            out,
            "completion_items={}",
            self.win
                .completion
                .items
                .iter()
                .take(20)
                .map(|c| if c.source == "hint" {
                    format!("{:?}(hint)", c.description)
                } else {
                    format!("{:?}({})", c.insert, c.source)
                })
                .collect::<Vec<_>>()
                .join(" ")
        );
        // the inline history menu (↑): the previewed row and what was typed
        let _ = writeln!(
            out,
            "history_menu={} history_menu_selected={} history_menu_typed={:?} completion_asked={}",
            self.win.completion.history_menu.is_some(),
            self.win.completion.selected,
            self.win.completion.history_menu.as_ref().map(|(t, _)| t),
            self.win.completion.asked,
        );
        // every control with a tooltip: `text@x,y,w,h` (a script hovers one
        // by these, whatever the platform's layout)
        let tips: Vec<String> = self
            .win
            .tips
            .iter()
            .filter(|t| !t.text.is_empty())
            .map(|t| {
                let [x, y, w, h] = t.rect;
                format!("{}@{x:.0},{y:.0},{w:.0},{h:.0}", t.text)
            })
            .collect();
        let _ = writeln!(out, "tips={tips:?}");
        let _ = writeln!(
            out,
            "settings_tab={} settings_query={:?} settings_search_selected={} settings_select={:?} completion_tab={} completion_selected={} history={} scope={:?} history_rows={} history_selected={:?} settings_open={}",
            self.win.settings.tab,
            self.win.settings.query,
            self.win.settings.search_selected,
            self.win.settings.dropdown.as_ref().map(|d| d.id),
            self.win.completion.tab.is_some(),
            self.win.completion.selected,
            self.win.history.open,
            self.win.history.scope,
            self.win.history.results.len(),
            self.win.history.current().map(|e| e.command.as_str()),
            self.win.settings.open,
        );
        let _ = writeln!(out, "{}", self.results_dump());
        // links/paths as-is; blocks as `block <label> <block id>`
        let hint_targets: Vec<String> = self
            .win
            .hints
            .iter()
            .flat_map(|h| &h.items)
            .map(|(label, _, t)| match t {
                HintTarget::Open(t) => t.clone(),
                HintTarget::Block(_, b) => format!("block {label} {b:?}"),
            })
            .collect();
        let _ = writeln!(
            out,
            "settings_focus={:?} config_error={:?} hints={hint_targets:?}",
            self.win.settings.focus, self.config_error
        );
    }

    /// Settings and the page beside it.
    fn dump_settings(&mut self, out: &mut String) {
        // Settings › Profiles: the list in file order, what is open, edited,
        // refused or held
        let s = &self.win.settings;
        if s.open {
            let _ = writeln!(
                out,
                "settings_controls={}",
                serde_json::to_string(&self.win.settings_names).unwrap_or_default()
            );
        }
        let _ = writeln!(
            out,
            "settings_collection={:?} collection_error={:?}",
            s.collection.as_ref().map(|d| (d.kind, d.index, d.step)),
            s.collection.as_ref().and_then(|d| d.error.as_ref())
        );
        let _ = writeln!(
            out,
            "settings_profiles={:?} default_profile={:?} profile_open={:?} text_edit={:?} \
             profile_error={:?} profile_drag={:?} profile_rows={:?}",
            self.config
                .profiles
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>(),
            self.config.default_profile,
            s.profile_open,
            s.text_edit,
            s.profile_error,
            s.profile_drag,
            // on screen: (index, x, y, w, h), whole px
            self.win
                .hits
                .iter()
                .filter_map(|h| match h.target {
                    ClickTarget::ProfileRow(i) => Some((
                        i,
                        h.rect[0].round(),
                        h.rect[1].round(),
                        h.rect[2].round(),
                        h.rect[3].round()
                    )),
                    _ => None,
                })
                .collect::<Vec<_>>(),
        );
        let _ = writeln!(
            out,
            "explorer={} focused={} root={:?} rows={} selected={:?} scroll={:.0}",
            self.win.explorer.open,
            self.win.explorer.focused,
            self.win.explorer.root,
            self.win.explorer.rows.len(),
            self.win
                .explorer
                .selected
                .as_ref()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned()),
            self.win.explorer.scroll
        );
        let _ = writeln!(
            out,
            "review={} load={} staged={:?} unstaged={:?} expanded={} revealed={} notice={:?} scroll={:.0} shown={} hover_repaints={}",
            self.win.review.open,
            match &self.win.review.load {
                crate::views::review_panel::Load::Idle => "idle",
                crate::views::review_panel::Load::Loading => "loading",
                crate::views::review_panel::Load::NotARepo => "not-a-repo",
                crate::views::review_panel::Load::Failed(_) => "failed",
                crate::views::review_panel::Load::Ready(_) => "ready",
            },
            self.win.review.model().map(|m| m
                .staged
                .iter()
                .map(|f| format!("{}{}", f.status, f.path))
                .collect::<Vec<_>>()),
            self.win.review.model().map(|m| m
                .unstaged
                .iter()
                .map(|f| format!("{}{}", f.status, f.path))
                .collect::<Vec<_>>()),
            self.win.review.expanded.len(),
            self.win.review.revealed.values().sum::<u32>(),
            self.win.review.notice,
            self.win.review.scroll,
            // on screen: the Settings tab hides the panel
            self.panel_widths(self.logical_size().0).1 > 0.0 && !self.win.settings.open,
            self.win.hover_repaints
        );
        let _ = writeln!(
            out,
            "review_keys={} review_focus={:?}",
            self.win.review.keyed, self.win.review.focus
        );
    }

    /// The Changes panel.
    fn dump_review(&mut self, out: &mut String) {
        // the base chip, the commit bar, "Send to Agent…" and its picker
        let _ = writeln!(
            out,
            "review_git=base:{:?} vs:{:?} merge_base:{:?} read_only:{} commit_msg:{:?} commit_focus:{} busy:{:?} commit_reason:{:?} send_rows:{} hits:{:?}",
            self.win.review.base,
            self.win
                .review
                .model()
                .and_then(|m| m.base.as_ref().map(|b| b.name.clone())),
            self.win.review.model().and_then(|m| m
                .base
                .as_ref()
                .map(|b| b.merge_base[..7.min(b.merge_base.len())].to_string())),
            self.win.review.read_only(),
            self.win.review.commit_msg,
            self.win.review.commit_focus,
            self.win.review.busy,
            self.win.review.commit_reason(),
            self.win.review.send_rows.len(),
            self.win
                .review_hits
                .iter()
                .filter_map(|(r, h)| {
                    let k = match h {
                        ReviewHit::Base => "base",
                        ReviewHit::CommitField => "field",
                        ReviewHit::Commit => "commit",
                        ReviewHit::Push => "push",
                        ReviewHit::Stage(..) | ReviewHit::StageAll => "stage",
                        ReviewHit::Unstage(..) | ReviewHit::UnstageAll => "unstage",
                        ReviewHit::Revert(..) => "revert",
                        ReviewHit::RevertAll => "revert-all",
                        ReviewHit::SectionMenu => "section-menu",
                        _ => return None,
                    };
                    Some(format!(
                        "{k}@{:.0},{:.0},{:.0},{:.0}",
                        r[0], r[1], r[2], r[3]
                    ))
                })
                .collect::<Vec<_>>()
        );
        let _ = writeln!(
            out,
            "send_source={:?} picker_rows={:?} viewer_sel={:?}",
            self.win.send_source.as_ref().map(|s| (
                s.path.display().to_string(),
                s.parts.iter().map(|p| (p.start, p.end)).collect::<Vec<_>>()
            )),
            if self.win.palette.open && self.win.palette.mode.takes_text() {
                self.win
                    .palette_results
                    .iter()
                    .map(|m| m.item.title.clone())
                    .collect::<Vec<_>>()
            } else {
                Vec::new()
            },
            self.win.viewer.sel,
        );
        let _ = writeln!(
            out,
            "prompt_chips={:?} prompt_editor={:?} prompt_editor_hits={:?}",
            self.config.prompt_chips,
            self.win.prompt_editor.as_ref().map(|e| (
                crate::views::prompt_editor::chips(e),
                e.drag.as_ref().map(|d| (d.item, d.live))
            )),
            self.win
                .prompt_editor_layout
                .hits
                .iter()
                .map(|(r, t)| format!("{t:?}@{:.0},{:.0},{:.0},{:.0}", r[0], r[1], r[2], r[3]))
                .collect::<Vec<_>>(),
        );
    }

    /// The toolbar, the prompt chips and the file viewer.
    fn dump_chips_and_viewer(&mut self, out: &mut String) {
        // Edit toolbar: the toolbar config.toml holds, the draft's two
        // sides, the drag, the keyboard's item, Restore / Save usable, and
        // its click targets
        // the window's look (`layout`, `tab_layout`) and its side panels'
        // rects (Files, Changes; zero width = closed)
        let (ex_rect, rv_rect) = self.panel_rects();
        let _ = writeln!(
            out,
            "look layout={:?} tab_layout={:?} files={:?} changes={:?}",
            self.config.layout,
            self.config.tab_layout,
            ex_rect.map(|v| v.round()),
            rv_rect.map(|v| v.round()),
        );
        let _ = writeln!(
            out,
            "toolbar={:?}|{:?} toolbar_editor={:?} toolbar_editor_hits={:?}",
            self.config.toolbar_left,
            self.config.toolbar_right,
            self.win.toolbar_editor.as_ref().map(|e| (
                crate::views::toolbar_editor::sides(e),
                e.drag.as_ref().map(|d| (d.item, d.live)),
                e.focus,
                !e.is_default(),
                e.changed(),
            )),
            self.win
                .toolbar_editor_layout
                .hits
                .iter()
                .map(|(r, t)| format!("{t:?}@{:.0},{:.0},{:.0},{:.0}", r[0], r[1], r[2], r[3]))
                .chain(
                    self.win
                        .toolbar_editor_layout
                        .buckets
                        .iter()
                        .enumerate()
                        .map(|(b, r)| format!(
                            "Bucket({b})@{:.0},{:.0},{:.0},{:.0}",
                            r[0], r[1], r[2], r[3]
                        ))
                )
                .collect::<Vec<_>>(),
        );
        // the active pane's prompt chips as drawn (their texts)
        if let Some(tab) = self.win.tabs.get(self.win.active)
            && let Some(pane) = tab.active()
        {
            let cwd = pane
                .session
                .cwd
                .lock()
                .unwrap()
                .as_deref()
                .map(editor::shorten_home)
                .unwrap_or_else(|| "~".into());
            let now = Instant::now();
            let elapsed = tab.elapsed(self.config.elapsed_counts, now);
            let chips: Vec<String> =
                editor::chip_views(&self.config, &self.theme, pane, elapsed, &cwd)
                    .iter()
                    .map(|v| {
                        let t: Vec<&str> = v.texts.iter().map(|(t, _)| t.as_str()).collect();
                        format!("{:?}:{}", v.chip, t.join(" "))
                    })
                    .collect();
            let _ = writeln!(out, "prompt_chips_shown={chips:?}");
            let _ = writeln!(
                out,
                "elapsed_secs={:?} elapsed_counting={:?} elapsed_button={:?} elapsed_tip={:?}",
                elapsed.map(|e| e.time.as_secs()),
                elapsed.map(|e| e.counting),
                self.win.tip_drawn.as_ref().and_then(|d| d.action),
                self.win.tips.iter().find(|t| t.action.is_some()).map(|t| t
                    .body
                    .as_deref()
                    .unwrap_or("")
                    .lines()
                    .next()
                    .unwrap_or(""))
            );
        }
        // the prompt chips' picker: kind, query, results, selection
        let _ = writeln!(
            out,
            "chip_menu={:?} chip_menu_rows={:?}",
            self.win.chip_menu.as_ref().map(|m| (
                m.kind,
                m.query.clone(),
                m.results().into_iter().map(|i| i.label).collect::<Vec<_>>(),
                m.selected
            )),
            self.win
                .chip_menu_rows
                .iter()
                .map(|(r, i)| format!("{i}@{:.0},{:.0},{:.0},{:.0}", r[0], r[1], r[2], r[3]))
                .collect::<Vec<_>>()
        );
        if let Some(m) = &self.win.chip_menu {
            let _ = writeln!(out, "chip_menu_scroll={:.1}", m.scroll);
        }
        // maximized, sideways scroll per file, the hunk toolbar's buttons
        // and the file list's rows (kind@x,y,w,h)
        let mut scroll_x: Vec<_> = self
            .win
            .review
            .scroll_x
            .iter()
            .filter(|(_, s)| **s > 0.0)
            .map(|((_, p), s)| format!("{p}:{s:.0}"))
            .collect();
        scroll_x.sort();
        let review_hits: Vec<String> = self
            .win
            .review_hits
            .iter()
            .filter_map(|(r, hit)| {
                let kind = match hit {
                    ReviewHit::Stage(_, Some(_)) => "stage-hunk",
                    ReviewHit::Unstage(_, Some(_)) => "unstage-hunk",
                    ReviewHit::Revert(_, Some(_)) => "revert-hunk",
                    ReviewHit::Copy(..) => "copy-hunk",
                    ReviewHit::Jump(..) => "jump",
                    ReviewHit::Maximize => "maximize",
                    _ => return None,
                };
                Some(format!(
                    "{kind}@{:.0},{:.0},{:.0},{:.0}",
                    r[0], r[1], r[2], r[3]
                ))
            })
            .collect();
        let _ = writeln!(
            out,
            "review_maximized={} scroll_x={scroll_x:?} latent={} review_hits={review_hits:?}",
            self.review_maximized(),
            self.win.review.latent.len(),
        );
        let _ = writeln!(
            out,
            "viewer={:?} lines={} error={:?} scroll={:.0} find={:?} table={:?} rendered={}",
            self.win.viewer.path,
            self.win.viewer.lines.len(),
            self.win.viewer.error,
            self.win.viewer.scroll,
            self.win.viewer.find.as_ref().map(|f| f.counter()),
            self.win
                .viewer
                .table
                .as_ref()
                .map(|t| (t.rows.len(), t.widths.len())),
            self.win.viewer.rendered,
        );
    }

    /// The config editor, the cards and the updater.
    fn dump_dialogs(&mut self, out: &mut String) {
        // the config.toml pane's editing state (`edit=false`: read-only)
        match &self.win.viewer.edit {
            Some(e) => {
                let diagnostics: Vec<String> = e
                    .diagnostics
                    .iter()
                    .map(|d| format!("{}:{:?}:{}", d.line + 1, d.severity, d.message))
                    .collect();
                let _ = writeln!(
                    out,
                    "config_edit=true dirty={} conflict={} save_enabled={} saved={} cursor={} selection={:?} lint_pending={} text_at={:?} diagnostics={diagnostics:?} status={:?}",
                    e.dirty(),
                    e.conflict,
                    e.can_save(),
                    e.saved_at.is_some(),
                    e.buffer.cursor,
                    e.buffer.selection(),
                    e.lint_due.is_some(),
                    self.win.viewer.text_origin(),
                    e.summary(),
                );
                let _ = writeln!(out, "config_buffer={:?}", e.buffer.buffer);
            }
            None => {
                let _ = writeln!(
                    out,
                    "config_edit=false read_only={:?}",
                    self.win.viewer.read_only
                );
            }
        }
        let _ = writeln!(
            out,
            "whats_new={} scroll={:.0}/{:.0}",
            self.win.whats_new.open,
            self.win.whats_new.scroll,
            (self.win.whats_new.content_h - self.win.whats_new.view_h).max(0.0)
        );
        let _ = writeln!(out, "{}", self.win.compare.dump());
        let _ = writeln!(
            out,
            "note_toasts={:?} notifications={} filter={:?} selected={:?} rows={} unread={} scroll={:.0}/{:.0} note_rects={:?}",
            self.win
                .note_toasts
                .iter()
                .map(|(id, _)| *id)
                .collect::<Vec<_>>(),
            self.win.notifications.open,
            self.win.notifications.filter,
            self.win.notifications.selected,
            self.win.notifications_hits.rows.len(),
            self.unread_attention(),
            self.win.notifications.scroll,
            (self.win.notifications.content_h - self.win.notifications.view_h).max(0.0),
            self.win
                .note_toast_hits
                .iter()
                .map(|h| h.rect)
                .collect::<Vec<_>>()
        );
        self.dump_ai_limits(out);
        self.dump_ai_accounts(out);
        let _ = writeln!(
            out,
            "update={} chip={:?} dismissed={:?} busy={} version={}",
            match &self.update.status {
                rift_core::update::Status::Idle => "idle".to_string(),
                rift_core::update::Status::Checking => "checking".into(),
                rift_core::update::Status::UpToDate => "up-to-date".into(),
                rift_core::update::Status::Available(m) => format!("available:{}", m.version),
                rift_core::update::Status::Failed(e) => format!("failed:{e:?}"),
            },
            self.update_chip(),
            self.update.dismissed,
            self.update.busy,
            env!("CARGO_PKG_VERSION"),
        );
    }

    /// Toasts, confirmations, notifications and the strip's titles.
    fn dump_notices(&mut self, out: &mut String) {
        // status toasts, newest first: kind, pane, action, text; then where
        // each was drawn (chip, button, ✕)
        let _ = writeln!(
            out,
            "toasts={:?} toast_hits={:?}",
            self.win
                .toasts
                .iter()
                .map(|t| (t.kind, t.pane, t.action, t.text.clone()))
                .collect::<Vec<_>>(),
            self.win
                .toast_hits
                .iter()
                .map(|h| (h.rect, h.action, h.close))
                .collect::<Vec<_>>(),
        );
        let _ = writeln!(
            out,
            "update_ready={:?} update_fetching={:?} app_notes={:?}",
            self.update.ready,
            self.update.fetching,
            self.win
                .app_notes
                .iter()
                .map(|n| format!("{} · {}", n.title, n.detail))
                .collect::<Vec<_>>(),
        );
        let _ = writeln!(
            out,
            "confirm_focus={}",
            match self.win.confirm.as_ref().map(|c| c.focus) {
                Some(ConfirmFocus::Cancel) => "cancel",
                Some(ConfirmFocus::Confirm) => "confirm",
                Some(ConfirmFocus::Nothing) => "nothing",
                None => "none",
            }
        );
        let _ = writeln!(
            out,
            "confirm={:?} rename={:?} filter_editing={} toast={:?} shell_env={}",
            self.win
                .confirm
                .as_ref()
                .map(|c| (&c.action, c.commands.clone())),
            self.win.rename,
            self.win.filter_editing,
            self.win.toasts.first().map(|t| t.text.clone()),
            self.shell_env.is_some()
        );
        // each entry's pane and the window holding it now (opening order;
        // a moved tab takes its panes' entries along)
        let windows = self.windows_in_order();
        for a in &self.attention {
            let window = windows
                .iter()
                .position(|w| w.tabs.iter().any(|t| t.pane(a.pane).is_some()));
            let _ = writeln!(
                out,
                "attention id={} pane={} kind={:?} agent={:?} read={} quiet={} branch={:?} title={:?} detail={:?} window={window:?}",
                a.id,
                a.pane,
                a.kind,
                a.agent.map(|g| g.name()),
                a.read,
                a.quiet,
                a.branch,
                a.title,
                a.detail
            );
        }
        drop(windows);
        if self.win.context_menu.open {
            let labels: Vec<&str> = self
                .win
                .context_menu
                .items
                .iter()
                .map(|i| i.label.as_ref())
                .collect();
            let menu = &self.win.context_menu;
            let children = |i: usize| -> Vec<&str> {
                menu.items
                    .get(i)
                    .map(|i| i.children.iter().map(|c| c.label.as_ref()).collect())
                    .unwrap_or_default()
            };
            let _ = writeln!(
                out,
                "menu_items={labels:?} menu_selected={:?} menu_child={:?} submenu={:?}",
                menu.selected,
                menu.child,
                menu.sub.map(children),
            );
        }
        let _ = writeln!(
            out,
            "groups={:?} group_rename={:?} shown_tabs={:?}",
            self.win
                .groups
                .list
                .iter()
                .map(|g| format!(
                    "{}:{}:{}:{}",
                    g.name,
                    crate::state::TAB_COLORS
                        .get(g.color)
                        .copied()
                        .unwrap_or("?"),
                    if g.collapsed { "collapsed" } else { "open" },
                    self.group_tabs_of(g.id).len()
                ))
                .collect::<Vec<_>>(),
            self.win.groups.rename.as_ref().map(|(_, s)| s),
            self.visible_tabs(),
        );
        let _ = writeln!(
            out,
            "rail query={:?} focused={} panes={} folded={} rows={:?}",
            self.win.rail.query,
            self.win.rail.focused,
            self.win.rail.panes,
            self.win.rail.folded,
            self.win.rail_dump
        );
        // what the strip drew last frame: each tab's shown title, status
        // (whose), ⌘ number and the detailed style's lines
        let _ = writeln!(
            out,
            "strip style={:?} h={} hints={} hint_hold={} hint_spoiled={} tabs={:?}",
            self.config.tab_style,
            tabbar::bar_h(),
            self.win.hints_drawn,
            self.win.hint_hold.is_some(),
            self.win.hint_spoiled,
            self.win.strip_dump
        );
    }

    /// Each tab and its panes.
    fn dump_tabs(&mut self, out: &mut String) {
        for (i, tab) in self.win.tabs.iter().enumerate() {
            let _ = writeln!(
                out,
                "tab {i} title={:?} osc_title={:?} panes={} active_pane={} zoomed={:?} activity={} color={:?} sync={} custom_title={:?} running={} progress={} agent={} agent_state={} worktree={}",
                tab.display_title(),
                tab.title,
                tab.panes.len(),
                tab.active_pane,
                tab.zoomed,
                tab.activity,
                tab.color,
                tab.sync_inputs,
                tab.custom_title,
                tab.panes.iter().any(PaneState::running),
                crate::progress::dump(crate::progress::of_panes(
                    &tab.panes,
                    self.config.show_progress
                )),
                Self::tab_agent(tab).map_or("-".into(), |a| a.agent.name().replace(' ', "_")),
                Self::tab_agent(tab).map_or("-", |a| a.state.key()),
                Self::tab_worktree(tab).map_or("-", |w| w.name.as_str()),
            );
            let _ = writeln!(out, "  layout={:?}", tab.root);
            let _ = writeln!(
                out,
                "  tab_marks pinned={} group={:?} picked={}",
                tab.pinned,
                tab.group
                    .and_then(|g| self.win.groups.get(g))
                    .map(|g| g.name.as_str()),
                tab.picked
            );
            // the active tab's laid-out panes and dividers (logical px)
            if i == self.win.active {
                let (lw, lh) = self.logical_size();
                let (rects, handles) = self.pane_rects(lw, lh);
                for r in &rects {
                    let [x, y, w, h] = r.rect;
                    let _ = writeln!(out, "  pane_rect {} x={x} y={y} w={w} h={h}", r.id);
                }
                for d in &handles {
                    let [x, y, w, h] = d.rect;
                    let _ = writeln!(
                        out,
                        "  divider {:?}/{} x={x} y={y} w={w} h={h}",
                        d.path, d.index
                    );
                }
            }
            for p in &tab.panes {
                let cwd = p.session.cwd.lock().unwrap().clone();
                let _ = writeln!(
                    out,
                    "  pane {} cwd={:?} editor={:?} cursor={} view_offset={} selected_block={:?} alt={} selection={} last_exit={:?} vim={:?} git={:?}",
                    p.session.id,
                    cwd,
                    p.editor.buffer,
                    p.editor.cursor,
                    p.view_offset,
                    p.selected_block,
                    p.alt_screen,
                    p.has_selection,
                    p.last_exit,
                    p.editor.vim_mode(),
                    p.git.as_ref().map(|g| g.branch.clone())
                );
                let _ = writeln!(
                    out,
                    "    launch profile={:?} shell={:?} args={:?} program={:?} service={:?}",
                    p.launch.profile,
                    p.launch.shell,
                    p.launch.args,
                    self.pane_program(p),
                    p.session.service_id()
                );
                let _ = writeln!(
                    out,
                    "    activity {:?} title={:?} work_dir={:?}",
                    p.screen_activity,
                    p.title,
                    p.work_dir()
                );
                let _ = writeln!(
                    out,
                    "    progress={}",
                    crate::progress::dump(crate::progress::of_pane(p).map(|r| r.progress))
                );
                let _ = writeln!(
                    out,
                    "    exited={:?} read_only={}",
                    p.exited,
                    p.session.read_only()
                );
                // who has the full-screen program, the shell's size, and the
                // picture shown while that is a phone
                let grid = p.session.size();
                let still = p.still.as_ref().map(|s| (s.size.cols, s.size.rows));
                let _ = writeln!(
                    out,
                    "    owner={} grid={}x{} still={still:?} on_phone={}",
                    p.owner.describe(),
                    grid.cols,
                    grid.rows,
                    p.on_phone(),
                );
                let _ = writeln!(
                    out,
                    "    selected_blocks={:?}\n    composer={} draft_len={} composer_label={:?}",
                    p.selected_blocks(),
                    if p.composer.open { "open" } else { "closed" },
                    p.composer.draft(&p.editor).len(),
                    p.composer.label,
                );
                // the pane's own colour scheme, its scrollbar (thumb and
                // ticks: prompt match failed bookmark), masked secrets
                let _ = writeln!(
                    out,
                    "    pane_theme={:?} launch_theme={:?} scrollbar={} masked={} revealed={}",
                    p.theme.as_ref().map(|(n, _)| n.as_str()),
                    p.launch.theme,
                    crate::views::scrollbar::dump(&p.scrollbar),
                    p.secrets.hits.len(),
                    p.secrets.revealed.len(),
                );
                let _ = writeln!(
                    out,
                    "    grid_cursor={:?} art_cells={} grid_text={:?}",
                    p.drawn_cursor,
                    p.art_cells,
                    // weights, OpenType features, minimum contrast,
                    // bold-is-bright as the last frame drew the grid
                    p.last_grid.map(|g| (
                        g.weights,
                        g.features
                            .iter()
                            .map(|(t, v)| format!("{}={v}", String::from_utf8_lossy(t)))
                            .collect::<Vec<_>>(),
                        g.min_contrast,
                        g.bold_is_bright
                    ))
                );
                // what a phone following the pane's byte stream compares
                let _ = writeln!(
                    out,
                    "    term_digest={}",
                    rift_pty::stream::text_digest(
                        &*p.session.term.lock(),
                        rift_pty::stream::MAX_REPAINT_HISTORY
                    )
                );
                let _ = writeln!(
                    out,
                    "    editor_selection={:?} carets={:?} subshell={:?} filter={:?} correction={:?} sticky={:?} hovered_block={:?} reverse_screen={} row_kinds={}",
                    p.editor.selected_text(),
                    p.editor.extra,
                    p.subshell.as_ref().map(|o| (o.command.as_str(), o.shown)),
                    p.filter,
                    p.correction,
                    p.sticky_hit.map(|(_, b)| b),
                    p.hovered_block,
                    p.session.term.lock().reverse_screen(),
                    // the drawn rows: G grid, H header, _ blank pad
                    p.rows
                        .iter()
                        .map(|r| match r.kind {
                            terminal::RowKind::Grid { .. } => 'G',
                            terminal::RowKind::Header(_) => 'H',
                            terminal::RowKind::Pad => '_',
                            terminal::RowKind::Sep => 'S',
                        })
                        .collect::<String>()
                );
                // every drawn row's slot, top to bottom: kind (G grid, H
                // header, _ pad, S separator), y and height (headers are
                // taller than a line)
                let _ = writeln!(
                    out,
                    "    row_slots=[{}]",
                    p.rows
                        .iter()
                        .map(|r| format!(
                            "{}:{:.1}:{:.1}",
                            match r.kind {
                                terminal::RowKind::Grid { .. } => 'G',
                                terminal::RowKind::Header(_) => 'H',
                                terminal::RowKind::Pad => '_',
                                terminal::RowKind::Sep => 'S',
                            },
                            r.y,
                            r.h
                        ))
                        .collect::<Vec<_>>()
                        .join(" ")
                );
                // the inline block-filter bar's row and the bar's controls
                // drawn this frame (the window's search bar)
                let _ = writeln!(
                    out,
                    "    filter_bar={:?} search_chips={:?}",
                    p.last_filter_bar.map(|r| r.map(|v| v.round() as i32)),
                    self.win
                        .search_chips
                        .iter()
                        .map(|r| r.map(|v| v.round() as i32))
                        .collect::<Vec<_>>()
                );
                // screen geometry for scripted mouse steps: cell size and
                // the y of every grid row (`abs:y`) with the x of its text
                if let Some(g) = p.last_grid {
                    let rows: Vec<String> = p
                        .rows
                        .iter()
                        .filter_map(|r| match r.kind {
                            terminal::RowKind::Grid { abs, content_x } => {
                                Some(format!("{abs}:{:.1}@{content_x:.1}", r.y))
                            }
                            _ => None,
                        })
                        .collect();
                    let _ = writeln!(
                        out,
                        "    geometry cell_w={:.2} line_h={:.2} cols={} rows=[{}]",
                        g.cell_w,
                        g.line_h,
                        g.cols,
                        rows.join(" ")
                    );
                    // where the grid sits (padding) and its size
                    let _ = writeln!(
                        out,
                        "    grid x={:.1} y={:.1} right={:.1} cols={} rows={}",
                        g.x, g.y, g.right, g.cols, g.rows
                    );
                }
                // what each visible block drew (marks, colours, fill widths)
                for line in &p.last_anatomy {
                    let _ = writeln!(out, "    anatomy {line}");
                }
                let blocks = p.session.blocks.lock().unwrap().snapshot();
                for b in blocks {
                    let _ = writeln!(
                        out,
                        "    block {} state={} duration_ms={:?} cmd={:?} exit={:?} collapsed={} bookmarked={} prompt_start={} output_start={:?} end={:?} cwd={:?} cwd_remote={} background={}",
                        b.id,
                        match b.state {
                            rift_core::BlockState::Prompt => "prompt",
                            rift_core::BlockState::Running { .. } => "running",
                            rift_core::BlockState::Done { .. } => "done",
                        },
                        match b.state {
                            rift_core::BlockState::Done { duration, .. } => {
                                Some(duration.as_millis())
                            }
                            _ => None,
                        },
                        b.command,
                        b.exit_code(),
                        b.collapsed,
                        b.bookmarked,
                        b.prompt_start,
                        b.output_start,
                        b.end,
                        b.cwd,
                        b.cwd_remote,
                        b.background
                    );
                }
                // visible rows (what the user sees), for text assertions
                let text = crate::views::terminal::visible_text(&p.session);
                for line in text.lines() {
                    let _ = writeln!(out, "    | {line}");
                }
            }
        }
    }

    /// The clipboard, the tab switcher and the window.
    fn dump_rest(&mut self, out: &mut String) {
        let clip = if self.headless {
            self.headless_clipboard.clone()
        } else {
            self.clipboard
                .as_mut()
                .and_then(|c| c.get_text().ok())
                .unwrap_or_default()
        };
        let _ = writeln!(out, "clipboard={clip:?}");
        // mark mode, and ⌃Tab's switcher (rows in its order) and MRU stamps
        let _ = writeln!(out, "{}", self.mark_dump());
        let switcher = self.tab_switcher_view().map(|(rows, highlight)| {
            let titles: Vec<String> = rows.into_iter().map(|r| r.title).collect();
            (titles, highlight)
        });
        let used: Vec<String> = (0..self.win.tabs.len())
            .map(|i| self.tab_used_ago(i))
            .collect();
        let _ = writeln!(out, "tab_switcher={switcher:?} tab_used={used:?}");
        let _ = writeln!(out, "action_runs={}", self.win.action_runs.len());
        if self.headless {
            let _ = writeln!(out, "clipboard_html={:?}", self.headless_clipboard_html);
        }
        let visible = self.win.window.as_ref().and_then(|w| w.is_visible());
        let _ = writeln!(
            out,
            "headless={} window_visible={visible:?} app_icon={:?} strip={}",
            self.headless,
            self.applied_icon.map(|i| i.name()),
            if self.strip_shown() {
                "shown"
            } else if self.win.bar_revealed {
                "slid_in"
            } else {
                "hidden"
            }
        );
    }
}
