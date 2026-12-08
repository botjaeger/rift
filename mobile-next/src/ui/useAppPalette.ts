// The palette Settings › Appearance resolves to (appearance.ts), for the root layout to provide.
import { useMemo } from "react";
import { useColorScheme } from "react-native";
import { resolveTheme } from "@/appearance";
import { useApp } from "@/runtime";
import { computerInView } from "./inView";
import { paletteOf, type Palette } from "./theme";

/**
 * The app's palette now: with "Same as the computer", the theme of the computer in view
 * (computerInView: the one in view, else the only one paired), else the last one shown; with
 * "Match this phone", Light or Dark Default as the phone is; else the chosen builtin theme.
 */
export function useAppPalette(): Palette {
  const s = useApp();
  const scheme = useColorScheme();
  const inView = computerInView(s)?.theme;
  const theme = resolveTheme(s.settings.appearance, { computer: inView, last: s.lastTheme, scheme });
  return useMemo(() => paletteOf(theme), [theme]);
}
