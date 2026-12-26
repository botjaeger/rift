//! The AI limits (`crate::ai_limits`) in the app: started once, a repaint
//! when the worker tells something, and the popover under the gauge
//! (`views/ai_limits.rs`). Its Settings page is `ai_accounts.rs`.

use super::*;
use crate::a11y::{Control, Overlay};
use crate::ai_limits::{AiLimits, Timing, Tools, Update};
use crate::control::Response;
use crate::views::ai_limits::{self as panel, Press};
use accesskit::Role;
use rift_core::ai_limits::{Display, Texts, warns};

/// The time every text of the limits is written for.
pub(super) fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl App {
    /// The gauge's hover text: the fullest limit, or what needs you.
    pub(super) fn ai_limits_hover(&self) -> String {
        let all = self.ai_limits.entries();
        Texts::new(self.config.ai_limits)
            .hover(all.iter().map(|e| (&e.account, &e.reading)), unix_now())
    }

    /// The gauge's orange dot.
    pub(super) fn ai_limits_warn(&self) -> bool {
        warns(
            self.ai_limits.entries().iter().map(|e| &e.reading),
            unix_now(),
        )
    }

    /// Open the popover and ask the tools again.
    pub(super) fn open_ai_panel(&mut self) {
        self.close_notifications();
        self.win.palette.open = false;
        self.win.context_menu.close();
        self.win.ai_panel.open();
        self.ai_limits.refresh();
        // it shows what the notices were about
        for a in self.attention.iter_mut().filter(|a| a.ai_limits) {
            a.read = true;
            let id = a.id;
            self.win.note_toasts.retain(|(t, _)| *t != id);
        }
    }

    /// A control of the popover: all of them leave it.
    pub(super) fn press_ai_panel(&mut self, press: Press, event_loop: &ActiveEventLoop) {
        self.win.ai_panel.close();
        match press {
            Press::Close => {}
            Press::Manage => self.open_ai_accounts(),
            Press::Add => self.add_ai_account(),
            Press::Again(id) => self.sign_in_again(&id, event_loop),
        }
    }

    /// Popover keys: Esc closes, ↑ ↓ Page Up / Page Down and Home / End
    /// scroll, Tab / ⇧Tab walk its controls and ⏎ or Space presses one. Any
    /// other plain key closes it and goes on to the usual routing (returns
    /// false).
    pub(super) fn handle_ai_panel_key(
        &mut self,
        event: &input::KeyPress,
        event_loop: &ActiveEventLoop,
    ) -> bool {
        use winit::keyboard::{Key, NamedKey};
        let mods = self.win.modifiers;
        let chord = mods.super_key() || mods.control_key() || mods.alt_key();
        let p = &mut self.win.ai_panel;
        let page = (p.view_h - 24.0).max(24.0);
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
            _ if chord => return false,
            Key::Named(NamedKey::Escape) => p.close(),
            Key::Named(NamedKey::ArrowDown) => p.scroll_by(24.0),
            Key::Named(NamedKey::ArrowUp) => p.scroll_by(-24.0),
            Key::Named(NamedKey::PageDown) => p.scroll_by(page),
            Key::Named(NamedKey::PageUp) => p.scroll_by(-page),
            Key::Named(NamedKey::Home) => p.scroll_by(f32::NEG_INFINITY),
            Key::Named(NamedKey::End) => p.scroll_by(f32::INFINITY),
            Key::Named(NamedKey::Tab) => {
                p.move_focus(&panel::presses(self.ai_limits.entries()), mods.shift_key());
            }
            Key::Named(NamedKey::Enter | NamedKey::Space) if p.focus.is_some() => {
                if let Some(press) = p.focus.take() {
                    self.press_ai_panel(press, event_loop);
                }
            }
            Key::Named(NamedKey::Enter) => p.close(),
            _ => {
                p.close();
                return false;
            }
        }
        true
    }

    pub(super) fn a11y_ai_panel(&self) -> Overlay {
        let h = &self.win.ai_panel_hits;
        let all = self.ai_limits.entries();
        let (texts, now) = (Texts::new(self.config.ai_limits), unix_now());
        let focus = self.win.ai_panel.focus.as_ref();
        let accounts = h.accounts.iter().filter_map(|(r, id)| {
            let e = all.iter().find(|e| e.account.id == *id)?;
            Some(Control {
                label: panel::spoken(e, &texts, now),
                role: Role::ListItem,
                toggled: None,
                selected: false,
                rect: Some(*r),
                disabled: false,
            })
        });
        // in the order that Tab walks them
        let order = panel::presses(all);
        let shown = |p: Press| h.presses.iter().find(|(_, q)| *q == p).cloned();
        let presses = order.into_iter().filter_map(shown).map(|(r, p)| Control {
            label: p.label(all),
            role: Role::Button,
            toggled: None,
            selected: focus == Some(&p),
            rect: Some(r),
            disabled: false,
        });
        Overlay::Dialog {
            label: "AI limits".into(),
            input: None,
            status: all.is_empty().then(|| panel::EMPTY_TEXT.to_string()),
            controls: presses.chain(accounts).collect(),
            rect: Some(h.card),
        }
    }

    /// The popover and the gauge (`dump`).
    pub(super) fn dump_ai_limits(&self, out: &mut String) {
        use std::fmt::Write as _;
        let p = &self.win.ai_panel;
        let h = &self.win.ai_panel_hits;
        let _ = writeln!(
            out,
            "ai_limits={} accounts={} card={:?} scroll={:.0}/{:.0} focus={:?} presses={:?} warns={} hover={:?}",
            p.open,
            self.ai_limits.entries().len(),
            h.card,
            p.scroll,
            (p.content_h - p.view_h).max(0.0),
            p.focus,
            h.presses,
            self.ai_limits_warn(),
            self.ai_limits_hover(),
        );
    }

    /// Start reading the accounts' limits. A scripted run keeps its accounts
    /// only in a scratch data directory: it must not ask with the user's.
    pub(super) fn start_ai_limits(&mut self) {
        let scratch = std::env::var_os("XDG_DATA_HOME").is_some_and(|d| !d.is_empty());
        if self.admin_apart || (self.script.is_some() && !scratch) {
            return;
        }
        let (Some(dir), Some(home)) = (rift_core::ai_limits::dir(), rift_core::sys::home_os())
        else {
            return;
        };
        let tools = Tools {
            home: home.into(),
            empty: dir.join("empty"),
            path: None,
            curl: None,
            env: None,
            limits: Default::default(),
        };
        let proxy = self.proxy.clone();
        self.ai_limits = AiLimits::start(dir, tools, Timing::default(), move |u| {
            let _ = proxy.send_event(UserEvent::AiLimits(u));
        });
        self.sync_ai_limits();
    }

    /// How the notices write a time, after a change of the config.
    pub(super) fn sync_ai_limits(&self) {
        self.ai_limits.set_display(self.config.ai_limits);
    }

    /// The worker told something. This runs once for all windows, so a
    /// notice is given once.
    pub(super) fn on_ai_limits(&mut self, update: Update, event_loop: &ActiveEventLoop) {
        let step = matches!(update, Update::Step(..));
        self.ai_limits.apply(update);
        if step {
            self.follow_sign_in(event_loop);
        }
        if let Some(note) = self.ai_limits.take_note() {
            self.toast_error(note);
        }
        // with the switch off they still count as given, and the phones,
        // which have a switch of their own, get them
        let mut due = self.ai_limits.take_notices();
        if !self.config.notify_ai_limit {
            due.clear();
        }
        for n in due {
            let mut a = Attention::new(0, AttentionKind::Notify, n.title, n.body);
            a.ai_limits = true;
            self.raise(a, Some(rift_core::notifications::Event::Attention));
        }
        self.each_window(|app| {
            if let Some(w) = &app.win.window {
                w.request_redraw();
            }
        });
    }
}

/// `remote-ai-limits`: the accounts for the phones.
pub(super) fn remote_limits(on: bool, limits: &AiLimits, display: Display, now: u64) -> Response {
    if !on {
        return Response::error("remote access is off");
    }
    if !limits.known() {
        return Response::error("this window reads no AI limits");
    }
    Response {
        ok: true,
        ai_limits: Some(crate::ai_limits::phone::accounts(
            limits.entries(),
            display,
            now,
        )),
        ..Default::default()
    }
}

/// `remote-ai-alerts`: the notices for the phones, also with this computer's
/// own switch (`notify_ai_limit`) off.
pub(super) fn remote_alerts(on: bool, limits: &AiLimits, since: Option<u64>) -> Response {
    if !on {
        return Response::error("remote access is off");
    }
    let (seq, ai_alerts) = limits.phone_alerts(since);
    Response {
        ok: true,
        pid: Some(std::process::id()),
        ai_alerts_seq: Some(seq),
        ai_alerts,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rift_core::ai_limits::Notice;

    #[test]
    fn a_phone_reads_the_limits_only_while_remote_access_is_on() {
        let mut limits = AiLimits::default();
        let ask = |on, l: &AiLimits| remote_limits(on, l, Display::default(), 1);
        // nothing read yet: no answer, not "no accounts"
        assert!(!ask(true, &limits).ok);
        limits.apply(Update::Entries(Vec::new()));
        assert_eq!(ask(true, &limits).ai_limits, Some(Vec::new()));
        let off = ask(false, &limits);
        assert_eq!(off.error.as_deref(), Some("remote access is off"));
        assert!(off.ai_limits.is_none());
        assert!(!remote_alerts(false, &limits, None).ok);
    }

    #[test]
    fn a_notice_reaches_the_phone_once_by_its_number() {
        let mut limits = AiLimits::default();
        let start = remote_alerts(true, &limits, None).ai_alerts_seq;
        limits.apply(Update::Notices(vec![Notice {
            account: "a".into(),
            title: "Claude: 90% of the 5-hour limit used".into(),
            body: "user@example.com · resets at 11:20".into(),
        }]));
        // what this computer does with it does not count
        limits.take_notices();
        let r = remote_alerts(true, &limits, start);
        assert_eq!(r.ai_alerts.len(), 1);
        assert_eq!(r.ai_alerts[0].title, "Claude: 90% of the 5-hour limit");
        assert_eq!(r.ai_alerts[0].text, "user@example.com · resets at 11:20");
        assert!(
            remote_alerts(true, &limits, r.ai_alerts_seq)
                .ai_alerts
                .is_empty()
        );
        // a gateway that starts after the first read gets it too, a later one not
        let first = remote_alerts(true, &limits, None);
        assert_eq!((first.ai_alerts_seq, first.ai_alerts.len()), (Some(1), 1));
        limits.forget_phone_last();
        assert!(remote_alerts(true, &limits, None).ai_alerts.is_empty());
    }
}
