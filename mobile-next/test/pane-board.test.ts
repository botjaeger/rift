import { readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import { failureMessage, lastLines, liveDuration, parseLogLines } from "../src/paneView";
import type { Block } from "../src/protocol/types";
import { stubColors } from "./helpers/themeStub";
import { findAll, flat, load, react, render, textOf, uiDeps, type Node } from "./helpers/render";

// The pane against the Main, PaneAgent and PaneEmpty boards (batch 2 of the phone redesign): the
// header on top (Back with its need badge, the computer, Search output, ⋯), the tab switcher under
// it (‹ the tab's card ›), the blocks as cards, the chips over a shell's command line; the toast, a
// closed pane, the block cards, the opening card. Layout and pixels stay device checks (the sim
// captures).

const src = (p: string) => readFileSync(new URL(`../src/${p}`, import.meta.url), "utf8");
const pane = src("app/host/[key]/pane/[id].tsx");

const flings: { dir: number; end: () => void }[] = [];
// react-native-gesture-handler 3's hooks: each fling's direction and what its end does
const useFlingGesture = (c: { direction: number; onDeactivate: (e: { canceled: boolean }) => void }) => {
  const f = { dir: c.direction, end: () => void c.onDeactivate({ canceled: false }) };
  flings.push(f);
  return f;
};
const tabEdge = vi.fn();
const topDeps = uiDeps("ios", {
  "react-native-gesture-handler": { Directions: { LEFT: 1, RIGHT: 2 }, useFlingGesture, useCompetingGestures: (...g: unknown[]) => g, GestureDetector: "GestureDetector" },
  "@/haptics": { tabEdge },
  "./Avatar": { Tile: "Tile" },
});
const { PaneHeader, TabBar } = load("ui/TabBar.tsx", topDeps) as { PaneHeader: (p: object) => unknown; TabBar: (p: object) => unknown };
const byLabel = (tree: unknown, label: string) => findAll(tree, (n) => n.type === "Pressable" && n.props.accessibilityLabel === label)[0]!;

describe("the header (Main)", () => {
  const draw = (p: object = {}) =>
    render({
      type: PaneHeader,
      props: { host: "MacBook Pro", hostDot: "success", need: 0, onBack: vi.fn(), onHost: vi.fn(), onSearch: vi.fn(), searching: false, onMore: vi.fn(), moreExpanded: false, switcher: "SWITCHER", children: [], ...p },
    }) as Node;
  it("one 48 pt row, 12 pt in: Back, the computer with its dot, Search output, More; the switcher under it, a line under all", () => {
    const tree = draw();
    expect(flat(tree.props.style)).toMatchObject({ paddingBottom: 6, borderBottomWidth: 1, borderBottomColor: stubColors.hairline });
    const row = (tree.props.children as Node[])[0]!;
    expect(flat(row.props.style)).toMatchObject({ height: 48, paddingHorizontal: 12, gap: 8 });
    expect((row.props.children as Node[]).map((k) => k.props.accessibilityLabel)).toEqual(["Back to MacBook Pro", "MacBook Pro, switch computer", "Search output", "More"]);
    expect((tree.props.children as unknown[])[1]).toBe("SWITCHER");
    for (const label of ["Back to MacBook Pro", "Search output", "More"]) expect(flat(byLabel(tree, label).props.style)).toMatchObject({ width: 40, height: 40, borderRadius: 10 });
    const host = byLabel(tree, "MacBook Pro, switch computer");
    expect(findAll(host, (n) => n.type === "View")[0]!.props.style).toEqual([expect.anything(), { backgroundColor: stubColors.success }]);
    expect(flat(findAll(host, (n) => n.type === "Text")[0]!.props.style)).toMatchObject({ fontSize: 16, color: stubColors.textBright });
  });
  it("each control does its one thing: Back, Computers, the search, This pane", () => {
    const fns = { onBack: vi.fn(), onHost: vi.fn(), onSearch: vi.fn(), onMore: vi.fn() };
    const tree = draw(fns);
    for (const [label, fn] of [["Back to MacBook Pro", fns.onBack], ["MacBook Pro, switch computer", fns.onHost], ["Search output", fns.onSearch], ["More", fns.onMore]] as const) {
      (byLabel(tree, label).props.onPress as () => void)();
      expect(fn, label).toHaveBeenCalledOnce();
    }
    // the search open: the same button closes it
    expect(byLabel(draw({ searching: true }), "Close search")).toBeDefined();
  });
  it("Back counts the tabs that need you in amber over its corner: none, 1, 12, past 99", () => {
    expect(findAll(byLabel(draw(), "Back to MacBook Pro"), (n) => n.type === "Text")).toEqual([]);
    for (const [need, shown] of [[1, "1"], [12, "12"], [140, "99+"]] as const) {
      const back = byLabel(draw({ need }), `Back to MacBook Pro, ${need} ${need === 1 ? "needs" : "need"} you`);
      expect(textOf(back)).toBe(shown);
      const badge = findAll(back, (n) => n.type === "View")[0]!;
      expect(flat(badge.props.style)).toMatchObject({ backgroundColor: stubColors.warning, top: -5, right: -5, height: 17 });
    }
  });
  it("the pane wires it: Back, Computers for its computer, the search toggled, This pane; no switcher on its side", () => {
    expect(pane).toContain("onSearch={() => setSearch(searching === null ? \"\" : null)}");
    expect(pane).toContain('router.push({ pathname: "/computers", params: { key } });');
    expect(pane).toMatch(/const goBack = \(\) => \{\s*dismissKeyboard\(\);\s*if \(router\.canGoBack\(\)\) router\.back\(\);\s*else router\.replace\("\/"\);/);
    expect(pane).toContain("switcher={compact || (onSide && keyboard) ? null : switcher}");
    expect(pane).toContain("const need = needTabs(s.hosts);");
    // no dock, no context line any more
    expect(pane).not.toMatch(/<Dock\b|<ContextLine\b/);
  });
});

describe("the tab switcher (Main, PaneAgent, PaneProgram)", () => {
  const base = { title: "api", program: null, agent: false, dot: "error", line: "tab 2 of 3", hasPrev: true, hasNext: true, onOpen: vi.fn() };
  const draw = (p: object = {}) => render({ type: TabBar, props: { ...base, onStep: vi.fn(() => true), children: [], ...p } }) as Node;
  const card = (tree: Node) => findAll(tree, (n) => n.type === "Pressable" && String(n.props.accessibilityLabel).startsWith("Tab "))[0]!;
  it("‹ the 44 pt card (mark, name with its dot, line, ⌄) ›; a tap on the card opens All tabs", () => {
    const onOpen = vi.fn();
    const tree = draw({ onOpen });
    const kids = (tree.props.children as Node[]).map((k) => (k.type === "GestureDetector" ? "card" : k.props.accessibilityLabel));
    expect(kids).toEqual(["Previous tab", "card", "Next tab"]);
    expect(flat(tree.props.style)).toMatchObject({ paddingHorizontal: 12, paddingTop: 2, gap: 8 });
    expect(flat(card(tree).props.style)).toMatchObject({ height: 44, borderRadius: 8, paddingHorizontal: 10, borderColor: stubColors.hairline, backgroundColor: stubColors.surface });
    expect(card(tree).props.accessibilityLabel).toBe("Tab api, tab 2 of 3");
    expect(findAll(tree, (n) => n.type === "Tile")[0]!.props).toMatchObject({ size: 20, radius: 5 });
    const dot = findAll(card(tree), (n) => n.type === "View" && flat(n.props.style).width === 7)[0]!;
    expect(flat(dot.props.style).backgroundColor).toBe(stubColors.error);
    expect(findAll(card(draw({ dot: null })), (n) => n.type === "View" && flat(n.props.style).width === 7)).toEqual([]);
    expect(findAll(card(tree), (n) => n.type === "Icon").map((n) => n.props.name)).toEqual(["chevronDown"]);
    expect(findAll(card(draw({ open: true })), (n) => n.type === "Icon").map((n) => n.props.name)).toEqual(["chevronUp"]);
    (card(tree).props.onPress as () => void)();
    expect(onOpen).toHaveBeenCalledOnce();
  });
  it("the arrows step to the neighbouring tab; at an end the arrow is dim and does nothing", () => {
    const onStep = vi.fn(() => true);
    const tree = draw({ onStep, hasNext: false });
    (byLabel(tree, "Previous tab").props.onPress as () => void)();
    expect(onStep).toHaveBeenCalledWith(-1);
    const next = byLabel(tree, "Next tab");
    expect(next.props.disabled).toBe(true);
    expect(next.props.accessibilityState).toEqual({ disabled: true });
    expect(findAll(next, (n) => n.type === "Icon")[0]!.props.color).toBe(stubColors.hairline);
    expect(findAll(byLabel(tree, "Previous tab"), (n) => n.type === "Icon")[0]!.props.color).toBe(stubColors.textSoft);
  });
  it("a swipe on the card: left is the next tab, right the previous; past either end only a light haptic (no wrap)", () => {
    flings.length = 0;
    tabEdge.mockClear();
    const onStep = vi.fn((dir: number) => dir === 1);
    draw({ onStep });
    flings.find((f) => f.dir === 1)!.end();
    expect(onStep).toHaveBeenLastCalledWith(1);
    expect(tabEdge).not.toHaveBeenCalled();
    flings.find((f) => f.dir === 2)!.end();
    expect(onStep).toHaveBeenLastCalledWith(-1);
    expect(tabEdge).toHaveBeenCalledOnce();
  });
  it("VoiceOver: Next tab and Previous tab as actions where there is one, Panes for a tab of several", () => {
    const names = (p: object) => (card(draw(p)).props.accessibilityActions as { label: string }[]).map((a) => a.label);
    expect(names({})).toEqual(["Next tab", "Previous tab"]);
    expect(names({ hasPrev: false })).toEqual(["Next tab"]);
    expect(names({ hasNext: false, hasPrev: false, onPanes: vi.fn() })).toEqual(["Panes of this tab"]);
  });
  it("the pane hands it the tab's dot, line and steps, none past the ends", () => {
    expect(pane).toContain("hasPrev={switcherStep(tabIndex, tabCount, -1) !== null}");
    expect(pane).toContain("line={switcherLine(rowLoc.tab, tabIndex + 1, tabCount, ownKeys ? program : null, askSince === null ? null : askClock - askSince)}");
    expect(pane).toContain("dot={tabDot ? KIND_COLOR[tabDot] : null}");
    expect(pane).toMatch(/const to = dir === 1 \? nextPane : prevPane;\s*if \(to === null\) return false;/);
  });
});

describe("the chips over a shell's command line (Main, PaneEmpty)", () => {
  // ChipRow alone: its imports, the component and the file's styles (the command line's own deps stay out)
  const chipRowOnly = (source: string) =>
    [
      'import { Pressable, ScrollView, Text, useWindowDimensions, View } from "react-native";',
      'import { Icon } from "./Icon";',
      'import { CONTROL_FONT_SCALE, mono, TOUCH, ui, makeStyles, useColors } from "./theme";',
      source.slice(source.indexOf("export function ChipRow("), source.indexOf("\n}\n", source.indexOf("export function ChipRow(")) + 3),
      source.slice(source.indexOf("const CHIP_SHARE"), source.indexOf("\n", source.indexOf("const CHIP_SHARE")) + 1),
      source.slice(source.indexOf("const useStyles = makeStyles(")),
    ].join("\n");
  const { ChipRow } = load("ui/Composer.tsx", uiDeps("ios"), chipRowOnly) as { ChipRow: (p: object) => unknown };
  const chip = (id: string, opens: string | null, full: { text: string; color: string }[]) => ({ id, icon: id === "cwd" ? "folder" : id === "git_branch" ? "branch" : "diff", full, opens, spoken: `${id} chip` });
  const chips = [
    chip("cwd", "dirs", [{ text: "~/code/api", color: "text" }]),
    chip("git_branch", "branches", [{ text: "main", color: "text" }, { text: "↑1", color: "textDim" }]),
    chip("git_diff", null, [{ text: "2", color: "text" }, { text: "+4", color: "success" }]),
  ];
  it("folder, branch and changes, 30 pt each on the raised ground; a tap opens its menu, a chip without one only shows", () => {
    const onOpen = vi.fn();
    const tree = render({ type: ChipRow, props: { chips, onOpen, children: [] } }) as Node;
    expect(flat(tree.props.contentContainerStyle)).toMatchObject({ paddingTop: 8, paddingBottom: 6, paddingHorizontal: 12, gap: 6 });
    const pills = findAll(tree, (n) => n.type === "Pressable");
    expect(pills.map((p) => p.props.accessibilityLabel)).toEqual(["cwd chip", "git_branch chip", "git_diff chip"]);
    for (const p of pills) expect(flat(p.props.style)).toMatchObject({ height: 30, borderRadius: 8, backgroundColor: stubColors.raised });
    expect(pills[2]!.props.disabled).toBe(true);
    (pills[0]!.props.onPress as () => void)();
    expect(onOpen).toHaveBeenCalledWith(chips[0]);
    // the branch in green, as the board
    const main = findAll(pills[1]!, (n) => n.type === "Text" && textOf(n) === "main")[0]!;
    expect(flat(main.props.style).color).toBe(stubColors.success);
    expect(render({ type: ChipRow, props: { chips: [], onOpen, children: [] } })).toBeNull();
  });
  it("long names (PaneLongNames): each chip at most 70% of the screen, the row scrolls so none is out of reach", () => {
    const long = [
      chip("cwd", "dirs", [{ text: "~/code/a-really-long-project-folder-name-for-the-sweep-of-the-phone", color: "text" }]),
      chip("git_branch", "branches", [{ text: "feature/an-extremely-long-branch-name-that-keeps-going-and-going", color: "text" }]),
      chip("git_diff", "changes", [{ text: "1", color: "text" }]),
    ];
    const tree = render({ type: ChipRow, props: { chips: long, onOpen: vi.fn(), children: [] } }) as Node;
    // a scroll view across the screen: a chip past its edge is a swipe away, never clipped out of reach
    expect(tree.type).toBe("ScrollView");
    expect(tree.props.horizontal).toBe(true);
    expect(flat(tree.props.contentContainerStyle).overflow).toBeUndefined();
    const pills = findAll(tree, (n) => n.type === "Pressable");
    // 70% of the 402 pt window, every chip, and none squeezed below its words
    for (const p of pills) expect(flat(p.props.style)).toMatchObject({ maxWidth: 281, flexShrink: 0 });
  });
  it("the pane: a shell's only (not an agent's, not over a full-screen program), opening the chip sheets", () => {
    expect(pane).toContain("const chipRow = !agent && (!fullScreen || oldRift) && !closed && host ? <ChipRow chips={chips} onOpen={openChip} /> : null;");
    // they sit in the command line, where the completions take their place (PaneCompletions); a view-only pane's over its line
    expect(pane).toContain("chips={chipRow}");
    expect(pane).toContain("{operate ? null : chipRow}");
    expect(pane).toContain('router.push({ pathname: "/chips", params: { key, pane: String(paneId), menu: c.opens } });');
    expect(pane).toContain("const chips = rowChips(allChips);");
  });
});

describe("the toast and the ⋯ menu", () => {
  const { Toast } = load("ui/useToast.tsx", uiDeps("ios")) as { Toast: (p: object) => unknown };
  it("is the bright pill (`.toast`): 40 pt, radius 10, 14 in, Geist 500 14 in the ink, an optional icon 10 before, a soft shadow", () => {
    const tree = render({ type: Toast, props: { text: "Notifications off for this computer", children: [] } }) as Node;
    const text = findAll(tree, (n) => n.type === "Text")[0]!;
    expect(flat(text.props.style)).toMatchObject({ color: stubColors.onBone, fontSize: 14, lineHeight: 20 });
    const pill = tree.props.children[0] as Node;
    expect(flat(pill.props.style)).toMatchObject({ minHeight: 40, paddingHorizontal: 14, borderRadius: 10, gap: 10, backgroundColor: stubColors.bone });
    expect(pill.props.accessibilityLabel).toBe("Notifications off for this computer");
    expect(findAll(tree, (n) => n.type === "Icon")).toHaveLength(0);
    const copied = render({ type: Toast, props: { text: "Copied", icon: "check", children: [] } }) as Node;
    expect(findAll(copied, (n) => n.type === "Icon")[0]!.props).toMatchObject({ name: "check", size: 15, color: stubColors.onBone });
    expect(flat(tree.props.style)).toMatchObject({ shadowOpacity: 0.35, shadowOffset: { width: 0, height: 10 } });
  });
  it("the toast hangs under the header; This pane's Search this pane opens the search once the pane is on top", () => {
    expect(pane).toContain("style={[styles.toastWrap, { top: topPad + (compact ? COMPACT_ROW : HEADER_H) + 8 }]}");
    expect(pane).toContain('if (takePaneSearch(key, paneId)) setSearch("");');
    expect(pane).toContain("<Toast text={toast} icon={toastIcon} />");
  });
});

describe("a pane that closed", () => {
  it("keeps the tab row of its tab and offers the tab's other pane, or All tabs", () => {
    expect(pane).toContain("const rowLoc = loc ?? closedLoc;");
    expect(pane).toContain("This pane has closed\n");
    expect(pane).toContain("Its tab has ${closedLoc.tab.panes.length === 1 ? \"one other pane\"");
    // the PaneClosed board: two small buttons under the words, the `empty` title 16 and 6 pt apart, 40 pt in
    expect(pane).toContain('<Button label="Other pane" variant="primary" size="small" numberOfLines={1} onPress={() => goPane(closedLoc.pane.id)} />');
    expect(pane).toContain('<Button label="All tabs" variant={closedLoc ? "secondary" : "primary"} size="small" numberOfLines={1} onPress={openAllTabs} />');
    expect(pane).not.toContain('label="Portals"');
    expect(pane).toContain('closed: { flex: 1, backgroundColor: colors.bg, alignItems: "center", justifyContent: "center", gap: 6, paddingHorizontal: 40 },');
    expect(pane).toContain('closedTitle: { fontFamily: ui(600), color: colors.textBright, fontSize: 16, lineHeight: 22, textAlign: "center" },');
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
  it("the cards sit 6 pt in and 6 pt apart on the page; an empty pane says its folder and where to type (PaneEmpty)", () => {
    expect(pane).toContain("cardGap: { paddingHorizontal: 6, paddingTop: 6 },");
    expect(pane).toContain('<Text style={styles.blankText}>{operate ? "Type a command below." : "No commands in this pane yet."}</Text>');
    expect(pane).toContain("const folder = contextParts(allChips).folder;");
    // every chip, Time on tab's too, is a row of This pane (test/this-pane.test.ts)
    expect(pane).not.toContain("elapsedChip");
    // no steps card any more (they are in Connection): the skeleton holds the place of blocks not here yet
    expect(pane).toContain("{!state && host ? <BlockSkeleton /> : null}");
    expect(pane).not.toMatch(/PaneCard|PaneStrip/);
  });
  it("the running card (PaneRunningLogs): the last two lines, the accent ring before the muted clock, Stop neutral", () => {
    const run = { block: block({ state: "running", exit: null, command: "deploy", output: "a\nb\nDone. notes.txt is the only file.\n" }), notify: false, onBell: () => {}, onStop: () => {} };
    const tree = draw(RunningCard, run);
    expect(findAll(tree, (n) => n.type === "SelectableText").map((n) => n.props.text)).toEqual(["b", "Done. notes.txt is the only file."]);
    expect(flat(tree.props.style).borderColor).toBe(`${stubColors.accent}66`);
    // no blinking cursor: the 11 pt ring, a quarter open, then the clock
    expect(findAll(tree, (n) => n.type === "WaitCursor")).toHaveLength(0);
    const ring = findAll(tree, (n) => n.type === "View" && flat(n.props.style).width === 11)[0]!;
    expect(flat(ring.props.style)).toMatchObject({ height: 11, borderRadius: 5.5, borderColor: stubColors.accent, borderRightColor: "transparent" });
    const clock = findAll(tree, (n) => n.type === "Text" && flat(n.props.style).fontFamily === "monoMedium")[0]!;
    expect(flat(clock.props.style).color).toBe(stubColors.textMuted);
    const stop = findAll(tree, (n) => n.type === "Button" && n.props.label === "Stop")[0]!;
    expect(stop.props.variant).toBeUndefined();
    expect((stop.props.icon as Node).props.color).toBe(stubColors.textSoft);
  });
  it("Copy error says it with the pane's kit toast at the top: Copied with a check (PaneCopied)", async () => {
    const onCopied = vi.fn();
    const tree = draw(FailedCard, { block: block({}), onCopied });
    (findAll(tree, (n) => n.type === "Button" && n.props.label === "Copy error")[0]!.props.onPress as () => void)();
    await new Promise((r) => setTimeout(r, 0));
    expect(onCopied).toHaveBeenCalledWith("Copied");
    const pane = readFileSync(new URL("../src/app/host/[key]/pane/[id].tsx", import.meta.url), "utf8");
    expect(pane).toContain('const sayCopied = useCallback((text: string) => say(text, "check"), [say]);');
    expect(pane).toContain("onCopied={sayCopied}");
    expect(readFileSync(new URL("../src/ui/StreamTerminal.tsx", import.meta.url), "utf8")).toContain('<Toast text="Copied" icon="check" />');
  });
  it("asking for a password (PaneAskingPassword): Stop alone, no Notify when done", () => {
    const run = { block: block({ state: "running", exit: null, command: "sudo apt upgrade", output: "[sudo] password for dev:" }), notify: false, onStop: () => {} };
    expect(findAll(draw(RunningCard, run), (n) => n.type === "Button").map((b) => b.props.label)).toEqual(["Stop"]);
    // the strip over the blocks: the question and its prompt take a second line, as the board draws them
    expect(pane).toMatch(/<Text style=\{styles\.askingText\} numberOfLines=\{2\}>/);
  });
  it("a command run by a long path cuts the path at its start (PaneLongNames), the arguments give way first", () => {
    const { commandPath } = load("ui/BlockCards.tsx", deps) as { commandPath: (c: string) => unknown };
    expect(commandPath("~/svc/worker/target/release/reconcile --from 2026-01-01")).toEqual({ path: "~/svc/worker/target/release/reconcile", rest: " --from 2026-01-01" });
    expect(commandPath("./test.sh")).toEqual({ path: "./test.sh", rest: "" });
    expect(commandPath("git add src/a.ts")).toBeNull();
    const tree = draw(FailedCard, { block: block({ command: "~/svc/worker/target/release/reconcile --from 2026-01-01" }) });
    const [path, rest] = findAll(tree, (n) => n.type === "Text" && n.props.numberOfLines === 1 && flat(n.props.style).fontFamily === "mono");
    expect(path!.props.ellipsizeMode).toBe("head");
    expect(rest!.props.ellipsizeMode).toBeUndefined();
    expect(flat(rest!.props.style).flexShrink).toBeGreaterThan(flat(path!.props.style).flexShrink as number);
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
  it("a card on the surface (PaneReconnecting): ↻ in amber, the title bright with its try dim, what is known muted, Try now a small button beside", () => {
    const onPress = vi.fn();
    const onTry = vi.fn();
    const tree = draw(banner, onPress, onTry);
    expect(textOf(tree)).toBe("Reconnecting to MacBook Pro · try 2 of 5Your programs keep running there. This is the screen from 9:38.");
    expect(flat(tree.props.style)).toMatchObject({ borderColor: stubColors.hairline, backgroundColor: stubColors.surface, marginHorizontal: 12, marginBottom: 8, borderRadius: 10 });
    expect(findAll(tree, (n) => n.type === "Icon")[0]!.props.color).toBe(stubColors.warning);
    const [title, suffix, detail] = findAll(tree, (n) => n.type === "Text").map((n) => flat(n.props.style));
    expect(title).toMatchObject({ color: stubColors.textBright, fontSize: 14 });
    expect(suffix).toMatchObject({ color: stubColors.textMuted });
    expect(detail).toMatchObject({ color: stubColors.textMuted, fontSize: 12.5 });
    // at the largest text sizes it grew over the page and pushed the command line off it: twice at most, as an agent's question
    const texts = findAll(tree, (n) => n.type === "Text");
    expect([texts[0]!.props.maxFontSizeMultiplier, texts[2]!.props.maxFontSizeMultiplier]).toEqual([2, 2]);
    const words = findAll(tree, (n) => n.props.accessibilityRole === "button")[0]!;
    expect(words.props.accessibilityLabel).toBe("Reconnecting to MacBook Pro, try 2 of 5. Your programs keep running there. This is the screen from 9:38.");
    const tryNow = findAll(tree, (n) => n.type === "Button")[0]!;
    expect(tryNow.props).toMatchObject({ label: "Try now", size: "small" });
    (words.props.onPress as () => void)();
    (tryNow.props.onPress as () => void)();
    expect(onPress).toHaveBeenCalledTimes(1);
    expect(onTry).toHaveBeenCalledTimes(1);
  });
  it("no Try now where another try cannot help", () => {
    const tree = draw({ ...banner, action: null, tone: "quiet", title: "Offline · this phone has no network", suffix: "" });
    expect(findAll(tree, (n) => n.type === "Button")).toHaveLength(0);
    // a dot in the tone's colour where nothing is being tried (PaneOffline)
    expect(findAll(tree, (n) => n.type === "Icon")).toHaveLength(0);
  });
  it("the steps in Connection wait with the shared cursor, never a static ◌ (b1 carried defect)", () => {
    const tree = render({
      type: PaneSteps,
      props: {
        steps: [
          { tone: "done", mark: "✓", label: "Reached studio-mac on this network", note: "" },
          { tone: "now", mark: "◌", label: "Get the screen", note: "Loading the screen…" },
          { tone: "todo", mark: "○", label: "Open this pane", note: "" },
          { tone: "bad", mark: "✕", label: "Reach studio-mac", note: "Rift quit on this computer" },
        ],
        hint: null,
        children: [],
      },
    }) as Node;
    expect(findAll(tree, (n) => n.type === "WaitCursor")).toHaveLength(1);
    expect(textOf(tree)).not.toContain("◌");
    expect(textOf(tree)).toBe("Reached studio-mac on this networkGet the screenLoading the screen…Open this paneReach studio-macRift quit on this computer");
  });
  it("each step a list row as the Connection* boards draw it: 48 pt, 12 from the top, 14 in, a line between; ✓ and ✕ icons, a ring to do; the label 15 bright (to do muted), the note 13 muted", () => {
    const s = (tone: string, label: string, note = "") => ({ tone, mark: "", label, note });
    const tree = render({ type: PaneSteps, props: { steps: [s("done", "A"), s("now", "B", "b"), s("todo", "C"), s("bad", "D", "d")], hint: null, children: [] } }) as Node;
    const rows = findAll(tree, (n) => n.props.accessible === true);
    expect(rows.map((r) => flat(r.props.style))).toEqual([
      expect.objectContaining({ minHeight: 48, paddingTop: 12, paddingHorizontal: 14, gap: 12 }),
      expect.objectContaining({ minHeight: 48, borderTopColor: stubColors.hairline }),
      expect.objectContaining({ borderTopColor: stubColors.hairline }),
      expect.objectContaining({ borderTopColor: stubColors.hairline }),
    ]);
    expect(flat(rows[0]!.props.style).borderTopColor).toBeUndefined();
    expect(findAll(tree, (n) => n.type === "Icon").map((i) => [i.props.name, i.props.size, i.props.color])).toEqual([
      ["check", 16, stubColors.success],
      ["close", 16, stubColors.error],
    ]);
    const label = (t: string) => flat(findAll(tree, (n) => n.type === "Text" && textOf(n) === t)[0]!.props.style);
    expect(label("A")).toMatchObject({ fontSize: 15, color: stubColors.textBright });
    expect(label("C")).toMatchObject({ color: stubColors.textMuted });
    for (const n of ["b", "d"]) expect(label(n)).toMatchObject({ fontSize: 13, color: stubColors.textMuted });
  });
});

describe("the keys", () => {
  const row = src("ui/ControlRow.tsx");
  it("labels in JetBrains Mono SemiBold 13 on the surface with the line (`.k`)", () => {
    expect(row).toMatch(/key: \{\s*borderRadius: 9,[\s\S]*?borderWidth: 1,\s*borderColor: colors\.hairline,/);
    expect(row).toContain("label: { fontFamily: monoSemibold, fontSize: 13 },");
  });
  it("a full-screen program's screen, the blocks and the update notice fill the page under the header, edge to edge", () => {
    expect(pane.match(/styles\.card\b/g)?.length).toBe(3);
    expect(pane).toContain('card: { backgroundColor: colors.bg, overflow: "hidden" },');
  });
  it("sit 8 pt under the field, the completions above it", () => {
    const composer = src("ui/Composer.tsx");
    expect(composer).toContain("keys: { marginTop: 2, zIndex: 2 },");
    expect(composer.indexOf("{completions ?? (chips ?")).toBeGreaterThan(-1);
    expect(composer.indexOf("{completions ?? (chips ?")).toBeLessThan(composer.indexOf("<View style={[styles.inputRow, ((waiting && !offlineBox) || queued.walking) && styles.waiting]}>"));
  });
});
