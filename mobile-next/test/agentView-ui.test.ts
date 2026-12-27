import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
import ts from "typescript";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { COVER_DRAWN_MS, COVER_MAX_MS, drawn, keepsPicture, OLD_TEXT_MS, type MessageWay } from "../src/agentView";
import { answerReason, keysReason } from "../src/lock";
import { answerLabel, programSend, typedChoice } from "../src/paneView";
import { Outbox, plainDraft, type OutboxDeps } from "../src/pending";
import type { Waiting } from "../src/protocol/types";
import { findAll, load, render, uiDeps, type Node } from "./helpers/render";

// The agent view on the pane screen: the screens' own code cut out of its file and run (as in
// composer-send.test.ts). What it looks like is a device check.
const src = (p: string) => readFileSync(new URL(`../src/${p}`, import.meta.url), "utf8");
/** `source` from `from` up to `to` (the end of it with `whole`), as JavaScript. */
const cut = (source: string, from: string, to: string, whole = false) => {
  const a = source.indexOf(from);
  const b = source.indexOf(to, a);
  expect(a, from).toBeGreaterThan(0);
  expect(b, to).toBeGreaterThan(a);
  return ts.transpileModule(source.slice(a, whole ? b + to.length : b), { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.None } }).outputText;
};

const PANE = 12;
const VIEW = 900;

/** StreamTerminal's change of picture, on hooks that keep their values from render to render. */
function terminal(first: { stream: number | null; stored?: string; online?: boolean }, frame?: () => Promise<void>) {
  const st = src("ui/StreamTerminal.tsx");
  const code =
    cut(st, "  const [cover, setCover] = useState", "  // The last screen kept on the phone:") +
    cut(st, "  const keepScreen = useCallback(() => {", "  const keepSoon") +
    cut(st, "  const onScreen = useCallback(", "[hostKey, paneId, keepSoon, settled],\n  );", true);
  const props = { online: true, stored: undefined as string | undefined, ...first };
  const log: string[] = [];
  const screens: { alt: boolean; text: string }[] = [];
  const cells: { v: unknown; deps?: unknown[]; off?: (() => void) | void }[] = [];
  let snapshot: string | null = null;
  let out: { onScreen: (e: object) => void; keepScreen: () => void; cover: { data: string; ready: boolean } | null };
  const draw = () => {
    let i = 0;
    let again = false;
    const cell = (init: () => unknown) => (cells[i] ??= { v: init() });
    const effects: (() => void)[] = [];
    const offs: (() => void)[] = [];
    const result = {} as typeof out;
    runInNewContext(`(() => {${code}\nresult.onScreen = onScreen; result.keepScreen = keepScreen; result.cover = cover; result.coverView = coverView; })()`, {
      result,
      useRef: (v: unknown) => { const c = cell(() => ({ current: v })); i++; return c.v; },
      useState: (v: unknown) => {
        const c = cell(() => v);
        i++;
        return [c.v, (n: unknown) => { const next = typeof n === "function" ? (n as (o: unknown) => unknown)(c.v) : n; if (next !== c.v) { c.v = next; if (drawing) again = true; else draw(); } }];
      },
      useCallback: (f: unknown, deps: unknown[]) => { const c = cell(() => f); i++; if (c.deps?.some((d, k) => d !== deps[k])) c.v = f; c.deps = deps; return c.v; },
      useEffect: (f: () => (() => void) | void, deps?: unknown[]) => {
        const c = cell(() => null);
        i++;
        if (c.deps && deps && !deps.some((d, k) => d !== c.deps![k])) return;
        c.deps = deps;
        // React: every clean-up first, then the effects
        offs.push(() => c.off?.());
        effects.push(() => (c.off = f()));
      },
      setTimeout: (...a: Parameters<typeof setTimeout>) => setTimeout(...a),
      clearTimeout: (id?: ReturnType<typeof setTimeout>) => clearTimeout(id),
      Promise, COVER_DRAWN_MS, COVER_MAX_MS, OLD_TEXT_MS, drawn, keepsPicture,
      ATTACH_TRIES: 3, ATTACH_RETRY_MS: 10, SCREEN_MAX_BYTES: 1,
      online: props.online, stream: props.stream, hostKey: "h", paneId: PANE, stored: props.stored ? { data: props.stored } : null,
      term: { current: { snapshot: async () => snapshot, clearSelection: async () => {} } },
      findNodeHandle: () => 1,
      live: { current: { online: props.online, hostKey: "h", paneId: PANE } },
      fleet: {
        attachTerminal: async (_h: string, id: number) => (log.push(`attach ${id}`), true),
        detachTerminal: async (_h: string, id: number) => void log.push(`detach ${id}`),
        keepScreen: () => log.push("keep"),
        setScreen: (_h: string, _p: number, info: { alt: boolean; text: string }) => screens.push(info),
      },
      keepSoon: () => log.push("keep soon"),
      setPaneCols: () => {}, setScreen: () => {}, setError: () => {}, dropNotTracking: () => null, onAltScreen: undefined,
    });
    out = result;
    // the picture's terminal, once it is mounted
    const ref = (result as unknown as { coverView: { current: unknown } }).coverView;
    ref.current = result.cover ? { restore: async (d: string) => void log.push(`paint ${d}`), ...(frame ? { drawn: frame } : {}) } : null;
    drawing = true;
    offs.forEach((f) => f());
    effects.forEach((f) => f());
    drawing = false;
    if (again) draw();
  };
  let drawing = false;
  draw();
  return {
    log,
    screens,
    cover: () => out.cover,
    picture: (s: string | null) => (snapshot = s),
    set: (p: Partial<typeof props>) => { Object.assign(props, p); draw(); },
    text: (text: string, alt = false) => out.onScreen({ nativeEvent: { alt, wheel: false, text, cols: 40 } }),
    pass: (ms: number) => vi.advanceTimersByTimeAsync(ms),
  };
}

describe("the terminal as its stream changes", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it("a pane's own screen attaches at once, with nothing over it", async () => {
    const t = terminal({ stream: PANE });
    await t.pass(1);
    expect(t.log).toEqual([`attach ${PANE}`]);
    expect(t.cover()).toBeNull();
    t.text("");
    expect(t.log.at(-1)).toBe("keep soon");
  });
  it("the last picture covers the terminal before the new stream comes in, until that one shows text", async () => {
    const t = terminal({ stream: PANE });
    await t.pass(1);
    t.picture("old");
    t.set({ stream: VIEW });
    await t.pass(COVER_DRAWN_MS);
    expect(t.log.slice(1)).toEqual([`detach ${PANE}`, "paint old"]);
    expect(t.cover()).toEqual({ data: "old", ready: true });
    // what the old stream still tells
    t.text("old words");
    expect(t.cover()).not.toBeNull();
    await t.pass(OLD_TEXT_MS);
    expect(t.log.at(-1)).toBe(`attach ${VIEW}`);
    // a view that starts empty
    t.text("  \n");
    expect(t.cover()).not.toBeNull();
    expect(t.log).not.toContain("keep soon");
    t.text("❯ hello");
    expect(t.cover()).toBeNull();
    expect(t.log.at(-1)).toBe("keep soon");
  });
  it("the picture covers only once it is on the screen, where the view tells that; else soon after it is painted", async () => {
    let onScreen!: () => void;
    const drawnAt = new Promise<void>((r) => (onScreen = r));
    const ios = terminal({ stream: PANE }, () => drawnAt);
    const android = terminal({ stream: PANE });
    for (const t of [ios, android]) {
      t.picture("old");
      t.set({ stream: VIEW });
    }
    await ios.pass(COVER_DRAWN_MS * 2);
    expect(ios.log).toContain("paint old");
    expect(ios.cover()).toEqual({ data: "old", ready: false });
    expect(android.cover()).toEqual({ data: "old", ready: true });
    onScreen();
    await ios.pass(COVER_DRAWN_MS - 1);
    expect(ios.cover()!.ready).toBe(false);
    await ios.pass(1);
    expect(ios.cover()!.ready).toBe(true);
  });
  it("a stream that stays empty shows after 3 s", async () => {
    const t = terminal({ stream: PANE });
    t.picture("old");
    t.set({ stream: VIEW });
    await t.pass(OLD_TEXT_MS + 1);
    await t.pass(COVER_MAX_MS - 10);
    expect(t.cover()).not.toBeNull();
    await t.pass(20);
    expect(t.cover()).toBeNull();
  });
  it("the empty stream it then shows is the screen: no full-screen program stays from the one before", async () => {
    const t = terminal({ stream: VIEW });
    await t.pass(1);
    t.text("a program", true);
    t.picture("old");
    t.set({ stream: PANE });
    t.text("the old stream", true);
    await t.pass(OLD_TEXT_MS + 1);
    t.text("");
    expect(t.screens).toHaveLength(1);
    await t.pass(COVER_MAX_MS);
    expect(t.screens.slice(1)).toMatchObject([{ alt: false, text: "" }]);
    // told once, and nothing is left over when text comes first
    const words = terminal({ stream: VIEW });
    await words.pass(1);
    words.text("first");
    words.picture("old");
    words.set({ stream: PANE });
    await words.pass(OLD_TEXT_MS + 1);
    words.text("");
    words.text("words");
    await words.pass(COVER_MAX_MS);
    expect(words.screens.map((s) => s.text)).toEqual(["first", "words"]);
  });
  it("a pane just opened attaches nothing until the answer; the screen kept on the phone is its picture", async () => {
    const t = terminal({ stream: null, stored: "kept" });
    await t.pass(500);
    expect(t.log).toEqual([]);
    t.set({ stream: VIEW });
    await t.pass(COVER_DRAWN_MS * 2);
    expect(t.log).toEqual(["paint kept", `attach ${VIEW}`]);
    expect(t.cover()?.data).toBe("kept");
  });
  it("a second change under the picture keeps it, and only the last stream is attached", async () => {
    const t = terminal({ stream: PANE });
    await t.pass(1);
    t.picture("old");
    t.set({ stream: VIEW });
    await t.pass(100);
    t.picture("half");
    t.set({ stream: PANE });
    await t.pass(OLD_TEXT_MS);
    expect(t.log.filter((l) => l.startsWith("attach"))).toEqual([`attach ${PANE}`, `attach ${PANE}`]);
    expect(t.cover()?.data).toBe("old");
  });
  it("a connection lost in the change goes on with it; one lost later needs no picture", async () => {
    const t = terminal({ stream: PANE });
    await t.pass(1);
    t.picture("old");
    t.set({ stream: VIEW });
    await t.pass(100);
    t.set({ online: false });
    t.set({ online: true });
    expect(t.log).not.toContain(`attach ${VIEW}`);
    await t.pass(OLD_TEXT_MS);
    expect(t.log.at(-1)).toBe(`attach ${VIEW}`);
    t.text("words");
    t.set({ online: false });
    t.set({ online: true });
    await t.pass(1);
    expect(t.cover()).toBeNull();
    expect(t.log.at(-1)).toBe(`attach ${VIEW}`);
  });
});

/** The Composer's Send in an agent's view, over `sendMessage` and `run` as they stand. */
function composer(o: { draft?: string; items?: { kind: string }[]; auth?: "ok" | "no"; answer?: object | null; way?: MessageWay; ask?: Waiting; refuse?: string } = {}) {
  const c = src("ui/Composer.tsx");
  const code =
    cut(c, "  const run = async (withReturn = false) => {", "\n  // Send with tokens") +
    cut(c, "  const mayReturn = async (): Promise<boolean> => {", "\n  const problem =");
  const items = o.items ?? [];
  const log: string[] = [];
  let live = o.draft ?? "fix the greeting";
  const message = vi.fn(async (_h: string, _p: number, _t: string, _way: MessageWay) => (o.answer === undefined ? { ok: true } : o.answer));
  const messageWay = vi.fn((_h: string, _p: number, m: { attachment: boolean; enter: boolean }) => (m.attachment ? "type" : (o.way ?? "say")));
  // the card's own way to answer (ui/answerAsk.ts), over a fleet that takes or refuses it
  const answerFleet = vi.fn(async (..._a: unknown[]) => (o.refuse ? { ok: false, message: o.refuse } : { ok: true }));
  const authenticate = vi.fn(async (_why: string) => (o.auth === "ok" ? { ok: true } : { ok: false, message: "Cancelled." }));
  const { answerAsk } = load("ui/answerAsk.ts", {
    "@/lock": { answerReason, needsAuthBeforeRun: () => !!o.auth },
    "@/runtime": { authenticate, fleet: { answer: answerFleet } },
  });
  const out = {} as { run: (r?: boolean) => Promise<void> };
  runInNewContext(`(() => {${code}\nout.run = run;})()`, {
    out, ask: o.ask ?? null, typedChoice, answerLabel, program: "claude", dismissKeyboard: () => log.push("keyboard down"), onSay: (t: string) => log.push(`toast ${t}`),
    answerAsk,
    running: "claude", keystrokes: false, online: true, draft: live, pk: "k", hostKey: "h", paneId: PANE,
    sending: { current: false }, setOfflineTried: () => {}, queued: { items }, canType: true, canPaste: true,
    holdSend: (on: boolean) => log.push(`hold ${on}`), setError: (e: string | null) => { if (e) log.push(`error ${e}`); },
    pending: { view: () => ({ walking: false }), edit: (_k: string, t: string) => log.push(`tokens ${JSON.stringify(t)}`), fail: (_k: string, m: string) => log.push(`later ${m}`) },
    scope: { capture: () => () => true }, programSend, plainDraft, keysReason, s: { settings: {}, hosts: [{ record: { key: "h", name: "studio-mac" } }] },
    keysNeedAuth: () => !!o.auth, authenticate: async (why: string) => (log.push(`auth ${why}`), o.auth === "ok" ? { ok: true } : { ok: false, message: "Cancelled." }),
    liveDraft: () => live, sendKeys: () => log.push("keys"), sendWithItems: () => log.push("items"), sendToProgram: () => log.push("typed"),
    fleet: {
      message, messageWay, clearDraft: (_h: string, _p: number, sent: string) => { if (sent === live) live = ""; },
      sendText: async (_h: string, p: number, t: string, own: boolean) => (log.push(`text ${p} ${t} ${own}`), { ok: true }),
      sendKeys: async (_h: string, p: number, k: string[], own: boolean) => (log.push(`keys ${p} ${k} ${own}`), { ok: true }),
    },
    sendWhole: async (p: { paste?: string }, own: boolean) => (log.push(`paste ${p.paste} ${own}`), { ok: true }),
    AccessibilityInfo: { announceForAccessibility: (t: string) => log.push(`announce ${t}`) },
  });
  // run() starts the message and does not wait for it
  const send = async () => { await out.run(); await new Promise((r) => setTimeout(r, 0)); };
  return { send, answerFleet, authenticate, message, messageWay, log, draft: () => live };
}

describe("Send to a coding agent", () => {
  it("one `say` with the words, no Return of its own, and the box is empty", async () => {
    const c = composer({ draft: "Fix the greeting.\nThen run the tests." });
    await c.send();
    expect(c.messageWay).toHaveBeenCalledExactlyOnceWith("h", PANE, { attachment: false, enter: true });
    expect(c.message).toHaveBeenCalledExactlyOnceWith("h", PANE, "Fix the greeting.\nThen run the tests.", "say");
    expect(c.log).toEqual(["hold true", 'tokens ""', "announce Sent", "hold false"]);
    expect(c.draft()).toBe("");
  });
  it("refused: the Mac's words, the text stays, and it goes once", async () => {
    const c = composer({ answer: { ok: false, code: "busy", message: "The agent asks a question; answer it first." } });
    await c.send();
    expect(c.message).toHaveBeenCalledOnce();
    expect(c.log).toEqual(["hold true", "error The agent asks a question; answer it first.", "hold false"]);
    expect(c.draft()).toBe("fix the greeting");
  });
  it("nothing of it typed: typed into the pane itself, then Return, asked for once", async () => {
    const c = composer({ way: "sayElseType", answer: null, auth: "ok" });
    await c.send();
    expect(c.log).toEqual(["hold true", `auth ${keysReason(["enter"])}`, `text ${PANE} fix the greeting true`, 'tokens ""', `keys ${PANE} enter true`, "announce Sent", "hold false"]);
    expect(c.draft()).toBe("");
    const lines = composer({ way: "sayElseType", answer: null, draft: "a\nb" });
    await lines.send();
    expect(lines.log).toContain("paste a\nb true");
    expect(lines.log).toContain(`keys ${PANE} enter true`);
  });
  it("asks for the authentication a Return asks for, first", async () => {
    const no = composer({ auth: "no" });
    await no.send();
    expect(no.message).not.toHaveBeenCalled();
    expect(no.draft()).toBe("fix the greeting");
    const ok = composer({ auth: "ok" });
    await ok.send();
    expect(ok.log[1]).toBe(`auth ${keysReason(["enter"])}`);
    expect(ok.message).toHaveBeenCalledOnce();
  });
  it("with an image it goes through the pane in order, as before; what is to be typed is typed", async () => {
    const image = composer({ draft: "[Image 1]", items: [{ kind: "image" }] });
    await image.send();
    expect(image.log).toEqual(["items"]);
    expect(image.message).not.toHaveBeenCalled();
    const program = composer({ way: "type" });
    await program.send();
    const answer = composer({ way: "answer" });
    await answer.send();
    expect(answer.log).toEqual(["typed"]);
    expect(program.message).not.toHaveBeenCalled();
    expect(program.log).toEqual(["typed"]);
  });
});

describe("Send while a menu waits", () => {
  const topology = JSON.parse(readFileSync(new URL("../../crates/rift-remote/fixtures/server/topology.json", import.meta.url), "utf8")) as { windows: { tabs: { panes: { waiting?: Waiting }[] }[] }[] };
  const asked = topology.windows[0]!.tabs[0]!.panes.flatMap((p) => p.waiting ?? []);
  const menu = asked.find((w) => w.kind === "choice")!;
  const password = asked.find((w) => w.kind === "password")!;

  it("a text names an option by its number or its words, else none", () => {
    expect(["1", " 2\n", "3"].map((t) => typedChoice(menu, t))).toEqual([0, 1, 2]);
    expect(["yes", "YES ", "yes, allow all edits during this session", menu.choices[2]!].map((t) => typedChoice(menu, t))).toEqual([0, 0, 1, 2]);
    for (const t of ["", "0", "4", "01", "1.", "1 2", "no", "yes please", "y"]) expect(typedChoice(menu, t), t).toBeNull();
    // digits are no option's in a menu that shows none, and words two options share name none
    expect(typedChoice({ ...menu, numbered: false }, "1")).toBeNull();
    expect(typedChoice({ ...menu, numbered: false }, "yes")).toBe(0);
    expect(typedChoice({ ...menu, choices: ["Yes", "yes (esc)"] }, "yes")).toBeNull();
    expect(typedChoice(password, "1")).toBeNull();
    // the wire does not keep entries out of a question that is no menu
    expect(typedChoice({ ...menu, kind: "input" }, "1")).toBeNull();
  });
  it("answers as a tap on that option does: no text, no Return, the toast, and the box is empty", async () => {
    for (const [draft, choice, toast] of [["1", 0, "Yes"], ["YES", 0, "Yes"]] as const) {
      const c = composer({ ask: menu, draft, way: "answer" });
      await c.send();
      expect(c.answerFleet).toHaveBeenCalledExactlyOnceWith("h", PANE, menu, { choice });
      expect(c.log).toEqual(["hold true", "keyboard down", `toast Sent: ${toast}`, "hold false"]);
      expect(c.message).not.toHaveBeenCalled();
      expect(c.draft()).toBe("");
    }
  });
  it("asks for the card's authentication first; cancelled or refused, the text stays", async () => {
    const no = composer({ ask: menu, draft: "1", auth: "no" });
    await no.send();
    expect(no.authenticate).toHaveBeenCalledExactlyOnceWith(answerReason("claude", "studio-mac", true));
    expect(no.answerFleet).not.toHaveBeenCalled();
    expect(no.log).toEqual(["hold true", "hold false"]);
    expect(no.draft()).toBe("1");
    const late = composer({ ask: menu, draft: "1", refuse: "This question was already answered, or the program moved on." });
    await late.send();
    expect(late.log).toEqual(["hold true", "error This question was already answered, or the program moved on.", "hold false"]);
    expect(late.draft()).toBe("1");
  });
  it("any other text is typed as before, and so is a number with no menu or an attachment", async () => {
    for (const o of [{ ask: menu, draft: "use tabs" }, { draft: "1" }]) {
      const c = composer({ ...o, way: "answer" });
      await c.send();
      expect(c.answerFleet).not.toHaveBeenCalled();
      expect(c.log).toEqual(["typed"]);
    }
    const image = composer({ ask: menu, draft: "1", items: [{ kind: "image" }], way: "answer" });
    await image.send();
    expect(image.answerFleet).not.toHaveBeenCalled();
    expect(image.log).toEqual(["items"]);
  });
  it("the box gets the question the card shows, also while the card steps aside", () => {
    expect(src("app/host/[key]/pane/[id].tsx")).toContain("ask={asking && waiting ? waiting : null}");
  });
});

describe("a message that waited, for a coding agent", () => {
  const world = (said: (text: string) => object | null) => {
    const log: string[] = [];
    const deps = {
      ready: () => true, program: () => "claude",
      sendText: async (_h: string, _p: number, t: string) => (log.push(`text ${t}`), { ok: true }),
      sendKeys: async (_h: string, _p: number, k: string[]) => (log.push(`keys ${k}`), { ok: true }),
      say: async (_h: string, _p: number, t: string) => said(t) && (log.push(`say ${t}`), said(t)),
      giveBack: (_h: string, _p: number, t: string, why: string) => log.push(`back ${t}: ${why}`),
    } as unknown as OutboxDeps;
    return { log, deps };
  };
  it("goes as one `say`, its Return in it", async () => {
    const { log, deps } = world(() => ({ ok: true }));
    const o = new Outbox();
    o.queue(deps, "h", PANE, "one", true);
    o.queue(deps, "h", PANE, "two", true);
    await o.flushAll(deps);
    expect(log).toEqual(["say one", "say two"]);
  });
  it("refused: back in the box with the reason, never twice", async () => {
    const { log, deps } = world(() => ({ ok: false, message: "The agent is busy." }));
    const o = new Outbox();
    o.queue(deps, "h", PANE, "one", true);
    await o.flushAll(deps);
    await o.flushAll(deps);
    expect(log).toEqual(["say one", "back one: Not sent: The agent is busy."]);
  });
  it("nothing of it went: typed, then Return", async () => {
    const { log, deps } = world(() => null);
    const o = new Outbox();
    o.queue(deps, "h", PANE, "one", true);
    await o.flushAll(deps);
    expect(log).toEqual(["text one", "keys enter"]);
  });
  it("never answers a menu or a password: back in the box, also when the question comes on the way", async () => {
    // the question is there from the `at`th look on
    const run = async (at: number, enter = true) => {
      const { log, deps } = world(() => null);
      let looks = 0;
      deps.asks = () => ++looks >= at;
      const o = new Outbox();
      o.queue(deps, "h", PANE, "one", enter);
      o.queue(deps, "h", PANE, "two", enter);
      await o.flushAll(deps);
      await o.flushAll(deps);
      return log;
    };
    const back = ["back one\ntwo: Not sent: a question came first. Your message is in the box."];
    expect(await run(1)).toEqual(back);
    expect(await run(1, false)).toEqual(back);
    // while the computer refused to say it
    expect(await run(2)).toEqual(back);
    // between the words and their Return
    expect((await run(3)).slice(0, 2)).toEqual(["text one", "back : Typed, but a question came first: its Return was not sent."]);
  });
  it("the runner decides as Send does: the same function of the fleet, no attachment", async () => {
    const message = vi.fn(async () => null);
    const messageWay = vi.fn(() => "sayElseType");
    const asked = vi.fn(() => "answer");
    const { outboxDeps } = load("ui/outboxRunner.ts", {
      react: {}, "@/fleet": {}, "@/now": { runningProgram: () => "claude" }, "@/pending": {}, "@/topology": { findPane: () => ({ pane: {} }) },
      "@/runtime": { fleet: { state: { hosts: [{ record: { key: "h" }, conn: { status: "open" }, topology: true, windows: [] }] }, message, messageWay } },
    }) as { outboxDeps: OutboxDeps };
    expect(await outboxDeps.say!("h", PANE, "x")).toBeNull();
    expect(messageWay).toHaveBeenCalledExactlyOnceWith("h", PANE, { attachment: false, enter: true });
    expect(message).toHaveBeenCalledExactlyOnceWith("h", PANE, "x", "sayElseType");
    expect(outboxDeps.asks!("h", PANE)).toBe(false);
    messageWay.mockImplementation(asked);
    expect(outboxDeps.asks!("h", PANE)).toBe(true);
  });
});

describe("the agent view on the pane screen", () => {
  const { MoreMenu } = load(
    "ui/MoreMenu.tsx",
    uiDeps("ios", {
      "react-native": { ...(uiDeps("ios")["react-native"] as object), Modal: "Modal" },
      "./ControlRow": { KEY_MIN_FONT_SCALE: 0.6 },
      "./LongLinesRow": { LongLinesRow: "LongLinesRow" },
      "@/paneView": { keptZoom: { value: 1 }, onKeptZoom: () => () => {}, setKeptZoom: (z: number) => z, ZOOM_MIN: 0.6, ZOOM_MAX: 2, zoomPercent: () => "100%", zoomStep: (z: number) => z },
    }),
  ) as { MoreMenu: unknown };
  const rows = (p: object) => {
    const f = () => {};
    const tree = render({ type: MoreMenu, props: { top: 100, visible: true, onDismiss: f, onNewTab: f, onSplit: f, onClosePane: f, onCloseTab: f, onFind: f, onSelectAll: f, onSettings: f, onThisPane: f, children: [], ...p } });
    return findAll(tree, (n: Node) => n.type === "Pressable" && n.props.accessibilityRole === "menuitem");
  };
  it("the menu's first row is Screen or Agent view with the terminal icon, and is absent without one", () => {
    for (const label of ["Screen", "Agent View"]) {
      const onPress = vi.fn();
      const list = rows({ view: { label, onPress } });
      expect(list.map((n) => n.props.accessibilityLabel).slice(1, 4)).toEqual(["Split Pane", label, "Find"]);
      expect(findAll(list[2], (n) => n.type === "Icon")[0]!.props.name).toBe("terminal");
      (list[2]!.props.onPress as () => void)();
      expect(onPress).toHaveBeenCalledOnce();
    }
    expect(rows({}).map((n) => n.props.accessibilityLabel).slice(1, 3)).toEqual(["Split Pane", "Find"]);
  });
  const pane = src("app/host/[key]/pane/[id].tsx");
  it("the row is there only for an agent on a computer with views, and a missing view is said in one line", () => {
    expect(pane).toMatch(/agent && hasFeature\(host, "views"\) && viewLabel && !closed/);
    expect(pane).toMatch(/if \(shown === false\) say\(NO_VIEW\)/);
  });
  it("no size, no In use note, no click and no wheel of the pane's under a view that has none", () => {
    expect(pane).toMatch(/const inUse = [^;]*ownsScreen\(agentView\)/);
    expect(pane).toContain('canFit={hasFeature(host, "fit") && ownsScreen(agentView)}');
    expect(pane).toContain('canScroll={hasFeature(host, "scroll") && points}');
    expect(pane).toContain('canMouse={hasFeature(host, "mouse") && operate && points}');
  });
  it("the size told is the one `fit` counts, settled alike", () => {
    const st = src("ui/StreamTerminal.tsx");
    expect(st).toMatch(/setTimeout\(\(\) => fleet\.setViewSize\(hostKey, paneId, \{ cols: viewCols, rows \}\), FIT_DEBOUNCE_MS\)/);
    expect(st).toMatch(/const size = fitting \|\| sizing \? fitSize\(/);
  });
  it("the words around an image go to the pane with it from a program's view", () => {
    const c = src("ui/Composer.tsx");
    expect(c).toMatch(/view === "program" && queued\.items\.some\(\(i\) => i\.kind !== "text"\) \? \[true\] : \[\]/);
    const walk = c.slice(c.indexOf("const sendWithItems = async"), c.indexOf("\n  const stickyName"));
    expect(walk.match(/fleet\.send(Text|Keys)\([^;]*?\.\.\.own\)/g)).toHaveLength(2);
    expect(walk).toContain("sendWhole(plan, ...own)");
  });
});
