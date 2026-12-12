import { readFileSync } from "node:fs";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  connectedLine,
  HOST_PANES_KEY,
  HOST_PANES_MAX,
  HostPaneMemory,
  keepPaired,
  keyGroups,
  needsYouCount,
  pairedDate,
  parseHostPanes,
  rememberPane,
  roundTrip,
  switchTarget,
} from "../src/computers";
import { Fleet, hostNameInput } from "../src/fleet";
import { MAX_HOST_NAME } from "../src/pairing";
import { toBase64Url } from "../src/noise/bytes";
import { pagePresentation } from "../src/pagePresentation";
import type { Window } from "../src/protocol/types";
import { HostsStore, MemoryStore } from "../src/stores";
import { fakeCores } from "./helpers/core";
import { gatewayKey, rng } from "./helpers/gateway";

const pane = (id: number, active = false, waiting = false) => ({ id, active, ...(waiting ? { waiting: { kind: "choice", prompt: "?", choices: ["Yes"], selected: 0, numbered: true, context: [] } } : null) });
const win = (tabs: { active?: boolean; panes: ReturnType<typeof pane>[] }[]) => ({ pid: 1, tabs: tabs.map((t, i) => ({ id: i, title: `t${i}`, active: !!t.active, panes: t.panes })) }) as unknown as Window;

describe("Computers: where a switch lands", () => {
  const windows = [win([{ panes: [pane(1)] }, { active: true, panes: [pane(2), pane(3, true)] }])];

  it("the pane last shown on that computer while it is still there", () => {
    expect(switchTarget(windows, true, 1)).toBe(1);
  });

  it("its active tab's active pane once the last one is gone", () => {
    expect(switchTarget(windows, true, 99)).toBe(3);
    expect(switchTarget(windows, true, undefined)).toBe(3);
  });

  it("the last pane while the computer's tabs are not known (offline: it reopens there)", () => {
    expect(switchTarget([], false, 7)).toBe(7);
  });

  it("nothing for a computer with no pane and none remembered (its tab list)", () => {
    expect(switchTarget([], false, undefined)).toBeNull();
    expect(switchTarget([], true, 7)).toBeNull();
  });
});

describe("Computers: the remembered panes", () => {
  it("remembers the pane per computer, unchanged when it already is", () => {
    const a = rememberPane({}, { host: "A", pane: 4 });
    expect(a).toEqual({ A: 4 });
    expect(rememberPane(a, { host: "A", pane: 4 })).toBe(a);
    expect(rememberPane(a, { host: "A", pane: null })).toBe(a);
    expect(rememberPane(a, null)).toBe(a);
    expect(rememberPane(a, { host: "B", pane: 9 })).toEqual({ A: 4, B: 9 });
  });

  it("keeps at most HOST_PANES_MAX, dropping the oldest", () => {
    let m = {};
    for (let i = 0; i <= HOST_PANES_MAX; i++) m = rememberPane(m, { host: `h${i}`, pane: i });
    expect(Object.keys(m)).toHaveLength(HOST_PANES_MAX);
    expect(m).not.toHaveProperty("h0");
    expect(m).toHaveProperty(`h${HOST_PANES_MAX}`, HOST_PANES_MAX);
  });

  it("drops computers no longer paired", () => {
    const m = { A: 1, B: 2 };
    expect(keepPaired(m, ["A", "B"])).toBe(m);
    expect(keepPaired(m, ["B"])).toEqual({ B: 2 });
  });

  it("reads only a well-formed stored map", () => {
    expect(parseHostPanes(null)).toEqual({});
    expect(parseHostPanes("not json")).toEqual({});
    expect(parseHostPanes("[1,2]")).toEqual({});
    expect(parseHostPanes(JSON.stringify({ A: 3, B: -1, C: 1.5, D: "4", "": 2 }))).toEqual({ A: 3 });
  });

  it("is kept across app runs", async () => {
    const kv = new MemoryStore();
    const one = new HostPaneMemory(kv);
    await one.load();
    one.note({ host: "A", pane: 5 }, ["A"]);
    await vi.waitFor(async () => expect(await kv.get(HOST_PANES_KEY)).toBe(JSON.stringify({ A: 5 })));
    const two = new HostPaneMemory(kv);
    await two.load();
    expect(two.get("A")).toBe(5);
  });

  it("a pane noted while the stored map is still being read keeps the other computers' panes", async () => {
    const kv = new MemoryStore();
    await kv.set(HOST_PANES_KEY, JSON.stringify({ A: 4 }));
    const get = kv.get.bind(kv);
    let release!: () => void;
    kv.get = async (k) => {
      await new Promise<void>((r) => { release = r; });
      return get(k);
    };
    const one = new HostPaneMemory(kv);
    const loading = one.load();
    one.note({ host: "B", pane: 2 }, ["A", "B"]);
    await Promise.resolve();
    release();
    await loading;
    await vi.waitFor(async () => expect(JSON.parse((await get(HOST_PANES_KEY))!)).toEqual({ A: 4, B: 2 }));
  });
});

describe("Computers: each computer's line", () => {
  it("counts the panes that need you", () => {
    expect(needsYouCount([win([{ panes: [pane(1, false, true), pane(2)] }, { panes: [pane(3, false, true)] }])])).toBe(2);
    expect(needsYouCount([])).toBe(0);
  });

  it("says how it is reached, the round trip once known, and its tabs", () => {
    const ok = (ms: number | null) => [{ path: { kind: "lan" }, state: "ok", latencyMs: ms, note: null, addr: "" }] as never;
    expect(connectedLine({ path: { kind: "lan" } as never, paths: ok(3.4) }, 4)).toBe("This network · 3 ms · 4 tabs");
    expect(connectedLine({ path: { kind: "relay" } as never, paths: ok(null) }, 1)).toBe("Over the relay · 1 tab");
    expect(roundTrip({ paths: [] })).toBeNull();
  });

  it("writes the key in fours and the paired date in full", () => {
    expect(keyGroups("R45tcRB39vYhrDdExyz")).toBe("R45t cRB3 9vYh rDdE");
    expect(pairedDate("2026-11-12T10:00:00Z")).toBe("12 Nov 2026");
    expect(pairedDate("nonsense")).toBe("");
  });
});

describe("pushed pages: a card, or full screen over a sheet", () => {
  it("a card from a page, full screen when a sheet is anywhere under it", () => {
    const r = (name: string) => ({ key: name, name });
    expect(pagePresentation([r("index"), r("host/[key]/pane/[id]"), r("computers")], "computers")).toBe("card");
    expect(pagePresentation([r("index"), r("host/[key]/pane/[id]"), r("this-pane"), r("connection")], "connection")).toBe("fullScreenModal");
    expect(pagePresentation([r("index"), r("this-pane"), r("connection"), r("speed")], "speed")).toBe("fullScreenModal");
    // being pushed (not in the list yet): everything is under it
    expect(pagePresentation([r("index"), r("tabs")], "computers")).toBe("fullScreenModal");
  });
});

describe("a computer's name set on this phone", () => {
  const fleets: Fleet[] = [];
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => {
    for (const f of fleets.splice(0)) f.shutdown();
    vi.useRealTimers();
  });

  async function setup(kv = new MemoryStore()) {
    const key = gatewayKey();
    const host = toBase64Url(key.publicKey);
    const cores = fakeCores();
    const fleet = new Fleet({ kv, randomBytes: rng, platform: "ios", systemDeviceName: "Test phone", notifier: { requestPermission: async () => true, notify: async () => {} }, core: cores.factory });
    fleets.push(fleet);
    await new HostsStore(kv).save({ key: host, name: "Host", addresses: ["127.0.0.1:1"], permission: "operate", pairedAt: "2026-10-17T00:00:00Z" });
    await fleet.init();
    const ws = cores.sessions.at(-1)!;
    ws.connect();
    ws.recv({ t: "welcome", v: 2, host: "Host", os: "macos", version: "0.13.0", device: "test", permission: "operate", features: ["text"] });
    return { fleet, ws, host, kv };
  }

  it("one line, trimmed, at most MAX_HOST_NAME", () => {
    expect(hostNameInput("  Studio\nMac \t")).toBe("Studio Mac");
    expect([...hostNameInput("x".repeat(300))]).toHaveLength(MAX_HOST_NAME);
    expect(hostNameInput("   ")).toBe("");
  });

  it("is saved, and kept over the name the computer's welcome says", async () => {
    const { fleet, ws, host, kv } = await setup();
    expect(await fleet.renameHost(host, "Work Mac")).toBe(true);
    expect(fleet.state.hosts[0]!.record.name).toBe("Work Mac");
    expect((await new HostsStore(kv).load())[0]!.name).toBe("Work Mac");
    ws.recv({ t: "welcome", v: 2, host: "Host", os: "macos", version: "0.13.1", device: "test", permission: "operate", features: ["text"] });
    await vi.advanceTimersByTimeAsync(0);
    expect(fleet.state.hosts[0]!.record.name).toBe("Work Mac");
    expect((await new HostsStore(kv).load())[0]!.version).toBe("0.13.1");
  });

  it("an empty name goes back to the computer's own, which its welcome then keeps up to date", async () => {
    const { fleet, ws, host } = await setup();
    await fleet.renameHost(host, "Work Mac");
    expect(await fleet.renameHost(host, "  ")).toBe(true);
    expect(fleet.state.hosts[0]!.record.name).toBe("Host");
    ws.recv({ t: "welcome", v: 2, host: "Host renamed", os: "macos", version: "0.13.1", device: "test", permission: "operate", features: ["text"] });
    await vi.advanceTimersByTimeAsync(0);
    expect(fleet.state.hosts[0]!.record.name).toBe("Host renamed");
  });

  it("a welcome that lands while the rename is saving never overwrites the saved rename", async () => {
    const { fleet, ws, host, kv } = await setup();
    const set = kv.set.bind(kv);
    let release!: () => void;
    let held = true;
    kv.set = async (k, v) => {
      if (k === `rift.host.${host}` && held) {
        held = false;
        await new Promise<void>((r) => { release = r; });
      }
      return set(k, v);
    };
    const renaming = fleet.renameHost(host, "Work Mac");
    await vi.advanceTimersByTimeAsync(0);
    // the computer reconnects with its own (new) name while the rename's write is held
    ws.recv({ t: "welcome", v: 2, host: "Studio", os: "macos", version: "0.13.1", device: "test", permission: "operate", features: ["text"] });
    await vi.advanceTimersByTimeAsync(0);
    release();
    expect(await renaming).toBe(true);
    await vi.advanceTimersByTimeAsync(0);
    expect(fleet.state.hosts[0]!.record.name).toBe("Work Mac");
    const saved = (await new HostsStore(kv).load())[0]!;
    expect([saved.name, saved.renamed, saved.version]).toEqual(["Work Mac", true, "0.13.1"]);
  });

  it("a rename and a notification switch in flight together both stay saved", async () => {
    const { fleet, host, kv } = await setup();
    const set = kv.set.bind(kv);
    let release!: () => void;
    let held = true;
    kv.set = async (k, v) => {
      if (k === `rift.host.${host}` && held) {
        held = false;
        await new Promise<void>((r) => { release = r; });
      }
      return set(k, v);
    };
    const renaming = fleet.renameHost(host, "Work Mac");
    await vi.advanceTimersByTimeAsync(0);
    const muting = fleet.setHostNotifications(host, false);
    await vi.advanceTimersByTimeAsync(0);
    release();
    await Promise.all([renaming, muting]);
    const saved = (await new HostsStore(kv).load())[0]!;
    expect([saved.name, saved.renamed, saved.notifications]).toEqual(["Work Mac", true, false]);
    const shown = fleet.state.hosts[0]!.record;
    expect([shown.name, shown.renamed, shown.notifications]).toEqual(["Work Mac", true, false]);
  });

  it("a metadata refresh keeps a stored rename", async () => {
    const kv = new MemoryStore();
    const store = new HostsStore(kv);
    const r = { key: toBase64Url(gatewayKey().publicKey), name: "Work Mac", renamed: true, addresses: ["127.0.0.1:1"], permission: "operate" as const, pairedAt: "2026-10-17T00:00:00Z" };
    await store.save(r);
    const { renamed: _, ...stale } = r;
    await store.refresh({ ...stale, name: "Studio", version: "0.13.1" });
    const saved = (await store.load())[0]!;
    expect([saved.name, saved.renamed, saved.version]).toEqual(["Work Mac", true, "0.13.1"]);
  });

  it("a failed save keeps the old name", async () => {
    const { fleet, host, kv } = await setup();
    const set = kv.set.bind(kv);
    kv.set = async (k, v) => {
      if (k === `rift.host.${host}`) throw new Error("keychain unavailable");
      return set(k, v);
    };
    expect(await fleet.renameHost(host, "Work Mac")).toBe(false);
    expect(fleet.state.hosts[0]!.record.name).toBe("Host");
  });
});

describe("a caption over one card of its own (PageGroup bare)", () => {
  const src = (f: string) => readFileSync(join(__dirname, "../src", f), "utf8");
  it("draws the children without the group box", () => {
    expect(src("ui/Rows.tsx")).toContain("{bare ? children : <View style={styles.box}>{children}</View>}");
  });
  it("a computer's Key and the local page's groups use it, so no box sits around a single card", () => {
    expect(src("app/computer.tsx")).toContain('<PageGroup title="Key" bare>');
    expect(src("app/local-page.tsx")).toContain('<PageGroup title="In this pane" bare>');
    expect(src("app/local-page.tsx")).toContain('<PageGroup title="Port" bare footer=');
  });
});
