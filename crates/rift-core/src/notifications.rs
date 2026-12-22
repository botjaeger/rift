//! Notification preferences (`[notifications]` in config.toml), sound
//! lookup, and recognizing coding agents (Claude Code, Codex, …) and what
//! their terminal notifications mean.
//!
//! Every alert-worthy event lands in the notifications inbox regardless of
//! these switches; the switches decide whether it also raises an in-window
//! toast (Rift focused, pane out of view), a desktop notification (Rift
//! in the background) and a sound.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// `[notifications]` table (Warp's Settings → Notifications).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Notifications {
    /// Master switch for toasts, desktop notifications and sounds.
    pub enabled: bool,
    /// A command failed in a pane out of view.
    pub command_failed: bool,
    /// A coding agent (Claude Code, Codex, …) finished its task.
    pub agent_task_completed: bool,
    /// A program asked for attention: OSC 9/777/99, an agent waiting for
    /// input or approval.
    pub needs_attention: bool,
    /// A running command shows a password prompt.
    pub password_prompt: bool,
    /// Notification cards for out-of-view panes while Rift is focused
    /// (Rift's own cards always show).
    pub toasts: bool,
    /// Seconds a toast stays (hovering keeps it).
    pub toast_secs: u64,
    pub play_sound: bool,
    /// `default`, `none`, a sound name (`Glass`, `Hero`, a file stem in
    /// `~/Library/Sounds`) or a path to an audio file.
    pub sound: String,
    /// Per-event overrides; empty = `sound`.
    pub sound_finished: String,
    pub sound_failed: String,
    pub sound_attention: String,
}

impl Default for Notifications {
    fn default() -> Self {
        Notifications {
            enabled: true,
            command_failed: true,
            agent_task_completed: true,
            needs_attention: true,
            password_prompt: true,
            toasts: true,
            toast_secs: 8,
            play_sound: true,
            sound: "default".into(),
            sound_finished: String::new(),
            sound_failed: String::new(),
            sound_attention: String::new(),
        }
    }
}

/// What an alert reports (sound and switch selection).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// A long command or an agent's task finished.
    Finished,
    Failed,
    /// Needs you: a program notification, an agent waiting, a password.
    Attention,
}

impl Notifications {
    /// The configured sound value for `event` (override, else the default).
    pub fn sound_setting(&self, event: Event) -> &str {
        let specific = match event {
            Event::Finished => &self.sound_finished,
            Event::Failed => &self.sound_failed,
            Event::Attention => &self.sound_attention,
        };
        if specific.trim().is_empty() {
            &self.sound
        } else {
            specific
        }
    }

    /// Seconds a toast stays, clamped to 2–60.
    pub fn toast_duration(&self) -> std::time::Duration {
        std::time::Duration::from_secs(self.toast_secs.clamp(2, 60))
    }
}

/// Directories searched for named sounds, most specific first.
pub fn sound_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = crate::sys::home_os().map(PathBuf::from) {
        dirs.push(home.join("Library/Sounds"));
        dirs.push(home.join(".local/share/sounds"));
    }
    if cfg!(windows)
        && let Some(root) = std::env::var_os("SystemRoot")
    {
        dirs.push(PathBuf::from(root).join("Media"));
    }
    dirs.push(PathBuf::from("/System/Library/Sounds"));
    dirs.push(PathBuf::from("/usr/share/sounds/freedesktop/stereo"));
    dirs
}

const AUDIO_EXT: [&str; 7] = ["aiff", "aif", "wav", "caf", "mp3", "m4a", "oga"];

fn is_audio(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| AUDIO_EXT.contains(&e.to_ascii_lowercase().as_str()))
}

/// Platform sound for `default`: macOS system sounds, freedesktop on Linux,
/// `%SystemRoot%\Media` on Windows.
fn default_name(event: Event) -> &'static [&'static str] {
    match event {
        Event::Finished => &["Glass", "complete", "Windows Notify System Generic"],
        Event::Failed => &["Basso", "dialog-error", "Windows Error"],
        Event::Attention => &["Ping", "message-new-instant", "Windows Notify Messaging"],
    }
}

/// Resolve a sound setting to a file: `none` → None, `default` → the
/// platform sound for `event`, a name → first `<dir>/<name>.<ext>`, a path
/// (`/…`, `~/…`) → that file if it exists.
pub fn resolve_sound(value: &str, event: Event, dirs: &[PathBuf]) -> Option<PathBuf> {
    let v = value.trim();
    if v.eq_ignore_ascii_case("none") {
        return None;
    }
    // a path: `/…`, `~/…`, and on Windows `C:\…` too
    if v.contains('/') || Path::new(v).is_absolute() {
        let path = match (v.strip_prefix("~/"), crate::sys::home_os()) {
            (Some(rest), Some(h)) => PathBuf::from(h).join(rest),
            _ => PathBuf::from(v),
        };
        return path.is_file().then_some(path);
    }
    let names: Vec<&str> = if v.is_empty() || v.eq_ignore_ascii_case("default") {
        default_name(event).to_vec()
    } else {
        vec![v]
    };
    for name in names {
        for dir in dirs {
            for ext in AUDIO_EXT {
                let p = dir.join(format!("{name}.{ext}"));
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    None
}

/// Sound names offered in Settings: `default`, `none`, then every audio
/// file stem in `dirs` (deduplicated, in directory order, sorted within).
pub fn available_sounds(dirs: &[PathBuf]) -> Vec<String> {
    let mut out = vec!["default".to_string(), "none".to_string()];
    for dir in dirs {
        let Ok(rd) = std::fs::read_dir(dir) else {
            continue;
        };
        let mut names: Vec<String> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file() && is_audio(p))
            .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
            .collect();
        names.sort_by_key(|n| n.to_lowercase());
        for n in names {
            if !out.iter().any(|o| o.eq_ignore_ascii_case(&n)) {
                out.push(n);
            }
        }
    }
    out
}

/// A coding agent's terminal title says it is idle at its own prompt:
/// Claude Code titles itself `✳ …` while waiting and leads with a spinner
/// frame while it works; Gemini CLI uses `◇ Ready …` / `✦ …`.
pub fn agent_title_idle(title: &str) -> bool {
    let t = title.trim_start();
    t.starts_with('✳') || t.starts_with("◇")
}

/// A coding agent's title while it works: Claude Code leads with a
/// half-filled circle (◐ ◓ ◑ ◒), Codex with a braille spinner frame, Gemini
/// CLI with `✦`.
pub fn agent_title_working(title: &str) -> bool {
    title.trim_start().starts_with(|c: char| {
        matches!(c, '◐' | '◓' | '◑' | '◒' | '✦') || ('\u{2800}'..='\u{28FF}').contains(&c)
    })
}

/// A coding agent's own "waiting for your input" notice: Claude Code
/// sends it after a minute at its prompt (`idle_prompt`). It asks nothing:
/// the turn already ended, so it is no request.
pub fn agent_idle_notice(text: &str) -> bool {
    text.to_lowercase().contains("is waiting for your input")
}

/// A coding agent's name for its session: its title without the leading
/// status mark (`✳`, `◇`, `✦`, a half-filled circle or a braille spinner
/// frame).
pub fn agent_session_title(title: &str) -> &str {
    let t = title.trim_start();
    t.strip_prefix(|c: char| {
        matches!(c, '✳' | '◇' | '✦' | '◐' | '◓' | '◑' | '◒')
            || ('\u{2800}'..='\u{28FF}').contains(&c)
    })
    .unwrap_or(t)
    .trim()
}

/// `agent`, running in a pane titled `title`, is idle at its own prompt.
/// No standard says a program is busy: a coding agent works only while its
/// title says so (`agent_title_working`). Codex titles itself with the bare
/// project name while waiting, OpenCode always `OC | session`.
pub fn agent_idle(agent: Option<Agent>, title: &str) -> bool {
    agent_title_idle(title) || (agent.is_some() && !agent_title_working(title))
}

/// A coding agent running in a pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Agent {
    ClaudeCode,
    Codex,
    OpenCode,
    Gemini,
    /// Google's Antigravity CLI (`agy`): sets no title or progress, so its
    /// work shows only as output (`Agent::titles_its_state`).
    Antigravity,
}

impl Agent {
    pub fn name(self) -> &'static str {
        match self {
            Agent::ClaudeCode => "Claude Code",
            Agent::Codex => "Codex",
            Agent::OpenCode => "OpenCode",
            Agent::Gemini => "Gemini CLI",
            Agent::Antigravity => "Antigravity",
        }
    }

    /// The agent's title says when it works (`agent_title_working`); one
    /// that never does is working only while its screen changes.
    pub fn titles_its_state(self) -> bool {
        !matches!(self, Agent::Antigravity)
    }

    /// Agent whose name a notification's title is (`Claude Code`, `Codex`,
    /// …; case-insensitive): an agent run through a wrapper whose command
    /// line does not name it still says who it is when it notifies.
    pub fn from_notification_title(title: &str) -> Option<Agent> {
        let t = title.trim();
        [
            Agent::ClaudeCode,
            Agent::Codex,
            Agent::OpenCode,
            Agent::Gemini,
            Agent::Antigravity,
        ]
        .into_iter()
        .find(|a| a.name().eq_ignore_ascii_case(t))
    }

    /// Agent behind a command line: the program word of any of its
    /// `;` / `&&` / `||` / `|` parts (quotes and backslashes respected),
    /// after `VAR=value` assignments, `sudo`/`doas`/`nohup`/`env`/`nice`/
    /// `caffeinate`/`exec`/… and their options (with their values),
    /// `npx`/`bunx`/`pnpm dlx` and their flags, and any directory prefix;
    /// inside `sh -c '…'` (any common shell) and `env -S '…'`.
    pub fn from_command(command: &str) -> Option<Agent> {
        split_commands(command)
            .iter()
            .find_map(|words| Self::from_simple_command(words))
    }

    fn from_simple_command(words: &[String]) -> Option<Agent> {
        let mut words = words.iter().map(String::as_str).peekable();
        // the prefix command whose `-flags` precede the program
        let mut prefix: Option<&str> = None;
        let program = loop {
            let w = words.next()?;
            if let Some(p) = prefix
                && w.starts_with('-')
            {
                if w == "--" {
                    prefix = None;
                } else if p == "env" && matches!(w, "-S" | "--split-string") {
                    return Self::from_command(words.next()?);
                } else if let Some(line) = w.strip_prefix("--split-string=").filter(|_| p == "env")
                {
                    return Self::from_command(line);
                } else if crate::shell_env::prefix_option_takes_value(p, w) {
                    words.next();
                }
                continue;
            }
            if is_assignment(w) {
                continue;
            }
            if matches!(w, "pnpm" | "yarn") && words.peek() == Some(&"dlx") {
                words.next();
                prefix = Some("npx");
                continue;
            }
            // `sh -c '…'`, `bash -lc '…'`: the agent is in the script
            let shell = w.rsplit('/').next().unwrap_or(w);
            if matches!(shell, "sh" | "bash" | "zsh" | "dash" | "ksh" | "fish") {
                while let Some(flag) = words.next() {
                    if !(flag.starts_with('-') || flag.starts_with('+')) || flag == "--" {
                        break;
                    }
                    if flag.starts_with('-') && !flag.starts_with("--") && flag.contains('c') {
                        return Self::from_command(words.next()?);
                    }
                    // `-o pipefail`, `+O extglob`: the option's name follows
                    if matches!(flag, "-o" | "+o" | "-O" | "+O") {
                        words.next();
                    }
                }
                return None;
            }
            // `command -v claude` looks the program up; it does not run it
            if w == "command"
                && words
                    .peek()
                    .is_some_and(|n| n.starts_with('-') && n.contains(['v', 'V']))
            {
                return None;
            }
            if matches!(
                w,
                "sudo"
                    | "doas"
                    | "nohup"
                    | "env"
                    | "nice"
                    | "caffeinate"
                    | "stdbuf"
                    | "setsid"
                    | "npx"
                    | "bunx"
                    | "pnpx"
                    | "exec"
                    | "command"
                    | "time"
            ) {
                prefix = Some(w);
                continue;
            }
            break w;
        };
        let base = program.rsplit('/').next().unwrap_or(program);
        let base = base.split('@').next().unwrap_or(base);
        match base {
            "claude" | "claude-code" => Some(Agent::ClaudeCode),
            "codex" => Some(Agent::Codex),
            "opencode" => Some(Agent::OpenCode),
            "gemini" => Some(Agent::Gemini),
            "agy" | "antigravity" => Some(Agent::Antigravity),
            _ => None,
        }
    }
}

/// `NAME=value` (shell variable assignment).
fn is_assignment(w: &str) -> bool {
    w.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty()
            && !name.starts_with(|c: char| c.is_ascii_digit())
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

/// Split a command line into simple commands at unquoted `;`, `&`, `|`
/// and newlines, each a list of words with quotes and backslash escapes
/// removed. Empty commands are dropped.
fn split_commands(line: &str) -> Vec<Vec<String>> {
    let mut commands: Vec<Vec<String>> = Vec::new();
    let mut words: Vec<String> = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let mut quote: Option<char> = None;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some('\''), '\'') => quote = None,
            (Some('\''), _) => word.push(c),
            (Some('"'), '"') => quote = None,
            (Some('"'), '\\') => match chars.next() {
                Some(n @ ('"' | '\\' | '$' | '`')) => word.push(n),
                Some(n) => {
                    word.push('\\');
                    word.push(n);
                }
                None => word.push('\\'),
            },
            (Some(_), _) => word.push(c),
            (None, '\'' | '"') => {
                quote = Some(c);
                in_word = true;
            }
            (None, '\\') => {
                if let Some(n) = chars.next() {
                    word.push(n);
                }
                in_word = true;
            }
            (None, ';' | '&' | '|' | '\n') | (None, ' ' | '\t') => {
                if in_word {
                    words.push(std::mem::take(&mut word));
                    in_word = false;
                }
                if !matches!(c, ' ' | '\t') && !words.is_empty() {
                    commands.push(std::mem::take(&mut words));
                }
            }
            (None, _) => {
                word.push(c);
                in_word = true;
            }
        }
    }
    if in_word {
        words.push(word);
    }
    if !words.is_empty() {
        commands.push(words);
    }
    commands
}

/// What a terminal notification's text means (Warp's Complete / Request /
/// Error), from the wording agents use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Meaning {
    Complete,
    Request,
    Error,
    Info,
}

/// Phrases are matched as whole words ("incomplete" is not "complete"),
/// and a negated one does not count ("no errors", "This is not an error",
/// "Not done yet", "No approval needed", "no input required").
/// Order: an explicit request phrase, then an error word, then a bare
/// request word ("Grant permission?"), then a completion word.
pub fn classify(text: &str) -> Meaning {
    let t = text.to_lowercase().replace('’', "'");
    let has = |phrases: &[&str]| {
        phrases
            .iter()
            .any(|p| phrase_at(&t, p).any(|at| !negated(&t[..at])))
    };
    let has_error = has(&[
        "permission denied",
        "access denied",
        "denied",
        "failed",
        "failure",
        "failures",
        "error",
        "errors",
        "errored",
    ]);
    if has(&[
        "approval requested",
        "needs your permission",
        "requires your approval",
        "waiting for your input",
        "waiting for input",
        "input required",
        "needs your",
        "requires your",
        "please confirm",
        "confirm?",
        "confirmation required",
    ]) {
        Meaning::Request
    } else if has_error {
        Meaning::Error
    } else if has(&["permission", "approval", "approve"]) {
        Meaning::Request
    } else if has(&[
        "complete",
        "completed",
        "finished",
        "done",
        "turn ended",
        "task ended",
    ]) {
        Meaning::Complete
    } else {
        Meaning::Info
    }
}

/// Byte offsets where `phrase` occurs in `text` as whole words: no
/// alphanumeric character directly before or after it.
fn phrase_at<'a>(text: &'a str, phrase: &'a str) -> impl Iterator<Item = usize> + 'a {
    let word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    text.match_indices(phrase).filter_map(move |(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + phrase.len()..].chars().next();
        let edge_ok = |edge: Option<char>, inner: Option<char>| !(word(edge) && word(inner));
        (edge_ok(before, phrase.chars().next()) && edge_ok(after, phrase.chars().next_back()))
            .then_some(at)
    })
}

/// `prefix` (the lowercased text before a phrase) carries a negation within
/// the three words before it, in the same clause: "no", "not", "never",
/// "0", "zero", "without", or a "…n't" word ("no test failures", "is not
/// an error", "isn't done").
fn negated(prefix: &str) -> bool {
    if !prefix.ends_with(char::is_whitespace) {
        return false;
    }
    let clause = prefix
        .rsplit(['.', ',', ';', ':', '!', '?', '(', ')'])
        .next()
        .unwrap_or("");
    clause.split_whitespace().rev().take(3).any(|w| {
        matches!(
            w,
            "no" | "not" | "never" | "0" | "zero" | "without" | "cannot"
        ) || w.ends_with("n't")
    })
}

/// A password prompt at the end of the cursor line (`Password:`,
/// `[sudo] password for me:`, `Enter passphrase for key '…':`).
/// The line ends with a colon (`:` or `：`, spaces after it allowed) and the
/// word comes near that end: at most three words after it, a quoted part
/// (`'…'`) counting as none. A question that mentions a password ("how do I
/// reset the password?") is not one.
pub fn looks_like_password_prompt(line: &str) -> bool {
    let t = line.trim_end().to_lowercase();
    let Some(body) = t.strip_suffix(':').or_else(|| t.strip_suffix('：')) else {
        return false;
    };
    if t.chars().count() >= 200 {
        return false;
    }
    ["password", "passphrase", "passcode", "pin for"]
        .iter()
        .filter_map(|w| body.rfind(w).map(|i| &body[i + w.len()..]))
        .any(|after| {
            // a quoted part (a key's path, a user@host) is one name
            let mut words = 0;
            for (i, part) in after.split('\'').enumerate() {
                if i % 2 == 0 {
                    words += part.split_whitespace().count();
                }
            }
            words <= 3
        })
}

/// Whether a pane's foreground job can be an agent reattached under its
/// version number ("2.1.296"), or is not known; a named program is itself.
pub fn job_may_be_reattached_agent(job: Option<&str>) -> bool {
    job.is_none_or(|j| j.starts_with(|c: char| c.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_named_job_is_never_a_reattached_agent() {
        assert!(job_may_be_reattached_agent(None));
        assert!(job_may_be_reattached_agent(Some("2.1.296")));
        assert!(!job_may_be_reattached_agent(Some("bash")));
    }

    #[test]
    fn agent_titles_tell_idle_from_working() {
        assert!(agent_title_idle("✳ Claude Code"));
        assert!(agent_title_idle(" ◇  Ready (shift)"));
        assert!(!agent_title_idle("⠐ Claude Code"));
        assert!(!agent_title_idle("✦  Working…"));
        assert!(!agent_title_idle("vim main.rs"));
        assert!(!agent_title_idle(""));
        for working in [
            "◐ Command+V image paste",
            "◑ #560 sweep",
            "◓ x",
            "◒ x",
            "⠋ project",
        ] {
            assert!(agent_title_working(working), "{working}");
        }
        for not in ["✳ Claude Code", "vim main.rs", "rift-owner@host", ""] {
            assert!(!agent_title_working(not), "{not}");
        }
        assert_eq!(
            agent_session_title("✳ Code changes overview"),
            "Code changes overview"
        );
        assert_eq!(agent_session_title(" ◇  Ready (shift)"), "Ready (shift)");
        assert_eq!(agent_session_title("◑ #560 sweep"), "#560 sweep");
        assert_eq!(agent_session_title("⠋ project"), "project");
        assert_eq!(agent_session_title("RIFT"), "RIFT");
    }

    #[test]
    fn codex_is_idle_unless_its_title_spins() {
        let codex = Some(Agent::Codex);
        assert!(agent_idle(codex, "shift"));
        assert!(!agent_idle(codex, "⠋ shift"));
        // other programs keep spinning whatever their title says
        assert!(!agent_idle(None, "shift"));
        // an agent without a working mark is idle: OpenCode never shows one
        assert!(agent_idle(Some(Agent::OpenCode), "OC | Project opinion"));
        assert!(agent_idle(Some(Agent::ClaudeCode), "Claude Code"));
        assert!(!agent_idle(Some(Agent::Gemini), "✦ Thinking"));
        assert!(!agent_idle(Some(Agent::ClaudeCode), "⠐ Claude Code"));
        assert!(agent_idle(Some(Agent::ClaudeCode), "✳ Claude Code"));
    }

    #[test]
    fn defaults_and_partial_table() {
        let n: Notifications = toml::from_str("toast_secs = 3\nsound = \"Hero\"").unwrap();
        assert_eq!(n.toast_secs, 3);
        assert!(n.enabled && n.needs_attention && n.play_sound);
        assert_eq!(n.sound_setting(Event::Failed), "Hero");
        let n = Notifications {
            sound_failed: "Basso".into(),
            ..n
        };
        assert_eq!(n.sound_setting(Event::Failed), "Basso");
        assert_eq!(n.sound_setting(Event::Finished), "Hero");
        assert_eq!(n.toast_duration().as_secs(), 3);
        let n = Notifications { toast_secs: 0, ..n };
        assert_eq!(n.toast_duration().as_secs(), 2);
    }

    #[test]
    fn sound_resolution() {
        let dir = std::env::temp_dir().join(format!("rift-sounds-{}", std::process::id()));
        let user = dir.join("user");
        let sys = dir.join("sys");
        std::fs::create_dir_all(&user).unwrap();
        std::fs::create_dir_all(&sys).unwrap();
        std::fs::write(sys.join("Glass.aiff"), b"x").unwrap();
        std::fs::write(sys.join("Basso.aiff"), b"x").unwrap();
        std::fs::write(user.join("Chime.wav"), b"x").unwrap();
        std::fs::write(user.join("notes.txt"), b"x").unwrap();
        let dirs = vec![user.clone(), sys.clone()];

        assert_eq!(resolve_sound("none", Event::Finished, &dirs), None);
        assert_eq!(
            resolve_sound("default", Event::Finished, &dirs),
            Some(sys.join("Glass.aiff"))
        );
        assert_eq!(
            resolve_sound("default", Event::Failed, &dirs),
            Some(sys.join("Basso.aiff"))
        );
        // no Ping in the fixture: default for attention finds nothing
        assert_eq!(resolve_sound("default", Event::Attention, &dirs), None);
        assert_eq!(
            resolve_sound("Chime", Event::Attention, &dirs),
            Some(user.join("Chime.wav"))
        );
        assert_eq!(resolve_sound("Missing", Event::Attention, &dirs), None);
        let path = user.join("Chime.wav");
        assert_eq!(
            resolve_sound(&path.to_string_lossy(), Event::Finished, &[]),
            Some(path)
        );
        assert_eq!(
            available_sounds(&dirs),
            vec!["default", "none", "Chime", "Basso", "Glass"]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn agents_from_commands() {
        assert_eq!(Agent::from_command("claude"), Some(Agent::ClaudeCode));
        assert_eq!(
            Agent::from_command("FOO=1 /opt/homebrew/bin/claude --resume"),
            Some(Agent::ClaudeCode)
        );
        assert_eq!(Agent::from_command("npx codex exec hi"), Some(Agent::Codex));
        assert_eq!(
            Agent::from_command("bunx opencode@latest"),
            Some(Agent::OpenCode)
        );
        assert_eq!(Agent::from_command("gemini"), Some(Agent::Gemini));
        assert_eq!(Agent::from_command("agy"), Some(Agent::Antigravity));
        assert_eq!(Agent::from_command("agy -c"), Some(Agent::Antigravity));
        assert!(!Agent::Antigravity.titles_its_state());
        assert_eq!(
            Agent::from_command("cd repo && claude -p 'fix it'"),
            Some(Agent::ClaudeCode)
        );
        assert_eq!(
            Agent::from_command("export PATH=/x:$PATH; codex"),
            Some(Agent::Codex)
        );
        assert_eq!(Agent::from_command("git commit -m claude"), None);
        assert_eq!(Agent::from_command("command -v claude"), None);
        assert_eq!(Agent::from_command("command -V codex"), None);
        assert_eq!(
            Agent::from_command("command claude"),
            Some(Agent::ClaudeCode)
        );
        assert_eq!(Agent::from_command(""), None);
        // separators inside quotes or escaped do not split
        assert_eq!(Agent::from_command("echo \"a; claude go\""), None);
        assert_eq!(Agent::from_command("echo 'a | codex'"), None);
        assert_eq!(Agent::from_command("echo a\\; claude"), None);
        // prefix commands and their flags
        assert_eq!(Agent::from_command("sudo claude"), Some(Agent::ClaudeCode));
        assert_eq!(
            Agent::from_command("nohup env -i FOO=1 gemini"),
            Some(Agent::Gemini)
        );
        assert_eq!(Agent::from_command("npx -y codex"), Some(Agent::Codex));
        assert_eq!(
            Agent::from_command("pnpm dlx --silent opencode"),
            Some(Agent::OpenCode)
        );
        assert_eq!(
            Agent::from_command("\"claude\" -c"),
            Some(Agent::ClaudeCode)
        );
        // wrappers, with the options that take a value
        for line in [
            "nice -n 5 claude",
            "caffeinate -i claude",
            "caffeinate -t 3600 claude",
            "doas -u me claude",
            "env -S 'FOO=1 claude --resume'",
            "env --split-string='claude'",
            "sh -c 'claude -p hi'",
            "/bin/bash -lc \"cd x && claude\"",
            "sudo zsh -c claude",
            "bash -o pipefail -c claude",
            "zsh +o nomatch -c 'claude'",
            "stdbuf -o L claude",
        ] {
            assert_eq!(Agent::from_command(line), Some(Agent::ClaudeCode), "{line}");
        }
        // a shell running a script file, or a value mistaken for the program
        assert_eq!(Agent::from_command("bash claude.sh"), None);
        assert_eq!(Agent::from_command("sh -c 'echo claude'"), None);
        assert_eq!(Agent::from_command("nice -n claude"), None);
    }

    #[test]
    fn agents_from_notification_titles() {
        assert_eq!(
            Agent::from_notification_title(" claude code "),
            Some(Agent::ClaudeCode)
        );
        assert_eq!(Agent::from_notification_title("Codex"), Some(Agent::Codex));
        assert_eq!(
            Agent::from_notification_title("Gemini CLI"),
            Some(Agent::Gemini)
        );
        assert_eq!(Agent::from_notification_title("Build"), None);
        assert_eq!(Agent::from_notification_title("Claude Code is done"), None);
    }

    #[test]
    fn meanings_by_whole_words() {
        let cases = [
            ("Permission denied (publickey)", Meaning::Error),
            ("Access denied", Meaning::Error),
            ("Confirmation complete", Meaning::Complete),
            ("Task completed", Meaning::Complete),
            ("No errors found", Meaning::Info),
            ("Lint passed with 0 errors", Meaning::Info),
            ("Finished without errors", Meaning::Complete),
            ("No errors, 2 failures", Meaning::Error),
            ("Completed, no test failures", Meaning::Complete),
            ("Done with zero lint errors", Meaning::Complete),
            ("Task abandoned", Meaning::Info),
            ("Build incomplete", Meaning::Info),
            ("Terror alert", Meaning::Info),
            ("Please confirm the deploy", Meaning::Request),
            ("Deploy to prod, confirm?", Meaning::Request),
            ("Confirmation required", Meaning::Request),
            ("Requires your approval: rm -rf", Meaning::Request),
            // negations, for every kind of word
            ("This is not an error", Meaning::Info),
            ("Not done yet", Meaning::Info),
            ("No approval needed", Meaning::Info),
            ("No input required", Meaning::Info),
            ("The build didn't fail", Meaning::Info),
            ("It isn’t finished", Meaning::Info),
            ("Never failed once, done", Meaning::Complete),
            ("Not slow, but failed", Meaning::Error),
        ];
        for (text, want) in cases {
            assert_eq!(classify(text), want, "{text}");
        }
    }

    #[test]
    fn meanings() {
        assert_eq!(
            classify("Claude needs your permission to use Bash"),
            Meaning::Request
        );
        assert_eq!(
            classify("Claude is waiting for your input"),
            Meaning::Request
        );
        // an agent's minute-idle notice asks nothing
        assert!(agent_idle_notice(
            "Claude Code Claude is waiting for your input"
        ));
        assert!(!agent_idle_notice(
            "Claude needs your permission to use Bash"
        ));
        assert_eq!(
            classify("Approval requested: rm -rf build"),
            Meaning::Request
        );
        // each keyword on its own, so dropping one fails here
        assert_eq!(classify("Grant permission to edit?"), Meaning::Request);
        assert_eq!(classify("Agent turn complete: fixed it"), Meaning::Complete);
        assert_eq!(classify("Build failed"), Meaning::Error);
        // a request wins over an error word in the same text
        assert_eq!(classify("Approval requested after error"), Meaning::Request);
        assert_eq!(classify("hello"), Meaning::Info);
    }

    #[test]
    fn password_prompts() {
        assert!(looks_like_password_prompt("Password:"));
        assert!(looks_like_password_prompt("[sudo] password for me: "));
        assert!(looks_like_password_prompt(
            "Enter passphrase for key '/Users/me/.ssh/id_ed25519':"
        ));
        assert!(!looks_like_password_prompt("password reset done"));
        assert!(!looks_like_password_prompt("$ echo password"));
        assert!(looks_like_password_prompt("[sudo] password for x:"));
        assert!(looks_like_password_prompt("Enter passphrase for key '/k':"));
        assert!(looks_like_password_prompt("me@host's password: "));
        assert!(looks_like_password_prompt("パスワード password："));
        assert!(looks_like_password_prompt("Enter PIN for 'YubiKey':"));
        // text typed into an agent's input box, a question, a sentence
        assert!(!looks_like_password_prompt("how do I reset the password?"));
        assert!(!looks_like_password_prompt(
            "> what should the password policy say about rotation and reuse:"
        ));
        assert!(!looks_like_password_prompt(
            "the password is stored in the keychain:"
        ));
        assert!(!looks_like_password_prompt("Password? "));
    }
}
