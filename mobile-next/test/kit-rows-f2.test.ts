import { readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import { stubColors, themeStub } from "./helpers/themeStub";
import { findAll, flat, load, render, textOf, uiDeps, type Node } from "./helpers/render";

// The kit's additions for the ThisPane, ThisPaneScreen, LocalPage, TimeOnTab and Docker boards:
// a row's label in its own colour with a mark before the ›, words that never break mid-word at
// the accessibility sizes, the quiet button with the accent's words, a sheet subtitle of 2 lines.

// AX5 on the 402 pt phone: iOS's largest accessibility size (fontScale about 3.12)
const AX5 = 3.12;
const router = () => ({ back: vi.fn(), replace: vi.fn(), push: vi.fn(), canGoBack: () => true });
const rowsAt = (fontScale: number, stacked = fontScale >= 1.6) => {
  const deps = uiDeps("ios", { "expo-router": { useRouter: router }, "./theme": { ...themeStub, useStacked: () => stacked } });
  const rn = deps["react-native"] as Record<string, unknown>;
  deps["react-native"] = { ...rn, useWindowDimensions: () => ({ width: 402, height: 874, scale: 3, fontScale }) };
  return load("ui/Rows.tsx", deps) as {
    NavRow: (p: object) => unknown;
    SwitchRow: (p: object) => unknown;
    ChoiceRow: (p: object) => unknown;
    RowIcon: (p: object) => unknown;
    wordFitScale: (label: string, room: number, fontScale: number, size?: number) => number;
    labelRoom: (width: number, beside: number) => number;
  };
};
const draw = (type: unknown, props: object) => render({ type, props: { children: [], ...props } }) as Node;
const labelText = (tree: Node, label: string) => findAll(tree, (n) => n.type === "Text" && textOf(n) === label)[0]!;

describe("a row's words break between words only", () => {
  const { wordFitScale, labelRoom } = rowsAt(1);
  it("holds the size down only as far as the longest word needs", () => {
    // "Connection speed" beside a tile and a ›: 402 − 24 − 28 − 42 − 28 = 280 pt
    const room = labelRoom(402, 42 + 28);
    expect(room).toBe(280);
    const s = wordFitScale("Connection speed", room, AX5);
    expect(s).toBeLessThan(AX5);
    // "Connection", 10 characters of at most 0.62 em at 15 pt × s: within the room
    expect(10 * 15 * 0.62 * s).toBeLessThanOrEqual(room + 0.001);
    // short words keep the whole size; the default size is never touched
    expect(wordFitScale("All tabs", room, AX5)).toBe(AX5);
    expect(wordFitScale("Connection speed", room, 1)).toBe(1);
    // never below the standard size, however long the word
    expect(wordFitScale("x".repeat(200), room, AX5)).toBe(1);
  });
  it("NavRow, SwitchRow and ChoiceRow cap a label at AX5 by its longest word, and not at the default size", () => {
    const ax5 = rowsAt(AX5);
    const tile = { type: ax5.RowIcon, props: { name: "bolt", children: [] } };
    const nav = draw(ax5.NavRow, { label: "Connection speed", detail: "2 ms", leading: tile, onPress: () => {} });
    const capped = labelText(nav, "Connection speed").props.maxFontSizeMultiplier as number;
    expect(capped).toBeLessThan(AX5);
    expect(10 * 15 * 0.62 * capped).toBeLessThanOrEqual(280.001);
    expect(labelText(draw(ax5.NavRow, { label: "All tabs", onPress: () => {} }), "All tabs").props.maxFontSizeMultiplier).toBeUndefined();
    const sw = draw(ax5.SwitchRow, { label: "Notifications everywhere", value: true, onChange: () => {} });
    expect(labelText(sw, "Notifications everywhere").props.maxFontSizeMultiplier).toBeLessThan(AX5);
    const ch = draw(ax5.ChoiceRow, { label: "Accessibility", selected: false, onSelect: () => {} });
    expect(labelText(ch, "Accessibility").props.maxFontSizeMultiplier).toBeLessThan(AX5);
    const std = rowsAt(1);
    expect(labelText(draw(std.NavRow, { label: "Connection speed", leading: tile, onPress: () => {} }), "Connection speed").props.maxFontSizeMultiplier).toBeUndefined();
  });
  it("a folder label is left to its one-line cut (it breaks at its slashes when it wraps)", () => {
    const ax5 = rowsAt(AX5);
    const tree = draw(ax5.NavRow, { label: "~/code/customer-portal-migration", labelPath: true, onPress: () => {} });
    expect(labelText(tree, "~/code/customer-portal-migration").props.maxFontSizeMultiplier).toBeUndefined();
  });
});

describe("NavRow: the label's own colour and a mark before the ›", () => {
  const { NavRow } = rowsAt(1);
  it("draws the label in `labelColor` and `trailing` after the value, before the chevron", () => {
    const dot = { type: "Dot", props: { children: [] } };
    const tree = draw(NavRow, { label: "main ↑1", monoLabel: true, labelColor: stubColors.success, value: "x", trailing: dot, onPress: () => {} });
    expect(flat(labelText(tree, "main ↑1").props.style)).toMatchObject({ color: stubColors.success, fontFamily: "mono" });
    // the row's own children, through the fragment that holds them
    const fragment = findAll(tree, (n) => n.type === "Fragment")[0]!;
    const kids = (fragment.props.children as unknown[]).flat(3).filter(Boolean) as Node[];
    const at = (pred: (n: Node) => boolean) => kids.findIndex(pred);
    const value = at((n) => n.type === "Text" && textOf(n) === "x");
    const mark = at((n) => n.type === "Dot");
    const chevron = at((n) => findAll(n, (m) => m.type === "Icon" && m.props.name === "forward").length > 0);
    expect(value).toBeGreaterThanOrEqual(0);
    expect(mark).toBe(value + 1);
    expect(chevron).toBe(mark + 1);
    // no colour given: the row's bright text
    expect(flat(labelText(draw(NavRow, { label: "a", onPress: () => {} }), "a").props.style).color).toBe(stubColors.textBright);
  });
});

describe("Button `secondaryAccent`: the quiet button with the accent's words", () => {
  const { Button } = load("ui/Button.tsx", uiDeps("ios", { "./StatusMark": { WaitCursor: "WaitCursor" } })) as { Button: (p: object) => unknown };
  it("has the secondary's ground and line, the label in the accent", () => {
    const quiet = draw(Button, { label: "Reset", onPress: () => {} });
    const accent = draw(Button, { label: "Reset", variant: "secondaryAccent", onPress: () => {} });
    expect(flat(accent.props.style)).toMatchObject({ backgroundColor: flat(quiet.props.style).backgroundColor, borderColor: flat(quiet.props.style).borderColor });
    expect(flat(labelText(accent, "Reset").props.style).color).toBe(stubColors.accent);
    expect(flat(labelText(quiet, "Reset").props.style).color).toBe(stubColors.text);
  });
});

describe("SheetHeader: a sentence of a subtitle takes 2 lines", () => {
  const { SheetHeader } = load("ui/SheetHeader.tsx", uiDeps("ios", { "expo-router": { useRouter: router } })) as { SheetHeader: (p: object) => unknown };
  const sub = "1 h 12 min on this tab. Counts only while a command runs in this tab.";
  it("one line by default, `subtitleLines` lines when given", () => {
    expect(labelText(draw(SheetHeader, { title: "Change folder", subtitle: "~/code/api" }), "~/code/api").props.numberOfLines).toBe(1);
    expect(labelText(draw(SheetHeader, { title: "Time on this tab", subtitle: sub, subtitleLines: 2 }), sub).props.numberOfLines).toBe(2);
  });
  it("the chip menus: a folder or branch on one line, every other menu's sentence on 2 (TimeOnTab, Docker, Python)", () => {
    const chips = readFileSync(new URL("../src/app/chips.tsx", import.meta.url), "utf8");
    expect(chips).toContain('subtitleLines={menu === "dirs" || menu === "branches" ? 1 : 2}');
    const frame = readFileSync(new URL("../src/ui/SheetFrame.tsx", import.meta.url), "utf8");
    expect(frame).toContain("subtitleLines={subtitleLines}");
  });
  it("a menu names the tab it runs in (Php, ChangeBranch: `runs rift-use in api`), its pane only in a split tab", () => {
    const chips = readFileSync(new URL("../src/app/chips.tsx", import.meta.url), "utf8");
    expect(chips).toContain("loc.tab.panes.length > 1 ? paneTitle(loc) : tabTitle(loc.tab)");
  });
  it("Change folder loading is the ChangeFolderLoading board's 420 pt sheet, other menus fit their loading", () => {
    const chips = readFileSync(new URL("../src/app/chips.tsx", import.meta.url), "utf8");
    expect(chips).toContain('style={[styles.loading, menu === "dirs" && styles.loadingFolder]}');
    expect(chips).toContain("loadingFolder: { minHeight: 266 }");
  });
  it("Open on GitHub leads with the link icon (PullRequest board)", () => {
    const chips = readFileSync(new URL("../src/app/chips.tsx", import.meta.url), "utf8");
    expect(chips).toContain('leading={<RowIcon name="link" />}');
    expect(chips).not.toContain('<RowIcon name="pullRequest" />');
  });
});
