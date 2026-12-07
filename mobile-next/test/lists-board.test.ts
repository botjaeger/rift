import { describe, expect, it, vi } from "vitest";
import * as connStatus from "../src/ui/connStatus";
import * as settingsText from "../src/ui/settingsText";
import type { ConnState, PathStatus } from "../src/protocol/client";
import { stubColors } from "./helpers/themeStub";
import { findAll, flat, load, render, textOf, uiDeps, type Node } from "./helpers/render";

// The New Lists and New Portals boards (First run, Connection, a computer's
// settings; All tabs replaced Tabs, Panes and Portals: test/all-tabs.test.ts), run as the app's own modules: the measures and words the
// planned frames draw. Pixels stay device checks.

const NOW = Date.UTC(2026, 10, 7, 12);

const conn = (over: Partial<ConnState>): ConnState =>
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

const pane = (id: number, extra: object = {}) => ({ id, active: true, cwd: null, job: null, last_command: null, last_exit: null, ...extra });
const tab = (index: number, title: string, extra: object = {}) => ({ index, title, active: index === 0, panes: [pane(index + 10)], ...extra });

const host = (key: string, name: string, c: ConnState, extra: object = {}) => ({
  record: { key, name, addresses: [], permission: "operate", pairedAt: "2026-11-03T09:00:00Z" },
  conn: c,
  gateway: null,
  welcome: null,
  windows: c.status === "open" ? [{ pid: 1, background: false, tabs: [tab(0, "project1"), tab(1, "project2")] }] : [],
  topology: c.status === "open",
  notice: null,
  lastSeen: null,
  ...extra,
});

const style = (n: Node | undefined) => flat(n?.props.style);
const byText = (tree: unknown, text: string) => findAll(tree, (n) => n.type === "Text" && textOf(n) === text)[0];

describe("First run: a plain list of steps (the New Portals board)", () => {
  const deps = uiDeps("ios", { "expo-router": { useRouter: () => ({ push: vi.fn() }) }, "./Button": { Button: "Button" } });
  const { FirstRun } = load("ui/FirstRun.tsx", deps) as { FirstRun: () => unknown };
  const tree = render({ type: FirstRun, props: { children: [] } });

  it("titled with the app's name as the identity titles a page (› rift), not Portals", () => {
    const header = findAll(tree, (n) => n.props.accessibilityRole === "header");
    expect(header.map(textOf)).toEqual(["rift", "Connect your computer"]);
    expect(findAll(tree, (n) => n.type === "Text" && textOf(n) === "›")).toHaveLength(1);
    expect(findAll(tree, (n) => textOf(n) === "Portals")).toHaveLength(0);
  });
  it("a hairline under the header, the #050505 page", () => {
    expect(style(tree as Node).backgroundColor).toBe(stubColors.bg);
    const header = findAll(tree, (n) => style(n).borderBottomWidth === 1)[0]!;
    expect(style(header)).toMatchObject({ backgroundColor: stubColors.chrome, borderBottomColor: stubColors.hairline, paddingHorizontal: 14 });
  });
  it("three steps, no card: 28 pt circles 600 14, words 16/23 with no bold runs, 22 apart", () => {
    const list = findAll(tree, (n) => n.props.accessibilityRole === "list")[0]!;
    expect(style(list)).toEqual({ gap: 22 });
    const circles = findAll(list, (n) => style(n).width === 28);
    expect(circles.map((c) => [style(c).height, style(c).borderRadius, textOf(c)])).toEqual([[28, 14, "1"], [28, 14, "2"], [28, 14, "3"]]);
    const words = byText(list, "Go to Settings › Remote access and turn it on.")!;
    expect(style(words)).toMatchObject({ fontSize: 16, lineHeight: 23, color: stubColors.text });
    expect(findAll(words, (n) => n.type === "Text")).toHaveLength(1);
  });
  it("Scan the code (the blue pairing button), then Paste a pairing link", () => {
    expect(findAll(tree, (n) => n.type === "Button").map((n) => [n.props.label, n.props.variant])).toEqual([["Scan the code", "pairing"], ["Paste a pairing link", "text"]]);
  });
});

describe("Connection sheet: one line per path, the one in use ticked, Test again at the foot", () => {
  const status = (p: PathStatus["path"], extra: Partial<PathStatus>): PathStatus => ({ path: p, state: "idle", error: null, latencyMs: null, reached: false, waitedMs: null, ...extra }) as PathStatus;
  const lan = { kind: "lan" as const, address: "192.168.1.15:7878" };
  const relay = { kind: "relay" as const, url: "wss://relay.example.com" };
  const c = conn({ path: lan, paths: [status(lan, { state: "ok", latencyMs: 2 }), status(relay, {})] });
  const push = vi.fn();
  const deps = uiDeps("ios", {
    "expo-router": { useRouter: () => ({ back: vi.fn(), replace: vi.fn(), canGoBack: () => true, push }) },
    "@/runtime": { fleet: { retry: vi.fn() }, useApp: () => ({ hosts: [host("A", "studio-mac", c)] }), useLock: () => ({ locked: false, covered: false }) },
    "@/stores": { replacedPairing: () => false },
    "./connStatus": connStatus,
    "./useNow": { useNow: () => NOW },
    "./paneLoad": { paneSteps: () => ({ steps: [], hint: null }) },
    "./PaneLoading": { PaneSteps: "PaneSteps" },
  });
  const { ConnectionSheet } = load("ui/ConnectionSheet.tsx", deps) as { ConnectionSheet: (p: object) => unknown };
  const tree = render({ type: ConnectionSheet, props: { hostKey: "A", children: [] } });

  it("opens Connection speed for this computer from its row", () => {
    const row = findAll(tree, (n) => n.props.accessibilityLabel === "Connection speed, Last round trip 2 ms")[0]!;
    (row.props.onPress as () => void)();
    expect(push).toHaveBeenCalledWith({ pathname: "/speed", params: { key: "A" } });
  });

  it("says it is connected under the title", () => {
    expect(textOf(tree)).toContain("studio-mac · connected");
  });
  it("each path: title 16, one Geist line of where and why, ✓ on the one in use", () => {
    const rows = findAll(tree, (n) => style(n).minHeight === 68);
    expect(rows.map((r) => textOf(r))).toEqual([
      "This network192.168.1.15 · in use · 2 ms",
      "Relayrelay.example.com · not needed on the same network",
      "Connection speedLast round trip 2 ms",
      "End-to-end encryptedThe relay passes bytes it cannot read.",
    ]);
    expect(rows.map((r) => findAll(r, (n) => n.type === "Icon" && n.props.name === "check").length)).toEqual([1, 0, 0, 0]);
    expect(style(byText(rows[0], "This network"))).toMatchObject({ fontSize: 16, lineHeight: 21, color: stubColors.text });
    expect(style(byText(rows[0], "192.168.1.15 · in use · 2 ms"))).toMatchObject({ fontFamily: "ui", fontSize: 13, lineHeight: 17 });
    const lock = findAll(rows[3], (n) => style(n).width === 28)[0]!;
    expect(style(lock)).toMatchObject({ height: 28, borderRadius: 8, backgroundColor: stubColors.faint });
  });
  it("Test again pinned to the foot of a sheet the board's 541 pt tall", () => {
    const root = tree as Node;
    // the board's height, never a growing root: that collapses a fitToContents sheet to nothing (seen on iOS 27)
    // iOS adds the home indicator's inset (the helper's 34) under the content: the sheet is 541
    expect(style(root)).toMatchObject({ height: 541 - 34 });
    expect(style(root).flexGrow).toBeUndefined();
    expect(style(root).flex).toBeUndefined();
    expect(root.props.collapsable).toBe(false);
    const parts = (root.props.children as unknown[]).flat().filter(Boolean) as Node[];
    const foot = parts[parts.length - 1]!;
    expect(findAll(foot, (n) => n.props.accessibilityLabel === "Test again")).toHaveLength(1);
    expect(style(foot)).toMatchObject({ paddingBottom: 0, paddingHorizontal: 16 });
    // the rows scroll between the header and the foot
    expect(parts.map((p) => p.type)).toEqual(["View", "ScrollView", "View"]);
  });
});

describe("Computer settings: Unpair as an outlined red button (the New Portals board)", () => {
  const deps = uiDeps("ios", {
    "expo-router": { useRouter: () => ({ back: vi.fn(), replace: vi.fn(), canGoBack: () => true, push: vi.fn() }), useLocalSearchParams: () => ({ key: "A" }) },
    "@/fleet": { canOperate: () => true },
    "@/runtime": { fleet: { unpair: vi.fn() }, useApp: () => ({ hosts: [host("A", "studio-mac", conn({}))], ready: true }) },
    "@/ui/connStatus": connStatus,
    "@/ui/format": { osName: (o: string) => o },
    "@/ui/Notice": { ErrorText: "ErrorText" },
    "@/ui/Button": { Button: "Button" },
    "@/ui/Rows": { CardBox: "CardBox", Group: "Group", NavRow: "NavRow", SettingsPage: "SettingsPage", SwitchRow: "SwitchRow", ValueRow: "ValueRow" },
    "@/ui/settingsText": settingsText,
    "@/ui/theme": uiDeps("ios")["./theme"],
    "@/ui/useHostNotifications": { useHostNotifications: () => ({ saving: false, change: vi.fn() }) },
    "@/ui/useLastScreen": { lastScreens: { forget: vi.fn() } },
    "@/ui/useNow": { useNow: () => NOW },
  });
  const { default: Computer } = load("app/computer.tsx", deps) as { default: () => unknown };
  const tree = render({ type: Computer, props: { children: [] } });

  it("a destructive Button, the note under it 13/18, no card row", () => {
    const unpair = findAll(tree, (n) => n.type === "Button")[0]!;
    expect([unpair.props.variant, unpair.props.label]).toEqual(["destructive", "Unpair this computer"]);
    expect(findAll(tree, (n) => n.type === "NavRow" && !!n.props.destructive)).toHaveLength(0);
    const note = byText(tree, "To pair again you need a new code from Rift on the computer.")!;
    expect(style(note)).toMatchObject({ fontSize: 13, lineHeight: 18, color: stubColors.textMuted });
  });
});
