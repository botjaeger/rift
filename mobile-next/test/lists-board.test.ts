import { readdirSync, readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import * as connStatus from "../src/ui/connStatus";
import * as paneLoad from "../src/ui/paneLoad";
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

// First run: test/start-boards.test.ts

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
    "./paneLoad": { pageLoaded: paneLoad.pageLoaded, paneSteps: () => ({ steps: [], hint: null }) },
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
  it("PATHS: a 52 pt row per path, title 15, the address in JetBrains Mono then why, a green ✓ on the one in use", () => {
    expect(findAll(tree, (n) => n.props.accessibilityRole === "header").map(textOf)).toContain("Paths");
    const rows = findAll(tree, (n) => style(n).minHeight === 52 && n.props.accessible === true && String(n.props.accessibilityLabel).includes(", "));
    const paths = rows.filter((r) => /^(This network|Relay),/.test(String(r.props.accessibilityLabel)));
    expect(paths.map((r) => textOf(r))).toEqual(["This network192.168.1.15 · in use · 2 ms", "Relayrelay.example.com · Not needed on the same network"]);
    expect(paths.map((r) => findAll(r, (n) => n.type === "Icon" && n.props.name === "check").map((i) => i.props.color))).toEqual([[stubColors.success], []]);
    expect(style(byText(paths[0], "This network"))).toMatchObject({ fontSize: 15, lineHeight: 20, color: stubColors.textBright });
    expect(style(byText(paths[0], "192.168.1.15"))).toMatchObject({ fontSize: 12.5 });
    expect(style(byText(paths[0], "192.168.1.15")).fontFamily).not.toBe("ui");
  });
  it("a path that failed keeps the muted line on one line (the ConnectionGaveUp board): the subtitle carries the red", () => {
    const gaveUp = conn({ status: "failed", failure: "gave_up", path: null, paths: [status(lan, { state: "failed", error: "refused" })] });
    const d = { ...deps, "@/runtime": { fleet: { retry: vi.fn() }, useApp: () => ({ hosts: [host("A", "studio-mac", gaveUp)] }), useLock: () => ({ locked: false, covered: false }) } };
    const { ConnectionSheet: Sheet } = load("ui/ConnectionSheet.tsx", d) as { ConnectionSheet: (p: object) => unknown };
    const t = render({ type: Sheet, props: { hostKey: "A", children: [] } });
    const row = findAll(t, (n) => /^This network,/.test(String(n.props.accessibilityLabel)))[0]!;
    const line = findAll(row, (n) => n.type === "Text" && textOf(n).startsWith("192.168.1.15 · "))[0]!;
    expect(style(line).color).toBe(stubColors.textMuted);
    expect(line.props.numberOfLines).toBe(1);
  });
  it("at an accessibility text size a path's line wraps (one line held only its address)", () => {
    const theme = deps["./theme"] as Record<string, unknown>;
    const { ConnectionSheet: Sheet } = load("ui/ConnectionSheet.tsx", { ...deps, "./theme": { ...theme, useStacked: () => true } }) as { ConnectionSheet: (p: object) => unknown };
    const t = render({ type: Sheet, props: { hostKey: "A", children: [] } });
    const row = findAll(t, (n) => /^This network,/.test(String(n.props.accessibilityLabel)))[0]!;
    const line = findAll(row, (n) => n.type === "Text" && textOf(n).startsWith("192.168.1.15 · "))[0]!;
    expect(line.props.numberOfLines).toBeUndefined();
  });
  it("Connection speed and End-to-end encrypted: each its own list, with its tile (the board's `.ico`)", () => {
    const speed = findAll(tree, (n) => n.props.accessibilityLabel === "Connection speed, Last round trip 2 ms")[0]!;
    const e2e = findAll(tree, (n) => String(n.props.accessibilityLabel ?? "").startsWith("End-to-end encrypted"))[0]!;
    expect(textOf(e2e)).toBe("End-to-end encryptedThe relay passes bytes it cannot read.");
    // each tile: 30 pt, radius 7, the raised ground with a line
    for (const r of [speed, e2e]) expect(style(findAll(r, (n) => style(n).width === 30)[0]!)).toMatchObject({ height: 30, borderRadius: 7, backgroundColor: stubColors.raised });
    const cards = findAll(tree, (n) => style(n).borderRadius === 8 && style(n).borderWidth === 1);
    expect(cards.map((c) => findAll(c, (n) => n === speed || n === e2e).length)).toEqual([0, 1, 1]);
  });
  // ConnectionLoading: the pane still waiting for its blocks (its stored screen painted) is not loaded
  // here either: the sheet asks the pane page's own rule (pageLoaded), with what the pane waits for
  it("from a pane still waiting for its blocks: THIS PANE with its steps, by the pane page's rule", () => {
    const seen: boolean[] = [];
    const followed = (over: object) => ({ host: "A", paneId: 10, state: null, screen: { alt: false }, streamEnd: null, ...over });
    const sheet = (p: object, view: string) => {
      const d = {
        ...deps,
        "@/runtime": { fleet: { retry: vi.fn() }, useApp: () => ({ hosts: [host("A", "studio-mac", c)], pane: p }), useLock: () => ({ locked: false, covered: false }) },
        "./paneLoad": { pageLoaded: paneLoad.pageLoaded, paneSteps: (i: { loaded: boolean }) => (seen.push(i.loaded), { steps: [], hint: null }) },
      };
      const { ConnectionSheet: Sheet } = load("ui/ConnectionSheet.tsx", d) as { ConnectionSheet: (p: object) => unknown };
      return render({ type: Sheet, props: { hostKey: "A", paneId: 10, view, children: [] } });
    };
    // a screen held but no blocks yet: still loading its blocks
    const waiting = sheet(followed({}), "blocks");
    expect(findAll(waiting, (n) => n.props.accessibilityRole === "header").map(textOf)).toContain("This pane");
    expect(seen).toEqual([false]);
    // a full-screen program whose stream the computer refused: the pane waits (Try now), so do the steps
    sheet(followed({ streamEnd: "denied" }), "screen");
    expect(seen).toEqual([false, false]);
    // the blocks came: no steps
    const live = sheet(followed({ state: { blocks: [] } }), "blocks");
    expect(findAll(live, (n) => n.props.accessibilityRole === "header").map(textOf)).not.toContain("This pane");
  });
  it("refused (ConnectionRefused): the red sentence alone, no steps saying it again from a pane", () => {
    const refused = conn({ status: "failed", failure: "key_mismatch", path: null, paths: [status(lan, { state: "failed", error: "key mismatch" })] });
    const d = {
      ...deps,
      "@/runtime": { fleet: { retry: vi.fn() }, useApp: () => ({ hosts: [host("A", "studio-mac", refused)], pane: { host: "A", paneId: 10, state: null, screen: null, streamEnd: null } }), useLock: () => ({ locked: false, covered: false }) },
    };
    const { ConnectionSheet: Sheet } = load("ui/ConnectionSheet.tsx", d) as { ConnectionSheet: (p: object) => unknown };
    const t = render({ type: Sheet, props: { hostKey: "A", paneId: 10, view: "blocks", children: [] } });
    expect(findAll(t, (n) => n.props.accessibilityRole === "header").map(textOf)).not.toContain("This pane");
    expect(textOf(t).split("A different computer answered at this address").length - 1).toBe(1);
  });
  it("the pane opens the sheet with what it waits for (the screen only under a full-screen program), as This pane does", () => {
    const pane = readFileSync(new URL("../src/app/host/[key]/pane/[id].tsx", import.meta.url), "utf8");
    expect(pane).toContain('view: fullScreen ? "screen" : "blocks" } });');
  });
  it("every way in with a pane passes the same view: the pane's own full-screen flag, This pane's from the pane", () => {
    const root = new URL("../src/", import.meta.url);
    const read = (p: string) => readFileSync(new URL(p, root), "utf8");
    // every source file: a new way in is checked too
    const files = (readdirSync(root, { recursive: true }) as string[]).filter((f) => /\.tsx?$/.test(f));
    const opens = files.flatMap((f) => [...read(f).matchAll(/"\/connection",\s*(?:params:\s*)?\{([^}]*)\}/g)].map((m) => ({ f, params: m[1]! })));
    // the pane, This pane, and the three without a pane (All tabs, Computers, a computer)
    expect(opens).toHaveLength(5);
    for (const o of opens.filter((x) => x.params.includes("pane:"))) expect([o.f, o.params]).toEqual([o.f, expect.stringContaining('view: fullScreen ? "screen" : "blocks"')]);
    expect(opens.filter((x) => x.params.includes("pane:")).map((x) => x.f).sort()).toEqual(["app/host/[key]/pane/[id].tsx", "app/this-pane.tsx"]);
    // This pane's flag is the one the pane sent it
    expect(read("app/host/[key]/pane/[id].tsx")).toContain('pathname: "/this-pane", params: { key, pane: String(paneId), screen: fullScreen ? "1" : "0" }');
    expect(read("app/this-pane.tsx")).toContain('const fullScreen = screen === "1";');
  });
  it("Test again pinned to the foot of a sheet the board's 700 pt tall", () => {
    const root = tree as Node;
    // the board's height, never a growing root: that collapses a fitToContents sheet to nothing (seen on iOS 27)
    // iOS adds the home indicator's inset (the helper's 34) under the content: the sheet is 700
    expect(style(root)).toMatchObject({ height: 700 - 34 });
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
    "@/ui/Screen": { PageHeader: "PageHeader" },
    "@/ui/settingsText": settingsText,
    "@/ui/theme": uiDeps("ios")["./theme"],
    "@/ui/useHostNotifications": { useHostNotifications: () => ({ saving: false, change: vi.fn() }) },
    "@/ui/useLastScreen": { lastScreens: { forget: vi.fn() } },
    "@/ui/useNow": { useNow: () => NOW },
  });
  const { default: Computer } = load("app/computer.tsx", deps) as { default: () => unknown };
  const tree = render({ type: Computer, props: { children: [] } });

  it("a destructive Button, the note under it 12.5/18, no card row", () => {
    const unpair = findAll(tree, (n) => n.type === "Button")[0]!;
    expect([unpair.props.variant, unpair.props.label, unpair.props.armed]).toEqual(["destructive", "Unpair this computer", false]);
    expect(findAll(tree, (n) => n.type === "NavRow" && !!n.props.destructive)).toHaveLength(0);
    const note = byText(tree, "To pair again you need a new code from Rift on the computer.")!;
    expect(style(note)).toMatchObject({ fontSize: 12.5, lineHeight: 18, color: stubColors.textMuted });
  });
  it("armed: Tap again to unpair with the red tint (the ComputerUnpairArmed board), none while it unpairs", () => {
    const armedAs = (busy: boolean) => {
      const { default: C } = load("app/computer.tsx", deps, (s) =>
        s.replace("const [armed, setArmed] = useState(false);", "const [armed, setArmed] = useState(true);").replace("const [busy, setBusy] = useState(false);", `const [busy, setBusy] = useState(${busy});`),
      ) as { default: () => unknown };
      return findAll(render({ type: C, props: { children: [] } }), (n) => n.type === "Button")[0]!.props;
    };
    expect([armedAs(false).label, armedAs(false).armed]).toEqual(["Tap again to unpair", true]);
    expect([armedAs(true).label, armedAs(true).armed]).toEqual(["Unpairing…", false]);
  });
  it("a key no computer has: the words centred as a title (the ComputerNotFound board)", () => {
    const d = { ...deps, "@/runtime": { fleet: { unpair: vi.fn() }, useApp: () => ({ hosts: [], ready: true }) } };
    const { default: C } = load("app/computer.tsx", d) as { default: () => unknown };
    const t = render({ type: C, props: { children: [] } });
    const words = byText(t, "This computer is not paired.")!;
    expect(style(words)).toMatchObject({ fontSize: 16, lineHeight: 21, color: stubColors.textBright, textAlign: "center" });
    expect(words.props.accessibilityRole).toBe("header");
    const box = findAll(t, (n) => n.type === "View" && findAll(n, (m) => m === words).length > 0 && style(n).justifyContent === "center");
    expect(box).toHaveLength(1);
    expect(style(box[0]).flex).toBe(1);
  });
  it("an unpair that fails (the ComputerErrors board): disarmed again, the red sentence 12 pt under the header, 20 pt in", async () => {
    // hooks in call order: armed, busy, error; every setter's value recorded
    const sets: [number, unknown][] = [];
    let n = 0;
    const react = { ...(deps.react as Record<string, unknown>), useState: (v: unknown) => { const i = n++ % 3; return [i === 0 ? true : v, (x: unknown) => sets.push([i, x])]; } };
    const d = { ...deps, react, "@/runtime": { fleet: { unpair: vi.fn(() => Promise.reject(new Error("keychain"))) }, useApp: () => ({ hosts: [host("A", "studio-mac", conn({}))], ready: true }) } };
    const { default: C } = load("app/computer.tsx", d) as { default: () => unknown };
    const button = findAll(render({ type: C, props: { children: [] } }), (x) => x.type === "Button")[0]!;
    (button.props.onPress as () => void)();
    await new Promise((r) => setTimeout(r, 0));
    expect(sets.filter(([i]) => i === 0).map(([, v]) => v)).toEqual([false]);
    expect(sets.filter(([i]) => i === 2).map(([, v]) => v)).toContain("This phone could not remove the computer. Try Unpair again.");
    // the sentence's place: SaveError's (the page's own 16 pt gutter is not around the notice)
    const src = readFileSync(new URL("../src/app/computer.tsx", import.meta.url), "utf8");
    expect(src).toMatch(/error: \{ paddingTop: 12, paddingHorizontal: 20 \}/);
  });
});
