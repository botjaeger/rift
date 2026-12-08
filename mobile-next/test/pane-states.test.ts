import { readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import { stubColors } from "./helpers/themeStub";
import { findAll, flat, load, render, textOf, uiDeps, type Node } from "./helpers/render";

// The pane's states against the pane boards (batch 3 of the phone redesign): the loading cards,
// the search in the header's place, a computer not paired, the selection bar, the composer's
// outbox and notes, the table output's Raw chip, the header on its side. Pixels stay device checks
// (the sim captures in the harness).

const src = (p: string) => readFileSync(new URL(`../src/${p}`, import.meta.url), "utf8");
const pane = src("app/host/[key]/pane/[id].tsx");
const composer = src("ui/Composer.tsx");

describe("the loading cards (PaneLoading)", () => {
  const deps = uiDeps("ios", { "./Button": { Button: "Button" }, "./StatusMark": { WaitCursor: "WaitCursor" } });
  const { BlockSkeleton } = load("ui/PaneLoading.tsx", {
    ...deps,
    "react-native": { ...(deps["react-native"] as object), Animated: { View: "Animated.View", Value: class {} }, AccessibilityInfo: { announceForAccessibility: () => {}, isReduceMotionEnabled: () => Promise.resolve(false), addEventListener: () => ({ remove() {} }) }, Easing: {} },
  }) as { BlockSkeleton: (p: object) => unknown };
  it("four cards from the top, 84 / 120 / 70 / 110 pt, each fainter, on the surface with its line", () => {
    const tree = render({ type: BlockSkeleton, props: { children: [] } }) as Node;
    expect(flat(tree.props.style).justifyContent).toBeUndefined();
    const cards = tree.props.children[0] as Node[];
    expect(cards.map((c) => [flat(c.props.style).height, flat(c.props.style).opacity])).toEqual([
      [84, 1],
      [120, 0.8],
      [70, 0.6],
      [110, 0.4],
    ]);
    expect(flat(cards[0]!.props.style)).toMatchObject({ marginHorizontal: 6, marginTop: 6, backgroundColor: stubColors.surface, borderColor: stubColors.hairline });
  });
});

describe("the search in the header's place (PaneSearch, PaneSearchEmpty)", () => {
  it("hides the header while searching: the field and its ✕, the count under them, no command line", () => {
    expect(pane).toContain("{searching !== null ? null : <PaneHeader");
    expect(pane).toContain('accessibilityLabel="Close search"');
    expect(pane).toContain("searchClose: { width: 42, height: 42, borderRadius: 21, backgroundColor: colors.raised,");
    expect(pane).toContain("{searching === null ? dockedFooter : null}");
    expect(pane).toContain("searchCount: { fontFamily: ui(400), color: colors.textMuted, fontSize: 12.5, lineHeight: 17, paddingHorizontal: 20 },");
  });
  it("no match: one line, centred in the page", () => {
    expect(pane).toMatch(/<View style=\{styles\.blank\}>\s*<Text style=\{styles\.noMatch\}[^>]*>\s*No block holds “\{searching\.trim\(\)\}”\./);
  });
});

describe("a pane whose computer is not paired (PaneNotPaired)", () => {
  it("says so in the page's middle with Pair a computer, the switcher holding no tab", () => {
    expect(pane).toMatch(/This computer is not paired\.\s*<\/Text>\s*<Button\s*label="Pair a computer"\s*variant="primary"\s*size="small"/);
    expect(pane).toContain('onPress={() => router.push("/scan")}');
    expect(pane).toContain('title="—"');
  });
});

describe("the view-only line (PaneViewOnly)", () => {
  it("sits in the command line's pill, the chips over it", () => {
    expect(pane).toMatch(/viewOnly: \{\s*marginHorizontal: 12,\s*marginTop: 2,\s*paddingVertical: 12,\s*paddingHorizontal: 14,\s*borderRadius: 22,/);
    expect(pane).toContain("{operate ? null : chipRow}");
  });
});

describe("the selection bar (PaneSelect)", () => {
  const { SelectionBar } = load("ui/SelectionBar.tsx", uiDeps("ios", { "@/selection": { countLabel: () => "2 lines · 61 characters", selectionCount: () => 0 } })) as {
    SelectionBar: (p: object) => unknown;
  };
  it("edge to edge on the sheet's ground under a line; small buttons, To prompt in the accent, the round ✕", () => {
    const tree = render({ type: SelectionBar, props: { selected: "x", copied: true, of: "block", onWord: vi.fn(), onLine: vi.fn(), onAll: vi.fn(), onPrompt: vi.fn(), onCancel: vi.fn(), children: [] } }) as Node;
    expect(flat(tree.props.style)).toMatchObject({ borderTopWidth: 1, borderTopColor: stubColors.hairline, backgroundColor: stubColors.sheet, paddingHorizontal: 12 });
    const keys = findAll(tree, (n) => n.type === "Pressable");
    expect(flat(keys[0]!.props.style)).toMatchObject({ height: 34, borderRadius: 8, backgroundColor: stubColors.surface });
    const prompt = keys.find((k) => k.props.accessibilityLabel === "To prompt")!;
    expect(flat(findAll(prompt, (n) => n.type === "Text")[0]!.props.style).color).toBe(stubColors.accent);
    const end = keys.find((k) => k.props.accessibilityLabel === "End the selection")!;
    expect(flat(end.props.style)).toMatchObject({ width: 34, borderRadius: 17, backgroundColor: stubColors.raised });
    expect(textOf(tree)).toContain("2 lines · 61 characters✓ Copied");
  });
});

describe("the command line's states", () => {
  it("what waits to send is a card over the chips (PaneOutbox): 44 pt rows, the amber cursor, ✕ to take it back", () => {
    expect(composer.indexOf("{waitingOut.length > 0 ? (")).toBeLessThan(composer.indexOf("{completions ?? (chips ?"));
    expect(composer).toContain("outRow: { flexDirection: \"row\", alignItems: \"center\", gap: 12, minHeight: 44, paddingVertical: 8, paddingHorizontal: 14 },");
    expect(composer).toContain("outCursor: { width: 8, height: 15, borderRadius: 1, backgroundColor: colors.warning },");
  });
  it("a note between the chips and the line, 20 pt in: errors red, one line amber, sending dim with the line dimmed", () => {
    const at = (s: string) => composer.indexOf(s);
    expect(at("{completions ?? (chips ?")).toBeLessThan(at("{shownError ? <ErrorText style={styles.note}>"));
    expect(composer).toContain('<Note tone="amber" style={styles.note}>');
    expect(composer).toContain("{queued.walking ? <Note style={styles.note}>Sending to the computer…</Note> : null}");
    expect(composer).toContain("((waiting && !offlineBox) || queued.walking) && styles.waiting");
    expect(composer).toContain("note: { paddingHorizontal: 8 },");
  });
  it("connected but the pane not sent yet, the line waits too; only out of reach does a message queue (PaneTakingLonger, PaneOutbox)", () => {
    expect(pane).toContain("waiting={waitingForPane}");
    expect(composer).toContain("const offlineBox = waiting && !online && running !== null;");
  });
  it("a note or an error takes the completions' place: the chips stay over it (PaneMultiline, PaneErr*)", () => {
    expect(composer).toContain("const typing = suggesting(draft, focused) && !agent && note === null && shownError === null;");
  });
  it("a token stands out in the line (PaneAttachToken): mono in the accent on its tint", () => {
    expect(composer).toContain("value={tokenParts ? undefined : draft}");
    expect(composer).toContain("token: { fontFamily: mono, color: colors.accent, backgroundColor: colors.tints.accentBadge },");
  });
});

describe("the header on its side (PaneLandscape)", () => {
  const { PaneHeader } = load(
    "ui/TabBar.tsx",
    uiDeps("ios", {
      "react-native-gesture-handler": { Directions: {}, useFlingGesture: () => ({}), useCompetingGestures: () => ({}), GestureDetector: "GestureDetector" },
      "@/haptics": { tabEdge: () => {} },
      "./Avatar": { Tile: "Tile" },
    }),
  ) as { PaneHeader: (p: object) => unknown };
  it("one 28 pt line, 54 pt in: the computer and the tab, then Search and ⋯, no Back and no switcher", () => {
    const tree = render({
      type: PaneHeader,
      props: { host: "MacBook Pro", hostDot: "success", need: 0, onBack: vi.fn(), onHost: vi.fn(), onSearch: vi.fn(), searching: false, onMore: vi.fn(), moreExpanded: false, switcher: "SWITCHER", compact: "vim export.rs", children: [] },
    }) as Node;
    expect(flat(tree.props.style)).toMatchObject({ height: 28, paddingHorizontal: 54 });
    expect(textOf(tree)).toBe("MacBook Pro · vim export.rs");
    expect(findAll(tree, (n) => n.type === "Pressable").map((n) => n.props.accessibilityLabel)).toEqual(["MacBook Pro, switch computer", "Search output", "More"]);
    expect(pane).toContain('compact={compact ? (rowLoc ? tabTitle(rowLoc.tab) : "") : undefined}');
  });
  it("keyboard up (PaneLandscapeKb): the line alone, no Search or ⋯; under the screen only the key row, 54 pt in", () => {
    const tree = render({
      type: PaneHeader,
      props: { host: "MacBook Pro", hostDot: "success", need: 0, onBack: vi.fn(), onHost: vi.fn(), onSearch: vi.fn(), searching: false, onMore: vi.fn(), moreExpanded: false, switcher: null, compact: "vim export.rs", compactBare: true, children: [] },
    }) as Node;
    expect(findAll(tree, (n) => n.type === "Pressable").map((n) => n.props.accessibilityLabel)).toEqual(["MacBook Pro, switch computer"]);
    expect(pane).toContain("compactBare={compact && keyboard}");
    expect(pane).toContain("keysOnly={compact}");
    // only while the screen holds the keyboard: a tap into the message box brings the box back
    expect(composer).toContain("const bareKeys = keysOnly && keyboardUp && !focused && !hardware;");
    expect(composer).toMatch(/\{bareKeys \? null : \(\s*<>\s*\{\/\* a flick down/);
    expect(composer).toContain("keysBare: { marginTop: 4, marginBottom: -4, paddingHorizontal: 42 },");
  });

  it("keyboard down (PaneLandscape): the screen takes it all, 52 pt in; a tap the program refuses as a click brings the keyboard", () => {
    expect(composer).toContain("const screenOnly = keysOnly && !keyboardUp && !focused && !hardware && !editing;");
    expect(composer).toContain("style={[styles.wrap, screenOnly && styles.gone]}");
    expect(pane).toContain("compact && styles.sides]");
    expect(pane).toContain("sides: { paddingHorizontal: 44 },");
    expect(pane).toContain("tapKeys={compact}");
    const stream = src("ui/StreamTerminal.tsx");
    expect(stream).toContain('const action = tapKeys && own === "click" ? "click-or-keyboard" : own;');
  });
});

describe("a table's output (PaneTableNoWrap)", () => {
  it("Raw is a 24 pt chip at the head's end; each row's dot and state take the state's colour", () => {
    const view = src("ui/BlockView.tsx");
    expect(view).toContain("aside={");
    expect(view).toContain("rawChip: { height: 24,");
    expect(view).toContain("<View style={[styles.dot, { backgroundColor: stateColor(r.state) }]} />");
  });
  it("Raw sits before the time: the head keeps the command alone, the time follows the chip", () => {
    const view = src("ui/BlockView.tsx");
    expect(view).toContain('status={rows ? "" : status}');
    expect(view).toMatch(/<\/Pressable>\s*<CardStatus status=\{status\} color=\{statusColor\} \/>/);
  });
});
