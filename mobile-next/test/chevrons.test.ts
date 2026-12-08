import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

// Every ⌄ that opens something points the other way while that is open (user, 2026-11-07).
const read = (p: string) => readFileSync(new URL(`../src/${p}`, import.meta.url), "utf8");
const pane = read("app/host/[key]/pane/[id].tsx");

describe("a chevron flips while what it opens is open", () => {
  it("has an up chevron to flip to", () => {
    expect(read("ui/Icon.tsx")).toContain('chevronUp: { ios: "chevron.up", android: "expand_less", web: "expand_less" }');
  });
  it("the tab switcher's ⌄ points up while All tabs is open (until the pane has focus again); ⋯ says This pane is expanded", () => {
    expect(read("ui/TabBar.tsx")).toContain('<Icon name={open ? "chevronUp" : "chevronDown"} size={13}');
    expect(pane).toContain("open={tabsUp && !focused}");
    expect(pane).toMatch(/setTabsUp\(true\);\s*router\.push\(\{ pathname: "\/tabs"/);
    expect(pane).toContain("moreExpanded={sheetUp && !focused}");
    expect(pane).toMatch(/setSheetUp\(true\);\s*router\.push\(\{ pathname: "\/this-pane"/);
    expect(pane).toMatch(/useFocusEffect\(\s*useCallback\(\(\) => \{\s*setSheetUp\(false\);\s*setTabsUp\(false\);/);
  });
  it("the key row's nub draws the four-way arrows (the PaneKeysShell board, which replaced UxKeys' stacked chevrons), in the accent", () => {
    expect(read("ui/Icon.tsx")).toContain('arrows: { ios: "arrow.up.and.down.and.arrow.left.and.right", android: "open_with", web: "open_with" }');
    expect(read("ui/ArrowNub.tsx")).toContain('<Icon name="arrows" size={16} weight="medium" color={colors.accent} />');
    expect(read("ui/ArrowNub.tsx")).not.toContain('name="chevronDown"');
  });
});
