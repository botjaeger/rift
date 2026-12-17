import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const src = (p: string) => readFileSync(new URL(`../${p}`, import.meta.url), "utf8");

describe("putting the keys away (device report 2026-12-11)", () => {
  const stream = src("src/ui/StreamTerminal.tsx");
  const composer = src("src/ui/Composer.tsx");
  const panel = src("src/ui/KeyPanel.tsx");
  const pane = src("src/app/host/[key]/pane/[id].tsx");

  it("a tap on the screen with the keyboard or the key panel up only puts them away", () => {
    // read as the finger comes down, before the panel goes (onTouch) and before the tap arrives
    expect(stream).toMatch(/onStartShouldSetResponderCapture=\{\(\) => \{\s*tapDismisses\.current = keyboardUp \|\| !!panelOpen;\s*onTouch\?\.\(\);/);
    // the tap: no click, no keyboard back
    expect(stream).toMatch(/if \(tapDismisses\.current\) \{\s*tapDismisses\.current = false;\s*capture\.current\?\.blur\(\);\s*dismissKeyboard\(\);\s*return;\s*\}/);
    expect(pane).toContain("panelOpen={keyPanel}");
  });

  it("fn puts the key panel away again, leaving no keyboard in its place; no hide key of its own", () => {
    expect(panel).not.toContain("Hide keys");
    expect(composer).toMatch(/const togglePanel = \(\) => \{\s*if \(panel\) return onPanel\(false\);/);
  });

  it("under a program with its own keys, ABC and a refused click give the screen the keyboard", () => {
    expect(composer).toMatch(/if \(fieldHidden\) onScreenKeyboard\?\.\(\);\s*else input\.current\?\.focus\(\);/);
    expect(pane).toContain("onScreenKeyboard={() => setKeyboardAsk((n) => n + 1)}");
    expect(stream).toMatch(/if \(keyboardAsk > 0 && typingNow\.current\) capture\.current\?\.focus\(\);/);
    expect(stream).toContain('const action = (tapKeys || typing) && own === "click" ? "click-or-keyboard" : own;');
  });

  it("↓ lands at the newest output even while the view still glides", () => {
    const swift = src("modules/rift-term/ios/RiftTermView.swift");
    const body = swift.slice(swift.indexOf("func scrollToEnd()"), swift.indexOf("private func tellFollow()"));
    // syncContent skips a decelerating view, which still reports so after the stop: set here
    expect(body).toMatch(/syncContent\(\)\s*scroller\.contentOffset\.y = followY\(\)/);
  });
});
