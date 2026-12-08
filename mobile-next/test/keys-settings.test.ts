import * as sheetCopy from "../src/ui/sheetCopy";
import { describe, expect, it, vi } from "vitest";
import * as controlKeys from "../src/controlKeys";
import { stubColors, themeStub } from "./helpers/themeStub";
import { findAll, flat, load, render, textOf, uiDeps } from "./helpers/render";
import * as format from "../src/ui/format";

// Settings › Keys (the IdKeys board, per key set), run as the app's own page: the set chips, the
// count in the header, the preview being the key row, the list's order with its ✕, and Add
// a key with its search, each on the chosen set only. Dragging and the keyboard stay device checks.

function draw(ids: string[], set?: string, edit?: (s: string) => string) {
  const sets = { ...controlKeys.defaultKeySets(), [set ?? "shell"]: ids };
  const updateSettings = vi.fn();
  const handle = { grip: (n: unknown) => n, accessibilityActions: [{ name: "moveUp", label: "Move up" }], onAccessibilityAction: vi.fn() };
  const deps = uiDeps("ios", {
    "expo-router": { useRouter: () => ({ back: vi.fn(), replace: vi.fn(), canGoBack: () => true }), useLocalSearchParams: () => ({ set }) },
    "@/controlKeys": controlKeys,
    "@/runtime": { fleet: { updateSettings }, useApp: () => ({ settings: { keySets: sets } }) },
    "@/ui/Button": { Button: "Button" },
    "@/ui/ControlRow": { ControlRow: "ControlRow", KeyCap: "KeyCap", KeyTip: "KeyTip" },
    "@/ui/Field": { Field: "Field" },
    "@/ui/FilterChip": { FilterChip: "FilterChip" },
    "@/ui/format": format,
    "@/ui/Icon": { Icon: "Icon" },
    "@/ui/ReorderRow": { ReorderRow: (p: { children: (h: unknown) => unknown }) => p.children(handle), useReorder: () => ({ drag: { active: null, slot: 0 }, setDrag: () => {}, scrollEnabled: true }) },
    "@/ui/SaveError": { SaveError: "SaveError" },
    "@/ui/sheetCopy": sheetCopy,
    "@/ui/Screen": { PageHeader: "PageHeader", SectionTitle: "SectionTitle" },
    "@/ui/theme": themeStub,
  });
  const page = load("app/control-keys.tsx", deps, edit) as { default: () => unknown };
  return { tree: render({ type: page.default, props: { children: [] } }), updateSettings, handle, sets };
}
/** What a save of the chosen set's keys sends: every set, that one changed. */
const saved = (sets: controlKeys.KeySets, set: controlKeys.KeySetName, ids: string[]) => ({ keySets: { ...sets, [set]: ids } });
const one = (tree: unknown, type: string) => findAll(tree, (n) => n.type === type);
const pressable = (tree: unknown, label: string) => findAll(tree, (n) => n.type === "Pressable" && n.props.accessibilityLabel === label)[0]!;

describe("Settings › Keys", () => {
  it("the set chips, Shell chosen; counts the set's keys and previews its row", () => {
    const { tree } = draw([...controlKeys.DEFAULT_KEY_SETS.shell]);
    expect(one(tree, "FilterChip").map((n) => [n.props.label, n.props.selected])).toEqual([
      ["Shell", true],
      ["Agent", false],
      ["Full screen", false],
    ]);
    expect(one(tree, "PageHeader")[0]!.props.subtitle).toBe("6 keys · room for 2 more");
    const preview = one(tree, "ControlRow")[0]!;
    expect(preview.props.ids).toEqual(controlKeys.DEFAULT_KEY_SETS.shell);
    // a held key's tip goes to the page, in the hint's place (the KeysTip board)
    expect(typeof preview.props.onTip).toBe("function");
    expect(textOf(tree)).toContain("Hold a key to see what it sends.");
    // a preview: no edit mode from here
    expect(preview.props.onEdit).toBeUndefined();
    const titles = one(tree, "SectionTitle").map((n) => textOf(n));
    expect(titles).toEqual(["Preview", "In the key row · drag ≡ to reorder", "Add a key"]);
  });

  it("a held key's tip (KeysTip): the card in the hint's place, in the flow above the list's caption", () => {
    const tip = { title: "Interrupt", text: "Sends Ctrl+C: stops the running command" };
    const { tree } = draw([...controlKeys.DEFAULT_KEY_SETS.shell], undefined, (s) =>
      s.replace("useState<Tip | null>(null)", `useState<Tip | null>(${JSON.stringify(tip)})`),
    );
    const card = one(tree, "KeyTip");
    expect(card).toHaveLength(1);
    expect(card[0]!.props.tip).toEqual(tip);
    expect(textOf(tree)).not.toContain("Hold a key to see what it sends.");
    // in the preview's section, after the row: not floating over the list's caption
    const preview = findAll(tree, (n) => n.type === "View" && one(n, "ControlRow").length === 1 && one(n, "KeyTip").length === 1).at(-1)!;
    expect(one(preview, "SectionTitle").map((n) => textOf(n))).toEqual(["Preview"]);
  });

  it("opened on a set (`set`), it edits that one, and only that one", () => {
    const { tree, updateSettings, sets } = draw(["esc", "/"], "agent");
    expect(one(tree, "FilterChip").find((n) => n.props.selected)!.props.label).toBe("Agent");
    expect(one(tree, "ControlRow")[0]!.props.ids).toEqual(["esc", "/"]);
    (pressable(tree, "Remove Slash").props.onPress as () => void)();
    expect(updateSettings).toHaveBeenLastCalledWith(saved(sets, "agent", ["esc"]));
    expect(updateSettings.mock.calls[0]![0].keySets.shell).toEqual(controlKeys.DEFAULT_KEY_SETS.shell);
  });

  it("lists the block's keys in order, each removed by its muted ✕ (the IdKeys board, as in edit mode), and moved by its grip or a screen reader", () => {
    const { tree, updateSettings, handle, sets } = draw(["esc", "tab", "ctrl"]);
    const rows = findAll(tree, (n) => typeof n.props.accessibilityLabel === "string" && /position \d of 3$/.test(n.props.accessibilityLabel as string));
    expect(rows.map((r) => r.props.accessibilityLabel)).toEqual(["Escape, Esc, position 1 of 3", "Tab, position 2 of 3", "Control, ⌃, position 3 of 3"]);
    expect((rows[0]!.props.accessibilityActions as { name: string }[]).map((a) => a.name)).toEqual(["moveUp", "remove"]);
    const remove = pressable(tree, "Remove Tab");
    // the Keys board's `.x`: a 28 pt round mark a step over the card, the ✕ in the softer text, 44 to the touch
    expect(one(remove, "Icon")[0]!.props).toMatchObject({ name: "close", color: stubColors.textSoft });
    expect(flat(remove.props.style)).toMatchObject({ width: 28, height: 28, borderRadius: 14, backgroundColor: stubColors.raised });
    expect(remove.props.hitSlop).toBe(8);
    (remove.props.onPress as () => void)();
    expect(updateSettings).toHaveBeenLastCalledWith(saved(sets, "shell", ["esc", "ctrl"]));
    // a screen reader's Remove, and its Move up through the shared reorder row
    const act = (name: string) => (rows[1]!.props.onAccessibilityAction as (e: unknown) => void)({ nativeEvent: { actionName: name } });
    act("remove");
    expect(updateSettings).toHaveBeenCalledTimes(2);
    expect(updateSettings).toHaveBeenLastCalledWith(saved(sets, "shell", ["esc", "ctrl"]));
    act("moveUp");
    expect(handle.onAccessibilityAction).toHaveBeenCalledTimes(1);
  });

  it("each row's Remove names, acts on and sits beside its own key, whatever the list (no stale label after a change)", () => {
    for (const ids of [["tab", "ctrl", "enter", "paste"], ["esc", "enter"], ["paste", "esc", "tab"]]) {
      const { tree, updateSettings, sets } = draw(ids);
      const rows = findAll(tree, (n) => typeof n.props.accessibilityLabel === "string" && / position \d+ of \d+$/.test(n.props.accessibilityLabel as string));
      ids.forEach((id, i) => {
        const k = controlKeys.controlKey(id)!;
        const name = controlKeys.keyName(k);
        expect(rows[i]!.props.accessibilityLabel).toBe(format.spokenLabel(name, k.label, `position ${i + 1} of ${ids.length}`));
        const actions = rows[i]!.props.accessibilityActions as { name: string; label: string }[];
        expect(actions.find((a) => a.name === "remove")!.label).toBe(`Remove ${name}`);
        (pressable(tree, `Remove ${name}`).props.onPress as () => void)();
        expect(updateSettings).toHaveBeenLastCalledWith(saved(sets, "shell", ids.filter((x) => x !== id)));
      });
    }
  });

  it("Add a key: a search field and every key not in the set and never an arrow", () => {
    const { tree, updateSettings, sets } = draw(["esc"]);
    const field = one(tree, "Field")[0]!;
    expect(field.props.label).toBe("Search keys");
    expect(field.props.icon).toBe("search");
    const adds = findAll(tree, (n) => n.type === "Pressable" && String(n.props.accessibilityLabel).startsWith("Add "));
    expect(adds.map((a) => a.props.accessibilityLabel)).not.toContain("Add Up arrow");
    expect(adds.map((a) => a.props.accessibilityLabel)).toContain("Add Paste the clipboard");
    (pressable(tree, "Add Tab").props.onPress as () => void)();
    expect(updateSettings).toHaveBeenLastCalledWith(saved(sets, "shell", ["esc", "tab"]));
  });

  it("a full set says so and adds nothing", () => {
    const { tree } = draw(["esc", "tab", "ctrl", "enter", "paste", "alt", "shift", "ctrl+c"]);
    expect(one(tree, "PageHeader")[0]!.props.subtitle).toBe("8 keys · the row is full");
    expect(one(tree, "SectionTitle").map((n) => textOf(n))).toContain("Add a key · the row is full: remove one first");
    expect(pressable(tree, "Add Shift Tab").props.disabled).toBe(true);
  });
});
