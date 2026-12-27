import { readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import { endedWords } from "../src/ui/paneLoad";
import { stubColors } from "./helpers/themeStub";
import { findAll, flat, load, render, textOf, uiDeps, type Node } from "./helpers/render";

// The pane: row 1 (‹ with its need badge, the tab switcher, search, ⋯) always, row 2 (the chips)
// while nothing is typed in, the computer only while it is away; the toast, a closed pane, the
// reconnect card, the keys. Layout and pixels stay device checks (the sim captures).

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
  "@/topBar": { BRANCH_MIN: 64, chipWords: (c: { id: string; short: { color: string }[] }) => (c.id === "cwd" ? [] : c.id === "git_diff" ? c.short.filter((p) => p.color === "success" || p.color === "error") : c.short) },
  "./ProgramMark": { ProgramMark: "ProgramMark" },
});
const { PaneHeader, TabPill, TopChips } = load("ui/TabBar.tsx", topDeps) as { PaneHeader: (p: object) => unknown; TabPill: (p: object) => unknown; TopChips: (p: object) => unknown };
const byLabel = (tree: unknown, label: string) => findAll(tree, (n) => n.type === "Pressable" && n.props.accessibilityLabel === label)[0]!;
const live = { live: true, label: "MacBook Pro" };

describe("the top bar", () => {
  const draw = (p: object = {}) =>
    render({
      type: PaneHeader,
      props: { conn: live, refused: false, connecting: false, need: 0, onBack: vi.fn(), onTabs: vi.fn(), onRetry: vi.fn(), onRefused: vi.fn(), onSearch: vi.fn(), searching: false, onMore: vi.fn(), moreExpanded: false, pill: "PILL", chips: "CHIPS", children: [], ...p },
    }) as Node;
  const labels = (tree: unknown) => findAll(tree, (n) => n.type === "Pressable").map((k) => k.props.accessibilityLabel);
  const rows = (tree: Node) => (tree.props.children as unknown[]).filter(Boolean) as Node[];

  it("row 1: ‹, the tab switcher, search, ⋯ (36 pt in 44, a control's corners); row 2 under it: the chips; both 44 pt, no line", () => {
    const tree = draw();
    expect(flat(tree.props.style)).toEqual({ paddingBottom: 4, backgroundColor: stubColors.bg });
    const [row1, row2] = rows(tree);
    expect(flat(row1!.props.style)).toMatchObject({ height: 44, paddingHorizontal: 6 });
    expect(labels(row1)).toEqual(["Back to Tabs", "Find", "More"]);
    expect(textOf(row1)).toBe("PILL");
    for (const label of ["Back to Tabs", "Find", "More"]) expect(flat(byLabel(tree, label).props.style)).toMatchObject({ width: 36, height: 36, borderRadius: 8, backgroundColor: stubColors.surface });
    expect(flat(row2!.props.style)).toMatchObject({ flexDirection: "row", height: 44 });
    expect(textOf(row2)).toBe("CHIPS");
  });

  it("something is typed in: row 2 goes, row 1 stays whole", () => {
    const tree = draw({ chips: null });
    expect(rows(tree)).toHaveLength(1);
    expect(labels(tree)).toEqual(["Back to Tabs", "Find", "More"]);
    expect(textOf(tree)).toBe("PILL");
  });

  it("each control does its one thing: Home, the search, the ⋯ menu; open, it says so and its icon takes the accent", () => {
    const fns = { onBack: vi.fn(), onSearch: vi.fn(), onMore: vi.fn() };
    const tree = draw(fns);
    for (const [label, fn] of [["Back to Tabs", fns.onBack], ["Find", fns.onSearch], ["More", fns.onMore]] as const) {
      (byLabel(tree, label).props.onPress as () => void)();
      expect(fn, label).toHaveBeenCalledOnce();
    }
    const both = draw({ searching: true, moreExpanded: true });
    for (const label of ["Find", "More"]) {
      expect(byLabel(both, label).props.accessibilityState, label).toMatchObject({ expanded: true });
      expect(findAll(byLabel(both, label), (n) => n.type === "Icon")[0]!.props.color, label).toBe(stubColors.accent);
      expect(findAll(byLabel(tree, label), (n) => n.type === "Icon")[0]!.props.color, label).toBe(stubColors.textBright);
    }
  });

  it("‹ counts the tabs that need you over its corner: none, 1, 12, past 99", () => {
    expect(findAll(byLabel(draw(), "Back to Tabs"), (n) => n.type === "Text")).toEqual([]);
    for (const [need, shown] of [[1, "1"], [12, "12"], [140, "99+"]] as const) {
      expect(textOf(byLabel(draw({ need }), `Back to Tabs, ${need} ${need === 1 ? "needs" : "need"} you`))).toBe(shown);
    }
  });

  it("the computer is named only while it is away: then in row 2, in the chips' place, with Try Again", () => {
    expect(textOf(draw())).not.toContain("MacBook Pro");
    expect(labels(draw()).join()).not.toContain("MacBook Pro");
    const onRetry = vi.fn();
    const away = { conn: { live: false, label: "MacBook Pro is offline" }, onRetry };
    const tree = draw(away);
    expect(textOf(rows(tree)[0])).toBe("PILL");
    expect(textOf(rows(tree)[1])).toBe("MacBook Pro is offlineTry Again");
    const again = byLabel(tree, "Try Again");
    expect(flat(again.props.style).height).toBe(44);
    (again.props.onPress as () => void)();
    expect(onRetry).toHaveBeenCalledOnce();
    // typing: still said
    expect(textOf(draw({ ...away, chips: null }))).toContain("MacBook Pro is offline");
    // an attempt is out: nothing to tap
    expect(byLabel(draw({ ...away, connecting: true }), "Connecting…").props.disabled).toBe(true);
  });

  it("the pane says it is away for as long as it is, and keeps the reconnect card only for a connected computer slow to send the pane", () => {
    expect(pane).toContain("onRetry={tryAgain}");
    expect(pane).toContain("label: awayText(hostName, conn.state) }}");
    expect(pane).toContain('const banner = load?.banner && status === "open" ? <ReconnectBanner banner={load.banner} onPress={details} onTry={tryAgain} /> : null;');
  });

  it("the pane wires it: row 2 by rowTwoShown, row 1 always, the ⋯ menu", () => {
    expect(pane).toContain("const rowTwo = rowTwoShown({ keyboard, keyPanel, finding: find !== null, away: !conn.live }) && !(onSide && (keyboard || keyPanel));");
    expect(pane).toContain("chips={rowTwo ? topChips : null}");
    expect(pane).toContain("pill={pill}");
    expect(pane).toContain("onMore={openMore}");
    expect(pane).toContain("moreExpanded={moreUp}");
    expect(pane).toMatch(/const goBack = \(\) => \{\s*dismissKeyboard\(\);\s*if \(router\.canGoBack\(\)\) router\.back\(\);\s*else router\.replace\("\/"\);/);
    expect(pane).toContain("const need = needTabs(s.hosts);");
    expect(pane).not.toMatch(/<TabBar\b|<ChipRow\b|<Dock\b|<ContextLine\b/);
  });
});

describe("the tab switcher", () => {
  const base = { title: "api", program: null, agent: false, pane: null, line: "tab 2 of 3", hasPrev: true, hasNext: true, onOpen: vi.fn() };
  const draw = (p: object = {}) => render({ type: TabPill, props: { ...base, onStep: vi.fn(() => true), children: [], ...p } }) as Node;
  const pill = (tree: Node) => findAll(tree, (n) => n.type === "Pressable")[0]!;
  it("solid accent, 36 pt: the program's mark on its tile, the name in mono, ⌄; a tap opens the tab list", () => {
    const onOpen = vi.fn();
    const tree = draw({ onOpen });
    expect(tree.type).toBe("GestureDetector");
    expect(flat(pill(tree).props.style)).toMatchObject({ height: 36, borderRadius: 8, backgroundColor: stubColors.accent, minWidth: 88, flexShrink: 1 });
    expect(flat(pill(tree).props.style).borderWidth).toBeUndefined();
    expect(pill(tree).props.accessibilityLabel).toBe("Tab api, tab 2 of 3");
    const texts = findAll(tree, (n) => n.type === "Text");
    expect(texts.map(textOf)).toEqual(["api"]);
    expect(flat(texts[0]!.props.style)).toMatchObject({ color: stubColors.onAccent, fontSize: 13 });
    expect(findAll(tree, (n) => n.type === "Icon").map((n) => n.props.name)).toEqual(["chevronDown"]);
    expect(findAll(draw({ open: true }), (n) => n.type === "Icon").map((n) => n.props.name)).toEqual(["chevronUp"]);
    (pill(tree).props.onPress as () => void)();
    expect(onOpen).toHaveBeenCalledOnce();
  });
  it("its program's mark; 1/2 for a tab of panes; its state is in what is said, not drawn", () => {
    expect(findAll(draw({ program: "claude", agent: true }), (n) => n.type === "ProgramMark")[0]!.props).toMatchObject({ program: "claude", agent: true });
    expect(findAll(draw({ pane: "1/2" }), (n) => n.type === "Text").map(textOf)).toEqual(["api", "1/2"]);
    expect(pill(draw({ line: "Working · tab 2 of 3" })).props.accessibilityLabel).toBe("Tab api, Working, tab 2 of 3");
  });
  it("a swipe: left is the next tab, right the previous; past either end only a light haptic (no wrap)", () => {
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
    const names = (p: object) => (pill(draw(p)).props.accessibilityActions as { label: string }[]).map((a) => a.label);
    expect(names({})).toEqual(["Next tab", "Previous tab"]);
    expect(names({ hasPrev: false })).toEqual(["Next tab"]);
    expect(names({ hasNext: false, hasPrev: false, onPanes: vi.fn() })).toEqual(["Panes of this tab"]);
  });
  it("the pane hands it the tab's line, pane mark and steps; a two-finger swipe on the output steps the same way", () => {
    expect(pane).toContain("hasPrev={switcherStep(tabIndex, tabCount, -1) !== null}");
    expect(pane).toContain("line={switcherLine(rowLoc.tab, tabIndex + 1, tabCount, ownKeys ? program : null, askSince === null ? null : askClock - askSince)}");
    expect(pane).toContain("const pillPane = rowLoc ? paneMark(rowLoc.tab.panes.findIndex((p) => p.id === paneId), rowLoc.tab.panes.length) : null;");
    expect(pane).toContain("pane={pillPane}");
    expect(pane).toMatch(/const to = dir === 1 \? nextPane : prevPane;\s*if \(to === null\) return false;/);
    expect(pane).toContain("onTabSwipe={onStepTab}");
  });
});

describe("the chips in row 2", () => {
  const chip = (id: string, opens: string | null, short: { text: string; color: string }[]) => ({ id, icon: id === "cwd" ? "folder" : id === "git_branch" ? "branch" : "diff", short, full: short, opens, spoken: `${id} chip` });
  const chips = [
    chip("cwd", "dirs", [{ text: "~/code/api", color: "text" }]),
    chip("git_branch", "branches", [{ text: "main", color: "text" }]),
    chip("git_diff", null, [{ text: "2", color: "text" }, { text: "+23", color: "success" }, { text: "−2", color: "error" }]),
  ];
  const draw = (p: object = {}) => render({ type: TopChips, props: { chips, more: 0, onOpen: vi.fn(), onMore: vi.fn(), children: [], ...p } }) as Node;
  it("the folder (its icon), the branch, the changes (+23 −2): 36 pt in 44 on the surface; a tap opens its menu, one without only shows", () => {
    const onOpen = vi.fn();
    const tree = draw({ onOpen });
    expect(flat(tree.props.style)).toMatchObject({ flexDirection: "row", flexShrink: 1, minWidth: 0 });
    const pills = findAll(tree, (n) => n.type === "Pressable");
    expect(pills.map((p) => p.props.accessibilityLabel)).toEqual(["cwd chip", "git_branch chip", "git_diff chip"]);
    for (const p of pills) {
      expect(flat(p.props.style)).toMatchObject({ height: 44 });
      expect(flat(p.props.style).minWidth).toBeGreaterThanOrEqual(44);
      expect(flat(findAll(p, (n) => n.type === "View")[0]!.props.style)).toMatchObject({ height: 36, borderRadius: 8, backgroundColor: stubColors.surface });
    }
    expect(findAll(pills[0]!, (n) => n.type === "Text")).toEqual([]);
    // the branch alone gives way
    expect(pills.map((p) => flat(p.props.style).flexShrink)).toEqual([0, 1, 0]);
    expect(textOf(pills[1]!)).toBe("main");
    expect(textOf(pills[2]!)).toBe("+23−2");
    expect(findAll(pills[2]!, (n) => n.type === "Text").map((r) => flat(r.props.style).color)).toEqual([stubColors.success, stubColors.error]);
    expect(pills[2]!.props.disabled).toBe(true);
    (pills[0]!.props.onPress as () => void)();
    expect(onOpen).toHaveBeenCalledWith(chips[0]);
    expect(render({ type: TopChips, props: { chips: [], more: 0, onOpen, onMore: vi.fn(), children: [] } })).toBeNull();
  });
  it("+N for the pane's other chips opens This pane", () => {
    const onMore = vi.fn();
    const more = byLabel(draw({ more: 3, onMore }), "3 more chips");
    expect(textOf(more)).toBe("+3");
    expect(flat(more.props.style)).toMatchObject({ height: 44, minWidth: 44 });
    (more.props.onPress as () => void)();
    expect(onMore).toHaveBeenCalledOnce();
  });
  it("the pane: on every pane screen (R12), Claude's and a program's too, opening the chip sheets; none in the command line", () => {
    expect(pane).toContain("const rowChipsShown = !closed && !!host;");
    expect(pane).toContain("<TopChips chips={chips} more={rowFit.more} onOpen={openChip} onMore={openThisPane} />");
    expect(pane).toContain('router.push({ pathname: "/chips", params: { key, pane: String(paneId), menu: c.opens } });');
    expect(pane).toContain("const rowOrder = sheetChips(allChips);");
    expect(pane).not.toContain("chips={chipRow}");
  });
});

describe("the toast and the ⋯ menu", () => {
  const { Toast } = load("ui/useToast.tsx", uiDeps("ios")) as { Toast: (p: object) => unknown };
  it("is the one toast (R11): 44 pt on the sheet's ground with a hairline, an optional icon before the words, a soft shadow", () => {
    const tree = render({ type: Toast, props: { text: "Notifications off for this computer", children: [] } }) as Node;
    expect(flat(findAll(tree, (n) => n.type === "Text")[0]!.props.style)).toMatchObject({ color: stubColors.textBright, fontSize: 14 });
    const box = tree.props.children[0] as Node;
    expect(flat(box.props.style)).toMatchObject({ minHeight: 44, borderRadius: 8, borderWidth: 1, backgroundColor: stubColors.menu });
    expect(box.props.accessibilityLabel).toBe("Notifications off for this computer");
    expect(findAll(tree, (n) => n.type === "Icon")).toHaveLength(0);
    const copied = render({ type: Toast, props: { text: "Copied", icon: "check", children: [] } }) as Node;
    expect(findAll(copied, (n) => n.type === "Icon")[0]!.props).toMatchObject({ name: "check", color: stubColors.success });
    expect(flat(tree.props.style)).toHaveProperty("shadowOpacity");
  });
  it("the toast hangs centred 12 pt over the command line (or the screen's bottom without one); This pane's Search this pane opens the search once the pane is on top", () => {
    expect(pane).toContain('toastOver: { position: "absolute", left: 20, right: 20, bottom: "100%", marginBottom: 12, alignItems: "center", zIndex: 1 },');
    expect(pane).toMatch(/const footer = \(\s*<View style=\{\[styles\.footer, bar && styles\.footerSelecting, [^\n]*\]\}>\s*<View pointerEvents="box-none" style=\{styles\.toastOver\}>\s*\{toastShown\}/);
    expect(pane).toContain("style={[styles.toastWrap, { bottom: insets.bottom + 12 }]}");
    expect(pane).toContain('if (takePaneSearch(key, paneId)) openFind("");');
    // an Undo of a close takes the toast's place
    expect(pane).toContain("const toastShown = <UndoClose replace>{toast ? <Toast text={toast} icon={toastIcon} /> : null}</UndoClose>;");
  });
});

describe("a pane that closed", () => {
  it("keeps the tab row of its tab and offers the tab's other pane, or Tabs", () => {
    expect(pane).toContain("const rowLoc = loc ?? closedLoc;");
    expect(pane).toContain("This pane has closed\n");
    expect(pane).toContain("Its tab has ${closedLoc.tab.panes.length === 1 ? \"one other pane\"");
    // the PaneClosed board: two small buttons under the words, the `empty` title 16 and 6 pt apart, 40 pt in
    expect(pane).toContain('<Button label="Other pane" variant="primary" size="small" numberOfLines={1} onPress={() => goPane(closedLoc.pane.id)} />');
    expect(pane).toContain('<Button label="Tabs" variant={closedLoc ? "secondary" : "primary"} size="small" numberOfLines={1} onPress={openAllTabs} />');
    expect(pane).not.toContain('label="Portals"');
    expect(pane).toContain('closed: { flex: 1, backgroundColor: colors.bg, alignItems: "center", justifyContent: "center", gap: 4, paddingHorizontal: 40 },');
    expect(pane).toContain('closedTitle: { ...font.name, color: colors.textBright, textAlign: "center" },');
  });
});

describe("the page under the header", () => {
  it("is the terminal: no block cards, no steps card, no skeleton", () => {
    expect(pane).not.toMatch(/BlockCards|BlockView|FlashList/);
    // every chip, Time on tab's too, is a row of This pane (test/this-pane.test.ts)
    expect(pane).not.toContain("elapsedChip");
    // no steps card (they are in Connection), no block skeleton: the terminal holds the place
    expect(pane).not.toContain("BlockSkeleton");
    expect(pane).not.toMatch(/PaneCard|PaneStrip/);
  });
  it("a copy from the terminal says it with the kit toast: Copied with a check (PaneCopied)", () => {
    expect(readFileSync(new URL("../src/ui/StreamTerminal.tsx", import.meta.url), "utf8")).toContain('<Toast text="Copied" icon="check" />');
  });
  it("asking for a password (PaneAskingPassword): the strip's question and prompt take a second line, as the board draws them", () => {
    expect(pane).toMatch(/<Text style=\{styles\.askingText\} numberOfLines=\{2\}>/);
  });
});

describe("the reconnect line (UxReconnect)", () => {
  const deps = uiDeps("ios", { "./Button": { Button: "Button" }, "./StatusMark": { WaitCursor: "WaitCursor" } });
  const { ReconnectBanner, EndedCard, PaneSteps } = load("ui/PaneLoading.tsx", { ...deps, "react-native": { ...(deps["react-native"] as object), Animated: { View: "Animated.View" }, AccessibilityInfo: { announceForAccessibility: () => {} }, Easing: {} } }) as {
    ReconnectBanner: (p: object) => unknown;
    EndedCard: (p: object) => unknown;
    PaneSteps: (p: object) => unknown;
  };
  const banner = { title: "Reconnecting to MacBook Pro", suffix: "try 2 of 5", detail: "Your programs keep running there. This is the screen from 9:38.", tone: "busy", action: "Try Again" };
  const draw = (b: object, onPress = vi.fn(), onTry = vi.fn()) => render({ type: ReconnectBanner, props: { banner: b, onPress, onTry, children: [] } }) as Node;
  it("a card on the surface (PaneReconnecting): ↻ in amber, the title bright with its try dim, what is known muted, Try again a small button beside", () => {
    const onPress = vi.fn();
    const onTry = vi.fn();
    const tree = draw(banner, onPress, onTry);
    expect(textOf(tree)).toBe("Reconnecting to MacBook Pro · try 2 of 5Your programs keep running there. This is the screen from 9:38.");
    expect(flat(tree.props.style)).toMatchObject({ backgroundColor: stubColors.surface, marginHorizontal: 12, borderRadius: 8 });
    // no rim
    expect(flat(tree.props.style).borderWidth).toBeUndefined();
    expect(findAll(tree, (n) => n.type === "Icon")[0]!.props.color).toBe(stubColors.warning);
    const [title, suffix, detail] = findAll(tree, (n) => n.type === "Text").map((n) => flat(n.props.style));
    expect(title).toMatchObject({ color: stubColors.textBright, fontSize: 14 });
    expect(suffix).toMatchObject({ color: stubColors.textMuted });
    expect(detail).toMatchObject({ color: stubColors.textMuted, fontSize: 14 });
    // at the largest text sizes it grew over the page and pushed the command line off it: twice at most, as an agent's question
    const texts = findAll(tree, (n) => n.type === "Text");
    expect([texts[0]!.props.maxFontSizeMultiplier, texts[2]!.props.maxFontSizeMultiplier]).toEqual([2, 2]);
    const words = findAll(tree, (n) => n.props.accessibilityRole === "button")[0]!;
    expect(words.props.accessibilityLabel).toBe("Reconnecting to MacBook Pro, try 2 of 5. Your programs keep running there. This is the screen from 9:38.");
    const tryNow = findAll(tree, (n) => n.type === "Button")[0]!;
    expect(tryNow.props).toMatchObject({ label: "Try Again", size: "small" });
    (words.props.onPress as () => void)();
    (tryNow.props.onPress as () => void)();
    expect(onPress).toHaveBeenCalledTimes(1);
    expect(onTry).toHaveBeenCalledTimes(1);
  });
  it("no Try again where another try cannot help", () => {
    const tree = draw({ ...banner, action: null, tone: "quiet", title: "Offline · this phone has no network", suffix: "" });
    expect(findAll(tree, (n) => n.type === "Button")).toHaveLength(0);
    // the warning mark, muted, where nothing is being tried
    expect(findAll(tree, (n) => n.type === "Icon").map((n) => [n.props.name, n.props.color])).toEqual([["warning", stubColors.textMuted]]);
  });
  const card = (ended: Parameters<typeof endedWords>[0], p: object = {}, can = true) => render({ type: EndedCard, props: { words: endedWords(ended, "MacBook Pro", can), busy: false, onPress: vi.fn(), children: [], ...p } }) as Node;
  it("a lost pane (ReconnectLost): what happened, and Reconnect under the words as wide as the card", () => {
    const onPress = vi.fn();
    const tree = card({ exit: null, lost: true }, { onPress });
    expect(textOf(tree)).toBe("Lost the session serviceThe shell may still be running on MacBook Pro.");
    expect(flat(tree.props.style)).toMatchObject({ backgroundColor: stubColors.surface, marginHorizontal: 12, borderRadius: 8, flexDirection: "column", alignItems: "stretch" });
    expect(findAll(tree, (n) => n.type === "Icon").map((n) => [n.props.name, n.props.color])).toEqual([["warning", stubColors.error]]);
    expect(findAll(tree, (n) => n.props.accessibilityRole === "text")[0]!.props.accessibilityLabel).toBe("Lost the session service, The shell may still be running on MacBook Pro.");
    const button = findAll(tree, (n) => n.type === "Button")[0]!;
    expect(button.props).toMatchObject({ label: "Reconnect", variant: "primary", busy: false });
    // 44 pt: the regular size, never the small one
    expect(button.props.size).toBeUndefined();
    (button.props.onPress as () => void)();
    expect(onPress).toHaveBeenCalledOnce();
    // the press is out (ReconnectBusy)
    expect(findAll(card({ exit: null, lost: true }, { busy: true }), (n) => n.type === "Button")[0]!.props).toMatchObject({ label: "Reconnecting", busy: true });
  });
  it("an ended program (ReconnectExited) says its code and offers Restart; view-only (ReconnectViewer) only says it", () => {
    const failed = card({ exit: 3 });
    expect(textOf(failed)).toBe("Process exited with code 3");
    expect(findAll(failed, (n) => n.type === "Icon")[0]!.props.color).toBe(stubColors.error);
    expect(findAll(failed, (n) => n.type === "Button")[0]!.props.label).toBe("Restart");
    expect(findAll(card({ exit: 3 }, { busy: true }), (n) => n.type === "Button")[0]!.props.label).toBe("Restarting");
    // it ended well: nothing in red
    expect(findAll(card({ exit: 0 }), (n) => n.type === "Icon")[0]!.props.color).toBe(stubColors.textMuted);
    expect(textOf(card({ exit: null }))).toBe("Process exited");
    for (const e of [{ exit: 3 }, { exit: null, lost: true }]) expect(findAll(card(e, {}, false), (n) => n.type === "Button")).toHaveLength(0);
  });
  it("the pane puts the card in the command line's place, and no reconnect card over it", () => {
    expect(pane).toMatch(/const composer =\s+ended \? \([\s\S]{0,260}<EndedCard words=\{endedWords\(ended, hostName, canRestart\(host\)\)\} busy=\{restarting\}/);
    expect(pane).toContain("{ended ? null : banner}");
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
  it("each step a list row: 52 pt, 20 in, a hairline between; ✓, ✕ and a ring to do; the label 16 bright (to do muted), the note 14 muted", () => {
    const s = (tone: string, label: string, note = "") => ({ tone, mark: "", label, note });
    const tree = render({ type: PaneSteps, props: { steps: [s("done", "A"), s("now", "B", "b"), s("todo", "C"), s("bad", "D", "d")], hint: null, children: [] } }) as Node;
    const rows = findAll(tree, (n) => n.props.accessible === true);
    expect(rows.map((r) => flat(r.props.style))).toEqual([
      expect.objectContaining({ minHeight: 52, paddingHorizontal: 20, gap: 12 }),
      expect.objectContaining({ minHeight: 52, borderTopColor: stubColors.hairline }),
      expect.objectContaining({ borderTopColor: stubColors.hairline }),
      expect.objectContaining({ borderTopColor: stubColors.hairline }),
    ]);
    expect(flat(rows[0]!.props.style).borderTopColor).toBeUndefined();
    expect(findAll(tree, (n) => n.type === "Icon").map((i) => [i.props.name, i.props.size, i.props.color])).toEqual([
      ["check", 16, stubColors.success],
      ["idle", 16, stubColors.textDim],
      ["close", 16, stubColors.error],
    ]);
    const label = (t: string) => flat(findAll(tree, (n) => n.type === "Text" && textOf(n) === t)[0]!.props.style);
    expect(label("A")).toMatchObject({ fontSize: 16, color: stubColors.textBright });
    expect(label("C")).toMatchObject({ color: stubColors.textMuted });
    for (const n of ["b", "d"]) expect(label(n)).toMatchObject({ fontSize: 14, color: stubColors.textMuted });
  });
});

describe("the keys", () => {
  const row = src("ui/ControlRow.tsx");
  it("labels in the kit's mono, flat on the surface, a control's corners", () => {
    expect(row).toMatch(/key: \{\s*borderRadius: radius\.control,/);
    expect(row).not.toContain("borderWidth");
    expect(row).toContain("label: { ...font.monoStrong },");
  });
  it("the terminal and the update notice fill the page under the header, edge to edge", () => {
    expect(pane.match(/styles\.card\b/g)?.length).toBe(2);
    expect(pane).toContain('card: { backgroundColor: colors.bg, overflow: "hidden" },');
  });
  it("sit under the field, the completions above it", () => {
    const composer = src("ui/Composer.tsx");
    expect(composer).toContain("keys: { paddingHorizontal: 12, paddingBottom: 8, zIndex: 2 },");
    expect(composer.indexOf("{completions}")).toBeGreaterThan(-1);
    expect(composer.indexOf("{completions}")).toBeLessThan(composer.indexOf("<View style={[styles.inputRow, waiting && !offlineBox && styles.waiting]}>"));
  });
});
