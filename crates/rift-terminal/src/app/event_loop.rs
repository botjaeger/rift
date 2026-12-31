//! The winit event loop: windows, events, and when the next frame is due.

use super::*;

/// Native traffic lights, centred on the tab strip like Linux's drawn ones.
#[cfg(target_os = "macos")]
pub(super) fn place_traffic_lights(window: &Window) {
    crate::traffic_lights::place(
        window,
        tabbar::bar_h() as f64,
        tabbar::TRAFFIC_X as f64,
        tabbar::TRAFFIC_GAP as f64,
    );
}

/// The earlier of two optional deadlines.
pub(super) fn earliest(a: Option<Instant>, b: Option<Instant>) -> Option<Instant> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// Between a headless window's frames on Windows (`App::draw_hidden`): two
/// fit between a script's steps.
const HIDDEN_FRAME: Duration = Duration::from_millis(20);

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.win.window.is_some() {
            return;
        }

        self.display = crate::display_options::DisplayOptions::read(self.script.is_some());
        #[cfg(target_os = "macos")]
        if self.script.is_none() {
            let proxy = self.proxy.clone();
            crate::display_options::watch(move || {
                let _ = proxy.send_event(UserEvent::DisplayOptions);
            });
        }
        self.write_first_run();
        self.load_config(true);
        self.recall_settings_page();
        // did the last run end on purpose? A marker left by a process that is
        // gone says it crashed (a scripted run only when asked: tests reuse
        // their scratch directories)
        let crash_check =
            (!self.headless || std::env::var_os("RIFT_CRASH_CHECK").is_some()) && !self.admin_apart;
        let crashed = crash_check && rift_core::session_state::previous_run_crashed();
        if crash_check {
            rift_core::session_state::mark_running();
        }
        // an update's restart restores from its own file, whatever
        // restore_session says (the dialog promised the tabs come back)
        let restored = if let Some(file) = &crate::updater::launch().restore {
            rift_core::session_state::load_from(file)
        } else if self.persist_session {
            // a crash restores its tabs (and reattaches the shells) whatever
            // restore_session says
            rift_core::session_state::load().filter(|_| crashed || self.config.restore_session)
        } else {
            None
        };
        // last window frame (only when it is still a sane size)
        let frame = restored
            .as_ref()
            .and_then(|s| s.window)
            .filter(|f| f.width >= 320.0 && f.height >= 200.0);
        self.create_window(event_loop, frame);

        let git_proxy = self.proxy.clone();
        self.agent_dirs = Some(agent_dir::AgentDirWorker::new(self.proxy.clone()));
        self.git = Some(GitWorker::new(Arc::new(move |pane, info| {
            let _ = git_proxy.send_event(UserEvent::GitStatus(pane, info));
        })));
        let pr_proxy = self.proxy.clone();
        self.pr_worker = Some(rift_core::github::PrWorker::new(Arc::new(
            move |pane, info| {
                let _ = pr_proxy.send_event(UserEvent::PrStatus(pane, info));
            },
        )));
        let docker_proxy = self.proxy.clone();
        self.docker_worker = Some(rift_core::docker::DockerWorker::new(Arc::new(
            move |pane, info| {
                let _ = docker_proxy.send_event(UserEvent::DockerStatus(pane, info));
            },
        )));

        let watch_proxy = self.proxy.clone();
        self._watcher = rift_core::watch::watch(Arc::new(move || {
            let _ = watch_proxy.send_event(UserEvent::ConfigReloaded);
        }));

        #[cfg(target_os = "macos")]
        {
            let menu_proxy = self.proxy.clone();
            muda::MenuEvent::set_event_handler(Some(move |e: muda::MenuEvent| {
                let _ = menu_proxy.send_event(UserEvent::Menu(e.id.0));
            }));
            // clicks on Rift's desktop notifications come back to the pane
            let notify_proxy = std::sync::Mutex::new(self.proxy.clone());
            crate::notify::set_response_handler(move |r| {
                if let Ok(p) = notify_proxy.lock() {
                    let _ = p.send_event(UserEvent::NotificationResponse(r));
                }
            });
            self.refresh_notify_permission();
            crate::status_item::install_dock_menu();
            // the Dock's Quit and AppleScript's quit take the app's quit
            let quit_proxy = std::sync::Mutex::new(self.proxy.clone());
            crate::quit::route_app_quit(move || {
                if let Ok(p) = quit_proxy.lock() {
                    let _ = p.send_event(UserEvent::QuitRequested);
                }
            });
        }

        self.sync_control_server();

        self.apply_config();
        self.launch_configs = rift_core::launch::load_all();

        self.import_shell_history();

        // shells a phone started while Rift was closed (background.rs)
        let adopted = if self.config.durable_sessions && self.durable_allowed {
            crate::background::adopt()
        } else {
            Vec::new()
        };
        match restored {
            Some(saved) if !saved.tabs.is_empty() => {
                // restoring must not rewrite the file tab by tab
                let persist = std::mem::replace(&mut self.persist_session, false);
                // bounded like a typed one (the file may be hand-edited)
                self.win.name = saved
                    .window_name
                    .as_deref()
                    .and_then(window_opts::clean_window_name);
                self.apply_window_title();
                for tab in &saved.tabs {
                    self.restore_tab(tab);
                }
                self.win.active = saved.active.min(self.win.tabs.len() - 1);
                self.restore_tab_groups(&saved.groups, &saved.tabs);
                // the other windows, in their order; the first is served
                let first = self.win_id();
                for other in &saved.other_windows {
                    self.open_saved_window(event_loop, other);
                }
                if let Some(id) = first {
                    self.enter_window(id);
                    self.note_window_focus(id);
                    if self.window_count() > 1
                        && let Some(w) = self.shown_window()
                    {
                        w.focus_window();
                    }
                }
                self.persist_session = persist;
                self.save_session();
                if crashed {
                    // not something you just did: Rift's own card
                    self.app_note(
                        "Rift didn\u{2019}t quit normally last time".into(),
                        "Your tabs are back".into(),
                        AppNoteAction::None,
                        false,
                    );
                }
            }
            _ if !adopted.is_empty() => {}
            _ => self.spawn_first_tab(),
        }
        if !adopted.is_empty() {
            for &id in &adopted {
                self.next_attach = Some(id);
                self.spawn_tab_at(None);
            }
            // your phone did it, not you here: Rift's own card
            self.app_note(
                match adopted.len() {
                    1 => "A tab your phone opened while Rift was closed".into(),
                    n => format!("{n} tabs your phone opened while Rift was closed"),
                },
                String::new(),
                AppNoteAction::None,
                false,
            );
            self.save_session();
        }
        self.open_start_links(event_loop);
        self.start_ai_limits();
        self.load_shell_env();
        self.plan_start_confirmation();
        self.sync_update_checks();
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        // a window closed a moment ago may still have events queued
        if !self.enter_window(window_id) {
            return;
        }
        let Some(window) = self.win.window.clone() else {
            return;
        };
        self.sync_tab_panels();
        if let Some(a11y) = &mut self.win.a11y {
            a11y.process_event(&window, &event);
        }

        match event {
            WindowEvent::CloseRequested => {
                self.request_close(CloseScope::Window, event_loop);
            }
            WindowEvent::Resized(size) => {
                if let Some(gpu) = &mut self.win.gpu {
                    gpu.resize(size.width, size.height);
                }
                self.win.resized_at = Some(Instant::now());
                let _ = self.win.frame_to_save();
                #[cfg(target_os = "macos")]
                place_traffic_lights(&window);
                // full screen entered or left (`tab_bar = "hide_fullscreen"`)
                self.sync_window_buttons();
                window.request_redraw();
            }
            #[cfg(windows)]
            WindowEvent::Moved(_) => {
                let _ = self.win.frame_to_save();
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                window.request_redraw();
            }
            WindowEvent::ThemeChanged(t) => {
                self.os_light = t == winit::window::Theme::Light;
                if self.config.sync_os_theme {
                    self.apply_config();
                }
            }
            WindowEvent::Focused(f) => {
                self.win.focused = f;
                if f {
                    self.note_window_focus(window_id);
                }
                // the button's release goes to whatever took focus: a drag
                // in progress ends here, keeping what it selected, or it
                // would follow (and edge-scroll) the bare pointer
                self.hotkey_window_focus(f);
                // ⌘Tab away: the hold ends with the focus
                self.win.hint_hold = None;
                if !f {
                    self.win.press_at = None;
                    self.win.pending_sel = None;
                    // so does a drag selecting in the file viewer
                    self.win.viewer.line_drag = false;
                    if let Some(e) = self.win.viewer.edit.as_mut() {
                        e.dragging = false;
                    }
                } else if self.win.settings.open {
                    // back from System Settings: show what was chosen there
                    self.refresh_notify_permission();
                    if self.permissions_page_open() {
                        self.refresh_permissions();
                    }
                }
                self.sync_focus();
                // AppKit may lay the titlebar out again on key-state changes
                #[cfg(target_os = "macos")]
                place_traffic_lights(&window);
                window.request_redraw();
            }
            WindowEvent::Ime(ime) => match ime {
                winit::event::Ime::Preedit(text, _) => {
                    self.win.preedit = text;
                    window.request_redraw();
                }
                winit::event::Ime::Commit(text) => self.commit_text(&text, event_loop, &window),
                winit::event::Ime::Enabled | winit::event::Ime::Disabled => {
                    self.win.preedit.clear();
                    window.request_redraw();
                }
            },
            WindowEvent::DroppedFile(path) => {
                self.drop_file(&path);
                window.request_redraw();
            }
            WindowEvent::ModifiersChanged(m) => {
                self.win.modifiers = m.state();
                use winit::keyboard::ModifiersKeyState::Pressed;
                self.win.alt_sides = (m.lalt_state() == Pressed, m.ralt_state() == Pressed);
                // ⌃ released: ⌃Tab's switcher switches
                self.tab_switcher_modifiers();
                // ⌘ held alone: the tabs' numbers after a moment
                self.track_hint_hold();
                self.update_cursor_icon(&window);
                window.request_redraw();
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let press = input::KeyPress::from(&event);
                if press.released {
                    self.on_key_release(&press);
                    return;
                }
                // the input method owns keys while it is composing
                if !self.win.preedit.is_empty() {
                    return;
                }
                self.on_key(&press, event_loop, &window);
            }
            WindowEvent::CursorLeft { .. } => {
                self.win.pointer_in = false;
                if self.track_strip(None) {
                    window.request_redraw();
                }
                if self.win.review.pointer.take().is_some()
                    && !self.win.review.hover_rows.is_empty()
                {
                    window.request_redraw();
                }
                if self.win.tip_shown.is_some() {
                    window.request_redraw();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let scale = window.scale_factor() as f32;
                let pos = (position.x as f32 / scale, position.y as f32 / scale);
                self.on_cursor_moved(pos, &window);
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: winit::event::MouseButton::Right,
                ..
            } => self.on_right_press(&window),
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button: winit::event::MouseButton::Right,
                ..
            } => self.on_other_button(crate::mouse::RIGHT, false, &window),
            WindowEvent::MouseInput {
                state,
                button: winit::event::MouseButton::Middle,
                ..
            } => self.on_other_button(
                crate::mouse::MIDDLE,
                state == ElementState::Pressed,
                &window,
            ),
            WindowEvent::MouseInput {
                state,
                button: winit::event::MouseButton::Left,
                ..
            } => self.on_left(state, event_loop, &window),
            WindowEvent::MouseWheel { delta, .. } => self.on_wheel(delta, &window),
            WindowEvent::RedrawRequested => self.on_redraw(&window),
            _ => {}
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, mut event: UserEvent) {
        self.route_user_event(&mut event);
        self.sync_tab_panels();
        match event {
            UserEvent::PtyWakeup(pane) => {
                if let Some((_, seen)) = &mut self.latency_probe {
                    *seen = true;
                }
                self.record_completions(pane);
                self.save_transcript_if_changed(pane);
                self.flush_pending_commands(pane);
                self.check_password_prompt(pane);
                self.check_correction(pane);
                self.take_shell_widget_result(pane);
                let active_idx = self.win.active;
                if let Some((_, tab)) = self.find_tab_of_pane(pane)
                    && let Some(p) = tab.pane_mut(pane)
                {
                    p.boot.output(&p.session);
                    let now = std::time::Instant::now();
                    p.last_output = Some(now);
                    p.screen_activity.output(now, p.session.inputs());
                }
                if let Some((idx, tab)) = self.find_tab_of_pane(pane) {
                    if idx == active_idx {
                        if tab.active().is_some_and(|p| p.session.id == pane) {
                            self.win.search_stale = true;
                        }
                        self.request_output_frame();
                    } else {
                        // a fresh shell's startup (its first prompt) is no
                        // news: only output after a command counts
                        let ran = tab.pane(pane).is_some_and(|p| {
                            p.session
                                .blocks
                                .lock()
                                .unwrap()
                                .iter()
                                .any(|b| !b.command.trim().is_empty())
                        });
                        if ran {
                            tab.mark_activity(pane);
                        }
                        if let Some(p) = tab.pane(pane) {
                            p.session
                                .dirty
                                .store(false, std::sync::atomic::Ordering::Release);
                        }
                        if let Some(w) = &self.win.window {
                            w.request_redraw(); // tab bar dot
                        }
                    }
                }
            }
            UserEvent::PtyTitle(pane, title) => {
                if let Some((_, tab)) = self.find_tab_of_pane(pane) {
                    if let Some(p) = tab.pane_mut(pane) {
                        p.title = title.clone();
                    }
                    tab.title = title;
                }
                if let Some(w) = &self.win.window {
                    w.request_redraw();
                }
            }
            UserEvent::PtyAltScreen(pane) => self.settle_pane_owner(pane),
            UserEvent::PtyBell(pane) => {
                self.on_bell(pane);
            }
            UserEvent::GlobalHotkey => self.on_global_hotkey(event_loop),
            UserEvent::DisplayOptions => {
                let now = crate::display_options::DisplayOptions::read(self.script.is_some());
                if std::mem::replace(&mut self.display, now) != now {
                    self.apply_config();
                }
            }
            UserEvent::OpenLink(link) => self.open_link(&link, event_loop),
            UserEvent::Manual(command, text) => {
                self.manual_pending.remove(&command);
                self.manual.insert(command, text);
                // a card that shows "Looking it up" repaints with the answer
                self.each_window(|app| {
                    if app.win.tip_shown.is_some()
                        && let Some(w) = &app.win.window
                    {
                        w.request_redraw();
                    }
                });
            }
            #[cfg(target_os = "macos")]
            UserEvent::Menu(id) => self.run_menu_command(&id, event_loop),
            #[cfg(not(target_os = "macos"))]
            UserEvent::Menu(_) => {}
            UserEvent::NotificationResponse(r) => self.on_notification_response(r),
            UserEvent::NotifyPermission => {
                if let Some(w) = &self.win.window {
                    w.request_redraw();
                }
            }
            UserEvent::Permissions(window, service) => {
                self.permissions_probing = false;
                self.each_window(|app| {
                    let v = &mut app.win.settings.permissions;
                    (v.window, v.service) = (window, service);
                    if let Some(w) = &app.win.window {
                        w.request_redraw();
                    }
                });
                self.hint_helper_grant();
            }
            UserEvent::QuitRequested => {
                // the window may be hidden (global hotkey): the dialog must show
                if let Some(w) = &self.win.window
                    && !self.headless
                {
                    w.set_visible(true);
                    w.focus_window();
                }
                self.request_close(CloseScope::App, event_loop);
            }
            UserEvent::PtyClipboard(pane, text) => {
                // a copy queued before clipboard_access turned off is dropped
                if self.config.clipboard_access.trim() != "off" {
                    if let Some(p) =
                        self.find_tab_of_pane(pane)
                            .and_then(|(_, tab)| tab.pane_mut(pane))
                            .filter(|p| {
                                p.session.term.lock().mode().contains(
                                    rift_pty::alacritty_terminal::term::TermMode::ALT_SCREEN,
                                )
                            })
                    {
                        p.program_copy = Some(text.clone());
                    }
                    if self.config.remote_clipboard && text.len() <= rift_remote::MAX_PASTE {
                        // numbered by the clock too: a restarted Rift never reuses one
                        let now = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map_or(0, |d| d.as_millis() as u64);
                        let seq = self
                            .phone_copy
                            .as_ref()
                            .map_or(now, |(seq, _)| now.max(seq + 1));
                        self.phone_copy = Some((seq, text.clone()));
                    }
                    self.copy_to_clipboard(text);
                }
            }
            UserEvent::PtyClipboardLoad(pane, reply) => {
                // re-checked here: the policy may have changed since the
                // request was parsed
                if self.config.clipboard_access.trim() == "read_write" {
                    let text = self.clipboard_text();
                    if let Some((_, tab)) = self.find_tab_of_pane(pane)
                        && let Some(p) = tab.pane(pane)
                    {
                        p.session
                            .write_report((reply.0)(&text.unwrap_or_default()).as_bytes());
                    }
                }
            }
            UserEvent::PtyColorRequest(pane, index, reply) => {
                // the program's own setting (OSC 4/10/11/12) wins over the theme
                let theme = self.theme.clone();
                if let Some((_, tab)) = self.find_tab_of_pane(pane)
                    && let Some(p) = tab.pane(pane)
                    && let Some(c) = terminal::palette_color(&theme, &p.session, index)
                {
                    p.session
                        .write_report((reply.0)(agent_ui::rgb8(c)).as_bytes());
                }
            }
            // `tick_views` looks before the loop waits
            UserEvent::AgentViews => self.views_next = None,
            UserEvent::ViewColorRequest(view, index, reply) => {
                self.answer_view_color(view, index, reply);
            }
            UserEvent::PtyWindowOp(pane, params) => self.window_op(pane, &params),
            UserEvent::PtyExit(pane) => {
                self.on_pane_exit(pane, event_loop);
                if let Some(w) = &self.win.window {
                    w.request_redraw();
                }
            }
            UserEvent::ShellEnvLoaded(env) => {
                self.shell_env = Some(env);
                // the shell's PATH is known now: the tools can be found
                self.ai_limits.refresh();
                self.each_window(|app| {
                    if let Some(w) = &app.win.window {
                        w.request_redraw();
                    }
                });
            }
            UserEvent::Access(e) => self.on_access_event(e.window_event, event_loop),
            UserEvent::PtyNotify(pane, title, body) => {
                self.on_program_notification(pane, title, body);
                if let Some(w) = &self.win.window {
                    w.request_redraw();
                }
            }
            // the session service lost input or output on its own: a card
            // that stays, never a status toast
            UserEvent::PtyNotice(message) => {
                self.app_note(message, String::new(), AppNoteAction::None, true);
            }
            UserEvent::PtyServiceFailed(pane, failure) => self.on_service_failed(pane, failure),
            // the layout names the shell to reattach after a crash
            UserEvent::PtyServiceReady(_) => self.save_session(),
            UserEvent::Completions(generation, items) => self.on_completions(generation, items),
            UserEvent::CompletionsPartial(generation, items) => {
                self.on_partial_completions(generation, items)
            }
            UserEvent::SshCommand(pane, command) => {
                // the tab may have been closed meanwhile
                if self.enter_pane_window(pane) {
                    self.pending_commands.insert(pane, vec![command]);
                    // sent now if its prompt is already up, else at its
                    // first prompt (`PtyWakeup`)
                    self.flush_pending_commands(pane);
                }
            }
            UserEvent::ReviewWritten(asker, ..) if asker != self.win_id() => {}
            UserEvent::ReviewWritten(_, root, error) => {
                // The user may have moved to another repository while the write ran.
                if self.win.review.root.as_ref() == Some(&root) {
                    self.win.review.notice = error;
                    self.win.explorer.refresh();
                    self.request_review();
                    if let Some(w) = &self.win.window {
                        w.request_redraw();
                    }
                }
            }
            // the asking window's panel; one closed meanwhile drops the
            // answer (never another window's busy state or message)
            UserEvent::ReviewGit(asker, ..) if asker != self.win_id() => {}
            UserEvent::ReviewGit(_, kind, result) => self.review_git_done(kind, result),
            UserEvent::ReviewLoaded(generation, result) => {
                use crate::views::review_panel::Load;
                if generation != self.win.review.generation {
                    return; // a newer request is in flight
                }
                self.win.review.load = match result {
                    None => Load::NotARepo,
                    Some(Err(e)) => Load::Failed(e),
                    Some(Ok(r)) => {
                        self.win.review.root = Some(r.root.clone());
                        self.win.review.base =
                            self.review_bases.get(&r.root).cloned().unwrap_or_default();
                        self.win.explorer.set_statuses(r.statuses(), r.dirty_dirs());
                        self.win.explorer.set_known(&r);
                        Load::Ready(Arc::new(r))
                    }
                };
                if !matches!(self.win.review.load, Load::Ready(_)) {
                    self.win
                        .explorer
                        .set_statuses(Default::default(), Default::default());
                }
                // listings may have changed with the files
                self.win.explorer.refresh();
                if let Some(w) = &self.win.window {
                    w.request_redraw();
                }
            }
            UserEvent::Control(p)
                if matches!(p.request, crate::control::Request::Complete { .. })
                    && p.allowed(self.control_level()) =>
            {
                self.complete_remote(p);
            }
            UserEvent::Control(p)
                if matches!(
                    p.request,
                    crate::control::Request::Menu { .. } | crate::control::Request::Diff { .. }
                ) && p.allowed(self.control_level()) =>
            {
                self.chip_remote(p);
            }
            UserEvent::Control(p)
                if matches!(p.request, crate::control::Request::RemoteClose { .. })
                    && p.allowed(self.control_level()) =>
            {
                let crate::control::Request::RemoteClose { pane, device, kind } = p.request else {
                    return;
                };
                let response = self.remote_close(pane, &device, kind, event_loop);
                let _ = p.reply.send(response);
                if let Some(w) = &self.win.window {
                    w.request_redraw();
                }
            }
            UserEvent::Control(p)
                if matches!(p.request, crate::control::Request::RemoteSay { .. })
                    && p.allowed(self.control_level()) =>
            {
                self.remote_say(p);
            }
            UserEvent::Control(p) => {
                let response = if p.allowed(self.control_level()) {
                    self.handle_control(p.request)
                } else {
                    crate::control::Response::error("not allowed: control permissions changed")
                };
                let _ = p.reply.send(response);
                if self.restart_requested {
                    // an updating window restarts this one: its layout is
                    // saved; durable shells keep running for the new version
                    log::info!("restarting for an update");
                    self.end_hotkey_window_shells();
                    self.exit_app(event_loop);
                    return;
                }
                if let Some(w) = &self.win.window {
                    w.request_redraw();
                }
            }
            UserEvent::UpdateChecked(result, manual) => self.on_update_checked(result, manual),
            UserEvent::UpdateSurvey(survey) => self.open_update_dialog(survey),
            UserEvent::UpdateDownloaded(version, result) => {
                self.on_update_downloaded(version, result)
            }
            UserEvent::UpdateInstalled(result, windows) => {
                self.on_update_installed(result, windows, event_loop)
            }
            UserEvent::UpdateReady(own) => self.relaunch_for_update(own, event_loop),
            UserEvent::StartConfirmed => self.confirm_start(),
            UserEvent::HistoryLoaded(shell, history) => {
                // a slower import for a shell no longer configured is dropped
                if shell == self.history_shell {
                    log::info!("shell history imported: {} entries", history.len());
                    self.shell_history = Arc::new(history);
                }
            }
            UserEvent::ConfigReloaded => self.reload_config(),
            UserEvent::ViewerLoaded(loaded) => {
                if self.win.viewer.accept(*loaded) {
                    // config.toml beside Settings opens editable
                    if self.win.config_viewer {
                        self.win.viewer.start_edit(Self::generated_seen());
                    }
                    if let Some(w) = &self.win.window {
                        w.request_redraw();
                    }
                }
            }
            UserEvent::CompareReady(generation, result) => {
                if self.win.compare.accept(generation, *result)
                    && let Some(w) = &self.win.window
                {
                    w.request_redraw();
                }
            }
            // the asking window (or, closed meanwhile, the one served now:
            // the worktree exists either way)
            UserEvent::WorktreeAdded(_, launch, result) => match result {
                Ok(dir) => {
                    self.next_launch = launch;
                    log::info!("worktree added: {}", dir.display());
                    self.spawn_profile_tab(Some(dir), None);
                    if let Some(w) = &self.win.window {
                        w.request_redraw();
                    }
                }
                Err(msg) => self.toast_error(format!("New worktree tab: {msg}")),
            },
            // `route_user_event` served the asking window; one closed
            // meanwhile drops the answer
            UserEvent::WindowsLoaded(asker, ..) | UserEvent::DetachedLoaded(asker, _)
                if asker != self.win_id() => {}
            UserEvent::ResultsFound(asker, ..) if asker != self.win_id() => {}
            UserEvent::ResultsFound(_, seq, outcome) => self.on_results_found(seq, *outcome),
            UserEvent::WindowsLoaded(_, windows, done) => {
                self.win.other_windows.extend(windows);
                self.win.windows_loading = !done;
                if self.win.palette.open {
                    self.refresh_palette();
                    if let Some(w) = &self.win.window {
                        w.request_redraw();
                    }
                }
            }
            UserEvent::UsageRead(read) => self.on_usage(read),
            UserEvent::AiLimits(update) => self.on_ai_limits(update, event_loop),
            UserEvent::DetachedLoaded(_, detached) => {
                self.win.detached = detached;
                self.win.detached_loading = false;
                if self.win.palette.open {
                    self.refresh_palette();
                    if let Some(w) = &self.win.window {
                        w.request_redraw();
                    }
                }
            }
            UserEvent::AgentDir(pane, block, dir) => self.on_agent_dir(pane, block, dir),
            UserEvent::GitStatus(pane, info) => {
                let pr_chip = self
                    .config
                    .prompt_chips
                    .contains(&rift_core::PromptChip::GithubPr);
                let mut lookup = None;
                let mut reload_review = false;
                if let Some((_, tab)) = self.find_tab_of_pane(pane)
                    && let Some(p) = tab.pane_mut(pane)
                {
                    let branch = info.as_ref().map(|g| g.branch.clone());
                    // another branch's PR is not this one's
                    if p.git.as_ref().map(|g| &g.branch) != branch.as_ref() {
                        p.pr = None;
                    }
                    // the focused pane's changes moved (a poll saw an agent's
                    // edit): the review panel and the top bar follow
                    reload_review = p.git != info;
                    p.git = info;
                    let cwd = p.work_dir();
                    if pr_chip && let (Some(cwd), Some(branch)) = (cwd, branch) {
                        lookup = Some((cwd, branch));
                    }
                }
                if let (Some((cwd, branch)), Some(worker)) = (lookup, &self.pr_worker) {
                    worker.request(pane, cwd.into(), branch);
                }
                if reload_review
                    && self
                        .win
                        .tabs
                        .get(self.win.active)
                        .is_some_and(|t| t.active_pane == pane)
                {
                    self.request_review();
                }
                if let Some(w) = &self.win.window {
                    w.request_redraw();
                }
            }
            UserEvent::PrStatus(pane, info) => {
                if let Some((_, tab)) = self.find_tab_of_pane(pane)
                    && let Some(p) = tab.pane_mut(pane)
                {
                    p.pr = info;
                }
                if let Some(w) = &self.win.window {
                    w.request_redraw();
                }
            }
            UserEvent::DockerStatus(pane, info) => {
                if let Some((_, tab)) = self.find_tab_of_pane(pane)
                    && let Some(p) = tab.pane_mut(pane)
                {
                    p.docker = info;
                }
                // an open container list follows the new state
                if let Some(menu) = self.win.chip_menu.as_mut()
                    && menu.pane == pane
                    && menu.kind == crate::views::chip_menu::ChipKind::Docker
                {
                    let docker = self
                        .find_tab_of_pane(pane)
                        .and_then(|(_, t)| t.pane(pane))
                        .and_then(|p| p.docker.clone());
                    if let Some(menu) = self.win.chip_menu.as_mut() {
                        menu.set_containers(docker.as_ref());
                    }
                }
                if let Some(w) = &self.win.window {
                    w.request_redraw();
                }
            }
        }
    }

    fn new_events(&mut self, _event_loop: &ActiveEventLoop, _cause: winit::event::StartCause) {
        crate::stall::busy(crate::stall::Phase::Running);
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        // the pass ends when this returns (the stall log)
        let _pass = crate::stall::PassEnd;
        self.open_queued_windows(event_loop);
        self.each_window(|app| app.sync_focus());
        // a tab that changed in any window (closed, moved in or out) takes
        // its panels along before the next event reads them
        self.each_window(|app| app.sync_tab_panels());
        // git and Docker status of the windows in use, on their beat
        self.each_window(|app| {
            if status_watched(app.win.focused, app.phone_connected()) {
                app.request_git();
            }
        });
        // every tab's "Time on this tab" follows its panes' commands
        let clock_now = Instant::now();
        self.each_window(|app| {
            for tab in &mut app.win.tabs {
                tab.sync_clock(clock_now);
            }
        });
        // the counted time reaches the session file when a stretch ends and
        // every minute while one runs (no other event saves it); a frame also
        // syncs the clocks, so a stop is "fewer tabs counting than at the last
        // wake", not a before/after here
        let counting_tabs = self.all_tabs().filter(|t| t.clock.counting()).count();
        let stopped = counting_tabs < self.clock_counting;
        self.clock_counting = counting_tabs;
        let counting = counting_tabs > 0;
        let saved = self.clock_saved.filter(|_| counting);
        let save_due = saved.is_some_and(|at| clock_now.duration_since(at) >= CLOCK_SAVE_EVERY);
        if stopped || save_due {
            self.save_session_file();
        }
        self.clock_saved = match saved {
            _ if !counting => None,
            Some(at) if !save_due => Some(at),
            _ => Some(clock_now),
        };
        // a focus change (a click, ⌘[ / ⌘], ⌥⌘-arrows, focus follows mouse)
        // reaches the session file, so a restart focuses the pane last used:
        // one write per wake at most, and only when some tab's focus moved
        let focus: Vec<PaneId> = self.all_tabs().map(|t| t.active_pane).collect();
        if self.saved_focus.as_ref().is_some_and(|prev| *prev != focus) {
            self.save_session_file();
        }
        self.saved_focus = Some(focus);
        // each window's paced output frame, tooltip and selection scroll
        // ...and the drop-down window's slide
        let (mut output_frame, mut tip_due, mut select_due) = (None, None, None);
        self.each_window(|app| {
            let (o, t, s) = app.frame_deadlines();
            output_frame = earliest(output_frame, o);
            tip_due = earliest(tip_due, t);
            select_due = earliest(select_due, s);
            select_due = earliest(select_due, app.step_slide(Instant::now()));
        });
        // the remote gateway's files: at most once a second, on any wake
        self.poll_remote(false);
        // rich input: composers whose program ended close, quiet agents get one
        let mut composer_due = None;
        let composer_now = Instant::now();
        self.each_window(|app| {
            composer_due = earliest(composer_due, app.tick_composers(composer_now));
        });
        // `[[actions]]` runs waiting for a new pane's prompt; ⌃Tab's order
        self.each_window(|app| {
            composer_due = earliest(composer_due, app.tick_user_actions(event_loop));
            composer_due = earliest(composer_due, app.tick_owners(composer_now));
            composer_due = earliest(composer_due, app.tick_cli_agent_hint(composer_now));
            app.touch_tab_mru();
        });
        composer_due = earliest(composer_due, self.tick_views(composer_now));
        composer_due = earliest(composer_due, self.tick_says(composer_now));
        composer_due = earliest(composer_due, self.tick_try_samples(composer_now));
        select_due = earliest(select_due, composer_due);
        select_due = earliest(select_due, self.draw_hidden());
        if self.script.is_some() {
            self.drive_script(event_loop);
            if let Some(due) = self.script.as_ref().and_then(|s| s.due()) {
                let due = output_frame.map_or(due, |f| f.min(due));
                let due = tip_due.map_or(due, |t| t.min(due));
                let due = select_due.map_or(due, |t| t.min(due));
                // a long `wait` still wakes for the gateway's files (a gateway
                // that died is started again), the git/Docker beat and the
                // memory and processor numbers, as the app does without a script
                let now = Instant::now();
                let mut due = due;
                if self.remote_polling() {
                    due = due.min(self.remote.polled.map_or(now, |t| t + REMOTE_POLL));
                }
                self.each_window(|app| {
                    for t in [app.status_poll_due(), app.tick_usage(now)] {
                        due = due.min(t.unwrap_or(due));
                    }
                });
                event_loop.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(due));
                return;
            }
        }
        // every timed repaint (boot grace, toasts, cursor blink) wakes at the
        // earliest of its deadlines
        let now = Instant::now();
        let mut deadlines: Vec<Instant> = Vec::new();
        // remote access: the next read of the gateway's files (chip, the
        // Settings page and its countdown, the gateway's start)
        if self.remote_polling() {
            deadlines.push(self.remote.polled.map_or(now, |t| t + REMOTE_POLL));
        }
        deadlines.extend(select_due);
        if let Some(at) = self.clock_saved {
            deadlines.push(at + CLOCK_SAVE_EVERY);
        }
        self.each_window(|app| deadlines.extend(app.window_deadlines(now)));
        self.each_window(|app| deadlines.extend(app.status_poll_due()));
        // an open surface with memory and processor numbers reads them again
        self.each_window(|app| deadlines.extend(app.tick_usage(now)));
        deadlines.extend(output_frame);
        deadlines.extend(tip_due);
        event_loop.set_control_flow(match deadlines.into_iter().min() {
            Some(t) => winit::event_loop::ControlFlow::WaitUntil(t),
            None => winit::event_loop::ControlFlow::Wait,
        });
    }
}

impl App {
    /// Draw the window and what follows from a frame.
    fn on_redraw(&mut self, window: &Window) {
        crate::views::components::set_press(self.win.press_at.map(|p| (p, self.win.mouse)));
        self.redraw(window);
        self.apply_window_title();
        #[cfg(target_os = "macos")]
        self.sync_menu_bar();
        self.update_dock_badge();
        // a launch configuration's pane whose first prompt arrived
        // while its wakeup was coalesced: drawing cleared the flag,
        // so no wakeup follows; its commands go now
        let pending: Vec<PaneId> = self.pending_commands.keys().copied().collect();
        for pane in pending {
            self.flush_pending_commands(pane);
        }
        // likewise a command that ended in a coalesced wakeup: offer
        // its correction now (once per block: `correction_checked`)
        // and save its transcript (once per block: `transcript_saved`)
        let shown: Vec<PaneId> = self
            .win
            .tabs
            .get(self.win.active)
            .map(|t| t.panes.iter().map(|p| p.session.id).collect())
            .unwrap_or_default();
        for pane in shown {
            self.check_correction(pane);
            self.save_transcript_if_changed(pane);
        }
        // hit rects are rebuilt per frame: a dialog or menu that just
        // opened under a still mouse gets the right shape
        self.update_cursor_icon(window);
        self.update_a11y(window);
        if self.win.any_running {
            // the running spinner animates; paced so back-to-back
            // frames never starve the reader thread of the terminal
            self.request_output_frame();
        }
    }

    /// Windows never asks a hidden window to paint, so a headless run draws
    /// its windows on a beat of its own. Returns when the next one is due.
    fn draw_hidden(&mut self) -> Option<Instant> {
        if !cfg!(windows) || !self.headless {
            return None;
        }
        let mut next = None;
        self.each_window(|app| {
            let Some(window) = app.win.window.clone() else {
                return;
            };
            if app.win.last_frame.elapsed() >= HIDDEN_FRAME {
                app.on_redraw(&window);
            }
            next = earliest(next, Some(app.win.last_frame + HIDDEN_FRAME));
        });
        next
    }

    /// The window's paced output frame, tooltip and selection edge scroll:
    /// each repaints when due; returns when they are next due.
    fn frame_deadlines(&mut self) -> (Option<Instant>, Option<Instant>, Option<Instant>) {
        // a paced output frame whose time has come
        let output_frame = self.win.output_frame_due;
        if output_frame.is_some_and(|due| Instant::now() >= due) {
            self.win.output_frame_due = None;
            if let Some(w) = &self.win.window {
                w.request_redraw();
            }
        }
        // a tooltip whose rest time is up
        let tip_due = self.tooltip_due();
        if tip_due.is_some_and(|due| Instant::now() >= due)
            && let Some(w) = &self.win.window
        {
            w.request_redraw();
        }
        let tip_due = tip_due.filter(|due| Instant::now() < *due);
        let output_frame = self.win.output_frame_due;
        let select_due = self.tick_select_scroll();
        // subshell offers (their command has run long enough, or is over)
        let (offers, offer_due) = self.tick_subshell_offers(Instant::now());
        if offers && let Some(w) = &self.win.window {
            w.request_redraw();
        }
        // the config.toml pane: its lint once typing pauses, "Saved" going
        let (linted, edit_due) = self.win.viewer.tick(Instant::now());
        if linted && let Some(w) = &self.win.window {
            w.request_redraw();
        }
        // ⌘ held alone: the tabs' numbers appear once `HINT_DELAY` is up
        let mut hint_due = self.settle_menu(Instant::now());
        if let Some(since) = self.win.hint_hold {
            let due = since + HINT_DELAY;
            if Instant::now() < due {
                hint_due = earliest(hint_due, Some(due));
            } else if !self.win.hints_drawn
                && self.win.focused
                && let Some(w) = &self.win.window
            {
                w.request_redraw();
            }
        }
        (
            output_frame,
            tip_due,
            earliest(
                earliest(earliest(select_due, offer_due), edit_due),
                hint_due,
            ),
        )
    }

    /// The window's timed repaints (boot grace, toasts, cursor blink): a
    /// repaint when one is due, and when the others are.
    fn window_deadlines(&mut self, now: Instant) -> Vec<Instant> {
        let mut repaint = false;
        let mut deadlines: Vec<Instant> = Vec::new();
        // boot placeholder grace ends (shell without a prompt marker)
        if let Some(until) = self.win.boot_until {
            if now >= until {
                self.win.boot_until = None;
                repaint = true;
            } else {
                deadlines.push(until);
            }
        }
        // the open AI limits panel: a repaint when a time in it changes
        if let Some(t) = self.win.ai_panel.redraw_at {
            if now >= t {
                self.win.ai_panel.redraw_at = None;
                repaint = true;
            } else {
                deadlines.push(t);
            }
        }
        // the Elapsed chip: a repaint when its minutes change
        let minutes = self
            .win
            .tabs
            .get(self.win.active)
            .filter(|_| {
                self.config
                    .prompt_chips
                    .contains(&rift_core::PromptChip::Elapsed)
            })
            .and_then(|t| t.elapsed(self.config.elapsed_counts, now));
        if self.win.elapsed_minutes != minutes.map(|e| e.time.as_secs() / 60) {
            self.win.elapsed_minutes = minutes.map(|e| e.time.as_secs() / 60);
            repaint = true;
        }
        if let Some(e) = minutes.filter(|e| e.counting) {
            deadlines.push(now + Duration::from_secs(60 - e.time.as_secs() % 60));
        }
        // an `auto` scrollbar after a scroll, a revealed secret
        for (due_now, next) in [self.scrollbar_deadlines(now), self.secret_deadlines(now)] {
            repaint |= due_now;
            deadlines.extend(next);
        }
        // a typed letter whose answer is late, or never came
        let active = self.win.active;
        if let Some(tab) = self.win.tabs.get_mut(active) {
            for p in &mut tab.panes {
                let (due_now, next) = p.typing_due(now);
                repaint |= due_now;
                deadlines.extend(next);
            }
        }
        // the columns × rows overlay goes
        let (gone, next) = self.resize_overlay_deadline(now);
        repaint |= gone;
        deadlines.extend(next);
        // a copy button's check goes back to the copy icon
        if let Some((_, _, at)) = self.win.copied {
            let until = at + COPIED_SHOWN;
            if now >= until {
                self.win.copied = None;
                repaint = true;
            } else {
                deadlines.push(until);
            }
        }
        // status toasts; the one under the pointer stays
        let (mx, my) = self.win.mouse;
        let hovered: Vec<u64> = self
            .win
            .toast_hits
            .iter()
            .filter(|h| {
                mx >= h.rect[0]
                    && mx < h.rect[0] + h.rect[2]
                    && my >= h.rect[1]
                    && my < h.rect[1] + h.rect[3]
            })
            .map(|h| h.id)
            .collect();
        let before = self.win.toasts.len();
        for t in &mut self.win.toasts {
            if hovered.contains(&t.id) {
                t.at = now;
            }
        }
        self.win
            .toasts
            .retain(|t| t.ttl().is_none_or(|ttl| now < t.at + ttl));
        if self.win.toasts.len() != before {
            repaint = true;
        }
        for t in &self.win.toasts {
            if let Some(ttl) = t.ttl() {
                deadlines.push(t.at + ttl);
            }
        }
        // a dragged pane held still over a tab opens it after TAB_HOVER_OPEN
        if let Some((_, since)) = self
            .win
            .pane_drag
            .as_ref()
            .and_then(|d| d.hover_tab)
            .filter(|(j, _)| *j != self.win.active)
        {
            let due = since + TAB_HOVER_OPEN;
            if now >= due {
                self.track_pane_drag();
                repaint = true;
            } else {
                deadlines.push(due);
            }
        }
        // Settings: the "config.toml updated" check goes after SAVED_SHOWN
        if let Some(at) = self
            .win
            .settings
            .saved_at
            .filter(|_| self.win.settings.open)
        {
            let until = at + settings::SAVED_SHOWN;
            if now >= until {
                self.win.settings.saved_at = None;
                repaint = true;
            } else {
                deadlines.push(until);
            }
        }
        // notification toasts (a hovered one stays)
        repaint |= self.prune_note_toasts();
        let ttl = self.config.notifications.toast_duration();
        deadlines.extend(self.win.note_toasts.iter().map(|(_, since)| *since + ttl));
        if (self.win.editor_active || self.win.palette.open || self.win.rename.is_some())
            && !self.win.any_running
        {
            let elapsed = self.blink_epoch.elapsed().as_millis();
            let next_flip = BLINK_INTERVAL.as_millis() - (elapsed % BLINK_INTERVAL.as_millis());
            deadlines.push(now + Duration::from_millis(next_flip as u64 + 5));
            repaint |= next_flip > BLINK_INTERVAL.as_millis() - 30;
        }
        // blinking text (SGR 5) on screen flips on its own beat
        if crate::views::terminal::BLINK_DRAWN.load(std::sync::atomic::Ordering::Relaxed) {
            let period = TEXT_BLINK.as_millis();
            let elapsed = self.blink_epoch.elapsed().as_millis();
            let next_flip = period - (elapsed % period);
            deadlines.push(now + Duration::from_millis(next_flip as u64 + 5));
            repaint |= next_flip > period - 30;
        }
        if repaint && let Some(w) = &self.win.window {
            w.request_redraw();
        }
        deadlines
    }
}
