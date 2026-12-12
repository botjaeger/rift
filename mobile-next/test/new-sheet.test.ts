import { describe, expect, it, vi } from "vitest";
import * as chips from "../src/chips";
import type { HostView } from "../src/fleet";
import * as launch from "../src/launch";
import type { Pane, Tab } from "../src/protocol/types";
import { DEFAULT_SETTINGS } from "../src/stores";
import * as topology from "../src/topology";
import { findAll, flat, load, react, render, uiDeps, type Node } from "./helpers/render";
import { stubColors } from "./helpers/themeStub";

// The New tab sheet (the Stitch New tab render): the Shell and Claude tiles, the recent folders
// with the pane's own first and chosen, Browse…, Open at the foot. The old New tab and New pane
// routes land on it.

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
  /** Sets the chosen folder (the sheet's second useState) as a tap would have. */
  chosen?: string;
  /** The computer takes the folder with the open (feature `open_cwd`). */
  opensIn?: boolean;
  /** Sets the chosen tile (the sheet's first useState) as a tap would have. */
  program?: "shell" | "claude";
}

function sheet(o: Opts = {}) {
  const router = { push: vi.fn(), back: vi.fn(), replace: vi.fn(), dismiss: vi.fn(), canGoBack: () => true };
  const fleet = {
    openShell: vi.fn(async (_h: string, _p: number, _k: string, _cwd?: string | null) => ({ ok: true as const, pane: 42 })),
    run: vi.fn(async (_h: string, _p: number, _c: string) => ({ ok: true as const })),
    noteFolder: vi.fn(),
  };
  const host = mbp();
  // the hooks' setters, in call order: [tile, chosen folder] of the sheet, then useLaunch's
  const setters: ReturnType<typeof vi.fn>[] = [];
  let states = 0;
  const reactStub = {
    ...react,
    useState: (initial: unknown) => {
      const i = states++;
      const set = vi.fn();
      setters.push(set);
      const value = typeof initial === "function" ? (initial as () => unknown)() : initial;
      if (i === 0 && o.program) return [launch.PROGRAMS.find((p) => p.id === o.program), set];
      return [i === 1 && o.chosen !== undefined ? o.chosen : value, set];
    },
  };
  const deps = uiDeps("ios", {
    react: reactStub,
    "react-native": { ...(uiDeps("ios")["react-native"] as object), AccessibilityInfo: { announceForAccessibility: vi.fn() } },
    "expo-router": { useRouter: () => router, useLocalSearchParams: () => o.params ?? { key: "mbp", pane: "3" } },
    "@/ui/useActionScope": { useActionScope: () => ({ capture: () => () => true, leave: () => true }) },
    "@/chips": chips,
    "@/fleet": { canOperate: () => true, opensIn: () => o.opensIn ?? false },
    "@/launch": launch,
    "@/topology": topology,
    "@/runtime": {
      fleet,
      authenticate: vi.fn(async () => ({ ok: true })),
      useApp: () => ({ hosts: [host], recentFolders: { mbp: o.recent ?? [] }, settings: { ...DEFAULT_SETTINGS, askBeforeRun: !!o.askBeforeRun } }),
      useLock: () => ({ locked: false, covered: false }),
    },
    "./Avatar": { Tile: "Tile" },
    "./Button": { Button: "Button" },
    "./newTab": {
      basePane: () => 3,
      canNewPane: () => o.splittable ?? true,
      openNewTab: async (_h: HostView, _c: () => boolean, beside: number | null, cwd: string | null = null) => fleet.openShell("mbp", beside ?? 3, "tab", cwd),
    },
    "./Notice": { ErrorText: "ErrorText" },
    "./Rows": { CHEVRON: 12, Group: "Group", RowCard: "RowCard", RowStack: "RowStack" },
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
  return { tree, router, fleet, setters, ConfirmProgram, confirmTitle, SheetNote };
}

const folderLabels = (tree: unknown) => findAll(tree, (n) => n.props.accessibilityRole === "radio" && String(n.props.accessibilityLabel).startsWith("~")).map((n) => n.props.accessibilityLabel);
const tiles = (tree: unknown) => findAll(tree, (n) => n.props.accessibilityRole === "radio" && /^(Shell|Claude),/.test(String(n.props.accessibilityLabel)));
const tile = (tree: unknown, title: string) => tiles(tree).find((n) => String(n.props.accessibilityLabel).startsWith(`${title},`))!;
const frameOf = (tree: unknown) => findAll(tree, (n) => n.type === "SheetFrame")[0]!;
/** The sheet's foot: Open (or Run this?'s buttons). */
const openButton = (tree: unknown) => frameOf(tree).props.footer as { type: unknown; props: { label: string; variant: string; onPress: () => void } };
const settle = () => new Promise((r) => setTimeout(r, 0));

describe("New tab sheet (the Stitch New tab render): tiles, recent folders, Browse…, Open", () => {
  const s = sheet({ recent: ["/Users/me/code/project2", "/Users/me/code/project1", "/Users/me/code/api"] });

  it("is titled New tab, with Done (R2) and no subtitle", () => {
    const frame = frameOf(s.tree);
    expect([frame.props.title, frame.props.subtitle, frame.props.board, frame.props.done]).toEqual(["New tab", undefined, "new", true]);
  });

  it("two tiles, Shell then Claude, Shell chosen; a tap chooses, it starts nothing", async () => {
    expect(tiles(s.tree).map((n) => [n.props.accessibilityLabel, (n.props.accessibilityState as { checked: boolean }).checked])).toEqual([
      ["Shell, MacBook Pro", true],
      ["Claude, agent · MacBook Pro", false],
    ]);
    (tile(s.tree, "Claude").props.onPress as () => void)();
    await settle();
    expect(s.fleet.openShell).not.toHaveBeenCalled();
    expect(s.setters[0]!).toHaveBeenCalledWith(expect.objectContaining({ id: "claude" }));
  });

  it("recent folders: the pane's own first and chosen with ✓, then the computer's recent ones once; then Browse…", () => {
    expect(folderLabels(s.tree)).toEqual(["~/code/project1, this pane's folder", "~/code/project2", "~/code/api"]);
    const rows = findAll(s.tree, (n) => n.props.accessibilityRole === "radio" && String(n.props.accessibilityLabel).startsWith("~"));
    expect(rows.map((n) => (n.props.accessibilityState as { checked: boolean }).checked)).toEqual([true, false, false]);
    expect(rows.map((n) => findAll(n, (m) => m.type === "Icon" && m.props.name === "check").length)).toEqual([1, 0, 0]);
    expect(findAll(s.tree, (n) => n.props.accessibilityLabel === "Browse…")).toHaveLength(1);
  });

  it("Open: the sheet's one primary (R4), pinned at its foot", () => {
    expect(openButton(s.tree).props).toMatchObject({ label: "Open", variant: "primary" });
    expect(findAll(s.tree, (n) => n.type === "Button" && n.props.variant === "primary")).toHaveLength(0);
  });
});

describe("New tab sheet: what changes it", () => {
  it("no recent folders yet: the pane's folder only, and Browse…", () => {
    expect(folderLabels(sheet().tree)).toEqual(["~/code/project1, this pane's folder"]);
  });

  it("from Home (no pane): the active pane's folder first, said as such", () => {
    expect(folderLabels(sheet({ params: { key: "mbp", from: "home" } }).tree)).toEqual(["~/code/project1, the active pane's folder"]);
  });

  it("opened with mode split from a pane that can split: titled Split this tab; with no pane to split, New tab", () => {
    expect(frameOf(sheet({ initial: "split" }).tree).props.title).toBe("Split this tab");
    expect(frameOf(sheet({ initial: "split", splittable: false }).tree).props.title).toBe("New tab");
  });

  it("a folder tapped is chosen (tinted, ✓)", () => {
    const s = sheet({ recent: ["/Users/me/code/api"], chosen: "/Users/me/code/api" });
    const rows = findAll(s.tree, (n) => n.props.accessibilityRole === "radio" && String(n.props.accessibilityLabel).startsWith("~"));
    expect(rows.map((n) => (n.props.accessibilityState as { checked: boolean }).checked)).toEqual([false, true]);
  });

  it("Browse… opens today's Change folder browser for the pane", () => {
    const s = sheet();
    (findAll(s.tree, (n) => n.props.accessibilityLabel === "Browse…")[0]!.props.onPress as () => void)();
    expect(s.router.push).toHaveBeenCalledWith({ pathname: "/chips", params: { key: "mbp", pane: "3", menu: "dirs" } });
  });

  it("Home's search runs its command in the new shell: the Shell tile says so, Open types it", async () => {
    const s = sheet({ params: { key: "mbp", from: "home", run: "pnpm dev" } });
    expect(tile(s.tree, "Shell").props.accessibilityLabel).toBe("Shell, runs pnpm dev");
    openButton(s.tree).props.onPress();
    await settle();
    expect(s.fleet.run.mock.calls.map((c) => c[2])).toEqual(["pnpm dev"]);
  });
});

describe("New tab sheet: Open starts the chosen tile", () => {
  it("Ask before running off: opens the tab beside the pane, types the program, keeps the folder, goes there", async () => {
    const s = sheet({ program: "claude" });
    openButton(s.tree).props.onPress();
    await settle();
    expect(s.fleet.openShell).toHaveBeenCalledWith("mbp", 3, "tab", null);
    expect(s.fleet.run.mock.calls.map((c) => c[2])).toEqual(["claude"]);
    expect(s.fleet.noteFolder).toHaveBeenCalledWith("mbp", "/Users/me/code/project1");
    // opened from the pane (its ⋯): one sheet closes, the new pane takes the pane's place
    expect(s.router.dismiss).toHaveBeenCalledWith(1);
    expect(s.router.replace).toHaveBeenCalledWith({ pathname: "/host/[key]/pane/[id]", params: { key: "mbp", id: "42" } });
  });

  it("another folder chosen: cd there first, the program only once there; that folder is kept", async () => {
    const s = sheet({ program: "claude", recent: ["/Users/me/code/api"], chosen: "/Users/me/code/api" });
    openButton(s.tree).props.onPress();
    await settle();
    expect(s.fleet.run.mock.calls.map((c) => c[2])).toEqual(["cd /Users/me/code/api && claude"]);
    expect(s.fleet.noteFolder).toHaveBeenCalledWith("mbp", "/Users/me/code/api");
  });

  it("Split this tab in another folder: the split pane goes there before the program starts", async () => {
    const s = sheet({ program: "claude", initial: "split", recent: ["/Users/me/code/api"], chosen: "/Users/me/code/api" });
    openButton(s.tree).props.onPress();
    await settle();
    expect(s.fleet.openShell).toHaveBeenCalledWith("mbp", 3, "pane", null);
    // typed into the new pane (42), not the one split
    expect(s.fleet.run.mock.calls.map((c) => [c[1], c[2]])).toEqual([[42, "cd /Users/me/code/api && claude"]]);
  });

  it("a computer that takes the folder with the open: the tab opens there, the program typed with no cd", async () => {
    const s = sheet({ program: "claude", recent: ["/Users/me/code/api"], chosen: "/Users/me/code/api", opensIn: true });
    openButton(s.tree).props.onPress();
    await settle();
    expect(s.fleet.openShell).toHaveBeenCalledWith("mbp", 3, "tab", "/Users/me/code/api");
    expect(s.fleet.run.mock.calls.map((c) => c[2])).toEqual(["claude"]);
    expect(s.fleet.noteFolder).toHaveBeenCalledWith("mbp", "/Users/me/code/api");
  });

  it("a chosen folder its row no longer shows (gone from the computer) falls back to the pane's own", async () => {
    const s = sheet({ program: "claude", recent: [], chosen: "/Users/me/code/gone" });
    openButton(s.tree).props.onPress();
    await settle();
    expect(s.fleet.run.mock.calls.map((c) => c[2])).toEqual(["claude"]);
    expect(s.fleet.noteFolder).toHaveBeenCalledWith("mbp", "/Users/me/code/project1");
  });

  it("Split this tab splits the pane; a shell in its own folder types nothing", async () => {
    const s = sheet({ initial: "split" });
    openButton(s.tree).props.onPress();
    await settle();
    expect(s.fleet.openShell).toHaveBeenCalledWith("mbp", 3, "pane", null);
    expect(s.fleet.run).not.toHaveBeenCalled();
  });

  it("Ask before running on: nothing is sent; Run this? holds what it will type", async () => {
    const s = sheet({ program: "claude", askBeforeRun: true });
    openButton(s.tree).props.onPress();
    await settle();
    expect(s.fleet.openShell).not.toHaveBeenCalled();
    expect(s.fleet.run).not.toHaveBeenCalled();
    const asked = s.setters.flatMap((set) => set.mock.calls.map((c) => c[0])).find((v) => typeof v === "object" && v !== null && "commands" in v);
    expect(asked).toMatchObject({ program: { id: "claude" }, commands: ["claude"], folder: "/Users/me/code/project1" });
    const confirm = render({ type: s.ConfirmProgram, props: { start: asked, host: "MacBook Pro", children: [] } });
    // the NewAsk board: the question is the sheet's title (the program's name), the body the commands
    expect(findAll(confirm, (n: Node) => n.props.accessibilityRole === "header")).toHaveLength(0);
    expect(s.confirmTitle(asked, "MacBook Pro")).toBe("Run Claude on MacBook Pro?");
    expect(findAll(confirm, (n: Node) => n.props.accessibilityLabel === "Command: claude")).toHaveLength(1);
  });

  it("Ask before running on, a shell in its own folder types nothing: it starts at once", async () => {
    const s = sheet({ askBeforeRun: true });
    openButton(s.tree).props.onPress();
    await settle();
    expect(s.fleet.openShell).toHaveBeenCalledTimes(1);
  });

  it("Ask before running on, Home's command: Run this? holds it before anything is typed", async () => {
    const s = sheet({ askBeforeRun: true, params: { key: "mbp", from: "home", run: "rm -rf build" } });
    openButton(s.tree).props.onPress();
    await settle();
    expect(s.fleet.openShell).not.toHaveBeenCalled();
    const asked = s.setters.flatMap((set) => set.mock.calls.map((c) => c[0])).find((v) => typeof v === "object" && v !== null && "commands" in v);
    expect(asked).toMatchObject({ program: { id: "shell" }, commands: ["rm -rf build"] });
  });
});

describe("a New sheet that only says why (the NewOffline, NewNoTab and NewNotFound boards)", () => {
  it("says it in the text colour at 14.5; only a computer not found is red", () => {
    const s = sheet({});
    const note = (error: boolean) => render({ type: s.SheetNote, props: { error, children: "MacBook Pro has no tab to open one beside." } }) as Node;
    const words = (n: Node) => findAll(n, (x) => x.type === "Text")[0]!;
    expect(flat(words(note(false)).props.style)).toMatchObject({ fontSize: 14.5, color: stubColors.text });
    expect(flat(words(note(true)).props.style)).toMatchObject({ fontSize: 14.5, color: stubColors.error });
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
