import { describe, expect, it } from "vitest";
import { readFileSync } from "node:fs";
import { NOT_TRACKING_MS, dropNotTracking, notTracking, tapAction } from "../src/terminal";

describe("tapAction", () => {
  it("clicks a program at its own size, clicks then falls back to the keyboard when held tall, else the keyboard", () => {
    expect(tapAction({ fullScreen: true, altScreen: true })).toBe("click");
    expect(tapAction({ fullScreen: false, altScreen: true })).toBe("click-or-keyboard");
    expect(tapAction({ fullScreen: false })).toBe("keyboard");
    expect(tapAction({ fullScreen: false, altScreen: false })).toBe("keyboard");
  });
  it("tells the gateway's not-tracking refusal from other errors", () => {
    expect(notTracking("the program does not track the mouse")).toBe(true);
    expect(notTracking("the window in use keeps its size: a tap has no cell to land on")).toBe(false);
  });
});

describe("a program leaving the screen", () => {
  it("takes its not-tracking refusal with it: the shell's terminal under it shows no stale line", () => {
    const t = readFileSync(new URL("../src/ui/StreamTerminal.tsx", import.meta.url), "utf8");
    expect(t).toContain("if (!info.alt && !info.wheel) setError(dropNotTracking);");
  });
});

describe("a program that takes no clicks (htop without mouse tracking)", () => {
  const t = readFileSync(new URL("../src/ui/StreamTerminal.tsx", import.meta.url), "utf8");
  it("drops only the not-tracking refusal", () => {
    expect(dropNotTracking("The program does not track the mouse.")).toBeNull();
    expect(dropNotTracking("Not connected.")).toBe("Not connected.");
    expect(dropNotTracking(null)).toBeNull();
  });
  it("says it once: the refusal goes after a few seconds, and with the next tap", () => {
    expect(NOT_TRACKING_MS).toBeGreaterThanOrEqual(2000);
    expect(NOT_TRACKING_MS).toBeLessThanOrEqual(6000);
    // the timer, for this refusal only (a newer error stays)
    expect(t).toMatch(/if \(!error \|\| !notTracking\(error\)\) return;\s*const t = setTimeout\(\(\) => setError\(\(cur\) => \(cur === error \? null : cur\)\), NOT_TRACKING_MS\);\s*return \(\) => clearTimeout\(t\);/);
    // the next tap, before it is sent
    expect(t).toMatch(/const onTapCell = \(e: \{ nativeEvent: TapCell \}\) => \{\s*const t = e\.nativeEvent;\s*\/\/[^\n]*\n\s*setError\(dropNotTracking\);/);
  });
});
