import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

// Defects found walking the redesign on the iOS simulator and the Android emulator (2026-11-06).
const src = (path: string) => readFileSync(new URL(`../${path}`, import.meta.url), "utf8");

describe("the redesign walk's fixes", () => {
  it("shows a search's or filter's results from their top on All tabs", () => {
    const tabs = src("src/ui/AllTabs.tsx");
    expect(tabs).toMatch(/scrollToOffset\(\{ offset: 0, animated: false \}\);\n {2}\}, \[filter, query\]\);/);
    expect(tabs).toContain("ref={list}");
  });
  it("keeps Search keys above the keyboard on the Keys page", () => {
    const keys = src("src/app/control-keys.tsx");
    expect(keys).toContain("automaticallyAdjustKeyboardInsets");
    expect(keys).toContain('<KeyboardAvoidingView style={styles.fill} behavior="padding" enabled={Platform.OS === "android"}>');
  });
  it("leaves no caret in the output when Back ends an Android selection", () => {
    expect(src("src/ui/SelectableText.tsx")).toMatch(/if \(sel\.start === sel\.end\) \{[^}]*if \(Platform\.OS === "android"\) field\.current\?\.blur\(\);/);
  });
  it("lands on the root (All tabs) after pairing, not the old host page", () => {
    const pair = src("src/app/pair.tsx");
    expect(pair).toContain('router.dismissTo("/");');
    expect(pair).not.toContain('pathname: "/host/[key]"');
  });
  it("says when the keychain could not be read, with Try again, instead of a blank All tabs", () => {
    const portals = src("src/ui/AllTabs.tsx");
    // the AllTabsLoadError board: the page in place of the list, its small primary Try again
    expect(portals).toContain("if (!sheet && s.loadError) {");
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
    const copies = files.filter((f) => !f.endsWith("ui/SelectableText.tsx") && readFileSync(f, "utf8").includes("Clipboard.setStringAsync("));
    expect(copies.some((f) => f.endsWith("app/block.tsx"))).toBe(true);
    for (const f of copies) expect(readFileSync(f, "utf8"), f).toMatch(/<Toast text=|onCopied\(/);
  });
});
