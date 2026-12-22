//! Prompt chips and the arrangers (toolbar, prompt).

use super::*;

impl App {
    /// A press in Edit prompt or Edit toolbar (whichever is open): buttons
    /// act at once; an item arms a drag (a release without travel is a
    /// click).
    pub(super) fn arranger_press(&mut self) {
        let mouse = self.win.mouse;
        let outcome = if let Some(ed) = &mut self.win.prompt_editor {
            ed.press(&self.win.prompt_editor_layout, mouse)
        } else if let Some(ed) = &mut self.win.toolbar_editor {
            ed.press(&self.win.toolbar_editor_layout, mouse)
        } else {
            return;
        };
        self.arranger_outcome(outcome);
    }

    /// A release in Edit prompt or Edit toolbar: a drag drops into the
    /// bucket under the pointer (or, from a bucket, out of every one to
    /// remove the item); a palette item clicked is added (a toolbar button
    /// at the right end).
    pub(super) fn arranger_release(&mut self) {
        let mouse = self.win.mouse;
        if let Some(ed) = &mut self.win.prompt_editor {
            ed.release(&self.win.prompt_editor_layout, mouse, 0);
        } else if let Some(ed) = &mut self.win.toolbar_editor {
            ed.release(
                &self.win.toolbar_editor_layout,
                mouse,
                crate::views::toolbar_editor::RIGHT,
            );
        }
    }

    /// Open "Edit toolbar" on the toolbar as config.toml has it.
    pub(super) fn open_toolbar_editor(&mut self) {
        self.win.toolbar_editor = Some(crate::views::toolbar_editor::new(&self.config));
    }

    /// What a press or a key decided for the open arranger dialog: Cancel
    /// drops its draft, Save keeps it; both close it.
    pub(super) fn arranger_outcome(&mut self, outcome: crate::views::arranger::Outcome) {
        use crate::views::arranger::Outcome;
        match outcome {
            Outcome::Stay => {}
            Outcome::Cancel => {
                self.win.prompt_editor = None;
                self.win.toolbar_editor = None;
            }
            Outcome::Save => {
                self.save_prompt_editor();
                self.save_toolbar_editor();
            }
        }
    }

    /// Keep "Edit prompt"'s chips and close it.
    fn save_prompt_editor(&mut self) {
        let Some(ed) = self.win.prompt_editor.take() else {
            return;
        };
        if ed.changed() {
            self.config.prompt_chips = crate::views::prompt_editor::chips(&ed).to_vec();
            self.save_config();
            self.refresh_chip_sources();
        }
    }

    /// Keep "Edit toolbar"'s sides (`toolbar_left` / `toolbar_right`) and
    /// close it.
    fn save_toolbar_editor(&mut self) {
        let Some(ed) = self.win.toolbar_editor.take() else {
            return;
        };
        if ed.changed() {
            let (left, right) = crate::views::toolbar_editor::sides(&ed);
            self.config.toolbar_left = left;
            self.config.toolbar_right = right;
            self.save_config();
            self.apply_config();
        }
    }

    /// After the prompt chips change (here, or config.toml from anywhere),
    /// look up what the newly shown chips read — git (and through it the
    /// PR), Docker — for every pane of every tab, so each shows them at
    /// once instead of after its next command.
    pub(super) fn refresh_chip_sources(&mut self) {
        if self.chips_applied == self.config.prompt_chips {
            return;
        }
        self.chips_applied = self.config.prompt_chips.clone();
        let docker = self
            .config
            .prompt_chips
            .contains(&rift_core::PromptChip::Docker);
        for pane in self.all_panes() {
            let Some(cwd) = pane.session.local_cwd() else {
                continue;
            };
            if let Some(worker) = &self.git {
                worker.request(pane.session.id, cwd.clone().into());
            }
            if docker && let Some(worker) = &self.docker_worker {
                worker.request(pane.session.id, cwd.into());
            }
        }
    }

    /// Open a chip's menu for `pane` (focusing it).
    pub(super) fn open_chip_menu(&mut self, pane: PaneId, kind: crate::views::chip_menu::ChipKind) {
        use crate::views::chip_menu::{ChipKind, ChipMenu};
        // no version manager it knows runs on Windows: nothing to pick
        if cfg!(windows) && matches!(kind, ChipKind::Php | ChipKind::Python) {
            return;
        }
        let target = ClickTarget::Chip(pane, kind.chip());
        let Some(anchor) = self
            .win
            .hits
            .iter()
            .find(|h| h.target == target)
            .map(|h| h.rect)
        else {
            return;
        };
        let Some(tab) = self.win.tabs.get_mut(self.win.active) else {
            return;
        };
        tab.active_pane = pane;
        let Some(p) = tab.pane(pane) else {
            return;
        };
        let cwd = p.session.local_cwd();
        let Some(cwd) = cwd.map(std::path::PathBuf::from) else {
            return;
        };
        self.win.chip_menu = Some(match kind {
            ChipKind::Dir => ChipMenu::dirs(pane, anchor, &cwd),
            ChipKind::Branch => {
                let current = p.git.as_ref().map(|g| g.branch.clone()).unwrap_or_default();
                ChipMenu::branches(pane, anchor, rift_core::git::local_branches(&cwd), &current)
            }
            ChipKind::Php | ChipKind::Python => {
                let vars = p.session.user_vars.lock().unwrap().clone();
                let (list, active) = crate::views::chip_menu::runtime_choices(kind, &vars, &cwd);
                ChipMenu::runtimes(kind, pane, anchor, list, active.as_deref())
            }
            ChipKind::Docker => {
                // show what is known now; a fresh `ps` replaces it
                if let Some(worker) = &self.docker_worker {
                    worker.request(pane, cwd.clone());
                }
                ChipMenu::containers(pane, anchor, p.docker.as_ref())
            }
        });
    }

    /// Run the picker's result `i` (`cd …` / `git checkout …`) as a command
    /// in its pane, which must be at its prompt.
    pub(super) fn apply_chip_menu(&mut self, i: usize) {
        let Some(menu) = self.win.chip_menu.take() else {
            return;
        };
        let Some(item) = menu.results().into_iter().nth(i) else {
            return;
        };
        let at_prompt = self
            .find_tab_of_pane(menu.pane)
            .and_then(|(_, tab)| tab.pane(menu.pane))
            .filter(|p| {
                matches!(
                    p.session.blocks.lock().unwrap().last().map(|b| &b.state),
                    Some(BlockState::Prompt)
                )
            })
            .map(|p| {
                use crate::views::chip_menu::ChipAction;
                let action = match item.action {
                    ChipAction::Logs(dir, service) => ChipAction::Logs(p.shell_path(&dir), service),
                    other => other,
                };
                (p.shell_kind(), action)
            });
        let Some((kind, action)) = at_prompt else {
            self.toast("The pane is running a command".into());
            return;
        };
        match crate::views::chip_menu::command(kind, &action) {
            Some(line) => self.submit_to(menu.pane, &line),
            None => self.toast_error("The shell cannot take this name: type the command".into()),
        }
    }

    /// Picker keys: typing filters, ↑↓ select, Enter runs, Esc closes.
    pub(super) fn handle_chip_menu_key(&mut self, event: &input::KeyPress) {
        use winit::keyboard::{Key, NamedKey};
        let Some(menu) = &mut self.win.chip_menu else {
            return;
        };
        match &event.logical_key {
            Key::Named(NamedKey::Escape) => self.win.chip_menu = None,
            Key::Named(NamedKey::Enter) => {
                let i = menu.selected;
                self.apply_chip_menu(i);
            }
            Key::Named(NamedKey::ArrowUp) => menu.move_by(-1),
            Key::Named(NamedKey::ArrowDown) => menu.move_by(1),
            Key::Named(NamedKey::PageUp) => menu.move_by(-8),
            Key::Named(NamedKey::PageDown) => menu.move_by(8),
            Key::Named(NamedKey::Backspace) => {
                let mut q = menu.query.clone();
                q.pop();
                menu.set_query(q);
            }
            Key::Named(NamedKey::Space) => {
                let q = format!("{} ", menu.query);
                menu.set_query(q);
            }
            _ => {
                if !self.win.modifiers.super_key()
                    && !self.win.modifiers.control_key()
                    && let Some(text) = &event.text
                    && !text.is_empty()
                    && !text.chars().any(|c| c.is_control())
                {
                    let q = format!("{}{text}", menu.query);
                    menu.set_query(q);
                }
            }
        }
    }
}
