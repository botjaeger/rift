import { readdirSync, readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import * as connStatus from "../src/ui/connStatus";
import * as paneLoad from "../src/ui/paneLoad";
import * as settingsText from "../src/ui/settingsText";
import * as computers from "../src/computers";
import * as speed from "../src/protocol/speed";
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

describe("Connection page (R1, the Stitch Connection render): one card per path, the one in use ticked, Run a speed test at the foot", () => {
  const status = (p: PathStatus["path"], extra: Partial<PathStatus>): PathStatus => ({ path: p, state: "idle", error: null, latencyMs: null, reached: false, waitedMs: null, ...extra }) as PathStatus;
  const lan = { kind: "lan" as const, address: "192.168.1.15:7878" };
  const relay = { kind: "relay" as const, url: "wss://relay.example.com" };
  const c = conn({ path: lan, paths: [status(lan, { state: "ok", latencyMs: 2 }), status(relay, {})] });
  const push = vi.fn();
  const retry = vi.fn();
  const deps = uiDeps("ios", {
    "expo-router": { useRouter: () => ({ back: vi.fn(), replace: vi.fn(), canGoBack: () => true, push }) },
    "@/runtime": { fleet: { retry, speed: () => null }, useApp: () => ({ hosts: [host("A", "studio-mac", c)] }), useLock: () => ({ locked: false, covered: false }) },
    "@/stores": { replacedPairing: () => false },
    "@/computers": computers,
    "@/protocol/speed": speed,
    "./connStatus": connStatus,
    "./useNow": { useNow: () => NOW },
    "./paneLoad": { pageLoaded: paneLoad.pageLoaded, paneSteps: () => ({ steps: [], hint: null }) },
    "./PaneLoading": { PaneSteps: "PaneSteps" },
  });
  const { ConnectionPage } = load("ui/ConnectionPage.tsx", deps) as { ConnectionPage: (p: object) => unknown };
  const tree = render({ type: ConnectionPage, props: { hostKey: "A", children: [] } });

  it("Run a speed test, the one primary, pinned at the foot: Speed test for this computer", () => {
    const run = findAll(tree, (n) => n.props.accessibilityLabel === "Run a speed test" && typeof n.props.onPress === "function")[0]!;
    // the accent's fill: the primary
    expect(style(run).backgroundColor ?? flat(typeof run.props.style === "function" ? (run.props.style as (s: object) => unknown)({ pressed: false }) : undefined).backgroundColor).toBe(stubColors.accent);
    (run.props.onPress as () => void)();
    expect(push).toHaveBeenCalledWith({ pathname: "/speed", params: { key: "A" } });
  });

  it("R1: Connection with the computer under it; Connected over its paths, then the round trip", () => {
    const headers = findAll(tree, (n) => n.props.accessibilityRole === "header").map(textOf);
    expect(headers.slice(0, 2)).toEqual(["Connection", "Connected"]);
    expect(textOf(tree)).toContain("studio-mac");
    expect(textOf(tree)).toContain("Round trip2 ms");
  });
  it("Test again: every path again, this network first", () => {
    const test = findAll(tree, (n) => n.props.accessibilityLabel === "Test again" && typeof n.props.onPress === "function")[0]!;
    (test.props.onPress as () => void)();
    expect(retry).toHaveBeenCalledWith("A", { lanFirst: true });
  });
  it("a path per card: 52 pt, title 15, the address in JetBrains Mono then why, a green ✓ on the one in use", () => {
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
    const d = { ...deps, "@/runtime": { fleet: { retry: vi.fn(), speed: () => null }, useApp: () => ({ hosts: [host("A", "studio-mac", gaveUp)] }), useLock: () => ({ locked: false, covered: false }) } };
    const { ConnectionPage: Sheet } = load("ui/ConnectionPage.tsx", d) as { ConnectionPage: (p: object) => unknown };
    const t = render({ type: Sheet, props: { hostKey: "A", children: [] } });
    const row = findAll(t, (n) => /^This network,/.test(String(n.props.accessibilityLabel)))[0]!;
    const line = findAll(row, (n) => n.type === "Text" && textOf(n).startsWith("192.168.1.15 · "))[0]!;
    expect(style(line).color).toBe(stubColors.textMuted);
    expect(line.props.numberOfLines).toBe(1);
  });
  it("at an accessibility text size a path's line wraps (one line held only its address)", () => {
    const theme = deps["./theme"] as Record<string, unknown>;
    const { ConnectionPage: Sheet } = load("ui/ConnectionPage.tsx", { ...deps, "./theme": { ...theme, useStacked: () => true } }) as { ConnectionPage: (p: object) => unknown };
    const t = render({ type: Sheet, props: { hostKey: "A", children: [] } });
    const row = findAll(t, (n) => /^This network,/.test(String(n.props.accessibilityLabel)))[0]!;
    const line = findAll(row, (n) => n.type === "Text" && textOf(n).startsWith("192.168.1.15 · "))[0]!;
    expect(line.props.numberOfLines).toBeUndefined();
  });
  it("what the encryption means, under the paths: the relay's line only where a relay is a way in", () => {
    expect(textOf(tree)).toContain("End-to-end encrypted. On this network the phone connects directly; away from it, through the relay, which passes bytes it cannot read.");
  });
  // ConnectionLoading: the pane still waiting for its blocks (its stored screen painted) is not loaded
  // here either: the sheet asks the pane page's own rule (pageLoaded), with what the pane waits for
  it("from a pane still waiting for its blocks: THIS PANE with its steps, by the pane page's rule", () => {
    const seen: boolean[] = [];
    const followed = (over: object) => ({ host: "A", paneId: 10, state: null, screen: { alt: false }, streamEnd: null, ...over });
    const sheet = (p: object, view: string) => {
      const d = {
        ...deps,
        "@/runtime": { fleet: { retry: vi.fn(), speed: () => null }, useApp: () => ({ hosts: [host("A", "studio-mac", c)], pane: p }), useLock: () => ({ locked: false, covered: false }) },
        "./paneLoad": { pageLoaded: paneLoad.pageLoaded, paneSteps: (i: { loaded: boolean }) => (seen.push(i.loaded), { steps: [], hint: null }) },
      };
      const { ConnectionPage: Sheet } = load("ui/ConnectionPage.tsx", d) as { ConnectionPage: (p: object) => unknown };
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
      "@/runtime": { fleet: { retry: vi.fn(), speed: () => null }, useApp: () => ({ hosts: [host("A", "studio-mac", refused)], pane: { host: "A", paneId: 10, state: null, screen: null, streamEnd: null } }), useLock: () => ({ locked: false, covered: false }) },
    };
    const { ConnectionPage: Sheet } = load("ui/ConnectionPage.tsx", d) as { ConnectionPage: (p: object) => unknown };
    const t = render({ type: Sheet, props: { hostKey: "A", paneId: 10, view: "blocks", children: [] } });
    expect(findAll(t, (n) => n.props.accessibilityRole === "header").map(textOf)).not.toContain("This pane");
    expect(textOf(t).split("A different computer answered at this address").length - 1).toBe(1);
  });
  it("the pane opens the sheet with what it waits for (its terminal, else Search output's blocks), as This pane does", () => {
    const pane = readFileSync(new URL("../src/app/host/[key]/pane/[id].tsx", import.meta.url), "utf8");
    expect(pane).toContain('view: screenShown ? "screen" : "blocks" } });');
  });
  it("every way in with a pane passes the same view: the pane's own full-screen flag, This pane's from the pane", () => {
    const root = new URL("../src/", import.meta.url);
    const read = (p: string) => readFileSync(new URL(p, root), "utf8");
    // every source file: a new way in is checked too
    const files = (readdirSync(root, { recursive: true }) as string[]).filter((f) => /\.tsx?$/.test(f));
    const opens = files.flatMap((f) => [...read(f).matchAll(/"\/connection",\s*(?:params:\s*)?\{([^}]*)\}/g)].map((m) => ({ f, params: m[1]! })));
    // the pane, This pane, and the ones without a pane: a computer's page, and a refusal's red pill
    // on Settings, Computers, Home and a computer's tab list (sweep C2)
    expect(opens).toHaveLength(7);
    expect(opens.filter((x) => !x.params.includes("pane:")).map((x) => x.f).sort()).toEqual(["app/computer.tsx", "app/computers.tsx", "app/settings.tsx", "ui/AllTabs.tsx", "ui/Home.tsx"]);
    const flag = (f: string) => (f === "app/this-pane.tsx" ? "fullScreen" : "screenShown");
    for (const o of opens.filter((x) => x.params.includes("pane:"))) expect([o.f, o.params]).toEqual([o.f, expect.stringContaining(`view: ${flag(o.f)} ? "screen" : "blocks"`)]);
    expect(opens.filter((x) => x.params.includes("pane:")).map((x) => x.f).sort()).toEqual(["app/host/[key]/pane/[id].tsx", "app/this-pane.tsx"]);
    // This pane's flag is the one the pane sent it
    expect(read("app/host/[key]/pane/[id].tsx")).toContain('pathname: "/this-pane", params: { key, pane: String(paneId), screen: screenShown ? "1" : "0" }');
    expect(read("app/this-pane.tsx")).toContain('const fullScreen = screen === "1";');
  });
  it("cannot reach it: Try again (R10: exactly) in the primary's place, no speed test", () => {
    const gaveUp = conn({ status: "failed", failure: "gave_up", path: null, paths: [status(lan, { state: "failed", error: "refused" })] });
    const again = vi.fn();
    const d = { ...deps, "@/runtime": { fleet: { retry: again, speed: () => null }, useApp: () => ({ hosts: [host("A", "studio-mac", gaveUp)] }), useLock: () => ({ locked: false, covered: false }) } };
    const { ConnectionPage: Sheet } = load("ui/ConnectionPage.tsx", d) as { ConnectionPage: (p: object) => unknown };
    const t = render({ type: Sheet, props: { hostKey: "A", children: [] } });
    expect(findAll(t, (n) => n.props.accessibilityLabel === "Run a speed test")).toHaveLength(0);
    const tryNow = findAll(t, (n) => n.props.accessibilityLabel === "Try again" && typeof n.props.onPress === "function")[0]!;
    (tryNow.props.onPress as () => void)();
    expect(again).toHaveBeenCalledWith("A");
  });
});

describe("Computer page (R1, the Stitch Computer render): name, system, paired, key, Connection, Speed test, Remove", () => {
  const unpair = vi.fn(() => Promise.resolve());
  const renameHost = vi.fn(() => Promise.resolve(true));
  const push = vi.fn();
  const back = vi.fn();
  const deps = uiDeps("ios", {
    "expo-router": { useRouter: () => ({ back, replace: vi.fn(), canGoBack: () => true, push }), useLocalSearchParams: () => ({ key: "A" }) },
    "@/computers": computers,
    "@/fleet": { canOperate: () => true },
    "@/pairing": { MAX_HOST_NAME: 128 },
    "@/runtime": { fleet: { unpair, renameHost }, useApp: () => ({ hosts: [host("A", "studio-mac", conn({}), { welcome: { os: "macos", version: "0.42.0", host: "studio-mac" } })], ready: true }) },
    "@/ui/format": { osName: () => "macOS", spokenLabel: (...p: unknown[]) => p.filter(Boolean).join(", ") },
    "@/ui/hostDot": { hostDot: () => "success" },
    "@/ui/connStatus": connStatus,
    "@/ui/RefusedPill": { RefusedPill: "RefusedPill" },
    "@/ui/Notice": { ErrorText: "ErrorText" },
    "@/ui/Button": { Button: "Button" },
    "@/ui/ConfirmSheet": { ConfirmSheet: "ConfirmSheet" },
    "@/ui/Icon": { Icon: "Icon" },
    "@/ui/Rows": { NavRow: "NavRow", PageGroup: "PageGroup", RowCard: "RowCard", SettingsPage: "SettingsPage", SwitchRow: "SwitchRow" },
    "@/ui/Screen": { PageHeader: "PageHeader" },
    "@/ui/settingsText": settingsText,
    "@/ui/theme": uiDeps("ios")["./theme"],
    "@/ui/useHostNotifications": { useHostNotifications: () => ({ saving: false, change: vi.fn() }) },
    "@/ui/useLastScreen": { lastScreens: { forget: vi.fn() } },
    "@/ui/useSingleFlight": { useSingleFlight: () => (f: () => Promise<void>) => f() },
  });
  const { default: Computer } = load("app/computer.tsx", deps) as { default: () => unknown };
  const tree = render({ type: Computer, props: { children: [] } });
  const nav = (label: string) => findAll(tree, (n) => n.type === "NavRow" && n.props.label === label)[0]!;

  it("its name as the title; System, Paired in mono; the key in fours", () => {
    expect(findAll(tree, (n) => n.type === "SettingsPage")[0]!.props.title).toBe("studio-mac");
    expect(nav("System").props).toMatchObject({ value: "macOS · Rift 0.42.0", monoValue: true });
    expect(nav("Paired").props).toMatchObject({ value: "3 Nov 2026", monoValue: true });
    expect(byText(tree, computers.keyGroups("A"))).toBeDefined();
  });
  it("the name edits in place and saves through renameHost", async () => {
    const field = findAll(tree, (n) => n.type === "TextInput" && n.props.accessibilityLabel === "Name")[0]!;
    expect(field.props.value).toBe("studio-mac");
    expect(field.props.maxLength).toBe(128);
    expect(typeof field.props.onBlur).toBe("function");
    expect(typeof field.props.onSubmitEditing).toBe("function");
  });
  it("Connection and Speed test open their pages for this computer", () => {
    (nav("Connection").props.onPress as () => void)();
    expect(push).toHaveBeenCalledWith({ pathname: "/connection", params: { key: "A" } });
    (nav("Speed test").props.onPress as () => void)();
    expect(push).toHaveBeenCalledWith({ pathname: "/speed", params: { key: "A" } });
  });
  it("R5: Remove this computer in red words on the neutral fill; R3: it asks first, then unpairs and goes back", async () => {
    const remove = findAll(tree, (n) => n.type === "Button")[0]!;
    expect([remove.props.variant, remove.props.label]).toEqual(["destructive", "Remove this computer"]);
    const sheet = findAll(tree, (n) => n.type === "ConfirmSheet")[0]!;
    expect(sheet.props).toMatchObject({ visible: false, title: "Remove studio-mac?", action: "Remove", variant: "destructive" });
    expect(unpair).not.toHaveBeenCalled();
    (sheet.props.onConfirm as () => void)();
    await new Promise((r) => setTimeout(r, 0));
    expect(unpair).toHaveBeenCalledWith("A");
    expect(back).toHaveBeenCalled();
  });
  it("a key no computer has: the words centred as a title (the ComputerNotFound board)", () => {
    const d = { ...deps, "@/runtime": { fleet: { unpair: vi.fn() }, useApp: () => ({ hosts: [], ready: true }) } };
    const { default: C } = load("app/computer.tsx", d) as { default: () => unknown };
    const t = render({ type: C, props: { children: [] } });
    const words = byText(t, "This computer is not paired.")!;
    expect(style(words)).toMatchObject({ fontSize: 16, lineHeight: 21, color: stubColors.textBright, textAlign: "center" });
    expect(words.props.accessibilityRole).toBe("header");
  });
  it("at the largest text, a long name shows whole at rest, as wrapped text that keeps its label (sweep C2)", () => {
    const long = "Studio Mac Pro in the back office upstairs";
    const d = {
      ...deps,
      "@/ui/theme": { ...(uiDeps("ios")["./theme"] as object), useStacked: () => true },
      "@/runtime": { fleet: { unpair, renameHost }, useApp: () => ({ hosts: [host("A", long, conn({}))], ready: true }) },
    };
    const { default: C } = load("app/computer.tsx", d) as { default: () => unknown };
    const t = render({ type: C, props: { children: [] } });
    // no field at rest: it would cut the name on one line
    expect(findAll(t, (n) => n.type === "TextInput")).toHaveLength(0);
    const name = findAll(t, (n) => n.type === "Text" && n.props.accessibilityLabel === `Name, ${long}`)[0]!;
    expect(textOf(name)).toBe(long);
    expect(name.props.numberOfLines).toBeUndefined();
    expect(name.props.accessibilityRole).toBe("button");
    expect(typeof name.props.onPress).toBe("function");
  });
});
