import { describe, expect, it, vi } from "vitest";
import * as chips from "../src/chips";
import type { HostView } from "../src/fleet";
import * as launch from "../src/launch";
import * as sheetCopy from "../src/ui/sheetCopy";
import type { Pane, Tab } from "../src/protocol/types";
import { DEFAULT_SETTINGS } from "../src/stores";
import * as topology from "../src/topology";
import { findAll, flat, load, react, render, textOf, uiDeps, type Node } from "./helpers/render";
import { stubColors } from "./helpers/themeStub";

// The New sheet (the UxNew board): New tab | Split this tab, recent folders as chips with the
// pane's own first and chosen, the program tiles that start it, the footer line. The old New tab
// and New pane routes land on it.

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
}

function sheet(o: Opts = {}) {
  const router = { push: vi.fn(), back: vi.fn(), replace: vi.fn(), dismiss: vi.fn(), canGoBack: () => true };
  const fleet = {
    openShell: vi.fn(async (_h: string, _p: number, _k: string, _cwd?: string | null) => ({ ok: true as const, pane: 42 })),
    run: vi.fn(async (_h: string, _p: number, _c: string) => ({ ok: true as const })),
    noteFolder: vi.fn(),
  };
  const host = mbp();
  // the hooks' setters, in call order: [mode, chosen folder] of the sheet, then useLaunch's
  const setters: ReturnType<typeof vi.fn>[] = [];
  let states = 0;
  const reactStub = {
    ...react,
    useState: (initial: unknown) => {
      const i = states++;
      const set = vi.fn();
      setters.push(set);
      const value = typeof initial === "function" ? (initial as () => unknown)() : initial;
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
    "./sheetCopy": sheetCopy,
    "./Button": { Button: "Button" },
    "./FilterChip": { FilterChip: "FilterChip" },
    "./newTab": {
      basePane: () => 3,
      canNewPane: () => o.splittable ?? true,
      openNewTab: async (_h: HostView, _c: () => boolean, beside: number | null, cwd: string | null = null) => fleet.openShell("mbp", beside ?? 3, "tab", cwd),
    },
    "./Notice": { ErrorText: "ErrorText" },
    "./Rows": { Group: "Group", Segmented: "Segmented" },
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

const chipLabels = (tree: unknown) => findAll(tree, (n) => n.type === "FilterChip").map((n) => n.props.label);
const tiles = (tree: unknown) => findAll(tree, (n) => n.props.accessibilityRole === "button" && String(n.props.accessibilityHint ?? "").endsWith("starts it"));
const tile = (tree: unknown, title: string) => tiles(tree).find((n) => String(n.props.accessibilityLabel).startsWith(`${title},`))!;
const settle = () => new Promise((r) => setTimeout(r, 0));

describe("New sheet: title, switch, folders, tiles, footer", () => {
  const s = sheet({ recent: ["/Users/me/code/project2", "/Users/me/code/project1", "/Users/me/code/api"] });

  it("is titled New, on the computer", () => {
    const frame = findAll(s.tree, (n) => n.type === "SheetFrame")[0]!;
    expect([frame.props.title, frame.props.subtitle, frame.props.board]).toEqual(["New", "MacBook Pro", "new"]);
  });

  it("opened from a pane that can split: New tab | Split this tab, New tab chosen", () => {
    const seg = findAll(s.tree, (n) => n.type === "Segmented")[0]!;
    expect((seg.props.options as { label: string }[]).map((x) => x.label)).toEqual(["New tab", "Split this tab"]);
    expect(seg.props.value).toBe("tab");
  });

  it("folder chips: the pane's own first (with the folder mark) and chosen, then recent ones once, then Other…", () => {
    expect(chipLabels(s.tree)).toEqual(["~/code/project1", "~/code/project2", "~/code/api", "Other…"]);
    const chipNodes = findAll(s.tree, (n) => n.type === "FilterChip");
    expect(chipNodes.map((n) => n.props.selected)).toEqual([true, false, false, false]);
    expect(chipNodes.map((n) => n.props.icon ?? null)).toEqual(["folder", null, null, null]);
    // the New board: every folder chip's word in JetBrains Mono, Other… too
    expect(chipNodes.map((n) => n.props.mono)).toEqual([true, true, true, true]);
  });

  it("four tiles in the board's order, each saying where it starts", () => {
    expect(tiles(s.tree).map((n) => n.props.accessibilityLabel)).toEqual([
      "Claude Code, starts in project1",
      "Codex, starts in project1",
      "OpenCode, starts in project1",
      "Shell, starts in project1",
    ]);
  });

  it("the footer: a tap starts it, on the computer, beside the tab", () => {
    expect(findAll(s.tree, (n) => n.type === "Text").map(textOf)).toContain("A tap starts it. On MacBook Pro, beside project1.");
  });
});

describe("New sheet: what changes it", () => {
  it("no recent folders yet: the pane's folder and Other… only", () => {
    expect(chipLabels(sheet().tree)).toEqual(["~/code/project1", "Other…"]);
  });

  it("without a pane to split (All tabs' + New tab) the switch is absent", () => {
    expect(findAll(sheet({ params: { key: "mbp", from: "sheet" } }).tree, (n) => n.type === "Segmented")).toHaveLength(0);
    expect(findAll(sheet({ splittable: false }).tree, (n) => n.type === "Segmented")).toHaveLength(0);
  });

  it("a chip tapped is chosen; the tiles then say they start there", () => {
    const s = sheet({ recent: ["/Users/me/code/api"], chosen: "/Users/me/code/api" });
    expect(findAll(s.tree, (n) => n.type === "FilterChip").map((n) => n.props.selected)).toEqual([false, true, false]);
    expect(tile(s.tree, "Codex").props.accessibilityLabel).toBe("Codex, starts in api");
  });

  it("Other… opens today's Change folder browser for the pane", () => {
    const s = sheet();
    const other = findAll(s.tree, (n) => n.type === "FilterChip" && n.props.label === "Other…")[0]!;
    (other.props.onPress as () => void)();
    expect(s.router.push).toHaveBeenCalledWith({ pathname: "/chips", params: { key: "mbp", pane: "3", menu: "dirs" } });
  });
});

describe("New sheet: a tile starts it", () => {
  it("Ask before running off: opens the tab beside the pane, types the program, keeps the folder, goes there", async () => {
    const s = sheet();
    (tile(s.tree, "Claude Code").props.onPress as () => void)();
    await settle();
    expect(s.fleet.openShell).toHaveBeenCalledWith("mbp", 3, "tab", null);
    expect(s.fleet.run.mock.calls.map((c) => c[2])).toEqual(["claude"]);
    expect(s.fleet.noteFolder).toHaveBeenCalledWith("mbp", "/Users/me/code/project1");
    // opened from the pane (its ⋯): one sheet closes, the new pane takes the pane's place
    expect(s.router.dismiss).toHaveBeenCalledWith(1);
    expect(s.router.replace).toHaveBeenCalledWith({ pathname: "/host/[key]/pane/[id]", params: { key: "mbp", id: "42" } });
  });

  it("another folder chosen: cd there first, the program only once there; that folder is kept", async () => {
    const s = sheet({ recent: ["/Users/me/code/api"], chosen: "/Users/me/code/api" });
    (tile(s.tree, "Claude Code").props.onPress as () => void)();
    await settle();
    expect(s.fleet.run.mock.calls.map((c) => c[2])).toEqual(["cd /Users/me/code/api && claude"]);
    expect(s.fleet.noteFolder).toHaveBeenCalledWith("mbp", "/Users/me/code/api");
  });

  it("Split this tab in another folder: the split pane goes there before the program starts", async () => {
    const s = sheet({ initial: "split", recent: ["/Users/me/code/api"], chosen: "/Users/me/code/api" });
    (tile(s.tree, "Claude Code").props.onPress as () => void)();
    await settle();
    expect(s.fleet.openShell).toHaveBeenCalledWith("mbp", 3, "pane", null);
    // typed into the new pane (42), not the one split
    expect(s.fleet.run.mock.calls.map((c) => [c[1], c[2]])).toEqual([[42, "cd /Users/me/code/api && claude"]]);
  });

  it("a computer that takes the folder with the open: the tab opens there, the program typed with no cd", async () => {
    const s = sheet({ recent: ["/Users/me/code/api"], chosen: "/Users/me/code/api", opensIn: true });
    (tile(s.tree, "Claude Code").props.onPress as () => void)();
    await settle();
    expect(s.fleet.openShell).toHaveBeenCalledWith("mbp", 3, "tab", "/Users/me/code/api");
    expect(s.fleet.run.mock.calls.map((c) => c[2])).toEqual(["claude"]);
    expect(s.fleet.noteFolder).toHaveBeenCalledWith("mbp", "/Users/me/code/api");
  });

  it("a chosen folder its chip no longer shows (gone from the computer) falls back to the pane's own", async () => {
    const s = sheet({ recent: [], chosen: "/Users/me/code/gone" });
    expect(tile(s.tree, "Shell").props.spokenLabel ?? tile(s.tree, "Shell").props.accessibilityLabel).toContain("project1");
    (tile(s.tree, "Claude Code").props.onPress as () => void)();
    await settle();
    expect(s.fleet.run.mock.calls.map((c) => c[2])).toEqual(["claude"]);
    expect(s.fleet.noteFolder).toHaveBeenCalledWith("mbp", "/Users/me/code/project1");
  });

  it("Split this tab splits the pane", async () => {
    const s = sheet({ initial: "split" });
    expect(findAll(s.tree, (n) => n.type === "Segmented")[0]!.props.value).toBe("split");
    (tile(s.tree, "Shell").props.onPress as () => void)();
    await settle();
    expect(s.fleet.openShell).toHaveBeenCalledWith("mbp", 3, "pane", null);
    expect(s.fleet.run).not.toHaveBeenCalled();
  });

  it("Ask before running on: nothing is sent; Run this? holds what it will type", async () => {
    const s = sheet({ askBeforeRun: true });
    (tile(s.tree, "Codex").props.onPress as () => void)();
    await settle();
    expect(s.fleet.openShell).not.toHaveBeenCalled();
    expect(s.fleet.run).not.toHaveBeenCalled();
    const asked = s.setters.flatMap((set) => set.mock.calls.map((c) => c[0])).find((v) => typeof v === "object" && v !== null && "commands" in v);
    expect(asked).toMatchObject({ program: { id: "codex" }, commands: ["codex"], folder: "/Users/me/code/project1" });
    const confirm = render({ type: s.ConfirmProgram, props: { start: asked, host: "MacBook Pro", children: [] } });
    // the NewAsk board: the question is the sheet's title (the program's name), the body the commands
    expect(findAll(confirm, (n: Node) => n.props.accessibilityRole === "header")).toHaveLength(0);
    expect(s.confirmTitle(asked, "MacBook Pro")).toBe("Run Codex on MacBook Pro?");
    expect(findAll(confirm, (n: Node) => n.props.accessibilityLabel === "Command: codex")).toHaveLength(1);
  });

  it("Ask before running on, a shell in its own folder types nothing: it starts at once", async () => {
    const s = sheet({ askBeforeRun: true });
    (tile(s.tree, "Shell").props.onPress as () => void)();
    await settle();
    expect(s.fleet.openShell).toHaveBeenCalledTimes(1);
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
