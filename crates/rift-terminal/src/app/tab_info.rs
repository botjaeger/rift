//! What the tab strip shows of a tab: status, agent, titles, hints, rename.

use super::*;

impl App {
    /// The pane is on screen and the window has focus.
    pub(super) fn pane_in_view(&self, pane: PaneId) -> bool {
        self.win.focused
            && self
                .win
                .tabs
                .get(self.win.active)
                .is_some_and(|t| t.pane(pane).is_some() && t.zoomed.is_none_or(|z| z == pane))
    }

    /// Follow every pane's coding agent in this window (tab badges): its
    /// request is open while nothing was typed since, its finish shows
    /// until the pane is in view.
    pub(super) fn sync_agents(&mut self) {
        for ti in 0..self.win.tabs.len() {
            for pi in 0..self.win.tabs[ti].panes.len() {
                let p = &self.win.tabs[ti].panes[pi];
                let id = p.session.id;
                let inputs = p.session.inputs();
                let open_request = self
                    .attention
                    .iter()
                    .rev()
                    .find(|a| a.pane == id && a.kind == AttentionKind::Request)
                    .is_some_and(|a| a.inputs == inputs);
                let viewed = self.pane_in_view(id);
                self.win.tabs[ti].panes[pi].sync_agent(open_request, viewed);
            }
        }
    }

    /// The agent badge of tab `t`: its most urgent agent pane.
    pub(super) fn tab_agent(t: &TabState) -> Option<crate::agent_status::AgentStatus> {
        crate::agent_status::tab_status(t.panes.iter().map(|p| p.agent_status))
    }

    /// Tab `t`'s one status (`tab_status`): its panes' agents, running
    /// commands, unread notifications and output, the focused pane winning
    /// a tie.
    pub(super) fn tab_status(&self, t: &TabState) -> Option<crate::tab_status::TabStatus> {
        let focused = t
            .panes
            .iter()
            .position(|p| p.session.id == t.active_pane)
            .unwrap_or(0);
        crate::tab_status::tab_status(&self.pane_statuses(t), focused)
    }

    /// What each pane of tab `t` reports (`tab_status::pane_status`), in
    /// `t.panes` order.
    fn pane_statuses(&self, t: &TabState) -> Vec<Option<crate::tab_status::Status>> {
        use crate::tab_status::{PaneSignals, pane_status};
        let unread = |id: PaneId, kinds: &[AttentionKind]| {
            self.attention
                .iter()
                .any(|a| !a.read && a.pane == id && kinds.contains(&a.kind))
        };
        t.panes
            .iter()
            .map(|p| {
                let id = p.session.id;
                pane_status(&PaneSignals {
                    agent: p.agent_status.map(|s| s.state),
                    running: p.running(),
                    request: unread(id, &[AttentionKind::Request]),
                    failed: unread(id, &[AttentionKind::Failed]),
                    finished: unread(id, &[AttentionKind::Finished]),
                    notified: unread(
                        id,
                        &[
                            AttentionKind::Notify,
                            AttentionKind::Bell,
                            AttentionKind::App,
                        ],
                    ),
                    activity: p.activity,
                    viewed: self.pane_in_view(id),
                })
            })
            .collect()
    }

    /// Tab `i`'s tooltip card: its shown title over every pane's full path
    /// and state (`· focused` on a split tab) with the memory and processor
    /// it uses, the program's own title (an agent's session name, without its
    /// status glyph), the process that weighs most, the sum of a split tab,
    /// a linked worktree, and the shortcut.
    pub(super) fn tab_card(
        &self,
        i: usize,
        titles: &[String],
    ) -> Option<(String, crate::views::tooltip::TabCard)> {
        use crate::views::tooltip::{CardPane, CardUse, TabCard};
        use rift_core::secrets::mask_owned;
        use rift_core::usage::{Usage, cpu_text, memory_text};
        let tab = self.win.tabs.get(i)?;
        let title = titles.get(i).cloned()?;
        let states = self.pane_statuses(tab);
        let split = tab.panes.len() > 1;
        let shown = |u: &Usage| CardUse {
            memory: memory_text(u.memory),
            cpu: cpu_text(u.cpu),
        };
        let mut card = TabCard::default();
        for (p, st) in tab.panes.iter().zip(&states) {
            let path = p
                .session
                .cwd
                .lock()
                .unwrap()
                .as_deref()
                .map(editor::shorten_home)
                .unwrap_or_else(|| "shell".into());
            let mut state = String::new();
            if let Some(st) = st {
                state.push_str(&format!(" · {}", st.words()));
            }
            if split && p.session.id == tab.active_pane {
                state.push_str(" · focused");
            }
            let mut notes = Vec::new();
            let mut program = rift_core::notifications::agent_session_title(&p.title);
            // Windows' default console title, the shell's own path: noise
            if crate::tab_status::is_program_path(program, &self.pane_program(p)) {
                program = "";
            }
            match (p.agent_status, program.is_empty()) {
                (Some(a), true) => notes.push(a.describe().to_string()),
                (Some(a), false) => notes.push(format!("{}: {program}", a.describe())),
                (None, false) => notes.push(program.to_string()),
                (None, true) => {}
            }
            // no numbers for an ended pane, nor for programs that run elsewhere
            let here = p.exited.is_none() && usage_ui::elsewhere(p).is_none();
            let used = self.usage_of(p.session.id).filter(|_| here);
            if let Some(top) = used.and_then(Usage::mostly) {
                notes.push(format!("Mostly {}, {}", top.name, memory_text(top.memory)));
            }
            card.measured |= here;
            card.panes.push(CardPane {
                path: mask_owned(path),
                state,
                usage: used.map(shown).or_else(|| {
                    (here && self.usage_waits(p.session.id)).then(|| CardUse {
                        memory: "…".into(),
                        cpu: "…".into(),
                    })
                }),
                notes: notes.into_iter().map(mask_owned).collect(),
            });
        }
        if split && card.measured {
            let sum = Usage::sum(
                (tab.panes.iter().zip(&card.panes))
                    .filter(|(_, row)| row.usage.is_some())
                    .filter_map(|(p, _)| self.usage_of(p.session.id)),
            );
            let label = format!("All {} panes", tab.panes.len());
            card.total = sum.as_ref().map(|u| (label, shown(u)));
        }
        if let Some(wt) = Self::tab_worktree(tab)
            && let Some(branch) = tab.active().and_then(|p| Some(&p.git.as_ref()?.branch))
        {
            let line = format!("Worktree {} · {branch}", wt.name);
            card.foot.push(mask_owned(line));
        }
        let slots = self.strip_slots();
        let place = slots.iter().position(|&j| j == Some(i));
        let number = place.and_then(|k| {
            crate::tab_status::hint_numbers(slots.len())
                .get(k)
                .copied()
                .flatten()
        });
        if let Some(keys) = number.and_then(|n| self.tip_keys(&format!("tab_select_{n}"))) {
            card.foot.push(keys);
        }
        Some((mask_owned(title), card))
    }

    /// Every tab's shown title (`tab_status::titles`): its name, or its
    /// focused pane's folder with the parent when two share the name.
    pub(super) fn tab_titles(&self) -> Vec<String> {
        let cwds: Vec<Option<String>> = self.win.tabs.iter().map(TabState::focused_cwd).collect();
        let inputs: Vec<crate::tab_status::TitleInput> = self
            .win
            .tabs
            .iter()
            .zip(&cwds)
            .map(|(t, cwd)| crate::tab_status::TitleInput {
                custom: t.custom_name(),
                cwd: cwd.as_deref(),
                fallback: if t.title.is_empty() {
                    "shell"
                } else {
                    t.title.as_str()
                },
            })
            .collect();
        crate::tab_status::titles(&inputs)
    }

    /// The ⌘-numbers the tabs show this frame (none until the modifiers of
    /// `tab_select_1` have been held alone for `HINT_DELAY`): tabs 1–8 by
    /// place among the shown tabs, the last one `tab_select_9`'s, each as
    /// its chord's key caps; an unbound action shows nothing. One more entry
    /// than the tabs: the Settings tab's (`strip_slots`).
    pub(super) fn tab_hints(&self) -> Vec<Option<String>> {
        let settings = self.win.tabs.len();
        let mut out = vec![None; settings + 1];
        if !self.hints_due() {
            return out;
        }
        let slots = self.strip_slots();
        let numbers = crate::tab_status::hint_numbers(slots.len());
        for (&i, n) in slots.iter().zip(numbers) {
            if let Some(n) = n
                && let Some(b) = self.keymap.preferred(&format!("tab_select_{n}"))
                && let Some(slot) = out.get_mut(i.unwrap_or(settings))
            {
                *slot = Some(b.label());
            }
        }
        out
    }

    /// The tab numbers show: the modifiers held long enough, in the focused
    /// window.
    pub(super) fn hints_due(&self) -> bool {
        self.win.focused
            && self
                .win
                .hint_hold
                .is_some_and(|since| since.elapsed() >= HINT_DELAY)
    }

    /// Follow the held modifiers for the tab numbers: exactly those of
    /// `tab_select_1` start the wait; any other set ends it and lifts a
    /// pressed key's veto.
    pub(super) fn track_hint_hold(&mut self) {
        let m = self.win.modifiers;
        let held = (m.control_key(), m.shift_key(), m.alt_key(), m.super_key());
        let wanted = self
            .keymap
            .preferred("tab_select_1")
            .map(|b| (b.ctrl, b.shift, b.alt, b.cmd));
        let on = held != (false, false, false, false) && wanted == Some(held);
        if !on {
            self.win.hint_spoiled = false;
            self.win.hint_hold = None;
        } else if !self.win.hint_spoiled && self.win.hint_hold.is_none() {
            self.win.hint_hold = Some(Instant::now());
        }
    }

    /// A key (or chord) was pressed: no tab numbers until the modifiers are
    /// released.
    pub(super) fn spoil_hints(&mut self) {
        if self.win.hint_hold.is_some() || self.win.hints_drawn {
            self.win.hint_hold = None;
            self.win.hint_spoiled = true;
            if let Some(w) = &self.win.window {
                w.request_redraw();
            }
        } else if self.win.modifiers != ModifiersState::empty() {
            self.win.hint_spoiled = true;
        }
    }

    /// The linked worktree of tab `t`'s focused pane (local panes only: a
    /// remote pane's git state is cleared).
    pub(super) fn tab_worktree(t: &TabState) -> Option<&rift_core::git::Worktree> {
        t.active()?.git.as_ref()?.worktree.as_ref()
    }

    /// Coding agent running in a pane: the running block's command, else the
    /// foreground job (durable sessions, shells without integration).
    pub(super) fn pane_agent(p: &PaneState) -> Option<rift_core::notifications::Agent> {
        crate::state::session_agent(&p.session)
    }

    /// Begin an inline rename: the current title is pre-filled and fully
    /// selected, so the first keystroke replaces it (Backspace clears it).
    pub(super) fn start_rename(&mut self, i: usize) {
        if let Some(t) = self.win.tabs.get(i) {
            self.win.rename = Some((i, t.display_title()));
            self.win.rename_fresh = true;
        }
    }

    /// Inline tab rename keys: type to edit, Enter commits, Esc cancels.
    pub(super) fn handle_rename_key(&mut self, event: &input::KeyPress) {
        use winit::keyboard::{Key, NamedKey};
        let Some((i, buf)) = self.win.rename.as_mut() else {
            return;
        };
        let i = *i;
        let fresh = std::mem::take(&mut self.win.rename_fresh);
        if fresh
            && matches!(
                &event.logical_key,
                Key::Named(NamedKey::Backspace | NamedKey::Space) | Key::Character(_)
            )
        {
            buf.clear();
            if matches!(event.logical_key, Key::Named(NamedKey::Backspace)) {
                return;
            }
        }
        match &event.logical_key {
            Key::Named(NamedKey::Escape) => self.win.rename = None,
            Key::Named(NamedKey::Enter) => self.commit_rename(i),
            Key::Named(NamedKey::Backspace) => {
                // ⌘⌫ (Ctrl+Backspace off macOS) or ⌥⌫ clears
                if input::primary(self.win.modifiers) || self.win.modifiers.alt_key() {
                    buf.clear();
                } else {
                    crate::state::pop_grapheme(buf);
                }
            }
            Key::Named(NamedKey::Space) => buf.push(' '),
            _ => {
                if !self.win.modifiers.super_key()
                    && !self.win.modifiers.control_key()
                    && let Some(text) = &event.text
                    && !text.chars().any(|c| c.is_control())
                    && buf.chars().count() < 60
                {
                    buf.push_str(text);
                }
            }
        }
        self.blink_epoch = Instant::now();
    }

    /// Apply the inline rename; an empty name restores the automatic title.
    pub(super) fn commit_rename(&mut self, i: usize) {
        if let Some((_, name)) = self.win.rename.take()
            && let Some(tab) = self.win.tabs.get_mut(i)
        {
            let name = name.trim().to_string();
            tab.custom_title = (!name.is_empty()).then_some(name);
            self.save_session();
        }
    }
}
