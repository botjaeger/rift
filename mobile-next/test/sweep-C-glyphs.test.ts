import { readdirSync, readFileSync, statSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { join, relative } from "node:path";
import { describe, expect, it } from "vitest";

// The class "text in a fixed-size control grows with system text size", a glyph's shape: a status
// dot written as a text glyph (●) grows with the words beside it. In the Computers sheet's summary
// ("● 1 needs you") it became a 30 pt disc at AX5. A status glyph is its own Text, capped at
// CONTROL_FONT_SCALE, and never shares a Text with words (which must keep growing).
describe("the class: a status glyph grows with the text size", () => {
  const src = fileURLToPath(new URL("../src", import.meta.url));
  const files: string[] = [];
  const walk = (dir: string) => {
    for (const name of readdirSync(dir)) {
      const p = join(dir, name);
      if (statSync(p).isDirectory()) walk(p);
      else if (p.endsWith(".tsx")) files.push(p);
    }
  };
  walk(src);

  it("every Text holding a ● holds the glyph alone and is capped", () => {
    const misses: string[] = [];
    for (const f of files) {
      const text = readFileSync(f, "utf8");
      for (const m of text.matchAll(/<Text\b([^>]*)>([^<]*●[^<]*)<\/Text>/g)) {
        const attrs = m[1] ?? "";
        const body = m[2] ?? "";
        const words = body.replace(/[●\s{}"'`]/g, "");
        if (!/maxFontSizeMultiplier=\{CONTROL_FONT_SCALE\}/.test(attrs) || words !== "") misses.push(`${relative(src, f)}: ${body.trim()}`);
      }
    }
    // no ● glyph may be left at all (the dots are drawn Views now); any that comes back is held to this
    expect(misses).toEqual([]);
  });
});
