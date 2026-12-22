import { readdirSync, readFileSync, statSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { spokenLabel } from "../src/ui/format";

describe("spokenLabel", () => {
  it("drops the empty parts and a part already said", () => {
    expect(spokenLabel("project1", null, "Idle", "Idle")).toBe("project1, Idle");
    expect(spokenLabel("project1", "Idle", "Idle · last: less big.txt")).toBe("project1, Idle, last: less big.txt");
    expect(spokenLabel("build", "", false, undefined, "Working 2:23", "make · running")).toBe("build, Working 2:23, make · running");
    // a letter that lower-cases to two code units never shifts the cut
    expect(spokenLabel("İzmir", "İzmir · build")).toBe("İzmir, build");
  });
});

// The class: a label built from parts that can repeat ("project1, Idle, Idle"). Every label joins
// its parts through spokenLabel, never a hand-rolled filter-and-join.
describe("the class: a screen reader label says a part twice", () => {
  const files: string[] = [];
  const walk = (dir: string) => {
    for (const f of readdirSync(dir)) {
      const p = join(dir, f);
      if (statSync(p).isDirectory()) walk(p);
      else if (/\.tsx?$/.test(f)) files.push(p);
    }
  };
  walk(fileURLToPath(new URL("../src", import.meta.url)));

  it("no label joins its parts by hand", () => {
    const hand = files.filter((f) => /\.filter\(Boolean\)\.join\(", "\)/.test(readFileSync(f, "utf8")));
    expect(hand).toEqual([]);
  });
});
