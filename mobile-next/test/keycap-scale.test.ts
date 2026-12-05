import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

// A key cap is a fixed-size key beside icons that never scale: its label grows with the system's
// text size only up to CONTROL_FONT_SCALE, or at the accessibility sizes it spills out of the key
// (the key bar's "Esc" and "Tab" were cut to a giant "E" and "T").
describe("the class: text in a fixed-size key grows with the system's text size", () => {
  const files: string[] = [];
  const walk = (dir: string) => {
    for (const f of readdirSync(dir)) {
      const p = join(dir, f);
      if (statSync(p).isDirectory()) walk(p);
      else if (/\.tsx$/.test(f)) files.push(p);
    }
  };
  walk(new URL("../src", import.meta.url).pathname);

  it("every key cap label is capped", () => {
    // a key cap's label: a <Text> styled `keyText`, or the key bar's `styles.label`
    const caps = files.flatMap((f) =>
      [...readFileSync(f, "utf8").matchAll(/<Text\b[^>]*\bstyles\.(?:keyText|label)\b[^>]*>/g)]
        .filter((m) => m[0].includes("keyText") || f.endsWith("ControlRow.tsx"))
        .map((m) => ({ f, tag: m[0] })),
    );
    expect(caps.length).toBeGreaterThanOrEqual(3);
    for (const c of caps) expect(c.tag, c.f).toMatch(/maxFontSizeMultiplier=\{CONTROL_FONT_SCALE\}/);
  });
});
