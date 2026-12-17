//! The file viewer pane and the config.toml editor.

use super::*;

impl App {
    /// Keys go to the viewer: it is open in this tab and focused.
    pub(super) fn viewer_focused(&self) -> bool {
        self.win.viewer_focus
            && self.win.viewer.is_open()
            && if self.win.config_viewer {
                self.win.settings.open
            } else {
                // a shell tab's file viewer sits under the Settings page
                !self.win.settings.open
                    && self
                        .win
                        .tabs
                        .get(self.win.active)
                        .is_some_and(|t| t.root.contains(VIEWER_PANE))
            }
    }

    /// Keep the viewer state and its pane leaf in step: a closed viewer
    /// leaves the split tree, a leaf whose tab went away closes the viewer.
    pub(super) fn sync_viewer_pane(&mut self) {
        // config.toml beside Settings: open while the Settings tab is
        if self.win.config_viewer {
            if !self.win.settings.tab {
                self.win.viewer.close();
            }
            if !self.win.viewer.is_open() {
                self.win.config_viewer = false;
            }
        }
        if self.win.viewer.is_open() {
            if !self.win.config_viewer
                && !self.win.tabs.iter().any(|t| t.root.contains(VIEWER_PANE))
            {
                self.win.viewer.close();
            }
        } else {
            for tab in &mut self.win.tabs {
                if tab.root.contains(VIEWER_PANE) {
                    tab.root.remove(VIEWER_PANE);
                }
            }
        }
        if !self.win.viewer.is_open() {
            self.win.viewer_focus = false;
        }
    }

    /// Open `path` in the viewer pane: the tab's leftmost column, next to the
    /// explorer, reused when this tab already has one.
    /// Settings › Open config.toml: the file beside the Settings page, in
    /// the Settings tab (no terminal tab's split changes).
    pub(super) fn open_config_viewer(&mut self, path: &std::path::Path) {
        // already open: focus it (reloading would drop unsaved edits); a
        // read-only one loads again (the file may be text by now)
        if self.win.config_viewer
            && self.win.viewer.path.as_deref() == Some(path)
            && self.win.viewer.read_only.is_none()
        {
            self.win.viewer_focus = true;
            return;
        }
        for tab in &mut self.win.tabs {
            if tab.root.contains(VIEWER_PANE) {
                tab.root.remove(VIEWER_PANE);
            }
        }
        self.win.config_viewer = true;
        self.win.viewer_focus = true;
        let proxy = self.proxy.clone();
        self.win.viewer.open(path, move |loaded| {
            let _ = proxy.send_event(UserEvent::ViewerLoaded(Box::new(loaded)));
        });
    }

    /// The config.toml pane holds unsaved edits: ask "Save changes?"
    /// before `leave` (true: asked, the caller stops). Its window's
    /// Settings tab comes forward so the pane shows under the question.
    pub(super) fn config_leave_asks(&mut self, leave: ConfigLeave) -> bool {
        if !(self.win.config_viewer && self.win.viewer.dirty()) {
            return false;
        }
        self.win.settings.open = true;
        // a lint pending from the last keystroke decides whether Save is open
        if let Some(e) = self.win.viewer.edit.as_mut()
            && e.lint_due.is_some()
        {
            e.lint();
        }
        let shut = self
            .win
            .viewer
            .edit
            .as_ref()
            .is_some_and(|e| e.errors() > 0);
        self.win.confirm = Some(ConfirmClose {
            opened: Instant::now(),
            // the keyboard starts on Cancel while Save is shut
            focus_cancel: shut,
            action: ConfirmAction::ConfigUnsaved(leave),
            commands: Vec::new(),
        });
        if let Some(w) = &self.win.window {
            w.request_redraw();
        }
        true
    }

    /// ✕, Esc, ⌘W on the viewer pane (asks first over unsaved config edits).
    pub(super) fn close_viewer_pane(&mut self) {
        if !self.config_leave_asks(ConfigLeave::Pane) {
            self.win.viewer.close();
        }
    }

    /// Close the Settings tab (asks first over unsaved config edits beside it).
    pub(super) fn close_settings_tab(&mut self) {
        if !self.config_leave_asks(ConfigLeave::SettingsTab) {
            self.win.settings.close_tab();
        }
    }

    /// The config.toml pane's Save (and ⌘S): lint a pending edit first,
    /// then write the text as typed. Refused while it has errors. The file
    /// watcher's reload then applies it. True when written.
    pub(super) fn save_config_pane(&mut self) -> bool {
        let Some(path) = self
            .win
            .viewer
            .path
            .clone()
            .filter(|_| self.win.config_viewer)
        else {
            return false;
        };
        let Some(edit) = self.win.viewer.edit.as_mut() else {
            return false;
        };
        if edit.lint_due.is_some() {
            edit.lint();
        }
        if !edit.can_save() {
            return false;
        }
        match Config::save_text(&path, &edit.buffer.buffer) {
            Ok(()) => {
                edit.saved(Instant::now());
                // applied now, not when the watcher sees it (a second late
                // for a symlinked file): a Settings change meanwhile would
                // write the old values back over the saved text
                self.reload_config();
                true
            }
            Err(e) => {
                self.toast_error(format!("config.toml not saved: {e}"));
                false
            }
        }
    }

    /// config.toml (or a theme file) changed: read it again and apply it.
    pub(super) fn reload_config(&mut self) {
        // Theme files can change without any change to config.toml.
        let shells = (self.config.shell_completions, self.config.shell.clone());
        self.load_config(false);
        // shell completions turned off, or another shell: the warm
        // completion shells are not needed any more
        if shells != (self.config.shell_completions, self.config.shell.clone()) {
            std::thread::spawn(rift_core::shell_complete::stop_all);
        }
        self.apply_config();
        self.import_shell_history();
        self.refresh_config_panes();
    }

    /// config.toml changed on disk (Settings saved it, a reload saw it): each
    /// window's config pane follows it while clean, or flags the conflict.
    pub(super) fn refresh_config_panes(&mut self) {
        self.each_window(|app| {
            // a read-only pane (the file was not UTF-8 text): read it again
            if app.win.config_viewer
                && app.win.viewer.read_only.is_some()
                && let Some(path) = app.win.viewer.path.clone()
            {
                let focus = app.win.viewer_focus;
                app.open_config_viewer(&path);
                app.win.viewer_focus = focus;
                return;
            }
            if !app.win.config_viewer || app.win.viewer.edit.is_none() {
                return;
            }
            let Some(path) = app.win.viewer.path.clone() else {
                return;
            };
            let text = match std::fs::read_to_string(&path) {
                Ok(t) => t,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
                Err(e) => {
                    log::warn!("config pane: {}: {e}", path.display());
                    return;
                }
            };
            if app.win.viewer.disk_changed(text)
                && let Some(w) = &app.win.window
            {
                w.request_redraw();
            }
        });
    }

    /// The generated-profiles list config lint reads (Rift's own shell stubs).
    pub(super) fn generated_seen() -> Option<std::collections::BTreeSet<String>> {
        let data = rift_core::shell_integration::data_dir()?;
        rift_core::generated::load_seen(&data.join(rift_core::generated::SEEN_FILE)).ok()
    }

    /// Save, Discard or Cancel answered "Save changes to config.toml?".
    pub(super) fn answer_config_unsaved(
        &mut self,
        save: bool,
        leave: ConfigLeave,
        event_loop: &ActiveEventLoop,
    ) {
        if save {
            if !self.save_config_pane() {
                return;
            }
        } else {
            self.win.viewer.revert();
        }
        match leave {
            ConfigLeave::Pane => self.win.viewer.close(),
            ConfigLeave::SettingsTab => self.win.settings.close_tab(),
            ConfigLeave::Close(scope) => self.request_close(scope, event_loop),
            ConfigLeave::Open(path, line) => self.open_viewer_at(&path, line),
            ConfigLeave::Update(plan) => self.confirm_update(*plan),
        }
    }

    pub(super) fn open_viewer(&mut self, path: &std::path::Path) {
        if self.config_leave_asks(ConfigLeave::Open(path.to_path_buf(), None)) {
            return;
        }
        self.win.config_viewer = false;
        for (i, tab) in self.win.tabs.iter_mut().enumerate() {
            if i != self.win.active && tab.root.contains(VIEWER_PANE) {
                tab.root.remove(VIEWER_PANE);
            }
        }
        if let Some(tab) = self.win.tabs.get_mut(self.win.active)
            && !tab.root.contains(VIEWER_PANE)
        {
            // the leftmost column, next to the explorer, taking an equal
            // share with the shell panes side by side
            tab.zoomed = None;
            let columns = tab.root.leaves().len() as f32;
            tab.root.insert_root(
                VIEWER_PANE,
                crate::pane::Edge::Left,
                (1.0 / (columns + 1.0)).clamp(0.25, 0.5),
            );
        }
        self.win.viewer_focus = true;
        let proxy = self.proxy.clone();
        self.win.viewer.open(path, move |loaded| {
            let _ = proxy.send_event(UserEvent::ViewerLoaded(Box::new(loaded)));
        });
    }

    /// The viewer on `path`, scrolled to `line` (1-based) once it loads.
    pub(super) fn open_viewer_at(&mut self, path: &std::path::Path, line: Option<u32>) {
        if self.config_leave_asks(ConfigLeave::Open(path.to_path_buf(), line)) {
            return;
        }
        self.open_viewer(path);
        self.win.viewer.reveal_line = line.map(|l| l.saturating_sub(1) as usize);
    }

    /// A key in the config.toml pane while it edits (`ViewerState::edit_key`):
    /// typing, moves and selection there; ⌘S saves, ⌘C / ⌘X / ⌘V use the
    /// clipboard (the keymap's Copy / Paste / Select all chords too), Esc
    /// closes (asking over unsaved edits). False: not an edit key.
    pub(super) fn config_edit_key(&mut self, event: &input::KeyPress) -> bool {
        use crate::views::viewer::{EditMods, EditOutcome};
        if self.win.viewer.edit.is_none() {
            return false;
        }
        let mods = self.win.modifiers;
        let m = EditMods {
            shift: mods.shift_key(),
            alt: mods.alt_key(),
            ctrl: mods.control_key(),
            cmd: mods.super_key(),
        };
        let now = Instant::now();
        let mut outcome = self.win.viewer.edit_key(event, m, now);
        if outcome == EditOutcome::Ignored && !event.released {
            outcome = match input::app_action(event, mods, &self.keymap) {
                Some(AppAction::Copy) => self
                    .win
                    .viewer
                    .edit
                    .as_ref()
                    .and_then(|e| e.buffer.selected_text())
                    .map_or(EditOutcome::Handled, |t| EditOutcome::Copy(t.to_string())),
                Some(AppAction::Paste) => EditOutcome::Paste,
                Some(AppAction::SelectAll) => {
                    if let Some(e) = self.win.viewer.edit.as_mut() {
                        e.buffer.select_all();
                    }
                    EditOutcome::Handled
                }
                _ => EditOutcome::Ignored,
            };
        }
        match outcome {
            EditOutcome::Ignored => return false,
            EditOutcome::Handled => {}
            EditOutcome::Save => {
                self.save_config_pane();
            }
            EditOutcome::Copy(text) => {
                self.copy_to_clipboard(text);
            }
            EditOutcome::Paste => {
                if let Some(text) = self.clipboard_text() {
                    self.win.viewer.edit_insert(&text, now);
                }
            }
            EditOutcome::Close => self.close_viewer_pane(),
        }
        true
    }

    /// Viewer keys: Esc closes; arrows, Page Up/Down, Space, Home/End
    /// scroll. False for anything else.
    pub(super) fn handle_viewer_key(&mut self, event: &input::KeyPress) -> bool {
        use winit::keyboard::{Key, NamedKey};
        let page = self.win.viewer.page();
        let mods = self.win.modifiers;
        let plain = !mods.super_key() && !mods.control_key() && !mods.alt_key();
        match &event.logical_key {
            // Esc drops a line selection first, then closes
            Key::Named(NamedKey::Escape) if self.win.viewer.sel.is_some() => {
                self.win.viewer.sel = None;
            }
            Key::Named(NamedKey::Escape) => self.close_viewer_pane(),
            Key::Named(NamedKey::ArrowDown) if plain && mods.shift_key() => {
                self.win.viewer.extend_by(1)
            }
            Key::Named(NamedKey::ArrowUp) if plain && mods.shift_key() => {
                self.win.viewer.extend_by(-1)
            }
            // a: send the selected lines (else the top line) to an agent
            Key::Character(c) if plain && !mods.shift_key() && c.as_str() == "a" => {
                if !event.repeat {
                    self.win.send_source = self.viewer_send_source();
                    if self.win.send_source.is_none() && self.win.viewer.showing_rendered() {
                        self.toast("Switch to Raw to pick the lines to send".into());
                    } else {
                        self.pick_send_target();
                    }
                }
            }
            Key::Named(NamedKey::ArrowDown) => self.win.viewer.scroll_by(20.0),
            Key::Named(NamedKey::ArrowUp) => self.win.viewer.scroll_by(-20.0),
            // ← → scroll the source view sideways (rendered: the code block
            // under the pointer)
            Key::Named(NamedKey::ArrowRight) => self.win.viewer.scroll_x_by(40.0, self.win.mouse.1),
            Key::Named(NamedKey::ArrowLeft) => self.win.viewer.scroll_x_by(-40.0, self.win.mouse.1),
            Key::Named(NamedKey::PageDown | NamedKey::Space) => self.win.viewer.scroll_by(page),
            Key::Named(NamedKey::PageUp) => self.win.viewer.scroll_by(-page),
            Key::Named(NamedKey::Home) => self.win.viewer.scroll_by(f32::NEG_INFINITY),
            Key::Named(NamedKey::End) => self.win.viewer.scroll_by(f32::INFINITY),
            _ => return false,
        }
        true
    }
}
