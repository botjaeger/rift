import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { promptText } from "../src/selection";

describe("the bar's Insert", () => {
  it("Insert joins lines with spaces: nothing it puts in the command line runs by itself", () => {
    expect(promptText("  cargo test\n\n  --workspace \n")).toBe("cargo test --workspace");
    expect(promptText("one")).toBe("one");
    expect(promptText(" \n ")).toBe("");
    expect(promptText("a\r\nb")).toBe("a b");
  });
});

const source = (path: string) => readFileSync(new URL(`../${path}`, import.meta.url), "utf8");

describe("where selecting copies", () => {
  it("the terminal copies on the bar's Copy only: the native views tell the selection, iOS never writes the clipboard for it", () => {
    const t = source("src/ui/StreamTerminal.tsx");
    expect(t).toContain("onCopy: () => acts.current.copySelection(),");
    expect(t).toContain("onSelection={onSelection}");
    const ios = source("modules/rift-term/ios/RiftTermView.swift");
    // the one clipboard write left is the screen reader's Copy the screen
    expect(ios.match(/UIPasteboard\.general\.string = /g)).toHaveLength(1);
    expect(ios).toContain('var e: [String: Any] = ["on": true, "text": selectedText]');
  });
});
