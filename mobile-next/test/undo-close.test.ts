import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import * as closing from "../src/closing";
import { UNDO_MS } from "../src/closing";
import { Fleet } from "../src/fleet";
import { toBase64Url } from "../src/noise/bytes";
import type { ServerMsg } from "../src/protocol/types";
import { HostsStore, MemoryStore, loadLastTabs, type HostRecord } from "../src/stores";
import { fakeCores } from "./helpers/core";
import { gatewayKey, rng } from "./helpers/gateway";
import { findAll, flat, load, react, render, textOf, uiDeps } from "./helpers/render";

// Undo after a close (the HigUndoNew board): the phone holds the close for 5 s and only then sends it.
// The tab leaves the lists at once and comes back whenever the close does not happen.

const KEY = toBase64Url(gatewayKey().publicKey);
const record: HostRecord = { key: KEY, name: "studio-mac", addresses: ["10.0.0.5:7878"], permission: "operate", pairedAt: "2026-10-12T10:00:00.000Z" };
const pane = (id: number, extra: object = {}) => ({ id, active: true, cwd: "/Users/me/code/api", job: null, last_command: null, last_exit: null, ...extra });
/** project1 (pane 1), project2 (split: 2 and 3), project3 (pane 4). */
const TABS = [
  { index: 0, title: "project1", active: true, panes: [pane(1)] },
  { index: 1, title: "project2", active: false, panes: [pane(2), pane(3, { active: false })] },
  { index: 2, title: "project3", active: false, panes: [pane(4)] },
];

async function connected(tabs: object[] = TABS, features = ["close", "move"], kv = new MemoryStore()) {
  let now = 1_000_000;
  const cores = fakeCores(() => now);
  const fleet = new Fleet({
    kv,
    randomBytes: rng,
    platform: "ios",
    systemDeviceName: "Phone",
    notifier: { requestPermission: async () => true, notify: async () => {}, dismissAsk: async () => {} },
    now: () => now,
    core: cores.factory,
  });
  await new HostsStore(kv).save(record);
  await fleet.init();
  const last = () => cores.sessions[cores.sessions.length - 1]!;
  const topology = (t: object[]) => last().recv({ t: "topology", windows: [{ pid: 1, background: false, tabs: t }] });
  last().connect();
  last().recv({ t: "welcome", v: 2, host: "studio-mac", os: "macos", version: "0.1.0", device: "d1", permission: "operate", features });
  topology(tabs);
  fleet.store.flush();
  return {
    kv,
    fleet,
    last,
    topology,
    advance: (ms: number) => {
      now += ms;
      vi.advanceTimersByTime(ms);
    },
    shown: () => fleet.host(KEY)!.windows.flatMap((w) => w.tabs.map((t) => `${t.title}:${t.panes.map((p) => p.id).join()}`)),
    closes: () => last().sent.filter((m) => m.t === "close") as unknown as { id: string; pane: number; kind: string }[],
    ack: (id: string, m: object = { ok: true }) => last().recv({ t: "ack", id, ...m } as ServerMsg),
    failed: () => fleet.state.closeFailed ?? null,
  };
}
const close = (pane: number, title: string, kind: "tab" | "pane" = "tab", shown = false) => ({ host: KEY, pane, kind, title, shown });
const settle = async () => {
  for (let i = 0; i < 5; i++) await Promise.resolve();
};

describe("a close is held for 5 s", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it("gone from the list at once, sent when the time ends, and not before", async () => {
    const t = await connected();
    expect(t.fleet.holdClose(close(4, "project3"))).toEqual({ ok: true });
    expect(t.shown()).toEqual(["project1:1", "project2:2,3"]);
    // the computer's own list still has it: it stays hidden
    t.topology(TABS);
    expect(t.shown()).toHaveLength(2);
    t.advance(UNDO_MS - 1);
    expect(t.closes()).toEqual([]);
    t.advance(1);
    expect(t.closes()).toMatchObject([{ pane: 4, kind: "tab" }]);
    t.ack(t.closes()[0]!.id);
    await settle();
    t.topology(TABS.slice(0, 2));
    expect([t.shown(), t.failed(), t.fleet.state.closing]).toEqual([["project1:1", "project2:2,3"], null, []]);
  });

  it("Undo: the tab is back in its place and nothing was sent, also later", async () => {
    const t = await connected();
    t.fleet.holdClose(close(1, "project1", "tab", true));
    expect(t.fleet.undoClose()).toMatchObject({ pane: 1, shown: true, sent: false });
    expect(t.shown()).toEqual(["project1:1", "project2:2,3", "project3:4"]);
    t.advance(UNDO_MS * 2);
    expect(t.closes()).toEqual([]);
    expect(t.fleet.undoClose()).toBeNull();
  });

  it("one pane of a split: the other stays, and Undo brings it back beside it", async () => {
    const t = await connected();
    t.fleet.holdClose(close(2, "project2 · pane 1", "pane"));
    expect(t.shown()).toEqual(["project1:1", "project2:3", "project3:4"]);
    t.fleet.undoClose();
    expect(t.shown()[1]).toBe("project2:2,3");
  });

  it("a second close sends the first at once; Undo is the second's", async () => {
    const t = await connected();
    t.fleet.holdClose(close(1, "project1"));
    t.advance(1000);
    t.fleet.holdClose(close(4, "project3"));
    expect(t.closes()).toMatchObject([{ pane: 1 }]);
    expect(t.shown()).toEqual(["project2:2,3"]);
    expect(t.fleet.undoClose()).toMatchObject({ pane: 4 });
    expect(t.shown()).toEqual(["project2:2,3", "project3:4"]);
    t.advance(UNDO_MS);
    expect(t.closes()).toHaveLength(1);
  });

  it("the app leaves the screen: sent at once, for iOS stops its timers", async () => {
    const t = await connected();
    t.fleet.holdClose(close(4, "project3"));
    t.fleet.setVisible(false);
    expect(t.closes()).toMatchObject([{ pane: 4 }]);
    expect(t.fleet.undoClose()).toBeNull();
  });

  it("the connection is lost in those 5 s: the tab is back, the phone says so, and nothing goes out later", async () => {
    const t = await connected();
    t.fleet.holdClose(close(4, "project3"));
    t.last().drop();
    expect(t.shown()).toContain("project3:4");
    expect(t.failed()).toBe("“project3” did not close. The connection to studio-mac was lost.");
    t.advance(UNDO_MS);
    t.last().connect();
    t.last().recv({ t: "welcome", v: 2, host: "studio-mac", os: "macos", version: "0.1.0", device: "d1", permission: "operate", features: ["close"] });
    t.topology(TABS);
    t.advance(UNDO_MS);
    expect(t.closes()).toEqual([]);
    t.fleet.clearCloseFailed();
    expect(t.failed()).toBeNull();
  });

  it("the computer refuses: the tab is back with the reason; one closed there already is no failure", async () => {
    const t = await connected();
    t.fleet.holdClose(close(4, "project3"));
    t.fleet.sendHeld();
    t.ack(t.closes()[0]!.id, { ok: false, error: "busy", message: "x" });
    await settle();
    expect(t.shown()).toContain("project3:4");
    expect(t.failed()).toBe("“project3” did not close. studio-mac could not close it. Try again.");
    // the next close clears the words
    t.fleet.holdClose(close(1, "project1"));
    expect(t.failed()).toBeNull();
    t.fleet.sendHeld();
    t.ack(t.closes()[1]!.id, { ok: false, error: "no_pane", message: "x" });
    await settle();
    expect(t.failed()).toBeNull();
  });

  it("closed on the computer meanwhile: nothing is sent and there is nothing to undo", async () => {
    const t = await connected();
    t.fleet.holdClose(close(4, "project3"));
    t.topology(TABS.slice(0, 2));
    expect(t.fleet.undoClose()).toBeNull();
    t.advance(UNDO_MS);
    expect(t.closes()).toEqual([]);
  });

  it("refused at once, with the tab in place, when the computer cannot be asked", async () => {
    const old = await connected(TABS, []);
    expect(old.fleet.holdClose(close(4, "project3"))).toMatchObject({ ok: false, code: "unsupported" });
    const away = await connected();
    away.last().drop();
    expect(away.fleet.holdClose(close(4, "project3"))).toMatchObject({ ok: false, code: "disconnected" });
    expect(away.fleet.state.closing ?? []).toEqual([]);
  });
});

describe("the last tabs, for the next start", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  const secret = [
    { index: 0, title: "project1", active: true, panes: [pane(1, { last_command: "curl -H token=SECRET", running: { started: 1, line: "SECRET output" } })] },
    // no folder: the title can be the command line of a program on a server
    { index: 1, title: "mysql -pSECRET", active: false, pinned: true, panes: [pane(2, { cwd: null, job: "mysql" })] },
    { index: 2, title: "project3", active: false, panes: [pane(4, { job: "claude", last_command: "claude" })] },
  ];

  it("keeps names and pane numbers alone: no command, output, folder, or a title that can be a command", async () => {
    const t = await connected(secret);
    await settle();
    const raw = JSON.stringify(await loadLastTabs(t.kv));
    expect(JSON.parse(raw)).toEqual({ [KEY]: [{ title: "project1", panes: [1], active: 1 }, { title: "Tab 2", panes: [2], active: 2, pinned: true }, { title: "project3", panes: [4], active: 4, agent: "claude" }] });
    expect(raw).not.toMatch(/SECRET|code|curl/);
  });

  it("a later start has them before the computer answers; its answer takes their place; unpairing removes them", async () => {
    const first = await connected(secret);
    await settle();
    const cores = fakeCores(() => 1);
    const next = new Fleet({ kv: first.kv, randomBytes: rng, platform: "ios", systemDeviceName: "Phone", notifier: { requestPermission: async () => true, notify: async () => {}, dismissAsk: async () => {} }, now: () => 1, core: cores.factory });
    await next.init();
    const names = () => (next.host(KEY)!.remembered ?? []).flatMap((w) => w.tabs.map((x) => x.title));
    expect(names()).toEqual(["project1", "Tab 2", "project3"]);
    const s = cores.sessions.at(-1)!;
    s.connect();
    s.recv({ t: "welcome", v: 2, host: "studio-mac", os: "macos", version: "0.1.0", device: "d1", permission: "operate", features: [] });
    s.recv({ t: "topology", windows: [{ pid: 1, background: false, tabs: TABS }] });
    next.store.flush();
    expect(names()).toEqual([]);
    await next.unpair(KEY);
    await settle();
    expect(await loadLastTabs(first.kv)).toEqual({});
  });
});

describe("the Undo toast", () => {
  const draw = (state: object, o: { focused?: boolean; replace?: boolean } = {}) => {
    const router = { push: vi.fn(), replace: vi.fn() };
    const fleet = { undoClose: vi.fn(() => ({ host: "mbp", pane: 4, shown: true })), clearCloseFailed: vi.fn() };
    const { UndoClose } = load(
      "ui/UndoClose.tsx",
      uiDeps("ios", {
        react,
        "expo-router": { useRouter: () => router, useIsFocused: () => o.focused ?? true },
        "@/closing": closing,
        "@/runtime": { fleet, useApp: () => state },
      }),
    ) as { UndoClose: unknown };
    return { tree: render({ type: UndoClose, props: { replace: o.replace, children: ["OTHER"] } }), router, fleet };
  };
  const held = { ...close(4, "project3", "tab", true), sent: false };

  it("Closed “project3” and Undo at 44 pt, 52 high; Undo of the pane on screen opens it again", () => {
    for (const replace of [true, false]) {
      const t = draw({ closing: [held] }, { replace });
      expect(textOf(t.tree)).toBe("Closed “project3”Undo");
      const undo = findAll(t.tree, (n) => n.props.accessibilityLabel === "Undo")[0]!;
      expect(flat(undo.props.style)).toMatchObject({ minWidth: 44, minHeight: 44 });
      expect(findAll(t.tree, (n) => flat(n.props.style).minHeight === 52)).toHaveLength(1);
      (undo.props.onPress as () => void)();
      expect(replace ? t.router.replace : t.router.push).toHaveBeenCalledExactlyOnceWith({ pathname: "/host/[key]/pane/[id]", params: { key: "mbp", id: "4" } });
    }
  });

  it("only the page on top shows it; once sent it is gone, and the page's own toast is back", () => {
    expect(textOf(draw({ closing: [held] }, { focused: false }).tree)).toBe("OTHER");
    expect(textOf(draw({ closing: [{ ...held, sent: true }] }).tree)).toBe("OTHER");
    expect(textOf(draw({}).tree)).toBe("OTHER");
  });

  it("a close that did not happen says why, with no Undo", () => {
    const t = draw({ closing: [], closeFailed: "“project3” did not close. The connection to studio-mac was lost." });
    expect(textOf(t.tree)).toBe("“project3” did not close. The connection to studio-mac was lost.");
    expect(findAll(t.tree, (n) => n.props.accessibilityLabel === "Undo")).toHaveLength(0);
  });
});
