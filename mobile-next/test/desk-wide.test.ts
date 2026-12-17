import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { showsDeskWidth } from "../src/deskWide";

const src = (p: string) => readFileSync(new URL(`../src/${p}`, import.meta.url), "utf8");

describe("the header says when the desktop in use keeps the pane wide", () => {
  it("only a pane wider than the fit counts", () => {
    expect(showsDeskWidth(48, 160)).toBe(true);
    expect(showsDeskWidth(48, 48)).toBe(false);
    // a desktop narrower than the phone: it fits, nothing to explain
    expect(showsDeskWidth(48, 40)).toBe(false);
    // no fit held (view device, no feature) or the width not known yet
    expect(showsDeskWidth(undefined, 160)).toBe(false);
    expect(showsDeskWidth(48, 0)).toBe(false);
  });

  it("the stream screen reports it and the top bar says it for as long as it lasts, never only as a toast", () => {
    expect(src("ui/StreamTerminal.tsx")).toMatch(/showsDeskWidth\(cols, paneCols\)/);
    expect(src("ui/StreamTerminal.tsx")).toMatch(/setTimeout\(\(\) => onWide\(true\), WIDE_AFTER_MS\)/);
    const pane = src("app/host/[key]/pane/[id].tsx");
    expect(pane).toMatch(/onWide=\{onWide\}/);
    expect(pane).toContain("const onWide = setDeskWide;");
    expect(pane).toContain("const deskNote = deskWide && !closed ? DESK_WIDE_NOTE : null;");
    expect(pane).toContain("note={deskNote}");
    expect(pane).toContain('const DESK_WIDE_NOTE = "Desktop is active";');
    expect(pane).not.toMatch(/say\(DESK_WIDE_NOTE\)/);
    // on row 2, and the compact line on its side
    const bar = src("ui/TabBar.tsx");
    expect(bar).toMatch(/styles\.note, styles\.rowNote/);
    expect(bar).toMatch(/\{note \? \(\s*<Text style=\{styles\.note\}/);
  });
});
