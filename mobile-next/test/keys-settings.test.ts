import { describe, expect, it, vi } from "vitest";
import * as controlKeys from "../src/controlKeys";
import * as settingsText from "../src/ui/settingsText";
import { stubColors, themeStub } from "./helpers/themeStub";
import { findAll, flat, load, render, textOf, uiDeps } from "./helpers/render";

// Settings › Keys (the SettingsKeys boards), run as the app's own page: the three rows' control, the
// slots (the arrow key, six, fn), what a tap does now and Reset, the switch, the palette. A tap adds
// or takes out, a seventh is refused with a message. Each change is saved at once, to the chosen set only.

function draw(ids: string[], set?: string, opts: { keyRowClosed?: boolean } = {}) {
  const sets = { ...controlKeys.defaultKeySets(), [set ?? "shell"]: ids };
  const updateSettings = vi.fn();
  const announce = vi.fn();
  const deps = uiDeps("ios", {
    "expo-router": { useLocalSearchParams: () => ({ set }) },
    "@/controlKeys": controlKeys,
    "@/runtime": { fleet: { updateSettings }, useApp: () => ({ settings: { keySets: sets, keyRowClosed: opts.keyRowClosed ?? true } }) },
    "@/ui/Button": { Button: "Button" },
    "@/ui/ControlRow": { KeyCap: "KeyCap" },
    "@/ui/Icon": { Icon: "Icon" },
    "@/ui/Rows": { PageGroup: "PageGroup", RowCard: "RowCard", Segmented: "Segmented", SettingsPage: "SettingsPage", SwitchRow: "SwitchRow" },
    "@/ui/SaveError": { SaveError: "SaveError" },
    "@/ui/settingsText": settingsText,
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

describe("Settings › Keys", () => {
  it("is a page with the three rows' control; a pane opens it on its own row", () => {
    const { tree } = draw([...controlKeys.DEFAULT_KEY_SETS.shell]);
    expect(all(tree, "SettingsPage")[0]!.props.title).toBe("Keys");
    const seg = all(tree, "Segmented")[0]!;
    expect((seg.props.options as { label: string }[]).map((o) => o.label)).toEqual(["Shell", "Claude", "Full screen"]);
    expect(seg.props.value).toBe("shell");
    expect(all(draw([...controlKeys.DEFAULT_KEY_SETS.agent], "agent").tree, "Segmented")[0]!.props.value).toBe("agent");
  });

  it("the slots: the arrow key first, six places, fn last; a full row says so", () => {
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
    expect(textOf(tree)).toContain("Row is full. Tap a key to take it out.");
    // a tap takes a key out: no ✕ of its own
    expect(findAll(slots(tree), (n) => n.type === "Icon").map((n) => n.props.name)).toEqual(["arrows"]);
    const short = draw(["esc", "tab"], "shell").tree;
    const places = (slots(short).props.children as { props: { accessibilityLabel?: string; style?: unknown } }[]).flat();
    expect(places).toHaveLength(8);
    expect(places.slice(3, 7).map((c) => c.props.accessibilityLabel)).toEqual(["Place 3, empty", "Place 4, empty", "Place 5, empty", "Place 6, empty"]);
    expect(flat(places[3]!.props.style).backgroundColor).toBe(stubColors.sheet);
    expect(textOf(short)).toContain("Room for 4 more. Tap a key below.");
  });

  it("a tap on a slot takes its key out; a palette key goes in at the end; the row's own are in the accent", () => {
    const { tree, updateSettings, sets } = draw(["esc", "tab"], "shell");
    (pressable(tree, "Tab, 2 of 6").props.onPress as () => void)();
    expect(updateSettings).toHaveBeenLastCalledWith(saved(sets, "shell", ["esc"]));
    (pressable(tree, "Pipe").props.onPress as () => void)();
    expect(updateSettings).toHaveBeenLastCalledWith(saved(sets, "shell", ["esc", "tab", "|"]));
    (pressable(tree, "Escape, in the row").props.onPress as () => void)();
    expect(updateSettings).toHaveBeenLastCalledWith(saved(sets, "shell", ["tab"]));
    const inRow = all(pressable(tree, "Tab, in the row"), "KeyCap")[0]!;
    expect(inRow.props).toMatchObject({ ground: stubColors.surface, color: stubColors.accent });
    const out = all(pressable(tree, "Pipe"), "KeyCap")[0]!;
    expect(out.props).toMatchObject({ ground: stubColors.sheet, color: stubColors.textBright });
  });

  it("a seventh key is refused with a message, nothing saved", () => {
    const { tree, updateSettings, announce } = draw([...controlKeys.DEFAULT_KEY_SETS.shell], "shell");
    (pressable(tree, "F5").props.onPress as () => void)();
    expect(updateSettings).not.toHaveBeenCalled();
    expect(announce).toHaveBeenCalledWith(controlKeys.ROW_FULL);
  });

  it("Reset brings the set's own keys back; it is off while they are", () => {
    const shell = controlKeys.DEFAULT_KEY_SETS.shell;
    expect(all(draw([...shell], "shell").tree, "Button")[0]!.props.disabled).toBe(true);
    const { tree, updateSettings, sets } = draw(["q"], "shell");
    const reset = all(tree, "Button")[0]!;
    expect(reset.props).toMatchObject({ label: "Reset", variant: "text", disabled: false });
    (reset.props.onPress as () => void)();
    expect(updateSettings).toHaveBeenLastCalledWith(saved(sets, "shell", [...shell]));
  });

  it("Show with keyboard closed saves to settings", () => {
    const { tree, updateSettings } = draw([...controlKeys.DEFAULT_KEY_SETS.shell], "shell", { keyRowClosed: true });
    const sw = all(tree, "SwitchRow")[0]!;
    expect(sw.props).toMatchObject({ label: "Show with keyboard closed", value: true });
    (sw.props.onChange as (on: boolean) => void)(false);
    expect(updateSettings).toHaveBeenLastCalledWith({ keyRowClosed: false });
  });

  it("the palette holds every key a row can hold, once, grouped", () => {
    const { tree } = draw([], "shell");
    expect(all(tree, "PageGroup").map((n) => n.props.title).filter(Boolean)).toEqual(controlKeys.ROW_PALETTE.map((g) => g.title));
    const ids = controlKeys.ROW_PALETTE.flatMap((g) => [...g.ids]);
    expect(new Set(ids).size).toBe(ids.length);
    expect(all(tree, "KeyCap")).toHaveLength(ids.length);
  });
});
