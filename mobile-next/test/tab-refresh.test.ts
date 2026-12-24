import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { homeModel, tabList } from "../src/allTabs";
import { Fleet, REFRESH_TIMEOUT_MS } from "../src/fleet";
import { toBase64Url } from "../src/noise/bytes";
import { MAX_RETRIES } from "../src/protocol/client";
import { HostsStore, MemoryStore } from "../src/stores";
import { FAKE_RETRY_MS, fakeCores, type FakeCore, type FakeSession } from "./helpers/core";
import { gatewayKey, rng } from "./helpers/gateway";

// A pull on the tab list (Fleet.refreshTabs). The core's 2 s limit for a dead connection is tested
// on the host (crates/rift-mobile/tests); here a dead connection is a socket that drops.

const fleets: Fleet[] = [];
beforeEach(() => vi.useFakeTimers());
afterEach(() => {
  for (const f of fleets.splice(0)) f.shutdown();
  vi.useRealTimers();
});

const topology = (...tabs: [number, string][]) => ({
  t: "topology",
  windows: [
    {
      pid: 1,
      tabs: tabs.map(([id, title], index) => ({
        index,
        title,
        active: index === 0,
        panes: [{ id, active: true, cwd: "/r", job: null, last_command: null, last_exit: null }],
      })),
    },
  ],
});

/** A fleet with `n` computers, each still at its first dial. */
async function dialing(n: number) {
  const kv = new MemoryStore();
  const cores = fakeCores();
  const keys: string[] = [];
  for (let i = 0; i < n; i++) {
    const key = toBase64Url(gatewayKey().publicKey);
    keys.push(key);
    await new HostsStore(kv).save({ key, name: `Mac ${i}`, addresses: [`10.0.0.${i + 1}:1`], permission: "operate", pairedAt: "2026-10-17T00:00:00Z" });
  }
  const fleet = new Fleet({ kv, randomBytes: rng, platform: "ios", systemDeviceName: "Phone", notifier: { requestPermission: async () => true, notify: async () => {} }, core: cores.factory });
  fleets.push(fleet);
  await fleet.init();
  return { fleet, keys, cores: cores.cores };
}

const last = (c: FakeCore): FakeSession => c.sessions.at(-1)!;
const answer = (c: FakeCore, list: object = topology([1, "a"], [2, "b"])) => {
  last(c).connect();
  last(c).recv({ t: "welcome", v: 2, host: "Mac", os: "macos", version: "0.47.0", device: "d", permission: "operate", features: [] });
  last(c).recv(list);
};
const pong = (c: FakeCore) => c.emit({ e: "pong", ms: 3 });
const dials = (cores: FakeCore[]) => cores.map((c) => c.sessions.length);

/** `n` computers, connected, each with tabs a and b. */
async function connected(n: number) {
  const t = await dialing(n);
  for (const c of t.cores) answer(c);
  t.fleet.store.flush();
  return t;
}

/** A pull, and whether it ended. */
function pull(fleet: Fleet, keys: string[]) {
  const p = { ended: false };
  void fleet.refreshTabs(keys).then(() => (p.ended = true));
  return p;
}
const pass = (ms = 0) => vi.advanceTimersByTimeAsync(ms);

describe("a pull on the tab list", () => {
  it("0 computers: ends at once", async () => {
    const { fleet } = await dialing(0);
    const p = pull(fleet, []);
    await pass();
    expect(p.ended).toBe(true);
  });

  it("an open connection is checked, not dialed again; its answer ends the pull", async () => {
    const { fleet, keys, cores } = await connected(1);
    const p = pull(fleet, keys);
    await pass(100);
    expect([cores[0]!.checks, p.ended]).toEqual([1, false]);
    pong(cores[0]!);
    await pass();
    expect([p.ended, dials(cores)]).toEqual([true, [1]]);
  });

  it("several computers: only the ones asked for, and the pull waits for the last", async () => {
    const { fleet, keys, cores } = await connected(3);
    const p = pull(fleet, keys.slice(0, 2));
    pong(cores[0]!);
    await pass();
    expect(p.ended).toBe(false);
    pong(cores[1]!);
    await pass();
    expect([p.ended, cores.map((c) => c.checks)]).toEqual([true, [1, 1, 0]]);
  });

  it("a computer that never answers: ends at 5 s, and the next pull asks again", async () => {
    const { fleet, keys, cores } = await connected(1);
    const p = pull(fleet, keys);
    await pass(REFRESH_TIMEOUT_MS - 1);
    expect(p.ended).toBe(false);
    await pass(1);
    expect([p.ended, REFRESH_TIMEOUT_MS]).toEqual([true, 5_000]);
    void fleet.refreshTabs(keys);
    expect(cores[0]!.checks).toBe(2);
  });

  it("the check finds a dead connection: the pull waits for the new one's list, one tab added and one removed, no double rows", async () => {
    const { fleet, keys, cores } = await connected(1);
    const p = pull(fleet, keys);
    last(cores[0]!).drop();
    await pass(FAKE_RETRY_MS);
    expect([p.ended, dials(cores)]).toEqual([false, [2]]);
    last(cores[0]!).connect();
    last(cores[0]!).recv({ t: "welcome", v: 2, host: "Mac", os: "macos", version: "0.47.0", device: "d", permission: "operate", features: [] });
    // alive, but its list is still to come
    pong(cores[0]!);
    await pass();
    expect(p.ended).toBe(false);
    last(cores[0]!).recv(topology([2, "b"], [3, "c"]));
    await pass();
    expect(p.ended).toBe(true);
    // what the page draws, with no wait for the store's next publish
    const host = fleet.store.getSnapshot().hosts[0]!;
    const ctx = { now: 0, multi: false, waitingSince: () => null, asked: [] } as never;
    expect(tabList(host, ctx, { query: "", current: null }).items.map((i) => i.row.title)).toEqual(["b", "c"]);
    expect(homeModel(host, ctx, { filter: "all", query: "" }).rows.map((r) => r.title)).toEqual(["b", "c"]);
  });

  it("a computer that waits to retry is dialed now; no answer ends the pull", async () => {
    const { fleet, keys, cores } = await connected(1);
    last(cores[0]!).drop();
    const p = pull(fleet, keys);
    expect(dials(cores)).toEqual([2]);
    await pass();
    expect(p.ended).toBe(false);
    last(cores[0]!).drop();
    await pass();
    expect([p.ended, fleet.host(keys[0]!)!.conn.status]).toEqual([true, "closed"]);
  });

  it("two pulls in a row: one dial for each computer, and both end together", async () => {
    const { fleet, keys, cores } = await connected(2);
    last(cores[0]!).drop();
    const a = pull(fleet, keys);
    const b = pull(fleet, keys);
    expect([dials(cores), cores[1]!.checks]).toEqual([[2, 1], 1]);
    pong(cores[1]!);
    answer(cores[0]!);
    await pass();
    expect([a.ended, b.ended]).toEqual([true, true]);
  });

  it("a pull during a dial starts no second one and waits for it", async () => {
    const { fleet, keys, cores } = await dialing(1);
    expect(fleet.host(keys[0]!)!.conn.status).toBe("connecting");
    const p = pull(fleet, keys);
    await pass(100);
    expect([p.ended, dials(cores)]).toEqual([false, [1]]);
    answer(cores[0]!);
    await pass();
    expect([p.ended, dials(cores)]).toEqual([true, [1]]);
  });

  it("a failure that needs the user keeps its state: no dial, ends at once", async () => {
    const { fleet, keys, cores } = await dialing(2);
    last(cores[0]!).connect();
    last(cores[0]!).recv({ t: "error", code: "auth", message: "revoked" });
    last(cores[1]!).mismatch();
    const before = keys.map((k) => fleet.host(k)!.conn);
    const p = pull(fleet, keys);
    await pass();
    expect([p.ended, dials(cores)]).toEqual([true, [1, 1]]);
    expect(keys.map((k) => fleet.host(k)!.conn)).toEqual(before);
    expect(before.map((c) => c.failure)).toEqual(["auth", "key_mismatch"]);
  });

  it("a computer that gave up gets one round: found, its list shows; not found, it stays stopped", async () => {
    const { fleet, keys, cores } = await connected(1);
    const c = cores[0]!;
    for (let i = 0; i < MAX_RETRIES; i++) {
      last(c).drop();
      await pass(FAKE_RETRY_MS);
    }
    last(c).drop();
    expect(fleet.host(keys[0]!)!.conn.failure).toBe("gave_up");
    const used = c.sessions.length;
    const p = pull(fleet, keys);
    await pass();
    expect([p.ended, c.sessions.length]).toEqual([false, used + 1]);
    last(c).drop();
    await pass(FAKE_RETRY_MS);
    expect([p.ended, c.sessions.length, fleet.host(keys[0]!)!.conn.failure]).toEqual([true, used + 1, "gave_up"]);
    const q = pull(fleet, keys);
    answer(c);
    await pass();
    expect([q.ended, fleet.host(keys[0]!)!.conn.status]).toEqual([true, "open"]);
  });

  it.each(["offline", "closed"] as const)("connections held closed (%s): a pull ends at once with no dial, and one that waits ends", async (why) => {
    const { fleet, keys, cores } = await connected(1);
    // a hidden round (the core's `probe`) says nothing when it is closed
    if (why === "closed") cores[0]!.suspend = () => {};
    const waits = pull(fleet, keys);
    fleet.suspendConnections(why);
    await pass();
    expect(waits.ended).toBe(true);
    const p = pull(fleet, keys);
    await pass();
    expect([p.ended, dials(cores), cores[0]!.checks]).toEqual([true, [1], 1]);
  });

  it("an unpaired computer does not hold the pull", async () => {
    const { fleet, keys } = await connected(1);
    const p = pull(fleet, keys);
    await fleet.unpair(keys[0]!);
    await pass();
    expect(p.ended).toBe(true);
  });
});
