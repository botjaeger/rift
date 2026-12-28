#!/usr/bin/env python3
"""The user docs and the website against the app's source.

Links and DESIGN.md's metrics have their own checks (doc-links.py,
doc-metrics.py); config keys, defaults, examples, shortcuts and themes are
checked in Rust (crates/rift-core/tests/docs.rs). This covers what is left:

- labels: every UI label the user docs write in *italics* is a text of the
  app (the terminal's or the phone's source, comments and tests left out), in
  the same capitals. A renamed button fails here until the docs follow.
- values: every value of a config.toml choice (`tab_style = "dot"`) is named
  in the reference block of docs/configuration.md.
- commands: the `ctl` commands of docs/functions.md are the ones the app has.
- agents: docs/functions.md names every coding agent Rift recognizes.
- numbers: every measured number and date on the website's performance page is
  in docs/performance.md.

The website's docs pages are built from docs/*.md, so a fix there fixes both;
the pages written by hand are read here too (SITE).

`--self-test` breaks each check's input once; every one must then fail.
"""

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
DOCS = ["docs/functions.md", "docs/getting-started.md", "docs/configuration.md",
        "docs/keyboard-shortcuts.md"]
SITE = ["site/src/content/docs/phone.md"]
SOURCES = ["crates/rift-terminal/src", "crates/rift-core/src", "mobile-next/src"]

# Italics that are no single text of the app, with the texts they stand for
# (none: emphasis, or a name of another program).
LABELS = {
    "Action: name": ["Action: "],
    "Pane Theme: name": ["Pane Theme: "],
    "Launch Configuration: name": ["Launch Configuration: "],
    "SSH: host": ["SSH: "],
    "Install Rift shell integration on host": ["Install Rift shell integration on "],
    "Tab position: Side": ["Tab position", "Side"],
    "Left / Right Option key is Meta": ["Left Option key is Meta", "Right Option key is Meta"],
    'Run "…" in a New Tab': ["in a New Tab"],
    "Confirm with Face ID": ["Confirm with "],
    "Open With → Rift": [],  # Finder's menu
    "Increase Contrast": [],  # macOS's setting
}

# Enums of config.rs that are not the values of a key
NOT_KEYS = {"Appearance"}

MONTHS = ["January", "February", "March", "April", "May", "June", "July", "August",
          "September", "October", "November", "December"]


def read(path):
    return (ROOT / path).read_text(encoding="utf-8")


def app_text():
    """The app's source without comments and tests, with plain quotes."""
    out = []
    for base in SOURCES:
        for path in sorted((ROOT / base).rglob("*")):
            name = path.name
            if path.suffix not in (".rs", ".ts", ".tsx") or ".test." in name \
                    or name in ("tests.rs", "changelog.data.ts"):
                continue
            text = path.read_text(encoding="utf-8")
            if path.suffix == ".rs":
                # the unit tests are the end of a file
                text = re.split(r"^#\[cfg\(test\)\]\nmod \w+ \{", text, maxsplit=1, flags=re.M)[0]
                text = re.sub(r"\\\n\s*", "", text)  # a string over two lines
            else:
                text = re.sub(r"/\*.*?\*/", " ", text, flags=re.S)
            out.append(re.sub(r"(?m)(^|\s)//.*$", r"\1", text))
    return "\n".join(out).replace("\\'", "'").replace("’", "'")


def italics(md):
    """(line, text) of every *italic* span outside code."""
    def blank(m):
        return re.sub(r"[^\n]", " ", m.group(0))
    md = re.sub(r"^```.*?^```", blank, md, flags=re.S | re.M)
    md = re.sub(r"`[^`]*`", lambda m: "`" + blank(m)[1:], md)
    md = md.replace("**", "\0\0").replace("’", "'")
    for m in re.finditer(r"(?<![\w*])\*([^*\s\0][^*\0]{0,80}?)\*(?!\w)", md):
        yield md[:m.start()].count("\n") + 1, " ".join(m.group(1).split())


def check_labels(docs, app):
    errors, used = [], set()
    for path, md in docs.items():
        for line, label in italics(md):
            used.add(label)
            for text in LABELS.get(label, [label]):
                if text not in app:
                    errors.append(f"{path}:{line}: *{label}* is no text of the app "
                                  "(renamed? else pair it in scripts/doc-truth.py LABELS)")
    errors += [f"scripts/doc-truth.py LABELS: no doc has *{label}*" for label in LABELS if label not in used]
    return errors


def snake(name):
    return re.sub(r"(?<!^)(?=[A-Z])", "_", name).lower()


def check_values(configuration, config_rs):
    start = configuration.index("\n```toml\nfont_family")
    reference = configuration[start:configuration.index("\n```\n", start)]
    errors = []
    enums = re.findall(r"^pub enum (\w+) \{\n(.*?)^\}", config_rs, re.S | re.M)
    if len(enums) < 20:
        return [f"config.rs: only {len(enums)} enums read"]
    for enum, body in enums:
        if enum in NOT_KEYS:
            continue
        rename = None
        for line in body.splitlines():
            if m := re.match(r'    #\[serde\(.*?rename = "([^"]+)"', line):
                rename = m.group(1)
            elif m := re.match(r"    ([A-Z]\w*)", line):
                value = rename or snake(m.group(1))
                rename = None
                if not re.search(rf"(?<![\w-]){re.escape(value)}(?![\w-])", reference):
                    errors.append(f"docs/configuration.md: the reference block does not name "
                                  f"{value!r} ({enum})")
    return errors


def row(functions, start):
    """The line of the features table whose first cell starts with `start`."""
    lines = [line for line in functions.splitlines() if line.startswith(f"| {start}")]
    if len(lines) != 1:
        raise SystemExit(f"docs/functions.md: {len(lines)} rows start with {start!r}")
    return lines[0]


def check_commands(functions, control_rs):
    match = control_rs.split("let req = match cmd.as_str() {", 1)[1].split("\n    };\n", 1)[0]
    have = set(re.findall(r'^        "([a-z-]+)" =>', match, re.M))
    spans = re.findall(r"`([^`]+)`", row(functions, "Automation socket"))
    named = {s.replace("rift-terminal ctl ", "").split()[0] for s in spans if re.match(r"(rift-terminal ctl )?[a-z-]+$", s)}
    errors = [f"docs/functions.md: *Automation socket* leaves out `ctl {c}`" for c in sorted(have - named)]
    errors += [f"docs/functions.md: *Automation socket* names `{c}`, which ctl does not have"
               for c in sorted(named - have)]
    return errors


def check_agents(functions, notifications_rs):
    names = re.findall(r'Agent::\w+ => "([^"]+)"', notifications_rs)
    if len(names) < 3:
        return ["notifications.rs: Agent::name was not found"]
    text = row(functions, "Coding agents")
    return [f"docs/functions.md: *Coding agents* leaves out {n}" for n in names if n not in text]


def check_numbers(page, performance):
    errors = []
    numbers = re.findall(r"<dt>([^<]*\d[^<]*)</dt>", page)
    dates = re.findall(rf"(\d{{1,2}}) ({'|'.join(MONTHS)}) (\d{{4}})", page)
    if len(numbers) < 5 or len(dates) < 4:
        return [f"performance.astro: read only {len(numbers)} numbers and {len(dates)} dates"]
    for shown in numbers:
        # "524 / 524" is the doc's "524 passed", "1–4, 8" its "1–4 and 8"
        want = re.sub(r"^(\d+) / \1$", r"\1 passed", shown).replace("%", " %").replace(", ", " and ")
        flat = re.sub(r"(\d)%", r"\1 %", performance)
        if not re.search(rf"(?<![\d.]){re.escape(want)}(?!\d)", flat):
            errors.append(f"site/src/pages/performance.astro: {shown!r} is not in docs/performance.md")
    for day, month, year in dates:
        iso = f"{year}-{MONTHS.index(month) + 1:02}-{int(day):02}"
        if iso not in performance:
            errors.append(f"site/src/pages/performance.astro: {day} {month} {year} is not a date "
                          "in docs/performance.md")
    return errors


def inputs():
    return {
        "docs": {p: read(p) for p in DOCS + SITE},
        "app": app_text(),
        "config": read("crates/rift-core/src/config.rs"),
        "control": read("crates/rift-terminal/src/control.rs"),
        "agents": read("crates/rift-core/src/notifications.rs"),
        "page": read("site/src/pages/performance.astro"),
        "performance": read("docs/performance.md"),
    }


def check(i):
    functions = i["docs"]["docs/functions.md"]
    return {
        "labels": check_labels(i["docs"], i["app"]),
        "values": check_values(i["docs"]["docs/configuration.md"], i["config"]),
        "commands": check_commands(functions, i["control"]),
        "agents": check_agents(functions, i["agents"]),
        "numbers": check_numbers(i["page"], i["performance"]),
    }


def self_test(i):
    def swapped(text, old, new):
        assert old in text, f"self-test: {old!r} is gone"
        return text.replace(old, new)

    breaks = [
        ("labels", "app", "AI Limits", "AI Quotas"),
        ("values", "config", '"double_underline"', '"triple_underline"'),
        ("commands", "control", '        "send-text" =>', '        "type-text" =>'),
        ("agents", "agents", '=> "Antigravity"', '=> "Another CLI"'),
        ("numbers", "performance", "322 ms", "333 ms"),
        ("numbers", "performance", "2026-10-14", "2026-10-15"),
    ]
    for name, key, old, new in breaks:
        errors = check({**i, key: swapped(i[key], old, new)})[name]
        assert errors, f"self-test: {name} did not notice {old!r} -> {new!r}"
    print(f"doc-truth self-test: {len(breaks)} drifts found")


def main():
    i = inputs()
    if "--self-test" in sys.argv[1:]:
        self_test(i)
        return 0
    errors = [e for found in check(i).values() for e in found]
    for e in errors:
        print(e)
    if errors:
        return 1
    labels = sum(1 for md in i["docs"].values() for _ in italics(md))
    print(f"doc-truth: {labels} labels, the config values, ctl commands, agents and measured numbers match the app")
    return 0


if __name__ == "__main__":
    sys.exit(main())
