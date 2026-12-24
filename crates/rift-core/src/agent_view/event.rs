//! The JSON a Claude Code or Codex hook gets, as an event. The hook sends it
//! shortened (`integrations/*/scripts/rift-hook.sh`): texts cut to the lines
//! the view shows, with the full counts in `rift_lines`.
//!
//! Tolerant: a field of another type counts as absent, an unknown event has
//! the kind [`HookKind::Other`] and changes nothing.

use super::tool::{self, Tool};
use super::{Agent, clean, history::typed_text, short_name};
use serde_json::Value;
use std::path::PathBuf;

/// What a feed does with one event, from a hook or from the session file.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Event {
    Prompt(String),
    /// A prompt the turn that runs took in. No hook tells of it.
    Added(String),
    /// A prompt that waits until the agent takes it.
    Queued(String),
    /// A prompt that no longer waits; `None`: none does.
    Unqueued(Option<String>),
    /// Lines of a message that is still written.
    Part {
        index: u32,
        last: bool,
        text: String,
        /// The hook left out text inside this part.
        cut: bool,
    },
    /// A whole message.
    Message(String),
    ToolStart(Tool),
    /// A step with its result (its state says how it ended).
    ToolEnd(Tool),
    /// The step waits for the user's answer.
    Waiting(Tool),
    /// The turn ended, with the answer it ended with.
    TurnEnd(Option<String>),
    Note {
        text: String,
        error: bool,
        /// The turn ended with it.
        ends: bool,
    },
}

/// An event with what names it: the turn it is part of, and an id that is
/// the same each time the event comes.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Step {
    pub turn: Option<String>,
    pub id: Option<String>,
    pub event: Event,
}

impl Step {
    /// The only way to make one: it keeps the names short.
    pub fn new(turn: Option<&str>, id: Option<&str>, event: Event) -> Step {
        let name = |n: Option<&str>| n.filter(|n| !n.is_empty()).map(short_name);
        Step {
            turn: name(turn),
            id: name(id),
            event,
        }
    }
}

/// Which hook ran, for what the caller does besides the feed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookKind {
    SessionStart,
    SessionEnd,
    /// The turn ended (`Stop`, `StopFailure`).
    Stop,
    Other,
}

/// One hook event.
#[derive(Debug, Clone, PartialEq)]
pub struct HookEvent {
    pub agent: Agent,
    pub kind: HookKind,
    pub session: String,
    /// The session file the hook named. Untrusted: open it only through
    /// [`super::SessionFile::open`].
    pub transcript: Option<PathBuf>,
    pub cwd: String,
    pub(crate) step: Option<Step>,
}

/// Read a hook's JSON. `None`: not a JSON object with a session.
pub fn parse_hook(json: &str) -> Option<HookEvent> {
    let v: Value = serde_json::from_str(json).ok()?;
    let text = |key: &str| v.get(key).and_then(Value::as_str).filter(|s| !s.is_empty());
    let session = clean(text("session_id")?);
    let cwd = text("cwd").unwrap_or("").to_string();
    let name = text("hook_event_name").unwrap_or("");
    let kind = match name {
        "SessionStart" => HookKind::SessionStart,
        "SessionEnd" => HookKind::SessionEnd,
        "Stop" | "StopFailure" => HookKind::Stop,
        _ => HookKind::Other,
    };
    let mut event = HookEvent {
        agent: text("agent").and_then(Agent::from_name).unwrap_or_default(),
        kind,
        session,
        transcript: text("transcript_path").map(PathBuf::from),
        cwd,
        step: None,
    };
    // a subagent's own steps are not part of the conversation: the line of
    // the tool that started it is
    if text("agent_id").is_some() {
        event.kind = HookKind::Other;
        return Some(event);
    }
    let input = v.get("tool_input").unwrap_or(&Value::Null);
    let start = || tool::start(text("tool_name").unwrap_or("Tool"), input, &event.cwd);
    let tool_id = text("tool_use_id");
    let (id, what) = match name {
        "UserPromptSubmit" => {
            // a turn that a notice of the agent started has no prompt to show
            let typed = text("prompt").and_then(typed_text).unwrap_or_default();
            (None, Event::Prompt(clean(&typed)))
        }
        "MessageDisplay" => (
            text("message_id"),
            Event::Part {
                index: v
                    .get("index")
                    .and_then(Value::as_u64)
                    .and_then(|i| u32::try_from(i).ok())
                    .unwrap_or(0),
                last: v.get("final").and_then(Value::as_bool).unwrap_or(false),
                text: clean(text("delta").unwrap_or("")),
                cut: v.get("cut").and_then(Value::as_bool).unwrap_or(false),
            },
        ),
        "PreToolUse" => (tool_id, Event::ToolStart(start())),
        "PostToolUse" => {
            let answer = v.get("tool_response").unwrap_or(&Value::Null);
            (
                tool_id,
                Event::ToolEnd(start().finish(input, answer, &event.cwd)),
            )
        }
        "PostToolUseFailure" => (
            tool_id,
            Event::ToolEnd(
                start().fail(text("error").unwrap_or(""), tool::full_count(&v, "error")),
            ),
        ),
        "PermissionRequest" => (None, Event::Waiting(start())),
        "Stop" => (
            None,
            Event::TurnEnd(text("last_assistant_message").map(clean)),
        ),
        "StopFailure" => {
            let error = ["last_assistant_message", "error_details", "error"]
                .into_iter()
                .find_map(text)
                .unwrap_or("The turn failed");
            let note = Event::Note {
                text: clean(error),
                error: true,
                ends: true,
            };
            (Some("stop-failure"), note)
        }
        _ => return Some(event),
    };
    event.step = Some(Step::new(text("prompt_id").or(text("turn_id")), id, what));
    Some(event)
}
