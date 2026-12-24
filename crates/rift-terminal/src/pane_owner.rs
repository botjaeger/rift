//! Who has a pane's full-screen program: this computer or a paired phone.
//!
//! A program on the alternate screen has one size at a time, so one side
//! owns it: the side that used the pane last. Use is input that reaches the
//! pane (or a phone's `take`), never focus, a glance or time. The shell is
//! nobody's: its size is always the window's.
//!
//! A coding agent on the primary screen counts as such a program from the
//! moment a phone that said its size uses it ([`PaneOwner::set_agent`]), until
//! the agent quits. A phone that looks at the pane through a view of its own
//! (`agent_views`) never owns it: what it types reaches the pane all the same.
//!
//! This module only decides. [`crate::state::PaneState::settle_owner`]
//! applies what it says (size, picture, what phones hear).

use rift_remote::{FIT_LEASE, Hold, TALL_LEASE};
use std::time::Instant;

/// Phones whose sizes a pane remembers; past it the one heard longest ago
/// is forgotten (never the owner).
const MAX_PHONES: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
enum Side {
    #[default]
    Mac,
    /// The device id of a paired phone (empty: a gateway of an earlier
    /// version, which does not say).
    Phone(String),
}

#[derive(Debug, Clone)]
struct Phone {
    id: String,
    /// The size it fits (columns, rows), once it said one.
    fit: Option<(u16, u16)>,
    /// When it was last heard from: a lease of [`FIT_LEASE`].
    at: Instant,
}

/// One pane's owner.
#[derive(Debug, Clone, Default)]
pub struct PaneOwner {
    /// The side that used the pane last. It outlives a program: the next
    /// one belongs to the side whose input started it.
    last: Side,
    phones: Vec<Phone>,
    /// Rows the owning phone holds the program at while the gateway reads
    /// its document, and since when: a lease of [`TALL_LEASE`].
    tall: Option<(u16, Instant)>,
    /// The full-screen program the pane shows
    /// ([`rift_pty::Session::full_screen`]), or the agent on its primary
    /// screen ([`AGENT`]).
    program: Option<u64>,
    /// The agent on the primary screen that a phone used (its block).
    agent: Option<u64>,
    /// The phones that show the pane in a view of their own.
    viewers: Vec<String>,
}

/// Set in the number of a program that is an agent on the primary screen:
/// the numbers of full-screen programs count up from 1.
const AGENT: u64 = 1 << 63;

impl PaneOwner {
    /// The phone that owns the pane's full-screen program (`None`: this
    /// computer does, or there is no such program).
    pub fn phone(&self) -> Option<&str> {
        match &self.last {
            Side::Phone(id) if self.program.is_some() => Some(id),
            _ => None,
        }
    }

    /// The program the pane shows now. One that left gives the pane back.
    pub fn set_program(&mut self, program: Option<u64>) {
        if self.program != program {
            self.program = program;
            self.tall = None;
        }
    }

    /// The agent `block` runs on the primary screen and phone `id` uses it:
    /// from here on it is a program of the pane, when that phone said its
    /// size and has no view.
    pub fn set_agent(&mut self, id: &str, block: u64) {
        let fits = (self.phones.iter()).any(|p| p.id == id && p.fit.is_some());
        if fits && !self.views(id) {
            self.agent = Some(block | AGENT);
        }
    }

    /// The agent that [`Self::set_agent`] named, while `running` (the agent
    /// that runs on the primary screen now) is still that one.
    pub fn agent(&mut self, running: impl FnOnce() -> Option<u64>) -> Option<u64> {
        let agent = self.agent?;
        if running().map(|b| b | AGENT) != Some(agent) {
            self.agent = None;
        }
        self.agent
    }

    /// A phone uses an agent on the primary screen: whether it still runs is
    /// to be looked at.
    pub fn has_agent(&self) -> bool {
        self.agent.is_some()
    }

    /// The phones that show the pane in a view now. One that owned the pane
    /// gives it back. True when they changed.
    pub fn set_viewers(&mut self, viewers: Vec<String>) -> bool {
        if self.viewers == viewers {
            return false;
        }
        self.viewers = viewers;
        if matches!(&self.last, Side::Phone(id) if self.views(id)) {
            self.last = Side::Mac;
            self.tall = None;
        }
        true
    }

    fn views(&self, id: &str) -> bool {
        self.viewers.iter().any(|v| v == id)
    }

    /// Input of phone `id` reached the pane, or it took the pane. With a
    /// view it is only heard from.
    pub fn phone_used(&mut self, id: &str, now: Instant) {
        self.heard(id, now);
        if self.views(id) {
            return;
        }
        let side = Side::Phone(id.to_string());
        if self.last != side {
            self.last = side;
            self.tall = None;
        }
    }

    /// Input at this computer reached the pane. True when that takes a
    /// program back from a phone: the input is spent on it.
    pub fn mac_used(&mut self) -> bool {
        let took = self.phone().is_some();
        self.last = Side::Mac;
        self.tall = None;
        took
    }

    /// What phone `id` holds of the pane. It changes who owns the pane only
    /// when the owner lets go of it.
    pub fn hold(&mut self, id: &str, hold: Hold, now: Instant) {
        match hold {
            Hold::Size(cols, rows) => self.heard(id, now).fit = Some((cols, rows)),
            // of a phone that is not known any more there is nothing to keep
            Hold::Keep => {
                if let Some(p) = self.phones.iter_mut().find(|p| p.id == id) {
                    p.at = now;
                }
            }
            Hold::Release => self.drop_phones(|p| p.id == id),
        }
    }

    /// Hold the program at `rows` rows for phone `id` (`None`: no longer).
    /// False when that phone does not own a program here.
    pub fn hold_tall(&mut self, id: &str, rows: Option<u16>, now: Instant) -> bool {
        // an agent on the primary screen has no document to read
        if self.phone() != Some(id) || self.program.is_some_and(|p| p & AGENT != 0) {
            return rows.is_none();
        }
        self.tall = rows.map(|r| (r, now));
        true
    }

    /// Forget every phone: remote access is off.
    pub fn clear(&mut self) {
        self.drop_phones(|_| true);
    }

    /// End the leases that ran out. True when one did.
    pub fn expire(&mut self, now: Instant) -> bool {
        let (phones, tall) = (self.phones.len(), self.tall);
        self.drop_phones(|p| now.duration_since(p.at) >= FIT_LEASE);
        self.tall = self
            .tall
            .filter(|(_, at)| now.duration_since(*at) < TALL_LEASE);
        self.phones.len() != phones || self.tall != tall
    }

    /// When the next lease ends.
    pub fn due(&self) -> Option<Instant> {
        let phones = self.phones.iter().map(|p| p.at + FIT_LEASE);
        phones.chain(self.tall.map(|(_, at)| at + TALL_LEASE)).min()
    }

    /// The program's size: the owning phone's (`own` until it said one),
    /// else the window's `own`.
    pub fn size(&self, own: (usize, usize)) -> (usize, usize) {
        let Some(id) = self.phone() else { return own };
        let fit = self.phones.iter().find(|p| p.id == id).and_then(|p| p.fit);
        let (cols, rows) = fit.map_or(own, |(c, r)| (c.into(), r.into()));
        (cols, self.tall.map_or(rows, |(t, _)| rows.max(t.into())))
    }

    /// One line for `dump`.
    pub fn describe(&self) -> String {
        match self.phone() {
            Some(id) => format!("phone {id}"),
            None if self.program.is_some() => "computer".into(),
            None => "none".into(),
        }
    }

    fn heard(&mut self, id: &str, now: Instant) -> &mut Phone {
        if let Some(i) = self.phones.iter().position(|p| p.id == id) {
            self.phones[i].at = now;
            return &mut self.phones[i];
        }
        if self.phones.len() >= MAX_PHONES {
            let oldest = (0..self.phones.len())
                .filter(|&i| self.last != Side::Phone(self.phones[i].id.clone()))
                .min_by_key(|&i| self.phones[i].at);
            self.phones.remove(oldest.unwrap_or(0));
        }
        self.phones.push(Phone {
            id: id.to_string(),
            fit: None,
            at: now,
        });
        self.phones.last_mut().unwrap()
    }

    /// Forget the phones `gone` names. A pane one of them used last is the
    /// computer's again.
    fn drop_phones(&mut self, gone: impl Fn(&Phone) -> bool) {
        let last = |p: &Phone| self.last == Side::Phone(p.id.clone());
        if self.phones.iter().any(|p| gone(p) && last(p)) {
            self.last = Side::Mac;
            self.tall = None;
        }
        self.phones.retain(|p| !gone(p));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const OWN: (usize, usize) = (120, 40);
    const FIT: (usize, usize) = (48, 30);

    /// A program that phone `a` (of [`FIT`]) follows; nobody used it.
    fn pane(now: Instant) -> PaneOwner {
        let mut o = PaneOwner::default();
        o.set_program(Some(1));
        o.hold("a", Hold::Size(48, 30), now);
        o
    }

    #[test]
    fn following_a_pane_is_no_use_and_a_phones_input_or_take_is() {
        let now = Instant::now();
        let mut o = pane(now);
        assert_eq!((o.phone(), o.size(OWN)), (None, OWN));
        o.phone_used("a", now);
        assert_eq!((o.phone(), o.size(OWN)), (Some("a"), FIT));
        // the phone turns: its new size at once
        o.hold("a", Hold::Size(90, 20), now);
        assert_eq!(o.size(OWN), (90, 20));
        // larger than the window too: the pane has the phone's size
        o.hold("a", Hold::Size(200, 60), now);
        assert_eq!(o.size(OWN), (200, 60));
    }

    #[test]
    fn the_mac_takes_it_back_by_use_and_that_input_is_spent() {
        let now = Instant::now();
        let mut o = pane(now);
        assert!(!o.mac_used(), "it was the Mac's: the input goes on");
        o.phone_used("a", now);
        assert!(o.mac_used());
        assert_eq!((o.phone(), o.size(OWN)), (None, OWN));
        assert!(!o.mac_used(), "the next one reaches the program");
        // the phone still holds its size, and has it again with its next input
        o.phone_used("a", now);
        assert_eq!(o.size(OWN), FIT);
    }

    #[test]
    fn time_alone_changes_nothing_while_the_phone_is_heard() {
        let mut now = Instant::now();
        let mut o = pane(now);
        o.phone_used("a", now);
        for _ in 0..1000 {
            now += Duration::from_secs(10);
            o.hold("a", Hold::Keep, now);
            assert!(!o.expire(now));
        }
        assert_eq!(o.phone(), Some("a"));
        // and the Mac's stays the Mac's
        o.mac_used();
        for _ in 0..1000 {
            now += Duration::from_secs(10);
            o.hold("a", Hold::Keep, now);
            o.expire(now);
        }
        assert_eq!(o.phone(), None);
    }

    #[test]
    fn a_phone_that_lets_go_or_is_not_heard_gives_the_pane_back() {
        let now = Instant::now();
        let mut o = pane(now);
        o.phone_used("a", now);
        o.hold("a", Hold::Release, now);
        assert_eq!((o.phone(), o.due()), (None, None));

        let mut o = pane(now);
        o.phone_used("a", now);
        assert_eq!(o.due(), Some(now + FIT_LEASE));
        let just_before = now + FIT_LEASE - Duration::from_millis(1);
        assert!(!o.expire(just_before));
        assert_eq!(o.phone(), Some("a"));
        assert!(o.expire(now + FIT_LEASE));
        assert_eq!((o.phone(), o.size(OWN)), (None, OWN));
        // what a gone phone renews late brings nothing back
        o.hold("a", Hold::Keep, now + FIT_LEASE);
        assert_eq!((o.phone(), o.due()), (None, None));

        let mut o = pane(now);
        o.phone_used("a", now);
        o.clear();
        assert_eq!(o.phone(), None);
    }

    #[test]
    fn a_program_belongs_to_the_side_whose_input_started_it() {
        let now = Instant::now();
        let mut o = PaneOwner::default();
        o.set_program(Some(1));
        assert_eq!(o.phone(), None, "nobody: the Mac");
        o.set_program(None);
        // the shell is nobody's, whoever types
        o.hold("a", Hold::Size(48, 30), now);
        o.phone_used("a", now);
        assert_eq!((o.phone(), o.size(OWN)), (None, OWN));
        o.set_program(Some(3));
        assert_eq!((o.phone(), o.size(OWN)), (Some("a"), FIT));
        // leaving the alternate screen gives the size back at once
        o.set_program(None);
        assert_eq!((o.phone(), o.size(OWN)), (None, OWN));
        // the Mac types the next command
        assert!(!o.mac_used());
        o.set_program(Some(5));
        assert_eq!(o.phone(), None);
        // a phone that started one and left before it came up
        o.set_program(None);
        o.phone_used("a", now);
        o.hold("a", Hold::Release, now);
        o.set_program(Some(7));
        assert_eq!(o.phone(), None);
    }

    #[test]
    fn the_last_phone_used_owns_it() {
        let now = Instant::now();
        let mut o = pane(now);
        o.hold("b", Hold::Size(60, 25), now);
        o.phone_used("a", now);
        o.phone_used("b", now);
        assert_eq!((o.phone(), o.size(OWN)), (Some("b"), (60, 25)));
        // the one that does not own it leaves: nothing changes
        o.hold("a", Hold::Release, now);
        assert_eq!(o.phone(), Some("b"));
        // the owner leaves: the Mac, not the other phone
        o.hold("a", Hold::Size(48, 30), now);
        o.hold("b", Hold::Release, now);
        assert_eq!((o.phone(), o.size(OWN)), (None, OWN));
    }

    #[test]
    fn only_the_owning_phone_holds_the_program_tall() {
        let now = Instant::now();
        let mut o = pane(now);
        assert!(!o.hold_tall("a", Some(1000), now), "the Mac's");
        assert_eq!(o.size(OWN), OWN);
        o.phone_used("a", now);
        assert!(o.hold_tall("a", Some(1000), now));
        assert_eq!(o.size(OWN), (48, 1000));
        assert!(!o.hold_tall("b", Some(1000), now));
        // a release that comes late is no error and changes nothing
        assert!(o.hold_tall("b", None, now));
        assert_eq!(o.size(OWN), (48, 1000));
        // its own lease ends without the phone's
        assert!(o.expire(now + TALL_LEASE));
        assert_eq!((o.phone(), o.size(OWN)), (Some("a"), FIT));
        // every change of owner ends it
        o.hold_tall("a", Some(1000), now);
        o.phone_used("b", now);
        o.phone_used("a", now);
        assert_eq!(o.size(OWN), FIT);
        o.hold_tall("a", Some(1000), now);
        o.mac_used();
        o.phone_used("a", now);
        assert_eq!(o.size(OWN), FIT);
        o.hold_tall("a", Some(1000), now);
        o.set_program(None);
        o.set_program(Some(3));
        assert_eq!(o.size(OWN), FIT);
    }

    #[test]
    fn the_phones_remembered_are_bounded_and_the_owner_stays() {
        let now = Instant::now();
        let mut o = pane(now);
        o.phone_used("a", now);
        for i in 0..100 {
            let at = now + Duration::from_millis(i);
            o.hold(&format!("p{i}"), Hold::Size(50, 20), at);
        }
        assert_eq!(o.phones.len(), MAX_PHONES);
        assert_eq!(o.size(OWN), FIT);
    }

    /// The Mac and two phones use, let go of and renew the pane in the same
    /// moment, each from its own thread, 20 rounds: whatever order it came
    /// in, one side owns it, the last that used it and still holds it, and
    /// exactly the inputs that took it back were spent.
    #[test]
    fn three_actors_at_once_leave_one_owner_the_last_that_used_it() {
        use std::sync::{Arc, Barrier, Mutex};
        #[derive(Debug, Clone, PartialEq)]
        enum Did {
            Mac(bool),
            Used(&'static str),
            Left(&'static str),
        }
        for round in 0..20u64 {
            let now = Instant::now();
            let mut o = pane(now);
            o.hold("b", Hold::Size(60, 25), now);
            let shared = Arc::new(Mutex::new((o, Vec::<Did>::new())));
            let gate = Arc::new(Barrier::new(3));
            let threads: Vec<_> = ["mac", "a", "b"]
                .into_iter()
                .enumerate()
                .map(|(n, who)| {
                    let (shared, gate) = (shared.clone(), gate.clone());
                    std::thread::spawn(move || {
                        gate.wait();
                        for step in 0..50u64 {
                            let mut s = shared.lock().unwrap();
                            let (o, log) = &mut *s;
                            let pick = (round * 7 + step * 3 + n as u64) % 5;
                            if who == "mac" {
                                let took = o.mac_used();
                                log.push(Did::Mac(took));
                            } else if pick == 0 {
                                o.hold(who, Hold::Release, now);
                                log.push(Did::Left(who));
                            } else if pick == 1 {
                                o.hold(who, Hold::Size(70, 20), now);
                            } else {
                                o.phone_used(who, now);
                                log.push(Did::Used(who));
                            }
                            drop(s);
                            std::thread::yield_now();
                        }
                    })
                })
                .collect();
            for t in threads {
                t.join().unwrap();
            }
            let s = shared.lock().unwrap();
            // the same story told by the log alone
            let mut owner = None;
            for did in &s.1 {
                match did {
                    Did::Mac(took) => {
                        assert_eq!(*took, owner.is_some(), "round {round}");
                        owner = None;
                    }
                    Did::Used(who) => owner = Some(*who),
                    Did::Left(who) if owner == Some(*who) => owner = None,
                    Did::Left(_) => {}
                }
            }
            assert_eq!(s.0.phone(), owner, "round {round}");
            assert_eq!(
                s.0.phone().is_some(),
                s.0.size(OWN) != OWN || {
                    // an owner that said no size since it came back has the window's
                    owner.is_some_and(|w| s.0.phones.iter().any(|p| p.id == w && p.fit.is_none()))
                }
            );
        }
    }

    /// An agent in block 7 on the primary screen; phone `a` said its size.
    fn agent(now: Instant) -> PaneOwner {
        let mut o = PaneOwner::default();
        o.hold("a", Hold::Size(48, 30), now);
        o
    }

    fn settle(o: &mut PaneOwner, running: Option<u64>) {
        let program = o.agent(|| running);
        o.set_program(program);
    }

    #[test]
    fn an_agent_on_the_primary_screen_is_a_program_once_a_phone_with_a_size_uses_it() {
        let now = Instant::now();
        let mut o = agent(now);
        settle(&mut o, Some(7));
        assert_eq!((o.describe().as_str(), o.size(OWN)), ("none", OWN));
        // a phone that did not say its size changes nothing
        o.set_agent("b", 7);
        o.phone_used("b", now);
        settle(&mut o, Some(7));
        assert_eq!((o.phone(), o.size(OWN)), (None, OWN));
        o.set_agent("a", 7);
        o.phone_used("a", now);
        settle(&mut o, Some(7));
        assert_eq!((o.phone(), o.size(OWN)), (Some("a"), FIT));
        assert!(!o.hold_tall("a", Some(500), now), "it has no document");
        assert!(o.mac_used());
        assert_eq!((o.describe().as_str(), o.size(OWN)), ("computer", OWN));
        // it quit: the shell is nobody's, though the phone used the pane last
        o.phone_used("a", now);
        settle(&mut o, None);
        assert_eq!((o.phone(), o.size(OWN)), (None, OWN));
        // and the next agent is one only when a phone uses that one
        settle(&mut o, Some(8));
        assert_eq!((o.phone(), o.size(OWN)), (None, OWN));
    }

    #[test]
    fn a_phone_with_a_view_never_owns_the_pane() {
        let now = Instant::now();
        let mut o = pane(now);
        o.phone_used("a", now);
        o.hold("b", Hold::Size(60, 20), now);
        assert!(o.set_viewers(vec!["a".into()]));
        assert_eq!((o.phone(), o.size(OWN)), (None, OWN), "it gives it back");
        o.set_agent("a", 7);
        o.phone_used("a", now);
        assert_eq!(o.agent(|| Some(7)), None);
        assert_eq!(o.phone(), None);
        // another phone without one does
        o.phone_used("b", now);
        assert_eq!(o.phone(), Some("b"));
        o.phone_used("a", now);
        assert_eq!(o.phone(), Some("b"), "and keeps it");
        // the view closed: the normal rule
        assert!(o.set_viewers(Vec::new()));
        assert!(!o.set_viewers(Vec::new()));
        assert_eq!(o.phone(), Some("b"));
        o.phone_used("a", now);
        assert_eq!((o.phone(), o.size(OWN)), (Some("a"), FIT));
    }
}
