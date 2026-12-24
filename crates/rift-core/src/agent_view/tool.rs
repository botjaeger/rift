//! A tool step as the view shows it: a name, an argument and the first lines
//! of the result. Read from a hook's `tool_input` and `tool_response`, which
//! have the shape of the session file's `input` and `toolUseResult`: both
//! give the same step.

use super::{clean, cut};
use serde_json::Value;

/// Lines of an output that show; one more line shows instead of "+1 line".
pub const SHOWN_LINES: usize = 3;
/// Lines of a new file, and of an error.
pub const SHOWN_TEXT: usize = 10;
/// Lines of a diff.
pub const SHOWN_DIFF: usize = 40;
/// Characters of one line of output. The hook sends one more, so a line it
/// cut still ends in `…`.
pub const LINE_CHARS: usize = 400;
const ARG_CHARS: usize = 200;
const ARG_LINES: usize = 2;
/// Raw bytes of one output line that are looked at.
const RAW_LINE: usize = 16 << 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolState {
    Running,
    /// Waits for the user's answer.
    Waiting,
    /// The turn went on or ended, and no result came.
    Ended,
    Done,
    Failed,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tool {
    pub name: String,
    pub arg: String,
    pub state: ToolState,
    pub result: ToolResult,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ToolResult {
    /// What it did, in one line (`Read 12 lines`).
    pub summary: String,
    pub lines: Vec<String>,
    pub diff: Vec<DiffLine>,
    /// Lines of the output or the diff that are not here.
    pub hidden: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DiffLine {
    /// Lines were left out before the next one.
    Gap,
    File(String),
    /// The numbers are absent when the patch gives none.
    Same(Option<u32>, String),
    Removed(Option<u32>, String),
    Added(Option<u32>, String),
}

impl Tool {
    pub(crate) fn bytes(&self) -> usize {
        let r = &self.result;
        let diff = |d: &DiffLine| match d {
            DiffLine::Gap => 0,
            DiffLine::File(t)
            | DiffLine::Same(_, t)
            | DiffLine::Removed(_, t)
            | DiffLine::Added(_, t) => t.len(),
        };
        self.name.len()
            + self.arg.len()
            + r.summary.len()
            + r.lines.iter().map(|l| l.len() + 24).sum::<usize>()
            + r.diff.iter().map(|d| diff(d) + 32).sum::<usize>()
    }

    /// The step failed with `error`, which had `total` lines before the
    /// hook cut it.
    pub(crate) fn fail(mut self, error: &str, total: Option<usize>) -> Tool {
        let error = error
            .trim()
            .trim_start_matches("<tool_use_error>")
            .trim_end_matches("</tool_use_error>");
        self.state = ToolState::Failed;
        self.result = if error.starts_with("The user doesn't want to") {
            ToolResult {
                summary: "Rejected".into(),
                ..ToolResult::default()
            }
        } else if error.is_empty() {
            ToolResult {
                summary: "Failed".into(),
                ..ToolResult::default()
            }
        } else {
            first_lines(error, total, SHOWN_TEXT)
        };
        self
    }

    /// The step ended with `answer`.
    pub(crate) fn finish(mut self, input: &Value, answer: &Value, cwd: &str) -> Tool {
        self.state = ToolState::Done;
        self.result = result(&self.name, input, answer, cwd);
        let exit = answer
            .get("exit_code")
            .or_else(|| answer.pointer("/metadata/exit_code"))
            .and_then(Value::as_i64);
        if exit.is_some_and(|code| code != 0) {
            self.state = ToolState::Failed;
        }
        self
    }
}

fn str_of<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

fn count_of(v: &Value, key: &str) -> Option<usize> {
    v.get(key)
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
}

fn plural(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

/// `text` as an argument: its first lines, tabs as blanks.
fn argument(text: &str) -> String {
    let text = clean(super::cut_bytes(text, RAW_LINE)).replace('\t', " ");
    let mut lines = text.trim().lines().map(str::trim_end);
    let mut out: Vec<&str> = lines.by_ref().take(ARG_LINES).collect();
    if lines.next().is_some() {
        out.push("…");
    }
    cut(&out.join("\n"), ARG_CHARS)
}

/// A path as the agent shows it: below its directory without that part.
fn short_path(path: &str, cwd: &str) -> String {
    let short = path
        .strip_prefix(cwd)
        .filter(|_| !cwd.is_empty())
        .and_then(|rest| rest.strip_prefix(['/', '\\']))
        .filter(|rest| !rest.is_empty());
    argument(short.unwrap_or(path))
}

/// The step at its start.
pub(crate) fn start(name: &str, input: &Value, cwd: &str) -> Tool {
    let text = |key: &str| str_of(input, key);
    let path = || {
        ["file_path", "notebook_path", "path"]
            .iter()
            .find_map(|k| text(k))
            .map(|p| short_path(p, cwd))
            .unwrap_or_default()
    };
    let (shown, arg) = match name {
        "Read" | "NotebookRead" => ("Read".into(), path()),
        "Write" => ("Write".into(), path()),
        "Edit" | "MultiEdit" | "NotebookEdit" => ("Update".into(), path()),
        "Bash" | "PowerShell" | "shell" | "exec_command" | "local_shell" => {
            ("Bash".into(), argument(&command_text(input)))
        }
        "apply_patch" => {
            let patch = command_text(input);
            let files: Vec<&str> = patch.lines().filter_map(patch_file).map(|f| f.1).collect();
            ("Update".into(), argument(&files.join(", ")))
        }
        "Grep" | "Glob" => {
            let mut arg = format!("pattern: \"{}\"", text("pattern").unwrap_or(""));
            if let Some(p) = text("path") {
                arg.push_str(&format!(", path: \"{}\"", short_path(p, cwd)));
            }
            ("Search".into(), argument(&arg))
        }
        "WebFetch" => ("Fetch".into(), argument(text("url").unwrap_or(""))),
        "WebSearch" => {
            let query = text("query").unwrap_or("");
            ("Web Search".into(), argument(&format!("\"{query}\"")))
        }
        "Task" | "Agent" => ("Task".into(), argument(text("description").unwrap_or(""))),
        "TodoWrite" => ("Update Todos".into(), String::new()),
        "AskUserQuestion" => ("Asked a question".into(), String::new()),
        _ => (tool_name(name), argument(&fields(input))),
    };
    Tool {
        name: shown,
        arg,
        state: ToolState::Running,
        result: ToolResult::default(),
    }
}

/// `mcp__server__tool` as `server - tool (MCP)`.
fn tool_name(name: &str) -> String {
    let name = cut(&clean(name).replace(['\n', '\t'], " "), 80);
    match name
        .strip_prefix("mcp__")
        .and_then(|rest| rest.split_once("__"))
    {
        Some((server, tool)) => format!("{server} - {tool} (MCP)"),
        None => name,
    }
}

/// The input's short values, `key: "value"`.
fn fields(input: &Value) -> String {
    let Some(map) = input.as_object() else {
        return input.as_str().unwrap_or("").to_string();
    };
    let shown = map.iter().filter_map(|(k, v)| match v {
        Value::String(s) => Some(format!("{k}: \"{}\"", cut(s, 80))),
        Value::Number(_) | Value::Bool(_) => Some(format!("{k}: {v}")),
        _ => None,
    });
    shown.take(4).collect::<Vec<_>>().join(", ")
}

/// The command of a shell step: a string, or a program with its arguments
/// (`["/bin/zsh", "-lc", "ls"]` ran `ls`).
fn command_text(input: &Value) -> String {
    let command = input.get("command").or_else(|| input.get("cmd"));
    match command {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(words)) => {
            let words: Vec<&str> = words.iter().filter_map(Value::as_str).collect();
            match words[..] {
                [_, flag, script] if flag.starts_with('-') && flag.ends_with('c') => script.into(),
                _ => words.join(" "),
            }
        }
        _ => input.as_str().unwrap_or("").to_string(),
    }
}

/// The first lines of an output. `total` is its real number of lines when
/// `text` is already cut.
fn first_lines(text: &str, total: Option<usize>, show: usize) -> ToolResult {
    let text = text.trim_end_matches(['\n', '\r']);
    if text.trim().is_empty() {
        return ToolResult::default();
    }
    let total = text.split('\n').count().max(total.unwrap_or(0));
    let take = if total <= show + 1 { total } else { show };
    let lines: Vec<String> = text.split('\n').take(take).map(output_line).collect();
    ToolResult {
        hidden: total - lines.len(),
        lines,
        ..ToolResult::default()
    }
}

/// One line as a terminal leaves it: a progress bar's last state (`\r`
/// starts the line again), without escape sequences.
fn output_line(line: &str) -> String {
    let line = line.trim_end_matches('\r');
    let line = line.rsplit('\r').next().unwrap_or(line);
    let line = clean(super::cut_bytes(line, RAW_LINE));
    cut(line.trim_end(), LINE_CHARS)
}

/// The text of an answer: a string, content blocks, or the field that holds
/// it, with its real number of lines.
pub(crate) fn answer_text(answer: &Value) -> (String, Option<usize>) {
    let blocks = |list: &Vec<Value>| {
        let texts: Vec<&str> = list.iter().filter_map(|b| str_of(b, "text")).collect();
        texts.join("\n")
    };
    match answer {
        Value::String(s) => (s.clone(), None),
        Value::Array(list) => (blocks(list), None),
        Value::Object(_) => {
            for key in [
                "aggregated_output",
                "output",
                "result",
                "content",
                "stdout",
                "text",
                "message",
            ] {
                match answer.get(key) {
                    Some(Value::String(s)) if !s.is_empty() => {
                        return (s.clone(), full_count(answer, key));
                    }
                    Some(Value::Array(list)) if !list.is_empty() => return (blocks(list), None),
                    _ => {}
                }
            }
            (String::new(), None)
        }
        _ => (String::new(), None),
    }
}

/// The text between `<tag>` and `</tag>`.
pub(crate) fn tagged<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let (_, rest) = text.split_once(&format!("<{tag}>"))?;
    Some(rest.split_once(&format!("</{tag}>"))?.0)
}

/// What a command the user typed (`! ls`, `/model`) answered: a result
/// without a name, which belongs to the prompt above it.
pub(crate) fn own_command(text: &str) -> Option<Tool> {
    let shell = text.starts_with("<bash-std");
    if !shell && !text.starts_with("<local-command-std") {
        return None;
    }
    let part = |kind: &str| {
        let tag = if shell { "bash" } else { "local-command" };
        let text = tagged(text, &format!("{tag}-{kind}")).unwrap_or("");
        text.trim_matches(['\n', '\r']).trim_end()
    };
    let (out, err) = (part("stdout"), part("stderr"));
    if !shell && err.is_empty() && matches!(out, "" | "(no content)") {
        return None;
    }
    let parts: Vec<&str> = [out, err].into_iter().filter(|t| !t.is_empty()).collect();
    Some(Tool {
        name: String::new(),
        arg: String::new(),
        state: if out.is_empty() && !err.is_empty() {
            ToolState::Failed
        } else {
            ToolState::Done
        },
        result: if parts.is_empty() {
            summary("(No output)")
        } else {
            first_lines(&parts.join("\n"), None, SHOWN_TEXT)
        },
    })
}

/// The line count the hook sends beside a text it cut.
pub(crate) fn full_count(answer: &Value, key: &str) -> Option<usize> {
    count_of(answer.get("rift_lines")?, key)
}

fn summary(text: impl Into<String>) -> ToolResult {
    ToolResult {
        summary: text.into(),
        ..ToolResult::default()
    }
}

/// The result of the step shown as `name`.
fn result(name: &str, input: &Value, answer: &Value, cwd: &str) -> ToolResult {
    match name {
        "Read" => {
            if str_of(answer, "type") == Some("image") {
                return summary("Read image");
            }
            let count = answer.get("file").and_then(|f| count_of(f, "numLines"));
            match count {
                Some(n) => summary(format!("Read {}", plural(n, "line"))),
                None => summary("Read"),
            }
        }
        "Update" | "Write" => file_result(name, input, answer, cwd),
        "Bash" => shell_result(answer),
        "Search" => match (
            str_of(answer, "mode"),
            count_of(answer, "numFiles"),
            count_of(answer, "numLines"),
        ) {
            (Some("content"), _, Some(n)) => summary(format!("Found {}", plural(n, "line"))),
            (_, Some(n), _) => summary(format!("Found {}", plural(n, "file"))),
            _ => text_result(answer),
        },
        "Fetch" => match count_of(answer, "code") {
            Some(code) => summary(format!(
                "Received {} bytes ({code} {})",
                count_of(answer, "bytes").unwrap_or(0),
                argument(str_of(answer, "codeText").unwrap_or(""))
            )),
            None => text_result(answer),
        },
        "Web Search" => summary("Searched the web"),
        "Task" => {
            let mut parts = Vec::new();
            if let Some(n) = count_of(answer, "totalToolUseCount") {
                parts.push(plural(n, "tool use"));
            }
            if let Some(ms) = count_of(answer, "totalDurationMs") {
                parts.push(format!("{}s", ms / 1000));
            }
            if parts.is_empty() {
                summary("Done")
            } else {
                summary(format!("Done ({})", parts.join(" · ")))
            }
        }
        "Update Todos" => ToolResult {
            lines: answer
                .get("newTodos")
                .or_else(|| input.get("todos"))
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .take(20)
                .map(|t| {
                    let done = str_of(t, "status") == Some("completed");
                    let text = output_line(str_of(t, "content").unwrap_or(""));
                    format!("{} {text}", if done { "☑" } else { "☐" })
                })
                .collect(),
            ..ToolResult::default()
        },
        "Asked a question" => ToolResult {
            lines: answer
                .get("answers")
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
                .take(10)
                .map(|(q, a)| {
                    let a = a.as_str().map_or_else(|| a.to_string(), str::to_string);
                    output_line(&format!("· {q} → {a}").replace('\n', " "))
                })
                .collect(),
            ..ToolResult::default()
        },
        _ => text_result(answer),
    }
}

fn text_result(answer: &Value) -> ToolResult {
    let (text, total) = answer_text(answer);
    first_lines(&text, total, SHOWN_LINES)
}

fn shell_result(answer: &Value) -> ToolResult {
    if answer.get("isImage").and_then(Value::as_bool) == Some(true) {
        return summary("Image");
    }
    if str_of(answer, "backgroundTaskId").is_some() {
        return summary("Runs in the background");
    }
    let (out, err) = (str_of(answer, "stdout"), str_of(answer, "stderr"));
    let shown = if out.is_none() && err.is_none() {
        text_result(answer)
    } else {
        let part = |text: Option<&str>, key: &str| {
            let text = text.unwrap_or("").trim_end_matches('\n');
            let count = match text {
                "" => 0,
                t => t
                    .split('\n')
                    .count()
                    .max(full_count(answer, key).unwrap_or(0)),
            };
            (text.to_string(), count)
        };
        let ((out, a), (err, b)) = (part(out, "stdout"), part(err, "stderr"));
        // the lines of a cut stdout end before those of stderr start
        let both = match (a, b) {
            (_, 0) => out,
            (0, _) => err,
            _ => format!("{out}\n{err}"),
        };
        first_lines(&both, Some(a.saturating_add(b)), SHOWN_LINES)
    };
    if shown.lines.is_empty() {
        return summary("(No output)");
    }
    shown
}

/// A file the step wrote: how many lines changed, and the diff.
fn file_result(name: &str, input: &Value, answer: &Value, cwd: &str) -> ToolResult {
    let counts = answer.get("rift_lines");
    let count = |key: &str| counts.and_then(|c| count_of(c, key));
    let mut diff = Vec::new();
    if let Some(hunks) = answer.get("structuredPatch").and_then(Value::as_array) {
        for h in hunks {
            let at = |key| count_of(h, key).and_then(|n| u32::try_from(n).ok());
            if !diff.is_empty() {
                diff.push(DiffLine::Gap);
            }
            let lines = h.get("lines").and_then(Value::as_array);
            let lines = lines.into_iter().flatten().filter_map(Value::as_str);
            hunk(&mut diff, at("oldStart"), at("newStart"), lines);
        }
    } else if let Some(changes) = answer.get("changes") {
        file_changes(&mut diff, changes, cwd);
    } else if input.get("command").is_some() {
        patch_lines(&mut diff, &command_text(input), cwd);
    }
    if diff.is_empty() {
        let content = str_of(answer, "content").or_else(|| str_of(input, "content"));
        let Some(content) = content.filter(|_| name == "Write") else {
            return summary(if name == "Write" { "Wrote" } else { "Updated" });
        };
        let mut shown = first_lines(content, full_count(answer, "content"), SHOWN_TEXT);
        shown.summary = format!("Wrote {}", plural(shown.lines.len() + shown.hidden, "line"));
        return shown;
    }
    let sum = |f: fn(&DiffLine) -> bool| diff.iter().filter(|&d| f(d)).count();
    let added = count("added").unwrap_or_else(|| sum(|d| matches!(d, DiffLine::Added(..))));
    let removed = count("removed").unwrap_or_else(|| sum(|d| matches!(d, DiffLine::Removed(..))));
    let text_line = |d: &DiffLine| !matches!(d, DiffLine::Gap | DiffLine::File(_));
    let total = count("patch")
        .unwrap_or(0)
        .max(diff.iter().filter(|&d| text_line(d)).count());
    // the first lines, and no gap or file name with nothing after it
    let mut left = SHOWN_DIFF;
    diff.retain(|d| {
        let keep = left > 0;
        left -= usize::from(keep && text_line(d));
        keep
    });
    while diff.last().is_some_and(|d| !text_line(d)) {
        diff.pop();
    }
    let shown = diff.iter().filter(|&d| text_line(d)).count();
    let summary = match (added, removed) {
        (a, 0) => format!("Added {}", plural(a, "line")),
        (0, r) => format!("Removed {}", plural(r, "line")),
        (a, r) => format!("Added {}, removed {}", plural(a, "line"), plural(r, "line")),
    };
    ToolResult {
        summary,
        diff,
        hidden: total - shown,
        ..ToolResult::default()
    }
}

/// The lines of one hunk with their line numbers.
fn hunk<'a>(
    out: &mut Vec<DiffLine>,
    old: Option<u32>,
    new: Option<u32>,
    lines: impl Iterator<Item = &'a str>,
) {
    let (mut old, mut new) = (old, new);
    let step = |n: &mut Option<u32>| {
        let at = *n;
        *n = n.map(|n| n.saturating_add(1));
        at
    };
    for l in lines {
        let text = |l: &str| output_line(l.get(1..).unwrap_or(""));
        out.push(match l.bytes().next() {
            Some(b'-') => DiffLine::Removed(step(&mut old), text(l)),
            Some(b'+') => DiffLine::Added(step(&mut new), text(l)),
            // "\ No newline at end of file"
            Some(b'\\') => continue,
            _ => {
                step(&mut old);
                DiffLine::Same(step(&mut new), text(l))
            }
        });
    }
}

/// Codex's changes: by path, or a list of `{path, diff}`.
fn file_changes(out: &mut Vec<DiffLine>, changes: &Value, cwd: &str) {
    let list: Vec<(&str, &Value)> = match changes {
        Value::Object(map) => map.iter().map(|(p, c)| (p.as_str(), c)).collect(),
        Value::Array(list) => list
            .iter()
            .map(|c| (str_of(c, "path").unwrap_or(""), c))
            .collect(),
        _ => return,
    };
    let many = list.len() > 1;
    for (path, change) in list {
        if many {
            out.push(DiffLine::File(short_path(path, cwd)));
        }
        let kind = str_of(change, "type").or_else(|| str_of(change, "kind"));
        let whole = str_of(change, "content");
        match (kind, whole) {
            (Some("add"), Some(text)) => {
                for (n, l) in text.lines().enumerate() {
                    out.push(DiffLine::Added(u32::try_from(n + 1).ok(), output_line(l)));
                }
            }
            (Some("delete"), Some(text)) => {
                for (n, l) in text.lines().enumerate() {
                    out.push(DiffLine::Removed(u32::try_from(n + 1).ok(), output_line(l)));
                }
            }
            _ => {
                let diff = str_of(change, "unified_diff").or_else(|| str_of(change, "diff"));
                patch_lines(out, diff.unwrap_or(""), cwd);
            }
        }
    }
}

/// `*** Update File: src/a.rs` of an `apply_patch` text: what happens to
/// which file.
fn patch_file(line: &str) -> Option<(&str, &str)> {
    let (what, path) = line.strip_prefix("*** ")?.split_once(" File: ")?;
    matches!(what, "Update" | "Add" | "Delete").then_some((what, path.trim()))
}

/// The hunks of a unified diff or an `apply_patch` text.
fn patch_lines(out: &mut Vec<DiffLine>, text: &str, cwd: &str) {
    let many = text.lines().filter(|l| patch_file(l).is_some()).count() > 1;
    let mut at: (Option<u32>, Option<u32>) = (None, None);
    let mut body: Vec<&str> = Vec::new();
    let mut inside = false;
    let flush = |out: &mut Vec<DiffLine>, body: &mut Vec<&str>, at: (Option<u32>, Option<u32>)| {
        if !body.is_empty() {
            if matches!(out.last(), Some(d) if !matches!(d, DiffLine::File(_))) {
                out.push(DiffLine::Gap);
            }
            hunk(out, at.0, at.1, body.drain(..));
        }
    };
    for l in text.lines() {
        if let Some((what, path)) = patch_file(l) {
            flush(out, &mut body, at);
            if many {
                out.push(DiffLine::File(short_path(path, cwd)));
            }
            at = if what == "Add" {
                (None, Some(1))
            } else {
                (None, None)
            };
            inside = true;
        } else if l.starts_with("@@") {
            flush(out, &mut body, at);
            at = hunk_starts(l);
            inside = true;
        } else if l.starts_with("*** ") {
            flush(out, &mut body, at);
        } else if inside {
            body.push(l);
        }
    }
    flush(out, &mut body, at);
}

/// The first lines of `@@ -12,3 +12,4 @@`; none in a header without numbers.
fn hunk_starts(header: &str) -> (Option<u32>, Option<u32>) {
    let number = |sign: char| {
        let word = header.split(' ').find_map(|w| w.strip_prefix(sign))?;
        word.split(',').next()?.parse().ok()
    };
    (number('-'), number('+'))
}
