import { readdirSync, readFileSync, statSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { join, relative } from "node:path";
import { describe, expect, it } from "vitest";
import { spokenLabel } from "../src/ui/format";

describe("spokenLabel and case", () => {
  it("a part said again in another case is not said twice", () => {
    // the Connection sheet's path row: its state word, then its note opening with the same words
    expect(spokenLabel("This network", "192.168.1.7", "in use", "In use · 1 ms")).toBe("This network, 192.168.1.7, in use, 1 ms");
    expect(spokenLabel("Access", "View only", "view only")).toBe("Access, View only");
  });
});

// The class "a screen-reader label says a part twice", second shape: a label written as a template
// literal that joins two interpolated parts (`${a}, ${b}`), where nothing stops b from saying a again.
// Such labels go through spokenLabel. Listed exceptions join a part to a number or fixed words.
describe("the class: a label joining interpolated parts by hand", () => {
  const src = fileURLToPath(new URL("../src", import.meta.url));
  const files: string[] = [];
  const walk = (dir: string) => {
    for (const f of readdirSync(dir)) {
      const p = join(dir, f);
      if (statSync(p).isDirectory()) walk(p);
      else if (/\.tsx?$/.test(f)) files.push(p);
    }
  };
  walk(src);
  // a part then a position or fixed words: nothing there can repeat the part
  const ALLOWED = [
    "app/control-keys.tsx: accessibilityLabel={`${keyName(k)}, ${i + 1} of ${MAX_ROW_KEYS}`}",
    'ui/Composer.tsx: accessibilityLabel={`${r.text}, ${r.source}${first ? ", Return takes it" : ""}`}',
    "ui/Composer.tsx: accessibilityLabel={`${m.text}. ${m.sending ?",
  ];

  it("no label template joins two interpolations with a comma or a full stop", () => {
    const hits: string[] = [];
    for (const f of files) {
      for (const m of readFileSync(f, "utf8").matchAll(/accessibilityLabel=\{`\$\{[^`]*?\}[,.] \$\{[^`]*?`\}?/g)) {
        const hit = `${relative(src, f)}: ${m[0]}`;
        if (!ALLOWED.some((a) => hit.startsWith(a))) hits.push(hit);
      }
    }
    expect(hits).toEqual([]);
  });
});
