//! Key presses, routed to the surface that has the keyboard.

use super::*;

/// Space or Enter: presses a keyboard-focused control (Space can arrive as
/// a character).
pub(super) fn press_key(key: &winit::keyboard::Key) -> bool {
    use winit::keyboard::{Key, NamedKey};
    match key {
        Key::Named(NamedKey::Space | NamedKey::Enter) => true,
        Key::Character(c) => c.as_str() == " ",
        _ => false,
    }
}

/// `App::option_meta` over explicit state: `(left, right)` held, and each
/// key's Meta setting.
pub(super) fn option_meta((left, right): (bool, bool), left_meta: bool, right_meta: bool) -> bool {
    if !left && !right {
        return left_meta;
    }
    (left && left_meta) || (right && right_meta)
}

impl App {
    /// One key press (real or scripted). Routes overlays, app actions,
    /// the owned editor and raw PTY passthrough.
    pub(crate) fn on_key(
        &mut self,
        event: &input::KeyPress,
        event_loop: &ActiveEventLoop,
        window: &Window,
    ) {
        // Windows' AltGr arrives as Ctrl+Alt: a character it typed (€, ą) is
        // text for every handler, so they see the press without Ctrl+Alt
        let held = self.win.modifiers;
        let altgr = input::altgr_typed(
            rift_core::keybindings::Platform::current(),
            held,
            event.unmodified.as_ref(),
            &event.logical_key,
            event.text.as_deref(),
        );
        if altgr {
            self.win.modifiers = input::without_altgr(held);
        }
        self.on_key_held(event, event_loop, window);
        if altgr && self.win.modifiers == input::without_altgr(held) {
            self.win.modifiers = held;
        }
    }

    fn on_key_held(
        &mut self,
        event: &input::KeyPress,
        event_loop: &ActiveEventLoop,
        window: &Window,
    ) {
        if !event.released {
            self.hide_tooltip(window);
            // any key but ⇧⌘I itself puts the inspector's card away
            let inspect = input::app_action(event, self.win.modifiers, &self.keymap)
                == Some(AppAction::InspectCommand);
            // ⇧ and ⌘ pressed on the way to ⇧⌘I arrive as keys of their own
            let modifier = matches!(
                event.logical_key,
                winit::keyboard::Key::Named(
                    winit::keyboard::NamedKey::Shift
                        | winit::keyboard::NamedKey::Control
                        | winit::keyboard::NamedKey::Alt
                        | winit::keyboard::NamedKey::Super
                        | winit::keyboard::NamedKey::Meta
                )
            );
            if !inspect && !modifier {
                self.win.inspect_pinned = false;
            }
            // a chord (⌘C) is not a hold: no tab numbers until released
            if !modifier {
                self.spoil_hints();
            }
        }
        // Esc while dragging: a tab springs back to where it was pressed, a
        // pane stays where it is
        if matches!(
            event.logical_key,
            winit::keyboard::Key::Named(winit::keyboard::NamedKey::Escape)
        ) && (self.win.tab_drag.is_some_and(|d| d.live)
            || self.win.pane_drag.as_ref().is_some_and(|d| d.live))
        {
            if let Some(d) = self.win.tab_drag.take() {
                let tab = self.win.tabs.remove(d.index);
                let to = d.origin.min(self.win.tabs.len());
                self.win.tabs.insert(to, tab);
                self.win.active = to;
                self.save_session();
            }
            // a pane drag that opened another tab goes back to the pane's own
            if let Some(d) = self.win.pane_drag.take()
                && d.from_tab != self.win.active
                && d.from_tab < self.win.tabs.len()
            {
                self.switch_tab(d.from_tab);
            }
            self.update_cursor_icon(window);
            window.request_redraw();
            return;
        }
        if self.win.confirm.is_some() {
            self.handle_confirm_key(event, event_loop);
            window.request_redraw();
            return;
        }
        // ⌃Tab's switcher and mark mode hold the keyboard while shown
        if self.tab_switcher_key(event) || self.mark_mode_key(event) {
            window.request_redraw();
            return;
        }
        if self.win.prompt_editor.is_some() || self.win.toolbar_editor.is_some() {
            // the dialog owns the keyboard: Esc cancels, Enter saves, Tab
            // walks the bucket items, ← → move the focused one, Delete
            // removes it
            use crate::views::arranger::Key as K;
            use winit::keyboard::{Key, NamedKey};
            let key = match &event.logical_key {
                Key::Named(NamedKey::Escape) => Some(K::Escape),
                Key::Named(NamedKey::Enter) => Some(K::Enter),
                Key::Named(NamedKey::Tab) => Some(K::Tab {
                    back: self.win.modifiers.shift_key(),
                }),
                Key::Named(NamedKey::ArrowLeft) => Some(K::Left),
                Key::Named(NamedKey::ArrowRight) => Some(K::Right),
                Key::Named(NamedKey::Delete | NamedKey::Backspace) => Some(K::Delete),
                _ => None,
            };
            if let Some(key) = key {
                let outcome = match (&mut self.win.prompt_editor, &mut self.win.toolbar_editor) {
                    (Some(ed), _) => ed.key(key),
                    (None, Some(ed)) => ed.key(key),
                    (None, None) => crate::views::arranger::Outcome::Stay,
                };
                self.arranger_outcome(outcome);
            }
            window.request_redraw();
            return;
        }
        if self.ai_dialog_shown() {
            self.ai_dialog_key(event, event_loop);
            window.request_redraw();
            return;
        }
        if self.win.whats_new.open {
            self.handle_whats_new_key(event);
            window.request_redraw();
            return;
        }
        if self.win.compare.open {
            self.handle_compare_key(event);
            window.request_redraw();
            return;
        }
        if self.win.notifications.open && self.handle_notifications_key(event) {
            window.request_redraw();
            return;
        }
        if self.win.ai_panel.open && self.handle_ai_panel_key(event, event_loop) {
            window.request_redraw();
            return;
        }
        if self.win.hints.is_some() {
            self.handle_hint_key(event);
            window.request_redraw();
            return;
        }
        if self.win.rename.is_some() {
            self.handle_rename_key(event);
            window.request_redraw();
            return;
        }
        if self.win.groups.rename.is_some() {
            self.handle_group_rename_key(event);
            window.request_redraw();
            return;
        }
        // the rail's search field takes typing; a ⌘ / ⌃ chord lets it go
        if self.win.rail.focused {
            if self.rail_w() > 0.0
                && !self.win.modifiers.super_key()
                && !self.win.modifiers.control_key()
            {
                self.handle_rail_search_key(event);
                window.request_redraw();
                return;
            }
            self.win.rail.focused = false;
        }
        if self.win.chip_menu.is_some() {
            self.handle_chip_menu_key(event);
            window.request_redraw();
            return;
        }
        if self.win.context_menu.open {
            if !self.handle_menu_key(event, event_loop) {
                self.win.context_menu.close();
            }
            window.request_redraw();
            return;
        }
        if self.win.palette.open {
            if input::app_action(event, self.win.modifiers, &self.keymap)
                == Some(AppAction::TogglePalette)
            {
                self.win.palette.open = false;
            } else {
                self.handle_palette_key(event, event_loop);
            }
            window.request_redraw();
            return;
        }
        // config.toml beside Settings takes the keys while it has focus
        if self.win.settings.open && !self.viewer_focused() {
            if self.handle_settings_key(event, event_loop, window) {
                window.request_redraw();
            }
            return;
        }
        // the review panel's commit message field takes typing while focused
        if self.win.review.commit_focus {
            if !self.review_visible() {
                self.win.review.commit_focus = false;
            } else if self.handle_commit_key(event) {
                window.request_redraw();
                return;
            }
        }
        if self.review_maximized() {
            // the panel covers the command line: it takes the keys it uses,
            // app shortcuts still work, typing is swallowed
            if !self.handle_review_key(event)
                && let Some(action) = input::app_action(event, self.win.modifiers, &self.keymap)
                && !action.needs_editor()
                && (!event.repeat || action.repeatable())
            {
                self.handle_action(action, event_loop);
            }
            window.request_redraw();
            return;
        }
        // (closes first if its pane no longer owns the keys: raw mode, another
        // pane, the viewer, an overlay)
        self.sync_history();
        if self.win.history.open && self.handle_history_key(event) {
            window.request_redraw();
            return;
        }
        if self.win.search.open && self.win.filter_editing {
            self.handle_filter_key(event);
            window.request_redraw();
            return;
        }
        if self.win.search.open {
            let action = input::app_action(event, self.win.modifiers, &self.keymap);
            if action == Some(AppAction::Search) {
                self.win.search.close();
            } else if action == Some(AppAction::Copy) && self.win.search.all_selected {
                self.copy_to_clipboard(self.win.search.query.clone());
            } else if action == Some(AppAction::Copy) {
                self.handle_action(AppAction::Copy, event_loop);
            } else {
                self.handle_search_key(event, self.win.modifiers);
            }
            window.request_redraw();
            return;
        }
        if self.viewer_focused() {
            // the file's find bar takes typing; chords stay app shortcuts
            let mods = self.win.modifiers;
            if self.win.viewer.find.is_some()
                && !mods.super_key()
                && !mods.control_key()
                && input::app_action(event, mods, &self.keymap).is_none()
                && self.win.viewer.handle_find_key(event, mods.shift_key())
            {
                window.request_redraw();
                return;
            }
            // config.toml beside Settings is edited in place
            if self.win.config_viewer && self.config_edit_key(event) {
                window.request_redraw();
                return;
            }
            if !self.handle_viewer_key(event) {
                // app shortcuts still work; typing is swallowed (the command
                // line is under the viewer)
                if let Some(action) = input::app_action(event, self.win.modifiers, &self.keymap)
                    && !action.needs_editor()
                    && (!event.repeat || action.repeatable())
                {
                    self.handle_action(action, event_loop);
                }
            }
            window.request_redraw();
            return;
        }
        if self.win.review.keyed {
            if !self.review_visible() {
                self.win.review.drop_keys();
            } else if self.handle_review_nav_key(event) {
                window.request_redraw();
                return;
            }
        }
        if self.win.explorer.focused && self.win.explorer.open {
            if self.handle_explorer_key(event) {
                window.request_redraw();
                return;
            }
            self.win.explorer.focused = false;
        }
        // Escape clears the keyboard block selection before anything
        // else; in raw mode it still falls through so vim gets it.
        if matches!(
            event.logical_key,
            winit::keyboard::Key::Named(winit::keyboard::NamedKey::Escape)
        ) && let Some(pane) = self
            .win
            .tabs
            .get_mut(self.win.active)
            .and_then(|t| t.active_mut())
            && pane.selected_block.is_some()
        {
            pane.selected_block = None;
            pane.block_selection.clear();
            window.request_redraw();
            if self.win.editor_active {
                return;
            }
        }
        // a pane kept after its program exited: Enter restarts it
        if self.exited_key(event) {
            window.request_redraw();
            return;
        }
        // Block selection changes no input, including in a read-only pane.
        if self.block_selection_key(event) {
            window.request_redraw();
            return;
        }
        // a read-only pane's command line and composer: only moves and
        // selections (shortcuts still work below)
        if (self.win.editor_active || self.composing_pane().is_some())
            && let Some(id) = self.active_pane_id()
            && self.pane_read_only(id)
            && self.pane_action(event).is_none()
            && !input::editor_key(event, self.win.modifiers).is_some_and(|k| k.only_moves())
        {
            if !event.released {
                self.refuse_read_only(id);
            }
            window.request_redraw();
            return;
        }
        // rich input: its send key, newline key and Esc come first
        if self.composer_on_key(event) {
            window.request_redraw();
            return;
        }
        // ⌘⏎ while a subshell offer shows: Enable (the keys otherwise go to
        // the running program)
        if !event.released && self.subshell_key(event) {
            window.request_redraw();
            return;
        }
        // ⌘↑ / ⌘↓ (⇧ selects) move to the start / end of a multi-line
        // command while there are lines that way; on its first / last line
        // they stay the block-selection shortcuts. Off macOS: Ctrl+Home /
        // Ctrl+End (Ctrl+↑ / ↓ select blocks, Ctrl+Shift+↑ / ↓ add carets)
        let (to_start, to_end) = if cfg!(target_os = "macos") {
            (
                winit::keyboard::NamedKey::ArrowUp,
                winit::keyboard::NamedKey::ArrowDown,
            )
        } else {
            (
                winit::keyboard::NamedKey::Home,
                winit::keyboard::NamedKey::End,
            )
        };
        if self.win.editor_active
            && input::primary_only(self.win.modifiers)
            && let winit::keyboard::Key::Named(named) = event.logical_key
            && (named == to_start || named == to_end)
            && let Some(pane) = self
                .win
                .tabs
                .get_mut(self.win.active)
                .and_then(|t| t.active_mut())
            // while walking blocks (a block is selected) the keys keep
            // stepping through them
            && pane.selected_block.is_none()
        {
            let up = named == to_start;
            let ed = &mut pane.editor;
            if (up && ed.below_first_line()) || (!up && ed.above_last_line()) {
                let motion: fn(&mut crate::state::EditorState) = if up {
                    crate::state::EditorState::mv_doc_start
                } else {
                    crate::state::EditorState::mv_doc_end
                };
                if self.win.modifiers.shift_key() {
                    ed.extend(motion);
                } else {
                    ed.anchor = None;
                    motion(ed);
                }
                self.blink_epoch = Instant::now();
                window.request_redraw();
                return;
            }
        }
        if let Some(action) = self.pane_action(event)
            // Meta+. is Meta only where Option is (macOS: `option_as_meta`);
            // otherwise ⌥. types what Option composes
            && !(action == AppAction::InsertLastArgument
                && self.win.modifiers.alt_key()
                && cfg!(target_os = "macos")
                && !self.option_meta())
        {
            // plain terminal keys (PageUp, Home, ⌃M…) bound to app
            // actions still belong to vim/less when the editor isn't
            // active — fall through to raw byte passthrough
            if action == AppAction::AcceptAutosuggestion {
                if self.win.editor_active && self.accept_ghost(GhostPart::All) {
                    window.request_redraw();
                    return;
                }
                // no ghost text to take: the key does what it does unbound
                // (⇧→ selects)
            } else if action == AppAction::Copy && self.copy_goes_to_program() {
                // the program draws and owns the selection: ⌘C is its key
                self.send_copy_to_program(event);
                return;
            } else if !action.needs_editor() || self.win.editor_active {
                if event.repeat && !action.repeatable() {
                    return;
                }
                log::debug!("key action: {action:?} (mods {:?})", self.win.modifiers);
                self.handle_action(action, event_loop);
                // the next Ctrl+C interrupts again
                if cfg!(windows)
                    && action == AppAction::Copy
                    && input::clipboard_chord(event, self.win.modifiers).is_some()
                {
                    self.drop_selection();
                }
                return;
            }
        }
        log::debug!(
            "key fallthrough: {:?} mods={:?} editor={}",
            event.logical_key,
            self.win.modifiers,
            self.win.editor_active
        );
        if self.win.editor_active {
            // (over a program: rich input)
            if !event.released
                && let Some(id) = self.active_pane_id()
                && self.mac_key_used(id, event)
            {
                return;
            }
            if self.vim_intercept(event) {
                window.request_redraw();
                return;
            }
            if !event.released && self.shell_widget_key(event) {
                window.request_redraw();
                return;
            }
            if let Some(key) = input::editor_key(event, self.win.modifiers) {
                self.handle_editor_key(key);
                window.request_redraw();
            }
            return;
        }
        let Some(id) = self.active_pane_id() else {
            return;
        };
        // each recipient gets the bytes its own program asked for (cursor
        // mode, kitty flags), never the active pane's encoding
        let (mods, option_as_meta) = (self.win.modifiers, self.option_meta());
        let identity = input::key_identity(event);
        let typing_echo = self.config.typing_echo;
        for target in self.raw_targets(id) {
            let Some((_, tab)) = self.find_tab_of_pane(target) else {
                continue;
            };
            let Some(p) = tab.pane_mut(target) else {
                continue;
            };
            let enc = key_encoding(p, option_as_meta);
            let bytes = if event.committed {
                let text = event.text.as_deref().unwrap_or_default();
                input::remote_bytes(&input::remote_text_presses(text, enc), enc)
            } else {
                let Some(bytes) = input::key_to_bytes(event, mods, enc) else {
                    continue;
                };
                bytes
            };
            // a program a phone has: this key takes it back, no more
            if target == id && self.mac_key_used(id, event) {
                return;
            }
            if target != id && self.mac_used(target) {
                continue;
            }
            let Some(p) = self
                .find_tab_of_pane(target)
                .and_then(|(_, t)| t.pane_mut(target))
            else {
                continue;
            };
            // typing into a program scrolls back to it and drops the selection
            p.view_offset = 0;
            if target == id {
                p.clear_selection();
            }
            p.typing_sent(&bytes, typing_echo);
            p.session.write(&bytes);
            if !event.committed && enc.kitty_flags & crate::keyboard::EVENT_TYPES != 0 {
                self.keys_down.insert((target, identity.clone()));
            }
            if target == id && self.latency_log {
                self.latency_probe = Some((Instant::now(), false));
            }
        }
    }

    /// The app action of a key pressed in a pane. Windows: Ctrl+C copies only
    /// a selection (else it interrupts), and Ctrl+V pastes only into Rift's
    /// own editor (else it is the program's key).
    pub(super) fn pane_action(&self, event: &input::KeyPress) -> Option<AppAction> {
        let mods = self.win.modifiers;
        input::bound_action(event, mods, &self.keymap).or_else(|| {
            let action = input::app_action(event, mods, &self.keymap)?;
            let editing = self.win.editor_active || self.composing_pane().is_some();
            let selected = || {
                let pane = self.win.tabs.get(self.win.active).and_then(|t| t.active());
                let typed = pane.is_some_and(|p| p.editor.selected_text().is_some());
                (editing && typed) || self.selection_text().is_some()
            };
            match action {
                AppAction::Copy => selected(),
                AppAction::Paste => editing,
                _ => true,
            }
            .then_some(action)
        })
    }

    /// Clear the active pane's selection, in its output and its editor.
    pub(super) fn drop_selection(&mut self) {
        if let Some(pane) = self
            .win
            .tabs
            .get_mut(self.win.active)
            .and_then(|t| t.active_mut())
        {
            pane.clear_selection();
            pane.editor.anchor = None;
        }
        if let Some(w) = &self.win.window {
            w.request_redraw();
        }
    }

    /// ⌘C with no selection of Rift's, in a program that takes the mouse and
    /// draws its own selection (Claude Code, Codex, opencode): the program's.
    fn copy_goes_to_program(&self) -> bool {
        if self.win.editor_active || self.selection_text().is_some() {
            return false;
        }
        self.win
            .tabs
            .get(self.win.active)
            .and_then(|t| t.active())
            .is_some_and(|p| p.mouse_mode().is_some())
    }

    /// Copy what the program last copied (OSC 52: opencode, Claude Code) and
    /// send it ⌘C, kitty-encoded, when it reads modified keys (Codex copies
    /// that way). Other ⌘ chords never reach a program: `key_to_bytes`
    /// keeps them.
    fn send_copy_to_program(&mut self, event: &input::KeyPress) {
        let mods = self.win.modifiers;
        let Some(pane) = self
            .win
            .tabs
            .get_mut(self.win.active)
            .and_then(|t| t.active_mut())
        else {
            return;
        };
        let copied = pane.program_copy.clone();
        let enc = key_encoding(pane, false);
        if enc.kitty_flags != 0
            && !pane.on_phone()
            && let Some(bytes) = crate::keyboard::encode(event, mods, enc)
        {
            pane.session.write(&bytes);
        }
        if let Some(text) = copied {
            self.copy_to_clipboard(text);
        }
    }

    /// A key release: reported only to programs that asked for event types
    /// (kitty flag 2), and only to the panes that received the press.
    pub(crate) fn on_key_release(&mut self, event: &input::KeyPress) {
        let identity = input::key_identity(event);
        let pressed: Vec<_> = self
            .keys_down
            .iter()
            .filter(|(_, k)| *k == identity)
            .cloned()
            .collect();
        let active = self.active_pane_id();
        let (mods, option_as_meta) = (self.win.modifiers, self.option_meta());
        for entry in pressed {
            self.keys_down.remove(&entry);
            let target = entry.0;
            if Some(target) == active && self.win.editor_active {
                continue;
            }
            if let Some(p) = self.all_panes().find(|p| p.session.id == target)
                && let Some(bytes) =
                    input::key_to_bytes(event, mods, key_encoding(p, option_as_meta))
            {
                p.session.write(&bytes);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_option_key_follows_its_own_meta_setting() {
        // (left held, right held), left Meta, right Meta
        assert!(option_meta((true, false), true, false));
        assert!(!option_meta((false, true), true, false));
        assert!(option_meta((false, true), false, true));
        assert!(!option_meta((true, false), false, true));
        assert!(option_meta((true, true), false, true));
        // no side information: the left (main) setting decides
        assert!(option_meta((false, false), true, false));
        assert!(!option_meta((false, false), false, true));
    }
}
