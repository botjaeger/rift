//! Text as one word of a command line, in the syntax of the shell that
//! reads it. Names come from output, repositories and dropped files, so a
//! word that is not quoted for its own shell can run something.

use std::cell::Cell;

use crate::shell_env::ShellKind;

thread_local! {
    static SYNTAX: Cell<ShellKind> = const { Cell::new(ShellKind::Bash) };
}

/// While it lives, this thread's completion and word splitting
/// ([`crate::completion`], [`crate::completion_specs`]) read and write
/// command lines as `kind` does. Without one: as POSIX shells do.
#[must_use]
pub struct SyntaxScope(ShellKind);

pub fn syntax_scope(kind: ShellKind) -> SyntaxScope {
    SyntaxScope(SYNTAX.replace(kind))
}

impl Drop for SyntaxScope {
    fn drop(&mut self) {
        SYNTAX.set(self.0);
    }
}

pub(crate) fn syntax() -> ShellKind {
    SYNTAX.get()
}

/// The command line is PowerShell's or cmd's.
pub(crate) fn windows_syntax() -> bool {
    matches!(syntax(), ShellKind::PowerShell | ShellKind::Cmd)
}

/// The character that takes the next one literally.
pub(crate) fn escape_char() -> char {
    match syntax() {
        ShellKind::PowerShell => '`',
        ShellKind::Cmd => '^',
        _ => '\\',
    }
}

/// `c` starts (and ends) a quoted part of a word.
pub(crate) fn is_quote(c: char) -> bool {
    c == '"' || (c == '\'' && syntax() != ShellKind::Cmd)
}

/// `c` separates the parts of a path.
pub(crate) fn is_separator(c: char) -> bool {
    c == '/' || (c == '\\' && windows_syntax())
}

/// `s` as one word for `kind`; `None` when that shell has no way to write it
/// literally (cmd has no escape for `"` and expands `%NAME%` inside quotes).
pub fn quote(kind: ShellKind, s: &str) -> Option<String> {
    match kind {
        ShellKind::Zsh | ShellKind::Bash | ShellKind::Fish => Some(posix(s)),
        ShellKind::PowerShell => (!s.contains(char::is_control)).then(|| powershell(s)),
        ShellKind::Cmd => cmd(s),
    }
}

/// Quote `s` for a POSIX shell or fish when it contains anything but safe
/// path characters (dropped files, pasted paths): single quotes, each `'`
/// and `\` written outside them (`'\''`, `'\\'`), since fish reads `\'` and
/// `\\` inside single quotes as escapes. The phone quotes alike
/// (mobile-next/src/chips.ts `shellQuote`).
pub fn posix(s: &str) -> String {
    let safe = |c: char| c.is_ascii_alphanumeric() || "/._-+,:@%~=".contains(c);
    if !s.is_empty() && s.chars().all(safe) {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len() + 2);
    out.push('\'');
    for c in s.chars() {
        match c {
            '\'' => out.push_str("'\\''"),
            '\\' => out.push_str("'\\\\'"),
            c => out.push(c),
        }
    }
    out.push('\'');
    out
}

/// PowerShell: single quotes, a quote inside doubled. PowerShell ends such a
/// string at a typographic single quote too, so those are doubled as well.
fn powershell(s: &str) -> String {
    let safe = |c: char| c.is_alphanumeric() || "/\\._-+:~=".contains(c);
    if !s.is_empty() && s.chars().all(safe) {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len() + 2);
    out.push('\'');
    for c in s.chars() {
        if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201a}' | '\u{201b}') {
            out.push(c);
        }
        out.push(c);
    }
    out.push('\'');
    out
}

/// cmd: double quotes. Two `%` could be a variable, whose value cmd puts in
/// before it reads the quotes.
fn cmd(s: &str) -> Option<String> {
    if s.contains(|c: char| c == '"' || c.is_control()) || s.matches('%').count() > 1 {
        return None;
    }
    let safe = |c: char| c.is_alphanumeric() || "\\._-+:~".contains(c);
    if !s.is_empty() && s.chars().all(safe) {
        return Some(s.to_string());
    }
    Some(format!("\"{s}\""))
}

/// The command that changes to `dir`, a name in the working directory.
pub fn cd_into(kind: ShellKind, dir: &str) -> Option<String> {
    match kind {
        // the prefix keeps a name starting with `-` from reading as an option
        ShellKind::Zsh | ShellKind::Bash | ShellKind::Fish => {
            Some(format!("cd {}", posix(&format!("./{dir}"))))
        }
        ShellKind::PowerShell => {
            let word = quote(kind, &format!(".\\{dir}"))?;
            Some(if dir.contains(['[', ']', '*', '?', '`']) {
                format!("Set-Location -LiteralPath {word}")
            } else {
                format!("cd {word}")
            })
        }
        ShellKind::Cmd => Some(format!("cd {}", quote(kind, &format!(".\\{dir}"))?)),
    }
}

/// The command line that runs `command` with `file` as its input.
pub fn with_input(kind: ShellKind, command: &str, file: &str) -> Option<String> {
    let word = quote(kind, file)?;
    Some(match kind {
        ShellKind::Fish => format!("begin; {command}; end < {word}"),
        ShellKind::Zsh | ShellKind::Bash | ShellKind::Cmd => format!("( {command} ) < {word}"),
        // no `<` in PowerShell
        ShellKind::PowerShell => {
            format!("Get-Content -Encoding UTF8 -LiteralPath {word} | {command}")
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn posix_words() {
        assert_eq!(posix("/tmp/a.txt"), "/tmp/a.txt");
        assert_eq!(posix("/tmp/my file"), "'/tmp/my file'");
        assert_eq!(posix("it's"), "'it'\\''s'");
        assert_eq!(posix(""), "''");
        // fish reads \\ and \' inside single quotes as escapes: both go outside
        assert_eq!(posix("a\\b"), "'a'\\\\'b'");
        assert_eq!(posix("end\\"), "'end'\\\\''");
        assert_eq!(posix("x\\'y"), "'x'\\\\''\\''y'");
    }

    #[test]
    fn powershell_words() {
        let q = |s| quote(ShellKind::PowerShell, s).unwrap();
        assert_eq!(q("C:\\src\\a.txt"), "C:\\src\\a.txt");
        assert_eq!(q("C:\\my dir\\"), "'C:\\my dir\\'");
        assert_eq!(q("x'; calc; '"), "'x''; calc; '''");
        assert_eq!(q("x\u{2019}; calc"), "'x\u{2019}\u{2019}; calc'");
        assert_eq!(q("$(calc)"), "'$(calc)'");
        assert_eq!(q("a,b"), "'a,b'");
        assert_eq!(quote(ShellKind::PowerShell, "a\rb"), None);
    }

    #[test]
    fn cmd_words() {
        let q = |s| quote(ShellKind::Cmd, s);
        assert_eq!(q("C:\\src").as_deref(), Some("C:\\src"));
        assert_eq!(q("a&calc").as_deref(), Some("\"a&calc\""));
        assert_eq!(q("100%.txt").as_deref(), Some("\"100%.txt\""));
        assert_eq!(q("%PATH:~0,1%"), None);
        assert_eq!(q("a\"&calc"), None);
    }

    #[test]
    fn cd_and_input_lines() {
        use ShellKind::*;
        assert_eq!(cd_into(Bash, "-x").as_deref(), Some("cd ./-x"));
        assert_eq!(cd_into(PowerShell, "a b").as_deref(), Some("cd '.\\a b'"));
        assert_eq!(
            cd_into(PowerShell, "[id]").as_deref(),
            Some("Set-Location -LiteralPath '.\\[id]'")
        );
        assert_eq!(cd_into(Cmd, "a&b").as_deref(), Some("cd \".\\a&b\""));
        assert_eq!(
            with_input(Zsh, "wc -l", "/tmp/p.txt").as_deref(),
            Some("( wc -l ) < /tmp/p.txt")
        );
        assert_eq!(
            with_input(PowerShell, "sort", "C:\\p.txt").as_deref(),
            Some("Get-Content -Encoding UTF8 -LiteralPath C:\\p.txt | sort")
        );
    }
}
