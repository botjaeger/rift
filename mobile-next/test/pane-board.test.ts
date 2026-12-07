import { readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import { failureMessage, lastLines, liveDuration, parseLogLines } from "../src/paneView";
import type { Block } from "../src/protocol/types";
import { stubColors } from "./helpers/themeStub";
import { findAll, flat, load, react, render, textOf, uiDeps, type Node } from "./helpers/render";

// The pane against the UxPane board (batch 2 of the phone UX plan): one context line on top, the
// pane in its card, one dock at the bottom (the tab switcher, the All tabs grid with its need
// badge, ⋯, then the message box); the toast, the ⋯ menu, a closed pane, the block cards, the
// opening card. Layout and pixels stay device checks (the sim captures).

const src = (p: string) => readFileSync(new URL(`../src/${p}`, import.meta.url), "utf8");
const pane = src("app/host/[key]/pane/[id].tsx");

describe("the context line", () => {
  const { ContextLine } = load("ui/ContextLine.tsx", uiDeps("ios")) as { ContextLine: (p: object) => unknown };
  const parts = { folder: "~/code/project1", branch: "main ↑1", added: "+14", removed: "−2" };
  const draw = (p: object = {}) => render({ type: ContextLine, props: { host: "MacBook Pro", dot: "success", parts, open: false, onPress: vi.fn(), children: [], ...p } }) as Node;
  it("the words clip in their own run; the ⌄ stays outside it, never clipped away (AX5 walk)", () => {
    const tree = draw();
    const words = findAll(tree, (n) => n.type === "View" && flat(n.props.style).overflow === "hidden")[0]!;
    expect(flat(words.props.style)).toMatchObject({ flex: 1, minWidth: 0 });
    expect(findAll(words, (n) => n.type === "Icon")).toEqual([]);
    expect(findAll(tree, (n) => n.type === "Icon").length).toBe(1);
  });
  it("says the computer, folder, branch and changes in one line, the folder and branch in mono", () => {
    const tree = draw();
    expect(tree.props.accessibilityLabel).toBe("This pane: MacBook Pro, ~/code/project1, main ↑1, +14 −2");
    const texts = findAll(tree, (n) => n.type === "Text");
    const by = (t: string) => texts.find((n) => textOf(n) === t)!;
    expect(flat(by("MacBook Pro").props.style)).toMatchObject({ fontFamily: "ui", fontSize: 12.5, color: stubColors.textSoft });
    expect(flat(by("~/code/project1").props.style)).toMatchObject({ fontFamily: "mono", fontSize: 11.5, color: stubColors.accent, minWidth: 90 });
    expect(flat(by("main ↑1").props.style)).toMatchObject({ fontFamily: "mono", fontSize: 11.5, color: stubColors.textMuted });
    expect(flat(by("+14").props.style).color).toBe(stubColors.success);
    expect(flat(by("−2").props.style).color).toBe(stubColors.error);
    expect(flat(tree.props.style)).toMatchObject({ height: 34, paddingHorizontal: 12 });
  });
  it("no git repo: the computer and the folder only; nothing to say: the computer alone", () => {
    const plain = draw({ parts: { folder: "~/notes", branch: null, added: null, removed: null } });
    expect(plain.props.accessibilityLabel).toBe("This pane: MacBook Pro, ~/notes");
    expect(textOf(plain)).not.toContain("main");
    const bare = draw({ parts: { folder: null, branch: null, added: null, removed: null } });
    expect(bare.props.accessibilityLabel).toBe("This pane: MacBook Pro");
  });
  it("a tap opens This pane; its ⌄ points up while that is open", () => {
    const onPress = vi.fn();
    const tree = draw({ onPress });
    (tree.props.onPress as () => void)();
    expect(onPress).toHaveBeenCalledOnce();
    expect(findAll(tree, (n) => n.type === "Icon")[0]!.props.name).toBe("chevronDown");
    expect(findAll(draw({ open: true }), (n) => n.type === "Icon")[0]!.props.name).toBe("chevronUp");
  });
  it("the pane opens This pane from the line through one named handler, and has no header, tab row or pane row", () => {
    expect(pane).toContain("<ContextLine host={hostName} dot={host ? hostDot(host) : \"textMuted\"} parts={context} open={sheetUp && !focused} onPress={openThisPane} />");
    expect(pane.match(/const openThisPane = /g)?.length).toBe(1);
    expect(pane).not.toContain("styles.header");
    expect(pane).not.toContain("<TabBar");
    expect(pane).not.toContain("styles.picker");
    expect(pane).not.toContain('icon="back"');
  });
});

describe("the dock", () => {
  const deps = uiDeps("ios", {
    "./palette": { mix: (a: string, b: string, t: number) => `mix(${a},${b},${t})` },
    "./TabBar": { TabBar: "TabBar" },
    "./Screen": { glyph: (_m: number, sf: number) => sf },
  });
  const { Dock } = load("ui/Dock.tsx", deps) as { Dock: (p: object) => unknown };
  const switcher = { title: "project1" };
  const draw = (p: object = {}) =>
    render({ type: Dock, props: { switcher, need: 0, onAll: vi.fn(), onMore: vi.fn(), moreExpanded: false, hideBar: false, children: [], ...p } }) as Node;
  const grid = (tree: Node) => findAll(tree, (n) => n.type === "Pressable" && String(n.props.accessibilityLabel).startsWith("All tabs"))[0]!;
  it("the grid, the switcher and ⋯ in one 52 pt row; the grid opens All tabs, ⋯ This pane", () => {
    const onAll = vi.fn();
    const onMore = vi.fn();
    const tree = draw({ onAll, onMore });
    const row = findAll(tree, (n) => n.type === "View" && flat(n.props.style).height === 52)[0]!;
    const kids = (row.props.children as Node[]).filter(Boolean);
    expect(kids.map((k) => (k.type === "TabBar" ? "switcher" : k.props.accessibilityLabel))).toEqual(["All tabs", "switcher", "This pane"]);
    for (const sq of [kids[0]!, kids[2]!]) expect(flat(sq.props.style)).toMatchObject({ width: 52, height: 52, borderRadius: 14 });
    (grid(tree).props.onPress as () => void)();
    (kids[2]!.props.onPress as () => void)();
    expect(onAll).toHaveBeenCalledOnce();
    expect(onMore).toHaveBeenCalledOnce();
  });
  it("counts the tabs that need you on the grid in amber: none, 1, 12, past 99", () => {
    expect(grid(draw()).props.accessibilityLabel).toBe("All tabs");
    expect(findAll(grid(draw()), (n) => n.type === "Text")).toEqual([]);
    for (const [need, shown] of [[1, "1"], [12, "12"], [140, "99+"]] as const) {
      const g = grid(draw({ need }));
      expect(g.props.accessibilityLabel).toBe(`All tabs, ${need} ${need === 1 ? "needs" : "need"} you`);
      expect(textOf(g)).toBe(shown);
      expect(findAll(g, (n) => n.type === "Icon")[0]!.props.color).toBe(stubColors.warning);
    }
  });
  it("keyboard up: the bar goes, the message box stays; nothing under it and no bar: no dock", () => {
    const up = draw({ hideBar: true, children: ["box"] });
    expect(findAll(up, (n) => n.type === "TabBar")).toEqual([]);
    expect(grid(up)).toBeUndefined();
    expect(textOf(up)).toBe("box");
    expect(draw({ hideBar: true })).toBeNull();
  });
  it("the pane hides the bar while the keyboard is up, while the key row is edited or on its side, and counts needs on every computer", () => {
    expect(pane).toContain("const barShown = !keyboard && !editingKeys && !compact;");
    expect(pane).toContain("hideBar={!barShown}");
    expect(pane).toContain("const need = needTabs(s.hosts);");
  });
});

describe("the tab switcher", () => {
  const flings: { dir: number; end: () => void }[] = [];
  // react-native-gesture-handler 3's hooks: each fling's direction and what its end does
  const useFlingGesture = (c: { direction: number; onDeactivate: (e: { canceled: boolean }) => void }) => {
    const f = { dir: c.direction, end: () => void c.onDeactivate({ canceled: false }) };
    flings.push(f);
    return f;
  };
  const useCompetingGestures = (...g: unknown[]) => g;
  const tabEdge = vi.fn();
  const deps = uiDeps("ios", {
    "react-native-gesture-handler": { Directions: { LEFT: 1, RIGHT: 2 }, useFlingGesture, useCompetingGestures, GestureDetector: "GestureDetector" },
    "@/haptics": { tabEdge },
    "./Avatar": { Tile: "Tile" },
  });
  const { TabBar } = load("ui/TabBar.tsx", deps) as { TabBar: (p: object) => unknown };
  const base = { title: "project1", program: "claude", agent: true, line: "Working · 3 of 7 · 2 panes", hasPrev: true, hasNext: true, onOpen: vi.fn() };
  const draw = (p: object = {}) => render({ type: TabBar, props: { ...base, onStep: vi.fn(() => true), children: [], ...p } }) as Node;
  const bar = (tree: Node) => findAll(tree, (n) => n.type === "Pressable")[0]!;
  it("the tab's mark, name and second line; a tap opens All tabs", () => {
    const onOpen = vi.fn();
    const tree = draw({ onOpen });
    expect(bar(tree).props.accessibilityLabel).toBe("Tab project1, Working, 3 of 7, 2 panes");
    expect(bar(tree).props.accessibilityHint).toBe("Swipe for the next tab, tap for all tabs");
    expect(findAll(tree, (n) => n.type === "Tile")[0]!.props).toMatchObject({ agent: true, program: "claude", size: 24, radius: 6 });
    expect(flat(bar(tree).props.style)).toMatchObject({ height: 52, borderRadius: 14 });
    (bar(tree).props.onPress as () => void)();
    expect(onOpen).toHaveBeenCalledOnce();
  });
  it("a swipe left is the next tab, right the previous; past either end only a light haptic (no wrap)", () => {
    flings.length = 0;
    const onStep = vi.fn((dir: number) => dir === 1);
    draw({ onStep });
    const left = flings.find((f) => f.dir === 1)!;
    const right = flings.find((f) => f.dir === 2)!;
    left.end();
    expect(onStep).toHaveBeenLastCalledWith(1);
    expect(tabEdge).not.toHaveBeenCalled();
    right.end();
    expect(onStep).toHaveBeenLastCalledWith(-1);
    expect(tabEdge).toHaveBeenCalledOnce();
  });
  it("VoiceOver: Next tab and Previous tab as actions where there is one, Panes for a tab of several", () => {
    const names = (p: object) => (bar(draw(p)).props.accessibilityActions as { label: string }[]).map((a) => a.label);
    expect(names({})).toEqual(["Next tab", "Previous tab"]);
    expect(names({ hasPrev: false })).toEqual(["Next tab"]);
    expect(names({ hasNext: false, hasPrev: false, onPanes: vi.fn() })).toEqual(["Panes of this tab"]);
    const onStep = vi.fn(() => true);
    const act = bar(draw({ onStep })).props.onAccessibilityAction as (e: object) => void;
    act({ nativeEvent: { actionName: "previous" } });
    expect(onStep).toHaveBeenCalledWith(-1);
  });
  it("the pane goes to the neighbouring tab's pane, none past the ends", () => {
    expect(pane).toContain("hasPrev: switcherStep(tabIndex, tabCount, -1) !== null,");
    expect(pane).toContain("line: switcherLine(rowLoc.tab, tabIndex + 1, tabCount, ownKeys ? program : null, askSince === null ? null : askClock - askSince),");
    expect(pane).toMatch(/const to = dir === 1 \? nextPane : prevPane;\s*if \(to === null\) return false;/);
  });
});

describe("the toast and the ⋯ menu", () => {
  const { Toast } = load("ui/useToast.tsx", uiDeps("ios")) as { Toast: (p: object) => unknown };
  it("is the bone pill (`.toast`): 42 pt, radius 12, Geist 500 14 in the ink, a soft shadow", () => {
    const tree = render({ type: Toast, props: { text: "Notifications off for this computer", children: [] } }) as Node;
    const text = findAll(tree, (n) => n.type === "Text")[0]!;
    expect(flat(text.props.style)).toMatchObject({
      color: stubColors.onBone,
      fontSize: 14,
      lineHeight: 20,
      paddingVertical: 11,
      paddingHorizontal: 14,
      borderRadius: 12,
      backgroundColor: stubColors.bone,
    });
    expect(flat(tree.props.style)).toMatchObject({ shadowOpacity: 0.35, shadowOffset: { width: 0, height: 10 } });
  });
  it("the toast hangs under the context line; This pane's Search this pane opens the search once the pane is on top", () => {
    expect(pane).toContain("style={[styles.toastWrap, { top: topPad + 34 + 8 }]}");
    expect(pane).toContain('if (takePaneSearch(key, paneId)) setSearch("");');
    expect(pane).toContain("<Toast text={toast} />");
  });
});

describe("a pane that closed", () => {
  it("keeps the tab row of its tab and offers the tab's other pane, or All tabs", () => {
    expect(pane).toContain("const rowLoc = loc ?? closedLoc;");
    expect(pane).toContain("This pane has closed\n");
    expect(pane).toContain("Its tab has ${closedLoc.tab.panes.length === 1 ? \"one other pane\"");
    expect(pane).toContain('<Button label="Other pane" variant="primary" numberOfLines={1} style={styles.closedAction} onPress={() => goPane(closedLoc.pane.id)} />');
    expect(pane).toContain('closedAction: { width: 106, paddingHorizontal: 8 },');
    expect(pane).toContain('<Button label="All tabs" variant={closedLoc ? "secondary" : "primary"} numberOfLines={1} style={styles.closedAction} onPress={openAllTabs} />');
    expect(pane).not.toContain('label="Portals"');
    expect(pane).toContain('closed: { flex: 1, backgroundColor: colors.bg, alignItems: "center", justifyContent: "center", gap: 14, padding: 24 },');
    expect(pane).toContain('closedTitle: { fontFamily: ui(600), color: colors.textBright, fontSize: 18, lineHeight: 24, textAlign: "center" },');
  });
});

const block = (b: Partial<Block>): Block => ({
  id: 1,
  command: "npm test",
  output: "Tests: 2 failed, 41 passed\n",
  state: "done",
  exit: 1,
  duration_ms: 1200,
  cwd: "~/code/project1",
  dropped: 0,
  ...b,
}) as Block;

describe("the block cards", () => {
  const deps = uiDeps("ios", {
    react: { ...react, memo: (c: unknown) => c },
    "expo-clipboard": { setStringAsync: async () => {} },
    "@/haptics": { copied: () => {} },
    "@/paneView": { failureMessage, lastLines, liveDuration, parseLogLines },
    "./Button": { Button: "Button" },
    "./format": { formatClock: (ms: number) => `0:${String(Math.round(ms / 1000)).padStart(2, "0")}` },
    "./Marked": { Marked: "Marked" },
    "./SelectableText": { SelectableText: "SelectableText" },
    "./StatusMark": { WaitCursor: "WaitCursor" },
  });
  const { FailedCard, RunningCard } = load("ui/BlockCards.tsx", deps) as Record<string, { type: (p: object) => unknown }>;
  // memo() in the stand-in React is the component itself
  const draw = (C: unknown, p: object) => render({ type: C, props: { onActions: () => {}, children: [], ...p } }) as Node;
  it("a failed card: radius 12, the stronger red rim, ✕ 1 as plain mono text, output in mono 12/17", () => {
    const tree = draw(FailedCard, { block: block({}), onRunAgain: () => {} });
    expect(flat(tree.props.style)).toMatchObject({ borderRadius: 12, paddingVertical: 10, paddingHorizontal: 12, gap: 5, borderColor: `${stubColors.error}88` });
    const status = findAll(tree, (n) => n.type === "Text" && textOf(n) === "✕ 1")[0]!;
    expect(flat(status.props.style)).toMatchObject({ fontFamily: "monoMedium", fontSize: 11, color: stubColors.error });
    expect(flat(status.props.style).backgroundColor).toBeUndefined();
    const out = findAll(tree, (n) => n.type === "SelectableText")[0]!;
    expect(out.props.text).toBe("Tests: 2 failed, 41 passed");
    expect(flat(out.props.style)).toMatchObject({ fontFamily: "mono", fontSize: 12, color: stubColors.text });
    expect(out.props.lineHeight).toBe(17);
    expect(findAll(tree, (n) => n.type === "Button").map((b) => b.props.label)).toEqual(["Run again", "Copy error"]);
  });
  it("a failed card's error reads as one line, path first, as the shell printed it", () => {
    const tree = draw(FailedCard, { block: block({ command: "cat notes.txt", output: "cat: notes.txt: No such file or directory\n" }), onRunAgain: () => {} });
    expect(findAll(tree, (n) => n.type === "SelectableText").map((n) => n.props.text)).toEqual(["notes.txt: No such file or directory"]);
  });
  it("search results show the matching lines only: no Run again, Copy error or Stop", () => {
    expect(findAll(draw(FailedCard, { block: block({}), onRunAgain: () => {}, mark: "error" }), (n) => n.type === "Button")).toHaveLength(0);
    const running = { block: block({ state: "running", exit: null, command: "deploy", output: "a\nDone. notes.txt is the only file.\n" }), notify: false, onBell: () => {}, onStop: () => {} };
    expect(findAll(draw(RunningCard, running), (n) => n.type === "Button")).toHaveLength(2);
    expect(findAll(draw(RunningCard, { ...running, mark: "notes" }), (n) => n.type === "Button")).toHaveLength(0);
  });
  it("a search result shows the line that holds the words when the message does not", () => {
    const { searchedLine } = load("ui/BlockCards.tsx", deps) as { searchedLine: (o: string, q?: string) => unknown };
    const out = "> project1@1.0.0 test\nerror in App.test.tsx\nTests: 2 failed, 41 passed\n";
    expect(searchedLine(out, "ERROR")).toEqual({ text: "error in App.test.tsx", path: null });
    // the message holds it, no search, or no line holds it: the usual message
    expect(searchedLine(out, "passed")).toBeNull();
    expect(searchedLine(out, undefined)).toBeNull();
    expect(searchedLine(out, "nowhere")).toBeNull();
    const tree = draw(FailedCard, { block: block({ output: out }), mark: "error" });
    expect(findAll(tree, (n) => n.type === "SelectableText").map((n) => n.props.text)).toEqual(["error in App.test.tsx"]);
  });
  it("the message box has no chip row: folder, branch and changes are on the context line", () => {
    expect(pane).not.toContain("chips={");
    expect(pane).toContain("const context = contextParts(allChips);");
    // every chip, Time on tab's too, is a row of This pane (test/this-pane.test.ts)
    expect(pane).not.toContain("elapsedChip");
    // no steps card any more (they are in Connection): the skeleton holds the place of blocks not here yet
    expect(pane).toContain("{!state && host ? <BlockSkeleton /> : null}");
    expect(pane).not.toMatch(/PaneCard|PaneStrip/);
  });
  it("the running card: one latest line, the waiting cursor 6 pt before its command", () => {
    const tree = draw(RunningCard, { block: block({ state: "running", exit: null, command: "deploy", output: "a\nDone. notes.txt is the only file.\n" }), notify: false, onBell: () => {} });
    expect(findAll(tree, (n) => n.type === "SelectableText").map((n) => n.props.text)).toEqual(["Done. notes.txt is the only file."]);
    expect(flat(tree.props.style).borderColor).toBe(`${stubColors.accent}66`);
    const cursor = findAll(tree, (n) => n.type === "WaitCursor")[0]!;
    expect(cursor.props.size).toBe(13);
  });
});

describe("the reconnect line (UxReconnect)", () => {
  const deps = uiDeps("ios", { "./Button": { Button: "Button" }, "./StatusMark": { WaitCursor: "WaitCursor" } });
  const { ReconnectBanner, PaneSteps } = load("ui/PaneLoading.tsx", { ...deps, "react-native": { ...(deps["react-native"] as object), Animated: { View: "Animated.View" }, AccessibilityInfo: { announceForAccessibility: () => {} }, Easing: {} } }) as {
    ReconnectBanner: (p: object) => unknown;
    PaneSteps: (p: object) => unknown;
  };
  const banner = { title: "Reconnecting to MacBook Pro", suffix: "try 2 of 5", detail: "Your programs keep running there. This is the screen from 9:38.", tone: "busy", action: "Try now" };
  const draw = (b: object, onPress = vi.fn(), onTry = vi.fn()) => render({ type: ReconnectBanner, props: { banner: b, onPress, onTry, children: [] } }) as Node;
  it("one line in amber: ↻, the title bold with its try, what is known, and Try now beside the words", () => {
    const onPress = vi.fn();
    const onTry = vi.fn();
    const tree = draw(banner, onPress, onTry);
    expect(textOf(tree)).toBe("Reconnecting to MacBook Pro · try 2 of 5Your programs keep running there. This is the screen from 9:38.Try now");
    expect(flat(tree.props.style)).toMatchObject({ borderColor: `${stubColors.warning}66`, marginHorizontal: 6 });
    const buttons = findAll(tree, (n) => n.props.accessibilityRole === "button");
    expect(buttons.map((b) => b.props.accessibilityLabel)).toEqual([
      "Reconnecting to MacBook Pro, try 2 of 5. Your programs keep running there. This is the screen from 9:38.",
      "Try now",
    ]);
    (buttons[0]!.props.onPress as () => void)();
    (buttons[1]!.props.onPress as () => void)();
    expect(onPress).toHaveBeenCalledTimes(1);
    expect(onTry).toHaveBeenCalledTimes(1);
  });
  it("no Try now where another try cannot help", () => {
    const tree = draw({ ...banner, action: null, tone: "quiet", title: "Offline · this phone has no network", suffix: "" });
    expect(findAll(tree, (n) => n.props.accessibilityLabel === "Try now")).toHaveLength(0);
  });
  it("the steps in Connection wait with the shared cursor, never a static ◌ (b1 carried defect)", () => {
    const tree = render({
      type: PaneSteps,
      props: {
        steps: [
          { tone: "done", mark: "✓", label: "Reached studio-mac on this network", note: "" },
          { tone: "now", mark: "◌", label: "Loading the screen…", note: "" },
          { tone: "todo", mark: "○", label: "Get the screen", note: "" },
        ],
        hint: null,
        children: [],
      },
    }) as Node;
    expect(findAll(tree, (n) => n.type === "WaitCursor")).toHaveLength(1);
    expect(textOf(tree)).not.toContain("◌");
    expect(textOf(tree)).toBe("✓Reached studio-mac on this networkLoading the screen…○Get the screen");
  });
});

describe("the keys", () => {
  const row = src("ui/ControlRow.tsx");
  it("labels in JetBrains Mono SemiBold 13 on the surface with the line (`.k`)", () => {
    expect(row).toMatch(/key: \{\s*borderRadius: 9,[\s\S]*?borderWidth: 1,\s*borderColor: colors\.hairline,/);
    expect(row).toContain("label: { fontFamily: monoSemibold, fontSize: 13 },");
  });
  it("a full-screen program's screen, the blocks and the update notice sit in the pane's card (`.pane.focus`)", () => {
    expect(pane.match(/styles\.card\b/g)?.length).toBe(3);
    expect(pane).toMatch(/card: \{\s*marginTop: 2,\s*marginHorizontal: 6,\s*borderRadius: 12,\s*borderWidth: 1,\s*borderColor: mix\(colors\.hairline, colors\.accent, 0\.55\),/);
  });
  it("sit 10 pt under the field, the completions above it", () => {
    const composer = src("ui/Composer.tsx");
    expect(composer).toContain("keys: { marginTop: 2, zIndex: 2 },");
    expect(composer.indexOf("{completions}")).toBeLessThan(composer.indexOf("<View style={[styles.inputRow, waiting && !offlineBox && styles.waiting]}>"));
  });
});
