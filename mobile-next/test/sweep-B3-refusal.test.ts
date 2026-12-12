import { readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import { stubColors } from "./helpers/themeStub";
import { findAll, flat, load, render, uiDeps, type Node } from "./helpers/render";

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
      "@/paneView": { programMark: () => ({ logo: null }) },
      "@/topBar": { chipWords: () => [] },
      "./AgentLogo": { AgentLogo: "AgentLogo" },
      "./StatusMark": { WaitCursor: "WaitCursor" },
    }),
  },
) as { PaneHeader: (p: object) => unknown };

function header(hostDot: string, state: string) {
  const onRetry = vi.fn();
  const onRefused = vi.fn();
  const tree = render({
    type: PaneHeader,
    props: {
      host: "MacBook Pro",
      hostDot,
      conn: { live: false, label: `MacBook Pro · ${state}`, trying: false, state },
      need: 0,
      onBack: vi.fn(),
      onHost: vi.fn(),
      onRetry,
      onRefused,
      onSearch: vi.fn(),
      searching: false,
      onMore: vi.fn(),
      moreExpanded: false,
      rowOne: true,
      pill: null,
      chips: null,
      children: [],
    },
  }) as Node;
  const pill = findAll(tree, (n) => n.type === "Pressable" && n.props.accessibilityLabel === `MacBook Pro · ${state}`)[0]!;
  return { pill, onRetry, onRefused };
}

describe("a refusal on the pane's top bar (sweep B)", () => {
  it("reads red on its tint, and a tap opens the Connection page instead of trying again", () => {
    const { pill, onRetry, onRefused } = header("error", "Key mismatch");
    expect(flat(pill.props.style)).toMatchObject({ backgroundColor: stubColors.tints.errorBadge });
    const words = findAll(pill, (n) => n.type === "Text").map((t) => flat(t.props.style).color);
    expect(new Set(words)).toEqual(new Set([stubColors.error]));
    (pill.props.onPress as () => void)();
    expect(onRefused).toHaveBeenCalledTimes(1);
    expect(onRetry).not.toHaveBeenCalled();
  });
  it("a computer still out of reach stays amber and a tap tries again (Top bar · Offline)", () => {
    const { pill, onRetry, onRefused } = header("textDim", "Can’t reach");
    expect(flat(pill.props.style)).toMatchObject({ backgroundColor: stubColors.tints.warningBadge });
    (pill.props.onPress as () => void)();
    expect(onRetry).toHaveBeenCalledTimes(1);
    expect(onRefused).not.toHaveBeenCalled();
  });
  it("the pane hands its Connection page to the bar", () => {
    expect(src("app/host/[key]/pane/[id].tsx")).toContain("onRefused={details}");
  });
});
