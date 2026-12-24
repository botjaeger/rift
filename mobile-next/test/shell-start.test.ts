import { readFileSync } from "node:fs";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Fleet } from "../src/fleet";
import { screenView } from "../src/paneView";
import { toBase64Url } from "../src/noise/bytes";
import { decodeServer, type Pane, type PaneStart, type TopologyMsg } from "../src/protocol/types";
import { settleWait, shellLine, withText } from "../src/shellStart";
import { HostsStore, MemoryStore } from "../src/stores";
import { fakeCores } from "./helpers/core";
import { gatewayKey, rng } from "./helpers/gateway";
import { findAll, flat, load, render, textOf, uiDeps, type Node } from "./helpers/render";

// A new tab says when its shell is ready: the computer's `start` and `failed`, the line under the
// terminal, and a command sent before the first prompt.

const wire = JSON.parse(readFileSync(new URL("../../crates/rift-remote/fixtures/server/topology-start.json", import.meta.url), "utf8")) as TopologyMsg;
const topo = decodeServer(wire) as TopologyMsg;
const [ready, starting] = topo.windows[0]!.tabs[0]!.panes as [Pane, Pane];
const with_ = (start: PaneStart | undefined, extra: Partial<Pane> = {}): Pane => ({ ...ready, start, ...extra });
const at = { covered: false, busy: false, online: true, waits: null };

describe("the line under the terminal", () => {
  it("starting: the shell's name; from 5 s on the seconds and why; the command that waits", () => {
    expect(shellLine(with_({ shell: "zsh", state: "starting", seconds: 4 }), at)).toEqual({ kind: "starting", text: "Starting zsh…", label: "Starting zsh…", slow: false, waits: null });
    expect(shellLine(starting, at)).toEqual({ kind: "starting", text: "Starting zsh… 8 s", label: "Starting zsh…", slow: true, waits: "npm run dev" });
    // sent a moment ago: the computer has not said so yet
    expect(shellLine(with_({ shell: "fish", state: "starting" }), { ...at, waits: "make" })).toMatchObject({ text: "Starting fish…", waits: "make" });
  });
  it("ready: the folder's name, the branch, the prompt; it keeps its place while a command runs", () => {
    const git = { branch: "main", ahead: 0, behind: 0, dirty: false, files: 0, added: 0, removed: 0 };
    expect(shellLine({ ...ready, git }, at)).toEqual({ kind: "prompt", folder: "project1", branch: "main", shown: true });
    const home = { kind: "cwd", icon: "dim", full: [{ text: "~", tone: "bright" }], short: [] };
    expect(shellLine({ ...ready, chips: [home] }, at)).toMatchObject({ folder: "~", branch: null });
    expect(shellLine(ready, { ...at, busy: true })).toMatchObject({ kind: "prompt", shown: false });
    expect(shellLine({ ...ready, running: { started: 1, line: "" } }, at)).toMatchObject({ kind: "prompt", shown: false });
    expect(shellLine(ready, { ...at, online: false })).toMatchObject({ kind: "prompt", shown: false });
  });
  it("none: an older computer or a shell that cannot tell, an agent or a full-screen program, no connection, a state of a newer computer", () => {
    expect(shellLine(with_(undefined), at)).toBeNull();
    expect(shellLine(null, at)).toBeNull();
    for (const p of [ready, starting]) expect(shellLine(p, { ...at, covered: true })).toBeNull();
    expect(shellLine(starting, { ...at, online: false })).toBeNull();
    expect(shellLine(with_({ shell: "zsh", state: "later" }), at)).toBeNull();
  });
  it("a new shell without a folder yet is no program with keys of its own: the message box stays", () => {
    expect(screenView({ ...starting, cwd: null }, false, false, true).tui).toBe(false);
    expect(screenView(with_(undefined, { cwd: null }), false, false, true).tui).toBe(true);
  });
});

describe("the wire", () => {
  it("a malformed start or failed is refused", () => {
    const pane = (start: unknown) => decodeServer({ t: "topology", windows: [{ pid: 1, tabs: [{ index: 0, title: "", active: true, panes: [{ ...ready, start }] }] }] });
    expect(pane({ shell: "zsh", state: "ready" })).not.toBeNull();
    for (const bad of [{ shell: 1, state: "ready" }, { shell: "zsh" }, { shell: "zsh", state: "starting", seconds: -1 }, { shell: "zsh", state: "starting", queued: 3 }]) expect(pane(bad)).toBeNull();
    const failed = (f: unknown) => decodeServer({ t: "topology", windows: [], failed: f });
    const one = { pane: 1, shell: "zsh", exit: 1, lines: ["x"] };
    expect(failed([one])).not.toBeNull();
    for (const bad of [{}, [{ ...one, lines: ["a\nb"] }], [{ ...one, lines: ["x".repeat(201)] }], [{ ...one, lines: Array(9).fill("x") }], [{ ...one, exit: "1" }], Array(9).fill(one)]) expect(failed(bad)).toBeNull();
  });
});

describe("a command that waits", () => {
  const wait = { text: "make", seen: false, missed: 0 };
  const s = (queued?: string) => with_({ shell: "zsh", state: "starting", seconds: 1, queued });
  it("ran at the first prompt; back when its shell ended, went unknown, or dropped it", () => {
    expect(settleWait(wait, with_({ shell: "zsh", state: "ready" }))).toBe("ran");
    expect(settleWait(wait, null)).toBe("back");
    expect(settleWait(wait, with_(undefined))).toBe("back");
    const seen = settleWait(wait, s("make"));
    expect(seen).toEqual({ text: "make", seen: true, missed: 0 });
    expect(settleWait(seen as typeof wait, s("make"))).toBe(seen);
    expect(settleWait(seen as typeof wait, s())).toBe("back");
  });
  it("one topology from before the command does not send it back", () => {
    const once = settleWait(wait, s());
    expect(once).toEqual({ text: "make", seen: false, missed: 1 });
    expect(settleWait(once as typeof wait, s("make"))).toMatchObject({ seen: true, missed: 0 });
    expect(settleWait(once as typeof wait, s())).toBe("back");
  });
  it("its text never takes the place of what was typed meanwhile", () => {
    expect(withText("", "make")).toBe("make");
    expect(withText("make", "make")).toBe("make");
    expect(withText("ls", "make")).toBe("make\nls");
  });
});

describe("the fleet", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());
  const KEY = toBase64Url(gatewayKey().publicKey);
  const window = (start?: PaneStart, gone = false) => [{ pid: 1, tabs: [{ index: 0, title: "zsh", active: true, panes: gone ? [] : [{ ...ready, id: 12, start }] }] }];
  async function sent() {
    const cores = fakeCores(() => 1_000_000);
    const kv = new MemoryStore();
    await new HostsStore(kv).save({ key: KEY, name: "Mac", permission: "operate", addresses: ["10.0.0.5:7878"], pairedAt: "2026-10-12T10:00:00.000Z" });
    const fleet = new Fleet({ kv, randomBytes: rng, platform: "ios", systemDeviceName: "Phone", notifier: { requestPermission: async () => true, notify: async () => undefined, dismissAsk: async () => undefined }, now: () => 1_000_000, core: cores.factory });
    await fleet.init();
    const gw = cores.sessions.at(-1)!;
    gw.connect();
    gw.recv({ t: "welcome", v: 2, host: "Mac", os: "macos", version: "0.48.0", device: "d", permission: "operate", features: ["text", "open"] });
    gw.recv({ t: "topology", windows: window({ shell: "zsh", state: "starting", seconds: 0 }) });
    fleet.setDraft(KEY, 12, "make");
    const r = fleet.run(KEY, 12, "make", { notify: false });
    await vi.advanceTimersByTimeAsync(0);
    const run = gw.sent.filter((m) => m.t === "run") as { id: string }[];
    expect(run).toHaveLength(1);
    gw.recv({ t: "ack", id: run[0]!.id, ok: true });
    await r;
    const state = () => ({ draft: fleet.state.drafts[`${KEY}:12`] ?? "", waits: fleet.state.waits?.[`${KEY}:12`]?.text ?? null, runs: gw.sent.filter((m) => m.t === "run").length });
    return { fleet, gw, state };
  }
  it("a command for a starting shell waits, and is not sent again when it is ready", async () => {
    const { fleet, gw, state } = await sent();
    expect(state()).toMatchObject({ draft: "", waits: "make" });
    gw.recv({ t: "topology", windows: window({ shell: "zsh", state: "ready" }) });
    fleet.store.flush();
    expect(state()).toEqual({ draft: "", waits: null, runs: 1 });
  });
  it("the shell ended: its text is in the message box again, and why is kept with the computer", async () => {
    const { fleet, gw, state } = await sent();
    const failed = [{ pane: 12, shell: "zsh", exit: 3, lines: ["bad line"], queued: "make" }];
    gw.recv({ t: "topology", windows: window(undefined, true), failed });
    fleet.store.flush();
    expect(state()).toEqual({ draft: "make", waits: null, runs: 1 });
    expect(fleet.state.hosts[0]!.failed).toEqual(failed);
    gw.recv({ t: "topology", windows: window(undefined, true) });
    fleet.store.flush();
    expect(fleet.state.hosts[0]!.failed).toBeUndefined();
  });
});

describe("what is drawn", () => {
  const deps = uiDeps("ios", {
    "@/paneView": { keptZoom: { value: 1 }, onKeptZoom: () => () => {} },
    "@/terminal": { LINE_RATIO: 1.4 },
    "./StatusMark": { WorkingRing: "WorkingRing" },
    "./Button": { Button: "Button" },
  });
  const ui = load("ui/ShellStart.tsx", deps) as { ShellStartLine: unknown; ShellFailed: unknown };
  const line = (p: Pane, a: object = {}) => render({ type: ui.ShellStartLine, props: { line: shellLine(p, { ...at, ...a }), children: [] } }) as Node;
  const heights = (n: Node) => (({ paddingTop, paddingBottom }) => ({ paddingTop, paddingBottom }))(flat(n.props.style) as Record<string, number>);

  it("the prompt and its empty place take the same room; empty, a screen reader does not find it", () => {
    const shown = line(ready);
    const empty = line(ready, { busy: true });
    expect(textOf(shown)).toBe("project1 ❯  ");
    expect(textOf(empty)).toBe(textOf(shown));
    expect(heights(empty)).toEqual(heights(shown));
    expect(flat(empty.props.style)).toMatchObject({ opacity: 0 });
    expect([shown.props.accessibilityLabel, shown.props.accessibilityElementsHidden, empty.props.accessibilityElementsHidden]).toEqual(["Ready", false, true]);
  });
  // it stands for the terminal's own line, whose text knows the app's zoom only
  it("the prompt does not follow the system's text size; the words do", () => {
    const scaled = (n: Node) => findAll(n, (t) => t.type === "Text").map((t) => t.props.allowFontScaling !== false);
    expect(scaled(line(ready))).toEqual([false, false, false]);
    for (const tree of [line(starting), line(with_({ shell: "zsh", state: "starting", seconds: 8 }))]) expect(scaled(tree)).not.toContain(false);
    const failed = render({ type: ui.ShellFailed, props: { failed: topo.failed![0], close: { label: "Close tab", onPress: () => {} }, busy: false, bottom: 0, children: [] } }) as Node;
    expect(scaled(failed)).not.toContain(false);
  });
  it("starting: the ring and the words; its spoken name does not count the seconds", () => {
    const tree = line(with_({ shell: "zsh", state: "starting", seconds: 8 }));
    expect(findAll(tree, (n) => n.type === "WorkingRing")).toHaveLength(1);
    expect(textOf(tree)).toBe("The startup files of your shell take long. You can send a command now. It runs when the shell is ready.Starting zsh… 8 s");
    expect(findAll(tree, (n) => n.props.accessibilityLabel === "Starting zsh…")).toHaveLength(1);
    const early = line(starting);
    expect(textOf(early)).toBe("· npm run devwaitsRuns when the shell is ready.Starting zsh… 8 s");
  });
  it("failed: why, its code, its last lines; Try again only where a tab may be opened", () => {
    const press = vi.fn();
    const draw = (failed: object, onTry?: () => void) => render({ type: ui.ShellFailed, props: { failed, onTry, close: { label: "Close tab", onPress: press }, busy: false, bottom: 0, children: [] } });
    const [zsh, fish] = topo.failed!;
    const tree = draw(zsh!, press);
    expect(textOf(tree)).toContain("zsh did not start.It ended with code 3 before the first prompt:/Users/me/.zshrc:12: command not found: nvm");
    expect(textOf(tree)).toContain("npm run devdid not run");
    const buttons = (t: unknown) => findAll(t, (n) => n.type === "Button").map((b) => [b.props.label, b.props.variant]);
    expect(buttons(tree)).toEqual([["Try again", "primary"], ["Close tab", undefined]]);
    expect(findAll(tree, (n) => n.type === "Button").every((b) => typeof b.props.maxFontSizeMultiplier === "number"), "docked: their words are capped").toBe(true);
    const other = draw(fish!);
    expect(textOf(other)).toBe("fish did not start.It ended before the first prompt.");
    expect(buttons(other)).toEqual([["Close tab", undefined]]);
  });
  it("the pane: the line is under the terminal and over the message box; a failed shell has neither", () => {
    const page = readFileSync(new URL("../src/app/host/[key]/pane/[id].tsx", import.meta.url), "utf8");
    expect(page.indexOf("<ShellStartLine")).toBeGreaterThan(page.indexOf("<StreamTerminal\n"));
    expect(page.indexOf("<ShellStartLine")).toBeLessThan(page.indexOf("          {footer}\n"));
    expect(page).toContain("covered: agent || fullScreen,");
    expect(page).toContain("(!loc || !!failed)");
    // the failed one's header keeps the pill, the way to the other tabs
    expect(page).toMatch(/\) : failed \? \([^?]*<TabPill title=\{cachedTitle \?\? "shell"\}[^>]*onOpen=\{openAllTabs\}/);
    expect(page.indexOf(") : closed ? (\n")).toBeLessThan(page.indexOf("failed ? (\n          <ShellFailed"));
  });
});
