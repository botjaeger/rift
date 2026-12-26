//! The attention center, toasts, the bell, desktop alerts and their permissions.

use super::*;

/// One entry of the attention center (⇧⌘A, the notifications popover):
/// something that happened in a pane while you were looking elsewhere, or
/// that a program flagged.
#[derive(Debug, Clone)]
pub(super) struct Attention {
    /// Stable id (list indices shift when the cap drops old entries).
    pub(super) id: u64,
    pub(super) at: std::time::SystemTime,
    pub(super) pane: PaneId,
    pub(super) block: Option<rift_core::BlockId>,
    pub(super) kind: AttentionKind,
    /// Coding agent running in the pane (Claude Code, Codex, …).
    pub(super) agent: Option<rift_core::notifications::Agent>,
    /// The pane's git branch when it happened.
    pub(super) branch: Option<String>,
    /// Command or notification title.
    pub(super) title: String,
    /// Status, duration or notification body.
    pub(super) detail: String,
    pub(super) read: bool,
    /// Listed without counting as unread in the inbox (its Unread filter,
    /// the bell's dot): a quick success. Its tab still shows it as done
    /// until the pane is seen (`read`).
    pub(super) quiet: bool,
    /// The pane's input count when it was raised (`Session::inputs`): a
    /// request is still open while nothing was typed since.
    pub(super) inputs: u64,
    /// Title and detail of its notification card, worded as its desktop
    /// banner (`notify::compose`): set when the card is raised.
    pub(super) card: Option<(String, String)>,
    /// An AI limit reached 90%: it is about no pane, and opens the limits.
    pub(super) ai_limits: bool,
}

impl Attention {
    /// A new unread entry; `push_attention` fills id, agent and branch.
    pub(super) fn new(pane: PaneId, kind: AttentionKind, title: String, detail: String) -> Self {
        Attention {
            id: 0,
            at: std::time::SystemTime::now(),
            pane,
            block: None,
            kind,
            agent: None,
            branch: None,
            title,
            detail,
            read: false,
            quiet: false,
            inputs: 0,
            card: None,
            ai_limits: false,
        }
    }

    /// Title and body of its desktop notification.
    fn desktop_text(&self) -> (String, String) {
        let joined = |a: &str, b: &str| {
            if b.is_empty() {
                a.to_string()
            } else {
                format!("{a} · {b}")
            }
        };
        match (self.agent, self.kind) {
            (Some(agent), _) => (agent.name().to_string(), joined(&self.title, &self.detail)),
            (None, AttentionKind::Finished) => {
                ("Command finished".into(), joined(&self.title, &self.detail))
            }
            (None, AttentionKind::Failed) => {
                ("Command failed".into(), joined(&self.title, &self.detail))
            }
            (None, AttentionKind::Request) => ("Needs your input".into(), self.title.clone()),
            (None, _) => (self.title.clone(), self.detail.clone()),
        }
    }
}

/// A notification card's (title, detail) from its banner's title and body:
/// the body's first line (a command, a prompt, a message) · the tab.
pub(super) fn card_text(title: &str, body: &str, tab: &str) -> (String, String) {
    let first = body
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    let tab = tab.trim();
    let detail = match (first, tab) {
        ("", t) => t.to_string(),
        (f, "") => f.to_string(),
        (f, t) if f == t => f.to_string(),
        (f, t) => format!("{f} · {t}"),
    };
    (title.to_string(), detail)
}

const ATTENTION_CAP: usize = 200;

/// Try it's Dock bounce waits this long, for Rift to go to the background.
const TRY_BOUNCE_AFTER: Duration = Duration::from_secs(3);

/// Try it's Dock progress fills over this long, then clears.
const TRY_PROGRESS_FOR: Duration = Duration::from_secs(4);

/// How long a toast stays up.
/// How long a toast that worked stays (an error stays until dismissed).
const TOAST_TTL: Duration = Duration::from_millis(2600);

/// How long other toasts stay (information, a phone's action).
const TOAST_INFO_TTL: Duration = Duration::from_secs(4);

/// Toasts kept at once (an error stays until dismissed, so they can pile).
pub(super) const TOASTS_MAX: usize = 6;

/// A status toast: a chip in the pane it is about (DESIGN.md "Toasts").
pub(super) struct Toast {
    pub(super) id: u64,
    pub(super) kind: crate::views::confirm::ToastKind,
    pub(super) text: String,
    /// The pane it is about; `None` or a pane out of view: the window's
    /// bottom-right corner.
    pub(super) pane: Option<PaneId>,
    pub(super) action: Option<ToastAction>,
    pub(super) at: Instant,
    /// The unsent rich-input draft its Copy button copies.
    pub(super) draft: Option<String>,
    /// What its Retry / Open button acts on: the text (and HTML) a failed
    /// copy retries, or the saved file Open shows.
    pub(super) payload: Option<(String, Option<String>)>,
}

impl Toast {
    /// Gone after this; `None`: an error or an unsent draft, until
    /// dismissed.
    pub(super) fn ttl(&self) -> Option<Duration> {
        use crate::views::confirm::ToastKind;
        if self.draft.is_some() {
            return None;
        }
        match self.kind {
            ToastKind::Error => None,
            ToastKind::Done => Some(TOAST_TTL),
            ToastKind::Info | ToastKind::Phone => Some(TOAST_INFO_TTL),
        }
    }
}

/// A toast's button.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum ToastAction {
    OpenConfig,
    /// Copy the toast's unsent rich-input draft.
    CopyDraft,
    /// Copy the toast's install commands (the plugin hint).
    CopyCommands,
    /// Copy the toast's payload again (the clipboard was unavailable).
    RetryCopy,
    /// Show the saved file (the payload's path) in the file viewer.
    OpenPath,
}

impl ToastAction {
    pub(super) fn label(self) -> &'static str {
        match self {
            ToastAction::OpenConfig => "Open config.toml",
            ToastAction::CopyDraft | ToastAction::CopyCommands => "Copy",
            ToastAction::RetryCopy => "Retry",
            ToastAction::OpenPath => "Open",
        }
    }
}

/// Whether a window's git and Docker status is polled on a beat: while it is
/// in use, and while a phone is connected (its chips show the status of a
/// window nobody looks at).
pub(super) fn status_watched(focused: bool, phones: bool) -> bool {
    focused || phones
}

/// Whether tab `tab`'s panes are asked for their status: the active one
/// always (a `cd` or a finished command refreshes it, focused or not), and
/// with a phone connected all of them (the phone lists every tab's chips).
/// The timed beat is gated apart, by [`status_watched`].
pub(super) fn status_tab_watched(phones: bool, tab: usize, active: usize) -> bool {
    phones || tab == active
}

/// One of Rift's own notices (`App::app_note`), shown as a notification
/// toast.
pub(super) struct AppNote {
    pub(super) id: u64,
    pub(super) title: String,
    pub(super) detail: String,
    /// What a click on it does.
    pub(super) action: AppNoteAction,
    /// Stays until clicked or dismissed (the toast duration does not end it).
    pub(super) sticky: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum AppNoteAction {
    None,
    /// The update dialog.
    Update,
    WhatsNew,
    /// Settings › Permissions.
    Permissions,
    /// A Try it sample (an update ready): a click only says what a real
    /// one does.
    Sample,
}

impl App {
    /// Record an inbox entry (id, agent and branch filled here); returns its id.
    fn push_attention(&mut self, mut a: Attention) -> u64 {
        // the inbox, its notification and announcement show secrets masked
        // (`mask_secrets`), as the screen does
        a.title = rift_core::secrets::mask_owned(a.title);
        a.detail = rift_core::secrets::mask_owned(a.detail);
        let pane = self.win.tabs.iter().find_map(|t| t.pane(a.pane));
        a.branch = pane
            .and_then(|p| p.git.as_ref())
            .map(|g| g.branch.clone())
            .filter(|b| !b.is_empty());
        if a.agent.is_none() {
            a.agent = pane.and_then(Self::pane_agent);
        }
        a.inputs = pane.map_or(0, |p| p.session.inputs());
        self.next_attention_id += 1;
        a.id = self.next_attention_id;
        let id = a.id;
        self.attention.push(a);
        if self.attention.len() > ATTENTION_CAP {
            let extra = self.attention.len() - ATTENTION_CAP;
            self.attention.drain(..extra);
        }
        // every window's inbox button counts it
        self.each_window(|app| {
            if let Some(w) = &app.win.window {
                w.request_redraw();
            }
        });
        id
    }

    /// What block `block` of `pane` did, for its notification: command,
    /// exit, duration and last output line.
    fn command_facts(
        &self,
        pane: PaneId,
        block: rift_core::BlockId,
    ) -> Option<crate::notify::CommandFacts> {
        let p = self.win.tabs.iter().find_map(|t| t.pane(pane))?;
        let (command, exit, duration) = {
            let blocks = p.session.blocks.lock().unwrap();
            let b = blocks.iter().find(|b| b.id == block)?;
            let (exit, duration) = match b.state {
                BlockState::Done { exit, duration } => (exit, Some(duration)),
                _ => (None, None),
            };
            (b.command.clone(), exit, duration)
        };
        // a failure's reason is usually its last line
        let last_line = exit.filter(|e| *e != 0).and_then(|_| {
            let (text, _) = terminal::block_output_tail(&p.session, block)?;
            let line = text.lines().rev().map(str::trim).find(|l| !l.is_empty())?;
            Some(line.chars().take(160).collect::<String>())
        });
        Some(crate::notify::CommandFacts {
            command,
            exit,
            duration,
            last_line,
        })
    }

    /// The desktop notification for entry `a`: its wording, and the tab,
    /// folder and branch of its pane.
    fn desktop_alert(
        &self,
        a: &Attention,
        command: Option<&crate::notify::CommandFacts>,
    ) -> crate::notify::Alert {
        let tab = self.win.tabs.iter().find(|t| t.pane(a.pane).is_some());
        let tab_title = tab.map(|t| t.display_title()).unwrap_or_default();
        let cwd = tab
            .and_then(|t| t.pane(a.pane))
            .and_then(|p| p.session.cwd.lock().unwrap().clone())
            .map(|c| editor::shorten_home(&c));
        let mut alert = crate::notify::compose(&crate::notify::Facts {
            kind: a.kind,
            agent: a.agent,
            title: &a.title,
            detail: &a.detail,
            command,
            tab: &tab_title,
            cwd: cwd.as_deref(),
            branch: a.branch.as_deref(),
        });
        alert.pane = a.pane;
        alert.attention = a.id;
        alert.private = a.ai_limits;
        alert
    }

    /// The card text of entry `id` from its banner's wording: the banner's
    /// title, then the body's first line (the command or message) · the
    /// tab. Stored on the entry, so drawing never reads the pane again.
    pub(super) fn set_card_text(&mut self, id: u64, command: Option<&crate::notify::CommandFacts>) {
        let Some(a) = self.attention.iter().find(|a| a.id == id).cloned() else {
            return;
        };
        let alert = self.desktop_alert(&a, command);
        let tab = self
            .win
            .tabs
            .iter()
            .find(|t| t.pane(a.pane).is_some())
            .map(|t| t.display_title())
            .unwrap_or_default();
        let card = card_text(&alert.title, &alert.body, &tab);
        if let Some(e) = self.attention.iter_mut().find(|e| e.id == id) {
            e.card = Some(card);
        }
    }

    /// Read the desktop-notification permission again (Settings shows it;
    /// it changes in System Settings while Rift runs).
    pub(super) fn refresh_notify_permission(&self) {
        let proxy = std::sync::Mutex::new(self.proxy.clone());
        crate::notify::refresh_permission(move || {
            if let Ok(p) = proxy.lock() {
                let _ = p.send_event(UserEvent::NotifyPermission);
            }
        });
    }

    /// Read the grants Settings › Permissions shows (it changes in System
    /// Settings while Rift runs). The session service is asked off the UI
    /// thread; the answer arrives as `UserEvent::Permissions`. A scripted run
    /// may fix the answers with `RIFT_SCRIPT_PERMISSIONS`.
    pub(super) fn refresh_permissions(&mut self) {
        self.refresh_permissions_after(Duration::ZERO);
    }

    /// [`Self::refresh_permissions`], the probe starting `wait` from now.
    pub(super) fn refresh_permissions_after(&mut self, wait: Duration) {
        if self.script.is_some()
            && let Some(fixed) = crate::permissions::injected()
        {
            self.win.settings.permissions = fixed;
            self.hint_helper_grant();
            return;
        }
        let host = self.shell_host();
        self.win.settings.permissions.host = host;
        if self.permissions_probing {
            return;
        }
        self.permissions_probing = true;
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            std::thread::sleep(wait);
            let (window, service) = crate::permissions::probe(host);
            let _ = proxy.send_event(UserEvent::Permissions(window, service));
        });
    }

    /// Where new shells run (Settings › Permissions lists that app first).
    fn shell_host(&self) -> crate::permissions::ShellHost {
        crate::permissions::ShellHost::current(self.config.durable_sessions && self.durable_allowed)
    }

    /// At start, once: whether Rift Helper, which runs the shells, lacks the
    /// Full Disk Access Rift has. Asked after [`HELPER_GRANT_WAIT`], when the
    /// session service is up; the answer may post a notice
    /// (`hint_helper_grant`). Only macOS has the helper; a scripted run asks
    /// only with `RIFT_SCRIPT_PERMISSIONS` (fixed answers, no wait).
    pub(super) fn check_helper_grant(&mut self) {
        let injected =
            self.script.is_some() && std::env::var_os("RIFT_SCRIPT_PERMISSIONS").is_some();
        let helper = crate::permissions::ShellHost::Service { helper: true };
        if !injected && (!cfg!(target_os = "macos") || self.shell_host() != helper) {
            return;
        }
        self.helper_grant_check = true;
        self.refresh_permissions_after(HELPER_GRANT_WAIT);
    }

    /// The start's check has its answer: Rift has Full Disk Access and Rift
    /// Helper not, so the shells are refused — a notice until clicked or
    /// dismissed; a click opens Settings › Permissions.
    pub(super) fn hint_helper_grant(&mut self) {
        if !std::mem::take(&mut self.helper_grant_check)
            || !crate::permissions::helper_lacks_grant(&self.win.settings.permissions)
        {
            return;
        }
        self.app_note(
            "Your shells have no Full Disk Access".into(),
            "Switch on Rift Helper, then restart it".into(),
            AppNoteAction::Permissions,
            true,
        );
    }

    /// A click on a desktop notification (or its Show / Rerun): Rift comes
    /// forward on the pane; Rerun runs the failed command again there.
    pub(super) fn on_notification_response(&mut self, r: crate::notify::Response) {
        log::info!(
            "notify: response pane {} attention {} rerun {}",
            r.pane,
            r.attention,
            r.rerun
        );
        // the pane's window: a hidden drop-down window drops down first
        self.reveal_hotkey_window();
        if let Some(w) = &self.win.window {
            w.set_minimized(false);
            w.focus_window();
        }
        let command = self
            .attention
            .iter()
            .find(|a| a.id == r.attention)
            .map(|a| a.title.clone());
        if r.attention != 0 {
            self.show_attention(r.attention);
        }
        if r.rerun
            && let Some(cmd) = command.filter(|c| !c.trim().is_empty())
        {
            // only at the shell's prompt: typed into a running program it
            // would be that program's input
            let at_prompt = self
                .find_tab_of_pane(r.pane)
                .and_then(|(_, t)| t.pane(r.pane))
                .is_some_and(|p| {
                    !p.session
                        .term
                        .lock()
                        .mode()
                        .contains(rift_pty::alacritty_terminal::term::TermMode::ALT_SCREEN)
                        && matches!(
                            p.session.blocks.lock().unwrap().last().map(|b| &b.state),
                            Some(BlockState::Prompt)
                        )
                });
            if self.test_alerts.contains(&r.attention) {
                // a Try it sample: its command is made up
                log::info!("notify: rerun of a test alert (not run): {cmd}");
                self.toast(format!(
                    "Rerun works: a real failed command would run again here ({cmd})"
                ));
            } else if at_prompt {
                log::info!("notify: rerun in pane {}: {cmd}", r.pane);
                self.submit_to(r.pane, &cmd);
            } else {
                log::info!("notify: rerun skipped, pane {} is busy", r.pane);
                self.toast("Not rerun: a command is still running in that pane".into());
            }
        }
        if let Some(w) = &self.win.window {
            w.request_redraw();
        }
    }

    /// Inbox entry plus, for an `event` whose pane is out of view, the
    /// alerts `[notifications]` allows: a toast in the focused window while
    /// any Rift window is focused (the pane's own window may be in the
    /// background), a desktop notification otherwise, and the event's sound.
    pub(super) fn raise(
        &mut self,
        mut a: Attention,
        event: Option<rift_core::notifications::Event>,
    ) {
        let in_view = self.pane_in_view(a.pane);
        a.read = a.read || in_view;
        let pane = a.pane;
        let id = self.push_attention(a);
        let Some(event) = event else {
            return;
        };
        if !in_view {
            self.request_attention(pane);
        }
        let cfg = self.config.notifications.clone();
        if in_view || !cfg.enabled {
            return;
        }
        let Some(a) = self.attention.iter().find(|a| a.id == id) else {
            return;
        };
        let (title, body) = a.desktop_text();
        if a.ai_limits {
            // (the body names the account)
            log::info!("alert {event:?}: an AI limit");
        } else {
            log::info!("alert {event:?}: {title} — {body}");
        }
        let any_focused = self.win.focused || self.parked.iter().any(|w| w.focused);
        let a = a.clone();
        if any_focused && cfg.toasts {
            let facts = a.block.and_then(|b| self.command_facts(a.pane, b));
            self.set_card_text(id, facts.as_ref());
        }
        let focused = if self.win.focused {
            Some(&mut *self.win)
        } else {
            self.parked.iter_mut().find(|w| w.focused).map(|w| &mut **w)
        };
        if let Some(fw) = focused {
            if cfg.toasts {
                fw.note_toasts.insert(0, (id, Instant::now()));
                fw.note_toasts
                    .truncate(crate::views::notifications::MAX_TOASTS);
                if let Some(w) = &fw.window {
                    w.request_redraw();
                }
            }
        } else {
            let facts = a.block.and_then(|b| self.command_facts(a.pane, b));
            crate::notify::send_alert(&self.desktop_alert(&a, facts.as_ref()));
        }
        if cfg.play_sound
            && let Some(path) = rift_core::notifications::resolve_sound(
                cfg.sound_setting(event),
                event,
                &rift_core::notifications::sound_dirs(),
            )
        {
            crate::notify::play(&path);
        }
        self.win.a11y_announcement = Some(format!("{title}: {body}"));
        if let Some(w) = &self.win.window {
            w.request_redraw();
        }
    }

    /// ▷ beside a sound select, or a pick in one: play what it now plays (a
    /// preview: it ignores *Play notification sounds*). Says so when there is
    /// nothing to hear.
    pub(super) fn play_sound_setting(&mut self, id: &str) {
        use rift_core::notifications::{Event, resolve_sound, sound_dirs};
        let n = &self.config.notifications;
        // the main Sound previews as Finished (the alert it covers most)
        let (event, setting) = match id {
            "notifications.sound" => (Event::Finished, n.sound.clone()),
            "notifications.sound_finished" => {
                (Event::Finished, n.sound_setting(Event::Finished).into())
            }
            "notifications.sound_failed" => (Event::Failed, n.sound_setting(Event::Failed).into()),
            "notifications.sound_attention" => {
                (Event::Attention, n.sound_setting(Event::Attention).into())
            }
            _ => return,
        };
        match resolve_sound(&setting, event, &sound_dirs()) {
            Some(path) => crate::notify::play(&path),
            None if setting.trim().eq_ignore_ascii_case("none") => {
                self.toast("No sound: this one is set to None".into())
            }
            None => self.toast_error(format!(
                "Sound not found: {}",
                crate::views::settings::sound_label(&setting)
            )),
        }
    }

    /// Settings › Notifications › Try it: sample `t` shown as the real one
    /// is (a card, or the desktop banner, with its sound while sounds are
    /// on; the bell; the Dock; a status toast). A sample alert goes in the
    /// inbox already read, and its Rerun or click does nothing harmful.
    pub(super) fn test_alert(&mut self, t: crate::state::TestAlert) {
        use crate::state::TrySample as S;
        use rift_core::notifications::{Agent, Event, resolve_sound, sound_dirs};
        log::info!(
            "test alert {:?} ({})",
            t.sample,
            if t.desktop { "desktop" } else { "card" }
        );
        let facts = |command: &str, exit: i32, secs: u64, last: Option<&str>| {
            Some(crate::notify::CommandFacts {
                command: command.into(),
                exit: Some(exit),
                duration: Some(Duration::from_secs(secs)),
                last_line: last.map(Into::into),
            })
        };
        // (kind, agent, title, detail, command, sound)
        let (kind, agent, title, detail, command, event) = match t.sample {
            S::Finished => (
                AttentionKind::Finished,
                None,
                "cargo build --release",
                "completed in 1m 12s",
                facts("cargo build --release", 0, 72, None),
                Event::Finished,
            ),
            S::Failed => (
                AttentionKind::Failed,
                None,
                "npm test",
                "exit 1 after 8s",
                facts(
                    "npm test",
                    1,
                    8,
                    Some("1 failing: checkout › applies the coupon"),
                ),
                Event::Failed,
            ),
            S::AgentDone => (
                AttentionKind::Finished,
                Some(Agent::ClaudeCode),
                "Claude Code",
                "fix the login form",
                None,
                Event::Finished,
            ),
            S::AgentError => (
                AttentionKind::Failed,
                Some(Agent::Codex),
                "codex",
                "exit 1 after 22s",
                facts("codex", 1, 22, None),
                Event::Failed,
            ),
            S::Approval => (
                AttentionKind::Request,
                Some(Agent::ClaudeCode),
                "Claude Code",
                "Claude needs your permission to use Bash",
                None,
                Event::Attention,
            ),
            S::Input => (
                AttentionKind::Request,
                Some(Agent::ClaudeCode),
                "Claude Code",
                "Claude is waiting for your input",
                None,
                Event::Attention,
            ),
            S::Password => (
                AttentionKind::Request,
                None,
                "sudo apt upgrade",
                "Password:",
                facts("sudo apt upgrade", 0, 0, None).map(|mut f| {
                    f.exit = None;
                    f.duration = None;
                    f
                }),
                Event::Attention,
            ),
            S::Program => (
                AttentionKind::Notify,
                None,
                "deploy",
                "live on staging",
                None,
                Event::Attention,
            ),
            S::RiftNote => {
                let title = format!("Rift v{} is ready", env!("CARGO_PKG_VERSION"));
                let detail = "Sample · a real one restarts into the update";
                if t.desktop {
                    crate::notify::send(&title, detail);
                } else {
                    self.drop_app_notes(AppNoteAction::Sample);
                    self.app_note(title, detail.into(), AppNoteAction::Sample, true);
                }
                return;
            }
            S::DockBounce => {
                self.try_bounce = Some(Instant::now() + TRY_BOUNCE_AFTER);
                self.toast(format!(
                    "Switch to another app: {} in {} s",
                    if cfg!(windows) {
                        "the taskbar button flashes"
                    } else {
                        "the Dock icon bounces"
                    },
                    TRY_BOUNCE_AFTER.as_secs()
                ));
                return;
            }
            S::DockProgress => {
                self.try_progress = Some(Instant::now());
                self.update_dock_badge();
                return;
            }
            S::ToastOk => {
                self.toast_done("Sample status toast: the answer to what you just did".into());
                return;
            }
            S::ToastError => {
                self.toast_error("Sample error toast: it stays until you close it".into());
                return;
            }
        };
        let pane = self
            .win
            .tabs
            .get(self.win.active)
            .map_or(0, |tab| tab.active_pane);
        let mut a = Attention::new(pane, kind, title.into(), detail.into());
        a.agent = agent;
        a.read = true;
        let id = self.push_attention(a);
        self.test_alerts.insert(id);
        // a sample's own agent, not the pane's
        if let Some(e) = self.attention.iter_mut().find(|e| e.id == id) {
            e.agent = agent;
        }
        if t.desktop {
            if let Some(a) = self.attention.iter().find(|a| a.id == id).cloned() {
                crate::notify::send_alert(&self.desktop_alert(&a, command.as_ref()));
            }
        } else {
            self.set_card_text(id, command.as_ref());
            self.win.note_toasts.insert(0, (id, Instant::now()));
            self.win
                .note_toasts
                .truncate(crate::views::notifications::MAX_TOASTS);
        }
        let n = &self.config.notifications;
        if n.play_sound
            && let Some(path) = resolve_sound(n.sound_setting(event), event, &sound_dirs())
        {
            crate::notify::play(&path);
        }
        if let Some(w) = &self.win.window {
            w.request_redraw();
        }
    }

    /// Try it's Dock samples on their time: the bounce once due (Rift in
    /// the background), the progress badge filling over
    /// [`TRY_PROGRESS_FOR`] then cleared. Returns when next due.
    pub(super) fn tick_try_samples(&mut self, now: Instant) -> Option<Instant> {
        let mut due = None;
        if let Some(at) = self.try_bounce {
            if now >= at {
                self.try_bounce = None;
                let focused = self.win.focused || self.parked.iter().any(|w| w.focused);
                log::info!("try: Dock bounce (focused {focused})");
                self.attention_requests += 1;
                if !self.headless
                    && let Some(w) = &self.win.window
                {
                    w.request_user_attention(Some(winit::window::UserAttentionType::Informational));
                }
            } else {
                due = Some(at);
            }
        }
        if let Some(start) = self.try_progress {
            let step = TRY_PROGRESS_FOR / 10;
            if now >= start + TRY_PROGRESS_FOR {
                self.try_progress = None;
            } else {
                let next = start
                    + step
                        * (now.duration_since(start).as_millis() / step.as_millis())
                            .saturating_add(1) as u32;
                due = Some(due.map_or(next, |d: Instant| d.min(next)));
            }
            self.update_dock_badge();
        }
        due
    }

    /// The Dock badge of Try it's progress sample while it runs.
    pub(super) fn try_progress_label(&self) -> Option<String> {
        let start = self.try_progress?;
        let f = start.elapsed().as_secs_f32() / TRY_PROGRESS_FOR.as_secs_f32();
        (f < 1.0).then(|| format!("{}%", ((f * 10.0).floor() as u32 + 1).min(10) * 10))
    }

    /// Drop expired notification toasts; the one under the mouse restarts
    /// its time. True when one went.
    pub(super) fn prune_note_toasts(&mut self) -> bool {
        let ttl = self.config.notifications.toast_duration();
        let now = Instant::now();
        let (mx, my) = self.win.mouse;
        let hits = &self.win.note_toast_hits;
        for (id, since) in &mut self.win.note_toasts {
            let hovered = hits.iter().any(|h| {
                h.id == *id
                    && mx >= h.rect[0]
                    && mx < h.rect[0] + h.rect[2]
                    && my >= h.rect[1]
                    && my < h.rect[1] + h.rect[3]
            });
            if hovered {
                *since = now;
            }
        }
        let before = self.win.note_toasts.len();
        let notes = &self.win.app_notes;
        self.win.note_toasts.retain(|(id, since)| {
            notes.iter().any(|n| n.id == *id && n.sticky) || now.duration_since(*since) < ttl
        });
        let toasts = &self.win.note_toasts;
        self.win
            .app_notes
            .retain(|n| toasts.iter().any(|(id, _)| *id == n.id));
        before != self.win.note_toasts.len()
    }

    /// Show one of Rift's own notices as a notification toast (a desktop
    /// notification instead while another app is in front); returns its id.
    pub(super) fn app_note(
        &mut self,
        title: String,
        detail: String,
        action: AppNoteAction,
        sticky: bool,
    ) -> u64 {
        log::info!("notice: {title} — {detail}");
        self.next_attention_id += 1;
        let id = self.next_attention_id;
        if !self.win.focused && sticky && self.config.notifications.enabled {
            crate::notify::send(&title, &detail);
        }
        self.win.a11y_announcement = Some(if detail.is_empty() {
            title.clone()
        } else {
            format!("{title}: {detail}")
        });
        // Rift's own cards show even with the pane cards off
        // (`notifications.toasts`): they are never a status toast
        self.win.app_notes.push(AppNote {
            id,
            title,
            detail,
            action,
            sticky,
        });
        self.win.note_toasts.insert(0, (id, Instant::now()));
        // a sticky notice is never pushed out by the ones after it
        let notes = &self.win.app_notes;
        let max = crate::views::notifications::MAX_TOASTS;
        while self.win.note_toasts.len() > max {
            let drop = self
                .win
                .note_toasts
                .iter()
                .rposition(|(id, _)| !notes.iter().any(|n| n.id == *id && n.sticky))
                .unwrap_or(self.win.note_toasts.len() - 1);
            self.win.note_toasts.remove(drop);
        }
        let toasts = &self.win.note_toasts;
        self.win
            .app_notes
            .retain(|n| toasts.iter().any(|(t, _)| *t == n.id));
        if let Some(w) = &self.win.window {
            w.request_redraw();
        }
        id
    }

    /// Drop Rift's own notices that `action` names (an update that was
    /// installed or replaced).
    pub(super) fn drop_app_notes(&mut self, action: AppNoteAction) {
        let gone: Vec<u64> = self
            .win
            .app_notes
            .iter()
            .filter(|n| n.action == action)
            .map(|n| n.id)
            .collect();
        self.win.app_notes.retain(|n| n.action != action);
        self.win.note_toasts.retain(|(id, _)| !gone.contains(id));
    }

    /// Entries whose pane you are looking at count as read; their toasts go.
    pub(super) fn mark_visible_read(&mut self) {
        if !self.win.focused {
            return;
        }
        let Some(tab) = self.win.tabs.get(self.win.active) else {
            return;
        };
        let visible =
            |pane: PaneId| tab.pane(pane).is_some() && tab.zoomed.is_none_or(|z| z == pane);
        let mut changed = false;
        for a in self.attention.iter_mut().filter(|a| !a.read) {
            if visible(a.pane) {
                a.read = true;
                changed = true;
            }
        }
        if changed || !self.win.note_toasts.is_empty() {
            let attention = &self.attention;
            let notes = &self.win.app_notes;
            // a Try it sample is read from the start, yet its toast is the point
            let tests = &self.test_alerts;
            self.win.note_toasts.retain(|(id, _)| {
                notes.iter().any(|n| n.id == *id)
                    || tests.contains(id)
                    || attention.iter().any(|a| a.id == *id && !a.read)
            });
        }
    }

    /// A running command in an out-of-view pane shows a password prompt
    /// (once per command).
    pub(super) fn check_password_prompt(&mut self, pane: PaneId) {
        if self.pane_in_view(pane) {
            return;
        }
        let Some((_, tab)) = self.find_tab_of_pane(pane) else {
            return;
        };
        let Some(p) = tab.pane_mut(pane) else { return };
        let running = p
            .session
            .blocks
            .lock()
            .unwrap()
            .last()
            .filter(|b| matches!(b.state, BlockState::Running { .. }))
            .map(|b| b.id);
        let Some(block) = running else { return };
        if p.password_block == Some(block) {
            return;
        }
        let line = p.session.cursor_line_text();
        if !rift_core::notifications::looks_like_password_prompt(&line) {
            return;
        }
        p.password_block = Some(block);
        let mut a = Attention::new(
            pane,
            AttentionKind::Request,
            line.trim().to_string(),
            "Waiting for a password.".into(),
        );
        a.block = Some(block);
        let event = self
            .config
            .notifications
            .password_prompt
            .then_some(rift_core::notifications::Event::Attention);
        self.raise(a, event);
    }

    /// Commands that finished since last time: out of view ones (and every
    /// failure) go to the attention center.
    pub(super) fn record_completions(&mut self, pane: PaneId) {
        let in_view = self.pane_in_view(pane);
        let Some(p) = self
            .win
            .tabs
            .iter()
            .flat_map(|t| &t.panes)
            .find(|p| p.session.id == pane)
        else {
            return;
        };
        let seen = self.attention_seen.get(&pane).copied();
        let mut history = p.history.clone();
        let blocks = p.session.blocks.lock().unwrap();
        let fresh_blocks = || blocks.iter().filter(|b| seen.is_none_or(|s| b.id > s));
        self.record_command_history(&mut history, fresh_blocks());
        let fresh: Vec<(rift_core::BlockId, String, Option<i32>, Duration, bool)> = fresh_blocks()
            .filter_map(|b| match b.state {
                BlockState::Done { exit, duration } => Some((
                    b.id,
                    b.command.clone(),
                    exit,
                    duration,
                    b.restored || b.replayed,
                )),
                _ => None,
            })
            .collect();
        drop(blocks);
        if let Some(p) = self.win.tabs.iter_mut().find_map(|t| t.pane_mut(pane)) {
            p.history = history;
        }
        let Some(newest) = fresh.last().map(|f| f.0) else {
            return;
        };
        self.attention_seen.insert(pane, newest);
        // a finished command may have changed files: reload the panels
        self.request_review();
        use rift_core::notifications::Event;
        let long = Duration::from_secs(self.config.notify_threshold_secs);
        let long_on = self.config.notify_on_completion;
        let failed_on = self.config.notifications.command_failed;
        // restored or replayed: it finished before this window, nothing to say
        for (id, command, exit, duration, restored) in fresh {
            let failed = exit.is_some_and(|e| e != 0);
            if restored || command.trim().is_empty() || (in_view && !failed) {
                continue;
            }
            let is_long = long_on && duration >= long;
            let (kind, event) = if failed {
                (
                    AttentionKind::Failed,
                    (failed_on || is_long).then_some(Event::Failed),
                )
            } else {
                (AttentionKind::Finished, is_long.then_some(Event::Finished))
            };
            let detail = match exit {
                Some(0) | None => format!("Completed in {}.", terminal::format_duration(duration)),
                Some(c) => format!(
                    "Failed with exit {c} after {}.",
                    terminal::format_duration(duration)
                ),
            };
            let mut a = Attention::new(pane, kind, command, detail);
            a.block = Some(id);
            // a quick success is listed but not unread in the inbox: under
            // the long-command threshold it is nothing to come back to, and
            // the bell's dot would hardly ever go out (its tab still says done)
            a.quiet = !failed && duration < long;
            // the command itself is the agent that just exited, if any
            a.agent = rift_core::notifications::Agent::from_command(&a.title);
            self.raise(a, event);
        }
    }

    /// Notifications popover rows, newest first.
    pub(super) fn notification_entries(&self) -> Vec<crate::views::notifications::Entry> {
        let now = std::time::SystemTime::now();
        self.attention
            .iter()
            .rev()
            .map(|a| Self::entry_of(a, now))
            .collect()
    }

    pub(super) fn entry_of(
        a: &Attention,
        now: std::time::SystemTime,
    ) -> crate::views::notifications::Entry {
        crate::views::notifications::Entry {
            id: a.id,
            kind: a.kind,
            agent: a.agent,
            branch: a.branch.clone(),
            title: a.title.clone(),
            detail: a.detail.clone(),
            age_secs: now.duration_since(a.at).map(|d| d.as_secs()).unwrap_or(0),
            unread: !a.read && !a.quiet,
        }
    }

    /// The popover's rows under its current filter.
    pub(super) fn filtered_notifications(&self) -> Vec<crate::views::notifications::Entry> {
        let filter = self.win.notifications.filter;
        self.notification_entries()
            .into_iter()
            .filter(|e| filter.matches(e))
            .collect()
    }

    pub(super) fn open_notifications(&mut self) {
        self.win.notifications.open();
        self.win.ai_panel.close();
        self.win.palette.open = false;
        self.win.context_menu.close();
    }

    pub(super) fn close_notifications(&mut self) {
        self.win.notifications.open = false;
    }

    pub(super) fn mark_all_read(&mut self) {
        for a in &mut self.attention {
            a.read = true;
        }
        self.win.note_toasts.clear();
    }

    /// Open an entry: mark it read, drop its toast, go to its pane (and block).
    pub(super) fn show_attention(&mut self, id: u64) {
        let Some(a) = self.attention.iter_mut().find(|a| a.id == id) else {
            return;
        };
        a.read = true;
        let a = a.clone();
        self.win.note_toasts.retain(|(t, _)| *t != id);
        if a.ai_limits {
            self.reveal_hotkey_window();
            return self.open_ai_panel();
        }
        // the pane may be in another window: that one comes forward
        if self.win.tabs.iter().all(|t| t.pane(a.pane).is_none()) && self.enter_pane_window(a.pane)
        {
            self.focus_pane_here(a.pane);
        }
        // never a pane of a hidden drop-down window: typing would land unseen
        self.reveal_hotkey_window();
        self.win.settings.open = false;
        let Some(ti) = self.win.tabs.iter().position(|t| t.pane(a.pane).is_some()) else {
            self.toast("That pane is closed".into());
            return;
        };
        self.win.active = ti;
        let tab = &mut self.win.tabs[ti];
        tab.clear_activity();
        tab.active_pane = a.pane;
        if tab.zoomed.is_some() {
            tab.zoomed = Some(a.pane);
        }
        if let Some(block) = a.block {
            if let Some(p) = tab.pane_mut(a.pane) {
                p.selected_block = Some(block);
            }
            self.jump_to_block(a.pane, block);
        }
    }

    pub(super) fn unread_attention(&self) -> usize {
        self.attention
            .iter()
            .filter(|a| !a.read && !a.quiet)
            .count()
    }

    /// Palette rows for detached session-service shells.
    pub(super) fn detached_items(&self) -> Vec<palette::Item> {
        self.win
            .detached
            .iter()
            .map(|s| palette::Item {
                title: format!(
                    "Attach detached session: {}{}",
                    s.cwd
                        .as_deref()
                        .map(editor::shorten_home)
                        .unwrap_or_default(),
                    s.job
                        .as_deref()
                        .map(|j| format!(" — {j}"))
                        .unwrap_or_default()
                ),
                id: format!("pid {}", s.pid),
                shortcut: Vec::new(),
                section: palette::Section::Panes,
                action: palette::PaletteAction::AttachService(s.id),
                mono_title: false,
            })
            .collect()
    }

    /// A status toast about what just happened, in the pane you are in.
    pub(super) fn toast(&mut self, msg: String) {
        self.toast_as(crate::views::confirm::ToastKind::Info, msg, None, None);
    }

    /// It worked (copied, saved): a check, gone after [`TOAST_TTL`].
    pub(super) fn toast_done(&mut self, msg: String) {
        self.toast_as(crate::views::confirm::ToastKind::Done, msg, None, None);
    }

    /// It failed: stays until dismissed.
    pub(super) fn toast_error(&mut self, msg: String) {
        self.toast_as(crate::views::confirm::ToastKind::Error, msg, None, None);
    }

    /// A paired phone acted on `pane`.
    pub(super) fn toast_phone(&mut self, pane: Option<PaneId>, msg: String) {
        self.toast_as(crate::views::confirm::ToastKind::Phone, msg, pane, None);
    }

    /// Show a toast in `pane` (default: the pane you are in; none while the
    /// Settings tab shows): the same text there replaces itself, at most
    /// [`TOASTS_MAX`] stay, an error until dismissed.
    pub(super) fn toast_as(
        &mut self,
        kind: crate::views::confirm::ToastKind,
        msg: String,
        pane: Option<PaneId>,
        action: Option<ToastAction>,
    ) {
        log::info!("toast ({kind:?}): {msg}");
        let pane = pane.or_else(|| {
            (!self.win.settings.open)
                .then(|| self.win.tabs.get(self.win.active).map(|t| t.active_pane))
                .flatten()
        });
        self.win
            .toasts
            .retain(|t| !(t.text == msg && t.pane == pane));
        self.next_toast_id += 1;
        self.win.toasts.insert(
            0,
            Toast {
                id: self.next_toast_id,
                kind,
                text: msg.clone(),
                pane,
                action,
                at: Instant::now(),
                draft: None,
                payload: None,
            },
        );
        self.win.toasts.truncate(TOASTS_MAX);
        self.win.a11y_announcement = Some(msg);
        if let Some(w) = &self.win.window {
            w.request_redraw();
        }
    }

    /// A rich-input draft that was not sent (its program ended, its pane
    /// closed): a toast with Copy, until dismissed.
    pub(super) fn toast_draft(&mut self, msg: String, draft: String) {
        self.toast_as(
            crate::views::confirm::ToastKind::Info,
            msg,
            None,
            Some(ToastAction::CopyDraft),
        );
        if let Some(t) = self.win.toasts.first_mut() {
            t.draft = Some(draft);
        }
    }

    /// A toast whose button (Retry, Open) acts on `payload`.
    pub(super) fn toast_with(
        &mut self,
        kind: crate::views::confirm::ToastKind,
        msg: String,
        action: ToastAction,
        payload: (String, Option<String>),
    ) {
        self.toast_as(kind, msg, None, Some(action));
        if let Some(t) = self.win.toasts.first_mut() {
            t.payload = Some(payload);
        }
    }

    /// Popover keys: Esc closes, ↑/↓ highlight, ⏎ opens the highlighted
    /// row, Tab / ⇧Tab switch the filter chip. Any other plain key closes it
    /// and goes on to the usual routing (returns false).
    pub(super) fn handle_notifications_key(&mut self, event: &input::KeyPress) -> bool {
        use winit::keyboard::{Key, NamedKey};
        let chord = self.win.modifiers.super_key()
            || self.win.modifiers.control_key()
            || self.win.modifiers.alt_key();
        let len = self.filtered_notifications().len();
        match &event.logical_key {
            _ if event.released => return false,
            // a lone modifier is the start of a chord
            Key::Named(
                NamedKey::Shift
                | NamedKey::Control
                | NamedKey::Alt
                | NamedKey::Super
                | NamedKey::Meta
                | NamedKey::CapsLock,
            ) => {}
            Key::Named(NamedKey::Escape) => self.close_notifications(),
            Key::Named(NamedKey::ArrowDown) => self.win.notifications.move_selection(1, len),
            Key::Named(NamedKey::ArrowUp) => self.win.notifications.move_selection(-1, len),
            Key::Named(NamedKey::Tab) => {
                let delta = if self.win.modifiers.shift_key() {
                    -1
                } else {
                    1
                };
                let next = self.win.notifications.filter.cycle(delta);
                self.win.notifications.set_filter(next);
            }
            Key::Named(NamedKey::Enter) => {
                let target = self
                    .win
                    .notifications
                    .selected
                    .and_then(|s| self.filtered_notifications().get(s).map(|e| e.id));
                self.close_notifications();
                if let Some(id) = target {
                    self.show_attention(id);
                }
            }
            _ if !chord => {
                self.close_notifications();
                return false;
            }
            // chords (⇧⌘A toggles, ⌘P …) run as usual; their action decides
            _ => return false,
        }
        true
    }

    /// What's New keys: Esc/Enter close, arrows, Page Up/Down, Space and
    /// Home/End scroll; everything else is swallowed while it is up.
    pub(super) fn handle_whats_new_key(&mut self, event: &input::KeyPress) {
        use winit::keyboard::{Key, NamedKey};
        let page = self.win.whats_new.page();
        match &event.logical_key {
            Key::Named(NamedKey::Escape | NamedKey::Enter) => self.win.whats_new.open = false,
            Key::Named(NamedKey::ArrowDown) => self.win.whats_new.scroll_by(40.0),
            Key::Named(NamedKey::ArrowUp) => self.win.whats_new.scroll_by(-40.0),
            Key::Named(NamedKey::PageDown | NamedKey::Space) => self.win.whats_new.scroll_by(page),
            Key::Named(NamedKey::PageUp) => self.win.whats_new.scroll_by(-page),
            Key::Named(NamedKey::Home) => self.win.whats_new.scroll_by(f32::NEG_INFINITY),
            Key::Named(NamedKey::End) => self.win.whats_new.scroll_by(f32::INFINITY),
            _ => {}
        }
    }

    /// Terminal bell (BEL): visual flash, audible sound, tab activity.
    pub(super) fn on_bell(&mut self, pane: PaneId) {
        if !self.pane_in_view(pane) {
            // coalesce repeated bells from the same pane
            let recent = self.attention.last().is_some_and(|a| {
                a.pane == pane
                    && a.kind == AttentionKind::Bell
                    && a.at.elapsed().is_ok_and(|d| d < Duration::from_secs(10))
            });
            if !recent {
                let job = self
                    .find_tab_of_pane(pane)
                    .and_then(|(_, t)| t.pane(pane))
                    .and_then(|p| p.session.foreground_job_name());
                // inbox only: the bell setting decides flash and sound
                self.raise(
                    Attention::new(
                        pane,
                        AttentionKind::Bell,
                        "Bell".into(),
                        job.unwrap_or_default(),
                    ),
                    None,
                );
            }
        }
        self.ring_bell();
        self.request_attention(pane);
        let active = self.win.active;
        if let Some((idx, tab)) = self.find_tab_of_pane(pane)
            && idx != active
        {
            tab.mark_activity(pane);
        }
    }

    /// The bell as `bell` sets it: the window flashes, a sound plays, both
    /// or neither. A BEL and Settings › Notifications › Ring.
    pub(super) fn ring_bell(&mut self) {
        use rift_core::Bell;
        let bell = self.config.bell;
        if matches!(bell, Bell::Visual | Bell::Both) {
            self.win.bell_flash = Some(Instant::now());
        }
        if matches!(bell, Bell::Audible | Bell::Both)
            && self.last_beep.is_none_or(|t| t.elapsed() >= BELL_SOUND_GAP)
        {
            self.last_beep = Some(Instant::now());
            crate::notify::beep();
        }
        if let Some(w) = &self.win.window {
            w.request_redraw();
        }
    }

    /// `request_attention`: while no Rift window has keyboard focus, bounce
    /// the Dock icon once (macOS) or set the urgency hint (Linux) of the
    /// window holding `pane`. A focused window would only be interrupted.
    pub(super) fn request_attention(&mut self, pane: PaneId) {
        let focused = self.win.focused || self.parked.iter().any(|w| w.focused);
        if !self.config.request_attention || focused {
            return;
        }
        self.attention_requests += 1;
        if self.headless {
            return;
        }
        let holds = |w: &WindowState| w.tabs.iter().any(|t| t.pane(pane).is_some());
        let window = std::iter::once(&*self.win)
            .chain(self.parked.iter().map(|w| &**w))
            .find(|w| holds(w))
            .and_then(|w| w.window.as_ref())
            .or(self.win.window.as_ref());
        if let Some(w) = window {
            w.request_user_attention(Some(winit::window::UserAttentionType::Informational));
        }
    }

    /// OSC 9 / 777 / 99 notification. Its wording says what it means
    /// (Warp's Complete / Request / Error): "needs your permission" and
    /// "approval requested" wait on you, "turn complete" from an agent is a
    /// finished task.
    pub(super) fn on_program_notification(&mut self, pane: PaneId, title: String, body: String) {
        use rift_core::notifications::{Event, Meaning, classify};
        // a Rift plugin's message (`cli_agent`); anything else under its
        // title is a plain notification
        if title == crate::cli_agent::TITLE {
            match crate::cli_agent::parse(&body) {
                Ok(Some(m)) => return self.on_cli_agent(pane, m),
                Ok(None) => return,
                Err(()) => {}
            }
        }
        // the plugin reports this agent exactly: its own notifications would
        // say the same twice (text forged under the plugin's title still shows)
        if title != crate::cli_agent::TITLE
            && self
                .find_tab_of_pane(pane)
                .and_then(|(_, t)| t.pane(pane))
                .and_then(|p| p.agent_run)
                .is_some_and(|r| r.plugin)
        {
            return;
        }
        let agent = self
            .find_tab_of_pane(pane)
            .and_then(|(_, t)| t.pane(pane))
            .and_then(Self::pane_agent)
            .or_else(|| rift_core::notifications::Agent::from_notification_title(&title));
        // the agent's own notification names the pane's agent too (a
        // wrapper script whose command line does not say it)
        if let Some(agent) = agent
            && let Some(p) = self
                .find_tab_of_pane(pane)
                .and_then(|(_, t)| t.pane_mut(pane))
            && p.agent_run.is_none()
        {
            let block = p
                .session
                .blocks
                .lock()
                .unwrap()
                .last()
                .filter(|b| matches!(b.state, BlockState::Running { .. }))
                .map(|b| b.id);
            p.agent_run = Some(crate::agent_status::AgentRun::new(agent, block));
        }
        // an agent idle at its prompt asks nothing (its finish was already
        // told): no "needs you" mark for it
        if agent.is_some()
            && rift_core::notifications::agent_idle_notice(&format!("{title} {body}"))
        {
            return;
        }
        let cfg = &self.config.notifications;
        let attention = cfg.needs_attention.then_some(Event::Attention);
        let (kind, event, phrase) = match classify(&format!("{title} {body}")) {
            Meaning::Request => (AttentionKind::Request, attention, "Waiting for your input."),
            Meaning::Error => (
                AttentionKind::Failed,
                cfg.needs_attention.then_some(Event::Failed),
                "Error.",
            ),
            Meaning::Complete if agent.is_some() => (
                AttentionKind::Finished,
                cfg.agent_task_completed.then_some(Event::Finished),
                "Task completed.",
            ),
            Meaning::Complete | Meaning::Info => (AttentionKind::Notify, attention, ""),
        };
        let title = if title.trim().is_empty() {
            "Notification".to_string()
        } else {
            title
        };
        let detail = if body.trim().is_empty() && agent.is_some() {
            phrase.to_string()
        } else {
            body
        };
        let waiting = kind == AttentionKind::Request && agent.is_some();
        let mut a = Attention::new(pane, kind, title, detail);
        a.agent = agent;
        self.raise(a, event);
        if waiting {
            self.composer_agent_waiting(pane);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_status_is_polled_for_a_phone_while_the_window_is_not_in_use() {
        // the phone's branch chip went stale: the beat stopped with the focus
        assert!(!status_watched(false, false));
        assert!(status_watched(true, false));
        assert!(status_watched(false, true));
        // the active tab always (a cd refreshes it in an unfocused window
        // too); with a phone: every tab
        assert!(status_tab_watched(false, 0, 0));
        assert!(!status_tab_watched(false, 1, 0));
        assert!(status_tab_watched(true, 1, 0));
    }
}
