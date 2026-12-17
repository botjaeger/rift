import { describe, expect, it, vi } from "vitest";
import * as chips from "../src/chips";
import type { HostView } from "../src/fleet";
import * as launch from "../src/launch";
import type { Pane, Tab } from "../src/protocol/types";
import { DEFAULT_SETTINGS } from "../src/stores";
import * as topology from "../src/topology";
import { findAll, flat, load, react, render, uiDeps, type Node } from "./helpers/render";
import { stubColors } from "./helpers/themeStub";

// The New tab sheet: the recent folders with the pane's own first and chosen, Browse… in place, and
// the four programs, each starting at once. The old New tab and New pane routes land on it.

const pane = (id: number, cwd: string | null): Pane => ({ id, active: true, cwd, job: null, last_command: null, last_exit: null }) as Pane;
const tab = (index: number, title: string, panes: Pane[]): Tab => ({ index, title, active: index === 0, panes }) as Tab;

const mbp = (): HostView =>
  ({
    record: { key: "mbp", name: "MacBook Pro", addresses: [], permission: "operate", pairedAt: "2026-11-03T09:00:00Z" },
    conn: { status: "open" },
    welcome: { features: ["open"] },
    windows: [{ pid: 1, background: false, tabs: [tab(0, "project1", [pane(3, "/Users/me/code/project1")]), tab(1, "api", [pane(5, "/Users/me/code/api")])] }],
  }) as unknown as HostView;

interface Opts {
  params?: Record<string, string>;
  initial?: "tab" | "split";
  recent?: string[];
  askBeforeRun?: boolean;
  splittable?: boolean;
  /** Sets the chosen folder (the sheet's first useState) as a tap would have. */
  chosen?: string;
  /** The computer takes the folder with the open (feature `open_cwd`). */
  opensIn?: boolean;
  /** A folder opened in Browse… (the sheet's second useState). */
  browsed?: { cwd: string; parent: boolean; dirs: string[] };
  /** The computer lists any folder (feature `dirs_path`). */
  browses?: boolean;
}

function sheet(o: Opts = {}) {
  const router = { push: vi.fn(), back: vi.fn(), replace: vi.fn(), dismiss: vi.fn(), canGoBack: () => true };
  const fleet = {
    openShell: vi.fn(async (_h: string, _p: number, _k: string, _cwd?: string | null) => ({ ok: true as const, pane: 42 })),
    run: vi.fn(async (_h: string, _p: number, _c: string) => ({ ok: true as const })),
    noteFolder: vi.fn(),
    chipMenu: vi.fn(async (_h: string, _p: number, _m: string, path?: string) => ({ ok: true as const, msg: { t: "dirs", cwd: path ?? "/Users/me/code/project1", parent: true, dirs: ["src"], more: false } })),
  };
  const host = mbp();
  // the hooks' setters, in call order: [chosen folder, browsed folder] of the sheet, then the rest
  const setters: ReturnType<typeof vi.fn>[] = [];
  let states = 0;
  const reactStub = {
    ...react,
    useEffect: (fn: () => void) => void fn(),
    useState: (initial: unknown) => {
      const i = states++;
      const set = vi.fn();
      setters.push(set);
      const value = typeof initial === "function" ? (initial as () => unknown)() : initial;
      if (i === 0 && o.chosen !== undefined) return [o.chosen, set];
      return [i === 1 && o.browsed ? o.browsed : value, set];
    },
  };
  // the sheet gains focus after its effects ran, and its visit begins there: what was captured
  // before belongs to no visit
  let focused = false;
  const onFocus: (() => void)[] = [];
  const capture = () => {
    const visit = focused;
    return () => visit;
  };
  const deps = uiDeps("ios", {
    react: reactStub,
    "react-native": { ...(uiDeps("ios")["react-native"] as object), AccessibilityInfo: { announceForAccessibility: vi.fn() } },
    "expo-router": { useRouter: () => router, useLocalSearchParams: () => o.params ?? { key: "mbp", pane: "3" }, useFocusEffect: (fn: () => void) => void onFocus.push(fn) },
    "./useActionScope": { useActionScope: () => ({ capture, leave: () => true }) },
    "@/ui/useActionScope": { useActionScope: () => ({ capture, leave: () => true }) },
    "@/chips": chips,
    "@/fleet": { canOperate: () => true, opensIn: () => o.opensIn ?? false, hasFeature: () => o.browses ?? false },
    "@/launch": launch,
    "@/topology": topology,
    "@/runtime": {
      fleet,
      authenticate: vi.fn(async () => ({ ok: true })),
      useApp: () => ({ hosts: [host], recentFolders: { mbp: o.recent ?? [] }, settings: { ...DEFAULT_SETTINGS, askBeforeRun: !!o.askBeforeRun } }),
      useLock: () => ({ locked: false, covered: false }),
    },
    "./ProgramMark": { ProgramMark: "ProgramMark" },
    "./Button": { Button: "Button" },
    "./newTab": {
      basePane: () => 3,
      canNewPane: () => o.splittable ?? true,
      openNewTab: async (_h: HostView, _c: () => boolean, beside: number | null, cwd: string | null = null) => fleet.openShell("mbp", beside ?? 3, "tab", cwd),
    },
    "./Notice": { ErrorText: "ErrorText" },
    "./SheetFrame": { SheetFrame: "SheetFrame", SheetButtons: "SheetButtons" },
    "./StartTab": { canStartTab: () => false, StartTab: "StartTab" },
  });
  const { NewSheet, ConfirmProgram, confirmTitle, SheetNote } = load("ui/NewSheet.tsx", deps) as {
    NewSheet: (p: object) => unknown;
    ConfirmProgram: (p: object) => unknown;
    confirmTitle: (start: unknown, host: string) => string;
    SheetNote: (p: object) => unknown;
  };
  const tree = render({ type: NewSheet, props: { initial: o.initial, children: [] } });
  focused = true;
  for (const fn of onFocus) fn();
  return { tree, router, fleet, setters, ConfirmProgram, confirmTitle, SheetNote };
}

const folderRows = (tree: unknown) => findAll(tree, (n) => n.props.accessibilityRole === "radio");
const folderLabels = (tree: unknown) => folderRows(tree).map((n) => n.props.accessibilityLabel);
const frameOf = (tree: unknown) => findAll(tree, (n) => n.type === "SheetFrame")[0]!;
/** The programs at the sheet's foot. */
const tiles = (tree: unknown) => findAll(render(frameOf(tree).props.footer), (n) => n.props.accessibilityRole === "button");
const start = async (tree: unknown, title: string) => {
  (tiles(tree).find((n) => String(n.props.accessibilityLabel).startsWith(`Open ${title}`))!.props.onPress as () => void)();
  await settle();
};
const row = (tree: unknown, name: string) => findAll(tree, (n) => n.props.accessibilityLabel === name)[0]!;
const settle = () => new Promise((r) => setTimeout(r, 0));
const askedFor = (s: ReturnType<typeof sheet>) => s.setters.flatMap((set) => set.mock.calls.map((c) => c[0])).find((v) => typeof v === "object" && v !== null && "commands" in v);

describe("New tab sheet: folders, Browse…, the programs", () => {
  const s = sheet({ recent: ["/Users/me/code/project2", "/Users/me/code/project1", "/Users/me/code/api"] });

  it("is titled New tab, with ✕ and no subtitle", () => {
    const frame = frameOf(s.tree);
    expect([frame.props.title, frame.props.subtitle, frame.props.board, frame.props.done]).toEqual(["New tab", undefined, "new", true]);
  });

  it("four programs at the foot, each saying where it opens", () => {
    expect(tiles(s.tree).map((n) => n.props.accessibilityLabel)).toEqual(["Shell", "Claude", "Codex", "OpenCode"].map((p) => `Open ${p} in ~/code/project1`));
  });

  it("the pane's own folder first and chosen with ✓, then the recent ones once; then Browse…", () => {
    expect(folderLabels(s.tree)).toEqual(["~/code/project1", "~/code/project2", "~/code/api"]);
    expect(folderRows(s.tree).map((n) => (n.props.accessibilityState as { checked: boolean }).checked)).toEqual([true, false, false]);
    expect(folderRows(s.tree).map((n) => findAll(n, (m) => m.type === "Icon" && m.props.name === "check").length)).toEqual([1, 0, 0]);
    expect(row(s.tree, "Browse…")).toBeDefined();
  });

  it("shows where a folder is only when two have its name", () => {
    const words = (t: unknown) => folderRows(t).map((n) => findAll(n, (m) => m.type === "Text").map((m) => String(m.props.children ?? "")).join("|"));
    expect(words(s.tree)).toEqual(["project1|", "project2|", "api|"]);
    expect(words(sheet({ recent: ["/Users/me/old/project1", "/Users/me/code/api"] }).tree)).toEqual(["project1|~/code/project1", "project1|~/old/project1", "api|"]);
  });
});

describe("New tab sheet: what changes it", () => {
  it("no recent folders yet: the pane's folder only, and Browse…", () => {
    expect(folderLabels(sheet().tree)).toEqual(["~/code/project1"]);
  });

  it("from Home (no pane): the active pane's folder first", () => {
    expect(folderLabels(sheet({ params: { key: "mbp", from: "home" } }).tree)).toEqual(["~/code/project1"]);
  });

  it("opened with mode split from a pane that can split: titled Split this tab; with no pane to split, New tab", () => {
    expect(frameOf(sheet({ initial: "split" }).tree).props.title).toBe("Split this tab");
    expect(frameOf(sheet({ initial: "split", splittable: false }).tree).props.title).toBe("New tab");
  });

  it("a folder tapped is chosen, and the programs open there", () => {
    const s = sheet({ recent: ["/Users/me/code/api"], chosen: "/Users/me/code/api" });
    expect(folderRows(s.tree).map((n) => (n.props.accessibilityState as { checked: boolean }).checked)).toEqual([false, true]);
    expect(tiles(s.tree)[0]!.props.accessibilityLabel).toBe("Open Shell in ~/code/api");
  });

  it("Browse… lists the computer's folders in the sheet; an older Rift's opens Change folder", async () => {
    const s = sheet({ browses: true });
    (row(s.tree, "Browse…").props.onPress as () => void)();
    await settle();
    expect(s.fleet.chipMenu).toHaveBeenCalledWith("mbp", 3, "dirs", undefined);
    expect(s.setters[1]!).toHaveBeenCalledWith({ cwd: "/Users/me/code/project1", parent: true, dirs: ["src"] });
    expect(s.router.push).not.toHaveBeenCalled();
    const old = sheet();
    (row(old.tree, "Browse…").props.onPress as () => void)();
    expect(old.router.push).toHaveBeenCalledWith({ pathname: "/chips", params: { key: "mbp", pane: "3", menu: "dirs" } });
  });

  it("in a folder: its path as the title with ‹, Parent folder, its folders, and the programs open there", async () => {
    const s = sheet({ browses: true, browsed: { cwd: "/Users/me/code", parent: true, dirs: ["api", "it's"] } });
    expect([frameOf(s.tree).props.title, typeof frameOf(s.tree).props.onBack]).toEqual(["~/code", "function"]);
    (row(s.tree, "api").props.onPress as () => void)();
    (row(s.tree, "Parent folder").props.onPress as () => void)();
    expect(s.fleet.chipMenu.mock.calls.map((c) => c[3])).toEqual(["/Users/me/code/api", "/Users/me"]);
    // a typed cd cannot carry a quote: not offered without the folder in the open itself
    expect(row(s.tree, "it's")).toBeUndefined();
    expect(row(sheet({ browses: true, opensIn: true, browsed: { cwd: "/Users/me/code", parent: true, dirs: ["it's"] } }).tree, "it's")).toBeDefined();
    await start(s.tree, "Claude");
    expect(s.fleet.run.mock.calls.map((c) => c[2])).toEqual(["cd /Users/me/code && claude"]);
  });

  it("Home's search runs its command as the sheet opens, once", async () => {
    const s = sheet({ params: { key: "mbp", from: "home", run: "pnpm dev" } });
    await settle();
    expect(s.fleet.openShell).toHaveBeenCalledTimes(1);
    expect(s.fleet.run.mock.calls.map((c) => c[2])).toEqual(["pnpm dev"]);
    // and goes to the new tab: the sheet does not stay open over it
    expect(s.router.dismiss).toHaveBeenCalledWith(1);
    expect(s.router.push).toHaveBeenCalledWith({ pathname: "/host/[key]/pane/[id]", params: { key: "mbp", id: "42" } });
  });
});

describe("New tab sheet: a program starts at a tap", () => {
  it("Ask before running off: opens the tab beside the pane, types the program, keeps the folder, goes there", async () => {
    const s = sheet();
    await start(s.tree, "Claude");
    expect(s.fleet.openShell).toHaveBeenCalledWith("mbp", 3, "tab", null);
    expect(s.fleet.run.mock.calls.map((c) => c[2])).toEqual(["claude"]);
    expect(s.fleet.noteFolder).toHaveBeenCalledWith("mbp", "/Users/me/code/project1");
    // opened from the pane (its ⋯): one sheet closes, the new pane takes the pane's place
    expect(s.router.dismiss).toHaveBeenCalledWith(1);
    expect(s.router.replace).toHaveBeenCalledWith({ pathname: "/host/[key]/pane/[id]", params: { key: "mbp", id: "42" } });
  });

  it("another folder chosen: cd there first, the program only once there; that folder is kept", async () => {
    const s = sheet({ recent: ["/Users/me/code/api"], chosen: "/Users/me/code/api" });
    await start(s.tree, "Codex");
    expect(s.fleet.run.mock.calls.map((c) => c[2])).toEqual(["cd /Users/me/code/api && codex"]);
    expect(s.fleet.noteFolder).toHaveBeenCalledWith("mbp", "/Users/me/code/api");
  });

  it("Split this tab in another folder: the split pane goes there before the program starts", async () => {
    const s = sheet({ initial: "split", recent: ["/Users/me/code/api"], chosen: "/Users/me/code/api" });
    await start(s.tree, "Claude");
    expect(s.fleet.openShell).toHaveBeenCalledWith("mbp", 3, "pane", null);
    // typed into the new pane (42), not the one split
    expect(s.fleet.run.mock.calls.map((c) => [c[1], c[2]])).toEqual([[42, "cd /Users/me/code/api && claude"]]);
  });

  it("a computer that takes the folder with the open: the tab opens there, the program typed with no cd", async () => {
    const s = sheet({ recent: ["/Users/me/code/api"], chosen: "/Users/me/code/api", opensIn: true });
    await start(s.tree, "Claude");
    expect(s.fleet.openShell).toHaveBeenCalledWith("mbp", 3, "tab", "/Users/me/code/api");
    expect(s.fleet.run.mock.calls.map((c) => c[2])).toEqual(["claude"]);
  });

  it("a chosen folder its row no longer shows (gone from the computer) falls back to the pane's own", async () => {
    const s = sheet({ recent: [], chosen: "/Users/me/code/gone" });
    await start(s.tree, "Claude");
    expect(s.fleet.run.mock.calls.map((c) => c[2])).toEqual(["claude"]);
    expect(s.fleet.noteFolder).toHaveBeenCalledWith("mbp", "/Users/me/code/project1");
  });

  it("Split this tab splits the pane; a shell in its own folder types nothing", async () => {
    const s = sheet({ initial: "split" });
    await start(s.tree, "Shell");
    expect(s.fleet.openShell).toHaveBeenCalledWith("mbp", 3, "pane", null);
    expect(s.fleet.run).not.toHaveBeenCalled();
  });

  it("Ask before running on: nothing is sent; Run this? holds what it will type", async () => {
    const s = sheet({ askBeforeRun: true });
    await start(s.tree, "Claude");
    expect(s.fleet.openShell).not.toHaveBeenCalled();
    expect(s.fleet.run).not.toHaveBeenCalled();
    const asked = askedFor(s);
    expect(asked).toMatchObject({ program: { id: "claude" }, commands: ["claude"], folder: "/Users/me/code/project1" });
    const confirm = render({ type: s.ConfirmProgram, props: { start: asked, host: "MacBook Pro", children: [] } });
    // the question is the sheet's title (the program's name), the body the commands
    expect(findAll(confirm, (n: Node) => n.props.accessibilityRole === "header")).toHaveLength(0);
    expect(s.confirmTitle(asked, "MacBook Pro")).toBe("Run Claude on MacBook Pro?");
    expect(findAll(confirm, (n: Node) => n.props.accessibilityLabel === "Command: claude")).toHaveLength(1);
  });

  it("Ask before running on, a shell in its own folder types nothing: it starts at once", async () => {
    const s = sheet({ askBeforeRun: true });
    await start(s.tree, "Shell");
    expect(s.fleet.openShell).toHaveBeenCalledTimes(1);
  });

  it("Ask before running on, Home's command: Run this? holds it before anything is typed", async () => {
    const s = sheet({ askBeforeRun: true, params: { key: "mbp", from: "home", run: "rm -rf build" } });
    await settle();
    expect(s.fleet.openShell).not.toHaveBeenCalled();
    expect(askedFor(s)).toMatchObject({ program: { id: "shell" }, commands: ["rm -rf build"] });
  });
});

describe("a New sheet that only says why (offline, no tab, not found)", () => {
  it("says it in the text colour at 14; only a computer not found is red", () => {
    const s = sheet({});
    const note = (error: boolean) => render({ type: s.SheetNote, props: { error, children: "MacBook Pro has no tab to open one beside." } }) as Node;
    const words = (n: Node) => findAll(n, (x) => x.type === "Text")[0]!;
    expect(flat(words(note(false)).props.style)).toMatchObject({ fontSize: 14, color: stubColors.text });
    expect(flat(words(note(true)).props.style)).toMatchObject({ fontSize: 14, color: stubColors.error });
    expect(note(true).props.accessibilityRole).toBe("alert");
  });
});

describe("the old routes land on the New sheet", () => {
  const route = (file: string) =>
    load(`app/${file}`, { react, "@/ui/NewSheet": { NewSheet: "NewSheet" } }) as { default: () => { type: unknown; props: Record<string, unknown> } };
  it("/new-tab on New tab, /new-pane on Split this tab, /new as the params say", () => {
    expect(route("new-tab.tsx").default()).toMatchObject({ type: "NewSheet", props: { initial: "tab" } });
    expect(route("new-pane.tsx").default()).toMatchObject({ type: "NewSheet", props: { initial: "split" } });
    expect(route("new.tsx").default().type).toBe("NewSheet");
    expect(route("new.tsx").default().props.initial).toBeUndefined();
  });
});
