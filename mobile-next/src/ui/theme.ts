// The app's palette at runtime (palette.ts makes it from a theme; the root layout provides the
// one Settings › Appearance resolves to) and the identity's faces: Geist for prose, JetBrains
// Mono for titles, labels, commands and output. The fonts are embedded at build time (app.json, expo-font
// `fonts`; assets/fonts). Android takes no weight from fontWeight on a custom family, so
// every weight is a family of its own, and no style sets fontWeight (test/fonts.test.ts).
//
// Colours are never read at module load: a component reads them with `useColors()`, and its
// styles come from `const useStyles = makeStyles((colors) => ({ ... }))`, called in the component
// as `const styles = useStyles()` (made once per palette).
import { createContext, createElement, useContext, type ReactNode } from "react";
import { Platform, StyleSheet, useWindowDimensions, type ImageStyle, type TextStyle, type ViewStyle } from "react-native";
import { PHONE_DARK, type AppTheme } from "../themes.phone";
import { paletteFrom, strongerContrast, withAlpha, type Palette } from "./palette";
import { typeScale } from "./scale";

export type { Palette } from "./palette";

const palettes = new Map<string, Palette>();

/** The phone's accessibility settings a palette follows (useAccess.ts). */
export interface Access {
  /** Bold Text: every face one weight heavier (`makeStyles`). */
  bold: boolean;
  /** Increase Contrast: stronger lines and quiet text (palette.ts `strongerContrast`). */
  contrast: boolean;
}
const PLAIN: Access = { bold: false, contrast: false };
/** The palettes made with Bold Text on: their style sheets take the heavier faces. */
const boldPalettes = new WeakSet<Palette>();

/** The palette of `theme`, made once per theme and setting (the same object while they are the same). */
export function paletteOf(theme: AppTheme, access: Access = PLAIN): Palette {
  const key = `${access.bold ? "b" : ""}${access.contrast ? "c" : ""}${JSON.stringify(theme)}`;
  let p = palettes.get(key);
  if (!p) {
    p = paletteFrom(theme);
    if (access.contrast) p = strongerContrast(p);
    if (access.bold) boldPalettes.add(p);
    // a computer could send many: keep the few in use
    if (palettes.size >= 32) palettes.clear();
    palettes.set(key, p);
  }
  return p;
}

const PaletteContext = createContext<Palette>(paletteOf(PHONE_DARK));

/** Gives `palette` to everything under it (the root layout; a camera page's Dark). */
export function PaletteProvider({ palette, children }: { palette: Palette; children?: ReactNode }) {
  return createElement(PaletteContext.Provider, { value: palette }, children);
}

/** The palette in use: every colour by name (`colors.accent`), `tints`, `dark`, `name`. */
export function useColors(): Palette {
  return useContext(PaletteContext);
}

/**
 * A style sheet made from the palette: `const useStyles = makeStyles((colors) => ({ ... }))` at
 * module level, `const styles = useStyles()` in the component. Each palette's sheet is made
 * once.
 */
type NamedStyles = { [name: string]: ViewStyle | TextStyle | ImageStyle };

export function makeStyles<T extends NamedStyles>(factory: (colors: Palette) => T): () => Readonly<T> {
  const made = new WeakMap<Palette, Readonly<T>>();
  return function useStyles(): Readonly<T> {
    const colors = useContext(PaletteContext);
    let sheet = made.get(colors);
    if (!sheet) {
      sheet = StyleSheet.create(boldPalettes.has(colors) ? heavier(factory(colors)) : factory(colors));
      made.set(colors, sheet);
    }
    return sheet;
  };
}

/** Every style's face one weight up. A named face takes no weight from iOS, so Bold Text needs this. */
export function heavier<T extends NamedStyles>(styles: T): T {
  return Object.fromEntries(
    Object.entries(styles).map(([name, st]) => {
      const up = HEAVIER[(st as TextStyle).fontFamily ?? ""];
      return [name, up ? { ...st, fontFamily: up } : st];
    }),
  ) as T;
}

/** Each face's family name: its PostScript name, which is also its file name (iOS and Android). */
export const FONT_FACES = {
  regular: "Geist-Regular",
  medium: "Geist-Medium",
  semibold: "Geist-SemiBold",
  mono: "JetBrainsMono-Regular",
  monoMedium: "JetBrainsMono-Medium",
  monoSemibold: "JetBrainsMono-SemiBold",
  monoBold: "JetBrainsMono-Bold",
} as const;

/** On the web the faces are not embedded: fall back to the same families, then the system's. */
const face = (name: string, fallback: string) => (Platform.OS === "web" ? `${name}, ${fallback}` : name);

const HEAVIER: Readonly<Record<string, string>> = {
  [FONT_FACES.regular]: FONT_FACES.medium,
  [FONT_FACES.medium]: FONT_FACES.semibold,
  [FONT_FACES.mono]: FONT_FACES.monoMedium,
  [FONT_FACES.monoMedium]: FONT_FACES.monoSemibold,
  [FONT_FACES.monoSemibold]: FONT_FACES.monoBold,
};

/**
 * A value made from the palette (a map of colours by tone), once per palette:
 * `const toneColor = fromPalette((colors) => ({ ok: colors.success }))`, then
 * `toneColor(colors).ok` in the component.
 */
export function fromPalette<T>(make: (colors: Palette) => T): (colors: Palette) => T {
  const made = new WeakMap<Palette, T>();
  return (colors) => {
    if (!made.has(colors)) made.set(colors, make(colors));
    return made.get(colors)!;
  };
}

/** Geist at the boards' weights: 400 (text), 500 (buttons, a chosen segment), 600 (a tab's name, primary buttons). */
export function ui(weight: 400 | 500 | 600 = 400): string {
  const name = weight === 600 ? FONT_FACES.semibold : weight === 500 ? FONT_FACES.medium : FONT_FACES.regular;
  return face(name, "Geist, system-ui, sans-serif");
}

export const mono = face(FONT_FACES.mono, "'JetBrains Mono', Menlo, monospace");
export const monoMedium = face(FONT_FACES.monoMedium, "'JetBrains Mono', Menlo, monospace");
/** Titles, keys and labels set in mono (the boards' `.ttl`, `.k`: 600). */
export const monoSemibold = face(FONT_FACES.monoSemibold, "'JetBrains Mono', Menlo, monospace");
/** Bold terminal text (a run's bold flag). */
export const monoBold = face(FONT_FACES.monoBold, "'JetBrains Mono', Menlo, monospace");

/**
 * The most the text of the key row and the pane's header grows with the system's text size
 * (`maxFontSizeMultiplier`): the largest standard size (xxxL, about 1.35), as UIKit's own bars and
 * keys stop. Those two take the terminal's room, and their keys and buttons never scale: past it a
 * key's label spilled out of the key ("E" for Esc). Everything else grows to `TEXT_FONT_SCALE`.
 */
export const CONTROL_FONT_SCALE = 1.35;
/** How far a control's, a title's and a row's text grows: 200%, what Apple asks of an app. Running text has no cap. */
export const TEXT_FONT_SCALE = 2;
/**
 * From this text size on (the first accessibility size, about 1.65; the largest standard one is
 * 1.35) a row of text beside its buttons stacks: the text on its own line, the buttons under it. Side
 * by side the buttons grew and left the text a word per line ("Ca / n't / rea / ch").
 */
export const STACK_FONT_SCALE = 1.6;
/**
 * The most a card docked over the command line grows with the system's text size (an agent's
 * question and its answers, the reconnect banner): past it one took the whole screen at the
 * largest sizes, hid the output and pushed the command line off it ("Reconnectin / g", the f4 walk).
 */
export const DOCKED_FONT_SCALE = 2;

/** An icon's size beside text at the system's text size: it grows with the words, half as fast, to 1.5 times. */
export function useIconScale(): number {
  return Math.min(1.5, Math.max(1, 1 + (useWindowDimensions().fontScale - 1) / 2));
}

/** Whether rows of text and buttons stack at the system's text size ([STACK_FONT_SCALE]). */
export function useStacked(): boolean {
  return useWindowDimensions().fontScale >= STACK_FONT_SCALE;
}
/** Minimum touch target (Apple HIG 44 pt). */
export const TOUCH = 44;
export { radius, space } from "./scale";

/** The type scale (scale.ts) in the app's faces. */
export const font = typeScale(ui, mono, monoMedium);

/** `#rrggbb` with an alpha byte (`tint(colors.accent, 0x22)`): the mockups' tinted grounds. */
export const tint = withAlpha;
