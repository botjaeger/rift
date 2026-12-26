//! Instant typing echo in a pane: what is typed into a program on a slow
//! connection shows at once ([`rift_echo`]).

use std::time::{Duration, Instant};

use rift_core::TypingEcho;
use rift_echo::{Echo, Overlay, Row, Show};

use crate::state::PaneState;

/// Programs that carry the keys to another computer: `Automatic` guesses
/// under these only. (mosh is not one: it guesses by itself.)
const REMOTE: &[&str] = &[
    "ssh", "autossh", "sshpass", "slogin", "telnet", "kubectl", "aws", "gcloud",
];

/// How long the answer to "is it a remote program?" holds.
const LOOKUP: Duration = Duration::from_millis(500);

/// A pane's guesses.
#[derive(Debug)]
pub struct Typing {
    echo: Echo,
    /// `None`: the last key was not guessed (the setting, a local program).
    show: Option<Show>,
    /// The session's input count after the last key: more than that is
    /// input that came another way.
    inputs: u64,
    start: Instant,
    /// Whether the program is a remote one, and when that was looked up:
    /// Windows lists every process for it, too slow for each key.
    remote: Option<(Instant, bool)>,
    /// When the picture may change without output.
    due: Option<Instant>,
}

impl Default for Typing {
    fn default() -> Self {
        Typing {
            echo: Echo::default(),
            show: None,
            inputs: 0,
            start: Instant::now(),
            remote: None,
            due: None,
        }
    }
}

/// Whether program `job` only shows another computer's shell.
pub fn is_remote(job: &str) -> bool {
    let name = job.rsplit(['/', '\\']).next().unwrap_or(job);
    let name = name.strip_suffix(".exe").unwrap_or(name);
    REMOTE.contains(&name)
}

impl PaneState {
    /// The key's bytes go to the program right after this.
    pub fn typing_sent(&mut self, bytes: &[u8], setting: TypingEcho) {
        let show = match setting {
            _ if self.session.read_only() => None,
            TypingEcho::Off => None,
            TypingEcho::Always => Some(Show::Always),
            TypingEcho::Automatic => self.runs_remote().then_some(Show::WhenSlow),
        };
        if show.is_none() && self.typing.show.is_none() {
            return;
        }
        let first = self.typing.show != show;
        self.typing.show = show;
        if first {
            self.typing.echo = Echo::default();
        }
        let inputs = self.session.inputs();
        let row = self.typing_row();
        let t = &mut self.typing;
        let now = t.start.elapsed().as_millis() as u64;
        if !first && t.inputs != inputs {
            t.echo.other_input(now);
        }
        t.inputs = inputs + 1;
        if show.is_some() {
            t.echo.typed(bytes, row, now);
        }
    }

    fn runs_remote(&mut self) -> bool {
        if let Some((at, remote)) = self.typing.remote
            && at.elapsed() < LOOKUP
        {
            return remote;
        }
        let job = self.session.foreground_job_name();
        let remote = job.is_some_and(|job| is_remote(&job));
        self.typing.remote = Some((Instant::now(), remote));
        remote
    }

    fn typing_row(&self) -> Option<Row> {
        let term = self.session.term.lock();
        let scrolled = self
            .session
            .scrolled
            .load(std::sync::atomic::Ordering::Acquire);
        Row::of(&term, scrolled)
    }

    /// What this frame draws over the cursor's row. `raw`: the keys go to
    /// the program, not to the command line.
    pub fn typing_overlay(&mut self, raw: bool) -> Option<Overlay> {
        self.typing.due = None;
        let show = self.typing.show?;
        if !raw || self.still.is_some() {
            self.typing.echo.reset();
            return None;
        }
        if self.typing.echo.waiting() == 0 {
            return None;
        }
        let row = self.typing_row();
        let t = &mut self.typing;
        let now = t.start.elapsed().as_millis() as u64;
        t.echo.seen(row.as_ref(), now);
        t.due = t
            .echo
            .due(now)
            .map(|at| t.start + Duration::from_millis(at));
        t.echo.overlay(show, now)
    }

    /// When to repaint for the guesses (true: now).
    pub fn typing_due(&mut self, now: Instant) -> (bool, Option<Instant>) {
        match self.typing.due {
            Some(at) if now >= at => {
                self.typing.due = None;
                (true, None)
            }
            due => (false, due),
        }
    }

    /// For the state dump.
    pub fn typing_dump(&self) -> String {
        let e = &self.typing.echo;
        format!(
            "on={} trusted={} waiting={} delay={:.0} drawn={:?}",
            self.typing.show.is_some(),
            e.trusted(),
            e.waiting(),
            e.delay().unwrap_or(0.0),
            self.typing_drawn,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::is_remote;

    #[test]
    fn automatic_guesses_under_programs_that_reach_another_computer() {
        for job in ["ssh", "/usr/bin/ssh", "ssh.exe", r"C:\x\ssh.exe", "kubectl"] {
            assert!(is_remote(job), "{job}");
        }
        for job in ["", "zsh", "vim", "mosh-client", "sshd-session", "claude"] {
            assert!(!is_remote(job), "{job}");
        }
    }
}
