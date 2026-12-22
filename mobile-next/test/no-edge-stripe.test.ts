import { readdirSync, readFileSync, statSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

// User rule: no coloured edge stripes anywhere (a red/green/amber bar down one side of a row,
// message or line). State is said with a wash, a dot, a glyph or words.

const ROOT = fileURLToPath(new URL("../src/", import.meta.url));
const files = (dir: string): string[] =>
  readdirSync(dir).flatMap((n) => {
    const p = join(dir, n);
    return statSync(p).isDirectory() ? files(p) : /\.tsx?$/.test(n) ? [p] : [];
  });

describe("no coloured edge stripes", () => {
  it("no side border takes a colour token, and no thin bar view is painted one", () => {
    const hits: string[] = [];
    for (const f of files(ROOT)) {
      const src = readFileSync(f, "utf8");
      src.split("\n").forEach((line, i) => {
        if (/border(Left|Right|Start|End)Color:\s*colors\./.test(line)) hits.push(`${f}:${i + 1}`);
        if (/\b(bar|stripe|edge)\s*:\s*\{\s*width:\s*[1-4]\b/.test(line)) hits.push(`${f}:${i + 1}`);
      });
    }
    expect(hits).toEqual([]);
  });
  it("an error or caution is a note in its colour (the boards' `note`), not a bar", () => {
    const n = readFileSync(join(ROOT, "ui/Notice.tsx"), "utf8");
    expect(n).toContain('const color = tone === "red" ? colors.error : tone === "amber" ? colors.warning : colors.textMuted;');
    expect(n).not.toContain("styles.bar");
    expect(n).not.toMatch(/border(Left|Start)Width/);
  });
});
