//! The views without a window: hook messages in, the terminal a phone
//! follows out.

use super::*;
use rift_remote::protocol::StreamEndReason;
use rift_remote::{StreamEvent, StreamFeed};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicU64;

const PANE: u64 = 1;
const LONG: Duration = Duration::from_secs(60);

fn start(lease: Duration) -> Views {
    let v = Views::start(
        Hooks {
            changed: Box::new(|| {}),
            color: Box::new(|_, _, _| {}),
        },
        lease,
    );
    v.set_on(true);
    v
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        static N: AtomicU64 = AtomicU64::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let dir = format!("rift-views-{name}-{}-{n}", std::process::id());
        let dir = std::env::temp_dir().join(dir);
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(rift_core::sys::canonicalize(dir).unwrap())
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `agent` runs in block `block`; its files are below `home`.
fn run(agent: Option<Agent>, block: Option<u64>, home: &Path) -> Option<Run> {
    let home = home.to_str().unwrap();
    Some(Run {
        agent,
        block,
        remote: false,
        // no such process: the profile's folders count
        shell: ShellRef::Local(0),
        env: ["CLAUDE_CONFIG_DIR", "CODEX_HOME"]
            .map(|k| (k.to_string(), home.to_string()))
            .to_vec(),
        cwd: None,
        title: String::new(),
    })
}

/// Send `json` as the hook script does: in parts.
fn hook(v: &Views, pane: u64, block: Option<u64>, json: &serde_json::Value) {
    static ID: AtomicU64 = AtomicU64::new(1);
    let id = ID.fetch_add(1, Ordering::Relaxed);
    let json: Vec<char> = json.to_string().chars().collect();
    let parts: Vec<String> = json.chunks(300).map(|c| c.iter().collect()).collect();
    for (i, p) in parts.iter().enumerate() {
        v.part(pane, block, format!("{id};{}/{};{p}", i + 1, parts.len()));
    }
}

fn prompt(session: &str, text: &str) -> serde_json::Value {
    serde_json::json!({"agent":"claude","session_id":session,"cwd":"/tmp",
        "hook_event_name":"UserPromptSubmit","prompt":text})
}

fn starts(session: &str) -> serde_json::Value {
    serde_json::json!({"agent":"claude","session_id":session,"cwd":"/tmp",
        "hook_event_name":"SessionStart"})
}

const fn ask(cols: u16, rows: u16) -> ViewAsk {
    ViewAsk {
        cols,
        rows,
        operate: true,
        open: true,
    }
}

const POLL: ViewAsk = ViewAsk {
    open: false,
    ..ask(50, 20)
};

fn until<T>(what: &str, mut f: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(t) = f() {
            return t;
        }
        assert!(Instant::now() < end, "timed out: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn opened(v: &Views, pane: u64, phone: &str, ask: ViewAsk) -> u64 {
    until("an open view", || v.view(pane, phone, ask).unwrap().view)
}

fn kind(v: &Views) -> ViewKind {
    v.view(
        PANE,
        "kind",
        ViewAsk {
            open: false,
            ..POLL
        },
    )
    .unwrap()
    .kind
}

fn canvas(v: &Views, id: u64, phone: &str) -> Arc<Canvas> {
    match v.body(id, phone) {
        Some(Body::Feed(c)) => c,
        _ => panic!("no feed view {id} of {phone}"),
    }
}

fn shows(v: &Views, id: u64, phone: &str, text: &str) {
    let c = canvas(v, id, phone);
    until(text, || c.text().join("\n").contains(text).then_some(()));
}

/// The stream of view `id` for `phone`, if a gateway gets one. Without the
/// process-wide `remote_access`, which another test turns off and on.
fn stream(v: &Views, id: u64, phone: &str) -> Option<Box<dyn StreamFeed>> {
    let r = v.answer(&Request::RemoteStream {
        pane: id,
        after: None,
        phone: phone.into(),
        owner: true,
    })?;
    assert_eq!(r.ok, r.stream.is_some());
    r.ok.then(|| {
        let follower = canvas(v, id, phone).follow();
        Box::new(crate::remote_stream::LocalFeed::new(follower, None)) as Box<dyn StreamFeed>
    })
}

#[test]
fn a_phone_that_looks_later_sees_all_at_its_width_and_what_follows() {
    let home = Scratch::new("later");
    let v = start(LONG);
    v.set_run(PANE, run(Some(Agent::ClaudeCode), Some(7), &home.0));
    assert_eq!(kind(&v), ViewKind::None, "the agent said nothing yet");
    hook(&v, PANE, Some(7), &starts("session-1"));
    hook(&v, PANE, Some(7), &prompt("session-1", "Fix the greeting"));
    until("a feed", || (kind(&v) == ViewKind::Feed).then_some(()));
    let id = opened(&v, PANE, "a", ask(50, 20));
    assert!(is_view(id));
    shows(&v, id, "a", "Fix the greeting");
    let mut s = stream(&v, id, "a").unwrap();
    let first = until("its start", || match s.next(Duration::from_millis(50)) {
        StreamEvent::Start {
            cols,
            rows,
            repaint,
            ..
        } if String::from_utf8_lossy(&repaint).contains("greeting") => Some((cols, rows)),
        _ => None,
    });
    assert_eq!(first, (50, 20));
    // what comes next arrives as bytes, not as a new start
    let tool = serde_json::json!({"agent":"claude","session_id":"session-1","cwd":"/tmp",
        "hook_event_name":"PreToolUse","tool_use_id":"t1","tool_name":"Bash",
        "tool_input":{"command":"ls -la"}});
    hook(&v, PANE, Some(7), &tool);
    let mut got = String::new();
    until("live bytes", || {
        match s.next(Duration::from_millis(50)) {
            StreamEvent::Bytes { data, .. } => got.push_str(&String::from_utf8_lossy(&data)),
            StreamEvent::Start { .. } => panic!("started again"),
            _ => {}
        }
        got.contains("ls -la").then_some(())
    });
}

#[test]
fn two_phones_have_their_own_widths_and_a_turned_phone_a_new_one() {
    let home = Scratch::new("two");
    let v = start(LONG);
    v.set_run(PANE, run(Some(Agent::ClaudeCode), Some(7), &home.0));
    let long = "word ".repeat(30);
    hook(&v, PANE, Some(7), &prompt("session-1", &long));
    let a = opened(&v, PANE, "a", ask(50, 20));
    let b = opened(&v, PANE, "b", ask(90, 30));
    assert_ne!(a, b);
    let widest = |id, phone: &str| {
        let c = canvas(&v, id, phone);
        until("text", || {
            let text = c.text();
            // (its last line tells where the cursor is)
            let rows = text.split_last()?.1.iter();
            let n = rows.map(|l| l.trim_end().chars().count()).max()?;
            (n > 0).then_some(n)
        })
    };
    assert!(widest(a, "a") <= 50);
    let wide = widest(b, "b");
    assert!(
        (51..=90).contains(&wide),
        "{wide}: {:?}",
        canvas(&v, b, "b").text()
    );
    // the same view, at its new size
    let turned = v.view(PANE, "a", ask(80, 15)).unwrap().view;
    assert_eq!(turned, Some(a));
    until("the new width", || (widest(a, "a") > 50).then_some(()));
    let mut s = stream(&v, a, "a").unwrap();
    assert!(matches!(
        s.next(Duration::ZERO),
        StreamEvent::Start {
            cols: 80,
            rows: 15,
            ..
        }
    ));
}

#[test]
fn an_agent_that_quit_has_no_view_and_the_next_one_its_own() {
    let home = Scratch::new("quit");
    let v = start(LONG);
    v.set_run(PANE, run(Some(Agent::ClaudeCode), Some(7), &home.0));
    hook(&v, PANE, Some(7), &prompt("session-1", "the first one"));
    let id = opened(&v, PANE, "a", ask(50, 20));
    let mut s = stream(&v, id, "a").unwrap();
    v.set_run(PANE, None);
    until("none", || {
        (v.view(PANE, "a", POLL).unwrap() == View::default()).then_some(())
    });
    until("the end", || {
        (s.next(Duration::from_millis(20)) == StreamEvent::End(StreamEndReason::Gone)).then_some(())
    });
    assert!(v.viewers().is_empty());
    // another program is not the agent
    v.set_run(PANE, run(None, Some(8), &home.0));
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(kind(&v), ViewKind::None);
    // the next agent has said nothing: not the old one's text
    v.set_run(PANE, run(Some(Agent::ClaudeCode), Some(9), &home.0));
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(kind(&v), ViewKind::None);
    // (its start was lost)
    let tool = serde_json::json!({"agent":"claude","session_id":"session-2","cwd":"/tmp",
        "hook_event_name":"PreToolUse","tool_use_id":"t1","tool_name":"Bash",
        "tool_input":{"command":"make"}});
    hook(&v, PANE, Some(9), &tool);
    let next = opened(&v, PANE, "a", POLL);
    assert_ne!(next, id);
    shows(&v, next, "a", "make");
    assert!(
        !canvas(&v, next, "a")
            .text()
            .join("\n")
            .contains("the first one")
    );
}

#[test]
fn an_event_faster_than_the_news_of_its_command_counts() {
    let home = Scratch::new("fast");
    let v = start(LONG);
    v.set_run(PANE, None);
    hook(&v, PANE, Some(7), &prompt("session-1", "early"));
    std::thread::sleep(Duration::from_millis(50));
    v.set_run(PANE, run(Some(Agent::ClaudeCode), Some(7), &home.0));
    until("a feed", || (kind(&v) == ViewKind::Feed).then_some(()));
}

#[test]
fn an_agent_on_another_machine_is_known_by_its_messages_only() {
    let home = Scratch::new("ssh");
    let v = start(LONG);
    let ssh = |remote| {
        Some(Run {
            remote,
            ..run(None, Some(7), &home.0).unwrap()
        })
    };
    v.set_run(PANE, ssh(true));
    hook(&v, PANE, Some(7), &prompt("session-1", "over ssh"));
    until("a feed", || (kind(&v) == ViewKind::Feed).then_some(()));
    assert_eq!(v.feed_agent(PANE), Some(Agent::ClaudeCode));
    let end = serde_json::json!({"agent":"claude","session_id":"session-1",
        "hook_event_name":"SessionEnd"});
    hook(&v, PANE, Some(7), &end);
    until("none", || (kind(&v) == ViewKind::None).then_some(()));
}

#[test]
fn a_view_is_only_its_own_phones() {
    let home = Scratch::new("own");
    let v = start(LONG);
    v.set_run(PANE, run(Some(Agent::ClaudeCode), Some(7), &home.0));
    hook(&v, PANE, Some(7), &prompt("session-1", "hello"));
    let id = opened(&v, PANE, "a", ask(50, 20));
    assert!(stream(&v, id, "a").is_some());
    for (view, phone) in [
        (id, "b"),
        (id, ""),
        (id - 1, "a"),
        (LAST_ID, "b"),
        (FIRST_ID, "a"),
    ] {
        assert!(stream(&v, view, phone).is_none(), "{view} {phone}");
    }
    // keys never go to a feed, its own phone's neither
    for phone in ["a", "b"] {
        let r = v.answer(&Request::RemoteInput {
            pane: id,
            device: "Phone".into(),
            phone: phone.into(),
            command: None,
            keys: None,
            text: Some("x".into()),
        });
        assert_eq!(r.unwrap().error.as_deref(), Some("no such pane"));
    }
    // a pane is the window's to answer
    assert!(
        v.answer(&Request::RemoteUpload {
            pane: PANE,
            device: String::new(),
            phone: String::new(),
            name: String::new(),
            check: true,
        })
        .is_none()
    );
    // a view-only phone sees a feed
    let see = ViewAsk {
        operate: false,
        ..ask(50, 20)
    };
    let seen = opened(&v, PANE, "see", see);
    assert!(stream(&v, seen, "see").is_some());
}

#[test]
fn a_view_ends_with_unview_the_pane_and_remote_access() {
    let home = Scratch::new("ends");
    let v = start(LONG);
    let show = |pane| {
        v.set_run(pane, run(Some(Agent::ClaudeCode), Some(7), &home.0));
        hook(&v, pane, Some(7), &prompt("session-1", "hello"));
        let id = opened(&v, pane, "a", ask(50, 20));
        (id, stream(&v, id, "a").unwrap())
    };
    let gone = |s: &mut Box<dyn StreamFeed>| {
        until("the end", || {
            matches!(s.next(Duration::from_millis(20)), StreamEvent::End(_)).then_some(())
        })
    };
    let (id, mut s) = show(1);
    v.unview(1, "b");
    assert!(v.body(id, "a").is_some(), "another phone closed its own");
    v.unview(1, "a");
    gone(&mut s);
    let (_, mut s) = show(2);
    v.closed(2);
    gone(&mut s);
    assert!(!v.watched().0.contains(&2));
    let (_, mut s) = show(3);
    v.set_on(false);
    gone(&mut s);
    assert!(v.view(3, "a", ask(50, 20)).is_err());
    assert!(v.watched().0.contains(&3), "the agent is still followed");
}

#[test]
fn a_view_nobody_uses_closes_and_opens_again_when_asked() {
    let home = Scratch::new("lease");
    let v = start(Duration::from_millis(1500));
    v.set_run(PANE, run(Some(Agent::ClaudeCode), Some(7), &home.0));
    hook(&v, PANE, Some(7), &prompt("session-1", "hello"));
    let id = opened(&v, PANE, "a", ask(50, 20));
    // streamed and asked for: it stays
    let s = stream(&v, id, "a").unwrap();
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(3) {
        assert_eq!(v.view(PANE, "a", POLL).unwrap().view, Some(id));
        std::thread::sleep(Duration::from_millis(50));
    }
    // the phone stops the stream, the gateway still asks
    drop(s);
    let closed = until("closed", || {
        Some(v.view(PANE, "a", POLL).unwrap()).filter(|a| a.view.is_none())
    });
    assert_eq!(closed.kind, ViewKind::Feed);
    assert!(v.viewers().is_empty(), "the normal owner rule is back");
    assert!(
        v.view(PANE, "a", ask(50, 20))
            .unwrap()
            .view
            .is_some_and(|n| n != id)
    );
    // the phone is gone: nobody asks
    until("no entry", || {
        v.shared.lock().unwrap().entries.is_empty().then_some(())
    });
}

#[test]
fn views_are_bounded_and_the_oldest_unused_goes() {
    let v = start(LONG);
    let home = Scratch::new("many");
    let open = |pane, phone: &str| {
        v.set_run(pane, run(Some(Agent::ClaudeCode), Some(7), &home.0));
        hook(&v, pane, Some(7), &prompt("session-1", "hello"));
        opened(&v, pane, phone, ask(50, 20))
    };
    let ids: Vec<u64> = (1..=4).map(|p| open(p, "a")).collect();
    // the first is streamed: the second is the oldest unused one
    let _s = stream(&v, ids[0], "a").unwrap();
    open(5, "a");
    let has = |id| v.body(id, "a").is_some();
    assert!(has(ids[0]) && !has(ids[1]) && has(ids[2]) && has(ids[3]));
    // the gateway goes on asking for it: it takes no place back
    let kept = v.view(2, "a", POLL).unwrap();
    assert_eq!((kept.kind, kept.view), (ViewKind::Feed, None));
    assert!(has(ids[2]));
    for phone in ["b", "c", "d", "e"] {
        (1..=4).for_each(|p| {
            open(p, phone);
        });
    }
    let s = v.shared.lock().unwrap();
    assert_eq!(s.entries.len(), MAX_VIEWS);
    assert!(
        s.entries.iter().any(|e| e.phone == "a" && e.pane == 1),
        "it is streamed"
    );
}

#[test]
fn broken_and_forged_messages_do_no_harm() {
    let home = Scratch::new("forged");
    let secret = home.0.join("secret-session-1.jsonl");
    std::fs::write(&secret, claude_line("the secret")).unwrap();
    std::fs::create_dir_all(home.0.join("projects")).unwrap();
    let v = start(LONG);
    v.set_run(PANE, run(Some(Agent::ClaudeCode), Some(7), &home.0));
    for part in [
        "",
        ";",
        "1;1/1;",
        "1;1/1;{",
        "1;0/0;{}",
        "9;1/99999999;{}",
        "\u{1b}[2J",
        "1;1/1;[1,2]",
        "2;1/1;{\"session_id\":7}",
        "3;1/1;{\"hook_event_name\":\"SessionStart\"}",
    ] {
        v.part(PANE, Some(7), part.into());
    }
    let mut p = prompt("session-1", "\u{1b}]52;c;aGk=\u{7}shown");
    p["transcript_path"] = secret.to_str().unwrap().into();
    hook(&v, PANE, Some(7), &p);
    let id = opened(&v, PANE, "a", ask(50, 20));
    shows(&v, id, "a", "shown");
    std::thread::sleep(FILE_WAIT);
    let text = canvas(&v, id, "a").text().join("\n");
    assert!(!text.contains("secret") && !text.contains("aGk"), "{text}");
}

const FILE_WAIT: Duration = Duration::from_millis(1200);

fn claude_line(text: &str) -> String {
    let line = serde_json::json!({"type":"user","uuid":"u-1","sessionId":"session-1",
        "message":{"role":"user","content":text}});
    format!("{line}\n")
}

#[test]
fn the_session_file_fills_what_the_hooks_did_not_say_and_is_followed() {
    use std::io::Write;
    let home = Scratch::new("file");
    let dir = home.0.join("projects/p");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("session-1.jsonl");
    std::fs::write(&file, claude_line("asked before")).unwrap();
    let v = start(LONG);
    v.set_run(PANE, run(Some(Agent::ClaudeCode), Some(7), &home.0));
    let mut s = starts("session-1");
    s["transcript_path"] = file.to_str().unwrap().into();
    hook(&v, PANE, Some(7), &s);
    let id = opened(&v, PANE, "a", ask(50, 20));
    shows(&v, id, "a", "asked before");
    // no hook tells of this one
    let more = claude_line("written later").replace("u-1", "u-2");
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .open(&file)
        .unwrap();
    f.write_all(more.as_bytes()).unwrap();
    shows(&v, id, "a", "written later");
    // a file of another session is not read, though it may be
    let other = dir.join("session-9.jsonl");
    std::fs::write(&other, claude_line("not mine")).unwrap();
    let mut s = starts("session-2");
    s["transcript_path"] = other.to_str().unwrap().into();
    hook(&v, PANE, Some(7), &s);
    hook(&v, PANE, Some(7), &prompt("session-2", "the next session"));
    shows(&v, id, "a", "the next session");
    std::thread::sleep(FILE_WAIT);
    assert!(!canvas(&v, id, "a").text().join("\n").contains("not mine"));
}

#[test]
fn a_codex_view_follows_its_rollout_file_and_ends_with_codex() {
    use std::io::Write;
    const ROLLOUT: &str =
        include_str!("../../../rift-core/testdata/agent_view/codex.rollout.jsonl");
    let home = Scratch::new("codex");
    let dir = home.0.join("sessions/2026/12/24");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("rollout-2026-12-24-session-1.jsonl");
    // the turn began: its start and the user's message
    let (head, rest) = ROLLOUT.split_at(ROLLOUT.match_indices('\n').nth(1).unwrap().0 + 1);
    std::fs::write(&file, head).unwrap();
    let v = start(LONG);
    v.set_run(PANE, run(Some(Agent::Codex), Some(7), &home.0));
    hook(
        &v,
        PANE,
        Some(7),
        &serde_json::json!({"agent":"codex","session_id":"session-1","cwd":"/tmp",
            "hook_event_name":"SessionStart","transcript_path":file}),
    );
    let id = opened(&v, PANE, "a", ask(50, 20));
    shows(&v, id, "a", "Write one sentence about");
    // Codex has no hook for its text: the file alone tells it
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .open(&file)
        .unwrap();
    f.write_all(rest.as_bytes()).unwrap();
    shows(&v, id, "a", "I found it in");
    v.set_run(PANE, None);
    until("no view", || (kind(&v) == ViewKind::None).then_some(()));
}

#[test]
fn a_flood_never_waits_and_a_busy_worker_blocks_nobody() {
    let home = Scratch::new("flood");
    let v = start(LONG);
    v.set_run(PANE, run(Some(Agent::ClaudeCode), Some(7), &home.0));
    hook(&v, PANE, Some(7), &prompt("session-1", "hello"));
    let id = opened(&v, PANE, "a", ask(50, 20));
    let waiting = |v: &Views| v.waiting.lock().unwrap().get(&PANE).map_or(0, |w| w.bytes);
    let t = Instant::now();
    for i in 0..20_000 {
        v.part(PANE, Some(7), format!("{i};1/2;{{{}", "x".repeat(1000)));
        assert!(waiting(&v) <= MAX_WAITING);
    }
    assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
    // however many went, the last one is there
    hook(&v, PANE, Some(7), &prompt("session-1", "the last one"));
    shows(&v, id, "a", "the last one");
    until("the queue is empty", || (waiting(&v) == 0).then_some(()));
}

#[test]
fn a_full_queue_loses_its_oldest_messages() {
    let mut w = Waiting::default();
    let part = |i: u64| format!("{i}{}", " ".repeat(MAX_WAITING / 4));
    let lost: Vec<bool> = (0..6).map(|i| w.push(Some(i), part(i))).collect();
    assert_eq!(lost, [false, false, false, true, true, true]);
    let left: Vec<_> = std::iter::from_fn(|| w.pop()).map(|(b, _)| b).collect();
    assert_eq!(left, [Some(3), Some(4), Some(5)]);
    assert_eq!(w.bytes, 0);
}

/// `cargo test -p rift-terminal --release agent_views -- --ignored --nocapture`
#[test]
#[ignore = "a measurement"]
fn measure() {
    let home = Scratch::new("measure");
    let v = start(LONG);
    v.set_run(PANE, run(Some(Agent::ClaudeCode), Some(7), &home.0));
    hook(&v, PANE, Some(7), &prompt("session-1", "hello"));
    let id = opened(&v, PANE, "a", ask(50, 38));
    let mut s = stream(&v, id, "a").unwrap();
    let step = |i: usize| {
        serde_json::json!({"agent":"claude","session_id":"session-1","cwd":"/tmp",
            "hook_event_name":"PreToolUse","tool_use_id":format!("t{i}"),"tool_name":"Bash",
            "tool_input":{"command":format!("echo mark-{i}-")}})
    };
    let mut times: Vec<Duration> = (0..100)
        .map(|i| {
            let t = Instant::now();
            hook(&v, PANE, Some(7), &step(i));
            let mark = format!("mark-{i}-");
            let mut got = String::new();
            while !got.contains(&mark) {
                match s.next(Duration::from_secs(1)) {
                    StreamEvent::Bytes { data, .. } => got += &String::from_utf8_lossy(&data),
                    StreamEvent::Start { repaint, .. } => got += &String::from_utf8_lossy(&repaint),
                    _ => {}
                }
            }
            t.elapsed()
        })
        .collect();
    times.sort();
    println!(
        "hook to stream: median {:?}, worst {:?}",
        times[50], times[99]
    );
    let mut worst = Duration::ZERO;
    let all = Instant::now();
    for i in 0..5000 {
        let t = Instant::now();
        hook(&v, PANE, Some(7), &step(1000 + i));
        worst = worst.max(t.elapsed());
    }
    println!(
        "5000 events: {:?} on the reader, worst {worst:?}",
        all.elapsed()
    );
    let mut ticks: Vec<Duration> = (0..1000)
        .map(|_| {
            let t = Instant::now();
            let _ = (v.watched(), v.viewers());
            v.set_run(PANE, run(Some(Agent::ClaudeCode), Some(7), &home.0));
            std::thread::sleep(Duration::from_micros(200));
            t.elapsed() - Duration::from_micros(200)
        })
        .collect();
    ticks.sort();
    println!(
        "one look meanwhile: median {:?}, worst {:?}",
        ticks[500], ticks[999]
    );
    until("done", || {
        let waiting = v.waiting.lock().unwrap();
        waiting[&PANE].parts.is_empty().then_some(())
    });
    println!("5000 events shown after {:?}", all.elapsed());
}

#[cfg(unix)]
mod opencode {
    use super::*;
    use rift_core::sys;

    /// A program named `opencode`: lists one session of `dir`, and on it
    /// echoes what it reads. Each start is a line in `starts`.
    fn fake(s: &Scratch) -> PathBuf {
        let bin = s.0.join("opencode");
        let dir = s.0.to_str().unwrap();
        std::fs::write(
            &bin,
            format!(
                "#!/bin/sh\n\
                 if [ \"$1\" = session ]; then\n\
                 echo '[{{\"id\":\"ses_abcdefgh12\",\"title\":\"Fix it\",\"directory\":\"{dir}\",\"updated\":5}}]'\n\
                 exit; fi\n\
                 echo \"$$ $*\" >> '{dir}/starts'\n\
                 if [ \"$1\" = -s ]; then trap '' HUP TERM; sleep 1000 & echo \"$!\" >> '{dir}/kids'; fi\n\
                 stty size; echo \"on $2\"\n\
                 while read -r line; do echo \"got $line\"; [ \"$line\" = quit ] && exit; done\n\
                 sleep 1000\n"
            ),
        )
        .unwrap();
        sys::set_mode(&bin, 0o755).unwrap();
        bin
    }

    fn lines(p: &Path) -> Vec<String> {
        let all = std::fs::read_to_string(p).unwrap_or_default();
        all.lines().map(str::to_string).collect()
    }

    fn pane(bin: &Path, s: &Scratch) -> rift_pty::Session {
        rift_pty::Session::spawn(rift_pty::SpawnOptions {
            id: PANE,
            size: rift_pty::GridSize {
                cols: 100,
                rows: 30,
            },
            cell_size: (8, 16),
            shell: Some(bin.to_str().unwrap().into()),
            args: Vec::new(),
            working_directory: Some(s.0.clone()),
            env: Vec::new(),
            scrollback: 100,
            observer: Arc::new(|_, _| {}),
            replay: None,
            service: None,
            kept: None,
            clipboard: rift_pty::ClipboardAccess::Off,
            ambiguous_wide: false,
        })
        .unwrap()
    }

    fn run_of(p: &rift_pty::Session, title: &str) -> Option<Run> {
        Some(Run {
            agent: Some(Agent::OpenCode),
            block: Some(7),
            remote: false,
            shell: p.shell_ref(),
            env: Vec::new(),
            // where the shell was: the program was started with
            // `cd project && opencode`
            cwd: Some("/".into()),
            title: title.into(),
        })
    }

    fn screen(v: &Views, id: u64) -> String {
        v.with_program(id, |s| s.screen_rows().join("\n"))
            .unwrap_or_default()
    }

    fn text(v: &Views, id: u64, phone: &str, text: &str) -> Response {
        v.answer(&Request::RemoteInput {
            pane: id,
            device: "Phone".into(),
            phone: phone.into(),
            command: None,
            keys: None,
            text: Some(text.into()),
        })
        .unwrap()
    }

    fn enter(v: &Views, id: u64) -> Response {
        v.answer(&Request::RemoteInput {
            pane: id,
            device: "Phone".into(),
            phone: "a".into(),
            command: None,
            keys: Some(vec!["enter".into()]),
            text: None,
        })
        .unwrap()
    }

    fn dead(pid: &str) {
        let pid = pid.parse().unwrap();
        until("the process is gone", || {
            (!sys::process_alive(pid)).then_some(())
        });
    }

    #[test]
    fn the_program_runs_again_on_its_session_for_one_phone_and_leaves_nothing() {
        let s = Scratch::new("opencode");
        let bin = fake(&s);
        let own = pane(&bin, &s);
        until("the pane's own", || {
            (lines(&s.0.join("starts")).len() == 1).then_some(())
        });
        let v = start(LONG);
        // no title of a session: which one it is cannot be told
        v.set_run(PANE, run_of(&own, "OpenCode"));
        v.view(PANE, "a", ask(50, 20)).unwrap();
        std::thread::sleep(Duration::from_millis(900));
        assert_eq!(v.view(PANE, "a", POLL).unwrap(), View::default());
        v.set_run(PANE, run_of(&own, "OC | Fix it"));
        let id = opened(&v, PANE, "a", POLL);
        assert_eq!(v.view(PANE, "a", POLL).unwrap().kind, ViewKind::Program);
        until("its screen", || {
            let t = screen(&v, id);
            (t.contains("20 50") && t.contains("on ses_abcdefgh12")).then_some(())
        });
        // a view-only phone starts none
        let see = ViewAsk {
            operate: false,
            ..ask(60, 20)
        };
        v.view(PANE, "see", see).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(v.view(PANE, "see", see).unwrap().view, None);
        assert_eq!(lines(&s.0.join("starts")).len(), 2);
        // only its own phone types into it
        assert!(!text(&v, id, "b", "no").ok);
        assert!(text(&v, id, "a", "hello").ok && enter(&v, id).ok);
        until("its echo", || {
            screen(&v, id).contains("got hello").then_some(())
        });
        assert!(!screen(&v, id).contains("no"));
        v.view(PANE, "a", ask(70, 25)).unwrap();
        until("the new size", || {
            let size = v.with_program(id, |s| s.size())?;
            ((size.cols, size.rows) == (70, 25)).then_some(())
        });
        // it ends with the view, with what it started, though it ignores
        // that it was told to; the pane's own goes on
        v.unview(PANE, "a");
        let starts = lines(&s.0.join("starts"));
        assert!(starts[1].ends_with("-s ses_abcdefgh12"), "{starts:?}");
        dead(starts[1].split(' ').next().unwrap());
        dead(&lines(&s.0.join("kids"))[0]);
        assert!(own.exit_status().is_none());
    }

    /// Every message that could reach view `id`, as `phone` sends it.
    fn all_messages(id: u64, phone: &str) -> Vec<Request> {
        let input = |keys: Option<&str>, text: Option<&str>| Request::RemoteInput {
            pane: id,
            device: "Phone".into(),
            phone: phone.into(),
            command: None,
            keys: keys.map(|k| vec![k.into()]),
            text: text.map(Into::into),
        };
        vec![
            input(Some("enter"), None),
            input(None, Some("typed")),
            Request::RemotePaste {
                pane: id,
                device: "Phone".into(),
                phone: phone.into(),
                text: "pasted".into(),
            },
            Request::RemoteMouse {
                pane: id,
                phone: phone.into(),
                col: 1,
                row: 1,
            },
            Request::RemoteScroll {
                pane: id,
                phone: Some(phone.into()),
                lines: 3,
                operate: true,
            },
            Request::RemoteStream {
                pane: id,
                after: None,
                phone: phone.into(),
                owner: true,
            },
        ]
    }

    #[test]
    fn a_phone_that_may_only_view_starts_and_reaches_no_program() {
        let s = Scratch::new("opencode-see");
        let own = pane(&fake(&s), &s);
        let starts = || lines(&s.0.join("starts"));
        until("the pane's own", || (starts().len() == 1).then_some(()));
        let v = start(LONG);
        v.set_run(PANE, run_of(&own, "OC | Fix it"));
        let see = |ask: ViewAsk| ViewAsk {
            operate: false,
            ..ask
        };
        let id = opened(&v, PANE, "a", ask(50, 20));
        until("it reads", || {
            screen(&v, id).contains("on ses_").then_some(())
        });
        v.view(PANE, "see", see(ask(50, 20))).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(v.view(PANE, "see", see(POLL)).unwrap(), View::default());
        assert_eq!(starts().len(), 2);
        for m in all_messages(id, "see") {
            assert!(!v.answer(&m).unwrap().ok, "{m:?}");
        }
        assert!(!screen(&v, id).contains("typed") && !screen(&v, id).contains("pasted"));
        // the owner took the right to operate from the phone that had it
        let program = starts()[1].split(' ').next().unwrap().to_string();
        assert_eq!(v.view(PANE, "a", see(POLL)).unwrap().view, None);
        for m in all_messages(id, "a") {
            assert!(!v.answer(&m).unwrap().ok, "{m:?}");
        }
        dead(&program);
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(starts().len(), 2, "started again");
    }

    #[test]
    fn a_program_that_quits_is_no_view_until_the_phone_asks_and_none_outlives_rift() {
        let s = Scratch::new("opencode-quit");
        let own = pane(&fake(&s), &s);
        until("the pane's own", || {
            (lines(&s.0.join("starts")).len() == 1).then_some(())
        });
        let v = start(LONG);
        v.set_run(PANE, run_of(&own, "OC | Fix it"));
        let id = opened(&v, PANE, "a", ask(50, 20));
        until("it reads", || {
            screen(&v, id).contains("on ses_").then_some(())
        });
        assert!(text(&v, id, "a", "quit").ok && enter(&v, id).ok);
        until("none", || {
            (v.view(PANE, "a", POLL).unwrap() == View::default()).then_some(())
        });
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(v.view(PANE, "a", POLL).unwrap().view, None);
        let again = opened(&v, PANE, "a", ask(50, 20));
        assert_ne!(again, id);
        until("three starts", || {
            (lines(&s.0.join("starts")).len() == 3).then_some(())
        });
        until("its child", || {
            (lines(&s.0.join("kids")).len() == 2).then_some(())
        });
        v.shut_down();
        for p in lines(&s.0.join("starts")).iter().skip(1) {
            dead(p.split(' ').next().unwrap());
        }
        lines(&s.0.join("kids")).iter().for_each(|k| dead(k));
    }
}
