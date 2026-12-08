import { Pressable, Text, View } from "react-native";
import { computerDetail } from "@/appearance";
import { fleet, useApp } from "@/runtime";
import type { Appearance } from "@/stores";
import { BUILTIN_THEMES } from "@/themes.data";
import { CardBox, ChoiceRow, Group, SettingsPage } from "@/ui/Rows";
import { SaveError } from "@/ui/SaveError";
import { computerInView } from "@/ui/inView";
import { CONTROL_FONT_SCALE, makeStyles, paletteOf, tint, ui, useColors } from "@/ui/theme";

/** Themes per row of the swatch grid (the AppearanceChoose board). */
export const SWATCH_COLUMNS = 5;

/** A swatch's side (the AppearanceChoose board: 52 × 52, radius 12). */
export const SWATCH = 52;

/**
 * A theme's swatch (the AppearanceChoose board): its ground, 52 pt square, with its accent as a
 * 10 pt dot 6 pt from the corner, and its name under it (bright when chosen); a tap chooses it.
 * The chosen one is ringed in the accent.
 */
function Swatch({ name, bg, accent, chosen, onPress }: { name: string; bg: string; accent: string; chosen: boolean; onPress: () => void }) {
  const styles = useStyles();
  return (
    <Pressable
      accessibilityRole="radio"
      accessibilityLabel={name}
      accessibilityState={{ checked: chosen }}
      aria-checked={chosen}
      onPress={onPress}
      style={({ pressed }) => [styles.cell, pressed && styles.pressed]}
    >
      <View style={[styles.swatch, { backgroundColor: bg }, chosen && styles.chosen]}>
        <View style={[styles.swatchDot, { backgroundColor: accent }]} />
      </View>
      <Text style={[styles.name, chosen && styles.nameChosen]} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
        {name}
      </Text>
    </Pressable>
  );
}

/**
 * Settings › Appearance (the Appearance boards): the computer's theme (the default), the phone's
 * light or dark, or one of the desktop's builtin themes, picked from the swatch grid that opens
 * under the choices once "Choose a theme" is chosen. The choice stays on this phone.
 */
export default function AppearanceScreen() {
  const colors = useColors();
  const styles = useStyles();
  const s = useApp();
  const a = s.settings.appearance;
  const host = computerInView(s);
  const set = (appearance: Appearance) => void fleet.updateSettings({ appearance });
  // "Choose a theme" starts on the theme shown now when it is a builtin one
  const chosen = a.mode === "theme" ? a.theme : BUILTIN_THEMES.some((t) => t.name === colors.name) ? colors.name : "Dark Default";
  return (
    <SettingsPage title="Appearance" notice={<SaveError />}>
      <Group title="Theme">
        <CardBox>
          <View accessibilityRole="radiogroup" accessibilityLabel="Theme">
            <ChoiceRow
              first
              label="Same as the computer"
              detail={computerDetail(host ? { name: host.record.name, theme: host.theme } : null, s.lastTheme)}
              selected={a.mode === "computer"}
              onSelect={() => set({ mode: "computer" })}
            />
            <ChoiceRow
              label="Match this phone"
              detail="Light Default by day, Dark Default at night"
              selected={a.mode === "phone"}
              onSelect={() => set({ mode: "phone" })}
            />
            <ChoiceRow
              label="Choose a theme"
              detail={`The same ${BUILTIN_THEMES.length} themes as the terminal`}
              selected={a.mode === "theme"}
              onSelect={() => set({ mode: "theme", theme: chosen })}
            />
          </View>
        </CardBox>
      </Group>
      {a.mode === "theme" ? (
        <View style={styles.grid} accessibilityRole="radiogroup" accessibilityLabel="Themes">
          {BUILTIN_THEMES.map((t) => {
            const p = paletteOf(t);
            return <Swatch key={t.name} name={t.name} bg={p.bg} accent={p.accent} chosen={a.theme === t.name} onPress={() => set({ mode: "theme", theme: t.name })} />;
          })}
        </View>
      ) : null}
      <Text style={[styles.foot, a.mode !== "theme" && styles.footUnderCard]}>With several computers paired, a pane uses its own computer’s theme; All tabs and Settings use the last one opened.</Text>
    </SettingsPage>
  );
}

// The board, in the page's 12 pt gutter (SettingsPage's groups 18 apart): swatches 18 pt under the
// card, 20 pt from the page's edge and 72 pt apart at 390 pt (five 20 % columns, 3 pt further in),
// rows 10 pt apart; the note 12.5 pt, 18 pt under the names (14 under the card without the grid)
// and 24 pt in.
const useStyles = makeStyles((colors) => ({
  grid: { flexDirection: "row", flexWrap: "wrap", rowGap: 10, paddingHorizontal: 3 },
  cell: { width: `${100 / SWATCH_COLUMNS}%`, alignItems: "center", gap: 5 },
  swatch: {
    width: SWATCH,
    height: SWATCH,
    borderRadius: 12,
    borderWidth: 1,
    // the board's rim: a faint line on light and dark grounds alike
    borderColor: tint(colors.textBright, 0x22),
    alignItems: "flex-end",
    justifyContent: "flex-end",
    padding: 6,
  },
  chosen: { borderColor: colors.accent, borderWidth: 2, padding: 5 },
  swatchDot: { width: 10, height: 10, borderRadius: 5 },
  name: { fontFamily: ui(400), color: colors.textMuted, fontSize: 10.5, lineHeight: 14, maxWidth: 62, textAlign: "center" },
  nameChosen: { color: colors.textBright },
  pressed: { opacity: 0.7 },
  foot: { fontFamily: ui(400), color: colors.textMuted, fontSize: 12.5, lineHeight: 18, paddingHorizontal: 12 },
  footUnderCard: { marginTop: -4 },
}));
