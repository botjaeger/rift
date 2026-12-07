// The client's own half: subscribe/seq/older, ids and acks, chips, output, uploads, input pacing
// and the speed meter, over a fake of the Rust core's connection (test/helpers/core.ts). The
// socket, the handshake, the paths, pings and the backoff are the core's, tested on the host
// (crates/rift-mobile/tests).
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { generateKeyPair } from "../src/noise/noise";
import { toBase64Url } from "../src/noise/bytes";
import { INPUT_RATE, OUTPUT_TIMEOUT_MS, RiftClient, type ConnState } from "../src/protocol/client";
import type { Block } from "../src/protocol/types";
import { FAKE_RETRY_MS, fakeCores } from "./helpers/core";
import { gatewayKey, rng } from "./helpers/gateway";

const block = (id: number): Block => ({
  id,
  command: "true",
  state: "done",
  exit: 0,
  duration_ms: 1,
  cwd: null,
  branch: null,
  output: "",
  dropped: 0,
  restored: false,
});
const welcome = {
  t: "welcome",
  v: 2,
  host: "studio-mac",
  os: "macos",
  version: "0.1.0",
  device: "d3f1",
  permission: "operate",
} as const;
const snapshot = (seq: number) => ({ t: "snapshot", pane: 12, seq, blocks: [block(1)], has_older: false }) as const;
const update = (seq: number) => ({ t: "update", pane: 12, seq, blocks: [block(seq)], removed: [] }) as const;

const GATEWAY = gatewayKey();
const DEVICE = generateKeyPair(rng);

function setup(opts: { addresses?: string[]; relay?: string; retry?: boolean } = {}) {
  const cores = fakeCores();
  const states: ConnState[] = [];
  const applied: string[] = [];
  const acks: unknown[] = [];
  const done: unknown[] = [];
  const ends: unknown[] = [];
  let unsupported = 0;
  const client = new RiftClient({
    addresses: opts.addresses ?? ["127.0.0.1:7878"],
    relay: opts.relay ?? null,
    identity: DEVICE,
    gatewayKey: GATEWAY.publicKey,
    hello: () => ({ name: "Sam's iPhone", platform: "ios" }),
    randomBytes: rng,
    retry: opts.retry,
    core: cores.factory,
    events: {
      onState: (s) => states.push(s),
      onPane: (m) => applied.push(m.t === "older" ? "older" : `${m.t}:${m.seq}`),
      onAck: (m) => acks.push(m),
      onDone: (m) => done.push(m),
      onStreamEnd: (m) => ends.push(m),
      onStreamUnsupported: () => unsupported++,
    },
  });
  const core = () => cores.cores[0]!;
  return {
    client,
    core,
    sockets: cores.sessions,
    last: cores.last,
    states,
    applied,
    acks,
    done,
    ends,
    get unsupported() {
      return unsupported;
    },
  };
}

/** Connects, authenticates and subscribes pane 12 with a snapshot at `seq`. */
function connected(seq = 41) {
  const t = setup();
  t.client.start();
  t.last().connect();
  t.last().recv(welcome);
  t.client.subscribe(12);
  t.last().recv(snapshot(seq));
  return t;
}

describe("RiftClient on the core", () => {
  it("hands the core its config: addresses, relay, keys as base64url, the hello", () => {
    const t = setup({ addresses: ["10.0.0.5:7878"], relay: "wss://relay.example.com", retry: false });
    expect(t.core().config).toEqual({
      addresses: ["10.0.0.5:7878"],
      relay: "wss://relay.example.com",
      preferRelay: false,
      identity: toBase64Url(DEVICE.privateKey),
      gatewayKey: toBase64Url(GATEWAY.publicKey),
      hello: { name: "Sam's iPhone", platform: "ios" },
      retry: false,
    });
  });

  it("refuses a pairing without an address", () => {
    expect(() => setup({ addresses: [] })).toThrow();
  });

  it("passes the core's state on, and what it learned of the paths", () => {
    const t = setup();
    t.client.start();
    expect(t.states.at(-1)).toMatchObject({ status: "connecting" });
    t.last().connect();
    t.last().recv({ ...welcome, addresses: ["10.0.0.7:7878"] });
    expect(t.states.at(-1)).toMatchObject({ status: "open", attempt: 0 });
    expect(t.client.isOpen).toBe(true);
    expect(t.client.lanAddresses).toEqual(["10.0.0.7:7878", "127.0.0.1:7878"]);
    expect(t.client.preferredAddress).toBe("127.0.0.1:7878");
  });

  it("a reconnect resumes the subscription after the last applied seq", () => {
    vi.useFakeTimers();
    try {
      const { last, sockets, applied, states } = connected(41);
      last().recv(update(42));
      last().drop();
      expect(states.at(-1)).toMatchObject({ status: "closed" });
      vi.advanceTimersByTime(FAKE_RETRY_MS);
      expect(sockets).toHaveLength(2);
      last().connect();
      expect(last().sent).toEqual([]);
      last().recv(welcome);
      expect(last().sent[0]).toEqual({ t: "subscribe", pane: 12, after: 42 });
      last().recv(update(43));
      expect(applied.at(-1)).toBe("update:43");
    } finally {
      vi.useRealTimers();
    }
  });

  it("close frees the core and fails what waited", async () => {
    const t = connected();
    const p = t.client.output(12, 86, 0, 10);
    t.client.close();
    expect(await p).toMatchObject({ ok: false, code: "disconnected" });
    expect(t.client.run(12, "ls")).toBeNull();
  });
});

describe("RiftClient stream", () => {
  it("follows the subscribed pane on the core; null stops", () => {
    const t = connected();
    t.client.stream(12);
    expect(t.client.streamedPane).toBe(12);
    t.client.stream(null);
    expect(t.core().followed).toEqual([12, null]);
    expect(t.client.streamedPane).toBeNull();
  });

  it("lets the core hold the streamed pane tall only while an agent or a pager runs in it", () => {
    const t = connected();
    const topology = (job: string | null, last_command: string | null) => ({
      t: "topology",
      windows: [{ pid: 1, tabs: [{ index: 0, title: "t", active: true, panes: [{ id: 12, active: true, cwd: null, job, last_command, last_exit: null }] }] }],
    });
    t.client.stream(12);
    t.last().recv(topology("vim", "vim notes.md"));
    expect(t.core().tallOks).toEqual([]);
    t.last().recv(topology("claude", "claude"));
    expect(t.core().tallOks).toEqual([12]);
    // the same again: not told twice
    t.last().recv(topology("claude", "claude"));
    expect(t.core().tallOks).toEqual([12]);
    // the agent quits and vim runs: the hold is given back
    t.last().recv(topology("vim", "vim notes.md"));
    expect(t.core().tallOks).toEqual([12, null]);
    t.last().recv(topology("less", "less big.log"));
    expect(t.core().tallOks).toEqual([12, null, 12]);
    // another pane, not in the topology: none
    t.client.stream(13);
    expect(t.core().tallOks).toEqual([12, null, 12, null]);
  });

  it("a gateway without streams says so; a stream's end is passed on", () => {
    const t = setup();
    t.client.start();
    t.client.stream(12);
    t.last().connect();
    t.last().recv(welcome);
    expect(t.unsupported).toBe(1);
    t.last().recv({ t: "stream_end", pane: 12, reason: "gone" });
    expect(t.ends).toEqual([{ t: "stream_end", pane: 12, reason: "gone" }]);
  });

  it("the terminal view attaches through the core", async () => {
    const t = connected();
    expect(await t.client.attach(12, 5)).toBe(true);
    expect(t.core().attached.get(12)).toBe(5);
    await t.client.detach(12);
    expect(t.core().attached.size).toBe(0);
  });
});

describe("RiftClient speed meter", () => {
  it("reads the core's round trips, echoes and traffic; a welcome starts over", () => {
    const t = connected();
    const m = () => t.client.meter.snapshot(Date.now());
    t.core().emit({ e: "pong", ms: 84 });
    t.core().emit({ e: "echo", what: "input", ms: 41 });
    t.core().emit({ e: "echo", what: "scroll", ms: 25 });
    t.core().emit({ e: "traffic", in: 5_000, out: 300, frames: 7 });
    expect(m()).toMatchObject({ rtt: [84], echo: [41], scroll: [25], bytesIn: 5_000, bytesOut: 300, frames: 7 });
    t.last().recv(welcome);
    expect(m()).toMatchObject({ rtt: [], echo: [], scroll: [], frames: 0 });
  });
});

describe("RiftClient session", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it("subscribes only after welcome, fresh with after=null", () => {
    const { client, last } = setup();
    client.start();
    client.subscribe(12);
    last().connect();
    expect(last().sent).toEqual([]);
    last().recv(welcome);
    expect(last().sent[0]).toEqual({ t: "subscribe", pane: 12, after: null });
  });

  it("applies in-order updates and drops duplicates", () => {
    const { last, applied, client } = connected(41);
    last().recv(update(42));
    last().recv(update(43));
    last().recv(update(43));
    last().recv(update(40));
    expect(applied).toEqual(["snapshot:41", "update:42", "update:43"]);
    expect(client.appliedSeq).toBe(43);
  });

  it("on a seq gap re-subscribes with after = last applied seq, once", () => {
    const { last, applied } = connected(41);
    last().recv(update(42));
    const before = last().sent.length;
    last().recv(update(44)); // 43 missing
    last().recv(update(45));
    expect(applied).toEqual(["snapshot:41", "update:42"]);
    expect(last().sent.slice(before)).toEqual([{ t: "subscribe", pane: 12, after: 42 }]);
    last().recv(update(43));
    last().recv(update(44));
    expect(applied).toEqual(["snapshot:41", "update:42", "update:43", "update:44"]);
  });

  it("ignores updates and snapshots for another pane", () => {
    const { last, applied } = connected(41);
    last().recv({ ...update(42), pane: 13 });
    last().recv({ ...snapshot(5), pane: 13 });
    expect(applied).toEqual(["snapshot:41"]);
  });

  it("a non-auth error keeps the connection", () => {
    const { last, client } = connected();
    last().recv({ t: "error", code: "no_pane", message: "pane 12 closed" });
    expect(client.connState).toMatchObject({ status: "open", error: "pane 12 closed" });
  });

  it("ignores unknown and malformed messages", () => {
    const { last, applied, client } = connected();
    last().recv({ t: "telemetry", x: 1 });
    last().recv({ t: "update", pane: 12, seq: "42" });
    expect(applied).toEqual(["snapshot:41"]);
    expect(client.connState.status).toBe("open");
  });

  it("switching panes subscribes fresh; older requests carry the pane", () => {
    const { client, last } = connected(41);
    client.requestOlder(1);
    client.subscribe(13);
    expect(last().sent.slice(-2)).toEqual([
      { t: "older", pane: 12, before: 1 },
      { t: "subscribe", pane: 13, after: null },
    ]);
  });

  it("run, keys and forget go out with ids; acks and done come back", () => {
    const { client, last, acks, done } = connected();
    const r = client.run(12, "cargo fmt --all");
    const k = client.keys(12, ["ctrl+c"]);
    expect(r).toBe("r1");
    expect(k).toBe("k2");
    expect(client.forget()).toBe(true);
    expect(last().sent.slice(-3)).toEqual([
      { t: "run", id: "r1", pane: 12, command: "cargo fmt --all" },
      { t: "keys", id: "k2", pane: 12, keys: ["ctrl+c"] },
      { t: "forget" },
    ]);
    last().recv({ t: "ack", id: "r1", ok: false, error: "forbidden", message: "this device may only view" });
    last().recv({ t: "done", pane: 12, block: 87, command: "cargo test", exit: 0, duration_ms: 260500 });
    expect(acks).toEqual([{ t: "ack", id: "r1", ok: false, error: "forbidden", message: "this device may only view" }]);
    expect(done).toHaveLength(1);
  });

  it("refuses run and keys while not connected, and messages over 4 KiB", () => {
    const { client } = setup();
    expect(client.run(12, "ls")).toBeNull();
    const c = connected();
    expect(c.client.keys(12, Array(20).fill("up"))).not.toBeNull();
    // 2048 quotes are a valid command but escape to 4096 bytes of JSON: over the 4 KiB limit.
    expect(c.client.run(12, '"'.repeat(2048))).toBeNull();
    expect(c.last().sent.some((m) => m.t === "run")).toBe(false);
  });
});

describe("RiftClient input, uploads, output", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  const sentOf = (t: ReturnType<typeof setup>, type: string) => t.last().sent.filter((m) => m.t === type);

  /** `n` upload chunks for request `id`. */
  const chunks = (n: number) => (id: string) =>
    Array.from({ length: n }, (_, i) => ({ t: "upload" as const, id, pane: 12, size: 3 * n, offset: 3 * i, data: "AAAA" }));

  it("sends an image's chunks one per turn, in order", () => {
    const t = connected();
    expect(t.client.upload(chunks(4))).toBe("u1");
    expect(sentOf(t, "upload")).toHaveLength(1);
    vi.runOnlyPendingTimers();
    expect(sentOf(t, "upload")).toHaveLength(2);
    vi.runOnlyPendingTimers();
    vi.runOnlyPendingTimers();
    expect(sentOf(t, "upload").map((m) => (m.t === "upload" ? m.offset : -1))).toEqual([0, 3, 6, 9]);
  });

  it("stops sending an image the gateway answered part-way (a refusal)", () => {
    const t = connected();
    t.client.upload(chunks(5));
    vi.advanceTimersByTime(0);
    t.last().recv({ t: "ack", id: "u1", ok: false, error: "busy", message: "pane 12 is at its prompt" });
    vi.advanceTimersByTime(1000);
    expect(sentOf(t, "upload")).toHaveLength(2);
  });

  it("keys and text share the gateway's rate: past 20 a second they wait, in order, never dropped", () => {
    const t = connected();
    const input = () => t.last().sent.filter((m) => m.t === "keys" || m.t === "text");
    const ids: (string | null)[] = [];
    for (let i = 0; i < 30; i++) ids.push(i % 2 ? t.client.keys(12, ["up"]) : t.client.text(12, `t${i}`));
    expect(ids.every((id) => id !== null)).toBe(true);
    expect(input()).toHaveLength(INPUT_RATE);
    expect(t.client.inputDelayMs).toBeGreaterThan(0);
    vi.advanceTimersByTime(999);
    expect(input()).toHaveLength(INPUT_RATE); // still inside the second
    vi.advanceTimersByTime(200);
    expect(input()).toHaveLength(30);
    expect(input().map((m) => ("id" in m ? m.id : ""))).toEqual(ids);
    expect(t.client.inputDelayMs).toBe(0); // 10 in this second: room for more
  });

  it("input waiting for the rate is dropped with its connection", () => {
    const t = connected();
    for (let i = 0; i < 25; i++) t.client.keys(12, ["up"]);
    t.last().drop();
    vi.advanceTimersByTime(FAKE_RETRY_MS);
    t.last().connect();
    t.last().recv(welcome);
    expect(t.client.inputDelayMs).toBe(0);
    expect(t.last().sent.filter((m) => m.t === "keys")).toEqual([]);
  });

  it("text goes out with its own id and resolves through ack", () => {
    const t = connected();
    expect(t.client.text(12, ":wq")).toBe("x1");
    expect(t.last().sent.at(-1)).toEqual({ t: "text", id: "x1", pane: 12, text: ":wq" });
    t.client.stop();
    expect(t.client.text(12, "a")).toBeNull();
  });

  it("fit goes out with its own id, a size or a release, unpaced", () => {
    const t = connected();
    expect(t.client.fit(12, { cols: 64, rows: 40 })).toBe("f1");
    expect(t.last().sent.at(-1)).toEqual({ t: "fit", id: "f1", pane: 12, cols: 64, rows: 40 });
    expect(t.client.fit(12, null)).toBe("f2");
    expect(t.last().sent.at(-1)).toEqual({ t: "fit", id: "f2", pane: 12, cols: null, rows: null });
    t.client.stop();
    expect(t.client.fit(12, null)).toBeNull();
  });

  it("output resolves with the answer of the same id", async () => {
    const t = connected();
    const p = t.client.output(12, 86, 0, 500);
    expect(t.last().sent.at(-1)).toEqual({ t: "output", id: "o1", pane: 12, block: 86, from: 0, limit: 500 });
    t.last().recv({ t: "output", id: "o9", pane: 12, block: 86, from: 0, text: "other\n", total: 1 });
    t.last().recv({ t: "output", id: "o1", pane: 12, block: 86, from: 0, text: "a\n", total: 40 });
    expect(await p).toEqual({ ok: true, msg: { t: "output", id: "o1", pane: 12, block: 86, from: 0, text: "a\n", total: 40 } });
  });

  it("output answers must match the request's pane and block and start within its range", async () => {
    const t = connected();
    const wrongBlock = t.client.output(12, 86, 0, 500);
    t.last().recv({ t: "output", id: "o1", pane: 12, block: 87, from: 0, text: "a\n", total: 40 });
    expect(await wrongBlock).toMatchObject({ ok: false, code: "bad_data" });
    const wrongPane = t.client.output(12, 86, 0, 500);
    t.last().recv({ t: "output", id: "o2", pane: 13, block: 86, from: 0, text: "a\n", total: 40 });
    expect(await wrongPane).toMatchObject({ ok: false, code: "bad_data" });
    const pastRange = t.client.output(12, 86, 100, 500);
    t.last().recv({ t: "output", id: "o3", pane: 12, block: 86, from: 601, text: "a\n", total: 700 });
    expect(await pastRange).toMatchObject({ ok: false, code: "bad_data" });
    // later (lines gone) but inside the range is an answer
    const later = t.client.output(12, 86, 100, 500);
    t.last().recv({ t: "output", id: "o4", pane: 12, block: 86, from: 600, text: "", total: 700 });
    expect(await later).toMatchObject({ ok: true, msg: { from: 600 } });
  });

  it("output fails with the gateway's ack error, not passed on as an ack", async () => {
    const t = connected();
    const p = t.client.output(12, 99, 0, 10);
    t.last().recv({ t: "ack", id: "o1", ok: false, error: "no_block", message: "block 99 is not in pane 12" });
    expect(await p).toEqual({ ok: false, code: "no_block", message: "block 99 is not in pane 12" });
    expect(t.acks).toEqual([]);
  });

  it("output times out, fails at once on a dropped connection, and when not connected", async () => {
    const t = connected();
    const p1 = t.client.output(12, 86, 0, 10);
    vi.advanceTimersByTime(OUTPUT_TIMEOUT_MS);
    expect(await p1).toMatchObject({ ok: false, code: "timeout" });
    const p2 = t.client.output(12, 86, 0, 10);
    t.last().drop();
    expect(await p2).toMatchObject({ ok: false, code: "disconnected" });
    expect(await t.client.output(12, 86, 0, 10)).toMatchObject({ ok: false, code: "disconnected" });
  });
});
