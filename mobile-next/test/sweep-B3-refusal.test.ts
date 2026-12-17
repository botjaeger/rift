import { readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import { stubColors } from "./helpers/themeStub";
import { findAll, flat, load, render, textOf, uiDeps, type Node } from "./helpers/render";

// Sweep B (2026-12-11), class "A refusal shown as unreachable": the pane's row 1 drew a refusal
// ("MacBook Pro · Key mismatch") in the amber of a computer still being tried, and its tap tried
// again, which a refusal never answers. Home, Computers and the Connection page say it in red.

const src = (p: string) => readFileSync(new URL(`../src/${p}`, import.meta.url), "utf8");

const { PaneHeader } = load(
  "ui/TabBar.tsx",
  {
    ...uiDeps("ios", {
      "react-native-gesture-handler": { Directions: {}, useFlingGesture: () => ({}), useCompetingGestures: () => ({}), GestureDetector: "GestureDetector" },
      "@/haptics": { tabEdge: () => {} },
      "@/topBar": { BRANCH_MIN: 64, chipWords: () => [] },
      "./ProgramMark": { ProgramMark: "ProgramMark" },
    }),
  },
) as { PaneHeader: (p: object) => unknown };

function header(refused: boolean, label: string) {
  const onRetry = vi.fn();
  const onRefused = vi.fn();
  const tree = render({
    type: PaneHeader,
    props: { conn: { live: false, label }, refused, connecting: false, need: 0, onBack: vi.fn(), onTabs: vi.fn(), onRetry, onRefused, onSearch: vi.fn(), searching: false, onMore: vi.fn(), moreExpanded: false, pill: null, chips: null, children: [] },
  }) as Node;
  const words = findAll(tree, (n) => n.type === "Text" && textOf(n) === label)[0]!;
  const button = (name: string) => findAll(tree, (n) => n.type === "Pressable" && n.props.accessibilityLabel === name)[0];
  return { words, button, onRetry, onRefused };
}

describe("a refusal on the pane's top bar (sweep B)", () => {
  it("reads red, and its button opens the Connection page instead of trying again", () => {
    const { words, button, onRetry, onRefused } = header(true, "MacBook Pro · Key mismatch");
    expect(flat(words.props.style).color).toBe(stubColors.error);
    expect(button("Try again")).toBeUndefined();
    (button("Connection")!.props.onPress as () => void)();
    expect(onRefused).toHaveBeenCalledTimes(1);
    expect(onRetry).not.toHaveBeenCalled();
  });
  it("a computer still out of reach is no error, and its button tries again", () => {
    const { words, button, onRetry, onRefused } = header(false, "MacBook Pro is offline");
    expect(flat(words.props.style).color).toBe(stubColors.textBright);
    (button("Try again")!.props.onPress as () => void)();
    expect(onRetry).toHaveBeenCalledTimes(1);
    expect(onRefused).not.toHaveBeenCalled();
  });
  it("the pane hands its Connection page to the bar", () => {
    expect(src("app/host/[key]/pane/[id].tsx")).toContain("onRefused={details}");
  });
});
