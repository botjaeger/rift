//! The command line: its keys, vim, carets, submitting to panes.

use super::*;

/// How `pane`'s program wants keys encoded.
pub(super) fn key_encoding(pane: &PaneState, option_as_meta: bool) -> input::KeyEncoding {
    use rift_pty::alacritty_terminal::term::TermMode;
    let mode = *pane.session.term.lock().mode();
    input::KeyEncoding {
        app_cursor: mode.contains(TermMode::APP_CURSOR),
        option_as_meta,
        kitty_flags: crate::keyboard::flags_from_mode(mode),
    }
}

/// Whether `pane`'s program enabled bracketed paste (DECSET 2004).
pub(super) fn bracketed_paste_on(pane: &PaneState) -> bool {
    use rift_pty::alacritty_terminal::term::TermMode;
    pane.session
        .term
        .lock()
        .mode()
        .contains(TermMode::BRACKETED_PASTE)
}

/// The bytes that run `cmd` at `pane`'s prompt. Several lines go as one
/// bracketed paste the shell accepts as one buffer (one command, one block);
/// typed line by line the shell would run each alone, a block apiece.
fn command_bytes(pane: &PaneState, cmd: &str) -> Vec<u8> {
    // Windows: Enter is CR (ConPTY reads LF as Ctrl+J, which PowerShell and
    // cmd do not run)
    let enter = if cfg!(windows) { b'\r' } else { b'\n' };
    let mut b = if pane.shell_kind() == rift_core::shell_env::ShellKind::Cmd {
        // no command of several lines there: each runs in turn
        let commands = rift_core::block::cmd_commands(cmd).join("\r");
        commands.replace('\n', "\r").into_bytes()
    } else if cmd.contains('\n') && bracketed_paste_on(pane) {
        input::bracketed_paste(cmd)
    } else {
        cmd.as_bytes().to_vec()
    };
    b.push(enter);
    // Git Bash: MSYS can lose the first byte that reaches it after a prompt.
    // Ctrl+E (to the line's end) does nothing there, lost or not
    if cfg!(windows) && rift_core::profiles::basename(&pane.program).eq_ignore_ascii_case("bash") {
        b.insert(0, 0x05);
    }
    b
}

/// An edit or motion run at one caret ([`caret_key`]).
type CaretOp = Box<dyn Fn(&mut crate::state::EditorState)>;

/// What an editor key does at one caret, for keys that act at every caret
/// (multi-cursor); `None` for the rest.
fn caret_key(key: &EditorKey, pairs: bool) -> Option<CaretOp> {
    use crate::state::EditorState as E;
    Some(match key.clone() {
        EditorKey::Insert(s) if pairs => Box::new(move |e: &mut E| e.insert_with_pairs(&s)),
        EditorKey::Insert(s) => Box::new(move |e: &mut E| e.insert(&s)),
        EditorKey::Left => Box::new(E::left),
        EditorKey::Right => Box::new(E::right),
        EditorKey::Home => Box::new(E::home),
        EditorKey::End => Box::new(E::end),
        EditorKey::WordLeft => Box::new(E::word_left),
        EditorKey::WordRight => Box::new(E::word_right),
        EditorKey::Backspace if pairs => Box::new(E::backspace_with_pairs),
        EditorKey::Backspace => Box::new(E::backspace),
        EditorKey::Delete => Box::new(E::delete),
        EditorKey::DeleteWordBack => Box::new(E::delete_word_back),
        EditorKey::DeleteWordForward => Box::new(E::delete_word_forward),
        EditorKey::KillToEnd => Box::new(E::kill_to_end),
        EditorKey::KillToStart => Box::new(E::kill_to_start),
        EditorKey::SelectLeft => Box::new(|e: &mut E| e.extend(E::mv_left)),
        EditorKey::SelectRight => Box::new(|e: &mut E| e.extend(E::mv_right)),
        EditorKey::SelectWordLeft => Box::new(|e: &mut E| e.extend(E::mv_word_left)),
        EditorKey::SelectWordRight => Box::new(|e: &mut E| e.extend(E::mv_word_right)),
        EditorKey::SelectHome => Box::new(|e: &mut E| e.extend(E::mv_home)),
        EditorKey::SelectEnd => Box::new(|e: &mut E| e.extend(E::mv_end)),
        _ => return None,
    })
}

impl App {
    pub(super) fn handle_editor_key(&mut self, key: EditorKey) {
        // a read-only pane: moves only (⌥., subword and ⌃U edits come here
        // as app actions, past the key guard in `on_key`)
        if pane_life::edits_command_line(&key)
            && let Some(id) = self.active_pane_id()
            && self.refuse_read_only(id)
        {
            return;
        }
        // the rich-input composer: editing only, its submit sends
        if let Some(id) = self.composing_pane() {
            self.composer_editor_key(id, key);
            return;
        }
        if self.history_menu_key(&key) {
            return;
        }
        // an offered correction is accepted with → / Tab / End in an empty editor
        if matches!(key, EditorKey::Right | EditorKey::Complete | EditorKey::End)
            && let Some(pane) = self
                .win
                .tabs
                .get_mut(self.win.active)
                .and_then(|t| t.active_mut())
            && pane.editor.buffer.is_empty()
            && let Some(fix) = pane.correction.take()
        {
            pane.editor.insert(&fix);
            self.update_completions();
            self.blink_epoch = Instant::now();
            return;
        }
        // alias expansion (Warp): Space right after an alias in command
        // position replaces it with its definition
        if key == EditorKey::Insert(" ".into())
            && self.config.alias_expansion
            && let Some(env) = self.shell_env.clone()
            && let Some(pane) = self
                .win
                .tabs
                .get_mut(self.win.active)
                .and_then(|t| t.active_mut())
            && pane.editor.selection().is_none()
            && let Some((range, expansion)) =
                env.expand_alias_at(&pane.editor.buffer, pane.editor.cursor)
        {
            pane.editor.replace_range(range, &expansion);
        }
        // Escape cancels a request in flight: its late answer is dropped
        // and can neither reopen the menu nor run a deferred Tab
        if key == EditorKey::Dismiss {
            self.completion_pending = None;
            self.completion_intent = None;
        }
        // completion popup intercepts navigation keys
        if self.win.completion.open {
            match key {
                EditorKey::HistoryUp => {
                    self.win.completion.selected = self.win.completion.selected.saturating_sub(1);
                    self.blink_epoch = Instant::now();
                    return;
                }
                EditorKey::HistoryDown => {
                    if self.win.completion.selected + 1 < self.win.completion.items.len() {
                        self.win.completion.selected += 1;
                    }
                    self.blink_epoch = Instant::now();
                    return;
                }
                // ⏎ accepts the selected row (as you type: unless the line
                // already holds it, then it runs)
                EditorKey::Submit => {
                    let selected = self
                        .win
                        .completion
                        .items
                        .get(self.win.completion.selected)
                        .filter(|c| c.source != "hint")
                        .map(|c| c.insert.clone());
                    let typed = self.menu_span().and_then(|(start, _)| {
                        let p = self.win.tabs.get(self.win.active)?.active()?;
                        p.editor.buffer.get(start..).map(str::to_string)
                    });
                    let _syntax = self.pane_syntax();
                    if rift_core::completion::enter_accepts(
                        self.config.completions_open_while_typing,
                        typed.as_deref().unwrap_or_default(),
                        selected.as_deref(),
                    ) {
                        self.accept_selected();
                        self.blink_epoch = Instant::now();
                        return;
                    }
                    self.win.completion.close_menu();
                }
                EditorKey::PrevCompletion => {
                    self.win.completion.select_prev();
                    self.blink_epoch = Instant::now();
                    return;
                }
                _ => {}
            }
        }
        // Esc closes the menu and clears the ghost text (vim: the ghost only
        // in Normal mode; Insert's Esc goes to Normal first)
        if key == EditorKey::Dismiss {
            let insert = self
                .win
                .tabs
                .get(self.win.active)
                .and_then(|t| t.active())
                .is_some_and(|p| p.editor.vim_mode() == Some(crate::vim::VimMode::Insert));
            let was_open = self.win.completion.open;
            self.win.completion.close_menu();
            if !insert {
                self.win.completion.ghost.clear();
                // an answer still in flight for this line would bring them
                // back: the line is dismissed until the next edit
            }
            if was_open {
                return;
            }
        }
        if key == EditorKey::Complete {
            self.tab_key();
            self.blink_epoch = Instant::now();
            return;
        }
        if key == EditorKey::OpenCompletions {
            // ⌃Space opens the completions, also where Tab takes the ghost
            // text
            if !self.win.completion.open {
                self.open_completions();
            }
            self.blink_epoch = Instant::now();
            return;
        }
        if key == EditorKey::HistorySearch {
            self.open_history();
            return;
        }
        if key == EditorKey::PrevCompletion {
            return;
        }
        if key == EditorKey::AcceptGhostWord {
            self.accept_ghost_word();
            self.blink_epoch = Instant::now();
            return;
        }
        // at the end of the line (Warp): → ⌃F ⌃E ⌘→ take the whole ghost,
        // ⌥→ one word of it, ⌃⌥→ one subword; elsewhere they move
        let part = match key {
            EditorKey::Right | EditorKey::End => Some(GhostPart::All),
            EditorKey::WordRight => Some(GhostPart::Word),
            EditorKey::SubwordRight => Some(GhostPart::Subword),
            _ => None,
        };
        if let Some(part) = part
            && self.accept_ghost(part)
        {
            return;
        }

        let Some(id) = self
            .win
            .tabs
            .get(self.win.active)
            .and_then(|t| t.active())
            .map(|p| p.session.id)
        else {
            return;
        };
        // typing (an as-you-type menu opens on these edits only)
        self.edit_typed = matches!(
            key,
            EditorKey::Insert(_)
                | EditorKey::Backspace
                | EditorKey::Delete
                | EditorKey::DeleteWordBack
                | EditorKey::DeleteWordForward
        );
        self.editor_key_on(id, key, true);
        self.edit_typed = false;
    }

    /// Add a caret (Ctrl-⇧-↑ / ↓, Ctrl-G) in the active pane's command line;
    /// vim mode keeps one cursor.
    pub(super) fn add_caret(&mut self, how: AppAction) {
        if !self.win.editor_active {
            return;
        }
        let Some(pane) = self
            .win
            .tabs
            .get_mut(self.win.active)
            .and_then(|t| t.active_mut())
        else {
            return;
        };
        if pane.editor.vim_enabled() {
            return;
        }
        match how {
            AppAction::AddCursorAbove => pane.editor.add_caret_vertical(false),
            AppAction::AddCursorBelow => pane.editor.add_caret_vertical(true),
            _ => pane.editor.add_next_occurrence(),
        }
        self.win.completion.close();
        self.blink_epoch = Instant::now();
        if let Some(w) = &self.win.window {
            w.request_redraw();
        }
    }

    /// Apply `key` to pane `id`'s command editor (what is the pane's own:
    /// editing, history, submit, ^C, ^D, ^L), then to its synchronized
    /// siblings. `active`: the pane the desktop types into, whose completion
    /// menu and cursor blink follow (the remote input of another pane
    /// leaves them alone).
    pub(super) fn editor_key_on(&mut self, id: PaneId, key: EditorKey, active: bool) {
        let autocomplete_pairs = self.config.autocomplete_pairs;
        let mut submitted: Option<(PaneId, String)> = None;
        let mut signal: Option<(PaneId, &'static [u8])> = None;
        let mut cut: Option<String> = None;
        // a read-only pane's command line takes moves only (an action's
        // `send`, a phone's input and the keys alike): a refused submit
        // must not become the next block's command
        if pane_life::edits_command_line(&key) && self.refuse_read_only(id) {
            return;
        }
        let Some(pane) = self.find_tab_of_pane(id).and_then(|(_, t)| t.pane_mut(id)) else {
            return;
        };
        let mut edited = true;
        // several carets (multi-cursor): edits and motions act at each, Esc
        // goes back to one; the rest (submit, history, completion) use the
        // primary caret
        let multi = pane.editor.has_extra()
            && match &key {
                EditorKey::Dismiss => {
                    pane.editor.collapse_carets();
                    edited = false;
                    false
                }
                EditorKey::Cut => {
                    let mut parts = Vec::new();
                    pane.editor
                        .at_each_caret(|e| parts.extend(e.cut_selection()));
                    parts.reverse();
                    cut = (!parts.is_empty()).then(|| parts.join("\n"));
                    true
                }
                k => {
                    let per_caret = caret_key(k, autocomplete_pairs);
                    if let Some(op) = &per_caret {
                        pane.editor.at_each_caret(|e| op(e));
                    }
                    per_caret.is_some()
                }
            };
        // Meta+. again cycles to older commands; any other key ends that
        if key != EditorKey::InsertLastArg {
            pane.editor.last_arg = None;
        }
        match key {
            _ if multi || !edited => {}
            EditorKey::Cut => cut = pane.editor.cut_selection(),
            EditorKey::InsertLastArg => {
                let ed = &mut pane.editor;
                // the word inserted last, still right before the cursor
                let prev = ed
                    .last_arg
                    .take()
                    .filter(|(_, r)| r.end == ed.cursor && ed.anchor.is_none());
                let depth = prev.as_ref().map_or(0, |(d, _)| d + 1);
                let word = ed
                    .history
                    .iter()
                    .rev()
                    .filter_map(|c| rift_core::editing::last_word(c))
                    .nth(depth)
                    .map(str::to_string);
                match (word, prev) {
                    (Some(w), Some((_, r))) => {
                        let start = r.start;
                        ed.replace_range(r, &w);
                        ed.last_arg = Some((depth, start..start + w.len()));
                    }
                    (Some(w), None) => {
                        ed.insert(&w);
                        ed.last_arg = Some((0, ed.cursor - w.len()..ed.cursor));
                    }
                    // no older command: the word stays
                    (None, prev) => {
                        ed.last_arg = prev;
                        edited = false;
                    }
                }
            }
            EditorKey::SubwordLeft => {
                let ed = &mut pane.editor;
                ed.anchor = None;
                ed.cursor = rift_core::editing::subword_left(&ed.buffer, ed.cursor);
            }
            EditorKey::SubwordRight => {
                let ed = &mut pane.editor;
                ed.anchor = None;
                ed.cursor = rift_core::editing::subword_right(&ed.buffer, ed.cursor);
            }
            EditorKey::SelectLeft => pane.editor.extend(crate::state::EditorState::mv_left),
            EditorKey::SelectRight => pane.editor.extend(crate::state::EditorState::mv_right),
            EditorKey::SelectWordLeft => {
                pane.editor.extend(crate::state::EditorState::mv_word_left)
            }
            EditorKey::SelectWordRight => {
                pane.editor.extend(crate::state::EditorState::mv_word_right)
            }
            EditorKey::SelectHome => pane.editor.extend(crate::state::EditorState::mv_home),
            EditorKey::SelectEnd => pane.editor.extend(crate::state::EditorState::mv_end),
            EditorKey::Insert(s) if autocomplete_pairs => pane.editor.insert_with_pairs(&s),
            EditorKey::Insert(s) => pane.editor.insert(&s),
            EditorKey::Left => pane.editor.left(),
            EditorKey::Right => pane.editor.right(),
            EditorKey::Home => pane.editor.home(),
            EditorKey::End => pane.editor.end(),
            EditorKey::WordLeft => pane.editor.word_left(),
            EditorKey::WordRight => pane.editor.word_right(),
            EditorKey::Backspace if autocomplete_pairs => pane.editor.backspace_with_pairs(),
            EditorKey::Backspace => pane.editor.backspace(),
            EditorKey::Delete => pane.editor.delete(),
            EditorKey::DeleteWordBack => pane.editor.delete_word_back(),
            EditorKey::DeleteWordForward => pane.editor.delete_word_forward(),
            EditorKey::KillToEnd => pane.editor.kill_to_end(),
            EditorKey::KillToStart => pane.editor.kill_to_start(),
            EditorKey::Undo => pane.editor.undo(),
            EditorKey::Redo => pane.editor.redo(),
            EditorKey::ClearLine => {
                // ⌃U (Warp): the cleared text goes to the clipboard first
                if active && !pane.editor.buffer.is_empty() {
                    cut = Some(pane.editor.buffer.clone());
                }
                pane.editor.clear();
            }
            EditorKey::ClearScreen => {
                // shell-driven repaint: blocks and scrollback survive (⌘K is
                // the full app-side clear)
                pane.session.blocks.lock().unwrap().expect_answer();
                pane.session.write(b"\x0c");
                pane.view_offset = 0;
                edited = false;
            }
            EditorKey::HistoryUp => pane.editor.history_up(),
            EditorKey::HistoryDown => pane.editor.history_down(),
            EditorKey::Dismiss
            | EditorKey::Complete
            | EditorKey::PrevCompletion
            | EditorKey::OpenCompletions
            | EditorKey::HistorySearch
            | EditorKey::AcceptGhostWord => edited = false,
            // nothing to run (Warp): no empty block, and no bare shell
            // prompt line from shells that skip their hooks for it
            EditorKey::Submit if pane.editor.buffer.trim().is_empty() => {
                pane.view_offset = 0;
                edited = false;
            }
            // the shell is still starting (no prompt yet): the command runs
            // at its first prompt (`take_typed_ahead`), never as raw bytes
            // the shell would echo and keep for itself
            EditorKey::Submit if pane.session.blocks.lock().unwrap().last().is_none() => {
                pane.submit_when_ready = true;
                edited = false;
            }
            EditorKey::Submit => {
                pane.correction = None;
                let cmd = pane.editor.submit();
                pane.view_offset = 0;
                pane.selected_block = None;
                // stamp prompt-time context onto the block for its header
                let cwd = pane.session.cwd.lock().unwrap().clone();
                let branch = pane.git.as_ref().map(|g| g.branch.clone());
                stamp_submit(pane, cwd, branch, &cmd);
                pane.prepare_program_grid();
                pane.session.write(&command_bytes(pane, &cmd));
                submitted = Some((pane.session.id, cmd));
                edited = false;
            }
            EditorKey::Interrupt => {
                pane.editor.clear();
                pane.session.blocks.lock().unwrap().expect_answer();
                pane.session.write(b"\x03");
                signal = Some((pane.session.id, b"\x03"));
                edited = false;
            }
            EditorKey::Eof => {
                if pane.editor.buffer.is_empty() {
                    pane.session.blocks.lock().unwrap().expect_answer();
                    pane.session.write(b"\x04");
                    signal = Some((pane.session.id, b"\x04"));
                }
                edited = false;
            }
        }
        if active && (submitted.is_some() || signal.is_some()) {
            self.win.completion.close();
        }
        if let Some(text) = cut {
            self.copy_to_clipboard(text);
        }
        if let Some((id, bytes)) = signal {
            self.write_synced(id, bytes, true);
        }
        if let Some((id, cmd)) = submitted {
            // a command run again is suggested again (Warp)
            self.ignored.remove(&cmd);
            self.note_subshell(id, &cmd);
            self.submit_synced(id, &cmd);
        }
        if edited {
            if let Some(pane) = self.find_tab_of_pane(id).and_then(|(_, t)| t.pane_mut(id)) {
                pane.clear_selection();
                pane.selected_block = None; // typing returns focus to the input
                pane.correction = None;
            }
            if active {
                self.update_completions();
            }
        }
        if active {
            self.blink_epoch = Instant::now(); // cursor solid while editing
        }
    }

    /// Synchronized inputs: a command submitted in `id` runs in every pane
    /// of its tab, but only in siblings at a prompt (a pane running vim or
    /// another program would receive the command as keystrokes).
    pub(super) fn submit_synced(&mut self, id: PaneId, cmd: &str) {
        if let Some((_, tab)) = self.find_tab_of_pane(id) {
            tab.start_clock(cmd);
        }
        let ready = self.synced_siblings(id, true);
        let busy = self.input_targets(id).len() - 1 - ready.len();
        for other in ready {
            self.submit_to(other, cmd);
        }
        if busy > 0 {
            self.toast(format!(
                "Not sent to {busy} synchronized pane{} running a program",
                if busy == 1 { "" } else { "s" }
            ));
        }
    }

    /// Panes that receive input typed into `pane` (itself, plus every other
    /// pane of its tab while synchronized inputs are on).
    fn input_targets(&self, pane: PaneId) -> Vec<PaneId> {
        match self.win.tabs.iter().find(|t| t.pane(pane).is_some()) {
            Some(t) if t.sync_inputs => {
                let mut ids = vec![pane];
                // a read-only sibling is left out of the mirror
                ids.extend(
                    t.panes
                        .iter()
                        .filter(|p| !p.session.read_only())
                        .map(|p| p.session.id)
                        .filter(|id| *id != pane),
                );
                ids
            }
            _ => vec![pane],
        }
    }

    /// Synchronized siblings of `pane` in one input mode: `at_prompt` picks
    /// panes whose owned editor is live (they take submitted commands),
    /// else panes running a raw program (they take raw keys and pastes).
    /// A pane never receives input meant for the other mode.
    fn synced_siblings(&self, pane: PaneId, at_prompt: bool) -> Vec<PaneId> {
        let Some(tab) = self.win.tabs.iter().find(|t| t.pane(pane).is_some()) else {
            return Vec::new();
        };
        self.input_targets(pane)
            .into_iter()
            .skip(1)
            .filter(|id| {
                tab.pane(*id)
                    .is_some_and(|p| Self::editor_visible(p) == at_prompt)
            })
            .collect()
    }

    /// Recipients of raw input typed into `pane`: itself, then its raw
    /// synchronized siblings.
    pub(super) fn raw_targets(&self, pane: PaneId) -> Vec<PaneId> {
        let mut targets = vec![pane];
        targets.extend(self.synced_siblings(pane, false));
        targets
    }

    /// Byte offset in the active editor under the mouse (mono font: the
    /// column is found by measuring the row's shaped prefix widths).
    pub(super) fn editor_offset_at_mouse(&mut self, pane_id: PaneId) -> Option<usize> {
        let (text_x, input_y) = self.win.editor_anchor;
        let (mx, my) = self.win.mouse;
        let buffer = self
            .win
            .tabs
            .get(self.win.active)?
            .pane(pane_id)?
            .editor
            .buffer
            .clone();
        let rows = editor::wrap_rows(&buffer, self.win.editor_cols);
        let row = (((my - input_y) / editor::LINE_H).floor().max(0.0) as usize).min(rows.len() - 1);
        let row_start = rows[row].start;
        let line = &buffer[rows[row].clone()];
        let engine = self.text.as_mut()?;
        let mut col = line.graphemes(true).count();
        let mut prev = 0.0f32;
        for (i, (bi, cluster)) in line.grapheme_indices(true).enumerate() {
            let w = engine.measure(
                &line[..bi + cluster.len()],
                editor::FONT_SIZE,
                rift_renderer::mono_family(),
                rift_renderer::glyphon::Weight::NORMAL,
            );
            if mx - text_x < (prev + w) / 2.0 {
                col = i;
                break;
            }
            prev = w;
        }
        let within = line
            .grapheme_indices(true)
            .nth(col)
            .map(|(i, _)| i)
            .unwrap_or(line.len());
        Some(row_start + within)
    }

    /// Mouse press in a pane's editor: focus it, then place the cursor
    /// (double-click selects a word, triple-click the whole command, Shift
    /// extends the selection).
    pub(super) fn click_editor(&mut self, pane_id: PaneId, clicks: u8) {
        if let Some(tab) = self.win.tabs.get_mut(self.win.active)
            && tab.active_pane != pane_id
        {
            if let Some(prev) = tab.active_mut() {
                prev.selected_block = None;
            }
            tab.active_pane = pane_id;
            return; // first click only focuses; geometry is the old pane's
        }
        let shift = self.win.modifiers.shift_key();
        let Some(offset) = self.editor_offset_at_mouse(pane_id) else {
            return;
        };
        let Some(pane) = self
            .win
            .tabs
            .get_mut(self.win.active)
            .and_then(|t| t.pane_mut(pane_id))
        else {
            return;
        };
        pane.clear_selection();
        pane.selected_block = None;
        let e = &mut pane.editor;
        let add = if cfg!(target_os = "macos") {
            self.win.modifiers.super_key()
        } else {
            self.win.modifiers.alt_key()
        };
        if add && clicks == 1 && !e.vim_enabled() {
            e.add_caret_at(offset);
            self.win.completion.close();
            self.blink_epoch = Instant::now();
            return;
        }
        match clicks {
            2 => {
                let is_word = |g: &str| g.chars().next().is_some_and(|c| !c.is_whitespace());
                let start = e.buffer[..offset]
                    .grapheme_indices(true)
                    .rev()
                    .take_while(|(_, g)| is_word(g))
                    .last()
                    .map(|(i, _)| i)
                    .unwrap_or(offset);
                let end = e.buffer[offset..]
                    .grapheme_indices(true)
                    .find(|(_, g)| !is_word(g))
                    .map(|(i, _)| offset + i)
                    .unwrap_or(e.buffer.len());
                e.click_to(start, false);
                e.click_to(end, true);
            }
            3 => e.select_all(),
            _ => e.click_to(offset, shift),
        }
        self.win.completion.close();
        self.blink_epoch = Instant::now();
    }

    pub(super) fn drag_editor(&mut self, pane_id: PaneId) {
        let Some(offset) = self.editor_offset_at_mouse(pane_id) else {
            return;
        };
        if let Some(pane) = self
            .win
            .tabs
            .get_mut(self.win.active)
            .and_then(|t| t.pane_mut(pane_id))
        {
            pane.editor.click_to(offset, true);
        }
    }

    /// Mirror raw bytes typed into `pane` to its synchronized siblings
    /// (`skip_self`: the caller already wrote to `pane`).
    pub(super) fn write_synced(&mut self, pane: PaneId, bytes: &[u8], skip_self: bool) {
        let targets = self.input_targets(pane);
        for id in targets.into_iter().skip(usize::from(skip_self)) {
            if let Some((_, tab)) = self.find_tab_of_pane(id)
                && let Some(p) = tab.pane_mut(id)
            {
                if skip_self && bytes == b"\x03" {
                    p.editor.clear();
                }
                p.view_offset = 0;
                p.session.write(bytes);
            }
        }
    }

    /// Run `cmd` in pane `id` at its prompt: history, prompt-time context,
    /// then the bytes (used by submit, re-run, palette and synced inputs).
    pub(super) fn submit_to(&mut self, id: PaneId, cmd: &str) {
        let Some((_, tab)) = self.find_tab_of_pane(id) else {
            return;
        };
        let Some(pane) = tab.pane_mut(id) else { return };
        // a read-only pane refuses the line (the session flags it for the
        // toast); stamping it would label the next block with it
        if pane.session.read_only() {
            pane.session.write(cmd.as_bytes());
            return;
        }
        tab.start_clock(cmd);
        let Some(pane) = tab.pane_mut(id) else { return };
        if !cmd.trim().is_empty() && pane.editor.history.last().map(String::as_str) != Some(cmd) {
            Arc::make_mut(&mut pane.editor.history).push(cmd.to_string());
        }
        pane.view_offset = 0;
        pane.selected_block = None;
        let cwd = pane.session.cwd.lock().unwrap().clone();
        let branch = pane.git.as_ref().map(|g| g.branch.clone());
        stamp_submit(pane, cwd, branch, cmd);
        pane.prepare_program_grid();
        pane.session.write(&command_bytes(pane, cmd));
    }

    /// Text committed by the input method (or any composed text): routed
    /// exactly like typed characters.
    pub(crate) fn commit_text(
        &mut self,
        text: &str,
        event_loop: &ActiveEventLoop,
        window: &Window,
    ) {
        self.win.preedit.clear();
        if text.is_empty() {
            return;
        }
        let mut press = input::KeyPress::new(
            winit::keyboard::Key::Character(text.into()),
            Some(text.to_string()),
            None,
        );
        press.committed = true;
        let saved = self.win.modifiers;
        self.win.modifiers = ModifiersState::empty();
        self.on_key(&press, event_loop, window);
        self.win.modifiers = saved;
        window.request_redraw();
    }

    /// Vim modal editing: route the key through the editor's vim state
    /// first. Returns true when vim consumed it.
    pub(super) fn vim_intercept(&mut self, event: &input::KeyPress) -> bool {
        use crate::vim::{VimKey, VimMode, VimOutcome};
        use winit::keyboard::{Key, NamedKey};
        let mods = self.win.modifiers;
        // ⌃R outside Insert is vim's redo (in Insert: history search)
        let ctrl_r = mods.control_key()
            && !mods.super_key()
            && !mods.alt_key()
            && matches!(&event.logical_key, Key::Character(s) if s.eq_ignore_ascii_case("r"));
        if (mods.super_key() || mods.control_key() || mods.alt_key()) && !ctrl_r {
            return false;
        }
        let clip_unnamed = self.config.vim_clipboard.trim() == "unnamed";
        let Some(pane) = self
            .win
            .tabs
            .get_mut(self.win.active)
            .and_then(|t| t.active_mut())
        else {
            return false;
        };
        if !pane.editor.vim_enabled() {
            return false;
        }
        let is_escape = matches!(event.logical_key, Key::Named(NamedKey::Escape));
        // Esc closes the completion menu before it changes modes
        if self.win.completion.open && is_escape {
            return false;
        }
        // insert mode: only Esc is vim's; everything else keeps the normal
        // editor path (history, completions)
        if pane.editor.vim_mode() == Some(VimMode::Insert) && !is_escape {
            return false;
        }
        // Normal mode on the last character: `l` and `$` take the whole
        // ghost text, `w` and `e` one word of it (Warp)
        if pane.editor.vim.as_ref().is_some_and(|v| v.normal_idle())
            && let Key::Character(c) = &event.logical_key
            && let Some(part) = match c.as_str() {
                "l" | "$" => Some(GhostPart::All),
                "w" | "e" => Some(GhostPart::Word),
                _ => None,
            }
            && self.accept_ghost(part)
        {
            return true;
        }
        let Some(pane) = self
            .win
            .tabs
            .get_mut(self.win.active)
            .and_then(|t| t.active_mut())
        else {
            return false;
        };
        let before = (pane.editor.vim_mode(), pane.editor.buffer.clone());
        let key = match &event.logical_key {
            _ if ctrl_r => VimKey::Redo,
            Key::Named(NamedKey::Escape) => VimKey::Escape,
            Key::Named(NamedKey::Enter) if !mods.shift_key() => VimKey::Enter,
            Key::Named(NamedKey::Backspace) => VimKey::Backspace,
            Key::Named(NamedKey::ArrowLeft) => VimKey::Left,
            Key::Named(NamedKey::ArrowRight) => VimKey::Right,
            Key::Named(NamedKey::ArrowUp) => VimKey::Up,
            Key::Named(NamedKey::ArrowDown) => VimKey::Down,
            Key::Named(NamedKey::Space) => VimKey::Char(' '),
            Key::Character(s) => {
                let mut cs = s.chars();
                match (cs.next(), cs.next()) {
                    (Some(c), None) => VimKey::Char(c),
                    _ => return false,
                }
            }
            _ => return false,
        };
        // the system clipboard for "+ / "* (and `vim_clipboard`): read
        // only for a key that may put it, written after any key that set it
        let reads = pane.editor.vim_key_reads_clipboard(key, clip_unnamed);
        let clip_in = if reads { self.clipboard_text() } else { None };
        let Some(pane) = self
            .win
            .tabs
            .get_mut(self.win.active)
            .and_then(|t| t.active_mut())
        else {
            return false;
        };
        pane.editor.vim_set_clipboard(clip_unnamed, clip_in);
        let outcome = pane.editor.vim_key(key);
        if let Some(text) = pane.editor.vim_take_clipboard() {
            self.copy_to_clipboard(text);
        }
        let Some(pane) = self
            .win
            .tabs
            .get_mut(self.win.active)
            .and_then(|t| t.active_mut())
        else {
            return true;
        };
        match outcome {
            VimOutcome::PassThrough => false,
            VimOutcome::Consumed => {
                pane.clear_selection();
                pane.selected_block = None;
                // completions follow typing in Insert only: a menu opened
                // in Normal/Replace would take the Esc meant for the mode
                if pane.editor.vim_mode() == Some(VimMode::Insert) {
                    self.update_completions();
                } else {
                    // the ghost text stays while the line does (Insert's Esc
                    // to Normal keeps it); Esc in Normal clears it (Warp)
                    let cleared = before.1 != pane.editor.buffer
                        || (is_escape && before.0 != Some(VimMode::Insert));
                    if cleared {
                        self.win.completion.close();
                    } else {
                        self.win.completion.close_menu();
                    }
                    self.completion_pending = None;
                    self.completion_intent = None;
                }
                self.blink_epoch = Instant::now();
                true
            }
            VimOutcome::Submit => {
                self.handle_editor_key(EditorKey::Submit);
                true
            }
            VimOutcome::HistoryUp => {
                self.handle_editor_key(EditorKey::HistoryUp);
                true
            }
            VimOutcome::HistoryDown => {
                self.handle_editor_key(EditorKey::HistoryDown);
                true
            }
        }
    }
}
