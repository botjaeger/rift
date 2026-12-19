//! Coding-agent identity and state per pane, for the tab strip and the
//! vertical rail (Warp's vertical-tab agent badges).
//!
//! A pane runs an agent when its running block's command names one
//! (`Agent::from_command`: env assignments, `npx`/`bunx`, wrappers), or when
//! the agent's own notification arrives (`AgentRun` set by the notification
//! handler). The state:
//!
//! - **waiting**: the agent asked for input or permission (an open request
//!   notification: nothing typed into the pane since);
//! - **working**: its block runs and it is not waiting (an agent whose title
//!   says it sits at its own prompt counts as done instead);
//! - **done** / **error**: its block finished with exit 0 / non-zero, until
//!   the pane is viewed.
//!
//! While the block runs, a state reported by Rift's agent plugin
//! (`AgentRun::reported`, `cli_agent`) wins over the title guess.
//!
//! A tab with several agent panes shows the most urgent one: waiting, then
//! error, then working, then done.

use rift_core::BlockId;
use rift_core::notifications::Agent;
use std::time::{Duration, Instant};

/// What an agent in a pane is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentState {
    Working,
    Waiting,
    Done,
    Error,
}

impl AgentState {
    /// Words for tooltips and screen readers ("Claude Code — waiting for
    /// you").
    pub fn label(self) -> &'static str {
        match self {
            AgentState::Working => "working",
            AgentState::Waiting => "waiting for you",
            AgentState::Done => "done",
            AgentState::Error => "error",
        }
    }

    /// The `dump` value.
    pub fn key(self) -> &'static str {
        match self {
            AgentState::Working => "working",
            AgentState::Waiting => "waiting",
            AgentState::Done => "done",
            AgentState::Error => "error",
        }
    }

    /// Which state a tab of several agent panes shows (higher wins).
    fn rank(self) -> u8 {
        match self {
            AgentState::Waiting => 3,
            AgentState::Error => 2,
            AgentState::Working => 1,
            AgentState::Done => 0,
        }
    }
}

/// An agent and what it is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AgentStatus {
    pub agent: Agent,
    pub state: AgentState,
}

impl AgentStatus {
    /// "Claude Code — waiting for you".
    pub fn describe(self) -> String {
        format!("{} — {}", self.agent.name(), self.state.label())
    }
}

/// The agent a pane runs, or ran until its finish is seen: the block it
/// runs in (`None`: known only from its notification, with no block).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AgentRun {
    pub agent: Agent,
    pub block: Option<BlockId>,
    /// The state the agent's Rift plugin last reported (`cli_agent`): it
    /// wins over what the screen suggests while the block runs.
    pub reported: Option<AgentState>,
    /// A plugin message arrived during this run.
    pub plugin: bool,
    /// When the run was first seen (the plugin install hint waits on it).
    pub since: std::time::Instant,
}

impl AgentRun {
    pub fn new(agent: Agent, block: Option<BlockId>) -> Self {
        AgentRun {
            agent,
            block,
            reported: None,
            plugin: false,
            since: std::time::Instant::now(),
        }
    }
}

/// What one block of the pane says, for [`step`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockView {
    pub id: BlockId,
    pub running: bool,
    /// Exit status once finished (`None`: unknown or still running).
    pub exit: Option<i32>,
    /// The agent its command names.
    pub agent: Option<Agent>,
}

/// What the pane shows this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Observed {
    /// The pane's newest block.
    pub last: Option<BlockView>,
    /// The block `run.block` names, when it still exists.
    pub tracked: Option<BlockView>,
    /// An agent request (needs input / permission) is open in the pane.
    pub open_request: bool,
    /// The agent's title says it sits at its own prompt.
    pub idle_title: bool,
    /// The pane is on screen in the focused window.
    pub viewed: bool,
}

/// Advance a pane's agent run by one frame: the run to keep and the status
/// to show.
pub fn step(run: Option<AgentRun>, seen: Observed) -> (Option<AgentRun>, Option<AgentStatus>) {
    let mut run = run;
    let mut tracked = seen.tracked;
    // a new agent command took over the pane
    if let Some(last) = seen.last
        && last.running
        && let Some(agent) = last.agent
        && run.is_none_or(|r| r.block != Some(last.id))
    {
        run = Some(AgentRun::new(agent, Some(last.id)));
        tracked = Some(last);
    }
    let Some(r) = run else {
        return (None, None);
    };
    let state = match (r.block, tracked) {
        (Some(_), Some(b)) if b.running => {
            // the plugin's word, else the screen's: a request it reported
            // is answered once something is typed (no open request)
            match (seen.open_request, r.reported) {
                (true, _) => AgentState::Waiting,
                // a working report outlived its turn (a background task's
                // tool finished after the stop, a compaction while idle):
                // the agent's title says it sits at its prompt
                (false, Some(AgentState::Working | AgentState::Waiting)) if seen.idle_title => {
                    AgentState::Done
                }
                (false, Some(AgentState::Waiting)) => AgentState::Working,
                (false, Some(state)) => state,
                (false, None) if seen.idle_title => AgentState::Done,
                (false, None) => AgentState::Working,
            }
        }
        (Some(_), Some(b)) => {
            // finished: shown until the pane is looked at
            if seen.viewed {
                return (None, None);
            }
            match b.exit {
                Some(code) if code != 0 => AgentState::Error,
                _ => AgentState::Done,
            }
        }
        // its block was cleared away (⌘K)
        (Some(_), None) => return (None, None),
        // known from a notification alone: waiting while that request is
        // open, gone once it is answered and seen; with no block to watch
        // (no shell integration) a plugin's working (or answered request)
        // holds until its stop or session_end
        (None, _) => match (seen.open_request, r.reported) {
            (true, _) => AgentState::Waiting,
            (false, Some(AgentState::Working | AgentState::Waiting)) if !seen.idle_title => {
                AgentState::Working
            }
            (false, _) if seen.viewed => return (None, None),
            (false, Some(AgentState::Error)) => AgentState::Error,
            (false, _) => AgentState::Done,
        },
    };
    (
        run,
        Some(AgentStatus {
            agent: r.agent,
            state,
        }),
    )
}

/// A screen changed this recently is moving (a program at work animates).
pub const MOVING_FOR: Duration = Duration::from_secs(2);
/// Output this soon after your input is its echo, not work.
pub const ECHO_FOR: Duration = Duration::from_millis(300);
/// A screen must keep changing this long to count as work on its own: one
/// redraw (a program opening, a resize) is no animation.
pub const SUSTAINED_FOR: Duration = Duration::from_millis(250);
/// Moving this long with no other signal: a live display (htop, a clock),
/// not work.
pub const LIVE_AFTER: Duration = Duration::from_secs(30);

/// A pane's screen activity: the one signal every program gives. Output
/// that answers your input (its echo) does not count.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Activity {
    /// Last output not caused by input.
    last: Option<Instant>,
    /// Start of the current unbroken run of such output.
    since: Option<Instant>,
    /// Last time output followed new input.
    echo: Option<Instant>,
    /// The session's input count at the last output.
    inputs: u64,
}

impl Activity {
    /// Output arrived at `now`; `inputs` is the session's input count.
    pub fn output(&mut self, now: Instant, inputs: u64) {
        if inputs != self.inputs {
            // your input ends the run before it: what follows answers you
            self.inputs = inputs;
            self.echo = Some(now);
            self.last = None;
            self.since = None;
            return;
        }
        if self.echo.is_some_and(|e| now.duration_since(e) < ECHO_FOR) {
            return;
        }
        if self
            .last
            .is_none_or(|l| now.duration_since(l) >= MOVING_FOR)
        {
            self.since = Some(now);
        }
        self.last = Some(now);
    }

    /// The screen moved in the last [`MOVING_FOR`].
    pub fn moving(&self, now: Instant) -> bool {
        self.last
            .is_some_and(|l| now.saturating_duration_since(l) < MOVING_FOR)
    }

    /// Moving on its own: changing for at least [`SUSTAINED_FOR`] (an
    /// animation, not one redraw), and not for so long that it is a live
    /// display.
    pub fn working(&self, now: Instant) -> bool {
        self.animating(now)
            && self
                .since
                .is_some_and(|s| now.saturating_duration_since(s) < LIVE_AFTER)
    }

    /// Changing for at least [`SUSTAINED_FOR`] and still moving, however
    /// long: a known agent that animates while it works (one that never
    /// titles its state) is no live display.
    pub fn animating(&self, now: Instant) -> bool {
        self.moving(now)
            && self
                .since
                .zip(self.last)
                .is_some_and(|(s, l)| l.saturating_duration_since(s) >= SUSTAINED_FOR)
    }
}

/// Whether the agent works by its Rift plugin's word (`None`: no plugin
/// report, or a request whose answer only the title shows): working from a
/// prompt or tool to the turn's stop, never once `idle_title` says it sits
/// at its prompt.
pub fn plugin_works(run: Option<AgentRun>, idle_title: bool) -> Option<bool> {
    match run.filter(|r| r.plugin)?.reported? {
        AgentState::Working => Some(!idle_title),
        AgentState::Waiting => None,
        AgentState::Done | AgentState::Error => Some(false),
    }
}

/// The status a tab shows for its panes' agents: the most urgent one
/// (waiting > error > working > done; the first pane wins a tie).
pub fn tab_status(panes: impl IntoIterator<Item = Option<AgentStatus>>) -> Option<AgentStatus> {
    panes
        .into_iter()
        .flatten()
        .fold(None, |best: Option<AgentStatus>, s| match best {
            Some(b) if b.state.rank() >= s.state.rank() => Some(b),
            _ => Some(s),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(id: BlockId, running: bool, exit: Option<i32>, agent: Option<Agent>) -> BlockView {
        BlockView {
            id,
            running,
            exit,
            agent,
        }
    }

    fn seen(last: Option<BlockView>, tracked: Option<BlockView>) -> Observed {
        Observed {
            last,
            tracked,
            open_request: false,
            idle_title: false,
            viewed: false,
        }
    }

    const CLAUDE: Option<Agent> = Some(Agent::ClaudeCode);

    #[test]
    fn an_agent_command_works_waits_and_finishes() {
        let running = block(4, true, None, CLAUDE);
        let (run, status) = step(None, seen(Some(running), None));
        let run = run.expect("the agent's block is tracked");
        assert_eq!(run.block, Some(4));
        assert_eq!(status.unwrap().state, AgentState::Working);
        assert_eq!(status.unwrap().describe(), "Claude Code — working");

        // its permission request is open
        let mut s = seen(Some(running), Some(running));
        s.open_request = true;
        let (run2, status) = step(Some(run), s);
        assert_eq!(run2, Some(run));
        assert_eq!(status.unwrap().state, AgentState::Waiting);
        assert_eq!(status.unwrap().describe(), "Claude Code — waiting for you");

        // exit 0 out of view: done; exit 1: error
        let done = block(4, false, Some(0), CLAUDE);
        let (kept, status) = step(Some(run), seen(Some(done), Some(done)));
        assert_eq!(kept, Some(run));
        assert_eq!(status.unwrap().state, AgentState::Done);
        let failed = block(4, false, Some(1), CLAUDE);
        let (_, status) = step(Some(run), seen(Some(failed), Some(failed)));
        assert_eq!(status.unwrap().state, AgentState::Error);

        // viewed once finished: cleared
        let mut s = seen(Some(done), Some(done));
        s.viewed = true;
        assert_eq!(step(Some(run), s), (None, None));
    }

    #[test]
    fn a_running_agent_stays_while_viewed_and_a_new_command_replaces_a_finished_one() {
        let running = block(2, true, None, CLAUDE);
        let mut s = seen(Some(running), Some(running));
        s.viewed = true;
        let run = AgentRun::new(Agent::ClaudeCode, Some(2));
        assert_eq!(step(Some(run), s).1.unwrap().state, AgentState::Working);
        // an idle title (✳) at its own prompt: its turn is done
        s.idle_title = true;
        assert_eq!(step(Some(run), s).1.unwrap().state, AgentState::Done);
        // a later codex run takes over from the finished claude block
        let codex = block(3, true, None, Some(Agent::Codex));
        let finished = block(2, false, Some(0), CLAUDE);
        let (run, status) = step(Some(run), seen(Some(codex), Some(finished)));
        assert_eq!(run.unwrap().block, Some(3));
        assert_eq!(status.unwrap().agent, Agent::Codex);
    }

    #[test]
    fn the_plugins_reported_state_wins_over_the_screen_while_it_runs() {
        let running = block(5, true, None, CLAUDE);
        let mut run = AgentRun::new(Agent::ClaudeCode, Some(5));
        let mut s = seen(Some(running), Some(running));
        // the plugin says it works and so does the title
        run.reported = Some(AgentState::Working);
        assert_eq!(step(Some(run), s).1.unwrap().state, AgentState::Working);
        // a working report that outlived its turn (a tool finished after the
        // stop, a compaction while idle): the idle title wins
        s.idle_title = true;
        assert_eq!(step(Some(run), s).1.unwrap().state, AgentState::Done);
        // the title says busy, the plugin says its turn is done / failed
        s.idle_title = false;
        run.reported = Some(AgentState::Done);
        assert_eq!(step(Some(run), s).1.unwrap().state, AgentState::Done);
        run.reported = Some(AgentState::Error);
        assert_eq!(step(Some(run), s).1.unwrap().state, AgentState::Error);
        // a reported request waits while open, works once answered
        run.reported = Some(AgentState::Waiting);
        s.open_request = true;
        assert_eq!(step(Some(run), s).1.unwrap().state, AgentState::Waiting);
        s.open_request = false;
        assert_eq!(step(Some(run), s).1.unwrap().state, AgentState::Working);
        // no report: the screen's guess
        run.reported = None;
        s.idle_title = true;
        assert_eq!(step(Some(run), s).1.unwrap().state, AgentState::Done);
        // finished: the exit decides, whatever was reported
        let done = block(5, false, Some(1), CLAUDE);
        run.reported = Some(AgentState::Done);
        let (_, st) = step(Some(run), seen(Some(done), Some(done)));
        assert_eq!(st.unwrap().state, AgentState::Error);
    }

    #[test]
    fn activity_ignores_echo_and_turns_live_after_a_while() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut a = Activity::default();
        assert!(!a.working(t0));
        // startup output, then your key and its echo: no work
        a.output(at(0), 0);
        a.output(at(10), 0);
        a.output(at(600), 0);
        assert!(a.working(at(700)));
        a.output(at(0), 1);
        a.output(at(100), 1);
        assert!(!a.moving(at(150)));
        // one redraw on its own moves the screen but is no work
        a.output(at(1000), 1);
        assert!(a.moving(at(1100)));
        assert!(!a.working(at(1100)));
        // it keeps changing: working, then still after 2 s
        a.output(at(1300), 1);
        a.output(at(1600), 1);
        assert!(a.working(at(1650)));
        assert!(!a.moving(at(3700)));
        // a new run, moving past 30 s: live, not working
        let mut ms = 5000;
        while ms <= 40_000 {
            a.output(at(ms), 1);
            ms += 500;
        }
        assert!(a.moving(at(40_100)));
        assert!(!a.working(at(40_100)));
        // an agent animating a long turn is still at work
        assert!(a.animating(at(40_100)));
        // a pause starts a fresh run
        a.output(at(45_000), 1);
        a.output(at(45_600), 1);
        assert!(a.working(at(45_700)));
    }

    #[test]
    fn the_plugin_decides_the_spinner_over_a_stale_title() {
        let mut run = AgentRun::new(Agent::ClaudeCode, Some(5));
        // no plugin: the title decides
        run.reported = Some(AgentState::Done);
        assert_eq!(plugin_works(Some(run), false), None);
        run.plugin = true;
        // its turn stopped, the title still spins (compaction while idle)
        assert_eq!(plugin_works(Some(run), false), Some(false));
        run.reported = Some(AgentState::Error);
        assert_eq!(plugin_works(Some(run), false), Some(false));
        // working, until the title is back at its prompt
        run.reported = Some(AgentState::Working);
        assert_eq!(plugin_works(Some(run), false), Some(true));
        assert_eq!(plugin_works(Some(run), true), Some(false));
        // a request: the title tells
        run.reported = Some(AgentState::Waiting);
        assert_eq!(plugin_works(Some(run), false), None);
        run.reported = None;
        assert_eq!(plugin_works(Some(run), false), None);
    }

    #[test]
    fn a_plugin_run_without_shell_integration_works_until_it_stops() {
        // no running block to anchor to (no shell integration in the pane)
        let mut run = AgentRun::new(Agent::ClaudeCode, None);
        run.reported = Some(AgentState::Working);
        let mut s = seen(None, None);
        assert_eq!(step(Some(run), s).1.unwrap().state, AgentState::Working);
        s.viewed = true;
        assert_eq!(step(Some(run), s).1.unwrap().state, AgentState::Working);
        // an answered request works on
        run.reported = Some(AgentState::Waiting);
        assert_eq!(step(Some(run), s).1.unwrap().state, AgentState::Working);
        // back at its prompt (its title says so): no spinner
        s.idle_title = true;
        assert_ne!(
            step(Some(run), s).1.map(|x| x.state),
            Some(AgentState::Working)
        );
        s.idle_title = false;
        // its stop: done until seen, then gone (session_end drops the run)
        run.reported = Some(AgentState::Done);
        s.viewed = false;
        assert_eq!(step(Some(run), s).1.unwrap().state, AgentState::Done);
        s.viewed = true;
        assert_eq!(step(Some(run), s), (None, None));
    }

    #[test]
    fn plain_commands_and_cleared_blocks_show_no_agent() {
        let sleep = block(1, true, None, None);
        assert_eq!(step(None, seen(Some(sleep), None)), (None, None));
        let run = AgentRun::new(Agent::ClaudeCode, Some(1));
        // ⌘K cleared the agent's block
        assert_eq!(step(Some(run), seen(None, None)), (None, None));
    }

    #[test]
    fn a_notification_alone_waits_until_answered_and_seen() {
        let run = AgentRun::new(Agent::Gemini, None);
        let mut s = seen(None, None);
        s.open_request = true;
        s.viewed = true;
        assert_eq!(step(Some(run), s).1.unwrap().state, AgentState::Waiting);
        s.open_request = false;
        assert_eq!(step(Some(run), s), (None, None));
    }

    #[test]
    fn a_tab_shows_its_most_urgent_agent() {
        let st = |agent, state| Some(AgentStatus { agent, state });
        use AgentState::*;
        let (c, x) = (Agent::ClaudeCode, Agent::Codex);
        assert_eq!(tab_status([None, None]), None);
        assert_eq!(tab_status([st(c, Done), st(x, Working)]), st(x, Working));
        assert_eq!(tab_status([st(c, Working), st(x, Error)]), st(x, Error));
        assert_eq!(
            tab_status([st(c, Error), None, st(x, Waiting)]),
            st(x, Waiting)
        );
        assert_eq!(tab_status([st(c, Waiting), st(x, Waiting)]), st(c, Waiting));
        assert_eq!(tab_status([st(c, Done), st(x, Done)]), st(c, Done));
        // the full order: waiting > error > working > done
        let mut all = vec![st(c, Done), st(c, Working), st(c, Error), st(c, Waiting)];
        for _ in 0..4 {
            assert_eq!(tab_status(all.clone()), st(c, Waiting));
            all.rotate_left(1);
        }
    }
}
