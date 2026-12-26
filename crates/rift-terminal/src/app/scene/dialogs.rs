//! What floats over everything: toasts, modal dialogs, the arrangers, a
//! dragged pane.

use super::*;

impl App {
    /// Layer 6: status toasts, each in its pane right above the command line; a
    /// pane out of view (another tab, the Settings tab) sends it to the corner.
    pub(super) fn draw_toasts(&mut self, f: &FrameCtx) {
        let &FrameCtx {
            w,
            h,
            ref theme,
            input_top,
            toast_active,
            ref toast_panes,
            ..
        } = f;
        let Some(engine) = self.text.as_mut() else {
            return;
        };
        let scene = &mut self.win.scene;
        self.win.toast_hits.clear();
        use crate::views::confirm::{ToastView, toasts};
        let shown_panes = toast_panes;
        // the viewer at the window's right edge: its status bar stays clear
        let vr = self.win.viewer_rect;
        let toast_lift = if vr[2] > 0.0 && vr[0] + vr[2] >= w - 1.0 {
            self.win.viewer.status_bar_h()
        } else {
            0.0
        };
        let mut groups: Vec<(Option<PaneId>, Vec<&Toast>)> = Vec::new();
        for t in &self.win.toasts {
            // its pane out of view (or none): the pane you are in; the
            // corner only while no pane shows (the Settings tab)
            let shown = |p: &PaneId| shown_panes.iter().any(|(id, ..)| id == p);
            let at = t.pane.filter(shown).or(toast_active.filter(shown));
            match groups.iter_mut().find(|(a, _)| *a == at) {
                Some((_, list)) => list.push(t),
                None => groups.push((at, vec![t])),
            }
        }
        for (at, list) in groups {
            let (right, bottom, max_w) =
                match at.and_then(|p| shown_panes.iter().find(|(id, ..)| *id == p)) {
                    // in the command line's chip row (right of the
                    // folder chip), clear of the output above it; no
                    // room under the grid (a full-screen program, raw
                    // input): the pane's bottom corner
                    Some((_, r, Some(g))) if !input_top && *g + 50.0 <= r[1] + r[3] => {
                        (r[0] + r[2] - 14.0, g + 47.0, r[2] - 124.0)
                    }
                    Some((_, r, _)) => (r[0] + r[2] - 14.0, r[1] + r[3] - 12.0, r[2] - 28.0),
                    // (above the config.toml pane's status bar)
                    None => (w - 16.0, h - 16.0 - toast_lift, (w - 32.0).min(560.0)),
                };
            // one line: a multi-line message (a parse error) runs on
            let lines: Vec<String> = list
                .iter()
                .map(|t| t.text.split_whitespace().collect::<Vec<_>>().join(" "))
                .collect();
            let views: Vec<ToastView> = list
                .iter()
                .zip(&lines)
                .map(|(t, line)| ToastView {
                    id: t.id,
                    kind: t.kind,
                    text: line,
                    action: t.action.map(ToastAction::label),
                    sticky: t.ttl().is_none(),
                })
                .collect();
            let hits = toasts(scene.layer(6), engine, theme, &views, right, bottom, max_w);
            self.win.toast_hits.extend(hits);
        }
    }

    /// What's New (layer 6, under a confirm dialog) and the block comparison.
    pub(super) fn draw_modals(&mut self, f: &FrameCtx, out: &mut FrameOut) {
        let &FrameCtx {
            w,
            h,
            ref theme,
            compare_area,
            ..
        } = f;
        let &mut FrameOut {
            ref mut hits,
            ref mut focus_hits,
            ..
        } = out;
        let Some(engine) = self.text.as_mut() else {
            return;
        };
        let scene = &mut self.win.scene;

        // What's New sits under a confirm dialog (both modal, layer 6)
        if self.win.whats_new.open {
            hits.clear();
            focus_hits.clear();
            self.win.whats_new_hits = crate::views::whats_new::render(
                scene.layer(6),
                engine,
                theme,
                &mut self.win.whats_new,
                &self.releases,
                w,
                h,
            );
        }
        // the block comparison: a pane over the panes' area (spec: Compare
        // outputs), under the palette, toasts and a confirm dialog; it
        // holds the pointer as a modal does
        if self.win.compare.open {
            hits.clear();
            focus_hits.clear();
            self.win.compare_hits = crate::views::compare::render(
                scene.layer(3),
                engine,
                theme,
                &mut self.win.compare,
                compare_area.0,
                compare_area.1,
            );
        }
    }

    /// Layer 6: Settings › AI limits' dialog (modal).
    pub(super) fn draw_ai_dialog(&mut self, f: &FrameCtx, out: &mut FrameOut) {
        self.win.ai_dialog_hits = Default::default();
        if !self.ai_dialog_shown() || f.confirm.is_some() {
            return;
        }
        let Some(view) = self.ai_dialog_view() else {
            return;
        };
        let Some(engine) = self.text.as_mut() else {
            return;
        };
        let Some(d) = self.win.ai_dialog.as_mut() else {
            return;
        };
        out.hits.clear();
        self.win.ai_dialog_hits = crate::views::ai_dialog::render(
            self.win.scene.layer(6),
            engine,
            &f.theme,
            &view,
            d.focus,
            &mut d.scroll,
            [f.w, f.h],
            self.win.mouse,
            f.blink,
        );
    }

    /// Layer 6: the close, quit and other confirm dialogs (modal: every click is
    /// theirs).
    pub(super) fn draw_confirm(&mut self, f: &FrameCtx, out: &mut FrameOut) {
        let &FrameCtx {
            w,
            h,
            scale,
            ref theme,
            ref confirm,
            ref phones,
            quits,
            config_errors,
            ref config_note,
            ..
        } = f;
        let &mut FrameOut { ref mut hits, .. } = out;
        let Some(engine) = self.text.as_mut() else {
            return;
        };
        let scene = &mut self.win.scene;

        if let Some((action, commands, focus_cancel)) = confirm {
            hits.clear();
            use crate::views::confirm::Dialog;
            let update_title;
            let dialog = match action {
                ConfirmAction::Close(scope) => {
                    let quit = quits;
                    let (title, label) = match scope {
                        _ if quit => (quit_title(*scope), "Quit"),
                        CloseScope::Pane(_) => ("Close pane?", "Close pane"),
                        CloseScope::Tab(_) => ("Close tab?", "Close tab"),
                        CloseScope::OtherTabs(_) => ("Close other tabs?", "Close tabs"),
                        CloseScope::Group(_) => ("Close group?", "Close group"),
                        CloseScope::Window | CloseScope::App => ("Close window?", "Close window"),
                    };
                    Dialog {
                        title,
                        description: close_description(
                            commands.len(),
                            if quit { phones } else { &[] },
                        ),
                        note: if quit {
                            "Every tab and shell ends; Rift starts fresh next time. This cannot be undone."
                        } else {
                            "This cannot be undone. Cancel to keep the session open."
                        },
                        lines: commands,
                        empty_line: "<running shell process>",
                        confirm_label: label,
                        cancel_label: "Cancel",
                        destructive: true,
                        processes: true,
                        focus_cancel: *focus_cancel,
                        extra_label: None,
                        confirm_disabled: false,
                    }
                }
                ConfirmAction::Paste { .. } => {
                    let count = commands.len();
                    Dialog {
                        title: "Paste and run?",
                        description: format!(
                            "{count} line{} will be sent to this program as typed input.",
                            if count == 1 { "" } else { "s" }
                        ),
                        note: "The program has not enabled bracketed paste, so each newline presses Enter.",
                        lines: commands,
                        empty_line: "<blank line>",
                        confirm_label: "Paste",
                        cancel_label: "Cancel",
                        destructive: false,
                        processes: false,
                        focus_cancel: *focus_cancel,
                        extra_label: None,
                        confirm_disabled: false,
                    }
                }
                ConfirmAction::LargePaste { text, .. } => Dialog {
                    title: "Paste a large amount of text?",
                    description: large_paste_description(text),
                    note: "Its first lines are below. large_paste_warning sets the size that asks.",
                    lines: commands,
                    empty_line: "<blank line>",
                    confirm_label: "Paste",
                    cancel_label: "Cancel",
                    destructive: false,
                    processes: false,
                    focus_cancel: *focus_cancel,
                    extra_label: None,
                    confirm_disabled: false,
                },
                ConfirmAction::LaunchLink { .. } => Dialog {
                    title: "Open this layout from a link?",
                    description: "A rift:// link opens it, and its panes run:".into(),
                    note: "Links come from web pages and other apps: open only a layout you expect.",
                    lines: commands,
                    empty_line: "",
                    confirm_label: "Open and run",
                    cancel_label: "Cancel",
                    destructive: false,
                    processes: false,
                    focus_cancel: *focus_cancel,
                    extra_label: None,
                    confirm_disabled: false,
                },
                ConfirmAction::InstallRemote(p) => Dialog {
                    title: "Install shell integration?",
                    description: format!("Runs an installer over ssh on {} that writes:", p.host),
                    note: "Hooks load only in Rift (LC_TERMINAL). Remove the files to undo.",
                    lines: commands,
                    empty_line: "",
                    confirm_label: "Install",
                    cancel_label: "Cancel",
                    destructive: false,
                    processes: false,
                    focus_cancel: *focus_cancel,
                    extra_label: None,
                    confirm_disabled: false,
                },
                ConfirmAction::Revert { hunk, paths, .. } => Dialog {
                    title: if hunk.is_some() {
                        "Revert this change?"
                    } else if paths.len() > 1 {
                        "Discard all changes?"
                    } else {
                        "Revert file?"
                    },
                    description: "Unstaged changes will be discarded:".into(),
                    note: if paths.len() > 1 {
                        "This cannot be undone. New files are deleted; staged changes are kept."
                    } else {
                        "This cannot be undone. Staged changes are kept."
                    },
                    lines: commands,
                    empty_line: "",
                    confirm_label: if paths.len() > 1 {
                        "Discard all"
                    } else {
                        "Revert"
                    },
                    cancel_label: "Cancel",
                    destructive: true,
                    processes: false,
                    focus_cancel: *focus_cancel,
                    extra_label: None,
                    confirm_disabled: false,
                },
                ConfirmAction::RevokeDevice { name, .. } => {
                    update_title = format!("Revoke {name}?");
                    Dialog {
                        title: &update_title,
                        description:
                            "It disconnects now and cannot reconnect without pairing again.".into(),
                        note: "",
                        lines: commands,
                        empty_line: "",
                        confirm_label: "Revoke",
                        cancel_label: "Cancel",
                        destructive: true,
                        processes: false,
                        focus_cancel: *focus_cancel,
                        extra_label: None,
                        confirm_disabled: false,
                    }
                }
                ConfirmAction::RemoveAiAccount(a) => {
                    let (title, description) = remove_account_text(a);
                    update_title = title;
                    Dialog {
                        title: &update_title,
                        description,
                        note: "",
                        lines: commands,
                        empty_line: "",
                        confirm_label: "Remove",
                        cancel_label: "Cancel",
                        destructive: true,
                        processes: false,
                        focus_cancel: *focus_cancel,
                        extra_label: None,
                        confirm_disabled: false,
                    }
                }
                ConfirmAction::Restart(_) => Dialog {
                    title: "Restart pane?",
                    description: "What runs in it ends, and its program starts again:".into(),
                    note: "This cannot be undone. Cancel to keep it running.",
                    lines: commands,
                    empty_line: "<running shell process>",
                    confirm_label: "Restart",
                    cancel_label: "Cancel",
                    destructive: true,
                    processes: true,
                    focus_cancel: *focus_cancel,
                    extra_label: None,
                    confirm_disabled: false,
                },
                ConfirmAction::RestartHelper => Dialog {
                    title: "Restart Rift Helper?",
                    description: format!(
                        "Every shell ends and starts again in its folder, so it gets Full \
                         Disk Access.{}",
                        if commands.is_empty() { "" } else { " Running:" }
                    ),
                    note: "This cannot be undone. Cancel to keep them running.",
                    lines: commands,
                    empty_line: "<no command running>",
                    confirm_label: "Restart",
                    cancel_label: "Cancel",
                    destructive: true,
                    processes: true,
                    focus_cancel: *focus_cancel,
                    extra_label: None,
                    confirm_disabled: false,
                },
                ConfirmAction::ClosePinned(_) => Dialog {
                    title: "Close pinned tab?",
                    description: "This tab is pinned. Unpin it to close it without asking.".into(),
                    note: "",
                    lines: commands,
                    empty_line: "",
                    confirm_label: "Close tab",
                    cancel_label: "Cancel",
                    destructive: true,
                    processes: false,
                    focus_cancel: *focus_cancel,
                    extra_label: None,
                    confirm_disabled: false,
                },
                ConfirmAction::RunCode { .. } => Dialog {
                    title: "Run this code block?",
                    description: "It runs in the terminal pane as if you typed it:".into(),
                    note: "Check what it does first. Cancel to leave it unrun.",
                    lines: commands,
                    empty_line: "",
                    confirm_label: "Run",
                    cancel_label: "Cancel",
                    destructive: false,
                    processes: false,
                    focus_cancel: *focus_cancel,
                    extra_label: None,
                    confirm_disabled: false,
                },
                ConfirmAction::Overwrite { .. } => Dialog {
                    title: "Replace the file?",
                    description: "A file with this name already exists:".into(),
                    note: "Replacing it overwrites its contents.",
                    lines: commands,
                    empty_line: "",
                    confirm_label: "Replace",
                    cancel_label: "Cancel",
                    destructive: true,
                    processes: false,
                    focus_cancel: *focus_cancel,
                    extra_label: None,
                    confirm_disabled: false,
                },
                ConfirmAction::DeleteProfile {
                    name,
                    detected,
                    default,
                    ..
                } => {
                    let (title, description, note) = delete_profile_text(name, *detected, *default);
                    update_title = title;
                    Dialog {
                        title: &update_title,
                        description,
                        note,
                        lines: commands,
                        empty_line: "",
                        confirm_label: "Delete",
                        cancel_label: "Cancel",
                        destructive: true,
                        processes: false,
                        focus_cancel: *focus_cancel,
                        extra_label: None,
                        confirm_disabled: false,
                    }
                }
                ConfirmAction::AllowOperate { name, .. } => {
                    update_title = format!("Let {name} run commands?");
                    Dialog {
                        title: &update_title,
                        description: ALLOW_OPERATE.into(),
                        note: "",
                        lines: commands,
                        empty_line: "",
                        confirm_label: "Allow",
                        cancel_label: "Cancel",
                        destructive: false,
                        processes: false,
                        focus_cancel: *focus_cancel,
                        extra_label: None,
                        confirm_disabled: false,
                    }
                }
                ConfirmAction::ConfigUnsaved(_) => Dialog {
                    title: "Save changes to config.toml?",
                    description: "Your edits in the config.toml pane are not saved.".into(),
                    note: if config_errors > 0 {
                        config_note
                    } else {
                        "Discard drops them; Cancel keeps editing."
                    },
                    lines: commands,
                    empty_line: "",
                    confirm_label: "Save",
                    cancel_label: "Cancel",
                    destructive: false,
                    processes: false,
                    focus_cancel: *focus_cancel,
                    extra_label: Some("Discard"),
                    confirm_disabled: config_errors > 0,
                },
                ConfirmAction::Update(plan) => {
                    update_title = format!("Update to Rift v{}?", plan.manifest.version);
                    Dialog {
                        title: &update_title,
                        description: plan.description.clone(),
                        note: &plan.note,
                        lines: commands,
                        empty_line: "",
                        confirm_label: if plan.open_page {
                            "Open download page"
                        } else {
                            "Update"
                        },
                        cancel_label: "Later",
                        destructive: false,
                        processes: false,
                        focus_cancel: *focus_cancel,
                        extra_label: None,
                        confirm_disabled: false,
                    }
                }
            };
            self.win.confirm_rects =
                crate::views::confirm::render(scene.layer(6), engine, theme, &dialog, w, h, scale);
        }
    }

    /// Layer 6: Edit prompt and Edit toolbar.
    pub(super) fn draw_arrangers(&mut self, f: &FrameCtx, out: &mut FrameOut) {
        let &FrameCtx {
            w, h, ref theme, ..
        } = f;
        let &mut FrameOut {
            ref mut hits,
            ref mut focus_hits,
            ..
        } = out;
        let Some(engine) = self.text.as_mut() else {
            return;
        };
        let scene = &mut self.win.scene;
        // Edit prompt and Edit toolbar are modal like the dialogs above:
        // nothing under them keeps a hit (hover repaints, tooltips, the hand)
        if self.win.prompt_editor.is_some() || self.win.toolbar_editor.is_some() {
            hits.clear();
            focus_hits.clear();
        }
        // the item being dragged in either goes over the dialog (layer 7)
        let mut dragged = rift_renderer::Layer::default();
        self.win.prompt_editor_layout = match &self.win.prompt_editor {
            Some(ed) => crate::views::prompt_editor::render(
                scene.layer(6),
                &mut dragged,
                engine,
                theme,
                ed,
                [w, h],
                self.win.mouse,
            ),
            None => Default::default(),
        };
        self.win.toolbar_editor_layout = match &self.win.toolbar_editor {
            Some(ed) => crate::views::toolbar_editor::render(
                scene.layer(6),
                &mut dragged,
                engine,
                theme,
                ed,
                [w, h],
                self.win.mouse,
            ),
            None => Default::default(),
        };
        let l7 = scene.layer(7);
        l7.quads.extend(dragged.quads);
        l7.texts.extend(dragged.texts);
    }

    /// The pane being dragged: its drop zone and its title under the pointer.
    pub(super) fn draw_pane_drag(&mut self, f: &FrameCtx, out: &mut FrameOut) {
        let &FrameCtx {
            w,
            h,
            ref theme,
            ref pane_rects,
            ref viewer_label,
            rail_w,
            ..
        } = f;
        let &mut FrameOut { ref mut hits, .. } = out;
        let Some(engine) = self.text.as_mut() else {
            return;
        };
        let scene = &mut self.win.scene;
        let tabs = &self.win.tabs;
        // pane drag: the drop zone under the pointer (the half of a pane, a
        // tab, or the empty strip for a new tab)
        if let Some(d) = self.win.pane_drag.as_ref().filter(|d| d.live) {
            // the pane being moved fades in place
            if let Some(src) = pane_rects.iter().find(|p| p.id == d.pane) {
                scene.layer(5).rect(
                    [src.rect[0], src.rect[1]],
                    [src.rect[2], src.rect[3]],
                    theme.bg.with_alpha(0.6),
                    0.0,
                );
            }
            let zone = d.target.and_then(|target| match target {
                PaneDrop::Pane(id, edge) => pane_rects
                    .iter()
                    .find(|p| p.id == id)
                    .map(|p| (edge.zone(p.rect), edge.label())),
                PaneDrop::Swap(id) => pane_rects
                    .iter()
                    .find(|p| p.id == id)
                    .map(|p| (p.rect, "Swap")),
                PaneDrop::Tab(j) => hits
                    .iter()
                    .find(|h| h.target == ClickTarget::TabSelect(j))
                    .map(|h| (h.rect, "")),
                PaneDrop::NewTab if rail_w > 0.0 => Some((
                    [0.0, tabbar::bar_h(), rail_w, h - tabbar::bar_h()],
                    "New tab",
                )),
                // a tab-sized slot where the new tab will appear
                PaneDrop::NewTab => hits
                    .iter()
                    .find(|h| h.target == ClickTarget::TabNew)
                    .map(|h| ([h.rect[0], 0.0, 160.0, tabbar::bar_h()], "")),
            });
            let layer = scene.layer(5);
            if let Some((zone, label)) = zone {
                crate::views::pane_header::drop_zone(layer, engine, theme, zone, label);
            }
            // a chip with the pane's title follows the pointer
            let title = if d.pane == VIEWER_PANE {
                viewer_label.clone().unwrap_or_default()
            } else {
                tabs.get(d.from_tab)
                    .and_then(|t| t.pane(d.pane))
                    .map(|p| {
                        if p.program_title().is_empty() {
                            p.session
                                .cwd
                                .lock()
                                .unwrap()
                                .as_deref()
                                .map(editor::shorten_home)
                                .unwrap_or_default()
                        } else {
                            p.program_title().to_string()
                        }
                    })
                    .unwrap_or_default()
            };
            crate::views::pane_header::drag_ghost(
                scene.layer(6),
                engine,
                theme,
                &title,
                d.pane == VIEWER_PANE,
                (self.win.mouse.0 + 14.0, self.win.mouse.1 + 22.0),
                w,
                h,
            );
        }
    }
}
