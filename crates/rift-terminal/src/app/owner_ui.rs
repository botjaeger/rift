//! Who has a pane's full-screen program (`pane_owner`), as input arrives:
//! the one gate for this computer's ([`App::mac_used`]) and the one for the
//! phones' ([`App::phone_used`]).

use super::*;

/// A wheel gesture that took a program back goes on this long after its
/// last event (a trackpad's momentum sends one every frame).
const WHEEL_REST: Duration = Duration::from_millis(250);

/// How often an agent a phone has on the primary screen is looked at.
const AGENT_POLL: Duration = Duration::from_millis(500);

/// The rest of an input that was spent on a take-back.
#[derive(Debug, Default)]
pub(super) struct Spent {
    /// The key held down since (`input::key_identity`).
    key: Option<String>,
    /// The pane the wheel took back, and its last event.
    wheel: Option<(PaneId, Instant)>,
}

impl App {
    /// Phone `device` used `pane`: its input is about to reach the program
    /// there, or it asked for the pane. Every phone input comes through
    /// here, so whether a use makes the phone the owner is decided in this
    /// one place, for this phone and this pane. The program has its new size
    /// when this returns; true when that changed.
    pub(super) fn phone_used(&mut self, pane: PaneId, device: &str) -> bool {
        let Some(p) = self
            .find_tab_of_pane(pane)
            .and_then(|(_, t)| t.pane_mut(pane))
        else {
            return false;
        };
        let before = p.session.size();
        p.phone_uses_agent(device);
        p.owner.phone_used(device, Instant::now());
        p.settle_owner();
        let resized = p.session.size() != before;
        self.repaint();
        resized
    }

    /// Input at this computer goes to `pane`. True when it takes the pane's
    /// program back from a phone: then it is spent, not passed on.
    pub(super) fn mac_used(&mut self, pane: PaneId) -> bool {
        let took = self
            .find_tab_of_pane(pane)
            .and_then(|(_, t)| t.pane_mut(pane))
            .is_some_and(|p| p.mac_used());
        if took {
            self.repaint();
        }
        took
    }

    /// [`Self::mac_used`] by a key: the repeats of one that took the program
    /// back are spent too, until it is pressed anew.
    pub(super) fn mac_key_used(&mut self, pane: PaneId, event: &input::KeyPress) -> bool {
        use winit::keyboard::{Key, NamedKey};
        // held on the way to a chord: no use by itself
        if matches!(
            event.logical_key,
            Key::Named(
                NamedKey::Shift
                    | NamedKey::Control
                    | NamedKey::Alt
                    | NamedKey::Super
                    | NamedKey::Meta
            )
        ) {
            return false;
        }
        let key = input::key_identity(event);
        if event.repeat && self.win.spent.key.as_ref() == Some(&key) {
            return true;
        }
        self.win.spent.key = None;
        let took = self.mac_used(pane);
        if took {
            self.win.spent.key = Some(key);
        }
        took
    }

    /// [`Self::mac_used`] by a button pressed over a pane, which takes the
    /// keyboard too. The controls over a pane a phone has (its title bar's
    /// buttons) stay what they are.
    pub(super) fn mac_press_used(&mut self) -> bool {
        let Some(pane) = self.pane_under_mouse().filter(|id| *id != VIEWER_PANE) else {
            return false;
        };
        let (mx, my) = self.win.mouse;
        let control = (self.win.hits.iter())
            .find(|h| h.contains(mx, my))
            .is_some_and(|h| !matches!(h.target, ClickTarget::PaneFocus(_)));
        let on_phone = (self.win.tabs.get(self.win.active))
            .and_then(|t| t.pane(pane))
            .is_some_and(|p| p.on_phone());
        if on_phone && control {
            return false;
        }
        let took = self.mac_used(pane);
        if took {
            self.focus_pane_here(pane);
        }
        took
    }

    /// [`Self::mac_used`] by the wheel: what follows without a rest is the
    /// same gesture. It scrolls the active pane from beside the panes too,
    /// but that is no use of a program a phone has.
    pub(super) fn mac_wheel_spent(&mut self) -> bool {
        let active = self.win.tabs.get(self.win.active);
        let Some(pane) = self
            .pane_under_mouse()
            .or_else(|| active.map(|t| t.active_pane))
        else {
            return false;
        };
        let on_phone = active
            .and_then(|t| t.pane(pane))
            .is_some_and(|p| p.on_phone());
        if on_phone && self.pane_under_mouse().is_none() {
            return true;
        }
        let now = Instant::now();
        let same = self
            .win
            .spent
            .wheel
            .is_some_and(|(p, at)| p == pane && now.duration_since(at) < WHEEL_REST);
        let spent = self.mac_used(pane) || same;
        self.win.spent.wheel = spent.then_some((pane, now));
        spent
    }

    /// `pane` entered or left the alternate screen.
    pub(super) fn settle_pane_owner(&mut self, pane: PaneId) {
        if let Some(p) = self
            .find_tab_of_pane(pane)
            .and_then(|(_, t)| t.pane_mut(pane))
        {
            p.settle_owner();
        }
        self.repaint();
    }

    /// End the phones' leases that ran out in this window; when the next
    /// one does.
    pub(super) fn tick_owners(&mut self, now: Instant) -> Option<Instant> {
        let (mut due, mut changed) = (None, false);
        for p in self.win.tabs.iter_mut().flat_map(|t| &mut t.panes) {
            let agent = p.owner.has_agent();
            let quit = agent
                && p.owner
                    .agent(|| crate::state::agent_block(&p.session))
                    .is_none();
            if p.owner.expire(now) || quit {
                p.settle_owner();
                changed = true;
            }
            due = earliest(due, p.owner.due());
            // an agent on the primary screen leaves no mark when it quits
            if p.owner.has_agent() {
                due = earliest(due, Some(now + AGENT_POLL));
            }
        }
        if changed {
            self.repaint();
        }
        due
    }

    /// Remote access went off: no phone holds a pane of this window.
    pub(super) fn drop_phones(&mut self) {
        for p in self.win.tabs.iter_mut().flat_map(|t| &mut t.panes) {
            p.owner.clear();
            p.boot.drop_command();
            p.settle_owner();
        }
        self.repaint();
    }

    fn repaint(&self) {
        if let Some(w) = &self.win.window {
            w.request_redraw();
        }
    }
}
