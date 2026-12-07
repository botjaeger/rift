import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { storedScreenView } from "../src/ui/paneLoad";
import { decodeScreen, encodeScreen, LastScreens, SCREEN_MAX_BYTES, SCREEN_VERSION, SCREENS_MAX, SCREENS_MAX_BYTES, screenName, type ScreenFileStore } from "../src/lastScreen";

const NOW = 1_800_000_000_000;
const snap = (rows: string) => `RIFTSCR1 80 24\n\x1b[?25l${rows}`;

/** The native files, in memory: what was written, when, and how big. */
function files() {
  const map = new Map<string, { text: string; at: number }>();
  let clock = NOW;
  const store: ScreenFileStore & { map: typeof map } = {
    map,
    screenList: async () => [...map].map(([name, f]) => ({ name, bytes: f.text.length, at: f.at })),
    screenRead: async (name) => map.get(name)?.text ?? null,
    screenWrite: async (name, text) => {
      map.set(name, { text, at: clock++ });
      return true;
    },
    screenDelete: async (name) => {
      map.delete(name);
    },
  };
  return store;
}

describe("the last screen kept per pane", () => {
  it("a stored screen comes back for its pane only, with its time", async () => {
    const f = files();
    const a = new LastScreens(f, () => NOW);
    await a.save("hostA", 3, snap("hello"), NOW - 5_000);
    // a new run (a launch): nothing in memory, read from the file
    const b = new LastScreens(f, () => NOW);
    expect(b.peek("hostA", 3)).toBeUndefined();
    expect(await b.load("hostA", 3)).toEqual({ host: "hostA", pane: 3, at: NOW - 5_000, data: snap("hello") });
    expect(b.peek("hostA", 3)?.data).toBe(snap("hello"));
    expect(await b.load("hostA", 4)).toBeNull();
    expect(await b.load("hostB", 3)).toBeNull();
  });

  it("file names are letters, digits and _ only, one host never another's prefix", () => {
    expect(screenName("ab/c+=", 7)).toMatch(/^[A-Za-z0-9_]+$/);
    expect(screenName("ab", 1).startsWith(screenName("a", 1).split("_")[0]! + "_")).toBe(false);
  });

  it("a corrupt, old-version, other-pane or oversized file is ignored and deleted", async () => {
    const good = { host: "h", pane: 1, at: NOW - 1, data: snap("x") };
    const bad: Record<string, string> = {
      corrupt: "{not json",
      version: JSON.stringify({ ...JSON.parse(encodeScreen(good)), v: SCREEN_VERSION + 1 }),
      oldVersion: JSON.stringify({ ...JSON.parse(encodeScreen(good)), v: 0 }),
      otherPane: encodeScreen({ ...good, pane: 2 }),
      otherHost: encodeScreen({ ...good, host: "other" }),
      future: encodeScreen({ ...good, at: NOW + 3_600_000 }),
      noTime: JSON.stringify({ ...JSON.parse(encodeScreen(good)), at: "9:38" }),
      notSnapshot: encodeScreen({ ...good, data: "\x1b]52;c;aGk=\x07" }),
      tooBig: encodeScreen({ ...good, data: snap("x".repeat(SCREEN_MAX_BYTES)) }),
      array: "[]",
      nul: "null",
    };
    for (const [why, text] of Object.entries(bad)) {
      const f = files();
      f.map.set(screenName("h", 1), { text, at: NOW });
      expect(await new LastScreens(f, () => NOW).load("h", 1), why).toBeNull();
      expect(f.map.size, `${why} is deleted`).toBe(0);
    }
    // and the good one passes the same door
    expect(decodeScreen(encodeScreen(good), "h", 1, NOW)).toEqual(good);
  });

  it("a snapshot over the pane's cap is not kept", async () => {
    const f = files();
    await new LastScreens(f, () => NOW).save("h", 1, snap("y".repeat(SCREEN_MAX_BYTES)));
    expect(f.map.size).toBe(0);
  });

  it("past the total size, the oldest screens go first, never the one just kept", async () => {
    const f = files();
    const s = new LastScreens(f, () => NOW);
    const big = snap("z".repeat(Math.floor(SCREEN_MAX_BYTES * 0.9)));
    const n = Math.ceil(SCREENS_MAX_BYTES / big.length) + 2;
    for (let p = 0; p < n; p++) await s.save("h", p, big);
    const left = [...f.map.keys()];
    const total = [...f.map.values()].reduce((t, x) => t + x.text.length, 0);
    expect(total).toBeLessThanOrEqual(SCREENS_MAX_BYTES);
    expect(left).toContain(screenName("h", n - 1));
    expect(left).not.toContain(screenName("h", 0));
    // what went is gone from memory too: it does not paint
    expect(s.peek("h", 0)).toBeUndefined();
  });

  it("past the count, the oldest go first", async () => {
    const f = files();
    const s = new LastScreens(f, () => NOW);
    for (let p = 0; p < SCREENS_MAX + 3; p++) await s.save("h", p, snap(`p${p}`));
    expect(f.map.size).toBe(SCREENS_MAX);
    expect(f.map.has(screenName("h", 0))).toBe(false);
    expect(f.map.has(screenName("h", SCREENS_MAX + 2))).toBe(true);
  });

  it("a closed pane's screen goes; an unpaired computer's all go; other computers' stay", async () => {
    const f = files();
    const s = new LastScreens(f, () => NOW);
    await s.save("h", 1, snap("1"));
    await s.save("h", 2, snap("2"));
    await s.save("h", 3, snap("3"));
    await s.save("other", 1, snap("o"));
    await s.keepPanes("h", [1, 3]);
    expect(await s.load("h", 2)).toBeNull();
    expect((await s.load("h", 1))?.data).toBe(snap("1"));
    await s.forget("h", 3);
    expect(f.map.has(screenName("h", 3))).toBe(false);
    await s.forget("h");
    expect([...f.map.keys()]).toEqual([screenName("other", 1)]);
    expect(s.peek("h", 1)).toBeUndefined();
    await s.keepHosts([]);
    expect(f.map.size).toBe(0);
  });

  it("without native files (Android, web) it lasts the run only, and nothing fails", async () => {
    const s = new LastScreens(null, () => NOW);
    await s.save("h", 1, snap("x"));
    expect((await s.load("h", 1))?.data).toBe(snap("x"));
    expect(await new LastScreens(null, () => NOW).load("h", 1)).toBeNull();
    await s.forget("h");
    expect(await s.load("h", 1)).toBeNull();
  });

  it("a failing file system loses the screen, never the app", async () => {
    const f = files();
    f.screenRead = async () => {
      throw new Error("disk");
    };
    expect(await new LastScreens(f, () => NOW).load("h", 1)).toBeNull();
  });
});

describe("opening a pane paints the stored screen first, then goes live", () => {
  const view = (p: Partial<Parameters<typeof storedScreenView>[0]> = {}) => storedScreenView({ stored: true, closed: false, fullScreen: false, blocks: false, screen: false, ...p });
  it("a shell pane whose blocks are not here yet shows the stored screen in their place, with its time", () => {
    expect(view()).toEqual({ paint: true, shown: true });
    // the blocks came: they show, live
    expect(view({ blocks: true })).toEqual({ paint: false, shown: false });
    // nothing stored, or the pane closed: nothing painted
    expect(view({ stored: false })).toEqual({ paint: false, shown: false });
    expect(view({ closed: true })).toEqual({ paint: false, shown: false });
  });
  it("a full-screen pane's terminal holds the stored screen until the live one comes", () => {
    expect(view({ fullScreen: true })).toEqual({ paint: false, shown: true });
    expect(view({ fullScreen: true, screen: true })).toEqual({ paint: false, shown: false });
  });
  it("the page hands the stored screen to the terminal, shown in place of blocks not here yet", () => {
    const pane = readFileSync(new URL("../src/app/host/[key]/pane/[id].tsx", import.meta.url), "utf8");
    expect(pane).toContain("const screenShown = fullScreen || storedView.paint;");
    expect(pane).toMatch(/<StreamTerminal[\s\S]*?shown=\{screenShown\}[\s\S]*?stored=\{stored\}[\s\S]*?\/>/);
    expect(pane).toContain("heldSince: loaded ? (host.lastSeen ?? waitingSince) : storedView.shown && stored ? stored.at : null,");
  });
  it("unpairing a computer forgets its stored screens", () => {
    const computer = readFileSync(new URL("../src/app/computer.tsx", import.meta.url), "utf8");
    expect(computer).toMatch(/fleet\.unpair\([^)]*\);?[\s\S]{0,200}lastScreens\.forget\(host\.record\.key\)/);
  });
  it("the terminal paints it before anything else, and keeps only the computer's own screens", () => {
    const st = readFileSync(new URL("../src/ui/StreamTerminal.tsx", import.meta.url), "utf8");
    expect(st).toMatch(/if \(view\?\.restore\) return void view\.restore\(storedData\)/);
    expect(st).toMatch(/\?\.snapshot\?\.\(SCREEN_MAX_BYTES\)/);
    const swift = readFileSync(new URL("../modules/rift-term/ios/RiftTermView.swift", import.meta.url), "utf8");
    // a painted stored screen tells the page nothing (it waits for the live one) and is never kept again
    expect(swift).toMatch(/if rift_view_restored\(core\) \{ return \}/);
    expect(swift).toMatch(/guard rift_view_generation\(core\) == 0 else \{ return false \}/);
  });
});
