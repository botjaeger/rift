import { readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import { watchPaneShortcuts } from "../modules/rift-keys/src/hardwareKeyboard";

vi.mock("expo", () => ({ requireOptionalNativeModule: () => null }));
import { paneShortcut, PANE_SHORTCUTS_HINT } from "../src/keyboard";

// A full-screen program's command line (the PaneProgram board), the hardware keyboard's ⌘ shortcuts (the
// UxHardware board) and the key row's edit mode (the UxKeyEdit board).

const src = (f: string) => readFileSync(new URL(`../${f}`, import.meta.url), "utf8");
const pane = src("src/app/host/[key]/pane/[id].tsx");

describe("a full-screen program has the command line everywhere has (PaneProgram)", () => {
  it("every screen: the screen, then the command line and the key row under it; no row on the screen", () => {
    expect(pane).toContain("{footer}\n        </>\n      ) : closed ? (");
    expect(pane).not.toContain("bareScreen ? dockedFooter : dock(null)");
    expect(src("src/ui/StreamTerminal.tsx")).not.toContain("<ControlRow");
  });
  it("a program with its own keys still types from its screen, and its message box types keys in", () => {
    expect(pane).toContain("const ownKeys = fullScreen && !screenIsBare({ fullScreen, asking, agent, pinned, alt: !!screen?.alt });");
    expect(pane).toContain("ownKeys={ownKeys}");
    expect(pane).toContain("keystrokes={ownKeys}");
    expect(src("src/ui/StreamTerminal.tsx")).toContain("const typing = operate && canType && ownKeys;");
  });
  it("a program with its own keys reaches the key row: no message box under htop or vim (the Stitch htop render)", () => {
    expect(pane).toContain("fieldHidden={ownKeys && !compact}");
    const composer = src("src/ui/Composer.tsx");
    // the box (+, field, send) goes; the key row stays (`rowShown`), and the notes over the box
    expect(composer).toContain("{bareKeys || fieldHidden ? null : (");
    const after = composer.slice(composer.indexOf("{bareKeys || fieldHidden ? null : ("));
    expect(after.indexOf('accessibilityLabel="Attach"')).toBeLessThan(after.indexOf(") : rowShown ? ("));
  });
  it("one set of latched modifiers: the row's, the box's and the screen's typing", () => {
    expect(pane.match(/mods=\{mods\}\n\s*onMods=\{setMods\}/g)).toHaveLength(2);
    expect(src("src/ui/Composer.tsx")).not.toContain("useState<Mods>");
    expect(src("src/ui/StreamTerminal.tsx")).not.toContain("useState<Mods>");
  });
});

describe("a hardware keyboard's ⌘ shortcuts (UxHardware)", () => {
  const press = (key: string, mods: Partial<{ ctrl: boolean; alt: boolean; shift: boolean; meta: boolean }> = {}) => ({ key, ctrl: false, alt: false, shift: false, meta: false, ...mods });
  it("⌘T, ⌘[ and ⌘]; nothing without ⌘ or with another modifier", () => {
    expect(paneShortcut(press("t", { meta: true }))).toBe("new-tab");
    expect(paneShortcut(press("T", { meta: true }))).toBe("new-tab");
    expect(paneShortcut(press("[", { meta: true }))).toBe("prev-tab");
    expect(paneShortcut(press("]", { meta: true }))).toBe("next-tab");
    expect(paneShortcut(press("t"))).toBeNull();
    expect(paneShortcut(press("t", { ctrl: true }))).toBeNull();
    expect(paneShortcut(press("t", { meta: true, shift: true }))).toBeNull();
    expect(paneShortcut(press("[", { meta: true, alt: true }))).toBeNull();
    expect(paneShortcut(press("w", { meta: true }))).toBeNull();
  });
  it("the hint says what the board says", () => {
    expect(PANE_SHORTCUTS_HINT).toBe("⌘T new tab · ⌘[ ⌘] tabs");
  });
  it("the pane: ⌘T the New tab sheet, ⌘[ ⌘] the switcher's step", () => {
    expect(pane).toContain('if (canOpenTab) openNewTab();\n    } else onStepTab(shortcut === "next-tab" ? 1 : -1);');
    expect(pane).toContain('router.push({ pathname: "/new-tab", params: { key, pane: String(paneId) } });');
    // while the pane is on top, from any field or none: the module's root key commands
    expect(pane).toContain("if (!focused) return;\n    return watchPaneShortcuts((e) => {\n      const shortcut = paneShortcut(e);\n      if (shortcut) paneKey.current(shortcut);\n    });\n  }, [focused]);");
    // one route only: the screen and the box leave ⌘ to it
    expect(src("src/ui/StreamTerminal.tsx")).not.toContain("paneShortcut");
    expect(src("src/ui/Composer.tsx")).not.toContain("paneShortcut");
  });
  it("the subscription: the native event when the module has it, nothing without (Android, the web)", () => {
    const listeners: Record<string, (e: unknown) => void> = {};
    let removed = 0;
    const mod = { addListener: (event: string, l: (e: unknown) => void) => ((listeners[event] = l), { remove: () => void removed++ }) };
    const got: unknown[] = [];
    const stop = watchPaneShortcuts((e) => got.push(e), mod as never);
    listeners.onPaneShortcut?.({ key: "]", meta: true });
    expect(got).toEqual([{ key: "]", meta: true }]);
    stop();
    expect(removed).toBe(1);
    expect(() => watchPaneShortcuts(() => {}, null)()).not.toThrow();
    expect(() => watchPaneShortcuts(() => {}, {})()).not.toThrow();
  });
  it("iOS: the root view controller's key commands, so ⌘ works with nothing focused", () => {
    const swift = src("modules/rift-keys/ios/RiftKeysModule.swift");
    expect(swift).toContain('private static let paneCommands: [UIKeyCommand] = ["t", "[", "]"].map');
    expect(swift).toContain("command.wantsPriorityOverSystemBehavior = true");
    expect(swift).toContain("root.addKeyCommand(command)");
    expect(swift).toContain("@objc func riftPaneShortcut(_ command: UIKeyCommand)");
    expect(src("modules/rift-keys/ios/KeyCaptureView.swift")).not.toContain("paneCommands");
  });
});

describe("the Keys page's slots", () => {
  const sheet = src("src/app/control-keys.tsx");
  const row = src("src/ui/ControlRow.tsx");
  it("equal slots, the height of a finger; a tap takes the key out (no ✕ over it)", () => {
    expect(sheet).toContain('<View style={styles.slots} accessibilityRole="list"');
    expect(sheet).toContain("slot: { flex: 1, minWidth: 0, height: TOUCH },");
    expect(sheet).not.toContain('name="close"');
  });
  it("a key's label shrinks rather than lose letters (ctrl at the largest text size on a 375 pt phone)", () => {
    expect(row).toContain("numberOfLines={1} adjustsFontSizeToFit minimumFontScale={KEY_MIN_FONT_SCALE} maxFontSizeMultiplier={CONTROL_FONT_SCALE}");
  });
});
