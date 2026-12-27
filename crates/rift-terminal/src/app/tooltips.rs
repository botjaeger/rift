//! Tooltips: which control has one, when it shows.

use super::*;

impl App {
    /// The shortcut of `action`, as key caps (`⇧⌘G`; `Ctrl+Alt+G` off macOS).
    pub(super) fn tip_keys(&self, action: &str) -> Option<String> {
        self.keymap.preferred(action).map(|b| b.label())
    }

    /// What a click target does, or its full label; `None` for targets that
    /// explain themselves (rows, the editor, the grid).
    pub(super) fn tip_for(&self, target: &ClickTarget) -> Option<(String, Option<String>)> {
        use crate::views::history::Scope;
        let pane_of = |id: PaneId| self.win.tabs.iter().find_map(|t| t.pane(id));
        let s = |t: &str| Some(t.to_string());
        Some(match target {
            // a tab's tooltip is its card (`tab_card`)
            ClickTarget::TabSelect(i) => (
                self.tab_titles()
                    .get(*i)
                    .cloned()
                    .or_else(|| self.win.tabs.get(*i).map(|t| t.display_title()))?,
                None,
            ),
            // ⌘W closes the active pane, and the tab with its last one: the
            // shortcut is true only for the active, unsplit tab
            ClickTarget::TabClose(i) => (
                "Close tab".into(),
                self.win
                    .tabs
                    .get(*i)
                    .filter(|t| *i == self.win.active && !t.root.is_split())
                    .and_then(|_| self.tip_keys("close_pane")),
            ),
            ClickTarget::TabNew => ("New tab".into(), self.tip_keys("new_tab")),
            ClickTarget::TabProfiles => ("Open a profile".into(), None),
            // its card is built in the tooltip pass (`Tip::card`)
            ClickTarget::AdminBadge => return None,
            ClickTarget::GhostKey(_) => ("Change keybinding".into(), None),
            ClickTarget::GhostIgnore(_) => ("Ignore this suggestion".into(), None),
            ClickTarget::SettingsEditPrompt => ("Edit prompt".into(), None),
            ClickTarget::SettingsEditToolbar => ("Edit toolbar".into(), None),
            ClickTarget::SettingsPlaySound(_) => ("Play this sound".into(), None),
            // cards: named as the panels are titled (Files, Changes)
            ClickTarget::RailFold => (
                if self.win.rail.folded {
                    "Unfold sidebar"
                } else {
                    "Fold sidebar"
                }
                .into(),
                self.tip_keys("toggle_rail_fold"),
            ),
            ClickTarget::ToggleExplorer => ("Files".into(), self.tip_keys("toggle_explorer")),
            ClickTarget::ToolbarMore(_) => ("More".into(), None),
            ClickTarget::ToggleReview => ("Changes".into(), self.tip_keys("toggle_review")),
            ClickTarget::ReviewUnavailable => ("No repository on the Settings tab".into(), None),
            ClickTarget::ToggleNotifications => {
                ("Notifications".into(), self.tip_keys("attention_center"))
            }
            ClickTarget::ToggleAiLimits => ("AI limits".into(), Some(self.ai_limits_hover())),
            ClickTarget::TogglePalette => ("Command palette".into(), self.tip_keys("palette")),
            ClickTarget::ToggleSettings => ("Settings".into(), self.tip_keys("open_settings")),
            ClickTarget::BlockChevron(pane, block) => {
                let collapsed = pane_of(*pane)?
                    .session
                    .blocks
                    .lock()
                    .unwrap()
                    .iter()
                    .find(|b| b.id == *block)?
                    .collapsed;
                let text = if collapsed {
                    "Expand output"
                } else {
                    "Collapse output"
                };
                (text.into(), None)
            }
            ClickTarget::BlockCopy(..) => {
                ("Copy output".into(), self.tip_keys("copy_block_output"))
            }
            ClickTarget::BlockMenu(..) => ("More actions".into(), None),
            ClickTarget::BlockDuration(pane, block) => {
                let blocks = pane_of(*pane)?.session.blocks.lock().unwrap();
                let b = blocks.iter().find(|b| b.id == *block)?;
                (crate::views::terminal::duration_detail(b)?, None)
            }
            ClickTarget::PaneSplit(_) => ("Split right".into(), self.tip_keys("split_vertical")),
            ClickTarget::PaneMenu(_) => ("More actions".into(), None),
            ClickTarget::PaneClose(_) => ("Close pane".into(), self.tip_keys("close_pane")),
            ClickTarget::JumpToBlock(..) => ("Scroll to this command".into(), None),
            ClickTarget::JumpToBlockEnd(..) => ("Jump to the bottom of this block".into(), None),
            ClickTarget::HistoryScope(scope) => (
                match scope {
                    Scope::Pane => "Commands run in this pane",
                    Scope::All => "Commands from every shell",
                    Scope::Failed => "Commands that failed",
                    Scope::Results => "Past runs by their output, with where and when they ran",
                }
                .into(),
                Some(rift_core::keybindings::hint("ctrl+r")),
            ),
            ClickTarget::HistoryClose => (
                "Close".into(),
                s(rift_core::keybindings::cap_for(
                    "esc",
                    rift_core::keybindings::Platform::current(),
                )),
            ),
            ClickTarget::SettingsReset(_) | ClickTarget::SettingsKeybindReset(_) => {
                ("Reset to default".into(), None)
            }
            ClickTarget::SettingsCopyVersion => ("Copy version".into(), None),
            ClickTarget::UpdateChip => (format!("v{} available", self.update_chip()?), None),
            ClickTarget::RemoteChip => {
                self.remote.status.as_ref()?;
                (format!("Connected: {}", self.remote_clients_text()), None)
            }
            ClickTarget::SettingsOpenConfig => (
                "Open in the default editor".into(),
                rift_core::config::config_path()
                    .map(|p| editor::shorten_home(&p.to_string_lossy())),
            ),
            ClickTarget::TrafficLight(i) => (
                match i {
                    0 => "Close window",
                    1 => "Minimize",
                    _ => "Zoom",
                }
                .into(),
                None,
            ),
            _ => return None,
        })
    }

    /// Whether the panel of a toolbar button is open; `None` for a target
    /// that is no such button.
    pub(super) fn panel_button_on(&self, target: &ClickTarget) -> Option<bool> {
        Some(match target {
            ClickTarget::ToggleExplorer => self.win.explorer.open,
            ClickTarget::ToggleReview => self.win.review.open,
            ClickTarget::ToggleNotifications => self.win.notifications.open,
            ClickTarget::ToggleAiLimits => self.win.ai_panel.open,
            ClickTarget::TogglePalette => self.win.palette.open,
            ClickTarget::ToggleSettings => self.win.settings.open,
            _ => return None,
        })
    }

    /// This frame's tooltips, in click priority: the side panels and the
    /// viewer first (they own their regions), then `self.win.hits` in order. A
    /// hit without a tooltip still blocks the ones under it.
    fn collect_tips(&self) -> Vec<crate::views::tooltip::Tip> {
        use crate::views::explorer::ExplorerHit;
        use crate::views::review_panel::ReviewHit;
        use crate::views::tooltip::Tip;
        use crate::views::viewer::ViewerHit;
        let mut tips = Vec::new();
        // the prompt editor is modal: only its chips explain themselves
        if let Some(ed) = &self.win.prompt_editor {
            use crate::views::prompt_editor::Target;
            for (rect, target) in &self.win.prompt_editor_layout.hits {
                let chip = match target {
                    Target::Palette(chip) => Some(*chip),
                    Target::Item(b, i) => ed.buckets.get(*b).and_then(|bk| bk.get(*i)).copied(),
                    _ => None,
                };
                tips.push(match chip {
                    Some(c) => Tip::card(*rect, c.label(), c.about()),
                    None => Tip::new(*rect, "", None),
                });
            }
            tips.push(Tip::new(self.win.prompt_editor_layout.card, "", None));
            return tips;
        }
        // Edit toolbar names its buttons on them: nothing explains itself
        if self.win.toolbar_editor.is_some() {
            return vec![Tip::new(self.win.toolbar_editor_layout.card, "", None)];
        }
        let edit = self.win.viewer.edit.as_ref();
        for (rect, hit) in &self.win.viewer_hits {
            let save_keys = Some(
                if cfg!(target_os = "macos") {
                    "⌘S"
                } else {
                    "Ctrl+S"
                }
                .into(),
            );
            let (text, keys) = match hit {
                ViewerHit::Close => ("Close file".into(), self.tip_keys("close_pane")),
                ViewerHit::Menu => ("More actions".into(), None),
                ViewerHit::Copy => ("Copy contents".into(), None),
                ViewerHit::OpenExternal => ("Open in the default app".into(), None),
                ViewerHit::RunCode(_) => ("Run in the terminal pane (asks first)".into(), None),
                ViewerHit::Save => match edit.map_or(0, |e| e.errors()) {
                    0 => ("Save config.toml".into(), save_keys),
                    n => (config_errors_note(n), None),
                },
                ViewerHit::Dismiss => ("Drop your edits: the file as saved".into(), None),
                ViewerHit::Reload => ("Load the file's new text over your edits".into(), None),
                ViewerHit::KeepMine => ("Keep your edits; Save overwrites the file".into(), None),
                ViewerHit::Status => ("Go to the next problem".into(), None),
                // a card: the problems on that line, wrapped
                ViewerHit::Lint(line) => {
                    let messages: Vec<&str> = edit
                        .iter()
                        .flat_map(|e| &e.diagnostics)
                        .filter(|d| d.line == *line)
                        .map(|d| d.message.as_str())
                        .collect();
                    tips.push(Tip::card(
                        *rect,
                        format!("Line {}", line + 1),
                        messages.join("\n"),
                    ));
                    continue;
                }
                _ => (String::new(), None),
            };
            tips.push(Tip::new(*rect, text, keys));
        }
        for (rect, hit) in &self.win.explorer_hits {
            tips.push(match hit {
                ExplorerHit::Refresh => Tip::new(*rect, "Refresh", None),
                ExplorerHit::Collapse => Tip::new(*rect, "Collapse all", None),
                ExplorerHit::Close => Tip::new(*rect, "Close", self.tip_keys("toggle_explorer")),
                ExplorerHit::Row(i) => match self.win.explorer.rows.get(*i) {
                    Some(row) if row.more => Tip::new(*rect, "Show the next entries", None),
                    // the full path of a name the panel may cut short
                    Some(row) => Tip::new(
                        *rect,
                        editor::shorten_home(&row.path.to_string_lossy()),
                        None,
                    ),
                    None => Tip::new(*rect, "", None),
                },
            });
        }
        for (rect, hit) in &self.win.review_hits {
            let text = match hit {
                ReviewHit::Refresh => "Refresh",
                ReviewHit::Close => "Close",
                ReviewHit::Stage(_, None) => "Stage file",
                ReviewHit::Stage(_, Some(_)) => "Stage hunk",
                ReviewHit::Unstage(_, None) => "Unstage file",
                ReviewHit::Unstage(_, Some(_)) => "Unstage hunk",
                ReviewHit::Revert(_, None) => "Discard changes to the file",
                ReviewHit::Revert(_, Some(_)) => "Discard the hunk",
                ReviewHit::StageAll => "Stage All",
                ReviewHit::UnstageAll => "Unstage All",
                ReviewHit::SectionMenu => "More",
                ReviewHit::Open(_) => "Open file",
                ReviewHit::Copy(..) => "Copy hunk",
                ReviewHit::Maximize if self.win.review.maximized => "Restore",
                ReviewHit::Maximize => "Maximize",
                ReviewHit::Jump(_, path) => path,
                ReviewHit::Base => "Compare against: uncommitted changes or a branch",
                ReviewHit::Push => "Push the current branch",
                ReviewHit::Commit => "Commit",
                _ => "",
            };
            // the field's own key, and Ctrl+Enter too (`handle_commit_key`)
            let keys = matches!(hit, ReviewHit::Commit)
                .then(|| rift_core::keybindings::primary_hint("enter"));
            tips.push(Tip::new(*rect, text, keys));
        }
        if self.review_maximized() {
            // the panes' controls under the panel show no tooltip
            tips.push(Tip::new(self.panel_rects().1, "", None));
        }
        // a link names its target and what opens it (as in Warp)
        let open_with = if self.config.link_click.trim() == "open" {
            "Click".to_string()
        } else {
            // the primary modifier (`try_open_url`): ⌘, or Ctrl off macOS
            let key = rift_core::keybindings::Platform::current().primary_name();
            format!("{key} Click")
        };
        for pane in self
            .win
            .tabs
            .get(self.win.active)
            .into_iter()
            .flat_map(|t| &t.panes)
        {
            for (rect, url) in &pane.url_hits {
                tips.push(Tip::new(*rect, url.clone(), Some(open_with.clone())));
            }
        }
        // Elapsed: when its clock started, with the date after a day; over
        // the command line's own hit, so first
        let mode = self.config.elapsed_counts;
        let now = Instant::now();
        for (rect, pane, chip) in &self.win.info_chips {
            let tab = self.win.tabs.iter().find(|t| t.pane(*pane).is_some());
            let shown = tab.and_then(|t| t.elapsed(mode, now));
            let line =
                crate::views::prompt_chips::elapsed_line(mode, tab.and_then(|t| t.started), shown);
            let body = match line {
                Some(line) => format!("{line}\n\n{}", chip.about()),
                None => chip.about().to_string(),
            };
            let tip = Tip::card(*rect, chip.label(), body);
            tips.push(if shown.is_some() {
                tip.with_action("Reset")
            } else {
                tip
            });
        }
        let titles = self.tab_titles();
        for hit in &self.win.hits {
            // an open panel says what its button is
            if self.panel_button_on(&hit.target) == Some(true) {
                tips.push(Tip::new(hit.rect, "", None));
                continue;
            }
            // a prompt chip's card: what it shows and what a click does
            if let ClickTarget::Chip(_, chip) = hit.target {
                tips.push(Tip::card(hit.rect, chip.label(), chip.about()));
                continue;
            }
            // the admin shield's card: what running as administrator means
            if let ClickTarget::AdminBadge = hit.target {
                tips.push(Tip::card(
                    hit.rect,
                    "Running as administrator",
                    "Every shell in this window can change the whole computer. \
                     Start Rift normally to drop it.",
                ));
                continue;
            }
            // a tab's card: every pane's path, state and use, the program's
            // title; only the one under the pointer asks for all that
            if let ClickTarget::TabSelect(i) = hit.target
                && Tip::new(hit.rect, "", None).contains(self.win.mouse.0, self.win.mouse.1)
                && let Some((title, card)) = self.tab_card(i, &titles)
            {
                tips.push(Tip::tab(hit.rect, title, card));
                continue;
            }
            let (text, detail) = self.tip_for(&hit.target).unwrap_or_default();
            tips.push(Tip::new(hit.rect, text, detail));
        }
        tips
    }

    /// A modal surface covers the window: everything under it stops
    /// reacting to the pointer (hover, tooltips, the hand), as its clicks
    /// already do. A new modal dialog belongs here.
    pub(crate) fn modal_open(&self) -> bool {
        self.win.palette.open
            || self.win.confirm.is_some()
            || self.win.whats_new.open
            || self.win.compare.open
            || self.win.prompt_editor.is_some()
            || self.win.toolbar_editor.is_some()
            || self.ai_dialog_shown()
    }

    /// The pointer is on the notifications' or the AI limits' card: nothing
    /// under it lights up or names itself.
    pub(super) fn over_popover(&self) -> bool {
        let (mx, my) = self.win.mouse;
        let on = |r: [f32; 4]| mx >= r[0] && mx < r[0] + r[2] && my >= r[1] && my < r[1] + r[3];
        (self.win.notifications.open && on(self.win.notifications_hits.card))
            || (self.win.ai_panel.open && on(self.win.ai_panel_hits.card))
    }

    /// No tooltip while a modal, a menu or a drag owns the pointer.
    fn tooltip_blocked(&self) -> bool {
        !self.win.pointer_in
            || match &self.win.prompt_editor {
                // the prompt editor's chips have cards (`collect_tips` keeps
                // only its own), until one is dragged
                Some(e) => e.drag.as_ref().is_some_and(|d| d.live),
                None => self.modal_open(),
            }
            || self.over_popover()
            || self.win.context_menu.open
            || self.win.chip_menu.is_some()
            || self.win.rename.is_some()
            || self.win.drag.is_some()
            || self.win.pending_sel.is_some()
            || self.win.editor_drag.is_some()
            || self.win.tab_drag.is_some()
            || self.win.pane_drag.is_some()
            || self.win.slider_drag.is_some()
    }

    /// Track the control under the pointer and draw its tooltip once it has
    /// rested there for `tooltip::DELAY` (at once right after another one).
    pub(super) fn tooltip_pass(&mut self, w: f32, h: f32) {
        use crate::views::tooltip::{DELAY, WARM};
        // a slid-in strip whose menu closed (a click, no move) goes now
        if self.win.bar_revealed
            && self.track_strip(self.win.pointer_in.then_some(self.win.mouse))
            && let Some(win) = &self.win.window
        {
            win.request_redraw();
        }
        let tips = self.collect_tips();
        let (mx, my) = self.win.mouse;
        // an interactive card stays while the pointer moves from its control
        // into it
        let sticky = self
            .win
            .tip_shown
            .as_ref()
            .zip(self.win.tip_drawn.as_ref())
            .filter(|(t, d)| {
                t.action.is_some() && crate::views::tooltip::bridged(t.rect, d.rect, mx, my)
            })
            .and_then(|(t, _)| tips.iter().find(|n| n.rect == t.rect).cloned());
        let now = Instant::now();
        // ⇧⌘I: the inspector's card at the cursor, at once
        let pinned = if self.win.inspect_pinned {
            self.inspector_tip(true)
        } else {
            None
        };
        if let Some(p) = &pinned
            && self.win.tip_hover.map(|(r, _)| r) != Some(p.rect)
        {
            self.win.tip_hover = Some((p.rect, now.checked_sub(DELAY).unwrap_or(now)));
            self.win.tip_suppressed = false;
        }
        let announce = pinned
            .as_ref()
            .filter(|p| self.win.tip_shown.as_ref() != Some(*p))
            .map(|p| format!("{}: {}", p.text, p.body.clone().unwrap_or_default()));
        let hovered = if pinned.is_some() {
            pinned
        } else if self.tooltip_blocked() {
            None
        } else {
            sticky
                .or_else(|| self.inspector_tip(false))
                .or_else(|| tips.iter().find(|t| t.contains(mx, my)).cloned())
        };
        let rect = hovered.as_ref().map(|t| t.rect);
        if self.win.tip_hover.map(|(r, _)| r) != rect {
            if self.win.tip_shown.is_some() {
                self.win.tip_hidden_at = Some(now);
            }
            let warm = self.win.tip_hidden_at.is_some_and(|t| now < t + WARM);
            self.win.tip_hover = rect.map(|r| {
                (
                    r,
                    if warm {
                        now.checked_sub(DELAY).unwrap_or(now)
                    } else {
                        now
                    },
                )
            });
            self.win.tip_suppressed = false;
        }
        let shown = match (hovered, self.win.tip_hover) {
            (Some(tip), Some((_, since)))
                if !tip.text.is_empty() && !self.win.tip_suppressed && now >= since + DELAY =>
            {
                Some(tip)
            }
            _ => None,
        };
        if self.win.tip_shown.is_some() && shown.is_none() && rect.is_some() {
            self.win.tip_hidden_at = Some(now);
        }
        self.win.tip_drawn = None;
        if let (Some(tip), Some(engine)) = (&shown, self.text.as_mut()) {
            self.win.tip_drawn = Some(crate::views::tooltip::render(
                self.win.scene.surface(7),
                engine,
                &self.theme,
                tip,
                (w, h),
                self.win.mouse,
            ));
        }
        self.win.tip_shown = shown;
        self.win.tips = tips;
        // ⇧⌘I: a screen reader hears the card
        if announce.is_some() {
            self.win.a11y_announcement = announce;
        }
    }

    /// When the tooltip of the control under the pointer is due (not yet drawn).
    pub(super) fn tooltip_due(&self) -> Option<Instant> {
        let (_, since) = self.win.tip_hover?;
        (self.win.tip_shown.is_none() && !self.win.tip_suppressed)
            .then_some(since + crate::views::tooltip::DELAY)
    }

    /// A press on the shown hover card: its button acts, and the press never
    /// reaches what the card covers. Returns true when it landed on the card.
    pub(super) fn press_tip_card(&mut self, window: &Window) -> bool {
        let (mx, my) = self.win.mouse;
        let inside =
            |r: &[f32; 4]| mx >= r[0] && mx < r[0] + r[2] && my >= r[1] && my < r[1] + r[3];
        let (Some(tip), Some(drawn)) = (&self.win.tip_shown, &self.win.tip_drawn) else {
            return false;
        };
        if tip.action.is_none() || !inside(&drawn.rect) {
            return false;
        }
        if drawn.action.as_ref().is_some_and(inside) {
            let chip = tip.rect;
            let pane = self
                .win
                .info_chips
                .iter()
                .find(|(r, _, _)| *r == chip)
                .map(|(_, p, _)| *p);
            if let Some(pane) = pane {
                self.reset_tab_timer_of(pane);
            }
        }
        window.request_redraw();
        true
    }

    /// A press, key or wheel: the tooltip goes until the pointer moves on.
    pub(super) fn hide_tooltip(&mut self, window: &Window) {
        self.win.tip_suppressed = true;
        if self.win.tip_shown.is_some() {
            window.request_redraw();
        }
    }
}
