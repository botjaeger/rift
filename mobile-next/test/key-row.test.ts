import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { keyRowShown, keySetFor } from "../src/controlKeys";

// When the key row shows under the command line (decision 3 of the phone redesign; the Main,
// PaneTyping, PaneAgent and PaneProgram boards): hidden at a shell's prompt until Control keys is
// on, always under a full-screen program, beside an agent per the toggle.

const src = (p: string) => readFileSync(new URL(`../src/${p}`, import.meta.url), "utf8");

describe("the key row shows", () => {
  it("at a shell's prompt: hidden until Control keys is on (Main), shown once it is (PaneTyping)", () => {
    expect(keySetFor({ agent: false, alt: false })).toBe("shell");
    expect(keyRowShown({ on: false, alt: false })).toBe(false);
    expect(keyRowShown({ on: true, alt: false })).toBe(true);
  });
  it("under a full-screen program: always, the toggle on or off (PaneProgram)", () => {
    expect(keySetFor({ agent: false, alt: true })).toBe("screen");
    expect(keyRowShown({ on: false, alt: true })).toBe(true);
    expect(keyRowShown({ on: true, alt: true })).toBe(true);
  });
  it("beside an agent: per the toggle, its own key set (PaneAgent)", () => {
    expect(keySetFor({ agent: true, alt: false })).toBe("agent");
    expect(keyRowShown({ on: false, alt: false })).toBe(false);
    expect(keyRowShown({ on: true, alt: false })).toBe(true);
  });
});

describe("the command line wires it", () => {
  const composer = src("ui/Composer.tsx");
  const pane = src("app/host/[key]/pane/[id].tsx");
  it("the row renders only when shown or being edited; a hardware keyboard's hint takes its place", () => {
    expect(composer).toContain("const rowShown = keyRowShown({ on: keysOn, alt });");
    // edit mode takes the command line's place (the PaneKeyEdit board); else the hint or the row
    expect(composer).toMatch(/\{editing \? \([\s\S]*?<KeyEditor [\s\S]*?\) : \(/);
    expect(composer).toMatch(/\{hardware \? \([\s\S]*?PANE_SHORTCUTS_HINT[\s\S]*?\) : rowShown \? \(\s*<View style=\{\[styles\.keys, bareKeys && styles\.keysBare\]\}>/);
  });
  it("Control keys toggles it, drawn filled while the row shows; under a full-screen program it cannot be turned off", () => {
    expect(composer).toContain("onPress={() => setKeysOn(!keysOn)}");
    expect(composer).toContain("{...toggleA11y(rowShown && !hardware, alt || hardware)}");
    expect(composer).toContain("disabled={alt || hardware}");
    expect(composer).toContain("style={({ pressed }) => [styles.round, rowShown && !hardware && styles.roundOn, pressed && styles.pressed]}");
  });
  it("the toggle is kept for the next pane (a tab change keeps the row as it was)", () => {
    expect(composer).toContain("const [keysOn, setKeysOnState] = useState(keysToggle.on);");
    expect(composer).toMatch(/const setKeysOn = \(on: boolean\) => \{\s*keysToggle\.on = on;/);
  });
  it("the pane says the alternate screen only while it shows it (Search output shows the blocks over it)", () => {
    expect(pane).toContain("alt={!!screen?.alt && fullScreen}");
    expect(pane).toContain('hint={asking ? "Or type an answer" : ownKeys ? "Type to the program" : undefined}');
  });
});
