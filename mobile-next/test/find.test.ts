import { describe, expect, it, vi } from "vitest";
import * as find from "../src/find";
import { findCountLabel, findCountSpoken, findQueryOf } from "../src/find";
import { stubColors, themeStub } from "./helpers/themeStub";
import { findAll, flat, load, render, textOf, uiDeps, type Node } from "./helpers/render";

describe("the Find bar (Stitch top-bar-find)", () => {
  const { FindBar } = load("ui/FindBar.tsx", uiDeps("ios", { "@/find": find, "./Screen": { glyph: (_m: number, sf: number) => sf } })) as { FindBar: (p: object) => unknown };
  const draw = (p: object) => {
    const fns = { onChange: vi.fn(), onStep: vi.fn(), onDone: vi.fn() };
    return { tree: render({ type: FindBar, props: { query: "build", found: { count: 12, current: 12 }, ...fns, ...p, children: [] } }) as Node, ...fns };
  };
  const byLabel = (tree: Node, label: string) => findAll(tree, (n) => n.props.accessibilityLabel === label)[0]!;
  it("the field with its count, ↑ ↓ and Done: accent words, no fill (R2)", () => {
    const { tree } = draw({});
    expect(findAll(tree, (n) => n.type === "TextInput")).toHaveLength(1);
    const glass = findAll(tree, (n) => n.type === "Icon" && n.props.name === "search")[0]!;
    expect(glass.props.color).toBe(stubColors.textMuted);
    expect(textOf(tree)).toContain("12/12");
    expect(byLabel(tree, "12 of 12 matches")).toBeDefined();
    const done = byLabel(tree, "Done");
    expect(flat(done.props.style).backgroundColor).toBeUndefined();
    const words = findAll(done, (n) => n.type === "Text")[0]!;
    expect(flat(words.props.style).color).toBe(stubColors.accent);
  });
  it("↑ is the previous match, ↓ the next, Return the previous; Done closes", () => {
    const t = draw({});
    (byLabel(t.tree, "Previous match").props.onPress as () => void)();
    (byLabel(t.tree, "Next match").props.onPress as () => void)();
    const input = findAll(t.tree, (n) => n.type === "TextInput")[0]!;
    (input.props.onSubmitEditing as () => void)();
    expect(t.onStep.mock.calls).toEqual([[-1], [1], [-1]]);
    (byLabel(t.tree, "Done").props.onPress as () => void)();
    expect(t.onDone).toHaveBeenCalledOnce();
  });
  it("a ✕ in the field clears it, 44 pt high; an empty field has none", () => {
    const t = draw({});
    const clear = byLabel(t.tree, "Clear");
    expect(flat(clear.props.style).height).toBe(44);
    (clear.props.onPress as () => void)();
    expect(t.onChange).toHaveBeenCalledExactlyOnceWith("");
    expect(t.onDone).not.toHaveBeenCalled();
    expect(byLabel(draw({ query: "", found: null }).tree, "Clear")).toBeUndefined();
  });
  it("at the accessibility text sizes the field takes a line of its own", () => {
    const field = (stacked: boolean) => {
      const m = load("ui/FindBar.tsx", uiDeps("ios", { "@/find": find, "./theme": { ...themeStub, useStacked: () => stacked } })) as { FindBar: (p: object) => unknown };
      const tree = render({ type: m.FindBar, props: { query: "build", found: null, children: [] } }) as Node;
      const row = (tree.props.children as Node[])[0]!;
      return [flat(row.props.style).flexWrap, flat((row.props.children as Node[])[0]!.props.style)] as const;
    };
    expect(field(false)).toMatchObject([undefined, { flex: 1 }]);
    const [wrap, wide] = field(true);
    expect([wrap, wide.width, wide.flex]).toEqual(["wrap", "100%", undefined]);
  });
  it("no match: 0/0, the arrows off", () => {
    const { tree, onStep } = draw({ query: "zzz", found: { count: 0, current: 0 } });
    expect(textOf(tree)).toContain("0/0");
    const up = byLabel(tree, "Previous match");
    expect(up.props.disabled).toBe(true);
    expect(byLabel(tree, "No matches")).toBeDefined();
    expect(onStep).not.toHaveBeenCalled();
  });
});

describe("Find's count (phone plan §5, the Stitch Find render)", () => {
  it("says the current match of the count, 0/0 when nothing matches, nothing while nothing is typed", () => {
    expect(findCountLabel("code", { count: 6, current: 2 })).toBe("2/6");
    expect(findCountLabel("code", { count: 0, current: 0 })).toBe("0/0");
    expect(findCountLabel("code", null)).toBe("0/0");
    expect(findCountLabel("", { count: 6, current: 2 })).toBe("");
  });

  it("never shows a current match past the count or before the first (an answer from before the last keystroke)", () => {
    expect(findCountLabel("c", { count: 3, current: 9 })).toBe("3/3");
    expect(findCountLabel("c", { count: 3, current: 0 })).toBe("1/3");
  });

  it("speaks it in words", () => {
    expect(findCountSpoken("code", { count: 6, current: 2 })).toBe("2 of 6 matches");
    expect(findCountSpoken("code", { count: 1, current: 1 })).toBe("1 of 1 match");
    expect(findCountSpoken("code", { count: 0, current: 0 })).toBe("No matches");
    expect(findCountSpoken("", null)).toBe("");
  });

  it("starts a selection's Find with its first line, trimmed", () => {
    expect(findQueryOf("  cargo build \nsecond line")).toBe("cargo build");
    expect(findQueryOf("\n\n")).toBe("");
    expect(findQueryOf("one")).toBe("one");
  });
});
