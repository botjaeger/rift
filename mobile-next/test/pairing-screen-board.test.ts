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
  const bench = { engine: "Rust", handshakeMs: 1.94, sealMs: 2.44, openMs: 2.61, mibPerSecond: 402.4 };
  const page = (runs: object[]) => {
    const deps = pageDeps({
      "@/bench": { runCryptoBench: vi.fn() },
      "@/runtime": { randomBytes: vi.fn(), useApp: () => ({ hosts: [], settings: { showCommandInNotification: false } }) },
      "@/trySamples": { sampleHost: (n?: string) => n ?? "Mac" },
      "@/ui/TryIt": { TryIt: "TryIt" },
      "@/ui/Rows": { NavRow: "NavRow", PageGroup: "PageGroup", RowCard: "RowCard", SettingsPage: "SettingsPage" },
      react: { ...react, useState: (init: unknown) => [Array.isArray(init) ? runs : init, vi.fn()] },
    });
    const { default: Diagnostics } = load("app/diagnostics.tsx", deps) as { default: () => unknown };
    return render({ type: Diagnostics, props: { children: [] } });
  };
  it("says what it measures, Run the one primary at the foot", () => {
    const tree = page([]);
    expect(findAll(tree, (n) => n.type === "NavRow").map((n) => [n.props.label, n.props.detail])).toEqual([["Crypto benchmark", "One handshake, then 1 MiB in 65 000-byte chunks"]]);
    const foot = findAll(tree, (n) => n.type === "SettingsPage")[0]!.props.footer as Node;
    expect(foot.props).toMatchObject({ variant: "primary", label: "Run" });
    // under it, a sample of each alert and message, in the words of the current choice
    expect(findAll(tree, (n) => n.type === "TryIt")[0]!.props).toMatchObject({ host: "Mac", showCommand: false });
  });
  it("a run's results: label and value rows, the numbers in mono", () => {
    const tree = page([bench]);
    expect(findAll(tree, (n) => n.type === "PageGroup").map((g) => g.props.title)).toEqual(["Encryption", "Run 1 · Rust"]);
    expect(findAll(tree, (n) => n.type === "NavRow").slice(1).map((r) => [r.props.label, r.props.value, r.props.monoValue])).toEqual([
      ["Handshake", "1.9ms", true],
      ["Seal 1 MiB", "2.4ms", true],
      ["Open 1 MiB", "2.6ms", true],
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
    expect(style(byText(tree, "@@ -1,3 +1,4 @@"))).toMatchObject({ color: stubColors.accent, backgroundColor: stubColors.surface, paddingHorizontal: 12, lineHeight: 19 });
    expect(style(byText(tree, "− TODO: ship it"))).toMatchObject({ backgroundColor: stubColors.tints.diffRemoved });
    expect(style(byText(tree, "+ Done: shipped 6 Nov"))).toMatchObject({ backgroundColor: stubColors.tints.diffAdded });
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
});
