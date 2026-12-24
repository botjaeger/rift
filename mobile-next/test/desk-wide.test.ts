import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { inUseNote, showsDeskWidth } from "../src/deskWide";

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
    // only a computer without feature `owner`: the others say who has the program
    expect(pane).toContain("const wideNote = !owners && deskWide ? DESK_WIDE_NOTE : null;");
    expect(pane).toContain('const deskNote = closed ? null : inUse ? inUseNote(host?.welcome?.os ?? "") : wideNote;');
    expect(pane).toContain("note={deskNote}");
    expect(pane).toContain('const DESK_WIDE_NOTE = "Desktop is active";');
    expect(pane).not.toMatch(/say\(DESK_WIDE_NOTE\)/);
    // on row 2, and the compact line on its side
    const bar = src("ui/TabBar.tsx");
    expect(bar).toMatch(/styles\.note, styles\.rowNote/);
    expect(bar).toMatch(/\{note \? \(\s*<Text style=\{styles\.note\}/);
  });
});

describe("a full-screen program in use on the computer (feature owner)", () => {
  const st = src("ui/StreamTerminal.tsx");

  it("the note names the computer as it is", () => {
    expect(inUseNote("macos")).toBe("In use on your Mac");
    expect(inUseNote("linux")).toBe("In use on your computer");
  });

  it("shows only while connected to a computer that says so, on a device that can take it", () => {
    const pane = src("app/host/[key]/pane/[id].tsx");
    expect(pane).toMatch(/const inUse = owners && operate && status === "open" && [^;]*s\.pane\.owner === "theirs";/);
    expect(pane).toMatch(/owners=\{owners\}\s*inUse=\{inUse\}/);
  });

  it("a tap takes the program and goes no further: no click, no keyboard, no link", () => {
    const tap = st.slice(st.indexOf("const onTapCell"), st.indexOf("const onWheel"));
    const take = tap.indexOf("if (inUse) return take();");
    expect(take).toBeGreaterThan(0);
    for (const then of ["tapDismisses.current", "capture.current?.focus()", "dismissKeyboard()", "fleet.sendMouse"])
      expect(tap.indexOf(then), then).toBeGreaterThan(take);
    expect(st).toMatch(/const onLink = [^;]*\(inUse \? take\(\) : openTappedLink/);
  });

  it("a computer that sizes the pane at once is asked only under a full-screen program", () => {
    expect(st).toContain("const fitting = !!canFit && operate && online && shown && (!!owners || !!screen?.alt);");
  });
});
