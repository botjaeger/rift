import { describe, expect, it, vi } from "vitest";
import * as controlKeys from "../src/controlKeys";
import { isDoubleTap } from "../src/paneView";
import { stubColors } from "./helpers/themeStub";
import { findAll, flat, load, render, textOf, uiDeps, type Node } from "./helpers/render";

// The key row (phone plan §4, the Stitch key row), run as the app's own ControlRow: the arrow key,
// the set's keys in six equal slots, fn last; the latched and locked modifier, a held key opening
// the Edit row sheet. Pixels, the arrow key's slide and its pad stay device checks.

const announce = vi.fn();
const tick = vi.fn();
function deps(edit?: (s: string) => string) {
  const d = uiDeps("ios", {
    "@/controlKeys": controlKeys,
    "@/haptics": { latch: tick },
    "@/paneView": { isDoubleTap },
    "./ArrowNub": { ArrowNub: "ArrowNub" },
  });
  d["react-native"] = {
    ...(d["react-native"] as object),
    AccessibilityInfo: { announceForAccessibility: announce },
  };
  return load("ui/ControlRow.tsx", d, edit) as { ControlRow: (p: object) => unknown };
}
function draw(props: Record<string, unknown>, edit?: (s: string) => string) {
  const { ControlRow } = deps(edit);
  const onKey = vi.fn();
  const onChar = vi.fn();
  const onMods = vi.fn();
  const onFn = vi.fn();
  const tree = render({
    type: ControlRow,
    props: { ids: controlKeys.DEFAULT_KEY_SETS.shell, mods: controlKeys.NO_MODS, disabled: false, onMods, onKey, onChar, onFn, onPaste: () => {}, children: [], ...props },
  });
  return { tree, onKey, onChar, onMods, onFn };
}
const row = (tree: unknown) => findAll(tree, (n) => n.props.accessibilityRole === "toolbar" && n.props.accessibilityLabel === "Keys")[0]!;
const cells = (tree: unknown) => (row(tree).props.children as Node[]).flat();
const labels = (tree: unknown) =>
  cells(tree).map((n) => (n.type === "ArrowNub" ? "nub" : n.props.accessibilityElementsHidden ? "empty" : (n.props.accessibilityLabel as string)));
const byLabel = (tree: unknown, label: string) => findAll(tree, (n) => n.type === "Pressable" && n.props.accessibilityLabel === label)[0]!;
const press = (n: Node) => {
  (n.props.onPressIn as (() => void) | undefined)?.();
  (n.props.onPress as () => void)();
};

describe("the key row", () => {
  it("is one line of eight cells: the arrow key, six slots, fn last; a shorter set leaves its slots empty", () => {
    expect(labels(draw({}).tree)).toEqual(["nub", "Escape", "Tab", "Control", "Alt", "Pipe", "Tilde", "All keys"]);
    expect(labels(draw({ ids: controlKeys.DEFAULT_KEY_SETS.agent }).tree)).toEqual(["nub", "Escape", "Control", "Tab", "Slash", "At", "empty", "All keys"]);
    // no keys at all: the arrow key, six empty slots and fn stay where they were
    expect(labels(draw({ ids: [] }).tree)).toEqual(["nub", "empty", "empty", "empty", "empty", "empty", "empty", "All keys"]);
    // more than six stored (never saved so, but an old build's): the first six only, never a seventh cell
    expect(cells(draw({ ids: [...controlKeys.DEFAULT_KEY_SETS.shell, "f5", "f6"] }).tree)).toHaveLength(8);
  });

  it("every cell takes the same share: equal widths at any screen width, never scrolling sideways (4.2)", () => {
    const { tree } = draw({ ids: controlKeys.DEFAULT_KEY_SETS.screen });
    expect(flat(row(tree).props.style)).toMatchObject({ flexDirection: "row", gap: 5, height: 36 });
    const shares = cells(tree).map((n) => {
      const s = flat(typeof n.props.style === "function" ? (n.props.style as (p: object) => unknown)({ pressed: false }) : n.props.style);
      return [s.flexGrow, s.flexShrink, s.flexBasis];
    });
    expect(shares).toHaveLength(8);
    for (const s of shares) expect(s).toEqual([1, 1, 0]);
    expect(findAll(tree, (n) => n.type === "ScrollView")).toHaveLength(0);
  });

  it("keys are flat (no rim), 10 pt corners, the label in mono", () => {
    const { tree } = draw({});
    const face = findAll(byLabel(tree, "Escape"), (n) => n.type === "View")[0]!;
    expect(flat(face.props.style)).toMatchObject({ borderRadius: 10, backgroundColor: stubColors.surface });
    expect(flat(face.props.style).borderWidth ?? 0).toBe(0);
  });

  it("⌃C is one key; a character key types its character; fn opens the panel", () => {
    const { tree, onKey, onChar, onFn } = draw({ ids: ["ctrl+c", "|"] });
    press(byLabel(tree, "Interrupt"));
    expect(onKey).toHaveBeenCalledWith("ctrl+c");
    press(byLabel(tree, "Pipe"));
    expect(onChar).toHaveBeenCalledWith("|");
    expect(onKey).toHaveBeenCalledTimes(1);
    const fn = byLabel(tree, "All keys");
    expect(fn.props.accessibilityRole).toBe("button");
    press(fn);
    expect(onFn).toHaveBeenCalledTimes(1);
    expect(textOf(fn)).toBe("fn");
  });

  it("no keyboard key: fn is the row's only way to other keys (one keyboard button, 4.7)", () => {
    const { tree } = draw({});
    expect(labels(tree)).not.toContain("Show keyboard");
    expect(labels(tree)).not.toContain("Hide keyboard");
    expect(findAll(tree, (n) => n.type === "Icon" && (n.props.name === "keyboard" || n.props.name === "hideKeyboard"))).toHaveLength(0);
  });

  it("a tap latches a modifier with a tick: filled with the accent, its ink dark (PaneKeysLatched), announced; a locked one is underlined", () => {
    tick.mockClear();
    const off = draw({});
    const ctrl = byLabel(off.tree, "Control");
    expect(ctrl.props.accessibilityState).toMatchObject({ checked: false, selected: false });
    press(ctrl);
    expect(off.onMods).toHaveBeenCalledWith({ ctrl: "once", alt: "off", shift: "off" });
    expect(tick).toHaveBeenCalledTimes(1);
    expect(announce).toHaveBeenLastCalledWith("Control held for the next key");

    const on = draw({ mods: { ctrl: "once", alt: "off", shift: "off" } });
    const lit = byLabel(on.tree, "Control");
    expect(lit.props.accessibilityState).toMatchObject({ checked: true, selected: true });
    const face = findAll(lit, (n) => n.type === "View")[0]!;
    expect(flat(face.props.style)).toMatchObject({ backgroundColor: stubColors.accent });
    expect(findAll(lit, (n) => n.type === "Text")[0]!.props.style).toContainEqual({ color: stubColors.onAccent });
    // latched, not locked: no bar
    expect(findAll(lit, (n) => n.type === "View")).toHaveLength(1);
    const esc = findAll(byLabel(on.tree, "Escape"), (n) => n.type === "View")[0]!;
    expect(flat(esc.props.style).backgroundColor).toBe(stubColors.surface);

    const locked = byLabel(draw({ mods: { ctrl: "locked", alt: "off", shift: "off" } }).tree, "Control, locked");
    const bar = findAll(locked, (n) => n.type === "View")[1]!;
    expect(flat(bar.props.style)).toMatchObject({ width: 12, height: 2, backgroundColor: stubColors.onAccent });
  });

  it("a held key opens the Edit row sheet when the finger lifts and sends nothing; every key offers it to a screen reader", () => {
    const onEdit = vi.fn();
    const { tree, onKey } = draw({ onEdit });
    const tab = byLabel(tree, "Tab");
    (tab.props.onPressIn as () => void)();
    (tab.props.onLongPress as () => void)();
    // the sheet waits for the finger to lift
    expect(onEdit).not.toHaveBeenCalled();
    (tab.props.onPressOut as () => void)();
    (tab.props.onPress as () => void)();
    expect(onEdit).toHaveBeenCalledTimes(1);
    expect(onKey).not.toHaveBeenCalled();
    for (const label of ["Tab", "Pipe"]) {
      const k = byLabel(tree, label);
      expect(k.props.accessibilityActions).toEqual([{ name: "editKeys", label: "Edit the key row" }]);
      (k.props.onAccessibilityAction as (e: object) => void)({ nativeEvent: { actionName: "editKeys" } });
    }
    expect(onEdit).toHaveBeenCalledTimes(3);
  });

  it("a disabled row sends nothing; fn still opens the panel", () => {
    const { tree } = draw({ disabled: true });
    for (const label of ["Tab", "Pipe"]) expect(byLabel(tree, label).props.disabled).toBe(true);
    expect(findAll(row(tree), (n) => n.type === "ArrowNub")[0]!.props.disabled).toBe(true);
    expect(byLabel(tree, "All keys").props.disabled).toBeUndefined();
  });
});
