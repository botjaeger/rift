import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { tabList } from "../src/allTabs";
import { ACK_TIMEOUT_MS, Fleet, MOVE_SETTLE_MS } from "../src/fleet";
import { hasMove, withMove } from "../src/moves";
import { toBase64Url } from "../src/noise/bytes";
import type { Window } from "../src/protocol/types";
import { HostsStore, MemoryStore } from "../src/stores";
import { fakeCores, type FakeCore, type FakeSession } from "./helpers/core";
import { gatewayKey, rng } from "./helpers/gateway";

// A tab or pane dropped on a new place stays there until the computer's list has it. A list is
// written as its tabs: "a b c", a split tab "b+x+y" (its panes), a pinned one "*a".

const fleets: Fleet[] = [];
beforeEach(() => vi.useFakeTimers());
afterEach(() => {
  for (const f of fleets.splice(0)) f.shutdown();
  vi.useRealTimers();
});

const id = (name: string) => name.codePointAt(0)!;
const windowsOf = (list: string, pid = 1): Window[] => [
  {
    pid,
    tabs: list.split(" ").filter(Boolean).map((t, index) => ({
      index,
      title: t.replace("*", "").split("+")[0]!,
      active: index === 0,
      ...(t.startsWith("*") ? { pinned: true } : {}),
      panes: t.replace("*", "").split("+").map((p, i) => ({ id: id(p), active: i === 0, cwd: "/r", job: null, last_command: null, last_exit: null })),
    })),
  },
];
const written = (windows: Window[]) =>
  windows.flatMap((w) => w.tabs.map((t) => (t.pinned ? "*" : "") + t.panes.map((p) => String.fromCodePoint(p.id)).join("+"))).join(" ");
const tabTo = (name: string, to: number) => ({ pane: id(name), kind: "tab" as const, to });

describe("a list after a move", () => {
  it("a tab goes to the place, each place keeps its index", () => {
    const w = withMove(windowsOf("a b c d"), tabTo("a", 2));
    expect(written(w)).toBe("b c a d");
    expect(w[0]!.tabs.map((t) => t.index)).toEqual([0, 1, 2, 3]);
    expect(written(withMove(windowsOf("a b c d"), tabTo("d", 0)))).toBe("d a b c");
  });

  it("a pane goes to the place in its own tab only", () => {
    expect(written(withMove(windowsOf("a b+x+y c"), { pane: id("b"), kind: "pane", to: 2 }))).toBe("a x+y+b c");
  });

  it("nothing changes: done already, the pane or the place gone, among the pinned tabs, another window's tabs", () => {
    const w = windowsOf("*a b+x c");
    for (const m of [tabTo("c", 2), tabTo("z", 0), tabTo("b", 9), tabTo("c", 0), tabTo("a", 1), { pane: id("b"), kind: "pane" as const, to: 2 }]) {
      expect(withMove(w, m)).toBe(w);
      expect(hasMove(w, m)).toBe(true);
    }
    const two = [...windowsOf("a b"), ...windowsOf("c d", 2)];
    expect(written(withMove(two, tabTo("c", 1)))).toBe("a b d c");
  });
});

/** A connected computer whose tabs are `list`; it moves tabs and answers only when a test says so. */
async function connected(list: string) {
  const kv = new MemoryStore();
  const cores = fakeCores();
  const key = toBase64Url(gatewayKey().publicKey);
  await new HostsStore(kv).save({ key, name: "Mac", addresses: ["10.0.0.1:1"], permission: "operate", pairedAt: "2026-10-17T00:00:00Z" });
  const fleet = new Fleet({ kv, randomBytes: rng, platform: "ios", systemDeviceName: "Phone", notifier: { requestPermission: async () => true, notify: async () => {} }, core: cores.factory });
  fleets.push(fleet);
  await fleet.init();
  const core: FakeCore = cores.cores[0]!;
  const gw = (): FakeSession => core.sessions.at(-1)!;
  const topology = (l: string) => gw().recv({ t: "topology", windows: windowsOf(l) });
  gw().connect();
  gw().recv({ t: "welcome", v: 2, host: "Mac", os: "macos", version: "0.48.0", device: "d", permission: "operate", features: ["move"] });
  topology(list);
  fleet.store.flush();
  /** What the Tabs sheet draws now (published, not only written). */
  const shown = () => {
    const host = fleet.store.getSnapshot().hosts[0]!;
    const rows = tabList(host, { now: 0, multi: false, waitingSince: () => null, asked: [] }, { query: "", current: null }).items;
    expect(new Set(rows.map((r) => r.key)).size).toBe(rows.length);
    expect(host.windows.flatMap((w) => w.tabs.map((t) => t.index))).toEqual(rows.map((_, i) => i));
    return written([{ pid: 1, tabs: rows.map((r) => r.row.tab) }]);
  };
  const move = (name: string, to: number, kind: "tab" | "pane" = "tab") => {
    const m = { result: null as null | { ok: boolean; message?: string }, id: "" };
    void fleet.moveShell(key, id(name), kind, to).then((r) => (m.result = r));
    m.id = (gw().sent.at(-1) as { id: string }).id;
    return m;
  };
  const accept = (m: { id: string }) => gw().recv({ t: "ack", id: m.id, ok: true });
  const refuse = (m: { id: string }) => gw().recv({ t: "ack", id: m.id, ok: false, error: "busy", message: "a pinned or grouped tab stays in its own zone" });
  return { fleet, key, gw, topology, shown, move, accept, refuse };
}
const pass = (ms = 0) => vi.advanceTimersByTimeAsync(ms);

describe("a row dropped on a new place", () => {
  it("is there at once, and stays through the list and the answer", async () => {
    const t = await connected("a b c d");
    const m = t.move("a", 2);
    expect(t.shown()).toBe("b c a d");
    await pass(1_000);
    expect(t.shown()).toBe("b c a d");
    t.topology("b c a d");
    t.accept(m);
    await pass(200);
    expect(t.shown()).toBe("b c a d");
    expect(m.result).toEqual({ ok: true });
    // done: the computer's next order is the one shown
    t.topology("a b c d");
    await pass(200);
    expect(t.shown()).toBe("a b c d");
  });

  it("the list alone ends it: a later move on the computer shows, answer or not", async () => {
    const t = await connected("a b c");
    t.move("a", 2);
    t.topology("b c a");
    t.topology("c b a");
    t.topology("a c b");
    await pass(200);
    expect(t.shown()).toBe("a c b");
  });

  it("a pane in its tab: the same", async () => {
    const t = await connected("a b+x+y");
    const m = t.move("b", 1, "pane");
    expect(t.shown()).toBe("a x+b+y");
    t.refuse(m);
    await pass();
    expect(t.shown()).toBe("a b+x+y");
  });

  it("refused: the computer's present list again, with the reason", async () => {
    const t = await connected("a b c");
    const m = t.move("a", 2);
    t.topology("a b c d");
    t.refuse(m);
    await pass();
    expect(t.shown()).toBe("a b c d");
    expect(m.result).toMatchObject({ ok: false, message: "Mac could not move it. Try again." });
  });

  it("the connection ends, or no answer comes in time: the present list again", async () => {
    const lost = await connected("a b c");
    const m = lost.move("a", 2);
    lost.gw().drop();
    await pass();
    expect(m.result).toMatchObject({ ok: false, code: "disconnected" });
    expect(lost.shown()).toBe("a b c");
    const mute = await connected("a b c");
    const n = mute.move("a", 2);
    await pass(ACK_TIMEOUT_MS - 1);
    expect(mute.shown()).toBe("b c a");
    await pass(1);
    expect(n.result).toMatchObject({ ok: false, code: "timeout" });
    expect(mute.shown()).toBe("a b c");
  });

  it("nothing goes out (a view-only device): the list never changes", async () => {
    const t = await connected("a b c");
    t.gw().recv({ t: "welcome", v: 2, host: "Mac", os: "macos", version: "0.48.0", device: "d", permission: "view", features: ["move"] });
    t.topology("a b c");
    void t.fleet.moveShell(t.key, id("a"), "tab", 2);
    expect(t.shown()).toBe("a b c");
  });

  it("accepted before the list has it (a busy window): it stays until the list comes, a short time at most", async () => {
    const t = await connected("a b c");
    t.accept(t.move("a", 2));
    await pass(1_000);
    t.topology("a b c");
    await pass(200);
    expect(t.shown()).toBe("b c a");
    t.topology("b c a");
    await pass(MOVE_SETTLE_MS * 2);
    expect(t.shown()).toBe("b c a");
    const never = await connected("a b c");
    never.accept(never.move("a", 2));
    await pass(MOVE_SETTLE_MS - 1);
    expect(never.shown()).toBe("b c a");
    await pass(1);
    expect(never.shown()).toBe("a b c");
  });
});

describe("the list changes while a row waits", () => {
  it("a tab opened, closed or moved on the computer: no row twice, none lost", async () => {
    const t = await connected("a b c d");
    const m = t.move("a", 2);
    for (const [list, want] of [["a b c d e", "b c a d e"], ["a c d e", "c d a e"], ["a d c e", "d c a e"], ["d c a e", "d c a e"]] as const) {
      t.topology(list);
      await pass(200);
      expect(t.shown()).toBe(want);
    }
    t.accept(m);
    await pass(200);
    expect(t.shown()).toBe("d c a e");
  });

  it("the moved tab closed, or its place gone: the computer's list", async () => {
    const t = await connected("a b c");
    t.move("a", 2);
    t.topology("b c");
    await pass(200);
    expect(t.shown()).toBe("b c");
    const u = await connected("a b c");
    u.move("a", 2);
    u.topology("a b");
    await pass(200);
    expect(u.shown()).toBe("a b");
  });
});

describe("two fast drops", () => {
  it("each stays: the lists and answers that come between never show an older order", async () => {
    const t = await connected("a b c d");
    const one = t.move("a", 2);
    const two = t.move("d", 0);
    const want = "d b c a";
    expect(t.shown()).toBe(want);
    for (const step of [() => t.topology("b c a d"), () => t.accept(one), () => t.topology("d b c a"), () => t.accept(two)]) {
      step();
      await pass(200);
      expect(t.shown()).toBe(want);
    }
    await pass(MOVE_SETTLE_MS * 2);
    expect(t.shown()).toBe(want);
  });

  it("the same row there and back: it does not jump when the first list comes", async () => {
    const t = await connected("a b c");
    const one = t.move("a", 2);
    const two = t.move("a", 0);
    for (const step of [() => {}, () => t.topology("b c a"), () => t.accept(one), () => t.topology("a b c"), () => t.accept(two)]) {
      step();
      await pass(200);
      expect(t.shown()).toBe("a b c");
    }
  });

  it("only the refused one goes back", async () => {
    const t = await connected("a b c d");
    const one = t.move("a", 2);
    t.move("d", 0);
    t.refuse(one);
    await pass();
    expect(t.shown()).toBe("d a b c");
  });

  it("both accepted before one list has both: that list ends both", async () => {
    const t = await connected("a b c d");
    t.accept(t.move("a", 2));
    t.accept(t.move("d", 0));
    await pass(1_000);
    t.topology("d b c a");
    await pass(200);
    expect(t.shown()).toBe("d b c a");
  });
});
