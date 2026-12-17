import { describe, expect, it, vi } from "vitest";
import { HOLD_TRIES, Holds, type HoldDeps } from "../src/holds";
import { PendingStore } from "../src/pending";

const BOX = "mac:12";
const ok = { ok: true as const };
const no = (code: string) => ({ ok: false as const, code, message: code });

function setup(over: Partial<HoldDeps> = {}) {
  const store = new PendingStore();
  const deps = {
    canHold: vi.fn<HoldDeps["canHold"]>(() => true),
    holdUpload: vi.fn<HoldDeps["holdUpload"]>(async () => ({ ok: true, file: "f1.png" })),
    attachHeld: vi.fn<HoldDeps["attachHeld"]>(async () => ok),
    uploadImage: vi.fn<HoldDeps["uploadImage"]>(async () => ok),
    dropHeld: vi.fn<HoldDeps["dropHeld"]>(),
  };
  const holds = new Holds({ ...deps, ...over });
  const sync = () => holds.sync(store.boxes());
  store.subscribe(sync);
  const add = (item: Parameters<PendingStore["add"]>[1] = { kind: "image", b64: "AAAA" }) => {
    store.add(BOX, item);
    const it = store.view(BOX).items.at(-1)!;
    if (it.kind === "text") throw new Error("text");
    return it;
  };
  return { store, deps, holds, sync, add };
}
const settled = () => new Promise((done) => setTimeout(done, 0));

describe("attachments sent ahead", () => {
  it("goes as soon as it waits, once, and Send only pastes it", async () => {
    const t = setup();
    const item = t.add();
    t.sync();
    expect(t.deps.holdUpload.mock.calls).toEqual([["mac", 12, "AAAA", undefined]]);
    expect(await t.holds.deliver("mac", 12, item)).toEqual({ result: ok, ahead: true });
    expect(t.deps.attachHeld.mock.calls).toEqual([["mac", 12, "f1.png", "image"]]);
    expect(t.deps.uploadImage).not.toHaveBeenCalled();
    // it leaves the box: the program has the file, so it is not deleted
    t.store.clearTokens(BOX, "");
    t.store.keep(() => false);
    await settled();
    expect(t.deps.dropHeld).not.toHaveBeenCalled();
  });
  it("Send waits for one still on its way", async () => {
    let done!: (r: { ok: true; file: string }) => void;
    const t = setup({ holdUpload: () => new Promise((r) => (done = r)) });
    const sent = t.holds.deliver("mac", 12, t.add());
    await settled();
    expect(t.deps.attachHeld).not.toHaveBeenCalled();
    done({ ok: true, file: "late.png" });
    expect((await sent).ahead).toBe(true);
    expect(t.deps.attachHeld).toHaveBeenCalledWith("mac", 12, "late.png", "image");
  });
  it("an older computer, a failed hold and a file gone from the computer get the whole upload", async () => {
    for (const over of [{ canHold: () => false }, { holdUpload: async () => no("busy") }, { holdUpload: () => Promise.reject(new Error("x")) }, { attachHeld: async () => no("no_file") }] as Partial<HoldDeps>[]) {
      const t = setup(over);
      const item = t.add({ kind: "file", name: "a.txt", b64: "aGk=", ext: "txt" });
      expect(await t.holds.deliver("mac", 12, item)).toEqual({ result: ok, ahead: false });
      expect(t.deps.uploadImage.mock.calls).toEqual([["mac", 12, "aGk=", "txt"]]);
    }
  });
  it("a refused paste keeps the file for the next Send", async () => {
    const attachHeld = vi.fn<HoldDeps["attachHeld"]>(async () => ok).mockResolvedValueOnce(no("busy"));
    const t = setup({ attachHeld });
    const item = t.add();
    expect((await t.holds.deliver("mac", 12, item)).result).toMatchObject({ code: "busy" });
    expect((await t.holds.deliver("mac", 12, item)).result).toEqual(ok);
    expect(t.deps.uploadImage).not.toHaveBeenCalled();
    expect(t.deps.holdUpload).toHaveBeenCalledTimes(1);
  });
  it("an item removed from the box is deleted from the computer, also one still on its way", async () => {
    let done!: (r: { ok: true; file: string }) => void;
    const t = setup({ holdUpload: () => new Promise((r) => (done = r)) });
    t.add();
    t.store.keep(() => false);
    done({ ok: true, file: "gone.png" });
    await settled();
    expect(t.deps.dropHeld.mock.calls).toEqual([["mac", "gone.png"]]);
  });
  it("waits for the computer, and goes again after a lost connection, a few times only", async () => {
    let online = false;
    const holdUpload = vi.fn<HoldDeps["holdUpload"]>(async () => no("disconnected"));
    const t = setup({ canHold: () => online, holdUpload });
    t.add();
    expect(holdUpload).not.toHaveBeenCalled();
    online = true;
    for (let i = 0; i < HOLD_TRIES + 3; i++) {
      t.sync();
      await settled();
    }
    expect(holdUpload).toHaveBeenCalledTimes(HOLD_TRIES);
  });
  it("a long text is never sent ahead", () => {
    const t = setup();
    t.store.add(BOX, { kind: "text", text: "long" });
    expect(t.deps.holdUpload).not.toHaveBeenCalled();
  });
});
