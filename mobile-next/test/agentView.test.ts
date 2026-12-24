import { readFileSync } from "node:fs";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  answerView,
  askView,
  drawn,
  endsPane,
  endView,
  inputPane,
  keepsPicture,
  leaveView,
  messageWay,
  nothingTyped,
  ownsScreen,
  silentView,
  sizesView,
  startView,
  VIEW_AGAIN_MS,
  VIEW_ANSWER_MS,
  VIEW_ENDS_MS,
  viewRow,
  wantsView,
  type AgentView,
} from "../src/agentView";
import { ANSWER_SETTLE_MS, Fleet, STREAM_RETRY_MS } from "../src/fleet";
import { toBase64Url } from "../src/noise/bytes";
import { MAX_UPLOAD_MESSAGE_BYTES, type Waiting } from "../src/protocol/types";
import { HostsStore, MemoryStore } from "../src/stores";
import { fakeCores, FAKE_RETRY_MS } from "./helpers/core";
import { gatewayKey, rng } from "./helpers/gateway";

// The agent view (docs/remote-protocol.md, feature `views`): the decisions, then the fleet against the
// messages of the protocol's own fixtures.
const fixture = <T>(name: string): T => JSON.parse(readFileSync(new URL(`../../crates/rift-remote/fixtures/${name}.json`, import.meta.url), "utf8")) as T;
const ASK = fixture<{ t: "view"; pane: number; cols: number; rows: number }>("client/view");
const UNVIEW = fixture<{ t: "unview"; pane: number }>("client/unview");
const SAY = fixture<{ t: "say"; id: string; pane: number; text: string }>("client/say");
const FEED = fixture<{ t: "view"; pane: number; view: number; kind: "feed" }>("server/view");
const PROGRAM = fixture<{ t: "view"; pane: number; view: number; kind: "program" }>("server/view-program");
const NONE = fixture<{ t: "view"; pane: number; kind: "none" }>("server/view-none");
const PANE = ASK.pane;
const SIZE = { cols: ASK.cols, rows: ASK.rows };

describe("the agent view's decisions", () => {
  const off = leaveView(PANE);
  const asking = startView(true, PANE);
  const feed = answerView(asking, FEED, PANE);
  const program = answerView(asking, PROGRAM, PANE);
  const none = answerView(asking, NONE, PANE);

  it("is wanted for a coding agent on a computer with views, unless the user chose Screen", () => {
    expect(wantsView({ views: true, agent: true, screen: false })).toBe(true);
    expect(wantsView({ views: false, agent: true, screen: false })).toBe(false);
    expect(wantsView({ views: true, agent: false, screen: false })).toBe(false);
    expect(wantsView({ views: true, agent: true, screen: true })).toBe(false);
    expect(wantsView({ views: true, agent: null, screen: false })).toBeNull();
    expect(wantsView({ views: false, agent: null, screen: false })).toBe(false);
  });
  it("a pane opens on nothing while its view may come, and on its own screen when none will", () => {
    expect(startView(true, PANE)).toEqual({ phase: "asking", id: null, stream: null });
    expect(startView(null, PANE)).toEqual({ phase: "asking", id: null, stream: null });
    expect(startView(false, PANE)).toEqual({ phase: "off", id: null, stream: PANE });
  });
  it("the answer says what is streamed; one after the user left changes nothing", () => {
    expect(feed).toEqual({ phase: "feed", id: FEED.view, stream: FEED.view });
    expect(program).toEqual({ phase: "program", id: PROGRAM.view, stream: PROGRAM.view });
    expect(none).toEqual({ phase: "none", id: null, stream: PANE });
    expect(answerView(off, FEED, PANE)).toBe(off);
  });
  it("asking again keeps what shows, and an open view open", () => {
    expect(askView(none)).toEqual({ phase: "asking", id: null, stream: PANE });
    expect(askView(feed)).toBe(feed);
  });
  it("silence is the pane's own screen, never for a pane that asks nothing", () => {
    expect(silentView(asking, PANE)).toEqual(none);
    expect(silentView(off, PANE)).toBe(off);
  });
  it("the end of a view's stream is not the end of the pane", () => {
    expect(endView(feed, FEED.view)).toEqual({ phase: "asking", id: null, stream: FEED.view });
    expect(endView(feed, PROGRAM.view)).toBe(feed);
    expect(endView(off, PANE)).toBe(off);
    expect(endsPane(off, PANE, PANE)).toBe(true);
    expect(endsPane(none, PANE, PANE)).toBe(true);
    expect(endsPane(feed, PANE, PANE)).toBe(false);
    expect(endsPane(off, PANE, FEED.view)).toBe(false);
  });
  it("only the pane's own screen is sized and taken by this phone", () => {
    expect([undefined, off, none, asking, feed, program].map(ownsScreen)).toEqual([true, true, true, false, false, false]);
    expect([undefined, off, none, asking, feed, program].map(sizesView)).toEqual([false, false, true, true, true, true]);
  });
  it("input goes to the pane, a program's to its view; a feed takes no click and no scroll", () => {
    const to = (v: AgentView | undefined) => [inputPane(v, PANE, "type"), inputPane(v, PANE, "point")];
    expect(to(undefined)).toEqual([PANE, PANE]);
    expect(to(off)).toEqual([PANE, PANE]);
    expect(to(none)).toEqual([PANE, PANE]);
    expect(to(feed)).toEqual([PANE, null]);
    expect(to(program)).toEqual([PROGRAM.view, PROGRAM.view]);
    // the ended view's last picture
    expect(to(endView(program, PROGRAM.view))).toEqual([PANE, null]);
  });
  it("the menu names what it changes to", () => {
    expect(viewRow(feed, PANE)).toBe("Screen");
    expect(viewRow(asking, PANE)).toBe("Screen");
    expect(viewRow(off, PANE)).toBe("Agent view");
    expect(viewRow(none, PANE)).toBe("Agent view");
    expect(viewRow(askView(none), PANE)).toBe("Agent view");
  });
  it("a message is said to an agent, and typed where it answers a menu, goes with an attachment, or into a program", () => {
    const way = (o: Partial<Parameters<typeof messageWay>[0]>) => messageWay({ views: true, agent: true, phase: "feed", asks: null, attachment: false, enter: true, ...o });
    expect(way({})).toBe("say");
    for (const phase of ["none", "off", "asking"] as const) expect(way({ phase }), phase).toBe("sayElseType");
    expect(way({ phase: "program" })).toBe("type");
    for (const phase of ["feed", "none", "off", "asking", "program"] as const) {
      for (const asks of ["choice", "password"] as const) expect(way({ phase, asks }), `${phase} ${asks}`).toBe("answer");
      // an older computer and a shell (sudo) too: no message that waited answers those
      expect(way({ phase, asks: "password", views: false, agent: false, enter: false }), phase).toBe("answer");
      expect(way({ phase, attachment: true }), phase).toBe("type");
      expect(way({ phase, enter: false }), phase).toBe("type");
      expect(way({ phase, views: false }), phase).toBe("type");
      expect(way({ phase, agent: false }), phase).toBe("type");
    }
    // "needs your input" is answered in the agent's box: a draft there stays, and it can be typed
    expect(way({ asks: "input" })).toBe("sayElseType");
    expect(way({ asks: "input", phase: "none" })).toBe("sayElseType");
  });
  it("the refusals after which a message is typed are the computer's own words, told before it typed", () => {
    const rust = (p: string) => readFileSync(new URL(`../../crates/${p}`, import.meta.url), "utf8");
    const say = rust("rift-terminal/src/app/say.rs");
    const words = Object.fromEntries([...say.matchAll(/^const ([A-Z_]+): &str = "([^"]+)";$/gm)].map((m) => [m[1]!, m[2]!]));
    // each refusal of say.rs, so a new one is decided here too
    expect(Object.fromEntries(Object.entries(words).map(([k, w]) => [k, nothingTyped(w)]))).toEqual({
      NO_AGENT: false, QUESTION: false, DRAFT: false, UNREAD: true, NO_PASTE: true, NOT_ALLOWED: false, KEPT: false,
    });
    // the gateway's sentence for NO_AGENT
    const server = rust("rift-remote/src/server.rs");
    const none = /format!\("(no coding agent runs in pane \{pane\})"\)/.exec(server.slice(server.indexOf("\nfn say<S: Source>(")))![1]!;
    expect(nothingTyped(none.replace("{pane}", "12"))).toBe(true);
    // none of them can come between the paste and its Enter
    const a = say.indexOf("if let Step::Enter(_) = say.step {");
    const typed = say.slice(a, say.indexOf("return Ok(Some(now + STASH_POLL));", a));
    expect(typed).toContain("QUESTION");
    expect(typed).not.toMatch(/UNREAD|NO_PASTE|NO_AGENT/);
  });
  it("the last picture stays over each new stream, but the first of a pane's own screen", () => {
    expect(keepsPicture(undefined, PANE, PANE)).toBe(false);
    expect(keepsPicture(undefined, FEED.view, PANE)).toBe(true);
    expect(keepsPicture(PANE, FEED.view, PANE)).toBe(true);
    expect(keepsPicture(FEED.view, PANE, PANE)).toBe(true);
    expect(keepsPicture(FEED.view, FEED.view, PANE)).toBe(false);
    expect(drawn(" \n\t\n")).toBe(false);
    expect(drawn("\n> hi")).toBe(true);
  });
});

const GW = gatewayKey();
const KEY = toBase64Url(GW.publicKey);
const ALL = ["stream", "text", "paste", "mouse", "scroll", "fit", "owner", "waiting", "views"];

type Job = { job: string | null; waiting?: unknown };
const topology = (job: string | null = "claude", extra: Omit<Job, "job"> = {}, panes = [PANE, 13]) => ({
  t: "topology",
  windows: [{ pid: 1, tabs: [{ index: 0, title: "rift", active: true, panes: panes.map((id) => ({ id, active: id === PANE, cwd: "/r", job, last_command: null, last_exit: null, ...extra })) }] }],
});

async function start(permission: "operate" | "view" = "operate", features = ALL, job: string | null = "claude", up = true) {
  let now = 1_000_000;
  const cores = fakeCores(() => now);
  const kv = new MemoryStore();
  await new HostsStore(kv).save({ key: KEY, name: "studio-mac", addresses: ["10.0.0.5:7878"], permission, pairedAt: "2026-10-12T10:00:00.000Z" });
  const fleet = new Fleet({ kv, randomBytes: rng, platform: "ios", systemDeviceName: "phone", notifier: { requestPermission: async () => true, notify: async () => {}, dismissAsk: async () => {} }, now: () => now, core: cores.factory });
  await fleet.init();
  const last = () => cores.sessions.at(-1)!;
  const welcome = (f = features) => last().recv({ t: "welcome", v: 2, host: "studio-mac", os: "macos", version: "0.1.0", device: "d1", permission, features: f });
  if (up) {
    last().connect();
    welcome();
    last().recv(topology(job));
  }
  const t = {
    fleet,
    last,
    welcome,
    core: () => cores.cores.at(-1)!,
    recv: (msg: unknown) => last().recv(msg),
    /** What went out of these types, on this connection. */
    sent: (...types: string[]) => last().sent.filter((m) => types.includes((m as { t: string }).t)) as unknown as Record<string, unknown>[],
    streamed: () => cores.cores.at(-1)!.followed.at(-1),
    view: () => fleet.state.pane!.view,
    pane: () => fleet.state.pane!,
    /** Time for the timers and the fleet's clock. */
    pass: (ms: number) => {
      now += ms;
      vi.advanceTimersByTime(ms);
    },
    ack: (type: string, extra: object = { ok: true }) => last().recv({ t: "ack", id: t.sent(type).at(-1)!.id, ...extra }),
  };
  return t;
}
/** The pane open and its size counted: `view` went out. */
async function opened(...args: Parameters<typeof start>) {
  const t = await start(...args);
  t.fleet.openPane(KEY, PANE);
  t.fleet.setViewSize(KEY, PANE, SIZE);
  return t;
}
async function shown(msg: unknown, ...args: Parameters<typeof start>) {
  const t = await opened(...args);
  t.recv(msg);
  return t;
}
const gone = (pane: number) => ({ t: "stream_end", pane, reason: "gone" });

describe("the agent view on the fleet", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it("a coding agent's pane asks for its view at the phone's size, and streams it, never the pane before", async () => {
    const t = await opened();
    expect(t.sent("view")).toEqual([ASK]);
    expect(t.streamed()).toBeNull();
    expect(t.view().phase).toBe("asking");
    t.recv(FEED);
    expect(t.streamed()).toBe(FEED.view);
    expect(t.core().followed).not.toContain(PANE);
    expect(t.view()).toEqual({ phase: "feed", id: FEED.view, stream: FEED.view });
    t.pass(VIEW_ANSWER_MS * 2);
    expect(t.view().phase).toBe("feed");
  });
  it("the next pane asks at once with the size known", async () => {
    const t = await shown(FEED);
    t.fleet.openPane(KEY, 13);
    expect(t.sent("view").at(-1)).toEqual({ ...ASK, pane: 13 });
    // the left one keeps its 30 s, also when no pane follows it
    t.fleet.closePane(KEY, 13);
    t.fleet.openPane(KEY, 13);
    expect(t.sent("unview")).toEqual([]);
    // an answer for the pane that was left
    t.recv({ ...FEED, view: 7 });
    expect(t.view().id).toBeNull();
  });

  // rule 1
  it("rule 1: a new size asks again, the id stays and is streamed on", async () => {
    const t = await shown(FEED);
    const n = t.core().followed.length;
    t.fleet.setViewSize(KEY, PANE, SIZE);
    expect(t.sent("view")).toHaveLength(1);
    t.fleet.setViewSize(KEY, PANE, { cols: 80, rows: 20 });
    expect(t.sent("view").at(-1)).toEqual({ ...ASK, cols: 80, rows: 20 });
    t.recv(FEED);
    expect(t.view()).toEqual({ phase: "feed", id: FEED.view, stream: FEED.view });
    expect(t.core().followed).toHaveLength(n);
  });
  it("rule 1: an open view whose new size is not answered stays", async () => {
    const t = await shown(FEED);
    t.fleet.setViewSize(KEY, PANE, { cols: 80, rows: 20 });
    t.pass(VIEW_ANSWER_MS + 1);
    expect(t.view().phase).toBe("feed");
  });
  it("rule 1: a `rate` asks again a second later, and only then counts the 2 s", async () => {
    const t = await opened();
    t.recv({ t: "error", code: "rate", message: "too many views" });
    t.pass(STREAM_RETRY_MS);
    expect(t.sent("view")).toEqual([ASK, ASK]);
    t.pass(VIEW_ANSWER_MS - 100);
    expect(t.view().phase).toBe("asking");
    t.recv(FEED);
    expect(t.streamed()).toBe(FEED.view);
  });
  it("rule 1: each connection asks again, also after `none`", async () => {
    for (const msg of [FEED, NONE]) {
      const t = await shown(msg);
      t.last().drop();
      t.pass(FAKE_RETRY_MS);
      t.last().connect();
      t.welcome();
      t.recv(topology());
      expect(t.sent("view")).toEqual([ASK]);
    }
  });
  it("no answer within 2 s: the pane's own screen; a late answer still shows the view", async () => {
    const t = await opened();
    t.pass(VIEW_ANSWER_MS - 1);
    expect(t.streamed()).toBeNull();
    t.pass(1);
    expect(t.streamed()).toBe(PANE);
    expect(t.view().phase).toBe("none");
    t.recv(FEED);
    expect(t.streamed()).toBe(FEED.view);
  });
  it("tabs that never come do not leave the screen empty", async () => {
    // the app starts on its last pane, before the computer is in
    const t = await start("operate", ALL, "claude", false);
    t.fleet.openPane(KEY, PANE);
    // out of reach for longer than an answer may take
    t.pass(VIEW_ANSWER_MS * 2);
    expect(t.view().phase).toBe("asking");
    t.last().connect();
    t.welcome();
    expect(t.streamed()).toBeNull();
    t.pass(VIEW_ANSWER_MS);
    expect(t.streamed()).toBe(PANE);
    // they come at last
    t.fleet.setViewSize(KEY, PANE, SIZE);
    t.recv(topology());
    expect(t.sent("view")).toEqual([ASK]);
  });

  // rule 2
  it("rule 2: a change comes by itself: the new id is streamed", async () => {
    const t = await shown(FEED);
    t.recv(PROGRAM);
    expect(t.streamed()).toBe(PROGRAM.view);
    expect(t.view().phase).toBe("program");
    t.recv(NONE);
    expect(t.streamed()).toBe(PANE);
    t.recv({ ...PROGRAM, view: PROGRAM.view - 2 });
    expect(t.streamed()).toBe(PROGRAM.view - 2);
  });

  // rule 3
  it("rule 3: `none` is the pane's own screen, sized and taken as ever", async () => {
    const t = await shown(NONE);
    expect(t.streamed()).toBe(PANE);
    void t.fleet.sendFit(KEY, PANE, SIZE);
    expect(t.sent("fit").at(-1)).toMatchObject({ pane: PANE, ...SIZE });
    // a new size: `view` too, and the size just held stays
    t.fleet.setViewSize(KEY, PANE, { cols: 80, rows: 20 });
    expect(t.sent("view")).toHaveLength(2);
    expect(t.sent("fit")).toHaveLength(1);
    // a view that comes by itself: the pane is the computer's again
    t.recv(FEED);
    expect(t.sent("fit").at(-1)).toMatchObject({ pane: PANE, cols: null, rows: null });
  });

  // rule 4
  it("rule 4: a closed view's stream ends after its `view` or before it: never the pane's end", async () => {
    const after = await shown(FEED);
    after.recv(NONE);
    after.recv(gone(FEED.view));
    expect(after.pane().streamEnd).toBeNull();
    expect(after.streamed()).toBe(PANE);

    const before = await shown(FEED);
    before.recv(gone(FEED.view));
    expect(before.pane().streamEnd).toBeNull();
    // its last picture stays, and nothing is asked before the message that says why
    expect(before.view()).toEqual({ phase: "asking", id: null, stream: FEED.view });
    before.recv(PROGRAM);
    before.pass(VIEW_AGAIN_MS);
    expect(before.streamed()).toBe(PROGRAM.view);
    expect(before.sent("view")).toHaveLength(1);
  });
  it("rule 4: the pane's own end is still said", async () => {
    const t = await shown(NONE);
    t.recv(gone(PANE));
    expect(t.pane().streamEnd).toBe("gone");
  });

  // rule 5
  it("rule 5: a view that ended with no message is asked for again", async () => {
    const t = await shown(FEED);
    t.pass(60_000);
    t.recv(gone(FEED.view));
    t.pass(VIEW_AGAIN_MS);
    expect(t.sent("view")).toEqual([ASK, ASK]);
    t.recv({ ...FEED, view: 5 });
    expect(t.streamed()).toBe(5);
  });
  it("a view that ends again at once is not asked for in a loop: the pane's own screen", async () => {
    const t = await shown(FEED);
    t.recv(gone(FEED.view));
    t.pass(VIEW_AGAIN_MS);
    t.recv({ ...FEED, view: 5 });
    t.recv(gone(5));
    t.pass(VIEW_ENDS_MS);
    expect(t.sent("view")).toHaveLength(2);
    expect(t.streamed()).toBe(PANE);
  });

  // rule 6
  it("rule 6: a reconnect goes on with the id: the core resumes it, nothing else is streamed", async () => {
    const t = await shown(FEED);
    const n = t.core().followed.length;
    t.last().drop();
    expect(t.view().id).toBe(FEED.view);
    t.pass(FAKE_RETRY_MS);
    t.last().connect();
    t.welcome();
    t.recv(FEED);
    expect(t.core().followed.slice(n).every((p) => p === FEED.view)).toBe(true);
    expect(t.view()).toEqual({ phase: "feed", id: FEED.view, stream: FEED.view });
  });

  // rules 7, 8
  it("rule 7: a feed: keys, text, paste and `say` go to the pane, a click and a scroll nowhere", async () => {
    const t = await shown(FEED);
    void t.fleet.sendKeys(KEY, PANE, ["esc"]);
    void t.fleet.sendText(KEY, PANE, "a");
    void t.fleet.sendPaste(KEY, PANE, "b");
    void t.fleet.say(KEY, PANE, SAY.text);
    expect(t.sent("keys", "text", "paste", "say").map((m) => [m.t, m.pane])).toEqual([["keys", PANE], ["text", PANE], ["paste", PANE], ["say", PANE]]);
    expect(t.sent("say")).toEqual([{ ...SAY, id: expect.any(String) }]);
    expect(await t.fleet.sendMouse(KEY, PANE, 1, 2)).toEqual({ ok: true });
    expect(await t.fleet.sendScroll(KEY, PANE, 3)).toEqual({ ok: true });
    expect(t.sent("mouse", "scroll")).toEqual([]);
  });
  it("rule 8: a program: keys, text, paste, click and scroll go to the view", async () => {
    const t = await shown(PROGRAM);
    void t.fleet.sendKeys(KEY, PANE, ["esc"]);
    void t.fleet.sendText(KEY, PANE, "a");
    void t.fleet.sendPaste(KEY, PANE, "b");
    void t.fleet.sendMouse(KEY, PANE, 1, 2);
    void t.fleet.sendScroll(KEY, PANE, 3);
    const out = t.sent("keys", "text", "paste", "mouse", "scroll");
    expect(out.map((m) => m.t).sort()).toEqual(["keys", "mouse", "paste", "scroll", "text"]);
    expect(new Set(out.map((m) => m.pane))).toEqual(new Set([PROGRAM.view]));
    // what belongs with an attachment, and another pane
    void t.fleet.sendKeys(KEY, PANE, ["enter"], true);
    expect(t.sent("keys").at(-1)!.pane).toBe(PANE);
    void t.fleet.sendKeys(KEY, 13, ["enter"]);
    expect(t.sent("keys").at(-1)!.pane).toBe(13);
  });
  const menu: Waiting = { kind: "choice", prompt: "Edit app.txt?", choices: ["Yes", "No"], selected: 0, numbered: true, context: [] };
  it("rules 7 and 8: an answer to the question goes where the kind says, all of it to one place", async () => {
    for (const [msg, to] of [[FEED, PANE], [PROGRAM, PROGRAM.view]] as const) {
      const t = await shown(msg);
      t.recv(topology("claude", { waiting: menu }));
      const done = t.fleet.answer(KEY, PANE, menu, { choice: 1, reply: "use tabs" });
      expect(t.sent("keys").at(-1)).toMatchObject({ pane: to });
      // the view changes in the middle of it
      t.recv(NONE);
      t.ack("keys");
      await vi.advanceTimersByTimeAsync(ANSWER_SETTLE_MS + 600);
      expect(t.sent("text").at(-1)).toMatchObject({ pane: to, text: "use tabs" });
      t.ack("text");
      await vi.advanceTimersByTimeAsync(0);
      expect(t.sent("keys").at(-1)).toMatchObject({ pane: to, keys: ["enter"] });
      t.ack("keys");
      expect(await done).toEqual({ ok: true });
    }
  });

  // rule 9
  it("rule 9: Screen: `unview`, then the pane's stream, then `fit`; nothing sizes or takes it before", async () => {
    const t = await shown(FEED);
    expect(await t.fleet.sendFit(KEY, PANE, SIZE)).toEqual({ ok: true });
    expect(t.fleet.takePane(KEY, PANE)).toBe(false);
    expect(t.sent("fit", "take")).toEqual([]);
    t.fleet.showScreen(KEY, PANE);
    expect(t.sent("view", "unview")).toEqual([ASK, UNVIEW]);
    expect(t.streamed()).toBe(PANE);
    // the answer that was on its way
    t.recv(FEED);
    expect(t.streamed()).toBe(PANE);
    void t.fleet.sendFit(KEY, PANE, SIZE);
    expect(t.last().sent.slice(-2).map((m) => (m as { t: string }).t)).toEqual(["unview", "fit"]);
    // the choice holds as the pane is left and opened again
    t.fleet.closePane(KEY, PANE);
    t.fleet.openPane(KEY, PANE);
    expect(t.streamed()).toBe(PANE);
    expect(t.sent("view")).toHaveLength(1);
  });
  it("rule 9: Agent view gives the size back before it asks, and shows the screen until the answer", async () => {
    const t = await shown(FEED);
    t.fleet.showScreen(KEY, PANE);
    void t.fleet.sendFit(KEY, PANE, SIZE);
    const done = t.fleet.showAgentView(KEY, PANE);
    expect(t.last().sent.slice(-2)).toEqual([{ t: "fit", id: expect.any(String), pane: PANE, cols: null, rows: null }, ASK]);
    expect(t.streamed()).toBe(PANE);
    t.recv(FEED);
    expect(t.streamed()).toBe(FEED.view);
    expect(await done).toBe(true);
  });
  it("Agent view with none to show says so: told, silent, or the pane left", async () => {
    const told = await shown(NONE);
    const a = told.fleet.showAgentView(KEY, PANE);
    told.recv(NONE);
    expect(await a).toBe(false);
    expect(told.streamed()).toBe(PANE);
    const silent = await shown(NONE);
    const b = silent.fleet.showAgentView(KEY, PANE);
    silent.pass(VIEW_ANSWER_MS);
    expect(await b).toBe(false);
    const left = await shown(NONE);
    const c = left.fleet.showAgentView(KEY, PANE);
    left.fleet.openPane(KEY, 13);
    expect(await c).toBeNull();
  });
  it("the agent quits: the pane's own screen, and the next agent opens in its view", async () => {
    const t = await shown(FEED);
    t.recv(topology(null));
    expect(t.sent("unview")).toEqual([UNVIEW]);
    expect(t.streamed()).toBe(PANE);
    t.recv(topology("claude"));
    expect(t.sent("view")).toHaveLength(2);
    t.recv(FEED);
    t.fleet.showScreen(KEY, PANE);
    t.recv(topology(null));
    t.recv(topology("codex"));
    expect(t.sent("view")).toHaveLength(3);
  });

  // rule 10
  it("rule 10: a view-only device sees the feed; what it types is refused here", async () => {
    const t = await shown(FEED, "view");
    expect(t.sent("view")).toEqual([ASK]);
    expect(t.streamed()).toBe(FEED.view);
    expect(await t.fleet.say(KEY, PANE, "hi")).toMatchObject({ ok: false, code: "forbidden" });
    expect(await t.fleet.sendKeys(KEY, PANE, ["enter"])).toMatchObject({ ok: false, code: "forbidden" });
    expect(t.sent("say", "keys")).toEqual([]);
    t.recv(NONE);
    expect(t.streamed()).toBe(PANE);
  });

  // rule 11
  it("rule 11: a refused `say` says why in words for the user, once, and goes once", async () => {
    const t = await shown(FEED);
    for (const [message, words] of [
      ["the agent asks a question; answer it first", /asks a question; answer it first/i],
      [`no coding agent runs in pane ${PANE}`, /no coding agent runs in this pane/i],
    ] as const) {
      const p = t.fleet.say(KEY, PANE, SAY.text);
      t.ack("say", { ok: false, error: "busy", message });
      const r = await p;
      expect(r).toMatchObject({ ok: false, code: "busy" });
      expect((r as { message: string }).message).toMatch(words);
    }
    expect(t.sent("say")).toHaveLength(2);
  });
  it("rule 11: over the limits of a paste nothing goes; what the phone's core refuses is answered at once", async () => {
    const t = await shown(FEED);
    expect(await t.fleet.say(KEY, PANE, "x".repeat(MAX_UPLOAD_MESSAGE_BYTES + 1))).toMatchObject({ ok: false });
    void t.fleet.say(KEY, PANE, "x".repeat(5_000));
    expect(t.sent("say")).toHaveLength(1);
    // an app build whose core still has the small limit for it
    vi.spyOn(t.core(), "send").mockReturnValue(false);
    const p = t.fleet.say(KEY, PANE, "x".repeat(5_000));
    await vi.advanceTimersByTimeAsync(0);
    expect(await p).toEqual({ ok: false, code: "too_large", message: "That is too long to send at once." });
    expect(t.sent("say")).toHaveLength(1);
  });

  const typed = (t: Awaited<ReturnType<typeof start>>) => t.fleet.messageWay(KEY, PANE, { attachment: false, enter: true });
  it("the first message and one after Screen are said, so the computer's draft stays; typed only when nothing was", async () => {
    const page = await shown(NONE);
    const screen = await shown(FEED);
    screen.fleet.showScreen(KEY, PANE);
    for (const t of [page, screen]) {
      expect(typed(t)).toBe("sayElseType");
      for (const [message, falls] of [
        ["the agent's box cannot be read now; type in the terminal instead", true],
        ["the agent takes no message now; try again in a moment", true],
        [`no coding agent runs in pane ${PANE}`, true],
        ["the agent asks a question; answer it first", false],
        ["the draft on the computer could not be put away; nothing was sent", false],
      ] as const) {
        const p = t.fleet.message(KEY, PANE, "diff", "sayElseType");
        expect(t.sent("say").at(-1)).toMatchObject({ pane: PANE, text: "diff" });
        t.ack("say", { ok: false, error: "busy", message });
        const r = await p;
        if (falls) expect(r, message).toBeNull();
        else expect(r, message).toMatchObject({ ok: false, code: "busy" });
      }
      // in a feed the same refusal is shown
      const p = t.fleet.message(KEY, PANE, "diff", "say");
      t.ack("say", { ok: false, error: "busy", message: "the agent takes no message now; try again in a moment" });
      expect(await p).toMatchObject({ ok: false });
      expect(await t.fleet.message(KEY, PANE, "diff", "type")).toBeNull();
    }
    // lost on the way: never typed after it
    const lost = page.fleet.message(KEY, PANE, "diff", "sayElseType");
    page.last().drop();
    expect(await lost).toMatchObject({ ok: false, code: "disconnected" });
  });
  it("a typed answer goes as text to the pane, and to the view of a program", async () => {
    for (const [msg, to] of [[FEED, PANE], [NONE, PANE], [PROGRAM, PROGRAM.view]] as const) {
      const t = await shown(msg);
      t.recv(topology("claude", { waiting: menu }));
      expect(typed(t)).toBe("answer");
      expect(await t.fleet.message(KEY, PANE, "1", "answer")).toBeNull();
      void t.fleet.sendText(KEY, PANE, "1");
      expect(t.sent("text").at(-1)).toMatchObject({ pane: to, text: "1" });
      t.recv(topology("claude"));
      expect(typed(t)).toBe(msg === PROGRAM ? "type" : msg === FEED ? "say" : "sayElseType");
    }
  });
  it("an older computer and a shell are typed to", async () => {
    expect(typed(await opened("operate", ALL.filter((f) => f !== "views")))).toBe("type");
    expect(typed(await opened("operate", ALL, null))).toBe("type");
  });

  // rule 12
  it("rule 12: a `say` that was refused, lost or not answered never goes again by itself", async () => {
    const t = await shown(FEED);
    const lost = t.fleet.say(KEY, PANE, "one");
    t.last().drop();
    expect(await lost).toMatchObject({ ok: false, code: "disconnected" });
    t.pass(FAKE_RETRY_MS);
    t.last().connect();
    t.welcome();
    t.recv(topology());
    t.recv(FEED);
    const silent = t.fleet.say(KEY, PANE, "two");
    await vi.advanceTimersByTimeAsync(120_000);
    expect(await silent).toMatchObject({ ok: false, code: "timeout" });
    expect(t.sent("say").map((m) => m.text)).toEqual(["two"]);
  });

  it("an older computer, or a shell: no `view`, the pane's stream at once, `fit` and `take` as ever", async () => {
    for (const t of [await opened("operate", ALL.filter((f) => f !== "views")), await opened("operate", ALL, null)]) {
      expect(t.view()).toEqual({ phase: "off", id: null, stream: PANE });
      expect(t.core().followed).toEqual([PANE]);
      expect(t.sent("view", "unview")).toEqual([]);
      void t.fleet.sendFit(KEY, PANE, SIZE);
      expect(t.fleet.takePane(KEY, PANE)).toBe(true);
      expect(t.sent("fit", "take")).toHaveLength(2);
    }
  });
  // a computer answers a message it does not know with an error, and the app would show that
  it("a computer without `views` never hears of them, also when the pane was opened before it was in", async () => {
    const old = ALL.filter((f) => f !== "views");
    const t = await start("operate", old, "claude", false);
    t.fleet.openPane(KEY, PANE);
    t.fleet.setViewSize(KEY, PANE, SIZE);
    t.last().connect();
    t.welcome();
    t.recv(topology());
    expect(t.streamed()).toBe(PANE);
    expect(await t.fleet.showAgentView(KEY, PANE)).toBe(false);
    expect(t.sent("view", "unview", "say")).toEqual([]);
    // it had them on the last connection
    const back = await shown(FEED);
    back.last().drop();
    back.pass(FAKE_RETRY_MS);
    back.last().connect();
    back.welcome(old);
    back.recv(topology());
    expect(back.sent("view", "unview", "say")).toEqual([]);
  });
  it("a computer back without `views`: the pane's own screen", async () => {
    const t = await shown(FEED);
    t.last().drop();
    t.pass(FAKE_RETRY_MS);
    t.last().connect();
    t.welcome(ALL.filter((f) => f !== "views"));
    expect(t.view()).toEqual({ phase: "off", id: null, stream: PANE });
    expect(t.streamed()).toBe(PANE);
  });
  it("a refresh while an answer is waited for asks again, and never streams an ended view", async () => {
    const t = await shown(FEED);
    t.recv(gone(FEED.view));
    const n = t.core().followed.length;
    void t.fleet.refreshPane(KEY, PANE);
    expect(t.sent("view")).toHaveLength(2);
    expect(t.core().followed.slice(n)).toEqual([]);
  });
});
