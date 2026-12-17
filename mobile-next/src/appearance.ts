// Which theme the app shows (Settings › Appearance), free of React Native imports. `computer`:
// the theme of the computer in view (the pane's or host page's computer; elsewhere the last one
// opened), else the theme the app last showed, else Dark. `phone`: Light or Dark as the phone is.
// `theme`: that one of the app's themes (themes.phone.ts APP_THEMES). The choice stays on the phone.

import type { Theme } from "./protocol/types";
import type { Appearance } from "./stores";
import { PHONE_DARK, PHONE_LIGHT, themeNamed, type AppTheme } from "./themes.phone";

export interface ThemeSources {
  /** The theme of the computer in view (absent: none in view, or it sent none). */
  computer?: Theme | null;
  /** The computer's theme the app last showed. */
  last: Theme | null;
  /** The phone's appearance (`useColorScheme`); null when the system does not say. */
  scheme: string | null | undefined;
}

export function resolveTheme(appearance: Appearance, from: ThemeSources): AppTheme {
  switch (appearance.mode) {
    case "phone":
      return from.scheme === "light" ? PHONE_LIGHT : PHONE_DARK;
    case "theme":
      return themeNamed(appearance.theme) ?? PHONE_DARK;
    case "computer":
      return from.computer ?? from.last ?? PHONE_DARK;
  }
}

/** Settings › Appearance's row value ("Same as the computer"). */
export function appearanceLabel(appearance: Appearance): string {
  switch (appearance.mode) {
    case "phone":
      return "Match this phone";
    case "theme":
      return appearance.theme;
    case "computer":
      return "Same as the computer";
  }
}
