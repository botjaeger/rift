import { readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

// Every copy that lands gives the copy haptic (haptics.ts `copied`): a screen that writes the
// clipboard calls it, or hands the copy to one that does. runtime.ts's clipboard is the
// computer's copy (OSC 52): fleet marks `copiedAt`, and StreamTerminal's Copied flash ticks.
const src = join(__dirname, "..", "src");
const files = (dir: string): string[] =>
  readdirSync(dir).flatMap((n) => {
    const p = join(dir, n);
    return statSync(p).isDirectory() ? files(p) : /\.tsx?$/.test(n) ? [p] : [];
  });
const handsOver = new Set([join(src, "runtime.ts")]);

describe("copy haptic", () => {
  it("every clipboard write ticks", () => {
    const writers = files(src).filter((f) => readFileSync(f, "utf8").includes("Clipboard.setStringAsync"));
    expect(writers.length).toBeGreaterThan(0);
    for (const f of writers.filter((w) => !handsOver.has(w))) {
      expect(readFileSync(f, "utf8"), f).toMatch(/copied as copyTick[\s\S]*copyTick\(\)/);
    }
  });

  it("the computer's copy ticks through the Copied flash", () => {
    const t = readFileSync(join(src, "ui", "StreamTerminal.tsx"), "utf8");
    expect(t).toMatch(/const flashCopied = useCallback\(\(\) => \{\s*flash\(\);\s*copyTick\(\);/);
    expect(t).toMatch(/programCopy[\s\S]*flashCopied\(\)/);
  });
});
