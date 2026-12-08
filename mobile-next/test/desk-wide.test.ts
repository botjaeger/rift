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

  it("the stream screen reports it and the pane's tab line says it", () => {
    expect(src("ui/StreamTerminal.tsx")).toMatch(/showsDeskWidth\(cols, paneCols\)/);
    expect(src("ui/StreamTerminal.tsx")).toMatch(/setTimeout\(\(\) => onWide\(true\), WIDE_AFTER_MS\)/);
    const pane = src("app/host/[key]/pane/[id].tsx");
    expect(pane).toMatch(/onWide=\{setDeskWide\}/);
    expect(pane).toMatch(/note=\{deskWide \? DESK_WIDE_NOTE : null\}/);
    expect(src("ui/TabBar.tsx")).toMatch(/\{note \? <Text style=\{styles\.note\} maxFontSizeMultiplier=\{CONTROL_FONT_SCALE\}>/);
  });
});
