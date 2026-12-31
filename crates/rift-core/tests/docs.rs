//! The user docs against the code they describe, so a change here that
//! leaves the docs behind fails (the `docs` gate runs this file; the website
//! is built from the same Markdown):
//! - docs/configuration.md names every config key, its reference block has
//!   the default values, and every example in it loads;
//! - docs/keyboard-shortcuts.md lists every action with its default keys and
//!   nothing else, for macOS and for Windows and Linux;
//! - the theme lists and counts match the built-in themes.
//!
//! What needs no Rust (labels, `ctl` commands, measured numbers) is in
//! scripts/doc-truth.py.

use rift_core::Config;
use rift_core::config_lint::{Severity, lint};
use rift_core::keybindings::{Binding, Platform, all_actions, defaults_for};
use rift_core::theme::{BUILTIN_NAMES, Theme, parse_warp_yaml};
use std::collections::{BTreeMap, BTreeSet};

const CONFIGURATION: &str = include_str!("../../../docs/configuration.md");
const SHORTCUTS: &str = include_str!("../../../docs/keyboard-shortcuts.md");
const FUNCTIONS: &str = include_str!("../../../docs/functions.md");
const GETTING_STARTED: &str = include_str!("../../../docs/getting-started.md");
const CONFIG_RS: &str = include_str!("../src/config.rs");

/// The fenced blocks of `lang`: (line of the fence, text).
fn blocks<'a>(md: &'a str, lang: &str) -> Vec<(usize, &'a str)> {
    let fence = format!("\n```{lang}\n");
    md.match_indices(&fence)
        .map(|(at, _)| {
            let body = &md[at + fence.len()..];
            let end = body.find("\n```").expect("a closed fence");
            (md[..at].lines().count() + 1, &body[..=end])
        })
        .collect()
}

fn reference() -> &'static str {
    blocks(CONFIGURATION, "toml")
        .into_iter()
        .map(|(_, text)| text)
        .find(|t| t.starts_with("font_family"))
        .expect("the config.toml reference block")
}

/// The top-level keys of config.toml, from the struct that reads it.
fn config_keys() -> Vec<&'static str> {
    let body = CONFIG_RS.split("\npub struct Config {\n").nth(1).unwrap();
    let body = &body[..body.find("\n}\n").unwrap()];
    body.lines()
        .filter_map(|l| l.strip_prefix("    pub ")?.split(':').next())
        .collect()
}

#[test]
fn the_reference_names_every_config_key() {
    let keys = config_keys();
    assert!(keys.len() > 100, "{} keys read", keys.len());
    let missing: Vec<_> = keys
        .iter()
        .filter(|k| {
            !reference().lines().any(|l| {
                let l = l.trim_start_matches(['#', ' ', '[']);
                l.strip_prefix(**k)
                    .is_some_and(|r| r.trim_start().starts_with(['=', ']', '.']))
            })
        })
        .collect();
    assert!(
        missing.is_empty(),
        "not in docs/configuration.md: {missing:?}"
    );
}

#[test]
fn the_reference_has_the_default_values() {
    let mut doc: toml::Table = toml::from_str(reference()).expect("the reference block parses");
    // the reference has the other platforms' list; its comment adds Windows'
    if cfg!(windows) {
        let right = doc["toolbar_right"].as_array_mut().unwrap();
        right.push("settings".into());
    }
    let problems = lint(reference());
    assert!(problems.is_empty(), "{problems:?}");
    let defaults = toml::Table::try_from(Config::default()).unwrap();
    let mut wrong = Vec::new();
    for (key, value) in &doc {
        let same = match (value, defaults.get(key)) {
            // a table in the reference holds examples in comments
            (toml::Value::Table(t), None) => t.is_empty(),
            (toml::Value::Table(t), Some(toml::Value::Table(d))) => {
                t.iter().all(|(k, v)| d.get(k) == Some(v))
            }
            // written rounded ("1.4615")
            (toml::Value::Float(v), Some(toml::Value::Float(d))) => (v - d).abs() < 1e-4,
            (v, d) => Some(v) == d,
        };
        if !same {
            wrong.push(format!(
                "{key} = {value}, the default is {:?}",
                defaults.get(key)
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "docs/configuration.md:\n{}",
        wrong.join("\n")
    );
}

#[test]
fn every_example_loads() {
    for (line, text) in blocks(CONFIGURATION, "toml") {
        let table: toml::Table =
            toml::from_str(text).unwrap_or_else(|e| panic!("line {line}: {e}"));
        let has = |k: &str| table.contains_key(k);
        if has("background") || has("bg") {
            Theme::parse_toml(text).unwrap_or_else(|e| panic!("theme, line {line}: {e}"));
        } else if has("panes") {
            rift_core::launch::LaunchConfig::parse_toml("example", text)
                .unwrap_or_else(|e| panic!("launch configuration, line {line}: {e}"));
        } else if !(has("version") || has("background_image")) {
            let errors: Vec<_> = lint(text)
                .into_iter()
                .filter(|d| d.severity == Severity::Error)
                .collect();
            assert!(errors.is_empty(), "line {line}: {errors:?}");
        }
    }
    for (line, text) in blocks(CONFIGURATION, "yaml") {
        if text.contains("terminal_colors") {
            parse_warp_yaml("example", text).unwrap_or_else(|e| panic!("line {line}: {e}"));
        } else {
            rift_core::launch::LaunchConfig::parse_yaml("example", text)
                .unwrap_or_else(|e| panic!("line {line}: {e}"));
        }
    }
}

#[test]
fn the_theme_lists_match_the_built_in_themes() {
    let list = CONFIGURATION
        .split("Built-ins, in picker order:")
        .nth(1)
        .and_then(|t| t.split("(each scheme").next())
        .expect("the list of built-in themes");
    let named: Vec<&str> = list.split('`').skip(1).step_by(2).collect();
    assert_eq!(named, BUILTIN_NAMES);
    let count = format!("{} built in", BUILTIN_NAMES.len());
    for (name, text) in [
        ("functions.md", FUNCTIONS),
        ("getting-started.md", GETTING_STARTED),
    ] {
        assert!(
            text.contains(&count),
            "docs/{name} does not say \"{count}\""
        );
    }
}

/// "`scroll_up` / `_down`", "`navigate_left/right`", "`tab_select_1..9`" and
/// "`resize_pane_*`" as whole names.
fn names(cell: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for name in cell.split('`').skip(1).step_by(2) {
        if let Some(prefix) = name.strip_suffix('*') {
            let all = all_actions();
            out.extend(
                all.iter()
                    .filter(|a| a.starts_with(prefix))
                    .map(|a| a.to_string()),
            );
        } else if let Some((first, last)) = name.split_once("..") {
            let (prefix, from) = first.split_at(first.len() - 1);
            let (from, to): (u8, u8) = (from.parse().unwrap(), last.parse().unwrap());
            out.extend((from..=to).map(|n| format!("{prefix}{n}")));
        } else if name.starts_with('_') {
            let before = out.last().expect("a name before a suffix");
            let stem = &before[..before.rfind('_').unwrap()];
            out.push(format!("{stem}{name}"));
        } else {
            let mut parts = name.split('/');
            let first = parts.next().unwrap();
            out.push(first.to_string());
            let stem = &first[..first.rfind('_').map_or(0, |i| i + 1)];
            out.extend(parts.map(|p| format!("{stem}{p}")));
        }
    }
    out
}

/// The chords of a cell, as `Binding::chord` writes them: glyphs ("⇧⌘C") or
/// words ("Ctrl+Alt+C"), alternatives after "/" or a space (one without
/// modifiers takes the ones before it: "⌥⌘← → ↑ ↓") and digit ranges
/// ("⌘1 … ⌘9").
fn chords(cell: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut mods = String::new();
    let mut range_from: Option<u8> = None;
    let mut last_digit: Option<u8> = None;
    for token in cell.split_whitespace().filter(|t| !matches!(*t, "/" | "—")) {
        if token == "…" {
            range_from = last_digit;
            continue;
        }
        let mut own = String::new();
        let mut key = token;
        loop {
            let glyph = [
                ("⌃", "ctrl+"),
                ("⌥", "alt+"),
                ("⇧", "shift+"),
                ("⌘", "cmd+"),
                ("Ctrl+", "ctrl+"),
                ("Alt+", "alt+"),
                ("Shift+", "shift+"),
            ];
            let Some((g, word)) = glyph
                .iter()
                .find(|(g, _)| key.len() > g.len() && key.starts_with(g))
            else {
                break;
            };
            own.push_str(word);
            key = &key[g.len()..];
        }
        if !own.is_empty() {
            mods = own;
        }
        let key = match key {
            "←" => "left".into(),
            "→" => "right".into(),
            "↑" => "up".into(),
            "↓" => "down".into(),
            "⏎" => "enter".into(),
            "+" => "plus".into(),
            k => k.to_lowercase(),
        };
        last_digit = key.parse().ok().filter(|_| key.len() == 1);
        let keys: Vec<String> = match (range_from.take(), last_digit) {
            (Some(a), Some(b)) => (a..=b).map(|n| n.to_string()).collect(),
            _ => vec![key],
        };
        for key in keys {
            let chord = format!("{mods}{key}");
            let b = Binding::parse(&chord).unwrap_or_else(|| panic!("{cell:?}: {chord:?}"));
            out.insert(b.chord());
        }
    }
    out
}

/// The default chords of `entries`, by action.
fn by_action<'a>(
    entries: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> BTreeMap<String, BTreeSet<String>> {
    let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (name, chord) in entries {
        let base = name
            .strip_suffix("_alt")
            .or_else(|| name.strip_suffix("_pc"))
            .unwrap_or(name);
        out.entry(base.to_string())
            .or_default()
            .insert(Binding::parse(chord).unwrap().chord());
    }
    out
}

/// Every row of the tables whose header is `header`, cell by cell.
fn rows(md: &'static str, header: &str) -> Vec<Vec<&'static str>> {
    let mut inside = false;
    let mut out = Vec::new();
    for line in md.lines() {
        if line == header {
            inside = true;
        } else if !line.starts_with('|') {
            inside = false;
        } else if inside && !line.starts_with("|---") {
            out.push(line[1..].split(" | ").map(str::trim).collect());
        }
    }
    out
}

/// Each row's keys are the default keys of the actions it names; returns the
/// names seen.
fn check_rows(
    rows: &[Vec<&'static str>],
    (keys, action): (usize, usize),
    defaults: &BTreeMap<String, BTreeSet<String>>,
    wrong: &mut Vec<String>,
) -> BTreeSet<String> {
    let known: BTreeSet<_> = all_actions().into_iter().collect();
    let mut seen = BTreeSet::new();
    for row in rows {
        let actions = names(row[action]);
        let actions: Vec<_> = actions.into_iter().filter(|a| a != "[[actions]]").collect();
        if actions.is_empty() {
            continue; // a fixed key
        }
        let mut want = BTreeSet::new();
        for a in &actions {
            if !known.contains(a.as_str()) {
                wrong.push(format!("no action {a:?}"));
            }
            want.extend(defaults.get(a).cloned().unwrap_or_default());
            seen.insert(a.clone());
        }
        let got = chords(row[keys]);
        if got != want {
            wrong.push(format!(
                "{}: the page has {got:?}, the defaults are {want:?}",
                row[action]
            ));
        }
    }
    seen
}

#[test]
fn the_shortcuts_page_lists_every_action_with_its_default_keys() {
    let mut wrong = Vec::new();
    let mac = rows(SHORTCUTS, "| Shortcut | Action name | Effect |");
    let defaults = by_action(defaults_for(Platform::Mac));
    let seen = check_rows(&mac, (0, 1), &defaults, &mut wrong);
    for a in all_actions() {
        if !seen.contains(a) {
            wrong.push(format!("{a} has no row"));
        }
    }

    let pc = rows(
        SHORTCUTS,
        "| Windows / Linux | macOS | Action name | Source |",
    );
    let only_pc = defaults_for(Platform::Linux);
    let only_pc = by_action(only_pc.into_iter().filter(|(a, _)| a.ends_with("_pc")));
    let seen = check_rows(&pc, (0, 2), &only_pc, &mut wrong);
    for a in only_pc.keys() {
        if !seen.contains(a) {
            wrong.push(format!("{a} has no Windows and Linux row"));
        }
    }
    assert!(
        wrong.is_empty(),
        "docs/keyboard-shortcuts.md:\n{}",
        wrong.join("\n")
    );
}

#[test]
fn a_wrong_row_is_found() {
    assert_eq!(names("`a_up` / `_down`"), ["a_up", "a_down"]);
    assert_eq!(names("`tab_select_1..3`").len(), 3);
    assert_eq!(
        chords("⌥⌘← → / Ctrl+Alt+C"),
        BTreeSet::from([
            "alt+cmd+left".into(),
            "alt+cmd+right".into(),
            "ctrl+alt+c".into()
        ])
    );
    assert_eq!(chords("⌘1 … ⌘9").len(), 9);
    let defaults = by_action([("copy", "cmd+c"), ("copy_alt", "ctrl+shift+c")]);
    for (row, bad) in [
        (vec!["⌘C / ⌃⇧C", "`copy`"], 0),
        (vec!["⌘C", "`copy`"], 1),
        (vec!["⌘C / ⌃⇧C / ⌘X", "`copy`"], 1),
        (vec!["—", "`no_such_action`"], 1),
    ] {
        let mut wrong = Vec::new();
        check_rows(&[row], (0, 1), &defaults, &mut wrong);
        assert_eq!(wrong.len(), bad, "{wrong:?}");
    }
}
