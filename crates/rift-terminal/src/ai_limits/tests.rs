//! The whole reader with tools that are small scripts in a scratch folder.
//! `PATH` holds that folder and the system's own: no real tool is found, and
//! nothing asks the network.

use super::*;
use crate::ai_limits::tools::Limits;
use rift_core::ai_limits::{Problem, home_dir};
use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(20);
/// Reset times far away, so no test waits for them.
const FAR: u64 = 4_000_000_000;

struct Rig {
    root: PathBuf,
    limits: AiLimits,
    rx: Receiver<Update>,
    timing: Timing,
    tool: Limits,
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.stop();
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

const USAGE: &str = r#"{"subscription_type":"max","rate_limits_available":true,"rate_limits":{"limits":[{"kind":"session","group":"session","percent":24,"percent_precise":23.7,"resets_at":"2090-01-01T00:00:00+00:00","scope":null},{"kind":"weekly_all","group":"weekly","percent":10,"percent_precise":9.8,"resets_at":"2090-01-01T00:00:00+00:00","scope":null},{"kind":"weekly_scoped","group":"weekly","percent":1,"percent_precise":0.4,"resets_at":"2090-01-01T00:00:00+00:00","scope":{"model":{"display_name":"Fable"}}}]}}"#;
const NO_USAGE: &str =
    r#"{"subscription_type":null,"rate_limits_available":false,"rate_limits":null}"#;

/// Claude Code in sh: `usage` is what it does with `get_usage`. Who is signed
/// in stands in the file `who` beside its folder.
fn claude(usage: &str) -> String {
    format!(
        r#"env > "$ROOT/env"; pwd > "$ROOT/cwd"; ls -A >> "$ROOT/cwd"
echo $$ >> "$ROOT/pids"
who="${{CLAUDE_CONFIG_DIR:-$ROOT/claude}}/who"
[ "$2" = logout ] && {{ echo "$CLAUDE_CONFIG_DIR" >> "$ROOT/logout"; exit 0; }}
for a in "$@"; do echo "[$a]"; done > "$ROOT/args"
answer() {{
  printf '{{"type":"control_response","response":{{"subtype":"success","request_id":"%s","response":%s}}}}\n' "$1" "$2"
}}
echo '{{"type":"system"}}'
while read -r line; do
  case "$line" in
    *'"initialize"'*)
      if [ -f "$who" ]; then answer initialize "{{\"account\":{{\"email\":\"$(cat "$who")\"}}}}"
      else answer initialize '{{"account":{{"apiProvider":"firstParty"}}}}'; fi;;
    *'"get_usage"'*) {usage};;
  esac
done
echo ended >> "$ROOT/ended""#
    )
}

fn claude_ok() -> String {
    claude(&format!(
        r#"if [ -f "$who" ]; then answer get_usage '{USAGE}'; else answer get_usage '{NO_USAGE}'; fi"#
    ))
}

/// A `codex app-server` in sh: who is signed in stands in the file `who` of
/// its folder; `login` is what it does with a sign-in.
fn codex(login: &str) -> String {
    format!(
        r#"
[ "$1" = logout ] && {{ echo "$CODEX_HOME" >> "$ROOT/logout"; exit 0; }}
[ "$1" = app-server ] || exit 2
echo $$ >> "$ROOT/pids"
home="${{CODEX_HOME:-$ROOT/codex-home}}"
while read -r line; do
  id=$(echo "$line" | sed -n 's/.*"id":\([0-9]*\).*/\1/p')
  case "$line" in
    *'"initialized"'*) ;;
    *'"initialize"'*) echo '{{"method":"note","params":{{}}}}'; echo "{{\"id\":$id,\"result\":{{}}}}";;
    *account/read*)
      if [ -f "$home/who" ]; then
        echo "{{\"id\":$id,\"result\":{{\"account\":{{\"type\":\"chatgpt\",\"email\":\"$(cat "$home/who")\"}}}}}}"
      else echo "{{\"id\":$id,\"result\":{{\"account\":null}}}}"; fi;;
    *rateLimits/read*) echo "{{\"id\":$id,\"result\":{{\"rateLimits\":{{\"limitId\":\"codex\",\"primary\":{{\"usedPercent\":7,\"windowDurationMins\":300,\"resetsAt\":{FAR}}}}}}}}}";;
    *login/start*) {login};;
  esac
done
"#
    )
}

const LOGIN_OK: &str = r#"echo "{\"id\":$id,\"result\":{\"type\":\"chatgpt\",\"loginId\":\"l\",\"authUrl\":\"https://auth.example.com/x\"}}"
      while [ ! -f "$ROOT/go" ]; do sleep 0.05; done
      cp "$ROOT/go" "$home/who"
      echo '{"method":"account/login/completed","params":{"loginId":"l","success":true,"error":null}}'"#;

impl Rig {
    fn new(name: &str) -> Rig {
        let root = std::env::temp_dir().join(format!("rift-ail-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for d in ["bin", "home/.claude", "claude", "data"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        Rig {
            root: root.canonicalize().unwrap(),
            limits: AiLimits::default(),
            rx: std::sync::mpsc::channel().1,
            timing: Timing {
                every: Duration::from_secs(600),
                fresh: Duration::from_secs(300),
                look: Duration::from_millis(50),
                sign_in: Duration::from_secs(60),
            },
            tool: Limits {
                claude: WAIT,
                codex: WAIT,
                antigravity: WAIT,
                opencode: WAIT,
            },
        }
    }

    fn at(&self, p: &str) -> PathBuf {
        self.root.join(p)
    }

    fn dir(&self) -> PathBuf {
        self.at("data/ai-limits")
    }

    /// The files that hold `text`, the fake tools (`bin`) left out.
    fn holding(&self, text: &str) -> Vec<PathBuf> {
        let (mut found, mut dirs) = (Vec::new(), vec![self.root.clone()]);
        while let Some(dir) = dirs.pop() {
            for f in std::fs::read_dir(dir).unwrap().map(|f| f.unwrap().path()) {
                if f.is_dir() {
                    if f != self.at("bin") {
                        dirs.push(f);
                    }
                } else if String::from_utf8_lossy(&std::fs::read(&f).unwrap()).contains(text) {
                    found.push(f);
                }
            }
        }
        found
    }

    /// The key files of the accounts.
    fn keys(&self) -> Vec<PathBuf> {
        let files = std::fs::read_dir(self.dir()).into_iter().flatten();
        files
            .map(|f| f.unwrap().path())
            .filter(|f| f.file_name().unwrap().to_string_lossy().starts_with("key"))
            .collect()
    }

    fn write(&self, p: &str, body: &str) {
        std::fs::write(self.at(p), body).unwrap();
    }

    fn read(&self, p: &str) -> String {
        std::fs::read_to_string(self.at(p)).unwrap_or_default()
    }

    fn script(&self, name: &str, body: &str) {
        let p = self.at("bin").join(name);
        let body = format!("#!/bin/sh\nROOT='{}'\n{body}\n", self.root.display());
        std::fs::write(&p, body).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn claude(&self) {
        self.script("claude", &claude_ok());
    }

    /// Every file of the user's Claude Code, with its bytes and its time.
    fn claude_files(&self) -> BTreeMap<PathBuf, (Vec<u8>, std::time::SystemTime)> {
        let files = std::fs::read_dir(self.at("home/.claude")).unwrap();
        (files.map(|e| e.unwrap().path()))
            .map(|p| {
                let at = std::fs::metadata(&p).unwrap().modified().unwrap();
                (p.clone(), (std::fs::read(&p).unwrap(), at))
            })
            .collect()
    }

    fn tools(&self) -> Tools {
        let path = format!("{}:/usr/bin:/bin", self.at("bin").display());
        Tools {
            home: self.at("home"),
            empty: self.dir().join("empty"),
            path: Some(path.into()),
            curl: Some(self.at("bin/fake-curl")),
            // (its own, so that no variable of the machine decides a test)
            env: Some(
                [
                    ("CLAUDE_CODE_OAUTH_TOKEN", "x"),
                    ("CLAUDECODE", "1"),
                    ("ANTHROPIC_MODEL", "x"),
                    ("OTHER", "kept"),
                ]
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .to_vec(),
            ),
            limits: self.tool,
        }
    }

    fn start(&mut self) {
        let (tx, rx) = std::sync::mpsc::channel();
        self.rx = rx;
        self.limits = AiLimits::start(self.dir(), self.tools(), self.timing, move |u| {
            let _ = tx.send(u);
        });
        self.limits.set_display(Display::default());
    }

    /// End the worker and wait for it: it holds the sending side.
    fn stop(&mut self) {
        self.limits = AiLimits::default();
        while self.rx.recv_timeout(WAIT).is_ok() {}
    }

    fn until(&mut self, what: &str, ok: impl Fn(&AiLimits) -> bool) {
        let end = Instant::now() + WAIT;
        while !ok(&self.limits) {
            let left = end.saturating_duration_since(Instant::now());
            match self.rx.recv_timeout(left) {
                Ok(u) => self.limits.apply(u),
                Err(_) => panic!("{what}: {:?}", self.limits.sign_in()),
            }
        }
    }

    /// Remove an account: it is gone from the list at once, and then the
    /// worker removes what is kept of it: it tells the list before and after.
    fn remove(&mut self, id: &str) {
        self.limits.remove(id);
        let gone = |l: &[Entry]| l.iter().all(|e| e.account.id != id);
        assert!(gone(self.limits.entries()));
        let mut told = 0;
        while told < 2 {
            let u = self.rx.recv_timeout(WAIT).expect("the worker's answer");
            told += u8::from(matches!(&u, Update::Entries(l) if gone(l)));
            self.limits.apply(u);
        }
    }

    /// The step that is not [`Step::Checking`].
    fn step(&mut self) -> Step {
        let ok = |l: &AiLimits| l.sign_in().is_some_and(|s| s.step != Step::Checking);
        self.until("a step", ok);
        self.limits.sign_in().unwrap().step.clone()
    }

    fn failed(&mut self) -> String {
        self.until("a failure", |l| {
            matches!(l.sign_in().map(|s| &s.step), Some(Step::Failed { .. }))
        });
        match self.step() {
            Step::Failed { title, text } => format!("{title}. {text}"),
            s => panic!("{s:?}"),
        }
    }

    fn done(&mut self) -> String {
        let done = |l: &AiLimits| {
            l.sign_in()
                .is_some_and(|s| matches!(s.step, Step::Done(_) | Step::Failed { .. }))
        };
        self.until("done", done);
        match self.step() {
            Step::Done(id) => id,
            s => panic!("{s:?} {}", self.failed()),
        }
    }

    fn note(&mut self) -> String {
        self.until("a note", |l| l.note.is_some());
        self.limits.take_note().unwrap()
    }

    fn names(&self) -> Vec<String> {
        let e = self.limits.entries().iter();
        e.map(|e| e.account.who.clone()).collect()
    }

    fn reading(&self, id: &str) -> Reading {
        let mut e = self.limits.entries().iter();
        e.find(|e| e.account.id == id).unwrap().reading.clone()
    }

    fn add_claude(&mut self) -> String {
        self.limits.add(Provider::Claude, Way::Current);
        self.done()
    }

    fn homes(&self) -> usize {
        std::fs::read_dir(self.dir().join("homes")).map_or(0, |d| d.count())
    }
}

fn alive(pid: &str) -> bool {
    let mut c = std::process::Command::new("/bin/kill");
    c.args(["-0", pid]).stderr(std::process::Stdio::null());
    c.status().unwrap().success()
}

/// Wait for the end of every codex that ran.
fn all_ended(r: &Rig) {
    let end = Instant::now() + WAIT;
    for pid in r.read("pids").lines() {
        while alive(pid) {
            assert!(Instant::now() < end, "a codex stays");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

#[test]
fn claude_shows_its_limits_at_once_and_none_of_its_files_changes() {
    let mut r = Rig::new("claude");
    r.claude();
    r.write("claude/who", "user@example.com");
    let own = r#"{"statusLine":{"type":"command","command":"mine"}}"#;
    r.write("home/.claude/settings.json", own);
    r.write("home/.claude/.credentials.json", "{}");
    let before = r.claude_files();
    r.start();
    let id = r.add_claude();
    assert_eq!(r.names(), ["user@example.com"]);
    let reading = r.reading(&id);
    let got: Vec<_> = (reading.windows.iter())
        .map(|w| (w.name.as_str(), w.used))
        .collect();
    let want = [("5-hour", 23.7), ("7-day", 9.8), ("7-day Fable", 0.4)];
    assert_eq!((got.as_slice(), reading.problem), (&want[..], None));
    // no variable of another sign-in reached it, and no session stays
    let env = r.read("env");
    assert!(env.contains("OTHER=kept"), "{env}");
    assert!(
        !env.contains("CLAUDE") && !env.contains("ANTHROPIC"),
        "{env}"
    );
    let args = r.read("args");
    assert!(args.contains("[--setting-sources]\n[]\n"), "{args}");
    assert!(args.contains("[--no-session-persistence]"), "{args}");
    let empty = r.dir().join("empty");
    assert_eq!(r.read("cwd"), format!("{}\n", empty.display()));
    let mode = std::fs::metadata(&empty).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
    // it was let go, not killed
    assert_eq!(r.read("ended"), "ended\n");
    // twice
    r.limits.add(Provider::Claude, Way::Current);
    assert_eq!(
        r.failed(),
        "Could not add Claude. user@example.com is already in the list."
    );
    r.remove(&id);
    assert_eq!(r.claude_files(), before);
    let left = std::fs::read_dir(r.dir()).unwrap();
    let left = left.map(|e| e.unwrap().file_name().into_string().unwrap());
    assert_eq!(left.filter(|n| n.contains(&id)).count(), 0);
}

#[test]
fn a_claude_that_cannot_says_why() {
    let mut r = Rig::new("claude-no");
    r.start();
    r.limits.add(Provider::Claude, Way::Current);
    assert!(r.failed().contains("not installed"), "{}", r.failed());
    r.claude();
    r.limits.add(Provider::Claude, Way::Current);
    assert!(r.failed().contains("is not signed in"), "{}", r.failed());
    r.write("claude/who", "user@example.com");
    let old = Problem::TooOld.text(Provider::Claude);
    // one that does not know the question, and one that does not know a flag
    let refuses = r#"echo '{"type":"control_response","response":{"subtype":"error","request_id":"get_usage","error":"Unsupported control request subtype: get_usage"}}'"#;
    let flag = "echo \"error: unknown option '--no-session-persistence'\" >&2; exit 1";
    for script in [claude(refuses), flag.to_string()] {
        r.script("claude", &script);
        r.limits.add(Provider::Claude, Way::Current);
        assert!(r.failed().ends_with(&old), "{}", r.failed());
    }
    assert!(r.limits.entries().is_empty());
    // signed in, without a plan that has limits
    let none = NO_USAGE.replace("null,\"rate_limits_a", "\"api\",\"rate_limits_a");
    r.script("claude", &claude(&format!("answer get_usage '{none}'")));
    let id = r.add_claude();
    let reading = r.reading(&id);
    assert_eq!(
        (reading.windows, reading.problem),
        (vec![], Some(Problem::NoPlan))
    );
}

#[test]
fn a_claude_sign_in_of_its_own() {
    let mut r = Rig::new("claude-new");
    r.claude();
    r.write("claude/who", "user@example.com");
    let before = r.claude_files();
    r.start();
    let first = r.add_claude();
    r.limits.add(Provider::Claude, Way::New);
    let Step::Tab(login) = r.step() else { panic!() };
    assert_eq!(login.args, ["auth", "login"]);
    for name in ["ANTHROPIC_API_KEY", "ANTHROPIC_MODEL", "CLAUDECODE"] {
        assert!(login.unset.iter().any(|u| u == name), "{name}");
    }
    let (name, home) = login.set[0].clone();
    assert_eq!(name, "CLAUDE_CONFIG_DIR");
    let mode = std::fs::metadata(&home).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
    // the same person again
    std::fs::write(format!("{home}/who"), "User@example.com").unwrap();
    assert!(
        r.failed().contains("is already in the list"),
        "{}",
        r.failed()
    );
    assert!(!Path::new(&home).exists());
    assert_eq!(r.read("logout").trim(), home, "it is signed out");
    // another one: its limits are there with it
    r.limits.add(Provider::Claude, Way::New);
    let Step::Tab(login) = r.step() else { panic!() };
    let home = login.set[0].1.clone();
    std::fs::write(format!("{home}/who"), "two@example.com").unwrap();
    let second = r.done();
    assert_eq!(r.names(), ["user@example.com", "two@example.com"]);
    assert_eq!(r.reading(&second).windows.len(), 3);
    let files = std::fs::read_dir(&home).unwrap().count();
    assert_eq!(files, 1, "Rift writes nothing beside the sign-in");
    r.remove(&second);
    assert_eq!(r.homes(), 0);
    assert_eq!(r.limits.entries()[0].account.id, first);
    assert_eq!(r.claude_files(), before);
}

#[test]
fn a_claude_sign_in_that_ends_early_leaves_nothing() {
    let mut r = Rig::new("claude-early");
    r.claude();
    r.start();
    r.limits.add(Provider::Claude, Way::New);
    assert!(matches!(r.step(), Step::Tab(_)));
    r.limits.tab_closed();
    let tab = |l: &AiLimits| !matches!(l.sign_in().unwrap().step, Step::Tab(_));
    r.until("closed", tab);
    assert_eq!(
        r.failed(),
        "Could not sign in to Claude. The tab was closed before the sign-in was finished."
    );
    assert_eq!(r.homes(), 0);
    // cancelled
    r.limits.add(Provider::Claude, Way::New);
    assert!(matches!(r.step(), Step::Tab(_)));
    r.limits.cancel();
    r.stop();
    assert_eq!(r.homes(), 0);
    // nobody signs in
    r.timing.sign_in = Duration::from_millis(200);
    r.start();
    r.limits.add(Provider::Claude, Way::New);
    r.until("over", |l| {
        matches!(l.sign_in().unwrap().step, Step::Failed { .. })
    });
    assert!(r.failed().ends_with("The sign-in was not finished."));
    assert_eq!(r.homes(), 0);
}

#[test]
fn a_folder_the_user_worked_in_stays() {
    let mut r = Rig::new("claude-stays");
    r.claude();
    r.start();
    r.limits.add(Provider::Claude, Way::New);
    let Step::Tab(login) = r.step() else { panic!() };
    let home = PathBuf::from(&login.set[0].1);
    std::fs::create_dir_all(home.join("projects/p")).unwrap();
    std::fs::write(home.join("who"), "two@example.com").unwrap();
    let id = r.done();
    r.remove(&id);
    assert!(home.join("projects/p").exists());
}

#[test]
fn chatgpt_uses_the_sign_in_codex_has() {
    let mut r = Rig::new("codex");
    r.script("codex", &codex(":"));
    r.start();
    r.limits.add(Provider::ChatGpt, Way::Current);
    assert!(r.failed().contains("is not signed in"), "{}", r.failed());
    std::fs::create_dir_all(r.at("codex-home")).unwrap();
    r.write("codex-home/who", "user@example.com");
    r.limits.add(Provider::ChatGpt, Way::Current);
    let id = r.done();
    let reading = r.reading(&id);
    assert_eq!(reading.problem, None);
    assert_eq!(
        (reading.windows[0].name.as_str(), reading.windows[0].used),
        ("5-hour", 7.0)
    );
    r.limits.add(Provider::ChatGpt, Way::Current);
    assert!(r.failed().contains("is already in the list"));
    r.stop();
    all_ended(&r);
}

#[test]
fn chatgpt_signs_in_with_the_browser() {
    let mut r = Rig::new("codex-new");
    r.script("codex", &codex(LOGIN_OK));
    r.start();
    r.limits.add(Provider::ChatGpt, Way::New);
    assert!(r.step() == Step::Browser("https://auth.example.com/x".into()));
    r.write("go", "two@example.com");
    let id = r.done();
    assert_eq!(r.names(), ["two@example.com"]);
    assert_eq!(
        r.limits.entries()[0].account.home,
        Some(home_dir(&r.dir(), &id))
    );
    // cancelled: the folder and the program go
    std::fs::remove_file(r.at("go")).unwrap();
    r.limits.add(Provider::ChatGpt, Way::New);
    assert!(matches!(r.step(), Step::Browser(_)));
    r.limits.cancel();
    r.stop();
    assert_eq!(r.homes(), 1);
    all_ended(&r);
    // it is there after a restart
    r.start();
    r.until("restart", |l| l.entries().len() == 1);
    assert_eq!(r.reading(&id).windows.len(), 1);
}

#[test]
fn a_codex_that_cannot_says_why() {
    let mut r = Rig::new("codex-no");
    r.start();
    r.limits.add(Provider::ChatGpt, Way::New);
    assert!(r.failed().contains("not installed"), "{}", r.failed());
    // it does not know app-server
    r.script("codex", "echo 'error: unrecognized subcommand' >&2; exit 2");
    r.limits.add(Provider::ChatGpt, Way::New);
    let old = Problem::TooOld.text(Provider::ChatGpt);
    assert!(r.failed().ends_with(&old), "{}", r.failed());
    // it knows no such sign-in
    let unknown = r#"echo "{\"id\":$id,\"error\":{\"code\":-32600,\"message\":\"Invalid request: unknown variant\"}}""#;
    r.script("codex", &codex(unknown));
    r.limits.add(Provider::ChatGpt, Way::New);
    assert!(r.failed().ends_with(&old), "{}", r.failed());
    let busy = r#"echo "{\"id\":$id,\"error\":{\"code\":-32603,\"message\":\"failed to start login server: Address already in use\"}}""#;
    r.script("codex", &codex(busy));
    r.limits.add(Provider::ChatGpt, Way::New);
    assert_eq!(
        r.failed(),
        "Could not sign in to ChatGPT. Codex did not finish the sign-in: port 1455 is busy. \
         Close the other Codex sign-in, then try again."
    );
    // a page that is no web page is never opened
    let file = r#"echo "{\"id\":$id,\"result\":{\"authUrl\":\"file:///etc/x\"}}""#;
    r.script("codex", &codex(file));
    r.limits.add(Provider::ChatGpt, Way::New);
    assert!(r.failed().contains("did not start the sign-in"));
    assert_eq!(r.homes(), 0);
    r.stop();
    all_ended(&r);
}

#[test]
fn a_tool_that_hangs_costs_its_time_only() {
    let mut r = Rig::new("hang");
    r.script("codex", "echo $$ >> \"$ROOT/pids\"; sleep 600");
    r.script("agy", "echo $$ >> \"$ROOT/pids\"; sleep 600");
    r.script("claude", "echo $$ >> \"$ROOT/pids\"; sleep 600");
    // (long enough that a loaded computer has started the script)
    r.tool.codex = Duration::from_secs(2);
    r.tool.antigravity = Duration::from_secs(2);
    r.tool.claude = Duration::from_secs(2);
    r.start();
    let at = Instant::now();
    r.limits.add(Provider::ChatGpt, Way::Current);
    assert!(at.elapsed() < Duration::from_secs(1), "the window waits");
    assert!(r.failed().contains("did not answer"), "{}", r.failed());
    r.limits.add(Provider::Antigravity, Way::Current);
    assert!(r.failed().contains("did not answer"), "{}", r.failed());
    r.limits.add(Provider::Claude, Way::Current);
    assert!(r.failed().contains("did not answer"), "{}", r.failed());
    r.stop();
    assert_eq!(r.read("pids").lines().count(), 3);
    all_ended(&r);
}

#[test]
fn an_opencode_key_is_checked_and_never_on_a_command_line() {
    let mut r = Rig::new("opencode");
    r.script(
        "fake-curl",
        r#"echo "$@" >> "$ROOT/args"
read -r header
case "$header" in
  "Authorization: Bearer good-1234"|"Authorization: Bearer next-5678")
    printf '{"rolling":{"status":"ok","percent":30,"resetsAt":"2090-01-01T00:00:00Z"}}\n200';;
  *none*) printf '{"type":"error"}\n403';;
  *offline*) printf '\n000'; exit 6;;
  *) printf '{}\n401';;
esac"#,
    );
    r.start();
    for (key, says) in [
        ("", "Enter the API key."),
        ("  \n", "Enter the API key."),
        ("a\nHost: x", "This is not an API key."),
        ("wrong", "OpenCode did not accept the key."),
        ("none", "This key has no OpenCode Go plan."),
        (
            "offline",
            "OpenCode did not answer. Check the connection, then try again.",
        ),
    ] {
        r.limits.add(Provider::OpenCode, Way::Key(key.into()));
        assert_eq!(r.failed(), format!("Could not add OpenCode. {says}"));
        assert_eq!(r.keys(), Vec::<PathBuf>::new(), "a refused key is not kept");
    }
    r.limits
        .add(Provider::OpenCode, Way::Key(" good-1234\n".into()));
    let id = r.done();
    assert_eq!(r.names(), ["API key …1234"]);
    assert_eq!(r.reading(&id).windows[0].used, 30.0);
    let key = r.dir().join(format!("key-{id}"));
    assert_eq!(
        std::fs::metadata(&key).unwrap().permissions().mode() & 0o777,
        0o600
    );
    // in its own file and nowhere else
    assert_eq!(r.holding("good-1234"), std::slice::from_ref(&key));
    r.limits
        .add(Provider::OpenCode, Way::Key("good-1234".into()));
    assert!(r.failed().contains("is already in the list"));
    r.limits.sign_in_again(&id, Some("next-5678".into()));
    assert_eq!(r.done(), id);
    assert_eq!(r.holding("next-5678"), std::slice::from_ref(&key));
    assert_eq!(r.holding("good-1234"), Vec::<PathBuf>::new());
    let args = r.read("args");
    assert!(
        args.contains("https://opencode.ai/") && !args.contains("1234"),
        "{args}"
    );
    r.remove(&id);
    assert!(!key.exists());
}

#[test]
fn antigravity_is_one_account() {
    let mut r = Rig::new("agy");
    r.start();
    r.limits.add(Provider::Antigravity, Way::Current);
    assert!(r.failed().contains("not installed"));
    r.script("agy", "echo 'Please sign in first' >&2; exit 1");
    r.limits.add(Provider::Antigravity, Way::Current);
    assert!(r.failed().contains("signed out"), "{}", r.failed());
    let ok = r#"[ -z "$(ls -A)" ] && [ "$AGY_CLI_DISABLE_AUTO_UPDATE" = true ] || exit 1
echo '{"command":{"data":{"groups":[{"name":"Gemini Models","buckets":[{"window":"weekly","remaining_fraction":0.05,"reset_time":"2090-01-01T00:00:00Z"}]}]}}}'"#;
    r.script("agy", ok);
    r.limits.add(Provider::Antigravity, Way::Current);
    let id = r.done();
    assert_eq!(r.reading(&id).windows[0].percent(0), 95);
    // 95% used: told, and only once
    r.until("a notice", |l| !l.notices.is_empty());
    assert_eq!(r.limits.take_notices().len(), 1);
    r.limits.add(Provider::Antigravity, Way::Current);
    assert!(r.failed().contains("already in the list"), "{}", r.failed());
    // signed out later: its numbers go, and the next look is a restart away
    r.script("agy", "echo 'Please sign in first' >&2; exit 1");
    r.stop();
    r.start();
    r.limits.refresh();
    let out = |l: &AiLimits| {
        (l.entries().first()).is_some_and(|e| e.reading.problem == Some(Problem::SignIn))
    };
    r.until("signed out", out);
    assert!(r.reading(&id).windows.is_empty());
    assert!(r.limits.take_notices().is_empty());
}

/// An Antigravity account with nothing left, read by two Rifts at the same
/// time: one of them is given the notice, for the computer and the phones.
#[test]
fn two_rifts_on_one_folder_tell_a_limit_once() {
    let mut r = Rig::new("two");
    let week = |left: &str| {
        format!(
            r#"echo '{{"command":{{"data":{{"groups":[{{"name":"G","buckets":[{{"window":"weekly","remaining_fraction":{left},"reset_time":"2090-01-01T00:00:00Z"}}]}}]}}}}}}'"#
        )
    };
    r.script("agy", &week("0.5"));
    r.start();
    r.limits.add(Provider::Antigravity, Way::Current);
    r.done();
    r.stop();
    r.script("agy", &week("0.0"));
    let start = |r: &Rig| {
        let (tx, rx) = std::sync::mpsc::channel();
        let limits = AiLimits::start(r.dir(), r.tools(), r.timing, move |u| {
            let _ = tx.send(u);
        });
        (limits, rx)
    };
    let mut rifts = [start(&r), start(&r)];
    for (l, _) in &rifts {
        l.refresh();
    }
    let mut told = 0;
    for (l, rx) in &mut rifts {
        let full = |l: &AiLimits| {
            (l.entries().first()).is_some_and(|e| e.reading.windows[0].used == 100.0)
        };
        while !full(l) {
            l.apply(rx.recv_timeout(WAIT).unwrap());
        }
        let shown = l.take_notices().len();
        assert_eq!(l.phone_alerts(Some(0)).1.len(), shown, "both or none");
        told += shown;
    }
    assert_eq!(told, 1);
    // nor after a restart
    drop(rifts);
    r.script("agy", &week("0.01"));
    r.start();
    r.limits.refresh();
    r.until("read", |l| {
        (l.entries().first()).is_some_and(|e| e.reading.windows[0].used == 99.0)
    });
    assert!(r.limits.take_notices().is_empty());
    assert_eq!(r.limits.phone_alerts(Some(0)).0, 0);
}

/// An account that another Rift added stays when this one changes the list.
#[test]
fn a_change_keeps_what_another_rift_added() {
    let mut r = Rig::new("other");
    r.claude();
    r.write("claude/who", "user@example.com");
    r.script("agy", "echo '{\"command\":{\"data\":{\"groups\":[]}}}'");
    r.start();
    let a = r.add_claude();
    let dir = r.dir();
    let (mut list, _) = rift_core::ai_limits::Accounts::load(&dir);
    list.add(Account {
        id: "opencode-1".into(),
        provider: Provider::OpenCode,
        who: "API key …1234".into(),
        home: None,
    })
    .unwrap();
    list.save(&dir).unwrap();
    r.limits.add(Provider::Antigravity, Way::Current);
    r.done();
    assert_eq!(r.names(), ["user@example.com", "API key …1234", ""]);
    r.remove(&a);
    r.stop();
    let (list, _) = rift_core::ai_limits::Accounts::load(&dir);
    assert_eq!(list.list().len(), 2);
}

/// What Claude Code 2.1.358 answers to a request it does not know.
#[test]
fn a_claude_code_without_the_question_is_too_old() {
    let mut r = Rig::new("claude-old");
    let no = r#"echo '{"type":"control_response","response":{"subtype":"error","request_id":"get_usage","error":"Unsupported control request subtype: get_usage","error_code":"unsupported_request"}}'"#;
    r.script("claude", &claude(no));
    r.write("claude/who", "user@example.com");
    r.start();
    r.limits.add(Provider::Claude, Way::Current);
    let said = r.failed();
    assert!(said.contains("Claude Code is too old"), "{said}");
}

#[test]
fn a_claude_signed_in_to_another_account_or_out() {
    let mut r = Rig::new("claude-later");
    r.claude();
    r.write("claude/who", "user@example.com");
    r.start();
    let id = r.add_claude();
    // it cannot ask now: the numbers of before stay
    let offline = USAGE.replacen("{\"limits\"", "null,\"x\":{\"limits\"", 1);
    r.script("claude", &claude(&format!("answer get_usage '{offline}'")));
    r.stop();
    r.start();
    r.limits.refresh();
    let is = |l: &AiLimits, p| (l.entries().first()).is_some_and(|e| e.reading.problem == Some(p));
    r.until("offline", |l| is(l, Problem::NoAnswer));
    assert_eq!(r.reading(&id).windows.len(), 3);
    // another account: not its numbers
    r.write("claude/who", "two@example.com");
    r.stop();
    r.start();
    r.limits.refresh();
    r.until("another", |l| {
        (l.entries().first()).is_some_and(|e| e.account.who == "two@example.com")
    });
    assert!(r.reading(&id).windows.is_empty());
    // signed out
    std::fs::remove_file(r.at("claude/who")).unwrap();
    r.claude();
    r.stop();
    r.start();
    r.limits.refresh();
    r.until("signed out", |l| is(l, Problem::SignIn));
    // signed in again, with a tab in Claude Code's own folder
    r.limits.sign_in_again(&id, None);
    let Step::Tab(login) = r.step() else { panic!() };
    assert!(login.set.is_empty());
    r.write("claude/who", "two@example.com");
    assert_eq!(r.done(), id);
    assert_eq!(r.names(), ["two@example.com"]);
    assert_eq!(r.reading(&id).windows.len(), 3);
}

#[test]
fn the_order_stays_after_a_restart() {
    let mut r = Rig::new("order");
    r.claude();
    r.write("claude/who", "user@example.com");
    r.script("agy", "echo '{\"command\":{\"data\":{\"groups\":[]}}}'");
    r.start();
    r.add_claude();
    r.limits.add(Provider::Antigravity, Way::Current);
    let b = r.done();
    r.limits.move_to(&b, 0);
    let first = |l: &AiLimits| l.entries().first().map(|e| e.account.id.clone());
    assert_eq!(first(&r.limits).as_ref(), Some(&b), "at once");
    r.stop();
    r.start();
    r.until("two", |l| l.entries().len() == 2);
    assert_eq!(first(&r.limits), Some(b));
    r.stop();
    // a damaged list is told, and starts empty
    std::fs::write(r.dir().join("accounts.json"), "{").unwrap();
    r.start();
    assert!(r.note().contains("damaged"));
    assert!(r.limits.entries().is_empty());
}

#[test]
fn the_sign_in_command_for_each_shell() {
    use rift_core::shell_env::ShellKind;
    let login = |home: &str| LoginCommand {
        program: "/opt/claude".into(),
        args: vec!["auth".into(), "login".into()],
        set: vec![("CLAUDE_CONFIG_DIR".into(), home.into())],
        unset: vec!["ANTHROPIC_API_KEY".into()],
    };
    let l = login("/a b/it's");
    let posix = l.line(ShellKind::Zsh).unwrap();
    // the shell itself reads it back
    let probe = posix.replace(
        "/opt/claude auth login",
        "sh -c 'echo \"$CLAUDE_CONFIG_DIR|$ANTHROPIC_API_KEY\"'",
    );
    let out = std::process::Command::new("/bin/sh")
        .args(["-c", &probe])
        .env("ANTHROPIC_API_KEY", "x")
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "/a b/it's|\n",
        "{posix}"
    );
    assert_eq!(
        l.line(ShellKind::PowerShell).unwrap(),
        "Remove-Item Env:ANTHROPIC_API_KEY -ErrorAction Ignore; $env:CLAUDE_CONFIG_DIR = '/a b/it''s'; & /opt/claude auth login"
    );
    let cmd = login(r"C:\a b").line(ShellKind::Cmd).unwrap();
    assert_eq!(
        cmd,
        r#"set "ANTHROPIC_API_KEY=" & set "CLAUDE_CONFIG_DIR=C:\a b" & "/opt/claude" auth login"#
    );
}

/// A tool that writes without pause has its time limit too, and a sign-in
/// with one can be cancelled.
#[test]
fn a_tool_that_never_stops_talking_costs_its_time_only() {
    let mut r = Rig::new("chatter");
    // (long lines: they come faster than they are read)
    let noise = format!("[{}0]", "0,".repeat(10_000));
    r.write("noise", &noise);
    let talk = r#"exec yes "$(cat "$ROOT/noise")""#;
    let endless = format!("echo $$ >> \"$ROOT/pids\"; {talk}");
    r.script("codex", &endless);
    r.script("claude", &endless);
    r.tool.codex = Duration::from_secs(2);
    r.tool.claude = Duration::from_secs(2);
    r.start();
    for p in [Provider::ChatGpt, Provider::Claude] {
        r.limits.add(p, Way::Current);
        assert!(r.failed().contains("did not answer"), "{}", r.failed());
    }
    let login = LOGIN_OK.split_once('\n').unwrap().0;
    r.script("codex", &codex(&format!("{login}; {talk}")));
    r.limits.add(Provider::ChatGpt, Way::New);
    assert!(matches!(r.step(), Step::Browser(_)));
    r.limits.cancel();
    r.stop();
    assert_eq!(r.homes(), 0);
    all_ended(&r);
}

/// Cancel while the tool or the service is still asked: nothing is added.
#[test]
fn a_cancelled_check_adds_no_account() {
    let mut r = Rig::new("cancel");
    let slow = claude_ok().replace("while read", "touch \"$ROOT/asked\"; sleep 1\nwhile read");
    r.script("claude", &slow);
    r.write("claude/who", "user@example.com");
    r.script(
        "fake-curl",
        r#"touch "$ROOT/asked"; sleep 1
printf '{"rolling":{"status":"ok","percent":30}}\n200'"#,
    );
    r.start();
    let ways = [
        (Provider::Claude, Way::Current),
        (Provider::OpenCode, Way::Key("good-1234".into())),
    ];
    for (p, way) in ways {
        let _ = std::fs::remove_file(r.at("asked"));
        r.limits.add(p, way);
        let end = Instant::now() + WAIT;
        while !r.at("asked").exists() {
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(5));
        }
        r.limits.cancel();
    }
    r.stop();
    let (list, _) = rift_core::ai_limits::Accounts::load(&r.dir());
    assert_eq!(list.list(), []);
    assert_eq!(r.keys(), Vec::<PathBuf>::new());
}

/// What another Rift did to the list while this one waited for a sign-in,
/// and the removal of the last account, are not undone.
#[test]
fn a_sign_in_keeps_what_another_rift_changed_meanwhile() {
    let mut r = Rig::new("other-wait");
    r.claude();
    r.write("claude/who", "user@example.com");
    r.start();
    let first = r.add_claude();
    r.limits.add(Provider::Claude, Way::New);
    let Step::Tab(login) = r.step() else { panic!() };
    let dir = r.dir();
    let load = || rift_core::ai_limits::Accounts::load(&dir).0;
    let mut list = load();
    list.remove(&first);
    list.add(Account {
        id: "antigravity-1".into(),
        provider: Provider::Antigravity,
        who: String::new(),
        home: None,
    })
    .unwrap();
    list.save(&dir).unwrap();
    std::fs::write(format!("{}/who", login.set[0].1), "two@example.com").unwrap();
    let second = r.done();
    let ids = |l: rift_core::ai_limits::Accounts| -> Vec<String> {
        l.list().iter().map(|a| a.id.clone()).collect()
    };
    assert_eq!(ids(load()), ["antigravity-1", &second]);
    // the other one removes them all
    let mut list = load();
    list.remove("antigravity-1");
    list.remove(&second);
    list.save(&dir).unwrap();
    let third = r.add_claude();
    assert_eq!(ids(load()), [third]);
}

/// The dialog of an account that another Rift removed says so.
#[test]
fn signing_in_to_a_removed_account_ends_with_a_reason() {
    let mut r = Rig::new("gone");
    r.claude();
    r.write("claude/who", "user@example.com");
    r.start();
    let id = r.add_claude();
    rift_core::ai_limits::Accounts::default()
        .save(&r.dir())
        .unwrap();
    r.limits.sign_in_again(&id, None);
    assert!(r.failed().contains("no longer in the list"));
}

/// The list damaged while Rift runs: Rift still has it.
#[test]
fn a_list_damaged_meanwhile_is_written_again() {
    let mut r = Rig::new("damaged");
    r.claude();
    r.write("claude/who", "user@example.com");
    r.start();
    r.add_claude();
    r.write("data/ai-limits/accounts.json", "{");
    r.limits.refresh();
    r.stop();
    r.start();
    r.until("the list", |l| l.known());
    assert_eq!(r.names(), ["user@example.com"]);
}

/// Signed in between the last look and the end of the time.
#[test]
fn a_sign_in_just_before_the_end_of_its_time_counts() {
    let mut r = Rig::new("last-look");
    r.claude();
    r.timing.look = Duration::from_secs(60);
    r.timing.sign_in = Duration::from_secs(2);
    r.start();
    r.limits.add(Provider::Claude, Way::New);
    let Step::Tab(login) = r.step() else { panic!() };
    // (the first look is over: it saw nobody)
    let end = Instant::now() + WAIT;
    while !r.read("ended").contains("ended") {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(5));
    }
    std::fs::write(format!("{}/who", login.set[0].1), "two@example.com").unwrap();
    r.done();
    assert_eq!(r.names(), ["two@example.com"]);
}

/// A removed account does not come back while its sign-in is ended.
#[test]
fn a_removed_account_is_gone_before_its_sign_in_ends() {
    let mut r = Rig::new("remove-slow");
    r.claude();
    r.start();
    r.limits.add(Provider::Claude, Way::New);
    let Step::Tab(login) = r.step() else { panic!() };
    let home = login.set[0].1.clone();
    std::fs::write(format!("{home}/who"), "two@example.com").unwrap();
    let id = r.done();
    let slow = claude_ok().replace("= logout ] && {", "= logout ] && { sleep 1;");
    r.script("claude", &slow);
    r.limits.remove(&id);
    loop {
        let u = r.rx.recv_timeout(WAIT).unwrap();
        if matches!(&u, Update::Entries(l) if l.is_empty()) {
            break;
        }
    }
    assert!(Path::new(&home).exists(), "told only after the sign-out");
    r.stop();
    assert!(!Path::new(&home).exists());
}

/// Rift ended in the middle of a sign-in or a removal: what stayed goes at
/// a later start, and only what belongs to no account.
#[test]
fn what_an_ended_rift_left_goes_later() {
    let mut r = Rig::new("left");
    r.claude();
    r.start();
    r.limits.add(Provider::Claude, Way::New);
    let Step::Tab(login) = r.step() else { panic!() };
    std::fs::write(format!("{}/who", login.set[0].1), "two@example.com").unwrap();
    let kept = r.done();
    r.stop();
    let dir = r.dir();
    let old = std::time::SystemTime::now() - Duration::from_secs(2 * 3600);
    let age = |p: &Path| std::fs::File::open(p).unwrap().set_modified(old).unwrap();
    for id in ["claude-1", "claude-2", "claude-3"] {
        std::fs::create_dir_all(home_dir(&dir, id)).unwrap();
        std::fs::write(home_dir(&dir, id).join("who"), "x@example.com").unwrap();
    }
    std::fs::create_dir_all(home_dir(&dir, "claude-2").join("projects/p")).unwrap();
    // (3 is new: another Rift may be at it)
    age(&home_dir(&dir, "claude-1"));
    age(&home_dir(&dir, "claude-2"));
    age(&home_dir(&dir, &kept));
    for f in [
        "key-opencode-1",
        "key-opencode-2.tmp9-0",
        "reading-claude-1.json",
    ] {
        r.write(&format!("data/ai-limits/{f}"), "secret");
        age(&dir.join(f));
    }
    age(&dir.join(format!("reading-{kept}.json")));
    r.write("data/ai-limits/key-opencode-3", "secret");
    // a damaged list can be repaired by hand: everything stays
    r.write("data/ai-limits/accounts.json.bad", "{");
    r.timing.fresh = Duration::from_millis(100);
    r.start();
    std::thread::sleep(Duration::from_millis(1500));
    r.stop();
    assert!(home_dir(&dir, "claude-1").exists());
    std::fs::remove_file(dir.join("accounts.json.bad")).unwrap();
    r.start();
    let end = Instant::now() + WAIT;
    while home_dir(&dir, "claude-1").exists() || dir.join("reading-claude-1.json").exists() {
        assert!(Instant::now() < end, "it stays");
        std::thread::sleep(Duration::from_millis(20));
    }
    r.stop();
    assert!(r.read("logout").contains("homes/claude-1\n"));
    for id in ["claude-2", "claude-3", &kept] {
        assert!(home_dir(&dir, id).exists(), "{id}");
    }
    assert!(dir.join(format!("reading-{kept}.json")).exists());
    assert_eq!(r.keys(), [dir.join("key-opencode-3")]);
}

/// Two accounts told one after the other: a gateway that starts then gets
/// both.
#[test]
fn a_gateways_first_look_gets_every_recent_notice() {
    let mut l = AiLimits::default();
    for n in ["a", "b"] {
        l.apply(Update::Notices(vec![Notice {
            account: n.into(),
            title: n.into(),
            body: String::new(),
        }]));
    }
    let (seq, got) = l.phone_alerts(None);
    let got: Vec<_> = got.iter().map(|a| a.title.as_str()).collect();
    assert_eq!((seq, got), (2, vec!["a", "b"]));
}

/// A list that cannot be saved: the account stays, with all that is its.
#[test]
fn an_account_whose_removal_cannot_be_saved_stays() {
    let mut r = Rig::new("unsaved");
    r.claude();
    r.start();
    r.limits.add(Provider::Claude, Way::New);
    let Step::Tab(login) = r.step() else { panic!() };
    let home = PathBuf::from(&login.set[0].1);
    std::fs::write(home.join("who"), "two@example.com").unwrap();
    let id = r.done();
    let lock = r.dir().join("accounts.lock");
    std::fs::remove_file(&lock).unwrap();
    std::fs::create_dir(&lock).unwrap();
    r.limits.remove(&id);
    assert!(r.note().contains("cannot save the accounts"));
    r.until("the account", |l| l.entries().len() == 1);
    assert!(home.join("who").exists());
    assert_eq!(r.read("logout"), "");
}
