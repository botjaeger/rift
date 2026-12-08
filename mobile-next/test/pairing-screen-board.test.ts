import { readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import * as paneView from "../src/paneView";
import * as terminal from "../src/terminal";
import * as topology from "../src/topology";
import { stubColors, themeStub } from "./helpers/themeStub";
import { findAll, flat, load, react, render, textOf, uiDeps, type Node } from "./helpers/render";

// The New Pairing and New Screen boards (Pair a computer, Paste a pairing link, Pair, Diagnostics,
// the lock, the program screen, the question card folded and open, Tell it why, A change in
// full) and the selection's knobs, loupe and bar, run as the app's own modules: the measures and
// words the planned frames draw. Pixels stay device checks.

const src = (p: string) => readFileSync(new URL(`../src/${p}`, import.meta.url), "utf8");
const style = (n: Node | undefined) => flat(n?.props.style);
const byText = (tree: unknown, text: string) => findAll(tree, (n) => n.type === "Text" && textOf(n) === text)[0];
const router = () => ({ push: vi.fn(), back: vi.fn(), replace: vi.fn(), dismissTo: vi.fn(), canGoBack: () => true });
const pageDeps = (extra: Record<string, unknown>) =>
  uiDeps("ios", {
    "@/ui/Button": { Button: "Button" },
    "@/ui/Icon": { Icon: "Icon" },
    "@/ui/Notice": { ErrorText: "ErrorText", WarningText: "WarningText" },
    "@/ui/StatusMark": { WaitCursor: "WaitCursor" },
    "@/ui/Screen": { PageHeader: "PageHeader", SectionTitle: "SectionTitle" },
    "@/ui/theme": themeStub,
    ...extra,
  });

// Pair a computer, Paste a pairing link, Pair and the lock: test/start-boards.test.ts

describe("Diagnostics", () => {
  const deps = pageDeps({
    "expo-router": { useRouter: router },
    "@/bench": { runCryptoBench: vi.fn() },
    "@/runtime": { randomBytes: vi.fn() },
    "@/ui/Rows": { CardBox: "CardBox", Group: "Group", NavRow: "NavRow", Row: "Row" },
  });
  const { default: Diagnostics } = load("app/diagnostics.tsx", deps) as { default: () => unknown };
  const tree = render({ type: Diagnostics, props: { children: [] } });

  it("says what it measures in the board's words, 13/17 under a 15/20 label in the bright text", () => {
    const lead = byText(tree, "One handshake, then 1 MiB in 65 000-byte chunks")!;
    expect(style(lead)).toMatchObject({ fontSize: 13, lineHeight: 17 });
    expect(style(byText(tree, "Crypto benchmark"))).toMatchObject({ fontSize: 15, lineHeight: 20, color: stubColors.textBright });
  });
  it("puts the caption 18 under the header, and Run, the primary button, 12 under the card and 16 in", () => {
    const scroll = findAll(tree, (n) => n.type === "ScrollView")[0]!;
    expect(flat(scroll.props.contentContainerStyle)).toMatchObject({ paddingTop: 18, paddingHorizontal: 12 });
    const run = findAll(tree, (n) => n.type === "Button")[0]!;
    expect(run.props).toMatchObject({ variant: "primary", label: "Run" });
  });
  it("a run's results: label and value rows, the numbers in mono, as the board writes them", () => {
    const bench = { engine: "Rust", handshakeMs: 1.94, sealMs: 2.44, openMs: 2.61, mibPerSecond: 402.4 };
    const ran = pageDeps({
      "expo-router": { useRouter: router },
      "@/bench": { runCryptoBench: vi.fn() },
      "@/runtime": { randomBytes: vi.fn() },
      "@/ui/Rows": { CardBox: "CardBox", Group: "Group", NavRow: "NavRow", Row: "Row" },
      // the page as it stands after one run
      react: { ...react, useState: (init: unknown) => [Array.isArray(init) ? [bench] : init, vi.fn()] },
    });
    const { default: Page } = load("app/diagnostics.tsx", ran) as { default: () => unknown };
    const page = render({ type: Page, props: { children: [] } });
    expect(findAll(page, (n) => n.type === "Group").map((g) => g.props.title)).toEqual(["Encryption", "Run 1 · Rust"]);
    const rows = findAll(page, (n) => n.type === "NavRow");
    expect(rows.map((r) => [r.props.label, r.props.value, r.props.monoValue])).toEqual([
      ["Handshake", "1.9 ms", true],
      ["Seal 1 MiB", "2.4 ms", true],
      ["Open 1 MiB", "2.6 ms", true],
      ["Throughput", "402 MiB/s", true],
    ]);
  });
});

describe("Agent question: the whole question (the docked one is in next-waiting.test.ts)", () => {
  it("links a change it asks about to A change in full, a page of its own", () => {
    const page = src("app/answer.tsx");
    expect(page).toContain('onPress={() => router.push({ pathname: "/change", params: { key, pane: String(paneId), program: program ?? "" } })}');
    expect(src("app/_layout.tsx")).toContain('<Stack.Screen name="change" options={{ headerShown: false');
  });
});

describe("A change in full", () => {
  const w = { kind: "choice", prompt: "Make this edit?", choices: ["Yes", "No"], numbered: true, context: ["Update(notes.txt)", " 1  # Notes", " 2 -TODO: ship it", " 2 +Done: shipped 6 Nov", " 3 +", " 4  ## Ideas"] };
  const host = { record: { key: "A" }, windows: [{ tabs: [{ panes: [{ id: 31, waiting: w }] }] }] };
  const deps = pageDeps({
    "expo-router": { useRouter: router, useLocalSearchParams: () => ({ key: "A", pane: "31", program: "claude" }) },
    "@/paneView": paneView,
    "@/runtime": { useApp: () => ({ hosts: [host] }) },
    "@/topology": topology,
  });
  const { default: Change } = load("app/change.tsx", deps) as { default: () => unknown };
  const tree = render({ type: Change, props: { children: [] } });

  it("is a page named for the file, the counts and who asks under it", () => {
    const header = findAll(tree, (n) => n.type === "PageHeader")[0]!;
    expect(header.props).toMatchObject({ title: "notes.txt", subtitle: "+2 −1 · from Claude Code" });
  });
  it("draws the hunk header strip, then every line edge to edge, kept ones too", () => {
    const lines = findAll(tree, (n) => n.type === "Text").map(textOf);
    expect(lines).toEqual(["@@ -1,3 +1,4 @@", "# Notes", "− TODO: ship it", "+ Done: shipped 6 Nov", "+ ", "## Ideas"]);
    // the Change board: the hunk header in the accent on a raised strip, the `.out` lines 12 in at 12 × 1.55
    expect(style(byText(tree, "@@ -1,3 +1,4 @@"))).toMatchObject({ color: stubColors.accent, backgroundColor: stubColors.surface, paddingHorizontal: 12, lineHeight: 18.6 });
    expect(style(byText(tree, "− TODO: ship it"))).toMatchObject({ backgroundColor: `${stubColors.error.slice(0, 7)}26` });
    expect(style(byText(tree, "+ Done: shipped 6 Nov"))).toMatchObject({ backgroundColor: `${stubColors.success.slice(0, 7)}1f` });
    expect(style(byText(tree, "# Notes")).backgroundColor).toBeUndefined();
  });
});

describe("the change's rows and hunk header", () => {
  const ctx = (lines: string[]) => paneView.askContext(lines);
  it("writes a changed line with its sign and a space, a kept one as it is", () => {
    expect(paneView.diffRowText({ n: 2, sign: "-", text: "TODO", kind: "removed" })).toBe("− TODO");
    expect(paneView.diffRowText({ n: 2, sign: "+", text: "Done", kind: "added" })).toBe("+ Done");
    expect(paneView.diffRowText({ n: 1, sign: " ", text: "# Notes", kind: "kept" })).toBe("# Notes");
  });
  it("takes the agent's own hunk header, else makes one from the rows, else none", () => {
    expect(paneView.hunkHeader(ctx(["@@ -10,3 +10,4 @@", "+a"]))).toBe("@@ -10,3 +10,4 @@");
    expect(paneView.hunkHeader(ctx([" 7  a", " 8 -b", " 8 +c", " 9 +d"]))).toBe("@@ -7,2 +7,3 @@");
    expect(paneView.hunkHeader(ctx(["+a", "-b"]))).toBeNull();
  });
});

describe("the program screen and its selection (the New Screen and selection boards)", () => {
  it("sizes the fit at the board's 15 pt lines for 10.5 and 11 pt", () => {
    expect(Math.round(11 * terminal.LINE_RATIO)).toBe(15);
    expect(Math.round(10.5 * terminal.LINE_RATIO)).toBe(15);
  });
  it("gives Android's block handles the accent, apart from the selection's ground", () => {
    const field = src("ui/SelectableText.tsx");
    // the selection colour, except on iOS in a field holding a link: iOS draws detected links in the
    // field's tint, which the translucent selection colour left unreadable (about 2:1)
    expect(field).toContain('selectionColor={Platform.OS === "ios" && links.length > 0 ? colors.accent : colors.selection}');
    expect(field).toContain("selectionHandleColor={colors.accent}");
  });
});
