import { describe, expect, it, vi } from "vitest";
import * as allTabsModel from "../src/allTabs";
import { allTabs, groupOrder, matchesSearch, sheetSubtitle, stateLine, type SheetItem } from "../src/allTabs";
import type { HostView } from "../src/fleet";
import * as now from "../src/now";
import * as reorder from "../src/reorder";
import * as sheetCopy from "../src/ui/sheetCopy";
import type { RowContext } from "../src/now";
import type { ConnState } from "../src/protocol/client";
import type { Pane, Tab, Waiting } from "../src/protocol/types";
import * as connStatus from "../src/ui/connStatus";
import * as format from "../src/ui/format";
import * as hostDot from "../src/ui/hostDot";
import { paneLink } from "../src/live";
import { redirectSystemPath } from "../src/app/+native-intent";
import { stubColors } from "./helpers/themeStub";
import { findAll, flat, load, react, render, textOf, uiDeps, type Node } from "./helpers/render";

// The All tabs sheet (the UxTabs board): every tab of every computer in one list, grouped by
// computer, what waits for you first; the old Portals, Tabs, Panes and host routes land in it.

const NOW = Date.UTC(2026, 11, 7, 12);

const conn = (over: Partial<ConnState> = {}): ConnState =>
  ({
    status: "open",
    path: { kind: "lan", address: "192.168.1.15:7878" },
    paths: [],
    attempt: 0,
    error: null,
    failure: null,
    retryAt: null,
    retryInMs: null,
    since: null,
    closing: null,
    ...over,
  }) as ConnState;

const pane = (id: number, extra: Partial<Pane> = {}): Pane => ({ id, active: true, cwd: null, job: null, last_command: null, last_exit: null, ...extra }) as Pane;
const tab = (index: number, title: string, panes: Pane[]): Tab => ({ index, title, active: index === 0, panes }) as Tab;
const ask = (prompt: string): Waiting => ({ kind: "choice", prompt, choices: ["Yes", "No"], selected: 0, numbered: false, context: [] }) as Waiting;

const host = (key: string, name: string, c: ConnState, tabs: Tab[] = [], extra: object = {}): HostView =>
  ({
    record: { key, name, addresses: [], permission: "operate", pairedAt: "2026-11-03T09:00:00Z", seenAt: NOW - 2 * 3_600_000 },
    conn: c,
    gateway: null,
    welcome: null,
    windows: c.status === "open" ? [{ pid: 1, background: false, tabs }] : [],
    topology: c.status === "open",
    notice: null,
    lastSeen: null,
    ...extra,
  }) as unknown as HostView;

const ctx: RowContext = { now: NOW, multi: true, waitingSince: () => null, asked: [] };
const UNREACHABLE = conn({ status: "failed", failure: "gave_up", attempt: 5, path: null });

// the board's MacBook Pro: project2 asks, project1 works (claude + cargo watch), api failed, dev server idles
const board = () => [
  host("mini", "Mac mini", UNREACHABLE),
  host("mbp", "MacBook Pro", conn(), [
    tab(0, "dev server", [pane(1, { last_command: "pnpm dev", cwd: "/Users/me/code/web" })]),
    tab(1, "api", [pane(2, { last_command: "pnpm test --run", last_exit: 1 })]),
    tab(2, "project1", [pane(3, { job: "claude", last_command: "claude", running: { started: (NOW - 18_000) / 1000, line: "Running tests…", title: "" } as never }), pane(4, { job: "cargo", last_command: "cargo watch" })]),
    tab(3, "project2", [pane(5, { job: "claude", last_command: "claude", waiting: ask("Create file docs/json.md?\nmore") })]),
  ]),
];

const kinds = (items: SheetItem[]) => items.flatMap((i) => (i.type === "group" ? [`# ${i.host.record.name}`] : [i.row.title, ...i.panes.map((p) => `  ${p.name}`)]));

describe("All tabs: grouped by computer, what waits for you first", () => {
  it("2 computers, one unreachable: the reachable first, its tabs blocked-first, panes inline; the other its header alone", () => {
    const m = allTabs(board(), ctx, { filter: "all", query: "", current: null });
    expect(kinds(m.items)).toEqual(["# MacBook Pro", "project2", "project1", "  claude", "  cargo", "api", "dev server", "# Mac mini"]);
    expect(m.counts).toEqual({ all: 4, needs: 1, working: 1, failed: 1, idle: 1 });
    expect(sheetSubtitle(m.computers, m.tabs)).toBe("2 computers · 4 tabs");
    const groups = m.items.filter((i) => i.type === "group");
    expect(groups.map((g) => g.type === "group" && [g.reachable, g.tabs])).toEqual([[true, 4], [false, 0]]);
  });

  it("keeps the computer's tab order within one state", () => {
    const rows = [{ id: "a", kind: "idle" }, { id: "b", kind: "needs" }, { id: "c", kind: "idle" }, { id: "d", kind: "needs" }, { id: "e", kind: "failed" }, { id: "f", kind: "working" }] as const;
    expect(groupOrder(rows).map((r) => r.id)).toEqual(["b", "d", "f", "e", "a", "c"]);
  });

  it("draws each computer's card with rounded ends: the first tab and the last (a split tab carries its pane lines)", () => {
    const m = allTabs(board(), ctx, { filter: "all", query: "", current: null });
    const card = m.items.filter((i) => i.type !== "group") as Exclude<SheetItem, { type: "group" }>[];
    expect(card.map((i) => [i.first, i.last])).toEqual([[true, false], [false, false], [false, false], [false, true]]);
    const split = allTabs([host("h", "h", conn(), [tab(0, "x", [pane(1), pane(2)])])], ctx, { filter: "all", query: "", current: null });
    expect(split.items.slice(1).map((i) => i.type !== "group" && [i.type, i.first, i.last, i.panes.map((p) => p.id)])).toEqual([["tab", true, true, [1, 2]]]);
  });

  it("raises the tab of the pane under the sheet, and that pane among its tab's panes", () => {
    const m = allTabs(board(), ctx, { filter: "all", query: "", current: { host: "mbp", pane: 4 } });
    const current = m.items.filter((i) => i.type !== "group" && i.current).map((i) => (i.type === "tab" ? `tab ${i.row.title} pane ${i.onScreen}` : ""));
    expect(current).toEqual(["tab project1 pane 4"]);
    // the same pane id on another computer is not this one
    expect(allTabs(board(), ctx, { filter: "all", query: "", current: { host: "mini", pane: 4 } }).items.some((i) => i.type !== "group" && i.current)).toBe(false);
  });

  it("holds 100 tabs: one row each, 37 the current, 12 that need you first", () => {
    const tabs = Array.from({ length: 100 }, (_, i) =>
      tab(i, `project-with-a-rather-long-name-${i + 1}`, [pane(1000 + i, i % 8 === 3 && i < 96 ? { job: "claude", last_command: "claude", waiting: ask(`Edit ${i}?`) } : { last_command: "ls" })]),
    );
    const m = allTabs([host("mbp", "MacBook Pro", conn(), tabs), host("mini", "Mac mini", UNREACHABLE)], ctx, { filter: "all", query: "", current: { host: "mbp", pane: 1036 } });
    const rows = m.items.filter((i) => i.type === "tab");
    expect(rows).toHaveLength(100);
    expect(m.counts.needs).toBe(12);
    expect(rows.slice(0, 12).every((r) => r.type === "tab" && r.row.kind === "needs")).toBe(true);
    expect(rows.filter((r) => r.type === "tab" && r.current).map((r) => r.type === "tab" && r.row.title)).toEqual(["project-with-a-rather-long-name-37"]);
    expect(new Set(m.items.map((i) => i.key)).size).toBe(m.items.length);
  });

  it("a filter with nothing in it leaves no header and no row (the sheet shows its empty line)", () => {
    const m = allTabs(board(), ctx, { filter: "failed", query: "", current: null });
    expect(kinds(m.items)).toEqual(["# MacBook Pro", "api"]);
    const none = allTabs([host("mbp", "MacBook Pro", conn(), [tab(0, "zsh", [pane(1)])]), host("mini", "Mac mini", UNREACHABLE)], ctx, { filter: "needs", query: "", current: null });
    expect(none.items).toEqual([]);
    expect(none.shown).toBe(0);
    expect(none.counts.needs).toBe(0);
  });

  it("a search that matches nothing leaves nothing; it finds a name, a folder, a pane's program or a computer", () => {
    expect(allTabs(board(), ctx, { filter: "all", query: "zzz-nothing", current: null }).items).toEqual([]);
    const find = (q: string) => kinds(allTabs(board(), ctx, { filter: "all", query: q, current: null }).items).filter((k) => !k.startsWith(" "));
    expect(find("API")).toEqual(["# MacBook Pro", "api"]);
    expect(find("code/web")).toEqual(["# MacBook Pro", "dev server"]);
    expect(find("cargo")).toEqual(["# MacBook Pro", "project1"]);
    expect(find("macbook")).toEqual(["# MacBook Pro", "project2", "project1", "api", "dev server"]);
    const r = now.tabRow(board()[1]!, board()[1]!.windows[0]!.tabs[0]!, ctx);
    expect(matchesSearch(r, "   ")).toBe(true);
  });

  it("says each state in its word and tone: Needs you, Working, exit N; idle has no word", () => {
    const m = allTabs(board(), ctx, { filter: "all", query: "", current: null });
    const lines = Object.fromEntries(m.items.filter((i) => i.type === "tab").map((i) => [i.type === "tab" && i.row.title, i.type === "tab" && stateLine(i.row)]));
    expect(lines["project2"]).toEqual({ word: "Needs you", tone: "needs", rest: "Create file docs/json.md?" });
    expect(lines["project1"]).toEqual({ word: "Working", tone: "working", rest: "Running tests…" });
    expect(lines["api"]).toEqual({ word: "exit 1", tone: "failed", rest: "pnpm test --run" });
    expect(lines["dev server"]).toMatchObject({ word: null, tone: "idle" });
  });
});

// --- the sheet itself, run as the app's module ---------------------------------------------------

/** A pan gesture as ReorderRow builds it, its handlers kept so a test can drag. */
interface FakePan {
  enabled: boolean;
  longPress: number | null;
  start: () => void;
  update: (e: { translationX: number; translationY: number }) => void;
  end: (e: { translationX: number; translationY: number }) => void;
}

const sheet = (o: { hosts?: HostView[]; params?: object; filter?: string; query?: string; mode?: "sheet" | "page"; movable?: boolean; moveResult?: object } = {}) => {
  const router = { push: vi.fn(), back: vi.fn(), replace: vi.fn(), dismiss: vi.fn(), canGoBack: () => true };
  const retry = vi.fn();
  const moveShell = vi.fn(async (_h: string, _p: number, _k: string, _to: number) => o.moveResult ?? { ok: true });
  const announce = vi.fn();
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
      "react-native": { ...rn, Animated: { Value: class { setValue() {} }, View: "AnimatedView" } },
      "react-native-gesture-handler": { usePanGesture, GestureDetector: "GestureDetector" },
      "@/haptics": { dragLift: () => {} },
      "@/reorder": reorder,
    }),
  );
  const deps = uiDeps("ios", {
    // effects run once, at once: the rows read their actions through a ref an effect fills
    react: reactStub,
    "react-native": rn,
    "@shopify/flash-list": { FlashList: "FlashList" },
    "expo-router": { useRouter: () => router, useLocalSearchParams: () => o.params ?? { key: "mbp", pane: "3" } },
    "@/ui/useActionScope": { useActionScope: () => ({ capture: () => () => true, leave: () => true }) },
    "@/allTabs": allTabsModel,
    "@/fleet": { canOperate: () => true, canMove: () => o.movable ?? true },
    "@/now": now,
    "@/reorder": reorder,
    "@/ui/ReorderRow": reorderRow,
    "@/runtime": {
      fleet: { retry, waitingSince: () => null, retryInit: vi.fn(), moveShell },
      useApp: () => ({ hosts, ready: true, loadError: null, asked: [], lastView: null, settings: {} }),
      useLock: () => ({ locked: false, covered: false }),
    },
    "@/stores": { replacedPairing: () => false },
    "@/ui/Avatar": { Tile: "Tile" },
    "@/ui/Button": { Button: "Button" },
    "@/ui/connStatus": connStatus,
    "@/ui/Field": { Field: "Field" },
    "@/ui/FilterChip": { FilterChip: "FilterChip" },
    "@/ui/format": format,
    "@/ui/hostDot": hostDot,
    "@/ui/newTab": { canNewTab: () => true },
    "@/ui/Notice": { ErrorText: "ErrorText" },
    "@/ui/Screen": { ChevronTitle: "ChevronTitle", headerTop: () => 54, IconButton: "IconButton" },
    "@/ui/sheet": { useSheetHeight: () => 744 },
    "@/ui/SheetHeader": { SheetHeader: "SheetHeader" },
    "@/ui/StatusMark": { StatusMark: "StatusMark" },
    "@/ui/theme": uiDeps("ios")["./theme"],
    "@/ui/useNow": { useNow: () => NOW },
    "@/ui/sheetCopy": sheetCopy,
  });
  const edit = (s: string) => s.replace('useState<SheetFilter>("all")', `useState<SheetFilter>("${o.filter ?? "all"}")`).replace('const [query, setQuery] = useState("");', `const [query, setQuery] = useState(${JSON.stringify(o.query ?? "")});`);
  const { AllTabs } = load("ui/AllTabs.tsx", deps, edit) as { AllTabs: (p: object) => unknown };
  const tree = render({ type: AllTabs, props: { mode: o.mode ?? "sheet", children: [] } });
  const list = findAll(tree, (n) => n.type === "FlashList")[0]!;
  const props = list.props as unknown as { data: SheetItem[]; renderItem: (a: { item: SheetItem }) => unknown; ListEmptyComponent: unknown };
  const items = props.data.map((item) => render(props.renderItem({ item })));
  return { tree, items, props, router, retry, moveShell, announce };
};

/** The drag of the row labelled `label…`: the pan of the GestureDetector around it. */
const panOf = (tree: unknown, label: string): FakePan =>
  (findAll(tree, (n) => n.type === "GestureDetector" && findAll(n, (m) => String(m.props.accessibilityLabel ?? "").startsWith(label)).length > 0).at(-1)!.props.gesture as { pan: FakePan }).pan;

describe("All tabs sheet: rows, the current one raised (no edge bar), panes inline, headers with their fix", () => {
  const s = sheet();
  const rows = findAll(s.items, (n) => n.props.accessibilityRole === "button" && String(n.props.accessibilityLabel).match(/^(project|api|dev)/) !== null);

  it("titles it All tabs with its computers and tabs, and every filter with its count", () => {
    const header = findAll(s.tree, (n) => n.type === "SheetHeader")[0]!;
    expect([header.props.title, header.props.subtitle]).toEqual(["All tabs", "2 computers · 4 tabs"]);
    expect(findAll(s.tree, (n) => n.type === "FilterChip").map((n) => `${n.props.label} ${n.props.count}`)).toEqual(["All 4", "Needs you 1", "Working 1", "Failed 1"]);
    // the search and Computers at the foot
    expect(findAll(s.tree, (n) => n.type === "Field")[0]!.props.label).toBe("Search tabs");
    expect(findAll(s.tree, (n) => n.type === "IconButton")[0]!.props.label).toBe("Computers");
  });

  it("each row: its mark, name, the state word in its tone, time and dot", () => {
    expect(rows.map((r) => String(r.props.accessibilityLabel).split(",")[0])).toEqual(["project2", "project1", "api", "dev server"]);
    const needs = rows[0]!;
    expect(findAll(needs, (n) => n.type === "Tile")).toHaveLength(1);
    const word = findAll(needs, (n) => n.type === "Text" && textOf(n) === "Needs you")[0]!;
    expect(flat(word.props.style).color).toBe(stubColors.warning);
    expect(flat(findAll(rows[2]!, (n) => n.type === "Text" && textOf(n) === "exit 1")[0]!.props.style).color).toBe(stubColors.error);
    expect(findAll(rows[2]!, (n) => n.type === "StatusMark")[0]!.props.kind).toBe("failed");
    expect(findAll(rows[2]!, (n) => n.type === "Text" && textOf(n) === "✕ 1")).toHaveLength(1);
  });

  it("raises the current tab's row on the raised ground only: no bone or coloured edge bar", () => {
    const cur = rows.filter((r) => (r.props.accessibilityState as { selected: boolean }).selected);
    expect(cur.map((r) => String(r.props.accessibilityLabel).split(",")[0])).toEqual(["project1"]);
    const st = flat(cur[0]!.props.style);
    expect(st.backgroundColor).toBe(stubColors.tints.selected);
    // a stripe would be a thick left border or a narrow absolute bar inside the row
    expect(Number(st.borderLeftWidth ?? 0)).toBeLessThanOrEqual(1);
    expect(findAll(cur[0]!, (n) => flat(n.props.style).position === "absolute" || flat(n.props.style).backgroundColor === stubColors.bone)).toHaveLength(0);
    // another row keeps the card's surface (the card around the tab draws it)
    expect(flat(rows[0]!.props.style).backgroundColor).toBeUndefined();
    const card = findAll(s.items, (n) => n.type === "View" && flat(n.props.style).backgroundColor === stubColors.surface);
    expect(card.length).toBeGreaterThan(0);
    expect(card.every((c) => flat(c.props.style).overflow === "hidden")).toBe(true);
  });

  it("shows a split tab's panes under it, one tap each: another pane takes the pane's place", () => {
    const panes = findAll(s.items, (n) => String(n.props.accessibilityLabel ?? "").startsWith("Pane "));
    expect(panes.map((n) => n.props.accessibilityLabel)).toEqual(["Pane 1: claude, on screen", "Pane 2: cargo"]);
    (panes[1]!.props.onPress as () => void)();
    expect(s.router.dismiss).toHaveBeenCalledTimes(1);
    expect(s.router.replace).toHaveBeenCalledWith({ pathname: "/host/[key]/pane/[id]", params: { key: "mbp", id: "4" } });
  });

  it("a tap on the current tab only closes the sheet; another tab replaces the pane", () => {
    const t = sheet();
    const r = findAll(t.items, (n) => String(n.props.accessibilityLabel ?? "").startsWith("project1,"))[0]!;
    (r.props.onPress as () => void)();
    expect(t.router.dismiss).toHaveBeenCalledTimes(1);
    expect(t.router.replace).not.toHaveBeenCalled();
    (findAll(t.items, (n) => String(n.props.accessibilityLabel ?? "").startsWith("api,"))[0]!.props.onPress as () => void)();
    expect(t.router.replace).toHaveBeenCalledWith({ pathname: "/host/[key]/pane/[id]", params: { key: "mbp", id: "2" } });
  });

  it("each computer's header: how it is reached, and its one action (+ New tab, or Try again)", () => {
    const heads = findAll(s.items, (n) => String(n.props.accessibilityLabel ?? "").endsWith(", Connection details")).map((n) => n.props.accessibilityLabel);
    expect(heads).toEqual(["MacBook Pro, This network, Connection details", "Mac mini, Can’t reach it · last seen 2 h ago, Connection details"]);
    const newTab = findAll(s.items, (n) => n.props.accessibilityLabel === "New tab on MacBook Pro")[0]!;
    expect(textOf(newTab)).toBe("+ New tab");
    (newTab.props.onPress as () => void)();
    expect(s.router.push).toHaveBeenCalledWith({ pathname: "/new", params: { key: "mbp", from: "sheet" } });
    const retry = findAll(s.items, (n) => n.props.accessibilityLabel === "Try again to reach Mac mini")[0]!;
    expect(textOf(retry)).toBe("Try again");
    (retry.props.onPress as () => void)();
    expect(s.retry).toHaveBeenCalledWith("mini");
  });

  it("a computer that refused this phone's key offers Pair again, which opens the camera once the sheet closes", () => {
    const t = sheet({ hosts: [host("old", "Mac mini", conn({ status: "failed", failure: "auth", path: null }))] });
    const pair = findAll(t.items, (n) => n.props.accessibilityLabel === "Pair Mac mini again")[0]!;
    (pair.props.onPress as () => void)();
    expect(t.router.dismiss).toHaveBeenCalledTimes(1);
    expect(t.router.push).toHaveBeenCalledWith("/scan");
  });

  it("a filter with nothing says so in a line, not a blank", () => {
    const t = sheet({ hosts: [host("mbp", "MacBook Pro", conn(), [tab(0, "zsh", [pane(1)])])], filter: "needs" });
    expect(t.props.data).toEqual([]);
    const empty = render(t.props.ListEmptyComponent);
    expect(textOf(empty)).toContain("Nothing needs you");
  });

  it("the root page: no ✕, and a tap opens the pane over it", () => {
    const t = sheet({ mode: "page", params: {} });
    expect(findAll(t.tree, (n) => n.type === "SheetHeader")).toHaveLength(0);
    expect(findAll(t.tree, (n) => n.type === "ChevronTitle")[0]!.props.title).toBe("All tabs");
    (findAll(t.items, (n) => String(n.props.accessibilityLabel ?? "").startsWith("api,"))[0]!.props.onPress as () => void)();
    expect(t.router.dismiss).not.toHaveBeenCalled();
    expect(t.router.push).toHaveBeenCalledWith({ pathname: "/host/[key]/pane/[id]", params: { key: "mbp", id: "2" } });
  });
});

// --- reorder: hold and drag within a computer, Move up / Move down ------------------------------------

describe("All tabs: tabs and a split tab's panes reorder (hold and drag, Move up / Move down)", () => {
  // asks first (alone in its band), then web, api (split: panes 2 and 3) and docs idle, in the computer's order
  const fleetOf = () => [
    host("mbp", "MacBook Pro", conn(), [
      tab(0, "web", [pane(1, { last_command: "ls" })]),
      tab(1, "api", [pane(2, { last_command: "ls" }), pane(3, { last_command: "ls" })]),
      tab(2, "docs", [pane(4, { last_command: "ls" })]),
      tab(3, "ask", [pane(5, { job: "claude", last_command: "claude", waiting: ask("Edit?") })]),
    ]),
  ];
  const actions = (t: ReturnType<typeof sheet>, label: string) =>
    ((findAll(t.items, (n) => String(n.props.accessibilityLabel ?? "").startsWith(label))[0]!.props.accessibilityActions ?? []) as { label: string }[]).map((a) => a.label);
  const act = (t: ReturnType<typeof sheet>, label: string, name: "moveUp" | "moveDown") =>
    (findAll(t.items, (n) => String(n.props.accessibilityLabel ?? "").startsWith(label))[0]!.props.onAccessibilityAction as (e: object) => void)({ nativeEvent: { actionName: name } });

  it("a tab moves among its computer's tabs in the same state: Move up / Move down where there is room", () => {
    const t = sheet({ hosts: fleetOf() });
    expect(actions(t, "web,")).toEqual(["Move down"]);
    expect(actions(t, "api,")).toEqual(["Move up", "Move down"]);
    expect(actions(t, "docs,")).toEqual(["Move up"]);
    // the tab that needs you is alone in its run: nothing to move past
    expect(actions(t, "ask,")).toEqual([]);
  });

  it("Move down takes the computer's place of the next tab, and says where it went", async () => {
    const t = sheet({ hosts: fleetOf() });
    act(t, "web,", "moveDown");
    expect(t.moveShell).toHaveBeenCalledWith("mbp", 1, "tab", 1);
    await Promise.resolve();
    await Promise.resolve();
    expect(t.announce).toHaveBeenCalledWith("Moved web to position 2 of 3");
  });

  it("hold and drag: the tab lifts after a long press and lands where it is dropped, a split tab counting its pane lines", () => {
    const t = sheet({ hosts: fleetOf() });
    const pan = panOf(t.items, "docs,");
    expect([pan.enabled, pan.longPress]).toEqual([true, 400]);
    pan.start();
    // up 130 pt: past api (52 + two 36 pt pane lines, half is 62), not past half of web
    pan.end({ translationX: 0, translationY: -130 });
    expect(t.moveShell).toHaveBeenCalledExactlyOnceWith("mbp", 4, "tab", 1);
  });

  it("a split tab's pane lines move among its panes", () => {
    const t = sheet({ hosts: fleetOf() });
    expect(actions(t, "Pane 1: ")).toEqual(["Move down"]);
    act(t, "Pane 1: ", "moveDown");
    expect(t.moveShell).toHaveBeenCalledWith("mbp", 2, "pane", 1);
    const pan = panOf(t.items, "Pane 2: ");
    pan.start();
    pan.end({ translationX: 0, translationY: -40 });
    expect(t.moveShell).toHaveBeenLastCalledWith("mbp", 3, "pane", 0);
  });

  it("tabs do not move on a narrowed list (a search shows a part of the order), nor on a computer that cannot move them", () => {
    // the search matches every tab by its computer's name: all four show, none can move
    const searched = sheet({ hosts: fleetOf(), query: "MacBook" });
    expect(["web,", "api,", "docs,", "ask,"].map((l) => findAll(searched.items, (n) => String(n.props.accessibilityLabel ?? "").startsWith(l)).length)).toEqual([1, 1, 1, 1]);
    for (const label of ["web,", "api,", "docs,"]) expect(actions(searched, label), label).toEqual([]);
    expect(panOf(searched.items, "docs,").enabled).toBe(false);
    const fixed = sheet({ hosts: fleetOf(), movable: false });
    for (const label of ["web,", "api,", "docs,", "ask,", "Pane 1: "]) expect(actions(fixed, label), label).toEqual([]);
  });
});

// --- every old entry point lands in the sheet --------------------------------------------------------

describe("old entry points land in All tabs", () => {
  const routeDeps = { react, "@/ui/AllTabs": { AllTabs: "AllTabs" } };

  it("the Tabs and Panes routes are the sheet", () => {
    for (const r of ["app/tabs.tsx", "app/panes.tsx"]) {
      const { default: Page } = load(r, routeDeps) as { default: () => Node };
      expect(Page(), r).toMatchObject({ type: "AllTabs", props: { mode: "sheet" } });
    }
  });

  it("a computer's old page (rift://host/<key>) redirects to the sheet", () => {
    const { default: Page } = load("app/host/[key]/index.tsx", { react, "expo-router": { Redirect: "Redirect", useLocalSearchParams: () => ({ key: "abc" }) } }) as { default: () => Node };
    expect(Page()).toMatchObject({ type: "Redirect", props: { href: { pathname: "/tabs", params: { key: "abc" } } } });
    expect(redirectSystemPath({ path: "/host/abc", initial: true })).toBe("/host/abc");
  });

  it("the root: first run with no computer, else All tabs; a cold start reopens the last pane", () => {
    const push = vi.fn();
    const root = (hosts: object[], lastView: object | null) => {
      const deps = {
        react: { ...react, useEffect: (fn: () => void) => fn() },
        "expo-router": { useRouter: () => ({ push }), usePathname: () => "/" },
        "@/runtime": { useApp: () => ({ ready: true, loadError: null, hosts, lastView }) },
        "@/stores": { replacedPairing: () => false, restoreTarget: (l: object | null) => l },
        "@/ui/AllTabs": { AllTabs: "AllTabs" },
        "@/ui/FirstRun": { FirstRun: "FirstRun" },
      };
      const { default: Root } = load("app/index.tsx", deps) as { default: () => Node };
      return Root();
    };
    expect(root([], null)).toMatchObject({ type: "FirstRun" });
    expect(push).not.toHaveBeenCalled();
    expect(root([{ record: { key: "mbp" } }], { host: "mbp", pane: 7 })).toMatchObject({ type: "AllTabs", props: { mode: "page" } });
    expect(push).toHaveBeenCalledWith({ pathname: "/host/[key]/pane/[id]", params: { key: "mbp", id: "7", restored: "1" } });
  });

  it("a pane's link stays rift://host/<key>/pane/<id>, routed as it is", () => {
    expect(paneLink("mbp", 7)).toBe("rift://host/mbp/pane/7");
    expect(redirectSystemPath({ path: "/host/mbp/pane/7", initial: true })).toBe("/host/mbp/pane/7");
  });
});

// --- Computers (the IdComputers board), from the sheet's foot ---------------------------------------

describe("Computers sheet: every computer with its line and Try again; Connection, Pair a computer, Settings", () => {
  const make = (over: string | undefined, tunnel = true) => {
    const router = { push: vi.fn(), back: vi.fn(), dismiss: vi.fn() };
    const retry = vi.fn();
    const deps = uiDeps("ios", {
      "expo-router": { useRouter: () => router, useLocalSearchParams: () => ({ key: "mbp", over }) },
      "@/fleet": { canTunnel: () => tunnel },
      "@/now": now,
      "@/runtime": { fleet: { retry, waitingSince: () => null }, useApp: () => ({ hosts: board(), asked: [] }) },
      "@/stores": { replacedPairing: () => false },
      "@/tunnel": { tunnelAvailable: true },
      "@/ui/Button": { Button: "Button" },
      "@/ui/connStatus": connStatus,
      "@/ui/hostDot": hostDot,
      "@/ui/Icon": { Icon: "Icon" },
      "@/ui/Rows": { CardBox: "CardBox", Group: "Group", NavRow: "NavRow" },
      "@/ui/SheetFrame": { SheetFrame: "SheetFrame" },
      "@/ui/StatusMark": { KIND_COLOR: { needs: "warning", working: "accent", failed: "error", idle: "success" } },
      "@/ui/theme": uiDeps("ios")["./theme"],
      "@/ui/useNow": { useNow: () => NOW },
    });
    const { default: Computers } = load("app/computers.tsx", deps) as { default: () => unknown };
    return { tree: render({ type: Computers, props: { children: [] } }), router, retry };
  };

  it("counts what needs you, works and failed in one line (idle is not news)", () => {
    const { tree } = make("sheet");
    const line = findAll(tree, (n) => n.type === "Text" && String(n.props.accessibilityLabel ?? "").includes("needs you"))[0]!;
    expect(line.props.accessibilityLabel).toBe("1 needs you, 1 working, 1 failed");
  });

  it("lists each computer with how it is reached, the one on screen raised; Try again for the one it cannot reach", () => {
    const { tree, retry } = make("sheet");
    const rows = findAll(tree, (n) => n.type === "NavRow" && n.props.leading !== undefined && String(n.props.hint ?? "").startsWith("Opens its settings"));
    expect(rows.map((n) => n.props.accessibilityLabel)).toEqual(["Mac mini, Can’t reach it · last seen 2 h ago", "MacBook Pro, This network · 4 tabs, on screen"]);
    const raised = findAll(tree, (n) => n.type === "View" && flat(n.props.style).backgroundColor === stubColors.tints.selected);
    expect(raised).toHaveLength(1);
    expect(findAll(raised[0]!, (n) => n.type === "NavRow")[0]!.props.label).toBe("MacBook Pro");
    const again = findAll(tree, (n) => n.type === "Button" && n.props.label === "Try again");
    expect(again.map((n) => n.props.accessibilityLabel)).toEqual(["Try again to reach Mac mini"]);
    (again[0]!.props.onPress as () => void)();
    expect(retry).toHaveBeenCalledWith("mini");
  });

  it("over All tabs, a page opens after both sheets close; a sheet opens over it", () => {
    const { tree, router } = make("sheet");
    const nav = (label: string) => findAll(tree, (n) => n.type === "NavRow" && n.props.label === label)[0]!;
    expect(["Connection", "Open a local page", "Pair a computer", "Settings"].map((l) => !!nav(l))).toEqual([true, true, true, true]);
    (nav("Pair a computer").props.onPress as () => void)();
    expect(router.dismiss).toHaveBeenCalledWith(2);
    expect(router.push).toHaveBeenCalledWith("/scan");
    (nav("MacBook Pro").props.onPress as () => void)();
    expect(router.push).toHaveBeenCalledWith({ pathname: "/computer", params: { key: "mbp" } });
    (nav("Connection").props.onPress as () => void)();
    expect(router.push).toHaveBeenCalledWith({ pathname: "/connection", params: { key: "mbp" } });
    expect(router.dismiss).toHaveBeenCalledTimes(2);
  });

  it("from the root it closes itself only; no local page without the tunnel", () => {
    const { tree, router } = make(undefined, false);
    expect(findAll(tree, (n) => n.type === "NavRow" && n.props.label === "Open a local page")).toHaveLength(0);
    (findAll(tree, (n) => n.type === "NavRow" && n.props.label === "Settings")[0]!.props.onPress as () => void)();
    expect(router.dismiss).toHaveBeenCalledWith(1);
    expect(router.push).toHaveBeenCalledWith("/settings");
  });
});
