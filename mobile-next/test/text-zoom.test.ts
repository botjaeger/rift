import { describe, expect, it } from "vitest";
import { keepTextZoom, TEXT_ZOOM_SAVE_MS } from "../src/textZoom";
import { DEFAULT_SETTINGS, loadSettings, MemoryStore, saveSettings } from "../src/stores";

/** A store, the kept zoom and a clock the test moves. */
function rig(saved: number, ready = true) {
  const state = { ready, textZoom: saved };
  const storeFns = new Set<() => void>();
  const keptFns = new Set<(z: number) => void>();
  let kept = 1;
  const saves: number[] = [];
  let now = 0;
  const timers: { at: number; fn: () => void; id: number }[] = [];
  let ids = 0;
  const stop = keepTextZoom({
    subscribe: (fn) => (storeFns.add(fn), () => void storeFns.delete(fn)),
    snapshot: () => state,
    save: (z) => {
      saves.push(z);
      state.textZoom = z;
    },
    setKept: (z) => {
      kept = z;
      for (const fn of keptFns) fn(z);
      return z;
    },
    onKept: (fn) => (keptFns.add(fn), () => void keptFns.delete(fn)),
    setTimer: (fn, ms) => {
      const id = ++ids;
      timers.push({ at: now + ms, fn, id });
      return id;
    },
    clearTimer: (id) => {
      const i = timers.findIndex((t) => t.id === id);
      if (i >= 0) timers.splice(i, 1);
    },
  });
  return {
    state,
    saves,
    stop,
    get kept() {
      return kept;
    },
    /** A pinch or a − / + tap: the kept zoom changes (paneView.ts `setKeptZoom`). */
    zoom: (z: number) => {
      kept = z;
      for (const fn of keptFns) fn(z);
    },
    publish: () => {
      for (const fn of storeFns) fn();
    },
    advance: (ms: number) => {
      now += ms;
      for (const t of [...timers].filter((t) => t.at <= now)) {
        timers.splice(timers.indexOf(t), 1);
        t.fn();
      }
    },
  };
}

describe("Settings › Text size", () => {
  it("starts every pane at the saved zoom once the settings are read, saving nothing for it", () => {
    const r = rig(1.3, false);
    expect(r.kept).toBe(1);
    r.state.ready = true;
    r.publish();
    expect(r.kept).toBe(1.3);
    r.advance(TEXT_ZOOM_SAVE_MS * 2);
    expect(r.saves).toEqual([]);
  });

  it("saves a change once it has settled: a pinch's steps make one save", () => {
    const r = rig(1);
    r.zoom(1.1);
    r.advance(100);
    r.zoom(1.2);
    r.advance(100);
    r.zoom(1.25);
    expect(r.saves).toEqual([]);
    r.advance(TEXT_ZOOM_SAVE_MS);
    expect(r.saves).toEqual([1.25]);
  });

  it("saves nothing when the zoom came back to the saved one", () => {
    const r = rig(1);
    r.zoom(1.4);
    r.zoom(1);
    r.advance(TEXT_ZOOM_SAVE_MS);
    expect(r.saves).toEqual([]);
  });

  it("stops listening once stopped", () => {
    const r = rig(1);
    r.zoom(1.4);
    r.stop();
    r.advance(TEXT_ZOOM_SAVE_MS);
    expect(r.saves).toEqual([]);
  });

  it("keeps the zoom and Haptics across a restart, clamped; absent before: 100% and on", async () => {
    const kv = new MemoryStore();
    expect(await loadSettings(kv)).toMatchObject({ textZoom: 1, haptics: true });
    await saveSettings(kv, { ...DEFAULT_SETTINGS, textZoom: 1.5, haptics: false });
    expect(await loadSettings(kv)).toMatchObject({ textZoom: 1.5, haptics: false });
    await saveSettings(kv, { ...DEFAULT_SETTINGS, textZoom: 9 });
    expect((await loadSettings(kv)).textZoom).toBe(2);
    await kv.set("rift.settings", JSON.stringify({ askBeforeRun: true }));
    expect(await loadSettings(kv)).toMatchObject({ textZoom: 1, haptics: true });
  });
});

describe("Fast Refresh: a listener on a module that outlives runtime.ts", () => {
  it("the kept-zoom listener is stopped when runtime.ts is replaced", async () => {
    const { readFileSync } = await import("node:fs");
    const src = readFileSync(new URL("../src/runtime.ts", import.meta.url), "utf8");
    // at load, never bare: an edit would add one more listener calling the old fleet's save
    expect(src).not.toMatch(/^keepTextZoom\(/m);
    expect(src).toContain("const stopTextZoom = keepTextZoom(");
    expect(src).toContain("hot?.dispose(stopTextZoom)");
  });
});
