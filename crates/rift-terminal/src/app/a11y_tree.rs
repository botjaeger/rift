//! The accessibility tree of a frame, and the requests assistive technology sends.

use super::*;
use crate::a11y::{
    BlockNode, Control, EditorNode, GroupNode, Overlay, PaneNode, Snapshot, TabNode,
};
use accesskit::Role;

/// A command that ended: its pane, block, command and outcome.
type Finished = (PaneId, u64, String, String);

impl App {
    /// Describe the current UI for screen readers (see `a11y`).
    pub(super) fn a11y_snapshot(&mut self, scale: f64) -> Snapshot {
        let settings_shown = self.win.settings.open && self.win.settings.tab;
        let tabs = self.a11y_tabs(settings_shown);
        let groups = self.a11y_groups();
        // the Settings tab covers the shell tab's panes
        let (panes, finished) = if settings_shown {
            Default::default()
        } else {
            self.a11y_panes()
        };

        // announce the newest completion per pane once
        for (pane, block, command, status) in finished {
            let prev = self.win.a11y_done.insert(pane, block);
            if prev.is_some_and(|b| b < block) {
                // masked like the screen (`mask_secrets`)
                let command = rift_core::secrets::mask(&command);
                self.win.a11y_announcement = Some(format!("{command} {status}"));
            }
        }

        let overlay = self.a11y_overlay();
        let (w, h) = self.logical_size();
        let mut panels = self.a11y_panels();
        let toolbar = self.a11y_toolbar();
        if !toolbar.is_empty() {
            panels.insert(
                0,
                crate::a11y::PanelNode {
                    label: "Toolbar".into(),
                    rect: None,
                    text: None,
                    controls: toolbar,
                    focused: false,
                    editable: false,
                    status: None,
                },
            );
        }
        Snapshot {
            size: (w, h),
            scale,
            tabs,
            groups,
            panes,
            overlay,
            announcement: self.win.a11y_announcement.clone(),
            panels,
            rail: self.rail_a11y(),
        }
    }

    /// Where the last frame drew the first target `pred` accepts.
    fn hit_rect(&self, pred: impl Fn(&ClickTarget) -> bool) -> Option<[f32; 4]> {
        self.win
            .hits
            .iter()
            .find(|h| pred(&h.target))
            .map(|h| h.rect)
    }

    fn a11y_tabs(&self, settings_shown: bool) -> Vec<TabNode> {
        let n = self.win.tabs.len();
        let titles = self.tab_titles();
        self.win
            .tabs
            .iter()
            .enumerate()
            .map(|(i, t)| TabNode {
                // a screen reader hears the title as shown, the tab's status
                // (whose, on a split tab), its agent and the progress
                title: format!(
                    "{}{}{}{}",
                    titles.get(i).cloned().unwrap_or_else(|| t.display_title()),
                    self.tab_status(t)
                        .map(|s| {
                            let whose = if s.own || t.panes.len() < 2 {
                                ""
                            } else {
                                " in another pane"
                            };
                            format!(", {}{whose}", s.status.words().to_lowercase())
                        })
                        .unwrap_or_default(),
                    Self::tab_agent(t)
                        .map(|a| format!(", {}", a.agent.name()))
                        .unwrap_or_default(),
                    crate::progress::a11y_suffix(crate::progress::of_panes(
                        &t.panes,
                        self.config.show_progress
                    ))
                ),
                selected: i == self.win.active && !settings_shown,
                rect: self.hit_rect(|c| *c == ClickTarget::TabSelect(i)),
                group: t
                    .group
                    .and_then(|g| self.win.groups.list.iter().position(|x| x.id == g)),
                pinned: t.pinned,
                read_only: t.panes.iter().any(|p| p.session.read_only()),
                filtered: self.rail_filters_out(i),
            })
            .chain(self.win.settings.tab.then(|| TabNode {
                title: "Settings".into(),
                selected: settings_shown,
                rect: self.hit_rect(|c| *c == ClickTarget::TabSelect(n)),
                group: None,
                pinned: false,
                read_only: false,
                filtered: self.rail_filters_out(n),
            }))
            .collect()
    }

    fn a11y_groups(&self) -> Vec<GroupNode> {
        self.win
            .groups
            .list
            .iter()
            .map(|g| GroupNode {
                label: format!(
                    "{} group, {} tabs{}",
                    g.name,
                    self.group_tabs_of(g.id).len(),
                    if g.collapsed { ", collapsed" } else { "" }
                ),
                expanded: !g.collapsed,
                rect: self.hit_rect(|c| *c == ClickTarget::GroupHeader(g.id)),
            })
            .collect()
    }

    /// The active tab's panes with their blocks, and the commands that ended.
    fn a11y_panes(&self) -> (Vec<PaneNode>, Vec<Finished>) {
        let mut panes = Vec::new();
        let mut finished = Vec::new();
        if let Some(tab) = self.win.tabs.get(self.win.active) {
            for p in &tab.panes {
                let id = p.session.id;
                let visible = tab.zoomed.is_none_or(|z| z == id);
                if !visible {
                    continue;
                }
                let active = id == tab.active_pane;
                // no directory reported yet: the pane's own title, else the
                // tab's, never an empty "Pane "
                // (the lock is released first: display_title takes it again)
                let reported = p.session.cwd.lock().unwrap().clone();
                let cwd = reported
                    .filter(|c| !c.is_empty())
                    .or_else(|| Some(p.program_title().to_string()).filter(|t| !t.is_empty()))
                    .unwrap_or_else(|| tab.display_title());
                let running = p.session.foreground_job_name();
                let snapshot = p.session.blocks.lock().unwrap().snapshot();
                let mut blocks = Vec::new();
                for b in &snapshot {
                    let mut status = match b.state {
                        rift_core::BlockState::Prompt => continue,
                        rift_core::BlockState::Running { .. } => "running".to_string(),
                        rift_core::BlockState::Done { exit, duration } => format!(
                            "{}, {:.1}s",
                            match exit {
                                Some(0) => "succeeded".to_string(),
                                Some(c) => format!("failed with exit code {c}"),
                                None => "finished".to_string(),
                            },
                            duration.as_secs_f32()
                        ),
                    };
                    if b.collapsed {
                        status.push_str(", output collapsed");
                    }
                    if b.restored {
                        status.push_str(", restored from the last session");
                    }
                    if matches!(b.state, rift_core::BlockState::Done { .. }) {
                        finished.push((id, b.id, b.command.clone(), status.clone()));
                    }
                    blocks.push(BlockNode {
                        id: b.id,
                        command: rift_core::secrets::mask_owned(b.command.clone()),
                        // the tail only (the tree keeps its last
                        // `OUTPUT_LIMIT` chars): a whole 20 MB output read
                        // per update stalled the window for seconds
                        output: b
                            .output_range()
                            .and_then(|_| terminal::block_output_tail(&p.session, b.id))
                            // lines left out before it: marked as the
                            // tree marks its own cut
                            .map(|(text, dropped)| {
                                if dropped > 0 {
                                    format!("…{text}")
                                } else {
                                    text
                                }
                            })
                            .map(rift_core::secrets::mask_owned)
                            .unwrap_or_default(),
                        selected: p.selected_blocks().contains(&b.id),
                        rect: self.hit_rect(|c| *c == ClickTarget::Block(id, b.id)),
                        status,
                    });
                }
                let screen = p
                    .rows
                    .iter()
                    .filter_map(|r| match r.kind {
                        terminal::RowKind::Grid { abs, .. } => terminal::shown_read_text(p, abs),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                // what the screen shows: secrets masked (`mask_secrets`)
                let screen = rift_core::secrets::mask_owned(screen);
                let editor = (active && self.win.editor_active).then(|| EditorNode {
                    label: if p.composer.open {
                        format!("Compose for {}", p.composer.label)
                    } else {
                        "Command".into()
                    },
                    value: p.editor.buffer.clone(),
                    rect: self.hit_rect(|c| *c == ClickTarget::Editor(id)),
                });
                // the "Time on this tab" chip, and its card's Reset button
                // while the card is open
                let mut chip_controls = Vec::new();
                for (rect, _, _) in self
                    .win
                    .info_chips
                    .iter()
                    .filter(|(_, pane, _)| *pane == id)
                {
                    let text = tab
                        .elapsed(self.config.elapsed_counts, Instant::now())
                        .map(|e| {
                            format!(
                                "{}, {}",
                                crate::views::prompt_chips::elapsed_text(e.time),
                                if e.counting { "counting" } else { "paused" }
                            )
                        })
                        .unwrap_or_default();
                    chip_controls.push(Control {
                        label: format!("Time on this tab, {text}"),
                        role: Role::Label,
                        toggled: None,
                        selected: false,
                        rect: Some(*rect),
                        disabled: false,
                    });
                    if let Some(button) = self
                        .win
                        .tip_shown
                        .as_ref()
                        .filter(|t| t.action.is_some() && t.rect == *rect)
                        .and_then(|_| self.win.tip_drawn.as_ref()?.action)
                    {
                        chip_controls.push(Control {
                            label: "Reset time on this tab".into(),
                            role: Role::Button,
                            toggled: None,
                            selected: false,
                            rect: Some(button),
                            disabled: false,
                        });
                    }
                }
                let mut label = format!("Pane {cwd}");
                if let Some(job) = running.filter(|_| !self.win.editor_active || !active) {
                    label.push_str(&format!(", running {job}"));
                }
                if p.on_phone() {
                    label.push_str(", in use on your phone");
                }
                // title bar buttons, and the welcome rows of a fresh pane
                let welcome = welcome_entries(&self.keymap);
                let controls = self
                    .win
                    .hits
                    .iter()
                    .filter_map(|h| {
                        let label = match h.target {
                            ClickTarget::PaneSplit(p) if p == id => "Split pane right".into(),
                            ClickTarget::PaneMenu(p) if p == id => "Pane menu".into(),
                            ClickTarget::PaneClose(p) if p == id => "Close pane".into(),
                            ClickTarget::GhostKey(p) if p == id => format!(
                                "Accept suggestion key: {}",
                                crate::views::editor::accept_key_text(&self.config)
                            ),
                            ClickTarget::GhostIgnore(p) if p == id => {
                                "Ignore this suggestion".into()
                            }
                            // the minimized sticky command header's tab
                            ClickTarget::StickyRestore(p) if p == id => {
                                "Show sticky command header".into()
                            }
                            ClickTarget::Subshell(p, part) if p == id => match part {
                                crate::views::subshell::Part::Enable => {
                                    "Use Rift's blocks and editor in this subshell".into()
                                }
                                crate::views::subshell::Part::Never => {
                                    "Don't ask again for this command".into()
                                }
                                crate::views::subshell::Part::Dismiss => {
                                    "Dismiss the subshell offer".into()
                                }
                            },
                            ClickTarget::Exited(p, part) if p == id => match part {
                                crate::views::exited::Part::Restart => {
                                    let code = tab.pane(p).and_then(|x| x.exited).unwrap_or(0);
                                    crate::views::exited::restart_label(code).into()
                                }
                                crate::views::exited::Part::Close => "Close pane".into(),
                            },
                            ClickTarget::Welcome(i) if active => {
                                let e = welcome.get(i as usize)?;
                                format!(
                                    "{}, {}",
                                    e.title,
                                    rift_core::keybindings::caps_label(&e.keys)
                                )
                            }
                            _ => return None,
                        };
                        Some(Control {
                            label,
                            role: Role::Button,
                            toggled: None,
                            selected: false,
                            rect: Some(h.rect),
                            disabled: false,
                        })
                    })
                    .chain(chip_controls)
                    .collect();
                panes.push(PaneNode {
                    id,
                    label,
                    active,
                    rect: self.hit_rect(|c| *c == ClickTarget::PaneFocus(id)),
                    blocks,
                    screen,
                    editor,
                    controls,
                });
            }
        }
        (panes, finished)
    }

    /// The dialog, menu or bar on top, as one node.
    fn a11y_overlay(&self) -> Option<Overlay> {
        if let Some(c) = &self.win.confirm {
            self.a11y_confirm(c)
        } else if let Some(ed) = &self.win.prompt_editor {
            let name = |c: &rift_core::PromptChip| c.label().to_string();
            Some(crate::views::arranger::a11y_overlay(
                ed,
                &self.win.prompt_editor_layout,
                "Edit prompt",
                "Prompt",
                &["the prompt"],
                &name,
            ))
        } else if let Some(ed) = &self.win.toolbar_editor {
            let name = |i: &rift_core::ToolbarItem| i.label().to_string();
            Some(crate::views::arranger::a11y_overlay(
                ed,
                &self.win.toolbar_editor_layout,
                "Edit toolbar",
                "Toolbar",
                &["the left side", "the right side"],
                &name,
            ))
        } else if self.ai_dialog_shown() {
            self.a11y_ai_dialog()
        } else if let Some(menu) = &self.win.chip_menu {
            let results = menu.results();
            let controls = self
                .win
                .chip_menu_rows
                .iter()
                .filter_map(|(r, i)| {
                    Some(Control {
                        label: results.get(*i)?.label.clone(),
                        role: Role::ListItem,
                        toggled: None,
                        selected: *i == menu.selected,
                        rect: Some(*r),
                        disabled: false,
                    })
                })
                .collect();
            Some(Overlay::Dialog {
                label: menu.kind.title().into(),
                input: Some(("Search".into(), menu.query.clone())),
                status: Some(crate::views::palette::counted(results.len(), "result")),
                controls,
                rect: Some(self.win.chip_menu_card),
            })
        } else if let Some(switcher) = self.tab_switcher_a11y() {
            Some(switcher)
        } else if self.win.compare.open {
            // the comparison as one readable status string, the close button
            Some(Overlay::Dialog {
                label: "Compare outputs".into(),
                input: None,
                status: Some(self.win.compare.a11y_status()),
                controls: vec![Control {
                    label: "Close".into(),
                    role: Role::Button,
                    toggled: None,
                    selected: false,
                    rect: Some(self.win.compare_hits.close),
                    disabled: false,
                }],
                rect: Some(self.win.compare_hits.card),
            })
        } else if self.win.whats_new.open {
            self.a11y_whats_new()
        } else if self.win.notifications.open {
            self.a11y_notifications()
        } else if self.win.ai_panel.open {
            Some(self.a11y_ai_panel())
        } else if self.win.context_menu.open {
            Some(Overlay::Menu {
                label: if self.accept_key_menu_open() {
                    "Accept suggestion key"
                } else {
                    "Actions"
                }
                .into(),
                items: self
                    .win
                    .context_menu_hits
                    .iter()
                    .filter_map(|h| {
                        let menu = &self.win.context_menu;
                        let item = menu.item(h.item, h.child)?;
                        // the colour row itself: its swatches are listed
                        (item.enabled && !item.swatches).then(|| Control {
                            label: if item.children.is_empty() {
                                item.label.to_string()
                            } else {
                                format!("{}, submenu", item.label)
                            },
                            role: if item.radio.is_some() {
                                Role::MenuItemRadio
                            } else {
                                Role::MenuItem
                            },
                            toggled: item.radio,
                            selected: menu.selected == Some(h.item) && menu.child == h.child,
                            rect: Some(h.rect),
                            disabled: false,
                        })
                    })
                    .collect(),
            })
        } else if self.win.palette.open
            && self.win.palette.mode == crate::views::palette::PaletteMode::SavePath
        {
            // the save dialog: its title, the field, and the line under it
            // (a missing folder is said, as it is drawn)
            let (title, _) = self.win.palette.dialog.clone().unwrap_or_default();
            let (message, _) =
                crate::views::palette::save_message(&self.win.palette, &self.win.palette_results);
            Some(Overlay::Dialog {
                label: if title.is_empty() {
                    "Save to a file".into()
                } else {
                    title
                },
                input: Some((
                    crate::views::palette::placeholder(self.win.palette.mode)
                        .trim_end_matches('…')
                        .into(),
                    self.win.palette.query.clone(),
                )),
                status: message,
                controls: Vec::new(),
                rect: None,
            })
        } else if self.win.palette.open {
            self.a11y_palette()
        } else if self.win.settings.open {
            self.a11y_settings()
        } else if self.win.history.open {
            self.a11y_history()
        } else if self.win.search.open {
            self.a11y_find()
        } else {
            None
        }
    }

    fn a11y_confirm(&self, c: &ConfirmClose) -> Option<Overlay> {
        let config_errors = self.win.viewer.edit.as_ref().map_or(0, |e| e.errors());
        let (title, description) = match &c.action {
            ConfirmAction::ConfigUnsaved(_) => (
                "Save changes to config.toml?".to_string(),
                format!(
                    "Your edits in the config.toml pane are not saved. {}",
                    config_errors_note(config_errors)
                )
                .trim()
                .to_string(),
            ),
            ConfirmAction::Close(scope) if self.quits(*scope) => {
                (quit_title(*scope).to_string(), {
                    let mut d = close_description(c.commands.len(), &self.connected_phones());
                    if !c.commands.is_empty() {
                        d.push_str(&format!(" Running: {}", c.commands.join(", ")));
                    }
                    d
                })
            }
            ConfirmAction::Close(scope) => (
                close_text(*scope, false).0.to_string(),
                format!("Running: {}", c.commands.join(", ")),
            ),
            ConfirmAction::Paste { .. } => (
                "Paste and run?".to_string(),
                format!(
                    "{} lines would run: {}",
                    c.commands.len(),
                    c.commands.join("; ")
                ),
            ),
            ConfirmAction::LargePaste { text, .. } => (
                "Paste a large amount of text?".to_string(),
                large_paste_description(text),
            ),
            ConfirmAction::LaunchLink { .. } => (
                "Open this layout from a link?".to_string(),
                format!("Its panes run: {}", c.commands.join("; ")),
            ),
            ConfirmAction::InstallRemote(p) => (
                "Install shell integration?".to_string(),
                format!("On {}, writes {}", p.host, c.commands.join("; ")),
            ),
            ConfirmAction::Revert { hunk, paths, .. } => (
                revert_text(paths.len(), hunk.is_some()).0,
                format!(
                    "You cannot undo this. Staged changes stay. {}",
                    c.commands.join("; ")
                ),
            ),
            ConfirmAction::Update(plan) => (
                format!("Update to Rift v{}?", plan.manifest.version),
                format!("{} {}", plan.description, plan.note)
                    .trim()
                    .to_string(),
            ),
            ConfirmAction::RevokeDevice { name, .. } => (
                format!("Revoke {name}?"),
                "It disconnects now and cannot reconnect without pairing again.".into(),
            ),
            ConfirmAction::AllowOperate { name, .. } => {
                (format!("Let {name} run commands?"), ALLOW_OPERATE.into())
            }
            ConfirmAction::DeleteProfile {
                name,
                detected,
                default,
                ..
            } => {
                let (title, description, note) = delete_profile_text(name, *detected, *default);
                (title, format!("{description} {note}"))
            }
            ConfirmAction::RemoveAiAccount(a) => remove_account_text(a),
            ConfirmAction::Restart(_) => (
                "Restart this pane?".to_string(),
                format!("Running: {}", c.commands.join(", ")),
            ),
            ConfirmAction::RestartHelper => (
                "Restart Rift Helper?".to_string(),
                format!(
                    "Every shell ends and starts again. Running: {}",
                    c.commands.join(", ")
                ),
            ),
            ConfirmAction::ClosePinned(_) => (
                "Close this pinned tab?".to_string(),
                "This tab is pinned. Unpin it to close it without asking.".into(),
            ),
            ConfirmAction::RunCode { .. } => (
                "Run this code block?".to_string(),
                format!("Runs in the terminal pane: {}", c.commands.join("; ")),
            ),
            ConfirmAction::Overwrite { .. } => (
                "Replace the file?".to_string(),
                format!(
                    "A file with this name already exists: {}",
                    c.commands.join("")
                ),
            ),
        };
        let label = match &c.action {
            ConfirmAction::Close(scope) => close_text(*scope, self.quits(*scope)).1,
            ConfirmAction::Paste { .. } | ConfirmAction::LargePaste { .. } => "Paste",
            ConfirmAction::InstallRemote(_) => "Install",
            ConfirmAction::LaunchLink { .. } => "Open and Run",
            ConfirmAction::Revert { hunk, paths, .. } => revert_text(paths.len(), hunk.is_some()).1,
            ConfirmAction::Update(plan) if plan.open_page => "Open Download Page",
            ConfirmAction::Update(_) => "Update",
            ConfirmAction::RevokeDevice { .. } => "Revoke",
            ConfirmAction::AllowOperate { .. } => "Allow",
            ConfirmAction::DeleteProfile { .. } => "Delete",
            ConfirmAction::RemoveAiAccount(_) => "Remove",
            ConfirmAction::Restart(_) | ConfirmAction::RestartHelper => "Restart",
            ConfirmAction::ClosePinned(_) => "Close Tab",
            ConfirmAction::Overwrite { .. } => "Replace",
            ConfirmAction::RunCode { .. } => "Run",
            ConfirmAction::ConfigUnsaved(_) if config_errors > 0 => "Save, unavailable",
            ConfirmAction::ConfigUnsaved(_) => "Save",
        };
        let cancel = match &c.action {
            ConfirmAction::Update(_) => "Later",
            _ => "Cancel",
        };
        let button = |l: &str, r: [f32; 4], selected: bool| Control {
            label: l.into(),
            role: Role::Button,
            toggled: None,
            selected,
            rect: Some(r),
            disabled: false,
        };
        let mut buttons = vec![
            button(
                cancel,
                self.win.confirm_rects[0],
                c.focus == ConfirmFocus::Cancel,
            ),
            button(
                label,
                self.win.confirm_rects[1],
                c.focus == ConfirmFocus::Confirm,
            ),
        ];
        if matches!(c.action, ConfirmAction::ConfigUnsaved(_)) {
            buttons.push(button("Discard", self.win.confirm_rects[2], false));
        }
        Some(Overlay::Alert {
            title,
            description,
            buttons,
        })
    }

    fn a11y_whats_new(&self) -> Option<Overlay> {
        // the notes as one readable status string; the body is not focusable
        let mut notes = Vec::new();
        for r in &self.releases {
            notes.push(format!("Version {} {}", r.version, r.date));
            if !r.summary.is_empty() {
                notes.push(r.summary.clone());
            }
            for s in &r.sections {
                notes.push(s.title.clone());
                for i in &s.items {
                    notes.push(format!("{}: {}", i.title, i.text));
                }
            }
        }
        let button = |l: &str, r: [f32; 4]| Control {
            label: l.into(),
            role: Role::Button,
            toggled: None,
            selected: false,
            rect: Some(r),
            disabled: false,
        };
        Some(Overlay::Dialog {
            label: "What's new".into(),
            input: None,
            status: Some(notes.join(". ")),
            controls: vec![
                button("Close", self.win.whats_new_hits.close),
                button("Got it", self.win.whats_new_hits.done),
            ],
            rect: Some(self.win.whats_new_hits.card),
        })
    }

    fn a11y_notifications(&self) -> Option<Overlay> {
        let h = &self.win.notifications_hits;
        let entries = self.notification_entries();
        let shown = self.filtered_notifications();
        let highlighted = self
            .win
            .notifications
            .selected
            .and_then(|s| shown.get(s))
            .map(|e| e.id);
        let button = |l: String, r: [f32; 4], selected: bool| Control {
            label: l,
            role: Role::Button,
            toggled: None,
            selected,
            rect: Some(r),
            disabled: false,
        };
        let mut controls = vec![button("Close".into(), h.close, false)];
        if h.mark_read[2] > 0.0 {
            controls.push(button("Mark All as Read".into(), h.mark_read, false));
        }
        for (r, f) in &h.chips {
            let n = entries.iter().filter(|e| f.matches(e)).count();
            controls.push(Control {
                toggled: Some(*f == self.win.notifications.filter),
                ..button(format!("{} ({n})", f.label()), *r, false)
            });
        }
        for (r, id) in &h.rows {
            if let Some(e) = entries.iter().find(|e| e.id == *id) {
                let mut l = e
                    .agent
                    .map(|a| format!("{}: ", a.name()))
                    .unwrap_or_default();
                l.push_str(&e.title);
                if !e.detail.is_empty() {
                    l.push_str(&format!(", {}", e.detail));
                }
                if let Some(b) = &e.branch {
                    l.push_str(&format!(", on {b}"));
                }
                l.push_str(&format!(
                    ", {}",
                    crate::views::notifications::relative_time(e.age_secs)
                ));
                if e.unread {
                    l.push_str(", unread");
                }
                controls.push(button(l, *r, highlighted == Some(*id)));
            }
        }
        Some(Overlay::Dialog {
            label: "Notifications".into(),
            input: None,
            status: entries.is_empty().then(|| "No notifications".to_string()),
            controls,
            rect: Some(h.card),
        })
    }

    fn a11y_palette(&self) -> Option<Overlay> {
        Some(Overlay::Dialog {
            label: match self.win.palette.mode {
                crate::views::palette::PaletteMode::TabMemory => "Tabs by memory",
                _ => "Command palette",
            }
            .into(),
            input: Some((
                crate::views::palette::placeholder(self.win.palette.mode)
                    .trim_end_matches('…')
                    .into(),
                self.win.palette.query.clone(),
            )),
            // still listing (other windows, kept shells): said, as drawn
            status: Some(if self.win.palette.loading {
                format!(
                    "Searching…, {} so far",
                    crate::views::palette::counted(self.win.palette_results.len(), "match")
                )
            } else {
                crate::views::palette::counted(self.win.palette_results.len(), "result")
            }),
            // the mode chips, then the rows
            controls: self
                .win
                .hits
                .iter()
                .filter_map(|h| match h.target {
                    ClickTarget::PaletteMode(i) => {
                        let (mode, label, _) = crate::views::palette::MODES.get(i as usize)?;
                        Some(Control {
                            label: label.to_string(),
                            role: Role::RadioButton,
                            toggled: None,
                            selected: *mode == self.win.palette.mode,
                            rect: Some(h.rect),
                            disabled: false,
                        })
                    }
                    _ => None,
                })
                .chain(self.win.palette_row_hits.iter().filter_map(|(r, i)| {
                    let m = self.win.palette_results.get(*i)?;
                    let mut label = m.item.title.clone();
                    if !m.item.shortcut.is_empty() {
                        label.push_str(&format!(", {}", m.item.shortcut.join(" ")));
                    }
                    if self.win.palette.mode == crate::views::palette::PaletteMode::TabMemory {
                        let n = crate::views::tab_memory::numbers(&self.win.palette, &m.item);
                        label.push_str(&n.spoken());
                    }
                    Some(Control {
                        label,
                        role: Role::ListBoxOption,
                        toggled: None,
                        selected: *i == self.win.palette.selected,
                        rect: Some(*r),
                        disabled: false,
                    })
                }))
                .collect(),
            rect: None,
        })
    }

    fn a11y_settings(&self) -> Option<Overlay> {
        // switches read their state from the config; an unset right
        // Option key shows the value it follows
        let mut shown = self.config.clone();
        shown.right_option_as_meta = Some(shown.right_option_meta());
        let values = toml::Value::try_from(&shown).ok();
        let current = crate::views::settings::Page::ALL
            .iter()
            .position(|p| *p == self.win.settings.page);
        let controls = self
            .win
            .hits
            .iter()
            .filter_map(|h| {
                let (role, toggled, selected) = match &h.target {
                    ClickTarget::SettingsNav(i) => (Role::Tab, None, current == Some(*i as usize)),
                    ClickTarget::SettingsToggle(id) => (
                        Role::Switch,
                        // dotted ids name nested tables (notifications.toasts)
                        id.split('.')
                            .try_fold(values.as_ref(), |v, key| Some(v?.get(key)))
                            .flatten()
                            .and_then(|v| v.as_bool()),
                        false,
                    ),
                    ClickTarget::SettingsSegment(..)
                    | ClickTarget::SettingsTheme(_)
                    | ClickTarget::SettingsThemeFilter(_) => (Role::RadioButton, None, false),
                    // read-only rows (Shell path); unnamed Noop hits
                    // (the page body) find no name below and drop out
                    ClickTarget::SettingsNoop => (Role::Label, None, false),
                    // the name says which rows show and how to scroll
                    ClickTarget::RemoteHistoryList => (Role::Label, None, false),
                    ClickTarget::SettingsOption(i) => (
                        Role::ListBoxOption,
                        None,
                        self.win
                            .settings
                            .dropdown
                            .as_ref()
                            .is_some_and(|d| d.current == Some(*i)),
                    ),
                    ClickTarget::SettingsSlider(_) => (Role::Slider, None, false),
                    ClickTarget::SettingsClose
                    | ClickTarget::SettingsStep(..)
                    | ClickTarget::SettingsCycle(_)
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
                    | ClickTarget::SettingsEditPrompt
                    | ClickTarget::SettingsEditToolbar
                    | ClickTarget::SettingsKeybind(_)
                    | ClickTarget::SettingsKeybindReset(_)
                    | ClickTarget::SettingsKeybindResetAll
                    | ClickTarget::SettingsReloadConfig
                    | ClickTarget::RemotePair
                    | ClickTarget::RemoteCopyLink
                    | ClickTarget::RemoteInstallTunnel
                    | ClickTarget::RemoteRelayRetry
                    | ClickTarget::RemoteRelaySettings
                    | ClickTarget::RemoteHistory
                    | ClickTarget::RemotePairCancel
                    | ClickTarget::SettingsOpenThemes
                    | ClickTarget::RemoteRevoke(_) => (Role::Button, None, false),
                    ClickTarget::RemoteViewOnly => (
                        Role::CheckBox,
                        Some(self.win.settings.remote.view_only),
                        false,
                    ),
                    // the name carries the URL (or "editing: …")
                    ClickTarget::RemoteRelay | ClickTarget::SettingsText(_) => {
                        (Role::TextInput, None, false)
                    }
                    // a profile's row opens its form (its name says how
                    // to move it)
                    ClickTarget::ProfileRow(i) => (
                        Role::Button,
                        None,
                        self.win.settings.profile_open == Some(*i),
                    ),
                    ClickTarget::Profile(..)
                    | ClickTarget::ProfileAdd
                    | ClickTarget::AiAccountRow(_)
                    | ClickTarget::AiAccount(..)
                    | ClickTarget::AiAccountAdd
                    | ClickTarget::Collection(..) => (Role::Button, None, false),
                    ClickTarget::RemotePermission(id, view) => (
                        Role::RadioButton,
                        None,
                        self.win
                            .settings
                            .remote
                            .devices
                            .iter()
                            .any(|d| d.id == *id && d.view_only == *view),
                    ),
                    _ => return None,
                };
                let label = self
                    .win
                    .settings_names
                    .iter()
                    .find(|(r, _)| *r == h.rect)
                    .map(|(_, n)| n.clone())?;
                Some(Control {
                    label,
                    role,
                    toggled,
                    selected,
                    rect: Some(h.rect),
                    disabled: false,
                })
            })
            .collect();
        Some(Overlay::Dialog {
            label: format!("Settings, {}", self.win.settings.page.label()),
            input: Some(("Search settings".into(), self.win.settings.query.clone())),
            status: None,
            controls,
            rect: None,
        })
    }

    fn a11y_history(&self) -> Option<Overlay> {
        let hp = &self.win.history;
        let controls = self
            .win
            .hits
            .iter()
            .filter_map(|h| {
                let (label, role, selected) = match h.target {
                    ClickTarget::HistoryRow(i) => {
                        let (command, exit, context) =
                            if hp.scope == crate::views::history::Scope::Results {
                                let f = hp.found.get(i)?;
                                (
                                    &f.command,
                                    f.exit,
                                    format!(", {}", crate::views::history::found_context(f)),
                                )
                            } else {
                                let e = &hp.entries[*hp.results.get(i)?];
                                (&e.command, e.exit, String::new())
                            };
                        let status = match exit {
                            Some(0) => "succeeded",
                            Some(_) => "failed",
                            None => "status unknown",
                        };
                        (
                            format!("{}, {status}{context}", rift_core::secrets::mask(command)),
                            Role::ListBoxOption,
                            i == hp.selected,
                        )
                    }
                    ClickTarget::HistoryScope(s) => {
                        (s.label().to_string(), Role::RadioButton, s == hp.scope)
                    }
                    ClickTarget::HistoryClose => ("Close history".to_string(), Role::Button, false),
                    _ => return None,
                };
                Some(Control {
                    label,
                    role,
                    toggled: None,
                    selected,
                    rect: Some(h.rect),
                    disabled: false,
                })
            })
            .collect();
        Some(Overlay::Dialog {
            label: format!("Command history, {}", hp.scope.label()),
            input: Some(("Search history".into(), hp.query.clone())),
            status: Some(format!("{} of {}", hp.results.len(), hp.entries.len())),
            controls,
            rect: None,
        })
    }

    fn a11y_find(&self) -> Option<Overlay> {
        // the filter being edited, and the lines it keeps (the counter)
        let editing = self
            .win
            .tabs
            .get(self.win.active)
            .and_then(|tab| tab.active())
            .filter(|_| self.win.filter_editing)
            .and_then(|pane| {
                let f = pane.filter.editing()?.clone();
                let shown = terminal::filter_hidden(&pane.session, Some(&pane.filter))
                    .counts
                    .iter()
                    .find(|c| c.0 == f.block)
                    .map(|c| c.1);
                Some((f, shown))
            });
        let (label, input, status) = if let Some((f, shown)) = &editing {
            (
                "Filter block output".to_string(),
                ("Filter output lines".into(), f.query.clone()),
                // what the bar shows: its counter, or the no-match row
                match (&f.error, shown) {
                    (Some(e), _) => {
                        format!("Invalid regular expression, the last valid filter stays: {e}")
                    }
                    (None, Some(0)) if !f.query.is_empty() => {
                        format!("No output lines match \"{}\". Escape clears", f.query)
                    }
                    (None, _) => match f.counter(*shown) {
                        c if c.is_empty() => "Enter keeps filter, Escape clears".into(),
                        c => format!("{c}. Enter keeps filter, Escape clears"),
                    },
                },
            )
        } else {
            (
                match &self.win.search.scope {
                    Some((_, cmd)) => format!("Find in block: {cmd}"),
                    None => "Find".to_string(),
                },
                ("Find in terminal".into(), self.win.search.query.clone()),
                match (&self.win.search.error, self.win.search.position()) {
                    // as the bar says it, under the query
                    (Some(e), _) => search::error_message(e),
                    (None, None) => "No matches".into(),
                    (None, Some((n, total))) => format!("Match {n} of {total}"),
                },
            )
        };
        // the bar's chips, at the rects the last frame drew: find's Aa
        // and .* (and the "in block" chip), or the filter's Aa .* ! ±N
        let chip = |(label, on): (String, Option<bool>), rect: &[f32; 4]| Control {
            label,
            role: Role::Button,
            toggled: on,
            selected: false,
            rect: Some(*rect),
            disabled: false,
        };
        let toggles: Vec<Control> = if let Some((f, _)) = &editing {
            [
                ("Match case".to_string(), Some(f.case)),
                ("Regular expression".to_string(), Some(f.regex)),
                ("Invert match".to_string(), Some(f.invert)),
                (format!("Context lines: {}", f.context), Some(f.context > 0)),
            ]
            .into_iter()
            .zip(&self.win.search_chips)
            .map(|(c, r)| chip(c, r))
            .collect()
        } else {
            let s = &self.win.search;
            let mut chips = vec![
                ("Match case".to_string(), Some(s.case_sensitive)),
                ("Regular expression".to_string(), Some(s.regex)),
            ];
            if s.scope.is_some() {
                chips.push(("Search the whole pane".to_string(), None));
            }
            let nav = ["Previous match", "Next match", "Close find"].map(|l| (l.to_string(), None));
            chips
                .into_iter()
                .zip(&self.win.search_chips)
                .chain(nav.into_iter().zip(&self.win.search_nav))
                .map(|(c, r)| chip(c, r))
                .collect()
        };
        Some(Overlay::Find {
            label,
            input,
            status,
            toggles,
        })
    }

    /// The tab strip's buttons (the toolbar, +, the update and phone chips),
    /// named as their tooltips name them.
    fn a11y_toolbar(&self) -> Vec<Control> {
        self.win
            .hits
            .iter()
            .filter(|h| {
                matches!(
                    h.target,
                    ClickTarget::TabNew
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
                )
            })
            .filter_map(|h| {
                let (label, keys) = self.tip_for(&h.target)?;
                let toggled = self.panel_button_on(&h.target);
                Some(crate::a11y::Control {
                    label: match keys {
                        Some(k) => format!("{label}, {k}"),
                        None => label,
                    },
                    role: Role::Button,
                    toggled,
                    selected: false,
                    rect: Some(h.rect),
                    disabled: h.target == ClickTarget::ReviewUnavailable,
                })
            })
            .collect()
    }

    /// Explorer rows, review files/hunks and the viewer as a11y regions,
    /// built from the last frame's click targets.
    fn a11y_panels(&self) -> Vec<crate::a11y::PanelNode> {
        use crate::a11y::{Control, PanelNode};
        use accesskit::Role;
        let control = |label: String, role: Role, selected: bool, rect: [f32; 4]| Control {
            label,
            role,
            toggled: None,
            selected,
            rect: Some(rect),
            disabled: false,
        };
        let mut out = Vec::new();
        let (ex_rect, rv_rect) = self.panel_rects();
        if ex_rect[2] > 0.0 {
            let controls = self
                .win
                .explorer_hits
                .iter()
                .map(|(r, hit)| match hit {
                    ExplorerHit::Row(i) => {
                        let row = &self.win.explorer.rows[*i];
                        if row.more {
                            return control(
                                row.name.clone(),
                                Role::Button,
                                self.win.explorer.selected.as_ref() == Some(&row.path),
                                *r,
                            );
                        }
                        let kind = if !row.is_dir {
                            "file"
                        } else if self.win.explorer.expanded.contains(&row.path) {
                            "folder, expanded"
                        } else {
                            "folder, collapsed"
                        };
                        control(
                            format!("{}, {kind}", row.name),
                            Role::TreeItem,
                            self.win.explorer.selected.as_ref() == Some(&row.path),
                            *r,
                        )
                    }
                    // the error state's Retry is the only Refresh shown then
                    ExplorerHit::Refresh => control(
                        if self.win.explorer.root_error().is_some() {
                            "Retry".into()
                        } else {
                            "Refresh".into()
                        },
                        Role::Button,
                        false,
                        *r,
                    ),
                    ExplorerHit::Collapse => {
                        control("Collapse all".into(), Role::Button, false, *r)
                    }
                    ExplorerHit::Close => control("Close Files".into(), Role::Button, false, *r),
                })
                .collect();
            // unreadable or cut folders: their notices are read out too
            let notices: Vec<&str> = self.win.explorer.notices().collect();
            out.push(PanelNode {
                label: "Files".into(),
                rect: Some(ex_rect),
                text: (!notices.is_empty()).then(|| notices.join("\n")),
                controls,
                focused: self.win.explorer.focused,
                editable: false,
                status: None,
            });
        }
        if rv_rect[2] > 0.0 {
            let hunk_label = |id: &Option<rift_core::review::HunkId>| {
                id.map(|h| {
                    format!(
                        " lines {}–{}",
                        h.new_start,
                        h.new_start + h.new_lines.saturating_sub(1)
                    )
                })
                .unwrap_or_default()
            };
            // hunk actions show on a hovered line; the tree lists them all
            let latent = self
                .win
                .review
                .latent
                .iter()
                .filter(|(_, l)| !self.win.review_hits.iter().any(|(_, h)| h == l));
            let controls = self
                .win
                .review_hits
                .iter()
                .chain(latent)
                .map(|(r, hit)| {
                    let label = match hit {
                        // the not-a-repository / failed state's Retry
                        // sits under the header, beside its ↻
                        ReviewHit::Refresh
                            if r[1] > rv_rect[1] + crate::views::review_panel::HEADER_H =>
                        {
                            "Retry".to_string()
                        }
                        ReviewHit::Refresh => "Refresh".to_string(),
                        ReviewHit::Close => "Close Changes".to_string(),
                        ReviewHit::ToggleSection(true) => "Staged changes".into(),
                        ReviewHit::ToggleSection(false) => "Unstaged changes".into(),
                        ReviewHit::ToggleFile(staged, p) => format!(
                            "{p}, {}, {}",
                            if *staged { "staged" } else { "unstaged" },
                            if self.win.review.expanded.contains(&(*staged, p.clone())) {
                                "expanded"
                            } else {
                                "collapsed"
                            }
                        ),
                        ReviewHit::Reveal(_, p, _) => format!("Show unmodified lines of {p}"),
                        ReviewHit::Open(p) => format!("Open {p}"),
                        ReviewHit::Stage(p, h) => format!("Stage {p}{}", hunk_label(h)),
                        ReviewHit::Unstage(p, h) => format!("Unstage {p}{}", hunk_label(h)),
                        ReviewHit::Revert(p, h) => format!("Revert {p}{}", hunk_label(h)),
                        ReviewHit::Menu(p) => format!("More actions for {p}"),
                        ReviewHit::StageAll => "Stage All".into(),
                        ReviewHit::UnstageAll => "Unstage All".into(),
                        ReviewHit::RevertAll => "Discard All Changes…".into(),
                        ReviewHit::SectionMenu => "More actions for changes".into(),
                        ReviewHit::Maximize if self.win.review.maximized => "Restore".into(),
                        ReviewHit::Maximize => "Maximize".into(),
                        ReviewHit::Copy(_, p, h) => format!("Copy {p}{}", hunk_label(&Some(*h))),
                        ReviewHit::Jump(_, p) => format!("Show {p}"),
                        ReviewHit::Base => {
                            match self.win.review.model().and_then(|m| m.base.as_ref()) {
                                Some(b) => format!("Compare against: {}", b.name),
                                None => "Compare against: Uncommitted".into(),
                            }
                        }
                        ReviewHit::CommitField => match self.win.review.commit_msg.as_str() {
                            "" => "Commit message".into(),
                            msg => format!("Commit message: {msg}"),
                        },
                        ReviewHit::Commit => "Commit staged changes".into(),
                        ReviewHit::Push => "Push".into(),
                        ReviewHit::Send(_, p, h) => {
                            format!("Send {p}{} to an agent", hunk_label(h))
                        }
                    };
                    control(label, Role::Button, false, *r)
                })
                .collect();
            out.push(PanelNode {
                label: "Changes".into(),
                rect: Some(rv_rect),
                text: None,
                controls,
                focused: false,
                editable: false,
                status: None,
            });
        }
        if let Some(path) = &self.win.viewer.path {
            let mut text = self
                .win
                .viewer
                .error
                .clone()
                .unwrap_or_else(|| self.win.viewer.lines.join("\n"));
            if text.len() > 20_000 {
                let cut = (0..=20_000)
                    .rev()
                    .find(|&i| text.is_char_boundary(i))
                    .unwrap_or(0);
                text.truncate(cut);
                text.push('…');
            }
            let edit = self.win.viewer.edit.as_ref();
            let controls = self
                .win
                .viewer_hits
                .iter()
                .map(|(r, hit)| match hit {
                    ViewerHit::Close => control("Close viewer".into(), Role::Button, false, *r),
                    ViewerHit::Menu => control("Viewer menu".into(), Role::Button, false, *r),
                    ViewerHit::Copy => control("Copy contents".into(), Role::Button, false, *r),
                    // named as its button reads: the error state's or the
                    // toolbar's
                    ViewerHit::OpenExternal => control(
                        if self.win.viewer.error.is_some() {
                            "Open in external editor".into()
                        } else {
                            "Open in editor".into()
                        },
                        Role::Button,
                        false,
                        *r,
                    ),
                    ViewerHit::Mode(m) => control(
                        if *m {
                            self.win.viewer.rendered_label()
                        } else {
                            "Raw"
                        }
                        .into(),
                        Role::RadioButton,
                        self.win.viewer.rendered == *m,
                        *r,
                    ),
                    // "Run sh block…": the language tells the buttons apart,
                    // and a second block of one language is "Run sh block 2…"
                    ViewerHit::RunCode(i) => {
                        fn lang_of(b: Option<&rift_core::markdown::Block>) -> &str {
                            match b {
                                Some(rift_core::markdown::Block::Code { lang, .. }) => lang,
                                _ => "code",
                            }
                        }
                        let lang = lang_of(self.win.viewer.markdown.get(*i));
                        let nth = 1 + self.win.viewer.markdown
                            [..(*i).min(self.win.viewer.markdown.len())]
                            .iter()
                            .filter(|b| {
                                matches!(b, rift_core::markdown::Block::Code { .. })
                                    && lang_of(Some(b)) == lang
                            })
                            .count();
                        let label = if nth > 1 {
                            format!("Run {lang} block {nth}…")
                        } else {
                            format!("Run {lang} block…")
                        };
                        control(label, Role::Button, false, *r)
                    }
                    ViewerHit::Save => {
                        let errors = edit.map_or(0, |e| e.errors());
                        let label = if errors > 0 {
                            format!("Save & Reload, unavailable: {}", config_errors_note(errors))
                        } else {
                            "Save & Reload".into()
                        };
                        control(label, Role::Button, false, *r)
                    }
                    ViewerHit::Dismiss => control("Revert".into(), Role::Button, false, *r),
                    ViewerHit::Reload => control("Reload".into(), Role::Button, false, *r),
                    ViewerHit::KeepMine => control("Keep mine".into(), Role::Button, false, *r),
                    ViewerHit::Status => {
                        control("Go to the next problem".into(), Role::Button, false, *r)
                    }
                    ViewerHit::Lint(line) => {
                        let messages: Vec<&str> = edit
                            .iter()
                            .flat_map(|e| &e.diagnostics)
                            .filter(|d| d.line == *line)
                            .map(|d| d.message.as_str())
                            .collect();
                        let label = format!("Line {}: {}", line + 1, messages.join("; "));
                        control(label, Role::Button, false, *r)
                    }
                })
                .collect();
            let (label, text) = match edit {
                // the text being edited, whole (the editor's own value)
                Some(e) => (
                    format!("Editor, {}", path.display()),
                    e.buffer.buffer.clone(),
                ),
                None => (format!("File viewer, {}", path.display()), text),
            };
            let status = edit
                .map(|e| {
                    let mut s = e.summary().unwrap_or_else(|| "No problems".into());
                    if e.conflict {
                        s = format!("config.toml changed outside this pane. {s}");
                    }
                    s
                })
                .or_else(|| self.win.viewer.read_only.clone());
            out.push(PanelNode {
                label,
                rect: Some(self.win.viewer_rect),
                text: Some(text),
                controls,
                // it takes the keys while open
                focused: true,
                editable: edit.is_some(),
                status,
            });
        }
        // the tab bar's remote chip (a phone is connected)
        if let Some(label) = self.remote_chip()
            && let Some(h) = self
                .win
                .hits
                .iter()
                .find(|h| h.target == ClickTarget::RemoteChip)
        {
            out.push(PanelNode {
                label: "Remote access".into(),
                rect: Some(h.rect),
                text: None,
                controls: vec![control(
                    format!("{label}, connected: {}", self.remote_clients_text()),
                    Role::Button,
                    false,
                    h.rect,
                )],
                focused: false,
                editable: false,
                status: None,
            });
        }
        // the tab bar's "Update Rift" chip
        if let Some(version) = self.update_chip()
            && let Some(h) = self
                .win
                .hits
                .iter()
                .find(|h| h.target == ClickTarget::UpdateChip)
        {
            out.push(PanelNode {
                label: "Update available".into(),
                rect: Some(h.rect),
                text: None,
                controls: vec![control(
                    format!("Update Rift, v{version} available"),
                    Role::Button,
                    false,
                    h.rect,
                )],
                focused: false,
                editable: false,
                status: None,
            });
        }
        // status toasts: the message, its button and ✕
        for h in &self.win.toast_hits {
            let Some(t) = self.win.toasts.iter().find(|t| t.id == h.id) else {
                continue;
            };
            let mut controls = Vec::new();
            if let (Some(r), Some(a)) = (h.action, t.action) {
                controls.push(control(a.label().into(), Role::Button, false, r));
            }
            if let Some(r) = h.close {
                controls.push(control(
                    format!("Dismiss: {}", t.text),
                    Role::Button,
                    false,
                    r,
                ));
            }
            out.push(PanelNode {
                label: match t.kind {
                    crate::views::confirm::ToastKind::Error => "Error".into(),
                    _ => "Status".into(),
                },
                rect: Some(h.rect),
                text: Some(t.text.clone()),
                controls,
                focused: false,
                editable: false,
                status: None,
            });
        }
        // notification cards (inbox entries, Rift's own notices): the card
        // acts on a click, ✕ dismisses
        for h in &self.win.note_toast_hits {
            let title = self
                .win
                .app_notes
                .iter()
                .find(|n| n.id == h.id)
                .map(|n| n.title.clone())
                .or_else(|| {
                    self.attention
                        .iter()
                        .find(|a| a.id == h.id)
                        // the card's own title (`set_card_text`)
                        .map(|a| a.card.as_ref().map_or(&a.title, |c| &c.0).clone())
                })
                .unwrap_or_default();
            out.push(PanelNode {
                label: "Notification".into(),
                rect: Some(h.rect),
                text: None,
                controls: vec![
                    control(title.clone(), Role::Button, false, h.rect),
                    control(format!("Dismiss: {title}"), Role::Button, false, h.close),
                ],
                focused: false,
                editable: false,
                status: None,
            });
        }
        out
    }

    /// Push the accessibility tree when a screen reader is attached and
    /// something changed.
    pub(super) fn update_a11y(&mut self, window: &Window) {
        let Some(mut adapter) = self.win.a11y.take() else {
            return;
        };
        adapter.update_if_active(|| {
            let snapshot = self.a11y_snapshot(window.scale_factor());
            let built = crate::a11y::build(&snapshot);
            self.win.a11y_targets = built.targets;
            if built.fingerprint == self.win.a11y_fingerprint {
                // unchanged: keep focus, send no nodes
                return accesskit::TreeUpdate {
                    nodes: Vec::new(),
                    tree: None,
                    tree_id: accesskit::TreeId::ROOT,
                    focus: built.update.focus,
                };
            }
            self.win.a11y_fingerprint = built.fingerprint;
            built.update
        });
        self.win.a11y = Some(adapter);
    }

    /// Script `a11y`: send `action` to the node labelled `label`, through
    /// the same handler an assistive technology's request reaches.
    /// The centre (logical px) of the control the accessibility tree
    /// labels `label`, an actionable one first (`click_on`).
    pub(super) fn script_a11y_center(
        &mut self,
        label: &str,
        window: &Window,
    ) -> Option<(f32, f32)> {
        let snapshot = self.a11y_snapshot(window.scale_factor());
        let built = crate::a11y::build(&snapshot);
        let (_, node) = built
            .update
            .nodes
            .iter()
            // the script's label is trimmed: so is the node's (an empty
            // field reads "Commit message: ")
            .filter(|(_, n)| n.label().map(str::trim) == Some(label) && n.bounds().is_some())
            .max_by_key(|(id, _)| built.targets.contains_key(id))?;
        let b = node.bounds()?;
        Some((((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32))
    }

    pub(super) fn script_a11y_action(
        &mut self,
        action: accesskit::Action,
        label: &str,
        event_loop: &ActiveEventLoop,
    ) {
        let Some(window) = self.win.window.clone() else {
            return;
        };
        let snapshot = self.a11y_snapshot(window.scale_factor());
        let built = crate::a11y::build(&snapshot);
        let labelled = |n: &accesskit::Node| n.label().map(str::trim) == Some(label.trim());
        // an actionable node first, else any node with the label
        let Some(target) = built
            .update
            .nodes
            .iter()
            .filter(|(_, n)| labelled(n))
            .map(|(id, _)| *id)
            .max_by_key(|id| built.targets.contains_key(id))
        else {
            log::warn!("script: a11y: no node labelled {label:?}");
            return;
        };
        self.win.a11y_targets = built.targets;
        log::info!("script: a11y {action:?} on {label:?}");
        self.on_access_event(
            accesskit_winit::WindowEvent::ActionRequested(accesskit::ActionRequest {
                action,
                target_tree: accesskit::TreeId::ROOT,
                target_node: target,
                data: None,
            }),
            event_loop,
        );
    }

    pub(super) fn on_access_event(
        &mut self,
        event: accesskit_winit::WindowEvent,
        event_loop: &ActiveEventLoop,
    ) {
        use accesskit_winit::WindowEvent as A;
        let Some(window) = self.win.window.clone() else {
            return;
        };
        match event {
            A::InitialTreeRequested => {
                log::info!("accessibility: screen reader attached");
                // the next update must carry the full tree
                self.win.a11y_fingerprint.clear();
                self.update_a11y(&window);
            }
            A::ActionRequested(req) => {
                let Some(r) = self.win.a11y_targets.get(&req.target_node).copied() else {
                    return;
                };
                // a Settings slider's step (VoiceOver's swipe up / down)
                if let Some(dir) = crate::a11y::slider_step(req.action) {
                    let (cx, cy) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
                    let id = self.win.hits.iter().find_map(|h| match h.target {
                        ClickTarget::SettingsSlider(id) if h.contains(cx, cy) => Some(id),
                        _ => None,
                    });
                    if let Some(id) = id {
                        self.step_slider(id, dir);
                        window.request_redraw();
                    }
                    return;
                }
                if !crate::a11y::activates(req.action) {
                    return;
                }
                // act exactly like a pointer click on the node
                let saved = self.win.mouse;
                self.win.mouse = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
                self.on_left(ElementState::Pressed, event_loop, &window);
                self.on_left(ElementState::Released, event_loop, &window);
                self.win.mouse = saved;
                window.request_redraw();
            }
            A::AccessibilityDeactivated => self.win.a11y_fingerprint.clear(),
        }
    }
}
