#!/usr/bin/env python3
"""DESIGN.md's metric tables against the constants they name.

Each table row of DESIGN.md whose last cell names constants (`RAIL_W`,
`rail::HEAD_H`, …) states their values in its middle cell. This checks that
every such value still equals the constant in the source, so a doc metric
cannot drift from its constant (2026-12-11: the settings sidebar read 232 px
for a 224 px `SIDEBAR_W`, the body 720 px for a 1024 px `BODY_MAX_W`).

How a row is read:
- The constants are the UPPER_CASE names in the last cell, in order
  (`mod::NAME` names its module; a bare name after it stays in that module).
  Lower-case names (functions, types) document code and are not checked.
- The numbers are the middle cell's numbers, in order, with backtick spans
  dates and percentages left out; numbers that are not a constant's value are
  dropped by an entry in ROWS below.
- A bare name resolves to the file of the row that defines most of the
  row's names (the row's home), else to its only definition in the source.
- A row whose numbers and constants do not pair up one to one must have an
  entry in ROWS: a row the check cannot read is a failure, never a skip.

`--self-test` runs the reader on a doc with a drifted value and must fail.
"""

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
SOURCES = [ROOT / "crates/rift-terminal/src"]
CONST = re.compile(r"^\s*(?:pub(?:\([a-z]+\))?\s+)?const\s+([A-Z][A-Z0-9_]*)\s*:\s*(?:f32|f64|u32|usize|i32|u16|u8)\s*=\s*([^;]+);", re.M)
NUM = re.compile(r"(?<![\w.#])(\d+(?:\.\d+)?)(?![\w.])")

# Rows whose middle cell's numbers do not pair up one to one with the
# row's constants: for every constant of the row, the index (0-based) of its
# number among the cell's numbers, or None where the cell states no number
# for it. Keyed by the row's first cell. A constant missing here fails.
ROWS = {
    # "8 px / 1 px `border` … / 6 px"
    "Pane card radius / border / gap (between cards and to the window edge)": {
        "CARD_RADIUS": 0, "CARD_GAP": 2},
    # "32 px, icon at 17 px, title … at 32 px"
    "Card head (every pane)": {"CARD_HEADER_H": 0},
    # "pills 28 px, radius 7, padding 10, a 16 px icon tile, gap 7, … 44 px
    # strip …; a 240 px rail card headed *Tabs* + (32 px); rows inset 6 px"
    "Tabs": {"ROW_INSET": 8, "HEAD_H": 7},
    # "28 px, radius 7"
    "Rail search": {"SEARCH_H": 0},
    # "a 36 px flat tab strip of 140 px tabs, … 2 px … 28 px …"
    "Classic chrome": {"TAB_BAR_H": 0, "TAB_W": 1},
    # "the same anatomy as Classic": a flag, no number
    "Blocks": {"CARDS": None},
    # "16 px, then 8 px: … exit 0 …, (9 dots, 0.8 s)"
    "Gutter": {"GUTTER_W": 0, "GUTTER_GAP": 1},
    # "36 px / 44 px / 44 px": Cards's 44 is `tabbar::bar_h()`
    "Tab bar height (Classic) / detailed tab style / Cards": {"TAB_BAR_H": 0, "DETAILED_BAR_H": 1},
    # "20 / 40 / 60 px": the first centre, then a 20 px step
    "Traffic light centres (x; y = strip middle)": {"TRAFFIC_X": 0, "TRAFFIC_GAP": None},
    # "78 px (Windows, no traffic lights: 8 px)"
    "First tab x (after traffic lights)": {"TABS_X": 0},
    # "shield 14 px + "Admin" 12 px …, 10 px …, 1 px …; … below a 720 px strip"
    "Windows admin badge": {"ADMIN_WORD_MIN_W": 4},
    # "46 px × strip height each, 10 px glyph, 1 px strokes"
    "Windows window buttons (minimize, maximize, close)": {"BUTTON_W": 0},
    # "32 px / 28 px / 30 px (pane width, ≤ 8 rows)"
    "Completion panel header / row / footer": {"HEADER_H": 0, "ROW_H": 1, "FOOTER_H": 2},
    # "36 px / 32 px / 32 px (≤ 8 rows; … 12 px from the pane's sides, 8 px above …)"
    "History pane header / row / footer": {
        "HEADER_H": 0, "ROW_H": 1, "FOOTER_H": 2, "INSET_X": 4, "INSET_Y": 5},
    # "448 px, radius 6 / 44 px"
    "Recent tabs card / row": {"CARD_W": 0, "ROW_H": 2},
    # "28 px tall; toggle 36 × 20; select 45 % of the card, 140–220 px"
    "Settings controls": {"CONTROL_H": 0, "TOGGLE_W": 1, "TOGGLE_H": 2},
    # "600 px, padding 24 / 18 px / 10 px, 12 px / 28 px / 360 px, 26 px"
    "Arranger card (Edit prompt, Edit toolbar) / item × / bucket gap, padding / toolbar item / chip picker width, row": {
        "MODAL_W": 0, "X_W": 2, "BUCKET_GAP": 3, "BUCKET_PAD": 4, "ITEM_H": 5, "MENU_W": 6},
    # "2 × ≥ 40 px / 256 px on the left, 30 px rows (panel ≥ 760 px)"
    "Code review gutter (old + new columns) / maximized file list": {"GUTTER_COL": 1, "SIDEBAR_W": 2},
    # "8 × 17 px; bar and underline 2 px"
    "Block cursor": {"CURSOR_H": 1},
}


# module names as the views write them
ALIAS = {"ui": "components"}


def module_of(path):
    return path.parent.name if path.name == "mod.rs" else path.stem


def read_consts():
    """{module: {NAME: expr}} plus {NAME: [module…]}."""
    by_mod, where = {}, {}
    for base in SOURCES:
        for path in sorted(base.rglob("*.rs")):
            text = path.read_text()
            for name, expr in CONST.findall(text):
                mod = module_of(path)
                by_mod.setdefault(mod, {}).setdefault(name, " ".join(expr.split()))
                where.setdefault(name, [])
                if mod not in where[name]:
                    where[name].append(mod)
    return by_mod, where


def evaluate(expr, mod, by_mod, where, depth=0):
    """A constant's value: a literal, `ui::NAME`, `NAME`, or + - * / of those."""
    if depth > 8:
        raise ValueError(f"too deep: {expr}")
    tokens = re.split(r"(\s*[-+*/()]\s*)", expr)
    out = []
    for t in tokens:
        s = t.strip()
        if not s or s in "+-*/()":
            out.append(s)
            continue
        s = re.sub(r"_?(f32|f64|u32|usize|i32|u16|u8)$", "", s).replace("_", "")
        if re.fullmatch(r"\d+(\.\d*)?", s):
            out.append(s)
            continue
        m = re.fullmatch(r"(?:(?:crate::)?(?:views::)?(\w+)::)?([A-Z][A-Z0-9]*(?:[A-Z0-9_]*))", t.strip())
        if not m:
            raise ValueError(f"cannot read `{expr}`")
        qual, name = m.group(1), m.group(2)
        target = {"ui": "components", "super": mod, "self": mod}.get(qual, qual) or mod
        if name not in by_mod.get(target, {}):
            mods = where.get(name, [])
            if len(mods) != 1:
                raise ValueError(f"`{name}` in `{expr}`: not found in {target}")
            target = mods[0]
        out.append(str(evaluate(by_mod[target][name], target, by_mod, where, depth + 1)))
    return float(eval("".join(out), {"__builtins__": {}}))  # digits and + - * / ( ) only


def cells(line):
    return [c.strip() for c in line.strip().strip("|").split("|")]


def numbers(value):
    # colour tokens and names, dates (a user decision's) and percentages
    # carry no constant
    value = re.sub(r"`[^`]*`", " ", value)
    value = re.sub(r"\d{4}-\d{2}-\d{2}", " ", value)
    value = re.sub(r"\d+(\.\d+)?\s*%", " ", value)
    return [float(n) for n in NUM.findall(value)]


def check(doc_text, by_mod, where):
    errors, checked = [], 0
    in_table = False  # inside a table whose last column is "Constant"
    for lineno, line in enumerate(doc_text.splitlines(), 1):
        if not line.startswith("|"):
            in_table = False
            continue
        if line.startswith("|---"):
            continue
        row = cells(line)
        if len(row) == 3 and row[2] == "Constant":
            in_table = True
            continue
        if len(row) != 3 or not in_table:
            in_table = in_table and len(row) == 3
            continue
        names = re.findall(r"`([^`]+)`", row[2])
        consts = []  # (module named, module carried from an earlier name, NAME)
        mod = None
        for n in names:
            m = re.fullmatch(r"(?:(\w+)::)?([A-Z][A-Z0-9_]+)", n)
            if m is None:
                # a function or type documents code; its module carries on
                q = re.match(r"(\w+)::", n)
                if q and q.group(1)[0].islower():
                    mod = q.group(1)
                continue
            consts.append((m.group(1), mod, m.group(2)))
            if m.group(1):
                mod = m.group(1)
        # `ui::` is how the views import components.rs
        consts = [(ALIAS.get(q, q), ALIAS.get(c, c), n) for q, c, n in consts]
        if not consts:
            continue
        # the row's home: the module defining most of its bare names
        bare = [n for q, _, n in consts if q is None]
        home = None
        if bare:
            scores = {m: sum(n in d for n in bare) for m, d in by_mod.items()}
            best = max(scores.values())
            homes = [m for m, s in scores.items() if s == best]
            if best and len(homes) == 1:
                home = homes[0]
        nums = numbers(row[1])
        pick = ROWS.get(row[0])
        if pick is None:
            if len(nums) != len(consts):
                errors.append(f"DESIGN.md:{lineno}: {row[0]!r}: {len(nums)} numbers for "
                              f"{len(consts)} constants; pair them in scripts/doc-metrics.py ROWS")
                continue
            pairs = [(q, c, n, nums[i]) for i, (q, c, n) in enumerate(consts)]
        else:
            pairs = []
            for q, c, n in consts:
                if n not in pick:
                    errors.append(f"DESIGN.md:{lineno}: {row[0]!r}: {n} has no entry in "
                                  "scripts/doc-metrics.py ROWS")
                elif pick[n] is not None:
                    if pick[n] >= len(nums):
                        errors.append(f"DESIGN.md:{lineno}: {row[0]!r}: no number {pick[n]} for {n}")
                        continue
                    pairs.append((q, c, n, nums[pick[n]]))
        for q, c, n, want in pairs:
            target = q
            for prefer in (c, home):
                if target is None and prefer and n in by_mod.get(prefer, {}):
                    target = prefer
            if target is None or n not in by_mod.get(target, {}):
                mods = where.get(n, [])
                if q is None and len(mods) == 1:
                    target = mods[0]
                elif not mods:
                    errors.append(f"DESIGN.md:{lineno}: {n} is not a constant in the source")
                    continue
                else:
                    errors.append(f"DESIGN.md:{lineno}: {n} is ambiguous ({', '.join(mods)}); "
                                  f"qualify it (`module::{n}`)")
                    continue
            try:
                got = evaluate(by_mod[target][n], target, by_mod, where)
            except ValueError as e:
                errors.append(f"DESIGN.md:{lineno}: {target}::{n}: {e}")
                continue
            checked += 1
            if abs(got - want) > 1e-6:
                errors.append(f"DESIGN.md:{lineno}: {row[0]!r} says {want:g} for {target}::{n}, "
                              f"the source has {got:g}")
    # an entry for a row that is gone would hide the next row of that name
    for name in ROWS:
        if not any(line.startswith(f"| {name} |") for line in doc_text.splitlines()):
            errors.append(f"scripts/doc-metrics.py ROWS: no DESIGN.md row {name!r}")
    return errors, checked


def main():
    by_mod, where = read_consts()
    doc = (ROOT / "DESIGN.md").read_text()
    if "--self-test" in sys.argv[1:]:
        drifted = doc.replace("| 224 px / 32 px / 52 px / ≤ 1024 px |", "| 232 px / 32 px / 52 px / ≤ 720 px |")
        assert drifted != doc, "self-test: the settings row is gone from DESIGN.md"
        errors, _ = check(drifted, by_mod, where)
        assert any("SIDEBAR_W" in e and "232" in e for e in errors), errors
        assert any("BODY_MAX_W" in e and "720" in e for e in errors), errors
        print("doc-metrics self-test: a drifted row fails")
        return 0
    if "--rows" in sys.argv[1:]:
        for line in doc.splitlines():
            row = cells(line) if line.startswith("|") else []
            if len(row) == 3 and "`" in row[2]:
                print(f"{row[0][:60]!r}: {numbers(row[1])}")
        return 0
    errors, checked = check(doc, by_mod, where)
    for e in errors:
        print(e)
    if errors:
        return 1
    print(f"doc-metrics: {checked} constants in DESIGN.md match the source")
    return 0


if __name__ == "__main__":
    sys.exit(main())
