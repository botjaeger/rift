import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

// Every ⌄ that opens something points the other way while that is open (user, 2026-11-07).
const read = (p: string) => readFileSync(new URL(`../src/${p}`, import.meta.url), "utf8");
const pane = read("app/host/[key]/pane/[id].tsx");

describe("a chevron flips while what it opens is open", () => {
  it("has an up chevron to flip to", () => {
    expect(read("ui/Icon.tsx")).toContain('chevronUp: { ios: "chevron.up", android: "expand_less", web: "expand_less" }');
  });
  it("the context line's ⌄ points up while This pane is open (its sheet, until the pane has focus again)", () => {
    expect(read("ui/ContextLine.tsx")).toContain('<Icon name={open ? "chevronUp" : "chevronDown"} size={13}');
    expect(pane).toContain("open={sheetUp && !focused}");
    expect(pane).toMatch(/setSheetUp\(true\);\s*router\.push\(\{ pathname: "\/this-pane"/);
    expect(pane).toMatch(/useFocusEffect\(\s*useCallback\(\(\) => \{\s*setSheetUp\(false\);/);
  });
  it("the key row's nub stacks a chevron up over a chevron down (the UxKeys board), in the accent", () => {
    expect(read("ui/ArrowNub.tsx")).toContain('<Icon name="chevronUp" size={13} weight="medium" color={colors.accent} />\n        <Icon name="chevronDown" size={13} weight="medium" color={colors.accent} />');
  });
});
