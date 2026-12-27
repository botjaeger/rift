import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { homeModel, tabList } from "../src/allTabs";
import { questionKey } from "../src/answer";
import { toBase64Url } from "../src/noise/bytes";
import { ACK_TIMEOUT_MS, ANSWER_SETTLE_MS, ASKED_TTL_MS, DENIED_RETRY_MS, Fleet, describeCode, MAX_ACTIVITY, STREAM_RETRY_MS, QUIET_RECONNECT_MS, canClose, canMove, canOperate, canRestart, hasFeature, ntfyUnsupported, type Notifier } from "../src/fleet";
import { routingId } from "../src/protocol/relay";
import { ASK_QUIET_MS, LONG_COMMAND_MS, askCategory } from "../src/notify";
import { parsePairLink, type PairLink } from "../src/pairing";
import { FRAME_MS, PUBLISH_INTERVAL_MS } from "../src/protocol/batch";
import { ANSWER_WINDOW_MS } from "../src/protocol/speed";
import { MAX_TEXT_BYTES, type Block, type Waiting } from "../src/protocol/types";
import { HostsStore, MemoryStore, loadLastView, loadPaneTitles, restoreTarget, type HostRecord } from "../src/stores";
import { terminalInput, textToActions } from "../src/keyboard";
import { MAX_RETRIES } from "../src/protocol/client";
import { FAKE_RETRY_MS, fakeCores, type FakeSession } from "./helpers/core";
import { gatewayKey, rng } from "./helpers/gateway";

const GW = gatewayKey();
const GW_KEY = toBase64Url(GW.publicKey);
const welcome = (permission: "operate" | "view" = "operate", features: string[] = []) =>
  ({ t: "welcome", v: 2, host: "studio-mac", os: "macos", version: "0.1.0", device: "d1", permission, features }) as const;
const block = (id: number, extra: Partial<Block> = {}): Block => ({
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
  ...extra,
});

const link = (extra: Partial<PairLink> = {}): PairLink => ({
  addresses: ["192.168.1.29:7878", "10.0.0.5:7878"],
  key: GW_KEY,
  secret: "q83vEjRWeJCrze8SNFZ4kA",
  name: "studio-mac",
  permission: "operate",
  relay: null,
  ...extra,
});

const record = (extra: Partial<HostRecord> = {}): HostRecord => ({
  key: GW_KEY,
  name: "studio-mac",
  addresses: ["10.0.0.5:7878"],
  permission: "operate",
  pairedAt: "2026-10-12T10:00:00.000Z",
  ...extra,
});

function setup() {
  return setupWith(new MemoryStore());
}

/** `setup` over `kv` (a later start of the app). */
function setupWith(kv: MemoryStore) {
  let now = 1_000_000;
  const cores = fakeCores(() => now);
  const sockets: FakeSession[] = cores.sessions;
  const notified: Parameters<Notifier["notify"]>[0][] = [];
  const dismissed: { host: string; pane: number; ask: string }[] = [];
  let permissionAsks = 0;
  let grant = true;
  const notifier: Notifier = {
    requestPermission: async () => {
      permissionAsks++;
      return grant;
    },
    notify: async (n) => {
      notified.push(n);
    },
    dismissAsk: async (host, pane, ask) => {
      dismissed.push({ host, pane, ask });
    },
  };
  const fleet = new Fleet({
    kv,
    randomBytes: rng,
    platform: "ios",
    systemDeviceName: "Sam's iPhone",
    notifier,
    now: () => now,
    core: cores.factory,
  });
  const last = () => sockets[sockets.length - 1]!;
  return {
    kv,
    fleet,
    cores: cores.cores,
    sockets,
    last,
    notified,
    dismissed,
    get permissionAsks() {
      return permissionAsks;
    },
    setGrant: (g: boolean) => (grant = g),
    /** Moves the fleet's wall clock (not the timers). */
    advanceNow: (ms: number) => (now += ms),
  };
}

/** One window of Rift process `pid` with panes 12 and 13. */
const topology = (pid = 1, panes = [12, 13]) => ({
  t: "topology",
  windows: [
    {
      pid,
      tabs: [
        {
          index: 0,
          title: "rift",
          active: true,
          panes: panes.map((id) => ({
            id,
            active: id === 12,
            cwd: "/r",
            job: null,
            last_command: null,
            last_exit: null,
          })),
        },
      ],
    },
  ],
});

/** A fleet with one stored, connected host following pane 12. */
async function withHost(permission: "operate" | "view" = "operate") {
  const t = setup();
  await new HostsStore(t.kv).save(record({ permission }));
  await t.fleet.init();
  t.last().connect();
  t.last().recv(welcome(permission));
  t.last().recv(topology());
  t.fleet.openPane(GW_KEY, 12);
  t.last().recv({ t: "snapshot", pane: 12, seq: 41, blocks: [block(1)], has_older: false });
  t.fleet.store.flush();
  return t;
}

describe("Fleet pairing", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it("pairs: sends the secret in the hello, stores the host, then connects without the secret", async () => {
    const t = setup();
    await t.fleet.init();
    const { result } = t.fleet.pair(link());
    t.last().drop(); // first address unreachable
    expect(t.last().url).toBe("ws://10.0.0.5:7878");
    t.last().connect();
    expect(t.last().clientHello).toEqual({
      v: 2,
      name: "Sam's iPhone",
      platform: "ios",
      pair: "q83vEjRWeJCrze8SNFZ4kA",
    });
    t.last().recv(welcome("view"));
    const r = await result;
    expect(r).toMatchObject({
      ok: true,
      host: { key: GW_KEY, name: "studio-mac", permission: "view", addresses: ["10.0.0.5:7878", "192.168.1.29:7878"] },
    });
    await vi.waitFor(() => expect(t.fleet.state.hosts).toHaveLength(1));
    expect(await new HostsStore(t.kv).load()).toHaveLength(1);
    // The pairing socket is closed; the host's own connection starts at the address that worked.
    expect(t.sockets.at(-2)!.closed).toBe(true);
    t.last().connect();
    expect(t.last().url).toBe("ws://10.0.0.5:7878");
    expect(t.last().clientHello).toEqual({ v: 2, name: "Sam's iPhone", platform: "ios" });
  });

  it("asks the OS to allow alerts once a computer is paired (its Needs you alerts are on)", async () => {
    const t = setup();
    await t.fleet.init();
    expect(t.permissionAsks).toBe(0);
    const { result } = t.fleet.pair(link({ addresses: ["10.0.0.5:7878"] }));
    t.last().connect();
    t.last().recv(welcome("operate"));
    expect(await result).toMatchObject({ ok: true });
    expect(t.permissionAsks).toBe(1);
    // a later start with that computer asks again (the notifier returns at once once answered)
    const again = setupWith(t.kv);
    await again.fleet.init();
    expect(again.permissionAsks).toBe(1);
    // its alerts turned off: nothing to ask for at the next start; on again: asked
    await again.fleet.setHostNotifications(GW_KEY, false);
    const off = setupWith(t.kv);
    await off.fleet.init();
    expect(off.permissionAsks).toBe(0);
    await off.fleet.setHostNotifications(GW_KEY, true);
    expect(off.permissionAsks).toBe(1);
  });

  it("asks nothing at start with no computer paired", async () => {
    const t = setup();
    await t.fleet.init();
    expect(t.permissionAsks).toBe(0);
  });

  it("reports a spent or expired secret (auth) and stores nothing", async () => {
    const t = setup();
    await t.fleet.init();
    const { result } = t.fleet.pair(link({ addresses: ["10.0.0.5:7878"] }));
    t.last().connect();
    t.last().recv({ t: "error", code: "auth", message: "pairing secret expired" });
    expect(await result).toMatchObject({
      ok: false,
      failure: "auth",
      message: expect.stringContaining("expired or was already used"),
    });
    expect(await new HostsStore(t.kv).load()).toEqual([]);
    expect(t.fleet.pairedWith(link())).toBe(false);
  });

  it("remembers the secrets it spent, so a re-delivered launch link opens the host", async () => {
    const t = setup();
    await t.fleet.init();
    expect(t.fleet.pairedWith(link())).toBe(false);
    const { result } = t.fleet.pair(link({ addresses: ["10.0.0.5:7878"] }));
    t.last().connect();
    t.last().recv(welcome("operate"));
    expect(await result).toMatchObject({ ok: true });
    expect(t.fleet.pairedWith(link())).toBe(true);
    expect(t.fleet.pairedWith(link({ secret: "AAAAAAAAAAAAAAAAAAAAAA" }))).toBe(false);
  });

  it("knows a spent secret after a JS restart (iOS hands the launch link to every JS start: an update's Restart)", async () => {
    const t = setup();
    await t.fleet.init();
    const { result } = t.fleet.pair(link({ addresses: ["10.0.0.5:7878"] }));
    t.last().connect();
    t.last().recv(welcome("operate"));
    expect(await result).toMatchObject({ ok: true });
    await vi.waitFor(async () => expect(await t.kv.get("rift.pairing.spent")).not.toBeNull());
    t.fleet.shutdown();
    // the same keychain, a new JS start
    const notifier: Notifier = { requestPermission: async () => true, notify: async () => undefined, dismissAsk: async () => undefined };
    const again = new Fleet({ kv: t.kv, randomBytes: rng, platform: "ios", systemDeviceName: "Sam's iPhone", notifier, now: () => 1_000_000, core: fakeCores(() => 1_000_000).factory });
    expect(again.pairedWith(link())).toBe(false);
    await again.init();
    expect(again.pairedWith(link())).toBe(true);
    expect(again.pairedWith(link({ secret: "AAAAAAAAAAAAAAAAAAAAAA" }))).toBe(false);
    again.shutdown();
  });

  it("reports unreachable after trying every address once", async () => {
    const t = setup();
    await t.fleet.init();
    const { result } = t.fleet.pair(link());
    t.last().drop();
    t.last().drop();
    expect(await result).toMatchObject({
      ok: false,
      failure: "unreachable",
      message: expect.stringContaining("Could not reach studio-mac"),
    });
    vi.advanceTimersByTime(60_000);
    expect(t.sockets).toHaveLength(2);
  });

  it("reports a key mismatch and never sends the hello", async () => {
    const t = setup();
    await t.fleet.init();
    const { result } = t.fleet.pair(link({ addresses: ["10.0.0.5:7878"] }));
    t.last().mismatch();
    expect(await result).toMatchObject({
      ok: false,
      failure: "key_mismatch",
      message: expect.stringContaining("Nothing was sent"),
    });
    expect(t.last().handshakeDone).toBe(false);
    expect(t.fleet.state.hosts).toEqual([]);
  });

  it("cancel stops trying", async () => {
    const t = setup();
    await t.fleet.init();
    const { result, cancel } = t.fleet.pair(link());
    cancel();
    expect(await result).toMatchObject({ ok: false });
    expect(t.sockets[0]!.closed).toBe(true);
    expect(t.sockets).toHaveLength(1);
  });
});

describe("Fleet operate", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it("run sends the command; ok clears the draft", async () => {
    const t = await withHost();
    t.fleet.setDraft(GW_KEY, 12, "cargo test");
    const p = t.fleet.run(GW_KEY, 12, "cargo test");
    expect(t.last().sent.at(-1)).toEqual({ t: "run", id: "r1", pane: 12, command: "cargo test" });
    t.last().recv({ t: "ack", id: "r1", ok: true });
    expect(await p).toEqual({ ok: true });
    expect(t.fleet.state.drafts[`${GW_KEY}:12`]).toBe("");
  });

  it("a draft is published at once (the command field is controlled by it)", async () => {
    const t = await withHost();
    for (const text of ["s", "sl", "sle"]) {
      t.fleet.setDraft(GW_KEY, 12, text);
      expect(t.fleet.store.getSnapshot().drafts[`${GW_KEY}:12`]).toBe(text);
    }
  });

  it.each([
    ["busy", "This pane is running a command"],
    ["forbidden", "may only view"],
    ["rate", "Too many"],
    ["no_pane", "has closed"],
  ])("an ack error %s comes back as a message and keeps the draft", async (code, text) => {
    const t = await withHost();
    t.fleet.setDraft(GW_KEY, 12, "ls");
    const p = t.fleet.run(GW_KEY, 12, "ls");
    t.last().recv({ t: "ack", id: "r1", ok: false, error: code, message: code === "busy" ? "pane 12 is running a command" : "gateway text" });
    const r = await p;
    expect(r).toMatchObject({ ok: false, code });
    expect(r.ok ? "" : r.message).toContain(text);
    expect(t.fleet.state.drafts[`${GW_KEY}:12`]).toBe("ls");
  });

  it("a computer that did not answer is told in its own words, whatever was asked", async () => {
    const t = await withHost();
    t.last().recv(welcome("operate", ["text", "open", "close", "move", "prompt_chips", "upload"]));
    const lost = (id: string) => t.last().recv({ t: "ack", id, ok: false, error: "busy", message: "Your Mac is not answering", not_answering: true });
    const asks = [
      () => t.fleet.run(GW_KEY, 12, "ls"),
      () => t.fleet.sendText(GW_KEY, 12, "x"),
      () => t.fleet.openShell(GW_KEY, 12, "tab"),
      () => t.fleet.closeShell(GW_KEY, 12, "pane"),
      () => t.fleet.moveShell(GW_KEY, 12, "tab", 0),
      () => t.fleet.resetElapsed(GW_KEY, 12),
      () => t.fleet.uploadImage(GW_KEY, 12, "iVBORw0KGgo="),
    ];
    for (const ask of asks) {
      const p = ask();
      const sent = t.last().sent.filter((m) => "id" in m).at(-1) as { id: string };
      lost(sent.id);
      expect(await p).toEqual({ ok: false, code: "busy", message: "Your Mac is not answering.", unanswered: true });
    }
    // an older computer sends the sentence without the field: an ordinary busy
    const p = t.fleet.sendText(GW_KEY, 12, "x");
    const id = (t.last().sent.at(-1) as { id: string }).id;
    t.last().recv({ t: "ack", id, ok: false, error: "busy", message: "Your Mac is not answering" });
    expect(await p).toEqual({ ok: false, code: "busy", message: "Your Mac is not answering." });
  });

  it("keys go out and resolve on ack; a view device gets forbidden without sending", async () => {
    const t = await withHost();
    const p = t.fleet.sendKeys(GW_KEY, 12, ["ctrl+c"]);
    expect(t.last().sent.at(-1)).toEqual({ t: "keys", id: "k1", pane: 12, keys: ["ctrl+c"] });
    t.last().recv({ t: "ack", id: "k1", ok: false, error: "forbidden", message: "this device may only view" });
    expect(await p).toMatchObject({ ok: false, code: "forbidden" });
    const v = await withHost("view");
    const before = v.last().sent.length;
    expect(await v.fleet.sendKeys(GW_KEY, 12, ["ctrl+c"])).toMatchObject({ ok: false, code: "forbidden" });
    expect(v.last().sent.length).toBe(before);
  });

  it("open asks for a tab or pane and resolves with the new pane; an older Rift is told to update", async () => {
    const t = await withHost();
    // the welcome of withHost lists no features: nothing goes out
    const before = t.last().sent.length;
    const old = await t.fleet.openShell(GW_KEY, 12, "tab");
    expect(old).toMatchObject({ ok: false, code: "unsupported" });
    expect(old.ok ? "" : old.message).toContain("Update it");
    expect(t.last().sent.length).toBe(before);
    t.last().recv(welcome("operate", ["open"]));
    const p = t.fleet.openShell(GW_KEY, 12, "pane");
    const sent = t.last().sent.at(-1) as { id: string };
    expect(sent).toEqual({ t: "open", id: sent.id, pane: 12, kind: "pane" });
    t.last().recv({ t: "ack", id: sent.id, ok: true, pane: 14 });
    expect(await p).toEqual({ ok: true, pane: 14 });
    // the desktop's own refusal is not "running a command"
    const q = t.fleet.openShell(GW_KEY, 12, "tab");
    const id = (t.last().sent.at(-1) as { id: string }).id;
    t.last().recv({ t: "ack", id, ok: false, error: "busy", message: "cannot split this pane" });
    const r = await q;
    expect(r.ok ? "" : r.message).toBe("studio-mac could not open it. Try again.");
  });

  it("shutdown frees every connection (a Fleet replaced by Fast Refresh leaves no socket behind)", async () => {
    const t = await withHost();
    const socket = t.last();
    expect(socket.closed).toBe(false);
    t.fleet.shutdown();
    expect(socket.closed).toBe(true);
    // nothing reconnects it
    await vi.advanceTimersByTimeAsync(60_000);
    expect(t.last()).toBe(socket);
    // the app's Fleet is shut down before a Fast Refresh replaces it
    const runtime = readFileSync(fileURLToPath(new URL("../src/runtime.ts", import.meta.url)), "utf8");
    expect(runtime).toMatch(/\.hot\?\.dispose\(\(\) => fleet\.shutdown\(\)\)/);
  });

  it("open names the folder only to a Rift with open_cwd; a folder it no longer has leaves the recent ones", async () => {
    const t = await withHost();
    t.fleet.noteFolder(GW_KEY, "/code/gone");
    t.fleet.noteFolder(GW_KEY, "/code/api");
    // `open` without `open_cwd`: the folder stays on the phone (the sheet types a cd instead)
    t.last().recv(welcome("operate", ["open"]));
    const p = t.fleet.openShell(GW_KEY, 12, "tab", "/code/api");
    const plain = t.last().sent.at(-1) as { id: string };
    expect(plain).toEqual({ t: "open", id: plain.id, pane: 12, kind: "tab" });
    t.last().recv({ t: "ack", id: plain.id, ok: true, pane: 14 });
    expect(await p).toEqual({ ok: true, pane: 14 });
    t.last().recv(welcome("operate", ["open", "open_cwd"]));
    const q = t.fleet.openShell(GW_KEY, 12, "pane", "/code/api");
    const named = t.last().sent.at(-1) as { id: string };
    expect(named).toEqual({ t: "open", id: named.id, pane: 12, kind: "pane", cwd: "/code/api" });
    t.last().recv({ t: "ack", id: named.id, ok: true, pane: 15 });
    expect(await q).toEqual({ ok: true, pane: 15 });
    const g = t.fleet.openShell(GW_KEY, 12, "tab", "/code/gone");
    const gone = (t.last().sent.at(-1) as { id: string }).id;
    t.last().recv({ t: "ack", id: gone, ok: false, error: "bad_request", message: "no folder /code/gone" });
    const r = await g;
    expect(r.ok ? "" : r.message).toBe("gone is no longer on studio-mac, so nothing opened.");
    expect(t.fleet.state.recentFolders[GW_KEY]).toEqual(["/code/api"]);
  });

  it("close ends a pane or its tab; offered and sent only by a gateway with `close` that this device may operate", async () => {
    const t = await withHost();
    // no `close` feature: not offered, nothing goes out
    expect(canClose(t.fleet.state.hosts[0])).toBe(false);
    const before = t.last().sent.length;
    const old = await t.fleet.closeShell(GW_KEY, 12, "pane");
    expect(old).toMatchObject({ ok: false, code: "unsupported" });
    expect(old.ok ? "" : old.message).toContain("Update it");
    expect(t.last().sent.length).toBe(before);
    t.last().recv(welcome("operate", ["close"]));
    expect(canClose(t.fleet.state.hosts[0])).toBe(true);
    expect(canClose(undefined)).toBe(false);
    const p = t.fleet.closeShell(GW_KEY, 12, "tab");
    const sent = t.last().sent.at(-1) as { id: string };
    expect(sent).toEqual({ t: "close", id: sent.id, pane: 12, kind: "tab" });
    t.last().recv({ t: "ack", id: sent.id, ok: true });
    expect(await p).toEqual({ ok: true });
    // a view-only device is not offered it even when the gateway serves it
    const v = await withHost("view");
    v.last().recv(welcome("view", ["close"]));
    expect(canClose(v.fleet.state.hosts[0])).toBe(false);
  });

  it("restart brings an ended pane back; offered and sent only by a gateway with `restart` that this device may operate", async () => {
    const t = await withHost();
    expect(canRestart(t.fleet.state.hosts[0])).toBe(false);
    const before = t.last().sent.length;
    expect(await t.fleet.restartShell(GW_KEY, 12)).toMatchObject({ ok: false, code: "unsupported" });
    expect(t.last().sent.length).toBe(before);
    t.last().recv(welcome("operate", ["restart"]));
    expect(canRestart(t.fleet.state.hosts[0])).toBe(true);
    expect(canRestart(undefined)).toBe(false);
    const p = t.fleet.restartShell(GW_KEY, 12);
    const sent = t.last().sent.at(-1) as { id: string };
    expect(sent).toEqual({ t: "restart", id: sent.id, pane: 12 });
    t.last().recv({ t: "ack", id: sent.id, ok: true });
    expect(await p).toEqual({ ok: true });
    // the desktop's refusal is worded for the user
    const q = t.fleet.restartShell(GW_KEY, 12);
    const id = (t.last().sent.at(-1) as { id: string }).id;
    t.last().recv({ t: "ack", id, ok: false, error: "busy", message: "window did not answer" });
    const r = await q;
    expect(r.ok ? "" : r.message).toBe("studio-mac could not restart it. Try again.");
    // a view-only device is not offered it even when the gateway serves it
    const v = await withHost("view");
    v.last().recv(welcome("view", ["restart"]));
    expect(canRestart(v.fleet.state.hosts[0])).toBe(false);
  });

  it("asks the followed pane again when it runs again, whichever side restarted it", async () => {
    const t = await withHost();
    const subs = () => t.last().sent.filter((m) => m.t === "subscribe").length;
    const told = (pane: number | null) => {
      const next = topology();
      for (const p of next.windows[0]!.tabs[0]!.panes) if (p.id === pane) Object.assign(p, { ended: { exit: null, lost: true } });
      t.last().recv(next);
      t.fleet.store.flush();
    };
    const before = subs();
    told(12);
    told(12);
    expect(subs()).toBe(before);
    told(null);
    expect(subs()).toBe(before + 1);
    told(null);
    expect(subs()).toBe(before + 1);
    // another pane's restart is not this one's
    told(13);
    told(null);
    expect(subs()).toBe(before + 1);
  });

  it("move reorders a tab or a pane; offered and sent only by a gateway with `move` that this device may operate", async () => {
    const t = await withHost();
    expect(canMove(t.fleet.state.hosts[0])).toBe(false);
    const before = t.last().sent.length;
    const old = await t.fleet.moveShell(GW_KEY, 12, "tab", 0);
    expect(old).toMatchObject({ ok: false, code: "unsupported" });
    expect(t.last().sent.length).toBe(before);
    t.last().recv(welcome("operate", ["move"]));
    expect(canMove(t.fleet.state.hosts[0])).toBe(true);
    expect(canMove(undefined)).toBe(false);
    const p = t.fleet.moveShell(GW_KEY, 12, "pane", 1);
    const sent = t.last().sent.at(-1) as { id: string };
    expect(sent).toEqual({ t: "move", id: sent.id, pane: 12, kind: "pane", to: 1 });
    t.last().recv({ t: "ack", id: sent.id, ok: true });
    expect(await p).toEqual({ ok: true });
    // the desktop's refusal is worded for the user
    const q = t.fleet.moveShell(GW_KEY, 12, "tab", 3);
    const id = (t.last().sent.at(-1) as { id: string }).id;
    t.last().recv({ t: "ack", id, ok: false, error: "busy", message: "a pinned or grouped tab stays in its own zone" });
    const r = await q;
    expect(r.ok ? "" : r.message).toBe("studio-mac could not move it. Try again.");
    // a view-only device is not offered it even when the gateway serves it
    const v = await withHost("view");
    v.last().recv(welcome("view", ["move"]));
    expect(canMove(v.fleet.state.hosts[0])).toBe(false);
  });

  it("a view device scrolls (the gateway decides what reaches a program) but never uploads", async () => {
    const v = await withHost("view");
    v.last().recv(welcome("view", ["scroll", "upload"]));
    const p = v.fleet.sendScroll(GW_KEY, 12, 4);
    const sent = v.last().sent.at(-1) as { id: string };
    expect(sent).toEqual({ t: "scroll", id: sent.id, pane: 12, lines: 4 });
    // a mouse-tracking program on the computer: the wheel would be input
    v.last().recv({ t: "ack", id: sent.id, ok: false, error: "forbidden", message: "this device may only view" });
    expect(await p).toMatchObject({ ok: false, code: "forbidden", message: "View only: scrolling this program sends it input." });
    const before = v.last().sent.length;
    expect(await v.fleet.uploadImage(GW_KEY, 12, "iVBORw0KGgo=")).toMatchObject({ ok: false, code: "forbidden" });
    expect(v.last().sent.length).toBe(before);
  });

  it("a closed pane's no_pane error is not shown as a notice; other errors are", async () => {
    const t = await withHost();
    t.last().recv({ t: "error", code: "no_pane", message: "no pane 999999" });
    expect(t.fleet.state.hosts[0]!.notice).toBeNull();
    t.last().recv({ t: "error", code: "bad_request", message: "pane 12 is not the subscribed pane" });
    expect(t.fleet.state.hosts[0]!.notice).toBe("pane 12 is not the subscribed pane");
  });

  it("forbidden for remote access turned off says so, not view only", async () => {
    const t = await withHost();
    const p = t.fleet.run(GW_KEY, 12, "ls");
    t.last().recv({ t: "ack", id: "r1", ok: false, error: "forbidden", message: "remote access is off on the desktop" });
    const r = await p;
    expect(r.ok ? "" : r.message).toBe("Remote access is off on studio-mac.");
  });

  it("an unanswered request times out; a dropped connection fails it at once", async () => {
    const t = await withHost();
    const p1 = t.fleet.run(GW_KEY, 12, "ls");
    vi.advanceTimersByTime(ACK_TIMEOUT_MS);
    expect(await p1).toMatchObject({ ok: false, code: "timeout" });
    const p2 = t.fleet.run(GW_KEY, 12, "ls");
    t.last().drop();
    expect(await p2).toMatchObject({ ok: false, code: "disconnected" });
    expect(await t.fleet.run(GW_KEY, 12, "ls")).toMatchObject({ ok: false, code: "disconnected" });
  });

  it("an ack for an id this host never issued is ignored", async () => {
    const t = await withHost();
    const p = t.fleet.run(GW_KEY, 12, "ls");
    // A forged ack for an id this host never issued is ignored.
    t.last().recv({ t: "ack", id: "r99", ok: true });
    vi.advanceTimersByTime(ACK_TIMEOUT_MS);
    expect(await p).toMatchObject({ ok: false, code: "timeout" });
  });

  it("resumes the pane after a reconnect", async () => {
    const t = await withHost();
    t.last().recv({ t: "update", pane: 12, seq: 42, blocks: [block(2)], removed: [] });
    t.last().drop();
    vi.advanceTimersByTime(1_000);
    t.last().connect();
    t.last().recv(welcome());
    expect(t.last().sent[0]).toEqual({ t: "subscribe", pane: 12, after: 42 });
    t.fleet.store.flush();
    expect(t.fleet.state.pane?.state?.blocks.map((b) => b.id)).toEqual([1, 2]);
  });

  it("publishes at most 10 times a second under an update flood", async () => {
    const t = await withHost();
    let publishes = 0;
    t.fleet.store.subscribe(() => publishes++);
    for (let ms = 0; ms < 1000; ms++) {
      t.last().recv({
        t: "update",
        pane: 12,
        seq: 42 + ms,
        blocks: [block(2, { output: `line ${ms}\n` })],
        removed: [],
      });
      vi.advanceTimersByTime(1);
    }
    vi.advanceTimersByTime(PUBLISH_INTERVAL_MS);
    expect(publishes).toBeGreaterThan(0);
    expect(publishes).toBeLessThanOrEqual(11);
    expect(t.fleet.state.pane?.state?.seq).toBe(1041);
  });

  it("publishes within a frame while the program answers this device's typing", async () => {
    const t = await withHost();
    let publishes = 0;
    t.fleet.store.subscribe(() => publishes++);
    const upd = (seq: number) => ({ t: "update" as const, pane: 12, seq, blocks: [block(2, { output: `line ${seq}\n` })], removed: [] });
    // nothing typed: an update waits for the store's interval
    t.last().recv(upd(42));
    vi.advanceTimersByTime(FRAME_MS);
    const idle = publishes;
    vi.advanceTimersByTime(PUBLISH_INTERVAL_MS);
    expect(publishes).toBeGreaterThan(idle);
    // typed: the answer shows within a frame
    void t.fleet.sendText(GW_KEY, 12, "y");
    const before = publishes;
    t.last().recv(upd(43));
    vi.advanceTimersByTime(FRAME_MS);
    expect(publishes).toBeGreaterThan(before);
    expect(t.fleet.state.pane?.state?.seq).toBe(43);
    // the window over: the store's pace again (a second update within it waits)
    vi.advanceTimersByTime(ANSWER_WINDOW_MS);
    t.last().recv(upd(44));
    vi.advanceTimersByTime(FRAME_MS);
    const later = publishes;
    t.last().recv(upd(45));
    vi.advanceTimersByTime(FRAME_MS);
    expect(publishes).toBe(later);
    vi.advanceTimersByTime(PUBLISH_INTERVAL_MS);
    expect(publishes).toBeGreaterThan(later);
  });

  it("unpair sends forget, closes, and deletes the host", async () => {
    const t = await withHost();
    await t.fleet.unpair(GW_KEY);
    expect(t.sockets[0]!.sent.at(-1)).toEqual({ t: "forget" });
    expect(t.sockets[0]!.closed).toBe(true);
    expect(t.fleet.state.hosts).toEqual([]);
    expect(t.fleet.state.pane).toBeNull();
    expect(await new HostsStore(t.kv).load()).toEqual([]);
  });
});

describe("Fleet done → activity and notifications", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  const done = (extra: Record<string, unknown> = {}) => ({
    t: "done",
    pane: 12,
    block: 87,
    command: "cargo test",
    exit: 0,
    duration_ms: LONG_COMMAND_MS,
    ...extra,
  });

  it("records every done, newest first, at most 100", async () => {
    const t = await withHost();
    for (let i = 0; i < MAX_ACTIVITY + 5; i++) t.last().recv(done({ block: i }));
    t.fleet.store.flush();
    expect(t.fleet.state.activity).toHaveLength(MAX_ACTIVITY);
    expect(t.fleet.state.activity[0]).toMatchObject({ block: MAX_ACTIVITY + 4, hostName: "studio-mac", pane: 12, tab: "rift" });
  });

  // the exact alerts: a finished command is neither urgent (Time Sensitive) nor delayed
  it("notifies only when enabled, long, and not watched; the command only with the setting", async () => {
    const t = await withHost();
    t.last().recv(done());
    await Promise.resolve();
    expect(t.notified).toHaveLength(0); // notifications are off by default

    // asked at start (the paired computer's Needs you alerts), then on turning these on
    expect(t.permissionAsks).toBe(1);
    await t.fleet.updateSettings({ notifyPolicy: "all" });
    expect(t.permissionAsks).toBe(2);
    t.fleet.setViewing({ host: GW_KEY, pane: 12 });
    t.last().recv(done());
    await Promise.resolve();
    expect(t.notified).toHaveLength(0); // watching it

    t.fleet.setAppActive(false);
    t.last().recv(done({ exit: 2 }));
    await Promise.resolve();
    expect(t.notified).toEqual([
      { title: "Command Failed", subtitle: "rift · studio-mac", body: "Exit code 2 after 30s", data: { host: GW_KEY, pane: 12 } },
    ]);

    await t.fleet.updateSettings({ showCommandInNotification: true });
    t.fleet.setAppActive(true);
    t.fleet.setViewing(null);
    t.last().recv(done());
    t.last().recv(done({ duration_ms: 5_000 })); // short: not notified
    await Promise.resolve();
    expect(t.notified.slice(1)).toEqual([
      { title: "✓ 0 · cargo test", subtitle: "Finished in 30s · studio-mac · rift", body: "", data: { host: GW_KEY, pane: 12 } },
    ]);
  });

  it("'notify me' notifies a short command once, even with notifications off", async () => {
    const t = await withHost();
    const p = t.fleet.run(GW_KEY, 12, "make", { notify: true });
    t.last().recv({ t: "ack", id: "r1", ok: true });
    await p;
    t.last().recv(done({ command: "make", duration_ms: 1_000 }));
    t.last().recv(done({ command: "make", duration_ms: 1_000 }));
    await Promise.resolve();
    expect(t.notified).toHaveLength(1);
  });

  it("a push token goes to every computer, which then alerts instead of the app", async () => {
    const TOKEN = "ExponentPushToken[abc-123]";
    const t = await withHost();
    const pushes = () => t.last().sent.filter((m) => (m as { t: string }).t === "push");
    expect(pushes()).toEqual([{ t: "push", token: null, long_ms: null, show_command: false, failures_only: false }]);

    t.fleet.setPushToken(TOKEN);
    expect(t.fleet.state.push).toEqual({ state: "on" });
    expect(pushes().at(-1)).toEqual({ t: "push", token: TOKEN, long_ms: null, show_command: false, failures_only: false });
    await t.fleet.updateSettings({ notifyPolicy: "all", showCommandInNotification: true });
    expect(pushes().at(-1)).toEqual({ t: "push", token: TOKEN, long_ms: LONG_COMMAND_MS, show_command: true, failures_only: false });

    // the computer alerts: the app posts nothing, but the activity still lists it
    t.fleet.setAppActive(false);
    t.last().recv(done());
    await Promise.resolve();
    expect(t.notified).toHaveLength(0);
    t.fleet.store.flush();
    expect(t.fleet.state.activity).toHaveLength(1);
    // "notify me" asks the computer too
    const p = t.fleet.run(GW_KEY, 12, "make", { notify: true });
    expect(t.last().sent.at(-1)).toEqual({ t: "notify", pane: 12 });
    t.last().recv({ t: "ack", id: "r1", ok: true });
    await p;

    // a reconnect sends the token again
    const before = t.sockets.length;
    t.last().drop();
    vi.advanceTimersByTime(1_000);
    expect(t.sockets.length).toBe(before + 1);
    t.last().connect();
    t.last().recv(welcome());
    expect(pushes().at(-1)).toEqual({ t: "push", token: TOKEN, long_ms: LONG_COMMAND_MS, show_command: true, failures_only: false });

    // no token any more: the computers stop, the app notifies again
    t.fleet.setPushToken(null, "no push here");
    expect(t.fleet.state.push).toEqual({ state: "unavailable", reason: "no push here" });
    expect(pushes().at(-1)).toEqual({ t: "push", token: null, long_ms: LONG_COMMAND_MS, show_command: true, failures_only: false });
    t.last().recv(done());
    await Promise.resolve();
    expect(t.notified).toHaveLength(1);
  });

  it("an AI limit: the app shows it while no push does; the push says so only to a computer with the feature", async () => {
    const TOKEN = "ExponentPushToken[abc-123]";
    const alert = { t: "ai_limit_alert", title: "Claude: 90% of the 5-hour limit", text: "user@example.com · resets at 11:20" };
    const t = await withHost();
    const pushed = () => t.last().sent.filter((m) => (m as { t: string }).t === "push").at(-1);
    const tell = async () => {
      const before = t.notified.length;
      t.last().recv(alert);
      await Promise.resolve();
      return t.notified.slice(before);
    };
    t.fleet.setPushToken(TOKEN);
    expect(pushed()).not.toHaveProperty("ai_limits"); // an older computer
    expect(await tell()).toEqual([{ title: alert.title, body: "Resets at 11:20", data: { host: GW_KEY, limits: true } }]);
    // the account only with "Show the command"
    await t.fleet.updateSettings({ showCommandInNotification: true });
    expect(await tell()).toMatchObject([{ body: alert.text }]);
    await t.fleet.updateSettings({ showCommandInNotification: false });

    t.last().drop();
    vi.advanceTimersByTime(1_000);
    t.last().connect();
    t.last().recv(welcome("operate", ["ai-limits"]));
    expect(pushed()).toMatchObject({ token: TOKEN, ai_limits: true, long_ms: null });
    expect(await tell()).toEqual([]); // the computer's push shows it

    // no token: the app itself again, even with commands' notifications off
    t.fleet.setPushToken(null);
    expect(await tell()).toHaveLength(1);

    // off here: nothing, and the computer hears of it
    t.fleet.setPushToken(TOKEN);
    await t.fleet.updateSettings({ notifyAiLimit: false });
    expect(pushed()).not.toHaveProperty("ai_limits");
    expect(await tell()).toEqual([]);

    // on again asks the system, and stays off when it refuses
    t.setGrant(false);
    await t.fleet.updateSettings({ notifyAiLimit: true });
    expect(t.fleet.state.settings.notifyAiLimit).toBe(false);
    t.setGrant(true);
    await t.fleet.updateSettings({ notifyAiLimit: true });
    expect(pushed()).toMatchObject({ ai_limits: true });

    // the computer's own Notifications switch off
    await t.fleet.setHostNotifications(GW_KEY, false);
    expect(pushed()).not.toHaveProperty("ai_limits");
    expect(await tell()).toEqual([]);
  });

  it("the AI accounts: the answer, and null when the computer refuses", async () => {
    const t = await withHost();
    const ask = () => {
      const p = t.fleet.aiLimits(GW_KEY);
      return { p, id: (t.last().sent.at(-1) as { t: string; id: string }).id };
    };
    const one = ask();
    expect(t.last().sent.at(-1)).toEqual({ t: "ai_limits", id: one.id });
    t.last().recv({ t: "ai_limits", id: one.id, accounts: [] });
    expect(await one.p).toEqual([]);
    const two = ask();
    t.last().recv({ t: "ack", id: two.id, ok: false, error: "busy", message: "Rift did not answer" });
    expect(await two.p).toBeNull();
    expect(await t.fleet.aiLimits("nobody")).toBeNull();
  });

  it("ignores a push token the gateway would refuse", async () => {
    const t = await withHost();
    t.fleet.setPushToken("fcm:not-an-expo-token");
    expect(t.fleet.state.push).toEqual({ state: "off" });
    expect(
      t
        .last()
        .sent.filter((m) => (m as { t: string }).t === "push")
        .at(-1),
    ).toMatchObject({ token: null });
  });

  it("an alert about the pane on screen is not shown again", async () => {
    const t = await withHost();
    t.fleet.setViewing({ host: GW_KEY, pane: 12 });
    expect(t.fleet.isViewing(GW_KEY, 12)).toBe(true);
    expect(t.fleet.isViewing(GW_KEY, 13)).toBe(false);
    t.fleet.setAppActive(false);
    expect(t.fleet.isViewing(GW_KEY, 12)).toBe(false);
  });

  it("enabling notifications stays off when the OS refuses", async () => {
    const t = await withHost();
    t.setGrant(false);
    await t.fleet.updateSettings({ notifyPolicy: "all" });
    expect(t.fleet.state.settings.notifyPolicy).toBe("off");
  });
});

describe("Fleet init", () => {
  it("reports an unreadable keychain instead of making a new identity", async () => {
    const t = setup();
    t.kv.get = async () => {
      throw new Error("keychain locked");
    };
    await t.fleet.init();
    expect(t.fleet.state).toMatchObject({ ready: true, loadError: "keychain locked" });
    expect(t.sockets).toHaveLength(0);
  });

  it("the fixture pairing link parses into a pairable link", () => {
    expect(
      parsePairLink(`rift-remote://pair?a=10.0.0.5:7878&k=${GW_KEY}&s=q83vEjRWeJCrze8SNFZ4kA&n=studio-mac&p=operate`),
    ).toEqual(link({ addresses: ["10.0.0.5:7878"] }));
  });
});

describe("Fleet relay (Phase 2)", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  const relayUrl = () => `wss://relay.example.com/connect?id=${routingId(GW.publicKey)}`;

  it("pairs through the relay when the addresses do not answer, and keeps the relay as last good path", async () => {
    const t = setup();
    await t.fleet.init();
    const { result } = t.fleet.pair(link({ relay: "wss://relay.example.com" }));
    t.last().drop();
    t.last().drop();
    expect(t.last().url).toBe(relayUrl());
    t.last().connect();
    expect(t.last().clientHello?.pair).toBe("q83vEjRWeJCrze8SNFZ4kA");
    t.last().recv(welcome());
    const r = await result;
    expect(r).toMatchObject({ ok: true, host: { relay: "wss://relay.example.com", via: "relay" } });
    await vi.waitFor(() => expect(t.fleet.state.hosts).toHaveLength(1));
    expect((await new HostsStore(t.kv).load())[0]).toMatchObject({ relay: "wss://relay.example.com", via: "relay" });
    // The host's own connection starts at the relay, without the secret.
    expect(t.last().url).toBe(relayUrl());
    t.last().connect();
    expect(t.last().clientHello?.pair).toBeUndefined();
  });

  it("an unreachable relay pairing says so", async () => {
    const t = setup();
    await t.fleet.init();
    const { result } = t.fleet.pair(link({ addresses: ["10.0.0.5:7878"], relay: "wss://relay.example.com" }));
    t.last().drop();
    t.last().drop();
    expect(await result).toMatchObject({
      ok: false,
      failure: "unreachable",
      message: expect.stringContaining("through its relay"),
    });
  });

  it("records the path that worked: back on LAN, via becomes lan", async () => {
    const t = setup();
    await new HostsStore(t.kv).save(record({ relay: "wss://relay.example.com", via: "relay" }));
    await t.fleet.init();
    expect(t.last().url).toBe(relayUrl());
    t.fleet.resumeConnections({ lanFirst: true, force: true });
    expect(t.last().url).toBe("ws://10.0.0.5:7878");
    t.last().connect();
    t.last().recv(welcome());
    await vi.waitFor(async () => expect((await new HostsStore(t.kv).load())[0]?.via).toBe("lan"));
    t.fleet.store.flush();
    expect(t.fleet.state.hosts[0]!.conn.path).toEqual({ kind: "lan", address: "10.0.0.5:7878" });
  });
});

describe("Fleet connectivity hooks", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it("offline closes every socket, shows Offline and never retries; resume reconnects LAN first", async () => {
    const t = await withHost();
    t.fleet.suspendConnections("offline");
    t.fleet.store.flush();
    expect(t.sockets[0]!.closed).toBe(true);
    expect(t.fleet.state.hosts[0]!.conn.status).toBe("offline");
    vi.advanceTimersByTime(10 * 60_000);
    expect(t.sockets).toHaveLength(1);
    t.fleet.resumeConnections({ lanFirst: true, force: true });
    expect(t.sockets).toHaveLength(2);
    t.last().connect();
    t.last().recv(welcome());
    expect(t.last().sent[0]).toEqual({ t: "subscribe", pane: 12, after: 41 });
  });

  it("hosts loaded while offline wait for the network", async () => {
    const t = setup();
    await new HostsStore(t.kv).save(record());
    t.fleet.suspendConnections("offline");
    await t.fleet.init();
    t.fleet.store.flush();
    expect(t.sockets).toHaveLength(0);
    expect(t.fleet.state.hosts[0]!.conn.status).toBe("offline");
    t.fleet.resumeConnections({ lanFirst: false, force: false });
    expect(t.sockets).toHaveLength(1);
  });

  it("resume without force keeps open connections and retries waiting ones now", async () => {
    const t = await withHost();
    t.fleet.resumeConnections({ lanFirst: false, force: false });
    expect(t.sockets).toHaveLength(1);
    t.last().drop(); // now waiting out the backoff
    t.fleet.resumeConnections({ lanFirst: false, force: false });
    expect(t.sockets).toHaveLength(2);
  });

  it("back in the app, an open connection is checked, one being made is left alone, a new network restarts it", async () => {
    const t = await withHost();
    t.fleet.resumeConnections({ lanFirst: false, force: false });
    expect(t.cores[0]!.checks).toBe(1);
    expect(t.sockets).toHaveLength(1);
    t.last().drop();
    t.fleet.resumeConnections({ lanFirst: false, force: false }); // was waiting: tries now
    t.fleet.resumeConnections({ lanFirst: false, force: false }); // connecting: that try goes on
    expect(t.cores[0]!.checks).toBe(1);
    expect(t.sockets).toHaveLength(2);
    t.last().connect();
    t.last().recv(welcome());
    t.fleet.resumeConnections({ lanFirst: true, force: true });
    expect(t.cores[0]!.checks).toBe(1);
    expect(t.sockets).toHaveLength(3);
  });

  it("back from the background: the reconnect is quiet for its first seconds on screen, then said; open ends it", async () => {
    const t = await withHost();
    t.last().recv({ t: "topology", windows: [{ id: "w", pid: 1, tabs: [{ index: 0, title: "api", active: true, focus: 12, panes: [{ id: 12, title: "api", cwd: null, branch: null, running: null, job: null, last_command: null, last_exit: null }] }] }] } as never);
    const quiet = () => !!t.fleet.host(GW_KEY)!.quiet;
    // Home and the Tabs sheet keep the tabs meanwhile; after it Home alone does, without states
    const listed = () => {
      const host = t.fleet.host(GW_KEY)!;
      const ctx = { now: 0, multi: false, waitingSince: () => null, asked: [] } as never;
      return [homeModel(host, ctx, { filter: "all", query: "" }).rows.length, tabList(host, ctx, { query: "", current: null }).total];
    };
    expect(quiet()).toBe(false);
    t.fleet.setVisible(false);
    t.fleet.suspendConnections("closed");
    // however long it was away, the time counts from the return
    vi.advanceTimersByTime(10 * 60_000);
    expect(quiet()).toBe(true);
    t.fleet.setVisible(true);
    t.fleet.resumeConnections({ lanFirst: false, force: false });
    expect(t.fleet.host(GW_KEY)!.conn.status).toBe("connecting");
    vi.advanceTimersByTime(QUIET_RECONNECT_MS - 1);
    expect(quiet()).toBe(true);
    expect(listed()).toEqual([1, 1]);
    vi.advanceTimersByTime(1);
    expect(quiet()).toBe(false);
    expect(listed()).toEqual([1, 0]);
    // still away: leaving and coming back does not hide it again
    t.fleet.setVisible(false);
    t.fleet.setVisible(true);
    expect(quiet()).toBe(false);
    t.last().connect();
    t.last().recv(welcome());
    t.last().drop();
    expect(quiet()).toBe(true);
    vi.advanceTimersByTime(t.fleet.host(GW_KEY)!.conn.retryInMs!);
    t.last().connect();
    t.last().recv(welcome());
    expect(t.fleet.host(GW_KEY)!.conn.status).toBe("open");
    expect(quiet()).toBe(false);
  });

  it("no network, or Rift quit on the computer, is said at once", async () => {
    const t = await withHost();
    t.fleet.suspendConnections("offline");
    expect(t.fleet.host(GW_KEY)!.quiet).toBeFalsy();
    const q = await withHost();
    q.last().recv({ t: "closing", reason: "quit" });
    q.last().drop();
    expect(q.fleet.host(GW_KEY)!.quiet).toBeFalsy();
  });

  it("a host that gave up tries again when the phone is back online or the app opens; Cancel stops the retrying", async () => {
    const t = await withHost();
    for (let i = 0; i < MAX_RETRIES; i++) {
      t.last().drop();
      vi.advanceTimersByTime(t.fleet.host(GW_KEY)!.conn.retryInMs!);
    }
    t.last().drop();
    expect(t.fleet.host(GW_KEY)!.conn).toMatchObject({ status: "failed", failure: "gave_up" });
    const used = t.sockets.length;
    vi.advanceTimersByTime(120_000);
    expect(t.sockets).toHaveLength(used);
    // a foreground resume (no force) starts it again; so does a network change
    t.fleet.resumeConnections({ lanFirst: false, force: false });
    expect(t.sockets).toHaveLength(used + 1);
    t.last().drop();
    expect(t.fleet.host(GW_KEY)!.conn.status).toBe("closed");
    // Cancel on the pane: no further attempt until Try again
    t.fleet.cancelRetry(GW_KEY);
    expect(t.fleet.host(GW_KEY)!.conn).toMatchObject({ status: "failed", failure: "gave_up" });
    vi.advanceTimersByTime(120_000);
    expect(t.sockets).toHaveLength(used + 1);
    t.fleet.retry(GW_KEY);
    expect(t.sockets).toHaveLength(used + 2);
  });

  it("a host where Rift quit waits, then tries again on resume and on Try again", async () => {
    const t = await withHost();
    t.last().recv({ t: "closing", reason: "quit" });
    t.last().drop();
    expect(t.fleet.host(GW_KEY)!.conn).toMatchObject({ status: "failed", failure: "host_quit" });
    vi.advanceTimersByTime(120_000);
    expect(t.sockets).toHaveLength(1);
    // a foreground resume (no force) starts it again
    t.fleet.resumeConnections({ lanFirst: false, force: false });
    expect(t.sockets).toHaveLength(2);
    t.last().connect();
    t.last().recv(welcome());
    t.last().recv({ t: "closing", reason: "quit" });
    t.last().drop();
    expect(t.fleet.host(GW_KEY)!.conn).toMatchObject({ status: "failed", failure: "host_quit" });
    // and so does Try again
    t.fleet.retry(GW_KEY);
    expect(t.sockets).toHaveLength(3);
  });

  it("an update's wait keeps retrying past MAX_RETRIES; Cancel stops it", async () => {
    const t = await withHost();
    t.last().recv({ t: "closing", reason: "update", back_in_s: 60 });
    t.last().drop();
    for (let i = 0; i < MAX_RETRIES + 3; i++) {
      expect(t.fleet.host(GW_KEY)!.conn).toMatchObject({ status: "closed", attempt: 0, closing: { reason: "update" } });
      vi.advanceTimersByTime(t.fleet.host(GW_KEY)!.conn.retryInMs!);
      t.last().drop();
    }
    expect(t.sockets).toHaveLength(MAX_RETRIES + 4);
    t.fleet.cancelRetry(GW_KEY);
    expect(t.fleet.host(GW_KEY)!.conn).toMatchObject({ status: "failed", failure: "gave_up" });
    vi.advanceTimersByTime(120_000);
    expect(t.sockets).toHaveLength(MAX_RETRIES + 4);
  });

  it("hasPendingNotify follows 'Notify me' and tells the listener", async () => {
    const t = await withHost();
    let calls = 0;
    t.fleet.onPendingNotifyChange(() => calls++);
    const p = t.fleet.run(GW_KEY, 12, "make", { notify: true });
    expect(t.fleet.hasPendingNotify).toBe(true);
    t.last().recv({ t: "ack", id: "r1", ok: true });
    await p;
    t.last().recv({ t: "done", pane: 12, block: 9, command: "make", exit: 0, duration_ms: 1 });
    expect(t.fleet.hasPendingNotify).toBe(false);
    expect(calls).toBe(2);
  });
});

describe("Fleet permission changes", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it("the next welcome's permission updates the host and the UI without re-pairing", async () => {
    const t = await withHost("operate");
    expect(canOperate(t.fleet.state.hosts[0]!)).toBe(true);
    // The desktop changes the permission and closes the connection.
    t.last().drop();
    vi.advanceTimersByTime(1_000);
    t.last().connect();
    expect(t.last().clientHello?.pair).toBeUndefined();
    t.last().recv(welcome("view"));
    await vi.waitFor(async () => expect((await new HostsStore(t.kv).load())[0]?.permission).toBe("view"));
    t.fleet.store.flush();
    const host = t.fleet.state.hosts[0]!;
    expect(host.record.permission).toBe("view");
    expect(canOperate(host)).toBe(false);

    // And back.
    t.last().drop();
    vi.advanceTimersByTime(1_000);
    t.last().connect();
    t.last().recv(welcome("operate"));
    await vi.waitFor(async () => expect((await new HostsStore(t.kv).load())[0]?.permission).toBe("operate"));
    t.fleet.store.flush();
    expect(canOperate(t.fleet.state.hosts[0]!)).toBe(true);
    expect(t.sockets.every((s) => s.clientHello?.pair === undefined)).toBe(true);
  });

  it("canOperate prefers the live welcome over the stored record", () => {
    const base = { conn: t0, gateway: null, windows: [], topology: false, notice: null, lastSeen: null };
    expect(canOperate({ ...base, record: record({ permission: "operate" }), welcome: null })).toBe(true);
    expect(canOperate({ ...base, record: record({ permission: "operate" }), welcome: welcome("view") })).toBe(false);
    expect(canOperate({ ...base, record: record({ permission: "view" }), welcome: welcome("operate") })).toBe(true);
  });
});

/** Lets every pending promise chain of the in-memory store run to its end. */
async function settle() {
  for (let i = 0; i < 100; i++) await Promise.resolve();
}

/** Drops the host's socket and reconnects it with a welcome. */
function reconnect(t: ReturnType<typeof setup>, w: ReturnType<typeof welcome> | Record<string, unknown> = welcome()) {
  t.last().drop();
  vi.advanceTimersByTime(1_000);
  t.last().connect();
  t.last().recv(w);
}

describe("Fleet audit fixes", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  const relayUrl = () => `wss://relay.example.com/connect?id=${routingId(GW.publicKey)}`;

  it("pairing goes on to the relay when a LAN address answers with another key", async () => {
    const t = setup();
    await t.fleet.init();
    const { result } = t.fleet.pair(link({ addresses: ["10.0.0.5:7878"], relay: "wss://relay.example.com" }));
    t.last().mismatch();
    expect(t.sockets[0]!.handshakeDone).toBe(false);
    expect(t.last().url).toBe(relayUrl());
    t.last().connect();
    t.last().recv(welcome());
    expect(await result).toMatchObject({ ok: true, host: { via: "relay" } });
  });

  it("an old pairing of a computer paired again stops trying, is remembered, and is not tried at the next launch", async () => {
    // the same computer paired twice: the old pairing's key is gone, the computer answers with the new one
    const OLD = toBase64Url(gatewayKey().publicKey);
    const t = setup();
    const store = new HostsStore(t.kv);
    // the new pairing names the computer's address now; the old one an address it also answers at
    await store.save(record({ addresses: ["10.0.0.9:7878"], pairedAt: "2026-11-18T10:00:00.000Z" }));
    await store.save(record({ key: OLD, pairedAt: "2026-10-01T10:00:00.000Z", relay: "wss://relay.example.com" }));
    await t.fleet.init();
    expect(t.sockets.map((s) => s.url)).toEqual(["ws://10.0.0.9:7878", "ws://10.0.0.5:7878"]);
    t.sockets[0]!.connect();
    t.sockets[0]!.recv(welcome());
    // the new pairing's key answers at the old one's address, proven
    t.sockets[1]!.mismatch(GW_KEY);
    expect(t.sockets[1]!.handshakeDone).toBe(false);
    // the relay does not know the old key: the round ends without a welcome
    expect(t.last().url).toContain("wss://relay.example.com");
    t.last().drop();
    await settle();
    const oldTries = () => t.sockets.filter((s) => !s.url.includes("10.0.0.9")).length;
    expect(oldTries()).toBe(2);
    vi.advanceTimersByTime(10 * 60_000);
    t.fleet.resumeConnections({ lanFirst: false, force: false });
    t.fleet.probeStopped();
    // no try after that (each would be a failed handshake against this phone's address)
    expect(oldTries()).toBe(2);
    expect(t.fleet.host(OLD)!.record.replacedBy).toBe(GW_KEY);
    expect((await store.load()).find((r) => r.key === OLD)!.replacedBy).toBe(GW_KEY);

    // the next launch tries the new pairing only
    const cores = fakeCores();
    const again = new Fleet({
      kv: t.kv,
      randomBytes: rng,
      platform: "ios",
      systemDeviceName: "x",
      notifier: { requestPermission: async () => true, notify: async () => undefined },
      core: cores.factory,
    });
    await again.init();
    expect(cores.sessions.map((s) => s.url)).toEqual(["ws://10.0.0.9:7878"]);
    expect(again.state.hosts.map((h) => h.record.key)).toEqual([GW_KEY, OLD]);
  });

  it("another paired computer of another name at the address is not an old pairing", async () => {
    const OTHER = toBase64Url(gatewayKey().publicKey);
    const t = setup();
    const store = new HostsStore(t.kv);
    await store.save(record({ pairedAt: "2026-11-18T10:00:00.000Z" }));
    await store.save(record({ key: OTHER, name: "build-box", pairedAt: "2026-10-01T10:00:00.000Z" }));
    await t.fleet.init();
    // build-box's address answers with studio-mac's key: not the same name, not its old pairing
    t.sockets[1]!.mismatch(GW_KEY);
    await settle();
    expect(t.fleet.host(OTHER)!.conn).toMatchObject({ status: "failed", failure: "key_mismatch" });
    expect(t.fleet.host(OTHER)!.record.replacedBy).toBeUndefined();
  });

  it("a network change tries a key-mismatch host again; a foreground resume does not", async () => {
    const t = setup();
    await new HostsStore(t.kv).save(record());
    await t.fleet.init();
    t.last().mismatch();
    expect(t.fleet.host(GW_KEY)!.conn).toMatchObject({ status: "failed", failure: "key_mismatch" });
    t.fleet.resumeConnections({ lanFirst: false, force: false });
    expect(t.sockets).toHaveLength(1);
    t.fleet.resumeConnections({ lanFirst: true, force: true });
    expect(t.sockets).toHaveLength(2);
  });

  it.each([false, true])("an unpair while a record save is in flight is not undone by that save (write fails: %s)", async (fails) => {
    const t = await withHost();
    let release!: () => void;
    const gate = new Promise<void>((r) => (release = r));
    const set = t.kv.set.bind(t.kv);
    t.kv.set = async (k, v) => {
      if (v.includes("renamed-mac")) {
        await gate;
        if (fails) throw new Error("keychain unavailable");
      }
      return set(k, v);
    };
    reconnect(t, { ...welcome(), host: "renamed-mac" }); // the rename starts a save, held back
    await settle();
    // Unpair waits behind the metadata write: start it now, release the write, then await both.
    const unpairing = t.fleet.unpair(GW_KEY);
    release();
    await unpairing;
    await settle();
    expect(await new HostsStore(t.kv).load()).toEqual([]);
    expect(t.fleet.state.hosts).toEqual([]);
    expect(t.kv.data.has(`rift.host.${GW_KEY}`)).toBe(false);
  });

  it("a keychain that refuses the new host fails the pairing instead of reporting it paired", async () => {
    const t = setup();
    await t.fleet.init();
    t.kv.set = async () => {
      throw new Error("keychain locked");
    };
    const { result } = t.fleet.pair(link({ addresses: ["10.0.0.5:7878"] }));
    t.last().connect();
    t.last().recv(welcome());
    expect(await result).toMatchObject({
      ok: false,
      failure: "storage",
      message: expect.stringContaining("could not be saved"),
    });
    expect(t.fleet.state.hosts).toEqual([]);
    expect(t.fleet.pairedWith(link())).toBe(false);
    expect(t.sockets).toHaveLength(1);
    expect(t.sockets[0]!.closed).toBe(true);
  });

  it("a 'Notify me' expires after 24 h", async () => {
    const t = await withHost();
    const p = t.fleet.run(GW_KEY, 12, "make", { notify: true });
    t.last().recv({ t: "ack", id: "r1", ok: true });
    await p;
    t.advanceNow(ASKED_TTL_MS - 1);
    expect(t.fleet.hasPendingNotify).toBe(true);
    t.advanceNow(1);
    expect(t.fleet.hasPendingNotify).toBe(false);
    t.last().recv({ t: "done", pane: 12, block: 9, command: "make", exit: 0, duration_ms: 1 });
    await Promise.resolve();
    expect(t.notified).toHaveLength(0);
  });

  it("a 'Notify me' survives a reconnect, but not a restarted computer or a closed pane", async () => {
    const t = await withHost();
    const ask = async (pane: number) => {
      const p = t.fleet.run(GW_KEY, pane, "make", { notify: true });
      t.last().recv({ t: "ack", id: (t.last().sent.at(-1) as { id: string }).id, ok: true });
      expect(await p).toEqual({ ok: true });
    };
    await ask(12);
    reconnect(t);
    t.last().recv(topology(1));
    expect(t.fleet.hasPendingNotify).toBe(true);
    reconnect(t);
    t.last().recv(topology(2)); // another Rift process: the pane ids start over
    expect(t.fleet.hasPendingNotify).toBe(false);

    await ask(13);
    reconnect(t);
    t.last().recv(topology(2, [12]));
    expect(t.fleet.hasPendingNotify).toBe(false);
  });

  it("a 'Notify me' whose command finished while disconnected ends at the next topology and tells", async () => {
    const t = await withHost();
    await t.fleet.updateSettings({ showCommandInNotification: true });
    const p = t.fleet.run(GW_KEY, 12, "make", { notify: true });
    t.last().recv({ t: "ack", id: (t.last().sent.at(-1) as { id: string }).id, ok: true });
    await p;
    const at = (pane: Record<string, unknown>) => {
      const m = topology(1);
      Object.assign(m.windows[0]!.tabs[0]!.panes[0]!, pane);
      return m;
    };
    // still running after a reconnect: kept
    t.last().recv(at({ job: "make", running: { started: 1, line: "cc a.c" } }));
    reconnect(t);
    t.last().recv(at({ job: "make", running: { started: 1, line: "cc b.c" } }));
    expect(t.fleet.hasPendingNotify).toBe(true);
    // its `done` went out while this device was away: at its prompt now
    reconnect(t);
    t.last().recv(at({ last_command: "make", last_exit: 2 }));
    await Promise.resolve();
    expect(t.fleet.hasPendingNotify).toBe(false);
    expect(t.notified.map((n) => [n.title, n.subtitle])).toEqual([["✕ 2 · make", "Failed · studio-mac · rift"]]);
  });

  it("the bell on a command the topology already shows running ends at the prompt after a reconnect, with no topology in between", async () => {
    const t = await withHost();
    const at = (pane: Record<string, unknown>) => {
      const m = topology(1);
      Object.assign(m.windows[0]!.tabs[0]!.panes[0]!, pane);
      return m;
    };
    // a quiet command (sleep): its running topology came before the bell, and none follows it
    t.last().recv(at({ job: "sleep", running: { started: 1, line: "" } }));
    void t.fleet.notifyWhenDone(GW_KEY, 12, "sleep 150");
    expect(t.fleet.hasPendingNotify).toBe(true);
    reconnect(t);
    t.last().recv(at({ last_command: "sleep 150", last_exit: 0 }));
    expect(t.fleet.hasPendingNotify).toBe(false);
  });

  it("a 'Notify me' never seen running is not ended by a topology at the prompt", async () => {
    const t = await withHost();
    const p = t.fleet.run(GW_KEY, 12, "make", { notify: true });
    t.last().recv({ t: "ack", id: (t.last().sent.at(-1) as { id: string }).id, ok: true });
    await p;
    reconnect(t);
    t.last().recv(topology(1));
    expect(t.fleet.hasPendingNotify).toBe(true);
    expect(t.notified).toEqual([]);
  });

  it("Retry after an unreadable keychain loads and connects", async () => {
    const t = setup();
    await new HostsStore(t.kv).save(record());
    const get = t.kv.get.bind(t.kv);
    t.kv.get = async () => {
      throw new Error("keychain locked");
    };
    await t.fleet.init();
    expect(t.fleet.state.loadError).toBe("keychain locked");
    t.kv.get = get;
    await t.fleet.retryInit();
    expect(t.fleet.state).toMatchObject({ ready: true, loadError: null });
    expect(t.fleet.state.hosts).toHaveLength(1);
    expect(t.sockets).toHaveLength(1);
  });

  it("Try again while offline waits for the network", async () => {
    const t = await withHost();
    t.fleet.suspendConnections("offline");
    t.fleet.retry(GW_KEY);
    t.fleet.store.flush();
    expect(t.sockets).toHaveLength(1);
    expect(t.fleet.state.hosts[0]!.conn.status).toBe("offline");
    t.fleet.resumeConnections({ lanFirst: true, force: true });
    expect(t.sockets).toHaveLength(2);
  });

  it("closing a pane pushed over another on the same host, then refocusing the one below, follows it again", async () => {
    const t = await withHost();
    t.fleet.openPane(GW_KEY, 13); // a notification tap pushes pane 13
    t.fleet.closePane(GW_KEY, 13); // back
    t.fleet.openPane(GW_KEY, 12); // pane 12 regains focus
    expect(t.last().sent.at(-1)).toEqual({ t: "subscribe", pane: 12, after: null });
    t.last().recv({ t: "snapshot", pane: 12, seq: 50, blocks: [block(1)], has_older: false });
    t.fleet.store.flush();
    expect(t.fleet.state.pane).toMatchObject({ host: GW_KEY, paneId: 12, state: { blocks: [{ id: 1 }] } });
  });

  it("the same pane pushed twice and popped once keeps following, whichever screen event comes first", async () => {
    const t = await withHost();
    const [below, above] = [{}, {}];
    t.fleet.openPane(GW_KEY, 12, below);
    t.fleet.openPane(GW_KEY, 12, above); // a deep link pushes pane 12 again
    const sent = t.last().sent.length;
    t.fleet.openPane(GW_KEY, 12, below); // back: the screen below regains focus first ...
    t.fleet.closePane(GW_KEY, 12, above); // ... then the one above unmounts
    expect(t.last().sent.slice(sent)).not.toContainEqual({ t: "unsubscribe" });
    expect(t.fleet.state.pane).toMatchObject({ host: GW_KEY, paneId: 12 });
    t.fleet.closePane(GW_KEY, 12); // the harness's own hold
    t.fleet.closePane(GW_KEY, 12, below); // the last screen leaves
    expect(t.last().sent.at(-1)).toEqual({ t: "unsubscribe" });
    expect(t.fleet.state.pane).toBeNull();
  });
});

const t0 = {
  status: "idle",
  attempt: 0,
  retryInMs: null,
  error: null,
  failure: null,
  address: null,
  path: null,
  paths: [] as never[],
  since: null,
  retryAt: null,
  closing: null,
} as const;

describe("Fleet Phase 3", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  const ALL = ["screen", "text", "output", "push_failures"];
  /** A connected host following pane 12, its gateway serving `features`. */
  async function phase3(features: string[] = ALL, blocks: Block[] = [block(86, { dropped: 1234, output: "tail\n" })]) {
    const t = setup();
    await new HostsStore(t.kv).save(record());
    await t.fleet.init();
    t.last().connect();
    t.last().recv(welcome("operate", features));
    t.last().recv(topology());
    t.fleet.openPane(GW_KEY, 12);
    t.last().recv({ t: "snapshot", pane: 12, seq: 41, blocks, has_older: false });
    t.fleet.store.flush();
    return t;
  }
  const sent = (t: Awaited<ReturnType<typeof phase3>>, type: string) => t.last().sent.filter((m) => m.t === type);

  it("hasFeature reads the welcome; an older gateway (no features) serves none", async () => {
    const t = await phase3();
    expect(hasFeature(t.fleet.state.hosts[0], "screen")).toBe(true);
    const old = await phase3([]);
    expect(hasFeature(old.fleet.state.hosts[0], "screen")).toBe(false);
    expect(hasFeature(undefined, "text")).toBe(false);
  });

  it("follows the open pane's byte stream, another pane's on a switch, none once closed", async () => {
    const t = await phase3([...ALL, "stream"]);
    const core = t.cores.at(-1)!;
    expect(core.followed).toEqual([12]);
    t.fleet.openPane(GW_KEY, 13);
    expect(core.followed).toEqual([12, 13]);
    t.fleet.closePane(GW_KEY, 13);
    expect(core.followed).toEqual([12, 13, null]);
  });

  it("the terminal view's screen: a change of program tells everyone, new text alone is taken quietly", async () => {
    const t = await phase3([...ALL, "stream"]);
    let app = 0;
    t.fleet.store.subscribe(() => app++);
    t.fleet.setScreen(GW_KEY, 12, { alt: true, wheel: false, text: "vim" });
    t.fleet.store.flush();
    expect(app).toBe(1);
    expect(t.fleet.state.pane?.screen).toEqual({ alt: true, wheel: false, text: "vim" });
    t.fleet.setScreen(GW_KEY, 12, { alt: true, wheel: false, text: "vim\n:q" });
    vi.advanceTimersByTime(1_000);
    expect(app).toBe(1);
    expect(t.fleet.store.peek().pane?.screen?.text).toBe("vim\n:q");
    // another pane's view is not this pane's
    t.fleet.setScreen(GW_KEY, 13, { alt: false, wheel: false, text: "" });
    expect(t.fleet.store.peek().pane?.screen?.alt).toBe(true);
    // opening another pane drops the screen
    t.fleet.openPane(GW_KEY, 13);
    t.fleet.store.flush();
    expect(t.fleet.state.pane).toMatchObject({ paneId: 13, screen: null, streamEnd: null });
  });

  it("a stream that ends with the pane or a refusal says so; a replaced one does not", async () => {
    const t = await phase3([...ALL, "stream"]);
    t.last().recv({ t: "stream_end", pane: 12, reason: "stopped" });
    t.fleet.store.flush();
    expect(t.fleet.state.pane?.streamEnd).toBeNull();
    t.last().recv({ t: "stream_end", pane: 12, reason: "denied" });
    t.fleet.store.flush();
    expect(t.fleet.state.pane?.streamEnd).toBe("denied");
    t.fleet.openPane(GW_KEY, 13);
    t.last().recv({ t: "stream_end", pane: 12, reason: "gone" });
    t.fleet.store.flush();
    expect(t.fleet.state.pane?.streamEnd).toBeNull();
  });

  it("a stream ended gone or denied is asked again by Try again and by the next connection", async () => {
    const t = await phase3([...ALL, "stream"]);
    const core = t.cores.at(-1)!;
    t.last().recv({ t: "stream_end", pane: 12, reason: "denied" });
    t.fleet.store.flush();
    // Try again on the page: the bytes too, and the note goes until the computer answers
    t.fleet.refreshPane(GW_KEY, 12);
    t.fleet.store.flush();
    expect(core.followed).toEqual([12, 12]);
    expect(t.fleet.state.pane?.streamEnd).toBeNull();
    // a stream the core still follows is not asked again on a reconnect (the core resumes it)
    t.last().drop();
    vi.advanceTimersByTime(FAKE_RETRY_MS);
    t.last().connect();
    t.last().recv(welcome("operate", [...ALL, "stream"]));
    expect(core.followed).toEqual([12, 12]);
    // one that ended: the core dropped it, the new connection asks again
    t.last().recv({ t: "stream_end", pane: 12, reason: "gone" });
    t.last().drop();
    vi.advanceTimersByTime(FAKE_RETRY_MS);
    t.last().connect();
    t.last().recv(welcome("operate", [...ALL, "stream"]));
    t.fleet.store.flush();
    expect(core.followed).toEqual([12, 12, 12]);
    expect(t.fleet.state.pane?.streamEnd).toBeNull();
  });

  it("a busy window's refusal is asked again by itself until it streams; a pane that is gone is not", async () => {
    const t = await phase3([...ALL, "stream"]);
    const core = t.cores.at(-1)!;
    const deny = (reason: "denied" | "gone") => t.last().recv({ t: "stream_end", pane: 12, reason });
    deny("denied");
    vi.advanceTimersByTime(DENIED_RETRY_MS - 1);
    expect(core.followed).toEqual([12]);
    vi.advanceTimersByTime(1);
    expect(core.followed).toEqual([12, 12]);
    expect(t.fleet.store.peek().pane?.streamEnd).toBeNull();
    // still busy: asked once more, and no more once it streams
    deny("denied");
    vi.advanceTimersByTime(10 * DENIED_RETRY_MS);
    expect(core.followed).toEqual([12, 12, 12]);
    deny("gone");
    vi.advanceTimersByTime(10 * DENIED_RETRY_MS);
    expect(core.followed).toEqual([12, 12, 12]);
  });

  it("a stream refused for its rate is asked again a second later, without a notice", async () => {
    const t = await phase3([...ALL, "stream"]);
    const core = t.cores.at(-1)!;
    // only `stream` is refused with a top-level `rate` (four a second)
    t.last().recv({ t: "error", code: "rate", message: "too many requests; slow down" });
    t.last().recv({ t: "error", code: "rate", message: "too many requests; slow down" });
    t.fleet.store.flush();
    expect(t.fleet.state.hosts[0]?.notice).toBeNull();
    expect(core.followed).toEqual([12]);
    vi.advanceTimersByTime(STREAM_RETRY_MS);
    // once, however many refusals came
    expect(core.followed).toEqual([12, 12]);
    // a pane left meanwhile is not asked for
    t.last().recv({ t: "error", code: "rate", message: "too many requests; slow down" });
    t.fleet.closePane(GW_KEY, 12);
    vi.advanceTimersByTime(STREAM_RETRY_MS);
    expect(core.followed).toEqual([12, 12, null]);
  });

  it("the terminal view attaches to the followed pane's connection", async () => {
    const t = await phase3([...ALL, "stream"]);
    expect(await t.fleet.attachTerminal(GW_KEY, 12, 77)).toBe(true);
    expect(t.cores.at(-1)!.attached.get(12)).toBe(77);
    await t.fleet.detachTerminal(GW_KEY, 12);
    expect(t.cores.at(-1)!.attached.has(12)).toBe(false);
    expect(await t.fleet.attachTerminal("nobody", 12, 77)).toBe(false);
  });

  it("text goes out and resolves on ack; at a prompt the gateway answers busy", async () => {
    const t = await phase3();
    const p = t.fleet.sendText(GW_KEY, 12, ":wq");
    expect(t.last().sent.at(-1)).toEqual({ t: "text", id: "x1", pane: 12, text: ":wq" });
    t.last().recv({ t: "ack", id: "x1", ok: false, error: "busy", message: "pane 12 is at its prompt" });
    expect(await p).toMatchObject({ ok: false, code: "busy" });
  });

  it("fit goes out and resolves on ack; a release sends nulls", async () => {
    const t = await phase3();
    const p = t.fleet.sendFit(GW_KEY, 12, { cols: 64, rows: 40 });
    expect(t.last().sent.at(-1)).toEqual({ t: "fit", id: "f1", pane: 12, cols: 64, rows: 40 });
    t.last().recv({ t: "ack", id: "f1", ok: true });
    expect(await p).toMatchObject({ ok: true });
    void t.fleet.sendFit(GW_KEY, 12, null);
    expect(t.last().sent.at(-1)).toEqual({ t: "fit", id: "f2", pane: 12, cols: null, rows: null });
  });

  it("in the background the fit is released, and asked again on the return; none held, nothing goes out", async () => {
    const t = await phase3();
    t.fleet.setVisible(false);
    t.fleet.setVisible(true);
    expect(sent(t, "fit")).toEqual([]);
    void t.fleet.sendFit(GW_KEY, 12, { cols: 64, rows: 40 });
    t.fleet.setVisible(false);
    expect(sent(t, "fit").at(-1)).toMatchObject({ pane: 12, cols: null, rows: null });
    // the view's refresh meanwhile takes nothing back
    void t.fleet.sendFit(GW_KEY, 12, { cols: 60, rows: 40 });
    expect(sent(t, "fit")).toHaveLength(2);
    t.fleet.setVisible(true);
    expect(sent(t, "fit").at(-1)).toMatchObject({ pane: 12, cols: 60, rows: 40 });
    // the pane left: nothing to ask again
    void t.fleet.sendFit(GW_KEY, 12, null);
    t.fleet.setVisible(false);
    t.fleet.setVisible(true);
    expect(sent(t, "fit")).toHaveLength(4);
  });

  it("owner says who has the open pane's program; take goes out for an operate device only", async () => {
    const t = await phase3([...ALL, "stream", "owner"]);
    const owner = () => (t.fleet.store.flush(), t.fleet.state.pane?.owner);
    expect(owner()).toBeNull();
    t.last().recv({ t: "owner", pane: 12, yours: false });
    expect(owner()).toBe("theirs");
    expect(t.fleet.takePane(GW_KEY, 12)).toBe(true);
    expect(sent(t, "take")).toEqual([{ t: "take", pane: 12 }]);
    t.last().recv({ t: "owner", pane: 12, yours: true });
    expect(owner()).toBe("mine");
    t.last().recv({ t: "owner", pane: 12, yours: true, none: true });
    expect(owner()).toBe("none");
    // another pane's is not this one's, and another pane starts untold
    t.last().recv({ t: "owner", pane: 13, yours: false });
    expect(owner()).toBe("none");
    t.fleet.openPane(GW_KEY, 13);
    expect(owner()).toBeNull();
    t.last().recv(welcome("view", [...ALL, "stream", "owner"]));
    expect(t.fleet.takePane(GW_KEY, 13)).toBe(false);
    expect(sent(t, "take")).toHaveLength(1);
  });

  it("scroll goes out with its lines and resolves on ack; without the feature nothing goes out", async () => {
    const old = await phase3();
    expect(await old.fleet.sendScroll(GW_KEY, 12, 2)).toMatchObject({ ok: false, code: "unsupported" });
    expect(old.last().sent.some((m) => m.t === "scroll")).toBe(false);
    const t = await phase3([...ALL, "scroll"]);
    const p = t.fleet.sendScroll(GW_KEY, 12, -3);
    expect(t.last().sent.at(-1)).toEqual({ t: "scroll", id: "s1", pane: 12, lines: -3 });
    t.last().recv({ t: "ack", id: "s1", ok: true });
    expect(await p).toEqual({ ok: true });
  });

  it("holds an attachment, pastes it by name and deletes it, one upload at a time", async () => {
    const t = await phase3([...ALL, "upload", "upload_hold"]);
    const sentOf = (k: string) => t.last().sent.filter((m) => m.t === k) as { id: string }[];
    expect(t.fleet.canHold(GW_KEY)).toBe(true);
    expect(t.fleet.canHold(GW_KEY, "txt")).toBe(false);
    const held = t.fleet.holdUpload(GW_KEY, 12, "iVBORw0KGgo=");
    expect(sentOf("upload")).toMatchObject([{ hold: true }]);
    // a second one waits: the connection carries one upload, and a new one would replace it
    const next = t.fleet.uploadImage(GW_KEY, 12, "iVBORw0KGgo=");
    await vi.advanceTimersByTimeAsync(2000);
    expect(sentOf("upload")).toHaveLength(1);
    t.last().recv({ t: "ack", id: sentOf("upload")[0]!.id, ok: true, file: "f.png" });
    expect(await held).toEqual({ ok: true, file: "f.png" });
    await vi.advanceTimersByTimeAsync(1100);
    expect(sentOf("upload")).toHaveLength(2);
    expect(sentOf("upload")[1]).not.toHaveProperty("hold");
    t.last().recv({ t: "ack", id: sentOf("upload")[1]!.id, ok: true });
    expect(await next).toEqual({ ok: true });
    const at = t.fleet.attachHeld(GW_KEY, 12, "f.png", "image");
    expect(sentOf("attach")).toMatchObject([{ pane: 12, file: "f.png" }]);
    t.last().recv({ t: "ack", id: sentOf("attach")[0]!.id, ok: false, error: "no_file", message: "gone" });
    expect(await at).toMatchObject({ ok: false, code: "no_file" });
    t.fleet.dropHeld(GW_KEY, "f.png");
    expect(sentOf("drop")).toMatchObject([{ file: "f.png" }]);
    const old = await phase3([...ALL, "upload"]);
    expect(old.fleet.canHold(GW_KEY)).toBe(false);
  });

  it("an image goes out in upload chunks under one id and resolves on its one ack", async () => {
    const t = await phase3([...ALL, "upload"]);
    const image = new Uint8Array(100_000);
    image.set([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
    const b64 = Buffer.from(image).toString("base64");
    const p = t.fleet.uploadImage(GW_KEY, 12, b64);
    // paced: one chunk per turn of the event loop
    vi.advanceTimersByTime(1);
    vi.advanceTimersByTime(1);
    const chunks = t.last().sent.filter((m) => m.t === "upload");
    expect(chunks.map((m) => [m.id, m.offset, m.size])).toEqual([
      ["u1", 0, 100_000],
      ["u1", 45_000, 100_000],
      ["u1", 90_000, 100_000],
    ]);
    expect(chunks.map((m) => (m.t === "upload" ? m.data : "")).join("")).toBe(b64);
    t.last().recv({ t: "ack", id: "u1", ok: false, error: "busy", message: "pane 12 is at its prompt; an image goes to a running program" });
    expect(await p).toMatchObject({ ok: false, code: "busy", message: expect.stringContaining("running program") });
  });

  it("a file goes with its extension to a computer that takes files; an older one says update", async () => {
    const old = await phase3([...ALL, "upload"]);
    const before = old.last().sent.length;
    expect(await old.fleet.uploadImage(GW_KEY, 12, "aGk=", "txt")).toMatchObject({ ok: false, code: "unsupported", message: expect.stringMatching(/cannot take files.*Update/) });
    expect(old.last().sent.length).toBe(before);
    const t = await phase3([...ALL, "upload", "upload_files"]);
    const p = t.fleet.uploadImage(GW_KEY, 12, "aGk=", "txt");
    const sent = t.last().sent.filter((m) => m.t === "upload");
    expect(sent).toMatchObject([{ t: "upload", pane: 12, ext: "txt", data: "aGk=" }]);
    t.last().recv({ t: "ack", id: sent[0]!.t === "upload" ? sent[0]!.id : "", ok: false, error: "too_large", message: "the file is larger than 10 MiB" });
    expect(await p).toMatchObject({ ok: false, code: "too_large", message: "The file is larger than 10 MB." });
  });

  it("says why an image was refused by the gateway's reason, not its code alone", async () => {
    const t = await phase3([...ALL, "upload"]);
    const cases: [string, string, RegExp][] = [
      ["bad_request", "an upload chunk out of order", /did not reach the computer whole/],
      ["bad_request", "not a PNG or JPEG image", /not a PNG or JPEG/],
      ["busy", "the image took longer than 60 s to arrive; try again", /took too long/],
      ["busy", "other images are arriving; try again in a moment", /other images/],
      ["forbidden", "this device may only view", /may only view/],
    ];
    for (const [i, [error, message, want]] of cases.entries()) {
      const p = t.fleet.uploadImage(GW_KEY, 12, "iVBORw0KGgo=");
      // one started a second: the next waits its turn
      await vi.advanceTimersByTimeAsync(1100);
      t.last().recv({ t: "ack", id: `u${i + 1}`, ok: false, error, message });
      expect(await p, message).toMatchObject({ ok: false, code: error, message: expect.stringMatching(want) });
    }
  });

  it("push follows the policy, Notify after and the computer's switch", async () => {
    const TOKEN = "ExponentPushToken[abc-123]";
    const t = await phase3();
    t.fleet.setPushToken(TOKEN);
    const last = () => sent(t, "push").at(-1);
    expect(last()).toMatchObject({ long_ms: null, failures_only: false });
    await t.fleet.updateSettings({ notifyPolicy: "failures", notifyAfterMs: 10_000 });
    expect(last()).toEqual({ t: "push", token: TOKEN, long_ms: 10_000, show_command: false, failures_only: true });
    await t.fleet.setHostNotifications(GW_KEY, false);
    expect(last()).toMatchObject({ long_ms: null, failures_only: true });
    expect((await new HostsStore(t.kv).load())[0]?.notifications).toBe(false);
    await t.fleet.setHostNotifications(GW_KEY, true);
    expect(last()).toMatchObject({ long_ms: 10_000 });
    expect((await new HostsStore(t.kv).load())[0]?.notifications).toBeUndefined();
  });

  it("the app's own notifications follow the same rules", async () => {
    const t = await phase3();
    await t.fleet.updateSettings({ notifyPolicy: "failures", notifyAfterMs: 60_000 });
    const done = (exit: number | null, duration_ms: number, command = "make") => ({
      t: "done",
      pane: 12,
      block: 90,
      command,
      exit,
      duration_ms,
    });
    t.last().recv(done(0, 120_000)); // succeeded
    t.last().recv(done(2, 30_000)); // failed, but shorter than a minute
    t.last().recv(done(2, 60_000)); // failed and long: notifies
    await Promise.resolve();
    expect(t.notified.map((n) => n.title)).toEqual(["Command Failed"]);
    await t.fleet.setHostNotifications(GW_KEY, false);
    t.last().recv(done(3, 600_000));
    await Promise.resolve();
    expect(t.notified).toHaveLength(1);
    // "Notify me" always notifies, muted or not
    t.fleet.notifyWhenDone(GW_KEY, 12, "short");
    t.last().recv(done(0, 10, "short"));
    await Promise.resolve();
    expect(t.notified).toHaveLength(2);
  });

  it("a view device's refusal: an ack forbidden, or an older gateway's top-level error, fails at once", async () => {
    const t = await phase3(ALL);
    const p1 = t.fleet.sendText(GW_KEY, 12, "x");
    t.last().recv({ t: "ack", id: "x1", ok: false, error: "forbidden", message: "this device may only view" });
    expect(await p1).toMatchObject({ ok: false, code: "forbidden" });
    const p2 = t.fleet.sendKeys(GW_KEY, 12, ["esc"]);
    t.last().recv({ t: "error", code: "forbidden", message: "this device may only view" });
    expect(await p2).toMatchObject({ ok: false, code: "forbidden" });
  });

  it("Run again keeps the draft the user is typing", async () => {
    const t = await phase3();
    t.fleet.setDraft(GW_KEY, 12, "half typed");
    const p = t.fleet.run(GW_KEY, 12, "cargo build", { fromDraft: false });
    t.last().recv({ t: "ack", id: "r1", ok: true });
    expect(await p).toEqual({ ok: true });
    expect(t.fleet.state.drafts[`${GW_KEY}:12`]).toBe("half typed");
  });
});

describe("Fleet: push coverage, pending Notify me, stale screens, input pacing", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  const TOKEN = "ExponentPushToken[abc-123]";
  const ALL = ["screen", "text", "output", "push_failures"];
  async function host(features: string[] = ALL) {
    const t = setup();
    await new HostsStore(t.kv).save(record());
    await t.fleet.init();
    t.last().connect();
    t.last().recv(welcome("operate", features));
    t.last().recv(topology());
    t.fleet.openPane(GW_KEY, 12);
    t.last().recv({ t: "snapshot", pane: 12, seq: 41, blocks: [block(5, { command: "vim", state: "running" })], has_older: false });
    t.fleet.store.flush();
    return t;
  }
  const done = (patch: Record<string, unknown> = {}) => ({
    t: "done",
    pane: 12,
    block: 9,
    command: "make",
    exit: 2,
    duration_ms: 600_000,
    ...patch,
  });

  describe("ntfy", () => {
    const NTFY_ALL = [...ALL, "push_ntfy"];
    const pushes = (t: Awaited<ReturnType<typeof host>>) => t.last().sent.filter((m) => m.t === "push");

    it("on: a random topic on ntfy.sh, sent in every push to a push_ntfy host; the done is left to it", async () => {
      const t = await host(NTFY_ALL);
      await t.fleet.updateSettings({ notifyPolicy: "failures", notifyAfterMs: 10_000 });
      await t.fleet.setNtfy(true);
      const topic = t.fleet.state.settings.ntfyTopic!;
      expect(topic).toMatch(/^rift-[A-Za-z0-9_-]{22}$/);
      expect(pushes(t).at(-1)).toEqual({
        t: "push",
        token: null,
        ntfy: `https://ntfy.sh/${topic}`,
        long_ms: 10_000,
        show_command: false,
        failures_only: true,
      });
      // no Expo token: the ntfy registration covers a pane this device does not follow, so the
      // app posts no duplicate
      t.fleet.setAppActive(false);
      t.fleet.setVisible(false);
      const visible = () => t.last().sent.filter((m) => m.t === "visible");
      expect(visible()).toEqual([{ t: "visible", on: false }]);
      t.last().recv(done({ pane: 13 }));
      await Promise.resolve();
      expect(t.notified).toEqual([]);
      // in the background the computer posts about the followed pane too (the app is not visible)
      t.last().recv(done());
      await Promise.resolve();
      expect(t.notified).toEqual([]);
      // on screen, following the pane from another screen: the computer sends no ntfy alert
      // about it, so the app notifies itself
      t.fleet.setAppActive(true);
      t.fleet.setVisible(true);
      expect(visible().at(-1)).toEqual({ t: "visible", on: true });
      t.fleet.setViewing(null);
      t.last().recv(done());
      await Promise.resolve();
      expect(t.notified.map((n) => n.data)).toEqual([{ host: GW_KEY, pane: 12 }]);
      // ... and stays quiet while the pane is on screen
      t.fleet.setViewing({ host: GW_KEY, pane: 12 });
      t.last().recv(done());
      await Promise.resolve();
      expect(t.notified).toHaveLength(1);
      t.fleet.setAppActive(false);
      // a Notify me goes to the computer too
      t.fleet.notifyWhenDone(GW_KEY, 12, "make");
      expect(t.last().sent.filter((m) => m.t === "notify")).toEqual([{ t: "notify", pane: 12 }]);
      // with a token: ntfy replaces Expo push here (one alert per command, not two)
      t.fleet.setPushToken(TOKEN);
      expect(pushes(t).at(-1)).toMatchObject({ token: null, ntfy: `https://ntfy.sh/${topic}` });
    });

    it("inactive (a Face ID prompt) is still on screen: no visible false until background", async () => {
      const t = await host(NTFY_ALL);
      t.fleet.setAppActive(false);
      expect(t.last().sent.filter((m) => m.t === "visible")).toEqual([]);
    });

    it("New topic: a new one goes to every computer at once", async () => {
      const t = await host(NTFY_ALL);
      await t.fleet.setNtfy(true);
      const before = t.fleet.state.settings.ntfyTopic!;
      await t.fleet.rotateNtfyTopic();
      const after = t.fleet.state.settings.ntfyTopic!;
      expect(after).toMatch(/^rift-[A-Za-z0-9_-]{22}$/);
      expect(after).not.toBe(before);
      expect(pushes(t).at(-1)).toMatchObject({ ntfy: `https://ntfy.sh/${after}` });
    });

    it("lists the computers too old for ntfy by their last welcome", async () => {
      const t = await host(ALL);
      expect(ntfyUnsupported(t.fleet.state.hosts).map((h) => h.record.name)).toEqual([t.fleet.state.hosts[0]!.record.name]);
      const n = await host(NTFY_ALL);
      expect(ntfyUnsupported(n.fleet.state.hosts)).toEqual([]);
      // not reached yet: unknown, not listed
      expect(ntfyUnsupported([{ ...t.fleet.state.hosts[0]!, welcome: null }])).toEqual([]);
    });

    it("visible: sent on every change and after a welcome while not on screen; never to an older gateway", async () => {
      const t = await host(NTFY_ALL);
      const visible = () => t.last().sent.filter((m) => m.t === "visible");
      expect(visible()).toEqual([]); // on screen: the default, nothing to say
      t.fleet.setVisible(false);
      t.fleet.setVisible(false);
      expect(visible()).toEqual([{ t: "visible", on: false }]);
      reconnect(t, welcome("operate", NTFY_ALL));
      expect(visible()).toEqual([{ t: "visible", on: false }]);
      t.fleet.setVisible(true);
      expect(visible()).toEqual([
        { t: "visible", on: false },
        { t: "visible", on: true },
      ]);
      reconnect(t, welcome("operate", NTFY_ALL));
      expect(visible()).toEqual([]);
      // a gateway without push_ntfy never gets it
      const old = await host(ALL);
      old.fleet.setVisible(false);
      reconnect(old, welcome("operate", ALL));
      old.fleet.setVisible(true);
      expect(old.last().sent.filter((m) => m.t === "visible")).toEqual([]);
    });

    it("a self-hosted server changes the URL; a bad one is refused and kept", async () => {
      const t = await host(NTFY_ALL);
      await t.fleet.setNtfy(true);
      const topic = t.fleet.state.settings.ntfyTopic!;
      expect(await t.fleet.setNtfyServer("ntfy.example.com:8443/")).toBe(true);
      expect(pushes(t).at(-1)).toMatchObject({ ntfy: `https://ntfy.example.com:8443/${topic}` });
      const n = pushes(t).length;
      expect(await t.fleet.setNtfyServer("http://ntfy.example.com")).toBe(false);
      expect(t.fleet.state.settings.ntfyServer).toBe("https://ntfy.example.com:8443");
      expect(pushes(t)).toHaveLength(n);
    });

    it("off: the computer is told to stop, and the app notifies by itself again; on again reuses the topic", async () => {
      const t = await host(NTFY_ALL);
      await t.fleet.updateSettings({ notifyPolicy: "all", notifyAfterMs: 10_000 });
      await t.fleet.setNtfy(true);
      const topic = t.fleet.state.settings.ntfyTopic!;
      await t.fleet.setNtfy(false);
      expect(t.fleet.state.settings.ntfyEnabled).toBe(false);
      expect(t.fleet.state.settings.ntfyTopic).toBe(topic);
      expect(pushes(t).at(-1)).toMatchObject({ token: null, ntfy: null });
      t.fleet.setAppActive(false);
      t.last().recv(done({ pane: 13 }));
      await Promise.resolve();
      expect(t.notified.map((n) => n.title)).toEqual(["Command Failed"]);
      // on again: the same topic, so the ntfy app needs no new subscription
      await t.fleet.setNtfy(true);
      expect(t.fleet.state.settings.ntfyTopic).toBe(topic);
      expect(pushes(t).at(-1)).toMatchObject({ ntfy: `https://ntfy.sh/${topic}` });
    });

    it("a computer without push_ntfy keeps the Expo token while ntfy is on", async () => {
      const t = await host(ALL);
      await t.fleet.setNtfy(true);
      t.fleet.setPushToken(TOKEN);
      expect(pushes(t).at(-1)).toMatchObject({ token: TOKEN });
      expect(pushes(t).at(-1)).not.toHaveProperty("ntfy");
    });

    it("a gateway without push_ntfy gets push as before (no ntfy field) and does not cover the done", async () => {
      const t = await host(ALL);
      await t.fleet.updateSettings({ notifyPolicy: "all", notifyAfterMs: 10_000 });
      await t.fleet.setNtfy(true);
      for (const m of pushes(t)) expect(m).not.toHaveProperty("ntfy");
      t.fleet.setAppActive(false);
      t.last().recv(done());
      await Promise.resolve();
      expect(t.notified.map((n) => n.title)).toEqual(["Command Failed"]);
    });
  });

  it("a push host that will not alert for this done (no long_ms: no push_failures) leaves it to the app", async () => {
    const t = await host(["screen", "text", "output"]);
    t.fleet.setPushToken(TOKEN);
    await t.fleet.updateSettings({ notifyPolicy: "failures", notifyAfterMs: 10_000 });
    t.fleet.setAppActive(false);
    expect(t.last().sent.filter((m) => m.t === "push").at(-1)).toMatchObject({ token: TOKEN, long_ms: null });
    t.last().recv(done());
    await Promise.resolve();
    expect(t.notified.map((n) => n.title)).toEqual(["Command Failed"]);
  });

  it("a push host whose registration covers the done alerts alone; one it does not cover leaves it to the app", async () => {
    const t = await host();
    t.fleet.setPushToken(TOKEN);
    await t.fleet.updateSettings({ notifyPolicy: "failures", notifyAfterMs: 10_000 });
    t.fleet.setAppActive(false);
    t.last().recv(done()); // failed and long: the computer alerts
    await Promise.resolve();
    expect(t.notified).toEqual([]);
    await t.fleet.updateSettings({ notifyPolicy: "all" });
    t.last().recv(done({ exit: 0, duration_ms: 9_000 })); // short: nobody alerts
    t.last().recv(done({ exit: 0, duration_ms: 20_000 })); // long success, policy all: the computer
    await Promise.resolve();
    expect(t.notified).toEqual([]);
  });

  it("Notify me while disconnected: sent after the next welcome; until then the app notifies itself", async () => {
    const t = await host();
    t.fleet.setPushToken(TOKEN);
    t.fleet.setAppActive(false);
    t.last().drop();
    t.fleet.notifyWhenDone(GW_KEY, 12, "make");
    // not sent: the app keeps it and alerts on the done itself
    t.fleet.notifyWhenDone(GW_KEY, 12, "short");
    await vi.advanceTimersByTimeAsync(1000);
    t.last().connect();
    t.last().recv(welcome("operate", ALL));
    expect(t.last().sent.filter((m) => m.t === "notify")).toEqual([
      { t: "notify", pane: 12 },
      { t: "notify", pane: 12 },
    ]);
    // sent now: the computer alerts for it
    t.last().recv(done({ exit: 0, duration_ms: 1_000 }));
    await Promise.resolve();
    expect(t.notified).toEqual([]);
  });

  describe("a refused run's Notify me", () => {
    const OFF = [...ALL, "notify_off"];
    const notifies = (t: Awaited<ReturnType<typeof host>>) => t.last().sent.filter((m) => m.t === "notify");
    async function pushing(features: string[]) {
      const t = await host(features);
      t.fleet.setPushToken(TOKEN);
      return t;
    }
    const refuse = (t: Awaited<ReturnType<typeof host>>) => {
      const run = t.last().sent.filter((m) => m.t === "run").at(-1) as { id: string };
      t.last().recv({ t: "ack", id: run.id, ok: false, error: "busy", message: "pane 12 is running a command" });
    };

    it("is taken back from the computer, which would alert about another command", async () => {
      const t = await pushing(OFF);
      const p = t.fleet.run(GW_KEY, 12, "make", { notify: true });
      refuse(t);
      await p;
      expect(notifies(t)).toEqual([{ t: "notify", pane: 12 }, { t: "notify", pane: 12, off: true }]);
      expect(t.fleet.state.asked).toEqual([]);
    });

    it("stays when another ask on that pane is live, the same command's as well", async () => {
      const t = await pushing(OFF);
      for (const command of ["vim", "make"]) {
        const first = t.fleet.run(GW_KEY, 12, command, { notify: true });
        const run = t.last().sent.filter((m) => m.t === "run").at(-1) as { id: string };
        t.last().recv({ t: "ack", id: run.id, ok: true });
        await first;
      }
      const p = t.fleet.run(GW_KEY, 12, "make", { notify: true });
      refuse(t);
      await p;
      expect(notifies(t).some((m) => "off" in m)).toBe(false);
      expect(t.fleet.state.asked.map((a) => a.command)).toEqual(["vim", "make"]);
      // one about another pane does not keep it
      t.last().recv(done({ command: "vim" }));
      t.last().recv(done({ command: "make" }));
      void t.fleet.notifyWhenDone(GW_KEY, 13, "top");
      const q = t.fleet.run(GW_KEY, 12, "make", { notify: true });
      refuse(t);
      await q;
      expect(notifies(t).at(-1)).toEqual({ t: "notify", pane: 12, off: true });
    });

    it("is not taken back from an older computer (it would read it as a new wait), nor when the run may have gone through", async () => {
      const old = await pushing(ALL);
      const p = old.fleet.run(GW_KEY, 12, "make", { notify: true });
      refuse(old);
      await p;
      expect(notifies(old)).toEqual([{ t: "notify", pane: 12 }]);
      const t = await pushing(OFF);
      const q = t.fleet.run(GW_KEY, 12, "make", { notify: true });
      await vi.advanceTimersByTimeAsync(60_000);
      expect(await q).toMatchObject({ ok: false });
      expect(notifies(t).some((m) => "off" in m)).toBe(false);
    });
  });

  it("a Notify me the gateway never received is notified by the app", async () => {
    const t = await host();
    t.fleet.setPushToken(TOKEN);
    t.fleet.setAppActive(false);
    t.last().drop();
    t.fleet.notifyWhenDone(GW_KEY, 12, "make");
    // the done arrives on a connection that has not had its welcome resend yet: not covered
    t.fleet["onDone"](GW_KEY, done({ exit: 0, duration_ms: 1_000 }) as never);
    await Promise.resolve();
    expect(t.notified.map((n) => n.title)).toEqual(["Command Finished"]);
  });

  it("a 15-line paste in the Terminal view never exceeds 20 sends in any second, loses nothing, keeps the order", async () => {
    const t = await host();
    const b = terminalInput({
      sendKeys: (keys) => t.fleet.sendKeys(GW_KEY, 12, keys),
      sendText: (text) => t.fleet.sendText(GW_KEY, 12, text),
      online: () => true,
      delay: () => t.fleet.inputDelay(GW_KEY),
      authorize: () => null,
      report: () => undefined,
      schedule: (fn, d) => setTimeout(fn, d > 0 ? d : 16),
      now: () => Date.now(),
    });
    // the wire: when each keys/text message reached the (0 ms) gateway
    const at: number[] = [];
    const socket = t.last();
    const push = socket.sent.push.bind(socket.sent);
    socket.sent.push = (...msgs) => {
      for (const m of msgs) if (["keys", "text"].includes(m.t)) at.push(Date.now());
      return push(...msgs);
    };
    const lines = Array.from({ length: 15 }, (_, i) => `line${i}`);
    b.push(...textToActions(lines.join("\n") + "\n"));
    // a Stop from the block sheet meanwhile shares the same budget
    void t.fleet.sendKeys(GW_KEY, 12, ["ctrl+c"]);
    await vi.advanceTimersByTimeAsync(5_000);
    const input = socket.sent.filter((m) => m.t === "keys" || m.t === "text");
    for (let i = 0; i < at.length; i++) expect(at.filter((x) => x >= at[i]! && x < at[i]! + 1000).length).toBeLessThanOrEqual(20);
    const typed = input.flatMap((m) => (m.t === "text" ? [m.text] : m.t === "keys" ? m.keys.map((k) => `<${k}>`) : []));
    expect(typed.filter((x) => x !== "<ctrl+c>")).toEqual(lines.flatMap((l) => [l, "<enter>"]));
    expect(typed.filter((x) => x === "<ctrl+c>")).toHaveLength(1);
  });
});

describe("Fleet: the redesign's run and last view", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  const doneMsg = (command: string, extra: Record<string, unknown> = {}) => ({
    t: "done",
    pane: 12,
    block: 87,
    command,
    exit: 0,
    duration_ms: 1_000,
    ...extra,
  });

  it("every command run from this phone asks to be told by default, however short", async () => {
    const t = await withHost();
    expect(t.fleet.state.settings).toMatchObject({ notifyMyCommands: true, notifyPolicy: "off" });
    const p = t.fleet.run(GW_KEY, 12, "make");
    expect(t.fleet.state.asked.some((a) => a.host === GW_KEY && a.pane === 12 && a.command === "make")).toBe(true);
    t.last().recv({ t: "ack", id: "r1", ok: true });
    await p;
    t.last().recv(doneMsg("make"));
    await Promise.resolve();
    expect(t.notified.map((n) => n.title)).toEqual(["Command Finished"]);
    expect(t.fleet.state.asked.some((a) => a.host === GW_KEY && a.pane === 12 && a.command === "make")).toBe(false);
  });

  it("with Notify me when my commands finish off, a run asks nothing", async () => {
    const t = await withHost();
    await t.fleet.updateSettings({ notifyMyCommands: false });
    const p = t.fleet.run(GW_KEY, 12, "make");
    expect(t.fleet.state.asked).toEqual([]);
    t.last().recv({ t: "ack", id: "r1", ok: true });
    await p;
    t.last().recv(doneMsg("make"));
    await Promise.resolve();
    expect(t.notified).toEqual([]);
  });

  it("keeps the last host and pane for the next cold start, and drops it with the host", async () => {
    const t = await withHost();
    await t.fleet.setLastView({ host: GW_KEY, pane: 12 });
    // a cold start: a new fleet over the same storage
    const again = new Fleet({ kv: t.kv, randomBytes: rng, platform: "ios", systemDeviceName: "x", notifier: { requestPermission: async () => true, notify: async () => undefined }, core: fakeCores().factory });
    await again.init();
    expect(again.state.lastView).toEqual({ host: GW_KEY, pane: 12 });
    expect(restoreTarget(again.state.lastView, again.state.hosts.map((h) => h.record))).toEqual({ host: GW_KEY, pane: 12 });
    again.shutdown();
    await t.fleet.unpair(GW_KEY);
    expect(t.fleet.state.lastView).toBeNull();
    expect(await loadLastView(t.kv)).toBeNull();
  });

  it("remembers the computer's OS, version and when it was last seen", async () => {
    const t = await withHost();
    await vi.waitFor(async () => expect((await new HostsStore(t.kv).load())[0]).toMatchObject({ os: "macos", version: "0.1.0", seenAt: 1_000_000 }));
    t.fleet.store.flush();
    expect(t.fleet.state.hosts[0]!.lastSeen).toBe(1_000_000);
    t.advanceNow(5_000);
    // leaving the screen stores it, and so does a connection that drops: iOS can end the app after either
    const stored = async () => (await new HostsStore(t.kv).load())[0]!.seenAt;
    t.fleet.setVisible(false);
    await vi.waitFor(async () => expect(await stored()).toBe(1_005_000));
    t.fleet.setVisible(true);
    t.last().drop();
    await vi.waitFor(async () => expect(await stored()).toBe(1_005_000));
    t.fleet.store.flush();
    expect(t.fleet.state.hosts[0]!.lastSeen).toBe(1_005_000);
  });

  it("keeps each pane's tab title for the next cold start, and drops them with the host", async () => {
    const t = await withHost();
    expect(t.fleet.state.paneTitles).toEqual({ [`${GW_KEY}:12`]: "rift", [`${GW_KEY}:13`]: "rift" });
    await vi.waitFor(async () => expect(await loadPaneTitles(t.kv)).toEqual(t.fleet.state.paneTitles));
    // a cold start: the title is there before any topology
    const again = new Fleet({ kv: t.kv, randomBytes: rng, platform: "ios", systemDeviceName: "x", notifier: { requestPermission: async () => true, notify: async () => undefined }, core: fakeCores().factory });
    await again.init();
    expect(again.state.hosts[0]!.windows).toEqual([]);
    expect(again.state.paneTitles[`${GW_KEY}:12`]).toBe("rift");
    again.shutdown();
    // a renamed tab replaces it; a pane that closed leaves the cache
    t.last().recv({ ...topology(1, [12]), windows: [{ ...topology(1, [12]).windows[0]!, tabs: [{ ...topology(1, [12]).windows[0]!.tabs[0]!, title: "orbit" }] }] });
    t.fleet.store.flush();
    expect(t.fleet.state.paneTitles).toEqual({ [`${GW_KEY}:12`]: "orbit" });
    await t.fleet.unpair(GW_KEY);
    expect(t.fleet.state.paneTitles).toEqual({});
    expect(await loadPaneTitles(t.kv)).toEqual({});
  });

  it("refreshPane asks the followed pane again, and only that one", async () => {
    const t = await withHost();
    const subs = () => t.last().sent.filter((m) => m.t === "subscribe").length;
    const before = subs();
    t.fleet.refreshPane(GW_KEY, 13);
    expect(subs()).toBe(before);
    t.fleet.refreshPane(GW_KEY, 12);
    expect(subs()).toBe(before + 1);
  });
});

describe("Fleet: prompt chip menus and diffs (feature chips)", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it("asks for a menu and settles with the matching answer only", async () => {
    const t = await withHost();
    const p = t.fleet.chipMenu(GW_KEY, 12, "dirs");
    const req = t.last().sent.at(-1) as { t: string; id: string; pane: number };
    expect(req).toMatchObject({ t: "dirs", pane: 12 });
    // an answer of another kind, or for another pane, with the same id is bad data
    t.last().recv({ t: "branches", id: req.id, pane: 12, current: "main", branches: ["main"], more: false });
    expect(await p).toEqual({ ok: false, message: "The computer's answer did not fit the request." });
    const q = t.fleet.chipMenu(GW_KEY, 12, "dirs");
    const id = (t.last().sent.at(-1) as { id: string }).id;
    const answer = { t: "dirs", id, pane: 12, cwd: "/r", parent: true, dirs: ["src"], more: false };
    t.last().recv(answer);
    expect(await q).toEqual({ ok: true, msg: answer });
  });

  it("a refused diff, a lost connection and silence each say why", async () => {
    const t = await withHost();
    const p = t.fleet.fileDiff(GW_KEY, 12, "a.rs", false);
    const req = t.last().sent.at(-1) as { t: string; id: string };
    expect(req).toMatchObject({ t: "diff", pane: 12, path: "a.rs", staged: false });
    t.last().recv({ t: "ack", id: req.id, ok: false, error: "no_block", message: "x" });
    expect(await p).toEqual({ ok: false, message: "This file is no longer changed." });
    const q = t.fleet.chipMenu(GW_KEY, 12, "changes");
    t.last().drop();
    expect(await q).toEqual({ ok: false, message: "Not connected to studio-mac." });
    vi.advanceTimersByTime(1_000);
    t.last().connect();
    t.last().recv(welcome());
    const r = t.fleet.chipMenu(GW_KEY, 12, "branches");
    vi.advanceTimersByTime(10_000);
    expect(await r).toEqual({ ok: false, message: "No answer from studio-mac." });
  });

  it("a diff answer for another file does not settle it", async () => {
    const t = await withHost();
    const p = t.fleet.fileDiff(GW_KEY, 12, "a.rs", true);
    const id = (t.last().sent.at(-1) as { id: string }).id;
    t.last().recv({ t: "diff", id, pane: 12, path: "b.rs", staged: true, binary: false, truncated: false, lines: [] });
    expect(await p).toEqual({ ok: false, message: "The computer's answer did not fit the request." });
  });
});

describe("Fleet answering a pane that waits (phone-first)", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  const menu: Waiting = {
    kind: "choice",
    prompt: "Do you want to make this edit to app.txt?",
    choices: ["Yes", "Yes, and switch to accept edits (shift+tab)", "No"],
    selected: 0,
    numbered: true,
    context: ["Edit file", " 1 -one", " 1 +ONE"],
  };
  /** The topology with pane 13 waiting for `waiting`. */
  const asking = (waiting: unknown) => {
    const t = topology();
    (t.windows[0]!.tabs[0]!.panes[1] as Record<string, unknown>).waiting = waiting;
    (t.windows[0]!.tabs[0]!.panes[1] as Record<string, unknown>).job = "claude";
    return t;
  };
  async function connected(permission: "operate" | "view" = "operate", features = ["text", "waiting", "complete"]) {
    const t = setup();
    await new HostsStore(t.kv).save(record({ permission }));
    await t.fleet.init();
    t.last().connect();
    t.last().recv(welcome(permission, features));
    t.last().recv(topology());
    t.fleet.store.flush();
    return t;
  }

  it("answers a numbered menu with arrows and Enter, then a reply after a pause and Enter", async () => {
    const t = await connected();
    t.last().recv(asking(menu));
    const p = t.fleet.answer(GW_KEY, 13, menu, { choice: 2, reply: "use lowercase" });
    expect(t.last().sent.at(-1)).toEqual({ t: "keys", id: "k1", pane: 13, keys: ["down", "down", "enter"] });
    t.last().recv({ t: "ack", id: "k1", ok: true });
    await vi.advanceTimersByTimeAsync(600);
    expect(t.last().sent.at(-1)).toEqual({ t: "text", id: "x2", pane: 13, text: "use lowercase" });
    t.last().recv({ t: "ack", id: "x2", ok: true });
    await vi.advanceTimersByTimeAsync(0);
    expect(t.last().sent.at(-1)).toEqual({ t: "keys", id: "k3", pane: 13, keys: ["enter"] });
    t.last().recv({ t: "ack", id: "k3", ok: true });
    expect(await p).toEqual({ ok: true });
  });

  it("answers an unnumbered menu with arrows from the selected entry, then Enter", async () => {
    const t = await connected();
    const trust = { ...menu, prompt: "Is this a project you trust?", choices: ["No, exit", "Yes, I trust this folder"], numbered: false, context: [] };
    t.last().recv(asking(trust));
    const p = t.fleet.answer(GW_KEY, 13, trust, { choice: 1 });
    expect(t.last().sent.at(-1)).toEqual({ t: "keys", id: "k1", pane: 13, keys: ["down", "enter"] });
    t.last().recv({ t: "ack", id: "k1", ok: true });
    expect(await p).toEqual({ ok: true });
  });

  it("the same question asked again after an answer is new again (its card's \"just now\")", async () => {
    const t = await connected();
    t.last().recv(asking(menu));
    t.fleet.store.flush();
    const first = t.fleet.waitingSince(GW_KEY, 13, menu);
    expect(first).not.toBeNull();
    t.advanceNow(9 * 60_000);
    // still asking: still the first time
    t.last().recv(asking(menu));
    expect(t.fleet.waitingSince(GW_KEY, 13, menu)).toBe(first);
    // answered, then asked again
    t.last().recv(topology());
    expect(t.fleet.waitingSince(GW_KEY, 13, menu)).toBeNull();
    t.last().recv(asking(menu));
    expect(t.fleet.waitingSince(GW_KEY, 13, menu)).toBe(first! + 9 * 60_000);
  });

  it("sends nothing to a question that changed, to a view-only device, or without text", async () => {
    const t = await connected();
    t.last().recv(asking({ ...menu, prompt: "Do you want to run rm -rf?" }));
    const before = t.last().sent.length;
    expect(await t.fleet.answer(GW_KEY, 13, menu, { choice: 0 })).toMatchObject({ ok: false, code: "answered" });
    expect(t.last().sent.length).toBe(before);

    const v = await connected("view");
    v.last().recv(asking(menu));
    expect(await v.fleet.answer(GW_KEY, 13, menu, { choice: 0 })).toMatchObject({ ok: false, code: "forbidden" });

    const old = await connected("operate", ["waiting"]);
    old.last().recv(asking(menu));
    expect(await old.fleet.answer(GW_KEY, 13, menu, { choice: 2, reply: "do this" })).toMatchObject({ ok: false, code: "unsupported" });
  });

  it("asks for completions only from a device that may operate; too large reads as too large to show", async () => {
    const v = await connected("view");
    const before = v.last().sent.length;
    expect(await v.fleet.complete(GW_KEY, 13, "ls ")).toEqual({ ok: false, message: "This device may only view this computer." });
    expect(v.last().sent.length).toBe(before);

    const t = await connected();
    const p = t.fleet.complete(GW_KEY, 13, "ls ");
    const sent = t.last().sent.at(-1) as { t: string; id: string };
    expect(sent.t).toBe("complete");
    t.last().recv({ t: "ack", id: sent.id, ok: false, error: "too_large", message: "" });
    expect(await p).toEqual({ ok: false, message: "Too large to show on the phone." });
  });

  it("types a password as text, then Enter, and keeps no copy", async () => {
    const t = await connected();
    const pw: Waiting = { kind: "password", prompt: "[sudo] password for me:", choices: [], selected: 0, numbered: false, context: [] };
    t.last().recv(asking(pw));
    const p = t.fleet.answer(GW_KEY, 13, pw, { text: "hunter2" });
    expect(t.last().sent.at(-1)).toEqual({ t: "text", id: "x1", pane: 13, text: "hunter2" });
    t.last().recv({ t: "ack", id: "x1", ok: true });
    await vi.advanceTimersByTimeAsync(0);
    t.last().recv({ t: "ack", id: "k2", ok: true });
    expect(await p).toEqual({ ok: true });
    t.fleet.store.flush();
    expect(JSON.stringify(t.fleet.state)).not.toContain("hunter2");
    expect(JSON.stringify([...t.kv.data.values()])).not.toContain("hunter2");
  });

  it("alerts once for a new question, with its own choices, Time Sensitive and 5 s late, never for one already there when it connected", async () => {
    const t = setup();
    await new HostsStore(t.kv).save(record());
    await t.fleet.init();
    t.last().connect();
    t.last().recv(welcome("operate", ["waiting"]));
    await t.fleet.updateSettings({ showCommandInNotification: true });
    // waiting when it connected: on Now, not an alert
    t.last().recv(asking({ ...menu, prompt: "Old question?" }));
    expect(t.notified).toHaveLength(0);
    t.last().recv(asking(menu));
    t.last().recv(asking(menu));
    await vi.advanceTimersByTimeAsync(0);
    expect(t.notified).toEqual([
      {
        title: "Claude Code is asking",
        subtitle: "studio-mac · rift · pane 2",
        body: menu.prompt,
        data: { host: GW_KEY, pane: 13, ask: questionKey(menu) },
        category: askCategory(menu, true),
        urgent: true,
        delayMs: ASK_QUIET_MS,
      },
    ]);
    expect(ASK_QUIET_MS).toBe(5_000);
    // a password is no menu: no actions (a tap opens it)
    t.last().recv(asking({ kind: "password", prompt: "Password:", choices: [], selected: 0, numbered: false, context: [] }));
    await vi.advanceTimersByTimeAsync(0);
    expect(t.notified.at(-1)).toMatchObject({ title: "claude needs a password", urgent: true });
    expect(t.notified.at(-1)).not.toHaveProperty("category");
    // the pane on screen: no alert
    t.fleet.setViewing({ host: GW_KEY, pane: 13 });
    t.last().recv(asking({ ...menu, prompt: "On screen?" }));
    await vi.advanceTimersByTimeAsync(0);
    expect(t.notified).toHaveLength(2);
    // with "Show the command" off: who asks and where, no question and no answers to pick
    await t.fleet.updateSettings({ showCommandInNotification: false });
    t.fleet.setViewing(null);
    t.last().recv(asking({ ...menu, prompt: "Run rm -rf build?" }));
    await vi.advanceTimersByTimeAsync(0);
    expect(t.notified).toHaveLength(3);
    expect(t.notified.at(-1)).toMatchObject({ title: "Claude Code is asking", subtitle: "rift · studio-mac", body: "", urgent: true });
    expect(t.notified.at(-1)).not.toHaveProperty("category");
  });

  it("a question answered here and asked again word for word alerts again, though the topology never changed", async () => {
    const t = await connected();
    t.last().recv(asking(menu));
    await vi.advanceTimersByTimeAsync(0);
    expect(t.notified).toHaveLength(1);
    const first = t.fleet.waitingSince(GW_KEY, 13, menu);
    t.advanceNow(10_000);
    const p = t.fleet.answer(GW_KEY, 13, menu, { choice: 0 });
    await vi.advanceTimersByTimeAsync(0);
    t.last().recv({ t: "ack", id: (t.last().sent.at(-1) as { id: string }).id, ok: true });
    expect(await p).toEqual({ ok: true });
    // the agent asks the same again at once: the desktop's topology is unchanged, so none is sent
    t.advanceNow(ANSWER_SETTLE_MS);
    await vi.advanceTimersByTimeAsync(ANSWER_SETTLE_MS);
    expect(t.notified).toHaveLength(2);
    expect(t.notified.at(-1)).toMatchObject({ data: { host: GW_KEY, pane: 13, ask: questionKey(menu) }, delayMs: ASK_QUIET_MS });
    // a new ask: its age starts again
    expect(t.fleet.waitingSince(GW_KEY, 13, menu)).toBeGreaterThan(first!);
  });

  it("a question answered here that goes within the settle time alerts nothing more", async () => {
    const t = await connected();
    t.last().recv(asking(menu));
    await vi.advanceTimersByTimeAsync(0);
    const p = t.fleet.answer(GW_KEY, 13, menu, { choice: 0 });
    await vi.advanceTimersByTimeAsync(0);
    t.last().recv({ t: "ack", id: (t.last().sent.at(-1) as { id: string }).id, ok: true });
    await p;
    // a topology from before the answer landed still shows it, then the one without it
    t.last().recv(asking(menu));
    t.advanceNow(500);
    await vi.advanceTimersByTimeAsync(500);
    t.last().recv(topology());
    t.advanceNow(ANSWER_SETTLE_MS * 2);
    await vi.advanceTimersByTimeAsync(ANSWER_SETTLE_MS * 2);
    expect(t.notified).toHaveLength(1);
  });

  it("an alert's choice picks that entry once the pane still asks it", async () => {
    const t = await connected();
    t.last().recv(asking(menu));
    const p = t.fleet.answerFromAlert(GW_KEY, 13, questionKey(menu), 2);
    await vi.advanceTimersByTimeAsync(0);
    expect(t.last().sent.at(-1)).toEqual({ t: "keys", id: "k1", pane: 13, keys: ["down", "down", "enter"] });
    t.last().recv({ t: "ack", id: "k1", ok: true });
    expect(await p).toEqual({ ok: true });
    // moved on meanwhile: nothing sent, after the wait
    const sent = t.last().sent.length;
    const q = t.fleet.answerFromAlert(GW_KEY, 13, "Another question?", 0, undefined, 1000);
    await vi.advanceTimersByTimeAsync(1500);
    expect(await q).toMatchObject({ ok: false, code: "answered" });
    expect(t.last().sent.length).toBe(sent);
  });

  it("an alert's explain choice sends the reply typed into the alert after it; an empty one sends the choice alone", async () => {
    const t = await connected();
    t.last().recv(asking(menu));
    const p = t.fleet.answerFromAlert(GW_KEY, 13, questionKey(menu), 2, "use lowercase");
    await vi.advanceTimersByTimeAsync(0);
    expect(t.last().sent.at(-1)).toEqual({ t: "keys", id: "k1", pane: 13, keys: ["down", "down", "enter"] });
    t.last().recv({ t: "ack", id: "k1", ok: true });
    await vi.advanceTimersByTimeAsync(600);
    expect(t.last().sent.at(-1)).toEqual({ t: "text", id: "x2", pane: 13, text: "use lowercase" });
    t.last().recv({ t: "ack", id: "x2", ok: true });
    await vi.advanceTimersByTimeAsync(0);
    expect(t.last().sent.at(-1)).toEqual({ t: "keys", id: "k3", pane: 13, keys: ["enter"] });
    t.last().recv({ t: "ack", id: "k3", ok: true });
    expect(await p).toEqual({ ok: true });

    const e = await connected();
    e.last().recv(asking(menu));
    const q = e.fleet.answerFromAlert(GW_KEY, 13, questionKey(menu), 2, "");
    await vi.advanceTimersByTimeAsync(0);
    expect(e.last().sent.at(-1)).toEqual({ t: "keys", id: "k1", pane: 13, keys: ["down", "down", "enter"] });
    e.last().recv({ t: "ack", id: "k1", ok: true });
    await vi.advanceTimersByTimeAsync(1000);
    expect(await q).toEqual({ ok: true });
    expect(e.last().sent.filter((m) => (m as { t: string }).t === "text")).toEqual([]);
  });

  it("an alert's choice answers only the question it showed: the same wording about other lines is another", async () => {
    const t = await connected();
    t.last().recv(asking({ ...menu, context: ["Edit file", " 1 -two", " 1 +TWO"] }));
    const sent = t.last().sent.length;
    const p = t.fleet.answerFromAlert(GW_KEY, 13, questionKey(menu), 0, undefined, 1000);
    await vi.advanceTimersByTimeAsync(1500);
    expect(await p).toMatchObject({ ok: false, code: "answered" });
    expect(t.last().sent.length).toBe(sent);
  });

  it("takes an alert back once its question went (answered at the desk within the quiet 5 s), and gives a view-only device no actions", async () => {
    const t = await connected();
    t.last().recv(asking(menu));
    await vi.advanceTimersByTimeAsync(0);
    expect(t.notified).toHaveLength(1);
    expect(t.dismissed).toEqual([]);
    await vi.advanceTimersByTimeAsync(2_000);
    t.last().recv(topology());
    await vi.advanceTimersByTimeAsync(0);
    expect(t.dismissed).toEqual([{ host: GW_KEY, pane: 13, ask: questionKey(menu) }]);

    const v = await connected("view");
    v.last().recv(asking(menu));
    await vi.advanceTimersByTimeAsync(0);
    expect(v.notified.at(-1)).toMatchObject({ urgent: true, delayMs: ASK_QUIET_MS });
    expect(v.notified.at(-1)).not.toHaveProperty("category");
  });

  it("plans from the menu as it is now: an unnumbered menu whose selection moved", async () => {
    const t = await connected();
    const trust = { ...menu, prompt: "Is this a project you trust?", choices: ["No, exit", "Yes, I trust this folder"], numbered: false, context: [] };
    // asked with "No, exit" selected; the user moved to "Yes" on the computer since
    t.last().recv(asking({ ...trust, selected: 1 }));
    const p = t.fleet.answer(GW_KEY, 13, trust, { choice: 1 });
    expect(t.last().sent.at(-1)).toEqual({ t: "keys", id: "k1", pane: 13, keys: ["enter"] });
    t.last().recv({ t: "ack", id: "k1", ok: true });
    expect(await p).toEqual({ ok: true });
  });

  it("checks every text before the first step goes out", async () => {
    const t = await connected();
    t.last().recv(asking(menu));
    const before = t.last().sent.length;
    expect(await t.fleet.answer(GW_KEY, 13, menu, { choice: 2, reply: "x".repeat(MAX_TEXT_BYTES + 1) })).toMatchObject({
      ok: false,
      code: "too_large",
    });
    expect(await t.fleet.answer(GW_KEY, 13, menu, { choice: 2, reply: "a\u001bb" })).toMatchObject({ ok: false, code: "bad_request" });
    // the digit "3" would have gone out first
    expect(t.last().sent.length).toBe(before);
  });

  it("sends one answer per pane at a time: a second tap sends nothing", async () => {
    const t = await connected();
    t.last().recv(asking(menu));
    const p = t.fleet.answer(GW_KEY, 13, menu, { choice: 0 });
    const sent = t.last().sent.length;
    expect(await t.fleet.answer(GW_KEY, 13, menu, { choice: 0 })).toMatchObject({ ok: false, code: "busy" });
    expect(t.last().sent.length).toBe(sent);
    t.last().recv({ t: "ack", id: "k1", ok: true });
    expect(await p).toEqual({ ok: true });
    // done: the pane takes an answer again
    const q = t.fleet.answer(GW_KEY, 13, menu, { choice: 0 });
    expect(t.last().sent.at(-1)).toMatchObject({ t: "keys", keys: ["enter"] });
    t.last().recv({ t: "ack", id: "k2", ok: true });
    expect(await q).toEqual({ ok: true });
  });

  it("a view-only device sends no command, keys or text", async () => {
    const v = await connected("view");
    const before = v.last().sent.length;
    for (const r of [v.fleet.run(GW_KEY, 12, "ls"), v.fleet.sendKeys(GW_KEY, 12, ["ctrl+c"]), v.fleet.sendText(GW_KEY, 12, "y")])
      expect(await r).toMatchObject({ ok: false, code: "forbidden" });
    expect(v.last().sent.length).toBe(before);
  });

  it("a pane screen that goes clears the pane on screen only while it is still the one", async () => {
    const t = await connected();
    t.fleet.setViewing({ host: GW_KEY, pane: 13 });
    // the pager put pane 12 on screen before pane 13's screen went
    t.fleet.setViewing({ host: GW_KEY, pane: 12 });
    t.fleet.leaveViewing(GW_KEY, 13);
    expect(t.fleet.isViewing(GW_KEY, 12)).toBe(true);
    t.fleet.leaveViewing(GW_KEY, 12);
    expect(t.fleet.isViewing(GW_KEY, 12)).toBe(false);
  });

  it("asks the computer for completions with a UTF-8 cursor", async () => {
    const t = await connected();
    const p = t.fleet.complete(GW_KEY, 12, "ls é");
    expect(t.last().sent.at(-1)).toEqual({ t: "complete", id: "c1", pane: 12, line: "ls é", cursor: 5 });
    t.last().recv({ t: "complete", id: "c1", pane: 12, items: [{ text: "ls éa", kind: "path" }], history: [], more: false });
    expect(await p).toMatchObject({ ok: true, msg: { items: [{ text: "ls éa" }] } });
    const old = await connected("operate", ["text"]);
    expect(await old.fleet.complete(GW_KEY, 12, "ls")).toMatchObject({ ok: false });
  });
});

describe("describeCode busy", () => {
  it("keeps a refusal's own reason; only a running pane gets the running sentence", () => {
    const running = "This pane is running a command. Commands only run at a prompt; the command line sends text to the program.";
    expect(describeCode("busy", "Mac", "pane 12 is running a command")).toBe(running);
    expect(describeCode("busy", "Mac", "")).toBe(running);
    expect(describeCode("busy", "Mac", "the program takes one line at a time")).toBe("The program takes one line at a time.");
    expect(describeCode("busy", "Mac", "pane 3 is at its prompt; send the command with run")).toBe("This pane is at its prompt; send the command with run.");
  });
});
