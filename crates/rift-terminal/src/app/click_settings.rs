//! Clicks on the Settings and Remote access pages (`click.rs` finds the
//! target).

use super::*;

impl App {
    /// Settings rows, buttons and lists.
    pub(super) fn click_settings(&mut self, target: &ClickTarget, event_loop: &ActiveEventLoop) {
        match target {
            ClickTarget::SettingsNoop | ClickTarget::RemoteHistoryList => {}
            ClickTarget::SettingsNav(i) => {
                use crate::views::settings::Page;
                let page = Page::ALL.get(*i as usize).copied().unwrap_or(Page::General);
                self.win.settings.open_page(page);
            }
            ClickTarget::SettingsClose => self.close_settings_tab(),
            ClickTarget::SettingsOption(i) => {
                if let Some(dd) = self.win.settings.dropdown.take()
                    && let Some((value, _)) = dd.options.get(*i)
                {
                    self.set_select(dd.id, value.clone());
                }
            }
            // the default is off: the login item goes
            ClickTarget::SettingsReset("launch_at_login") => {
                if self.config.launch_at_login {
                    self.toggle_launch_at_login();
                    self.save_config();
                }
            }
            ClickTarget::SettingsReset(id) => {
                if let Some(config) = crate::views::settings::reset_setting(&self.config, id) {
                    self.config = config;
                    self.save_config();
                    self.apply_config();
                }
            }
            ClickTarget::SettingsUpdate => self.update_rift(),
            ClickTarget::SettingsCheckUpdates => self.check_for_updates_now(),
            ClickTarget::SettingsWhatsNew => self.handle_action(AppAction::WhatsNew, event_loop),
            ClickTarget::SettingsPlaySound(id) => self.play_sound_setting(id),
            ClickTarget::SettingsTestAlert(t) => self.test_alert(*t),
            ClickTarget::SettingsNotifyPermission => {
                if crate::notify::permission() == crate::notify::Permission::NotAsked {
                    let proxy = std::sync::Mutex::new(self.proxy.clone());
                    crate::notify::request_permission(move || {
                        if let Ok(p) = proxy.lock() {
                            let _ = p.send_event(UserEvent::NotifyPermission);
                        }
                    });
                } else {
                    crate::notify::open_system_settings();
                }
            }
            ClickTarget::SettingsOpenFullDisk => {
                // a headless run opens nothing on the desktop
                if self.headless {
                    log::info!("permissions (headless): open System Settings › Full Disk Access");
                } else {
                    crate::notify::open_settings_url(
                        crate::permissions::FULL_DISK_URL,
                        "Full Disk Access",
                    );
                }
            }
            ClickTarget::SettingsRevealHelper => {
                match rift_pty::launchd::helper_app() {
                    // a headless run opens nothing on the desktop
                    Some(app) if self.headless => {
                        log::info!("permissions (headless): reveal {}", app.display())
                    }
                    Some(app) => {
                        if let Err(e) = reveal_external(&app) {
                            self.toast(format!("Couldn't show Rift Helper: {e}"));
                        }
                    }
                    None => log::info!("permissions: no Rift Helper.app in this run"),
                }
            }
            ClickTarget::SettingsRestartHelper => {
                self.win.confirm = Some(ConfirmClose::new(
                    ConfirmAction::RestartHelper,
                    self.running_in(CloseScope::App),
                ));
            }
            ClickTarget::SettingsRingBell => {
                log::info!("bell: rung from Settings ({:?})", self.config.bell);
                self.ring_bell();
            }
            ClickTarget::SettingsText(id) => self.start_text_edit(id),
            ClickTarget::ProfileRow(i) => self.press_profile_row(*i),
            ClickTarget::Profile(i, op) => self.profile_op(*i, *op),
            ClickTarget::ProfileAdd => self.add_profile(),
            ClickTarget::AiAccountRow(i) => self.press_account_row(*i),
            ClickTarget::AiAccount(i, op) => self.account_op(*i, *op, event_loop),
            ClickTarget::AiAccountAdd => self.add_ai_account(),
            ClickTarget::Collection(kind, i, op) => self.collection_op(*kind, *i, *op, event_loop),
            ClickTarget::SettingsCopyVersion => {
                if self.copy_to_clipboard(format!("v{}", env!("CARGO_PKG_VERSION"))) {
                    self.toast_done("Copied version".into());
                }
            }
            ClickTarget::SettingsOpenConfig => {
                if let Some(path) = rift_core::config::config_path() {
                    self.open_config_viewer(&path);
                }
            }
            ClickTarget::SettingsToggle("launch_at_login") => {
                self.toggle_launch_at_login();
                self.save_config();
            }
            ClickTarget::SettingsToggle("profile.admin") => {
                if let Some(i) = self.win.settings.profile_open
                    && let Err(e) = self.edit_profile(i, |p| p.admin = !p.admin)
                {
                    self.win.settings.profile_error = Some(e);
                }
            }
            ClickTarget::SettingsToggle(id) => self.flip_setting(id),
            ClickTarget::SettingsStep(id, dir) => self.step_setting(id, *dir),
            ClickTarget::SettingsEditPrompt => {
                self.win.prompt_editor =
                    Some(crate::views::prompt_editor::new(&self.config.prompt_chips));
            }
            ClickTarget::SettingsEditToolbar => self.open_toolbar_editor(),
            ClickTarget::SettingsSegment(id, v) => self.pick_segment(id, *v),
            ClickTarget::SettingsCycle(id) => self.open_select(id),
            ClickTarget::SettingsSlider(id) => {
                let rect = self
                    .win
                    .hits
                    .iter()
                    .find(|h| matches!(&h.target, ClickTarget::SettingsSlider(s) if s == id))
                    .map(|h| h.rect);
                if let Some(rect) = rect {
                    self.win.slider_drag = Some((id, rect));
                    let t = ((self.win.mouse.0 - rect[0] - 8.0) / (rect[2] - 16.0)).clamp(0.0, 1.0);
                    self.set_slider(id, t);
                }
            }
            ClickTarget::SettingsKeybind(action) => {
                self.win.settings.recording = Some(action.clone());
            }
            ClickTarget::SettingsKeybindReset(action) => {
                self.win.settings.recording = None;
                self.config.keybindings.remove(action);
                self.save_config();
                self.apply_config();
                self.toast_done(format!("{action} restored to its default shortcut"));
            }
            ClickTarget::SettingsKeybindResetAll => {
                self.win.settings.recording = None;
                if !self.config.keybindings.is_empty() {
                    self.config.keybindings.clear();
                    self.save_config();
                    self.apply_config();
                    self.toast_done("Every shortcut restored to its default".into());
                }
            }
            ClickTarget::SettingsReloadConfig => self.reload_config(),
            ClickTarget::SettingsThemeFilter(i) => {
                if let Some(f) = settings::ThemeFilter::ALL.get(*i as usize) {
                    self.win.settings.theme_filter = *f;
                }
            }
            ClickTarget::SettingsOpenThemes => match rift_core::config::themes_dir() {
                Some(dir) => match std::fs::create_dir_all(&dir) {
                    Ok(()) => self.open_target_external(&dir.to_string_lossy()),
                    Err(e) => {
                        self.toast_error(format!("Could not make {}: {e}", dir.display()));
                    }
                },
                None => self.toast_error("No themes folder: the config folder is unknown".into()),
            },
            ClickTarget::SettingsTheme(i) => {
                let names = rift_core::theme::available_themes();
                if let Some(name) = names.into_iter().nth(*i as usize) {
                    self.pick_theme(&name);
                }
            }
            // `click_target` names every target once
            _ => debug_assert!(false, "not one of the settings targets: {target:?}"),
        }
    }

    /// Use the theme `name` (a tile, "Theme: NAME"). Matching the system, one
    /// for the other appearance does not show yet: say when it will.
    pub(super) fn pick_theme(&mut self, name: &str) {
        self.config.pick_theme(name);
        self.save_config();
        self.apply_config();
        if self.config.shown_theme(self.os_light) != name {
            let names = rift_core::theme::available_themes();
            let label = names
                .iter()
                .position(|n| n == name)
                .and_then(|i| rift_core::theme::picker_labels(&names).into_iter().nth(i))
                .unwrap_or_else(|| name.to_string());
            let when = if self.os_light { "dark" } else { "light" };
            self.toast_done(format!("{label} shows while the system is {when}"));
        }
    }

    /// A switch.
    fn flip_setting(&mut self, id: &'static str) {
        let c = &mut self.config;
        match id {
            "cursor_blink" => c.cursor_blink = !c.cursor_blink,
            "cursor_hollow_unfocused" => c.cursor_hollow_unfocused = !c.cursor_hollow_unfocused,
            "ligatures" => c.ligatures = !c.ligatures,
            "restore_session" => c.restore_session = !c.restore_session,
            "vim_mode" => c.vim_mode = !c.vim_mode,
            "autosuggestions" => c.autosuggestions = !c.autosuggestions,
            "autosuggestion_hint" => c.autosuggestion_hint = !c.autosuggestion_hint,
            "autosuggestion_ignore_button" => {
                c.autosuggestion_ignore_button = !c.autosuggestion_ignore_button
            }
            "completions_open_while_typing" => {
                c.completions_open_while_typing = !c.completions_open_while_typing
            }
            "shell_completions" => {
                c.shell_completions = !c.shell_completions;
                if !c.shell_completions {
                    // the warm shells are not needed any more
                    std::thread::spawn(rift_core::shell_complete::stop_all);
                }
            }
            "autocomplete_pairs" => c.autocomplete_pairs = !c.autocomplete_pairs,
            // Windows' acrylic is on or off: 20 px is the default radius
            "window_blur" => c.window_blur = if c.blur() > 1 { 1 } else { 20 },
            "copy_on_select" => c.copy_on_select = !c.copy_on_select,
            "notify_on_completion" => c.notify_on_completion = !c.notify_on_completion,
            "alias_expansion" => c.alias_expansion = !c.alias_expansion,
            "error_underline" => c.error_underline = !c.error_underline,
            "command_corrections" => c.command_corrections = !c.command_corrections,
            "subshell_offer" => c.subshell_offer = !c.subshell_offer,
            "rich_input_auto" => c.rich_input_auto = !c.rich_input_auto,
            "confirm_close_running" => c.confirm_close_running = !c.confirm_close_running,
            "confirm_multiline_paste" => c.confirm_multiline_paste = !c.confirm_multiline_paste,
            "durable_sessions" => c.durable_sessions = !c.durable_sessions,
            "hotkey_window" => c.hotkey_window = !c.hotkey_window,
            "hotkey_window_hide_on_blur" => {
                c.hotkey_window_hide_on_blur = !c.hotkey_window_hide_on_blur
            }
            "check_for_updates" => c.check_for_updates = !c.check_for_updates,
            // on: the windows start a gateway; off: it exits by itself
            "remote_access" => c.remote_access = !c.remote_access,
            "remote_menu_bar_icon" => c.remote_menu_bar_icon = !c.remote_menu_bar_icon,
            // the running gateway starts or stops the tunnel itself
            "remote_tunnel" => c.remote_tunnel = !c.remote_tunnel,
            // off deletes the saved output (apply_config)
            "save_transcripts" => c.save_transcripts = !c.save_transcripts,
            "mouse_reporting" => c.mouse_reporting = !c.mouse_reporting,
            "option_as_meta" => {
                // the right key keeps what it did: it followed this
                // setting while unset
                c.right_option_as_meta = Some(c.right_option_meta());
                c.option_as_meta = !c.option_as_meta;
            }
            "right_option_as_meta" => c.right_option_as_meta = Some(!c.right_option_meta()),
            "middle_click_paste" => c.middle_click_paste = !c.middle_click_paste,
            "explorer_hidden_files" => c.explorer_hidden_files = !c.explorer_hidden_files,
            "tab_bar_with_one_tab" => c.tab_bar_with_one_tab = !c.tab_bar_with_one_tab,
            "sticky_command_header" => c.sticky_command_header = !c.sticky_command_header,
            "block_dividers" => c.block_dividers = !c.block_dividers,
            "jump_to_bottom_button" => c.jump_to_bottom_button = !c.jump_to_bottom_button,
            "dim_inactive_panes" => c.dim_inactive_panes = !c.dim_inactive_panes,
            "focus_follows_mouse" => c.focus_follows_mouse = !c.focus_follows_mouse,
            "notifications.enabled" => c.notifications.enabled = !c.notifications.enabled,
            "notifications.toasts" => c.notifications.toasts = !c.notifications.toasts,
            "notifications.command_failed" => {
                c.notifications.command_failed = !c.notifications.command_failed
            }
            "notifications.agent_task_completed" => {
                c.notifications.agent_task_completed = !c.notifications.agent_task_completed
            }
            "notifications.needs_attention" => {
                c.notifications.needs_attention = !c.notifications.needs_attention
            }
            "notifications.password_prompt" => {
                c.notifications.password_prompt = !c.notifications.password_prompt
            }
            "notify_ai_limit" => c.notify_ai_limit = !c.notify_ai_limit,
            "ai_limits.pacing" => c.ai_limits.pacing = !c.ai_limits.pacing,
            "notifications.play_sound" => c.notifications.play_sound = !c.notifications.play_sound,
            "alt_screen_padding" => c.alt_screen_padding = !c.alt_screen_padding,
            "bold_is_bright" => c.bold_is_bright = !c.bold_is_bright,
            "always_on_top" => c.always_on_top = !c.always_on_top,
            "snap_to_cells" => c.snap_to_cells = !c.snap_to_cells,
            "resize_overlay" => c.resize_overlay = !c.resize_overlay,
            "wheel_zoom" => c.wheel_zoom = !c.wheel_zoom,
            "mask_secrets" => c.mask_secrets = !c.mask_secrets,
            "show_progress" => c.show_progress = !c.show_progress,
            "request_attention" => c.request_attention = !c.request_attention,
            "trim_paste" => c.trim_paste = !c.trim_paste,
            "discover_shells" => c.discover_shells = !c.discover_shells,
            _ => {}
        }
        self.save_config();
        // turned on: the installed shells not offered yet become
        // profiles now, not at the next launch
        if id == "discover_shells"
            && self.config.discover_shells
            && let Some(file) = self.shells_file()
        {
            match rift_core::generated::sync_default(&file) {
                Ok(Some(_)) => {
                    self.load_config(false);
                    self.refresh_config_panes();
                }
                Ok(None) => {}
                Err(e) => self.toast_error(format!("Installed shells not added: {e}")),
            }
        }
        self.apply_config();
    }

    /// A stepper's minus or plus.
    fn step_setting(&mut self, id: &'static str, dir: i8) {
        let c = &mut self.config;
        let d = dir as i64;
        match id {
            "font_size" => {
                // from the applied size: a NaN or out-of-range value still steps
                c.font_size = (c.font_size() + d as f32).clamp(8.0, 28.0);
            }
            "scrollback" => {
                c.scrollback = (c.scrollback as i64 + d * 1000).clamp(1000, 1_000_000) as usize;
            }
            "notify_threshold_secs" => {
                c.notify_threshold_secs =
                    (c.notify_threshold_secs as i64 + d * 5).clamp(0, 3600) as u64;
            }
            // the left and right padding in effect: a per-side
            // value in config.toml would otherwise override the step
            "window_padding" => {
                let now = c.paddings(false).left;
                c.window_padding = (now + d as f32 * 2.0).clamp(0.0, 40.0);
                c.window_padding_left = None;
                c.window_padding_right = None;
            }
            "wheel_scroll_lines" => {
                c.wheel_scroll_lines = (c.wheel_lines() as i64 + d).clamp(1, 20) as u8;
            }
            "hotkey_window_height" => {
                c.hotkey_window_height =
                    (i64::from(c.hotkey_window_height()) + d * 5).clamp(20, 100) as u8;
            }
            "notifications.toast_secs" => {
                let secs = c.notifications.toast_duration().as_secs() as i64;
                c.notifications.toast_secs = (secs + d).clamp(2, 60) as u64;
            }
            "font_weight" | "bold_font_weight" => {
                let (regular, bold) = c.font_weights();
                let now = if id == "font_weight" { regular } else { bold };
                let next = (i64::from(now) + d * 100).clamp(100, 900) as u16;
                if id == "font_weight" {
                    c.font_weight = next;
                } else {
                    c.bold_font_weight = next;
                }
            }
            "minimum_contrast" => {
                c.minimum_contrast = (c.min_contrast() + d as f32 * 0.5).clamp(1.0, 21.0);
            }
            "window_width" | "window_height" => {
                let (w, h) = c.window_size();
                if id == "window_width" {
                    c.window_width = (w as f32 + d as f32 * 20.0).clamp(320.0, 16384.0);
                } else {
                    c.window_height = (h as f32 + d as f32 * 20.0).clamp(200.0, 16384.0);
                }
            }
            "window_padding_top" | "window_padding_bottom" => {
                let pad = c.paddings(false);
                if id == "window_padding_top" {
                    c.window_padding_top = Some((pad.top + d as f32 * 2.0).clamp(0.0, 40.0));
                } else {
                    c.window_padding_bottom = Some((pad.bottom + d as f32 * 2.0).clamp(0.0, 40.0));
                }
            }
            // off, then doubling from 16 KiB
            "large_paste_warning" => {
                let now = c.large_paste_warning;
                c.large_paste_warning = match (d > 0, now) {
                    (true, 0) => 16,
                    (true, n) => n.saturating_mul(2).min(1 << 20),
                    (false, n) if n <= 16 => 0,
                    (false, n) => n / 2,
                };
            }
            "hotkey_window_width" => {
                c.hotkey_window_width =
                    (i64::from(c.hotkey_window_width()) + d * 5).clamp(20, 100) as u8;
            }
            _ => {}
        }
        self.save_config();
        self.apply_config();
    }

    /// One option of a segmented control.
    fn pick_segment(&mut self, id: &'static str, v: u8) {
        use rift_core::{Bell, CursorStyle, InputPosition, PromptMode};
        let mut custom_dir = false;
        let c = &mut self.config;
        match id {
            "sync_os_theme" => c.set_appearance(match v {
                0 => rift_core::Appearance::Match,
                1 => rift_core::Appearance::Light,
                _ => rift_core::Appearance::Dark,
            }),
            "cursor_style" => {
                c.cursor_style = match v {
                    0 => CursorStyle::Block,
                    1 => CursorStyle::Bar,
                    2 => CursorStyle::Underline,
                    3 => CursorStyle::Hollow,
                    _ => CursorStyle::DoubleUnderline,
                }
            }
            "input_position" => {
                c.input_position = if v == 1 {
                    InputPosition::Top
                } else {
                    InputPosition::Bottom
                }
            }
            "blocks_start" => {
                c.blocks_start = if v == 1 {
                    rift_core::BlocksStart::Top
                } else {
                    rift_core::BlocksStart::Bottom
                }
            }
            "control_api" => {
                c.control_api = ["off", "navigate", "full"]
                    .get(v as usize)
                    .unwrap_or(&"navigate")
                    .to_string();
            }
            "ai_limits.percent" => {
                use rift_core::ai_limits::Percent;
                c.ai_limits.percent = if v == 1 { Percent::Left } else { Percent::Used };
            }
            "ai_limits.reset" => {
                use rift_core::ai_limits::Reset;
                c.ai_limits.reset = if v == 1 { Reset::Left } else { Reset::Date };
            }
            "link_click" => {
                c.link_click = if v == 1 { "open" } else { "prompt" }.into();
            }
            "clipboard_access" => {
                c.clipboard_access = ["off", "write", "read_write"]
                    .get(v as usize)
                    .unwrap_or(&"write")
                    .to_string();
            }
            "layout" => {
                c.layout = if v == 1 {
                    rift_core::Layout::Classic
                } else {
                    rift_core::Layout::Cards
                }
            }
            "tab_layout" => {
                c.tab_layout = if v == 1 {
                    rift_core::TabLayout::Vertical
                } else {
                    rift_core::TabLayout::Horizontal
                }
            }
            "tab_style" => {
                c.tab_style = match v {
                    0 => rift_core::TabStyle::Dot,
                    1 => rift_core::TabStyle::Underline,
                    _ => rift_core::TabStyle::Detailed,
                }
            }
            "tab_close_button" => {
                c.tab_close_button = match v {
                    0 => rift_core::TabCloseButton::Hover,
                    1 => rift_core::TabCloseButton::Always,
                    _ => rift_core::TabCloseButton::Never,
                }
            }
            "tab_close_side" => {
                c.tab_close_side = if v == 1 {
                    rift_core::TabCloseSide::Left
                } else {
                    rift_core::TabCloseSide::Right
                }
            }
            "tab_bar" => {
                c.tab_bar = match v {
                    0 => rift_core::TabBarVisibility::Always,
                    1 => rift_core::TabBarVisibility::HideFullscreen,
                    _ => rift_core::TabBarVisibility::OnHover,
                }
            }
            "block_spacing" => {
                c.block_spacing = if v == 1 {
                    rift_core::BlockSpacing::Normal
                } else {
                    rift_core::BlockSpacing::Compact
                }
            }
            "new_tab_placement" => {
                c.new_tab_placement = if v == 1 {
                    rift_core::NewTabPlacement::AfterCurrent
                } else {
                    rift_core::NewTabPlacement::End
                }
            }
            "rich_input_submit" => {
                c.rich_input_submit = if v == 1 {
                    rift_core::RichInputSubmit::CmdEnter
                } else {
                    rift_core::RichInputSubmit::Enter
                }
            }
            "elapsed_counts" => {
                c.elapsed_counts = if v == 1 {
                    rift_core::ElapsedCounts::Running
                } else {
                    rift_core::ElapsedCounts::Always
                }
            }
            "prompt" => {
                c.prompt = if v == 1 {
                    PromptMode::Shell
                } else {
                    PromptMode::Rift
                }
            }
            "working_directory" => match v {
                0 => c.working_directory = "previous".into(),
                1 => c.working_directory = "home".into(),
                // Custom: its Folder field shows (home until one is
                // typed) and takes the keyboard; a path already set stays
                _ => {
                    if matches!(c.working_directory.trim(), "" | "previous" | "home") {
                        c.working_directory = "~".into();
                    }
                    custom_dir = true;
                }
            },
            "bell" => {
                c.bell = match v {
                    0 => Bell::Visual,
                    1 => Bell::Audible,
                    2 => Bell::Both,
                    _ => Bell::None,
                }
            }
            "typing_echo" => {
                c.typing_echo = match v {
                    0 => rift_core::TypingEcho::Automatic,
                    1 => rift_core::TypingEcho::Always,
                    _ => rift_core::TypingEcho::Off,
                }
            }
            "ambiguous_width" => {
                c.ambiguous_width = if v == 1 {
                    rift_core::AmbiguousWidth::Wide
                } else {
                    rift_core::AmbiguousWidth::Narrow
                }
            }
            "launch_mode" => {
                c.launch_mode = match v {
                    0 => rift_core::LaunchMode::Default,
                    1 => rift_core::LaunchMode::Maximized,
                    _ => rift_core::LaunchMode::Fullscreen,
                }
            }
            "tab_switch_order" => {
                c.tab_switch_order = if v == 1 {
                    rift_core::TabSwitchOrder::Mru
                } else {
                    rift_core::TabSwitchOrder::InOrder
                }
            }
            "scrollbar" => {
                c.scrollbar = match v {
                    0 => rift_core::ScrollbarMode::Auto,
                    1 => rift_core::ScrollbarMode::Always,
                    _ => rift_core::ScrollbarMode::Never,
                }
            }
            "close_on_exit" => {
                c.close_on_exit = match v {
                    0 => rift_core::CloseOnExit::Always,
                    1 => rift_core::CloseOnExit::Graceful,
                    _ => rift_core::CloseOnExit::Never,
                }
            }
            "vim_clipboard" => {
                c.vim_clipboard = if v == 1 { "unnamed" } else { "none" }.into();
            }
            "tab_behavior" => {
                c.tab_behavior = if v == 1 {
                    rift_core::TabBehavior::Autosuggestion
                } else {
                    rift_core::TabBehavior::Completions
                }
            }
            "shell_widgets" => {
                c.shell_widgets = if v == 1 {
                    rift_core::ShellWidgets::Rift
                } else {
                    rift_core::ShellWidgets::Auto
                }
            }
            "hotkey_window_edge" => {
                c.hotkey_window_edge = match v {
                    0 => rift_core::HotkeyEdge::Top,
                    1 => rift_core::HotkeyEdge::Bottom,
                    2 => rift_core::HotkeyEdge::Left,
                    _ => rift_core::HotkeyEdge::Right,
                }
            }
            _ => {}
        }
        self.save_config();
        self.apply_config();
        if custom_dir {
            self.start_text_edit("working_directory.path");
        }
    }

    /// Remote access: pairing, the relay and paired phones.
    pub(super) fn click_remote(&mut self, target: &ClickTarget) {
        match target {
            ClickTarget::RemotePair => {
                self.win.settings.remote.pairing = None;
                self.poll_remote(true);
                self.start_pairing();
            }
            ClickTarget::RemoteViewOnly => {
                // a shown code was made with the other permission: it stops
                // working, and the next one carries the new one
                self.cancel_pairing();
                let v = &mut self.win.settings.remote;
                v.view_only = !v.view_only;
            }
            ClickTarget::RemotePairCancel => self.cancel_pairing(),
            ClickTarget::RemoteHistory => {
                let v = &mut self.win.settings.remote;
                v.history_open = !v.history_open;
            }
            ClickTarget::RemoteInstallTunnel => self.install_cloudflared(),
            ClickTarget::RemoteCopyLink => {
                if let Some(url) = self
                    .win
                    .settings
                    .remote
                    .pairing
                    .as_ref()
                    .map(|p| p.url.clone())
                    && self.copy_to_clipboard(url)
                {
                    self.toast_done("Copied pairing link".into());
                }
            }
            ClickTarget::RemoteRelay => {
                if self.win.settings.remote.relay_edit.is_none() {
                    self.win.settings.remote.relay_edit = Some(self.config.remote_relay.clone());
                    self.win.settings.text_all_selected = false;
                }
                self.win.settings.focus = Some(ClickTarget::RemoteRelay);
            }
            ClickTarget::RemoteRelayRetry => {
                // the gateway's relay connection retries at once; its new
                // state shows with the next poll
                if let Some(dir) = crate::remote::registry_dir()
                    && let Err(e) = rift_remote::registry::request_relay_retry(&dir)
                {
                    self.toast_error(format!("Could not ask the gateway to retry: {e}"));
                } else {
                    // under the 1 s poll, so the next poll ends it
                    self.remote.retry_shown_until =
                        Some(Instant::now() + Duration::from_millis(900));
                }
                self.poll_remote(true);
            }
            ClickTarget::RemoteRelaySettings => {
                let v = &mut self.win.settings.remote;
                v.relay_open = !v.relay_open;
            }
            ClickTarget::RemotePermission(id, view) => {
                let name = self
                    .win
                    .settings
                    .remote
                    .devices
                    .iter()
                    .find(|d| d.id == *id)
                    .map_or_else(|| id.clone(), |d| d.name.clone());
                let already = self
                    .win
                    .settings
                    .remote
                    .devices
                    .iter()
                    .any(|d| d.id == *id && d.view_only == *view);
                if already {
                    // pressing the selected option changes nothing
                } else if *view {
                    // lowering needs no confirmation
                    self.set_device_permission(id, &name, true);
                } else {
                    self.win.confirm = Some(ConfirmClose::new(
                        ConfirmAction::AllowOperate {
                            id: id.clone(),
                            name: name.clone(),
                        },
                        vec![name],
                    ));
                }
            }
            ClickTarget::RemoteRevoke(id) => {
                let name = self
                    .win
                    .settings
                    .remote
                    .devices
                    .iter()
                    .find(|d| d.id == *id)
                    .map_or_else(|| id.clone(), |d| d.name.clone());
                self.win.confirm = Some(ConfirmClose::new(
                    ConfirmAction::RevokeDevice {
                        id: id.clone(),
                        name: name.clone(),
                    },
                    vec![name],
                ));
            }
            // `click_target` names every target once
            _ => debug_assert!(false, "not one of the remote targets: {target:?}"),
        }
    }
}
