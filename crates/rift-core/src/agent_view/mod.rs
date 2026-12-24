//! The agent view: what a coding agent (Claude Code, Codex) said and did, as
//! terminal text at any width. A phone shows it instead of the agent's own
//! screen, which is laid out for the desktop.
//!
//! - [`wire`]: the parts of a hook message (`rift://agent-view`) put together.
//! - [`event`]: the hook's JSON as an event.
//! - [`history`]: the agent's own session file as the same events.
//! - [`feed`]: the events as an ordered, bounded list, each item one time.
//! - [`mod@render`]: the items as rows of text with SGR colours.
//! - [`paint`]: the rows written to a terminal, only what changed.
//!
//! Everything here is pane output or a file a pane named: untrusted. It is
//! shown, never run, its size is bounded and its control characters are
//! removed ([`clean`]). Nothing here starts a thread.

pub mod event;
pub mod feed;
pub mod history;
pub mod paint;
pub mod render;
pub mod tool;
pub mod wire;

pub use event::{HookEvent, HookKind, parse_hook};
pub use feed::{Feed, Item};
pub use history::{History, Refused, SessionFile, agent_root, checked_path};
pub use paint::{Paint, Painter};
pub use render::{Size, render};
pub use wire::Assembler;

/// The program whose steps a feed shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Agent {
    #[default]
    Claude,
    Codex,
}

impl Agent {
    /// The name the hooks send (`claude`, `codex`).
    pub fn from_name(name: &str) -> Option<Agent> {
        match name {
            "claude" => Some(Agent::Claude),
            "codex" => Some(Agent::Codex),
            _ => None,
        }
    }
}

/// A character that may reach the terminal: no C0 but newline and tab, no
/// DEL, no C1, and none that reorders the text around it.
pub(crate) fn shown(c: char) -> bool {
    match c {
        '\n' | '\t' => true,
        '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => {
            false
        }
        c => !c.is_control(),
    }
}

/// `text` without escape sequences and without the characters `shown`
/// refuses. A sequence goes as a whole (`ESC [ 31 m`), so its parameters do
/// not stay behind as text.
pub fn clean(text: &str) -> String {
    if text.chars().all(shown) {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        if c == '\x1b' {
            rest = &rest[sequence_len(rest)..];
        } else if shown(c) {
            out.push(c);
        }
    }
    out
}

/// Longest escape sequence [`clean`] looks for the end of.
const MAX_SEQUENCE: usize = 4096;

/// Bytes of the escape sequence `s` goes on with (after its ESC). One that
/// never ends takes nothing: the text after it is not hidden.
fn sequence_len(s: &str) -> usize {
    let s = cut_bytes(s, MAX_SEQUENCE);
    match s.bytes().next() {
        Some(b'[') => s[1..]
            .find(|c: char| !(' '..='?').contains(&c))
            .filter(|&end| (0x40..0x7f).contains(&s.as_bytes()[1 + end]))
            .map_or(0, |end| end + 2),
        Some(b']' | b'P' | b'X' | b'^' | b'_') => {
            let bel = s.find('\x07').map(|p| p + 1);
            let st = s.find("\x1b\\").map(|p| p + 2);
            bel.into_iter().chain(st).min().unwrap_or(0)
        }
        _ => 0,
    }
}

/// `text` cut to `max` characters, the last one `…` when it was longer.
pub(crate) fn cut(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        None => text.to_string(),
        Some(_) => {
            let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
            out.push('…');
            out
        }
    }
}

/// `text` cut to at most `max` bytes, on a character boundary.
pub(crate) fn cut_bytes(text: &str, max: usize) -> &str {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// Longest name of a turn, a step or a message that is kept as it is.
const MAX_NAME: usize = 128;

/// The name of a turn, a step or a message, which is untrusted too: the feed
/// keeps thousands, so a long one becomes its start and its hash.
pub(crate) fn short_name(name: &str) -> String {
    if name.len() <= MAX_NAME {
        return name.to_string();
    }
    format!("{}#{:016x}", cut_bytes(name, MAX_NAME / 2), hash(name))
}

/// The same for the same text while Rift runs.
pub(crate) fn hash(text: &str) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests;
