import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

// Sweep B 2026-12-11, AX5 on the iPhone 17e: the ⋯ menu's half-width tiles cut "Close pane" to
// "Close pa…". A one-line label in a fixed-width control shrinks to fit (the key caps' rule),
// never ellipsizes.
describe("the class: a one-line label in a half-width tile fits rather than being cut", () => {
  it("the ⋯ menu's tile label shrinks to fit", () => {
    const src = readFileSync(new URL("../src/ui/MoreMenu.tsx", import.meta.url), "utf8");
    const tile = /<Text style=\{\[styles\.tileText[^>]*>/.exec(src)?.[0] ?? "";
    expect(tile).toContain("numberOfLines={1}");
    expect(tile).toContain("adjustsFontSizeToFit");
    expect(tile).toMatch(/minimumFontScale=\{KEY_MIN_FONT_SCALE\}/);
  });
});
