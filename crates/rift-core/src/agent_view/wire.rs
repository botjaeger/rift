//! The parts of a hook message put together. An OSC string holds 4 KiB, a
//! hook event more, so the hook cuts it: `<id>;<n>/<m>;<part>`, `n` from 1.
//! Hooks run at the same time: the parts of different events may mix, those
//! of one event come in order.

/// Largest event, all its parts together.
pub const MAX_EVENT: usize = 64 << 10;
/// Events that wait for parts at the same time; one more drops the oldest.
pub const MAX_OPEN: usize = 8;
const MAX_ID: usize = 64;
const MAX_PARTS: usize = 256;

#[derive(Debug)]
struct Open {
    id: String,
    parts: usize,
    next: usize,
    text: String,
}

/// Collects parts until an event is whole.
#[derive(Debug, Default)]
pub struct Assembler {
    /// Oldest first.
    open: Vec<Open>,
}

impl Assembler {
    /// One message body. Returns the event's JSON when this was its last
    /// part. A part that is missing, repeated or out of order drops its own
    /// event and no other; a first part that comes again starts its event
    /// over (a replay of the pane's output).
    pub fn push(&mut self, body: &str) -> Option<String> {
        let mut fields = body.splitn(3, ';');
        let (id, count, part) = (fields.next()?, fields.next()?, fields.next()?);
        let (n, m) = count.split_once('/')?;
        let (n, m) = (number(n)?, number(m)?);
        if id.is_empty() || id.len() > MAX_ID || n == 0 || n > m || m > MAX_PARTS {
            return None;
        }
        if n == 1 {
            self.open.retain(|o| o.id != id);
        }
        let at = match self.open.iter().position(|o| o.id == id) {
            Some(at) => at,
            None if n == 1 => {
                if self.open.len() == MAX_OPEN {
                    self.open.remove(0);
                }
                self.open.push(Open {
                    id: id.to_string(),
                    parts: m,
                    next: 1,
                    text: String::new(),
                });
                self.open.len() - 1
            }
            None => return None,
        };
        let event = &mut self.open[at];
        if event.next != n || event.parts != m || event.text.len() + part.len() > MAX_EVENT {
            self.open.remove(at);
            return None;
        }
        event.text.push_str(part);
        event.next += 1;
        (n == m).then(|| self.open.remove(at).text)
    }
}

/// Digits only (`parse` would also take a sign).
fn number(s: &str) -> Option<usize> {
    (s.len() <= 4 && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_of_two_events_may_mix() {
        let mut a = Assembler::default();
        assert_eq!(
            a.push("x-1;1/1;{\"a\":\";\"}").as_deref(),
            Some("{\"a\":\";\"}")
        );
        assert_eq!(a.push("a;1/2;one "), None);
        assert_eq!(a.push("b;1/2;three "), None);
        assert_eq!(a.push("a;2/2;two").as_deref(), Some("one two"));
        assert_eq!(a.push("b;2/2;four").as_deref(), Some("three four"));
        assert!(a.open.is_empty());
    }

    #[test]
    fn a_missing_or_repeated_part_drops_that_event_only() {
        let mut a = Assembler::default();
        for body in ["gap;1/3;x", "twice;1/3;x", "twice;2/3;y", "good;1/2;x"] {
            assert_eq!(a.push(body), None);
        }
        // part 2 is lost; part 2 comes again
        assert_eq!(a.push("gap;3/3;z"), None);
        assert_eq!(a.push("twice;2/3;y"), None);
        assert_eq!(a.push("twice;3/3;z"), None);
        assert_eq!(a.push("good;2/2;y").as_deref(), Some("xy"));
        // the number of parts may not change
        assert_eq!(a.push("c;1/2;x"), None);
        assert_eq!(a.push("c;2/3;y"), None);
        assert_eq!(a.push("c;2/2;y"), None);
        // the first part again: the event starts over
        assert_eq!(a.push("again;1/2;x"), None);
        assert_eq!(a.push("again;1/2;x"), None);
        assert_eq!(a.push("again;2/2;y").as_deref(), Some("xy"));
        // no first part: nothing opens
        assert_eq!(a.push("late;2/2;y"), None);
        assert!(a.open.is_empty());
    }

    #[test]
    fn bounds() {
        let mut a = Assembler::default();
        let part = "x".repeat(MAX_EVENT / 2);
        assert_eq!(a.push(&format!("big;1/3;{part}")), None);
        assert_eq!(a.push(&format!("big;2/3;{part}")), None);
        assert_eq!(a.push("big;3/3;x"), None);
        assert!(a.open.is_empty());
        for i in 0..MAX_OPEN + 1 {
            assert_eq!(a.push(&format!("e{i};1/2;x")), None);
        }
        assert_eq!(a.open.len(), MAX_OPEN);
        // the oldest went, the others still end
        assert_eq!(a.push("e0;2/2;y"), None);
        assert_eq!(a.push("e1;2/2;y").as_deref(), Some("xy"));
        for bad in [
            "",
            "x",
            "x;1/1",
            "x;1;y",
            ";1/1;y",
            "x;0/1;y",
            "x;2/1;y",
            "x;+1/1;y",
            "x;1/99999;y",
            "x;1/257;y",
        ] {
            assert_eq!(a.push(bad), None, "{bad}");
        }
        assert_eq!(a.push(&format!("{};1/1;y", "i".repeat(MAX_ID + 1))), None);
    }
}
