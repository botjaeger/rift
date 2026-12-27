import { readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import * as allTabsModel from "../src/allTabs";
import { matchesSearch, paneChips, paneLines, tabList, type TabListItem } from "../src/allTabs";
import * as chips from "../src/chips";
import type { HostView } from "../src/fleet";
import * as now from "../src/now";
import type { Tab } from "../src/protocol/types";
import * as reorder from "../src/reorder";
import * as swipe from "../src/swipe";
import * as connStatus from "../src/ui/connStatus";
import * as format from "../src/ui/format";
import { ask, board, conn, ctx, host, many, mbpOf, NOW, pane, tab } from "./helpers/hosts";
import { findAll, flat, load, react, render, textOf, uiDeps, type Node } from "./helpers/render";
import { stubColors } from "./helpers/themeStub";

// The Tabs sheet over a pane (ui/AllTabs.tsx): one computer's tabs as a list, at 1, 4, 40 and 100
// tabs; a swipe left closes, a hold reorders, past five tabs a filter.

const titles = (items: TabListItem[]) => items.flatMap((i) => [i.row.title, ...i.panes.map((p) => `  ${p.name}`)]);

describe("Tabs sheet model: one computer's tabs in its order", () => {
  it("4 tabs: the computer's order, a split tab's panes under it, the current one marked; no search", () => {
    const m = tabList(mbpOf(board()), ctx, { query: "", current: { host: "mbp", pane: 4 } });
    expect(titles(m.items)).toEqual(["dev server", "api", "project1", "  claude", "  cargo", "project2"]);
    expect([m.total, m.search]).toEqual([4, false]);
    expect(m.items.filter((i) => i.current).map((i) => [i.row.title, i.onScreen])).toEqual([["project1", 4]]);
    // the same pane id on another computer is not this one
    expect(tabList(mbpOf(board()), ctx, { query: "", current: { host: "mini", pane: 4 } }).items.some((i) => i.current)).toBe(false);
  });

  it("1 tab: one row; an unreachable computer: none", () => {
    expect(titles(tabList(host("h", "h", conn(), many(1)), ctx, { query: "", current: null }).items)).toEqual(["project1"]);
    expect(tabList(board()[0]!, ctx, { query: "", current: null })).toEqual({ total: 0, search: false, items: [] });
  });

  it("from six tabs: the search, split tabs keep their panes' buttons; a query narrows and the rows stop moving", () => {
    const five = tabList(host("h", "h", conn(), many(5)), ctx, { query: "", current: null });
    expect(five.search).toBe(false);
    const split = many(6);
    split[2] = tab(2, "project3", [pane(50), pane(51)]);
    const six = tabList(host("h", "h", conn(), split), ctx, { query: "", current: null });
    expect(six.search).toBe(true);
    expect(six.items.map((i) => i.panes.map((p) => p.id))).toEqual([[], [], [50, 51], [], [], []]);
    expect(six.items[2]!.band).toEqual({ id: "h:tab", index: 2, count: 6 });
    const q = tabList(host("h", "h", conn(), split), ctx, { query: "project3", current: null });
    expect(q.items.map((i) => [i.row.title, i.band])).toEqual([["project3", null]]);
  });

  it("100 tabs: 100 rows with unique keys; a search finds one; one that matches nothing leaves none", () => {
    const h = host("mbp", "MacBook Pro", conn(), many(100));
    const all = tabList(h, ctx, { query: "", current: { host: "mbp", pane: 1036 } });
    expect(all.items).toHaveLength(100);
    expect(new Set(all.items.map((i) => i.key)).size).toBe(100);
    expect(all.items.filter((i) => i.current).map((i) => i.row.title)).toEqual(["project37"]);
    expect(tabList(h, ctx, { query: "project37", current: null }).items.map((i) => i.row.title)).toEqual(["project37"]);
    expect(tabList(h, ctx, { query: "zzz-nothing", current: null }).items).toEqual([]);
    const r = now.tabRow(h, h.windows[0]!.tabs[0]!, ctx);
    expect(matchesSearch(r, "   ")).toBe(true);
  });

  it("a pinned tab moves among the pinned ones only", () => {
    const tabs = [tab(0, "a", [pane(1)], { pinned: true } as Partial<Tab>), tab(1, "b", [pane(2)]), tab(2, "c", [pane(3)])];
    const m = tabList(host("h", "h", conn(), tabs), ctx, { query: "", current: null });
    expect(m.items.map((i) => i.band)).toEqual([
      { id: "h:pinned", index: 0, count: 1 },
      { id: "h:tab", index: 0, count: 2 },
      { id: "h:tab", index: 1, count: 2 },
    ]);
  });

  it("two tabs of one name say their folders; any other row does not", () => {
    const tabs = [tab(0, "web", [pane(1)]), tab(1, "web", [pane(2)]), tab(2, "api", [pane(3)])];
    expect(tabList(host("h", "h", conn(), tabs), ctx, { query: "", current: null }).items.map((x) => x.twin)).toEqual([true, true, false]);
  });
});

// --- the Tabs sheet, run as the app's module ---------------------------------------------------

/** A pan gesture as ReorderRow builds it, its handlers kept so a test can drag. */
interface FakePan {
  enabled: boolean;
  longPress: number | null;
  start: () => void;
  update: (e: { translationX: number; translationY: number }) => void;
  end: (e: { translationX: number; translationY: number }) => void;
}

const sheet = (o: { hosts?: HostView[]; params?: object; query?: string; movable?: boolean; moveResult?: object; operate?: boolean; close?: boolean; swiped?: string; opened?: string[] } = {}) => {
  const router = { push: vi.fn(), back: vi.fn(), replace: vi.fn(), dismiss: vi.fn(), canGoBack: () => true };
  const retry = vi.fn();
  const focusEffects: (() => unknown)[] = [];
  const dismissKeyboard = vi.fn();
  const closeShell = vi.fn();
  const setSwiped = vi.fn();
  const setHeld = vi.fn();
  const moveShell = vi.fn(async (_h: string, _p: number, _k: string, _to: number) => o.moveResult ?? { ok: true });
  const announce = vi.fn();
  /** Each value the rows' drag offsets were set to. */
  const offsets: number[] = [];
  const refreshTabs = vi.fn(async (_keys: string[]) => {});
  const hosts = o.hosts ?? board();
  // react-native-gesture-handler 3's hook: the pan's config, as the row hands it over
  const usePanGesture = (c: { enabled: boolean; activateAfterLongPress?: number; onActivate: FakePan["start"]; onUpdate: FakePan["update"]; onDeactivate: FakePan["end"] }) => ({
    pan: { enabled: c.enabled, longPress: c.activateAfterLongPress ?? null, start: c.onActivate, update: c.onUpdate, end: c.onDeactivate } as FakePan,
  });
  const rn = { ...(uiDeps("ios")["react-native"] as object), Keyboard: { addListener: () => ({ remove() {} }) }, AccessibilityInfo: { announceForAccessibility: announce } };
  const reactStub = { ...react, memo: (c: unknown) => c, useEffect: (fn: () => void) => void fn(), createContext: () => ({ Provider: "Provider" }) };
  const reorderRow = load(
    "ui/ReorderRow.tsx",
    uiDeps("ios", {
      react: reactStub,
      "react-native": { ...rn, Animated: { Value: class { setValue(v: number) { offsets.push(v); } }, View: "AnimatedView" } },
      "react-native-gesture-handler": { usePanGesture, GestureDetector: "GestureDetector" },
      "@/haptics": { dragLift: () => {} },
      "@/reorder": reorder,
    }),
  );
  const swipeRow = load(
    "ui/SwipeRow.tsx",
    uiDeps("ios", {
      "react-native": { ...rn, StyleSheet: { absoluteFill: {} } },
      "react-native-gesture-handler": { usePanGesture, GestureDetector: "GestureDetector" },
      "@/swipe": swipe,
    }),
  );
  const deps = uiDeps("ios", {
    // effects run once, at once: the rows read their actions through a ref an effect fills
    react: reactStub,
    "react-native": rn,
    "@shopify/flash-list": { FlashList: "FlashList" },
    "expo-router": { useRouter: () => router, useLocalSearchParams: () => o.params ?? { key: "mbp", pane: "3" }, useFocusEffect: (f: () => unknown) => void focusEffects.push(f) },
    "@/ui/useActionScope": { useActionScope: () => ({ capture: () => () => true, leave: () => true }) },
    "@/allTabs": allTabsModel,
    "@/chips": chips,
    "@/fleet": { canOperate: () => o.operate ?? true, canClose: () => (o.operate ?? true) && (o.close ?? true), canMove: () => o.movable ?? true },
    "@/ui/ConfirmSheet": { useConfirm: () => ({ ask: vi.fn(), sheet: null }) },
    "@/ui/TabMenu": { TabMenu: "TabMenu" },
    "@/ui/UndoClose": { UndoClose: "UndoClose" },
    "@/now": now,
    "@/reorder": reorder,
    "@/onSwiped": { SWIPED: setSwiped, HELD: setHeld },
    "@/ui/ReorderRow": reorderRow,
    "@/runtime": {
      fleet: { retry, waitingSince: () => null, retryInit: vi.fn(), moveShell, refreshTabs },
      useApp: () => ({ hosts, ready: true, loadError: null, asked: [], lastView: null, settings: {} }),
      useLock: () => ({ locked: false, covered: false }),
    },
    "@/ui/ProgramMark": { ProgramMark: "ProgramMark" },
    "@/ui/Screen": { IconButton: "IconButton" },
    "@/ui/SwipeRow": swipeRow,
    "@/ui/Button": { Button: "Button" },
    "@/ui/connStatus": connStatus,
    "@/ui/RefusedPill": { RefusedPill: "RefusedPill" },
    "@/ui/Field": { Field: "Field" },
    "../../modules/rift-keys": { dismissKeyboard },
    "@/ui/format": format,
    "@/ui/Home": { Home: "Home", Lines: "Lines" },
    "@/ui/newTab": { canNewTab: () => true, canNewPane: () => o.operate ?? true },
    "@/ui/Notice": { ErrorText: "ErrorText" },
    "@/ui/Icon": { Icon: "Icon" },
    "@/ui/sheet": { useSheetHeight: () => 744 },
    "@/ui/SheetHeader": { SheetHeader: "SheetHeader" },
    "@/ui/StatusMark": { StatusMark: "StatusMark" },
    "@/ui/theme": uiDeps("ios")["./theme"],
    "@/ui/useClose": { useClose: () => closeShell },
    "@/ui/useNow": { useNow: () => NOW },
  });
  deps["@/ui/useTabRefresh"] = load("ui/useTabRefresh.tsx", deps);
  const edit = (s: string) =>
    s
      .replace('const [query, setQuery] = useState("");', `const [query, setQuery] = useState(${JSON.stringify(o.query ?? "")});`)
      .replace('import { useActionScope }', 'import { HELD, SWIPED } from "@/onSwiped";\nimport { useActionScope }')
      .replace("const [swiped, setSwiped] = useState<string | null>(null);", `const [swiped, setSwiped] = [${JSON.stringify(o.swiped ?? null)} as string | null, SWIPED];`)
      .replace("const [held, setHeld] = useState<TabListItem | null>(null);", "const [held, setHeld] = [null as TabListItem | null, HELD];")
      .replace("useState<ReadonlySet<string>>(() => new Set())", `useState<ReadonlySet<string>>(() => new Set(${JSON.stringify(o.opened ?? [])}))`);
  const { AllTabs } = load("ui/AllTabs.tsx", deps, edit) as { AllTabs: (p: object) => unknown };
  const tree = render({ type: AllTabs, props: { mode: "sheet", children: [] } });
  const list = findAll(tree, (n) => n.type === "FlashList")[0]!;
  const props = list.props as unknown as { data: TabListItem[]; renderItem: (a: { item: TabListItem }) => unknown };
  const items = props.data.map((item) => render(props.renderItem({ item })));
  return { tree, items, props, router, retry, moveShell, closeShell, setSwiped, setHeld, announce, focusEffects, dismissKeyboard, refreshTabs, offsets };
};

/** The drag of the row labelled `label…`: the pan of the GestureDetector around it. */
const panOf = (tree: unknown, label: string): FakePan =>
  (findAll(tree, (n) => n.type === "GestureDetector" && findAll(n, (m) => String(m.props.accessibilityLabel ?? "").startsWith(label)).length > 0).at(-1)!.props.gesture as { pan: FakePan }).pan;
const tabRows = (items: unknown) => findAll(items, (n) => n.type === "Pressable" && n.props.accessibilityRole === "button" && !/^(Pane|Close) |^\d+ more panes/.test(String(n.props.accessibilityLabel)));
/** The line a tab's row sits on (its pane buttons beside it): the innermost View holding the row. */
const lineOf = (items: unknown, row: Node) => findAll(items, (n) => n.type === "View" && findAll(n, (m) => m === row).length > 0).at(-1)!;
const chipsOf = (items: unknown) => findAll(items, (n) => n.type === "Pressable" && /^Pane \d/.test(String(n.props.accessibilityLabel ?? "")));

describe("Tabs sheet at 4 tabs", () => {
  const s = sheet({ params: { key: "mbp", pane: "4" } });
  const rows = tabRows(s.items);
  const name = (r: Node) => String(r.props.accessibilityLabel).split(",")[0];

  it("headed Tabs alone, with + and ✕; no computer, no count; no search under six tabs", () => {
    const header = findAll(s.tree, (n) => n.type === "SheetHeader")[0]!;
    expect([header.props.title, header.props.subtitle]).toEqual(["Tabs", undefined]);
    expect(findAll(s.tree, (n) => n.type === "Field")).toHaveLength(0);
    expect(textOf(s.tree)).not.toContain("MacBook Pro");
  });

  it("each row: its program's muted mark (a split's for a split tab), its name, a mark only where there is something to say", () => {
    expect(rows.map(name)).toEqual(["dev server", "api", "project1", "project2"]);
    for (const r of rows) expect(flat(r.props.style)).toMatchObject({ minHeight: 52, paddingLeft: 20 });
    expect(rows.map((r) => findAll(r, (n) => n.type === "ProgramMark").length)).toEqual([1, 1, 0, 1]);
    expect(findAll(rows[2]!, (n) => n.type === "Icon").map((n) => n.props.name)).toEqual(["newPane"]);
    // no tile: the mark alone, muted; the current tab's bright
    expect(findAll(rows[1]!, (n) => n.type === "ProgramMark")[0]!.props.color).toBe(stubColors.textMuted);
    expect(findAll(rows[2]!, (n) => n.type === "Icon")[0]!.props.color).toBe(stubColors.textBright);
    expect(textOf(rows[1])).toBe("api");
    expect(findAll(rows[1]!, (n) => n.type === "Text")[0]!.props.ellipsizeMode).toBe("middle");
    // a split tab's state is on its panes' buttons, not its row
    expect(rows.map((r) => findAll(r, (n) => n.type === "StatusMark").map((n) => n.props.kind))).toEqual([[], ["failed"], [], ["needs"]]);
    expect(chipsOf(s.items).map((c) => findAll(c, (n) => n.type === "StatusMark").map((n) => n.props.kind))).toEqual([["working"], ["working"]]);
    // what is not drawn is still said: the folder and the state in words
    expect(String(rows[1]!.props.accessibilityLabel)).toContain("~/code/api");
    expect(String(rows[3]!.props.accessibilityLabel)).toMatch(/needs you/i);
  });

  it("the current tab on a control's fill, and said", () => {
    const cur = rows.filter((r) => (r.props.accessibilityState as { selected: boolean }).selected);
    expect(cur.map(name)).toEqual(["project1"]);
    expect(String(cur[0]!.props.accessibilityLabel)).toContain("current tab");
    expect(rows.map((r) => flat(lineOf(s.items, r).props.style).backgroundColor)).toEqual([stubColors.sheet, stubColors.sheet, stubColors.surface, stubColors.sheet]);
  });

  it("a split tab's panes are buttons on its line with their program's mark; a tap opens the pane in the pane's place", () => {
    const panes = chipsOf(s.items);
    expect(panes.map((n) => n.props.accessibilityLabel)).toEqual(["Pane 1: claude, working", "Pane 2: cargo, working, on screen"]);
    expect(panes.map((n) => findAll(n, (m) => m.type === "ProgramMark")[0]!.props.program)).toEqual(["claude", "cargo"]);
    // the pane on screen bright, the other muted; no words on a button
    expect(panes.map((n) => findAll(n, (m) => m.type === "ProgramMark")[0]!.props.color)).toEqual([stubColors.textMuted, stubColors.textBright]);
    expect(panes.map(textOf)).toEqual(["", ""]);
    (panes[0]!.props.onPress as () => void)();
    expect(s.router.dismiss).toHaveBeenCalledTimes(1);
    expect(s.router.replace).toHaveBeenCalledWith({ pathname: "/host/[key]/pane/[id]", params: { key: "mbp", id: "3" } });
  });

  it("a tap on the current tab only closes the sheet; another tab replaces the pane", () => {
    const t = sheet({ params: { key: "mbp", pane: "4" } });
    (tabRows(t.items)[2]!.props.onPress as () => void)();
    expect(t.router.dismiss).toHaveBeenCalledTimes(1);
    expect(t.router.replace).not.toHaveBeenCalled();
    (tabRows(t.items)[1]!.props.onPress as () => void)();
    expect(t.router.replace).toHaveBeenCalledWith({ pathname: "/host/[key]/pane/[id]", params: { key: "mbp", id: "2" } });
  });

  it("+ in the header opens the New tab sheet; none for a view-only device", () => {
    const add = (t: ReturnType<typeof sheet>) => (findAll(t.tree, (n) => n.type === "SheetHeader")[0]!.props.accessory as Node).props;
    expect(add(s)).toMatchObject({ icon: "add", label: "New Tab", disabled: false });
    (add(s).onPress as () => void)();
    // it starts in the pane's folder, beside it
    expect(s.router.push).toHaveBeenCalledWith({ pathname: "/new", params: { key: "mbp", pane: "4", from: "sheet" } });
    expect(add(sheet({ operate: false })).disabled).toBe(true);
  });
});

describe("Tabs sheet: a swipe left closes a tab or a pane", () => {
  const CLOSES = ["Close dev server", "Close api", "Close project1", "Close project2"];
  const closeButtons = (t: ReturnType<typeof sheet>) => findAll(t.items, (n) => n.type === "Pressable" && String(n.props.accessibilityLabel ?? "").startsWith("Close "));
  /** The slide of the row labelled `label…`: the pan with no hold before it. */
  const slideOf = (t: ReturnType<typeof sheet>, label: string) =>
    findAll(t.items, (n) => n.type === "GestureDetector" && findAll(n, (m) => String(m.props.accessibilityLabel ?? "").startsWith(label)).length > 0)
      .map((n) => (n.props.gesture as { pan: FakePan }).pan)
      .filter((p) => p.longPress === null)
      .at(-1)!;

  it("no × on any row: every Close lies under its row, dead and hidden from a screen reader until the row is open", () => {
    const t = sheet();
    expect(closeButtons(t).map((n) => n.props.accessibilityLabel)).toEqual(CLOSES);
    for (const b of closeButtons(t)) expect(b.props).toMatchObject({ disabled: true, accessibilityElementsHidden: true });
  });

  it("past half of the 96 pt the row stays open, short of it not; only that row's Close acts", () => {
    const t = sheet();
    const pan = slideOf(t, "api,");
    const swipeTo = (x: number) => {
      pan.start();
      pan.update({ translationX: x, translationY: 0 });
      pan.end({ translationX: x, translationY: 0 });
    };
    swipeTo(-40);
    expect(t.setSwiped).not.toHaveBeenCalled();
    swipeTo(-60);
    expect(t.setSwiped).toHaveBeenCalledTimes(1);
    const at = (t.setSwiped.mock.calls[0]![0] as (v: string | null) => string | null)(null)!;
    const open = sheet({ swiped: at });
    expect(closeButtons(open).filter((b) => !b.props.disabled).map((b) => b.props.accessibilityLabel)).toEqual(["Close api"]);
    (closeButtons(open)[1]!.props.onPress as () => void)();
    expect(open.closeShell).toHaveBeenCalledExactlyOnceWith(2, "tab");
  });

  it("a screen reader closes without the swipe: Close is an action of each tab and pane", () => {
    const t = sheet();
    const row = (label: string) => findAll(t.items, (n) => String(n.props.accessibilityLabel ?? "").startsWith(label))[0]!;
    const close = (label: string) => {
      const a = (row(label).props.accessibilityActions as { name: string; label: string }[]).find((x) => x.label.startsWith("Close "))!;
      (row(label).props.onAccessibilityAction as (e: object) => void)({ nativeEvent: { actionName: a.name } });
      return a.label;
    };
    expect(close("api,")).toBe("Close api");
    expect(t.closeShell).toHaveBeenLastCalledWith(2, "tab");
    expect(close("Pane 2")).toBe("Close project1 pane 2");
    expect(t.closeShell).toHaveBeenLastCalledWith(4, "pane");
  });

  it("a hold on a pane's button closes that pane (as a Home row's hold closes its tab); none on a view-only device", () => {
    const t = sheet();
    (chipsOf(t.items)[0]!.props.onLongPress as () => void)();
    expect(t.closeShell).toHaveBeenLastCalledWith(3, "pane");
    expect(chipsOf(sheet({ operate: false }).items).map((c) => c.props.onLongPress)).toEqual([undefined, undefined]);
  });

  it("a view-only device closes nothing: no slide, no action", () => {
    const t = sheet({ operate: false });
    expect(slideOf(t, "api,").enabled).toBe(false);
    for (const n of findAll(t.items, (x) => Array.isArray(x.props.accessibilityActions)))
      expect((n.props.accessibilityActions as { label: string }[]).filter((a) => a.label.startsWith("Close"))).toEqual([]);
  });
});

describe("Tabs sheet at 40 and 100 tabs", () => {
  const forty = () => [host("mbp", "MacBook Pro", conn(), [...many(39), tab(39, "project40", [pane(2000), pane(2001)])])];

  it("the search; no count, nothing at the foot", () => {
    const s = sheet({ hosts: forty() });
    expect(findAll(s.tree, (n) => n.type === "SheetHeader")[0]!.props.title).toBe("Tabs");
    expect(findAll(s.tree, (n) => n.type === "Field")[0]!.props.label).toBe("Search Tabs");
    expect(textOf(s.tree)).not.toMatch(/Showing|Scroll|40/);
    expect(s.items).toHaveLength(40);
  });

  it("a split tab keeps its panes' buttons on its line at 40 tabs; no \"2 panes\" words", () => {
    const s = sheet({ hosts: forty() });
    expect(chipsOf(s.items)).toHaveLength(2);
    expect(findAll(s.items, (n) => n.type === "Text" && textOf(n) === "2 panes")).toHaveLength(0);
  });

  it("100 tabs: one row each; a search filters them", () => {
    const hosts = [host("mbp", "MacBook Pro", conn(), many(100))];
    expect(sheet({ hosts }).items).toHaveLength(100);
    const s = sheet({ hosts, query: "project7" });
    expect(tabRows(s.items).map((r) => String(r.props.accessibilityLabel).split(",")[0])).toEqual(["project7", "project70", "project71", "project72", "project73", "project74", "project75", "project76", "project77", "project78", "project79"]);
    const none = sheet({ hosts, query: "zzz" });
    expect(none.items).toHaveLength(0);
    expect(findAll(none.tree, (n) => n.type === "Text").map(textOf)).toEqual(expect.arrayContaining(["No tab matches", "Nothing named “zzz”."]));
  });

  it("an unreachable computer: why, and Try again", () => {
    const s = sheet({ params: { key: "mini" } });
    expect(findAll(s.tree, (n) => n.type === "Text").map(textOf)).toContain("Can’t reach Mac mini");
    const again = findAll(s.tree, (n) => n.type === "Button" && n.props.label === "Try Again")[0]!;
    (again.props.onPress as () => void)();
    expect(s.retry).toHaveBeenCalledWith("mini");
    expect((findAll(s.tree, (n) => n.type === "SheetHeader")[0]!.props.accessory as Node).props.disabled).toBe(true);
  });
});

describe("Tabs sheet: tabs and a split tab's panes reorder (hold and drag, Move up / Move down)", () => {
  // web, api (split: panes 2 and 3), docs and ask, in the computer's order
  const fleetOf = () => [
    host("mbp", "MacBook Pro", conn(), [
      tab(0, "web", [pane(1, { last_command: "ls" })]),
      tab(1, "api", [pane(2, { last_command: "ls" }), pane(3, { last_command: "ls" })]),
      tab(2, "docs", [pane(4, { last_command: "ls" })]),
      tab(3, "ask", [pane(5, { job: "claude", last_command: "claude", waiting: ask("Edit?") })]),
    ]),
  ];
  const actions = (t: ReturnType<typeof sheet>, label: string) =>
    ((findAll(t.items, (n) => String(n.props.accessibilityLabel ?? "").startsWith(label))[0]!.props.accessibilityActions ?? []) as { label: string }[]).map((a) => a.label).filter((l) => !l.startsWith("Close") && l !== "Show menu");
  const act = (t: ReturnType<typeof sheet>, label: string, name: "moveUp" | "moveDown" | "left" | "right") =>
    (findAll(t.items, (n) => String(n.props.accessibilityLabel ?? "").startsWith(label))[0]!.props.onAccessibilityAction as (e: object) => void)({ nativeEvent: { actionName: name } });

  it("a tab moves among its computer's tabs: Move up / Move down where there is room", () => {
    const t = sheet({ hosts: fleetOf() });
    expect(actions(t, "web,")).toEqual(["Move down"]);
    expect(actions(t, "api,")).toEqual(["Move up", "Move down"]);
    expect(actions(t, "ask,")).toEqual(["Move up"]);
  });

  // the HigHoldNew board: a hold let go in place shows the tab and its actions, as on Tabs
  it("a hold let go where it was opens the menu and moves nothing; a screen reader has it as an action", () => {
    const t = sheet({ hosts: fleetOf() });
    const row = findAll(t.items, (n) => String(n.props.accessibilityLabel ?? "").startsWith("docs,"))[0]!;
    expect((row.props.accessibilityActions as { name: string; label: string }[]).filter((a) => a.name === "more")).toEqual([{ name: "more", label: "Show menu" }]);
    const pan = panOf(t.items, "docs,");
    pan.start();
    pan.update({ translationX: 2, translationY: -5 });
    pan.end({ translationX: 2, translationY: -5 });
    expect(t.moveShell).not.toHaveBeenCalled();
    expect(t.setHeld).toHaveBeenCalledOnce();
    // past the slop but not past a neighbour: a drag put back, no menu
    pan.start();
    pan.end({ translationX: 0, translationY: -20 });
    expect(t.setHeld).toHaveBeenCalledOnce();
  });

  it("Move down takes the computer's place of the next tab, and says where it went", async () => {
    const t = sheet({ hosts: fleetOf() });
    act(t, "web,", "moveDown");
    expect(t.moveShell).toHaveBeenCalledWith("mbp", 1, "tab", 1);
    await Promise.resolve();
    await Promise.resolve();
    expect(t.announce).toHaveBeenCalledWith("Moved web to position 2 of 4");
  });

  it("hold and drag: the tab lifts after a long press and lands where it is dropped, a split tab one line high", () => {
    const t = sheet({ hosts: fleetOf() });
    const pan = panOf(t.items, "docs,");
    expect([pan.enabled, pan.longPress]).toEqual([true, 400]);
    pan.start();
    // up 60 pt: past api (one 52 pt line, its panes on it: half is 26), not past half of web (78)
    pan.end({ translationX: 0, translationY: -60 });
    expect(t.moveShell).toHaveBeenCalledExactlyOnceWith("mbp", 4, "tab", 1);
  });

  it("the drop leaves the row's offset alone (it would jump back for a frame); the next lift starts from 0", () => {
    const t = sheet({ hosts: fleetOf() });
    const pan = panOf(t.items, "docs,");
    pan.start();
    pan.update({ translationX: 0, translationY: -60 });
    pan.end({ translationX: 0, translationY: -60 });
    expect(t.offsets).toEqual([0, -60]);
    pan.start();
    expect(t.offsets).toEqual([0, -60, 0]);
  });

  it("the lifted row's view is never flattened: its shadow would remount it under the finger, and iOS ended the drag", () => {
    expect(readFileSync(new URL("../src/ui/AllTabs.tsx", import.meta.url), "utf8")).toContain("<View collapsable={false} style={[styles.item, lifted && styles.lifted]}");
  });

  it("a split tab's panes move among its panes: Move left / Move right on their buttons", () => {
    const t = sheet({ hosts: fleetOf() });
    expect(actions(t, "Pane 1")).toEqual(["Move right"]);
    expect(actions(t, "Pane 2")).toEqual(["Move left"]);
    act(t, "Pane 1", "right");
    expect(t.moveShell).toHaveBeenCalledWith("mbp", 2, "pane", 1);
  });

  it("tabs do not move on a narrowed list (a search shows a part of the order), nor on a computer that cannot move them", () => {
    const searched = sheet({ hosts: [host("mbp", "MacBook Pro", conn(), many(8))], query: "project" });
    expect(tabRows(searched.items)).toHaveLength(8);
    for (const label of ["project1,", "project2,"]) expect(actions(searched, label), label).toEqual([]);
    expect(panOf(searched.items, "project2,").enabled).toBe(false);
    const fixed = sheet({ hosts: fleetOf(), movable: false });
    for (const label of ["web,", "api,", "docs,", "ask,", "Pane 1"]) expect(actions(fixed, label), label).toEqual([]);
  });
});

describe("Tabs sheet: pull to refresh", () => {
  it("at 0, 1, 20 and 100 tabs and on an unreachable computer: the pull asks the computer shown", () => {
    const at = (n: number) => sheet({ hosts: [host("mbp", "MacBook Pro", conn(), many(n))] });
    for (const [t, key] of [[at(0), "mbp"], [at(1), "mbp"], [at(20), "mbp"], [at(100), "mbp"], [sheet({ params: { key: "mini" } }), "mini"]] as const) {
      const control = ((t.props as unknown as { refreshControl: Node }).refreshControl).props;
      expect(control).toMatchObject({ refreshing: false, enabled: true, tintColor: stubColors.accent });
      (control.onRefresh as () => void)();
      expect(t.refreshTabs.mock.calls).toEqual([[[key]]]);
      const actions = findAll(t.tree, (n) => n.type === "SheetHeader")[0]!.props.titleActions as { accessibilityActions: object[] };
      expect(actions.accessibilityActions).toEqual([{ name: "refresh", label: "Refresh tabs" }]);
    }
  });

  it("the words of the empty list let the finger through to the list; Try again still takes a tap", () => {
    const t = sheet({ params: { key: "mini" } });
    // the third is the Undo toast's place, over the foot
    const over = findAll(t.tree, (n) => n.type === "View" && n.props.pointerEvents === "box-none" && findAll(n, (m) => m.type === "UndoClose").length === 0);
    // the overlay and its box
    expect(over).toHaveLength(2);
    const words = findAll(over[1], (n) => n.props.pointerEvents === "none");
    expect(words).toHaveLength(1);
    expect(textOf(words[0])).toContain("Can’t reach Mac mini");
    expect(findAll(words[0], (n) => n.type === "Button")).toHaveLength(0);
    expect(findAll(over[1], (n) => n.type === "Button")).toHaveLength(1);
  });
});

describe("leaving the Tabs sheet ends the search", () => {
  it("on leaving: the query is cleared and the keyboard put away (no keyboard on the way back)", () => {
    for (const t of [sheet()]) {
      expect(t.focusEffects).toHaveLength(1);
      const cleanup = t.focusEffects[0]!() as () => void;
      expect(t.dismissKeyboard).not.toHaveBeenCalled();
      cleanup();
      expect(t.dismissKeyboard).toHaveBeenCalledTimes(1);
    }
    for (const f of ["AllTabs"]) {
      const src = readFileSync(new URL(`../src/ui/${f}.tsx`, import.meta.url), "utf8");
      expect(src, f).toMatch(/\(\) => \(\) => \{\s*setQuery\(""\);\s*dismissKeyboard\(\);/);
    }
  });
});

describe("a pane named for its place is said once", () => {
  it("Pane 1, Pane 2 (not Pane 2: pane 2); a program's name still follows", () => {
    const t = sheet({ hosts: [host("h", "h", conn(), [tab(0, "x", [pane(1), pane(2)])])], params: { key: "h", pane: "1" } });
    const labels = findAll(t.items, (n) => String(n.props.accessibilityLabel ?? "").startsWith("Pane ")).map((n) => n.props.accessibilityLabel);
    expect(labels.length).toBe(2);
    for (const l of labels) expect(l).toMatch(/^Pane [12](, on screen)?$/);
  });
});

describe("a split tab of more than four panes: three buttons, then +N", () => {
  const seven = () => [
    host("mbp", "MacBook Pro", conn(), [
      tab(0, "web", [pane(1)]),
      tab(1, "monorepo", [pane(10), pane(11), pane(12), pane(13), pane(14, { last_command: "make", last_exit: 2 }), pane(15), pane(16)]),
    ]),
  ];
  const monorepo = () => now.tabKey("mbp", seven()[0]!.windows[0]!.tabs[1]!);
  const moreOf = (items: unknown) => findAll(items, (n) => n.type === "Pressable" && /^\d+ more panes/.test(String(n.props.accessibilityLabel ?? "")));

  it("the model: up to four all shown; five or more: the first three and +N carrying the most urgent state it hides", () => {
    const lines = (n: number) => paneLines(tab(0, "x", Array.from({ length: n }, (_, i) => pane(100 + i))));
    expect(paneChips(lines(4))).toEqual({ shown: lines(4), more: null });
    const five = paneChips(lines(5));
    expect([five.shown.map((p) => p.number), five.more]).toEqual([[1, 2, 3], { count: 2, kind: "idle" }]);
    const mixed = paneLines(tab(0, "x", [pane(1), pane(2), pane(3), pane(4, { job: "npm" }), pane(5, { last_command: "make", last_exit: 1 }), pane(6, { job: "claude", waiting: ask("Go?") })]));
    expect(mixed.slice(3).map((p) => p.kind)).toEqual(["working", "failed", "needs"]);
    expect(paneChips(mixed).more).toEqual({ count: 3, kind: "needs" });
    expect(paneChips(mixed.slice(0, 5)).more).toEqual({ count: 2, kind: "failed" });
  });

  it("the sheet: three pane buttons and +4 (its failed mark, said); a tap on it unfolds the tab", () => {
    const t = sheet({ hosts: seven(), params: { key: "mbp", pane: "10" } });
    expect(chipsOf(t.items).map((c) => String(c.props.accessibilityLabel).split(",")[0])).toEqual(["Pane 1", "Pane 2", "Pane 3"]);
    const more = moreOf(t.items);
    expect(more.map((m) => m.props.accessibilityLabel)).toEqual(["4 more panes, failed"]);
    expect(textOf(more[0])).toBe("+4");
    expect(findAll(more[0], (n) => n.type === "StatusMark").map((n) => n.props.kind)).toEqual(["failed"]);
  });

  it("the pane on screen hidden in +N: +N says it and wears the on-screen fill; shown, +N does not", () => {
    const more = (pane: string) => moreOf(sheet({ hosts: seven(), params: { key: "mbp", pane } }).items)[0]!;
    expect(more("15").props.accessibilityLabel).toBe("4 more panes, failed, one on screen");
    expect(flat(more("15").props.style).backgroundColor).toBe(stubColors.hairline);
    expect(flat(more("10").props.style).backgroundColor).not.toBe(stubColors.hairline);
    expect(more("10").props.accessibilityLabel).toBe("4 more panes, failed");
  });

  it("unfolded: all seven, each with its number, and Fold panes in place of +N", () => {
    const t = sheet({ hosts: seven(), params: { key: "mbp", pane: "10" }, opened: [monorepo()] });
    const chips = chipsOf(t.items);
    expect(chips.map(textOf)).toEqual(["1", "2", "3", "4", "5", "6", "7"]);
    expect(findAll(chips[4], (n) => n.type === "StatusMark").map((n) => n.props.kind)).toEqual(["failed"]);
    expect(moreOf(t.items)).toHaveLength(0);
    expect(findAll(t.items, (n) => n.type === "IconButton" && n.props.label === "Fold panes")).toHaveLength(1);
  });
});
