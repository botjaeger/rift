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
import { findAll, load, react, render, uiDeps, type Node } from "./helpers/render";

// Settings, Notifications, About and Computers (the Settings boards), run as the app's own pages:
// their groups and rows in order, where each leads, and that no setting lost its control.

const ROWS = { ChoiceRow: "ChoiceRow", NavRow: "NavRow", PageGroup: "PageGroup", Row: "Row", RowCard: "RowCard", RowGlyph: "RowGlyph", Segmented: "Segmented", SettingsPage: "SettingsPage", SwitchRow: "SwitchRow" };
const host = (n: number, status = "open") => ({ record: { key: `k${n}`, name: `mac-${n}` }, conn: { status, path: null, paths: [] } });

function page(path: string, opts: { settings?: Partial<Settings>; hosts?: object[]; params?: object; deps?: Record<string, unknown> } = {}) {
  const push = vi.fn();
  const updateSettings = vi.fn(() => Promise.resolve(true));
  const postSampleAlert = vi.fn(() => Promise.resolve("posted"));
  const copied = vi.fn();
  const deps = uiDeps("ios", {
    "expo-router": { useRouter: () => ({ push, back: vi.fn(), replace: vi.fn(), canGoBack: () => true }), useLocalSearchParams: () => opts.params ?? {} },
    "expo-constants": { __esModule: true, default: { expoConfig: { version: "0.12.0" } } },
    "@/appearance": appearance,
    "@/computers": computers,
    "@/haptics": { copied },
    "@/trySamples": trySamples,
    "@/ui/Home": { Message: "Message" },
    "@/ui/PaneLoading": { ReconnectBanner: "ReconnectBanner" },
    "@/ui/useNow": { useNow: () => Date.parse("2026-12-18T09:41:00") },
    "@/controlKeys": controlKeys,
    "@/paneView": { ...paneView, keptZoom: { value: 1 }, onKeptZoom: () => () => {}, setKeptZoom: (z: number) => z },
    "@/stores": { MAX_DEVICE_NAME: 64, NOTIFY_AFTER_CHOICES },
    "@/runtime": {
      authenticate: vi.fn(),
      biometricSupport: () => Promise.resolve({ label: "Require Face ID" }),
      fleet: { updateSettings },
      postSampleAlert,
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
  const { default: Page } = load(path, deps) as { default: () => unknown };
  return { tree: render({ type: Page, props: { children: [] } }), push, updateSettings, postSampleAlert, copied };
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
    expect(label(false)).not.toContain("npm test");
    const { tree, push } = page("app/notifications.tsx", { settings: { ntfyEnabled: true } });
    expect(row(tree, "Push alerts").props.value).toBe("On");
    tap(row(tree, "Push alerts"));
    expect(push).toHaveBeenCalledWith("/settings-ntfy");
  });
  it("Try it: a tile per alert posts its sample; messages and the haptic stay on the phone", () => {
    const { tree, postSampleAlert, copied, updateSettings } = page("app/notifications.tsx", { hosts: [host(1)] });
    const titles = all(tree, "PageGroup").map((g) => g.props.title);
    expect(titles.slice(-2)).toEqual(["Try an alert", "Try a message"]);
    const tiles = findAll(tree, (n) => n.props.accessibilityRole === "button" && typeof n.props.accessibilityHint === "string" && /sample|message|feel/.test(n.props.accessibilityHint as string));
    expect(tiles.map((t) => t.props.accessibilityLabel)).toEqual(["Finished", "Failed", "Agent asking", "Password", "Needs input", "Send failed", "Offline", "Reconnecting", "Haptic"]);
    tap(tiles[2]!);
    expect(postSampleAlert).toHaveBeenCalledWith(expect.objectContaining({ id: "asking", data: { sample: "asking" } }));
    expect((postSampleAlert.mock.calls[0] as unknown as [trySamples.SampleAlert])[0].parts.subtitle).toBe("mac-1 · project2 · pane 2");
    tap(tiles[8]!);
    expect(copied).toHaveBeenCalledOnce();
    expect(updateSettings).not.toHaveBeenCalled();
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
    tap(row(ready.tree, "Restart now"));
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
