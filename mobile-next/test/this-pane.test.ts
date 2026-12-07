import { readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import * as closing from "../src/closing";
import * as now from "../src/now";
import * as paneView from "../src/paneView";
import * as promptChips from "../src/promptChips";
import * as topology from "../src/topology";
import { themeStub } from "./helpers/themeStub";
import { findAll, load, render, textOf, uiDeps, type Node } from "./helpers/render";

// This pane (the UxThisPane board): the ⋯ menu, the chip sheets, Search output, Text size and the
// computer menu in one sheet, opened by the dock's ⋯ and a tap on the context line. Run as the
// app's own module: rows present or absent by what the pane has, the switches, the actions, and
// Close… asking once.

const read = (p: string) => readFileSync(new URL(`../src/${p}`, import.meta.url), "utf8");

const chip = (kind: string, full: [string, string][]) => ({ kind, icon: "accent", full: full.map(([text, tone]) => ({ text, tone })), short: [] });
const GIT_CHIPS = [
  chip("cwd", [["~/code/project1", "accent"]]),
  chip("git_branch", [["main", "ui"], ["↑1", "dim"]]),
  chip("git_diff", [["2", "ui"], ["•", "muted"], ["+14", "success"], ["−2", "error"]]),
];
const ELAPSED = chip("elapsed", [["12m", "ui"]]);

const pane = (id: number, extra: object = {}) => ({ id, active: true, cwd: "/Users/me/code/project1", job: null, last_command: null, last_exit: null, ...extra });

function sheet({
  chips = GIT_CHIPS,
  features = ["git", "chips", "prompt_chips", "close", "new_shell", "tunnel"],
  panes = [pane(7, { job: "claude", last_command: "claude", running: { command: "claude", started: 0 } }), pane(8)],
  closed = false,
  screen = "0",
  notifications = true,
  choice = null as unknown,
}: {
  chips?: unknown[];
  features?: string[];
  panes?: object[];
  closed?: boolean;
  screen?: string;
  notifications?: boolean;
  choice?: unknown;
} = {}) {
  const shown = panes.map((p, i) => (i === 0 ? { ...p, chips } : p));
  const host = {
    record: { key: "mbp", name: "MacBook Pro", permission: "operate", notifications },
    conn: { status: "open" },
    welcome: { features },
    windows: [{ pid: 1, background: false, tabs: [{ index: 0, title: "project1", active: true, panes: closed ? [] : shown }] }],
  };
  const router = { back: vi.fn(), replace: vi.fn(), push: vi.fn() };
  const fleet = { setPaneWrap: vi.fn() };
  const close = vi.fn();
  const change = vi.fn();
  const confirmChoice = vi.fn((_t: string, _m: string, actions: { text: string; value: unknown }[]) => Promise.resolve(choice === "first" ? actions[0]!.value : choice === "last" ? actions.at(-1)!.value : null));
  const deps = uiDeps("ios", {
    "expo-router": { useRouter: () => router, useLocalSearchParams: () => ({ key: "mbp", pane: "7", screen }) },
    "@/closing": closing,
    "@/fleet": {
      hasFeature: (h: typeof host | undefined, f: string) => !!h?.welcome.features.includes(f),
      canClose: (h: typeof host | undefined) => !!h?.welcome.features.includes("close"),
      canTunnel: (h: typeof host | undefined) => !!h?.welcome.features.includes("tunnel"),
      wrapsLines: () => true,
    },
    "@/now": now,
    "@/paneView": paneView,
    "@/promptChips": promptChips,
    "@/runtime": { fleet, useApp: () => ({ hosts: [host], pane: null, wrap: {}, settings: { wrapLines: true } }), useLock: () => ({ locked: false, covered: false }) },
    "@/topology": topology,
    "@/tunnel": { tunnelAvailable: true },
    "@/ui/Button": { Button: "Button" },
    "@/ui/confirm": { confirmChoice },
    "@/ui/Icon": { Icon: "Icon" },
    "@/ui/newTab": { canNewPane: () => features.includes("new_shell"), canNewTab: () => features.includes("new_shell") },
    "@/ui/Notice": { ErrorText: "ErrorText" },
    "@/ui/Rows": { CardBox: "CardBox", NavRow: "NavRow", RowIcon: "RowIcon", SwitchRow: "SwitchRow" },
    "@/ui/SheetFrame": { SheetFrame: "SheetFrame" },
    "@/ui/TextSizeMenu": { TextSizeMenu: "TextSizeMenu" },
    "@/ui/useClose": { useClose: () => close },
    "@/ui/useHostNotifications": { useHostNotifications: () => ({ saving: false, change }) },
    "@/ui/theme": themeStub,
  });
  deps["react-native"] = { ...(deps["react-native"] as object), AccessibilityInfo: { announceForAccessibility: vi.fn() } };
  const { default: ThisPane } = load("app/this-pane.tsx", deps) as { default: () => unknown };
  const tree = render({ type: ThisPane, props: { children: [] } }) as Node;
  const rows = findAll(tree, (n) => n.type === "NavRow");
  const nav = (label: string) => rows.find((n) => n.props.label === label);
  const switches = findAll(tree, (n) => n.type === "SwitchRow");
  const buttons = findAll(tree, (n) => n.type === "Button");
  return { tree, rows, nav, switches, buttons, router, fleet, close, change, confirmChoice };
}

describe("This pane: the header and the pane's context on top", () => {
  it("titled This pane, the tab · program · computer under it, a SheetFrame of its board's height", () => {
    const { tree } = sheet();
    expect(tree.type).toBe("SheetFrame");
    expect(tree.props).toMatchObject({ title: "This pane", subtitle: "project1 · claude · MacBook Pro", board: "thisPane", fit: true });
  });

  it("Folder, Branch and Changes with the board's values and captions, each opening today's menu in its place", () => {
    const t = sheet();
    expect(t.rows.slice(0, 3).map((n) => [n.props.label, n.props.detail])).toEqual([
      ["~/code/project1", "Folder · tap to change"],
      ["main ↑1", "Branch · tap to switch"],
      ["2 files · +14 −2", "Changes · review the diff"],
    ]);
    expect(t.rows.slice(0, 3).map((n) => (n.props.leading as Node).props.name)).toEqual(["folder", "branch", "diff"]);
    // the folder on one line, cut at its start (a long path keeps its last folders)
    expect(t.rows.slice(0, 3).map((n) => !!n.props.labelPath)).toEqual([true, false, false]);
    for (const [i, menu] of ["dirs", "branches", "changes"].entries()) {
      (t.rows[i]!.props.onPress as () => void)();
      expect(t.router.replace).toHaveBeenLastCalledWith({ pathname: "/chips", params: { key: "mbp", pane: "7", menu } });
    }
  });

  it("no git repository: no Branch and no Changes row; no chips at all: none of the three", () => {
    const noGit = sheet({ chips: [GIT_CHIPS[0]] });
    expect(noGit.nav("main ↑1")).toBeUndefined();
    expect(noGit.rows.map((n) => n.props.detail)).not.toContain("Changes · review the diff");
    expect(noGit.rows[0]!.props.detail).toBe("Folder · tap to change");
    const none = sheet({ chips: [] });
    expect(none.rows.map((n) => n.props.label)).toEqual(["MacBook Pro", "Open a local page", "All tabs"]);
    expect(none.rows[0]!.props.first).toBe(true);
  });

  it("a chip with no menu (the computer has no chip menus) only shows: no onPress, so no chevron", () => {
    const t = sheet({ features: ["git", "prompt_chips", "close"] });
    expect(t.nav("~/code/project1")!.props.onPress).toBeUndefined();
  });
});

describe("This pane: search, settings and actions", () => {
  it("Search this pane asks the pane for its search, then closes the sheet", () => {
    const t = sheet();
    const field = findAll(t.tree, (n) => n.props.accessibilityLabel === "Search this pane")[0]!;
    expect(field.props.accessibilityRole).toBe("button"); // opens the pane's search: not itself a field
    expect(textOf(field)).toBe("Search this pane");
    (field.props.onPress as () => void)();
    expect(t.router.back).toHaveBeenCalledOnce();
    expect(paneView.takePaneSearch("mbp", 8)).toBe(false);
    expect(paneView.takePaneSearch("mbp", 7)).toBe(true);
    // spent: once
    expect(paneView.takePaneSearch("mbp", 7)).toBe(false);
  });

  it("over blocks: Wrap long lines and Notifications, no Text size", () => {
    const t = sheet();
    expect(t.switches.map((n) => [n.props.label, n.props.value])).toEqual([
      ["Wrap long lines", true],
      ["Notifications", true],
    ]);
    expect(findAll(t.tree, (n) => n.type === "TextSizeMenu")).toHaveLength(0);
    (t.switches[0]!.props.onChange as (on: boolean) => void)(false);
    expect(t.fleet.setPaneWrap).toHaveBeenCalledWith("mbp", 7, false);
    (t.switches[1]!.props.onChange as (on: boolean) => void)(false);
    expect(t.change).toHaveBeenCalledWith(false);
  });

  it("over a program's screen: Text size (pinch stays), no Wrap long lines", () => {
    const t = sheet({ screen: "1", notifications: false });
    expect(t.switches.map((n) => [n.props.label, n.props.value, n.props.first])).toEqual([["Notifications", false, true]]);
    expect(findAll(t.tree, (n) => n.type === "TextSizeMenu")).toHaveLength(1);
  });

  it("Split and New tab open the New sheet on their segment; Close… is red and last", () => {
    const t = sheet();
    expect(t.buttons.map((n) => [n.props.label, n.props.variant ?? "secondary"])).toEqual([
      ["Split", "secondary"],
      ["New tab", "secondary"],
      ["Close…", "destructive"],
    ]);
    // over this sheet, `from: "sheet"`: the New sheet closes both once it starts the program
    (t.buttons[0]!.props.onPress as () => void)();
    expect(t.router.push).toHaveBeenLastCalledWith({ pathname: "/new", params: { key: "mbp", pane: "7", mode: "split", from: "sheet" } });
    (t.buttons[1]!.props.onPress as () => void)();
    expect(t.router.push).toHaveBeenLastCalledWith({ pathname: "/new", params: { key: "mbp", pane: "7", mode: "tab", from: "sheet" } });
  });

  it("a computer that cannot open or close shells: no actions row", () => {
    const t = sheet({ features: ["git", "chips"] });
    expect(t.buttons).toHaveLength(0);
  });
});

describe("This pane: Close… asks once", () => {
  const flush = () => new Promise<void>((r) => setTimeout(r, 0));
  it("a tab of two panes: Close pane or Close tab, one question; Cancel keeps the pane", async () => {
    const t = sheet({ choice: null });
    (t.buttons.at(-1)!.props.onPress as () => void)();
    await flush();
    expect(t.confirmChoice).toHaveBeenCalledOnce();
    const [title, message, actions] = t.confirmChoice.mock.calls[0]!;
    expect(title).toBe("Close this pane of “project1”?");
    expect(message).toBe("Running: 1 in this pane, 1 in the tab. They end on your computer.");
    expect(actions.map((a) => a.text)).toEqual(["Close pane", "Close tab"]);
    expect(t.close).not.toHaveBeenCalled();
  });

  it("picked: closes what was picked without asking again (`asked`)", async () => {
    const pane1 = sheet({ choice: "first" });
    (pane1.buttons.at(-1)!.props.onPress as () => void)();
    await flush();
    expect(pane1.close).toHaveBeenCalledExactlyOnceWith(7, "pane", true);
    const tab = sheet({ choice: "last" });
    (tab.buttons.at(-1)!.props.onPress as () => void)();
    await flush();
    expect(tab.close).toHaveBeenCalledExactlyOnceWith(7, "tab", true);
  });

  it("a tab of one pane: Close tab alone", async () => {
    const t = sheet({ panes: [pane(7)], choice: null });
    (t.buttons.at(-1)!.props.onPress as () => void)();
    await flush();
    const [title, message, actions] = t.confirmChoice.mock.calls[0]!;
    expect([title, message, actions.map((a) => a.text)]).toEqual(["Close “project1”?", "It closes on your computer too.", ["Close tab"]]);
  });

  it("useClose with `asked` never asks a second time; without it a running pane is asked about", async () => {
    const confirmDestructive = vi.fn(() => Promise.resolve(true));
    const closeShell = vi.fn(() => Promise.resolve({ ok: false, message: "stop here" }));
    const windows = [{ pid: 1, background: false, tabs: [{ index: 0, title: "project1", active: true, panes: [pane(7, { job: "vim" })] }] }];
    const deps = uiDeps("ios", {
      "@/ui/useActionScope": { useActionScope: () => ({ capture: () => () => true }) },
      "expo-router": { useRouter: () => ({}) },
      "@/closing": closing,
      "@/runtime": { fleet: { state: { hosts: [{ record: { key: "mbp" }, windows }] }, closeShell } },
      "@/topology": topology,
      "./confirm": { confirmDestructive },
    });
    deps["react-native"] = { ...(deps["react-native"] as object), AccessibilityInfo: { announceForAccessibility: vi.fn() } };
    const { useClose } = load("ui/useClose.ts", deps) as { useClose: (...a: unknown[]) => (p: number, k: string, asked?: boolean) => void };
    const onError = vi.fn();
    useClose("mbp", 7, onError, undefined, true)(7, "tab", true);
    await flush();
    expect(confirmDestructive).not.toHaveBeenCalled();
    expect(closeShell).toHaveBeenCalledWith("mbp", 7, "tab");
    useClose("mbp", 7, onError, undefined, true)(7, "tab");
    await flush();
    expect(confirmDestructive).toHaveBeenCalledOnce();
  });
});

describe("every action the ⋯ menu had is reachable in This pane", () => {
  it("Search output, the computer (Connection, a local page, other computers through All tabs), Wrap, Notifications, Text size, Time on tab, Split, New tab, Close pane, Close tab", async () => {
    const blocks = sheet({ chips: [...GIT_CHIPS, ELAPSED], choice: null });
    const screen = sheet({ screen: "1" });
    const reach = {
      search: findAll(blocks.tree, (n) => n.props.accessibilityLabel === "Search this pane").length,
      connection: blocks.nav("MacBook Pro")?.props.detail,
      localPage: !!blocks.nav("Open a local page"),
      allTabs: !!blocks.nav("All tabs"),
      wrap: blocks.switches.some((n) => n.props.label === "Wrap long lines"),
      notify: blocks.switches.some((n) => n.props.label === "Notifications"),
      textSize: findAll(screen.tree, (n) => n.type === "TextSizeMenu").length,
      timeOnTab: blocks.rows.find((n) => n.props.detail === "Time on tab")?.props.label,
      split: blocks.buttons.some((n) => n.props.label === "Split"),
      newTab: blocks.buttons.some((n) => n.props.label === "New tab"),
    };
    expect(reach).toEqual({ search: 1, connection: "Connection · how it is reached", localPage: true, allTabs: true, wrap: true, notify: true, textSize: 1, timeOnTab: "12m", split: true, newTab: true });
    (blocks.nav("MacBook Pro")!.props.onPress as () => void)();
    expect(blocks.router.replace).toHaveBeenLastCalledWith({ pathname: "/connection", params: { key: "mbp", pane: "7", view: "blocks" } });
    (blocks.nav("Open a local page")!.props.onPress as () => void)();
    expect(blocks.router.replace).toHaveBeenLastCalledWith({ pathname: "/local-page", params: { key: "mbp" } });
    (blocks.nav("All tabs")!.props.onPress as () => void)();
    expect(blocks.router.replace).toHaveBeenLastCalledWith({ pathname: "/tabs", params: { key: "mbp", pane: "7" } });
    (blocks.rows.find((n) => n.props.detail === "Time on tab")!.props.onPress as () => void)();
    expect(blocks.router.replace).toHaveBeenLastCalledWith({ pathname: "/chips", params: { key: "mbp", pane: "7", menu: "elapsed" } });
    (blocks.buttons.at(-1)!.props.onPress as () => void)();
    await new Promise<void>((r) => setTimeout(r, 0));
    expect(blocks.confirmChoice.mock.calls[0]![2].map((a: { text: string }) => a.text)).toEqual(["Close pane", "Close tab"]);
  });

  it("a closed pane: the computer's rows and Notify; nothing of the pane", () => {
    const t = sheet({ closed: true });
    expect(t.tree.props.subtitle).toBe("Closed · MacBook Pro");
    expect(t.rows.map((n) => n.props.label)).toEqual(["MacBook Pro", "Open a local page", "All tabs"]);
    expect(t.switches.map((n) => n.props.label)).toEqual(["Notifications"]);
    expect(findAll(t.tree, (n) => n.props.accessibilityLabel === "Search this pane")).toHaveLength(0);
    expect(t.buttons).toHaveLength(0);
  });

  it("the ⋯ menu, the computer menu and the old chips sheet are gone from the pane; pane-chips lands in This pane", () => {
    const pane = read("app/host/[key]/pane/[id].tsx");
    for (const gone of ["MenuItem", "MenuSwitch", "MenuAction", "ComputerMenu", "TextSizeMenu", 'accessibilityRole="menu"', "setComputers", "setMenu"]) expect(pane, gone).not.toContain(gone);
    expect(read("app/pane-chips.tsx")).toContain("return <ThisPaneScreen />;");
    expect(read("app/_layout.tsx")).toMatch(/name="this-pane"\s+options=\{\{\s+title: "This pane",\s+presentation: "formSheet",\s+sheetAllowedDetents: "fitToContents"/);
  });
});

describe("the pane opens This pane from ⋯ and the context line", () => {
  const pane = read("app/host/[key]/pane/[id].tsx");
  it("both through openThisPane, which pushes /this-pane with what the pane shows", () => {
    expect(pane).toContain("onPress={openThisPane} />");
    expect(pane).toContain("onMore={openThisPane}");
    expect(pane).toMatch(/router\.push\(\{ pathname: "\/this-pane", params: \{ key, pane: String\(paneId\), screen: fullScreen \? "1" : "0" \} \}\);/);
  });
  it("Search this pane: the pane takes the ask when it has focus again", () => {
    expect(pane).toMatch(/useFocusEffect\(\s*useCallback\(\(\) => \{\s*setSheetUp\(false\);[^}]*if \(takePaneSearch\(key, paneId\)\) setSearch\(""\);/);
  });
});

describe("the dock: ⋯ is This pane; a hold on the grid is New tab", () => {
  const deps = uiDeps("ios", {
    "./palette": { mix: (a: string, b: string) => `${a}${b}` },
    "./TabBar": { TabBar: "TabBar" },
    "./Screen": { glyph: (_m: number, sf: number) => sf },
  });
  const { Dock } = load("ui/Dock.tsx", deps) as { Dock: (p: object) => unknown };
  const draw = (p: object = {}) => render({ type: Dock, props: { switcher: { title: "project1" }, need: 0, onAll: vi.fn(), onMore: vi.fn(), moreExpanded: false, hideBar: false, children: [], ...p } }) as Node;
  const grid = (tree: Node) => findAll(tree, (n) => n.type === "Pressable" && String(n.props.accessibilityLabel).startsWith("All tabs"))[0]!;

  it("⋯ is labelled This pane", () => {
    const more = findAll(draw(), (n) => n.props.accessibilityLabel === "This pane");
    expect(more).toHaveLength(1);
    expect(findAll(draw(), (n) => n.props.accessibilityLabel === "More")).toHaveLength(0);
  });

  it("the grid's long press and its New tab action open New tab; a tap still opens All tabs", () => {
    const onNewTab = vi.fn();
    const onAll = vi.fn();
    const g = grid(draw({ onNewTab, onAll }));
    expect(g.props.onLongPress).toBe(onNewTab);
    expect(g.props.accessibilityActions).toEqual([{ name: "newTab", label: "New tab" }]);
    (g.props.onAccessibilityAction as (e: object) => void)({ nativeEvent: { actionName: "newTab" } });
    (g.props.onAccessibilityAction as (e: object) => void)({ nativeEvent: { actionName: "activate" } });
    expect(onNewTab).toHaveBeenCalledOnce();
    (g.props.onPress as () => void)();
    expect(onAll).toHaveBeenCalledOnce();
  });

  it("no tab can open: no hold, no action", () => {
    const g = grid(draw());
    expect(g.props.onLongPress).toBeUndefined();
    expect(g.props.accessibilityActions).toBeUndefined();
  });

  it("the pane gives the grid New tab: the New sheet on New tab, from this pane", () => {
    const pane = read("app/host/[key]/pane/[id].tsx");
    expect(pane).toContain("onNewTab={canOpenTab ? openNewTab : undefined}");
    expect(pane).toContain('router.push({ pathname: "/new-tab", params: { key, pane: String(paneId) } });');
  });
});

describe("paneRow: a chip as This pane reads it", () => {
  const item = (kind: string, full: [string, string][], menus = true) =>
    promptChips.chipItems({ chips: [chip(kind, full)] } as never, null, { git: true, menus, promptChips: true })[0]!;
  it("one file, a branch behind, a change with only added lines", () => {
    expect(promptChips.paneRow(item("git_diff", [["1", "ui"], ["+4", "success"]]))).toEqual({ value: "1 file · +4", caption: "Changes · review the diff" });
    expect(promptChips.paneRow(item("git_branch", [["dev", "ui"], ["↓2 •", "dim"]])).value).toBe("dev ↓2");
    // a change count it cannot read: the desktop's words as they are
    expect(promptChips.paneRow(item("git_diff", [["clean", "ui"]])).value).toBe("clean");
    // a chip without a menu: its name alone
    expect(promptChips.paneRow(item("user", [["me", "ui"]]))).toEqual({ value: "me", caption: "User" });
  });
});

