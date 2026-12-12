import { readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import { stubColors } from "./helpers/themeStub";
import { findAll, flat, load, render, textOf, uiDeps, type Node } from "./helpers/render";

// The pane against the Stitch "Top bar" renders (batch 2 of the phone redesign): row 1 (‹ with its
// need badge, the computer, search, ⋯) while nothing is typed in, row 2 (the tab pill, the chips)
// always; the ⋯ menu; the toast, a closed pane, the block cards, the opening card. Layout and pixels
// stay device checks (the sim captures).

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
  "@/paneView": { programMark: (p: string | null) => ({ logo: p === "claude" ? "claude" : null }) },
  "@/topBar": { chipWords: (c: { id: string; short: { color: string }[] }) => (c.id === "cwd" ? [] : c.id === "git_diff" ? c.short.filter((p) => p.color === "success" || p.color === "error") : c.short) },
  "./AgentLogo": { AgentLogo: "AgentLogo" },
  "./StatusMark": { WaitCursor: "WaitCursor" },
});
const { PaneHeader, TabPill, TopChips } = load("ui/TabBar.tsx", topDeps) as { PaneHeader: (p: object) => unknown; TabPill: (p: object) => unknown; TopChips: (p: object) => unknown };
const byLabel = (tree: unknown, label: string) => findAll(tree, (n) => n.type === "Pressable" && n.props.accessibilityLabel === label)[0]!;
const live = { live: true, label: "MacBook Pro", trying: false };

describe("the top bar (Top bar · Pane)", () => {
  const draw = (p: object = {}) =>
    render({
      type: PaneHeader,
      props: { host: "MacBook Pro", hostDot: "success", conn: live, need: 0, onBack: vi.fn(), onHost: vi.fn(), onSearch: vi.fn(), searching: false, onMore: vi.fn(), moreExpanded: false, rowOne: true, pill: "PILL", chips: "CHIPS", children: [], ...p },
    }) as Node;
  it("row 1: ‹, the computer with its dot, search, ⋯ (32 pt round, 10 in); row 2 under it: the pill, then the chips", () => {
    const tree = draw();
    expect(flat(tree.props.style)).toMatchObject({ paddingBottom: 8, gap: 6, backgroundColor: stubColors.chrome });
    // no rim under the bar (flat surfaces)
    expect(flat(tree.props.style).borderBottomWidth).toBeUndefined();
    const [row1, row2] = tree.props.children as Node[];
    expect(flat(row1!.props.style)).toMatchObject({ height: 36, paddingHorizontal: 10 });
    expect(findAll(row1, (n) => n.type === "Pressable").map((k) => k.props.accessibilityLabel)).toEqual(["Back to Home", "MacBook Pro, switch computer", "Find", "More"]);
    for (const label of ["Back to Home", "Find", "More"]) expect(flat(byLabel(tree, label).props.style)).toMatchObject({ width: 32, height: 32, borderRadius: 16, backgroundColor: stubColors.surface });
    expect(flat(row2!.props.style)).toMatchObject({ flexDirection: "row", justifyContent: "space-between", height: 32, paddingHorizontal: 10 });
    expect(row2!.props.children).toEqual(["PILL", "CHIPS"]);
    const host = byLabel(tree, "MacBook Pro, switch computer");
    expect(flat(findAll(host, (n) => n.type === "View")[0]!.props.style)).toMatchObject({ backgroundColor: stubColors.success, width: 8 });
    expect(flat(findAll(host, (n) => n.type === "Text")[0]!.props.style)).toMatchObject({ fontSize: 14, color: stubColors.textBright });
  });
  it("row 1 goes while the keyboard or the key panel is up; row 2 stays", () => {
    const tree = draw({ rowOne: false });
    const kids = (tree.props.children as unknown[]).filter((k) => k !== null) as Node[];
    expect(kids).toHaveLength(1);
    expect(kids[0]!.props.children).toEqual(["PILL", "CHIPS"]);
    expect(findAll(tree, (n) => n.props.accessibilityLabel === "More")).toEqual([]);
  });
  it("each control does its one thing: Home, Computers, the search, the ⋯ menu; ⋯ shows it is open", () => {
    const fns = { onBack: vi.fn(), onHost: vi.fn(), onSearch: vi.fn(), onMore: vi.fn() };
    const tree = draw(fns);
    for (const [label, fn] of [["Back to Home", fns.onBack], ["MacBook Pro, switch computer", fns.onHost], ["Find", fns.onSearch], ["More", fns.onMore]] as const) {
      (byLabel(tree, label).props.onPress as () => void)();
      expect(fn, label).toHaveBeenCalledOnce();
    }
    const close = byLabel(draw({ searching: true }), "Find");
    expect(close.props.accessibilityState).toEqual({ expanded: true });
    expect(flat(close.props.style).backgroundColor).toBe(stubColors.tints.accentBadge);
    const more = byLabel(draw({ moreExpanded: true }), "More");
    expect(more.props.accessibilityState).toEqual({ expanded: true });
    expect(flat(more.props.style).backgroundColor).toBe(stubColors.tints.accentBadge);
  });
  it("‹ counts the tabs that need you in amber over its corner: none, 1, 12, past 99", () => {
    expect(findAll(byLabel(draw(), "Back to Home"), (n) => n.type === "Text")).toEqual([]);
    for (const [need, shown] of [[1, "1"], [12, "12"], [140, "99+"]] as const) {
      const back = byLabel(draw({ need }), `Back to Home, ${need} ${need === 1 ? "needs" : "need"} you`);
      expect(textOf(back)).toBe(shown);
      expect(flat(findAll(back, (n) => n.type === "View")[0]!.props.style)).toMatchObject({ backgroundColor: stubColors.warning, top: -5, right: -5, height: 17 });
    }
  });
  it("offline (Top bar · Offline): the computer reads amber on its tint with the waiting cursor, search goes; a tap tries again now; given up, amber without the cursor", () => {
    const onRetry = vi.fn();
    const onHost = vi.fn();
    const tree = draw({ conn: { live: false, label: "MacBook Pro · Reconnecting…", trying: true }, onRetry, onHost });
    const wait = byLabel(tree, "MacBook Pro · Reconnecting…");
    (wait.props.onPress as () => void)();
    expect(onRetry).toHaveBeenCalledOnce();
    expect(onHost).not.toHaveBeenCalled();
    expect(wait.props.accessibilityHint).toBe("Your programs keep running there. Tries to connect again now.");
    expect(flat(wait.props.style)).toMatchObject({ height: 32, borderRadius: 16, backgroundColor: stubColors.tints.warningBadge });
    expect(findAll(wait, (n) => n.type === "WaitCursor")[0]!.props.color).toBe(stubColors.warning);
    expect(flat(findAll(wait, (n) => n.type === "Text")[0]!.props.style)).toMatchObject({ color: stubColors.warning, fontSize: 12 });
    expect(findAll(tree, (n) => n.props.accessibilityLabel === "Find")).toEqual([]);
    expect(byLabel(tree, "More")).toBeDefined();
    const down = byLabel(draw({ conn: { live: false, label: "MacBook Pro · Offline", trying: false }, onRetry }), "MacBook Pro · Offline");
    expect(findAll(down, (n) => n.type === "WaitCursor")).toEqual([]);
    expect(flat(down.props.style).backgroundColor).toBe(stubColors.tints.warningBadge);
    (down.props.onPress as () => void)();
    expect(onRetry).toHaveBeenCalledTimes(2);
  });
  it("the pane retries from row 1's label, and keeps the reconnect card only for a connected computer slow to send the pane", () => {
    expect(pane).toContain("onRetry={tryAgain}");
    expect(pane).toContain('const banner = load?.banner && status === "open" ? <ReconnectBanner banner={load.banner} onPress={details} onTry={tryAgain} /> : null;');
  });
  it("the pane wires it: row 1 by rowOneShown (the keyboard, the key panel), the ⋯ menu, row 2 off on its side with the keyboard", () => {
    expect(pane).toContain("const rowOne = rowOneShown({ keyboard, keyPanel });");
    expect(pane).toContain("onMore={openMore}");
    expect(pane).toContain("moreExpanded={moreUp}");
    expect(pane).toContain("pill={onSide && keyboard ? null : pill}");
    expect(pane).toContain('router.push({ pathname: "/computers", params: { key } });');
    expect(pane).toMatch(/const goBack = \(\) => \{\s*dismissKeyboard\(\);\s*if \(router\.canGoBack\(\)\) router\.back\(\);\s*else router\.replace\("\/"\);/);
    expect(pane).toContain("const need = needTabs(s.hosts);");
    expect(pane).not.toMatch(/<TabBar\b|<ChipRow\b|<Dock\b|<ContextLine\b/);
  });
});

describe("the tab pill (Top bar · Pane)", () => {
  const base = { title: "api", program: null, agent: false, state: null, pane: null, line: "tab 2 of 3", hasPrev: true, hasNext: true, onOpen: vi.fn() };
  const draw = (p: object = {}) => render({ type: TabPill, props: { ...base, onStep: vi.fn(() => true), children: [], ...p } }) as Node;
  const pill = (tree: Node) => findAll(tree, (n) => n.type === "Pressable")[0]!;
  it("solid accent, 32 pt: the dark disc with ›, the name in mono, ⌄; a tap opens the tab list", () => {
    const onOpen = vi.fn();
    const tree = draw({ onOpen });
    expect(tree.type).toBe("GestureDetector");
    expect(flat(pill(tree).props.style)).toMatchObject({ height: 32, borderRadius: 16, paddingLeft: 4, paddingRight: 10, backgroundColor: stubColors.accent, minWidth: 72, maxWidth: "46%", flexShrink: 0.25 });
    expect(flat(pill(tree).props.style).borderWidth).toBeUndefined();
    expect(pill(tree).props.accessibilityLabel).toBe("Tab api, tab 2 of 3");
    const texts = findAll(tree, (n) => n.type === "Text");
    expect(texts.map(textOf)).toEqual(["›", "api"]);
    expect(flat(texts[1]!.props.style)).toMatchObject({ color: stubColors.onAccent, fontSize: 13 });
    expect(findAll(tree, (n) => n.type === "Icon").map((n) => n.props.name)).toEqual(["chevronDown"]);
    expect(findAll(draw({ open: true }), (n) => n.type === "Icon").map((n) => n.props.name)).toEqual(["chevronUp"]);
    (pill(tree).props.onPress as () => void)();
    expect(onOpen).toHaveBeenCalledOnce();
  });
  it("its state: the waiting cursor while working, amber for needs you, red for failed, nothing idle; 1/2 for a tab of panes; Claude's logo in the disc", () => {
    expect(findAll(draw({ state: "working" }), (n) => n.type === "WaitCursor")).toHaveLength(1);
    const dot = (state: string) => findAll(draw({ state }), (n) => n.type === "View" && flat(n.props.style).width === 8)[0]!;
    expect(flat(dot("needs").props.style).backgroundColor).toBe(stubColors.warning);
    expect(flat(dot("failed").props.style).backgroundColor).toBe(stubColors.error);
    expect(findAll(draw(), (n) => n.type === "View" && flat(n.props.style).width === 8)).toEqual([]);
    expect(findAll(draw({ pane: "1/2" }), (n) => n.type === "Text").map(textOf)).toContain("1/2");
    expect(findAll(draw({ program: "claude" }), (n) => n.type === "AgentLogo")).toHaveLength(1);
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
  it("the pane hands it the tab's state, line, pane mark and steps; a two-finger swipe on the output steps the same way", () => {
    expect(pane).toContain("hasPrev={switcherStep(tabIndex, tabCount, -1) !== null}");
    expect(pane).toContain("line={switcherLine(rowLoc.tab, tabIndex + 1, tabCount, ownKeys ? program : null, askSince === null ? null : askClock - askSince)}");
    expect(pane).toContain("state={tabDot}");
    expect(pane).toContain("const pillPane = rowLoc ? paneMark(rowLoc.tab.panes.findIndex((p) => p.id === paneId), rowLoc.tab.panes.length) : null;");
    expect(pane).toContain("pane={pillPane}");
    expect(pane).toMatch(/const to = dir === 1 \? nextPane : prevPane;\s*if \(to === null\) return false;/);
    expect(pane).toContain("onTabSwipe={onStepTab}");
  });
});

describe("the chips in row 2 (Top bar · Pane)", () => {
  const chip = (id: string, opens: string | null, short: { text: string; color: string }[]) => ({ id, icon: id === "cwd" ? "folder" : id === "git_branch" ? "branch" : "diff", short, full: short, opens, spoken: `${id} chip` });
  const chips = [
    chip("cwd", "dirs", [{ text: "~/code/api", color: "text" }]),
    chip("git_branch", "branches", [{ text: "main", color: "text" }]),
    chip("git_diff", null, [{ text: "2", color: "text" }, { text: "+23", color: "success" }, { text: "−2", color: "error" }]),
  ];
  const draw = (p: object = {}) => render({ type: TopChips, props: { chips, more: 0, onOpen: vi.fn(), onMore: vi.fn(), children: [], ...p } }) as Node;
  it("the folder (its icon, round), the branch, the changes (+23 −2): 32 pt on the surface, 4 apart; a tap opens its menu, one without only shows", () => {
    const onOpen = vi.fn();
    const tree = draw({ onOpen });
    expect(flat(tree.props.style)).toMatchObject({ flexDirection: "row", gap: 4, flexShrink: 1, minWidth: 0 });
    const pills = findAll(tree, (n) => n.type === "Pressable");
    expect(pills.map((p) => p.props.accessibilityLabel)).toEqual(["cwd chip", "git_branch chip", "git_diff chip"]);
    expect(flat(pills[0]!.props.style)).toMatchObject({ width: 32, height: 32, borderRadius: 16, backgroundColor: stubColors.surface });
    expect(findAll(pills[0]!, (n) => n.type === "Text")).toEqual([]);
    expect(flat(pills[1]!.props.style)).toMatchObject({ height: 32, borderRadius: 16, backgroundColor: stubColors.surface, flexShrink: 1, minWidth: 56 });
    expect(textOf(pills[1]!)).toBe("main");
    expect(textOf(pills[2]!)).toBe("+23 −2");
    const runs = findAll(pills[2]!, (n) => n.type === "Text" && typeof n.props.style === "object" && !Array.isArray(n.props.style) && "color" in (n.props.style as object));
    expect(runs.map((r) => flat(r.props.style).color).slice(1)).toEqual([stubColors.success, stubColors.error]);
    expect(pills[2]!.props.disabled).toBe(true);
    (pills[0]!.props.onPress as () => void)();
    expect(onOpen).toHaveBeenCalledWith(chips[0]);
    expect(render({ type: TopChips, props: { chips: [], more: 0, onOpen, onMore: vi.fn(), children: [] } })).toBeNull();
  });
  it("+N for the pane's other chips opens This pane", () => {
    const onMore = vi.fn();
    const more = byLabel(draw({ more: 3, onMore }), "3 more chips");
    expect(textOf(more)).toBe("+3");
    expect(flat(more.props.style)).toMatchObject({ width: 32, height: 32, borderRadius: 16 });
    (more.props.onPress as () => void)();
    expect(onMore).toHaveBeenCalledOnce();
  });
  it("the pane: on every pane screen (R12), Claude's and a program's too, opening the chip sheets; none in the command line", () => {
    expect(pane).toContain("const rowChipsShown = !closed && !!host;");
    expect(pane).toContain("<TopChips chips={chips} more={rowFit.more} onOpen={openChip} onMore={openThisPane} />");
    expect(pane).toContain('router.push({ pathname: "/chips", params: { key, pane: String(paneId), menu: c.opens } });');
    expect(pane).toContain("const rowCandidates = rowChips(allChips);");
    expect(pane).not.toContain("chips={chipRow}");
  });
});

describe("the toast and the ⋯ menu", () => {
  const { Toast } = load("ui/useToast.tsx", uiDeps("ios")) as { Toast: (p: object) => unknown };
  it("is the one neutral pill (R11): 36 pt, fully round, 14 in, Geist 500 13 in the bright text, an optional icon 8 before, a soft shadow", () => {
    const tree = render({ type: Toast, props: { text: "Notifications off for this computer", children: [] } }) as Node;
    const text = findAll(tree, (n) => n.type === "Text")[0]!;
    expect(flat(text.props.style)).toMatchObject({ color: stubColors.textBright, fontSize: 13, lineHeight: 18 });
    const pill = tree.props.children[0] as Node;
    expect(flat(pill.props.style)).toMatchObject({ minHeight: 36, paddingHorizontal: 14, borderRadius: 18, gap: 8, backgroundColor: stubColors.menu });
    expect(pill.props.accessibilityLabel).toBe("Notifications off for this computer");
    expect(findAll(tree, (n) => n.type === "Icon")).toHaveLength(0);
    const copied = render({ type: Toast, props: { text: "Copied", icon: "check", children: [] } }) as Node;
    expect(findAll(copied, (n) => n.type === "Icon")[0]!.props).toMatchObject({ name: "check", size: 14, color: stubColors.textBright });
    expect(flat(tree.props.style)).toMatchObject({ shadowOpacity: 0.35, shadowOffset: { width: 0, height: 10 } });
  });
  it("the toast hangs centred 12 pt over the command line (or the screen's bottom without one); This pane's Search this pane opens the search once the pane is on top", () => {
    expect(pane).toContain('toastOver: { position: "absolute", left: 0, right: 0, bottom: "100%", marginBottom: 12, alignItems: "center", zIndex: 1 },');
    expect(pane).toMatch(/const footer = \(\s*<View style=\{styles\.footer\}>\s*\{toastShown \? \(/);
    expect(pane).toContain("style={[styles.toastWrap, { bottom: insets.bottom + 12 }]}");
    expect(pane).toContain('if (takePaneSearch(key, paneId)) openFind("");');
    expect(pane).toContain("const toastShown = toast ? <Toast text={toast} icon={toastIcon} /> : null;");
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
    expect(pane).toContain('closed: { flex: 1, backgroundColor: colors.bg, alignItems: "center", justifyContent: "center", gap: 6, paddingHorizontal: 40 },');
    expect(pane).toContain('closedTitle: { fontFamily: ui(600), color: colors.textBright, fontSize: 16, lineHeight: 22, textAlign: "center" },');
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
    expect(flat(tree.props.style)).toMatchObject({ backgroundColor: stubColors.surface, marginHorizontal: 12, marginBottom: 8, borderRadius: 10 });
    // flat 2026: no rim
    expect(flat(tree.props.style).borderWidth).toBeUndefined();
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
  it("labels in JetBrains Mono SemiBold 13, flat on the surface, 10 pt corners (the Stitch key row)", () => {
    expect(row).toMatch(/key: \{\s*borderRadius: 10,/);
    expect(row).not.toContain("borderWidth");
    expect(row).toContain("label: { fontFamily: monoSemibold, fontSize: 13 },");
  });
  it("the terminal and the update notice fill the page under the header, edge to edge", () => {
    expect(pane.match(/styles\.card\b/g)?.length).toBe(2);
    expect(pane).toContain('card: { backgroundColor: colors.bg, overflow: "hidden" },');
  });
  it("sit 8 pt under the field, the completions above it", () => {
    const composer = src("ui/Composer.tsx");
    expect(composer).toContain("keys: { marginTop: 2, zIndex: 2 },");
    expect(composer.indexOf("{completions}")).toBeGreaterThan(-1);
    expect(composer.indexOf("{completions}")).toBeLessThan(composer.indexOf("<View style={[styles.inputRow, ((waiting && !offlineBox) || queued.walking) && styles.waiting]}>"));
  });
});
