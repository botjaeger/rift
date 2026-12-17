//! The history pane and the ↑ history menu.

use super::*;

impl App {
    /// ⌃R: the history pane above the command line (again: next scope).
    /// Rows: this window's finished commands (newest first, with status,
    /// directory and age), then the imported shell history.
    pub(super) fn open_history(&mut self) {
        use crate::views::history::{Entry, dedupe};
        if self.win.history.open {
            let scope = self.win.history.scope.next();
            self.win.history.set_scope(scope);
            self.search_results_if_wanted();
            return;
        }
        let active = self.active_pane_id();
        // this window's finished commands and Rift's saved history, ranked
        // by directory (`app/command_history.rs`)
        let mut entries: Vec<Entry> = self.ranked_history_rows(active);
        // the pane's own typed history, then the shell's, newest first
        if let Some(p) = self.win.tabs.get(self.win.active).and_then(|t| t.active()) {
            entries.extend(p.editor.history.iter().rev().map(|c| Entry {
                command: c.clone(),
                cwd: None,
                exit: None,
                finished: None,
                here: true,
            }));
        }
        entries.extend(self.shell_history.iter().rev().map(|c| Entry {
            command: c.clone(),
            cwd: None,
            exit: None,
            finished: None,
            here: false,
        }));
        let query = self
            .win
            .tabs
            .get(self.win.active)
            .and_then(|t| t.active())
            .map(|p| p.editor.buffer.clone())
            .unwrap_or_default();
        // no completion answer in flight may reopen the panel under it
        self.win.completion.close();
        self.completion_pending = None;
        self.completion_intent = None;
        self.win.history.open(dedupe(entries), &query);
        self.win.history.pane = active;
        self.search_results_if_wanted();
    }

    /// Keys for the open history pane; `false` lets the key edit the command
    /// line (the query).
    pub(super) fn handle_history_key(&mut self, event: &input::KeyPress) -> bool {
        use winit::keyboard::{Key, NamedKey};
        let mods = self.win.modifiers;
        // nothing matches: ⏎ runs the typed line as usual; ⇥ only closes the
        // pane, so completions show before a second ⇥ accepts one
        if self.win.history.current_command().is_none() {
            match event.logical_key {
                Key::Named(NamedKey::Enter) => {
                    self.win.history.close();
                    return false;
                }
                Key::Named(NamedKey::Tab) => {
                    self.win.history.close();
                    self.update_completions();
                    return true;
                }
                _ => {}
            }
        }
        match &event.logical_key {
            Key::Named(NamedKey::Escape) => self.win.history.close(),
            Key::Named(NamedKey::ArrowUp) => self.win.history.move_by(-1),
            // ↓ past the last row closes it, as ↓ past the end of the
            // history menu does
            Key::Named(NamedKey::ArrowDown) => {
                if !self.win.history.step_down() {
                    self.win.history.close();
                }
            }
            Key::Named(NamedKey::PageUp) => self.win.history.move_by(-8),
            Key::Named(NamedKey::PageDown) => self.win.history.move_by(8),
            Key::Named(NamedKey::Tab) => self.take_history(HistoryUse::Edit),
            // ⌘⏎, Ctrl+Enter off macOS
            Key::Named(NamedKey::Enter) if input::primary_only(mods) && !mods.shift_key() => {
                self.take_history(HistoryUse::RunInSplit)
            }
            Key::Named(NamedKey::Enter)
                if !mods.shift_key()
                    && !mods.alt_key()
                    && !mods.control_key()
                    && !mods.super_key() =>
            {
                self.take_history(HistoryUse::Run)
            }
            Key::Character(c) if mods.control_key() && c.eq_ignore_ascii_case("r") => {
                self.open_history()
            }
            _ => return false,
        }
        true
    }

    /// Use the selected history row: run it, put it on the command line, or
    /// run it in a new split beside the pane.
    pub(super) fn take_history(&mut self, how: HistoryUse) {
        if let Some(id) = self.active_pane_id()
            && self.refuse_read_only(id)
        {
            return;
        }
        let Some(command) = self.win.history.current_command().map(str::to_string) else {
            return;
        };
        self.win.history.close();
        match how {
            HistoryUse::RunInSplit => {
                let Some(target) = self.active_pane_id() else {
                    return;
                };
                // the query was only a search: this pane's line empties
                if let Some(p) = self
                    .win
                    .tabs
                    .get_mut(self.win.active)
                    .and_then(|t| t.active_mut())
                {
                    let len = p.editor.buffer.len();
                    p.editor.replace_range(0..len, "");
                }
                self.win.completion.close();
                let cwd = self
                    .win
                    .tabs
                    .get(self.win.active)
                    .and_then(|t| t.active())
                    .and_then(|p| p.session.local_cwd())
                    .map(std::path::PathBuf::from);
                let new = self.split_pane(target, Axis::Horizontal, cwd);
                self.pending_commands.insert(new, vec![command]);
            }
            HistoryUse::Edit | HistoryUse::Run => {
                if let Some(p) = self
                    .win
                    .tabs
                    .get_mut(self.win.active)
                    .and_then(|t| t.active_mut())
                {
                    let len = p.editor.buffer.len();
                    p.editor.replace_range(0..len, &command);
                }
                self.win.completion.close();
                if how == HistoryUse::Run {
                    self.handle_editor_key(EditorKey::Submit);
                } else {
                    self.update_completions();
                }
                self.blink_epoch = Instant::now();
            }
        }
    }

    /// Follow the command line: it is the history pane's query. The pane
    /// closes when the line is no longer the app's (a program took over).
    pub(super) fn sync_history(&mut self) {
        if !self.win.history.open {
            return;
        }
        let Some(p) = self.win.tabs.get(self.win.active).and_then(|t| t.active()) else {
            self.win.history.close();
            return;
        };
        if !Self::editor_visible(p)
            || self.win.history.pane != Some(p.session.id)
            || self.viewer_focused()
            || self.win.settings.open
            || self.win.palette.open
            || self.win.search.open
        {
            self.win.history.close();
        } else if p.editor.buffer != self.win.history.query {
            let q = p.editor.buffer.clone();
            self.win.history.filter(&q);
            self.search_results_if_wanted();
        }
    }

    /// ↑ / ↓ and the inline history menu (Warp): ↑ on the command line's
    /// first line opens it on the history lines that start with what is
    /// typed, the newest selected and previewed in the line; ↑ goes older,
    /// ↓ newer, and ↓ past the newest or Esc put the typed text back. ⏎
    /// runs the previewed line, ⇥ and → keep it to edit, any other key
    /// closes the menu and then acts on the line. Inside a multi-line
    /// command ↑ / ↓ move between its lines. `true` when the key was used
    /// up here.
    pub(super) fn history_menu_key(&mut self, key: &EditorKey) -> bool {
        let active = self.active_pane_id();
        self.drop_stray_history_menu();
        if self.win.completion.history_menu.is_some() {
            match key {
                EditorKey::HistoryUp => {
                    self.win.completion.history_older();
                    self.preview_history_line();
                }
                EditorKey::HistoryDown => {
                    if self.win.completion.history_newer() {
                        self.preview_history_line();
                    } else {
                        // back to typing: the ghost and the panel return
                        // (Esc dismisses them too); a panel opened as you
                        // type opens again
                        self.restore_typed_line();
                        self.edit_typed = true;
                        self.update_completions();
                    }
                }
                EditorKey::Dismiss => self.restore_typed_line(),
                EditorKey::Complete | EditorKey::Right => {
                    self.keep_history_preview();
                    self.update_completions();
                }
                // ⏎ runs the previewed line; typing edits it
                _ => {
                    self.keep_history_preview();
                    return false;
                }
            }
            self.blink_epoch = Instant::now();
            return true;
        }
        let up = match key {
            EditorKey::HistoryUp => true,
            EditorKey::HistoryDown => false,
            _ => return false,
        };
        // a panel asked for (Tab) keeps ↑ / ↓; ↓ into one opened as you type
        // makes it asked for, so ↑ walks it back
        if self.win.completion.open && (self.win.completion.asked || !up) {
            self.win.completion.asked = true;
            return false;
        }
        let Some(pane) = self
            .win
            .tabs
            .get_mut(self.win.active)
            .and_then(|t| t.active_mut())
        else {
            return false;
        };
        if pane.editor.line_vertical(!up) {
            self.win.completion.close();
            self.blink_epoch = Instant::now();
            return true;
        }
        if !up {
            return false;
        }
        let typed = pane.editor.buffer.clone();
        let cursor = pane.editor.cursor;
        // Rift's saved history first, ranked by this pane's directory
        let saved = self.command_history.snapshot();
        let ranked = pane
            .session
            .local_cwd()
            .map(|cwd| {
                let repo = rift_core::command_history::repo_of(&cwd);
                rift_core::command_history::ranked_matches(&saved, &typed, Some(&cwd), Some(&repo))
            })
            .unwrap_or_default();
        let mut lines = completion_view::history_matches(
            &ranked,
            &pane.editor.history,
            &self.shell_history,
            &typed,
        );
        // lines the ghost text's ✕ ignored are not offered here either (Warp)
        let ignored = self.ignored.snapshot();
        lines.retain(|l| !ignored.contains(l));
        if lines.is_empty() {
            return true;
        }
        // no completion answer in flight may reopen the panel over it
        self.completion_pending = None;
        self.completion_intent = None;
        self.win.completion.open_history_menu(lines, &typed, cursor);
        self.completion_pane = active;
        self.preview_history_line();
        self.blink_epoch = Instant::now();
        true
    }

    /// The history menu's selected line, previewed in the command line.
    fn preview_history_line(&mut self) {
        let Some(line) = self.win.completion.history_line().map(str::to_string) else {
            return;
        };
        if let Some(pane) = self
            .win
            .tabs
            .get_mut(self.win.active)
            .and_then(|t| t.active_mut())
        {
            // a preview is no edit: undo never walks through them
            pane.editor.preview_line(&line, line.len());
        }
    }

    /// Close the history menu and put back what was typed, the cursor where
    /// it was.
    fn restore_typed_line(&mut self) {
        let Some((typed, cursor)) = self.win.completion.take_typed() else {
            return;
        };
        if let Some(pane) = self
            .win
            .tabs
            .get_mut(self.win.active)
            .and_then(|t| t.active_mut())
        {
            pane.editor.preview_line(&typed, cursor);
        }
    }

    /// Close the history menu keeping the previewed line: ⌘Z then goes back
    /// to what was typed.
    fn keep_history_preview(&mut self) {
        let Some((typed, cursor)) = self.win.completion.take_typed() else {
            return;
        };
        if let Some(pane) = self
            .win
            .tabs
            .get_mut(self.win.active)
            .and_then(|t| t.active_mut())
        {
            pane.editor.keep_preview(&typed, cursor);
        }
    }

    /// A history menu whose pane lost the command line (another tab, pane
    /// or window took focus, a program took the pane over, or the composer
    /// opened) closes, and that pane gets back what was typed.
    pub(super) fn drop_stray_history_menu(&mut self) {
        let composing = self
            .win
            .tabs
            .get(self.win.active)
            .and_then(|t| t.active())
            .is_some_and(|p| p.composer.open);
        if self.win.completion.history_menu.is_none()
            || (self.win.editor_active
                && !composing
                && self.completion_pane == self.active_pane_id())
        {
            return;
        }
        let owner = self.completion_pane;
        let Some((typed, cursor)) = self.win.completion.take_typed() else {
            return;
        };
        if let Some(pane) =
            owner.and_then(|id| self.win.tabs.iter_mut().find_map(|t| t.pane_mut(id)))
        {
            pane.editor.preview_line(&typed, cursor);
        }
    }

    /// Recent connections: the connected devices, then `history.jsonl`,
    /// newest first, at most [`HISTORY_ROWS`].
    ///
    /// [`HISTORY_ROWS`]: crate::views::settings::HISTORY_ROWS
    pub(super) fn history_rows(
        &self,
        dir: &std::path::Path,
    ) -> Vec<crate::views::settings::HistoryRow> {
        use crate::views::prompt_chips::LocalTime;
        use crate::views::settings::{HISTORY_ROWS, HistoryRow};
        use rift_remote::registry::{self, Via};
        let via = |v: Via| match v {
            Via::Lan => "LAN",
            Via::Relay => "Relay",
        };
        let when = |t: std::time::SystemTime| {
            let l = LocalTime::at(t);
            format!("{} {}", l.date(), l.time24())
        };
        let mut rows: Vec<HistoryRow> = Vec::new();
        if let Some(st) = &self.remote.status {
            let mut live: Vec<_> = st.clients.iter().collect();
            live.sort_by_key(|c| std::cmp::Reverse(c.since));
            rows.extend(live.into_iter().map(|c| HistoryRow {
                name: c.name.clone(),
                detail: format!("{} · {} · connected", via(c.via), when(c.since)),
            }));
        }
        let all = registry::history(dir);
        for e in all.iter().rev() {
            if rows.len() >= HISTORY_ROWS {
                break;
            }
            let lasted =
                crate::remote::duration_text(e.end.duration_since(e.start).unwrap_or_default());
            let outcome = match e.reason.as_str() {
                "closed" | "stopped" | "forgotten" => lasted,
                "auth" => "refused: not paired".into(),
                "version" => "refused: other protocol version".into(),
                "handshake" => "handshake failed".into(),
                "busy" => "refused: too many connections".into(),
                "revoked" => format!("{lasted} · revoked"),
                "permission" => format!("{lasted} · permission changed"),
                "idle" => format!("{lasted} · timed out"),
                "too_slow" => format!("{lasted} · too slow"),
                "too_large" | "bad_request" => format!("{lasted} · protocol error"),
                _ => format!("{lasted} · connection lost"),
            };
            rows.push(HistoryRow {
                name: e.name.clone().unwrap_or_else(|| "Unknown device".into()),
                detail: format!(
                    "{} · {} · {} · {outcome}",
                    via(e.via),
                    e.address,
                    when(e.start)
                ),
            });
        }
        rows.truncate(HISTORY_ROWS);
        rows
    }
}
