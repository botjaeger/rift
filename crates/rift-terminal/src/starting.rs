//! Whether a pane's shell has come to its first prompt, for paired phones
//! (`rift_remote::protocol::PaneStart`), and a phone's command that waits
//! for it.
//!
//! The evidence is the shell integration's prompt mark (OSC 133;A). Before
//! the first one the shell is starting: for as long as it shows no readable
//! text, and for [`MARK_WAIT`] after that text. A program without Rift's
//! integration (sh, a remote shell) never sends the mark, so it is starting
//! only for [`PLAIN_GRACE`] after its text, and at most [`MARK_WAIT`] in all.
//! After that Rift says nothing about it.

use std::time::{Duration, Instant};

use rift_core::BlockState;
use rift_pty::Session;
use rift_remote::protocol::{PaneFailed, PaneStart, StartState};

const MARK_WAIT: Duration = Duration::from_secs(10);
const PLAIN_GRACE: Duration = Duration::from_millis(1500);

/// How long phones are told of a shell that did not start.
const FAILED_KEPT: Duration = Duration::from_secs(600);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Starting,
    Ready,
    /// Rift cannot see this shell's prompt.
    Unknown,
}

/// A phone's command for the first prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Queued {
    /// The phone's registry id and its name.
    pub phone: String,
    pub device: String,
    pub command: String,
}

/// One shell's start.
#[derive(Debug)]
pub struct Boot {
    since: Instant,
    /// The first output came.
    bytes: Option<Instant>,
    /// The last look that found no readable text.
    blank: Option<Instant>,
    /// Readable text was there first.
    text: Option<Instant>,
    /// The first prompt mark came. It stays: `clear` empties the blocks.
    prompted: bool,
    pub stage: Stage,
    /// Private: it leaves only through [`Self::take_due`].
    queued: Option<Queued>,
}

impl Default for Boot {
    fn default() -> Self {
        Boot {
            since: Instant::now(),
            bytes: None,
            blank: None,
            text: None,
            prompted: false,
            stage: Stage::Starting,
            queued: None,
        }
    }
}

/// What a pane's blocks say of its first prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Marks {
    None,
    Prompted,
    /// A reattached shell whose marks are no longer kept.
    Lost,
}

fn marks(session: &Session) -> Marks {
    let blocks = session.blocks.lock().unwrap();
    match blocks.last() {
        // (a transcript's blocks are from an earlier shell)
        Some(b) if !b.restored => Marks::Prompted,
        Some(_) => Marks::None,
        None if blocks.is_fresh() => Marks::None,
        None => Marks::Lost,
    }
}

impl Boot {
    /// The shell printed something (per PTY read, until the first prompt).
    pub fn output(&mut self, session: &Session) {
        if !self.prompted {
            self.bytes.get_or_insert_with(Instant::now);
            self.prompted = marks(session) == Marks::Prompted;
        }
    }

    /// Look at the shell again; a queued command is dropped when its prompt
    /// will not be seen.
    pub fn look(&mut self, session: &Session, program: &str) -> Stage {
        let marks = if self.prompted {
            Marks::Prompted
        } else {
            marks(session)
        };
        self.stage = if marks == Marks::None && session.full_screen().is_some() {
            Stage::Unknown
        } else {
            let text = self.text.is_some()
                || (marks == Marks::None
                    && crate::app::screen_has_text(session, first_row(session)));
            self.at(marks, text, integrated(program), Instant::now())
        };
        if self.stage == Stage::Unknown {
            self.queued = None;
        }
        self.stage
    }

    /// Keep a phone's command for the first prompt. False when the shell is
    /// not starting, or one waits already.
    pub fn queue(&mut self, session: &Session, program: &str, command: Queued) -> bool {
        let free = self.queued.is_none() && self.look(session, program) == Stage::Starting;
        if free {
            self.queued = Some(command);
        }
        free
    }

    /// The command that waited, once, when the prompt is there. The shell may
    /// have taken minutes: `may_operate` says whether the phone still may, and
    /// a command of one that may not is dropped.
    pub fn take_due(
        &mut self,
        session: &Session,
        may_operate: impl FnOnce(&str) -> bool,
    ) -> Option<Queued> {
        if self.queued.is_none() || !at_prompt(session) {
            return None;
        }
        let command = self.queued.take()?;
        (!session.read_only() && may_operate(&command.phone)).then_some(command)
    }

    /// Remote access went off: nothing of a phone runs any more.
    pub fn drop_command(&mut self) {
        self.queued = None;
    }

    pub fn starting(&self) -> bool {
        self.stage == Stage::Starting
    }

    /// Nothing more to find out: the first prompt came, and no command waits.
    pub fn settled(&self) -> bool {
        self.stage == Stage::Ready && self.queued.is_none()
    }

    fn at(&mut self, marks: Marks, text: bool, integrated: bool, now: Instant) -> Stage {
        match marks {
            Marks::Prompted => {
                self.prompted = true;
                return Stage::Ready;
            }
            Marks::Lost => return Stage::Unknown,
            Marks::None => {}
        }
        if !text {
            self.blank = Some(now);
        } else if self.text.is_none() {
            // no look saw it come: not before the last blank look, nor
            // before the first output
            self.text = Some(self.blank.max(self.bytes).unwrap_or(now));
        }
        let until = match (self.text, integrated) {
            (Some(at), true) => at + MARK_WAIT,
            (Some(at), false) => at + PLAIN_GRACE,
            (None, true) => return Stage::Starting,
            (None, false) => self.since + MARK_WAIT,
        };
        if now < until {
            Stage::Starting
        } else {
            Stage::Unknown
        }
    }

    /// What phones hear, as of the last [`Self::look`].
    pub fn wire(&self, program: &str) -> Option<PaneStart> {
        let starting = match self.stage {
            Stage::Unknown => return None,
            Stage::Starting => true,
            Stage::Ready => false,
        };
        Some(PaneStart {
            shell: name(program),
            state: if starting {
                StartState::Starting
            } else {
                StartState::Ready
            },
            seconds: starting.then(|| self.since.elapsed().as_secs()),
            queued: self.queued.as_ref().map(|q| q.command.clone()),
        })
    }

    /// The report on a shell that ended (`exit`) before its first prompt;
    /// `None` when it had started, or Rift cannot tell.
    pub fn failed(
        &mut self,
        session: &Session,
        program: &str,
        exit: Option<i32>,
    ) -> Option<PaneFailed> {
        let queued = self.queued.clone().map(|q| q.command);
        // a program that is no shell and ended well did its work
        if self.look(session, program) != Stage::Starting
            || (exit == Some(0) && !integrated(program))
        {
            return None;
        }
        let mut lines: Vec<String> = session
            .screen_rows()
            .into_iter()
            .skip(first_row(session))
            .map(|l| l.trim_end().to_string())
            .filter(|l| !l.is_empty())
            .collect();
        lines.drain(..lines.len().saturating_sub(rift_remote::MAX_FAILED_LINES));
        Some(PaneFailed {
            pane: session.id,
            shell: name(program),
            exit,
            lines,
            queued,
        })
    }
}

/// The screen's first row below a restored transcript.
fn first_row(session: &Session) -> usize {
    let blocks = session.blocks.lock().unwrap();
    let end = (blocks.last().filter(|b| b.restored))
        .and_then(|b| b.end)
        .unwrap_or(0);
    let scrolled = session.scrolled.load(std::sync::atomic::Ordering::Acquire);
    end.saturating_sub(scrolled) as usize
}

/// `program` is a shell Rift's integration marks the prompts of.
fn integrated(program: &str) -> bool {
    let name = rift_core::profiles::basename(program).to_ascii_lowercase();
    matches!(name.as_str(), "zsh" | "bash" | "fish")
        || (cfg!(windows) && matches!(name.as_str(), "pwsh" | "powershell" | "cmd"))
}

fn name(program: &str) -> String {
    rift_core::profiles::basename(program)
        .chars()
        .filter(|&c| rift_remote::registry::shown_char(c))
        .take(40)
        .collect()
}

/// The pane is at a prompt that takes a command.
pub fn at_prompt(session: &Session) -> bool {
    let job = session.has_foreground_job();
    let alt = session.full_screen().is_some();
    let blocks = session.blocks.lock().unwrap();
    let last: Option<&BlockState> = blocks.last().map(|b| &b.state);
    crate::remote::route(alt, last, blocks.submit_pending(), job) == crate::remote::Route::Editor
}

/// The shells that did not start, for [`FAILED_KEPT`].
#[derive(Debug, Default)]
pub struct Failures(Vec<(Instant, PaneFailed)>);

impl Failures {
    /// `pane`'s shell was started again.
    pub fn forget(&mut self, pane: u64) {
        self.0.retain(|(_, f)| f.pane != pane);
    }

    pub fn add(&mut self, failed: PaneFailed) {
        self.0.push((Instant::now(), failed));
        let extra = self.0.len().saturating_sub(rift_remote::MAX_FAILED);
        self.0.drain(..extra);
    }

    pub fn list(&self) -> Vec<PaneFailed> {
        (self.0.iter())
            .filter(|(at, _)| at.elapsed() < FAILED_KEPT)
            .map(|(_, f)| f.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: Duration = Duration::from_secs(1);

    fn stages(boot: &mut Boot, integrated: bool, looks: &[(u32, bool)]) -> Vec<Stage> {
        let t0 = boot.since;
        (looks.iter())
            .map(|&(s, text)| boot.at(Marks::None, text, integrated, t0 + S * s))
            .collect()
    }

    #[test]
    fn a_silent_shell_with_integration_starts_for_as_long_as_it_takes() {
        use Stage::*;
        let mut b = Boot::default();
        assert_eq!(
            stages(&mut b, true, &[(0, false), (9, false), (300, false)]),
            [Starting; 3]
        );
        let now = b.since + S * 301;
        assert_eq!(b.at(Marks::Prompted, true, true, now), Ready);
        // `clear` empties the blocks: the shell has started all the same
        assert!(b.prompted);
    }

    #[test]
    fn text_without_a_prompt_mark_ends_the_start() {
        use Stage::*;
        let mut b = Boot::default();
        assert_eq!(
            stages(
                &mut b,
                true,
                &[(1, false), (2, true), (10, true), (11, true)]
            ),
            [Starting, Starting, Starting, Unknown],
            "10 s from the last look without text"
        );
        let mut sh = Boot::default();
        assert_eq!(
            stages(&mut sh, false, &[(1, false), (2, true), (3, true)]),
            [Starting, Starting, Unknown]
        );
        let mut silent = Boot::default();
        assert_eq!(
            stages(&mut silent, false, &[(9, false), (10, false)]),
            [Starting, Unknown]
        );
    }

    #[test]
    fn a_shell_nobody_looked_at_is_not_starting_when_a_phone_comes_late() {
        let mut b = Boot::default();
        b.bytes = Some(b.since);
        let now = b.since + S * 60;
        assert_eq!(b.at(Marks::None, true, false, now), Stage::Unknown);
    }

    #[test]
    fn a_reattached_shell_without_its_marks_is_not_called_ready() {
        let mut b = Boot::default();
        let now = b.since + S;
        assert_eq!(b.at(Marks::Lost, true, true, now), Stage::Unknown);
        assert_eq!(b.at(Marks::Prompted, true, true, now), Stage::Ready);
    }

    #[test]
    fn only_shells_with_the_integration_are_waited_for() {
        assert!(integrated("/bin/zsh") && integrated("/opt/homebrew/bin/fish"));
        assert!(!integrated("/bin/sh") && !integrated("/bin/dash") && !integrated("/usr/bin/ssh"));
        assert_eq!(name("/bin/zsh"), "zsh");
    }

    #[cfg(unix)]
    fn run(program: &str, script: &str) -> Session {
        spawn(program, script, None)
    }

    #[cfg(unix)]
    fn spawn(program: &str, script: &str, replay: Option<rift_pty::Replay>) -> Session {
        let session = Session::spawn(rift_pty::SpawnOptions {
            id: 7,
            size: rift_pty::GridSize { cols: 80, rows: 24 },
            cell_size: (8, 16),
            shell: Some(program.into()),
            args: vec!["-c".into(), script.into()],
            working_directory: Some("/".into()),
            env: Vec::new(),
            scrollback: 100,
            observer: std::sync::Arc::new(|_, _| {}),
            replay,
            service: None,
            kept: None,
            clipboard: rift_pty::ClipboardAccess::Off,
            ambiguous_wide: false,
        })
        .unwrap();
        let until = Instant::now() + S * 20;
        while session.exit_status().is_none() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        session
    }

    #[cfg(unix)]
    #[test]
    fn a_restored_transcript_is_neither_a_prompt_nor_the_shells_output() {
        let old = b"\x1b]133;A\x07$ \x1b]133;B\x07ls\r\n\x1b]133;C\x07old file\r\n\x1b]133;D;0\x07";
        let done = rift_core::Restored {
            duration: S,
            cwd: None,
            command: "ls".into(),
            remote: false,
            branch: None,
            host: None,
            finished_at: None,
        };
        let replay = Some((old.to_vec(), vec![done]));
        let s = spawn("/bin/bash", "echo new; exit 1", replay);
        let mut b = Boot::default();
        let f = b
            .failed(&s, "/bin/bash", Some(1))
            .expect("it never prompted");
        assert_eq!(f.lines, ["new"], "only what this shell printed");
    }

    #[cfg(unix)]
    #[test]
    fn a_command_that_waited_runs_once_and_only_for_a_phone_that_still_may() {
        let command = || Queued {
            phone: "p1".into(),
            device: "d".into(),
            command: "make".into(),
        };
        let boot = || Boot {
            queued: Some(command()),
            ..Default::default()
        };
        let s = run("/bin/bash", "printf '\\033]133;A\\007$ \\033]133;B\\007'");
        assert!(at_prompt(&s));
        let mut b = boot();
        assert_eq!(b.take_due(&s, |id| id == "p1"), Some(command()));
        assert_eq!(b.take_due(&s, |_| true), None, "one time");
        // removed, or set to view only, while the shell started
        let mut b = boot();
        assert_eq!(b.take_due(&s, |_| false), None);
        assert_eq!(b.take_due(&s, |_| true), None, "dropped for good");
        // remote access went off
        let mut b = boot();
        b.drop_command();
        assert_eq!(b.take_due(&s, |_| true), None);
        // no prompt yet: it stays
        let silent = run("/bin/bash", "true");
        let mut b = boot();
        assert_eq!(b.take_due(&silent, |_| true), None);
        assert!(!b.queue(&silent, "/bin/bash", command()), "one at a time");
        assert_eq!(b.queued, Some(command()));
    }

    #[cfg(unix)]
    #[test]
    fn a_shell_that_ends_before_its_prompt_is_reported_with_its_last_lines() {
        let s = run("/bin/bash", "echo one; echo 'no such file'; exit 3");
        let mut b = Boot {
            queued: Some(Queued {
                phone: "p".into(),
                device: "d".into(),
                command: "npm run dev".into(),
            }),
            ..Default::default()
        };
        let f = b.failed(&s, "/bin/bash", s.exit_status().unwrap()).unwrap();
        assert_eq!((f.pane, f.shell.as_str(), f.exit), (7, "bash", Some(3)));
        assert_eq!(f.lines, ["one", "no such file"]);
        assert_eq!(f.queued.as_deref(), Some("npm run dev"));

        // one that had its prompt ended, it did not fail to start
        let s = run("/bin/bash", "printf '\\033]133;A\\007$ '; exit 3");
        let mut b = Boot::default();
        assert_eq!(b.failed(&s, "/bin/bash", Some(3)), None);
    }

    #[test]
    fn failures_are_bounded_and_the_oldest_leave() {
        let mut f = Failures::default();
        for pane in 0..rift_remote::MAX_FAILED as u64 + 2 {
            f.add(PaneFailed {
                pane,
                shell: "zsh".into(),
                exit: None,
                lines: vec![],
                queued: None,
            });
        }
        let list = f.list();
        assert_eq!(list.len(), rift_remote::MAX_FAILED);
        assert_eq!(list[0].pane, 2);
        f.forget(4);
        assert!(f.list().iter().all(|f| f.pane != 4), "started again");
        f.0[0].0 = Instant::now().checked_sub(FAILED_KEPT).unwrap();
        assert_eq!(f.list()[0].pane, 3, "an old one is not told any more");
    }
}
