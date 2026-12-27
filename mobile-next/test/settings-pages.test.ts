import { readdirSync, readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import * as computers from "../src/computers";
import * as controlKeys from "../src/controlKeys";
import * as appearance from "../src/appearance";
import * as paneView from "../src/paneView";
import { parseChangelog } from "../src/changelog";
import { DEFAULT_SETTINGS, NOTIFY_AFTER_CHOICES, type Settings } from "../src/stores";
import * as settingsText from "../src/ui/settingsText";
import * as trySamples from "../src/trySamples";
import { themeStub } from "./helpers/themeStub";
import { findAll, flat, load, react, render, textOf, uiDeps, type Node } from "./helpers/render";

// Settings, Notifications, About and Computers (the Settings boards), run as the app's own pages:
// their groups and rows in order, where each leads, and that no setting lost its control.

const ROWS = { ChoiceRow: "ChoiceRow", NavRow: "NavRow", PageGroup: "PageGroup", Row: "Row", RowCard: "RowCard", RowGlyph: "RowGlyph", Segmented: "Segmented", SettingsPage: "SettingsPage", SwitchRow: "SwitchRow" };
const host = (n: number, status = "open") => ({ record: { key: `k${n}`, name: `mac-${n}` }, conn: { status, path: null, paths: [] } });

function page(path: string, opts: { settings?: Partial<Settings>; hosts?: object[]; params?: object; allowed?: boolean; deps?: Record<string, unknown> } = {}) {
  const push = vi.fn();
  const updateSettings = vi.fn(() => Promise.resolve(true));
  const postSampleAlert = vi.fn(() => Promise.resolve("posted"));
  const openSettings = vi.fn();
  const deps = uiDeps("ios", {
    "expo-router": { useRouter: () => ({ push, back: vi.fn(), replace: vi.fn(), canGoBack: () => true }), useLocalSearchParams: () => opts.params ?? {} },
    "expo-updates": { isEnabled: false, reloadAsync: vi.fn(), useUpdates: () => ({ isUpdatePending: false }) },
    "expo-constants": { __esModule: true, default: { expoConfig: { version: "0.12.0" } } },
    "@/appearance": appearance,
    "@/computers": computers,
    "@/trySamples": trySamples,
    "@/ui/Button": { Button: "Button" },
    "@/controlKeys": controlKeys,
    "@/paneView": { ...paneView, keptZoom: { value: 1 }, onKeptZoom: () => () => {}, setKeptZoom: (z: number) => z },
    "@/stores": { MAX_DEVICE_NAME: 64, NOTIFY_AFTER_CHOICES },
    "@/runtime": {
      authenticate: vi.fn(),
      biometricSupport: () => Promise.resolve({ label: "Require Face ID" }),
      fleet: { updateSettings },
      postSampleAlert,
      useAlertsAllowed: () => opts.allowed ?? true,
      useApp: () => ({ settings: { ...DEFAULT_SETTINGS, ...opts.settings }, hosts: opts.hosts ?? [], deviceName: "My phone" }),
    },
    "@/ui/format": { spokenLabel: (...p: unknown[]) => p.filter(Boolean).join(", ") },
    "@/ui/HostRow": { AddComputerRow: "AddComputerRow", HostRow: "HostRow" },
    "@/ui/Icon": { Icon: "Icon" },
    "@/ui/Notice": { ErrorText: "ErrorText", Note: "Note" },
    "@/ui/Rows": ROWS,
    "@/ui/SaveError": { SaveError: "SaveError" },
    "@/ui/settingsText": settingsText,
    "@/ui/Splash": { Mark: "Mark" },
    "@/ui/theme": themeStub,
    "@/ui/useActionScope": { useActionScope: () => ({ capture: () => () => true }) },
    // biometrics known: the effect that asks for them does not run here
    react: { ...react, useState: (init: unknown) => [init === null ? null : typeof init === "function" ? (init as () => unknown)() : init, vi.fn()] },
    ...opts.deps,
  });
  deps["react-native"] = { ...(deps["react-native"] as object), Linking: { openSettings } };
  const { default: Page } = load(path, deps) as { default: () => unknown };
  return { tree: render({ type: Page, props: { children: [] } }), push, updateSettings, postSampleAlert, openSettings };
}
const all = (t: unknown, type: string) => findAll(t, (n) => n.type === type);
const row = (t: unknown, label: string) => findAll(t, (n) => typeof n.type === "string" && n.props.label === label)[0]!;
const tap = (n: Node) => (n.props.onPress as () => void)();

describe("Settings", () => {
  it("Computers, This phone, Safety, About Rift, in that order", () => {
    const { tree } = page("app/settings.tsx", { hosts: [host(1)], settings: { biometricLock: true } });
    expect(all(tree, "PageGroup").map((g) => g.props.title)).toEqual(["Computers", "This phone", "Safety", undefined]);
    expect(findAll(tree, (n) => ["NavRow", "SwitchRow"].includes(String(n.type))).map((n) => n.props.label)).toEqual([
      "Appearance",
      "Keys",
      "Notifications",
      "Haptics",
      "App lock",
      "Ask before running",
      "Confirm with Face ID or Touch ID",
      "About Rift",
    ]);
  });
  it("0, 2 and 12 computers: the rows, then All computers with the count, Add a computer always", () => {
    const rows = (n: number) => {
      const { tree, push } = page("app/settings.tsx", { hosts: Array.from({ length: n }, (_, i) => host(i)) });
      expect(all(tree, "AddComputerRow")).toHaveLength(1);
      return { shown: all(tree, "HostRow").length, all: row(tree, "All computers"), push };
    };
    expect(rows(0)).toMatchObject({ shown: 0, all: undefined });
    expect(rows(2)).toMatchObject({ shown: 2, all: undefined });
    const many = rows(12);
    expect(many.shown).toBe(3);
    expect(many.all.props).toMatchObject({ value: "12", monoValue: true });
    tap(many.all);
    expect(many.push).toHaveBeenCalledWith({ pathname: "/computers", params: { manage: "1" } });
  });
  it("an update that waits is a row with Restart, never an alert over the work", () => {
    const reloadAsync = vi.fn(() => Promise.resolve());
    const pending = (isUpdatePending: boolean) => page("app/settings.tsx", { deps: { "expo-updates": { isEnabled: true, reloadAsync, useUpdates: () => ({ isUpdatePending }) } } }).tree;
    expect(row(pending(false), "Update Ready")).toBeUndefined();
    const ready = row(pending(true), "Update Ready");
    tap(ready);
    expect(reloadAsync).toHaveBeenCalledOnce();
  });
  it("leads to every page, each a registered route", () => {
    const { tree, push } = page("app/settings.tsx");
    for (const label of ["Appearance", "Keys", "Notifications", "About Rift"]) tap(row(tree, label));
    expect(push.mock.calls.map((c) => c[0])).toEqual(["/appearance", "/control-keys", "/notifications", "/about"]);
    const layout = readFileSync(new URL("../src/app/_layout.tsx", import.meta.url), "utf8");
    const files = readdirSync(new URL("../src/app", import.meta.url));
    for (const name of ["appearance", "control-keys", "notifications", "about", "settings-ntfy", "computers", "changelog"]) {
      expect(files, name).toContain(`${name}.tsx`);
      expect(layout, name).toContain(`<Stack.Screen name="${name}"`);
    }
  });
  it("Confirm with Face ID is off and says what it needs until both others are on", () => {
    const confirm = (settings: Partial<Settings>) => row(page("app/settings.tsx", { settings }).tree, "Confirm with Face ID or Touch ID").props;
    expect(confirm({ authBeforeRun: true })).toMatchObject({ value: false, disabled: true, detail: "Needs App lock and Ask before running" });
    expect(confirm({ authBeforeRun: true, biometricLock: true, askBeforeRun: true })).toMatchObject({ value: true, disabled: false, detail: undefined });
  });
});

describe("Notifications", () => {
  it("saves each choice; how long only while others notify", () => {
    const { tree, updateSettings } = page("app/notifications.tsx", { settings: { notifyPolicy: "failures" } });
    expect(all(tree, "ChoiceRow").map((c) => [c.props.label, c.props.selected])).toEqual([["Nothing", false], ["Failures", true], ["Everything", false]]);
    (all(tree, "ChoiceRow")[2]!.props.onSelect as () => void)();
    expect(updateSettings).toHaveBeenLastCalledWith({ notifyPolicy: "all" });
    const seg = all(tree, "Segmented")[0]!;
    expect((seg.props.options as { label: string }[]).map((o) => o.label)).toEqual(["10 s", "30 s", "1 min", "5 min"]);
    (seg.props.onChange as (v: string) => void)("60000");
    expect(updateSettings).toHaveBeenLastCalledWith({ notifyAfterMs: 60_000 });
    expect(all(page("app/notifications.tsx", { settings: { notifyPolicy: "off" } }).tree, "Segmented")).toHaveLength(0);
  });
  it("AI limits: its own switch, on at first, after the commands and before Show the command, also with none of them on", () => {
    for (const notifyPolicy of ["off", "all"] as const) {
      const { tree, updateSettings } = page("app/notifications.tsx", { settings: { notifyPolicy } });
      expect(all(tree, "SwitchRow").map((r) => r.props.label)).toEqual(["Commands I ran here", "A limit reaches 90%", "Show the command"]);
      const limit = row(tree, "A limit reaches 90%");
      expect(limit.props).toMatchObject({ value: true, detail: "Once for each limit, until it resets" });
      (limit.props.onChange as (v: boolean) => void)(false);
      expect(updateSettings).toHaveBeenLastCalledWith({ notifyAiLimit: false });
      expect(all(tree, "PageGroup").map((g) => g.props.title)).toContain("AI limits");
    }
    expect(row(page("app/notifications.tsx", { settings: { notifyAiLimit: false } }).tree, "A limit reaches 90%").props.value).toBe(false);
  });
  it("the example alert follows Show the command; Push alerts opens its page", () => {
    const label = (on: boolean) => findAll(page("app/notifications.tsx", { hosts: [host(1)], settings: { showCommandInNotification: on } }).tree, (n) => /^Example alert/.test(String(n.props.accessibilityLabel)))[0]!.props.accessibilityLabel;
    expect(label(true)).toBe("Example alert: ✕ 1 · npm test. Failed after 42s · mac-1 · api");
    expect(label(false)).toMatch(/^Example alert: Command Failed\./);
    expect(label(false)).not.toContain("npm test");
    const { tree, push } = page("app/notifications.tsx", { settings: { ntfyEnabled: true } });
    expect(row(tree, "Push alerts").props.value).toBe("On");
    tap(row(tree, "Push alerts"));
    expect(push).toHaveBeenCalledWith("/settings-ntfy");
  });
  // the HigNotifyNew board
  it("one test alert, worded as the choice says; blocked by iOS: a card with the way to its settings first, the rest dimmed", async () => {
    const on = page("app/notifications.tsx", { hosts: [host(1)] });
    expect(all(on.tree, "Button")).toHaveLength(0);
    tap(row(on.tree, "Send a Test Alert"));
    const sent = (on.postSampleAlert.mock.calls[0] as unknown as [trySamples.SampleAlert])[0];
    expect(JSON.stringify(sent.parts)).not.toMatch(/npm|cargo|Create/);
    const off = page("app/notifications.tsx", { hosts: [host(1)], allowed: false });
    const said = findAll(off.tree, (n) => n.props.accessibilityRole === "alert")[0]!;
    expect(textOf(said)).toBe("Notifications Are OffiOS does not let Rift send alerts.");
    expect(row(off.tree, "Send a Test Alert").props.disabled).toBe(true);
    tap(row(off.tree, "Open Settings"));
    expect(off.openSettings).toHaveBeenCalledOnce();
    expect(findAll(off.tree, (n) => flat(n.props.style).opacity === 0.5)).toHaveLength(1);
    // no setting lost: every row is still there and still saves
    expect(all(off.tree, "SwitchRow").map((r) => [r.props.label, !!r.props.disabled])).toEqual([["Commands I ran here", false], ["A limit reaches 90%", false], ["Show the command", false]]);
  });
});

describe("Diagnostics has a sample of every alert and message (ui/TryIt.tsx)", () => {
  it("a tile per alert posts its sample; messages and the haptic stay on the phone", () => {
    const copied = vi.fn();
    const postSampleAlert = vi.fn(() => Promise.resolve("posted"));
    const { TryIt } = load("ui/TryIt.tsx", uiDeps("ios", {
      "@/haptics": { copied },
      "@/runtime": { postSampleAlert },
      "@/trySamples": trySamples,
      "./Home": { Message: "Message" },
      "./Icon": { Icon: "Icon" },
      "./Notice": { ErrorText: "ErrorText", Note: "Note" },
      "./PaneLoading": { ReconnectBanner: "ReconnectBanner" },
      "./Rows": ROWS,
      "./settingsText": settingsText,
      "./useNow": { useNow: () => Date.parse("2026-12-18T09:41:00") },
    })) as { TryIt: unknown };
    const tree = render({ type: TryIt, props: { host: "mac-1", showCommand: false, children: [] } });
    expect(all(tree, "PageGroup").map((g) => g.props.title)).toEqual(["Try an alert", "Try a message"]);
    const tiles = findAll(tree, (n) => n.props.accessibilityRole === "button" && typeof n.props.accessibilityHint === "string" && /sample|message|feel/.test(n.props.accessibilityHint as string));
    expect(tiles.map((t) => t.props.accessibilityLabel)).toEqual(["Finished", "Failed", "Agent asking", "Password", "Needs input", "Send failed", "Offline", "Reconnecting", "Haptic"]);
    tap(tiles[2]!);
    expect(postSampleAlert).toHaveBeenCalledWith(expect.objectContaining({ id: "asking", data: { sample: "asking" } }));
    expect((postSampleAlert.mock.calls[0] as unknown as [trySamples.SampleAlert])[0].parts.subtitle).toBe("project2 · mac-1");
    tap(tiles[8]!);
    expect(copied).toHaveBeenCalledOnce();
  });
});

describe("About", () => {
  const changelog = Array.from({ length: 5 }, (_, i) => `## 0.${9 - i}.0 — 2026-12-0${9 - i}\n\n### New\n\n- **Item** — words.\n`).join("\n");
  const about = (check: object, opts: { enabled?: boolean; pending?: boolean } = {}) => {
    const run = vi.fn();
    const reloadAsync = vi.fn();
    const r = page("app/about.tsx", {
      deps: {
        "expo-updates": { isEnabled: true, reloadAsync, useUpdates: () => ({ currentlyRunning: { isEmbeddedLaunch: true }, isUpdatePending: opts.pending ?? false }) },
        "@/changelog": { parseChangelog },
        "@/changelog.data": { CHANGELOG: changelog },
        "@/release": { APP_UPDATE: 0 },
        "@/runtime": { fleet: { updateSettings: vi.fn() }, updateChecks: { enabled: opts.enabled ?? true, run }, useApp: () => ({ settings: DEFAULT_SETTINGS }), useUpdateChecks: () => check },
        "@/ui/Button": { Button: "Button" },
        "@/ui/format": { appVersionText: (v: string) => v },
        "@/ui/ReleaseNotes": { ReleaseList: "ReleaseList" },
      },
    });
    return { ...r, run, reloadAsync };
  };
  it("the version, a check by hand and by itself, what's new, the rest a page further", () => {
    const { tree, run, push } = about({ state: "none", at: 1 });
    expect(row(tree, "Version").props).toMatchObject({ value: "0.12.0", monoValue: true });
    expect(row(tree, "Check for updates").props.value).toBe("Up to date");
    tap(row(tree, "Check for updates"));
    expect(run).toHaveBeenCalledTimes(1);
    expect(row(tree, "Check automatically")).toBeDefined();
    expect((all(tree, "ReleaseList")[0]!.props.releases as unknown[]).length).toBe(3);
    tap(row(tree, "Earlier versions"));
    expect(push).toHaveBeenCalledWith("/changelog");
  });
  it("a failed check says so in red; a waiting update has Restart now and is not checked for again", () => {
    const failed = all(about({ state: "failed", at: 1 }).tree, "Note")[0]!;
    expect(failed.props.tone).toBe("red");
    const ready = about({ state: "none", at: 1 }, { pending: true });
    expect(row(ready.tree, "Check for updates").props.disabled).toBe(true);
    tap(row(ready.tree, "Restart Now"));
    expect(ready.reloadAsync).toHaveBeenCalled();
  });
  it("a build that cannot update has no update rows", () => {
    expect(row(about({ state: "idle", at: null }, { enabled: false }).tree, "Check for updates")).toBeUndefined();
  });
});

describe("every setting still has its control", () => {
  const src = (p: string) => readFileSync(new URL(`../src/${p}`, import.meta.url), "utf8");
  // what saves it, and where (settings.tsx leads to each of these pages)
  const CONTROL: Record<keyof Settings, [string, string]> = {
    deviceName: ["app/settings.tsx", "updateSettings({ deviceName:"],
    askBeforeRun: ["app/settings.tsx", "updateSettings({ askBeforeRun:"],
    biometricLock: ["app/settings.tsx", "updateSettings({ biometricLock:"],
    authBeforeRun: ["app/settings.tsx", "updateSettings({ authBeforeRun:"],
    haptics: ["app/settings.tsx", "updateSettings({ haptics:"],
    textZoom: ["app/settings.tsx", "setKeptZoom("],
    // chosen in a pane's ⋯ menu
    longLines: ["ui/LongLinesRow.tsx", "updateSettings({ longLines:"],
    longLinesAsked: ["ui/LongLinesRow.tsx", "longLinesAsked: longLinesAsked + 1"],
    notifyMyCommands: ["app/notifications.tsx", "updateSettings({ notifyMyCommands:"],
    notifyPolicy: ["app/notifications.tsx", "updateSettings({ notifyPolicy:"],
    notifyAfterMs: ["app/notifications.tsx", "updateSettings({ notifyAfterMs:"],
    showCommandInNotification: ["app/notifications.tsx", "updateSettings({ showCommandInNotification:"],
    notifyAiLimit: ["app/notifications.tsx", "updateSettings({ notifyAiLimit:"],
    keySets: ["app/control-keys.tsx", "updateSettings({ keySets:"],
    keyRowClosed: ["app/control-keys.tsx", "updateSettings({ keyRowClosed:"],
    ntfyServer: ["app/settings-ntfy.tsx", "setNtfyServer("],
    ntfyEnabled: ["app/settings-ntfy.tsx", "setNtfy("],
    ntfyTopic: ["app/settings-ntfy.tsx", "rotateNtfyTopic("],
    autoUpdate: ["app/about.tsx", "updateSettings({ autoUpdate:"],
    appearance: ["app/appearance.tsx", "updateSettings({ appearance"],
    // chosen on the Tabs screen itself
    tabsView: ["ui/Home.tsx", "updateSettings({ tabsView:"],
  };
  it.each(Object.keys(DEFAULT_SETTINGS) as (keyof Settings)[])("%s", (key) => {
    const [file, call] = CONTROL[key];
    expect(src(file)).toContain(call);
  });
});
