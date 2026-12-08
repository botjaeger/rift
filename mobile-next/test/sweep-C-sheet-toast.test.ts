import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { onPaneCopied, sayCopiedOnPane } from "../src/paneView";

// The class "a toast that covers what it is about": the block sheet drew its Copied toast over its
// own body's top, on the folder row. A sheet over a pane says the copy through the pane, whose toast
// hangs under its header above the sheet (the PaneCopied board's place); only with no pane under it
// does the sheet show its own.
const src = (f: string) => readFileSync(new URL(`../${f}`, import.meta.url), "utf8");

describe("a copy in a sheet over a pane: the pane's toast", () => {
  it("the pane it is about shows it; another pane or none leaves it to the sheet", () => {
    const heard: string[] = [];
    const stop = onPaneCopied((k, p) => {
      if (k !== "mbp" || p !== 7) return false;
      heard.push(`${k}:${p}`);
      return true;
    });
    expect(sayCopiedOnPane("mbp", 7)).toBe(true);
    expect(sayCopiedOnPane("mbp", 8)).toBe(false);
    stop();
    expect(sayCopiedOnPane("mbp", 7)).toBe(false);
    expect(heard).toEqual(["mbp:7"]);
  });
  it("the block sheet asks the pane first and draws its own toast only when no pane heard it", () => {
    const block = src("src/app/block.tsx");
    expect(block).toContain("if (!sayCopiedOnPane(key, paneId)) flashOwnToast();");
    expect(block).toMatch(/\{ownToast \? \(\s*<View pointerEvents="none" style=\{styles\.toastWrap\}>/);
    expect(src("src/app/host/[key]/pane/[id].tsx")).toMatch(/onPaneCopied\(\(k, p\) => \{\s*if \(k !== key \|\| p !== paneId\) return false;\s*sayCopied\("Copied"\);/);
  });
});
