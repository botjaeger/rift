//! The events of one agent session as an ordered, bounded list. Hooks run at
//! the same time and are sent again after a restart, and the session file
//! holds the same steps once more: each item shows one time, whatever comes
//! first.
//!
//! A step has the agent's tool id, a prompt its turn. A message has one id
//! in the hooks and another in the file, so those two meet by turn and text.

use super::event::{Event, HookEvent, HookKind, Step};
use super::tool::{Tool, ToolState};
use super::{Agent, cut_bytes, hash};
use std::collections::{BTreeMap, HashSet, VecDeque};

/// Most items, and most bytes of all items.
pub const MAX_ITEMS: usize = 2000;
pub const MAX_BYTES: usize = 4 << 20;
const MAX_PROMPT: usize = 16 << 10;
const MAX_MESSAGE: usize = 64 << 10;
const MAX_PARTS: usize = 8192;
/// Messages that wait for the agent.
const MAX_QUEUED: usize = 20;
/// Dropped items that are remembered, so that a replay does not add them.
const MAX_GONE: usize = 8192;
/// The hook cuts an answer only when it is longer than this.
const LONG_ANSWER: usize = 8 << 10;

/// One entry of the list.
#[derive(Debug, Clone)]
pub struct Item {
    /// Never given twice in one feed.
    pub(crate) uid: u64,
    /// Grows with each change.
    pub(crate) rev: u32,
    pub(crate) body: Body,
    turn: Option<String>,
    bytes: usize,
    /// The session file showed it: its place is final.
    placed: bool,
}

#[derive(Debug, Clone)]
pub(crate) enum Body {
    Prompt(String),
    Message(Message),
    Tool {
        id: Option<String>,
        /// Codex names the same step otherwise in its session file.
        file_id: Option<String>,
        tool: Tool,
        /// A hook told of its start, not only the session file.
        live: bool,
    },
    Note {
        id: Option<String>,
        text: String,
        error: bool,
    },
}

/// What the agent said: in parts while it writes, whole at the end.
#[derive(Debug, Clone, Default)]
pub(crate) struct Message {
    live_id: Option<String>,
    file_id: Option<String>,
    parts: BTreeMap<u32, (String, bool)>,
    last: Option<u32>,
    whole: Option<String>,
}

impl Message {
    pub(crate) fn text(&self) -> String {
        match &self.whole {
            Some(text) => text.clone(),
            // a lost part does not hold back a message that ended
            None if self.last.is_some() => self.parts.values().map(|p| p.0.as_str()).collect(),
            None => self.written().0,
        }
    }

    /// The parts from the first to the first missing or cut one, and whether
    /// that is all of the message.
    fn written(&self) -> (String, bool) {
        let mut out = String::new();
        for (want, (at, (text, cut))) in (0..).zip(&self.parts) {
            if *at != want {
                return (out, false);
            }
            out.push_str(text);
            if *cut {
                return (out, false);
            }
        }
        let next = self.parts.last_key_value().map_or(0, |(at, _)| at + 1);
        (out, self.last.is_some_and(|last| last + 1 == next))
    }

    /// Whether the parts can be the message `whole`.
    fn fits(&self, whole: &str) -> bool {
        let (written, all) = self.written();
        let (written, whole) = (written.trim_end(), whole.trim_end());
        if all {
            same_answer(written, whole)
        } else {
            whole.starts_with(written)
        }
    }

    fn len(&self) -> usize {
        self.parts.values().map(|p| p.0.len() + 32).sum::<usize>()
            + self.whole.as_ref().map_or(0, String::len)
    }
}

/// Equal, or one is the start of the other that the hook cut.
fn same_answer(a: &str, b: &str) -> bool {
    let (short, long) = if a.len() < b.len() { (a, b) } else { (b, a) };
    short == long || (short.len() >= LONG_ANSWER && long.starts_with(short))
}

/// Two turns that can be the same: one that is not known fits each.
fn same_turn(a: &Option<String>, b: &Option<String>) -> bool {
    a.is_none() || b.is_none() || a == b
}

/// A set that forgets its oldest keys.
#[derive(Debug, Default)]
struct Seen {
    set: HashSet<String>,
    order: VecDeque<String>,
}

impl Seen {
    /// `false` when the key was already there.
    fn add(&mut self, key: String) -> bool {
        if !self.set.insert(key.clone()) {
            return false;
        }
        self.order.push_back(key);
        if self.order.len() > MAX_GONE
            && let Some(old) = self.order.pop_front()
        {
            self.set.remove(&old);
        }
        true
    }

    fn has(&self, key: &str) -> bool {
        self.set.contains(key)
    }
}

/// The conversation of one session.
#[derive(Debug, Default)]
pub struct Feed {
    agent: Agent,
    session: String,
    items: Vec<Item>,
    next_uid: u64,
    bytes: usize,
    /// Older items exist that are not here.
    earlier: bool,
    gone: Seen,
    /// Ends of turns that were applied: turn and answer.
    ends: Seen,
    /// Where the next item only the session file has goes.
    cursor: usize,
    /// The newest turn a hook told of.
    turn: Option<String>,
    running: bool,
    /// What the user sent that the agent did not take yet.
    queued: VecDeque<String>,
}

impl Feed {
    pub fn new(agent: Agent) -> Feed {
        Feed {
            agent,
            ..Feed::default()
        }
    }

    /// The session this shows; empty before the first event.
    pub fn session(&self) -> &str {
        &self.session
    }

    pub fn agent(&self) -> Agent {
        self.agent
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// A turn runs.
    pub fn running(&self) -> bool {
        self.running
    }

    /// Messages that wait for the end of the step that runs.
    pub(crate) fn queued(&self) -> impl Iterator<Item = &str> {
        let shown = if self.running { self.queued.len() } else { 0 };
        self.queued.iter().take(shown).map(String::as_str)
    }

    /// `text` went to the agent, alone or with others that waited.
    fn unqueue(&mut self, text: &str) -> bool {
        let before = self.queued.len();
        let lines = format!("\n{}\n", text.trim());
        self.queued.retain(|q| match q.strip_suffix('…') {
            Some(start) => !lines.contains(start),
            None => !lines.contains(&format!("\n{}\n", q.trim())),
        });
        self.queued.len() != before
    }

    /// Older items are not shown.
    pub fn earlier(&self) -> bool {
        self.earlier
    }

    /// The session file starts before the part that was read.
    pub(crate) fn set_earlier(&mut self) -> bool {
        !std::mem::replace(&mut self.earlier, true)
    }

    /// Nothing runs any more: the turn ended, or the agent did. No hook
    /// tells of an interrupt or a crash, so the caller says it.
    pub fn end_turn(&mut self) -> bool {
        let mut changed = std::mem::take(&mut self.running);
        for at in 0..self.items.len() {
            changed |= self.end_tool(at);
        }
        changed
    }

    fn end_tool(&mut self, at: usize) -> bool {
        let Body::Tool { tool, .. } = &mut self.items[at].body else {
            return false;
        };
        let open = matches!(tool.state, ToolState::Running | ToolState::Waiting);
        if open {
            tool.state = ToolState::Ended;
            self.items[at].rev += 1;
        }
        open
    }

    /// Apply a hook event. Returns whether something changed; the same
    /// event again changes nothing. A new session (`/clear`, resume) starts
    /// an empty list: compare [`Self::session`] and read its file.
    pub fn apply(&mut self, event: &HookEvent) -> bool {
        if self.session.is_empty() {
            // items of its file may already be here
            self.session = event.session.clone();
            self.agent = event.agent;
        } else if event.session != self.session {
            let starts = event.kind == HookKind::SessionStart
                || matches!(&event.step, Some(s) if matches!(s.event, Event::Prompt(_)));
            // an agent that a running step started is not the one the user
            // talks to; the end of the old session is no news for the new
            if !starts || self.step_runs() {
                return false;
            }
            *self = Feed {
                agent: event.agent,
                session: event.session.clone(),
                next_uid: self.next_uid,
                ..Feed::default()
            };
            if let Some(step) = &event.step {
                self.live(step.clone());
            }
            return true;
        }
        if event.kind == HookKind::SessionEnd {
            return self.end_turn();
        }
        event.step.clone().is_some_and(|step| self.live(step))
    }

    fn step_runs(&self) -> bool {
        self.items.iter().any(|i| {
            matches!(&i.body, Body::Tool { tool, .. }
                if matches!(tool.state, ToolState::Running | ToolState::Waiting))
        })
    }

    // ------------------------------------------------------------- hooks --

    fn live(&mut self, step: Step) -> bool {
        let Step { turn, id, event } = step;
        match event {
            Event::Prompt(text) => {
                let went = self.unqueue(&text);
                self.live_prompt(turn, text) || went
            }
            // only the session file has these
            Event::Added(_) | Event::Queued(_) | Event::Unqueued(_) => false,
            Event::Part {
                index,
                last,
                text,
                cut,
            } => self.part(turn, id.unwrap_or_default(), index, last, text, cut),
            Event::Message(text) => self.file_message(turn, id, text),
            Event::ToolStart(tool) => {
                if self.is_gone('t', &id) {
                    return false;
                }
                let Some(at) = self.find_tool(&id, &tool) else {
                    self.starts(&turn, true);
                    self.push(turn, tool_body(id, tool, true));
                    return true;
                };
                // the session file was faster
                let current = self.running && same_turn(&self.items[at].turn, &self.turn);
                let Body::Tool { tool, live, .. } = &mut self.items[at].body else {
                    return false;
                };
                if std::mem::replace(live, true) || tool.state != ToolState::Ended || !current {
                    return false;
                }
                tool.state = ToolState::Running;
                self.touch(at);
                true
            }
            Event::ToolEnd(tool) => {
                if self.is_gone('t', &id) {
                    return false;
                }
                match self.find_tool(&id, &tool) {
                    Some(at) => self.finish_tool(at, tool),
                    None => {
                        self.starts(&turn, false);
                        self.push(turn, tool_body(id, tool, true));
                        true
                    }
                }
            }
            Event::Waiting(asked) => {
                let at = self.items.iter().position(|i| {
                    matches!(&i.body, Body::Tool { tool, .. }
                        if matches!(tool.state, ToolState::Running | ToolState::Waiting)
                            && tool.name == asked.name
                            && tool.arg == asked.arg)
                });
                let Some(at) = at else { return false };
                let Body::Tool { tool, .. } = &mut self.items[at].body else {
                    return false;
                };
                if tool.state == ToolState::Waiting {
                    return false;
                }
                tool.state = ToolState::Waiting;
                self.touch(at);
                true
            }
            Event::TurnEnd(answer) => self.turn_end(turn, answer),
            Event::Note { text, error, ends } => {
                let added = self.note(turn.clone(), id, text, error);
                (added && ends && self.is_current(&turn) && self.end_turn()) || added
            }
        }
    }

    fn live_prompt(&mut self, turn: Option<String>, text: String) -> bool {
        if self.is_gone('p', &turn) {
            return false;
        }
        if self.find_prompt(&turn, &text).is_some() {
            // the session file was faster
            let before = self.running;
            if turn.is_some() && self.turn != turn {
                self.starts(&turn, true);
            }
            return self.running != before;
        }
        // what still ran was interrupted
        self.end_turn();
        self.turn = turn.clone();
        self.running = true;
        if !text.trim().is_empty() {
            self.push(turn, Body::Prompt(cut_bytes(&text, MAX_PROMPT).to_string()));
        }
        true
    }

    /// Something new came in `turn`: it may be the one that runs now. After
    /// its end only a new step starts it again (`again`), not a late part.
    fn starts(&mut self, turn: &Option<String>, again: bool) {
        if self.is_gone('e', turn) {
            // the file already told of its end
        } else if self.turn == *turn && !self.items.is_empty() {
            self.running |= again;
        } else if self.is_newest(turn) {
            self.turn = turn.clone();
            self.running = true;
        }
    }

    /// No item is of a later turn.
    fn is_newest(&self, turn: &Option<String>) -> bool {
        self.items.last().is_none_or(|i| i.turn == *turn)
            || !(self.items.iter().any(|i| i.turn == *turn) || self.is_gone('u', turn))
    }

    fn is_current(&self, turn: &Option<String>) -> bool {
        same_turn(turn, &self.turn)
    }

    fn part(
        &mut self,
        turn: Option<String>,
        id: String,
        index: u32,
        last: bool,
        text: String,
        cut: bool,
    ) -> bool {
        let id = Some(id);
        if self.is_gone('m', &id) {
            return false;
        }
        let known = self
            .items
            .iter()
            .position(|i| matches!(&i.body, Body::Message(m) if m.live_id == id));
        // the end of the turn or the session file already gave the text
        let begins = |whole: &str| match text.trim_end() {
            "" => false,
            part if index == 0 => whole.starts_with(part),
            part => whole.contains(part),
        };
        let known = known.or_else(|| {
            self.items.iter().position(|i| {
                same_turn(&i.turn, &turn)
                    && matches!(&i.body, Body::Message(m) if m.live_id.is_none()
                        && m.whole.as_ref().is_some_and(|w| begins(w)))
            })
        });
        let at = known.unwrap_or_else(|| {
            // the end of a message may come after that of its turn
            if !last {
                self.starts(&turn, false);
            }
            self.push(turn.clone(), Body::Message(Message::default()))
        });
        let Body::Message(m) = &mut self.items[at].body else {
            return false;
        };
        let full = m.parts.len() >= MAX_PARTS || m.len() + text.len() > MAX_MESSAGE;
        if m.parts.contains_key(&index) || full {
            return false;
        }
        let before = m.text();
        m.live_id = id;
        m.parts.insert(index, (text, cut));
        if last {
            m.last = Some(index);
        }
        let differs = m.whole.as_ref().is_some_and(|w| !m.fits(w));
        if differs {
            // it only began like that message: it is its own
            let own = Message {
                live_id: m.live_id.take(),
                parts: std::mem::take(&mut m.parts),
                last: m.last.take(),
                ..Message::default()
            };
            self.push(turn, Body::Message(own));
            return true;
        }
        let changed = known.is_none() || m.text() != before;
        if changed {
            self.touch(at);
        }
        changed
    }

    fn turn_end(&mut self, turn: Option<String>, answer: Option<String>) -> bool {
        let text = answer.unwrap_or_default();
        let key = format!("{}/{:x}", turn.as_deref().unwrap_or(""), hash(&text));
        if turn.is_some() && !self.ends.add(key) {
            return false;
        }
        if self.is_newest(&turn) {
            self.turn = turn.clone();
        }
        let mut changed = self.is_current(&turn) && self.end_turn();
        let text = cut_bytes(&text, MAX_MESSAGE);
        if text.trim().is_empty() {
            return changed;
        }
        let last = self
            .items
            .iter()
            .rposition(|i| i.turn == turn && matches!(i.body, Body::Message(_)));
        if let Some(at) = last
            && let Body::Message(m) = &mut self.items[at].body
        {
            let open = m.whole.is_none();
            if open && m.fits(text) {
                let before = m.text();
                if before.len() < text.len() {
                    m.whole = Some(text.to_string());
                }
                if m.text().trim_end() != before.trim_end() {
                    self.touch(at);
                    changed = true;
                }
                return changed;
            }
            if same_answer(m.text().trim_end(), text.trim_end()) {
                return changed;
            }
        }
        let whole = Message {
            whole: Some(text.to_string()),
            ..Message::default()
        };
        self.push(turn, Body::Message(whole));
        true
    }

    fn note(
        &mut self,
        turn: Option<String>,
        id: Option<String>,
        text: String,
        error: bool,
    ) -> bool {
        if self.has_note(&turn, &id) {
            return false;
        }
        let text = cut_bytes(&text, MAX_PROMPT).to_string();
        self.push(turn, Body::Note { id, text, error });
        true
    }

    fn has_note(&self, turn: &Option<String>, id: &Option<String>) -> bool {
        let known = |i: &Item| {
            matches!(&i.body, Body::Note { id: old, .. } if old == id) && same_turn(&i.turn, turn)
        };
        self.items.iter().any(known) || self.is_gone('n', &note_key(turn, id))
    }

    // ------------------------------------------------------ session file --

    /// Merge one step of the session file. Its order is the real one. It
    /// never starts a turn: the file does not say if the agent still runs.
    pub(crate) fn merge(&mut self, step: Step) -> bool {
        let Step { turn, id, event } = step;
        match event {
            Event::Queued(text) => {
                if self.queued.len() == MAX_QUEUED {
                    self.queued.pop_front();
                }
                self.queued
                    .push_back(cut_bytes(&text, MAX_PROMPT).to_string());
                self.running
            }
            Event::Unqueued(Some(text)) => self.unqueue(&text) && self.running,
            Event::Unqueued(None) => {
                let some = !std::mem::take(&mut self.queued).is_empty();
                some && self.running
            }
            Event::Added(text) => {
                let went = self.unqueue(&text) && self.running;
                // the file is read again from its start after a restart
                let new = id.is_none_or(|id| self.gone.add(format!("a{id}")));
                let text = cut_bytes(&text, MAX_PROMPT).to_string();
                (new && self.insert(turn, Body::Prompt(text))) || went
            }
            Event::Prompt(text) => {
                let went = self.unqueue(&text) && self.running;
                if self.is_gone('p', &turn) || text.trim().is_empty() {
                    return went;
                }
                let text = cut_bytes(&text, MAX_PROMPT);
                let Some(at) = self.find_prompt(&turn, text) else {
                    return self.insert(turn, Body::Prompt(text.to_string()));
                };
                let at = self.place(at);
                let Body::Prompt(old) = &mut self.items[at.0].body else {
                    return at.1 || went;
                };
                if text.len() > old.len() && text.starts_with(old.trim_end_matches('…')) {
                    *old = text.to_string();
                    self.touch(at.0);
                    return true;
                }
                at.1 || went
            }
            Event::Message(text) => self.file_message(turn, id, text),
            Event::ToolStart(mut tool) => {
                if self.is_gone('t', &id) {
                    return false;
                }
                if let Some(at) = self.find_tool(&id, &tool) {
                    return self.place(at).1;
                }
                if !(self.running && self.turn == turn) {
                    tool.state = ToolState::Ended;
                }
                self.insert(turn, tool_body(id, tool, false))
            }
            Event::ToolEnd(tool) => {
                if self.is_gone('t', &id) {
                    return false;
                }
                let found = self.find_tool(&id, &tool);
                let Some(at) = found.or_else(|| self.find_codex(&turn, &tool)) else {
                    return self.insert(turn, tool_body(id, tool, false));
                };
                let (at, moved) = self.place(at);
                if let Body::Tool { file_id, .. } = &mut self.items[at].body {
                    *file_id = id;
                }
                self.finish_tool(at, tool) || moved
            }
            Event::Note { text, error, ends } => {
                let ended = ends && self.file_end(&turn);
                if self.has_note(&turn, &id) {
                    return ended;
                }
                let text = cut_bytes(&text, MAX_PROMPT).to_string();
                self.insert(turn, Body::Note { id, text, error }) || ended
            }
            Event::TurnEnd(_) => self.file_end(&turn),
            Event::Part { .. } | Event::Waiting(_) => false,
        }
    }

    /// The file says that `turn` ended.
    fn file_end(&mut self, turn: &Option<String>) -> bool {
        let Some(key) = turn else { return false };
        self.gone.add(format!("e{key}"));
        self.turn == *turn && self.end_turn()
    }

    fn file_message(&mut self, turn: Option<String>, id: Option<String>, text: String) -> bool {
        let text = cut_bytes(&text, MAX_MESSAGE);
        let read = |i: &Item| matches!(&i.body, Body::Message(m) if m.file_id == id);
        if text.trim().is_empty()
            || self.is_gone('f', &id)
            || (id.is_some() && self.items.iter().any(read))
        {
            return false;
        }
        let found = self.items.iter().position(|i| {
            same_turn(&i.turn, &turn)
                && matches!(&i.body, Body::Message(m) if m.file_id.is_none()
                && match &m.whole {
                    Some(w) => same_answer(w.trim_end(), text.trim_end()),
                    None => m.fits(text),
                })
        });
        let Some(at) = found else {
            let whole = Message {
                file_id: id,
                whole: Some(text.to_string()),
                ..Message::default()
            };
            return self.insert(turn, Body::Message(whole));
        };
        let (at, moved) = self.place(at);
        let Body::Message(m) = &mut self.items[at].body else {
            return moved;
        };
        let before = m.text();
        m.file_id = id;
        m.whole = Some(text.to_string());
        let changed = before.trim_end() != text.trim_end();
        if changed {
            self.touch(at);
        }
        changed || moved
    }

    /// The file showed the item at `at`: put it after the last one the file
    /// showed. Returns its place, and whether it moved.
    fn place(&mut self, at: usize) -> (usize, bool) {
        if std::mem::replace(&mut self.items[at].placed, true) {
            return (at, false);
        }
        if at >= self.cursor {
            self.cursor = at + 1;
            return (at, false);
        }
        let item = self.items.remove(at);
        self.items.insert(self.cursor - 1, item);
        (self.cursor - 1, true)
    }

    /// An item only the file has.
    fn insert(&mut self, turn: Option<String>, body: Body) -> bool {
        // part of a turn whose items were dropped
        let last = self.items.last().is_some_and(|i| i.turn == turn);
        if turn.is_some() && !last && self.is_gone('u', &turn) {
            return false;
        }
        self.cursor = self.insert_at(self.cursor, turn, body, true) + 1;
        true
    }

    // -------------------------------------------------------------- list --

    /// Add an item of a hook: at the end, or after the last one of its turn
    /// when that is no longer the newest. Returns its place.
    fn push(&mut self, turn: Option<String>, body: Body) -> usize {
        let old = turn.is_some() && self.turn.is_some() && turn != self.turn;
        let after = old
            .then(|| self.items.iter().rposition(|i| i.turn == turn))
            .flatten();
        self.insert_at(
            after.map_or(self.items.len(), |at| at + 1),
            turn,
            body,
            false,
        )
    }

    fn insert_at(&mut self, at: usize, turn: Option<String>, body: Body, placed: bool) -> usize {
        self.next_uid += 1;
        let mut item = Item {
            uid: self.next_uid,
            rev: 0,
            turn,
            bytes: 0,
            body,
            placed,
        };
        item.bytes = size(&item);
        self.bytes += item.bytes;
        self.items.insert(at, item);
        if at < self.cursor {
            self.cursor += 1;
        }
        at - self.trim(at)
    }

    /// The item at `at` changed.
    fn touch(&mut self, at: usize) {
        let item = &mut self.items[at];
        item.rev += 1;
        self.bytes -= item.bytes;
        item.bytes = size(item);
        self.bytes += item.bytes;
        self.trim(at);
    }

    /// Drop the oldest items over the limits, some more than needed: each
    /// drop paints the whole view again. Keeps the item at `keep` and those
    /// after it. Returns how many went.
    fn trim(&mut self, keep: usize) -> usize {
        if self.items.len() <= MAX_ITEMS && self.bytes <= MAX_BYTES {
            return 0;
        }
        let mut drop = 0;
        while drop < keep
            && (self.items.len() - drop > MAX_ITEMS / 10 * 9 || self.bytes > MAX_BYTES / 10 * 9)
        {
            self.bytes -= self.items[drop].bytes;
            drop += 1;
        }
        for item in self.items.drain(..drop) {
            let turn = &item.turn;
            let mut keys = vec![('u', turn.clone())];
            match item.body {
                Body::Prompt(_) => keys.push(('p', turn.clone())),
                Body::Message(m) => keys.extend([('m', m.live_id), ('f', m.file_id)]),
                Body::Tool { id, file_id, .. } => keys.extend([('t', id), ('t', file_id)]),
                Body::Note { id, .. } => keys.push(('n', note_key(turn, &id))),
            }
            for (kind, key) in keys {
                if let Some(key) = key {
                    self.gone.add(format!("{kind}{key}"));
                }
            }
        }
        self.earlier |= drop > 0;
        self.cursor = self.cursor.saturating_sub(drop);
        drop
    }

    fn is_gone(&self, kind: char, key: &Option<String>) -> bool {
        key.as_ref()
            .is_some_and(|key| self.gone.has(&format!("{kind}{key}")))
    }

    fn find_prompt(&self, turn: &Option<String>, text: &str) -> Option<usize> {
        if turn.is_none() {
            let last = self.items.len().checked_sub(1)?;
            let same = matches!(&self.items[last].body, Body::Prompt(p) if p == text);
            return same.then_some(last);
        }
        self.items.iter().position(|i| {
            // Codex takes a second prompt into the turn that runs
            i.turn == *turn
                && matches!(&i.body, Body::Prompt(p) if self.agent == Agent::Claude
                    || text.trim_end().starts_with(p.trim_end().trim_end_matches('…')))
        })
    }

    fn find_tool(&self, id: &Option<String>, tool: &Tool) -> Option<usize> {
        self.items.iter().rposition(|i| match &i.body {
            Body::Tool {
                id: old, file_id, ..
            } if id.is_some() => old == id || file_id == id,
            Body::Tool { tool: old, .. } => old.name == tool.name && old.arg == tool.arg,
            _ => false,
        })
    }

    /// A step of a Codex hook that the file has under another id.
    fn find_codex(&self, turn: &Option<String>, tool: &Tool) -> Option<usize> {
        self.items.iter().position(|i| {
            self.agent == Agent::Codex
                && !i.placed
                && same_turn(&i.turn, turn)
                && matches!(&i.body, Body::Tool { tool: old, .. }
                    if old.name == tool.name && old.arg == tool.arg)
        })
    }

    fn finish_tool(&mut self, at: usize, mut end: Tool) -> bool {
        let Body::Tool { tool, .. } = &mut self.items[at].body else {
            return false;
        };
        if matches!(tool.state, ToolState::Done | ToolState::Failed) {
            return false;
        }
        // the end may have left out what the start told
        if end.arg.is_empty() {
            end.arg = std::mem::take(&mut tool.arg);
        }
        *tool = end;
        self.touch(at);
        true
    }
}

fn tool_body(id: Option<String>, tool: Tool, live: bool) -> Body {
    Body::Tool {
        id,
        file_id: None,
        tool,
        live,
    }
}

fn note_key(turn: &Option<String>, id: &Option<String>) -> Option<String> {
    let id = id.as_ref()?;
    Some(format!("{}/{id}", turn.as_deref().unwrap_or("")))
}

fn size(item: &Item) -> usize {
    let body = match &item.body {
        Body::Prompt(text) | Body::Note { text, .. } => text.len(),
        Body::Message(m) => m.len(),
        Body::Tool { tool, .. } => tool.bytes(),
    };
    body + 200
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembered_keys_are_bounded() {
        let mut seen = Seen::default();
        for n in 0..MAX_GONE + 10 {
            assert!(seen.add(n.to_string()));
            assert!(!seen.add(n.to_string()));
        }
        assert_eq!((seen.set.len(), seen.order.len()), (MAX_GONE, MAX_GONE));
        assert!(!seen.has("0") && seen.has("10"));
    }
}
