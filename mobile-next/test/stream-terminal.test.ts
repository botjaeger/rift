import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const source = (path: string) => readFileSync(new URL(`../${path}`, import.meta.url), "utf8");

describe("the pane's terminal view stays one native view", () => {
  const st = source("src/ui/StreamTerminal.tsx");

  it("is mounted under one parent whether it takes keys or not", () => {
    // a parent chosen by `typing && shown` mounted a new RiftTermView on every switch: it started
    // empty and detached (main screen), and the pane fell back to its blocks under vim
    expect(st.match(/\{view\}/g)?.length).toBe(1);
    expect(st).not.toMatch(/\?\s*\(\s*<KeyCaptureView/);
    expect(st).toMatch(/mode=\{typing && shown \? "terminal" : "shortcuts"\}/);
  });

  it("the pane screen's wrapper is never flattened (no reparenting at the switch)", () => {
    const pane = source("src/app/host/[key]/pane/[id].tsx");
    const at = pane.indexOf("<StreamTerminal");
    expect(pane.slice(pane.lastIndexOf("<View", at), at)).toMatch(/collapsable=\{false\}/);
    // and every View between StreamTerminal's root and the native view
    const root = st.slice(st.indexOf("  return (\n"), st.indexOf("{view}"));
    const views = root.match(/<View\b[^>]*>/g) ?? [];
    expect(views.length).toBeGreaterThan(0);
    for (const v of views) expect(v).toMatch(/collapsable=\{false\}/);
  });

  it("attaches again until the native view is mounted", () => {
    expect(st).toMatch(/if \(!ok\) retry\(\)/);
    expect(st).toMatch(/if \(tag == null\) return retry\(\)/);
  });

  it("the native watchers tell cores apart by epoch, not by address", () => {
    const swift = source("modules/rift-term/ios/RiftConnModule.swift");
    const kotlin = source("modules/rift-term/android/src/main/java/dev/botjaeger/rift/term/RiftConnModule.kt");
    expect(swift).toMatch(/view\.coreEpoch != attached\[i\]\.epoch/);
    expect(kotlin).toMatch(/view\.coreEpoch != a\.epoch/);
  });

  it("a program sized for the view is drawn at the size the computer counted (the zoom counts once)", () => {
    expect(st).toMatch(/fitCols=\{cols \?\? 0\}/);
    expect(st).toMatch(/fitFont=\{cols === undefined \? 0 : FIT_BASE_FONT\}/);
    const swift = source("modules/rift-term/ios/RiftTermView.swift");
    const kotlin = source("modules/rift-term/android/src/main/java/dev/botjaeger/rift/term/RiftTermView.kt");
    // every size the views draw at goes through the fit-aware call
    expect(swift).not.toMatch(/rift_view_fitted_font_size/);
    expect(swift).toMatch(/rift_view_font_size_for\(core, z, fitFont/);
    expect(kotlin).not.toMatch(/nativeFittedFontSize/);
    expect(kotlin).toMatch(/nativeFontSizeFor\(core, z, fitFont, fitCols\)/);
  });

  it("only a finger turns a full-screen program's wheel (iOS)", () => {
    // the view's own offset changes (entering a program: contentSize zero, the runway recentred)
    // counted as wheel steps and sent the program hundreds of lines up
    const swift = source("modules/rift-term/ios/RiftTermView.swift");
    const did = swift.slice(swift.indexOf("func scrollViewDidScroll"), swift.indexOf("} else if altScreen", swift.indexOf("func scrollViewDidScroll")));
    expect(did).toMatch(/if held \{\s*wheelPending -= d/);
    expect(swift).toMatch(/private var held: Bool \{\s*!dropped && \(scroller\.isDragging \|\| scroller\.isDecelerating\)/);
    const swap = swift.slice(swift.indexOf("if m != wheelMode {"), swift.indexOf("if left {", swift.indexOf("if m != wheelMode {")));
    expect(swap.indexOf("wheelPending = 0")).toBeGreaterThan(swap.indexOf("syncContent()"));
  });

  it("a program that changes its size under a finger ends that drag, at the newest rows", () => {
    // the drag that took a program from the computer went on over the new document and left the
    // view at the first of its thousand rows
    const swift = source("modules/rift-term/ios/RiftTermView.swift");
    const kotlin = source("modules/rift-term/android/src/main/java/dev/botjaeger/rift/term/RiftTermView.kt");
    for (const [view, sized] of [[swift, "contentSize = .zero"], [kotlin, "following = true"]] as const) {
      const swap = view.slice(view.indexOf(view === swift ? "if m != wheelMode {" : "if (m != wheelMode) {"));
      expect(swap.indexOf("dropGesture()")).toBeGreaterThan(0);
      expect(swap.indexOf("dropGesture()")).toBeLessThan(swap.indexOf(sized));
      const left = swap.slice(swap.indexOf(view === swift ? "if left {" : "if (left) {"));
      expect(left.indexOf("dropGesture()")).toBeGreaterThan(0);
      expect(left.indexOf("dropGesture()")).toBeLessThan(left.indexOf("following = true"));
    }
    // its end is no "where the finger left the view"
    for (const end of ["func scrollViewDidEndDecelerating(_ scrollView: UIScrollView) {\n    if dropped", "willDecelerate: Bool) {\n    if dropped"])
      expect(swift).toContain(end);
    expect(kotlin).toMatch(/if \(pinching \|\| holding \|\| dropped\) return true/);
  });

  it("a program held tall shows where its cursor is", () => {
    expect(source("modules/rift-term/ios/RiftTermView.swift")).toMatch(/if alt && !wheelMode \{ showCursor\(core\) \}/);
    expect(source("modules/rift-term/android/src/main/java/dev/botjaeger/rift/term/RiftTermView.kt")).toMatch(/if \(alt && !wheelMode\) showCursor\(\)/);
  });
});

describe("the question card", () => {
  it("its age is the fleet's, which forgets answered questions (the same question asked later is new)", () => {
    // the docked question says no time of its own: the switcher's "Needs you · 2m" does (UxAsk)
    const pane = source("src/app/host/[key]/pane/[id].tsx");
    expect(pane).toMatch(/fleet\.waitingSince\(key, askPane\.id, askPane\.waiting\)/);
    expect(source("src/ui/AskCard.tsx")).not.toMatch(/const seenAt = new Map/);
  });
});

describe("the local page tunnel (iOS)", () => {
  it("binds loopback without acceptLocalOnly, which reset every browser connection", () => {
    const swift = source("modules/rift-tunnel/ios/RiftTunnelModule.swift");
    expect(swift).toMatch(/requiredLocalEndpoint = \.hostPort\(host: \.ipv4\(\.loopback\)/);
    expect(swift).not.toMatch(/acceptLocalOnly = true/);
  });
});

describe("push token", () => {
  it("refreshes only for a new device token, not for each registration it caused", () => {
    // getExpoPushTokenAsync registers, the listener heard it and asked again: a request storm
    const rt = source("src/runtime.ts");
    expect(rt).toMatch(/if \(JSON\.stringify\(t\.data\) === JSON\.stringify\(deviceToken\)\) return;/);
  });
});
