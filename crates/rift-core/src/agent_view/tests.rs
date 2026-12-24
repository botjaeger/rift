//! The modules together: recorded sessions, and random ones against a real
//! terminal.

use super::feed::Body;
use super::tool::ToolState;
use super::*;
use alacritty_terminal::event::VoidListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::{Config, Term};
use serde_json::{Value, json};
use std::path::Path;

const EDIT: &str = include_str!("../../testdata/agent_view/edit.hooks.jsonl");
const EDIT_FILE: &str = include_str!("../../testdata/agent_view/edit.transcript.jsonl");
const LIST: &str = include_str!("../../testdata/agent_view/list.hooks.jsonl");
const LIST_FILE: &str = include_str!("../../testdata/agent_view/list.transcript.jsonl");
const ASK: &str = include_str!("../../testdata/agent_view/ask.hooks.jsonl");
const CODEX_FILE: &str = include_str!("../../testdata/agent_view/codex.rollout.jsonl");

// --------------------------------------------------------------- helpers --

struct Dims(usize, usize);

impl Dimensions for Dims {
    fn total_lines(&self) -> usize {
        self.1
    }
    fn screen_lines(&self) -> usize {
        self.1
    }
    fn columns(&self) -> usize {
        self.0
    }
}

struct Screen {
    term: Term<VoidListener>,
    parser: alacritty_terminal::vte::ansi::Processor,
}

impl Screen {
    fn new(size: Size) -> Screen {
        let config = Config {
            scrolling_history: 100_000,
            ..Config::default()
        };
        Screen {
            term: Term::new(config, &Dims(size.cols, size.rows), VoidListener),
            parser: Default::default(),
        }
    }

    fn write(&mut self, bytes: &[u8]) {
        self.parser.advance(&mut self.term, bytes);
    }

    /// Every row with its styles, the scrollback too, without the empty
    /// rows at the end.
    fn rows(&self) -> Vec<String> {
        let grid = self.term.grid();
        let mut out: Vec<String> = (-(grid.history_size() as i32)..grid.screen_lines() as i32)
            .map(|l| {
                let mut row = String::new();
                for c in 0..grid.columns() {
                    let cell = &grid[Line(l)][Column(c)];
                    let link = cell.hyperlink().map(|h| h.uri().to_string());
                    let look = format!("{:?}{:?}{link:?}", cell.fg, cell.flags);
                    let plain = cell.c == ' ' && link.is_none();
                    row.push(cell.c);
                    row.extend(cell.zerowidth().into_iter().flatten());
                    if !plain {
                        row.push_str(&look);
                    }
                }
                row.trim_end().to_string()
            })
            .collect();
        while out.last().is_some_and(String::is_empty) {
            out.pop();
        }
        out
    }
}

fn fresh(feed: &Feed, size: Size) -> Vec<String> {
    let mut screen = Screen::new(size);
    screen.write(&render(feed, size));
    screen.rows()
}

fn apply_all(feed: &mut Feed, hooks: &str) {
    for line in hooks.lines() {
        feed.apply(&parse_hook(line).unwrap());
    }
}

/// The text of a render without its escape sequences.
fn text(feed: &Feed, cols: usize) -> String {
    clean(&String::from_utf8(render(feed, Size::new(cols, 38))).unwrap())
}

fn hook(name: &str, mut fields: Value) -> HookEvent {
    fields["hook_event_name"] = name.into();
    for (key, value) in [("session_id", "s"), ("cwd", "~/code/project1")] {
        if fields.get(key).is_none() {
            fields[key] = value.into();
        }
    }
    parse_hook(&fields.to_string()).unwrap()
}

fn prompt(turn: &str, text: &str) -> HookEvent {
    hook(
        "UserPromptSubmit",
        json!({"prompt_id": turn, "prompt": text}),
    )
}

fn part(turn: &str, id: &str, index: u32, last: bool, text: &str) -> HookEvent {
    hook(
        "MessageDisplay",
        json!({"prompt_id": turn, "message_id": id, "index": index, "final": last, "delta": text}),
    )
}

fn pre(turn: &str, id: &str, command: &str) -> HookEvent {
    hook(
        "PreToolUse",
        json!({"prompt_id": turn, "tool_use_id": id, "tool_name": "Bash",
               "tool_input": {"command": command}}),
    )
}

fn post(turn: &str, id: &str, command: &str, out: &str) -> HookEvent {
    hook(
        "PostToolUse",
        json!({"prompt_id": turn, "tool_use_id": id, "tool_name": "Bash",
               "tool_input": {"command": command},
               "tool_response": {"stdout": out, "stderr": ""}}),
    )
}

fn stop(turn: &str, answer: &str) -> HookEvent {
    hook(
        "Stop",
        json!({"prompt_id": turn, "last_assistant_message": answer}),
    )
}

fn feed(events: &[HookEvent]) -> Feed {
    let mut feed = Feed::new(Agent::Claude);
    for e in events {
        feed.apply(e);
    }
    feed
}

fn file(lines: &[Value]) -> Vec<u8> {
    let mut out = String::new();
    for l in lines {
        out.push_str(&l.to_string());
        out.push('\n');
    }
    out.into_bytes()
}

fn said(uuid: &str, block: Value) -> Value {
    json!({"type": "assistant", "uuid": uuid, "cwd": "~/code/project1",
           "message": {"role": "assistant", "content": [block]}})
}

fn typed(turn: &str, content: Value) -> Value {
    json!({"type": "user", "uuid": format!("u-{turn}"), "promptId": turn,
           "message": {"role": "user", "content": content}})
}

// -------------------------------------------------------------- recorded --

#[test]
fn a_recorded_edit_looks_like_the_agent() {
    let mut f = Feed::default();
    apply_all(&mut f, EDIT);
    // Stop came before the message; the subagent at the end is not shown
    assert_eq!(
        text(&f, 80),
        "> Use the Edit tool to change greet in app.py so it returns 'hey ' as the\n  \
         prefix. Then reply with one short line.\n\n\
         ● Read(app.py)\n  ⎿  Read 3 lines\n\n\
         ● Update(app.py)\n  ⎿  Added 1 line, removed 1 line\n     \
         1  def greet(name):\n     \
         2 -    return \"hello \" + name\n     \
         2 +    return \"hey \" + name\n\n\
         ● Changed greet in app.py so it returns \"hey \" + name instead of \"hello \" + name."
            .replace(
                "so it returns \"hey \" + name instead of \"hello \" + name.",
                "so it returns \"hey \" + name instead of \"hello \" +\n  name."
            )
    );
    assert!(!f.running());
}

#[test]
fn the_wait_for_an_answer_shows() {
    let mut f = Feed::default();
    let mut seen = Vec::new();
    for line in ASK.lines() {
        f.apply(&parse_hook(line).unwrap());
        seen.push(text(&f, 60));
    }
    assert!(seen[2].contains("⎿  Running…"), "{}", seen[2]);
    assert!(
        seen[3].contains("⎿  Waiting for your answer…"),
        "{}",
        seen[3]
    );
    assert!(seen[3].ends_with("✻ Working…"));
    let last = seen.last().unwrap();
    assert!(
        last.contains("⎿  · Which colour do you prefer? → Green"),
        "{last}"
    );
    assert!(last.ends_with("● You chose Green."), "{last}");
}

/// Hooks and session file show the same steps, in each order of the two.
#[test]
fn a_session_file_adds_nothing_the_hooks_told() {
    for (hooks, file) in [(EDIT, EDIT_FILE), (LIST, LIST_FILE)] {
        let mut live = Feed::default();
        apply_all(&mut live, hooks);
        let want = text(&live, 60);
        assert!(!History::new(Agent::Claude).push(file.as_bytes(), &mut live));
        assert_eq!(text(&live, 60), want);

        let mut both = Feed::default();
        History::new(Agent::Claude).push(file.as_bytes(), &mut both);
        assert_eq!(text(&both, 60), want, "the file alone");
        apply_all(&mut both, hooks);
        assert_eq!(text(&both, 60), want, "then the hooks");

        // the file grows between the hooks
        for ahead in 0..hooks.lines().count() {
            let (mut f, mut h) = (Feed::default(), History::new(Agent::Claude));
            let mut records = file.split_inclusive('\n');
            for (n, line) in hooks.lines().enumerate() {
                f.apply(&parse_hook(line).unwrap());
                if n >= ahead {
                    h.push(records.next().unwrap_or("").as_bytes(), &mut f);
                }
            }
            for r in records {
                h.push(r.as_bytes(), &mut f);
            }
            assert_eq!(text(&f, 60), want, "the file starts at {ahead}");
        }
    }
}

#[test]
fn a_codex_rollout() {
    let mut f = Feed::new(Agent::Codex);
    History::new(Agent::Codex).push(CODEX_FILE.as_bytes(), &mut f);
    assert_eq!(
        text(&f, 100),
        "> Write one sentence about terminals, then change 'hi ' to 'hello ' in app.py by editing the file.\n\n\
         ● Terminals run commands and show their output. I’ll inspect the file, then make the requested text\n  \
         edit.\n\n\
         ● Bash(rg -n -C 2 'hi ' app.py)\n  ⎿  rg: app.py: IO error for operation on app.py: No such file or directory (os error 2)\n\n\
         ● Bash(rg -n -F 'hi ' work/c1/app.py work/oc1/app.py work/cx1/app.py)\n  \
         ⎿  work/cx1/app.py:2:    return \"hi \" + name\n\n\
         ● I found it in work/cx1/app.py."
    );
    let state = |n: usize| match &f.items()[n].body {
        Body::Tool { tool, .. } => tool.state,
        _ => panic!(),
    };
    assert_eq!((state(2), state(3)), (ToolState::Failed, ToolState::Done));
}

/// A Codex hook has the ids of the model, the rollout its own.
#[test]
fn codex_hooks_and_rollout_meet() {
    let base = |name: &str, more: Value| {
        let mut v = json!({"agent": "codex", "turn_id": "id-31"});
        v.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        hook(name, v)
    };
    let bash = json!({"command": "rg -n -C 2 'hi ' app.py"});
    let mut f = Feed::default();
    f.apply(&base("UserPromptSubmit", json!({"prompt":
        "Write one sentence about terminals, then change 'hi ' to 'hello ' in app.py by editing the file."})));
    f.apply(&base(
        "PreToolUse",
        json!({"tool_name": "Bash", "tool_use_id": "call_1", "tool_input": bash}),
    ));
    f.apply(&base(
        "Stop",
        json!({"last_assistant_message": "I found it in `work/cx1/app.py`."}),
    ));
    assert_eq!(f.agent(), Agent::Codex);
    History::new(Agent::Codex).push(CODEX_FILE.as_bytes(), &mut f);
    let mut alone = Feed::new(Agent::Codex);
    History::new(Agent::Codex).push(CODEX_FILE.as_bytes(), &mut alone);
    assert_eq!(text(&f, 80), text(&alone, 80));
    // and once more: known by the id of the file too
    assert!(!History::new(Agent::Codex).push(CODEX_FILE.as_bytes(), &mut f));
}

#[test]
fn an_older_rollout_has_other_records() {
    let e = |payload: Value| json!({"timestamp": payload["type"], "type": "event_msg", "payload": payload});
    let mut f = Feed::new(Agent::Codex);
    let lines = [
        json!({"type": "response_item", "payload": {"type": "message", "role": "user",
            "content": [{"type": "input_text", "text": "instructions"}]}}),
        e(json!({"type": "task_started", "turn_id": "t"})),
        e(json!({"type": "user_message", "message": "go"})),
        e(
            json!({"type": "exec_command_end", "call_id": "c1", "command": ["bash", "-lc", "ls"],
            "aggregated_output": "a\nb\n", "exit_code": 0}),
        ),
        e(
            json!({"type": "patch_apply_end", "call_id": "c2", "success": true, "changes":
            {"a.rs": {"type": "update", "unified_diff": "@@ -4,2 +4,2 @@\n x\n-y\n+z\n"}}}),
        ),
        e(
            json!({"type": "mcp_tool_call_end", "call_id": "c3", "invocation":
            {"server": "docs", "tool": "find", "arguments": {"q": "x"}},
            "result": {"Ok": {"content": [{"type": "text", "text": "found"}]}}}),
        ),
        e(json!({"type": "agent_message", "message": "done"})),
        e(json!({"type": "turn_aborted", "turn_id": "t"})),
    ];
    History::new(Agent::Codex).push(&file(&lines), &mut f);
    assert_eq!(
        text(&f, 60),
        "> go\n\n● Bash(ls)\n  ⎿  a\n     b\n\n● Update(a.rs)\n  \
         ⎿  Added 1 line, removed 1 line\n     4  x\n     5 -y\n     5 +z\n\n\
         ● docs - find (MCP)(q: \"x\")\n  ⎿  found\n\n● done\n\n● Interrupted"
    );
}

// ---------------------------------------------------------------- events --

#[test]
fn unknown_events_and_fields_are_skipped() {
    assert!(parse_hook("[]").is_none());
    assert!(parse_hook("{\"hook_event_name\":\"Stop\"}").is_none());
    assert!(parse_hook("{\"session_id\":\"s\",").is_none());
    let mut f = feed(&[prompt("p", "hi")]);
    let before = text(&f, 40);
    for (name, fields) in [
        ("PreCompact", json!({"x": 1})),
        ("Notification", json!({"message": "x"})),
        ("SessionStart", json!({})),
    ] {
        assert!(!f.apply(&hook(name, fields)));
    }
    assert_eq!(text(&f, 40), before);
    // fields of other types
    f.apply(&hook(
        "PreToolUse",
        json!({"tool_name": 3, "tool_input": 4, "tool_use_id": "t"}),
    ));
    f.apply(&hook(
        "PostToolUse",
        json!({"tool_name": "Edit", "tool_use_id": "u",
        "tool_input": [1], "tool_response": {"structuredPatch": [1, {"lines": [2, "+x"]}]}}),
    ));
    f.apply(&hook(
        "MessageDisplay",
        json!({"index": -1, "final": "x", "delta": ["y"]}),
    ));
    assert!(text(&f, 40).contains("Added 1 line"));
}

#[test]
fn a_subagent_shows_only_its_task_line() {
    let mut f = feed(&[
        prompt("p", "go"),
        hook(
            "PreToolUse",
            json!({"prompt_id": "p", "tool_use_id": "t", "tool_name": "Task",
            "tool_input": {"description": "find it", "prompt": "long"}}),
        ),
        hook(
            "PreToolUse",
            json!({"prompt_id": "p", "tool_use_id": "sub", "tool_name": "Bash",
            "agent_id": "a", "tool_input": {"command": "secret"}}),
        ),
        hook(
            "MessageDisplay",
            json!({"prompt_id": "p", "message_id": "m", "index": 0,
            "final": true, "delta": "inner", "agent_id": "a"}),
        ),
    ]);
    // its Stop does not end the turn
    f.apply(&hook("Stop", json!({"prompt_id": "p", "agent_id": "a"})));
    assert!(f.running());
    f.apply(&hook(
        "PostToolUse",
        json!({"prompt_id": "p", "tool_use_id": "t",
        "tool_name": "Task", "tool_input": {"description": "find it"},
        "tool_response": {"totalToolUseCount": 3, "totalDurationMs": 4200}}),
    ));
    assert_eq!(
        text(&f, 60),
        "> go\n\n● Task(find it)\n  ⎿  Done (3 tool uses · 4s)\n\n✻ Working…"
    );
}

#[test]
fn an_answer_no_message_told_comes_from_stop() {
    let events = [prompt("p", "go"), stop("p", "the answer")];
    let mut f = feed(&events);
    assert_eq!(text(&f, 40), "> go\n\n● the answer");
    // a message that was told completes, and does not come twice
    f = feed(&[
        prompt("p", "go"),
        part("p", "m", 0, false, "the "),
        stop("p", "the answer"),
    ]);
    assert_eq!(text(&f, 40), "> go\n\n● the answer");
    f.apply(&part("p", "m", 1, true, "answer"));
    assert_eq!(text(&f, 40), "> go\n\n● the answer");
    // the message before it is another one
    f = feed(&[
        prompt("p", "go"),
        part("p", "m", 0, true, "look"),
        stop("p", "found"),
    ]);
    assert_eq!(text(&f, 40), "> go\n\n● look\n\n● found");
}

#[test]
fn a_late_message_that_only_begins_alike_is_its_own() {
    let mut f = feed(&[prompt("p", "go"), stop("p", "I see the end")]);
    f.apply(&part("p", "m", 0, false, "I see"));
    f.apply(&part("p", "m", 1, true, " a bug"));
    assert_eq!(text(&f, 40), "> go\n\n● I see the end\n\n● I see a bug");
}

#[test]
fn parts_in_another_order_wait_for_the_first() {
    let mut f = feed(&[prompt("p", "go"), part("p", "m", 1, false, "two ")]);
    assert_eq!(text(&f, 40), "> go\n\n✻ Working…");
    f.apply(&part("p", "m", 0, false, "one "));
    f.apply(&part("p", "m", 3, true, "four"));
    // the message ended: a lost part does not hide the rest
    assert_eq!(text(&f, 40), "> go\n\n● one two four\n\n✻ Working…");
    f.apply(&part("p", "m", 2, false, "three "));
    assert_eq!(text(&f, 40), "> go\n\n● one two three four\n\n✻ Working…");
}

#[test]
fn a_repeated_part_or_end_changes_nothing() {
    let mut f = feed(&[prompt("p", "go"), part("p", "m", 0, true, "one")]);
    assert!(!f.apply(&part("p", "m", 0, true, "other")));
    f.apply(&stop("p", "first end"));
    f.apply(&part("p", "n", 0, true, "after a stop hook"));
    let want = "> go\n\n● one\n\n● first end\n\n● after a stop hook";
    assert_eq!(text(&f, 40), want);
    assert!(!f.apply(&stop("p", "first end")));
    assert_eq!(text(&f, 40), want);
}

#[test]
fn a_rollout_with_both_kinds_of_records_shows_one() {
    let e = |payload: Value| json!({"timestamp": payload["type"], "type": "event_msg", "payload": payload});
    let lines = [
        e(json!({"type": "item_completed", "turn_id": "t", "item":
            {"type": "AgentMessage", "id": "i", "content": [{"type": "Text", "text": "done"}]}})),
        e(json!({"type": "agent_message", "message": "done"})),
    ];
    let mut f = Feed::new(Agent::Codex);
    History::new(Agent::Codex).push(&file(&lines), &mut f);
    assert_eq!(text(&f, 40), "● done");
}

#[test]
fn only_the_end_of_a_file_is_read() {
    let s = Scratch::new("end");
    let (root, path) = (s.0.join("root"), s.0.join("root/p/a.jsonl"));
    let mut bytes = file(&[typed("a", json!("far back"))]);
    let filler = file(&[json!({"type": "attachment", "x": "x".repeat(1 << 20)})]);
    for _ in 0..9 {
        bytes.extend(&filler);
    }
    bytes.extend(file(&[typed("b", json!("near"))]));
    std::fs::write(&path, bytes).unwrap();
    let mut f = Feed::default();
    let mut session = SessionFile::open(&path, &root, Agent::Claude).unwrap();
    while session.read_into(&mut f).unwrap() {}
    assert_eq!(text(&f, 40), "… Earlier steps are not shown\n\n> near");
}

#[test]
fn parallel_tools_and_late_starts() {
    let mut f = feed(&[
        prompt("p", "go"),
        pre("p", "a", "one"),
        pre("p", "b", "two"),
        post("p", "b", "two", "B"),
        post("p", "c", "three", "C"),
        pre("p", "c", "three"),
    ]);
    assert_eq!(
        text(&f, 40),
        "> go\n\n● Bash(one)\n  ⎿  Running…\n\n● Bash(two)\n  ⎿  B\n\n\
         ● Bash(three)\n  ⎿  C\n\n✻ Working…"
    );
    // the turn ends without the result, which then comes
    f.apply(&stop("p", ""));
    assert!(text(&f, 40).contains("● Bash(one)\n  ⎿  No result"));
    f.apply(&post("p", "a", "one", "A"));
    assert!(text(&f, 40).contains("● Bash(one)\n  ⎿  A"));
    assert!(!f.running());
}

#[test]
fn an_old_turn_does_not_touch_the_new_one() {
    let mut f = feed(&[
        prompt("p", "one"),
        pre("p", "a", "ls"),
        prompt("q", "two"),
        pre("q", "b", "pwd"),
        stop("p", "late"),
    ]);
    assert!(f.running());
    assert_eq!(
        text(&f, 40),
        "> one\n\n● Bash(ls)\n  ⎿  No result\n\n● late\n\n> two\n\n\
         ● Bash(pwd)\n  ⎿  Running…\n\n✻ Working…"
    );
    assert!(f.end_turn());
    assert!(!f.running());
    assert!(!text(&f, 40).contains("Running"));
}

#[test]
fn errors_show_and_end_the_turn() {
    let mut f = feed(&[prompt("p", "go")]);
    f.apply(&hook(
        "PostToolUseFailure",
        json!({"prompt_id": "p", "tool_use_id": "a",
        "tool_name": "Bash", "tool_input": {"command": "x"}, "error": "Exit code 1\nboom"}),
    ));
    let failure = hook(
        "StopFailure",
        json!({"prompt_id": "p", "error": "rate_limit"}),
    );
    assert!(f.apply(&failure));
    assert!(!f.apply(&failure));
    assert_eq!(
        text(&f, 40),
        "> go\n\n● Bash(x)\n  ⎿  Exit code 1\n     boom\n\n● rate_limit"
    );
}

#[test]
fn a_new_session_starts_over_but_not_one_a_step_started() {
    let mut f = feed(&[prompt("p", "go"), pre("p", "a", "claude -p hi")]);
    let other = |name: &str| {
        hook(
            name,
            json!({"session_id": "n", "prompt_id": "x", "prompt": "hi"}),
        )
    };
    assert!(!f.apply(&other("SessionStart")));
    assert!(!f.apply(&other("UserPromptSubmit")));
    f.apply(&post("p", "a", "claude -p hi", "hello"));
    assert!(!f.apply(&other("Stop")));
    assert!(!f.apply(&other("SessionEnd")));
    assert_eq!(f.session(), "s");
    assert!(f.apply(&other("UserPromptSubmit")));
    assert_eq!(
        (f.session(), text(&f, 40).as_str()),
        ("n", "> hi\n\n✻ Working…")
    );
}

#[test]
fn control_characters_never_reach_the_terminal() {
    let evil = "a\x1b]0;title\x07b\x1b[31mc\u{9b}2Jd\u{202e}e\u{7f}f\x08g\x1b]52;c;eA==\x1b\\h\x1bPq\x1b\\i";
    assert_eq!(clean(evil), "abc2Jdefghi");
    assert_eq!(clean("a\tb\nc\r"), "a\tb\nc");
    // one that does not end hides nothing
    assert_eq!(clean("a\x1b]0;text"), "a]0;text");
    let tool = |name: &str, more: Value| {
        let mut v = json!({"prompt_id": "p", "tool_use_id": evil, "tool_name": evil,
            "tool_input": {"command": evil, evil: evil}});
        v.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        hook(name, v)
    };
    let mut f = feed(&[
        prompt("p", evil),
        part("p", "m", 0, false, evil),
        part(
            "p",
            "l",
            0,
            true,
            &format!("[x](https://a.b/{evil}) <https://c.d/\x07>"),
        ),
        tool("PreToolUse", json!({})),
        tool("PostToolUse", json!({"tool_response": evil})),
        tool(
            "PostToolUse",
            json!({"tool_use_id": "2", "tool_name": "Edit", "tool_input":
            {"file_path": evil}, "tool_response": {"structuredPatch": [{"lines": [format!("+{evil}")]}]}}),
        ),
        tool(
            "PostToolUse",
            json!({"tool_use_id": "3", "tool_name": "TodoWrite",
            "tool_response": {"newTodos": [{"content": evil}]}}),
        ),
        tool(
            "PostToolUse",
            json!({"tool_use_id": "4", "tool_name": "AskUserQuestion",
            "tool_response": {"answers": {evil: evil}}}),
        ),
        tool(
            "PostToolUseFailure",
            json!({"tool_use_id": "5", "error": evil}),
        ),
        hook("StopFailure", json!({"prompt_id": "p", "error": evil})),
    ]);
    History::new(Agent::Claude).push(
        &file(&[
            typed("q", json!(evil)),
            said("a", json!({"type": "text", "text": evil})),
        ]),
        &mut f,
    );
    let mut out = String::from_utf8(render(&f, Size::new(80, 24))).unwrap();
    // what is left are the codes of the renderer
    while let Some(at) = out.find('\x1b') {
        let rest = &out[at + 1..];
        let len = match rest.strip_prefix('[') {
            Some(sgr) => {
                let end = sgr.find('m').unwrap();
                assert!(
                    sgr[..end].bytes().all(|b| b.is_ascii_digit() || b == b';'),
                    "{sgr}"
                );
                end + 2
            }
            None => {
                let link = rest.strip_prefix("]8;;").unwrap();
                let end = link.find("\x1b\\").unwrap();
                assert!(end == 0 || link.starts_with("https://"), "{link}");
                end + 6
            }
        };
        out.replace_range(at..at + 1 + len, "");
    }
    assert!(out.replace("\r\n", "\n").chars().all(shown));
}

// --------------------------------------------------------------- history --

#[test]
fn a_transcript_skips_what_the_user_did_not_see() {
    let meta = |key: &str| {
        let mut v = typed("p", json!("hidden"));
        v[key] = true.into();
        v
    };
    let mut other = typed("p", json!("hidden"));
    other["origin"] = json!({"kind": "task-notification"});
    let lines = [
        meta("isMeta"),
        meta("isSidechain"),
        meta("isCompactSummary"),
        other,
        json!({"type": "attachment", "message": {"content": "hidden"}}),
        json!({"type": "system", "subtype": "compact_boundary", "uuid": "c"}),
        typed(
            "a",
            json!(
                "<command-message>x</command-message>\n<command-name>/model</command-name>\n<command-args>opus</command-args>"
            ),
        ),
        typed(
            "a",
            json!(
                "<local-command-stdout>\u{1b}[2mSet model to opus\u{1b}[22m</local-command-stdout>"
            ),
        ),
        typed(
            "a",
            json!("<local-command-stdout>(no content)</local-command-stdout>"),
        ),
        json!({"type": "system", "subtype": "local_command", "uuid": "l",
            "content": "<local-command-stdout></local-command-stdout>"}),
        typed(
            "b",
            json!([{"type": "text", "text": "look"}, {"type": "image", "source": {"data": "hidden"}}]),
        ),
        said("m", json!({"type": "thinking", "thinking": "hidden"})),
        said("m2", json!({"type": "text", "text": "seen"})),
        typed(
            "b",
            json!([{"type": "text", "text": "[Request interrupted by user]"}]),
        ),
    ];
    let mut f = Feed::default();
    History::new(Agent::Claude).push(&file(&lines), &mut f);
    assert_eq!(
        text(&f, 40),
        "● Conversation compacted\n\n> /model opus\n  ⎿  Set model to opus\n\n> look\n\n● seen\n\n● Interrupted"
    );
}

#[test]
fn the_output_of_the_users_own_command_is_under_it() {
    let shell = |uuid: &str, command: &str, out: &str, err: &str| {
        let mut answer = typed(
            uuid,
            json!(format!(
                "<bash-stdout>{out}</bash-stdout><bash-stderr>{err}</bash-stderr>"
            )),
        );
        answer["uuid"] = format!("answer-{uuid}").into();
        [
            typed(uuid, json!(format!("<bash-input> {command}</bash-input>"))),
            answer,
        ]
    };
    let many: Vec<String> = (1..=20).map(|n| n.to_string()).collect();
    let lines = file(
        &[
            shell("a", "echo hi", "hi", ""),
            shell("b", "true", "", ""),
            shell("c", "nope", "", "nope: not found"),
            shell("d", "seq 20", &many.join("\n"), ""),
        ]
        .concat(),
    );
    let mut f = feed(&[]);
    History::new(Agent::Claude).push(&lines, &mut f);
    let want = format!(
        "> ! echo hi\n  ⎿  hi\n\n> ! true\n  ⎿  (No output)\n\n\
         > ! nope\n  ⎿  nope: not found\n\n> ! seq 20\n  ⎿  {}\n     … +10 lines",
        many[..10].join("\n     ")
    );
    assert_eq!(text(&f, 40), want);
    assert!(!History::new(Agent::Claude).push(&lines, &mut f));
}

#[test]
fn a_turn_that_a_notice_started_shows_no_prompt() {
    let notice = "<task-notification>\n<task-id>x</task-id>\n</task-notification>";
    let mut f = feed(&[prompt("p", "go"), stop("p", "Later."), prompt("q", notice)]);
    assert!(f.running());
    assert_eq!(text(&f, 40), "> go\n\n● Later.\n\n✻ Working…");
    f.apply(&part("q", "m", 0, true, "Done."));
    f.apply(&stop("q", "Done."));
    assert_eq!(text(&f, 40), "> go\n\n● Later.\n\n● Done.");
}

fn queue(operation: &str, content: Value) -> Value {
    json!({"type": "queue-operation", "operation": operation, "sessionId": "s", "content": content})
}

/// A message the turn that runs took in (Claude Code 2.1.358).
fn added(uuid: &str, kind: &str, prompt: Value) -> Value {
    json!({"type": "attachment", "uuid": uuid, "isSidechain": false, "attachment": {
        "type": "queued_command", "prompt": prompt, "commandMode": "prompt", "origin": {"kind": kind}}})
}

#[test]
fn a_message_sent_during_a_turn_waits_and_then_has_its_place() {
    let mut f = feed(&[prompt("p", "go"), pre("p", "a", "sleep 8")]);
    let mut h = History::new(Agent::Claude);
    let call =
        json!({"type": "tool_use", "id": "a", "name": "Bash", "input": {"command": "sleep 8"}});
    let start = [typed("p", json!("go")), said("1", call)];
    assert!(!h.push(&file(&start), &mut f));
    let before = "> go\n\n● Bash(sleep 8)\n  ⎿  Running…\n\n✻ Working…";
    assert_eq!(text(&f, 40), before);

    // it waits: seen at once, below the turn
    let wait = [
        queue("enqueue", json!("say banana")),
        queue("enqueue", json!("1")),
        queue(
            "enqueue",
            json!("<task-notification>hidden</task-notification>"),
        ),
        queue(
            "enqueue",
            json!("<agent-message from=\"x\">hidden</agent-message>"),
        ),
        queue("enqueue", Value::Null),
    ];
    assert!(h.push(&file(&wait), &mut f));
    let waits = "> say banana\n  (queued)\n\n> 1\n  (queued)";
    assert_eq!(text(&f, 40), format!("{before}\n\n{waits}"));

    // taken in after the step; "1" stays, no text of another holds it
    let result = json!([{"type": "tool_result", "tool_use_id": "a", "content": ""}]);
    let taken = [
        typed("p", result),
        added(
            "q1",
            "human",
            json!([{"type": "text", "text": "say banana"}]),
        ),
        added("q2", "peer", json!("hidden")),
        queue("remove", json!("say banana")),
    ];
    assert!(h.push(&file(&taken), &mut f));
    f.apply(&part("p", "m", 0, true, "Done 11. banana"));
    let turn = "> go\n\n● Bash(sleep 8)\n  ⎿  (No output)\n\n> say banana\n\n● Done 11. banana";
    assert_eq!(
        text(&f, 40),
        format!("{turn}\n\n✻ Working…\n\n> 1\n  (queued)")
    );

    // the other gets a turn of its own
    f.apply(&stop("p", "Done 11. banana"));
    assert_eq!(text(&f, 40), turn);
    f.apply(&prompt("r", "1"));
    assert_eq!(text(&f, 40), format!("{turn}\n\n> 1\n\n✻ Working…"));

    // the whole file once more, as after a restart: nothing doubles
    let all = [&start[..], &wait, &taken, &[typed("r", json!("1"))]].concat();
    History::new(Agent::Claude).push(&file(&all), &mut f);
    assert_eq!(text(&f, 40), format!("{turn}\n\n> 1\n\n✻ Working…"));
}

#[test]
fn messages_that_wait_are_few_and_short() {
    let mut f = feed(&[prompt("p", "go")]);
    let mut h = History::new(Agent::Claude);
    let long = "word ".repeat(20_000);
    let lines: Vec<Value> = (0..50)
        .map(|n| queue("enqueue", json!(format!("{n} {long}"))))
        .collect();
    h.push(&file(&lines), &mut f);
    let shown = text(&f, 40);
    assert_eq!(shown.matches("(queued)").count(), 20);
    assert!(shown.lines().count() < 110, "{}", shown.lines().count());
    // the user took them back into the box
    assert!(h.push(&file(&[queue("popAll", Value::Null)]), &mut f));
    assert_eq!(text(&f, 40), "> go\n\n✻ Working…");
}

#[test]
fn a_file_in_pieces_gives_the_same() {
    let mut whole = Feed::default();
    History::new(Agent::Claude).push(EDIT_FILE.as_bytes(), &mut whole);
    for size in [1, 7, 500] {
        let (mut f, mut h) = (Feed::default(), History::new(Agent::Claude));
        for piece in EDIT_FILE.as_bytes().chunks(size) {
            h.push(piece, &mut f);
        }
        assert_eq!(text(&f, 60), text(&whole, 60));
    }
    // a last line without its end waits
    let (mut f, mut h) = (Feed::default(), History::new(Agent::Claude));
    let line = file(&[typed("p", json!("hello"))]);
    assert!(!h.push(&line[..line.len() - 1], &mut f));
    assert!(h.push(b"\n", &mut f));
}

#[test]
fn a_record_too_long_goes_alone() {
    let (mut f, mut h) = (Feed::default(), History::new(Agent::Claude));
    let mut bytes = file(&[typed("p", json!("x".repeat(3 << 20)))]);
    bytes.extend(b"not json\n");
    bytes.extend(file(&[typed("q", json!("after"))]));
    for piece in bytes.chunks(64 << 10) {
        h.push(piece, &mut f);
    }
    assert_eq!(text(&f, 40), "> after");
}

#[test]
fn an_interrupt_in_the_file_ends_the_turn() {
    let mut f = feed(&[prompt("p", "go"), pre("p", "a", "sleep 9")]);
    let mut h = History::new(Agent::Claude);
    h.push(&file(&[typed("p", json!("go"))]), &mut f);
    assert!(f.running(), "the file never says that nothing runs");
    h.push(
        &file(&[typed(
            "p",
            json!([{"type": "text",
        "text": "[Request interrupted by user for tool use]"}]),
        )]),
        &mut f,
    );
    assert!(!f.running());
}

#[test]
fn the_file_puts_the_steps_in_order() {
    // the hook of the tool was faster than that of the message before it
    let mut f = feed(&[
        prompt("p", "go"),
        pre("p", "a", "ls"),
        part("p", "m", 0, true, "I look"),
    ]);
    let tool = json!({"type": "tool_use", "id": "a", "name": "Bash", "input": {"command": "ls"}});
    let lines = file(&[
        typed("p", json!("go")),
        said("1", json!({"type": "text", "text": "I look"})),
        said("2", tool),
        said("3", json!({"type": "text", "text": "no hook told this"})),
    ]);
    assert!(History::new(Agent::Claude).push(&lines, &mut f));
    let want = "> go\n\n● I look\n\n● Bash(ls)\n  ⎿  Running…\n\n\
                ● no hook told this\n\n✻ Working…";
    assert_eq!(text(&f, 40), want);
    // read again from its start: nothing moves, nothing doubles
    assert!(!History::new(Agent::Claude).push(&lines, &mut f));
    assert_eq!(text(&f, 40), want);
}

#[test]
fn equal_messages_each_show() {
    let ok = |uuid: &str| said(uuid, json!({"type": "text", "text": "ok"}));
    let mut f = feed(&[
        prompt("p", "go"),
        part("p", "m1", 0, true, "ok"),
        part("p", "m2", 0, true, "ok"),
    ]);
    let mut h = History::new(Agent::Claude);
    h.push(&file(&[typed("p", json!("go")), ok("1"), ok("2")]), &mut f);
    assert_eq!(text(&f, 40).matches("● ok").count(), 2);
    h.push(&file(&[ok("3")]), &mut f);
    assert_eq!(text(&f, 40).matches("● ok").count(), 3);
    f.apply(&part("p", "m3", 0, true, "ok"));
    assert_eq!(text(&f, 40).matches("● ok").count(), 3);
}

// ---------------------------------------------------------------- bounds --

#[test]
fn the_oldest_items_go_and_do_not_come_back() {
    let mut f = Feed::default();
    let events: Vec<HookEvent> = (0..feed::MAX_ITEMS + 5)
        .map(|n| {
            post(
                &format!("t{n}"),
                &format!("id{n}"),
                &format!("run {n}"),
                "x",
            )
        })
        .collect();
    for e in &events {
        f.apply(e);
        assert!(f.items().len() <= feed::MAX_ITEMS);
    }
    assert!(f.earlier());
    let out = text(&f, 40);
    assert!(out.starts_with("… Earlier steps are not shown\n\n● Bash(run "));
    assert!(!out.contains("(run 0)"));
    assert!(out.ends_with(&format!(
        "● Bash(run {})\n  ⎿  x\n\n✻ Working…",
        feed::MAX_ITEMS + 4
    )));
    let rows = render(&f, Size::new(40, 38));
    for e in &events {
        f.apply(e);
    }
    assert_eq!(render(&f, Size::new(40, 38)), rows, "a replay adds nothing");
    // the same steps in the file, and a message no hook told
    let mut lines: Vec<Value> = (0..5)
        .flat_map(|n| {
            let mut answer = typed(
                &format!("t{n}"),
                json!([{"type": "tool_result",
                "tool_use_id": format!("id{n}"), "content": "x"}]),
            );
            answer["uuid"] = json!(format!("r{n}"));
            [
                said(
                    &format!("a{n}"),
                    json!({"type": "tool_use", "id": format!("id{n}"),
                "name": "Bash", "input": {"command": format!("run {n}")}}),
                ),
                answer,
            ]
        })
        .collect();
    lines.push(said(
        "m",
        json!({"type": "text", "text": "part of a dropped turn"}),
    ));
    assert!(!History::new(Agent::Claude).push(&file(&lines), &mut f));
}

#[test]
fn bytes_are_bounded() {
    let mut f = feed(&[prompt("p", &"x".repeat(1 << 20))]);
    assert!(render(&f, Size::new(140, 38)).len() < 40 << 10);
    let long = "word ".repeat(12_000);
    for n in 0..100 {
        f.apply(&part("p", &format!("m{n}"), 0, true, &long));
    }
    assert!(f.items().len() < 80);
    assert!(render(&f, Size::new(140, 38)).len() < 2 * feed::MAX_BYTES);
    // one message without an end
    let mut f = feed(&[prompt("p", "go")]);
    for n in 0..100 {
        f.apply(&part("p", "m", n, false, &long));
    }
    assert!(render(&f, Size::new(140, 38)).len() < 100 << 10);
}

// ------------------------------------------------------------------ path --

struct Scratch(std::path::PathBuf);

impl Scratch {
    fn new(tag: &str) -> Scratch {
        let dir =
            std::env::temp_dir().join(format!("rift-agent-view-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("root/p")).unwrap();
        Scratch(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_agents_folder() {
    let home = Path::new("/home/me");
    let none = agent_root(Agent::Claude, home, None);
    assert_eq!(none, Path::new("/home/me/.claude/projects"));
    assert_eq!(
        agent_root(Agent::Codex, home, None),
        Path::new("/home/me/.codex/sessions")
    );
    let dir = if cfg!(windows) { r"C:\cfg" } else { "/cfg" };
    assert_eq!(
        agent_root(Agent::Codex, home, Some(Path::new(dir))),
        Path::new(dir).join("sessions")
    );
    // not absolute: it would depend on this program's directory
    assert_eq!(
        agent_root(Agent::Claude, home, Some(Path::new("cfg"))),
        none
    );
}

#[test]
fn a_session_path_stays_in_the_agents_folder() {
    let s = Scratch::new("path");
    let root = s.0.join("root");
    let good = root.join("p/a.jsonl");
    std::fs::write(&good, "").unwrap();
    std::fs::write(s.0.join("out.jsonl"), "").unwrap();
    std::fs::write(root.join("p/key"), "").unwrap();
    std::fs::create_dir(root.join("p/d.jsonl")).unwrap();
    std::fs::create_dir(s.0.join("root2")).unwrap();
    std::fs::write(s.0.join("root2/a.jsonl"), "").unwrap();
    assert!(checked_path(&good, &root).is_ok());
    for (path, why) in [
        (root.join("p/none.jsonl"), Refused::Missing),
        (root.join("../out.jsonl"), Refused::Outside),
        (s.0.join("root2/a.jsonl"), Refused::Outside),
        (root.join("p/key"), Refused::Outside),
        (root.join("p/d.jsonl"), Refused::NotAFile),
        ("root/p/a.jsonl".into(), Refused::Outside),
    ] {
        assert_eq!(checked_path(&path, &root), Err(why), "{path:?}");
        assert!(SessionFile::open(&path, &root, Agent::Claude).is_err());
    }
}

#[cfg(unix)]
#[test]
fn links_and_pipes_are_not_a_way_out() {
    let s = Scratch::new("links");
    let root = s.0.join("root");
    std::fs::write(s.0.join("out.jsonl"), "").unwrap();
    std::fs::write(root.join("p/a.jsonl"), "").unwrap();
    let link = |to: &Path, at: &str| std::os::unix::fs::symlink(to, root.join(at)).unwrap();
    link(&s.0.join("out.jsonl"), "p/out.jsonl");
    link(&s.0, "up");
    link(&root.join("p/a.jsonl"), "in.jsonl");
    let check = |p: &str| checked_path(&root.join(p), &root);
    assert_eq!(check("p/out.jsonl"), Err(Refused::Outside));
    assert_eq!(check("up/out.jsonl"), Err(Refused::Outside));
    assert!(check("in.jsonl").unwrap().ends_with("root/p/a.jsonl"));
    let pipe = std::ffi::CString::new(root.join("p/f.jsonl").to_str().unwrap()).unwrap();
    // SAFETY: a valid C string.
    assert_eq!(unsafe { libc::mkfifo(pipe.as_ptr(), 0o600) }, 0);
    assert_eq!(check("p/f.jsonl"), Err(Refused::NotAFile));
}

#[cfg(unix)]
#[test]
fn a_file_of_another_user_is_not_ours() {
    use std::os::unix::fs::MetadataExt;
    let root_file = std::fs::metadata("/bin/sh").unwrap();
    // SAFETY: a syscall without arguments.
    let me = unsafe { libc::geteuid() };
    assert_eq!(crate::sys::owned_by_user(&root_file), root_file.uid() == me);
}

#[test]
fn a_long_file_is_read_from_its_end_and_as_it_grows() {
    use std::io::Write;
    let s = Scratch::new("tail");
    let (root, path) = (s.0.join("root"), s.0.join("root/p/a.jsonl"));
    let mut out = std::fs::File::create(&path).unwrap();
    let line = |n: usize| {
        file(&[typed(
            &format!("t{n}"),
            json!(format!("prompt {n} {}", "x".repeat(8000))),
        )])
    };
    for n in 0..1200 {
        out.write_all(&line(n)).unwrap();
    }
    let mut f = Feed::default();
    let mut session = SessionFile::open(&path, &root, Agent::Claude).unwrap();
    while session.read_into(&mut f).unwrap() {}
    assert!(f.earlier());
    let shown = text(&f, 140);
    assert!(!shown.contains("> prompt 0\n") && shown.contains("> prompt 1199\n"));
    assert!(!session.read_into(&mut f).unwrap());
    let next = line(1200);
    out.write_all(&next[..50]).unwrap();
    assert!(!session.read_into(&mut f).unwrap());
    out.write_all(&next[50..]).unwrap();
    assert!(session.read_into(&mut f).unwrap());
    assert!(text(&f, 140).contains("> prompt 1200\n"));
}

// ---------------------------------------------------------------- render --

fn message(text_in: &str) -> Feed {
    feed(&[stop("p", text_in)])
}

#[test]
fn words_wrap_under_their_text() {
    let f = message(
        "one two three four five six\n\n- alpha beta gamma delta\n  - inner words that wrap\n10. tenth item goes on here",
    );
    assert_eq!(
        text(&f, 20),
        "● one two three four\n  five six\n\n  - alpha beta gamma\n    delta\n    \
         - inner words\n      that wrap\n  10. tenth item\n      goes on here"
    );
}

#[test]
fn no_row_is_wider_than_the_screen() {
    let words = "日本語のとても長い文章です 👩‍👩‍👧‍👦👩‍👩‍👧‍👦 e\u{301}e\u{301} 🇩🇪🇫🇷 ❤️ https://example.com/a/very/long/address/that/does/not/fit?q=1";
    let md = format!(
        "# {words}\n\n{words}\n\n> {words}\n\n1. {words}\n\n```rust\nfn main() {{ {words} }}\n```\n\n| a | b |\n|---|---|\n| {words} | {words} |"
    );
    let f = feed(&[
        prompt("p", words),
        post("p", "t", words, &format!("\t{words}\n{words}")),
        stop("p", &md),
    ]);
    for cols in [20, 21, 33, 50, 140] {
        let size = Size::new(cols, 500);
        let mut screen = Screen::new(size);
        let bytes = render(&f, size);
        screen.write(&bytes);
        let want = String::from_utf8(bytes).unwrap().split("\n").count();
        let cursor = screen.term.grid().cursor.point.line.0 as usize;
        assert_eq!(cursor + 1, want, "a row wrapped in the terminal at {cols}");
    }
    // narrower than the least width
    assert_eq!(render(&f, Size::new(5, 5)), render(&f, Size::new(20, 5)));
}

#[test]
fn ambiguous_characters_take_the_terminals_width() {
    let wide = Size {
        ambiguous_wide: true,
        ..Size::new(20, 38)
    };
    let f = message("○○○○○○○○○○○○");
    let rows = |size| {
        String::from_utf8(render(&f, size))
            .unwrap()
            .split("\n")
            .count()
    };
    assert_eq!((rows(Size::new(20, 38)), rows(wide)), (1, 2));
}

#[test]
fn code_wraps_by_character() {
    let f = message("```\n    let value = compute(1);\nshort\n```");
    assert_eq!(
        text(&f, 20),
        "●     let value = co\n        mpute(1);\n  short"
    );
    // no mark at the break, and colours only
    let f = message("```rust\nlet s = \"x\"; // y\n```");
    assert_eq!(
        String::from_utf8(render(&f, Size::new(40, 38))).unwrap(),
        "● \x1b[0;35mlet\x1b[0m s = \x1b[0;32m\"x\"\x1b[0m; \x1b[0;2m// y\x1b[0m"
    );
}

#[test]
fn a_table_is_columns_or_a_list() {
    let f = message("| Name | Size |\n|---|---|\n| one | 1 |\n| three | 日本 |");
    assert_eq!(
        text(&f, 40),
        "● Name   Size\n  ─────  ────\n  one    1\n  three  日本"
    );
    let f = message("| Name | What it does |\n|---|---|\n| one | the first of them |\n| two | b |");
    assert_eq!(
        text(&f, 24),
        "● Name: one\n  What it does: the\n    first of them\n\n  Name: two\n  What it does: b"
    );
}

#[test]
fn only_web_links_are_links() {
    let f =
        message("[docs](https://a.b/c) [bad](file:///etc) [run](javascript:x) see http://x.y/z.");
    let out = String::from_utf8(render(&f, Size::new(140, 38))).unwrap();
    assert!(
        out.contains("\x1b]8;;https://a.b/c\x1b\\\x1b[0;4mdocs"),
        "{out:?}"
    );
    assert!(
        out.contains("\x1b]8;;http://x.y/z\x1b\\http://x.y/z\x1b]8;;\x1b\\."),
        "{out:?}"
    );
    assert_eq!(out.matches("]8;;").count(), 4);
}

#[test]
fn long_results_are_cut() {
    let lines = |n: usize| (1..=n).map(|n| format!("l{n}\n")).collect::<String>();
    let shown = |out: &str| text(&feed(&[post("p", "t", "x", out), stop("p", "")]), 40);
    assert!(shown(&lines(4)).ends_with("l3\n     l4"));
    assert!(shown(&lines(5)).ends_with("l3\n     … +2 lines"));
    assert!(shown("").ends_with("⎿  (No output)"));
    // a progress bar's last state
    assert!(shown("10%\r50%\r100%\n").ends_with("⎿  100%"));
    // the hook cut it already and tells the count
    let cut = hook(
        "PostToolUse",
        json!({"tool_name": "Bash", "tool_use_id": "t",
        "tool_input": {"command": "x"}, "tool_response":
        {"stdout": "a\nb\nc\nd", "stderr": "e", "rift_lines": {"stdout": 90, "stderr": 2}}}),
    );
    assert!(text(&feed(&[cut]), 40).contains("     c\n     … +89 lines"));
}

// --------------------------------------------------------------- painter --

/// Small and repeatable (xorshift).
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }

    fn pick<'a, T: ?Sized>(&mut self, list: &[&'a T]) -> &'a T {
        list[self.below(list.len())]
    }
}

/// A random session: its hook events in an order parallel hooks may give,
/// and its records.
fn session(r: &mut Random) -> (Vec<HookEvent>, Vec<Value>) {
    const TEXTS: [&str; 9] = [
        "A few words.\n",
        "- a list item with **bold** and `code` in it that goes on for some time\n",
        "\n| a | b |\n|---|---|\n",
        "| 1 | 日本語 |\n",
        "\n```rust\nfn main() { println!(\"👩‍👩‍👧‍👦 a long line of code that has to wrap somewhere\"); }\n",
        "```\n\n",
        "# Heading 🇩🇪\n\n",
        "See https://example.com/some/long/path/to/a/page and ❤️ e\u{301}.\n",
        "1. one\n2. two\n\n> quote\n\n---\n",
    ];
    let (mut hooks, mut records) = (Vec::new(), Vec::new());
    for turn in 0..1 + r.below(4) {
        let turn = format!("turn{turn}");
        let ask = format!("question {turn} {}", r.pick(&TEXTS).trim());
        hooks.push((0, prompt(&turn, &ask)));
        records.push(typed(&turn, json!(ask)));
        let mut answer = String::new();
        let mut time = hooks.len() * 10;
        // the agent waits for the hook of a tool's start: Stop is later
        let mut last_start = 0;
        for step in 0..1 + r.below(5) {
            let id = format!("{turn}-{step}");
            if r.below(2) == 0 {
                let mut whole = format!("Message {id}. ");
                let count = 1 + r.below(6);
                for n in 0..count {
                    let mut delta = r.pick(&TEXTS).to_string();
                    if n == 0 {
                        delta = format!("{whole}{delta}");
                        whole.clear();
                    }
                    whole.push_str(&delta);
                    time += 10;
                    let late = r.below(25);
                    hooks.push((
                        time + late,
                        part(&turn, &id, n as u32, n + 1 == count, &delta),
                    ));
                }
                records.push(said(&id, json!({"type": "text", "text": whole.trim_end()})));
                answer = whole;
            } else {
                let command = format!("run {id}");
                let out = "line of output 日本\n".repeat(r.below(7));
                let end = time + 20 + r.below(60);
                last_start = last_start.max(time + 35);
                hooks.push((time + 10 + r.below(25), pre(&turn, &id, &command)));
                if r.below(3) == 0 {
                    let asks = json!({"prompt_id": turn, "tool_name": "Bash",
                        "tool_input": {"command": command}});
                    hooks.push((time + 20, hook("PermissionRequest", asks)));
                }
                hooks.push((end, post(&turn, &id, &command, &out)));
                records.push(said(
                    &id,
                    json!({"type": "tool_use", "id": id, "name": "Bash",
                    "input": {"command": command}}),
                ));
                let mut result = typed(
                    &turn,
                    json!([{"type": "tool_result", "tool_use_id": id,
                    "content": out}]),
                );
                result["toolUseResult"] = json!({"stdout": out, "stderr": ""});
                records.push(result);
                time += 10;
                answer.clear();
            }
        }
        time = last_start.max(time + 10);
        hooks.push((time, stop(&turn, answer.trim_end())));
        // hooks of one turn may cross, those of two turns do not here
        let start = hooks.iter().rposition(|h| h.0 == 0).unwrap();
        hooks[start..].sort_by_key(|h| h.0);
        for h in &mut hooks[start..] {
            h.0 = 1;
        }
    }
    (hooks.into_iter().map(|h| h.1).collect(), records)
}

/// Whatever the order of the events, the terminal then has what a fresh
/// render gives.
#[test]
fn the_painted_screen_equals_a_fresh_one() {
    let (mut updates, mut repaints) = (0, 0);
    for seed in 1..=12u64 {
        for cols in [20, 50, 140] {
            for rows in [5, 38] {
                let mut r = Random(seed * 7919 + cols as u64);
                let (hooks, records) = session(&mut r);
                let mut size = Size::new(cols, rows);
                let (mut f, mut h) = (Feed::default(), History::new(Agent::Claude));
                let (mut painter, mut screen) = (Painter::new(size), Screen::new(size));
                let bytes = file(&records);
                let mut read = 0;
                for (n, event) in hooks.iter().enumerate() {
                    f.apply(event);
                    if seed % 3 == 0 {
                        let to = (read + r.below(900)).min(bytes.len());
                        h.push(&bytes[read..to], &mut f);
                        read = to;
                    }
                    if r.below(20) == 0 {
                        size = Size::new(r.pick(&[&20, &50, &140]).to_owned(), rows);
                        screen.term.resize(Dims(size.cols, size.rows));
                        painter.resize(size);
                    }
                    match painter.paint(&f) {
                        Paint::Nothing => {}
                        Paint::Update(out) => {
                            updates += 1;
                            screen.write(&out);
                        }
                        Paint::Repaint(out) => {
                            repaints += 1;
                            screen.write(&out);
                        }
                    }
                    let want = fresh(&f, size);
                    assert_eq!(screen.rows(), want, "seed {seed} {cols}x{rows} event {n}");
                    let at = screen.term.grid().cursor.point.line.0 as usize;
                    let all = screen.term.grid().history_size() + at + 1;
                    assert_eq!(all, want.len(), "the cursor is in the last row");
                }
            }
        }
    }
    assert!(
        updates > 5 * repaints,
        "{updates} updates, {repaints} repaints"
    );
}

#[test]
fn events_twice_change_nothing() {
    let size = Size::new(60, 38);
    for seed in 1..=60u64 {
        let (hooks, records) = session(&mut Random(seed * 104_729));
        let mut once = Feed::default();
        let mut twice = Feed::default();
        for e in &hooks {
            once.apply(e);
            twice.apply(e);
            assert!(!twice.apply(e), "seed {seed}: {e:?}");
        }
        let want = render(&once, size);
        assert_eq!(render(&twice, size), want, "seed {seed}");
        for e in &hooks {
            assert!(!once.apply(e), "seed {seed}: replay of {e:?}");
        }
        assert_eq!(render(&once, size), want);
        // with the file: each item one time, in the order of the file
        History::new(Agent::Claude).push(&file(&records), &mut once);
        let mut alone = Feed::default();
        History::new(Agent::Claude).push(&file(&records), &mut alone);
        assert_eq!(text(&once, 60), text(&alone, 60), "seed {seed}");
        assert!(!History::new(Agent::Claude).push(&file(&records), &mut once));
        for e in &hooks {
            alone.apply(e);
        }
        assert_eq!(text(&alone, 60), text(&once, 60), "seed {seed}: file first");
    }
}

#[test]
fn a_settled_row_is_written_once() {
    let mut f = feed(&[
        prompt("p", "go"),
        part("p", "m", 0, false, "first line\n\n"),
    ]);
    let mut p = Painter::new(Size::new(60, 10));
    assert!(matches!(p.paint(&f), Paint::Repaint(_)));
    assert_eq!(p.paint(&f), Paint::Nothing);
    f.apply(&part("p", "m", 1, false, "second line\n\n"));
    let Paint::Update(out) = p.paint(&f) else {
        panic!("no update")
    };
    let out = String::from_utf8(out).unwrap();
    assert!(
        out.starts_with("\x1b[?2026h\r\x1b[1A\x1b[J") || out.contains("second line"),
        "{out:?}"
    );
    assert!(
        !out.contains("first line") && !out.contains("go"),
        "{out:?}"
    );
    assert!(out.ends_with("\x1b[?2026l"));
    // the terminal lost it, or has another size
    p.reset();
    assert!(matches!(p.paint(&f), Paint::Repaint(_)));
    p.resize(Size::new(61, 10));
    assert!(matches!(p.paint(&f), Paint::Repaint(_)));
    // a change above the screen
    let mut f = feed(&[prompt("p", "go"), pre("p", "a", "slow")]);
    f.apply(&part("p", "m", 0, true, &"a line\n\n".repeat(20)));
    let mut p = Painter::new(Size::new(60, 10));
    p.paint(&f);
    f.apply(&post("p", "a", "slow", "done"));
    assert!(matches!(p.paint(&f), Paint::Repaint(_)));
}

// --------------------------------------------------------------- replay --

/// The messages a hook cuts each event into.
fn bodies(hooks: &[HookEvent], json: &[String]) -> Vec<String> {
    assert_eq!(hooks.len(), json.len());
    let mut out = Vec::new();
    for (id, event) in json.iter().enumerate() {
        let chars: Vec<char> = event.chars().collect();
        let parts: Vec<String> = chars.chunks(90).map(|c| c.iter().collect()).collect();
        for (n, part) in parts.iter().enumerate() {
            out.push(format!("{id}.1;{}/{};{part}", n + 1, parts.len()));
        }
    }
    out
}

fn replay(f: &mut Feed, parts: &mut Assembler, bodies: &[String]) {
    for body in bodies {
        if let Some(event) = parts.push(body) {
            f.apply(&parse_hook(&event).unwrap());
        }
    }
}

/// The pane sends the messages again after a restart, from any place on.
#[test]
fn a_replay_from_any_place_adds_nothing_twice() {
    for (hooks, records) in [(EDIT, EDIT_FILE), (LIST, LIST_FILE)] {
        let json: Vec<String> = hooks.lines().map(String::from).collect();
        let events: Vec<HookEvent> = json.iter().map(|l| parse_hook(l).unwrap()).collect();
        let bodies = bodies(&events, &json);
        let full = text(&feed(&events), 60);
        for from in 0..bodies.len() {
            // into an empty view, then once more in full
            let (mut f, mut parts) = (Feed::default(), Assembler::default());
            replay(&mut f, &mut parts, &bodies[from..]);
            for line in full.lines().filter(|l| l.starts_with(['●', '>'])) {
                assert!(
                    text(&f, 60).matches(line).count() <= 1,
                    "from {from}: {line}"
                );
            }
            // the file gives what the cut replay does not have
            History::new(Agent::Claude).push(records.as_bytes(), &mut f);
            assert_eq!(text(&f, 60), full, "from {from}, then the file");
            replay(&mut f, &mut parts, &bodies);
            assert_eq!(text(&f, 60), full, "from {from}, then all");

            // the file first: its name comes with the first hook
            let mut f = feed(&events[..1]);
            History::new(Agent::Claude).push(records.as_bytes(), &mut f);
            for _ in 0..2 {
                replay(&mut f, &mut parts, &bodies[from..]);
                assert_eq!(text(&f, 60), full, "the file, then from {from}");
            }
            assert!(!f.running());
        }
        // the live stream stopped inside an event, which then comes whole
        for to in 0..bodies.len() {
            let (mut f, mut parts) = (Feed::default(), Assembler::default());
            replay(&mut f, &mut parts, &bodies[..to]);
            replay(&mut f, &mut parts, &bodies);
            assert_eq!(text(&f, 60), full, "up to {to}, then all");
        }
    }
}

#[test]
fn a_replay_does_not_start_an_interrupted_turn_again() {
    let events = [prompt("p", "go"), part("p", "m", 0, true, "I wait")];
    let mut f = Feed::default();
    f.apply(&hook("SessionStart", json!({})));
    let lines = [
        typed("p", json!("go")),
        said("1", json!({"type": "text", "text": "I wait"})),
        typed(
            "p",
            json!([{"type": "text", "text": "[Request interrupted by user]"}]),
        ),
    ];
    History::new(Agent::Claude).push(&file(&lines), &mut f);
    let want = text(&f, 40);
    for e in &events {
        f.apply(e);
    }
    assert!(!f.running());
    assert_eq!(text(&f, 40), want);
    f.apply(&prompt("q", "next"));
    assert!(f.running());
}

// ---------------------------------------------------------------- hooks --

/// Run the plugin's hook as Claude Code 9.9.9 in Rift `version` does and
/// return its answer. `None` without jq.
#[cfg(unix)]
fn run_hook(version: &str, event: &str, input: &str) -> Option<String> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let quiet = |c: &mut Command| c.stdout(Stdio::null()).status();
    if quiet(Command::new("jq").arg("--version")).is_err() {
        eprintln!("skipped: no jq");
        return None;
    }
    let script = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../integrations/claude-code/scripts/rift-hook.sh"
    );
    let mut child = Command::new("/bin/sh")
        .args([script, "claude", event])
        .env("TERM_PROGRAM", "rift")
        .env("TERM_PROGRAM_VERSION", version)
        .env("CLAUDE_CODE_VERSION", "9.9.9")
        .env("TMPDIR", std::env::temp_dir().join("rift-agent-view-hook"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    // the hook may end before it reads
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    Some(String::from_utf8(out.stdout).unwrap())
}

/// The bodies of the view's messages in a hook's answer, as the pane's
/// scanner finds them, and how many other markers there were.
#[cfg(unix)]
fn view_bodies(answer: &str) -> (Vec<String>, usize) {
    use crate::osc::{Marker, OscScanner};
    if answer.is_empty() {
        return (Vec::new(), 0);
    }
    let answer: Value = serde_json::from_str(answer).unwrap();
    let sequence = answer["terminalSequence"].as_str().unwrap();
    let markers = OscScanner::default().scan(sequence.as_bytes());
    let markers: Vec<Marker> = markers.into_iter().filter_map(|s| s.marker).collect();
    let all = markers.len();
    let bodies: Vec<String> = markers
        .into_iter()
        .filter_map(|m| match m {
            Marker::AgentView(body) => Some(body),
            _ => None,
        })
        .collect();
    let others = all - bodies.len();
    (bodies, others)
}

#[cfg(unix)]
fn hook_event(name: &str) -> &'static str {
    match name {
        "SessionStart" => "session_start",
        "UserPromptSubmit" => "prompt_submit",
        "MessageDisplay" => "message_display",
        "PreToolUse" => "tool_start",
        "PostToolUse" => "tool_complete",
        "PostToolUseFailure" => "tool_failure",
        "PermissionRequest" => "permission_request",
        "Stop" => "stop",
        "SessionEnd" => "session_end",
        _ => "",
    }
}

/// The view shows the same from the shortened events as from the full ones.
#[cfg(unix)]
#[test]
fn the_hook_sends_what_the_view_shows() {
    let lines = |n: usize| {
        (1..=n)
            .map(|n| format!("zeile {n} äöü 日本 \"q\" \\ {}\n", "x".repeat(500)))
            .collect::<String>()
    };
    let patch: Vec<String> = (0..300)
        .map(|n| format!("{}line {n}", ["+", "-", " "][n % 3]))
        .collect();
    let base = |id: &str, tool: &str, input: Value, answer: Value| {
        json!({"session_id": "s", "cwd": "/code/project1", "hook_event_name": "PostToolUse",
            "prompt_id": "p", "tool_use_id": id, "tool_name": tool, "tool_input": input,
            "tool_response": answer})
        .to_string()
    };
    let big = [
        base(
            "1",
            "Bash",
            json!({"command": "make", "description": "Build"}),
            json!({"stdout": lines(900), "stderr": lines(3), "interrupted": false, "isImage": false}),
        ),
        base(
            "2",
            "Edit",
            json!({"file_path": "/code/project1/a.rs", "old_string": lines(40), "new_string": "x"}),
            json!({"originalFile": lines(2000), "oldString": lines(40), "structuredPatch":
                [{"oldStart": 4, "newStart": 4, "lines": patch}, {"oldStart": 900, "newStart": 9, "lines": ["+x"]}]}),
        ),
        base(
            "3",
            "Write",
            json!({"file_path": "/code/project1/b.rs", "content": lines(80)}),
            json!({"type": "create", "content": lines(80), "structuredPatch": []}),
        ),
        base(
            "4",
            "mcp__docs__find",
            json!({"q": "x", "n": 3}),
            json!([{"type": "text", "text": lines(30)}]),
        ),
        base(
            "5",
            "Bash",
            json!({"command": "bar"}),
            json!({"stdout": "1%\r50%\r100%\n\n", "stderr": ""}),
        ),
        base(
            "6",
            "TodoWrite",
            json!({"todos": [{"content": "one", "status": "completed"}]}),
            json!({"newTodos": [{"content": "one", "status": "completed"}]}),
        ),
        base(
            "7",
            "Task",
            json!({"description": "look", "prompt": lines(9)}),
            json!({"content": [{"type": "text", "text": "x"}], "totalToolUseCount": 1, "totalDurationMs": 900}),
        ),
        base(
            "8",
            "Read",
            json!({"file_path": "/code/project1/p.png"}),
            json!({"type": "image", "file": {"base64": lines(100)}}),
        ),
        json!({"session_id": "s", "hook_event_name": "PostToolUseFailure", "prompt_id": "p",
            "tool_use_id": "9", "tool_name": "Bash", "tool_input": {"command": "x"},
            "error": format!("Exit code 1\n{}", lines(50))})
        .to_string(),
        json!({"session_id": "s", "hook_event_name": "MessageDisplay", "prompt_id": "p",
            "message_id": "m", "index": 0, "final": true, "delta": lines(20)})
        .to_string(),
    ];
    let mut seen = 0;
    for hooks in [EDIT, LIST, ASK, &big.join("\n")] {
        let (mut full, mut sent, mut parts) =
            (Feed::default(), Feed::default(), Assembler::default());
        for line in hooks.lines() {
            full.apply(&parse_hook(line).unwrap());
            let v: Value = serde_json::from_str(line).unwrap();
            let name = hook_event(v["hook_event_name"].as_str().unwrap());
            if name.is_empty() {
                continue;
            }
            let Some(answer) = run_hook("0.49.0", name, line) else {
                return;
            };
            let (bodies, others) = view_bodies(&answer);
            let alone = matches!(name, "message_display" | "tool_start" | "tool_failure");
            assert_eq!(others, usize::from(!alone), "{name}");
            let mut events = 0;
            for body in bodies {
                if let Some(event) = parts.push(&body) {
                    events += 1;
                    assert!(event.len() < 60 << 10, "{name}: {}", event.len());
                    assert!(!event.contains("originalFile") && !event.contains("base64"));
                    sent.apply(&parse_hook(&event).unwrap());
                }
            }
            assert_eq!(events, 1, "{name}");
            seen += 1;
        }
        let (sent, full) = (text(&sent, 100), text(&full, 100));
        for (a, b) in sent.lines().zip(full.lines()) {
            assert_eq!(a, b);
        }
        assert_eq!(sent.lines().count(), full.lines().count());
    }
    assert_eq!(seen, 10 + 9 + 8 + 10);
}

#[cfg(unix)]
#[test]
fn the_hook_waits_for_a_rift_that_knows_the_view() {
    let line = |name: &str| ASK.lines().find(|l| l.contains(name)).unwrap();
    for version in ["0.46.0", "0.48.9"] {
        for (name, event) in [
            ("PreToolUse", "tool_start"),
            ("MessageDisplay", "message_display"),
        ] {
            let Some(answer) = run_hook(version, event, line(name)) else {
                return;
            };
            assert_eq!(answer, "", "{version} {event}");
        }
        let answer = run_hook(version, "stop", line("\"Stop\"")).unwrap();
        assert_eq!(view_bodies(&answer), (vec![], 1), "{version}");
    }
    for version in ["0.49.0", "1.0.0"] {
        let answer = run_hook(version, "tool_start", line("PreToolUse")).unwrap();
        assert_eq!(view_bodies(&answer).0.len(), 1, "{version}");
    }
    // a subagent's step, and what is no JSON
    let sub = json!({"session_id": "s", "agent_id": "a", "hook_event_name": "PreToolUse",
        "tool_name": "Bash", "tool_input": {}});
    assert_eq!(
        run_hook("0.49.0", "tool_start", &sub.to_string()).unwrap(),
        ""
    );
    assert_eq!(run_hook("0.49.0", "tool_start", "{").unwrap(), "");
    // a Stop while a Stop hook keeps the agent going: the view alone
    let mut stop: Value = serde_json::from_str(line("\"Stop\"")).unwrap();
    stop["stop_hook_active"] = true.into();
    let answer = run_hook("0.49.0", "stop", &stop.to_string()).unwrap();
    let (bodies, others) = view_bodies(&answer);
    assert_eq!((bodies.len(), others), (1, 0));
    assert_eq!(run_hook("0.46.0", "stop", &stop.to_string()).unwrap(), "");
}

#[test]
fn both_plugins_have_the_same_hook() {
    assert_eq!(
        include_str!("../../../../integrations/claude-code/scripts/rift-hook.sh"),
        include_str!("../../../../integrations/codex/scripts/rift-hook.sh")
    );
}

// ------------------------------------------------- bounds of odd input --

/// The CPU time of this thread: a busy machine does not count.
fn cpu_time() -> std::time::Duration {
    #[cfg(unix)]
    {
        let mut t = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: `t` is a valid timespec for the call to fill.
        let ok = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) };
        assert_eq!(ok, 0);
        std::time::Duration::new(t.tv_sec as u64, t.tv_nsec as u32)
    }
    #[cfg(not(unix))]
    {
        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        START.get_or_init(std::time::Instant::now).elapsed()
    }
}

/// Texts that made the parser look through the rest of the text again and
/// again: 64 KiB took up to 6 s in a release build.
#[test]
fn a_long_odd_answer_renders_in_time() {
    let units = [
        "http",
        "http://",
        "http://a",
        "*a ",
        " *a",
        " **a",
        " _a",
        "*a_ ",
        "~~a ",
        "[",
        "![",
        "[a](",
        "<",
        "<a '",
        "<!--",
        "`",
        "`a ``b ",
        "\u{1b}]",
        "a|",
        "|a|\n|-|\n",
    ];
    for unit in units {
        let text = format!("{}z*", unit.repeat((64 << 10) / unit.len() - 1));
        let json = json!({"session_id": "s", "hook_event_name": "Stop", "prompt_id": "p",
            "last_assistant_message": text});
        let mut feed = Feed::default();
        feed.apply(&parse_hook(&json.to_string()).unwrap());
        let start = cpu_time();
        render(&feed, Size::new(40, 30));
        let took = cpu_time().saturating_sub(start);
        assert!(took.as_secs() < 3, "{unit:?} took {took:?}");
    }
}

/// The names of turns, steps and messages are untrusted too: they do not
/// get round the limit of the list.
#[test]
fn long_names_do_not_grow_the_feed() {
    let long = |n: usize, what: &str| format!("{n}{what}{}", "x".repeat(20_000));
    let mut feed = Feed::default();
    let mut history = History::new(Agent::Claude);
    for n in 0..3000 {
        let hook = json!({"session_id": "s", "hook_event_name": "PostToolUse",
            "prompt_id": long(n, "turn"), "tool_use_id": long(n, "tool"), "tool_name": "Bash"});
        feed.apply(&parse_hook(&hook.to_string()).unwrap());
        let line = json!({"type": "assistant", "uuid": long(n, "uuid"),
            "message": {"content": [{"type": "text", "text": "hi"}]}});
        history.push(format!("{line}\n").as_bytes(), &mut feed);
        let end = json!({"session_id": "s", "hook_event_name": "Stop",
            "prompt_id": long(n, "turn"), "last_assistant_message": long(n, "said")});
        feed.apply(&parse_hook(&end.to_string()).unwrap());
    }
    // `{:?}` prints each string it holds
    let held = format!("{feed:?}{history:?}").len();
    assert!(held < 3 * feed::MAX_BYTES, "{held} bytes");
    // two long names with the same start stay two
    let mut feed = Feed::default();
    for n in 0..2 {
        let hook = json!({"session_id": "s", "hook_event_name": "PreToolUse",
            "tool_use_id": format!("{}{n}", "x".repeat(500)), "tool_name": "Bash"});
        feed.apply(&parse_hook(&hook.to_string()).unwrap());
    }
    assert_eq!(feed.items().len(), 2);
}

#[test]
fn calls_without_a_result_are_bounded_in_bytes() {
    let mut feed = Feed::default();
    let mut history = History::new(Agent::Claude);
    for n in 0..100 {
        let line = json!({"type": "assistant", "uuid": n.to_string(), "message": {"content": [
            {"type": "tool_use", "id": n.to_string(), "name": "Write",
             "input": {"file_path": "/a", "content": "x".repeat(1 << 20)}}]}});
        history.push(format!("{line}\n").as_bytes(), &mut feed);
    }
    let held = format!("{history:?}").len();
    assert!(held < 10 << 20, "{held} bytes");
}

/// A panic here would end the thread of all views.
#[test]
fn counts_of_a_hook_may_be_any_number() {
    let max = u64::MAX;
    let hook = |name: &str, answer: Value| {
        json!({"session_id": "s", "hook_event_name": "PostToolUse", "tool_name": name,
            "tool_input": {"content": "a"}, "tool_response": answer})
        .to_string()
    };
    let counts = json!({"stdout": max, "stderr": max, "content": max, "added": max,
        "removed": max, "patch": max, "error": max});
    let patch = json!([{"oldStart": max, "newStart": u32::MAX, "lines": ["+a", "+b", " c"]}]);
    let start = json!({"oldStart": u32::MAX, "newStart": u32::MAX, "lines": ["+a", "+b", "-c"]});
    for json in [
        hook(
            "Bash",
            json!({"stdout": "a", "stderr": "b", "rift_lines": counts}),
        ),
        hook("Write", json!({"content": "a", "rift_lines": counts})),
        hook(
            "Edit",
            json!({"structuredPatch": patch, "rift_lines": counts}),
        ),
        hook(
            "Edit",
            json!({"structuredPatch": [start], "rift_lines": counts}),
        ),
        hook("Read", json!({"file": {"numLines": max}})),
        hook(
            "Task",
            json!({"totalToolUseCount": max, "totalDurationMs": max}),
        ),
    ] {
        let mut feed = Feed::default();
        feed.apply(&parse_hook(&json).unwrap());
        assert!(!render(&feed, Size::new(40, 30)).is_empty());
    }
    let mut feed = Feed::default();
    for index in [0, u32::MAX - 1, u32::MAX] {
        let json = json!({"session_id": "s", "hook_event_name": "MessageDisplay",
            "message_id": "m", "index": index, "final": index == u32::MAX, "delta": "a"});
        feed.apply(&parse_hook(&json.to_string()).unwrap());
        render(&feed, Size::new(40, 30));
    }
}
