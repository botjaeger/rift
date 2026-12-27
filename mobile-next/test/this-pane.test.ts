import { readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import * as aiLimits from "../src/aiLimits";
import * as now from "../src/now";
import * as paneView from "../src/paneView";
import * as promptChips from "../src/promptChips";
import * as topology from "../src/topology";
import * as usageText from "../src/usage";
import { spokenLabel } from "../src/ui/format";
import { stubColors, themeStub } from "./helpers/themeStub";
import { findAll, flat, load, render, textOf, uiDeps, type Node } from "./helpers/render";

// This pane (Stitch top-bar-this-pane): every chip as a row, the computer, Find, Text
// size and Notifications in one sheet, opened by the top bar's +N. Run as the app's own module: rows
// present or absent by what the pane has, the switches; New tab, Split and Close are the ⋯ menu's.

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
  usage = null,
  accounts = null,
  status = "open",
  page = null,
}: {
  chips?: unknown[];
  features?: string[];
  panes?: object[];
  closed?: boolean;
  screen?: string;
  notifications?: boolean;
  usage?: usageText.UsageMap | null;
  accounts?: object[] | null;
  status?: string;
  /** The page of the sheet on screen (null: its list). */
  page?: object | null;
} = {}) {
  const useUsage = vi.fn((_host: string, _on: boolean) => ({ now: usage, first: usage }));
  const useAiLimits = vi.fn((_host: string, _on: boolean) => ({ accounts, silent: false }));
  const shown = panes.map((p, i) => (i === 0 ? { ...p, chips } : p));
  const host = {
    record: { key: "mbp", name: "MacBook Pro", permission: "operate", notifications },
    conn: { status },
    welcome: { features },
    windows: [{ pid: 1, background: false, tabs: [{ index: 0, title: "project1", active: true, panes: closed ? [] : shown }] }],
  };
  const router = { back: vi.fn(), replace: vi.fn(), push: vi.fn() };
  const fleet = {};
  const change = vi.fn();
  const opened = vi.fn();
  const deps = uiDeps("ios", {
    "@/open": { OPEN: opened },
    "expo-router": { useRouter: () => router, useLocalSearchParams: () => ({ key: "mbp", pane: "7", screen }) },
    "@/fleet": {
      hasFeature: (h: typeof host | undefined, f: string) => !!h?.welcome.features.includes(f),
      canTunnel: (h: typeof host | undefined) => !!h?.welcome.features.includes("tunnel"),
    },
    "@/now": now,
    "@/paneView": paneView,
    "@/promptChips": promptChips,
    "@/runtime": { fleet, useApp: () => ({ hosts: [host], pane: null, settings: {} }), useLock: () => ({ locked: false, covered: false }) },
    "@/topology": topology,
    "@/tunnel": { tunnelAvailable: true },
    "@/usage": usageText,
    "@/aiLimits": aiLimits,
    "@/ui/useAiLimits": { useAiLimits },
    "@/ui/format": { spokenLabel },
    "@/ui/AiLimitsSheet": { AiLimitsSheet: "AiLimitsSheet" },
    "@/ui/ChipSheet": { ChipSheet: "ChipSheet" },
    "@/ui/ConnectionPage": { ConnectionPage: "ConnectionPage" },
    "@/ui/useUsage": { useUsage },
    "@/ui/hostDot": { hostDot: (h: typeof host) => (h.conn.status === "open" ? "success" : "textDim") },
    "@/ui/Notice": { ErrorText: "ErrorText" },
    "@/ui/Rows": { NavRow: "NavRow", RowCard: "RowCard", RowGlyph: "RowGlyph", RowStack: "RowStack", SwitchRow: "SwitchRow" },
    "@/ui/SheetFrame": { SheetFrame: "SheetFrame" },
    "@/ui/TextSizeMenu": { TextSizeMenu: "TextSizeMenu" },
    "@/ui/useHostNotifications": { useHostNotifications: () => ({ saving: false, change }) },
    "@/ui/theme": themeStub,
  });
  deps["react-native"] = { ...(deps["react-native"] as object), AccessibilityInfo: { announceForAccessibility: vi.fn() } };
  const { default: ThisPane } = load("app/this-pane.tsx", deps, (src) => src.replace("useState<Page | null>(null)", `[${JSON.stringify(page)} as never, SET_PAGE] as const`).replace("export default", "const { OPEN: SET_PAGE } = require(\"@/open\");\nexport default")) as { default: () => unknown };
  const tree = render({ type: ThisPane, props: { children: [] } }) as Node;
  const rows = findAll(tree, (n) => n.type === "NavRow");
  const nav = (label: string) => rows.find((n) => n.props.label === label);
  const switches = findAll(tree, (n) => n.type === "SwitchRow");
  const buttons = findAll(tree, (n) => n.type === "Button");
  return { tree, opened, rows, nav, switches, buttons, router, fleet, change, useUsage, useAiLimits };
}

describe("This pane: the header and the pane's context on top", () => {
  it("titled This pane, the tab · program · computer under it, a SheetFrame of its board's height", () => {
    const { tree } = sheet();
    expect(tree.type).toBe("SheetFrame");
    expect(tree.props).toMatchObject({ title: "This Pane", subtitle: "project1 · claude · MacBook Pro", board: "thisPane", fit: true });
  });

  it("Folder, Branch and Changes: the chip's name, its value at the end in mono (R9), each opening its sheet over This pane", () => {
    const t = sheet();
    expect(t.rows.slice(0, 3).map((n) => [n.props.label, n.props.value])).toEqual([
      ["Folder", "~/code/project1"],
      ["Branch", "main ↑1"],
      ["Changes", "2 files · +14 −2"],
    ]);
    expect(t.rows.slice(0, 3).map((n) => (n.props.leading as Node).props.name)).toEqual(["folder", "branch", "diff"]);
    // the folder's value cut at its start (a long path keeps its last folders); every value in JetBrains Mono
    expect(t.rows.slice(0, 3).map((n) => !!n.props.path)).toEqual([true, false, false]);
    expect(t.rows.slice(0, 3).map((n) => !!n.props.monoValue)).toEqual([true, true, true]);
    // each row its own card (R13)
    expect(findAll(t.tree, (n) => n.type === "RowCard").length).toBe(t.rows.length + t.switches.length);
    // the computer's row: its state's dot and word before the ›
    const state = render(t.nav("MacBook Pro")!.props.trailing) as Node;
    expect(textOf(state)).toBe("Connected");
    const dot = findAll(state, (n) => n.type === "View")[1]!;
    expect(flat(dot.props.style)).toMatchObject({ width: 8, height: 8, borderRadius: 4, backgroundColor: stubColors.success });
    for (const [i, menu] of ["dirs", "branches", "changes"].entries()) {
      (t.rows[i]!.props.onPress as () => void)();
      // a page of this same sheet: no second sheet over it
      expect(t.opened).toHaveBeenLastCalledWith({ at: "chip", menu });
      expect(t.router.push).not.toHaveBeenCalled();
    }
  });

  it("no git repository: no Branch and no Changes row; no chips at all: none of the three", () => {
    const noGit = sheet({ chips: [GIT_CHIPS[0]] });
    expect(noGit.nav("Branch")).toBeUndefined();
    expect(noGit.nav("Changes")).toBeUndefined();
    expect(noGit.rows[0]!.props.label).toBe("Folder");
    const none = sheet({ chips: [] });
    expect(none.rows.map((n) => n.props.label)).toEqual(["MacBook Pro", "Open a Local Page", "Tabs", "Find"]);
  });

  it("a chip with no menu (the computer has no chip menus) only shows: no onPress, so no chevron", () => {
    const t = sheet({ features: ["git", "prompt_chips", "close"] });
    expect(t.nav("Folder")!.props.onPress).toBeUndefined();
  });
});

describe("This pane: Memory and CPU", () => {
  const features = ["git", "chips", "prompt_chips", "tunnel", "usage"];
  const answer = new Map([[7, { pane: 7, memory: 2254857830, cpu: 140 }], [8, { pane: 8, memory: 9437184, cpu: 0 }]]);
  it("after the chips, this pane's own numbers in mono; it opens the list in this sheet's place", () => {
    const t = sheet({ features, usage: answer });
    expect(t.rows[3]!.props).toMatchObject({ label: "Memory and CPU", value: "2.1 GB · 140%", monoValue: true, accessibilityLabel: "Memory and CPU, 2.1 GB, 140%" });
    expect((t.rows[3]!.props.leading as Node).props.name).toBe("chip");
    (t.rows[3]!.props.onPress as () => void)();
    expect(t.router.replace).toHaveBeenLastCalledWith({ pathname: "/usage", params: { key: "mbp", pane: "7" } });
    expect(t.useUsage).toHaveBeenLastCalledWith("mbp", true);
  });
  it("there without any chip, and before the first answer", () => {
    expect(sheet({ features, chips: [], usage: answer }).rows[0]!.props.label).toBe("Memory and CPU");
    expect(sheet({ features }).nav("Memory and CPU")!.props.value).toBe("…");
  });
  it("an older computer, a closed pane, a pane on a server: no row, and nothing is asked without need", () => {
    const old = sheet({ usage: answer });
    expect(old.nav("Memory and CPU")).toBeUndefined();
    expect(old.useUsage).toHaveBeenLastCalledWith("mbp", false);
    const closed = sheet({ features, closed: true, usage: answer });
    expect(closed.nav("Memory and CPU")).toBeUndefined();
    expect(closed.useUsage).toHaveBeenLastCalledWith("mbp", false);
    expect(sheet({ features, usage: new Map([[7, { pane: 7, elsewhere: "remote" }]]) }).nav("Memory and CPU")).toBeUndefined();
    expect(sheet({ features, panes: [pane(7, { job: "ssh", last_command: "ssh db1" })] }).nav("Memory and CPU")).toBeUndefined();
  });
});

describe("This pane: AI limits", () => {
  const features = ["git", "chips", "prompt_chips", "tunnel", "usage", "ai-limits"];
  const accounts = (n: number) => Array.from({ length: n }, () => ({ name: "Claude", who: "user@example.com", rows: [] }));
  it("under Memory and CPU, with the gauge and how many accounts; it opens in the same sheet", () => {
    const t = sheet({ features, usage: new Map([[7, { pane: 7, memory: 9437184, cpu: 0 }]]), accounts: accounts(4) });
    expect(t.rows.slice(3, 5).map((r) => r.props.label)).toEqual(["Memory and CPU", "AI Limits"]);
    const row = t.nav("AI Limits")!;
    expect(row.props).toMatchObject({ value: "4 accounts", monoValue: true, accessibilityLabel: "AI Limits, 4 accounts" });
    expect((row.props.leading as Node).props.name).toBe("gauge");
    (row.props.onPress as () => void)();
    expect(t.opened).toHaveBeenLastCalledWith({ at: "limits" });
    expect(t.useAiLimits).toHaveBeenLastCalledWith("mbp", true);
  });
  it("0, 1, 20 and 100 accounts, and before the first answer", () => {
    const value = (a: object[] | null) => sheet({ features, chips: [], accounts: a }).nav("AI Limits")!.props;
    expect([0, 1, 20, 100].map((n) => value(accounts(n)).value)).toEqual(["None", "1 account", "20 accounts", "100 accounts"]);
    expect(value([]).accessibilityLabel).toBe("AI Limits, no accounts");
    expect(value(null)).toMatchObject({ value: "…", accessibilityLabel: "AI Limits" });
  });
  it("an older computer, or one that is not connected: no row, nothing asked", () => {
    for (const t of [sheet({ accounts: accounts(4) }), sheet({ features, accounts: accounts(4), status: "closed" })]) {
      expect(t.nav("AI Limits")).toBeUndefined();
      expect(t.useAiLimits).toHaveBeenLastCalledWith("mbp", false);
    }
  });
});

describe("This pane: search, settings and actions", () => {
  it("Find asks the pane for its Find bar, then closes the sheet", () => {
    const t = sheet();
    // a row like the others (R13), opening the pane's Find: not itself a field
    const row = t.nav("Find")!;
    expect((row.props.leading as Node).props.name).toBe("search");
    (row.props.onPress as () => void)();
    expect(t.router.back).toHaveBeenCalledOnce();
    expect(paneView.takePaneSearch("mbp", 8)).toBe(false);
    expect(paneView.takePaneSearch("mbp", 7)).toBe(true);
    // spent: once
    expect(paneView.takePaneSearch("mbp", 7)).toBe(false);
  });

  it("no terminal on screen (a pane that closed under it): Notifications, no Text size, no Wrap long lines (no blocks to wrap)", () => {
    const t = sheet();
    expect(t.switches.map((n) => [n.props.label, n.props.value])).toEqual([["Notifications", true]]);
    expect(findAll(t.tree, (n) => n.type === "TextSizeMenu")).toHaveLength(0);
    (t.switches[0]!.props.onChange as (on: boolean) => void)(false);
    expect(t.change).toHaveBeenCalledWith(false);
  });

  it("over the terminal: Text size (pinch stays), no Wrap long lines", () => {
    const t = sheet({ screen: "1", notifications: false });
    expect(t.switches.map((n) => [n.props.label, n.props.value])).toEqual([["Notifications", false]]);
    expect(findAll(t.tree, (n) => n.type === "TextSizeMenu")).toHaveLength(1);
  });

  it("no Split, New tab or Close…: the ⋯ menu owns them (one action, one control)", () => {
    const t = sheet();
    expect(t.buttons).toHaveLength(0);
    expect(textOf(t.tree)).not.toMatch(/Split|New tab|Close/);
    expect(read("app/this-pane.tsx")).not.toMatch(/openNew|useClose|confirmChoice/);
  });
});

describe("This pane keeps its rows reachable", () => {
  it("Find, the computer (Connection, a local page, other computers through Tabs), Notifications, Text size, Time on tab", () => {
    const blocks = sheet({ chips: [...GIT_CHIPS, ELAPSED] });
    const screen = sheet({ screen: "1" });
    const reach = {
      find: blocks.rows.filter((n) => n.props.label === "Find").length,
      connection: blocks.nav("MacBook Pro")?.props.detail,
      localPage: !!blocks.nav("Open a Local Page"),
      allTabs: !!blocks.nav("Tabs"),
      wrap: [...blocks.switches, ...screen.switches].some((n) => n.props.label === "Wrap long lines"),
      notify: blocks.switches.some((n) => n.props.label === "Notifications"),
      textSize: findAll(screen.tree, (n) => n.type === "TextSizeMenu").length,
      timeOnTab: blocks.nav("Time on tab")?.props.value,
    };
    expect(reach).toEqual({ find: 1, connection: "Connection", localPage: true, allTabs: true, wrap: false, notify: true, textSize: 1, timeOnTab: "12m" });
    (blocks.nav("MacBook Pro")!.props.onPress as () => void)();
    expect(blocks.opened).toHaveBeenLastCalledWith({ at: "connection" });
    (blocks.nav("Open a Local Page")!.props.onPress as () => void)();
    expect(blocks.router.push).toHaveBeenLastCalledWith({ pathname: "/local-page", params: { key: "mbp" } });
    (blocks.nav("Tabs")!.props.onPress as () => void)();
    expect(blocks.router.replace).toHaveBeenLastCalledWith({ pathname: "/tabs", params: { key: "mbp", pane: "7" } });
    (blocks.nav("Time on tab")!.props.onPress as () => void)();
    expect(blocks.opened).toHaveBeenLastCalledWith({ at: "chip", menu: "elapsed" });
  });

  it("a closed pane: the computer's rows and Notify; nothing of the pane", () => {
    const t = sheet({ closed: true });
    expect(t.tree.props.subtitle).toBe("Closed · MacBook Pro");
    expect(t.rows.map((n) => n.props.label)).toEqual(["MacBook Pro", "Open a Local Page", "Tabs"]);
    expect(t.switches.map((n) => n.props.label)).toEqual(["Notifications"]);
    expect(t.nav("Find")).toBeUndefined();
  });

  it("the ⋯ menu, the computer menu and the old chips sheet are gone from the pane; pane-chips lands in This pane", () => {
    const pane = read("app/host/[key]/pane/[id].tsx");
    for (const gone of ["MenuItem", "MenuSwitch", "MenuAction", "ComputerMenu", "TextSizeMenu", 'accessibilityRole="menu"', "setComputers", "setMenu"]) expect(pane, gone).not.toContain(gone);
    expect(read("app/pane-chips.tsx")).toContain("return <ThisPaneScreen />;");
    expect(read("app/_layout.tsx")).toMatch(/name="this-pane"\s+options=\{\{\s+title: "This Pane",\s+presentation: "formSheet",\s+sheetAllowedDetents: "fitToContents"/);
  });
});

describe("This pane: Folder, AI Limits and Connection in the same sheet, with a way back", () => {
  it("each page has ‹ to the list and the pane's own values", () => {
    for (const [page, type, props] of [
      [{ at: "chip", menu: "dirs" }, "ChipSheet", { hostKey: "mbp", paneId: 7, menu: "dirs" }],
      [{ at: "limits" }, "AiLimitsSheet", { hostKey: "mbp" }],
      [{ at: "connection" }, "ConnectionPage", { hostKey: "mbp", paneId: 7, view: "screen" }],
    ] as const) {
      const t = sheet({ page, screen: "1" });
      expect(t.tree.type).toBe(type);
      expect(t.tree.props).toMatchObject(props);
      const at = t.tree.props as { onBack?: () => void; sheet?: { onBack: () => void; onClose: () => void } };
      (at.onBack ?? at.sheet!.onBack)();
      expect(t.opened).toHaveBeenLastCalledWith(null);
      expect(t.router.back).not.toHaveBeenCalled();
      at.sheet?.onClose();
      if (at.sheet) expect(t.router.back).toHaveBeenCalledOnce();
    }
  });
  it("the pages draw that way back in the sheet's header, by its name", () => {
    for (const f of ["ChipSheet", "AiLimitsSheet", "ConnectionPage"]) expect(read(`ui/${f}.tsx`), f).toMatch(/onBack=\{(sheet\.)?onBack\}\s+backLabel="Back to This Pane"/);
    expect(read("ui/SheetHeader.tsx")).toContain("accessibilityLabel={backLabel} onPress={onBack}");
  });
  it("the computer's state is a word beside its dot in every state", () => {
    const word = (status: string) => textOf(render(sheet({ status }).nav("MacBook Pro")!.props.trailing));
    expect(["open", "connecting", "closed", "offline", "failed"].map(word)).toEqual(["Connected", "Connecting", "Offline", "Offline", "Offline"]);
  });
});

describe("the pane opens This pane from the chips' +N", () => {
  const pane = read("app/host/[key]/pane/[id].tsx");
  it("through openThisPane, which pushes /this-pane with what the pane shows", () => {
    expect(pane.match(/const openThisPane = /g)).toHaveLength(1);
    expect(pane).toContain("onMore={openThisPane} />");
    expect(pane).toMatch(/router\.push\(\{ pathname: "\/this-pane", params: \{ key, pane: String\(paneId\), screen: screenShown \? "1" : "0" \} \}\);/);
  });
  it("Find: the pane takes the ask when it has focus again", () => {
    expect(pane).toMatch(/useFocusEffect\(\s*useCallback\(\(\) => \{\s*setSheetUp\(false\);[^}]*if \(takePaneSearch\(key, paneId\)\) openFind\(""\);/);
  });
});

describe("the top bar's ⋯ is More, the pane's menu", () => {
  const deps = uiDeps("ios", {
    "react-native-gesture-handler": { Directions: {}, useFlingGesture: () => ({}), useCompetingGestures: () => ({}), GestureDetector: "GestureDetector" },
    "@/haptics": { tabEdge: () => {} },
    "@/topBar": { BRANCH_MIN: 64, chipWords: () => [] },
    "./ProgramMark": { ProgramMark: "ProgramMark" },
  });
  const { PaneHeader } = load("ui/TabBar.tsx", deps) as { PaneHeader: (p: object) => unknown };
  const draw = (p: object = {}) =>
    render({ type: PaneHeader, props: { conn: { live: true, label: "MacBook Pro" }, refused: false, connecting: false, need: 0, onBack: vi.fn(), onTabs: vi.fn(), onRetry: vi.fn(), onRefused: vi.fn(), onSearch: vi.fn(), searching: false, onMore: vi.fn(), moreExpanded: false, pill: null, chips: null, children: [], ...p } }) as Node;
  it("⋯ is labelled More and opens the pane's menu, expanded while it is up", () => {
    const onMore = vi.fn();
    const more = findAll(draw({ onMore, moreExpanded: true }), (n) => n.props.accessibilityLabel === "More");
    expect(more).toHaveLength(1);
    expect(more[0]!.props.accessibilityState).toMatchObject({ expanded: true });
    (more[0]!.props.onPress as () => void)();
    expect(onMore).toHaveBeenCalledOnce();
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


describe("useClose (the ⋯ menu's Close pane and Close tab)", () => {
  const flush = () => new Promise<void>((r) => setTimeout(r, 0));
  it("asks before closing a pane that runs something; a No keeps it", async () => {
    const confirm = vi.fn(() => Promise.resolve(false));
    const holdClose = vi.fn(() => ({ ok: true }));
    const windows = [{ pid: 1, background: false, tabs: [{ index: 0, title: "project1", active: true, panes: [pane(7, { job: "vim" })] }] }];
    const deps = uiDeps("ios", {
      "@/ui/useActionScope": { useActionScope: () => ({ capture: () => () => true }) },
      "expo-router": { useRouter: () => ({ dismissTo: vi.fn() }) },
      "@/closing": await import("../src/closing"),
      "@/runtime": { fleet: { state: { hosts: [{ record: { key: "mbp" }, windows }] }, holdClose } },
      "@/topology": topology,
    });
    const { useClose } = load("ui/useClose.ts", deps) as { useClose: (...a: unknown[]) => (p: number, k: string) => void };
    useClose("mbp", 7, vi.fn(), confirm)(7, "tab");
    await flush();
    expect(confirm).toHaveBeenCalledExactlyOnceWith("Close “project1”?", "1 running command ends on your computer.", "Close Tab");
    expect(holdClose).not.toHaveBeenCalled();
    // Yes: closed as any other, with Undo
    confirm.mockResolvedValue(true);
    useClose("mbp", 7, vi.fn(), confirm)(7, "tab");
    await flush();
    expect(holdClose).toHaveBeenCalledExactlyOnceWith({ host: "mbp", pane: 7, kind: "tab", title: "project1", shown: true });
  });
});
