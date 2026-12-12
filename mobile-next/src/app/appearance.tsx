import { useState } from "react";
import { Pressable, Text, View } from "react-native";
import { computerDetail } from "@/appearance";
import { fleet, useApp } from "@/runtime";
import type { Appearance } from "@/stores";
import { BUILTIN_THEMES } from "@/themes.data";
import { NavRow, PageGroup, RowCard, SettingsPage, SwitchRow } from "@/ui/Rows";
import { SaveError } from "@/ui/SaveError";
import { computerInView } from "@/ui/inView";
import { contrast } from "@/ui/palette";
import { CONTROL_FONT_SCALE, makeStyles, mono, paletteOf, ui, useColors } from "@/ui/theme";

/** Below this ratio to its card a theme's preview gets an edge (it would vanish into the card). */
const PREVIEW_EDGE = 1.1;

/** The themes the grid shows first (R10: the terminal's own four); the rest wait under More themes. */
export const MAIN_THEMES = ["Dark Default", "Light Default", "Graphite", "Paper"] as const;

/** Themes per row of the grid (the Stitch "Top bar · Appearance" render). */
export const THEME_COLUMNS = 2;

/**
 * A theme's card (the render): a preview on its own ground with "Aa" in its text, its name under
 * it; the chosen one ringed in the accent with its name in the accent. A tap chooses it.
 */
function ThemeCard({ name, chosen, onPress }: { name: string; chosen: boolean; onPress: () => void }) {
  const colors = useColors();
  const styles = useStyles();
  const p = paletteOf(BUILTIN_THEMES.find((t) => t.name === name)!);
  // a preview the colour of the card it sits on (Light Default's white on Paper's card) keeps an edge
  const edge = contrast(p.bg, colors.surface) < PREVIEW_EDGE;
  return (
    <Pressable
      accessibilityRole="radio"
      accessibilityLabel={name}
      accessibilityState={{ checked: chosen }}
      aria-checked={chosen}
      onPress={onPress}
      style={({ pressed }) => [styles.card, chosen && styles.chosen, pressed && styles.pressed]}
    >
      <View style={[styles.preview, { backgroundColor: p.bg }, edge && styles.previewEdge]}>
        <Text style={[styles.aa, { color: p.textBright }]} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
          Aa
        </Text>
        <View style={[styles.accentDot, { backgroundColor: p.accent }]} />
      </View>
      <Text style={[styles.name, chosen && styles.nameChosen]} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
        {name}
      </Text>
    </Pressable>
  );
}

/**
 * Settings › Appearance (the Stitch "Top bar · Appearance" render, R1 page): the theme grid (the
 * terminal's four, then More themes for the rest of the desktop's builtin themes), then whether
 * the app follows the computer's theme or the phone's light and dark instead. The choice stays on
 * this phone.
 */
export default function AppearanceScreen() {
  const colors = useColors();
  const styles = useStyles();
  const s = useApp();
  const a = s.settings.appearance;
  const host = computerInView(s);
  const set = (appearance: Appearance) => void fleet.updateSettings({ appearance });
  const others = BUILTIN_THEMES.map((t) => t.name).filter((n) => !(MAIN_THEMES as readonly string[]).includes(n));
  // More themes opens by itself when the chosen theme is one of them
  const [more, setMore] = useState(() => a.mode === "theme" && others.includes(a.theme));
  // a switch turned off goes back to a chosen theme: the one shown now when it is a builtin one
  const shown = BUILTIN_THEMES.some((t) => t.name === colors.name) ? colors.name : "Dark Default";
  const chosen = a.mode === "theme" ? a.theme : null;
  const grid = (names: readonly string[]) => (
    <View style={styles.grid}>
      {names.map((n) => (
        <View key={n} style={styles.cell}>
          <ThemeCard name={n} chosen={chosen === n} onPress={() => set({ mode: "theme", theme: n })} />
        </View>
      ))}
    </View>
  );
  return (
    <SettingsPage title="Appearance" notice={<SaveError />}>
      <View style={styles.group}>
        <Text style={styles.caption} accessibilityRole="header">
          Theme
        </Text>
        <View accessibilityRole="radiogroup" accessibilityLabel="Theme">
          {grid(MAIN_THEMES)}
          {more ? <View style={styles.moreGrid}>{grid(others)}</View> : null}
        </View>
        <RowCard>
          <NavRow
            first
            label={more ? "Fewer themes" : "More themes"}
            value={more ? undefined : String(others.length)}
            monoValue
            expanded={more}
            hint={`The other ${others.length} themes of the terminal`}
            onPress={() => setMore((m) => !m)}
          />
        </RowCard>
      </View>
      <PageGroup footer="With several computers paired, a pane uses its own computer’s theme; All tabs and Settings use the last one opened.">
        <RowCard>
          <SwitchRow
            first
            label="Follow the computer’s theme"
            detail={computerDetail(host ? { name: host.record.name, theme: host.theme } : null, s.lastTheme)}
            value={a.mode === "computer"}
            onChange={(on) => set(on ? { mode: "computer" } : { mode: "theme", theme: shown })}
          />
        </RowCard>
        <RowCard>
          <SwitchRow
            first
            label="Match this phone"
            detail="Light Default by day, Dark Default at night"
            value={a.mode === "phone"}
            onChange={(on) => set(on ? { mode: "phone" } : { mode: "theme", theme: shown })}
          />
        </RowCard>
      </PageGroup>
    </SettingsPage>
  );
}

// The render: the caption 13 muted, the grid's cards in two columns 8 apart, each a 14 pt card
// on the row cards' ground with an 8 pt inset preview (radius 10) and its name under it.
const useStyles = makeStyles((colors) => ({
  group: { gap: 8 },
  caption: { fontFamily: ui(500), color: colors.textMuted, fontSize: 13, lineHeight: 17, paddingHorizontal: 4 },
  grid: { flexDirection: "row", flexWrap: "wrap", marginHorizontal: -4, rowGap: 8 },
  moreGrid: { marginTop: 8 },
  cell: { width: `${100 / THEME_COLUMNS}%`, paddingHorizontal: 4 },
  card: { backgroundColor: colors.surface, borderRadius: 14, padding: 8, gap: 8, borderWidth: 2, borderColor: "transparent" },
  chosen: { borderColor: colors.accent, backgroundColor: colors.tints.accentBadge },
  pressed: { opacity: 0.8 },
  preview: { height: 48, borderRadius: 10, alignItems: "center", justifyContent: "center" },
  previewEdge: { borderWidth: 1, borderColor: colors.borderStrong },
  aa: { fontFamily: mono, fontSize: 14 },
  accentDot: { position: "absolute", right: 8, bottom: 8, width: 8, height: 8, borderRadius: 4 },
  name: { fontFamily: ui(500), color: colors.textMuted, fontSize: 13, lineHeight: 17, textAlign: "center", paddingBottom: 2 },
  nameChosen: { color: colors.accent },
}));
