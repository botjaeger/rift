//! The one thread that asks the tools, keeps the files and follows a sign-in.
//! It asks for one account at a time and looks for a press in between, so a
//! tool that hangs holds the others up for its own time limit only.

use super::tools::{Codex, Tools};
use super::{Entry, SignIn, Step, Update, Way};
use rift_core::ai_limits::{
    self, Account, Accounts, Display, Problem, Provider, Reading, Texts, Told, Who, Window,
};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy)]
pub struct Timing {
    /// Between two rounds.
    pub every: Duration,
    /// A tool asked this short ago is not asked again on request.
    pub fresh: Duration,
    /// Between two looks at a Claude Code sign-in under way.
    pub look: Duration,
    /// How long a sign-in may take the user.
    pub sign_in: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Timing {
            every: Duration::from_secs(5 * 60),
            fresh: Duration::from_secs(30),
            look: Duration::from_secs(5),
            sign_in: Duration::from_secs(10 * 60),
        }
    }
}

/// Between two looks at a sign-in in the browser: costs nothing.
const BROWSER_LOOK: Duration = Duration::from_millis(200);

/// What belongs to no account and did not change for this long is left over:
/// a sign-in of another Rift is over by then.
const LEFT_OVER: Duration = Duration::from_secs(60 * 60);

const NOT_FINISHED: &str = "The sign-in was not finished.";
const TAB_CLOSED: &str = "The tab was closed before the sign-in was finished.";
const GONE: &str = "This account is no longer in the list.";

pub enum Cmd {
    Read,
    Add(u64, Provider, Way),
    Again(u64, Provider, String, Option<String>),
    Cancel,
    TabClosed,
    Remove(String),
    Move(String, usize),
}

/// The account an attempt is for.
struct Target {
    id: String,
    home: Option<PathBuf>,
    /// It is in the list already and signs in again.
    again: bool,
}

enum Wait {
    /// For a sign-in in a tab.
    Tab,
    Browser(Codex),
}

struct Pending {
    provider: Provider,
    target: Target,
    wait: Wait,
    next: Instant,
    until: Instant,
}

pub struct Worker {
    dir: PathBuf,
    tools: Tools,
    timing: Timing,
    display: Arc<Mutex<Display>>,
    report: Box<dyn Fn(Update) + Send>,
    accounts: Accounts,
    readings: HashMap<String, Reading>,
    asked: HashMap<String, Instant>,
    queue: VecDeque<String>,
    next: Instant,
    /// When to look for what an ended Rift left; `None`: it was done.
    tidy: Option<Instant>,
    attempt: u64,
    /// The attempt the window is at: another one than `attempt` is over.
    wanted: Arc<AtomicU64>,
    pending: Option<Pending>,
}

type Failure = String;
type Limits = Result<Vec<Window>, Problem>;

impl Worker {
    pub fn new(
        dir: PathBuf,
        tools: Tools,
        timing: Timing,
        (display, wanted): (Arc<Mutex<Display>>, Arc<AtomicU64>),
        report: Box<dyn Fn(Update) + Send>,
    ) -> Worker {
        Worker {
            dir,
            tools,
            timing,
            display,
            report,
            accounts: Accounts::default(),
            readings: HashMap::new(),
            asked: HashMap::new(),
            queue: VecDeque::new(),
            // (the first round waits for the shell's PATH, which asks for it;
            // this is for a shell that never tells)
            next: Instant::now() + timing.fresh,
            tidy: Some(Instant::now() + timing.fresh),
            attempt: 0,
            wanted,
            pending: None,
        }
    }

    pub fn run(mut self, rx: Receiver<Cmd>) {
        self.load();
        loop {
            let now = Instant::now();
            let wait = if !self.queue.is_empty() {
                Some(Duration::ZERO)
            } else {
                let look = self.pending.as_ref().map(|p| p.next.min(p.until));
                let round = (!self.accounts.list().is_empty()).then_some(self.next);
                let tidy = self.tidy.filter(|_| self.pending.is_none());
                let all = look.into_iter().chain(round).chain(tidy);
                all.min().map(|t| t.saturating_duration_since(now))
            };
            let cmd = match wait {
                Some(t) => rx.recv_timeout(t),
                None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match cmd {
                Ok(c) => {
                    self.obey(c);
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) => {}
            }
            self.look();
            if Instant::now() >= self.next {
                self.enqueue(false);
            }
            if let Some(id) = self.queue.pop_front() {
                self.read(&id);
            } else if self.pending.is_none() && self.tidy.is_some_and(|t| Instant::now() >= t) {
                self.tidy = None;
                self.tidy_up();
            }
        }
    }

    /// The accounts and what is known of them, before any tool is asked.
    fn load(&mut self) {
        let (accounts, damaged) = Accounts::load(&self.dir);
        self.accounts = accounts;
        for a in self.accounts.list() {
            let r = ai_limits::load_reading(&self.dir, &a.id);
            self.readings.insert(a.id.clone(), r);
        }
        if damaged {
            let bad = "The list of AI accounts was damaged. Add your accounts again.";
            (self.report)(Update::Note(bad.into()));
        }
        self.tell();
    }

    /// Take in what another Rift on the same accounts changed: a list saved
    /// from an older state would drop it.
    fn sync(&mut self) {
        // (a folder that is gone says nothing about the accounts)
        if !Accounts::kept(&self.dir) {
            return;
        }
        let (now, damaged) = Accounts::load(&self.dir);
        if damaged {
            // (moved beside; the next start would find no list)
            if let Err(e) = self.accounts.save(&self.dir) {
                log::warn!("ai limits: {e}");
            }
            return;
        }
        if now == self.accounts {
            return;
        }
        for a in now.list() {
            if self.accounts.get(&a.id) != Some(a) {
                let r = ai_limits::load_reading(&self.dir, &a.id);
                self.readings.insert(a.id.clone(), r);
            }
        }
        self.accounts = now;
        self.tell();
    }

    /// The account's notices start anew.
    fn forget_told(&self, id: &str) {
        if let Err(e) = Told::change(&self.dir, |t| t.forget(id)) {
            log::warn!("ai limits: {e}");
        }
    }

    fn tell(&self) {
        let entries = (self.accounts.list().iter())
            .map(|a| Entry {
                account: a.clone(),
                reading: self.readings.get(&a.id).cloned().unwrap_or_default(),
            })
            .collect();
        (self.report)(Update::Entries(entries));
    }

    fn step(&self, provider: Provider, step: Step) {
        (self.report)(Update::Step(self.attempt, SignIn { provider, step }));
    }

    /// Change the list and save it, one Rift at a time and from what is on
    /// disk now: a tool or a sign-in was waited for since the last look. The
    /// list stays as it was when it cannot be saved, or `change` says why not.
    fn change<T>(
        &mut self,
        change: impl FnOnce(&mut Accounts) -> Result<T, Failure>,
    ) -> Result<T, Failure> {
        let cannot = |e| format!("Rift cannot save the accounts: {e}.");
        let _lock = Accounts::lock(&self.dir).map_err(cannot)?;
        self.sync();
        let mut list = self.accounts.clone();
        let out = change(&mut list)?;
        if list != self.accounts {
            list.save(&self.dir).map_err(cannot)?;
            self.accounts = list;
        }
        Ok(out)
    }

    /// Account `id` is signed in as `who` now; the numbers and the notices of
    /// the one before are not its.
    fn set_who(&mut self, id: &str, who: &str) -> Result<(), Failure> {
        let changed = self.change(|l| match l.get(id) {
            Some(_) => Ok(l.set_who(id, who)),
            None => Err(GONE.into()),
        })?;
        if changed {
            self.readings.remove(id);
            self.forget_told(id);
        }
        Ok(())
    }

    /// The user closed the dialog of the attempt under way, or began another.
    fn cancelled(&self) -> bool {
        self.wanted.load(Ordering::Acquire) != self.attempt
    }

    /// Every account is due; on `request` only those not asked just now.
    fn enqueue(&mut self, request: bool) {
        self.sync();
        for a in self.accounts.list() {
            let fresh = (self.asked.get(&a.id)).is_some_and(|t| t.elapsed() < self.timing.fresh);
            if !(request && fresh) && !self.queue.contains(&a.id) {
                self.queue.push_back(a.id.clone());
            }
        }
        self.next = Instant::now() + self.timing.every;
    }

    fn obey(&mut self, cmd: Cmd) {
        self.sync();
        match cmd {
            Cmd::Read => self.enqueue(true),
            Cmd::Add(attempt, provider, way) => {
                self.abandon();
                self.attempt = attempt;
                let sign_in = matches!(way, Way::New);
                if let Err(text) = self.add(provider, way) {
                    self.fail(provider, sign_in, text);
                }
            }
            Cmd::Again(attempt, provider, id, key) => {
                self.abandon();
                self.attempt = attempt;
                let Some(a) = self.accounts.get(&id).cloned() else {
                    // (another Rift removed it)
                    return self.fail(provider, true, GONE.into());
                };
                if let Err(text) = self.again(&a, key) {
                    self.fail(a.provider, true, text);
                }
            }
            Cmd::Cancel => self.abandon(),
            Cmd::TabClosed => {
                if (self.pending.as_ref()).is_some_and(|p| matches!(p.wait, Wait::Tab)) {
                    self.look_at_tab(Some(TAB_CLOSED));
                }
            }
            Cmd::Remove(id) => {
                if let Err(text) = self.remove(&id) {
                    (self.report)(Update::Note(text));
                }
                self.tell();
            }
            Cmd::Move(id, to) => {
                let moved = self.change(|l| {
                    l.move_to(&id, to);
                    Ok(())
                });
                if let Err(text) = moved {
                    (self.report)(Update::Note(text));
                }
                self.tell();
            }
        }
    }

    // ── reading ──

    fn read(&mut self, id: &str) {
        let Some(a) = self.accounts.get(id).cloned() else {
            return;
        };
        self.asked.insert(a.id.clone(), Instant::now());
        let now = rift_core::update::now();
        let home = a.home.as_deref();
        let (who, limits) = match a.provider {
            Provider::Claude | Provider::ChatGpt => match self.tools.account(a.provider, home) {
                Ok((Who::Email(e), limits)) => (Some(e), limits),
                Ok((_, limits)) => (None, limits),
                Err(p) => (None, Err(p)),
            },
            Provider::OpenCode => (
                None,
                match std::fs::read_to_string(key_path(&self.dir, id)) {
                    Ok(key) => self.tools.opencode(key.trim()),
                    Err(_) => Err(Problem::SignIn),
                },
            ),
            Provider::Antigravity => (None, self.tools.antigravity()),
        };
        // another Rift removed it meanwhile: nothing of it is written
        self.sync();
        let Some(known) = self.accounts.get(id) else {
            return;
        };
        // the tool is signed in to another account now
        if let Some(who) = who.filter(|w| *w != known.who)
            && let Err(e) = self.set_who(id, &who)
        {
            log::warn!("ai limits: {e}");
            // (shown all the same: the numbers are the new one's)
            self.accounts.set_who(id, &who);
            self.readings.remove(id);
        }
        self.put_reading(&a, limits, now);
        self.notices(id, now);
        self.tell();
    }

    fn put_reading(&mut self, a: &Account, limits: Limits, now: u64) {
        let r = self.readings.entry(a.id.clone()).or_default();
        let before = r.clone();
        match limits {
            Ok(windows) => {
                *r = Reading {
                    at: now,
                    windows,
                    problem: None,
                };
            }
            Err(p) => {
                if matches!(p, Problem::SignIn | Problem::NoPlan) {
                    r.windows.clear();
                }
                r.problem = Some(p);
            }
        }
        if *r != before
            && let Err(e) = ai_limits::save_reading(&self.dir, &a.id, r)
        {
            log::warn!("ai limits: {e}");
        }
    }

    fn notices(&mut self, id: &str, now: u64) {
        let texts = Texts::new(*self.display.lock().unwrap_or_else(|e| e.into_inner()));
        let (Some(a), Some(r)) = (self.accounts.get(id), self.readings.get(id)) else {
            return;
        };
        let due = Told::change(&self.dir, |t| t.due(a, r, texts, now)).unwrap_or_else(|e| {
            log::warn!("ai limits: {e}");
            Vec::new()
        });
        if !due.is_empty() {
            (self.report)(Update::Notices(due));
        }
    }

    // ── adding ──

    fn fail(&mut self, provider: Provider, sign_in: bool, text: String) {
        let name = provider.name();
        let title = match sign_in {
            true => format!("Could not sign in to {name}"),
            false => format!("Could not add {name}"),
        };
        self.step(provider, Step::Failed { title, text });
    }

    /// Account `id` is in the list: show its limits.
    fn done(&mut self, id: String, limits: Limits) {
        let Some(a) = self.accounts.get(&id).cloned() else {
            return;
        };
        let now = rift_core::update::now();
        self.asked.insert(id.clone(), Instant::now());
        self.put_reading(&a, limits, now);
        self.notices(&id, now);
        self.tell();
        self.step(a.provider, Step::Done(id));
    }

    fn insert(&mut self, account: Account) -> Result<(), Failure> {
        if self.cancelled() {
            // (nobody sees this step)
            return Err("Cancelled.".into());
        }
        self.change(|l| l.add(account))
    }

    fn wait(&mut self, provider: Provider, target: Target, wait: Wait) {
        let now = Instant::now();
        self.pending = Some(Pending {
            provider,
            target,
            wait,
            next: now,
            until: now + self.timing.sign_in,
        });
    }

    fn add(&mut self, provider: Provider, way: Way) -> Result<(), Failure> {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64);
        let id = self.accounts.new_id(provider, seed);
        let account = |who: String| Account {
            id: id.clone(),
            provider,
            who,
            home: None,
        };
        let refused = |who: &str| {
            self.accounts
                .refuses(provider, who, None)
                .map_or(Ok(()), Err)
        };
        let says = |p: Problem| match p {
            Problem::NoAnswer => format!("{} did not answer. Try again.", provider.tool()),
            p => p.text(provider),
        };
        match (provider, way) {
            (Provider::Claude | Provider::ChatGpt, Way::Current) => {
                let (who, limits) = self.tools.account(provider, None).map_err(says)?;
                self.insert(account(signed_in(provider, who)?))?;
                self.done(id, limits);
            }
            (Provider::Claude | Provider::ChatGpt, _) => {
                if !self.tools.installed(provider) {
                    return Err(says(Problem::Missing));
                }
                let home = ai_limits::home_dir(&self.dir, &id);
                ai_limits::private_dir(&self.dir)
                    .and_then(|()| ai_limits::private_dir(&home))
                    .map_err(|e| format!("Rift cannot make a folder for it: {e}."))?;
                let target = Target {
                    id: id.clone(),
                    home: Some(home.clone()),
                    again: false,
                };
                return self.start_sign_in(provider, target).inspect_err(|_| {
                    self.drop_home(provider, &id, Some(&home));
                });
            }
            (Provider::Antigravity, _) => {
                refused("")?;
                let limits = match self.tools.antigravity() {
                    Err(Problem::SignIn) => {
                        return Err("Antigravity is signed out. Run agy in a terminal to sign \
                                    in, then try again."
                            .into());
                    }
                    Err(p @ (Problem::Missing | Problem::TooOld | Problem::NoAnswer)) => {
                        return Err(says(p));
                    }
                    limits => limits,
                };
                self.insert(account(String::new()))?;
                self.done(id, limits);
            }
            (Provider::OpenCode, way) => {
                let key = match way {
                    Way::Key(k) => k,
                    _ => String::new(),
                };
                let (key, windows) = self.check_key(&key, None)?;
                self.save_key(&id, &key)?;
                self.insert(account(key_name(&key))).inspect_err(|_| {
                    let _ = std::fs::remove_file(key_path(&self.dir, &id));
                })?;
                self.done(id, Ok(windows));
            }
        }
        Ok(())
    }

    /// `key`, trimmed, when OpenCode takes it; `but`: the account it is for.
    fn check_key(&self, key: &str, but: Option<&str>) -> Result<(String, Vec<Window>), Failure> {
        let key = key.trim();
        if key.is_empty() {
            return Err("Enter the API key.".into());
        }
        if key.len() > 512 || !key.bytes().all(|b| b.is_ascii_graphic()) {
            return Err("This is not an API key.".into());
        }
        let same = self
            .accounts
            .refuses(Provider::OpenCode, &key_name(key), but);
        if let Some(why) = same {
            return Err(why);
        }
        match self.tools.opencode(key) {
            Ok(w) => Ok((key.to_string(), w)),
            Err(Problem::SignIn) => Err("OpenCode did not accept the key.".into()),
            Err(Problem::NoPlan) => Err("This key has no OpenCode Go plan.".into()),
            Err(_) => Err("OpenCode did not answer. Check the connection, then try again.".into()),
        }
    }

    fn save_key(&self, id: &str, key: &str) -> Result<(), Failure> {
        ai_limits::write_private(&key_path(&self.dir, id), key.as_bytes())
            .map_err(|e| format!("Rift cannot save the key: {e}."))
    }

    fn start_sign_in(&mut self, provider: Provider, target: Target) -> Result<(), Failure> {
        let home = target.home.as_deref();
        let says = |p: Problem| p.text(provider);
        if provider == Provider::Claude {
            let login = self.tools.claude_login(home).map_err(says)?;
            self.wait(provider, target, Wait::Tab);
            self.step(provider, Step::Tab(login));
        } else {
            let mut codex = Codex::start(&self.tools, home).map_err(says)?;
            let page = codex.login()?;
            self.wait(provider, target, Wait::Browser(codex));
            self.step(provider, Step::Browser(page));
        }
        Ok(())
    }

    fn again(&mut self, a: &Account, key: Option<String>) -> Result<(), Failure> {
        match a.provider {
            Provider::Claude | Provider::ChatGpt => {
                let target = Target {
                    id: a.id.clone(),
                    home: a.home.clone(),
                    again: true,
                };
                self.start_sign_in(a.provider, target)
            }
            Provider::OpenCode => {
                let (key, windows) = self.check_key(&key.unwrap_or_default(), Some(&a.id))?;
                if self.cancelled() {
                    return Ok(());
                }
                self.save_key(&a.id, &key)?;
                self.set_who(&a.id, &key_name(&key))?;
                self.done(a.id.clone(), Ok(windows));
                Ok(())
            }
            Provider::Antigravity => match self.tools.antigravity() {
                Ok(windows) => {
                    self.done(a.id.clone(), Ok(windows));
                    Ok(())
                }
                Err(Problem::SignIn) => {
                    Err("Run agy in a terminal to sign in, then try again.".into())
                }
                Err(p) => Err(p.text(a.provider)),
            },
        }
    }

    // ── a sign-in under way ──

    fn look(&mut self) {
        let now = Instant::now();
        let Some(p) = &mut self.pending else { return };
        // (the end of its time is one more look: it can be finished since
        // the last one)
        let last = (now >= p.until).then_some(NOT_FINISHED);
        if now < p.next && last.is_none() {
            return;
        }
        match &mut p.wait {
            Wait::Tab => self.look_at_tab(last),
            Wait::Browser(codex) => {
                p.next = now + BROWSER_LOOK;
                let Some(ok) = codex.login_over() else {
                    if let Some(why) = last {
                        self.finish(Err(why.into()));
                    }
                    return;
                };
                let answer = match ok {
                    true => codex.account().ok(),
                    false => None,
                };
                let answer = match answer {
                    Some((Who::Email(e), limits)) => Ok((e, limits)),
                    _ => Err("Codex did not finish the sign-in. Try again.".into()),
                };
                self.finish(answer);
            }
        }
    }

    /// `last`: what to say when nobody is signed in, and it ends.
    fn look_at_tab(&mut self, last: Option<&str>) {
        let Some(p) = &mut self.pending else { return };
        let provider = p.provider;
        let answer = self.tools.account(provider, p.target.home.as_deref());
        p.next = Instant::now() + self.timing.look;
        match answer {
            Ok((Who::Email(e), limits)) => self.finish(Ok((e, limits))),
            // it will never tell
            Err(p @ (Problem::Missing | Problem::TooOld)) => self.finish(Err(p.text(provider))),
            _ => {
                if let Some(why) = last {
                    self.finish(Err(why.into()));
                }
            }
        }
    }

    /// The sign-in under way is over: with an address, or with why not.
    fn finish(&mut self, answer: Result<(String, Limits), Failure>) {
        let Some(p) = self.pending.take() else { return };
        let (provider, target) = (p.provider, p.target);
        // (codex ends first: it still has the folder open)
        drop(p.wait);
        let kept = answer.and_then(|(who, limits)| {
            self.keep(provider, &target, who)?;
            Ok(limits)
        });
        match kept {
            Ok(limits) => self.done(target.id, limits),
            Err(text) => {
                if !target.again {
                    self.drop_home(provider, &target.id, target.home.as_deref());
                }
                self.fail(provider, true, text);
            }
        }
    }

    fn keep(&mut self, provider: Provider, target: &Target, who: String) -> Result<(), Failure> {
        if target.again {
            self.sync();
            if let Some(why) = self.accounts.refuses(provider, &who, Some(&target.id)) {
                return Err(why);
            }
            return self.set_who(&target.id, &who);
        }
        self.insert(Account {
            id: target.id.clone(),
            provider,
            who,
            home: target.home.clone(),
        })
    }

    /// End the attempt under way, if any, without a word.
    fn abandon(&mut self) {
        let Some(p) = self.pending.take() else { return };
        let (provider, target) = (p.provider, p.target);
        drop(p.wait);
        if !target.again {
            self.drop_home(provider, &target.id, target.home.as_deref());
        }
    }

    // ── removing ──

    fn remove(&mut self, id: &str) -> Result<(), Failure> {
        let Some(a) = self.accounts.get(id).cloned() else {
            return Ok(());
        };
        if self.pending.as_ref().is_some_and(|p| p.target.id == id) {
            self.abandon();
        }
        self.change(|l| {
            l.remove(id);
            Ok(())
        })?;
        self.readings.remove(id);
        self.asked.remove(id);
        self.queue.retain(|q| q != id);
        // (the sign-out can take its time: the list does not wait for it)
        self.tell();
        let _ = std::fs::remove_file(key_path(&self.dir, id));
        ai_limits::remove_reading(&self.dir, id);
        self.forget_told(id);
        self.drop_home(a.provider, id, a.home.as_deref());
        Ok(())
    }

    /// Remove what a Rift that ended in the middle of a sign-in or a removal
    /// left: sign-in folders, keys and readings that belong to no account.
    fn tidy_up(&mut self) {
        self.sync();
        // a damaged list may be repaired by hand: its accounts need them
        if Accounts::damaged(&self.dir) {
            return;
        }
        let left = |dir: &Path| -> Vec<(String, PathBuf)> {
            let all = std::fs::read_dir(dir).into_iter().flatten().flatten();
            let old = all.filter(|f| {
                let at = f.metadata().and_then(|m| m.modified());
                at.is_ok_and(|t| t.elapsed().is_ok_and(|e| e > LEFT_OVER))
            });
            old.filter_map(|f| Some((f.file_name().into_string().ok()?, f.path())))
                .collect()
        };
        let nobodys = |id: &str| ai_limits::valid_id(id) && !self.accounts.names(id);
        for (id, home) in left(&self.dir.join("homes")) {
            if let Some(provider) = Provider::of_id(&id).filter(|_| nobodys(&id)) {
                self.drop_home(provider, &id, Some(&home));
            }
        }
        for (name, path) in left(&self.dir) {
            let id = ["key-", "reading-"]
                .iter()
                .find_map(|p| name.strip_prefix(p));
            // (`.json`, or the end of a file that was being written)
            let id = id.and_then(|n| n.split('.').next());
            if id.is_some_and(nobodys) {
                let _ = std::fs::remove_file(path);
            }
        }
    }

    /// Remove the folder Rift made for account `id` and its sign-in. One the
    /// user worked in stays: their conversations are in it.
    fn drop_home(&self, provider: Provider, id: &str, home: Option<&Path>) {
        let Some(home) = home else { return };
        let made_here = ai_limits::valid_id(id) && home == ai_limits::home_dir(&self.dir, id);
        let worked_in = ["projects", "sessions"].iter().any(|d| {
            std::fs::read_dir(home.join(d)).is_ok_and(|mut entries| entries.next().is_some())
        });
        if !made_here || worked_in || !home.is_dir() {
            return;
        }
        // (an empty folder has no sign-in to end)
        if std::fs::read_dir(home).is_ok_and(|mut e| e.next().is_some()) {
            self.tools.sign_out(provider, home);
        }
        if let Err(e) = std::fs::remove_dir_all(home) {
            log::warn!("ai limits: a sign-in folder stays: {e}");
        }
    }
}

fn key_path(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("key-{id}"))
}

/// How a key is told apart: by its last four characters.
fn key_name(key: &str) -> String {
    let end: String = key
        .chars()
        .skip(key.chars().count().saturating_sub(4))
        .collect();
    format!("API key …{end}")
}

/// The address of a sign-in that has limits, or why not.
fn signed_in(provider: Provider, who: Who) -> Result<String, Failure> {
    let tool = provider.tool();
    match who {
        Who::Email(e) => Ok(e),
        Who::ApiKey => Err(format!(
            "{tool} uses an API key here, which has no plan limits."
        )),
        Who::Nobody => Err(format!("{tool} is not signed in. Choose Sign in… instead.")),
    }
}
