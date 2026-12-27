//! Config changes reaching the running app: the file watcher, saving, the global hotkey, launch at login.

use super::*;

/// A profile's delete confirmation: title, description and note. A
/// detected one never comes back (the seen list), and Hide keeps it.
pub(super) fn delete_profile_text(
    name: &str,
    detected: bool,
    default: bool,
) -> (String, String, &'static str) {
    let mut description = if detected {
        "Rift found this shell installed and won't add it again.".to_string()
    } else {
        "It is removed from config.toml.".to_string()
    };
    if default {
        description.push_str(" New tabs then run the Shell path.");
    }
    let note = if detected {
        "Hide keeps it in the file instead."
    } else {
        "Hide keeps it in the file but out of the + menu."
    };
    (format!("Delete {name}?"), description, note)
}

/// Why Save is disabled: "Fix 2 errors to save" (empty without errors).
pub(super) fn config_errors_note(errors: usize) -> String {
    match errors {
        0 => String::new(),
        1 => "Fix 1 error to save".into(),
        n => format!("Fix {n} errors to save"),
    }
}

/// A config.toml error as a toast line: the cause first, without the file's
/// path (the toast already names config.toml and opens it) or the TOML
/// parser's source excerpt, so the reason survives the toast's ellipsis.
pub(super) fn config_error_summary(error: &str) -> String {
    let error = rift_core::config::config_path()
        .and_then(|p| {
            error
                .strip_prefix(&format!("{}: ", p.display()))
                .map(str::to_string)
        })
        .unwrap_or_else(|| error.to_string());
    let lines: Vec<&str> = error
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    match lines.as_slice() {
        [first, .., last] if first.starts_with("TOML parse error at ") => {
            format!("{}: {last}", &first["TOML parse error at ".len()..])
        }
        _ => lines.join(" "),
    }
}

impl App {
    /// Re-apply everything derived from Config (theme, metrics, keymap).
    pub(super) fn apply_config(&mut self) {
        self.sync_control_server();
        self.sync_ai_limits();
        // remote access turned on starts a gateway now; off clears pairing
        self.poll_remote(true);
        if self.win.window.is_some() {
            self.sync_update_checks();
        }
        // Warp "window opacity": only the window ground goes translucent
        // (Theme::window_ground / Theme::ground); text, overlays, modals and
        // non-default cell colours stay opaque. The system's Reduce
        // Transparency makes it solid, its Increase Contrast darkens greys
        self.theme = self.display.apply(
            self.config.resolve_theme_for(self.os_light),
            self.config.opacity(),
        );
        let colors = terminal::theme_rgbs(&self.theme);
        // programs that asked (?2031, Claude Code) hear a dark/light switch
        let scheme = rift_pty::alacritty_terminal::term::color_scheme(colors[257]);
        if self
            .color_scheme
            .replace(scheme)
            .is_some_and(|was| was != scheme)
        {
            let report = format!("\x1b[?997;{scheme}n");
            for p in self.all_panes() {
                if p.session.term.lock().color_scheme_updates() {
                    p.session.write_report(report.as_bytes());
                }
            }
        }
        rift_pty::set_default_colors(colors);
        // the detailed tab style's strip is taller: the traffic lights stay
        // centred on it and every window lays out again
        let horizontal = self.config.tab_layout == rift_core::TabLayout::Horizontal;
        if tabbar::set_style(self.config.tab_style, horizontal, self.cards()) {
            self.each_window(|app| {
                if let Some(w) = &app.win.window {
                    #[cfg(target_os = "macos")]
                    place_traffic_lights(w);
                    w.request_redraw();
                }
            });
        }
        self.apply_secret_masking();
        let icon = self.config.app_icon;
        if self
            .applied_icon
            .replace(icon)
            .is_some_and(|was| was != icon)
        {
            #[cfg(target_os = "macos")]
            if !self.headless {
                crate::icon::set_dock_icon(icon);
            }
            self.each_window(|app| {
                if let Some(w) = &app.win.window {
                    w.set_window_icon(crate::icon::window_icon(icon));
                }
            });
        }
        // the remote screens' colours come from the theme: each is new
        for p in self.all_panes() {
            p.session
                .generation
                .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        }
        // a theme that does not load falls back to Graphite: say so once
        // per broken name instead of only logging it
        let wanted = self.config.shown_theme(self.os_light);
        let error = rift_core::theme::try_load_by_name(wanted)
            .err()
            .map(|e| format!("Theme {wanted:?}: {e}; using Graphite"));
        if error.is_some() && error != self.theme_error {
            self.toast_error(error.clone().unwrap_or_default());
        }
        self.theme_error = error;
        self.tab_rules = rift_core::tab_color::resolve_rules(
            &self.config.tab_color_rules,
            rift_core::sys::home_var().ok().as_deref(),
        );
        self.reload_pane_themes();
        self.font_size = self.config.font_size();
        self.line_h = self.font_size * self.config.line_height();
        self.keymap = Keymap::from_config(&self.config.keybindings, &self.config.actions);
        self.apply_global_hotkey();
        // menu shortcut labels follow the keymap
        #[cfg(target_os = "macos")]
        if self.win.window.is_some()
            && self
                .menubar
                .as_ref()
                .is_none_or(|(_, keys)| *keys != self.config.keybindings)
        {
            self.menubar =
                crate::menubar::install(&self.keymap).map(|m| (m, self.config.keybindings.clone()));
        }
        #[cfg(target_os = "macos")]
        {
            let want = self.config.remote_access
                && self.config.remote_menu_bar_icon
                && !self.headless
                && self.win.window.is_some();
            if want != self.status_item.is_some() {
                self.status_item = want
                    .then(objc2::MainThreadMarker::new)
                    .flatten()
                    .map(|mtm| {
                        crate::status_item::StatusItem::new(mtm, crate::status_item::app_menu())
                    });
            }
        }
        if let Some(engine) = &mut self.text {
            let used = engine.set_mono_family(&self.config.font_family);
            if !used.eq_ignore_ascii_case(self.config.font_family.trim()) {
                log::warn!(
                    "font_family {:?} not installed, using {used}",
                    self.config.font_family
                );
            }
            self.cell_w = engine.mono_cell_width(self.font_size);
        }
        self.refresh_chip_sources();
        // save_transcripts off means gone, not just no longer updated —
        // however it was turned off (toggle, ↺, an edit of config.toml)
        if !self.config.save_transcripts {
            rift_core::transcript::remove_except(&[]);
            self.transcript_saved.clear();
        }
        self.each_window(|app| app.apply_window_config());
        self.retire_hotkey_window();
    }

    /// The part of `apply_config` each window takes on its own: its
    /// translucency, background image, its panes' editor and clipboard
    /// settings, the explorer; then a repaint.
    pub(super) fn apply_window_config(&mut self) {
        #[cfg(target_os = "macos")]
        if let Some(w) = &self.win.window {
            // nothing shows through a solid window: nothing to blur
            let blur = if self.display.reduce_transparency {
                1
            } else {
                self.config.blur()
            };
            crate::translucency::apply(w, blur);
            place_traffic_lights(w);
        }
        #[cfg(windows)]
        if let Some(w) = &self.win.window {
            crate::win_frame::set_backdrop(w, self.config.blur() > 1);
        }
        // a strip `tab_bar` hides takes the window buttons with it
        self.track_strip(None);
        self.sync_window_buttons();
        self.place_hotkey_window();
        self.apply_window_options();
        self.apply_background_image();
        let vim = self.config.vim_mode;
        for tab in &mut self.win.tabs {
            for pane in &mut tab.panes {
                pane.editor.set_vim_enabled(vim);
                pane.editor
                    .word_delimiters
                    .clone_from(&self.config.word_delimiters);
            }
        }
        self.win
            .explorer
            .set_show_hidden(self.config.explorer_hidden_files);
        let clipboard = rift_pty::ClipboardAccess::from_config(&self.config.clipboard_access);
        let ambiguous_wide = self.config.ambiguous_width == rift_core::AmbiguousWidth::Wide;
        // every window's panes (the parked ones too)
        for pane in self.all_panes() {
            pane.session.set_clipboard_access(clipboard);
            pane.session.set_ambiguous_wide(ambiguous_wide);
        }
        if let Some(w) = &self.win.window {
            w.request_redraw();
        }
    }

    /// (Re)register `global_hotkey` when it changed. Scripted runs never
    /// grab a system-wide key.
    fn apply_global_hotkey(&mut self) {
        let spec = self.config.global_hotkey.trim().to_string();
        if self.global_hotkey.as_ref().map(|h| h.spec()) == Some(spec.as_str())
            || (spec.is_empty() && self.global_hotkey.is_none())
        {
            return;
        }
        self.global_hotkey = None; // drop unregisters the old key
        if spec.is_empty() || !self.main_launch || self.win.window.is_none() || self.headless {
            return;
        }
        let proxy = self.proxy.clone();
        match crate::hotkey::register(&spec, move || {
            let _ = proxy.send_event(UserEvent::GlobalHotkey);
        }) {
            Ok(h) => {
                log::info!("global hotkey {spec} registered");
                self.global_hotkey = Some(h);
            }
            Err(e) => {
                log::warn!("{e}");
                self.toast_error(e);
            }
        }
    }

    /// The window, unless headless: minimize, maximize and fullscreen would
    /// put a hidden window on screen.
    pub(super) fn shown_window(&self) -> Option<&Arc<Window>> {
        self.win.window.as_ref().filter(|_| !self.headless)
    }

    /// Global hotkey: bring Rift forward, or hide it when it is already
    /// the focused app (Warp hotkey window behavior).
    pub(super) fn toggle_visibility(&mut self) {
        let Some(window) = self.win.window.clone().filter(|_| !self.headless) else {
            return;
        };
        #[cfg(target_os = "macos")]
        {
            if crate::hotkey::app_active() && self.win.focused {
                crate::hotkey::set_app_shown(false);
            } else {
                crate::hotkey::set_app_shown(true);
                window.set_minimized(false);
                window.focus_window();
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            if self.win.focused && window.is_visible() != Some(false) {
                window.set_minimized(true);
            } else {
                window.set_minimized(false);
                window.set_visible(true);
                window.focus_window();
            }
        }
    }

    /// Load (or drop) the theme's background image into the GPU pipeline.
    fn apply_background_image(&mut self) {
        let (Some(gpu), Some(pipe)) = (&self.win.gpu, &mut self.win.bg_image) else {
            return;
        };
        match &self.theme.background_image {
            Some(img) => {
                let mut path = std::path::PathBuf::from(&img.path);
                if path.is_relative()
                    && let Some(dir) = rift_core::config::themes_dir()
                {
                    path = dir.join(path);
                }
                self.bg_image_opacity = img.opacity.clamp(0.0, 1.0);
                // the error already names background_image and the path
                if let Err(e) = pipe.load(&gpu.device, &gpu.queue, &path) {
                    log::warn!("{e}");
                }
            }
            None => pipe.clear(),
        }
    }

    pub(super) fn save_config(&mut self) {
        if let Some(e) = &self.config_error {
            let msg = format!(
                "Settings not saved: fix config.toml first — {}",
                config_error_summary(e)
            );
            self.toast_as(
                crate::views::confirm::ToastKind::Error,
                msg,
                None,
                Some(ToastAction::OpenConfig),
            );
            return;
        }
        // a theme picker's preview is not saved: its original is
        match self.config_to_save().save() {
            Ok(()) => {
                self.win.settings.saved_at = Some(Instant::now());
                self.refresh_config_panes();
            }
            Err(e) => {
                log::warn!("config save failed: {e}");
                self.toast_error(format!("Could not save settings: {e}"));
            }
        }
    }

    /// Import the configured shell's history off the main thread, unless
    /// that shell's history is already loaded or on its way. `shell_history`
    /// holds nothing but the import, so a new shell replaces it
    /// (`HistoryLoaded`); commands run in Rift live in the pane histories.
    pub(super) fn import_shell_history(&mut self) {
        let shell = rift_core::shell_integration::resolve_shell(self.config.shell.as_deref());
        if shell == self.history_shell {
            return;
        }
        self.history_shell = shell.clone();
        // a scripted run leaves the user's history out of its dumps and shots
        if !rift_core::history::import_allowed(
            self.script.is_some(),
            std::env::var_os("RIFT_SCRIPT_HISTORY").as_deref(),
        ) {
            return;
        }
        let proxy = self.proxy.clone();
        std::thread::Builder::new()
            .name("history-import".into())
            .spawn(move || {
                let h = rift_core::history::load_shell_history(&shell, 5000);
                let _ = proxy.send_event(UserEvent::HistoryLoaded(shell, h));
            })
            .ok();
    }

    /// The installed-shells list config.toml's generated profiles follow:
    /// `/etc/shells`; in a scripted run only `RIFT_SHELLS_FILE` (a fixture),
    /// else none, so a test never depends on the machine's shells.
    pub(super) fn shells_file(&self) -> Option<std::path::PathBuf> {
        if self.script.is_some() {
            std::env::var_os("RIFT_SHELLS_FILE").map(std::path::PathBuf::from)
        } else {
            Some(rift_core::profiles::SHELLS_FILE.into())
        }
    }

    /// The first launch without a config.toml: Rift follows macOS's light
    /// and dark appearance (`Config::first_run`). Before `load_config`, whose
    /// shell and toolbar syncs create the file. A scripted run starts from
    /// plain defaults unless `RIFT_SCRIPT_FIRST_RUN` is set.
    pub(super) fn write_first_run(&self) {
        let wanted = self.script.is_none() || std::env::var_os("RIFT_SCRIPT_FIRST_RUN").is_some();
        if !cfg!(target_os = "macos") || !wanted {
            return;
        }
        if let Some(path) = rift_core::config::config_path()
            && let Err(e) = Config::first_run(&path)
        {
            log::warn!("first run: config.toml not written: {e}");
        }
    }

    /// Read config.toml. A file that cannot be read or parsed keeps the
    /// current config (at startup: defaults with automation off) and says
    /// why, instead of silently resetting every setting.
    pub(super) fn load_config(&mut self, startup: bool) {
        // installed shells not offered before become [[profiles]] entries
        // (at startup, and once a file that did not load is fixed)
        let shells_file = self.shells_file();
        if (startup || self.config_error.is_some())
            && let Some(file) = &shells_file
            && let Err(e) = rift_core::generated::sync_default(file)
        {
            log::warn!("installed shells not added to config.toml: {e}");
        }
        // a button that is new in this version joins an arranged toolbar one
        // time (a scripted run: only with a scratch data directory)
        let scratch = std::env::var_os("XDG_DATA_HOME").is_some_and(|d| !d.is_empty());
        if (startup || self.config_error.is_some())
            && (self.script.is_none() || scratch)
            && let Err(e) = rift_core::toolbar::sync_default()
        {
            log::warn!("new toolbar buttons not added to config.toml: {e}");
        }
        match Config::try_load() {
            Ok(c) => {
                let old = self.config.clone();
                let before = std::mem::take(&mut self.config.profiles);
                self.config = c.unwrap_or_default();
                if let Some(file) = &shells_file {
                    rift_core::generated::mark_orphans_default(&mut self.config.profiles, file);
                }
                // a watcher event for a file whose settings did not change
                // (the write before launch, an editor's touch) is no update
                let changed = self.config != old;
                // open Settings › Profiles forms follow their profile
                self.follow_profiles(&before, true);
                self.rebase_theme_preview();
                self.config_error = None;
                // fixed: its "not applied" / "not saved" errors are moot
                self.win
                    .toasts
                    .retain(|t| t.action != Some(ToastAction::OpenConfig));
                // a `shell` that runs nothing: say which one runs instead
                if let Some(shell) = self
                    .config
                    .shell
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                {
                    let path = std::env::var_os("PATH");
                    let home = rift_core::sys::home_os().map(std::path::PathBuf::from);
                    if rift_core::profiles::find_program(shell, path.as_deref(), home.as_deref())
                        .is_none()
                    {
                        let global = rift_core::shell_integration::resolve_shell(Some(shell));
                        self.toast_as(
                            crate::views::confirm::ToastKind::Error,
                            format!("shell {shell:?} is not an executable; new panes run {global}"),
                            None,
                            Some(ToastAction::OpenConfig),
                        );
                    }
                }
                if !startup && changed {
                    self.win.settings.saved_at = Some(Instant::now());
                }
            }
            Err(e) => {
                log::warn!("config.toml rejected: {e}");
                if startup {
                    self.config = Config::fallback();
                }
                self.toast_as(
                    crate::views::confirm::ToastKind::Error,
                    format!("config.toml not applied: {}", config_error_summary(&e)),
                    None,
                    Some(ToastAction::OpenConfig),
                );
                self.config_error = Some(e);
            }
        }
        self.sync_launch_at_login();
    }

    /// `launch_at_login` shows the login item as it is: System Settings ›
    /// Login Items can remove it while Rift is closed, and config.toml may
    /// say otherwise. Only the Settings switch changes it.
    fn sync_launch_at_login(&mut self) {
        if let Some(on) = rift_pty::launchd::launch_at_login() {
            self.config.launch_at_login = on;
        }
    }

    /// The Settings switch: add or remove the login item, then show what
    /// the system has.
    pub(super) fn toggle_launch_at_login(&mut self) {
        let on = !self.config.launch_at_login;
        if let Err(e) = rift_pty::launchd::set_launch_at_login(on) {
            log::warn!("launch at login: {e}");
            self.toast_error(format!("Could not change Launch at login: {e}"));
        }
        self.sync_launch_at_login();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_config_error_toast_leads_with_the_cause() {
        let parse = toml::from_str::<Config>("font_size = \"big\"\n")
            .unwrap_err()
            .to_string();
        let path = rift_core::config::config_path().unwrap();
        assert_eq!(
            config_error_summary(&format!("{}: {parse}", path.display())),
            "line 1, column 13: invalid type: string \"big\", expected f32"
        );
        assert_eq!(
            config_error_summary(&format!("{}: an action calls itself", path.display())),
            "an action calls itself"
        );
    }
}
