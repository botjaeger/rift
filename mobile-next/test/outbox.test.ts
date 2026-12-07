import { describe, expect, it } from "vitest";
import { Outbox, OUTBOX_MAX, type OutboxDeps } from "../src/pending";

/** A computer that comes and goes, what it was sent, and what came back to the box. */
function world() {
  const w = {
    ready: false,
    program: "claude" as string | null | undefined,
    sent: [] as string[],
    back: [] as { text: string; why: string }[],
    /** Sends hang until released (a slow link). */
    hold: false,
    release: [] as (() => void)[],
    fail: null as string | null,
  };
  const deps: OutboxDeps = {
    ready: () => w.ready,
    program: () => w.program,
    sendText: (_h, _p, text) => {
      const done = () => {
        if (w.fail) return { ok: false as const, message: w.fail };
        w.sent.push(`text:${text}`);
        return { ok: true as const };
      };
      if (!w.hold) return Promise.resolve(done());
      return new Promise((res) => w.release.push(() => res(done())));
    },
    sendKeys: async (_h, _p, keys) => {
      w.sent.push(`keys:${keys.join(",")}`);
      return { ok: true };
    },
    giveBack: (_h, _p, text, why) => w.back.push({ text, why }),
  };
  return { w, deps };
}

const tick = () => new Promise((r) => setTimeout(r, 0));

describe("the outbox: a message typed offline sends on reconnect", () => {
  it("two queued messages go in order, each once, each with its Return", async () => {
    const { w, deps } = world();
    const o = new Outbox();
    expect(o.queue(deps, "h", 1, "first", true)).not.toBeNull();
    expect(o.queue(deps, "h", 1, "second", true)).not.toBeNull();
    // still offline: nothing goes
    await o.flushAll(deps);
    expect(w.sent).toEqual([]);
    expect(o.view("h", 1).map((m) => m.text)).toEqual(["first", "second"]);
    w.ready = true;
    await o.flushAll(deps);
    expect(w.sent).toEqual(["text:first", "keys:enter", "text:second", "keys:enter"]);
    expect(o.view("h", 1)).toEqual([]);
    // and never again
    await o.flushAll(deps);
    expect(w.sent).toHaveLength(4);
  });

  it("a reconnect twice quickly sends nothing twice", async () => {
    const { w, deps } = world();
    const o = new Outbox();
    o.queue(deps, "h", 1, "once", true);
    w.ready = true;
    w.hold = true;
    const a = o.flushAll(deps);
    const b = o.flushAll(deps);
    await tick();
    // the second flush waits for nothing and sends nothing while the first is on its way
    expect(w.release).toHaveLength(1);
    expect(o.view("h", 1)[0]!.sending).toBe(true);
    w.release.shift()!();
    await Promise.all([a, b]);
    await o.flushAll(deps);
    expect(w.sent).toEqual(["text:once", "keys:enter"]);
  });

  it("a waiting message can be taken back (its words return); one on its way cannot", async () => {
    const { w, deps } = world();
    const o = new Outbox();
    const m = o.queue(deps, "h", 1, "never mind", true)!;
    const keep = o.queue(deps, "h", 1, "send this", true)!;
    expect(o.cancel(m.id)?.text).toBe("never mind");
    expect(o.view("h", 1).map((x) => x.text)).toEqual(["send this"]);
    w.ready = true;
    w.hold = true;
    const f = o.flushAll(deps);
    await tick();
    expect(o.cancel(keep.id)).toBeNull();
    w.release.shift()!();
    await f;
    expect(w.sent).toEqual(["text:send this", "keys:enter"]);
  });

  it("a program with its own keys typed into by Send gets no Return", async () => {
    const { w, deps } = world();
    const o = new Outbox();
    o.queue(deps, "h", 1, "ihello", false);
    w.ready = true;
    await o.flushAll(deps);
    expect(w.sent).toEqual(["text:ihello"]);
  });

  it("the program it was written for is gone: nothing is sent (at a prompt it would run), the words go back to the box", async () => {
    const { w, deps } = world();
    const o = new Outbox();
    o.queue(deps, "h", 1, "fix the test", true);
    o.queue(deps, "h", 1, "and push", true);
    w.ready = true;
    w.program = null;
    await o.flushAll(deps);
    expect(w.sent).toEqual([]);
    expect(w.back).toEqual([{ text: "fix the test\nand push", why: "claude is no longer running there: not sent." }]);
    expect(o.view("h", 1)).toEqual([]);
  });

  it("tabs not in yet after the reconnect: it waits for them", async () => {
    const { w, deps } = world();
    const o = new Outbox();
    o.queue(deps, "h", 1, "wait", true);
    w.ready = true;
    w.program = undefined;
    await o.flushAll(deps);
    expect(w.sent).toEqual([]);
    expect(o.view("h", 1)).toHaveLength(1);
  });

  it("a send that fails is not tried again (it may have arrived): it and the ones after it go back, in order", async () => {
    const { w, deps } = world();
    const o = new Outbox();
    o.queue(deps, "h", 1, "one", true);
    o.queue(deps, "h", 1, "two", true);
    w.ready = true;
    w.fail = "No answer from studio-mac.";
    await o.flushAll(deps);
    expect(w.back).toEqual([{ text: "one\ntwo", why: "Not sent: No answer from studio-mac." }]);
    w.fail = null;
    await o.flushAll(deps);
    expect(w.sent).toEqual([]);
  });

  it("only a program known to run there takes a waiting message, and at most a few per pane", () => {
    const { w, deps } = world();
    const o = new Outbox();
    w.program = null;
    expect(o.queue(deps, "h", 1, "ls", true)).toBeNull();
    w.program = undefined;
    expect(o.queue(deps, "h", 1, "ls", true)).toBeNull();
    w.program = "claude";
    expect(o.queue(deps, "h", 1, "   ", true)).toBeNull();
    for (let i = 0; i < OUTBOX_MAX; i++) expect(o.queue(deps, "h", 1, `m${i}`, true)).not.toBeNull();
    expect(o.queue(deps, "h", 1, "one too many", true)).toBeNull();
  });

  it("an unpaired computer's messages are dropped", () => {
    const { deps } = world();
    const o = new Outbox();
    o.queue(deps, "gone", 1, "hi", true);
    o.queue(deps, "kept", 1, "hi", true);
    o.keep((h) => h === "kept");
    expect(o.view("gone", 1)).toEqual([]);
    expect(o.waits("kept")).toBe(true);
  });
});
