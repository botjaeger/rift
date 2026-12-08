import { readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";

// A hardware keyboard hides the key row (the UxHardware board). The native side (GameController's
// GCKeyboard in modules/rift-keys) is a device check; here: the JS reads, its fallbacks and the wiring.
vi.mock("expo", () => ({ requireOptionalNativeModule: () => null }));
const { hardwareKeyboardNow, watchHardwareKeyboard } = await import("../modules/rift-keys/src/hardwareKeyboard");

function fakeNative(connected: boolean) {
  let listener: ((e: { connected: boolean }) => void) | null = null;
  const remove = vi.fn(() => {
    listener = null;
  });
  return {
    mod: {
      hardwareKeyboard: () => connected,
      addListener: (_event: "onHardwareKeyboard", l: (e: { connected: boolean }) => void) => {
        listener = l;
        return { remove };
      },
    },
    emit: (c: boolean) => listener?.({ connected: c }),
    remove,
  };
}

describe("a hardware keyboard", () => {
  it("reads whether one is connected now; false without the native module or its function, or when it throws", () => {
    expect(hardwareKeyboardNow(fakeNative(true).mod)).toBe(true);
    expect(hardwareKeyboardNow(fakeNative(false).mod)).toBe(false);
    expect(hardwareKeyboardNow(null)).toBe(false);
    expect(hardwareKeyboardNow({})).toBe(false);
    expect(hardwareKeyboardNow({ hardwareKeyboard: () => { throw new Error("gone"); } })).toBe(false);
    // the app's own default: no native module in this run
    expect(hardwareKeyboardNow()).toBe(false);
  });

  it("follows connects and disconnects until unsubscribed", () => {
    const n = fakeNative(false);
    const seen: boolean[] = [];
    const stop = watchHardwareKeyboard((c) => seen.push(c), n.mod);
    n.emit(true);
    n.emit(false);
    expect(seen).toEqual([true, false]);
    stop();
    expect(n.remove).toHaveBeenCalledTimes(1);
    n.emit(true);
    expect(seen).toEqual([true, false]);
    // no native event: nothing to follow, and the unsubscribe is safe
    expect(() => watchHardwareKeyboard(() => {}, {})()).not.toThrow();
  });

  it("the one key row (the command line's) hides while one is connected, the ⌘ hint in its place; the module asks GameController and posts each change", () => {
    const s = readFileSync(new URL("../src/ui/Composer.tsx", import.meta.url), "utf8");
    expect(s).toContain("const hardware = useHardwareKeyboard();");
    expect(s).toMatch(/\{hardware \? \(\s*\/\/[^\n]*\n\s*<Text style=\{styles\.hint\}[^>]*>\s*\{PANE_SHORTCUTS_HINT\}\s*<\/Text>\s*\) : rowShown \? \(\s*<View style=\{\[?styles\.keys\b/);
    // the screen draws no row of its own: every screen has the command line's (the PaneProgram board)
    const screen = readFileSync(new URL("../src/ui/StreamTerminal.tsx", import.meta.url), "utf8");
    expect(screen).not.toContain("<ControlRow");
    expect(screen).not.toContain("useHardwareKeyboard");
    const swift = readFileSync(new URL("../modules/rift-keys/ios/RiftKeysModule.swift", import.meta.url), "utf8");
    expect(swift).toContain("GCKeyboard.coalesced != nil");
    expect(swift).toContain(".GCKeyboardDidConnect");
    expect(swift).toContain(".GCKeyboardDidDisconnect");
    expect(readFileSync(new URL("../modules/rift-keys/ios/RiftKeys.podspec", import.meta.url), "utf8")).toContain("'GameController'");
  });
});
