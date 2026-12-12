import { readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import * as allTabsModel from "../src/allTabs";
import { cardLines, cardsInView, compactFilter, homeHost, homeModel, matchesSearch, otherComputers, rangeText, showingText, tabList, tabListTitle, type TabListItem } from "../src/allTabs";
import * as chips from "../src/chips";
import type { HostView } from "../src/fleet";
import * as now from "../src/now";
import * as reorder from "../src/reorder";
import type { RowContext, TabRow } from "../src/now";
import type { ConnState } from "../src/protocol/client";
import type { Pane, Tab, Waiting } from "../src/protocol/types";
import * as connStatus from "../src/ui/connStatus";
import * as format from "../src/ui/format";
import * as hostDot from "../src/ui/hostDot";
import * as computers from "../src/computers";
import * as needYouMod from "../src/ui/needYou";
import { paneLink } from "../src/live";
import { redirectSystemPath } from "../src/app/+native-intent";
import { stubColors } from "./helpers/themeStub";
import { findAll, flat, load, react, render, textOf, uiDeps, type Node } from "./helpers/render";

// Home (the Stitch "Top bar · Home" renders) and the Tabs sheet ("Top bar · Tab list" 4 and 40):
// one computer's tabs, as live cards on Home and as a list over a pane; the old Portals, Tabs,
// Panes and host routes land on them. Every list at 1, 4, 20/40 and 100 tabs.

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
const tab = (index: number, title: string, panes: Pane[], extra: Partial<Tab> = {}): Tab => ({ index, title, active: index === 0, panes, ...extra }) as Tab;
const ask = (prompt: string): Waiting => ({ kind: "choice", prompt, choices: ["Yes", "No"], selected: 0, numbered: false, context: [] }) as Waiting;
const working = (line: string) => ({ job: "claude", last_command: "claude", running: { started: (NOW - 18_000) / 1000, line, title: "" } as never });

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

const ctx: RowContext = { now: NOW, multi: false, waitingSince: () => null, asked: [] };
const UNREACHABLE = conn({ status: "failed", failure: "gave_up", attempt: 5, path: null });

// the Home render's MacBook Pro: the dev server idles, api failed, project1 works (claude + cargo watch), project2 asks
const board = () => [
  host("mini", "Mac mini", UNREACHABLE),
  host("mbp", "MacBook Pro", conn(), [
    tab(0, "dev server", [pane(1, { last_command: "pnpm dev", last_exit: 0, cwd: "/Users/me/code/web" })]),
    tab(1, "api", [pane(2, { last_command: "pnpm test --run", last_exit: 1, cwd: "/Users/me/code/api" })]),
    tab(2, "project1", [pane(3, { ...working("Running tests…"), cwd: "/Users/me/code/project1" }), pane(4, { job: "cargo", last_command: "cargo watch" })]),
    tab(3, "project2", [pane(5, { job: "claude", last_command: "claude", waiting: ask("Create file docs/json.md?\nmore"), cwd: "/Users/me/code/project2" })]),
  ]),
];
const mbpOf = (hosts: HostView[]) => hosts.find((h) => h.record.key === "mbp")!;

/** `n` tabs named project1…projectN: every 8th from the 4th asks (12 of 100), every 3rd works, every 25th failed. */
const many = (n: number) =>
  Array.from({ length: n }, (_, i) =>
    tab(
      i,
      `project${i + 1}`,
      [
        pane(
          1000 + i,
          i % 8 === 3 && i < 96
            ? { job: "claude", last_command: "claude", waiting: ask(`Edit ${i}?`) }
            : i % 3 === 0
              ? working(`step ${i}`)
              : i % 25 === 24
                ? { last_command: "make", last_exit: 2 }
                : { last_command: "ls", last_exit: 0 },
        ),
      ],
    ),
  );

const titles = (items: TabListItem[]) => items.flatMap((i) => [i.row.title, ...i.panes.map((p) => `  ${p.name}`)]);

describe("Tabs sheet model: one computer's tabs in its order", () => {
  it("4 tabs: the computer's order, a split tab's panes under it, the current one marked; no search", () => {
    const m = tabList(mbpOf(board()), ctx, { query: "", current: { host: "mbp", pane: 4 } });
    expect(titles(m.items)).toEqual(["dev server", "api", "project1", "  claude", "  cargo", "project2"]);
    expect([m.total, m.search]).toEqual([4, false]);
    expect(m.items.filter((i) => i.current).map((i) => [i.row.title, i.onScreen])).toEqual([["project1", 4]]);
    expect(tabListTitle(m.total, "MacBook Pro")).toBe("Tabs · 4 on MacBook Pro");
    // the same pane id on another computer is not this one
    expect(tabList(mbpOf(board()), ctx, { query: "", current: { host: "mini", pane: 4 } }).items.some((i) => i.current)).toBe(false);
  });

  it("1 tab: one row; an unreachable computer: none", () => {
    expect(titles(tabList(host("h", "h", conn(), many(1)), ctx, { query: "", current: null }).items)).toEqual(["project1"]);
    expect(tabList(board()[0]!, ctx, { query: "", current: null })).toEqual({ total: 0, search: false, items: [] });
  });

  it("from six tabs: the search, split tabs without their pane rows; a query narrows and the rows stop moving", () => {
    const five = tabList(host("h", "h", conn(), many(5)), ctx, { query: "", current: null });
    expect(five.search).toBe(false);
    const split = many(6);
    split[2] = tab(2, "project3", [pane(50), pane(51)]);
    const six = tabList(host("h", "h", conn(), split), ctx, { query: "", current: null });
    expect(six.search).toBe(true);
    expect(six.items.every((i) => i.panes.length === 0)).toBe(true);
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

  it("Showing a–b of N: the rows in view, kept inside the list", () => {
    expect(showingText(0, 8, 40)).toBe("Showing 1–9 of 40");
    expect(showingText(31, 39, 40)).toBe("Showing 32–40 of 40");
    expect(showingText(0, 0, 1)).toBe("Showing 1–1 of 1");
    expect(showingText(5, 90, 40)).toBe("Showing 6–40 of 40");
    expect(showingText(0, 0, 0)).toBe("Showing 0 of 0");
  });
});

describe("Home model: the filter's counts, the questions, the live cards", () => {
  it("4 tabs: every state counted once (the counts add up), the question over the grid, the cards in the computer's order", () => {
    const m = homeModel(mbpOf(board()), ctx, { filter: "all", query: "" });
    expect(m.counts).toEqual({ all: 4, needs: 1, working: 1, failed: 1, idle: 1 });
    expect(m.needs.map((r) => r.title)).toEqual(["project2"]);
    expect(m.moreNeeds).toBe(0);
    expect(m.cards.map((r) => r.title)).toEqual(["dev server", "api", "project1", "project2"]);
  });

  it("1 tab and 100 tabs: the counts add up to All; one question shown, the rest one tap away", () => {
    for (const n of [1, 20, 100]) {
      const m = homeModel(host("h", "h", conn(), many(n)), ctx, { filter: "all", query: "" });
      expect(m.counts.needs + m.counts.working + m.counts.failed + m.counts.idle, String(n)).toBe(n);
      expect(m.counts.all).toBe(n);
      expect(m.cards).toHaveLength(n);
    }
    const m = homeModel(host("h", "h", conn(), many(100)), ctx, { filter: "all", query: "" });
    expect(m.counts.needs).toBe(12);
    expect([m.needs.length, m.moreNeeds]).toEqual([1, 11]);
  });

  it("a filter or a search: the cards it leaves, and no question cards over them", () => {
    const h = host("h", "h", conn(), many(100));
    const needs = homeModel(h, ctx, { filter: "needs", query: "" });
    expect([needs.cards.length, needs.needs.length]).toEqual([12, 0]);
    expect(homeModel(h, ctx, { filter: "failed", query: "" }).cards.every((r) => r.kind === "failed")).toBe(true);
    const q = homeModel(h, ctx, { filter: "all", query: "project12" });
    expect([q.cards.map((r) => r.title), q.needs.length]).toEqual([["project12"], 0]);
    // an unreachable computer, or none: nothing
    expect(homeModel(null, ctx, { filter: "all", query: "" }).cards).toEqual([]);
  });

  it("a view-only device gets no question card (it cannot answer)", () => {
    const h = mbpOf(board());
    (h.record as { permission: string }).permission = "view";
    expect(homeModel(h, ctx, { filter: "all", query: "" }).needs).toEqual([]);
  });

  it("the filter shrinks to icons and numbers on a phone (the renders), words on a wide window", () => {
    const counts = { all: 4, needs: 1, working: 1, failed: 0, idle: 2 };
    expect(compactFilter(counts, 402)).toBe(true);
    expect(compactFilter(counts, 1024)).toBe(false);
    // larger text needs the room sooner
    expect(compactFilter(counts, 900, 3)).toBe(true);
  });

  it("a card's three lines: the folder and command, then what it does now, in their tones", () => {
    const b = mbpOf(board());
    const rows = b.windows[0]!.tabs.map((t) => now.tabRow(b, t, ctx));
    const words = (r: TabRow) => cardLines(r, "/Users/me").map((l) => l.map((x) => `${x.text}|${x.tone}`).join(""));
    expect(words(rows[0]!)).toEqual(["~/code/web|dir ❯ |accentpnpm dev|text", "✓ |successdone|muted"]);
    expect(words(rows[1]!)).toEqual(["~/code/api|dir ❯ |accentpnpm test --run|text", "✕ |errorexit code 1|error"]);
    expect(words(rows[2]!)).toEqual(["◆ |warningClaude|text", "● |accentRunning tests…|muted"]);
    expect(words(rows[3]!)).toEqual(["◆ |warningClaude|text", "Create file docs/json.md?|text", "awaiting approval|warning"]);
  });

  it("the computer Home shows: the last one open, else the first reached, else the first paired", () => {
    const hosts = board();
    expect(homeHost(hosts, "mini")?.record.key).toBe("mini");
    expect(homeHost(hosts, null)?.record.key).toBe("mbp");
    expect(homeHost([hosts[0]!], "gone")?.record.key).toBe("mini");
    expect(homeHost([], null)).toBeNull();
    expect([otherComputers(0), otherComputers(1), otherComputers(2)]).toEqual(["", "+1 other computer", "+2 other computers"]);
  });

  it("the cards in view: whole rows of two, a card once half of it shows, none while the header fills the screen", () => {
    // rows of 130 pt from 500 pt down (the header), 600 pt of list over the dock
    expect(cardsInView(0, 550, 500, 130, 100)).toBeNull();
    expect(cardsInView(0, 600, 500, 130, 100)).toEqual({ first: 0, last: 1 });
    // scrolled to 1000: rows from 500 + 3.5 rows (row 4 starts at 1020, half in at 1085) to 1600 − 65
    expect(cardsInView(1000, 600, 500, 130, 100)).toEqual({ first: 8, last: 15 });
    // the last row of an odd count holds one card
    expect(cardsInView(6400, 600, 500, 130, 99)).toEqual({ first: 90, last: 98 });
    expect(cardsInView(0, 600, 0, 0, 100)).toBeNull();
    expect(cardsInView(0, 600, 0, 130, 0)).toBeNull();
    // a layout not measured yet (NaN) or a bounce past the top: nothing, or the first row
    expect(cardsInView(Number.NaN, 600, 0, 130, 100)).toBeNull();
    expect(cardsInView(0, Number.POSITIVE_INFINITY, 0, 130, 100)).toBeNull();
    expect(cardsInView(-80, 600, 0, 130, 100)).toEqual({ first: 0, last: 7 });
  });

  it("the range in view shows from nine cards", () => {
    expect(rangeText(0, 7, 8)).toBeNull();
    expect(rangeText(0, 7, 9)).toBe("1–8 of 9");
    expect(rangeText(11, 18, 100)).toBe("12–19 of 100");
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

const sheet = (o: { hosts?: HostView[]; params?: object; query?: string; movable?: boolean; moveResult?: object; operate?: boolean } = {}) => {
  const router = { push: vi.fn(), back: vi.fn(), replace: vi.fn(), dismiss: vi.fn(), canGoBack: () => true };
  const retry = vi.fn();
  const focusEffects: (() => unknown)[] = [];
  const dismissKeyboard = vi.fn();
  const closeShell = vi.fn();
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
    "expo-router": { useRouter: () => router, useLocalSearchParams: () => o.params ?? { key: "mbp", pane: "3" }, useFocusEffect: (f: () => unknown) => void focusEffects.push(f) },
    "@/ui/useActionScope": { useActionScope: () => ({ capture: () => () => true, leave: () => true }) },
    "@/allTabs": allTabsModel,
    "@/chips": chips,
    "@/fleet": { canOperate: () => o.operate ?? true, canMove: () => o.movable ?? true },
    "@/now": now,
    "@/reorder": reorder,
    "@/ui/ReorderRow": reorderRow,
    "@/runtime": {
      fleet: { retry, waitingSince: () => null, retryInit: vi.fn(), moveShell },
      useApp: () => ({ hosts, ready: true, loadError: null, asked: [], lastView: null, settings: {} }),
      useLock: () => ({ locked: false, covered: false }),
    },
    "@/ui/Avatar": { Tile: "Tile" },
    "@/ui/Button": { Button: "Button" },
    "@/ui/CloseX": { CloseX: "CloseX" },
    "@/ui/connStatus": connStatus,
    "@/ui/RefusedPill": { RefusedPill: "RefusedPill" },
    "@/ui/Field": { Field: "Field" },
    "../../modules/rift-keys": { dismissKeyboard },
    "@/ui/format": format,
    "@/ui/Home": { Home: "Home" },
    "@/ui/newTab": { canNewTab: () => true },
    "@/ui/Notice": { ErrorText: "ErrorText" },
    "@/ui/Icon": { Icon: "Icon" },
    "@/ui/sheet": { useSheetHeight: () => 744 },
    "@/ui/SheetHeader": { SheetHeader: "SheetHeader" },
    "@/ui/StatusMark": { StatusMark: "StatusMark" },
    "@/ui/theme": uiDeps("ios")["./theme"],
    "@/ui/useClose": { useClose: () => closeShell },
    "@/ui/useNow": { useNow: () => NOW },
  });
  const edit = (s: string) => s.replace('const [query, setQuery] = useState("");', `const [query, setQuery] = useState(${JSON.stringify(o.query ?? "")});`);
  const { AllTabs } = load("ui/AllTabs.tsx", deps, edit) as { AllTabs: (p: object) => unknown };
  const tree = render({ type: AllTabs, props: { mode: "sheet", children: [] } });
  const list = findAll(tree, (n) => n.type === "FlashList")[0]!;
  const props = list.props as unknown as { data: TabListItem[]; renderItem: (a: { item: TabListItem }) => unknown };
  const items = props.data.map((item) => render(props.renderItem({ item })));
  return { tree, items, props, router, retry, moveShell, closeShell, announce, focusEffects, dismissKeyboard };
};

/** The drag of the row labelled `label…`: the pan of the GestureDetector around it. */
const panOf = (tree: unknown, label: string): FakePan =>
  (findAll(tree, (n) => n.type === "GestureDetector" && findAll(n, (m) => String(m.props.accessibilityLabel ?? "").startsWith(label)).length > 0).at(-1)!.props.gesture as { pan: FakePan }).pan;
const tabRows = (items: unknown) => findAll(items, (n) => n.type === "Pressable" && n.props.accessibilityRole === "button" && !String(n.props.accessibilityLabel).startsWith("Pane "));

describe("Tabs sheet at 4 tabs (the Tab list 4 render)", () => {
  const s = sheet({ params: { key: "mbp", pane: "4" } });
  const rows = tabRows(s.items);

  it("titled Tabs · 4 on MacBook Pro with Done; no search under six tabs", () => {
    const header = findAll(s.tree, (n) => n.type === "SheetHeader")[0]!;
    expect([header.props.title, header.props.subtitle]).toEqual(["Tabs · 4 on MacBook Pro", undefined]);
    expect(findAll(s.tree, (n) => n.type === "Field")).toHaveLength(0);
    expect(findAll(s.tree, (n) => textOf(n).startsWith("Showing"))).toHaveLength(0);
  });

  it("each row: a 36 pt round glyph tile, its name in mono, its folder, its state's pill and ×", () => {
    expect(rows.map((r) => String(r.props.accessibilityLabel).split(",")[0])).toEqual(["dev server", "api", "project1", "project2"]);
    const api = rows[1]!;
    expect(findAll(api, (n) => n.type === "Tile")[0]!.props).toMatchObject({ size: 36, radius: 18 });
    expect(findAll(api, (n) => n.type === "Text" && textOf(n) === "~/code/api")).toHaveLength(1);
    const name = findAll(api, (n) => n.type === "Text" && textOf(n) === "api")[0]!;
    expect(name.props.ellipsizeMode).toBe("middle");
    expect(flat(name.props.style).fontFamily).toBe("monoMedium");
    expect(rows.map((r) => textOf(findAll(r, (n) => n.type === "View" && flat(n.props.style).height === 24)[0]))).toEqual(["idle", "failed", "working", "needs you"]);
    expect(findAll(s.items, (n) => n.type === "CloseX").map((n) => n.props.label)).toEqual(["Close dev server", "Close api", "Close project1", "Close project1 pane 1", "Close project1 pane 2", "Close project2"]);
  });

  it("the badges' tones: needs you amber, failed red, working the accent", () => {
    const badge = (i: number) => findAll(rows[i]!, (n) => n.type === "View" && flat(n.props.style).height === 24)[0]!;
    const word = (i: number) => flat(findAll(badge(i), (n) => n.type === "Text")[0]!.props.style).color;
    expect([word(3), word(1), word(2)]).toEqual([stubColors.warning, stubColors.error, stubColors.accent]);
    expect(flat(badge(3).props.style).backgroundColor).toBe(stubColors.tints.warningBadge);
  });

  it("the current tab tinted with a ✓, the others on the surface", () => {
    const cur = rows.filter((r) => (r.props.accessibilityState as { selected: boolean }).selected);
    expect(cur.map((r) => String(r.props.accessibilityLabel).split(",")[0])).toEqual(["project1"]);
    expect(findAll(cur[0]!, (n) => n.type === "Icon" && n.props.name === "check")).toHaveLength(1);
    const cards = findAll(s.items, (n) => n.type === "View" && n.props.onLayout !== undefined);
    expect(cards.map((c) => flat(c.props.style).backgroundColor)).toEqual([stubColors.surface, stubColors.surface, stubColors.tints.selected, stubColors.surface]);
  });

  it("a split tab's panes indented under it with their command; a tap opens the pane in the pane's place", () => {
    const panes = findAll(s.items, (n) => String(n.props.accessibilityLabel ?? "").startsWith("Pane "));
    expect(panes.map((n) => n.props.accessibilityLabel)).toEqual(["Pane 1: claude", "Pane 2: cargo, on screen"]);
    expect(findAll(s.items, (n) => n.type === "Text" && textOf(n) === "pane 2 · cargo")).toHaveLength(1);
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

  it("× closes that tab or pane", () => {
    const t = sheet();
    const x = (label: string) => findAll(t.items, (n) => n.type === "CloseX" && n.props.label === label)[0]!.props.onPress as () => void;
    x("Close api")();
    expect(t.closeShell).toHaveBeenLastCalledWith(2, "tab");
    x("Close project1 pane 2")();
    expect(t.closeShell).toHaveBeenLastCalledWith(4, "pane");
  });

  it("New tab: the sheet's one primary at its foot, to the New tab sheet; none for a view-only device", () => {
    const newTab = findAll(s.tree, (n) => n.type === "Button" && n.props.label === "New tab")[0]!;
    expect(newTab.props).toMatchObject({ variant: "primary", disabled: false });
    (newTab.props.onPress as () => void)();
    // it starts in the pane's folder, beside it
    expect(s.router.push).toHaveBeenCalledWith({ pathname: "/new", params: { key: "mbp", pane: "4", from: "sheet" } });
    const view = sheet({ operate: false });
    expect(findAll(view.tree, (n) => n.type === "Button" && n.props.label === "New tab")[0]!.props.disabled).toBe(true);
    expect(findAll(view.items, (n) => n.type === "CloseX")).toHaveLength(0);
  });
});

describe("Tabs sheet at 40 and 100 tabs (the Tab list 40 render)", () => {
  const forty = () => [host("mbp", "MacBook Pro", conn(), [...many(39), tab(39, "project40", [pane(2000), pane(2001)])])];

  it("the search and the count; Showing a–b of N and Scroll for more at the foot", () => {
    const s = sheet({ hosts: forty() });
    expect(findAll(s.tree, (n) => n.type === "SheetHeader")[0]!.props.title).toBe("Tabs · 40 on MacBook Pro");
    expect(findAll(s.tree, (n) => n.type === "Field")[0]!.props.label).toBe("Filter tabs");
    expect(findAll(s.tree, (n) => n.props.accessibilityLabel === "40 tabs")).toHaveLength(1);
    const foot = findAll(s.tree, (n) => n.type === "Text").map(textOf);
    expect(foot).toContain("Showing 1–1 of 40");
    expect(foot).toContain("Scroll for more");
    expect(s.items).toHaveLength(40);
  });

  it("a split tab says its panes on its line instead of listing them", () => {
    const s = sheet({ hosts: forty() });
    expect(findAll(s.items, (n) => String(n.props.accessibilityLabel ?? "").startsWith("Pane "))).toHaveLength(0);
    expect(findAll(s.items, (n) => n.type === "Text" && textOf(n) === "2 panes")).toHaveLength(1);
  });

  it("100 tabs: one row each; a search filters them and the count follows", () => {
    const hosts = [host("mbp", "MacBook Pro", conn(), many(100))];
    expect(sheet({ hosts }).items).toHaveLength(100);
    const s = sheet({ hosts, query: "project7" });
    expect(tabRows(s.items).map((r) => String(r.props.accessibilityLabel).split(",")[0])).toEqual(["project7", "project70", "project71", "project72", "project73", "project74", "project75", "project76", "project77", "project78", "project79"]);
    expect(findAll(s.tree, (n) => n.type === "Text").map(textOf)).toContain("Showing 1–1 of 11");
    const none = sheet({ hosts, query: "zzz" });
    expect(none.items).toHaveLength(0);
    expect(findAll(none.tree, (n) => n.type === "Text").map(textOf)).toEqual(expect.arrayContaining(["No tab matches", "Nothing named “zzz”."]));
  });

  it("an unreachable computer: why, and Try again", () => {
    const s = sheet({ params: { key: "mini" } });
    expect(findAll(s.tree, (n) => n.type === "Text").map(textOf)).toContain("Can’t reach Mac mini");
    const again = findAll(s.tree, (n) => n.type === "Button" && n.props.label === "Try again")[0]!;
    (again.props.onPress as () => void)();
    expect(s.retry).toHaveBeenCalledWith("mini");
    expect(findAll(s.tree, (n) => n.type === "Button" && n.props.label === "New tab")[0]!.props.disabled).toBe(true);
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
    ((findAll(t.items, (n) => String(n.props.accessibilityLabel ?? "").startsWith(label))[0]!.props.accessibilityActions ?? []) as { label: string }[]).map((a) => a.label);
  const act = (t: ReturnType<typeof sheet>, label: string, name: "moveUp" | "moveDown") =>
    (findAll(t.items, (n) => String(n.props.accessibilityLabel ?? "").startsWith(label))[0]!.props.onAccessibilityAction as (e: object) => void)({ nativeEvent: { actionName: name } });

  it("a tab moves among its computer's tabs: Move up / Move down where there is room", () => {
    const t = sheet({ hosts: fleetOf() });
    expect(actions(t, "web,")).toEqual(["Move down"]);
    expect(actions(t, "api,")).toEqual(["Move up", "Move down"]);
    expect(actions(t, "ask,")).toEqual(["Move up"]);
  });

  it("Move down takes the computer's place of the next tab, and says where it went", async () => {
    const t = sheet({ hosts: fleetOf() });
    act(t, "web,", "moveDown");
    expect(t.moveShell).toHaveBeenCalledWith("mbp", 1, "tab", 1);
    await Promise.resolve();
    await Promise.resolve();
    expect(t.announce).toHaveBeenCalledWith("Moved web to position 2 of 4");
  });

  it("hold and drag: the tab lifts after a long press and lands where it is dropped, a split tab counting its pane rows", () => {
    const t = sheet({ hosts: fleetOf() });
    const pan = panOf(t.items, "docs,");
    expect([pan.enabled, pan.longPress]).toEqual([true, 400]);
    pan.start();
    // up 130 pt: past api (60 + two 44 pt pane rows, half is 74), not past half of web
    pan.end({ translationX: 0, translationY: -130 });
    expect(t.moveShell).toHaveBeenCalledExactlyOnceWith("mbp", 4, "tab", 1);
  });

  it("a split tab's pane rows move among its panes", () => {
    const t = sheet({ hosts: fleetOf() });
    expect(actions(t, "Pane 1")).toEqual(["Move down"]);
    act(t, "Pane 1", "moveDown");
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

// --- Home, run as the app's module -------------------------------------------------------------

const homePage = (o: { hosts?: HostView[]; query?: string; lastView?: object | null; loadError?: string; width?: number } = {}) => {
  const router = { push: vi.fn(), back: vi.fn(), replace: vi.fn(), dismiss: vi.fn(), canGoBack: () => true };
  const retry = vi.fn();
  const retryInit = vi.fn();
  const focusEffects: (() => unknown)[] = [];
  const dismissKeyboard = vi.fn();
  const closeShell = vi.fn();
  const hosts = o.hosts ?? board();
  const rn = {
    ...(uiDeps("ios")["react-native"] as object),
    useWindowDimensions: () => ({ width: o.width ?? 402, height: 874, scale: 3, fontScale: 1 }),
    Keyboard: { addListener: () => ({ remove() {} }) },
    AccessibilityInfo: { announceForAccessibility: vi.fn() },
  };
  const reactStub = { ...react, memo: (c: unknown) => c, useEffect: (fn: () => void) => void fn() };
  const deps = uiDeps("ios", {
    react: reactStub,
    "react-native": rn,
    "@shopify/flash-list": { FlashList: "FlashList" },
    "expo-router": { useRouter: () => router, useFocusEffect: (f: () => unknown) => void focusEffects.push(f) },
    "@/allTabs": allTabsModel,
    "@/chips": chips,
    "@/computers": computers,
    "@/fleet": { canOperate: () => true },
    "@/lock": { answerReason: () => "", needsAuthBeforeRun: () => false },
    "@/now": now,
    "@/paneView": { answerLabel: (c: string) => c, askApproval: () => null, shortAsker: () => "Claude" },
    "@/runtime": {
      authenticate: vi.fn(),
      fleet: { retry, retryInit, waitingSince: () => null, answer: vi.fn() },
      useApp: () => ({ hosts, ready: true, loadError: o.loadError ?? null, asked: [], lastView: o.lastView ?? null, settings: {} }),
    },
    "@/stores": { replacedPairing: () => false },
    "../../modules/rift-keys": { dismissKeyboard },
    "@/ui/AskOptions": { AskChoices: "AskChoices" },
    "@/ui/Button": { Button: "Button" },
    "@/ui/CloseX": { CloseX: "CloseX" },
    "@/ui/connStatus": connStatus,
    "@/ui/RefusedPill": { RefusedPill: "RefusedPill" },
    "@/ui/Field": { Field: "Field" },
    "@/ui/format": format,
    "@/ui/hostDot": hostDot,
    "@/ui/Icon": { Icon: "Icon" },
    "@/ui/newTab": { canNewTab: () => true },
    "@/ui/Notice": { ErrorText: "ErrorText" },
    "@/ui/Rows": { Segmented: "Segmented" },
    "@/ui/Screen": { headerTop: () => 54, useOnSide: () => false },
    "@/ui/Splash": { TitleMark: "TitleMark" },
    "@/ui/StatusMark": { KIND_COLOR: { needs: "warning", working: "accent", failed: "error", idle: "success" }, StatusMark: "StatusMark" },
    "@/ui/theme": uiDeps("ios")["./theme"],
    "@/ui/useClose": { useClose: () => closeShell },
    "@/ui/useNow": { useNow: () => NOW },
    "@/ui/useToast": { Toast: "Toast", TOAST_MS: 1600 },
  });
  const edit = (s: string) => s.replace('const [query, setQuery] = useState("");', `const [query, setQuery] = useState(${JSON.stringify(o.query ?? "")});`);
  const { Home } = load("ui/Home.tsx", deps, edit) as { Home: () => unknown };
  const tree = render({ type: Home, props: { children: [] } });
  const list = findAll(tree, (n) => n.type === "FlashList")[0];
  const props = (list?.props ?? {}) as unknown as { data: TabRow[]; renderItem: (a: { item: TabRow; index: number }) => unknown; ListHeaderComponent: unknown; ListEmptyComponent: unknown };
  const header = list ? render(props.ListHeaderComponent) : null;
  const cards = list ? props.data.map((item, index) => render(props.renderItem({ item, index }))) : [];
  const empty = list ? render(props.ListEmptyComponent) : null;
  return { tree, header, cards, empty, router, retry, retryInit, closeShell, focusEffects, dismissKeyboard };
};
const segments = (header: unknown) => findAll(header, (n) => n.type === "Segmented")[0]?.props.options as { value: string; label: string; spoken: string }[] | undefined;

describe("Home at 4 tabs (the Home render)", () => {
  const h = homePage({ lastView: { host: "mbp", pane: 4 } });

  it("no top bar: Rift’s mark and the title Tabs pinned over the list, the gear to Settings", () => {
    // pinned: outside the scrolling list, so the range in view stays on screen
    expect(findAll(h.header, (n) => n.type === "TitleMark")).toHaveLength(0);
    const title = findAll(h.tree, (n) => n.type === "View" && findAll(n, (m) => m.type === "TitleMark").length > 0).at(-1)!;
    expect(flat(title.props.style)).toMatchObject({ flexDirection: "row", alignItems: "center", gap: 8 });
    expect(findAll(title, (n) => n.type === "Text" && n.props.accessibilityRole === "header").map(textOf)).toEqual(["Tabs"]);
    const gear = findAll(h.tree, (n) => n.props.accessibilityLabel === "Settings")[0]!;
    expect(flat(gear.props.style)).toMatchObject({ width: 36, height: 36, borderRadius: 18 });
    (gear.props.onPress as () => void)();
    expect(h.router.push).toHaveBeenCalledWith("/settings");
    expect(findAll(h.tree, (n) => n.type === "SheetHeader" || n.type === "PageHeader")).toHaveLength(0);
  });

  it("the computer's card: its name, how it is reached with its tabs, +1 other computer; a tap opens Computers", () => {
    const card = findAll(h.header, (n) => n.props.accessibilityHint === "Opens Computers")[0]!;
    expect(String(card.props.accessibilityLabel)).toMatch(/^MacBook Pro, This network.* 4 tabs, \+1 other computer$/);
    (card.props.onPress as () => void)();
    expect(h.router.push).toHaveBeenCalledWith({ pathname: "/computers", params: { key: "mbp" } });
  });

  it("the filter: All with its number, the others their mark and number (tight on a phone), each said in words", () => {
    expect(segments(h.header)!.map((x) => x.label)).toEqual(["All 4", "1", "1", "1"]);
    expect(segments(h.header)!.map((x) => x.spoken)).toEqual(["All, 4", "Needs you, 1", "Working, 1", "Failed, 1"]);
    expect(segments(homePage({ width: 1024 }).header)!.map((x) => x.label)).toEqual(["All 4", "Needs you 1", "Working 1", "Failed 1"]);
  });

  it("the Needs-you card over the grid: the tab and its folder, Open, Claude's options", () => {
    const needs = findAll(h.header, (n) => n.props.accessibilityLabel === "Needs you: project2")[0]!;
    expect(flat(needs.props.style).backgroundColor).toBe(stubColors.askGround);
    expect(findAll(needs, (n) => n.type === "Text").map(textOf)).toEqual(expect.arrayContaining(["Needs you", "project2 · ~/code/project2"]));
    expect(findAll(needs, (n) => n.type === "AskChoices")).toHaveLength(1);
    (findAll(needs, (n) => n.props.accessibilityLabel === "Open project2")[0]!.props.onPress as () => void)();
    expect(h.router.push).toHaveBeenCalledWith({ pathname: "/host/[key]/pane/[id]", params: { key: "mbp", id: "5" } });
  });

  it("two columns of live cards: three mono lines, the state's dot, name, folder, ×; the last one open outlined", () => {
    expect(h.cards).toHaveLength(4);
    const labels = h.cards.map((c) => String(findAll(c, (n) => n.props.accessibilityHint === "Opens it")[0]!.props.accessibilityLabel).split(",")[0]);
    expect(labels).toEqual(["dev server", "api", "project1", "project2"]);
    const lines = findAll(h.cards[0], (n) => n.type === "Text" && n.props.maxFontSizeMultiplier === 1);
    expect(lines).toHaveLength(3);
    expect(lines.map(textOf)).toEqual(["~/code/web ❯ pnpm dev", "✓ done", ""]);
    const card = (i: number) => findAll(h.cards[i], (n) => n.props.accessibilityHint === "Opens it")[0]!;
    expect(flat(card(2).props.style)).toMatchObject({ backgroundColor: stubColors.tints.selected, borderColor: stubColors.accent, borderWidth: 2 });
    expect(flat(card(0).props.style).borderColor).not.toBe(stubColors.accent);
    expect(h.cards.map((c) => findAll(c, (n) => n.type === "CloseX").length)).toEqual([1, 1, 1, 1]);
    (findAll(h.cards[1], (n) => n.type === "CloseX")[0]!.props.onPress as () => void)();
    expect(h.closeShell).toHaveBeenCalledWith(2, "tab");
    (card(1).props.onPress as () => void)();
    expect(h.router.push).toHaveBeenCalledWith({ pathname: "/host/[key]/pane/[id]", params: { key: "mbp", id: "2" } });
  });

  it("the dock: the search and the round +, to the New tab sheet", () => {
    expect(findAll(h.tree, (n) => n.type === "Field")[0]!.props.label).toBe("Find a tab or run a command");
    const plus = findAll(h.tree, (n) => n.props.accessibilityLabel === "New tab")[0]!;
    expect(flat(plus.props.style)).toMatchObject({ width: 46, height: 46, borderRadius: 23, backgroundColor: stubColors.accent });
    (plus.props.onPress as () => void)();
    expect(h.router.push).toHaveBeenCalledWith({ pathname: "/new", params: { key: "mbp", from: "home" } });
  });

  it("Return in the search: opens the first match, else runs it in a new tab", () => {
    const found = homePage({ query: "api" });
    (findAll(found.tree, (n) => n.type === "Field")[0]!.props.onSubmitEditing as () => void)();
    expect(found.router.push).toHaveBeenCalledWith({ pathname: "/host/[key]/pane/[id]", params: { key: "mbp", id: "2" } });
    const run = homePage({ query: "pnpm build" });
    expect(run.cards).toHaveLength(0);
    expect(findAll(run.empty, (n) => n.type === "Text").map(textOf)).toEqual(["No tab matches", "Press Return to run “pnpm build” in a new tab."]);
    (findAll(run.tree, (n) => n.type === "Field")[0]!.props.onSubmitEditing as () => void)();
    expect(run.router.push).toHaveBeenCalledWith({ pathname: "/new", params: { key: "mbp", from: "home", run: "pnpm build" } });
  });
});

describe("Home at 1 and 100 tabs (the Home 100 render)", () => {
  it("1 tab: All 1, no question, one card", () => {
    const h = homePage({ hosts: [host("mbp", "MacBook Pro", conn(), [tab(0, "project1", [pane(1, { last_command: "ls", last_exit: 0 })])])] });
    expect(segments(h.header)!.map((x) => x.label)).toEqual(["All 1", "0", "0", "0"]);
    expect(findAll(h.header, (n) => String(n.props.accessibilityLabel ?? "").startsWith("Needs you:"))).toHaveLength(0);
    expect(h.cards).toHaveLength(1);
    expect(findAll(h.header, (n) => n.props.accessibilityHint === "Opens Computers")[0]!.props.accessibilityLabel).not.toContain("other computer");
  });

  it("100 tabs: icons and numbers that add up to All, one question and 11 more need you ›, 100 cards", () => {
    const h = homePage({ hosts: [host("mbp", "MacBook Pro", conn(), many(100))] });
    const seg = segments(h.header)!;
    expect(seg[0]!.label).toBe("All 100");
    const m = homeModel(host("mbp", "MacBook Pro", conn(), many(100)), ctx, { filter: "all", query: "" });
    expect(seg.slice(1).map((x) => Number(x.label))).toEqual([m.counts.needs, m.counts.working, m.counts.failed]);
    expect(m.counts.needs + m.counts.working + m.counts.failed + m.counts.idle).toBe(100);
    expect(findAll(h.header, (n) => String(n.props.accessibilityLabel ?? "").startsWith("Needs you:"))).toHaveLength(1);
    expect(findAll(h.header, (n) => n.type === "Text").map(textOf)).toContain("11 more need you ›");
    expect(h.cards).toHaveLength(100);
  });

  it("an unreachable computer: its card says why with Try again, no filter, no cards", () => {
    const h = homePage({ hosts: [board()[0]!] });
    expect(segments(h.header)).toBeUndefined();
    const again = findAll(h.header, (n) => n.type === "Button" && n.props.label === "Try again")[0]!;
    expect(again.props.accessibilityLabel).toBe("Try again to reach Mac mini");
    (again.props.onPress as () => void)();
    expect(h.retry).toHaveBeenCalledWith("mini");
    expect(h.cards).toHaveLength(0);
  });

  it("the keychain could not be read: the title, why, and the primary Try again", () => {
    const h = homePage({ loadError: "locked" });
    const again = findAll(h.tree, (n) => n.type === "Button" && n.props.label === "Try again")[0]!;
    expect(again.props.variant).toBe("primary");
    (again.props.onPress as () => void)();
    expect(h.retryInit).toHaveBeenCalled();
  });
});

// --- every old entry point lands in the sheet --------------------------------------------------------

describe("old entry points land on Home or the Tabs sheet", () => {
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
    const root = (hosts: object[], lastView: object | null, ready = true) => {
      const deps = {
        react: { ...react, useEffect: (fn: () => void) => fn() },
        "react-native": { View: "View" },
        "@/ui/theme": { useColors: () => ({ bg: "#050505" }) },
        "expo-router": { useRouter: () => ({ push }), usePathname: () => "/" },
        "@/runtime": { useApp: () => ({ ready, loadError: null, hosts, lastView }) },
        "@/stores": { replacedPairing: () => false, restoreTarget: (l: object | null) => l },
        "@/ui/AllTabs": { AllTabs: "AllTabs" },
        "@/ui/FirstRun": { FirstRun: "FirstRun" },
      };
      const { default: Root } = load("app/index.tsx", deps) as { default: () => Node };
      return Root();
    };
    expect(root([], null)).toMatchObject({ type: "FirstRun" });
    expect(push).not.toHaveBeenCalled();
    // the pairings still being read: the ground alone, never All tabs with "0 computers" before first run
    expect(root([], null, false)).toMatchObject({ type: "View", props: { style: { backgroundColor: "#050505" } } });
    expect(root([{ record: { key: "mbp" } }], { host: "mbp", pane: 7 })).toMatchObject({ type: "AllTabs", props: { mode: "page" } });
    expect(push).toHaveBeenCalledWith({ pathname: "/host/[key]/pane/[id]", params: { key: "mbp", id: "7", restored: "1" } });
  });

  it("a pane's link stays rift://host/<key>/pane/<id>, routed as it is", () => {
    expect(paneLink("mbp", 7)).toBe("rift://host/mbp/pane/7");
    expect(redirectSystemPath({ path: "/host/mbp/pane/7", initial: true })).toBe("/host/mbp/pane/7");
  });
});

// --- Computers (the IdComputers board), from the sheet's foot ---------------------------------------

describe("Computers page (R1, the Stitch Computers render): every computer, ✓ on the current, Add a computer at the foot", () => {
  const make = (key: string | undefined, below: object | null = null, last: Record<string, number> = {}) => {
    const router = { push: vi.fn(), back: vi.fn(), dismiss: vi.fn(), dismissTo: vi.fn(), replace: vi.fn(), canGoBack: () => true };
    const nav = { getState: () => ({ routes: [...(below ? [below] : []), { name: "computers" }] }) };
    const retry = vi.fn();
    const opened: unknown[] = [];
    const deps = uiDeps("ios", {
      "expo-router": { useRouter: () => router, useNavigation: () => nav, useLocalSearchParams: () => ({ key }) },
      "@/computers": computers,
      "@/ui/needYou": needYouMod,
      "@/runtime": { fleet: { retry }, useApp: () => ({ hosts: board(), asked: [] }) },
      "@/stores": { replacedPairing: () => false },
      "@/ui/Button": { Button: "Button" },
      "@/ui/connStatus": connStatus,
      "@/ui/RefusedPill": { RefusedPill: "RefusedPill" },
      "@/ui/format": format,
      "@/ui/hostDot": hostDot,
      "@/ui/hostPanes": { hostPanes: { get: (k: string) => last[k] } },
      "@/ui/Icon": { Icon: "Icon" },
      "@/ui/openOnTop": { openOnTop: (_r: unknown, to: unknown) => opened.push(to) },
      "@/ui/Rows": { CHEVRON: 14, PageGroup: "PageGroup", RowCard: "RowCard", SettingsPage: "SettingsPage" },
      "@/ui/theme": uiDeps("ios")["./theme"],
      "@/ui/useNow": { useNow: () => NOW },
    });
    const { default: Computers } = load("app/computers.tsx", deps) as { default: () => unknown };
    return { tree: render({ type: Computers, props: { children: [] } }), router, retry, opened };
  };
  const rows = (tree: unknown) => findAll(tree, (n) => n.type === "Pressable" && String(n.props.accessibilityHint ?? "").startsWith("Opens its last pane"));

  it("each computer: its name, the needs-you badge, how it is reached with its round trip and tabs; ✓ on the current only", () => {
    const { tree } = make("mbp");
    expect(rows(tree).map((n) => n.props.accessibilityLabel)).toEqual(["Mac mini, Can’t reach it · last seen 2 h ago", "MacBook Pro, 1 needs you, This network · 4 tabs, on screen"]);
    const cards = findAll(tree, (n) => n.type === "RowCard");
    expect(cards.map((c) => !!c.props.selected)).toEqual([false, true]);
    expect(findAll(cards[1]!, (n) => n.type === "Icon").map((n) => n.props.name)).toEqual(["check"]);
    // the badge: a full pill in the caution's tint, its words capped (a fixed-height pill)
    const badge = findAll(cards[1]!, (n) => n.type === "Text" && textOf(n) === "1 needs you")[0]!;
    expect(badge.props.maxFontSizeMultiplier).toBe(1.35);
    expect(flat(badge.props.style)).toMatchObject({ fontFamily: "mono", color: stubColors.warning });
  });

  it("Try again for the one it cannot reach, in place of its ›", () => {
    const { tree, retry } = make("mbp");
    const again = findAll(tree, (n) => n.type === "Button" && n.props.label === "Try again");
    expect(again.map((n) => n.props.accessibilityLabel)).toEqual(["Try again to reach Mac mini"]);
    (again[0]!.props.onPress as () => void)();
    expect(retry).toHaveBeenCalledWith("mini");
  });

  it("Add a computer: the one primary, pinned at the foot, to the camera", () => {
    const { tree, router } = make("mbp");
    const page = findAll(tree, (n) => n.type === "SettingsPage")[0]!;
    expect(page.props.title).toBe("Computers");
    const add = page.props.footer as Node;
    expect(add.props).toMatchObject({ label: "Add a computer", variant: "primary" });
    expect(findAll(tree, (n) => n.type === "Button" && n.props.variant === "primary")).toHaveLength(0);
    (add.props.onPress as () => void)();
    expect(router.push).toHaveBeenCalledWith("/scan");
  });

  it("a tap switches to that computer's last pane; gone, its active pane; a long press opens its page", () => {
    const { tree, opened, router } = make(undefined, null, { mbp: 4 });
    (rows(tree)[1]!.props.onPress as () => void)();
    expect(opened.at(-1)).toEqual({ pathname: "/host/[key]/pane/[id]", params: { key: "mbp", id: "4" } });
    const gone = make(undefined, null, { mbp: 99 });
    (rows(gone.tree)[1]!.props.onPress as () => void)();
    expect(gone.opened.at(-1)).toEqual({ pathname: "/host/[key]/pane/[id]", params: { key: "mbp", id: "1" } });
    // offline: its tabs unknown, it reopens on the pane remembered
    const offline = make(undefined, null, { mini: 7 });
    (rows(offline.tree)[0]!.props.onPress as () => void)();
    expect(offline.opened.at(-1)).toEqual({ pathname: "/host/[key]/pane/[id]", params: { key: "mini", id: "7" } });
    (rows(tree)[1]!.props.onLongPress as () => void)();
    expect(router.push).toHaveBeenCalledWith({ pathname: "/computer", params: { key: "mbp" } });
  });

  it("opened over that very pane: back to it, never a second copy", () => {
    const { tree, router, opened } = make("mbp", { name: "host/[key]/pane/[id]", params: { key: "mbp", id: "4" } }, { mbp: 4 });
    (rows(tree)[1]!.props.onPress as () => void)();
    expect(router.back).toHaveBeenCalled();
    expect(opened).toHaveLength(0);
  });
});

// sweep C: leaving the list kept the query and, back on it, iOS raised the keyboard again
describe("leaving Home or the Tabs sheet ends the search", () => {
  it("on leaving: the query is cleared and the keyboard put away (no keyboard on the way back)", () => {
    for (const t of [sheet(), homePage()]) {
      expect(t.focusEffects).toHaveLength(1);
      const cleanup = t.focusEffects[0]!() as () => void;
      expect(t.dismissKeyboard).not.toHaveBeenCalled();
      cleanup();
      expect(t.dismissKeyboard).toHaveBeenCalledTimes(1);
    }
    for (const f of ["AllTabs", "Home"]) {
      const src = readFileSync(new URL(`../src/ui/${f}.tsx`, import.meta.url), "utf8");
      expect(src, f).toMatch(/\(\) => \(\) => \{\s*setQuery\(""\);\s*dismissKeyboard\(\);/);
    }
  });
});

// sweep B/C: a split pane with no program read "Pane 2: pane 2" (the class "a screen-reader label says a part twice")
describe("a pane named for its place is said once", () => {
  it("Pane 1, Pane 2 (not Pane 2: pane 2); a program's name still follows", () => {
    const t = sheet({ hosts: [host("h", "h", conn(), [tab(0, "x", [pane(1), pane(2)])])], params: { key: "h", pane: "1" } });
    const labels = findAll(t.items, (n) => String(n.props.accessibilityLabel ?? "").startsWith("Pane ")).map((n) => n.props.accessibilityLabel);
    expect(labels.length).toBe(2);
    for (const l of labels) expect(l).toMatch(/^Pane [12](, on screen)?$/);
  });
});
