import { describe, expect, it, vi } from "vitest";
import * as palette from "../src/ui/palette";
import * as scale from "../src/ui/scale";
import * as themes from "../src/themes.phone";
import { load } from "./helpers/render";

// Bold Text and Increase Contrast: the settings are read and followed (useAccess.ts), and each makes a
// palette of its own (theme.ts).

type Styles = Record<string, { fontFamily?: string; color?: string }>;
interface Theme {
  heavier: (s: Styles) => Styles;
  paletteOf: (t: unknown, a?: { bold: boolean; contrast: boolean }) => palette.Palette;
  makeStyles: (f: (c: palette.Palette) => Styles) => () => Styles;
}

const theme = (now: { palette?: palette.Palette } = {}) =>
  load("ui/theme.ts", {
    react: { createContext: () => ({}), createElement: () => null, useContext: () => now.palette },
    "react-native": { Platform: { OS: "ios", select: (o: { ios?: unknown }) => o.ios }, StyleSheet: { create: (s: unknown) => s }, useWindowDimensions: () => ({ fontScale: 1 }) },
    "../themes.phone": themes,
    "./palette": palette,
    "./scale": scale,
  }) as unknown as Theme;

describe("Bold Text", () => {
  it("takes every face one weight up, and leaves a style without a face", () => {
    const { heavier } = theme();
    expect(heavier({ a: { fontFamily: "Geist-Regular", color: "#fff" }, b: { fontFamily: "Geist-Medium" }, c: { fontFamily: "JetBrainsMono-Regular" }, d: { fontFamily: "JetBrainsMono-SemiBold" }, e: { color: "#000" } })).toEqual({
      a: { fontFamily: "Geist-Medium", color: "#fff" },
      b: { fontFamily: "Geist-SemiBold" },
      c: { fontFamily: "JetBrainsMono-Medium" },
      d: { fontFamily: "JetBrainsMono-Bold" },
      e: { color: "#000" },
    });
  });
  it("a sheet made for a bold palette has the heavier faces, the plain one's stays as it was", () => {
    const now: { palette?: palette.Palette } = {};
    const { paletteOf, makeStyles } = theme(now);
    const useStyles = makeStyles(() => ({ t: { fontFamily: "Geist-Regular" } }));
    now.palette = paletteOf(themes.PHONE_DARK);
    expect(useStyles().t!.fontFamily).toBe("Geist-Regular");
    now.palette = paletteOf(themes.PHONE_DARK, { bold: true, contrast: false });
    expect(useStyles().t!.fontFamily).toBe("Geist-Medium");
  });
});

describe("the phone's settings", () => {
  it("are read once, and a change is told to who listens", async () => {
    const on: Record<string, (v: boolean) => void> = {};
    let subscribe: (l: () => void) => () => void = () => () => {};
    const { useAccess } = load("ui/useAccess.ts", {
      react: {
        useSyncExternalStore: (s: typeof subscribe, get: () => unknown) => {
          subscribe = s;
          return get();
        },
      },
      "react-native": {
        Platform: { OS: "ios" },
        AccessibilityInfo: {
          isBoldTextEnabled: async () => true,
          isDarkerSystemColorsEnabled: async () => false,
          addEventListener: (name: string, fn: (v: boolean) => void) => (on[name] = fn),
        },
      },
      "./theme": {},
    }) as unknown as { useAccess: () => { bold: boolean; contrast: boolean } };
    expect(useAccess()).toEqual({ bold: false, contrast: false });
    const told = vi.fn();
    const stop = subscribe(told);
    await vi.waitFor(() => expect(useAccess()).toEqual({ bold: true, contrast: false }));
    expect(told).toHaveBeenCalledOnce();
    on.darkerSystemColorsChanged!(true);
    expect(useAccess()).toEqual({ bold: true, contrast: true });
    on.darkerSystemColorsChanged!(true); // the same again: nothing to draw
    expect(told).toHaveBeenCalledTimes(2);
    stop();
    on.boldTextChanged!(false);
    expect(told).toHaveBeenCalledTimes(2);
  });
});
