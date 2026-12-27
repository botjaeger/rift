//! Closing and quitting, and the dialogs that ask first.

use super::*;

/// Shortest time a confirmation dialog is on screen before Enter accepts it.
const CONFIRM_ARM: Duration = Duration::from_millis(300);

/// The quit warning's title: closing the last pane or tab quits, and says
/// both (the person pressed close, not quit).
pub(super) fn quit_title(scope: CloseScope) -> &'static str {
    match scope {
        CloseScope::Pane(_) | CloseScope::Tab(_) => "Close the last tab and quit?",
        _ => "Quit Rift?",
    }
}

/// The close/quit warning's description: the connected phones (a quit
/// only), then the running commands.
pub(super) fn close_description(running: usize, phones: &[String]) -> String {
    let commands = match running {
        0 => String::new(),
        1 => "The running command stops.".to_string(),
        n => format!("{n} running commands stop."),
    };
    let phone = match phones {
        [] => return commands,
        [one] => format!("{one} is connected and loses its tabs."),
        [first, rest @ ..] => format!(
            "{first} and {} other phone{} are connected and lose their tabs.",
            rest.len(),
            if rest.len() == 1 { "" } else { "s" }
        ),
    };
    if commands.is_empty() {
        phone
    } else {
        format!("{phone} {commands}")
    }
}

/// The close question's title and its button (`quits`: closing `scope` ends
/// Rift).
pub(super) fn close_text(scope: CloseScope, quits: bool) -> (&'static str, &'static str) {
    match scope {
        _ if quits => (quit_title(scope), "Quit"),
        CloseScope::Pane(_) => ("Close this pane?", "Close Pane"),
        CloseScope::Tab(_) => ("Close this tab?", "Close Tab"),
        CloseScope::OtherTabs(_) => ("Close the other tabs?", "Close Tabs"),
        CloseScope::TabsRight(_) => ("Close the tabs to the right?", "Close Tabs"),
        CloseScope::Group(_) => ("Close this group?", "Close Group"),
        CloseScope::Window | CloseScope::App => ("Close this window?", "Close Window"),
    }
}

/// The question before changes are thrown away: its title and its button.
pub(super) fn revert_text(files: usize, hunk: bool) -> (String, &'static str) {
    match files {
        _ if hunk => ("Discard this change?".into(), "Discard Change"),
        0 | 1 => (
            "Discard the changes in this file?".into(),
            "Discard Changes",
        ),
        n => (format!("Discard {n} changed files?"), "Discard Changes"),
    }
}

/// Whether Enter accepts a confirmation shown for `shown`: never an
/// auto-repeat, never before the dialog could have been read.
fn confirm_accepts(repeat: bool, shown: Duration) -> bool {
    !repeat && shown >= CONFIRM_ARM
}

/// The button that has the keyboard in a confirmation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum ConfirmFocus {
    /// Neither: the confirm button destroys something, so Enter does
    /// nothing until Tab or an arrow picks a button.
    Nothing,
    Cancel,
    Confirm,
}

/// The button Enter presses in a confirmation shown for `shown`: dismissing
/// is always safe, confirming obeys [`confirm_accepts`].
fn confirm_enter(focus: ConfirmFocus, repeat: bool, shown: Duration) -> Option<ConfirmFocus> {
    let pressed = match focus {
        ConfirmFocus::Nothing => false,
        ConfirmFocus::Cancel => !repeat,
        ConfirmFocus::Confirm => confirm_accepts(repeat, shown),
    };
    pressed.then_some(focus)
}

/// What a confirmed close/quit acts on. A tab is named by its
/// `TabState::uid`: tabs come, go and move while the question is open.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum CloseScope {
    Pane(PaneId),
    Tab(u64),
    /// Every tab but this one.
    OtherTabs(u64),
    /// The tabs after this one.
    TabsRight(u64),
    /// Every tab of a tab group.
    Group(u64),
    /// The window being served; the last one quits, as `App` does.
    Window,
    /// Every window: quit.
    App,
}

/// What the confirm modal is waiting to do.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum ConfirmAction {
    Close(CloseScope),
    /// Multiline text headed for a raw pane that has no bracketed paste:
    /// every newline would press Enter.
    Paste {
        pane: PaneId,
        text: String,
        /// Also into `pane`'s raw synchronized siblings (a typed paste);
        /// false for "Send to Agent…", which targets one pane.
        synced: bool,
    },
    /// A paste over `large_paste_warning`, into the pane active when it
    /// was asked (Paste then goes on as a paste: the multiline question
    /// can follow).
    LargePaste {
        pane: PaneId,
        text: String,
    },
    /// Write Rift's shell hooks to an ssh host (runs in a new tab).
    InstallRemote(rift_core::ssh::SshProfile),
    /// Discard unstaged changes to files, or to one hunk of one file
    /// (review panel; Discard all lists every unstaged file).
    Revert {
        root: std::path::PathBuf,
        paths: Vec<String>,
        hunk: Option<rift_core::review::HunkId>,
    },
    /// Install a release and restart (Update / Later).
    Update(Box<UpdatePlan>),
    /// Unpair a phone (Settings › Remote access).
    RevokeDevice {
        id: String,
        name: String,
    },
    /// Let a view-only phone run commands and send keys again.
    AllowOperate {
        id: String,
        name: String,
    },
    /// Delete profile `index` (Settings › Profiles), while it is still
    /// `name`. `detected`: generated from the installed shells (it never
    /// comes back); `default`: it is `default_profile`.
    DeleteProfile {
        index: usize,
        name: String,
        detected: bool,
        default: bool,
    },
    /// Stop showing an AI account (Settings › AI limits).
    RemoveAiAccount(rift_core::ai_limits::Account),
    /// Restart a pane while a job runs in it (`restart_pane`).
    Restart(PaneId),
    /// End the session service and start every pane's shell again in a new
    /// one (Settings › Permissions: a switch turned on reaches only it).
    RestartHelper,
    /// Close a pinned tab (⌘W, its ×, its menu): asked first; the close
    /// then goes on as usual (the running-jobs warning included).
    ClosePinned(CloseScope),
    /// A `rift://` link opens a layout whose panes run commands.
    LaunchLink {
        config: Box<rift_core::launch::LaunchConfig>,
        new_window: bool,
    },
    /// Save output / Export buffer to a path that already holds a file.
    Overwrite {
        path: std::path::PathBuf,
        what: String,
        text: String,
    },
    /// Run a Markdown code block (the viewer's Run) in `pane`.
    RunCode {
        pane: PaneId,
        command: String,
    },
    /// The config.toml pane has unsaved edits: Save (disabled while they
    /// have errors), Discard or Cancel, then `ConfigLeave` goes on.
    ConfigUnsaved(ConfigLeave),
}

/// What waits on the config.toml pane's "Save changes?" question.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum ConfigLeave {
    /// Its ✕, Esc, ⌘W.
    Pane,
    /// The Settings tab closing (its ×, Esc, ⌘W).
    SettingsTab,
    /// A window close or quit (`request_close`).
    Close(CloseScope),
    /// Another file opening in the viewer (at a 1-based line).
    Open(std::path::PathBuf, Option<u32>),
    /// Update and restart (the update dialog's Update).
    Update(Box<UpdatePlan>),
}

pub(super) struct ConfirmClose {
    /// When the dialog appeared: Enter typed ahead of it does not accept.
    pub(super) opened: Instant,
    /// The button Enter presses. When the dialog opens: the confirm one,
    /// or none when it destroys something.
    pub(super) focus: ConfirmFocus,
    /// Tab or an arrow moved the focus: the confirm button shows its ring.
    pub(super) moved: bool,
    pub(super) action: ConfirmAction,
    /// Running commands (close) or the first pasted lines (paste).
    pub(super) commands: Vec<String>,
}

impl ConfirmClose {
    pub(super) fn new(action: ConfirmAction, commands: Vec<String>) -> Self {
        let focus = if action.destroys() {
            ConfirmFocus::Nothing
        } else {
            ConfirmFocus::Confirm
        };
        Self {
            opened: Instant::now(),
            focus,
            moved: false,
            action,
            commands,
        }
    }

    /// The keyboard starts on the dismiss button.
    pub(super) fn on_cancel(self) -> Self {
        self.on_cancel_if(true)
    }

    pub(super) fn on_cancel_if(mut self, cancel: bool) -> Self {
        if cancel {
            self.focus = ConfirmFocus::Cancel;
        }
        self
    }

    fn move_focus(&mut self, to: ConfirmFocus) {
        self.focus = to;
        self.moved = true;
    }

    /// Which buttons show the focus ring, [dismiss, confirm]: the confirm
    /// button only once the keyboard moved, as its fill already marks it.
    pub(super) fn rings(&self) -> [bool; 2] {
        [
            self.focus == ConfirmFocus::Cancel,
            self.moved && self.focus == ConfirmFocus::Confirm,
        ]
    }
}

impl ConfirmAction {
    /// The confirm button throws something away that does not come back: it
    /// is red, and Enter does not press it. Closing and quitting are not
    /// among them (the person asked for exactly that).
    pub(super) fn destroys(&self) -> bool {
        match self {
            Self::Revert { .. }
            | Self::RevokeDevice { .. }
            | Self::DeleteProfile { .. }
            | Self::RemoveAiAccount(_)
            | Self::Overwrite { .. } => true,
            Self::Close(_)
            | Self::ClosePinned(_)
            | Self::Restart(_)
            | Self::RestartHelper
            | Self::Paste { .. }
            | Self::LargePaste { .. }
            | Self::InstallRemote(_)
            | Self::Update(_)
            | Self::AllowOperate { .. }
            | Self::LaunchLink { .. }
            | Self::RunCode { .. }
            | Self::ConfigUnsaved(_) => false,
        }
    }
}

impl App {
    /// The name a [`CloseScope`] has for the tab at `i` (0: no tab).
    pub(super) fn tab_uid(&self, i: usize) -> u64 {
        self.win.tabs.get(i).map_or(0, |t| t.uid)
    }

    /// The tabs `scope` closes whole. None when the tab it names is gone.
    pub(super) fn tabs_in(&self, scope: CloseScope) -> Vec<&TabState> {
        let tabs = &self.win.tabs;
        let at = |uid| tabs.iter().position(|t| t.uid == uid);
        match scope {
            CloseScope::Pane(_) => Vec::new(),
            CloseScope::Tab(uid) => tabs.iter().filter(|t| t.uid == uid).collect(),
            CloseScope::OtherTabs(uid) if at(uid).is_none() => Vec::new(),
            CloseScope::OtherTabs(uid) => tabs.iter().filter(|t| t.uid != uid).collect(),
            CloseScope::TabsRight(uid) => {
                at(uid).map_or_else(Vec::new, |i| tabs[i + 1..].iter().collect())
            }
            CloseScope::Group(id) => tabs.iter().filter(|t| t.group == Some(id)).collect(),
            CloseScope::Window | CloseScope::App => tabs.iter().collect(),
        }
    }

    /// The question asks about panes that are gone (their shell ended, or
    /// they moved to another window): it goes too.
    pub(super) fn drop_stale_question(&mut self) {
        let Some(ConfirmAction::Close(scope) | ConfirmAction::ClosePinned(scope)) =
            self.win.confirm.as_ref().map(|c| &c.action)
        else {
            return;
        };
        let gone = match *scope {
            CloseScope::Window | CloseScope::App => false,
            CloseScope::Pane(id) => self.win.tabs.iter().all(|t| t.pane(id).is_none()),
            scope => self.tabs_in(scope).is_empty(),
        };
        if gone {
            self.cancel_confirm();
        }
    }

    /// Commands still running inside `scope` (the close warning lists them).
    pub(super) fn running_in(&self, scope: CloseScope) -> Vec<String> {
        let panes: Vec<&PaneState> = match scope {
            CloseScope::Pane(id) => self.win.tabs.iter().filter_map(|t| t.pane(id)).collect(),
            CloseScope::App => self.all_panes().collect(),
            _ => (self.tabs_in(scope).into_iter())
                .flat_map(|t| t.panes.iter())
                .collect(),
        };
        panes
            .into_iter()
            .filter(|p| p.session.has_foreground_job())
            .map(|p| {
                let running = p
                    .session
                    .blocks
                    .lock()
                    .unwrap()
                    .last()
                    .filter(|b| matches!(b.state, BlockState::Running { .. }))
                    .map(|b| b.command.clone())
                    .filter(|c| !c.is_empty());
                running
                    .or_else(|| p.session.foreground_job_name())
                    .unwrap_or_else(|| "process".into())
            })
            .collect()
    }

    /// Closing `scope` quits Rift: the app, or what empties the last
    /// ordinary window (the drop-down hotkey window does not keep the app
    /// open, and its shells end with it).
    pub(super) fn quits(&self, scope: CloseScope) -> bool {
        let last = self.ordinary_window_count() <= usize::from(self.win.dropdown.is_none());
        match scope {
            CloseScope::App => true,
            CloseScope::Window => last,
            CloseScope::Tab(_) => last && self.win.tabs.len() == 1,
            CloseScope::Pane(id) => {
                last && self.win.tabs.len() == 1
                    && self.win.tabs[0].panes.len() == 1
                    && self.win.tabs[0].pane(id).is_some()
            }
            CloseScope::OtherTabs(_) | CloseScope::TabsRight(_) => false,
            CloseScope::Group(id) => last && self.win.tabs.iter().all(|t| t.group == Some(id)),
        }
    }

    /// Close/quit entry point: asks before closing a pinned tab that still works, warns when
    /// something is still running, and before a quit while a phone is
    /// connected.
    pub(super) fn request_close(&mut self, scope: CloseScope, event_loop: &ActiveEventLoop) {
        // unsaved config.toml edits first: in this window, or (a quit) any
        if matches!(scope, CloseScope::Window | CloseScope::App) {
            if scope == CloseScope::App {
                self.enter_where(|w| w.config_viewer && w.viewer.dirty());
            }
            if self.config_leave_asks(ConfigLeave::Close(scope)) {
                // the question shows in the window holding the edits (a
                // hidden drop-down window slides in to ask it)
                self.reveal_hotkey_window();
                if !self.headless
                    && let Some(w) = &self.win.window
                {
                    w.focus_window();
                }
                return;
            }
        }
        // (the running-commands question below asks for both)
        if self.closes_pinned_tab(scope)
            && !self.config.confirm_close_running
            && !self.running_in(scope).is_empty()
        {
            self.win.confirm = Some(ConfirmClose::new(
                ConfirmAction::ClosePinned(scope),
                Vec::new(),
            ));
            if let Some(w) = &self.win.window {
                w.request_redraw();
            }
            return;
        }
        self.request_close_unpinned(scope, event_loop);
    }

    /// `request_close` past the pinned-tab question.
    fn request_close_unpinned(&mut self, scope: CloseScope, event_loop: &ActiveEventLoop) {
        if self.quits(scope) && self.update.busy {
            // quitting mid-install could leave a half-finished update
            self.update.quit_after = true;
            self.toast("Rift is updating… It quits when the update is done".into());
            return;
        }
        // a quit ends every shell, so the phone loses what it shows
        let phones = self.quits(scope) && !self.connected_phones().is_empty();
        if self.config.confirm_close_running || phones {
            let commands = if self.config.confirm_close_running {
                // a quit ends the shells of every window
                self.running_in(if self.quits(scope) {
                    CloseScope::App
                } else {
                    scope
                })
            } else {
                Vec::new()
            };
            if !commands.is_empty() || phones {
                self.win.confirm = Some(ConfirmClose::new(ConfirmAction::Close(scope), commands));
                if let Some(w) = &self.win.window {
                    w.request_redraw();
                }
                return;
            }
        }
        self.perform_close(scope, event_loop);
    }

    pub(super) fn perform_close(&mut self, scope: CloseScope, event_loop: &ActiveEventLoop) {
        match scope {
            CloseScope::Pane(id) => self.close_pane(id, event_loop),
            CloseScope::Tab(_)
            | CloseScope::Group(_)
            | CloseScope::OtherTabs(_)
            | CloseScope::TabsRight(_) => {
                let ids: Vec<PaneId> = (self.tabs_in(scope).iter())
                    .flat_map(|t| t.panes.iter().map(|p| p.session.id))
                    .collect();
                for id in ids {
                    self.close_pane(id, event_loop);
                }
            }
            // one of several windows: it closes, its shells end
            CloseScope::Window if self.close_whole_window(event_loop) => {}
            CloseScope::Window | CloseScope::App => {
                // a quit is intentional: every shell ends and the next launch
                // starts fresh (an update's restart, a crash or a reboot
                // keep the layout and reattach durable shells instead)
                for p in self.all_panes() {
                    p.session.terminate();
                }
                // a shell the service is starting right now: its pane's
                // reader ends it once it is known (briefly; a stalled
                // service is not waited out)
                let until = Instant::now() + Duration::from_millis(500);
                while Instant::now() < until && self.all_panes().any(|p| !p.session.settled()) {
                    std::thread::sleep(Duration::from_millis(10));
                }
                self.save_fresh_session();
                if self.quit_completely {
                    // nothing of Rift stays behind: the gateway, and the
                    // shells phones started in the session service
                    crate::remote::stop_background();
                }
                self.exit_app(event_loop);
            }
        }
        if let Some(w) = &self.win.window {
            w.request_redraw();
        }
    }

    /// Confirm-modal keys: Esc cancels; Tab / ⇧Tab / ← → move the focus
    /// between the buttons; Enter presses the focused one. Everything else is
    /// swallowed while the modal is up.
    pub(super) fn handle_confirm_key(
        &mut self,
        event: &input::KeyPress,
        event_loop: &ActiveEventLoop,
    ) {
        use winit::keyboard::{Key, NamedKey};
        let config_errors = self.win.viewer.edit.as_ref().map_or(0, |e| e.errors());
        let Some(c) = self.win.confirm.as_mut() else {
            return;
        };
        let unsaved = matches!(c.action, ConfirmAction::ConfigUnsaved(_));
        // ⌘, Ctrl off macOS
        let primary = input::primary(self.win.modifiers);
        match event.logical_key {
            Key::Named(NamedKey::Escape) => self.cancel_confirm(),
            // "Save changes?": ⌘⌫ discards (macOS's Don't Save)
            Key::Named(NamedKey::Backspace) if unsaved && primary && !event.repeat => {
                if let Some(ConfirmClose {
                    action: ConfirmAction::ConfigUnsaved(leave),
                    ..
                }) = self.win.confirm.take()
                {
                    self.answer_config_unsaved(false, leave, event_loop);
                }
            }
            // Save stays shut while the text has errors
            Key::Named(NamedKey::Enter)
                if unsaved && c.focus == ConfirmFocus::Confirm && config_errors > 0 => {}
            // from neither button, Tab goes to the safe one first
            Key::Named(NamedKey::Tab) => c.move_focus(match c.focus {
                ConfirmFocus::Cancel => ConfirmFocus::Confirm,
                ConfirmFocus::Nothing | ConfirmFocus::Confirm => ConfirmFocus::Cancel,
            }),
            Key::Named(NamedKey::ArrowLeft) => c.move_focus(ConfirmFocus::Cancel),
            Key::Named(NamedKey::ArrowRight) => c.move_focus(ConfirmFocus::Confirm),
            Key::Named(NamedKey::Enter) => {
                // a held or typed-ahead Enter (e.g. right after ⌘W or a
                // paste) must not accept a dialog the user has not seen
                match confirm_enter(c.focus, event.repeat, c.opened.elapsed()) {
                    Some(ConfirmFocus::Cancel) => self.cancel_confirm(),
                    Some(ConfirmFocus::Confirm) => {
                        if let Some(c) = self.win.confirm.take() {
                            self.perform_confirmed(c.action, event_loop);
                        }
                    }
                    Some(ConfirmFocus::Nothing) | None => {}
                }
            }
            _ => {}
        }
    }

    pub(super) fn perform_confirmed(
        &mut self,
        action: ConfirmAction,
        event_loop: &ActiveEventLoop,
    ) {
        match action {
            ConfirmAction::ConfigUnsaved(leave) => {
                self.answer_config_unsaved(true, leave, event_loop)
            }
            ConfirmAction::Close(scope) => self.perform_close(scope, event_loop),
            ConfirmAction::Paste { pane, text, synced } => {
                self.mac_used(pane);
                if synced {
                    self.paste_here(pane, &text);
                } else if let Some((_, tab)) = self.find_tab_of_pane(pane)
                    && let Some(p) = tab.pane_mut(pane)
                {
                    let bytes = input::paste_bytes(&text, bracketed_paste_on(p));
                    p.view_offset = 0;
                    p.session.write(&bytes);
                }
                if let Some(w) = &self.win.window {
                    w.request_redraw();
                }
            }
            ConfirmAction::LargePaste { pane, text } => {
                // only into the pane it was meant for
                if self.active_pane_id() == Some(pane) {
                    self.paste_checked(&text, true, false);
                }
                if let Some(w) = &self.win.window {
                    w.request_redraw();
                }
            }
            ConfirmAction::LaunchLink { config, new_window } => {
                self.launch_from_link(&config, new_window, event_loop);
            }
            ConfirmAction::RemoveAiAccount(a) => self.remove_ai_account(&a.id, event_loop),
            ConfirmAction::Restart(pane) => self.restart_pane(pane),
            ConfirmAction::RestartHelper => self.restart_helper(),
            ConfirmAction::Overwrite { path, what, text } => {
                self.write_saved(&path, &what, &text, true)
            }
            ConfirmAction::RunCode { pane, command } => self.run_code_block(pane, command),
            ConfirmAction::ClosePinned(scope) => self.request_close_unpinned(scope, event_loop),
            ConfirmAction::InstallRemote(profile) => {
                let script = rift_core::shell_integration::data_dir()
                    .map(|d| d.join("remote-install.sh"))
                    .filter(|p| std::fs::write(p, rift_core::ssh::installer_script()).is_ok());
                match script {
                    Some(path) => {
                        let title = format!("install on {}", profile.name);
                        self.open_tab_running(&title, |p| {
                            profile.install_command(p.shell_kind(), &p.shell_path(&path))
                        });
                    }
                    None => self.toast_error("Could not write the installer script".into()),
                }
            }
            ConfirmAction::Revert { root, paths, hunk } => {
                let ops = paths
                    .into_iter()
                    .map(|p| (rift_core::review::Op::Revert, p, hunk))
                    .collect();
                self.queue_review_write(root, ops);
            }
            ConfirmAction::Update(plan) => self.confirm_update(*plan),
            ConfirmAction::RevokeDevice { id, name } => self.revoke_device(&id, &name),
            ConfirmAction::AllowOperate { id, name } => {
                self.set_device_permission(&id, &name, false)
            }
            ConfirmAction::DeleteProfile { index, name, .. } => self.delete_profile(index, &name),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_quit_warning_names_connected_phones_before_processes() {
        let phone = |n: &[&str]| n.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(close_description(2, &[]), "2 running commands stop.");
        assert_eq!(
            close_description(0, &phone(&["iPhone"])),
            "iPhone is connected and loses its tabs."
        );
        assert_eq!(
            close_description(1, &phone(&["iPhone"])),
            "iPhone is connected and loses its tabs. The running command stops."
        );
        assert_eq!(
            close_description(0, &phone(&["iPhone", "Pixel", "iPad"])),
            "iPhone and 2 other phones are connected and lose their tabs."
        );
    }

    #[test]
    fn confirm_ignores_repeat_and_typed_ahead_enter() {
        assert!(!confirm_accepts(false, Duration::from_millis(5)));
        assert!(!confirm_accepts(true, Duration::from_secs(2)));
        assert!(confirm_accepts(false, CONFIRM_ARM));
    }

    #[test]
    fn confirm_enter_presses_the_focused_button() {
        use ConfirmFocus::{Cancel, Confirm, Nothing};
        let seen = Duration::from_secs(2);
        let fresh = Duration::from_millis(5);
        // the confirm button: the typed-ahead and repeat guards still hold
        assert_eq!(confirm_enter(Confirm, false, seen), Some(Confirm));
        assert_eq!(confirm_enter(Confirm, false, fresh), None);
        assert_eq!(confirm_enter(Confirm, true, seen), None);
        // the dismiss button never confirms, whatever the timing
        assert_eq!(confirm_enter(Cancel, false, seen), Some(Cancel));
        assert_eq!(confirm_enter(Cancel, false, fresh), Some(Cancel));
        assert_eq!(confirm_enter(Cancel, true, seen), None);
        // a red button: Enter alone does nothing
        assert_eq!(confirm_enter(Nothing, false, seen), None);
    }

    #[test]
    fn enter_never_starts_on_a_button_that_destroys() {
        let red = ConfirmAction::Overwrite {
            path: "/tmp/a".into(),
            what: String::new(),
            text: String::new(),
        };
        let mut c = ConfirmClose::new(red, Vec::new());
        assert_eq!((c.focus, c.rings()), (ConfirmFocus::Nothing, [false; 2]));
        c.move_focus(ConfirmFocus::Confirm);
        assert_eq!(c.rings(), [false, true]);
        // closing is what the person asked for: Enter goes on
        for calm in [
            ConfirmAction::Close(CloseScope::App),
            ConfirmAction::Restart(1),
        ] {
            let c = ConfirmClose::new(calm, Vec::new());
            assert_eq!((c.focus, c.rings()), (ConfirmFocus::Confirm, [false; 2]));
        }
    }
}
