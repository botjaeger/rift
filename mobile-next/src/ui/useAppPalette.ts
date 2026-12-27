// The palette Settings › Appearance resolves to (appearance.ts), for the root layout to provide.
import { useMemo } from "react";
import { useColorScheme } from "react-native";
import { resolveTheme } from "@/appearance";
import { useApp } from "@/runtime";
import { PHONE_DARK, PHONE_LIGHT } from "@/themes.phone";
import { computerInView } from "./inView";
import { paletteOf, type Palette } from "./theme";
import { useAccess } from "./useAccess";

/**
 * The app's palette now: with "Same as the computer", the theme of the computer in view
 * (computerInView: the one in view, else the only one paired), else the last one shown; with
 * "Match this phone", Light or Dark as the phone is; else the chosen theme. Until the settings are read
 * (the launch), Light or Dark as the phone is: the ground of the launch screen before it (app.json).
 */
export function useAppPalette(): Palette {
  const s = useApp();
  const scheme = useColorScheme();
  const inView = computerInView(s)?.theme;
  const access = useAccess();
  const theme = !s.ready && !s.loadError ? (scheme === "light" ? PHONE_LIGHT : PHONE_DARK) : resolveTheme(s.settings.appearance, { computer: inView, last: s.lastTheme, scheme });
  return useMemo(() => paletteOf(theme, access), [theme, access]);
}
