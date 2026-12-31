import { readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import * as allTabsModel from "../src/allTabs";
import { homeHost, homeModel, peekLines, previewLines, rowDetail, type HomeFilter } from "../src/allTabs";
import * as chips from "../src/chips";
import * as computers from "../src/computers";
import type { HostView } from "../src/fleet";
import { lastTabsOf, rememberedWindows } from "../src/lastTabs";
import * as now from "../src/now";
import type { TabRow } from "../src/now";
import * as paneView from "../src/paneView";
import type { Waiting } from "../src/protocol/types";
import { SWIPE_WIDTH, swipeEnd, swipeOffset } from "../src/swipe";
import * as connStatus from "../src/ui/connStatus";
import * as format from "../src/ui/format";
import * as hostDot from "../src/ui/hostDot";
import { ask, board, conn, ctx, host, many, mbpOf, NOW, pane, tab, UNREACHABLE, working } from "./helpers/hosts";
import { findAll, flat, load, react, render, textOf, uiDeps, type Node } from "./helpers/render";
import { stubColors } from "./helpers/themeStub";

// Home: one computer's tabs, as a list or a grid, at 0, 1, 4, 5, 30 and 100 tabs.

const model = (n: HostView | null, filter: HomeFilter = "all", query = "") => homeModel(n, ctx, { filter, query });
const titles = (rows: readonly TabRow[]) => rows.map((r) => r.title);

describe("Home's tabs: what waits first, then what failed, then the rest in the computer's order", () => {
  it("4 tabs: every state counted once, the question and the failure on top", () => {
    const m = model(mbpOf(board()));
    expect(m.counts).toEqual({ all: 4, needs: 1, working: 1, failed: 1, idle: 1 });
    expect(titles(m.rows)).toEqual(["project2", "api", "dev server", "project1"]);
    expect(m.compact).toBe(false);
  });

  it("1, 5, 30 and 100 tabs: none is lost, one-line rows from nine on", () => {
    for (const n of [1, 5, 30, 100]) {
      const m = model(host("h", "h", conn(), many(n)));
      expect(m.counts.needs + m.counts.working + m.counts.failed + m.counts.idle, String(n)).toBe(n);
      expect(new Set(titles(m.rows)).size).toBe(n);
      expect([m.compact, m.roomy], String(n)).toEqual([n >= 9, n <= 4]);
      const kinds = m.rows.map((r) => ({ needs: 0, failed: 1, working: 2, idle: 2 })[r.kind]);
      expect(kinds).toEqual([...kinds].sort());
    }
  });

  it("a filter, a search, an unreachable computer, none", () => {
    const h = host("h", "h", conn(), many(100));
    expect(model(h, "needs").rows).toHaveLength(12);
    expect(model(h, "idle").rows.every((r) => r.kind === "idle")).toBe(true);
    // a search keeps the rows' size: the list does not change shape under the typing
    expect([titles(model(h, "all", "project12").rows), model(h, "all", "project12").compact]).toEqual([["project12"], true]);
    expect(model(null).rows).toEqual([]);
    // away: its last tabs, with no state (a filter or a search still holds)
    const away = model({ ...host("h", "h", UNREACHABLE, []), remembered: h.windows.map((w) => ({ ...w, tabs: w.tabs.slice(0, 5) })) });
    expect([away.rows.length, away.last]).toEqual([5, true]);
    expect(model(host("h", "h", UNREACHABLE, [])).rows).toEqual([]);
  });

  it("the computer it shows: the last one open, else the first reached, else the first paired", () => {
    const hosts = board();
    expect(homeHost(hosts, "mini")?.record.key).toBe("mini");
    expect(homeHost(hosts, null)?.record.key).toBe("mbp");
    expect(homeHost([hosts[0]!], "gone")?.record.key).toBe("mini");
    expect(homeHost([], null)).toBeNull();
  });
});

describe("what a row says", () => {
  const rowsOf = (tabs: ReturnType<typeof tab>[]) => model(host("h", "h", conn(), tabs)).rows;
  const saidOf = (r: TabRow, rows: TabRow[], home: string | null) => {
    const d = rowDetail(r, rows, home);
    return [d.place, d.text].filter(Boolean).join(" · ");
  };
  const words = (r: TabRow, max: number) => previewLines(r, max, "/Users/me").map((l) => l.map((x) => `${x.text}|${x.tone}`).join(" "));

  it("a command that runs or ran last, what failed, an agent without a session name; the pane count of a split tab", () => {
    const rows = rowsOf([
      tab(0, "a", [pane(1, { last_command: "ls", last_exit: 0 })]),
      tab(1, "b", [pane(2, { job: "node", last_command: "npm run dev" })]),
      tab(2, "c", [pane(3, working("Reading"))]),
      tab(3, "d", [pane(4, { job: "cargo", last_command: "cargo watch" }), pane(5)]),
      tab(4, "e", [pane(6, { last_command: "cargo test", last_exit: 101 })]),
    ]);
    const said = Object.fromEntries(rows.map((r) => [r.title, saidOf(r, rows, null)]));
    expect(said).toEqual({ a: "ls", b: "npm run dev", c: "Claude", d: "2 panes · cargo watch", e: "cargo test · exit 101" });
  });

  it("two tabs of one name say their folders; one of a kind does not", () => {
    const rows = rowsOf([tab(0, "api", [pane(1, { cwd: "/Users/me/a/api" })]), tab(1, "api", [pane(2, { cwd: "/Users/me/b/api" })]), tab(2, "web", [pane(3, { cwd: "/Users/me/web" })])]);
    expect(rows.map((r) => saidOf(r, rows, "/Users/me"))).toEqual(["~/a/api · shell", "~/b/api · shell", "shell"]);
  });

  it("an agent says its session, and its question while it asks; both as words, a command as code", () => {
    const claude = { job: "claude", last_command: "claude" };
    const rows = rowsOf([
      tab(0, "a", [pane(1, { ...claude, running: { started: 1, line: "❯ ", title: "Fix the race", idle: true, agent: true } })]),
      tab(1, "b", [pane(2, { ...claude, running: { started: 1, line: "", title: "Fix the race", agent: true }, waiting: ask("Allow edit?\nmore") })]),
      tab(2, "c", [pane(3, { job: "node", last_command: "npm run dev" })]),
    ]);
    expect(Object.fromEntries(rows.map((r) => [r.title, rowDetail(r, rows, null)]))).toEqual({
      a: { place: null, text: "Fix the race", words: true },
      b: { place: null, text: "Allow edit?", words: true },
      c: { place: null, text: "npm run dev", words: false },
    });
  });

  it("the last output: a question's answers, a program's last line; never an agent's own input line, a failure or a resting shell", () => {
    const peek = (p: object) => peekLines(rowsOf([tab(0, "p", [pane(1, p)])])[0]!).map((l) => l.map((x) => x.text).join(""));
    const claude = (line: string, title = "Fix") => ({ job: "claude", last_command: "claude", running: { started: 1, line, title, agent: true } });
    for (const junk of ["", "❯ ", "❯ Try a question", "> ", "│ >                │", "╰──────╯", "⏵⏵ auto mode on", "──────", "***"]) expect(peek(claude(junk)), junk).toEqual([]);
    expect(peek(claude("Fix"))).toEqual([]);
    expect(peek(claude("Reading src/a.ts"))).toEqual(["● Reading src/a.ts"]);
    expect(peek({ job: "node", last_command: "npm run dev", running: { started: 1, line: "Local: http://localhost:5173/" } })).toEqual(["Local: http://localhost:5173/"]);
    expect(peek({ last_command: "cargo test", last_exit: 101 })).toEqual([]);
    expect(peek({ last_command: "ls", last_exit: 0 })).toEqual([]);
    const w: Waiting = { ...ask("Allow edit?"), numbered: true, context: ["one", "● Update(a.ts)", "Allow edit?"] };
    expect(peek({ ...claude(""), waiting: w })).toEqual(["● Update(a.ts)", "❯ 1. Yes  2. No"]);
  });

  it("how long: a command since it started; an agent only since this phone saw it begin, never since it was opened", () => {
    const old = NOW / 1000 - 3 * 3600;
    const rowAt = (p: object, at = NOW) => now.tabRow(host("h", "h", conn(), []), tab(0, "p", [pane(77, p)]), { ...ctx, now: at });
    expect(rowAt({ job: "node", last_command: "npm run dev", running: { started: old, line: "" } }).age).toBe("3h");
    const agent = { job: "claude", last_command: "claude", running: { started: old, line: "", title: "Fix", agent: true } };
    now.workingSince.clear();
    expect(rowAt(agent).age).toBe("");
    now.trackIdle(now.workingSince, now.seenIdle, [{ key: "h:77" }], [], NOW);
    now.trackIdle(now.workingSince, now.seenIdle, [], [{ key: "h:77" }], NOW);
    expect([rowAt(agent, NOW + 30_000).age, rowAt(agent, NOW + 4 * 60_000).age]).toEqual(["", "4m"]);
    now.workingSince.clear();
    now.seenIdle.clear();
  });

  it("a question: its first line, then its answers with the selector", () => {
    const w: Waiting = { ...ask("Allow edit to src/auth.ts?\nmore"), numbered: true, context: ["● Update(src/auth.ts)", "", "Allow edit to src/auth.ts?"] };
    const [r] = rowsOf([tab(0, "p", [pane(1, { job: "claude", last_command: "claude", waiting: w })])]);
    expect(words(r!, 1)).toEqual(["Allow edit to src/auth.ts?|yellow"]);
    expect(words(r!, 3)).toEqual(["Allow edit to src/auth.ts?|yellow", "❯ 1. Yes|cyan   2. No|ink"]);
    // the grid's five lines have room for what came before it, the question said once
    expect(words(r!, 5)).toEqual(["● Update(src/auth.ts)|ink", "Allow edit to src/auth.ts?|yellow", "❯ 1. Yes|cyan   2. No|ink"]);
  });

  it("a password prompt never shows more than its question", () => {
    const w = { kind: "password", prompt: "", choices: [], selected: 0, numbered: false, context: [] } as Waiting;
    const [r] = rowsOf([tab(0, "p", [pane(1, { job: "sudo", last_command: "sudo make", waiting: w })])]);
    expect(words(r!, 5)).toEqual(["Password:|yellow"]);
  });

  it("a failure: the command and its exit code, from the pane that failed", () => {
    const [r] = rowsOf([tab(0, "p", [pane(1, { last_command: "ls", last_exit: 0 }), pane(2, { last_command: "cargo test", last_exit: 101, cwd: "/Users/me/api" })])]);
    expect(words(r!, 1)).toEqual(["cargo test  |ink exit code 101|red"]);
    expect(words(r!, 5)).toEqual(["api |blue ❯ cargo test|ink", "exit code 101|red"]);
  });

  it("never an empty prompt: what ran last, an agent's session, or the folder of a shell that ran nothing", () => {
    const says = (p: object) => words(rowsOf([tab(0, "p", [pane(1, { cwd: "/Users/me/api", ...p })])])[0]!, 5);
    expect(says({ last_command: "ls", last_exit: 0 })).toEqual(["api |blue ❯ ls|ink"]);
    expect(says({})).toEqual(["~/api|blue"]);
    expect(says({ job: "agy", last_command: "agy", running: { started: 1, line: "> " } })).toEqual(["api |blue ❯ agy|ink"]);
    expect(says({ job: "claude", last_command: "claude", running: { started: 1, line: "❯ ", title: "Fix", idle: true, agent: true } })).toEqual(["● |ink Fix|ink"]);
    for (const h of board()) for (const r of model(h).rows) for (const l of previewLines(r, 5)) expect(l.map((x) => x.text).join("").trim()).not.toMatch(/❯$/);
  });

  it("never more lines than asked for", () => {
    for (const h of board()) for (const r of model(h).rows) for (const n of [0, 1, 3, 5]) expect(previewLines(r, n).length).toBeLessThanOrEqual(n);
  });
});

describe("a row slides left over Close", () => {
  it("follows the finger, stops a little past the button, and opens past half of it", () => {
    expect([swipeOffset(0, 40), swipeOffset(0, -50), swipeOffset(0, -400), swipeOffset(-SWIPE_WIDTH, 30)]).toEqual([0, -50, -128, -66]);
    expect([swipeEnd(0, -47), swipeEnd(0, -49), swipeEnd(-SWIPE_WIDTH, 40), swipeEnd(-SWIPE_WIDTH, 60)]).toEqual([false, true, true, false]);
  });
});

// --- the page ------------------------------------------------------------------------------------

const homePage = (o: { hosts?: HostView[]; query?: string; lastView?: object | null; loadError?: string; view?: "list" | "grid"; operate?: boolean; close?: boolean; open?: boolean; held?: TabRow; from?: object; newTab?: boolean; stacked?: boolean } = {}) => {
  const router = { push: vi.fn() };
  const fleet = { retry: vi.fn(), retryInit: vi.fn(), waitingSince: () => null, updateSettings: vi.fn(), refreshTabs: vi.fn(async () => {}), moveShell: vi.fn(async () => ({ ok: true })) };
  const focusEffects: (() => unknown)[] = [];
  const dismissKeyboard = vi.fn();
  const closeShell = vi.fn();
  const said = vi.fn();
  const hosts = o.hosts ?? board();
  const deps = uiDeps("ios", {
    react: { ...react, memo: (c: unknown) => c, useEffect: (fn: () => void) => void fn() },
    "react-native": { ...(uiDeps("ios")["react-native"] as object), Keyboard: { addListener: () => ({ remove() {} }) }, AccessibilityInfo: { announceForAccessibility: said } },
    "@shopify/flash-list": { FlashList: "FlashList" },
    "expo-router": { useRouter: () => router, useFocusEffect: (f: () => unknown) => void focusEffects.push(f) },
    "@/allTabs": allTabsModel,
    "@/chips": chips,
    "@/computers": computers,
    "@/fleet": { canOperate: () => o.operate ?? true, canClose: () => (o.operate ?? true) && (o.close ?? true), canMove: () => o.operate ?? true, hasFeature: () => o.open ?? true },
    "@/now": now,
    "@/haptics": { dragLift: vi.fn() },
    "@/paneView": paneView,
    "@/runtime": { fleet, useApp: () => ({ hosts, ready: true, loadError: o.loadError ?? null, asked: [], lastView: o.lastView ?? null, settings: { tabsView: o.view ?? "list" } }) },
    "@/stores": { replacedPairing: () => false },
    "../../modules/rift-keys": { dismissKeyboard },
    "@/ui/Button": { Button: "Button" },
    "@/ui/ConfirmSheet": { useConfirm: () => ({ ask: vi.fn(), sheet: null }) },
    "@/ui/connStatus": connStatus,
    "@/ui/Field": { Field: "Field" },
    "@/ui/FilterMenu": { FilterMenu: "FilterMenu" },
    "@/ui/format": format,
    "@/ui/hostDot": hostDot,
    "@/ui/Icon": { Icon: "Icon" },
    "@/ui/newTab": { canNewTab: () => o.newTab ?? true, canNewPane: () => (o.operate ?? true) && (o.newTab ?? true) },
    "@/ui/Notice": { ErrorText: "ErrorText" },
    "@/ui/ProgramMark": { ProgramMark: "ProgramMark", ProgramTile: "ProgramTile" },
    "@/ui/Screen": { headerTop: () => 55, useOnSide: () => false, IconButton: "IconButton" },
    "@/ui/Splash": { TitleMark: "TitleMark" },
    "@/ui/StatusMark": { KIND_COLOR: { needs: "warning", working: "success", failed: "error", idle: "textMuted" }, StatusMark: "StatusMark" },
    "@/ui/SwipeRow": { SwipeRow: (p: { children: (h: object) => unknown }) => ({ type: "SwipeRow", props: { ...p, children: [p.children({ accessibilityActions: [], onAccessibilityAction() {} })] } }) },
    "@/appActions": { onHomeFilter: () => () => {} },
    "@/ui/TabMenu": { TabMenu: "TabMenu" },
    "@/ui/UndoClose": { UndoClose: "UndoClose" },
    "@/ui/theme": { ...(uiDeps("ios")["./theme"] as object), useStacked: () => o.stacked ?? false },
    "@/ui/useClose": { useClose: () => closeShell },
    "@/ui/useNow": { useNow: () => NOW },
    "@/ui/useToast": { Toast: "Toast", TOAST_MS: 1600 },
  });
  deps["@/ui/useTabRefresh"] = load("ui/useTabRefresh.tsx", deps);
  const edit = (s: string) => s.replace('const [query, setQuery] = useState("");', `const [query, setQuery] = useState(${JSON.stringify(o.query ?? "")});`)
    .replace("from?: TileRect } | null>(null)", () => `from?: TileRect } | null>(${JSON.stringify(o.held ? { r: o.held, up: true, from: o.from } : null)} as never)`);
  const { Home } = load("ui/Home.tsx", deps, edit) as { Home: () => unknown };
  const tree = render({ type: Home, props: { children: [] } });
  const list = findAll(tree, (n) => n.type === "FlashList")[0];
  const props = (list?.props ?? {}) as unknown as { data: TabRow[]; numColumns: number; renderItem: (a: { item: TabRow; index: number }) => unknown; ListHeaderComponent: unknown; ListEmptyComponent: unknown };
  const rows = list ? props.data.map((item, index) => render(props.renderItem({ item, index }))) : [];
  return { tree, props, header: list ? render(props.ListHeaderComponent) : null, empty: list ? render(props.ListEmptyComponent) : null, rows, router, fleet, closeShell, said, focusEffects, dismissKeyboard };
};
const entry = (n: unknown) => findAll(n, (x) => x.props.accessibilityHint === "Opens it. Hold for more")[0]!;
const texts = (n: unknown) => findAll(n, (x) => x.type === "Text").map(textOf);
const press = (n: Node | undefined) => (n!.props.onPress as () => void)();
const named = (tree: unknown, label: string | RegExp) => findAll(tree, (n) => (typeof label === "string" ? n.props.accessibilityLabel === label || n.props.label === label : label.test(String(n.props.accessibilityLabel ?? ""))))[0];

describe("Home, the list", () => {
  const h = homePage({ lastView: { host: "mbp", pane: 4 } });

  it("the mark, Tabs, the computer and Settings in the header", () => {
    expect(findAll(h.tree, (n) => n.type === "TitleMark")).toHaveLength(1);
    press(named(h.tree, "Settings"));
    expect(h.router.push).toHaveBeenCalledWith("/settings");
    const computer = named(h.tree, /^MacBook Pro/)!;
    expect(computer.props.accessibilityLabel).toBe("MacBook Pro, connected, 1 other computer");
    press(computer);
    expect(h.router.push).toHaveBeenCalledWith({ pathname: "/switch-computer", params: { key: "mbp" } });
    // the arrow says it opens: the filter's
    expect(findAll(computer, (n) => n.type === "Icon").map((n) => n.props.name)).toEqual(["computer", "chevronDown"]);
    expect(computer.props.accessibilityState).toEqual({ expanded: false });
  });

  it("every row says what it is doing and its state; the question shows its answers", () => {
    expect(h.rows.map((r) => String(entry(r).props.accessibilityLabel).split(",")[0])).toEqual(["project2", "api", "dev server", "project1"]);
    expect(texts(h.rows[0])).toEqual(expect.arrayContaining(["project2", "Waiting", "Create file docs/json.md?"]));
    expect(texts(h.rows[1])).toEqual(expect.arrayContaining(["Failed", "pnpm test --run · exit 1"]));
    expect(findAll(h.rows, (n) => n.type === "ProgramTile")).toHaveLength(4);
    expect(findAll(h.rows[0], (n) => n.type === "StatusMark")[0]!.props.kind).toBe("needs");
    // a resting tab has no mark: its word says it
    expect(findAll(h.rows[2], (n) => n.type === "StatusMark")).toHaveLength(0);
    expect(texts(h.rows[2])).toContainEqual(expect.stringMatching(/^Idle/));
    expect(entry(h.rows[0]).props.accessibilityLabel).toContain("Create file docs/json.md?");
  });

  it("the tab open last stands on the sheet's ground, with no outline", () => {
    expect(flat(entry(h.rows[3]).props.style)).toMatchObject({ backgroundColor: stubColors.sheet });
    expect(flat(entry(h.rows[3]).props.style).borderWidth).toBeUndefined();
    expect(flat(entry(h.rows[0]).props.style).backgroundColor).toBe(stubColors.bg);
  });

  it("a tap opens; the swipe's Close closes; a view-only device cannot close", () => {
    press(entry(h.rows[1]));
    expect(h.router.push).toHaveBeenCalledWith({ pathname: "/host/[key]/pane/[id]", params: { key: "mbp", id: "2" } });
    const swipe = findAll(h.rows[1], (n) => n.type === "SwipeRow")[0]!;
    (swipe.props.onClose as () => void)();
    // Undo stands behind it, so a swipe asks nothing itself (useClose asks for a running command)
    expect(h.closeShell.mock.calls).toEqual([[2, "tab"]]);
    const view = homePage({ operate: false });
    expect(findAll(view.rows[1], (n) => n.type === "SwipeRow")[0]!.props.enabled).toBe(false);
  });

  // the HigHoldNew board: a hold shows the tab and its actions, and never closes by itself
  const items = (o: Parameters<typeof homePage>[0]) => {
    const row = homePage(o).props.data[(o as { at?: number }).at ?? 1]!;
    const page = homePage({ ...o, held: row });
    const menu = findAll(page.tree, (n) => n.type === "TabMenu")[0]!;
    return { page, row, menu: menu.props, items: menu.props.items as { label: string; destructive?: boolean; onPress?: () => void }[] };
  };

  it("a hold: the menu, never a close; the same from a screen reader's actions, in the list and the grid", () => {
    for (const view of ["list", "grid"] as const) {
      const p = homePage({ view });
      const e = entry(p.rows[1]);
      (e.props.onLongPress as () => void)();
      expect(p.closeShell).not.toHaveBeenCalled();
      expect((e.props.accessibilityActions as { name: string }[]).map((a) => a.name)).toContain("more");
    }
  });

  it("the menu: Open, Split Pane, Move Up, Move Down, then Close Tab, last and red", () => {
    const m = items({ at: 3 } as never);
    expect(m.menu.title).toBe(m.row.title);
    expect(m.items.map((i) => [i.label, !!i.destructive])).toEqual([["Open", false], ["Split Pane", false], ["Move Up", false], ["Move Down", false], ["Close Tab", true]]);
    m.items[0]!.onPress!();
    expect(m.page.router.push).toHaveBeenCalledWith({ pathname: "/host/[key]/pane/[id]", params: { key: "mbp", id: String(m.row.pane) } });
    m.items[1]!.onPress!();
    expect(m.page.router.push).toHaveBeenCalledWith({ pathname: "/new", params: { key: "mbp", pane: String(m.row.pane), mode: "split", from: "home" } });
    m.items[4]!.onPress!();
    expect(m.page.closeShell.mock.calls).toEqual([[m.row.pane, "tab"]]);
  });

  it("the grid: the held tile is its own preview, and the moves follow its reading order", async () => {
    const from = { x: 201, y: 190, width: 187, height: 160 };
    const hosts = [host("mbp", "MacBook Pro", conn(), many(30))];
    const idle = homePage({ hosts, view: "grid" }).props.data.filter((r) => r.kind === "idle" || r.kind === "working");
    // the first of its state: nothing before it, one after it
    const page = homePage({ hosts, view: "grid", held: idle[0], from });
    const { tile, items: list } = findAll(page.tree, (n) => n.type === "TabMenu")[0]!.props as unknown as { tile: { from: object; face: unknown }; items: { icon: string; label: string; onPress?: () => void }[] };
    expect(tile.from).toEqual(from);
    expect(texts(render(tile.face))).toContain(idle[0]!.title);
    expect(list.map((i) => i.label)).toEqual(["Open", "Split Pane", "Move Earlier", "Move Later", "Close Tab"]);
    expect(list.slice(2, 4).map((i) => i.icon)).toEqual(["arrowLeft", "arrowRight"]);
    expect(list[2]!.onPress).toBeUndefined();
    list[3]!.onPress!();
    await Promise.resolve();
    expect(page.fleet.moveShell).toHaveBeenCalledWith("mbp", idle[0]!.pane, "tab", idle[1]!.tab.index);
    expect(page.said.mock.calls.flat()).toContain(`${idle[0]!.title} moved later`);
    // the list keeps its card
    expect(findAll(homePage({ hosts, held: idle[0], from }).tree, (n) => n.type === "TabMenu")[0]!.props.tile).toBeUndefined();
  });

  it("the menu of a view-only device, and of a Rift without the close feature: what cannot be done is off", () => {
    expect(items({ operate: false }).items.map((i) => !!i.onPress)).toEqual([true, false, false, false, false]);
    expect(items({ close: false }).items.at(-1)!.onPress).toBeUndefined();
  });

  it("+ that cannot open a tab says why: view only, no tab to open beside, or a Rift too old", () => {
    const said = (o: object) => {
      const h = homePage({ newTab: false, ...o });
      press(named(h.tree, "New Tab"));
      expect(h.router.push).not.toHaveBeenCalled();
      return h.said.mock.calls.flat();
    };
    expect(said({ operate: false })).toEqual(["This device can only view"]);
    expect(said({})).toEqual([expect.stringMatching(/ has no tab to open one beside$/)]);
    expect(said({ open: false })).toEqual([expect.stringMatching(/^Update Rift on .* to open tabs$/)]);
  });

  it("the filter and the view; the view is kept in Settings", () => {
    expect(findAll(h.tree, (n) => n.type === "FilterMenu")[0]!.props.counts).toEqual({ all: 4, needs: 1, working: 1, failed: 1, idle: 1 });
    press(named(h.tree, "Grid view"));
    expect(h.fleet.updateSettings).toHaveBeenCalledWith({ tabsView: "grid" });
  });

  it("the foot: the search and the one accent +, 44 pt with the controls' corner", () => {
    const plus = named(h.tree, "New Tab")!;
    expect(flat(plus.props.style)).toMatchObject({ width: 44, height: 44, borderRadius: 8, backgroundColor: stubColors.accent });
    press(plus);
    expect(h.router.push).toHaveBeenCalledWith({ pathname: "/new", params: { key: "mbp", from: "home" } });
  });

  // the HigSearchNew board: Return in a field named Search never runs a command
  it("a search only searches: Return runs and opens nothing; its first row runs the words", () => {
    for (const query of ["api", "pnpm build"]) {
      const p = homePage({ query });
      const field = named(p.tree, "Search Tabs")!;
      expect(field.props.returnKeyType).toBe("search");
      (field.props.onSubmitEditing as () => void)();
      expect(p.router.push).not.toHaveBeenCalled();
      expect(p.dismissKeyboard).toHaveBeenCalled();
      press(named(p.header, `Run ${query} in a New Tab`));
      expect(p.router.push).toHaveBeenCalledWith({ pathname: "/new", params: { key: "mbp", from: "home", run: query } });
    }
    const none = homePage({ query: "pnpm build" });
    expect(none.rows).toHaveLength(0);
    expect(texts(none.empty)).toEqual(["No tab matches “pnpm build”."]);
    expect(named(none.empty, "Clear Search")).toBeDefined();
    // a view-only device runs nothing
    expect(named(homePage({ query: "api", operate: false }).header, "Run api in a New Tab")).toBeUndefined();
  });
});

describe("Home at other sizes", () => {
  it("the grid: two columns of small screens, the open tab on a lighter ground", () => {
    const g = homePage({ view: "grid", lastView: { host: "mbp", pane: 5 } });
    // a small screen's lines end at its bottom, as the terminal's do
    expect(findAll(g.rows[0], (n) => flat(n.props.style).height === 101).map((n) => flat(n.props.style).justifyContent)).toEqual(["flex-end"]);
    expect(g.props.numColumns).toBe(2);
    // the tab open last: the list's lighter ground, no word
    const ground = (n: Node) => flat(n.props.style).backgroundColor;
    expect(g.rows.slice(0, 2).map((r) => ground(entry(r)))).toEqual([stubColors.sheet, undefined]);
    expect(g.rows.flatMap((r) => texts(r))).not.toContain("Current");
    expect((entry(g.rows[1]).props.accessibilityActions as object[]).length).toBe(2);
  });

  it("no tab: how to open one, and no filter over nothing", () => {
    const none = homePage({ hosts: [host("mbp", "MacBook Pro", conn(), [])] });
    expect(texts(none.empty)).toEqual(["No tabs open", "Tap + for a new tab on MacBook Pro, or type a command below and tap Run."]);
    expect(findAll(none.tree, (n) => n.type === "FilterMenu")).toHaveLength(0);
  });

  it("100 tabs: one line each", () => {
    const h = homePage({ hosts: [host("mbp", "MacBook Pro", conn(), many(100))] });
    expect(h.rows).toHaveLength(100);
    expect(flat(entry(h.rows[99]).props.style).minHeight).toBe(44);
  });

  it("an unreachable computer: why, Try again, and no list; + says it is offline", () => {
    const away = homePage({ hosts: [{ ...board()[0]!, windows: [] }] });
    expect(texts(away.tree)).toEqual(expect.arrayContaining(["Mac mini is offline", "Last seen 2 h ago. Your tabs keep running there and come back when it connects."]));
    press(named(away.tree, "Try Again"));
    expect(away.fleet.retry).toHaveBeenCalledWith("mini");
    expect(away.rows).toHaveLength(0);
    press(named(away.tree, "New Tab"));
    expect(away.router.push).not.toHaveBeenCalled();
  });

  // the HigLaunchNew board: the last tabs, under who does not answer and since when
  it("an unreachable computer whose tabs are known: a row says so with Try Again, over its tabs without states", () => {
    const h = host("mbp", "MacBook Pro", UNREACHABLE, []);
    const p = homePage({ hosts: [{ ...h, remembered: host("x", "x", conn(), many(20)).windows }] });
    expect(texts(p.tree)).toEqual(expect.arrayContaining([expect.stringMatching(/^MacBook Pro does not answer$/), expect.stringMatching(/^Last seen .* ago$/)]));
    expect(p.rows).toHaveLength(20);
    expect(findAll(p.rows, (n) => n.type === "StatusMark")).toHaveLength(0);
    // a name alone stands on its tile's middle
    const leads = (rows: unknown) => findAll(rows, (n) => flat(n.props.style).flexDirection === "row" && flat(n.props.style).gap === 12).map((n) => flat(n.props.style).alignItems);
    const now = leads(homePage({ hosts: [host("mbp", "MacBook Pro", conn(), many(2))] }).rows);
    const known = leads(homePage({ hosts: [{ ...h, remembered: rememberedWindows(lastTabsOf(host("x", "x", conn(), many(2)).windows)) }] }).rows);
    expect(known).toContain("center");
    expect(new Set(now)).toEqual(new Set(["flex-start"]));
    press(named(p.tree, "Try Again"));
    expect(p.fleet.retry).toHaveBeenCalledWith("mbp");
    // the large text sizes: the row over it has the name, and Try Again stands under the words
    const big = homePage({ stacked: true, hosts: [{ ...h, remembered: host("x", "x", conn(), many(20)).windows }] }).tree;
    expect(texts(big)).toContain("Does not answer");
    const column = findAll(big, (n) => flat(n.props.style).flex === 1 && findAll(n.props.children, (x) => x.props.accessibilityLabel === "Try Again").length === 1 && textOf(n).startsWith("Does not answer"));
    expect(column.length).toBeGreaterThan(0);
    // one count, no filter by a state nobody knows
    const filter = findAll(p.tree, (n) => n.type === "FilterMenu")[0]!.props;
    expect([filter.value, filter.onChange]).toEqual(["all", undefined]);
    // the first try says that it connects; one after a failure keeps the row as it is
    const at = (attempt: number) => texts(homePage({ hosts: [{ ...h, conn: conn({ status: "connecting", attempt }), remembered: h.remembered ?? host("x", "x", conn(), many(2)).windows }] }).tree);
    expect(at(0)).toContain("Connecting to MacBook Pro");
    expect(at(0)).not.toContain("Try Again");
    expect(at(2)).toEqual(expect.arrayContaining(["MacBook Pro does not answer", "Try Again"]));
  });

  it("a pull asks the computer shown: on the list, the grid, no tabs and an offline computer; the title has the action", () => {
    const none = [host("mbp", "MacBook Pro", conn(), [])];
    for (const [o, key] of [[{}, "mbp"], [{ view: "grid" }, "mbp"], [{ hosts: none }, "mbp"], [{ hosts: [{ ...board()[0]!, windows: [] }] }, "mini"]] as const) {
      const h = homePage(o as Parameters<typeof homePage>[0]);
      const scrolls = findAll(h.tree, (n) => n.props.refreshControl !== undefined);
      expect(scrolls).toHaveLength(1);
      const control = (scrolls[0]!.props.refreshControl as Node).props;
      expect(control).toMatchObject({ refreshing: false, tintColor: stubColors.accent, colors: [stubColors.accent], progressBackgroundColor: stubColors.sheet });
      (control.onRefresh as () => void)();
      expect(h.fleet.refreshTabs.mock.calls).toEqual([[[key]]]);
      const title = findAll(h.tree, (n) => n.type === "Text" && n.props.accessibilityRole === "header" && textOf(n) === "Tabs")[0]!;
      expect(title.props.accessibilityActions).toEqual([{ name: "refresh", label: "Refresh tabs" }]);
      (title.props.onAccessibilityAction as (e: object) => void)({ nativeEvent: { actionName: "refresh" } });
      expect(h.fleet.refreshTabs).toHaveBeenCalledTimes(2);
      expect(h.said).toHaveBeenCalledWith("Refreshing tabs");
    }
  });

  it("a computer that refused this device: the way to Connection, never Try again", () => {
    const no = homePage({ hosts: [host("mbp", "MacBook Pro", conn({ status: "failed", failure: "auth", path: null }))] });
    expect(texts(no.tree)).toContain("Can’t connect to MacBook Pro");
    expect(named(no.tree, "Try Again")).toBeUndefined();
    press(named(no.tree, "Open Connection"));
    expect(no.router.push).toHaveBeenCalledWith({ pathname: "/connection", params: { key: "mbp" } });
  });

  it("the keychain could not be read: why, and Try again", () => {
    const h = homePage({ loadError: "locked" });
    press(named(h.tree, "Try Again"));
    expect(h.fleet.retryInit).toHaveBeenCalled();
  });

  it("leaving it ends the search and shuts a row left open", () => {
    const h = homePage();
    const cleanup = h.focusEffects[0]!() as () => void;
    expect(h.dismissKeyboard).not.toHaveBeenCalled();
    cleanup();
    expect(h.dismissKeyboard).toHaveBeenCalledTimes(1);
    expect(readFileSync(new URL("../src/ui/Home.tsx", import.meta.url), "utf8")).toMatch(/setQuery\(""\);\s*setSwiped\(null\);\s*dismissKeyboard\(\);/);
  });

  it("a tab that comes in above the others is seen: no list of tabs keeps its place over the top", () => {
    for (const f of ["Home", "AllTabs"]) {
      const src = readFileSync(new URL(`../src/ui/${f}.tsx`, import.meta.url), "utf8");
      const lists = src.split("<FlashList\n").slice(1);
      expect(lists.length, f).toBeGreaterThan(0);
      for (const l of lists) expect(l.slice(0, l.indexOf("\n        />") + 1 || undefined), f).toContain("maintainVisibleContentPosition={{ disabled: true }}");
    }
  });
});
