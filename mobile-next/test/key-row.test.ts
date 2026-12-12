import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { keyRowShown, keySetFor } from "../src/controlKeys";

// When the key row shows under the command line (phone plan §4, the prototype's key row): over
// the keyboard always; with the keyboard closed per the Edit row sheet's switch; never while fn's
// key panel has the keyboard's place.

const src = (p: string) => readFileSync(new URL(`../src/${p}`, import.meta.url), "utf8");

describe("the key row shows", () => {
  it("over the keyboard always, whatever the switch", () => {
    expect(keyRowShown({ keyboard: true, closedRow: true, panel: false })).toBe(true);
    expect(keyRowShown({ keyboard: true, closedRow: false, panel: false })).toBe(true);
  });
  it("with the keyboard closed: per Key row with the keyboard closed (4.5)", () => {
    expect(keyRowShown({ keyboard: false, closedRow: true, panel: false })).toBe(true);
    expect(keyRowShown({ keyboard: false, closedRow: false, panel: false })).toBe(false);
  });
  it("never while the key panel is up: the panel has every key (4.4)", () => {
    for (const keyboard of [true, false]) for (const closedRow of [true, false]) expect(keyRowShown({ keyboard, closedRow, panel: true })).toBe(false);
  });
  it("each pane's own set: Shell at a prompt, Claude beside an agent, Full screen under a program", () => {
    expect(keySetFor({ agent: false, alt: false })).toBe("shell");
    expect(keySetFor({ agent: true, alt: false })).toBe("agent");
    expect(keySetFor({ agent: false, alt: true })).toBe("screen");
  });
});

describe("the command line wires it", () => {
  const composer = src("ui/Composer.tsx");
  const pane = src("app/host/[key]/pane/[id].tsx");
  it("the row renders only when shown; a hardware keyboard's hint takes its place; the panel in the keyboard's place", () => {
    expect(composer).toContain("const rowShown = keyRowShown({ keyboard: keyboardUp, closedRow: s.settings.keyRowClosed, panel });");
    expect(composer).toMatch(/\{hardware \? \([\s\S]*?PANE_SHORTCUTS_HINT[\s\S]*?\) : rowShown \? \(\s*<View style=\{\[styles\.keys, bareKeys && styles\.keysBare\]\}>/);
    expect(composer).toMatch(/\{panel && !hardware \? \([\s\S]*?<KeyPanel/);
  });
  it("one keyboard button: no ⌨ in the composer; fn opens the panel, ABC brings the keyboard back (4.1, 4.4, 4.7)", () => {
    expect(composer).not.toContain('accessibilityLabel="Control keys"');
    expect(composer).not.toContain("keysToggle");
    expect(composer).toContain("onFn={openPanel}");
    expect(composer).toContain("onAbc={showKeyboard}");
    expect(composer).toMatch(/const openPanel = \(\) => \{\s*if \(panel\) return showKeyboard\(\);\s*dismissKeyboard\(\);\s*onPanel\(true\);/);
  });
  it("■ stop: a working Claude with nothing typed sends ^C in Send's place (4.1)", () => {
    expect(composer).toContain('const stoppable = working && agent && running !== null && online && !waiting && draft.trim() === "" && queued.items.length === 0;');
    expect(composer).toContain('onPress={() => void sendKeys(["ctrl+c"])}');
    expect(pane).toContain('working={agent && !!loc && paneKind(loc.pane) === "working"}');
  });
  it("the pane holds the panel's state: row one, the inset and a touch on the screen follow it", () => {
    expect(pane).toContain("const [keyPanel, setKeyPanel] = useState(false);");
    expect(pane).toMatch(/panel=\{keyPanel\}\s+onPanel=\{setKeyPanel\}/);
    expect(pane).toMatch(/rowOneShown\(\{ keyboard, keyPanel \}\)/);
    expect(pane).not.toContain("const keyPanel = false");
  });
  it("a full-screen program no longer forces the row (its own switch decides); the field says it types to the program", () => {
    expect(pane).not.toContain("alt={!!screen?.alt && fullScreen}");
    expect(pane).toContain('hint={asking ? "Or type an answer" : ownKeys ? "Type to the program" : undefined}');
  });
});
