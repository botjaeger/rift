//! Messages from Rift's coding-agent plugins (`integrations/claude-code`,
//! `integrations/codex`): an OSC 777 notification titled [`TITLE`] whose
//! body is one JSON object, sent by the agent's hooks.
//!
//! ```text
//! ESC ] 777 ; notify ; rift://cli-agent ; {"v":1,"agent":"claude","event":"stop",…} BEL
//! ```
//!
//! The message is pane output, so it is untrusted: its size is bounded, its
//! fields are cut and stripped of control characters, and it is only ever
//! shown, never acted on. A body that is not such a message is a plain
//! notification, as any other program's.

use rift_core::notifications::Agent;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, Ordering};

/// The notification title the plugins send.
pub const TITLE: &str = rift_core::osc::CLI_AGENT_TITLE;

/// A body longer than this is not read as a message (the OSC parser keeps
/// at most 4 KiB anyway).
pub const MAX_BODY: usize = 8 << 10;

/// Characters kept of the prompt, the answer, the summary and the error.
const MAX_TEXT: usize = 200;

/// What the agent reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// A session started or resumed (`session_start`).
    SessionStart,
    /// You sent a prompt (`prompt_submit`).
    PromptSubmit,
    /// A tool ran (`tool_complete`).
    ToolComplete,
    /// It asks to run a tool (`permission_request`).
    PermissionRequest,
    /// It waits for an answer (`agent_needs_input`).
    NeedsInput,
    /// It has sat at its prompt a while (`idle_prompt`): it asks nothing.
    IdlePrompt,
    /// Its turn ended (`stop`).
    Stop,
    /// Its turn ended on an error (`stop_failure`).
    StopFailure,
    /// The session ended: the agent quit (`session_end`).
    SessionEnd,
}

/// One plugin message, its text cut and cleaned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub agent: Agent,
    pub event: Event,
    /// The prompt you sent.
    pub query: String,
    /// The agent's last answer.
    pub response: String,
    /// "Wants to run Bash: ls", or the agent's own notification text.
    pub summary: String,
    pub error: String,
    /// You asked to hear when this turn is done (`/rift-notify`): its stop
    /// goes to your phone too.
    pub notify: bool,
}

/// `body` read as a plugin message: `Err` when it is not one (shown as a
/// plain notification), `Ok(None)` for one this Rift does not know (a newer
/// plugin's event, another agent): ignored.
#[allow(clippy::result_unit_err)]
pub fn parse(body: &str) -> Result<Option<Message>, ()> {
    if body.len() > MAX_BODY {
        return Err(());
    }
    let v: serde_json::Value = serde_json::from_str(body.trim()).map_err(|_| ())?;
    let obj = v.as_object().ok_or(())?;
    let text = |k: &str| -> String {
        obj.get(k)
            .and_then(|v| v.as_str())
            .map(clean)
            .unwrap_or_default()
    };
    let event = obj.get("event").and_then(|e| e.as_str()).ok_or(())?;
    let Some(agent) = (match obj.get("agent").and_then(|a| a.as_str()) {
        Some("claude") => Some(Agent::ClaudeCode),
        Some("codex") => Some(Agent::Codex),
        Some(_) => None,
        None => return Err(()),
    }) else {
        return Ok(None);
    };
    let event = match event {
        "session_start" => Event::SessionStart,
        "prompt_submit" => Event::PromptSubmit,
        "tool_complete" => Event::ToolComplete,
        "permission_request" => Event::PermissionRequest,
        "agent_needs_input" => Event::NeedsInput,
        "idle_prompt" => Event::IdlePrompt,
        "stop" => Event::Stop,
        "stop_failure" => Event::StopFailure,
        "session_end" => Event::SessionEnd,
        _ => return Ok(None),
    };
    Ok(Some(Message {
        agent,
        event,
        query: text("query"),
        response: text("response"),
        summary: text("summary"),
        error: {
            let e = text("error");
            if e.is_empty() { text("error_type") } else { e }
        },
        notify: obj.get("notify").and_then(|n| n.as_bool()) == Some(true),
    }))
}

impl Message {
    /// The alert's text: the summary of a request, the answer of a finished
    /// turn, the error of a failed one (its answer is the turn before's).
    pub fn alert_text(&self) -> String {
        let first = |texts: &[&str], fallback: &str| {
            texts
                .iter()
                .find(|t| !t.is_empty())
                .map_or(fallback, |t| t)
                .to_string()
        };
        match self.event {
            Event::SessionStart
            | Event::PromptSubmit
            | Event::ToolComplete
            | Event::IdlePrompt
            | Event::SessionEnd => String::new(),
            Event::PermissionRequest => first(&[&self.summary], "Wants your approval"),
            Event::NeedsInput => first(&[&self.summary], "Waiting for your input."),
            Event::Stop => first(&[&self.response], "Task completed."),
            Event::StopFailure => first(&[&self.error, &self.response], "Error."),
        }
    }
}

/// One line, no control characters, at most [`MAX_TEXT`] characters.
fn clean(s: &str) -> String {
    let one: String = s
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if one.chars().count() <= MAX_TEXT {
        return one;
    }
    let mut cut: String = one.chars().take(MAX_TEXT - 1).collect();
    cut.truncate(cut.trim_end().len());
    cut.push('…');
    cut
}

/// An agent turn you asked to hear about, for the phone (`remote-agent-alerts`).
pub type PhoneAlert = rift_remote::AgentAlert;

/// Alerts kept for the gateway; older ones are dropped.
const ALERTS_CAP: usize = 32;

/// Alerts the gateway takes by number: the newest number, and (number,
/// alert) oldest first.
pub struct Numbered<T>(u64, Vec<(u64, T)>);

impl<T> Default for Numbered<T> {
    fn default() -> Self {
        Numbered::new()
    }
}

impl<T> Numbered<T> {
    const fn new() -> Self {
        Numbered(0, Vec::new())
    }

    pub fn push(&mut self, alert: T) {
        self.0 += 1;
        self.1.push((self.0, alert));
        if self.1.len() > ALERTS_CAP {
            let extra = self.1.len() - ALERTS_CAP;
            self.1.drain(..extra);
        }
    }
}

impl<T: Clone> Numbered<T> {
    /// The newest alert number and the alerts after `since` (`None`: none,
    /// the gateway's first look only learns where the count stands).
    pub fn since(&self, since: Option<u64>) -> (u64, Vec<T>) {
        let Some(since) = since else {
            return (self.0, Vec::new());
        };
        let new = self.1.iter().filter(|(seq, _)| *seq > since);
        (self.0, new.map(|(_, a)| a.clone()).collect())
    }
}

/// The phone alerts so far.
static ALERTS: Mutex<Numbered<PhoneAlert>> = Mutex::new(Numbered::new());

/// Queue `alert` for the gateway's next look.
pub fn queue_phone_alert(alert: PhoneAlert) {
    ALERTS.lock().unwrap().push(alert);
}

/// [`Numbered::since`] of the phone alerts.
pub fn phone_alerts_since(since: Option<u64>) -> (u64, Vec<PhoneAlert>) {
    ALERTS.lock().unwrap().since(since)
}

/// How long an agent runs without a plugin message before the install
/// hint shows.
pub const HINT_AFTER: std::time::Duration = std::time::Duration::from_secs(10);

/// The install hint's text and the commands its Copy button copies.
pub fn hint(agent: Agent) -> Option<(String, String)> {
    let commands = match agent {
        Agent::ClaudeCode => {
            "claude plugin marketplace add botjaeger/rift\nclaude plugin install rift@rift"
        }
        Agent::Codex => "codex plugin marketplace add botjaeger/rift\ncodex plugin add rift@rift",
        _ => return None,
    };
    Some((
        format!(
            "Install the Rift plugin for {} for exact status and alerts",
            agent.name()
        ),
        commands.to_string(),
    ))
}

/// 0: not read yet, 1: not shown, 2: shown (this run or an earlier one).
static HINTED: AtomicU8 = AtomicU8::new(0);

fn hint_file() -> Option<std::path::PathBuf> {
    rift_core::shell_integration::data_dir().map(|d| d.join("agent-plugin-hint"))
}

/// Whether the install hint may show: once ever (its file in the data
/// directory remembers it).
pub fn hint_due() -> bool {
    match HINTED.load(Ordering::Acquire) {
        0 => {
            let shown = hint_file().is_none_or(|f| f.exists());
            HINTED.store(if shown { 2 } else { 1 }, Ordering::Release);
            !shown
        }
        1 => true,
        _ => false,
    }
}

/// The hint showed: never again.
pub fn hint_shown() {
    HINTED.store(2, Ordering::Release);
    if let Some(f) = hint_file() {
        if let Some(dir) = f.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(f, "shown\n");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plugin_message_is_read_with_its_text_cut() {
        let body = r#"{"v":1,"agent":"claude","event":"stop","session_id":"s1","cwd":"/x","project":"x","query":"fix the login form","response":"Fixed\nthe login form.","notify":true}"#;
        let m = parse(body).unwrap().unwrap();
        assert_eq!(m.agent, Agent::ClaudeCode);
        assert_eq!(m.event, Event::Stop);
        assert_eq!(m.query, "fix the login form");
        assert_eq!(m.response, "Fixed the login form.");
        assert!(m.notify);

        let body = r#"{"v":1,"agent":"codex","event":"permission_request","summary":"Wants to run Bash: ls -la"}"#;
        let m = parse(body).unwrap().unwrap();
        assert_eq!(m.agent, Agent::Codex);
        assert_eq!(m.event, Event::PermissionRequest);
        assert_eq!(m.summary, "Wants to run Bash: ls -la");
        assert!(!m.notify);

        // a long answer is cut to 200 characters
        let long = "é".repeat(500);
        let body = format!(r#"{{"agent":"claude","event":"stop","response":"{long}"}}"#);
        let m = parse(&body).unwrap().unwrap();
        assert_eq!(m.response.chars().count(), MAX_TEXT);
        assert!(m.response.ends_with('…'));
        // control characters never pass (an escape sequence in an answer)
        let body = r#"{"agent":"claude","event":"stop","response":"a\u001b]0;x\u0007b"}"#;
        assert!(!parse(body).unwrap().unwrap().response.contains('\x1b'));
    }

    #[test]
    fn a_session_end_is_read_and_alerts_nothing() {
        let m = parse(r#"{"v":1,"agent":"claude","event":"session_end"}"#)
            .unwrap()
            .unwrap();
        assert_eq!(m.event, Event::SessionEnd);
        assert_eq!(m.alert_text(), "");
    }

    #[test]
    fn an_idle_prompt_is_no_request() {
        let m = parse(r#"{"v":1,"agent":"claude","event":"idle_prompt","summary":"Claude is waiting for your input"}"#)
            .unwrap()
            .unwrap();
        assert_eq!(m.event, Event::IdlePrompt);
        let m = parse(r#"{"v":1,"agent":"claude","event":"agent_needs_input"}"#)
            .unwrap()
            .unwrap();
        assert_eq!(m.event, Event::NeedsInput);
    }

    #[test]
    fn what_is_not_a_message_stays_a_plain_notification() {
        // oversize
        let body = format!(
            r#"{{"agent":"claude","event":"stop","response":"{}"}}"#,
            "x".repeat(MAX_BODY)
        );
        assert_eq!(parse(&body), Err(()));
        // malformed, not an object, no event, no agent
        assert_eq!(parse(r#"{"agent":"claude","event":"#), Err(()));
        assert_eq!(parse("[1,2]"), Err(()));
        assert_eq!(parse(r#"{"agent":"claude"}"#), Err(()));
        assert_eq!(parse(r#"{"event":"stop"}"#), Err(()));
        // forged plain text under the title
        assert_eq!(parse("Build done; 42 passed"), Err(()));
        assert_eq!(parse(""), Err(()));
        // a newer plugin's event, another agent: ignored, not shown
        assert_eq!(parse(r#"{"agent":"claude","event":"teleport"}"#), Ok(None));
        assert_eq!(parse(r#"{"agent":"gemini","event":"stop"}"#), Ok(None));
    }

    #[test]
    fn the_gateway_reads_each_phone_alert_once() {
        let alert = |pane| PhoneAlert {
            pane,
            agent: "Claude Code".into(),
            failed: false,
            text: "done".into(),
        };
        let (start, none) = phone_alerts_since(None);
        assert!(none.is_empty());
        queue_phone_alert(alert(7));
        let (seq, got) = phone_alerts_since(Some(start));
        assert!(got.iter().any(|a| a.pane == 7));
        let (_, again) = phone_alerts_since(Some(seq));
        assert!(again.iter().all(|a| a.pane != 7));
    }

    #[cfg(unix)] // the hook is a POSIX shell script
    #[test]
    fn the_hook_stays_quiet_in_a_rift_that_shows_it_raw() {
        for (version, speaks) in [
            ("0.45.1", false),
            ("0.46.0", true),
            ("1.0.0", true),
            ("x", false),
        ] {
            let out = std::process::Command::new("sh")
                .arg(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../integrations/claude-code/scripts/rift-hook.sh"
                ))
                .args(["claude", "stop"])
                .env("TERM_PROGRAM", "rift")
                .env("TERM_PROGRAM_VERSION", version)
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .spawn()
                .and_then(|mut c| {
                    use std::io::Write;
                    // a hook that stays quiet may exit before it reads this
                    let _ = c
                        .stdin
                        .take()
                        .unwrap()
                        .write_all(br#"{"session_id":"s","last_assistant_message":"hi"}"#);
                    c.wait_with_output()
                })
                .unwrap();
            if speaks
                && std::process::Command::new("jq")
                    .arg("--version")
                    .output()
                    .is_err()
            {
                continue;
            }
            assert_eq!(!out.stdout.is_empty(), speaks, "{version}");
        }
    }

    #[test]
    fn both_plugins_ship_the_same_hook_script() {
        assert_eq!(
            include_str!("../../../integrations/claude-code/scripts/rift-hook.sh"),
            include_str!("../../../integrations/codex/scripts/rift-hook.sh"),
        );
    }

    #[cfg(unix)] // the hook is a POSIX shell script
    /// Run the shipped hook as Claude Code would (its output on stdout as
    /// `terminalSequence`), `TMPDIR` in `tmp`; `None` without jq.
    fn run_hook(tmp: &std::path::Path, event: &str, input: &str) -> Option<String> {
        use std::io::Write;
        if std::process::Command::new("jq")
            .arg("--version")
            .output()
            .is_err()
        {
            return None;
        }
        let script = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../integrations/claude-code/scripts/rift-hook.sh"
        );
        let mut child = std::process::Command::new("sh")
            .arg(script)
            .args(["claude", event])
            .env("TERM_PROGRAM", "rift")
            .env("TERM_PROGRAM_VERSION", "0.46.0")
            .env("TMPDIR", tmp)
            .env("CLAUDE_CODE_VERSION", "9.9.9")
            .env_remove("CLAUDE_ENV_FILE")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .ok()?;
        child.stdin.take()?.write_all(input.as_bytes()).ok()?;
        let out = child.wait_with_output().ok()?;
        Some(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    #[cfg(unix)] // the hook is a POSIX shell script
    fn hook_body(out: &str) -> String {
        let v: serde_json::Value = serde_json::from_str(out.trim()).unwrap();
        let seq = v["terminalSequence"].as_str().unwrap().to_string();
        let body = seq
            .strip_prefix("\x1b]777;notify;rift://cli-agent;")
            .and_then(|s| s.strip_suffix('\x07'))
            .unwrap();
        body.to_string()
    }

    #[cfg(unix)] // the hook is a POSIX shell script
    #[test]
    fn the_hook_never_writes_through_a_planted_flag_directory() {
        let tmp = std::env::temp_dir().join(format!("rift-hook-plant-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let uid = String::from_utf8(
            std::process::Command::new("id")
                .arg("-u")
                .output()
                .unwrap()
                .stdout,
        )
        .unwrap();
        // someone else's directory (here: a symlink to one) holding a link
        // named after the session's flag, aimed at a file of yours
        let theirs = tmp.join("theirs");
        std::fs::create_dir_all(&theirs).unwrap();
        let victim = tmp.join("victim.txt");
        std::fs::write(&victim, "keep me").unwrap();
        std::os::unix::fs::symlink(&victim, theirs.join("s1.notify")).unwrap();
        std::os::unix::fs::symlink(&theirs, tmp.join(format!("rift-cli-agent-{}", uid.trim())))
            .unwrap();
        let Some(_) = run_hook(
            &tmp,
            "prompt_submit",
            r#"{"session_id":"s1","prompt":"/rift-notify"}"#,
        ) else {
            return;
        };
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep me");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[cfg(unix)] // the hook is a POSIX shell script
    #[test]
    fn a_notify_request_alerts_one_stop_only() {
        let tmp = std::env::temp_dir().join(format!("rift-hook-flag-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let s = r#"{"session_id":"s2","prompt":"fix it and notify me when it's done"}"#;
        let Some(_) = run_hook(&tmp, "prompt_submit", s) else {
            return;
        };
        let stop = r#"{"session_id":"s2","last_assistant_message":"ok"}"#;
        let first = parse(&hook_body(&run_hook(&tmp, "stop", stop).unwrap()))
            .unwrap()
            .unwrap();
        assert!(first.notify);
        let again = parse(&hook_body(&run_hook(&tmp, "stop", stop).unwrap()))
            .unwrap()
            .unwrap();
        assert!(!again.notify);
        // the session ended first: the flag went with it
        run_hook(&tmp, "prompt_submit", s).unwrap();
        let end = parse(&hook_body(&run_hook(&tmp, "session_end", stop).unwrap()))
            .unwrap()
            .unwrap();
        assert_eq!(end.event, Event::SessionEnd);
        let after = parse(&hook_body(&run_hook(&tmp, "stop", stop).unwrap()))
            .unwrap()
            .unwrap();
        assert!(!after.notify);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[cfg(unix)] // the hook is a POSIX shell script
    #[test]
    fn the_hooks_message_fits_the_osc_bound_whatever_the_text() {
        let tmp = std::env::temp_dir().join(format!("rift-hook-size-{}", std::process::id()));
        std::fs::create_dir_all(&tmp).unwrap();
        // control characters escape to six bytes each in JSON
        let ctl = "\\u0001".repeat(1000);
        let input = format!(
            r#"{{"session_id":"{ctl}","cwd":"/{ctl}","last_assistant_message":"{ctl}","error":"{ctl}"}}"#
        );
        let Some(out) = run_hook(&tmp, "stop_failure", &input) else {
            return;
        };
        let body = hook_body(&out);
        assert!(body.len() + 32 < 4096, "{} bytes", body.len());
        assert!(parse(&body).unwrap().is_some());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_failed_turn_shows_its_error_not_the_last_answer() {
        let body = r#"{"agent":"claude","event":"stop_failure","response":"Fixed the form.","error":"rate_limit"}"#;
        let m = parse(body).unwrap().unwrap();
        assert_eq!(m.alert_text(), "rate_limit");
        let body = r#"{"agent":"claude","event":"stop","response":"Fixed the form."}"#;
        assert_eq!(
            parse(body).unwrap().unwrap().alert_text(),
            "Fixed the form."
        );
        let body = r#"{"agent":"claude","event":"stop_failure","response":"Old answer"}"#;
        assert_eq!(parse(body).unwrap().unwrap().alert_text(), "Old answer");
        let body = r#"{"agent":"claude","event":"stop_failure"}"#;
        assert_eq!(parse(body).unwrap().unwrap().alert_text(), "Error.");
        let body = r#"{"agent":"codex","event":"permission_request"}"#;
        assert_eq!(
            parse(body).unwrap().unwrap().alert_text(),
            "Wants your approval"
        );
    }
}
