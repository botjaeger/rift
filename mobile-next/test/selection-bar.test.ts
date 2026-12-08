import { describe, expect, it, vi } from "vitest";
import * as selection from "../src/selection";
import { findAll, load, react, render, textOf, uiDeps } from "./helpers/render";

// The one selection bar (the "Redesign: selection" board), run as the app's own SelectionBar: the
// same keys in the same places for block output and a program's screen, the kept "✓ Copied", To
// prompt disabled with its reason, and Android's Back ending the selection. Pixels stay device checks.

function draw(props: Record<string, unknown>, edit?: (s: string) => string) {
  const back: (() => boolean)[] = [];
  const deps = uiDeps("android", { "@/selection": selection });
  // effects run at once, so the Back listener is registered
  deps.react = { ...react, useEffect: (fn: () => void) => void fn() };
  deps["react-native"] = {
    ...(deps["react-native"] as object),
    BackHandler: { addEventListener: (_e: string, fn: () => boolean) => (back.push(fn), { remove: () => {} }) },
  };
  const { SelectionBar } = load("ui/SelectionBar.tsx", deps, edit) as { SelectionBar: (p: object) => unknown };
  const onCancel = vi.fn();
  const tree = render({
    type: SelectionBar,
    props: { selected: "brown f\nox", copied: true, onWord: () => {}, onLine: () => {}, onAll: () => {}, onCancel, children: [], ...props },
  });
  return { tree, back, onCancel };
}
const keys = (tree: unknown) => findAll(tree, (n) => n.type === "Pressable");
const labels = (tree: unknown) => keys(tree).map((n) => n.props.accessibilityLabel);

describe("the selection bar", () => {
  it("has Word, Line, All, To prompt and ✕ in the same places on a block and on a program's screen", () => {
    const block = draw({ of: "block", onPrompt: () => {} }).tree;
    const screen = draw({ of: "screen", promptOff: "This device cannot type here." }).tree;
    const want = ["Word", "Line", "All", "To prompt", "End the selection"];
    expect(labels(block)).toEqual(want);
    expect(labels(screen)).toEqual(want);
    expect(textOf(block)).not.toContain("Screen");
    expect(textOf(block)).toContain("All selects the whole block.");
    expect(textOf(screen)).toContain("All selects the whole screen.");
  });

  it("says ✓ Copied on its first line while the selection is copied, after the screen's note; no live region", () => {
    const copied = draw({ of: "block", onPrompt: () => {} }).tree;
    expect(textOf(copied)).toContain("2 lines · 9 characters✓ Copied");
    // the screen's "Screen held" (the PaneSelectScreen board) stays beside what is copied
    const held = draw({ of: "screen", note: "Screen held" }).tree;
    expect(textOf(held)).toContain("2 lines · 9 charactersScreen held✓ Copied");
    const moving = draw({ of: "screen", copied: false, note: "Lift to copy" }).tree;
    expect(textOf(moving)).toContain("Lift to copy");
    expect(textOf(moving)).not.toContain("Copied");
    expect(findAll(copied, (n) => n.props.accessibilityLiveRegion !== undefined)).toHaveLength(0);
  });

  it("disables To prompt with the reason where it cannot go into a command line", () => {
    const { tree } = draw({ of: "screen", promptOff: "This device cannot type here." });
    const prompt = keys(tree).find((n) => n.props.accessibilityLabel === "To prompt")!;
    expect(prompt.props.disabled).toBe(true);
    expect(prompt.props.accessibilityState).toEqual({ disabled: true });
    expect(prompt.props.accessibilityHint).toBe("This device cannot type here.");
    // the board's one line under the keys; the reason is the disabled key's hint, not more words there
    expect(textOf(tree)).toContain("All selects the whole screen.");
    expect(textOf(tree)).not.toContain("This device cannot type here.");
    const on = draw({ of: "block", onPrompt: () => {}, promptOff: "x" }).tree;
    expect(keys(on).find((n) => n.props.accessibilityLabel === "To prompt")!.props.disabled).toBe(false);
    expect(textOf(on)).not.toContain(" x");
  });

  it("ends the selection on Android's Back, which then does not leave the pane", () => {
    const { back, onCancel } = draw({ of: "block" });
    expect(back).toHaveLength(1);
    expect(back[0]!()).toBe(true);
    expect(onCancel).toHaveBeenCalledOnce();
  });
});

describe("the bar's Word on block output", () => {
  const { selectedText, wordRange } = selection;
  it("widens to the whole words the selection touches", () => {
    const t = "git status\nOn branch main";
    expect(selectedText(t, wordRange(t, { start: 5, end: 7 }))).toBe("status");
    expect(selectedText(t, wordRange(t, { start: 2, end: 16 }))).toBe("git status\nOn branch");
    expect(selectedText(t, wordRange(t, { start: 17, end: 12 }))).toBe("On branch");
    // a caret before a word takes that word
    expect(selectedText(t, wordRange(t, { start: 4, end: 4 }))).toBe("status");
  });
  it("stops at spaces, line breaks and a program's box rules; an edge on a space stays", () => {
    expect(selectedText("a│bc│d", wordRange("a│bc│d", { start: 3, end: 3 }))).toBe("bc");
    expect(selectedText("ab cd", wordRange("ab cd", { start: 2, end: 4 }))).toBe(" cd");
    expect(wordRange("", { start: 0, end: 0 })).toEqual({ start: 0, end: 0 });
    expect(wordRange("ab", { start: -3, end: 99 })).toEqual({ start: 0, end: 2 });
  });
});

describe("the screen's handles", () => {
  it("have 18 pt knobs, taken within 44 pt; All selects the screen", async () => {
    const { readFileSync } = await import("node:fs");
    const core = (f: string) => readFileSync(new URL(`../../crates/rift-mobile/src/${f}`, import.meta.url), "utf8");
    expect(core("render.rs")).toContain("pub const KNOB: f32 = 18.0;");
    expect(core("view.rs")).toContain("const HANDLE_REACH: f32 = 44.0;");
    const st = readFileSync(new URL("../src/ui/StreamTerminal.tsx", import.meta.url), "utf8");
    expect(st).toContain("onAll={() => void term.current?.selectAll()}");
    expect(st).toContain('onWord={() => void term.current?.widen("word")}');
    expect(st).toContain('onLine={() => void term.current?.widen("line")}');
  });
});
