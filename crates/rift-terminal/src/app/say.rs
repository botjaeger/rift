//! A phone's message to the coding agent in a pane (`remote-say`): typed as
//! one paste and sent with Enter, without touching what the user of this
//! computer has in the agent's box.
//!
//! Claude Code puts a draft away on ctrl+s and gives it back by itself after
//! the next message, so with a draft that comes first. With an empty box
//! ctrl+s would take an earlier draft out again, so it is not sent then. No
//! other agent has that: with a draft, or a box that cannot be read, the
//! message is refused and nothing is typed.
//!
//! The messages of one pane go one after the other: a second one waits until
//! the first has left the box, else it would take the first for a draft.

use super::*;
use crate::control::{Pending, Request, Response};
use rift_core::notifications::Agent;

/// How long Claude Code has to put the draft away.
const STASH_WAIT: Duration = Duration::from_secs(1);
const STASH_POLL: Duration = Duration::from_millis(30);
/// Enter in the same read as the paste would be a line of it.
const ENTER_AFTER: Duration = Duration::from_millis(150);
/// How long a message that was sent may stay in the box. A draft that is back
/// already looks the same, so this is no error.
const LEAVE_WAIT: Duration = Duration::from_secs(1);
/// Messages that wait, over all panes.
const MAX_WAITING: usize = 32;
/// What a message takes from its first step to Enter at most, and some more.
/// The phone waits only so long for its answer: one that waited behind others
/// until less is left is refused before anything is typed, else the user is
/// told that it did not go and sends it a second time.
const TAKES: Duration = STASH_WAIT
    .saturating_add(ENTER_AFTER)
    .saturating_add(Duration::from_millis(500));

/// ctrl+s.
const STASH: &[u8] = b"\x13";

const NO_AGENT: &str = "busy";
const QUESTION: &str = "the agent asks a question; answer it first";
const DRAFT: &str = "the agent's box on the computer holds a draft; send or clear it first";
const UNREAD: &str = "the agent's box cannot be read now; type in the terminal instead";
const NO_PASTE: &str = "the agent takes no message now; try again in a moment";
const NOT_ALLOWED: &str = "not allowed: control permissions changed";
const KEPT: &str = "the draft on the computer could not be put away; nothing was sent";

#[derive(Debug, Clone, Copy, PartialEq)]
enum Step {
    Waits,
    /// ctrl+s was sent; until when the box has to be empty.
    Stashing(Instant),
    /// The text was pasted; when Enter goes.
    Enter(Instant),
    /// Enter was sent and the phone has its answer; how long to wait for the
    /// box to be empty again.
    Sent(Instant),
}

#[derive(Debug)]
pub(super) struct Say {
    pane: PaneId,
    phone: String,
    device: String,
    text: String,
    step: Step,
    pending: Pending,
}

/// Whether a message at `step`, whose phone waits `left` more, may not begin.
fn too_late(step: Step, left: Duration) -> bool {
    step == Step::Waits && left < TAKES
}

/// What the agent's input box holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InBox {
    Empty,
    Draft,
    /// No box is on the screen, or not one this knows.
    Unknown,
}

/// A screen cell as [`read_box`] needs it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Ink {
    c: char,
    dim: bool,
    /// The block cursor an agent draws itself.
    inverse: bool,
}

impl Ink {
    fn blank(self) -> bool {
        self.c.is_whitespace() || self.c == '\0'
    }
}

/// Typed text in `cells`: neither blank nor a dim hint. The cursor on the
/// first letter of a hint is part of the hint.
fn typed(cells: &[Ink]) -> bool {
    let mut ink = cells.iter().copied().filter(|i| !i.blank()).peekable();
    let Some(first) = ink.next() else {
        return false;
    };
    let hint = first.inverse && ink.peek().is_some_and(|n| n.dim);
    (!first.dim && !hint) || ink.any(|i| !i.dim)
}

/// Read `agent`'s input box on `rows`; the terminal's cursor is in row
/// `cursor`.
fn read_box(agent: Agent, rows: &[Vec<Ink>], cursor: usize) -> InBox {
    let state = |typed| if typed { InBox::Draft } else { InBox::Empty };
    let glyph = |row: &[Ink]| row.first().map(|i| i.c);
    if agent == Agent::ClaudeCode {
        // the rows between the last two rules, the first with the prompt; a
        // question, a search and the shell mode (`!`) have another one
        let rule = |row: &Vec<Ink>| {
            let n = row.iter().filter(|i| i.c == '─').count();
            glyph(row) == Some('─') && n * 2 > row.len()
        };
        let Some(end) = rows.iter().rposition(rule) else {
            return InBox::Unknown;
        };
        let Some(start) = rows[..end].iter().rposition(rule) else {
            return InBox::Unknown;
        };
        let inside = &rows[start + 1..end];
        if inside.first().and_then(|r| glyph(r)) != Some('❯') {
            return InBox::Unknown;
        }
        return state(inside.iter().enumerate().any(|(i, row)| {
            let from = if i == 0 { 1 } else { 0 };
            typed(&row[from..])
        }));
    }
    // the prompt nearest above the cursor
    let prompt = |row: &Vec<Ink>| {
        let at = row
            .iter()
            .position(|i| !i.blank() && i.c != '│' && i.c != '┃')?;
        let own = matches!(row[at].c, '›' | '❯' | '>') && row.get(at + 1).is_none_or(|n| n.blank());
        own.then_some(at)
    };
    let upto = &rows[..rows.len().min(cursor + 1)];
    let Some((start, at)) =
        (upto.iter().enumerate().rev()).find_map(|(i, r)| Some((i, prompt(r)?)))
    else {
        return InBox::Unknown;
    };
    let frame = |i: &Ink| !matches!(i.c, '│' | '┃');
    state(upto[start..].iter().enumerate().any(|(i, row)| {
        let from = if i == 0 { at + 1 } else { 0 };
        let cells: Vec<Ink> = row[from..].iter().copied().filter(frame).collect();
        typed(&cells)
    }))
}

/// The screen of `session` and the row its cursor is in.
fn screen(session: &Session) -> (Vec<Vec<Ink>>, usize) {
    use rift_pty::alacritty_terminal::grid::Dimensions;
    use rift_pty::alacritty_terminal::index::{Column, Line};
    use rift_pty::alacritty_terminal::term::cell::Flags;
    let term = session.term.lock();
    let grid = term.grid();
    let rows = (0..grid.screen_lines() as i32)
        .map(|l| {
            let row = &grid[Line(l)];
            (0..grid.columns())
                .map(|c| {
                    let cell = &row[Column(c)];
                    Ink {
                        c: cell.c,
                        dim: cell.flags.contains(Flags::DIM),
                        inverse: cell.flags.contains(Flags::INVERSE),
                    }
                })
                .collect()
        })
        .collect();
    (rows, grid.cursor.point.line.0.max(0) as usize)
}

impl App {
    /// `remote-say`: queued, answered when it was sent or refused.
    pub(super) fn remote_say(&mut self, pending: Pending) {
        let Request::RemoteSay {
            pane,
            phone,
            device,
            text,
        } = pending.request.clone()
        else {
            return;
        };
        let refused = if !self.config.remote_access {
            Some("remote access is off")
        } else if !crate::remote::paste_ok(&text) || text.trim().is_empty() {
            Some("bad request: a message is text, line breaks and tabs")
        } else if self.says.len() >= MAX_WAITING {
            Some(NO_PASTE)
        } else {
            None
        };
        if let Some(why) = refused {
            let _ = pending.reply.send(Response::error(why));
            return;
        }
        self.says.push(Say {
            pane,
            phone,
            device,
            text,
            step: Step::Waits,
            pending,
        });
        self.tick_says(Instant::now());
    }

    /// Bring the messages that are being sent on; when the next step is due.
    pub(super) fn tick_says(&mut self, now: Instant) -> Option<Instant> {
        let mut due = None;
        let mut busy: Vec<PaneId> = Vec::new();
        for mut say in std::mem::take(&mut self.says) {
            // an earlier one of this pane is not sent yet
            if busy.contains(&say.pane) {
                self.says.push(say);
                continue;
            }
            match self.step_say(&mut say, now) {
                Ok(Some(at)) => {
                    due = earliest(due, Some(at));
                    busy.push(say.pane);
                    self.says.push(say);
                }
                // (it has its answer since Enter)
                Ok(None) => {}
                Err(why) => {
                    let _ = say.pending.reply.send(Response::error(why));
                }
            }
        }
        // one that waited behind a message that is done starts at once
        if self.says.iter().any(|s| !busy.contains(&s.pane)) {
            due = earliest(due, Some(now));
        }
        due
    }

    /// One step of `say`: when the next one is due, `None` once it was sent.
    fn step_say(&mut self, say: &mut Say, now: Instant) -> Result<Option<Instant>, String> {
        if let Step::Enter(at) = say.step
            && now < at
        {
            return Ok(Some(at));
        }
        if let Step::Sent(until) = say.step {
            let feed = || crate::agent_views::views().and_then(|v| v.feed_agent(say.pane));
            let there = (self.all_panes())
                .find(|p| p.session.id == say.pane)
                .and_then(|p| Some((Self::pane_agent(p).or_else(feed)?, screen(&p.session))))
                .is_some_and(|(a, (rows, cursor))| read_box(a, &rows, cursor) == InBox::Draft);
            return Ok((there && now < until).then_some(now + STASH_POLL));
        }
        if !self.enter_pane_window(say.pane) {
            return Err("no such pane".into());
        }
        let level = self.control_level();
        let allowed = say.pending.allowed(level) && self.config.remote_access;
        let Some(p) = self.win.tabs.iter().find_map(|t| t.pane(say.pane)) else {
            return Err("no such pane".into());
        };
        let asks = matches!(
            self.pane_waiting(p).map(|w| w.kind),
            Some(rift_remote::protocol::WaitingKind::Choice)
                | Some(rift_remote::protocol::WaitingKind::Password)
        );
        if let Step::Enter(_) = say.step {
            // a question that opened meanwhile would take Enter as its answer
            if asks {
                return Err(QUESTION.into());
            }
            // the phone heard that it did not go: then it must not
            if !allowed {
                return Err(NOT_ALLOWED.into());
            }
            let enter = input::remote_key_press(rift_remote::Key::parse("enter").expect("a key"));
            let enc = key_encoding(p, true);
            p.session.write(&input::remote_bytes(&[enter], enc));
            let _ = say.pending.reply.send(Response {
                ok: true,
                pane: Some(say.pane),
                ..Default::default()
            });
            say.step = Step::Sent(now + LEAVE_WAIT);
            return Ok(Some(now + STASH_POLL));
        }
        if !allowed {
            return Err(NOT_ALLOWED.into());
        }
        if p.session.read_only() {
            return Err(pane_life::READ_ONLY_TOAST.to_lowercase());
        }
        let feed = || crate::agent_views::views().and_then(|v| v.feed_agent(say.pane));
        let Some(agent) = Self::pane_agent(p).or_else(feed) else {
            return Err(NO_AGENT.into());
        };
        if asks {
            return Err(QUESTION.into());
        }
        if too_late(say.step, say.pending.left()) || !bracketed_paste_on(p) {
            return Err(NO_PASTE.into());
        }
        let (rows, cursor) = screen(&p.session);
        match (read_box(agent, &rows, cursor), say.step) {
            (InBox::Empty, _) => {}
            (InBox::Draft, Step::Waits) if agent == Agent::ClaudeCode => {
                self.phone_used(say.pane, &say.phone);
                let p = self.win.tabs.iter().find_map(|t| t.pane(say.pane));
                if let Some(p) = p {
                    p.session.write(STASH);
                }
                say.step = Step::Stashing(now + STASH_WAIT);
                return Ok(Some(now + STASH_POLL));
            }
            (_, Step::Stashing(until)) if now < until => return Ok(Some(now + STASH_POLL)),
            (_, Step::Stashing(_)) => return Err(KEPT.into()),
            (InBox::Draft, _) => return Err(DRAFT.into()),
            (InBox::Unknown, _) => return Err(UNREAD.into()),
        }
        self.phone_used(say.pane, &say.phone);
        let Some(p) = self.win.tabs.iter_mut().find_map(|t| t.pane_mut(say.pane)) else {
            return Err("no such pane".into());
        };
        p.session.write(&input::bracketed_paste(&say.text));
        p.view_offset = 0;
        p.remote_view.offset = 0;
        self.toast_phone(Some(say.pane), crate::remote::typed_toast(&say.device));
        if let Some(w) = &self.win.window {
            w.request_redraw();
        }
        say.step = Step::Enter(now + ENTER_AFTER);
        Ok(Some(now + ENTER_AFTER))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_begins_only_when_the_phone_waits_for_its_enter() {
        let now = Instant::now();
        let wait = crate::control::REPLY_TIMEOUT;
        assert!(!too_late(Step::Waits, wait), "one alone has the time");
        assert!(!too_late(Step::Waits, TAKES));
        // the draft away and the text pasted, Enter still finds the phone
        assert!(too_late(Step::Waits, STASH_WAIT + ENTER_AFTER));
        assert!(too_late(Step::Waits, Duration::ZERO));
        // one that began goes on: the box holds its text
        assert!(!too_late(Step::Stashing(now), Duration::ZERO));
    }

    /// Rows with `{dim}` and `[inverse]` text, as wide as the widest.
    fn rows(text: &str) -> Vec<Vec<Ink>> {
        let (mut dim, mut inverse) = (false, false);
        let mut out: Vec<Vec<Ink>> = Vec::new();
        for line in text.lines() {
            let mut row = Vec::new();
            for c in line.chars() {
                match c {
                    '{' | '}' => dim = c == '{',
                    '[' | ']' => inverse = c == '[',
                    c => row.push(Ink { c, dim, inverse }),
                }
            }
            out.push(row);
        }
        let w = out.iter().map(Vec::len).max().unwrap_or(0);
        for row in &mut out {
            row.resize(
                w,
                Ink {
                    c: ' ',
                    dim: false,
                    inverse: false,
                },
            );
        }
        out
    }

    /// Claude Code's screen with `inside` in its box (as recorded).
    fn claude(inside: &str) -> InBox {
        let rule = "─".repeat(40);
        let screen = format!(
            "❯ an earlier prompt\n\n⏺ Done.\n\n{rule}\n{inside}\n{rule}\n  ? for shortcuts"
        );
        read_box(Agent::ClaudeCode, &rows(&screen), 5)
    }

    #[test]
    fn claude_codes_box_is_read_and_a_hint_is_no_draft() {
        for empty in [
            "❯\u{a0}",
            "❯\u{a0}[ ]",
            "❯\u{a0}{Try \"fix lint errors\"}",
            "❯\u{a0}[T]{ry \"fix lint errors\"}",
        ] {
            assert_eq!(claude(empty), InBox::Empty, "{empty}");
        }
        for draft in [
            "❯\u{a0}a",
            "❯\u{a0}[a]",
            "❯\u{a0}fix this[ ]",
            "❯\u{a0}\n  second line",
            "❯\u{a0}/mod{el}",
        ] {
            assert_eq!(claude(draft), InBox::Draft, "{draft}");
        }
        for other in ["!\u{a0}ls", "  Do you want to go on?\n❯ 1. Yes", ""] {
            assert_eq!(claude(other), InBox::Unknown, "{other}");
        }
        // no box at all: a question, a full-screen list
        let q = rows("Do you want to go on?\n❯ 1. Yes\n  2. No");
        assert_eq!(read_box(Agent::ClaudeCode, &q, 1), InBox::Unknown);
    }

    #[test]
    fn another_agents_box_is_empty_only_when_it_shows_that() {
        let read = |s: &str, cursor| read_box(Agent::Codex, &rows(s), cursor);
        let past = "› an earlier prompt\n\n• Done.\n\n";
        let at = 4;
        assert_eq!(read(&format!("{past}› {{Ask Codex}}"), at), InBox::Empty);
        assert_eq!(read(&format!("{past}› "), at), InBox::Empty);
        assert_eq!(read(&format!("{past}› draft"), at), InBox::Draft);
        assert_eq!(read(&format!("{past}› \n  more"), at + 1), InBox::Draft);
        assert_eq!(read("│ > {Type your message} │", 0), InBox::Empty);
        assert_eq!(read("│ > text │", 0), InBox::Draft);
        assert_eq!(read("  Ask anything", 0), InBox::Unknown);
        assert_eq!(read("", 0), InBox::Unknown);
    }
}
