//! Settings › AI limits in the app: its dialogs (`views/ai_dialog.rs`), the
//! tab or the browser page a sign-in opens, and the order of the accounts.

use super::*;
use crate::ai_limits::{Step, Way};
use crate::state::AccountOp;
use crate::views::ai_dialog::{self, Act, AiDialog, Attempt, Stage, View};
use crate::views::settings::{Page, ProfileDrag};
use accesskit::Role;
use rift_core::ai_limits::{Problem, Provider};

/// The page that makes a key for OpenCode.
const OPENCODE_KEYS: &str = "https://opencode.ai/auth";

/// Longest key the field takes.
const MAX_KEY: usize = 1024;

impl App {
    /// The dialog covers the window: it belongs to the Settings tab.
    pub(crate) fn ai_dialog_shown(&self) -> bool {
        self.win.ai_dialog.is_some() && self.win.settings.open
    }

    pub(super) fn ai_dialog_view(&self) -> Option<View> {
        let d = self.win.ai_dialog.as_ref()?;
        ai_dialog::view(d, self.ai_limits.sign_in())
    }

    /// Settings › AI limits, with its accounts as they are now.
    pub(super) fn open_ai_accounts(&mut self) {
        self.win.settings.open_page(Page::AiLimits);
    }

    /// "Add account…"
    pub(super) fn add_ai_account(&mut self) {
        self.open_ai_accounts();
        // a sign-in that waits is shown again, not ended
        if self.win.ai_dialog.is_none() {
            self.win.ai_dialog = Some(AiDialog::new(Stage::Pick));
        }
    }

    /// "Sign in again" for account `id`: OpenCode needs a new key.
    pub(super) fn sign_in_again(&mut self, id: &str, event_loop: &ActiveEventLoop) {
        let all = self.ai_limits.entries();
        let Some(e) = all.iter().find(|e| e.account.id == id) else {
            return;
        };
        let key = e.account.provider == Provider::OpenCode;
        self.open_ai_accounts();
        if key {
            self.end_sign_in(event_loop);
            self.win.ai_dialog = Some(AiDialog::new(Stage::Key(Some(id.into()))));
        } else {
            self.win.ai_dialog = Some(AiDialog::new(Stage::SignIn));
            self.start_attempt(Attempt::Again(id.into()), event_loop);
        }
    }

    /// The rows the page draws, from the accounts as they are now.
    pub(super) fn sync_ai_accounts(&mut self) {
        self.win.settings.ai_accounts = self
            .ai_limits
            .entries()
            .iter()
            .map(|e| crate::views::settings::ai_limits::Row {
                account: e.account.clone(),
                expired: e.reading.problem == Some(Problem::SignIn),
            })
            .collect();
    }

    /// A button of the page's row `i`.
    pub(super) fn account_op(&mut self, i: usize, op: AccountOp, event_loop: &ActiveEventLoop) {
        let Some(row) = self.win.settings.ai_accounts.get(i) else {
            return;
        };
        let a = row.account.clone();
        match op {
            AccountOp::Again => self.sign_in_again(&a.id, event_loop),
            AccountOp::Remove => {
                self.win.confirm = Some(ConfirmClose {
                    opened: Instant::now(),
                    focus_cancel: false,
                    action: ConfirmAction::RemoveAiAccount(a),
                    commands: Vec::new(),
                });
            }
        }
    }

    /// End a sign-in under way, with its tab and another window's dialog of
    /// it: there is one at a time.
    fn end_sign_in(&mut self, event_loop: &ActiveEventLoop) {
        self.ai_limits.cancel();
        self.close_login_tab(event_loop);
        for w in &mut self.parked {
            if matches!(&w.ai_dialog, Some(d) if d.stage == Stage::SignIn) {
                w.ai_dialog = None;
                if let Some(window) = &w.window {
                    window.request_redraw();
                }
            }
        }
    }

    /// Remove account `id`, and end a sign-in to it that waits in some window.
    pub(super) fn remove_ai_account(&mut self, id: &str, event_loop: &ActiveEventLoop) {
        let again = Attempt::Again(id.into());
        let waits = |d: &AiDialog| d.stage == Stage::SignIn && d.attempt.as_ref() == Some(&again);
        if (self.parked.iter()).any(|w| w.ai_dialog.as_ref().is_some_and(waits)) {
            self.end_sign_in(event_loop);
        }
        self.ai_limits.remove(id);
    }

    /// Start `attempt` and show how it goes.
    fn start_attempt(&mut self, attempt: Attempt, event_loop: &ActiveEventLoop) {
        self.end_sign_in(event_loop);
        let Some(d) = &mut self.win.ai_dialog else {
            return;
        };
        let key = d.key.trim().to_string();
        match &attempt {
            Attempt::Current(p) => self.ai_limits.add(*p, Way::Current),
            Attempt::New(p) => self.ai_limits.add(*p, Way::New),
            Attempt::Key(None) => self.ai_limits.add(Provider::OpenCode, Way::Key(key)),
            Attempt::Key(Some(id)) => self.ai_limits.sign_in_again(id, Some(key)),
            Attempt::Again(id) => self.ai_limits.sign_in_again(id, None),
        }
        d.stage = Stage::SignIn;
        d.focus = None;
        d.attempt = Some(attempt);
        if self.ai_limits.sign_in().is_none() {
            // (a scripted run on the user's data, a second Rift with
            // administrator rights)
            self.win.ai_dialog = None;
            self.toast_error("This Rift does not read AI limits".into());
        }
    }

    /// Close the dialog and end what it waits for.
    pub(super) fn cancel_ai_dialog(&mut self, event_loop: &ActiveEventLoop) {
        let waited = matches!(self.win.ai_dialog.take(), Some(d) if d.stage == Stage::SignIn);
        if waited {
            self.ai_limits.cancel();
            self.close_login_tab(event_loop);
        }
    }

    pub(super) fn ai_dialog_act(&mut self, act: Act, event_loop: &ActiveEventLoop) {
        let Some(d) = &mut self.win.ai_dialog else {
            return;
        };
        match act {
            Act::Cancel => self.cancel_ai_dialog(event_loop),
            Act::Current(p) => self.start_attempt(Attempt::Current(p), event_loop),
            Act::New(p) => self.start_attempt(Attempt::New(p), event_loop),
            Act::EnterKey => *d = AiDialog::new(Stage::Key(None)),
            Act::GetKey => self.open_target_external(OPENCODE_KEYS),
            Act::Field => d.focus = Some(Act::Field),
            Act::AddKey => {
                if let Stage::Key(again) = &d.stage
                    && !d.key.trim().is_empty()
                {
                    let attempt = Attempt::Key(again.clone());
                    self.start_attempt(attempt, event_loop);
                }
            }
            Act::ShowTab => {
                if let Some(pane) = self.ai_login {
                    self.enter_pane_window(pane);
                    self.focus_pane_here(pane);
                }
            }
            Act::OpenPage => self.open_sign_in_page(),
            Act::Retry => match d.attempt.clone() {
                // the key can be corrected first
                Some(Attempt::Key(again)) => {
                    self.ai_limits.cancel();
                    d.stage = Stage::Key(again);
                    d.focus = Some(Act::Field);
                    d.scroll.reveal = true;
                }
                Some(a) => self.start_attempt(a, event_loop),
                None => self.cancel_ai_dialog(event_loop),
            },
        }
    }

    /// The dialog's keys: it takes all of them.
    pub(super) fn ai_dialog_key(&mut self, event: &input::KeyPress, event_loop: &ActiveEventLoop) {
        use winit::keyboard::{Key, NamedKey};
        if event.released {
            return;
        }
        let Some(view) = self.ai_dialog_view() else {
            return;
        };
        let mods = self.win.modifiers;
        let paste = input::app_action(event, mods, &self.keymap) == Some(AppAction::Paste);
        let Some(d) = &mut self.win.ai_dialog else {
            return;
        };
        let typing = d.focus == Some(Act::Field);
        if typing && settings_text::select_all_key(&mut d.key_selected, &mut d.key, event, mods) {
            return;
        }
        match &event.logical_key {
            Key::Named(NamedKey::Escape) => self.cancel_ai_dialog(event_loop),
            Key::Named(NamedKey::Tab) => {
                let acts = view.acts();
                let at = d.focus.and_then(|f| acts.iter().position(|a| *a == f));
                let n = acts.len();
                let next = match (at, mods.shift_key()) {
                    (None, false) => 0,
                    (None, true) => n - 1,
                    (Some(i), false) => (i + 1) % n,
                    (Some(i), true) => (i + n - 1) % n,
                };
                d.focus = Some(acts[next]);
                d.scroll.reveal = true;
            }
            Key::Named(NamedKey::Enter) => {
                let act = d.focus.filter(|f| *f != Act::Field);
                let act = act.or(view.main.filter(|b| b.2).map(|b| b.1));
                if let Some(act) = act.filter(|_| !event.repeat) {
                    self.ai_dialog_act(act, event_loop);
                }
            }
            Key::Named(NamedKey::Backspace) if typing => {
                if input::primary(mods) || mods.alt_key() {
                    d.key.clear();
                } else {
                    crate::state::pop_grapheme(&mut d.key);
                }
            }
            _ if typing && paste => self.paste_from_clipboard(),
            _ if mods.super_key() || mods.control_key() => {}
            Key::Named(NamedKey::Space) if !typing => {
                if let Some(act) = d.focus.filter(|_| !event.repeat) {
                    self.ai_dialog_act(act, event_loop);
                }
            }
            _ if typing => {
                if let Some(t) = &event.text {
                    type_key(d, t);
                }
            }
            _ => {}
        }
    }

    /// A paste while the dialog shows goes into its key, or nowhere. False
    /// when no dialog shows.
    pub(super) fn paste_into_ai_dialog(&mut self, text: &str) -> bool {
        if !self.ai_dialog_shown() {
            return false;
        }
        if let Some(d) = &mut self.win.ai_dialog
            && matches!(d.stage, Stage::Key(_))
        {
            if std::mem::take(&mut d.key_selected) {
                d.key.clear();
            }
            type_key(d, text.trim());
            d.focus = Some(Act::Field);
            d.scroll.reveal = true;
        }
        true
    }

    // ── the sign-in ──

    /// The attempt went a step on: open its tab or page, or end the dialog.
    pub(super) fn follow_sign_in(&mut self, event_loop: &ActiveEventLoop) {
        let waits = |w: &WindowState| matches!(&w.ai_dialog, Some(d) if d.stage == Stage::SignIn);
        if !waits(&self.win) {
            let Some(i) = self.parked.iter().position(|w| waits(w)) else {
                return;
            };
            std::mem::swap(&mut self.win, &mut self.parked[i]);
        }
        let Some(step) = self.ai_limits.sign_in().map(|s| s.step.clone()) else {
            return;
        };
        match step {
            Step::Checking => {}
            Step::Tab(login) => {
                if self.ai_login.is_none() {
                    self.open_login_tab(&login);
                }
            }
            Step::Browser(_) => self.open_sign_in_page(),
            // (its tab stays until the dialog is answered)
            Step::Failed { .. } => self.return_to_accounts(),
            Step::Done(_) => {
                self.return_to_accounts();
                self.win.ai_dialog = None;
                self.ai_limits.cancel();
                self.close_login_tab(event_loop);
            }
        }
    }

    /// The user looks at the sign-in's tab, or just closed it: back to the
    /// page that asked for it.
    fn return_to_accounts(&mut self) {
        let Some(pane) = self.ai_login else { return };
        let there = |t: &TabState| t.pane(pane).is_some();
        let gone = !self.win.tabs.iter().any(there);
        if !self.win.settings.open
            && (gone || self.win.tabs.get(self.win.active).is_some_and(there))
        {
            self.open_ai_accounts();
        }
    }

    /// The sign-in runs in a tab of its own, behind the dialog.
    fn open_login_tab(&mut self, login: &crate::ai_limits::LoginCommand) {
        let before = self.win.tabs.get(self.win.active).map(|t| t.active_pane);
        self.open_tab_running("Sign in to Claude Code", |p| login.line(p.shell_kind()));
        let pane = self.win.tabs.get(self.win.active).map(|t| t.active_pane);
        // the tab in use stays the one behind Settings
        if let Some(i) = before.and_then(|b| self.win.tabs.iter().position(|t| t.pane(b).is_some()))
        {
            self.win.active = i;
        }
        self.win.settings.open = true;
        self.win.settings.tab = true;
        self.ai_login = pane.filter(|p| self.pending_commands.contains_key(p));
        if self.ai_login.is_none() {
            // its shell cannot run the command (said already)
            self.win.ai_dialog = None;
            self.ai_limits.cancel();
        }
    }

    /// The page of the sign-in, in the browser. Its address belongs to one
    /// sign-in: it goes into no log and no message.
    fn open_sign_in_page(&mut self) {
        let Some(Step::Browser(url)) = self.ai_limits.sign_in().map(|s| s.step.clone()) else {
            return;
        };
        if self.headless {
            log::info!("headless: not opening the sign-in page");
        } else if let Err(e) = open_target::open_external(&url) {
            self.toast_error(format!("Could not open the browser: {e}"));
        }
    }

    /// End the sign-in's tab once it is of no use, unless something else ran
    /// in it, or it is the last one of its window (it can be in another one
    /// than the dialog).
    fn close_login_tab(&mut self, event_loop: &ActiveEventLoop) {
        let Some(pane) = self.ai_login.take() else {
            return;
        };
        let here = self.win_id();
        if !self.enter_pane_window(pane) {
            return;
        }
        let idle = self.win.tabs.len() > 1
            && self.win.tabs.iter().any(|t| {
                t.panes.len() == 1
                    && t.pane(pane).is_some_and(|p| {
                        let blocks = p.session.blocks.lock().unwrap();
                        blocks
                            .iter()
                            .filter(|b| !b.command.trim().is_empty())
                            .count()
                            <= 1
                    })
            });
        if idle {
            self.close_pane(pane, event_loop);
            // nothing to open again
            self.win.closed_tabs.pop();
            if let Some(w) = &self.win.window {
                w.request_redraw();
            }
        }
        if let Some(id) = here {
            self.enter_window(id);
        }
    }

    /// `pane` closes: when it is the sign-in's, the reader looks one last
    /// time whether the sign-in was finished.
    pub(super) fn ai_login_closed(&self, pane: PaneId) {
        if self.ai_login == Some(pane) {
            self.ai_limits.tab_closed();
        }
    }

    /// The window being served closes: its sign-in ends with it.
    pub(super) fn ai_window_closes(&mut self) {
        let here = |w: &WindowState, p| w.tabs.iter().any(|t| t.pane(p).is_some());
        if matches!(self.win.ai_dialog.take(), Some(d) if d.stage == Stage::SignIn) {
            self.ai_login = None;
            self.ai_limits.cancel();
        } else if let Some(p) = self.ai_login.filter(|p| here(&self.win, *p)) {
            self.ai_login_closed(p);
        }
    }

    // ── the order of the accounts ──

    pub(super) fn press_account_row(&mut self, i: usize) {
        self.win.settings.focus = Some(ClickTarget::AiAccountRow(i));
        self.win.settings.account_drag = Some(ProfileDrag::press(i, self.win.mouse.1));
    }

    /// The pointer moved while an account's row is held.
    pub(super) fn drag_account_row(&mut self) -> bool {
        let Some(mut d) = self.win.settings.account_drag else {
            return false;
        };
        let rows = self.win.hits.iter().filter_map(|h| match h.target {
            ClickTarget::AiAccountRow(j) => Some((j, h.rect)),
            _ => None,
        });
        let n = self.win.settings.ai_accounts.len();
        let moved = d.follow(self.win.mouse.1, rows, n);
        self.win.settings.account_drag = Some(d);
        moved
    }

    /// The button let go of a held row. False when none was held.
    pub(super) fn release_account_row(&mut self) -> bool {
        let Some(d) = self.win.settings.account_drag.take() else {
            return false;
        };
        if d.live {
            self.move_account(d.from, d.lands());
        }
        true
    }

    /// ⌥↑ / ⌥↓ on a focused account. False when the focus is on none.
    pub(super) fn move_focused_account(&mut self, up: bool) -> bool {
        let (Some(ClickTarget::AiAccountRow(i)) | Some(ClickTarget::AiAccount(i, _))) =
            self.win.settings.focus
        else {
            return false;
        };
        let to = if up { i.checked_sub(1) } else { Some(i + 1) };
        if let Some(to) = to {
            self.move_account(i, to);
        }
        true
    }

    fn move_account(&mut self, from: usize, to: usize) {
        let rows = &self.win.settings.ai_accounts;
        let Some(id) = rows.get(from).map(|r| r.account.id.clone()) else {
            return;
        };
        if to >= rows.len() || to == from {
            return;
        }
        self.ai_limits.move_to(&id, to);
        self.win.settings.focus = Some(match self.win.settings.focus {
            Some(ClickTarget::AiAccount(_, op)) => ClickTarget::AiAccount(to, op),
            _ => ClickTarget::AiAccountRow(to),
        });
        self.each_window(|app| {
            if let Some(w) = &app.win.window {
                w.request_redraw();
            }
        });
    }

    /// The dialog for a screen reader: the key is only its dots.
    pub(super) fn a11y_ai_dialog(&self) -> Option<crate::a11y::Overlay> {
        let view = self.ai_dialog_view()?;
        let focus = self.win.ai_dialog.as_ref()?.focus;
        let main = view.main.map(|b| b.1);
        // in the order that Tab walks them
        let hits = &self.win.ai_dialog_hits.acts;
        let shown = |a: Act| hits.iter().find(|(_, b)| *b == a);
        let controls = (view.acts().into_iter())
            .filter(|a| *a != Act::Field)
            .filter_map(shown)
            .map(|(r, a)| crate::a11y::Control {
                label: view.name(*a),
                role: Role::Button,
                toggled: None,
                selected: focus == Some(*a) || (focus.is_none() && main == Some(*a)),
                rect: Some(*r),
                disabled: false,
            })
            .collect();
        Some(crate::a11y::Overlay::Dialog {
            label: view.title.clone(),
            input: view
                .field
                .map(|(n, _)| (ai_dialog::FIELD.to_string(), "•".repeat(n))),
            status: (!view.text.is_empty()).then(|| view.text.clone()),
            controls,
            rect: Some(self.win.ai_dialog_hits.card),
        })
    }

    /// The page and its dialog (`dump`): of the key only its length.
    pub(super) fn dump_ai_accounts(&self, out: &mut String) {
        use std::fmt::Write as _;
        let view = self.ai_dialog_view().filter(|_| self.ai_dialog_shown());
        let _ = writeln!(
            out,
            "ai_accounts={:?} drag={:?} login_tab={} ai_dialog={:?} text={:?} acts={:?} focus={:?} key_len={}",
            self.ai_limits
                .entries()
                .iter()
                .map(|e| e.account.label())
                .collect::<Vec<_>>(),
            self.win.settings.account_drag,
            self.ai_login.is_some(),
            view.as_ref().map(|v| v.title.as_str()),
            view.as_ref().map_or("", |v| v.text.as_str()),
            view.as_ref().map(View::acts),
            self.win.ai_dialog.as_ref().and_then(|d| d.focus),
            self.win.ai_dialog.as_ref().map_or(0, |d| d.key.len()),
        );
    }
}

/// Typed or pasted text at the end of the key: one line, no blanks around.
fn type_key(d: &mut AiDialog, text: &str) {
    let clean = text.chars().filter(|c| !c.is_control());
    for c in clean {
        if d.key.len() + c.len_utf8() <= MAX_KEY {
            d.key.push(c);
        }
    }
}

/// The question before account `a` goes: its title and text.
pub(super) fn remove_account_text(a: &rift_core::ai_limits::Account) -> (String, String) {
    let what = if a.who.contains('@') {
        a.who.clone()
    } else {
        a.label()
    };
    let after = match a.provider {
        Provider::OpenCode => "Rift stops showing this account and deletes its key.".to_string(),
        p => format!(
            "Rift stops showing this account. {} stays signed in.",
            p.tool()
        ),
    };
    (format!("Remove {what}?"), after)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rift_core::ai_limits::Account;

    #[test]
    fn a_key_is_one_line_and_bounded() {
        let mut d = AiDialog::new(Stage::Key(None));
        type_key(&mut d, "sk-1\n2\t3");
        assert_eq!(d.key, "sk-123");
        type_key(&mut d, &"x".repeat(MAX_KEY * 2));
        assert_eq!(d.key.len(), MAX_KEY);
    }

    #[test]
    fn the_question_names_the_account_and_what_stays() {
        let a = |provider, who: &str| Account {
            id: "a".into(),
            provider,
            who: who.into(),
            home: None,
        };
        let (t, d) = remove_account_text(&a(Provider::Claude, "work@example.com"));
        assert_eq!(t, "Remove work@example.com?");
        assert_eq!(
            d,
            "Rift stops showing this account. Claude Code stays signed in."
        );
        let (t, _) = remove_account_text(&a(Provider::Antigravity, ""));
        assert_eq!(t, "Remove Antigravity?");
        let (t, d) = remove_account_text(&a(Provider::OpenCode, "API key …ab12"));
        assert_eq!(t, "Remove OpenCode API key …ab12?");
        assert!(d.contains("deletes its key"));
    }
}
