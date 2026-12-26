//! The AI limits of the user's accounts: one worker thread asks the tools
//! (`worker.rs`, `tools.rs`), and [`AiLimits`] is what the window's surfaces
//! show and press. No call here waits for a tool. What the numbers mean and
//! every text is in `rift_core::ai_limits`.
//!
//! A surface draws [`AiLimits::entries`] with `rift_core::ai_limits::Texts`,
//! and its dialog from [`AiLimits::sign_in`].

pub mod phone;
pub mod tools;
mod worker;

#[cfg(all(test, unix))]
mod tests;

use crate::cli_agent::Numbered;
use rift_core::ai_limits::{Account, Display, Notice, Provider, Reading};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
pub use tools::{LoginCommand, Tools};
pub use worker::Timing;
use worker::{Cmd, Worker};

/// One account and its last answer.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub account: Account,
    pub reading: Reading,
}

impl Entry {
    /// The sentence of an account without a fresh answer, or without any yet.
    pub fn sentence(&self) -> Option<String> {
        match self.reading.problem {
            Some(p) => Some(p.text(self.account.provider)),
            None if self.reading.windows.is_empty() => Some("No limits yet.".into()),
            None => None,
        }
    }
}

/// How an account is added.
pub enum Way {
    /// The sign-in the tool has (Claude Code, Codex, Antigravity).
    Current,
    /// A sign-in of its own, beside the tool's (Claude Code, Codex).
    New,
    /// An API key (OpenCode).
    Key(String),
}

/// Where adding an account, or signing in again, stands.
#[derive(Clone, PartialEq)]
pub enum Step {
    /// A tool is asked; nothing to press but Cancel.
    Checking,
    /// Open a tab that runs this; the sign-in is noticed by itself. When the
    /// tab closes: [`AiLimits::tab_closed`].
    Tab(LoginCommand),
    /// Open this page in the browser; the sign-in is noticed by itself.
    Browser(String),
    Failed {
        title: String,
        text: String,
    },
    /// Account `.0` is in the list. Close the dialog.
    Done(String),
}

impl std::fmt::Debug for Step {
    /// (the page's address belongs to one sign-in: it stays out of a log)
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Step::Checking => "Checking",
            Step::Tab(_) => "Tab",
            Step::Browser(_) => "Browser",
            Step::Failed { .. } => "Failed",
            Step::Done(_) => "Done",
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SignIn {
    pub provider: Provider,
    pub step: Step,
}

/// What the worker tells the window (`UserEvent::AiLimits`).
#[derive(Debug)]
pub enum Update {
    Entries(Vec<Entry>),
    /// The step of the attempt `.0`.
    Step(u64, SignIn),
    /// A sentence to show: a list that could not be saved or read.
    Note(String),
    Notices(Vec<Notice>),
}

/// A gateway that starts this soon after a notice still tells the phones.
const PHONE_JUST: std::time::Duration = std::time::Duration::from_secs(60);

/// The accounts as the worker told them last, and the way to change them.
/// The default one has no accounts and does nothing.
#[derive(Default)]
pub struct AiLimits {
    tx: Option<Sender<Cmd>>,
    entries: Vec<Entry>,
    /// The worker told which accounts there are.
    known: bool,
    sign_in: Option<SignIn>,
    note: Option<String>,
    notices: Vec<Notice>,
    /// The same notices for the phones, whatever this computer shows.
    phone: Numbered<rift_remote::AiLimitAlert>,
    /// When the ones of the last [`PHONE_JUST`] came, and the number before
    /// each: every account is told on its own.
    phone_last: VecDeque<(std::time::Instant, u64)>,
    display: Arc<Mutex<Display>>,
    /// The number of the attempt: a late step of an older one is dropped, and
    /// the worker adds no account for it.
    attempt: Arc<AtomicU64>,
}

impl AiLimits {
    /// Start the worker on the accounts in `dir`. It ends with this value.
    /// `report` hands each [`Update`] to [`AiLimits::apply`] on the window's
    /// thread.
    pub fn start(
        dir: PathBuf,
        tools: Tools,
        timing: Timing,
        report: impl Fn(Update) + Send + 'static,
    ) -> AiLimits {
        let (tx, rx) = std::sync::mpsc::channel();
        let display = Arc::new(Mutex::new(Display::default()));
        let attempt = Arc::new(AtomicU64::new(0));
        let shared = (display.clone(), attempt.clone());
        let worker = Worker::new(dir, tools, timing, shared, Box::new(report));
        let spawned = std::thread::Builder::new()
            .name("ai-limits".into())
            .spawn(move || worker.run(rx));
        if let Err(e) = spawned {
            log::warn!("ai limits thread: {e}");
            return AiLimits::default();
        }
        AiLimits {
            tx: Some(tx),
            display,
            attempt,
            ..AiLimits::default()
        }
    }

    fn send(&self, cmd: Cmd) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(cmd);
        }
    }

    /// Take in what the worker told. Repaint after it.
    pub fn apply(&mut self, update: Update) {
        match update {
            Update::Entries(e) => {
                self.entries = e;
                self.known = true;
            }
            Update::Step(attempt, s) if attempt == self.now() && self.sign_in.is_some() => {
                self.sign_in = Some(s);
            }
            Update::Step(..) => {}
            Update::Note(n) => self.note = Some(n),
            Update::Notices(n) => {
                let before = self.phone.since(None).0;
                n.iter().for_each(|n| self.phone.push(phone::alert(n)));
                self.phone_last.retain(|(at, _)| at.elapsed() < PHONE_JUST);
                self.phone_last
                    .push_back((std::time::Instant::now(), before));
                self.notices.extend(n);
            }
        }
    }

    /// How the notices write a time (`[ai_limits]`): at the start and after
    /// each change.
    pub fn set_display(&self, display: Display) {
        *self.display.lock().unwrap_or_else(|e| e.into_inner()) = display;
    }

    /// Whether [`AiLimits::entries`] is what there is: not before the worker
    /// read its files, and never without a worker.
    pub fn known(&self) -> bool {
        self.known
    }

    /// The notices for the phones after number `since`. `None` is a gateway's
    /// first look: it gets the ones that just came, because the first read at
    /// the start of Rift can end before the gateway runs, and a limit is told
    /// only once.
    pub fn phone_alerts(&self, since: Option<u64>) -> (u64, Vec<rift_remote::AiLimitAlert>) {
        let mut last = self.phone_last.iter();
        let just = last.find(|(at, _)| at.elapsed() < PHONE_JUST);
        self.phone.since(since.or(just.map(|(_, before)| *before)))
    }

    #[cfg(test)]
    pub fn forget_phone_last(&mut self) {
        self.phone_last.clear();
    }

    /// The accounts in the user's order.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The dialog to show, if any.
    pub fn sign_in(&self) -> Option<&SignIn> {
        self.sign_in.as_ref()
    }

    /// A sentence to show once.
    pub fn take_note(&mut self) -> Option<String> {
        self.note.take()
    }

    /// The notices that became due since the last call. They count as given,
    /// also when `notify_ai_limit` is off and this computer shows none.
    pub fn take_notices(&mut self) -> Vec<Notice> {
        std::mem::take(&mut self.notices)
    }

    /// Ask again now (the panel opened). A tool that was asked a moment ago
    /// is not asked again.
    pub fn refresh(&self) {
        self.send(Cmd::Read);
    }

    fn now(&self) -> u64 {
        self.attempt.load(Ordering::Acquire)
    }

    fn begin(&mut self, provider: Provider) -> u64 {
        self.attempt.fetch_add(1, Ordering::AcqRel);
        self.sign_in = self.tx.is_some().then_some(SignIn {
            provider,
            step: Step::Checking,
        });
        self.now()
    }

    /// Add an account. An attempt under way ends first.
    pub fn add(&mut self, provider: Provider, way: Way) {
        let attempt = self.begin(provider);
        self.send(Cmd::Add(attempt, provider, way));
    }

    /// Sign in again to account `id`; OpenCode needs its new `key`.
    pub fn sign_in_again(&mut self, id: &str, key: Option<String>) {
        let Some(e) = self.entries.iter().find(|e| e.account.id == id) else {
            return;
        };
        let provider = e.account.provider;
        let attempt = self.begin(provider);
        self.send(Cmd::Again(attempt, provider, id.to_string(), key));
    }

    /// Close the dialog: ends an attempt under way, and is also what closes
    /// one that failed or is done.
    pub fn cancel(&mut self) {
        self.attempt.fetch_add(1, Ordering::AcqRel);
        if self.sign_in.take().is_some() {
            self.send(Cmd::Cancel);
        }
    }

    /// The tab of [`Step::Tab`] closed. A sign-in that was finished in it
    /// still counts.
    pub fn tab_closed(&self) {
        self.send(Cmd::TabClosed);
    }

    /// Remove account `id`. The sign-in the tool has of its own stays.
    pub fn remove(&mut self, id: &str) {
        // gone at once; the worker removes it, after the read under way
        self.entries.retain(|e| e.account.id != id);
        self.send(Cmd::Remove(id.to_string()));
    }

    /// Move account `id` to place `to`.
    pub fn move_to(&mut self, id: &str, to: usize) {
        // shown at once; the worker keeps it
        if let Some(i) = self.entries.iter().position(|e| e.account.id == id) {
            let e = self.entries.remove(i);
            self.entries.insert(to.min(self.entries.len()), e);
            self.send(Cmd::Move(id.to_string(), to));
        }
    }
}
