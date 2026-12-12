import { describe, expect, it, vi } from "vitest";
import * as controlKeys from "../src/controlKeys";
import { themeStub } from "./helpers/themeStub";
import { findAll, flat, load, render, textOf, uiDeps } from "./helpers/render";

// The Edit row sheet (phone plan §4, the Stitch Edit row render), run as the app's own sheet: the
// slots (the arrow key, six, fn), "6 of 6 · Row is full" and Reset, the switch "Key row with the
// keyboard closed", the palette with the row's keys tinted; a tap adds or takes out, a seventh is
// refused with a message. Each change is saved at once, to the chosen set only.

function draw(ids: string[], set?: string, opts: { keyRowClosed?: boolean } = {}) {
  const sets = { ...controlKeys.defaultKeySets(), [set ?? "shell"]: ids };
  const updateSettings = vi.fn();
  const announce = vi.fn();
  const deps = uiDeps("ios", {
    "expo-router": { useRouter: () => ({ back: vi.fn(), replace: vi.fn(), canGoBack: () => true }), useLocalSearchParams: () => ({ set }) },
    "@/controlKeys": controlKeys,
    "@/runtime": { fleet: { updateSettings }, useApp: () => ({ settings: { keySets: sets, keyRowClosed: opts.keyRowClosed ?? true } }) },
    "@/ui/Button": { Button: "Button" },
    "@/ui/ControlRow": { KeyCap: "KeyCap" },
    "@/ui/Icon": { Icon: "Icon" },
    "@/ui/Rows": { RowCard: "RowCard", Segmented: "Segmented", SwitchRow: "SwitchRow" },
    "@/ui/SaveError": { SaveError: "SaveError" },
    "@/ui/Screen": { SectionTitle: "SectionTitle" },
    "@/ui/SheetFrame": { SheetFrame: "SheetFrame" },
    "@/ui/useToast": { Toast: "Toast" },
    "@/ui/theme": themeStub,
  });
  deps["react-native"] = { ...(deps["react-native"] as object), AccessibilityInfo: { announceForAccessibility: announce } };
  const page = load("app/control-keys.tsx", deps) as { default: () => unknown };
  return { tree: render({ type: page.default, props: { children: [] } }), updateSettings, announce, sets };
}
const saved = (sets: controlKeys.KeySets, set: controlKeys.KeySetName, ids: string[]) => ({ keySets: { ...sets, [set]: ids } });
const all = (tree: unknown, type: string) => findAll(tree, (n) => n.type === type);
const pressable = (tree: unknown, label: string) => findAll(tree, (n) => n.type === "Pressable" && n.props.accessibilityLabel === label)[0]!;
const slots = (tree: unknown) => findAll(tree, (n) => n.props.accessibilityRole === "list")[0]!;

describe("the Edit row sheet", () => {
  it("Key row · Shell and Done (R2); from a pane no set picker, from Settings the sets' segmented control", () => {
    const fromPane = draw([...controlKeys.DEFAULT_KEY_SETS.shell], "shell").tree;
    const frame = all(fromPane, "SheetFrame")[0]!;
    expect(frame.props.title).toBe("Key row · Shell");
    expect(frame.props.done).toBeUndefined();
    expect(all(fromPane, "Segmented")).toHaveLength(0);
    expect(all(draw([...controlKeys.DEFAULT_KEY_SETS.agent], "agent").tree, "SheetFrame")[0]!.props.title).toBe("Key row · Claude");
    const fromSettings = draw([...controlKeys.DEFAULT_KEY_SETS.shell]).tree;
    const seg = all(fromSettings, "Segmented")[0]!;
    expect((seg.props.options as { label: string }[]).map((o) => o.label)).toEqual(["Shell", "Claude", "Full screen"]);
    expect(seg.props.value).toBe("shell");
  });

  it("the slots: the arrow key first, six slots, fn fixed last; a full row says 6 of 6 · Row is full", () => {
    const { tree } = draw([...controlKeys.DEFAULT_KEY_SETS.shell], "shell");
    const cells = (slots(tree).props.children as { props: { accessibilityLabel?: string } }[]).flat();
    expect(cells.map((c) => c.props.accessibilityLabel)).toEqual([
      "Arrows, always first",
      "Escape, 1 of 6",
      "Tab, 2 of 6",
      "Control, 3 of 6",
      "Alt, 4 of 6",
      "Pipe, 5 of 6",
      "Tilde, 6 of 6",
      "fn, always last",
    ]);
    expect(textOf(tree)).toContain("6 of 6 · Row is full");
    // every slot's key carries its ✕
    expect(findAll(slots(tree), (n) => n.type === "Icon" && n.props.name === "close")).toHaveLength(6);
    // a shorter set: empty slots, the room said
    const short = draw(["esc", "tab"], "shell").tree;
    expect((slots(short).props.children as unknown[]).flat()).toHaveLength(8);
    expect(textOf(short)).toContain("2 of 6 · Room for 4 more");
  });

  it("a tap on a slot takes its key out; a palette key goes in at the end; the row's own are tinted", () => {
    const { tree, updateSettings, sets } = draw(["esc", "tab"], "shell");
    (pressable(tree, "Tab, 2 of 6").props.onPress as () => void)();
    expect(updateSettings).toHaveBeenLastCalledWith(saved(sets, "shell", ["esc"]));
    (pressable(tree, "Pipe").props.onPress as () => void)();
    expect(updateSettings).toHaveBeenLastCalledWith(saved(sets, "shell", ["esc", "tab", "|"]));
    (pressable(tree, "Escape, in the row").props.onPress as () => void)();
    expect(updateSettings).toHaveBeenLastCalledWith(saved(sets, "shell", ["tab"]));
    const inRow = findAll(pressable(tree, "Tab, in the row"), (n) => n.type === "KeyCap")[0]!;
    expect(inRow.props.ground).toBe(themeStub.useColors().tints.accentBadge);
    const out = findAll(pressable(tree, "Pipe"), (n) => n.type === "KeyCap")[0]!;
    expect(out.props.ground).toBe(themeStub.useColors().surface);
  });

  it("a seventh key is refused with a message, nothing saved; the keys not in a full row are dimmed (4.5)", () => {
    const { tree, updateSettings, announce } = draw([...controlKeys.DEFAULT_KEY_SETS.shell], "shell");
    const f5 = pressable(tree, "F5");
    expect(flat(f5.props.style)).toMatchObject({ opacity: 0.4 });
    (f5.props.onPress as () => void)();
    expect(updateSettings).not.toHaveBeenCalled();
    expect(announce).toHaveBeenCalledWith(controlKeys.ROW_FULL);
  });

  it("Reset brings the set's own keys back; it is off while they are", () => {
    const shell = controlKeys.DEFAULT_KEY_SETS.shell;
    expect(all(draw([...shell], "shell").tree, "Button")[0]!.props.disabled).toBe(true);
    const { tree, updateSettings, sets } = draw(["q"], "shell");
    const reset = all(tree, "Button")[0]!;
    expect(reset.props.label).toBe("Reset");
    expect(reset.props.disabled).toBe(false);
    (reset.props.onPress as () => void)();
    expect(updateSettings).toHaveBeenLastCalledWith(saved(sets, "shell", [...shell]));
  });

  it("the switch Key row with the keyboard closed saves to settings", () => {
    const { tree, updateSettings } = draw([...controlKeys.DEFAULT_KEY_SETS.shell], "shell", { keyRowClosed: true });
    const sw = all(tree, "SwitchRow")[0]!;
    expect(sw.props.label).toBe("Key row with the keyboard closed");
    expect(sw.props.value).toBe(true);
    (sw.props.onChange as (on: boolean) => void)(false);
    expect(updateSettings).toHaveBeenLastCalledWith({ keyRowClosed: false });
  });

  it("the palette holds every key a row can hold, once, grouped", () => {
    const { tree } = draw([], "shell");
    expect(all(tree, "SectionTitle").map((n) => textOf(n))).toEqual(controlKeys.ROW_PALETTE.map((g) => g.title));
  });
});
