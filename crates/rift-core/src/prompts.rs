//! What a running command waits for, read from the pane (a paired phone's
//! "Needs you", docs/remote-protocol.md `waiting`): a password the terminal
//! reads without echo, or a coding agent's menu (Claude Code, Codex: a
//! question, then entries under a `❯` / `›` selector, numbered or not).
//! Pure: the window hands in the screen's rows and the terminal's state.

/// Most choices kept, characters kept per choice, per prompt and per
/// context line, and context lines kept: the wire's `MAX_WAITING_*`
/// (rift-remote, which cannot depend on this crate; a rift-terminal test
/// keeps both equal).
pub const MAX_CHOICES: usize = 9;
pub const MAX_CHOICE_CHARS: usize = 200;
pub const MAX_PROMPT_CHARS: usize = 300;
pub const MAX_CONTEXT_LINES: usize = 12;

/// The selector a menu draws in front of its current entry.
const SELECTORS: [char; 5] = ['❯', '›', '▶', '➤', '>'];
/// Frame characters drawn around a menu or between its parts.
const FRAME: &[char] = &[
    '│', '┃', '║', '▌', '▐', '╭', '╮', '╰', '╯', '─', '━', '═', '╌', '┄', '┈', '┊', '┆', '╎', '|',
    '▔', '▁',
];

/// A menu waiting for the user to pick an entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choices {
    /// The question above the menu.
    pub prompt: String,
    /// The entries, without their numbers.
    pub choices: Vec<String>,
    /// The entry under the selector (0-based).
    pub selected: usize,
    /// Entries are numbered `1.` … : typing the digit picks one.
    /// Otherwise the selector moves with the arrow keys and Enter picks.
    pub numbered: bool,
    /// Screen lines above the question (what is being asked about).
    pub context: Vec<String>,
}

/// What a pane waits for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Waiting {
    /// A line read without echo (a password, a passphrase).
    Password {
        prompt: String,
    },
    Choice(Choices),
}

/// `s` cut to `max` characters.
fn cut(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

/// A row without its frame (box borders at either end) and trailing blanks;
/// a separator row stays as it is.
fn unframed(row: &str) -> &str {
    if is_rule(row) {
        return row.trim_end();
    }
    row.trim_end()
        .trim_end_matches(|c: char| FRAME.contains(&c) || c.is_whitespace())
        .trim_start_matches(|c: char| FRAME.contains(&c))
}

/// A solid separator (`───`) between parts of an agent's screen; dashed
/// ones (`╌╌╌`) frame a diff inside a part.
fn is_solid_rule(row: &str) -> bool {
    is_rule(row) && row.contains(['─', '━', '═', '▔', '▁'])
}

/// A row that is only frame (a separator line) or blank.
fn is_rule(row: &str) -> bool {
    row.chars().all(|c| FRAME.contains(&c) || c.is_whitespace())
}

/// The leading spaces of a row (its indent, in characters).
fn indent(row: &str) -> usize {
    row.chars().take_while(|c| *c == ' ').count()
}

/// `N. text` (after the indent): the number and the text.
fn numbered(text: &str) -> Option<(usize, &str)> {
    let digits: String = text.chars().take_while(char::is_ascii_digit).collect();
    let rest = text[digits.len()..].strip_prefix(". ")?;
    let n = digits.parse().ok()?;
    Some((n, rest.trim_start()))
}

/// A row with a link: its `?` starts a query, it asks nothing.
fn has_link(row: &str) -> bool {
    row.contains("://")
}

/// A row inside a drawn input box (`│ ⌕ Search… │`): for typing into, it says nothing.
fn is_field(row: &str) -> bool {
    row.trim_start().starts_with(['│', '┃', '|'])
}

/// A row that asks: a `?` ending a word, outside a link.
fn asks(row: &str) -> bool {
    !has_link(row)
        && row.char_indices().any(|(i, c)| {
            c == '?'
                && row[i + 1..]
                    .chars()
                    .next()
                    .is_none_or(|n| !n.is_alphanumeric())
        })
}

/// A hint row under a menu ("Enter to confirm · Esc to cancel").
fn is_hint(row: &str) -> bool {
    let t = row.to_lowercase();
    [
        "enter to",
        "esc to",
        "to cancel",
        "to confirm",
        "to select",
        "tab to",
    ]
    .iter()
    .any(|h| t.contains(h))
}

/// The terminal cells `s` takes: two for a wide character (CJK, fullwidth
/// forms, most emoji), none for a combining mark. A screen row drops a wide
/// character's spacer cell, so its characters undercount how far it reaches.
fn cells(s: &str) -> usize {
    s.chars()
        .map(|c| match c as u32 {
            0x0300..=0x036F | 0x200B..=0x200F | 0x20D0..=0x20FF | 0xFE00..=0xFE0F => 0,
            0x1100..=0x115F
            | 0x2E80..=0x303E
            | 0x3041..=0x33FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xA000..=0xA4CF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE30..=0xFE4F
            | 0xFF00..=0xFF60
            | 0xFFE0..=0xFFE6
            | 0x1F300..=0x1F64F
            | 0x1F900..=0x1F9FF
            | 0x20000..=0x3FFFD => 2,
            _ => 1,
        })
        .sum()
}

/// A side panel's border is at least this many rows long, and this far right.
const PANEL_ROWS: usize = 8;
const PANEL_CELL: usize = 20;

/// The screen without a panel at its right side (Claude Code draws those of
/// its plugins there): the rows it covers end at its border, a line from the
/// top of the screen down. `None`: there is no panel.
pub fn without_side_panel(rows: &[String]) -> Option<Vec<String>> {
    // where a border is in a row: its cell, and its byte
    let borders = |row: &str| -> Vec<(usize, usize)> {
        let mut at = 0;
        let mut out = Vec::new();
        for (byte, c) in row.char_indices() {
            if at >= PANEL_CELL && matches!(c, '│' | '┃') {
                out.push((at, byte));
            }
            at += cells(c.encode_utf8(&mut [0; 4]));
        }
        out
    };
    let top = rows.iter().take(3).position(|r| !borders(r).is_empty())?;
    let lines: Vec<Vec<(usize, usize)>> = rows[top..].iter().map(|r| borders(r)).collect();
    let (cell, tall) = lines[0].iter().find_map(|&(cell, _)| {
        let has = |l: &&Vec<(usize, usize)>| l.iter().any(|b| b.0 == cell);
        let tall = lines.iter().take_while(has).count();
        (tall >= PANEL_ROWS).then_some((cell, tall))
    })?;
    let mut out = rows.to_vec();
    for (row, line) in out[top..top + tall].iter_mut().zip(&lines) {
        if let Some(&(_, byte)) = line.iter().find(|b| b.0 == cell) {
            row.truncate(byte);
        }
    }
    Some(out)
}

/// A menu entry row: `(selected, text column, text)`; the selector, when
/// there, must be followed by a space and text.
fn entry(row: &str) -> Option<(bool, usize, &str)> {
    if is_rule(row) {
        return None;
    }
    let lead = indent(row);
    let rest = &row[lead..];
    let mut chars = rest.chars();
    let first = chars.next()?;
    if SELECTORS.contains(&first) {
        let after = &rest[first.len_utf8()..];
        let text = after.trim_start();
        // a bare selector is an empty input line, not a menu entry
        if text.is_empty() || !after.starts_with(' ') {
            return None;
        }
        let col = lead + 1 + (after.chars().count() - text.chars().count());
        return Some((true, col, text));
    }
    (!rest.is_empty()).then_some((false, lead, rest))
}

/// A coding agent's menu on the screen's last rows: a block of entries, one
/// under the selector, either numbered 1 … n (the digit picks) or, without
/// numbers, followed by a hint row such as "Enter to confirm".
pub fn parse_choices(rows: &[String]) -> Option<Choices> {
    let cut = without_side_panel(rows);
    let rows = cut.as_deref().unwrap_or(rows);
    // the pane's width: a row the terminal wrapped reaches it (its trailing
    // blanks kept), measured before `unframed` trims them
    let width = rows.iter().map(|r| cells(r)).max().unwrap_or(0);
    let rows: Vec<&str> = rows.iter().map(|r| unframed(r)).collect();
    // the blank rows under the last text are not part of the screen's
    // content (a tall window); then the last 40 rows are enough for any
    // menu and its question
    let end = rows
        .iter()
        .rposition(|r| !r.trim().is_empty())
        .map_or(0, |i| i + 1);
    let rows = &rows[end.saturating_sub(40)..end];
    // the selector row lowest on screen that has a menu around it
    for (sel, row) in rows.iter().enumerate().rev() {
        let Some((true, col, _)) = entry(row) else {
            continue;
        };
        if let Some(c) = menu_at(rows, sel, col, width) {
            return Some(c);
        }
    }
    None
}

/// The menu whose selected entry is row `sel` with its text at `col`.
fn menu_at(rows: &[&str], sel: usize, col: usize, width: usize) -> Option<Choices> {
    // entries: rows above and below whose text starts at the same column,
    // numbered when the selected one is
    let numbers = entry(rows[sel]).is_some_and(|(_, _, t)| numbered(t).is_some());
    let starts =
        |r: &str| entry(r).is_some_and(|(_, c, t)| c == col && (!numbers || numbered(t).is_some()));
    // the widest row: a row that was wrapped reaches about this far (the
    // pane's `width` when the terminal kept a wrapped row's trailing blanks)
    let widest = width.max(rows.iter().map(|r| cells(r)).max().unwrap_or(0));
    // a row of the entry above that wrapped (a pane sized to a phone):
    // indented deeper (the agent wrapped it under the entry's text), or,
    // when the row above ran out of room for this row's first word, any
    // other text row: at the entry's own column (wrapped under its number)
    // or back at the first column (the terminal wrapped it); never a hint
    let continues = |above: &str, r: &str| {
        let Some((false, c, text)) = entry(r) else {
            return false;
        };
        if c > col {
            return true;
        }
        let word = text.split_whitespace().next().map_or(0, cells);
        !starts(r) && !is_hint(r) && cells(above) + 1 + word > widest.max(39)
    };
    // upward, wrapped rows count only below an entry row
    let mut first = sel;
    let mut up = sel;
    while up > 0 && (starts(rows[up - 1]) || (up > 1 && continues(rows[up - 2], rows[up - 1]))) {
        up -= 1;
        if starts(rows[up]) {
            first = up;
        }
    }
    let mut last = sel;
    while last + 1 < rows.len() && (starts(rows[last + 1]) || continues(rows[last], rows[last + 1]))
    {
        last += 1;
    }
    // join wrapped rows onto their entry
    let mut items: Vec<(bool, String)> = Vec::new();
    for (i, row) in rows[first..=last].iter().enumerate() {
        let (selected, c, text) = entry(row)?;
        if starts(row) {
            items.push((selected, text.trim_end().to_string()));
        } else if let Some(prev) = items.last_mut() {
            // the terminal wraps inside a word: a row that ran to the edge
            // goes on without a space when the next starts at the first column
            let above = rows[first + i - 1];
            if c < col && indent(row) == 0 && cells(above) == widest {
                prev.1.push_str(text.trim_end());
            } else {
                prev.1.push(' ');
                prev.1.push_str(text.trim());
            }
        }
    }
    if !(2..=MAX_CHOICES).contains(&items.len()) {
        return None;
    }
    let selected = items.iter().position(|(s, _)| *s)?;
    let parsed: Vec<Option<(usize, &str)>> = items.iter().map(|(_, t)| numbered(t)).collect();
    let is_numbered = parsed
        .iter()
        .enumerate()
        .all(|(i, p)| p.is_some_and(|(n, _)| n == i + 1));
    // after the menu: only a hint row or two, then nothing (or the frame)
    let below: Vec<&str> = rows[last + 1..]
        .iter()
        .copied()
        .filter(|r| !is_rule(r))
        .collect();
    let hinted = below.iter().take(2).any(|r| is_hint(r));
    if below.len() > 4 || (!is_numbered && !hinted) {
        return None;
    }
    let choices: Vec<String> = items
        .iter()
        .zip(&parsed)
        .map(|((_, t), p)| {
            let text = if is_numbered {
                p.map_or(t.as_str(), |(_, t)| t)
            } else {
                t
            };
            cut(text, MAX_CHOICE_CHARS)
        })
        .collect();
    // the question: the nearest row above that asks, within a few rows, else
    // the nearest row that is no link or label ("Release notes:"), else the
    // nearest text row
    let above: Vec<(usize, &str)> = rows[..first]
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, r)| !is_rule(r))
        .take(8)
        .map(|(i, r)| (i, *r))
        .collect();
    // a row that asks above a solid rule belongs to what came before the menu's own box
    let boxed = rows[..first].iter().rposition(|r| is_solid_rule(r));
    let (q_at, question) = above
        .iter()
        .find(|(i, r)| asks(r) && boxed.is_none_or(|b| *i > b))
        .or_else(|| {
            above.iter().find(|(_, r)| {
                !has_link(r) && !is_field(r) && !r.trim_end().ends_with(':') && !r.trim().is_empty()
            })
        })
        .or(above.first())
        .copied()?;
    // a question wrapped over several rows (a pane sized to a phone): the
    // rows around it at its indent, up to where a sentence ends
    // a row was wrapped when the next one's first word would not fit after it:
    // no pane is under 40 columns
    let runs_on = |r: &str, next: &str| {
        let word = next.split_whitespace().next().map_or(0, cells);
        indent(r) + cells(r.trim()) + 1 + word >= 40
            && !r.trim_end().ends_with(['.', '?', '!', ':'])
    };
    let same_text = |r: &str| !is_rule(r) && !has_link(r) && indent(r) == indent(question);
    let mut q_top = q_at;
    while q_top > 0 && same_text(rows[q_top - 1]) && runs_on(rows[q_top - 1], rows[q_top]) {
        q_top -= 1;
    }
    let mut q_end = q_at;
    while q_end + 1 < first && same_text(rows[q_end + 1]) && runs_on(rows[q_end], rows[q_end + 1]) {
        q_end += 1;
    }
    let whole = rows[q_top..=q_end]
        .iter()
        .map(|r| r.trim())
        .collect::<Vec<_>>()
        .join(" ");
    // context: the rows between the last rule above the question and it
    let top = rows[..q_top]
        .iter()
        .rposition(|r| is_solid_rule(r))
        .map_or(0, |i| i + 1);
    // and the rows between it and the menu (a link under the question)
    let context: Vec<String> = rows[top..q_top]
        .iter()
        .chain(&rows[q_end + 1..first])
        .filter(|r| !is_rule(r))
        .map(|r| cut(r.trim_end(), MAX_CHOICE_CHARS))
        .collect();
    let skip = context.len().saturating_sub(MAX_CONTEXT_LINES);
    Some(Choices {
        prompt: cut(&whole, MAX_PROMPT_CHARS),
        choices,
        selected,
        numbered: is_numbered,
        context: context.into_iter().skip(skip).collect(),
    })
}

/// What a pane's running command waits for: a password when the terminal
/// reads without echo in line mode (`input_hidden`) or the cursor line reads
/// like a password prompt, else a menu on `agent_rows` — the screen of a
/// coding agent; the caller passes none for any other program, whose
/// menu-shaped output a phone must not answer.
pub fn waiting(input_hidden: bool, cursor_line: &str, agent_rows: &[String]) -> Option<Waiting> {
    let line = cursor_line.trim();
    if input_hidden || crate::notifications::looks_like_password_prompt(cursor_line) {
        let prompt = if line.is_empty() { "Password:" } else { line };
        return Some(Waiting::Password {
            prompt: cut(prompt, MAX_PROMPT_CHARS),
        });
    }
    parse_choices(agent_rows).map(Waiting::Choice)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    #[test]
    fn an_entry_the_terminal_wrapped_at_a_space_keeps_the_space() {
        // a 56-column pane where no row reaches the edge but the wrapped one, whose last
        // cell is the space before "~/code/api" (kept: screen_rows keeps a wrapped row's blanks)
        let screen = rows(
            " Do you want to proceed?\n ❯ 1. Yes\n   2. Yes, and don't ask again for git push commands in \n~/code/api\n   3. No\n Esc to cancel",
        );
        assert_eq!(screen[2].chars().count(), 56);
        let c = parse_choices(&screen).expect("a menu");
        assert_eq!(
            c.choices[1],
            "Yes, and don't ask again for git push commands in ~/code/api"
        );
        // a wrap inside a word still joins without one
        let screen = rows(
            " Do you want to proceed?\n ❯ 1. Yes\n   2. Yes, and don't ask again for git push commands in ~/co\nde/api\n   3. No\n Esc to cancel",
        );
        assert_eq!(
            parse_choices(&screen).unwrap().choices[1],
            "Yes, and don't ask again for git push commands in ~/code/api"
        );
    }

    #[test]
    fn a_question_above_the_menus_box_is_not_its_question() {
        let rows: Vec<String> = [
            "Want me to treat that file as plain text?",
            "────────────────────────────────",
            "  Permissions  Allow  Ask  Deny",
            "  Search rules",
            " ❯ 1. Add a new rule",
            "   2. Bash(aws:*)",
            "  Enter to select · Esc to cancel",
        ]
        .map(String::from)
        .to_vec();
        let c = parse_choices(&rows).unwrap();
        assert_eq!(c.prompt, "Search rules");
    }

    #[test]
    fn claude_codes_edit_permission_captured_from_a_real_screen() {
        let screen = rows(include_str!("../testdata/prompts/claude-edit.txt"));
        let c = parse_choices(&screen).expect("a menu");
        assert_eq!(c.prompt, "Do you want to make this edit to app.txt?");
        assert_eq!(
            c.choices,
            [
                "Yes",
                "Yes, and switch to accept edits (auto-approve file edits and common file commands) for this session (shift+tab)",
                "No"
            ]
        );
        assert_eq!((c.selected, c.numbered), (0, true));
        assert_eq!(c.context.first().map(String::as_str), Some(" Edit file"));
        assert!(c.context.iter().any(|l| l.contains("1 +ONE")));
        assert!(c.context.iter().all(|l| !l.contains('╌')));
    }

    #[test]
    fn a_panel_beside_the_menu_is_not_part_of_it() {
        // Claude Code 2.1.358 with the panel of a plugin
        let left = [
            "",
            "● 完了 Done.",
            "",
            "❯ Use the AskUserQuestion tool to ask me",
            "",
            "────────────────────────────────────────",
            "  Ask · Drink",
            "",
            "  Tea or coffee?",
            "  ❯ 1. Tea",
            "       Tea.",
            "    2. Coffee",
            "       Coffee.",
            "    3. Type something else",
            "",
            "  ↑/↓ to navigate · enter to select · esc to cancel",
        ];
        let beside: Vec<String> = left
            .iter()
            .enumerate()
            .map(|(n, l)| {
                let pad = 60 - cells(l);
                format!(
                    "{l}{}││ ✓ {n} allowed   May it be read?  │",
                    " ".repeat(pad)
                )
            })
            .collect();
        let want = parse_choices(&left.map(String::from)).unwrap();
        assert_eq!(
            want.choices,
            ["Tea Tea.", "Coffee Coffee.", "Type something else"]
        );
        assert_eq!(parse_choices(&beside), Some(want.clone()));
        // it ends above the menu, or is no panel at all
        let mut short = beside[..5].to_vec();
        short.extend(left[5..].iter().map(|l| l.to_string()));
        assert_eq!(parse_choices(&short), Some(want));
        assert_eq!(without_side_panel(&short), None);
        assert_eq!(without_side_panel(&left.map(String::from)), None);
    }

    #[test]
    fn claude_codes_folder_trust_menu_has_no_numbers() {
        let screen = rows(include_str!("../testdata/prompts/claude-trust.txt"));
        let c = parse_choices(&screen).expect("a menu");
        assert_eq!(c.choices, ["No, exit", "Yes, I trust this folder"]);
        assert_eq!((c.selected, c.numbered), (0, false));
        assert!(
            c.prompt
                .contains("Is this a project you created or one you trust?"),
            "{}",
            c.prompt
        );
    }

    #[test]
    fn a_search_box_above_the_menu_is_not_its_question() {
        // Claude Code's /permissions at a phone's width
        let rows: Vec<String> = [
            "  Permissions  Recently blocked  Allow  Ask  Deny",
            "",
            "  Claude Code won't ask before using allowed tools.",
            "  ╭──────────────────────╮",
            "  │ ⌕ Search…            │",
            "  ╰──────────────────────╯",
            "",
            " ❯ 1.  Add a new rule…",
            "   2.  Bash(aws:*)",
            "",
            " Enter to select · Esc to cancel",
        ]
        .map(String::from)
        .to_vec();
        let c = parse_choices(&rows).unwrap();
        assert_eq!(
            c.prompt,
            "Claude Code won't ask before using allowed tools."
        );
        // wrapped at 47 columns under a heavy rule: the sentence whole, nothing from above the rule
        let rows: Vec<String> = [
            " Claude Code v2",
            "▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔",
            "   Claude Code won't ask before using",
            "   allowed tools.",
            "   ╭──────────────╮",
            "   │ ⌕ Search…    │",
            "   ╰──────────────╯",
            " ❯ 1.  Add a new rule…",
            "   2.  Bash(aws:*)",
            " Esc to cancel",
        ]
        .map(String::from)
        .to_vec();
        let c = parse_choices(&rows).unwrap();
        assert_eq!(
            c.prompt,
            "Claude Code won't ask before using allowed tools."
        );
        assert!(
            c.context.iter().all(|l| !l.contains("v2")),
            "{:?}",
            c.context
        );
    }

    #[test]
    fn a_question_wrapped_at_a_phones_width_is_whole() {
        let screen = rows(
            " Accessing workspace:\n\n /private/tmp/x\n\n Quick safety check: Is this a project you created or one\n you trust? (Like your own code, a well-known open source\n project, or work from your team). If not, take a moment to\n review what's in this folder first.\n\n Security guide\n\n ❯ No, exit\n   Yes, I trust this folder\n\n Enter to confirm · Esc to cancel",
        );
        let c = parse_choices(&screen).expect("a menu");
        assert!(
            c.prompt
                .starts_with("Quick safety check: Is this a project you created or one you trust?"),
            "{}",
            c.prompt
        );
        assert!(c.prompt.ends_with("in this folder first."), "{}", c.prompt);
        assert!(c.context.iter().all(|l| !l.contains("you trust")));
    }

    #[test]
    fn codex_style_menus_and_wrapped_entries() {
        let screen = rows(
            "  Would you like to run the following command?\n\n  $ rm -rf target\n\n\
             › 1. Yes, proceed\n  2. Yes, and don't ask again for this command\n  \
             3. No, and tell Codex what to do differently (esc)\n\n  Press enter to confirm or esc to cancel",
        );
        let c = parse_choices(&screen).unwrap();
        assert_eq!(c.prompt, "Would you like to run the following command?");
        assert_eq!(c.choices.len(), 3);
        assert_eq!(
            c.choices[2],
            "No, and tell Codex what to do differently (esc)"
        );
        // a long entry wrapped onto a deeper-indented row is one choice
        let wrapped = rows(
            " Proceed?\n ❯ 1. Yes\n   2. Yes, and switch to accept edits for\n      this session\n   3. No\n Esc to cancel",
        );
        let c = parse_choices(&wrapped).unwrap();
        assert_eq!(
            c.choices,
            [
                "Yes",
                "Yes, and switch to accept edits for this session",
                "No"
            ]
        );
    }

    #[test]
    fn a_link_under_the_headline_is_not_the_question() {
        let screen = rows(
            "  Update available 0.1 -> 0.2\n  Release notes:\n  https://example.com/releases?tab=latest\n\n\
             › 1. Update now\n  2. Skip\n\n  enter continue",
        );
        let c = parse_choices(&screen).unwrap();
        assert_eq!(c.prompt, "Update available 0.1 -> 0.2");
        assert!(c.context.iter().any(|l| l.contains("https://example.com")));
        // a real question above a link still wins, and a `?` inside a word asks nothing
        let asked = rows(
            "  Open this page?\n  https://example.com/?a=1\n\n› 1. Yes\n  2. No\n\n Esc to cancel",
        );
        assert_eq!(parse_choices(&asked).unwrap().prompt, "Open this page?");
        assert!(!asks("https://example.com/?a=1"));
        assert!(!asks("where?now"));
        assert!(asks("Proceed? (y/n)"));
    }

    #[test]
    fn idle_prompts_transcripts_and_plain_lists_are_not_menus() {
        // Claude Code idle: a bare selector in its input box
        assert_eq!(
            parse_choices(&rows("⏺ Done.\n───\n❯ \n───\n  ⏵⏵ auto mode on")),
            None
        );
        // a past user turn followed by output at the same column
        assert_eq!(
            parse_choices(&rows(
                "❯ Run this exact shell command: rm hello.txt\n  Ran 1 shell command\n⏺ Done.\n✻ Cooked\n───\n❯ \n───\n status\n mode"
            )),
            None
        );
        // a numbered list in output without a selector
        assert_eq!(
            parse_choices(&rows("Steps:\n  1. build\n  2. test\n$ ")),
            None
        );
        // a shell prompt with `>` continuation
        assert_eq!(parse_choices(&rows("$ echo 'a\n> b\n> c")), None);
        // one entry is not a menu
        assert_eq!(
            parse_choices(&rows("Really?\n❯ 1. Yes\nEsc to cancel")),
            None
        );
    }

    #[test]
    fn menus_under_a_tall_windows_blank_rows_are_found() {
        for (file, prompt) in [
            (
                include_str!("../testdata/prompts/claude-edit.txt"),
                "Do you want to make this edit to app.txt?",
            ),
            (
                include_str!("../testdata/prompts/claude-trust.txt"),
                "Is this a project you created or one you trust?",
            ),
        ] {
            for height in [60, 80] {
                let mut screen = rows(file);
                screen.resize(height, String::new());
                let c = parse_choices(&screen)
                    .unwrap_or_else(|| panic!("a menu on {height} rows: {prompt}"));
                assert!(c.prompt.contains(prompt), "{}", c.prompt);
            }
        }
    }

    #[test]
    fn the_selector_below_a_wrapped_entry_keeps_every_entry() {
        let screen = rows(
            " Proceed?\n   1. Yes, and switch to accept edits for\n      this session\n ❯ 2. No\n   3. Cancel\n Esc to cancel",
        );
        let c = parse_choices(&screen).expect("a menu");
        assert_eq!(
            c.choices,
            [
                "Yes, and switch to accept edits for this session",
                "No",
                "Cancel"
            ]
        );
        assert_eq!((c.selected, c.numbered), (1, true));
        assert_eq!(c.prompt, "Proceed?");
        // a deeper row above the first entry is not part of the menu
        let screen = rows(" Proceed?\n      stray\n ❯ 1. Yes\n   2. No\n Esc to cancel");
        let c = parse_choices(&screen).expect("a menu");
        assert_eq!(c.choices, ["Yes", "No"]);
    }

    /// `text` broken at spaces into rows of at most `width` characters.
    fn word_wrap(text: &str, width: usize) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for w in text.split(' ') {
            match out.last_mut() {
                Some(l) if l.chars().count() + 1 + w.chars().count() <= width => {
                    l.push(' ');
                    l.push_str(w);
                }
                _ => out.push(w.to_string()),
            }
        }
        out
    }

    /// How a long entry wraps on a narrow pane.
    #[derive(Clone, Copy, Debug)]
    enum Wrap {
        /// the agent wraps it under the entry's text (after `2. `)
        UnderText,
        /// the agent wraps it under the entry's number
        UnderNumber,
        /// the agent prints it whole and the terminal wraps it at the edge
        Terminal,
    }

    /// Claude Code's Bash approval as a `cols`-wide pane shows it.
    fn claude_bash_approval(cols: usize, wrap: Wrap) -> Vec<String> {
        let options = [
            "Yes",
            "Yes, and don't ask again for git push commands in ~/code/api",
            "No, and tell Claude what to do differently (esc)",
        ];
        let mut screen = vec![
            " Claude Code".to_string(),
            String::new(),
            "⏺ I'll push the branch.".to_string(),
            String::new(),
            "─".repeat(cols),
            " Bash command".to_string(),
            String::new(),
            "   git push origin main".to_string(),
            "   Push the branch to origin".to_string(),
            String::new(),
            " Do you want to proceed?".to_string(),
        ];
        for (i, o) in options.iter().enumerate() {
            let head = format!(" {} {}. ", if i == 0 { '❯' } else { ' ' }, i + 1);
            let lead = head.chars().count();
            match wrap {
                Wrap::Terminal => {
                    let line: Vec<char> = format!("{head}{o}").chars().collect();
                    screen.extend(line.chunks(cols).map(|c| c.iter().collect::<String>()));
                }
                Wrap::UnderText | Wrap::UnderNumber => {
                    let under = if matches!(wrap, Wrap::UnderText) {
                        lead
                    } else {
                        lead - 3
                    };
                    let mut rows = word_wrap(o, cols - lead).into_iter();
                    screen.push(format!("{head}{}", rows.next().unwrap()));
                    let rest: Vec<String> = rows.collect();
                    for r in word_wrap(&rest.join(" "), cols - under)
                        .into_iter()
                        .filter(|r| !r.is_empty())
                    {
                        screen.push(format!("{}{r}", " ".repeat(under)));
                    }
                }
            }
        }
        screen.push(String::new());
        screen.push(" Esc to cancel".to_string());
        // the screen's rows as a pane reports them: no trailing blanks
        screen.iter().map(|r| r.trim_end().to_string()).collect()
    }

    #[test]
    fn a_long_entry_wrapped_at_a_phones_width_keeps_every_entry() {
        for cols in [40, 57, 120] {
            for wrap in [Wrap::UnderText, Wrap::UnderNumber, Wrap::Terminal] {
                let screen = claude_bash_approval(cols, wrap);
                assert!(
                    screen.iter().all(|r| r.chars().count() <= cols),
                    "{screen:#?}"
                );
                let c = parse_choices(&screen)
                    .unwrap_or_else(|| panic!("a menu at {cols} columns, {wrap:?}: {screen:#?}"));
                assert_eq!(
                    c.choices,
                    [
                        "Yes",
                        "Yes, and don't ask again for git push commands in ~/code/api",
                        "No, and tell Claude what to do differently (esc)",
                    ],
                    "{cols} columns, {wrap:?}: {screen:#?}"
                );
                assert_eq!((c.selected, c.numbered), (0, true));
                assert_eq!(c.prompt, "Do you want to proceed?");
            }
        }
        // the 57-column screen does wrap the second entry, and the terminal's
        // wrap breaks inside a word
        let screen = claude_bash_approval(57, Wrap::Terminal);
        assert!(
            screen
                .iter()
                .any(|r| !r.starts_with(' ') && r.contains("api"))
        );
    }

    #[test]
    fn an_entry_with_wide_characters_wrapped_by_the_terminal_is_whole() {
        // 40 cells: the second entry runs past the edge and the terminal
        // wraps it inside a word; its CJK characters take two cells each
        let long = "Yes, and don't ask again in ~/コード/設定ファイル/プロジェクト";
        let mut screen = vec![
            " Do you want to proceed?".to_string(),
            " ❯ 1. Yes".to_string(),
        ];
        let mut row = String::from("   2. ");
        for ch in long.chars() {
            if cells(&row) + cells(&ch.to_string()) > 40 {
                screen.push(std::mem::take(&mut row));
            }
            row.push(ch);
        }
        screen.push(row);
        screen.push("   3. No".to_string());
        screen.push(" Esc to cancel".to_string());
        assert!(screen.len() > 5, "it wraps: {screen:#?}");
        let c = parse_choices(&screen).unwrap_or_else(|| panic!("a menu: {screen:#?}"));
        assert_eq!(c.choices, ["Yes", long, "No"], "{screen:#?}");
        assert_eq!(cells("a漢\u{301}"), 3);
    }

    #[test]
    fn rows_under_the_last_entry_are_not_part_of_it() {
        // a hint right under a long last entry is not its wrapped end
        let screen = rows(
            " Proceed?\n ❯ 1. Yes\n   2. No, and tell Claude what to do differently (esc)\n Esc to cancel",
        );
        let c = parse_choices(&screen).expect("a menu");
        assert_eq!(
            c.choices[1],
            "No, and tell Claude what to do differently (esc)"
        );
        // a short row at the entries' column after a short entry is no
        // continuation: the menu is not numbered through it
        let screen = rows(" Proceed?\n ❯ 1. Yes\n   2. No\n   later\n Esc to cancel");
        let c = parse_choices(&screen).expect("a menu");
        assert_eq!(c.choices, ["Yes", "No"]);
    }

    #[test]
    fn passwords_for_every_program_menus_only_from_an_agents_screen() {
        assert_eq!(
            waiting(true, "[sudo] password for me: ", &[]),
            Some(Waiting::Password {
                prompt: "[sudo] password for me:".into()
            })
        );
        // echo off with nothing printed yet (read -s without a prompt)
        assert_eq!(
            waiting(true, "", &[]),
            Some(Waiting::Password {
                prompt: "Password:".into()
            })
        );
        // a session whose termios is unknown (an older service): the wording
        assert_eq!(
            waiting(false, "Enter passphrase for key '/k': ", &[]),
            Some(Waiting::Password {
                prompt: "Enter passphrase for key '/k':".into()
            })
        );
        assert_eq!(waiting(false, "Compiling rift v0.1.0", &[]), None);
        // a password wins over a menu also on screen
        let menu = rows("Q?\n❯ 1. Yes\n  2. No\nEsc to cancel");
        assert!(matches!(
            waiting(true, "Password:", &menu),
            Some(Waiting::Password { .. })
        ));
        assert!(matches!(
            waiting(false, "", &menu),
            Some(Waiting::Choice(_))
        ));
        // a program other than an agent: no rows, no menu
        assert_eq!(waiting(false, "", &[]), None);
    }

    #[test]
    fn everything_is_bounded() {
        let long = "x".repeat(500);
        let screen = rows(&format!("{long}?\n❯ 1. {long}\n  2. b\nEsc to cancel"));
        let c = parse_choices(&screen).unwrap();
        assert_eq!(c.prompt.chars().count(), MAX_PROMPT_CHARS);
        assert_eq!(c.choices[0].chars().count(), MAX_CHOICE_CHARS);
        let many: String = (1..=12).map(|i| format!("  {i}. c{i}\n")).collect();
        assert_eq!(
            parse_choices(&rows(&format!("Q?\n❯{}Esc to cancel", &many[1..]))),
            None
        );
        let ctx: String = (0..30).map(|i| format!("line {i}\n")).collect();
        let c = parse_choices(&rows(&format!("{ctx}Q?\n❯ 1. a\n  2. b\nEsc to cancel"))).unwrap();
        assert_eq!(c.context.len(), MAX_CONTEXT_LINES);
        assert_eq!(c.context.last().unwrap(), "line 29");
    }
}
