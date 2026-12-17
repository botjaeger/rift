// The phone's own two themes, Dark (the default) and Light: the Rift Paper design system
// (mobile-next/DESIGN.md). themes.data.ts is generated from the desktop's builtin themes; these two
// exist on the phone only, and a computer never sends them.
import type { Theme } from "./protocol/types";
import { BUILTIN_THEMES } from "./themes.data";

/** A theme the app can wear. `terminal`: the pane's own colours when they are not the page's (absent: the theme's). */
export interface AppTheme extends Theme {
  terminal?: Theme;
  /** Words and icons on the filled accent; absent: the page's ground or the bright text, whichever reads. */
  on_accent?: string;
}

/** The terminal's colours, the same in both themes but for its ground. */
const terminal = (name: string, bg: string): Theme => ({
  name,
  dark: true,
  bg,
  bg_chrome: bg,
  surface: "262420",
  border: "3f3b33",
  fg: "ede8dc",
  text_bright: "ede8dc",
  text_ui: "ede8dc",
  text_dim: "a59f92",
  text_muted: "a59f92",
  accent: "8db8dc",
  success: "8cc79b",
  error: "f08a80",
  warning: "e3b566",
  selection: "3b5064",
  ansi: [
    "35322b", "f08a80", "8cc79b", "e3b566", "8db8dc", "cda3cf", "84c5c4", "d6cfc0",
    "a59f92", "f08a80", "8cc79b", "e3b566", "8db8dc", "cda3cf", "84c5c4", "fcfbf7",
  ],
  cursor: "ede8dc",
});

const DARK_TERMINAL = terminal("Dark", "0d0c0a");
const LIGHT_TERMINAL = terminal("Light", "1c1b18");

export const PHONE_DARK: AppTheme = {
  name: "Dark",
  dark: true,
  bg: "1c1b18",
  bg_chrome: "262420",
  surface: "35322b",
  border: "3f3b33",
  fg: "ede8dc",
  text_bright: "ede8dc",
  text_ui: "ede8dc",
  text_dim: "afa99b",
  text_muted: "afa99b",
  accent: "8db8dc",
  success: "8cc79b",
  error: "f08a80",
  warning: "e3b566",
  selection: "3b5064",
  ansi: DARK_TERMINAL.ansi,
  cursor: "ede8dc",
  on_accent: "14202b",
  terminal: DARK_TERMINAL,
};

export const PHONE_LIGHT: AppTheme = {
  name: "Light",
  dark: false,
  bg: "f6f3ec",
  bg_chrome: "fcfbf7",
  surface: "eae4d7",
  border: "d6cfc0",
  fg: "1c1b18",
  text_bright: "1c1b18",
  text_ui: "1c1b18",
  text_dim: "5c584f",
  text_muted: "5c584f",
  accent: "1e4b6e",
  success: "1e6641",
  error: "9e2a2b",
  warning: "8a4b08",
  selection: "c3d3e0",
  ansi: [
    "1c1b18", "9e2a2b", "1e6641", "8a4b08", "1e4b6e", "7a3f7d", "1f6665", "5c584f",
    "5c584f", "9e2a2b", "1e6641", "8a4b08", "1e4b6e", "7a3f7d", "1f6665", "1c1b18",
  ],
  cursor: "1e4b6e",
  on_accent: "fcfbf7",
  terminal: LIGHT_TERMINAL,
};

/** Every theme Settings › Appearance offers: the phone's two, then the desktop's. */
export const APP_THEMES: readonly AppTheme[] = [PHONE_DARK, PHONE_LIGHT, ...BUILTIN_THEMES];

export const themeNamed = (name: string): AppTheme | undefined => APP_THEMES.find((t) => t.name === name);
