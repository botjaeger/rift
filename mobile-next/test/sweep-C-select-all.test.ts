import { readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import { findAll, load, react, render, uiDeps } from "./helpers/render";
import { textParts } from "../src/paneView";
import { COPY_SETTLE_MS, lineRange, selectedText, showsOwnCopied, textToCopy, wordRange } from "../src/selection";
import { linkAtOffset, openableLink, textLinks } from "../src/terminal";

// The selection bar's All says "Select all of this block", but in a card it selected only the
// lines the card shows (a failed ./test.sh: its one failure line of six). A field that shows part of
// a block is given the block's whole output (`whole`): All copies and counts that.

type Shown = { selected: string; all: () => void; word: () => void };

function mount(text: string, whole?: string) {
  const copied: string[] = [];
  const shown: Shown[] = [];
  const scope = { show: (s: Shown) => void shown.push(s), clear: () => {} };
  const deps = uiDeps("ios", {
    react: { ...react, useId: () => "field" },
    "react-native": { ...(uiDeps("ios")["react-native"] as object), AccessibilityInfo: { announceForAccessibility: () => {} } },
    "expo-clipboard": { setStringAsync: async (t: string) => void copied.push(t) },
    "@/haptics": { copied: () => {} },
    "@/links": { openLink: () => {} },
    "@/paneView": { textParts, markParts: () => [] },
    "@/terminal": { linkAtOffset, openableLink, textLinks },
    "@/selection": { COPY_SETTLE_MS, lineRange, selectedText, showsOwnCopied, textToCopy, wordRange },
    "./Marked": { partChildren: () => null, useMarkStyle: () => ({ mark: {} }) },
    "./SelectionScope": { useSelectionOwner: () => "o", useSelectionScope: () => scope },
    "./useFlash": { COPIED_MS: 1600 },
  });
  const { SelectableText } = load("ui/SelectableText.tsx", deps) as { SelectableText: (p: object) => unknown };
  const tree = render({ type: SelectableText, props: { text, whole, style: {}, lineHeight: 17, children: [] } });
  const field = findAll(tree, (n) => n.type === "TextInput")[0]!;
  (field.props.ref as { current: unknown }).current = { isFocused: () => true, blur: () => {} };
  const wrap = findAll(tree, (n) => n.type === "View" && n.props.ref !== undefined)[0]!;
  (wrap.props.ref as { current: unknown }).current = { measureInWindow: (f: (...a: number[]) => void) => f(0, 0, 100, 20) };
  const hold = (start: number, end: number) => (field.props.onSelectionChange as (e: object) => void)({ nativeEvent: { selection: { start, end } } });
  return { copied, shown, hold };
}

const settle = async () => {
  await vi.advanceTimersByTimeAsync(COPY_SETTLE_MS + 10);
  await Promise.resolve();
};

describe("the class: All selects the whole block, not the lines a card shows", () => {
  const output = "running 6 tests\nok a\nok b\nFAIL c: expected 2\nok d\nok e\n";
  const line = "FAIL c: expected 2";

  it("a card's line: a hold copies what it selects, All the whole output", async () => {
    vi.useFakeTimers();
    const t = mount(line, output);
    t.hold(0, 4);
    await settle();
    expect(t.copied).toEqual(["FAIL"]);
    t.shown.at(-1)!.all();
    await Promise.resolve();
    await Promise.resolve();
    expect(t.copied.at(-1)).toBe(output);
    expect(t.shown.at(-1)!.selected).toBe(output);
    // the finger moves it again: the lines shown, not the whole block
    t.hold(5, 6);
    await settle();
    expect(t.copied.at(-1)).toBe("c");
    vi.useRealTimers();
  });

  it("a field that shows the whole text (the block sheet, a wrapped output) selects it all as before", async () => {
    vi.useFakeTimers();
    const t = mount(output);
    t.hold(0, 4);
    await settle();
    t.shown.at(-1)!.all();
    await Promise.resolve();
    await Promise.resolve();
    expect(t.copied.at(-1)).toBe(output);
    vi.useRealTimers();
  });

  it("every card field that shows part of a block passes the block's whole output", () => {
    const misses: string[] = [];
    for (const f of ["src/ui/BlockCards.tsx", "src/ui/BlockView.tsx"]) {
      const src = readFileSync(new URL(`../${f}`, import.meta.url), "utf8");
      for (const m of src.matchAll(/<SelectableText\b[^>]*\/>/g)) {
        // the Output field shows its text whole (`text={text}`, the block's output itself)
        if (!m[0].includes("text={text}") && !m[0].includes("whole={block.output}")) misses.push(`${f}: ${m[0]}`);
      }
    }
    expect(misses).toEqual([]);
  });
});
