//! Asks the tools for their sign-in and their limits. Each run has a time
//! limit, a bounded answer and no terminal, and ends by its own handle.
//! Nothing a tool prints goes to the log.

use rift_core::ai_limits::{self, MAX_ANSWER, Problem, Provider, Who, Window};
use rift_core::shell_env::ShellKind;
use rift_core::{shell_quote, sys};
use serde_json::{Value, json};
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Output, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError, sync_channel};
use std::time::{Duration, Instant};

const OPENCODE_URL: &str = "https://opencode.ai/inference/go/v1/usage";

/// How long each tool may take.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub claude: Duration,
    pub codex: Duration,
    pub antigravity: Duration,
    pub opencode: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            claude: Duration::from_secs(20),
            codex: Duration::from_secs(20),
            antigravity: Duration::from_secs(30),
            opencode: Duration::from_secs(10),
        }
    }
}

/// Where the tools are and what they start with.
#[derive(Debug, Clone)]
pub struct Tools {
    /// The user's home folder.
    pub home: PathBuf,
    /// An empty folder they run in: no project's settings apply.
    pub empty: PathBuf,
    /// The `PATH` to look on; `None`: the shell's, as its probe told it.
    pub path: Option<OsString>,
    /// Another `curl` than the system's (tests).
    pub curl: Option<PathBuf>,
    /// Another environment than Rift's own (tests).
    pub env: Option<Vec<(String, String)>>,
    pub limits: Limits,
}

/// What the user types to sign in to Claude Code: a program with changes to
/// its environment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginCommand {
    pub program: String,
    pub args: Vec<String>,
    /// Variables it gets.
    pub set: Vec<(String, String)>,
    /// Variables it must not see: they stand for another sign-in.
    pub unset: Vec<String>,
}

impl LoginCommand {
    /// The command line for a shell of `kind`; `None` when that shell cannot
    /// write it.
    pub fn line(&self, kind: ShellKind) -> Option<String> {
        let q = |s: &str| shell_quote::quote(kind, s);
        let mut words = vec![q(&self.program)?];
        for a in &self.args {
            words.push(q(a)?);
        }
        let run = words.join(" ");
        let mut out = Vec::new();
        Some(match kind {
            ShellKind::PowerShell => {
                for name in &self.unset {
                    out.push(format!("Remove-Item Env:{name} -ErrorAction Ignore; "));
                }
                for (name, value) in &self.set {
                    // (always in quotes: a bare word would be a command)
                    out.push(format!("$env:{name} = '{}'; ", value.replace('\'', "''")));
                }
                format!("{}& {run}", out.concat())
            }
            ShellKind::Cmd => {
                for name in &self.unset {
                    out.push(format!("set \"{name}=\" & "));
                }
                for (name, value) in &self.set {
                    q(value)?;
                    out.push(format!("set \"{name}={value}\" & "));
                }
                format!("{}{run}", out.concat())
            }
            ShellKind::Zsh | ShellKind::Bash | ShellKind::Fish => {
                for name in &self.unset {
                    out.push(format!("-u {name} "));
                }
                for (name, value) in &self.set {
                    out.push(format!("{name}={} ", q(value)?));
                }
                format!("env {}{run}", out.concat())
            }
        })
    }
}

/// Variables with which Claude Code uses another sign-in than its folder's,
/// also when only the shell's own files set them.
const CLAUDE_SIGN_INS: [&str; 4] = [
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "ANTHROPIC_BASE_URL",
    "CLAUDE_CODE_OAUTH_TOKEN",
];

/// Claude Code's own question about its limits, as its SDK asks it: no reply
/// of a model, no hook or tool server of the user, and no session file.
const CLAUDE_ASK: [&str; 10] = [
    "-p",
    "--setting-sources",
    "",
    "--strict-mcp-config",
    "--no-session-persistence",
    "--input-format",
    "stream-json",
    "--output-format",
    "stream-json",
    "--verbose",
];

fn text(bytes: &[u8]) -> std::borrow::Cow<'_, str> {
    String::from_utf8_lossy(bytes)
}

/// The words of `said`, each with a space on both sides.
fn words_of(said: &str) -> String {
    let said = said.to_lowercase();
    let words = said.split(|c: char| !c.is_alphanumeric());
    let words: Vec<&str> = words.filter(|w| !w.is_empty()).collect();
    format!(" {} ", words.join(" "))
}

/// Whether what a tool said means "you are not signed in". By whole words: a
/// "certificate signed by unknown authority" is a network that fails.
fn asks_to_sign_in(said: &str) -> bool {
    let said = words_of(said);
    let words = [
        "sign in",
        "signed in",
        "signed out",
        "log in",
        "logged in",
        "logged out",
        "login",
        "auth",
        "oauth",
        "authenticate",
        "authenticated",
        "authentication",
        "unauthenticated",
        "unauthorized",
        "401",
    ];
    words.iter().any(|w| said.contains(&format!(" {w} ")))
}

/// Whether what a tool said means that it does not know the question: an
/// "unknown host" is not that.
fn is_old(said: &str) -> bool {
    let said = words_of(said);
    let what = [
        "option",
        "flag",
        "shorthand",
        "argument",
        "command",
        "subcommand",
        "method",
        "variant",
        "request",
        "control request",
    ];
    let not = ["unknown", "unsupported", "unrecognized", "unexpected"];
    said.contains(" not defined ")
        || said.contains(" method not found ")
        || (not.iter()).any(|n| what.iter().any(|w| said.contains(&format!(" {n} {w} "))))
}

impl Tools {
    fn claude_variables(&self) -> Vec<String> {
        let names: Vec<String> = match &self.env {
            Some(e) => e.iter().map(|(k, _)| k.clone()).collect(),
            None => (std::env::vars_os())
                .filter_map(|(k, _)| k.into_string().ok())
                .collect(),
        };
        let mut all: Vec<String> = (names.into_iter())
            .filter(|k| k.starts_with("CLAUDE") || k.starts_with("ANTHROPIC"))
            .filter(|k| (k.bytes()).all(|b| b.is_ascii_alphanumeric() || b == b'_'))
            .chain(CLAUDE_SIGN_INS.map(String::from))
            .collect();
        all.sort();
        all.dedup();
        all
    }

    fn path(&self) -> OsString {
        if let Some(p) = &self.path {
            return p.clone();
        }
        let path = rift_core::completion::shell_path();
        if cfg!(windows) {
            return path;
        }
        // where Homebrew and Claude Code's installer put them, for a probe
        // that told nothing (an app started from the Finder has a short PATH)
        let more = [
            "/opt/homebrew/bin".into(),
            "/usr/local/bin".into(),
            self.home.join(".local/bin"),
        ];
        let all = std::env::split_paths(&path).chain(more);
        std::env::join_paths(all).unwrap_or(path)
    }

    fn find(&self, provider: Provider) -> Option<String> {
        let name = match provider {
            Provider::Claude => "claude",
            Provider::ChatGpt => "codex",
            Provider::Antigravity => "agy",
            // (Rift asks its service itself)
            Provider::OpenCode => return None,
        };
        rift_core::profiles::find_program(name, Some(&self.path()), None)
    }

    pub fn installed(&self, provider: Provider) -> bool {
        self.find(provider).is_some()
    }

    /// The tool of `provider`, for the sign-in in `home` (`None`: its own).
    fn command(&self, provider: Provider, home: Option<&Path>) -> Result<Command, Problem> {
        let program = self.find(provider).ok_or(Problem::Missing)?;
        let _ = ai_limits::private_dir(&self.empty);
        let mut c = Command::new(program);
        if let Some(env) = &self.env {
            c.env_clear().envs(env.iter().cloned());
        }
        // (a script of node's finds it only on the shell's PATH)
        c.env("PATH", self.path()).current_dir(&self.empty);
        match provider {
            Provider::Claude => {
                for name in self.claude_variables() {
                    c.env_remove(name);
                }
                if let Some(h) = home {
                    c.env("CLAUDE_CONFIG_DIR", h);
                }
            }
            Provider::ChatGpt => {
                if let Some(h) = home {
                    c.env_remove("OPENAI_API_KEY").env_remove("CODEX_API_KEY");
                    c.env("CODEX_HOME", h);
                }
            }
            Provider::Antigravity => {
                c.env("AGY_CLI_DISABLE_AUTO_UPDATE", "true");
            }
            Provider::OpenCode => {}
        }
        Ok(c)
    }

    fn run(mut c: Command, input: Option<&[u8]>, limit: Duration) -> Result<Output, Problem> {
        // (one more byte than is read: a longer answer is refused, not cut)
        rift_core::process::output(&mut c, input, limit, MAX_ANSWER + 1)
            .map_err(|_| Problem::NoAnswer)
    }

    /// Who is signed in to Claude Code or Codex in `home`, and the limits.
    pub fn account(&self, provider: Provider, home: Option<&Path>) -> Result<Answer, Problem> {
        match provider {
            Provider::Claude => self.claude(home),
            _ => Codex::start(self, home)?.account(),
        }
    }

    fn claude(&self, home: Option<&Path>) -> Result<Answer, Problem> {
        let mut c = self.command(Provider::Claude, home)?;
        c.args(CLAUDE_ASK);
        let mut claude = Talk::start(c, self.limits.claude)?;
        let who = claude.control("initialize")?;
        let usage = claude.control("get_usage")?;
        claude.end();
        ai_limits::parse_claude(&who, &usage).ok_or(Problem::NoAnswer)
    }

    /// What signs in to Claude Code in `home`.
    pub fn claude_login(&self, home: Option<&Path>) -> Result<LoginCommand, Problem> {
        let program = self.find(Provider::Claude).ok_or(Problem::Missing)?;
        let set = home.map(|h| ("CLAUDE_CONFIG_DIR".into(), h.to_string_lossy().into_owned()));
        let set: Vec<(String, String)> = set.into_iter().collect();
        let mut unset = self.claude_variables();
        unset.retain(|u| !set.iter().any(|(k, _)| k == u));
        Ok(LoginCommand {
            program,
            args: vec!["auth".into(), "login".into()],
            set,
            unset,
        })
    }

    /// End the sign-in in `home`, a folder Rift made and now removes.
    pub fn sign_out(&self, provider: Provider, home: &Path) {
        let args: &[&str] = match provider {
            Provider::Claude => &["auth", "logout"],
            Provider::ChatGpt => &["logout"],
            _ => return,
        };
        if let Ok(mut c) = self.command(provider, Some(home)) {
            c.args(args);
            let _ = Self::run(c, None, self.limits.claude);
        }
    }

    pub fn antigravity(&self) -> Result<Vec<Window>, Problem> {
        let mut c = self.command(Provider::Antigravity, None)?;
        c.args(["usage", "--json"]);
        let out = Self::run(c, None, self.limits.antigravity)?;
        if out.status.success()
            && let Some(w) = ai_limits::parse_antigravity(&text(&out.stdout))
        {
            return some(w);
        }
        let said = text(&out.stderr);
        Err(match () {
            _ if asks_to_sign_in(&said) => Problem::SignIn,
            _ if is_old(&said) => Problem::TooOld,
            _ => Problem::NoAnswer,
        })
    }

    /// OpenCode's limits for `key`. The key goes to `curl` by its input: a
    /// command line can be read by other programs.
    pub fn opencode(&self, key: &str) -> Result<Vec<Window>, Problem> {
        let mut c = match &self.curl {
            Some(p) => Command::new(p),
            None => rift_core::update::system_curl(),
        };
        let secs = self.limits.opencode.as_secs().max(1).to_string();
        c.args(["-sS", "--proto", "=https", "--max-time", &secs])
            .args(["-H", "@-", "-w", "\n%{http_code}", OPENCODE_URL]);
        let header = format!("Authorization: Bearer {key}\n");
        let limit = self.limits.opencode + Duration::from_secs(1);
        let out = Self::run(c, Some(header.as_bytes()), limit)?;
        let out = text(&out.stdout);
        let (body, code) = out.rsplit_once('\n').ok_or(Problem::NoAnswer)?;
        match code.trim() {
            "200" => some(ai_limits::parse_opencode(body).ok_or(Problem::NoAnswer)?),
            "401" => Err(Problem::SignIn),
            "403" => Err(Problem::NoPlan),
            _ => Err(Problem::NoAnswer),
        }
    }
}

fn some(windows: Vec<Window>) -> Result<Vec<Window>, Problem> {
    match windows.is_empty() {
        true => Err(Problem::NoPlan),
        false => Ok(windows),
    }
}

/// Who is signed in, and the limits.
pub type Answer = (Who, Result<Vec<Window>, Problem>);

/// A program that is asked one JSON text per line and answers the same way.
/// It ends with this value.
struct Talk {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<String>,
    /// The start of what it said on stderr, once that is closed.
    said: Receiver<String>,
    until: Instant,
}

impl Drop for Talk {
    fn drop(&mut self) {
        sys::kill_group(&self.child);
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Lines that wait to be read; the tool waits after them.
const MAX_LINES: usize = 64;

/// The lines of `out`; one longer than an answer may be is left out.
fn read_lines(out: impl Read + Send + 'static) -> Receiver<String> {
    let (tx, rx) = sync_channel(MAX_LINES);
    let _ = std::thread::Builder::new()
        .name("ai-tool".into())
        .spawn(move || {
            let mut out = BufReader::new(out);
            let mut long = false;
            loop {
                let mut line = Vec::new();
                let max = MAX_ANSWER as u64 + 1;
                match (&mut out).take(max).read_until(b'\n', &mut line) {
                    Ok(0) | Err(_) => return,
                    Ok(_) => {}
                }
                let whole = line.ends_with(b"\n");
                if whole && !long && tx.send(text(&line).into_owned()).is_err() {
                    return;
                }
                long = !whole;
            }
        });
    rx
}

/// The first 4 KB of `out`, when it is closed; the rest is thrown away.
fn read_start(mut out: impl Read + Send + 'static) -> Receiver<String> {
    let (tx, rx) = sync_channel(1);
    let _ = std::thread::Builder::new()
        .name("ai-tool-err".into())
        .spawn(move || {
            let mut start = Vec::new();
            let _ = (&mut out).take(4096).read_to_end(&mut start);
            let _ = std::io::copy(&mut out, &mut std::io::sink());
            let _ = tx.send(text(&start).into_owned());
        });
    rx
}

impl Talk {
    fn start(mut c: Command, limit: Duration) -> Result<Talk, Problem> {
        c.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = sys::own_group(&mut c)
            .spawn()
            .map_err(|_| Problem::NoAnswer)?;
        let pipes = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let (Some(stdin), Some(out), Some(err)) = pipes else {
            sys::kill_group(&child);
            let _ = child.wait();
            return Err(Problem::NoAnswer);
        };
        Ok(Talk {
            child,
            stdin: Some(stdin),
            lines: read_lines(out),
            said: read_start(err),
            until: Instant::now() + limit,
        })
    }

    fn write(&mut self, v: &Value) -> Result<(), Problem> {
        let sent = (self.stdin.as_mut())
            .is_some_and(|i| writeln!(i, "{v}").and_then(|()| i.flush()).is_ok());
        if sent { Ok(()) } else { Err(self.gone()) }
    }

    /// The first answer that `is` the one waited for; the others go to `rest`.
    fn wait_for(
        &mut self,
        is: impl Fn(&Value) -> bool,
        mut rest: impl FnMut(&Value),
    ) -> Result<Value, Problem> {
        loop {
            let left = self.until.saturating_duration_since(Instant::now());
            // (a line that waits is taken without a wait: one that never
            // stops talking has no more time than one that is silent)
            if left.is_zero() {
                return Err(Problem::NoAnswer);
            }
            let line = match self.lines.recv_timeout(left) {
                Ok(l) => l,
                Err(RecvTimeoutError::Timeout) => return Err(Problem::NoAnswer),
                Err(RecvTimeoutError::Disconnected) => return Err(self.gone()),
            };
            match serde_json::from_str::<Value>(&line) {
                Ok(v) if is(&v) => return Ok(v),
                Ok(v) => rest(&v),
                Err(_) => {}
            }
        }
    }

    /// Why it ended: one that does not know what it was started with says so
    /// (`error: unknown option`, `error: unrecognized subcommand`), but
    /// `error: unable to connect` is no such thing.
    fn gone(&mut self) -> Problem {
        self.stdin = None;
        let left = self.until.saturating_duration_since(Instant::now());
        let said = self.said.recv_timeout(left.min(Duration::from_secs(1)));
        match said.is_ok_and(|s| is_old(&s)) {
            true => Problem::TooOld,
            false => Problem::NoAnswer,
        }
    }

    /// The answer to a control request of Claude Code, as JSON text.
    fn control(&mut self, subtype: &str) -> Result<String, Problem> {
        self.write(&json!({
            "type": "control_request",
            "request_id": subtype,
            "request": {"subtype": subtype},
        }))?;
        let is =
            |v: &Value| v.pointer("/response/request_id").and_then(Value::as_str) == Some(subtype);
        let v = self.wait_for(is, |_| {})?;
        if v.pointer("/response/subtype").and_then(Value::as_str) != Some("error") {
            return Ok(v.to_string());
        }
        let said = v.pointer("/response/error").and_then(Value::as_str);
        Err(match said.unwrap_or("") {
            said if is_old(said) => Problem::TooOld,
            said if asks_to_sign_in(said) => Problem::SignIn,
            _ => Problem::NoAnswer,
        })
    }

    /// Let it end by itself: it may still write a file of its own.
    fn end(mut self) {
        self.stdin = None;
        let until = Instant::now() + Duration::from_secs(2);
        while Instant::now() < until && sys::child_runs(&mut self.child) {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

/// A `codex app-server`.
pub struct Codex {
    talk: Talk,
    limit: Duration,
    asked: u64,
    /// Whether the sign-in worked, once it is over.
    signed_in: Option<bool>,
}

/// How a sign-in ended, if `v` says so; other notifications are not for Rift.
fn sign_in_over(v: &Value) -> Option<bool> {
    let method = v.get("method").and_then(Value::as_str);
    let ok = v.pointer("/params/success").and_then(Value::as_bool);
    (method == Some("account/login/completed")).then_some(ok == Some(true))
}

impl Codex {
    pub fn start(tools: &Tools, home: Option<&Path>) -> Result<Codex, Problem> {
        let mut c = tools.command(Provider::ChatGpt, home)?;
        c.arg("app-server");
        let limit = tools.limits.codex;
        let mut codex = Codex {
            talk: Talk::start(c, limit)?,
            limit,
            asked: 0,
            signed_in: None,
        };
        let version = env!("CARGO_PKG_VERSION");
        let me = json!({"name": "rift", "title": "Rift", "version": version});
        codex.ask("initialize", Some(json!({"clientInfo": me})))?;
        codex.talk.write(&json!({"method": "initialized"}))?;
        Ok(codex)
    }

    /// Who is signed in, and the limits.
    pub fn account(&mut self) -> Result<Answer, Problem> {
        let who = self.who()?;
        let limits = match who {
            Who::Email(_) => self.limits(),
            Who::ApiKey => Err(Problem::NoPlan),
            Who::Nobody => Err(Problem::SignIn),
        };
        Ok((who, limits))
    }

    fn ask_raw(&mut self, method: &str, params: Option<Value>) -> Result<Value, Problem> {
        self.asked += 1;
        let id = self.asked;
        let mut v = json!({"id": id, "method": method});
        if let Some(p) = params {
            v["params"] = p;
        }
        self.talk.write(&v)?;
        // (a request of its own can have the same number)
        let is = |v: &Value| {
            v.get("id").and_then(Value::as_u64) == Some(id) && v.get("method").is_none()
        };
        let over = &mut self.signed_in;
        self.talk
            .wait_for(is, |v| *over = sign_in_over(v).or(*over))
    }

    /// The answer to `method` as JSON text.
    fn ask(&mut self, method: &str, params: Option<Value>) -> Result<String, Problem> {
        let v = self.ask_raw(method, params)?;
        let Some(e) = v.get("error") else {
            return Ok(v.to_string());
        };
        let said = e.get("message").and_then(Value::as_str).unwrap_or("");
        Err(match e.get("code").and_then(Value::as_i64) {
            Some(-32601) => Problem::TooOld,
            _ if asks_to_sign_in(said) => Problem::SignIn,
            _ if is_old(said) => Problem::TooOld,
            _ => Problem::NoAnswer,
        })
    }

    fn who(&mut self) -> Result<Who, Problem> {
        self.talk.until = Instant::now() + self.limit;
        let v = self.ask("account/read", Some(json!({"refreshToken": false})))?;
        ai_limits::parse_codex_account(&v).ok_or(Problem::NoAnswer)
    }

    fn limits(&mut self) -> Result<Vec<Window>, Problem> {
        let v = self.ask("account/rateLimits/read", None)?;
        some(ai_limits::parse_codex_limits(&v).ok_or(Problem::NoAnswer)?)
    }

    /// Start a sign-in: the page to open in the browser, or why not (a
    /// sentence).
    pub fn login(&mut self) -> Result<String, String> {
        self.talk.until = Instant::now() + self.limit;
        let asked = self.ask_raw("account/login/start", Some(json!({"type": "chatgpt"})));
        let v = asked.map_err(|p| p.text(Provider::ChatGpt))?;
        let url = v.pointer("/result/authUrl").and_then(Value::as_str);
        if let Some(url) = url
            && url.starts_with("https://")
            && !url.contains(|c: char| c.is_control() || c.is_whitespace())
        {
            return Ok(url.to_string());
        }
        let said = v.pointer("/error/message").and_then(Value::as_str);
        let said = said.unwrap_or("").to_lowercase();
        Err(match said.contains("in use") || said.contains("1455") {
            true => "Codex did not finish the sign-in: port 1455 is busy. Close the other Codex \
                     sign-in, then try again."
                .into(),
            false if is_old(&said) => Problem::TooOld.text(Provider::ChatGpt),
            false => "Codex did not start the sign-in. Try again.".into(),
        })
    }

    /// Whether the sign-in is over, and how. Does not wait, also not for the
    /// end of what never ends: the rest is for the next look.
    pub fn login_over(&mut self) -> Option<bool> {
        for _ in 0..MAX_LINES {
            match self.talk.lines.try_recv() {
                Ok(l) => {
                    if let Ok(v) = serde_json::from_str(&l) {
                        self.signed_in = sign_in_over(&v).or(self.signed_in);
                    }
                }
                Err(TryRecvError::Empty) => return self.signed_in,
                Err(TryRecvError::Disconnected) => return self.signed_in.or(Some(false)),
            }
        }
        self.signed_in
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What tools say when the network fails is neither a sign-in that ended
    /// (it would clear the numbers) nor an old version.
    #[test]
    fn a_network_that_fails_is_no_answer() {
        for said in [
            "error: unable to connect to API (ConnectionRefused)",
            "tls: failed to verify certificate: x509: certificate signed by unknown authority",
            "invalid peer certificate: UnknownIssuer",
            "dial tcp: lookup example.com: unknown host",
            "error: unexpected end of file (request 74013)",
            "unknown error",
        ] {
            assert!(!asks_to_sign_in(said) && !is_old(said), "{said}");
        }
        for said in [
            "Please sign in first",
            "You are not logged in. Run agy login.",
            "GET https://example.com failed: 401 Unauthorized",
            "authentication required to read rate limits",
            "auth_required",
            "OAuth token has expired",
        ] {
            assert!(asks_to_sign_in(said), "{said}");
        }
        for said in [
            "error: unknown option '--no-session-persistence'",
            "error: unrecognized subcommand 'app-server'",
            "error: unexpected argument '--json' found",
            "unknown flag: --json",
            "unknown shorthand flag: 'j' in -j",
            "flag provided but not defined: -json",
            "unknown command \"usage\" for \"agy\"",
            "Invalid request: unknown variant `account/rateLimits/read`",
            "Unsupported control request subtype: get_usage",
            "Method not found",
        ] {
            assert!(is_old(said), "{said}");
        }
    }
}
