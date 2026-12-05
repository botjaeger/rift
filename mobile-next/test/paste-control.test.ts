import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

// iOS ignores a tap on its paste control (UIPasteControl) when anything covers or clips it, and the
// simulator does not check: the Attach sheet's Paste did nothing on a phone once its control got
// negative margins (the line under it drawn over its foot, its head past the card's clipped edge).
describe("the class: something covers or clips the system paste control", () => {
  const files: string[] = [];
  const walk = (dir: string) => {
    for (const f of readdirSync(dir)) {
      const p = join(dir, f);
      if (statSync(p).isDirectory()) walk(p);
      else if (/\.tsx$/.test(f)) files.push(p);
    }
  };
  walk(new URL("../src", import.meta.url).pathname);
  const uses = files.flatMap((f) => {
    const src = readFileSync(f, "utf8");
    return [...src.matchAll(/<SystemPasteButton\b(?:[^>]|=>)*?style=\{styles\.(\w+)\}/g)].map((m) => ({ f, src, name: m[1] }));
  });

  it("finds every paste control", () => {
    expect(uses.length).toBeGreaterThan(0);
  });

  it("no paste control's style has a negative margin", () => {
    for (const { f, src, name } of uses) {
      const style = src.match(new RegExp(`\\n\\s*${name}: \\{([^}]*)\\}`));
      expect(style, `${f}: styles.${name}`).not.toBeNull();
      expect(style![1], `${f}: styles.${name}`).not.toMatch(/margin\w*:\s*-/);
    }
  });
});
