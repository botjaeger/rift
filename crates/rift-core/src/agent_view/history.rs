//! The agent's own session file as feed steps: a Claude Code transcript
//! (`~/.claude/projects/…/*.jsonl`) or a Codex rollout
//! (`~/.codex/sessions/…/rollout-*.jsonl`). Both only grow, one JSON record
//! a line. A hook names the file, so its path is a hint from the pane:
//! [`checked_path`] says whether it may be read.

use super::event::{Event, Step};
use super::feed::Feed;
use super::tool;
use super::{Agent, clean, short_name};
use crate::sys::{self, UnixMode};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fmt;
use std::fs::{File, Metadata, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// The most that is read of a file, from its end.
pub const MAX_TAIL: u64 = 8 << 20;
/// A longer record (a pasted image) is skipped.
const MAX_LINE: usize = 2 << 20;
/// Tool calls that wait for their result.
const MAX_CALLS: usize = 512;
/// The most they hold together ([`Call::bytes`]).
const MAX_CALL_BYTES: usize = 8 << 20;

/// Where the agent keeps its session files. `config_dir` is the value of
/// `CLAUDE_CONFIG_DIR` or `CODEX_HOME`, when the agent runs with one.
pub fn agent_root(agent: Agent, home: &Path, config_dir: Option<&Path>) -> PathBuf {
    let (dir, sessions) = match agent {
        Agent::Claude => (".claude", "projects"),
        Agent::Codex => (".codex", "sessions"),
    };
    match config_dir.filter(|d| d.is_absolute()) {
        Some(dir) => dir.join(sessions),
        None => home.join(dir).join(sessions),
    }
}

/// Why a session file is not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    Missing,
    /// Not below the agent's folder, links resolved.
    Outside,
    NotAFile,
    /// It belongs to another user.
    NotOwned,
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Refused::Missing => "the session file does not exist",
            Refused::Outside => "the session file is outside the agent's folder",
            Refused::NotAFile => "the session file is not a regular file",
            Refused::NotOwned => "the session file belongs to another user",
        })
    }
}

impl std::error::Error for Refused {}

/// The real path of the session file `path`, when it may be read: a regular
/// `.jsonl` file of this user below `root`, after links are resolved.
pub fn checked_path(path: &Path, root: &Path) -> Result<PathBuf, Refused> {
    if !path.is_absolute() {
        return Err(Refused::Outside);
    }
    let root = sys::canonicalize(root).map_err(|_| Refused::Missing)?;
    let real = sys::canonicalize(path).map_err(|_| Refused::Missing)?;
    if real == root || !real.starts_with(&root) || real.extension().is_none_or(|e| e != "jsonl") {
        return Err(Refused::Outside);
    }
    let meta = std::fs::symlink_metadata(&real).map_err(|_| Refused::Missing)?;
    may_read(&meta)?;
    Ok(real)
}

fn may_read(meta: &Metadata) -> Result<(), Refused> {
    if !meta.is_file() {
        Err(Refused::NotAFile)
    } else if !sys::owned_by_user(meta) {
        Err(Refused::NotOwned)
    } else {
        Ok(())
    }
}

/// An open session file, read as it grows.
#[derive(Debug)]
pub struct SessionFile {
    file: File,
    at: u64,
    history: History,
    /// The first read starts inside a record.
    earlier: bool,
}

impl SessionFile {
    /// Open the file a hook named, below `root` ([`agent_root`]). The
    /// checks of [`checked_path`] are done again on the open file: the path
    /// may have changed in between.
    pub fn open(path: &Path, root: &Path, agent: Agent) -> Result<SessionFile, Refused> {
        let real = checked_path(path, root)?;
        let file = OpenOptions::new()
            .read(true)
            .nonblocking_open()
            .open(&real)
            .map_err(|_| Refused::Missing)?;
        let meta = file.metadata().map_err(|_| Refused::Missing)?;
        may_read(&meta)?;
        let now = checked_path(&real, root)?;
        let named = std::fs::metadata(&now).map_err(|_| Refused::Missing)?;
        if now != real || sys::file_id(&named) != sys::file_id(&meta) {
            return Err(Refused::Outside);
        }
        // one byte more: it is the line end before a record that fits
        let at = meta.len().saturating_sub(MAX_TAIL + 1);
        let mut history = History::new(agent);
        history.skip = at > 0;
        Ok(SessionFile {
            file,
            at,
            history,
            earlier: at > 0,
        })
    }

    /// Merge what the file got since the last call, at most [`MAX_TAIL`]
    /// bytes: call it again until it returns `false`. Returns whether the
    /// feed changed or more waits.
    pub fn read_into(&mut self, feed: &mut Feed) -> io::Result<bool> {
        let mut changed = std::mem::take(&mut self.earlier) && feed.set_earlier();
        self.file.seek(SeekFrom::Start(self.at))?;
        let mut left = MAX_TAIL + 1;
        let mut buf = vec![0; 256 << 10];
        while left > 0 {
            let want = buf.len().min(usize::try_from(left).unwrap_or(usize::MAX));
            let n = self.file.read(&mut buf[..want])?;
            if n == 0 {
                return Ok(changed);
            }
            self.at += n as u64;
            left -= n as u64;
            changed |= self.history.push(&buf[..n], feed);
        }
        Ok(true)
    }
}

/// A tool call that waits for its result.
#[derive(Debug)]
struct Call {
    name: String,
    input: Value,
    cwd: String,
}

impl Call {
    /// About how much memory it takes.
    fn bytes(&self) -> usize {
        self.name.len() + self.cwd.len() + held(&self.input)
    }
}

/// Reads the records of a session file, in pieces of any size.
#[derive(Debug)]
pub struct History {
    agent: Agent,
    /// The start of a record whose end did not come yet.
    line: Vec<u8>,
    /// Drop everything up to the next line end.
    skip: bool,
    turn: Option<String>,
    /// Calls of the agent by id, and what they hold.
    calls: HashMap<String, Call>,
    call_bytes: usize,
    /// The rollout has `item_completed` records, so its older kinds of the
    /// same steps are left out.
    items: bool,
}

impl History {
    pub fn new(agent: Agent) -> History {
        History {
            agent,
            line: Vec::new(),
            skip: false,
            turn: None,
            calls: HashMap::new(),
            call_bytes: 0,
            items: false,
        }
    }

    /// Merge the next bytes of the file into `feed`; the end of an
    /// unfinished line waits. Returns whether the feed changed.
    pub fn push(&mut self, bytes: &[u8], feed: &mut Feed) -> bool {
        let mut changed = false;
        for piece in bytes.split_inclusive(|&b| b == b'\n') {
            let ends = piece.ends_with(b"\n");
            if !self.skip {
                self.line.extend_from_slice(piece);
            }
            if self.line.len() > MAX_LINE {
                self.line = Vec::new();
                self.skip = true;
            }
            if !ends {
                continue;
            }
            let line = std::mem::take(&mut self.line);
            if std::mem::take(&mut self.skip) {
                continue;
            }
            let Ok(record) = serde_json::from_slice::<Value>(&line) else {
                continue;
            };
            let mut steps = Vec::new();
            match self.agent {
                Agent::Claude => self.claude(&record, &mut steps),
                Agent::Codex => self.codex(&record, &mut steps),
            }
            for step in steps {
                changed |= feed.merge(step);
            }
        }
        changed
    }

    // ------------------------------------------------------- Claude Code --

    fn claude(&mut self, v: &Value, out: &mut Vec<Step>) {
        let flag = |key: &str| v.get(key).and_then(Value::as_bool) == Some(true);
        if flag("isSidechain") || flag("isMeta") || flag("isCompactSummary") {
            return;
        }
        let id = str_of(v, "uuid").unwrap_or("");
        match str_of(v, "type") {
            Some("user") => self.claude_user(v, id, out),
            Some("assistant") => self.claude_assistant(v, id, out),
            Some("attachment") => self.claude_added(v, id, out),
            Some("queue-operation") => self.claude_queue(v, out),
            Some("system") if str_of(v, "subtype") == Some("compact_boundary") => {
                out.push(self.note(id, "Conversation compacted", false));
            }
            Some("system") if str_of(v, "subtype") == Some("local_command") => {
                self.claude_text(str_of(v, "content").unwrap_or(""), id, out);
            }
            _ => {}
        }
    }

    /// What the user typed, or what a command of theirs answered.
    fn claude_text(&self, text: &str, id: &str, out: &mut Vec<Step>) {
        if let Some(answer) = tool::own_command(text) {
            out.push(self.step(Some(id), Event::ToolEnd(answer)));
        } else if let Some(text) = typed_text(text) {
            out.push(self.step(None, Event::Prompt(clean(&text))));
        }
    }

    fn claude_user(&mut self, v: &Value, id: &str, out: &mut Vec<Step>) {
        if let Some(turn) = str_of(v, "promptId") {
            self.turn = Some(short_name(turn));
        }
        let content = v.pointer("/message/content").unwrap_or(&Value::Null);
        let blocks = content.as_array().map_or(&[][..], Vec::as_slice);
        let results = blocks
            .iter()
            .filter(|b| str_of(b, "type") == Some("tool_result"));
        let alone = results.clone().count() == 1;
        let mut any = false;
        for result in results {
            any = true;
            let Some(call) = str_of(result, "tool_use_id") else {
                continue;
            };
            let Some(Call { name, input, cwd }) = self.take_call(call) else {
                continue;
            };
            let text = result.get("content").unwrap_or(&Value::Null);
            let start = tool::start(&name, &input, &cwd);
            let end = if result.get("is_error").and_then(Value::as_bool) == Some(true) {
                start.fail(&tool::answer_text(text).0, None)
            } else {
                // the same shape as the hook's tool_response
                let full = v.get("toolUseResult").filter(|r| alone && r.is_object());
                start.finish(&input, full.unwrap_or(text), &cwd)
            };
            out.push(self.step(Some(call), Event::ToolEnd(end)));
        }
        if any {
            return;
        }
        // a message another program sent, not the user
        let origin = v.pointer("/origin/kind").and_then(Value::as_str);
        if origin.is_some_and(|kind| kind != "human") {
            return;
        }
        let text = tool::answer_text(content).0;
        if text.starts_with("[Request interrupted by user") {
            out.push(self.note(id, "Interrupted", true));
        } else {
            self.claude_text(&text, id, out);
        }
    }

    /// A message the user sent while a turn ran, at the place where the agent
    /// took it.
    fn claude_added(&mut self, v: &Value, id: &str, out: &mut Vec<Step>) {
        let a = v.get("attachment").unwrap_or(&Value::Null);
        let user = str_of(a, "type") == Some("queued_command")
            && str_of(a, "commandMode") == Some("prompt")
            && a.get("isMeta").and_then(Value::as_bool) != Some(true)
            && a.pointer("/origin/kind")
                .and_then(Value::as_str)
                .is_none_or(|kind| kind == "human");
        let text = tool::answer_text(a.get("prompt").unwrap_or(&Value::Null)).0;
        if user && let Some(text) = typed_text(&text) {
            out.push(self.step(Some(id), Event::Added(clean(&text))));
        }
    }

    /// The line of messages that wait for the agent. One that leaves it for a
    /// turn of its own has no text here: its prompt says it.
    fn claude_queue(&mut self, v: &Value, out: &mut Vec<Step>) {
        let text = str_of(v, "content").and_then(typed_text).map(|t| clean(&t));
        match (str_of(v, "operation"), text) {
            (Some("enqueue"), Some(text)) => out.push(self.step(None, Event::Queued(text))),
            (Some("remove"), Some(text)) => out.push(self.step(None, Event::Unqueued(Some(text)))),
            (Some("popAll"), _) => out.push(self.step(None, Event::Unqueued(None))),
            _ => {}
        }
    }

    fn claude_assistant(&mut self, v: &Value, id: &str, out: &mut Vec<Step>) {
        let content = v.pointer("/message/content");
        let cwd = str_of(v, "cwd").unwrap_or("");
        for (n, block) in content
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .enumerate()
        {
            match str_of(block, "type") {
                Some("text") => {
                    let text = clean(str_of(block, "text").unwrap_or(""));
                    if v.get("isApiErrorMessage").and_then(Value::as_bool) == Some(true) {
                        // the note of the StopFailure hook
                        out.push(self.step(
                            Some("stop-failure"),
                            Event::Note {
                                text,
                                error: true,
                                ends: true,
                            },
                        ));
                    } else {
                        out.push(self.step(Some(&format!("{id}/{n}")), Event::Message(text)));
                    }
                }
                Some("tool_use") => {
                    let Some(call) = str_of(block, "id") else {
                        continue;
                    };
                    let name = str_of(block, "name").unwrap_or("Tool");
                    let input = block.get("input").unwrap_or(&Value::Null);
                    let start = tool::start(name, input, cwd);
                    out.push(self.step(Some(call), Event::ToolStart(start)));
                    let kept = Call {
                        name: name.to_string(),
                        input: input.clone(),
                        cwd: cwd.to_string(),
                    };
                    self.keep_call(short_name(call), kept);
                }
                _ => {}
            }
        }
    }

    fn take_call(&mut self, id: &str) -> Option<Call> {
        let call = self.calls.remove(&short_name(id))?;
        self.call_bytes -= call.bytes();
        Some(call)
    }

    fn keep_call(&mut self, id: String, call: Call) {
        self.take_call(&id);
        let bytes = call.bytes();
        if self.calls.len() >= MAX_CALLS || self.call_bytes + bytes > MAX_CALL_BYTES {
            self.calls.clear();
            self.call_bytes = 0;
        }
        self.call_bytes += bytes;
        self.calls.insert(id, call);
    }

    // ------------------------------------------------------------- Codex --

    fn codex(&mut self, v: &Value, out: &mut Vec<Step>) {
        let null = &Value::Null;
        let p = v.get("payload").unwrap_or(null);
        match str_of(v, "type") {
            Some("session_meta") => return,
            // `response_item` holds the same steps for the model, with the
            // instructions it got as user messages
            Some("event_msg") => {}
            _ => return,
        }
        if let Some(turn) = str_of(p, "turn_id") {
            self.turn = Some(short_name(turn));
        }
        let time = str_of(v, "timestamp").unwrap_or("");
        let kind = str_of(p, "type").unwrap_or("");
        let call = str_of(p, "call_id");
        match kind {
            "item_completed" => {
                self.items = true;
                let item = p.get("item").unwrap_or(null);
                self.codex_item(item, out);
            }
            "task_complete" | "turn_complete" => out.push(self.step(None, Event::TurnEnd(None))),
            "turn_aborted" => out.push(self.note(time, "Interrupted", true)),
            "error" => {
                let text = clean(str_of(p, "message").unwrap_or("The turn failed"));
                out.push(self.note(time, &text, false));
            }
            _ if self.items => {}
            "user_message" => {
                let text = clean(str_of(p, "message").unwrap_or(""));
                out.push(self.step(None, Event::Prompt(text)));
            }
            "agent_message" => {
                let text = clean(str_of(p, "message").unwrap_or(""));
                out.push(self.step(Some(time), Event::Message(text)));
            }
            "exec_command_end" => {
                let end = tool::start("Bash", p, "").finish(p, p, "");
                out.push(self.step(call, Event::ToolEnd(end)));
            }
            "patch_apply_end" => out.push(self.codex_patch(call, p)),
            "mcp_tool_call_end" => {
                let run = p.get("invocation").unwrap_or(null);
                out.push(self.codex_mcp(call, run, p));
            }
            _ => {}
        }
    }

    fn codex_item(&mut self, item: &Value, out: &mut Vec<Step>) {
        let id = str_of(item, "id");
        let text = || {
            let content = item.get("content").unwrap_or(&Value::Null);
            let text = tool::answer_text(content).0;
            clean(str_of(item, "text").unwrap_or(&text))
        };
        match str_of(item, "type").unwrap_or("") {
            "UserMessage" => out.push(self.step(id, Event::Prompt(text()))),
            "AgentMessage" | "Plan" => out.push(self.step(id, Event::Message(text()))),
            "CommandExecution" => {
                let end = tool::start("Bash", item, "").finish(item, item, "");
                out.push(self.step(id, Event::ToolEnd(end)));
            }
            "FileChange" => out.push(self.codex_patch(id, item)),
            "McpToolCall" => out.push(self.codex_mcp(id, item, item)),
            "WebSearch" => {
                let end = tool::start("WebSearch", item, "").finish(item, &Value::Null, "");
                out.push(self.step(id, Event::ToolEnd(end)));
            }
            "ContextCompaction" => {
                out.push(self.note(id.unwrap_or(""), "Conversation compacted", false));
            }
            _ => {}
        }
    }

    fn codex_patch(&self, id: Option<&str>, item: &Value) -> Step {
        let changes = item.get("changes").unwrap_or(&Value::Null);
        let paths: Vec<&str> = match changes {
            Value::Object(map) => map.keys().map(String::as_str).collect(),
            Value::Array(list) => list.iter().filter_map(|c| str_of(c, "path")).collect(),
            _ => Vec::new(),
        };
        let start = tool::start("Edit", &json!({ "file_path": paths.join(", ") }), "");
        let failed = item.get("success").and_then(Value::as_bool) == Some(false)
            || matches!(str_of(item, "status"), Some("failed" | "declined"));
        let end = if failed {
            start.fail(str_of(item, "stderr").unwrap_or(""), None)
        } else {
            start.finish(&Value::Null, item, "")
        };
        self.step(id, Event::ToolEnd(end))
    }

    fn codex_mcp(&self, id: Option<&str>, run: &Value, end: &Value) -> Step {
        let name = |key| str_of(run, key).unwrap_or("");
        let input = run.get("arguments").unwrap_or(&Value::Null);
        let start = tool::start(
            &format!("mcp__{}__{}", name("server"), name("tool")),
            input,
            "",
        );
        let result = end.get("result").unwrap_or(&Value::Null);
        let error = result.get("Err").or_else(|| end.get("error"));
        let end = match error.filter(|e| !e.is_null()) {
            Some(e) => start.fail(e.as_str().or(str_of(e, "message")).unwrap_or(""), None),
            None => start.finish(input, result.get("Ok").unwrap_or(result), ""),
        };
        self.step(id, Event::ToolEnd(end))
    }

    fn step(&self, id: Option<&str>, event: Event) -> Step {
        Step::new(self.turn.as_deref(), id, event)
    }

    fn note(&self, id: &str, text: &str, ends: bool) -> Step {
        let text = text.to_string();
        let error = false;
        self.step(Some(id), Event::Note { text, error, ends })
    }
}

fn held(v: &Value) -> usize {
    let inside = match v {
        Value::String(s) => s.len(),
        Value::Array(list) => list.iter().map(held).sum(),
        Value::Object(map) => map.iter().map(|(k, v)| k.len() + held(v)).sum(),
        _ => 0,
    };
    size_of::<Value>() + inside
}

fn str_of<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

/// What the user typed. Claude Code writes a command and its output in tags
/// of its own; `None` for a text the user did not type.
pub(crate) fn typed_text(text: &str) -> Option<String> {
    let inside = |tag: &str| Some(tool::tagged(text, tag)?.trim());
    if let Some(name) = inside("command-name") {
        let args = inside("command-args").unwrap_or("");
        return Some(format!("{name} {args}").trim_end().to_string());
    }
    if let Some(command) = inside("bash-input") {
        return Some(format!("! {command}"));
    }
    let own = [
        "<local-command-",
        "<bash-stdout>",
        "<bash-stderr>",
        "<task-notification>",
        "<system-reminder>",
        "<agent-message ",
    ];
    (!text.trim().is_empty() && !own.iter().any(|t| text.starts_with(t))).then(|| text.to_string())
}
