import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { BUILTIN_THEMES } from "../src/themes.data";
import { contrast, paletteFrom } from "../src/ui/palette";

import { confirmNeeds, hostValue, keyRowStatus, notifyExample, notifySummary, onlineFirst, placeWord, shortAfter, shownHosts, unpairFooter, updateLine } from "../src/ui/settingsText";

const lan = { status: "open", path: { kind: "lan", address: "10.0.0.2:7000" } } as const;
const relay = { status: "open", path: { kind: "relay", url: "wss://r.example" } } as const;
const away = { status: "closed", path: null } as const;

describe("Settings words (the Settings board)", () => {
  it("shortAfter: 30 s, 1 min, 5 min", () => {
    expect(shortAfter(10_000)).toBe("10 s");
    expect(shortAfter(30_000)).toBe("30 s");
    expect(shortAfter(60_000)).toBe("1 min");
    expect(shortAfter(300_000)).toBe("5 min");
  });

  it("placeWord says where a computer is", () => {
    expect(placeWord(lan)).toBe("This network");
    expect(placeWord(relay)).toBe("Over the relay");
    expect(placeWord(away)).toBe("Can’t reach it");
    expect(placeWord({ status: "offline", path: null })).toBe("Offline");
    expect(placeWord({ status: "connecting", path: null })).toBe("Connecting…");
    expect(placeWord({ status: "failed", path: null })).toBe("Can’t reach it");
  });

  it("hostValue: the round trip in mono, else the state in words", () => {
    expect(hostValue(lan, 114)).toEqual({ text: "114ms", mono: true });
    expect(hostValue(lan, null)).toEqual({ text: "Connected", mono: false });
    expect(hostValue({ status: "connecting", path: null }, null).text).toBe("Connecting…");
    expect(hostValue(away, null).text).toBe("Offline");
    expect(hostValue({ status: "offline", path: null }, null).text).toBe("Offline");
    expect(hostValue({ status: "failed", path: null, failure: "gave_up" }, null).text).toBe("Offline");
    expect(hostValue({ status: "failed", path: null, failure: "host_quit" }, null).text).toBe("Rift quit");
    expect(hostValue({ status: "failed", path: null, failure: "remote_off" }, null).text).toBe("Remote access off");
  });

  it("0, 2, 4, 5 and 12 computers: connected first, at most four rows before All computers", () => {
    expect([0, 2, 4, 5, 12].map(shownHosts)).toEqual([0, 2, 4, 3, 3]);
    const h = (key: string, status: "open" | "closed") => ({ key, conn: { status } });
    expect(onlineFirst([h("a", "closed"), h("b", "open"), h("c", "closed"), h("d", "open")]).map((x) => x.key)).toEqual(["b", "d", "a", "c"]);
  });

  it("notifySummary: what alerts, with the phone's own commands", () => {
    expect(notifySummary({ notifyPolicy: "all", notifyMyCommands: false, notifyAiLimit: true })).toBe("Everything");
    expect(notifySummary({ notifyPolicy: "failures", notifyMyCommands: true, notifyAiLimit: true })).toBe("Failures");
    expect(notifySummary({ notifyPolicy: "off", notifyMyCommands: true, notifyAiLimit: true })).toBe("Mine only");
    expect(notifySummary({ notifyPolicy: "off", notifyMyCommands: false, notifyAiLimit: true })).toBe("AI limits");
    expect(notifySummary({ notifyPolicy: "off", notifyMyCommands: false, notifyAiLimit: false })).toBe("Off");
  });

  it("notifyExample is the alert as the app posts it, the command only when shown", () => {
    expect(notifyExample("build-box", true)).toEqual({ title: "✕ 1 · npm test", sub: "Failed after 42s · build-box · api" });
    expect(notifyExample(null, true).sub).toBe("Failed after 42s · your computer · api");
    expect(JSON.stringify(notifyExample("build-box", false))).not.toContain("npm test");
  });

  it("confirmNeeds names only what is missing", () => {
    expect(confirmNeeds(true, true)).toBeUndefined();
    expect(confirmNeeds(true, false)).toBe("Needs Ask before running");
    expect(confirmNeeds(false, true)).toBe("Needs App lock");
    expect(confirmNeeds(false, false)).toBe("Needs App lock and Ask before running");
  });

  it("keyRowStatus says what a tap does", () => {
    expect(keyRowStatus(6)).toBe("Row is full. Tap a key to take it out.");
    expect(keyRowStatus(5)).toBe("Room for 1 more. Tap a key below.");
  });

  it("updateLine: idle, checking, none, failed, downloading, ready", () => {
    expect(updateLine({ state: "idle", at: null }, false)).toEqual({ failed: false });
    expect(updateLine({ state: "checking", at: null }, false)).toEqual({ value: "Checking…", failed: false });
    expect(updateLine({ state: "none", at: 1 }, false)).toEqual({ value: "Up to date", failed: false });
    expect(updateLine({ state: "failed", at: 1 }, false)).toEqual({ detail: "Could not check. Tap to try again.", failed: true });
    expect(updateLine({ state: "downloaded", at: 1 }, false)).toEqual({ detail: "Downloading the update…", failed: false });
    expect(updateLine({ state: "none", at: 1 }, true)).toEqual({ detail: "An update is ready and applies when the app restarts.", failed: false });
  });

  it("unpairFooter: what it does, and what is left to do while offline", () => {
    expect(unpairFooter("Mac", true)).toBe("Mac forgets this phone. Pairing again needs a new code.");
    expect(unpairFooter("Mac", false)).toBe("This phone forgets Mac. It is offline, so remove this phone there too.");
  });
});

describe("Settings board colours", () => {
  const rows = readFileSync(fileURLToPath(new URL("../src/ui/Rows.tsx", import.meta.url)), "utf8");

  it("the chosen segment is the accent's words on its own ground, readable in every builtin theme", () => {
    expect(rows).toMatch(/segmentOn: \{[^}]*backgroundColor: colors\.segmentOn/);
    expect(rows).toMatch(/segmentTextOn: \{[^}]*color: colors\.accent/);
    for (const t of BUILTIN_THEMES) {
      const c = paletteFrom(t);
      expect(contrast(c.accent, c.segmentOn), t.name).toBeGreaterThanOrEqual(3);
    }
  });

  it("the switch is the accent when on, an outline when off", () => {
    expect(rows).toMatch(/trackOn: \{[^}]*backgroundColor: colors\.accent/);
    expect(rows).toMatch(/track: \{[^}]*borderWidth/);
  });
});
