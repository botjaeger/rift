import { describe, expect, it } from "vitest";
import { NO_ANSWER, type ConnState, type PathStatus } from "../src/protocol/client";
import type { Endpoint } from "../src/protocol/relay";
import { asSentence, pageLoaded, paneLoad, paneSteps, screenTime, SLOW_MS, type PaneLoadInput } from "../src/ui/paneLoad";

const LAN: Endpoint = { kind: "lan", address: "192.168.0.149:7878" };
const RELAY: Endpoint = { kind: "relay", url: "wss://rift-relay.playhaws.com" };
const path = (p: Endpoint, extra: Partial<PathStatus> = {}): PathStatus => ({
  path: p,
  state: "idle",
  error: null,
  waitedMs: null,
  latencyMs: null,
  reached: false,
  ...extra,
});
const conn = (extra: Partial<ConnState> = {}): ConnState => ({
  status: "open",
  attempt: 0,
  retryInMs: null,
  error: null,
  failure: null,
  address: null,
  path: null,
  paths: [path(LAN), path(RELAY)],
  since: null,
  retryAt: null,
  closing: null,
  ...extra,
});

const T0 = 1_000_000;
const input = (extra: Partial<PaneLoadInput> = {}): PaneLoadInput => ({
  conn: conn(),
  now: T0 + 3_000,
  waitingSince: T0,
  hostName: "Sam’s MacBook Pro",
  view: "blocks",
  loaded: false,
  heldSince: null,
  ...extra,
});

const reaching = conn({
  status: "connecting",
  path: RELAY,
  since: T0,
  paths: [path(LAN, { state: "failed", error: NO_ANSWER, waitedMs: 1_500 }), path(RELAY, { state: "trying" })],
});
const connectedRelay = conn({ path: RELAY, paths: [path(LAN), path(RELAY, { state: "ok", latencyMs: 84 })] });
const unregistered = conn({
  status: "closed",
  retryInMs: 8_000,
  retryAt: T0 + 3_000 + 8_000,
  path: RELAY,
  paths: [
    path(LAN, { state: "failed", error: NO_ANSWER }),
    path(RELAY, { state: "failed", error: "the gateway did not answer", reached: true }),
  ],
});

const KEEP = "Your programs keep running there.";
const from = (at: number) => `This is the screen from ${screenTime(at)}.`;

describe("paneLoad: the one line under the last screen (the UxReconnect board)", () => {
  it("dropped mid-session: Reconnecting to the computer · try 2 of 5, what is known, the screen's time, Try again", () => {
    const retry2 = conn({ status: "closed", attempt: 1, retryInMs: 4_000, retryAt: T0 + 7_000 });
    const l = paneLoad(input({ conn: retry2, view: "screen", heldSince: T0 - 60_000 }));
    expect(l).toEqual({
      held: true,
      banner: { title: "Reconnecting to Sam’s MacBook Pro", suffix: "try 2 of 5", detail: `${KEEP} ${from(T0 - 60_000)}`, tone: "busy", action: "Try again" },
    });
    // the try being made counts the same way, never past 5
    expect(paneLoad(input({ conn: conn({ status: "connecting", attempt: 1 }), heldSince: T0 })).banner!.suffix).toBe("try 2 of 5");
    expect(paneLoad(input({ conn: conn({ status: "closed", attempt: 9, retryInMs: 1 }), heldSince: T0 })).banner!.suffix).toBe("try 5 of 5");
  });

  it("retrying stays quiet: no failure reason on the screen (it is in Connection)", () => {
    const l = paneLoad(input({ conn: unregistered, view: "screen", heldSince: T0 }));
    expect(l.banner).toMatchObject({ title: "Reconnecting to Sam’s MacBook Pro", suffix: "try 1 of 5", tone: "busy" });
    expect(JSON.stringify(l)).not.toMatch(/registered|gateway|Can’t/);
  });

  it("a first try says Connecting, with no count; with something shown it says Reconnecting", () => {
    expect(paneLoad(input({ conn: reaching })).banner).toMatchObject({ title: "Connecting to Sam’s MacBook Pro", suffix: "", detail: KEEP, action: "Try again" });
    expect(paneLoad(input({ conn: reaching, view: "screen", heldSince: T0 })).banner).toMatchObject({ title: "Reconnecting to Sam’s MacBook Pro", suffix: "" });
  });

  it("failed: the line turns to Can’t reach, says why where it is known, and Try again stays the one action", () => {
    const gaveUp = paneLoad(input({ conn: conn({ status: "failed", failure: "gave_up", attempt: 5 }), view: "screen", heldSince: T0 }));
    expect(gaveUp.banner).toEqual({ title: "Can’t reach Sam’s MacBook Pro", suffix: "", detail: `Rift stopped after 5 tries. ${KEEP} ${from(T0)}`, tone: "bad", action: "Try again" });
    expect(paneLoad(input({ conn: conn({ status: "failed", failure: "gave_up", attempt: 1 }) })).banner!.detail).toBe(`Rift stopped trying. ${KEEP}`);
    // sweep C2, class "A refusal shown as unreachable": another key or version is a refusal, never "Can’t reach", no Try again
    const other = paneLoad(input({ conn: conn({ status: "failed", failure: "key_mismatch" }) }));
    expect(other.banner).toMatchObject({ title: "Can’t connect to Sam’s MacBook Pro", tone: "bad", action: null });
    expect(other.banner!.detail).toBe("A different computer answered at this address (its key does not match). Not connected.");
    expect(paneLoad(input({ conn: conn({ status: "failed", failure: "version" }) })).banner).toMatchObject({ title: "Can’t connect to Sam’s MacBook Pro", action: null });
    const off = paneLoad(input({ conn: conn({ status: "failed", failure: "remote_off" }) }));
    expect(off.banner).toMatchObject({ title: "Remote access is off on Sam’s MacBook Pro", detail: "Turn it on in Rift there (Settings › Remote access), then tap Try again.", tone: "quiet", action: "Try again" });
    const quit = paneLoad(input({ conn: conn({ status: "failed", failure: "host_quit" }) }));
    expect(quit.banner).toMatchObject({ title: "Rift quit on Sam’s MacBook Pro", detail: "Open Rift there, then tap Try again.", tone: "quiet", action: "Try again" });
  });

  it("no Try again where another try cannot help: refused, updating, no network", () => {
    expect(paneLoad(input({ conn: conn({ status: "failed", failure: "auth" }) })).banner).toMatchObject({ title: "Can’t open this pane", action: null });
    const closing = { reason: "update" as const, backInS: 60, at: T0 };
    const upd = paneLoad(input({ conn: conn({ status: "closed", retryInMs: 3000, retryAt: T0 + 6000, closing }), heldSince: T0, view: "screen" }));
    expect(upd).toEqual({
      held: true,
      banner: { title: "Sam’s MacBook Pro is updating Rift", suffix: "", detail: `Back in about a minute. Nothing is wrong. Your tabs come back by themselves. ${from(T0)}`, tone: "busy", action: null },
    });
    expect(JSON.stringify(paneLoad(input({ conn: conn({ status: "connecting", closing }) })))).not.toMatch(/try \d|Can’t/);
    expect(paneLoad(input({ conn: conn({ status: "offline" }), heldSince: T0, view: "screen" })).banner).toEqual({
      title: "Offline · this phone has no network",
      suffix: "",
      detail: `Rift reconnects as soon as it is back. ${from(T0)}`,
      tone: "quiet",
      action: null,
    });
  });

  it("opening while connected is silent (the last screen shows, dimmed) until it takes too long", () => {
    expect(paneLoad(input({ conn: connectedRelay, view: "screen", heldSince: T0 }))).toEqual({ banner: null, held: true });
    expect(paneLoad(input({ conn: connectedRelay }))).toEqual({ banner: null, held: false });
    const slow = paneLoad(input({ conn: connectedRelay, now: T0 + SLOW_MS, view: "screen", heldSince: T0 }));
    expect(slow.banner).toMatchObject({ title: "Taking longer than usual", action: "Try again" });
    expect(slow.banner!.detail).toBe(`Sam’s MacBook Pro is connected but has not sent this pane yet. ${from(T0)}`);
    // counted from the later of the page opening and the connection starting
    expect(paneLoad(input({ conn: { ...connectedRelay, since: T0 + 10_000 }, now: T0 + SLOW_MS })).banner).toBeNull();
  });

  it("blocks held in memory say their time as blocks", () => {
    expect(paneLoad(input({ conn: reaching, heldSince: T0 })).banner!.detail).toBe(`${KEEP} These blocks are from ${screenTime(T0)}.`);
  });

  it("an open, loaded pane shows nothing; a connection held in the background says Not connected with Try again", () => {
    expect(paneLoad(input({ conn: connectedRelay, loaded: true, heldSince: T0 }))).toEqual({ banner: null, held: false });
    expect(paneLoad(input({ conn: conn({ status: "closed" }) })).banner).toMatchObject({ title: "Not connected to Sam’s MacBook Pro", action: "Try again" });
  });

  it("states a reason as a sentence, whatever its shape", () => {
    expect(asSentence("connection error")).toBe("Connection error.");
    expect(asSentence("Could not reach the computer.")).toBe("Could not reach the computer.");
    expect(asSentence("  ")).toBe("");
  });
});

describe("paneSteps: the pane's steps, now in Connection", () => {
  const steps = (extra: Partial<Parameters<typeof paneSteps>[0]> = {}) =>
    paneSteps({ conn: conn(), now: T0 + 3_000, hostName: "Sam’s MacBook Pro", view: "blocks", paneKnown: true, loaded: false, ...extra });
  it("reaching: the first step current with what is tried, the rest to do", () => {
    expect(steps({ conn: reaching })).toEqual({
      hint: null,
      steps: [
        { tone: "now", mark: "◌", label: "Reach Sam’s MacBook Pro", note: "Not on this network · through the relay" },
        { tone: "todo", mark: "○", label: "Open this pane", note: "" },
        { tone: "todo", mark: "○", label: "Load its blocks", note: "" },
      ],
    });
  });
  it("connected: reached ✓, opened ✓, the screen loading; the tab list awaited first", () => {
    // the ConnectionLoading board: the step keeps its name, what it does now is its note
    expect(steps({ conn: connectedRelay, view: "screen" }).steps.map((s) => [s.tone, s.label, s.note])).toEqual([
      ["done", "Reached Sam’s MacBook Pro through the relay", ""],
      ["done", "Opened this pane", ""],
      ["now", "Get the screen", "Loading the screen…"],
    ]);
    expect(steps({ conn: connectedRelay, view: "blocks" }).steps[2]).toMatchObject({ tone: "now", label: "Load its blocks", note: "Loading the pane’s blocks…" });
    const unknown = steps({ conn: connectedRelay, paneKnown: false }).steps;
    expect(unknown[1]).toMatchObject({ tone: "now", note: "Waiting for the computer’s tab list" });
    expect(unknown[2]!.tone).toBe("todo");
  });
  it("retrying: the round and the reason in full with what happens next", () => {
    const r = steps({ conn: unregistered });
    expect(r.steps[0]).toEqual({ tone: "now", mark: "◌", label: "Reach Sam’s MacBook Pro", note: "Retry 1 of 5 in 8 s" });
    expect(r.hint).toBe("The relay answered, but your computer is not registered there. Rift retries 5 times, then stops and waits for you.");
  });
  it("gave up: the ✕ step with why, then the two it never got to (ConnectionGaveUp); Rift quit: the ✕ step alone (ConnectionQuit)", () => {
    expect(steps({ conn: conn({ status: "failed", failure: "gave_up", attempt: 5 }), view: "screen" }).steps.map((s) => [s.tone, s.label, s.note ?? ""])).toEqual([
      ["bad", "Reach Sam’s MacBook Pro", "No answer after 5 retries"],
      ["todo", "Open this pane", ""],
      ["todo", "Get the screen", ""],
    ]);
    const quit = steps({ conn: conn({ status: "failed", failure: "host_quit" }) });
    expect(quit.steps).toHaveLength(1);
    expect(quit.hint).toBe("Open Rift on the computer, then tap Try again.");
  });
  it("offline: one step waiting for a network, nothing after it (the ConnectionOffline board)", () => {
    const off = steps({ conn: conn({ status: "offline" }) });
    expect(off.steps.map((s) => [s.tone, s.label, s.note])).toEqual([["now", "Reach Sam’s MacBook Pro", "Waiting for a network"]]);
    expect(off.hint).toBe("Rift reconnects as soon as this phone is back online.");
  });
});

describe("pageLoaded", () => {
  const screen = { fullScreen: true, blocks: true, screen: true, streamEnd: null, welcomed: true, streams: true } as const;
  it("the blocks view waits for the blocks only", () => {
    expect(pageLoaded({ ...screen, fullScreen: false, blocks: false })).toBe(false);
    expect(pageLoaded({ ...screen, fullScreen: false, screen: false, streamEnd: "denied" })).toBe(true);
  });
  it("a screen the computer refused since is no screen: the card and its Try again show", () => {
    expect(pageLoaded(screen)).toBe(true);
    expect(pageLoaded({ ...screen, streamEnd: "denied" })).toBe(false);
    expect(pageLoaded({ ...screen, streamEnd: "gone" })).toBe(true);
  });
  it("a computer without the stream has no screen to wait for (its update note)", () => {
    expect(pageLoaded({ ...screen, screen: false, streams: false })).toBe(true);
    expect(pageLoaded({ ...screen, screen: false, streams: false, welcomed: false })).toBe(false);
  });
});
