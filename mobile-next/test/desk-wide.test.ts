import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { inUseNote, showsDeskWidth, WHEEL_REST, wheelTakes } from "../src/deskWide";
import { noteWidth } from "../src/topBar";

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
    expect(pane).toContain('const deskNote = closed ? null : inUse ? inUseNote(hostName) : wideNote;');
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

  it("the note names the computer, as the chip in its title bar names the phone", () => {
    expect(inUseNote("MacBook Pro")).toBe("Remote · MacBook Pro");
  });

  it("a long computer name takes half the row at most", () => {
    expect(noteWidth(null, 378, 1)).toBe(0);
    expect(noteWidth(inUseNote("Mac"), 378, 1)).toBe(12 * 7.5);
    expect(noteWidth(inUseNote("The computer in the living room"), 308, 1)).toBe(154);
  });

  it("a scroll takes the program, and none of that scroll reaches it", () => {
    expect(wheelTakes(true, 0, 1000)).toBe("take");
    // the rest of it, also once the phone has the program
    expect(wheelTakes(true, 1000, 1030)).toBe("spent");
    expect(wheelTakes(false, 1030, 1060)).toBe("spent");
    // the next scroll is the program's
    expect(wheelTakes(false, 1060, 1060 + WHEEL_REST)).toBe("send");
    expect(wheelTakes(false, 0, 5000)).toBe("send");
    // the computer took it back meanwhile
    expect(wheelTakes(true, 1060, 1060 + WHEEL_REST)).toBe("take");
    expect(st).toMatch(/if \(whose === "take"\) return take\(\);\s*if \(whose === "spent" \|\| !canScroll/);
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
