//! Which cells of a terminal row belong to a link, the same on the desktop and
//! the phone: web addresses in the text, whole when the terminal or the program
//! itself wrapped one onto the next rows. Plain text in, columns out; each side
//! gives its grid as [`Rows`] and draws the result its own way.

/// A terminal's rows, by a row number that counts down the document.
pub trait Rows {
    fn cols(&self) -> usize;
    /// One char per cell of the row (so string positions are columns); `None` off the grid.
    fn chars(&self, row: u64) -> Option<String>;
    /// Whether the row soft-wraps into the next one; `None` off the grid.
    fn wraps(&self, row: u64) -> Option<bool>;
}

/// Byte-scan for http(s) URLs in a line: (char col, char len, url).
pub fn urls_in(text: &str) -> Vec<(usize, usize, String)> {
    const STOP: &[char] = &[' ', '\t', '"', '\'', '<', '>', ')', ']', '}', '`'];
    let chars: Vec<char> = text.chars().collect();
    // ASCII only: lowercasing some letters (İ) makes two of one and moves every column after it
    let lower: String = text.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut search_from = 0usize; // char index
    let lower_chars: Vec<char> = lower.chars().collect();
    while search_from + 8 <= chars.len() {
        // find "http" at char level
        let rel = lower_chars[search_from..]
            .windows(4)
            .position(|w| w == ['h', 't', 't', 'p']);
        let Some(rel) = rel else { break };
        let start = search_from + rel;
        let rest: String = lower_chars[start..].iter().collect();
        let scheme_len = if rest.starts_with("https://") {
            8
        } else if rest.starts_with("http://") {
            7
        } else {
            search_from = start + 4;
            continue;
        };
        let mut end = start + scheme_len;
        while end < chars.len() && !STOP.contains(&chars[end]) {
            end += 1;
        }
        // trim trailing punctuation
        while end > start + scheme_len && matches!(chars[end - 1], '.' | ',' | ';' | ':') {
            end -= 1;
        }
        if end > start + scheme_len {
            let url: String = chars[start..end].iter().collect();
            out.push((start, end - start, url));
        }
        search_from = end.max(start + 4);
    }
    out
}

/// Detected URLs on absolute row `abs`, one soft-wrapped across rows
/// included: (col, len, url) of this row's share of each, with the whole
/// URL. Looks at most `WRAP_SPAN` rows each way.
pub fn urls_on_row(g: &impl Rows, abs: u64) -> Vec<(usize, usize, String)> {
    let cols = g.cols();
    let (text, first) = wrapped_line(g, abs);
    let start = (abs - first) as usize * cols;
    let soft: Vec<_> = urls_in(text.trim_end_matches(' '))
        .into_iter()
        .filter_map(|(col, len, url)| {
            let (s, e) = (col.max(start), (col + len).min(start + cols));
            (s < e).then(|| (s - start, e - s, url))
        })
        .collect();
    let Some(mut hard) = hard_wrapped_urls(g, abs) else {
        return soft;
    };
    // the row's other links stay; its share of a joined one replaces the cut piece
    for s in soft {
        if !hard.iter().any(|h| s.0 < h.0 + h.1 && h.0 < s.0 + s.1) {
            hard.push(s);
        }
    }
    hard.sort_by_key(|h| h.0);
    hard
}

/// Columns in from the right edge within which a row counts as filled to
/// it: a program that wraps its own lines breaks a word too long for one
/// there (Claude Code leaves a column or two).
const HARD_WRAP_SLACK: usize = 4;

/// What a program's own line wrap carried onto absolute row `abs` (it
/// writes the rest of a long word on the next row, indented, instead of
/// letting the terminal soft-wrap it: Claude Code does): (indent, token).
/// The row above reaches the right edge with no blank at its end and does
/// not soft-wrap; this one is indented, then a run of URL characters.
fn hard_wrap_rest(g: &impl Rows, abs: u64) -> Option<(usize, String)> {
    const STOP: &[char] = &[' ', '\t', '"', '\'', '<', '>', ')', ']', '}', '`'];
    if abs == 0 || g.wraps(abs - 1) != Some(false) {
        return None;
    }
    let above = g.chars(abs - 1)?;
    if above.trim_end_matches(' ').chars().count() + HARD_WRAP_SLACK < g.cols() {
        return None;
    }
    let here = g.chars(abs)?;
    let indent = here.chars().take_while(|c| *c == ' ').count();
    let token: String = here
        .chars()
        .skip(indent)
        .take_while(|c| !STOP.contains(c))
        .collect();
    (indent > 0 && !token.is_empty()).then_some((indent, token))
}

/// Where each row's part is in a [`hard_wrap_join`]ed line: (absolute row,
/// index in the joined text, column on the row, chars).
pub type JoinPart = (u64, usize, usize, usize);

/// The line around absolute row `abs` that the program wrapped itself
/// (`hard_wrap_rest`): its first row whole (trailing blanks dropped),
/// then the word each later row carries on. A carried word with more text
/// after it on its row ends the line there; when the next row goes on from
/// that row's end, that row starts a new line. `None` when no such wrap
/// touches the row. Looks at most 8 rows each way.
pub fn hard_wrap_join(g: &impl Rows, abs: u64) -> Option<(String, Vec<JoinPart>)> {
    const SPAN: u64 = 8;
    let mut first = abs;
    while abs - first < SPAN && hard_wrap_rest(g, first).is_some() {
        first -= 1;
    }
    let mut last = abs;
    while last - abs < SPAN && hard_wrap_rest(g, last + 1).is_some() {
        last += 1;
    }
    if first == last {
        return None;
    }
    let filled = |r: u64| -> Option<String> { Some(g.chars(r)?.trim_end_matches(' ').to_string()) };
    let head = |r: u64| -> Option<(String, Vec<JoinPart>)> {
        let text = filled(r)?;
        let n = text.chars().count();
        Some((text, vec![(r, 0, 0, n)]))
    };
    let (mut joined, mut parts) = head(first)?;
    for r in first + 1..=last {
        let (indent, token) = hard_wrap_rest(g, r)?;
        let &(prev, _, prev_col, prev_n) = parts.last()?;
        if prev_col + prev_n < filled(prev)?.chars().count() {
            if parts.iter().any(|p| p.0 == abs) {
                break;
            }
            (joined, parts) = head(prev)?;
        }
        let n = token.chars().count();
        parts.push((r, joined.chars().count(), indent, n));
        joined.push_str(&token);
    }
    (parts.len() > 1 && parts.iter().any(|p| p.0 == abs)).then_some((joined, parts))
}

/// URLs on absolute row `abs` when it is part of a line the program wrapped
/// itself ([`hard_wrap_join`]): the URL whole, from its first row on, and
/// this row's share of it (col, len, url). `None` when no such wrap touches
/// the row.
fn hard_wrapped_urls(g: &impl Rows, abs: u64) -> Option<Vec<(usize, usize, String)>> {
    let (joined, parts) = hard_wrap_join(g, abs)?;
    let &(_, at, col, n) = parts.iter().find(|p| p.0 == abs)?;
    Some(
        urls_in(&joined)
            .into_iter()
            .filter_map(|(s, len, url)| {
                let (a, b) = (s.max(at), (s + len).min(at + n));
                (a < b).then(|| (col + a - at, b - a, url))
            })
            .collect(),
    )
}

/// The soft-wrapped line around absolute row `abs`, one char per cell (so
/// char `i` is row `first + i / cols`, column `i % cols`), and its first
/// row. Looks at most `WRAP_SPAN` rows each way.
pub fn wrapped_line(g: &impl Rows, abs: u64) -> (String, u64) {
    const WRAP_SPAN: u64 = 8;
    let cols = g.cols();
    let mut first = abs;
    while first > 0 && abs - first < WRAP_SPAN && g.wraps(first - 1) == Some(true) {
        first -= 1;
    }
    let mut last = abs;
    while last - abs < WRAP_SPAN && g.wraps(last) == Some(true) {
        last += 1;
    }
    let mut text = String::new();
    for r in first..=last {
        match g.chars(r) {
            Some(t) => text.push_str(&t),
            None if r < abs => text.extend(std::iter::repeat_n(' ', cols)),
            None => break,
        }
    }
    (text, first)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Text(&'static [&'static str], usize);
    impl Rows for Text {
        fn cols(&self) -> usize {
            self.1
        }
        fn chars(&self, row: u64) -> Option<String> {
            let width = self.1;
            self.0.get(row as usize).map(|r| format!("{r:<width$}"))
        }
        fn wraps(&self, row: u64) -> Option<bool> {
            self.0.get(row as usize).map(|_| false)
        }
    }

    #[test]
    fn a_letter_that_lowercases_to_two_keeps_the_columns() {
        let url = "https://a.b/c".to_string();
        assert_eq!(urls_in("İİ https://a.b/c"), vec![(3, 13, url)]);
    }

    #[test]
    fn one_character_carried_to_the_next_row_belongs_to_the_link() {
        // Claude Code on a phone: the last digit of the address alone on its row
        let g = Text(&["● https://x.com/p/3654", "  7", "* Cooked for 2s"], 22);
        let url = "https://x.com/p/36547".to_string();
        assert_eq!(urls_on_row(&g, 0), vec![(2, 20, url.clone())]);
        assert_eq!(urls_on_row(&g, 1), vec![(2, 1, url)]);
        assert_eq!(urls_on_row(&g, 2), vec![]);
    }
}
