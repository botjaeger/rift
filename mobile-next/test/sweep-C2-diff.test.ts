import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { diffRows } from "../src/chips";
import { diffRowSpoken } from "../src/ui/diffSpoken";

describe("a diff line is one screen-reader stop (sweep C2)", () => {
  it("names the line, how it changed and its text", () => {
    const rows = diffRows([["@", "@@ -1,3 +1,4 @@"], [" ", "line one"], ["-", "line two"], ["+", "line 2 changed"], ["+", ""]]);
    expect(rows.slice(1).map(diffRowSpoken)).toEqual([
      "Line 1: line one",
      "Line 2, removed: line two",
      "Line 2, added: line 2 changed",
      "Line 3, added: blank",
    ]);
  });

  it("a line without a number still reads", () => {
    expect(diffRowSpoken({ kind: "+", text: "x", num: null })).toBe("Line, added: x");
  });

  it("the Diff sheet's line row carries that label", () => {
    const src = readFileSync(join(__dirname, "../src/app/diff.tsx"), "utf8");
    expect(src).toContain("accessible accessibilityLabel={diffRowSpoken(row)}");
  });
});
