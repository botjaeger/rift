import { describe, expect, it, vi } from "vitest";
import * as controlKeys from "../src/controlKeys";
import { isDoubleTap } from "../src/paneView";
import { stubColors } from "./helpers/themeStub";
import { findAll, flat, load, render, textOf, uiDeps, type Node } from "./helpers/render";

// The key row (the UxKeys board) and its edit mode (the UxKeyEdit board), run as the app's own
// ControlRow and KeyEditor: the nub, the set's keys and the keyboard key in order, the latched and
// locked modifier, a held key opening edit mode, and edit mode's ✕, chips and tray. Pixels, the
// nub's slide and drags stay device checks.

const announce = vi.fn();
const tick = vi.fn();
function deps(edit?: (s: string) => string) {
  const d = uiDeps("ios", {
    "@/controlKeys": controlKeys,
    "@/haptics": { latch: tick },
    "@/paneView": { isDoubleTap },
    "./ArrowNub": { ArrowNub: "ArrowNub" },
    "./Button": { Button: "Button" },
    "./FilterChip": { FilterChip: "FilterChip" },
    "./ReorderRow": {
      ReorderRow: (p: { children: (h: object) => unknown }) => p.children({ accessibilityActions: [], onAccessibilityAction: () => {}, grip: (n: unknown) => n }),
      useReorder: () => ({ drag: { active: null, slot: 0 }, setDrag: () => {}, scrollEnabled: true }),
    },
  });
  d["react-native"] = {
    ...(d["react-native"] as object),
    AccessibilityInfo: { announceForAccessibility: announce },
  };
  return load("ui/ControlRow.tsx", d, edit) as { ControlRow: (p: object) => unknown; KeyEditor: (p: object) => unknown };
}
function draw(props: Record<string, unknown>, edit?: (s: string) => string) {
  const { ControlRow } = deps(edit);
  const onKey = vi.fn();
  const onChar = vi.fn();
  const onMods = vi.fn();
  const tree = render({
    type: ControlRow,
    props: { ids: controlKeys.DEFAULT_KEY_SETS.shell, mods: controlKeys.NO_MODS, disabled: false, onMods, onKey, onChar, onPaste: () => {}, onShowKeyboard: () => {}, children: [], ...props },
  });
  return { tree, onKey, onChar, onMods };
}
const row = (tree: unknown) => findAll(tree, (n) => n.props.accessibilityRole === "toolbar" && n.props.accessibilityLabel === "Keys")[0]!;
const labels = (tree: unknown) =>
  (row(tree).props.children as Node[]).flat().map((n) => (n.type === "ArrowNub" ? "nub" : (n.props.accessibilityLabel as string)));
const byLabel = (tree: unknown, label: string) => findAll(tree, (n) => n.type === "Pressable" && n.props.accessibilityLabel === label)[0]!;
const press = (n: Node) => {
  (n.props.onPressIn as () => void)();
  (n.props.onPress as () => void)();
};

describe("the key row", () => {
  it("is one line: the nub, the set's keys, the keyboard key last", () => {
    expect(labels(draw({}).tree)).toEqual(["nub", "Tab", "Control C, interrupt", "Control R, search history", "Pipe", "Tilde", "Dash", "Show keyboard"]);
    expect(labels(draw({ ids: controlKeys.DEFAULT_KEY_SETS.screen }).tree)).toEqual([
      "nub", "Escape", "Colon", "Control, held for the next key", "Tab", "Q", "Control C, interrupt", "Show keyboard",
    ]);
    // no keys at all: the nub and the keyboard key stay
    expect(labels(draw({ ids: [] }).tree)).toEqual(["nub", "Show keyboard"]);
  });

  it("draws the board's 42 pt keys, 5 pt apart, 9 pt corners; wide keys take 1.35 shares, the keyboard key muted", () => {
    const { tree } = draw({});
    expect(flat(row(tree).props.style)).toMatchObject({ flexDirection: "row", gap: 5, height: 42 });
    const cell = (label: string) => flat(byLabel(tree, label).props.style);
    expect(cell("Tab")).toMatchObject({ height: 42, flexGrow: 1.35 });
    expect(cell("Pipe")).toMatchObject({ height: 42, flexGrow: 1 });
    const face = findAll(byLabel(tree, "Tab"), (n) => n.type === "View")[0]!;
    expect(flat(face.props.style)).toMatchObject({ borderRadius: 9, borderWidth: 1, borderColor: stubColors.hairline, backgroundColor: stubColors.surface });
    expect(findAll(byLabel(tree, "Show keyboard"), (n) => n.type === "Icon")[0]!.props.color).toBe(stubColors.textMuted);
  });

  it("⌃C is one key; a character key types its character; the keyboard key hides the keyboard while it is up", () => {
    const hide = vi.fn();
    const { tree, onKey, onChar } = draw({ onHideKeyboard: hide });
    press(byLabel(tree, "Control C, interrupt"));
    expect(onKey).toHaveBeenCalledWith("ctrl+c");
    press(byLabel(tree, "Pipe"));
    expect(onChar).toHaveBeenCalledWith("|");
    expect(onKey).toHaveBeenCalledTimes(1);
    expect(labels(tree).at(-1)).toBe("Hide keyboard");
    press(byLabel(tree, "Hide keyboard"));
    expect(hide).toHaveBeenCalledTimes(1);
  });

  it("a tap latches a modifier with a tick: filled with the accent, its ink dark (PaneKeysLatched), announced; a locked one is underlined", () => {
    tick.mockClear();
    const ids = controlKeys.DEFAULT_KEY_SETS.screen;
    const off = draw({ ids });
    const ctrl = byLabel(off.tree, "Control, held for the next key");
    expect(ctrl.props.accessibilityState).toMatchObject({ checked: false, selected: false });
    press(ctrl);
    expect(off.onMods).toHaveBeenCalledWith({ ctrl: "once", alt: "off", shift: "off" });
    expect(tick).toHaveBeenCalledTimes(1);
    expect(announce).toHaveBeenLastCalledWith("Control held for the next key");

    const on = draw({ ids, mods: { ctrl: "once", alt: "off", shift: "off" } });
    const lit = byLabel(on.tree, "Control, held for the next key");
    expect(lit.props.accessibilityState).toMatchObject({ checked: true, selected: true });
    const face = findAll(lit, (n) => n.type === "View")[0]!;
    expect(flat(face.props.style)).toMatchObject({ backgroundColor: stubColors.accent, borderColor: stubColors.accent });
    expect(findAll(lit, (n) => n.type === "Icon")[0]!.props.color).toBe(stubColors.onAccent);
    // latched, not locked: no bar
    expect(findAll(lit, (n) => n.type === "View")).toHaveLength(1);
    // the others stay plain
    const esc = findAll(byLabel(on.tree, "Escape"), (n) => n.type === "View")[0]!;
    expect(flat(esc.props.style).backgroundColor).toBe(stubColors.surface);

    const locked = byLabel(draw({ ids, mods: { ctrl: "locked", alt: "off", shift: "off" } }).tree, "Control, held for the next key, locked");
    const bar = findAll(locked, (n) => n.type === "View")[1]!;
    expect(flat(bar.props.style)).toMatchObject({ width: 12, height: 2, backgroundColor: stubColors.onAccent });
  });

  it("in a pane a held key opens edit mode and sends nothing; every key offers Edit keys to a screen reader", () => {
    const onEdit = vi.fn();
    const { tree, onKey } = draw({ onEdit });
    const tab = byLabel(tree, "Tab");
    (tab.props.onPressIn as () => void)();
    (tab.props.onLongPress as () => void)();
    (tab.props.onPress as () => void)();
    expect(onEdit).toHaveBeenCalledTimes(1);
    expect(onKey).not.toHaveBeenCalled();
    for (const label of ["Tab", "Pipe", "Show keyboard"]) {
      const k = byLabel(tree, label);
      expect(k.props.accessibilityActions).toEqual([{ name: "editKeys", label: "Edit keys" }]);
      (k.props.onAccessibilityAction as (e: object) => void)({ nativeEvent: { actionName: "editKeys" } });
    }
    expect(onEdit).toHaveBeenCalledTimes(4);
    // Settings › Keys' preview has no edit mode: a hold shows the tip
    expect(byLabel(draw({}).tree, "Tab").props.accessibilityActions).toBeUndefined();
  });

  it("a disabled row sends nothing", () => {
    const { tree } = draw({ disabled: true });
    for (const label of ["Tab", "Pipe"]) expect(byLabel(tree, label).props.disabled).toBe(true);
    expect(findAll(row(tree), (n) => n.type === "ArrowNub")[0]!.props.disabled).toBe(true);
  });
});

describe("the row's edit mode", () => {
  function edit(inUse: controlKeys.KeySetName, sets = controlKeys.defaultKeySets()) {
    const { KeyEditor } = deps();
    const onSets = vi.fn();
    const onDone = vi.fn();
    const tree = render({ type: KeyEditor, props: { sets, inUse, onSets, onDone, children: [] } });
    return { tree, onSets, onDone };
  }
  const texts = (tree: unknown) => findAll(tree, (n) => n.type === "Text").map((n) => (n.props.children as unknown[]).join(""));

  it("says which set it edits, the one in use chosen; Done ends it", () => {
    const { tree, onDone } = edit("agent");
    expect(texts(tree)).toEqual(expect.arrayContaining(["· drag to move, ✕ to remove"]));
    // the PaneKeyEdit board's head: › in the accent before the set's name in the bright text
    const head = findAll(tree, (n) => n.type === "Text" && n.props.accessibilityRole === "header")[0]!;
    expect(textOf(head)).toBe("› Agent keys");
    expect(flat(head.props.style)).toMatchObject({ color: stubColors.textBright, fontSize: 13 });
    expect(findAll(tree, (n) => n.type === "FilterChip").map((n) => [n.props.label, n.props.selected])).toEqual([
      ["Shell", false],
      ["Agent", true],
      ["Full screen", false],
    ]);
    const done = findAll(tree, (n) => n.type === "Button")[0]!;
    expect(done.props).toMatchObject({ label: "Done", variant: "primary" });
    (done.props.onPress as () => void)();
    expect(onDone).toHaveBeenCalledTimes(1);
  });

  it("a stored id this build does not know is left out, never a crash", () => {
    const sets = { ...controlKeys.defaultKeySets(), shell: ["tab", "no-such-key", "ctrl+c"] };
    expect(controlKeys.validKeySets(sets).shell).toEqual(["tab", "ctrl+c"]); // loading drops it already
    const { tree } = edit("shell", sets);
    const cells = findAll(tree, (n) => n.props.accessible === true && Array.isArray(n.props.accessibilityActions));
    expect(cells.map((n) => n.props.accessibilityLabel)).toEqual(["Tab, 1 of 2", "Interrupt, 2 of 2"]);
  });

  it("every key has its ✕, which saves the set without it; the tray holds every other key, a tap adds it", () => {
    const { tree, onSets } = edit("shell");
    // the ✕ is for the finger (hidden from VoiceOver); the cell's Remove action says it
    const removes = findAll(tree, (n) => n.type === "Pressable" && n.props.accessibilityElementsHidden === true && n.props.importantForAccessibility === "no-hide-descendants");
    expect(removes.length).toBe(6);
    const cells = findAll(tree, (n) => n.props.accessible === true && Array.isArray(n.props.accessibilityActions) && (n.props.accessibilityActions as { name: string }[]).some((a) => a.name === "remove"));
    expect(cells.map((n) => (n.props.accessibilityActions as { name: string; label: string }[]).find((a) => a.name === "remove")!.label)).toEqual(["Remove Tab", "Remove Interrupt", "Remove History", "Remove Pipe", "Remove Tilde", "Remove Dash"]);
    (removes[3]!.props.onPress as () => void)();
    expect(onSets).toHaveBeenLastCalledWith({ ...controlKeys.defaultKeySets(), shell: ["tab", "ctrl+c", "ctrl+r", "~", "-"] });
    const tray = findAll(tree, (n) => n.type === "Pressable" && String(n.props.accessibilityLabel).startsWith("Add "));
    expect(tray.slice(0, 3).map((n) => n.props.accessibilityLabel)).toEqual(["Add Escape", "Add Control D, end of input", "Add Control Z, suspend"]);
    expect(tray.some((n) => n.props.accessibilityLabel === "Add Tab")).toBe(false);
    (tray[0]!.props.onPress as () => void)();
    expect(onSets).toHaveBeenLastCalledWith({ ...controlKeys.defaultKeySets(), shell: [...controlKeys.DEFAULT_KEY_SETS.shell, "esc"] });
  });

  it("a full set adds nothing; an empty set says so", () => {
    const full = { ...controlKeys.defaultKeySets(), shell: ["tab", "ctrl+c", "ctrl+r", "|", "~", "-", "esc", "ctrl+z"] };
    const { tree, onSets } = edit("shell", full);
    (findAll(tree, (n) => n.props.accessibilityLabel === "Add Control D, end of input")[0]!.props.onPress as () => void)();
    expect(onSets).not.toHaveBeenCalled();
    expect(texts(edit("shell", { ...full, shell: [] }).tree)).toContain("No keys: add one from below.");
  });
});
