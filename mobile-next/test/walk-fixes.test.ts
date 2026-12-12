import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

// Defects found walking the redesign on the iOS simulator and the Android emulator (2026-11-06).
const src = (path: string) => readFileSync(new URL(`../${path}`, import.meta.url), "utf8");

describe("the redesign walk's fixes", () => {
  it("shows a search's or filter's results from their top on Home and the Tabs sheet", () => {
    const home = src("src/ui/Home.tsx");
    expect(home).toMatch(/scrollToOffset\(\{ offset: 0, animated: false \}\);\n {2}\}, \[filter, query\]\);/);
    expect(home).toContain("ref={list}");
    const tabs = src("src/ui/AllTabs.tsx");
    expect(tabs).toMatch(/scrollToOffset\(\{ offset: 0, animated: false \}\);\n {2}\}, \[query\]\);/);
    expect(tabs).toContain("ref={list}");
  });
  it("lands on the root (All tabs) after pairing, not the old host page", () => {
    const pair = src("src/app/pair.tsx");
    expect(pair).toContain('router.dismissTo("/");');
    expect(pair).not.toContain('pathname: "/host/[key]"');
  });
  it("says when the keychain could not be read, with Try again, instead of a blank Home", () => {
    const portals = src("src/ui/Home.tsx");
    // the AllTabsLoadError board: the page in place of the list, its small primary Try again
    expect(portals).toContain("if (s.loadError) {");
    expect(portals).toContain('<Button label="Try again" variant="primary" size="small" onPress={() => void fleet.retryInit()}');
  });
  it("docks a question in the dock, never as a sheet over the output (UxAsk)", () => {
    const card = src("src/ui/AskCard.tsx");
    expect(card).not.toContain("<SheetHeader");
    expect(card).not.toContain("setMin(");
  });
});

// The class: a copy that says nothing, or says it its own way (block.tsx's Copy output flipped only
// its button). Every copy lands with the kit's Copied toast (the PaneCopied board): drawn by the
// file, or handed to the pane's (`onCopied`). A selection says it in its bar (SelectableText).
describe("the class: every copy shows the Copied toast", () => {
  const files: string[] = [];
  const walk = (dir: string) => {
    for (const f of readdirSync(dir)) {
      const p = join(dir, f);
      if (statSync(p).isDirectory()) walk(p);
      else if (/\.tsx$/.test(f)) files.push(p);
    }
  };
  walk(new URL("../src", import.meta.url).pathname);
  it("each file that writes the clipboard draws a Toast or tells the pane", () => {
    const copies = files.filter((f) => readFileSync(f, "utf8").includes("Clipboard.setStringAsync("));
    expect(copies.some((f) => f.endsWith("ui/StreamTerminal.tsx"))).toBe(true);
    for (const f of copies) expect(readFileSync(f, "utf8"), f).toMatch(/<Toast text=|onCopied\(/);
  });
  it("a program's copy to the phone (fleet's copiedAt) shows the same toast (sweep A/B 2026-12-11)", () => {
    const stream = readFileSync(new URL("../src/ui/StreamTerminal.tsx", import.meta.url), "utf8");
    expect(stream).toMatch(/\?\.copiedAt;[\s\S]{0,400}flashCopied\(\);/);
    // the fleet field is read somewhere in the app, never only set
    const readers = files.filter((f) => /\.copiedAt\b/.test(readFileSync(f, "utf8")));
    expect(readers.length).toBeGreaterThan(0);
  });
});
