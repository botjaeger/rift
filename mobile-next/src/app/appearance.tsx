import { Pressable, Text, View } from "react-native";
import { fleet, useApp } from "@/runtime";
import type { Appearance } from "@/stores";
import { APP_THEMES, type AppTheme } from "@/themes.phone";
import { Icon } from "@/ui/Icon";
import { ChoiceRow, PageGroup, RowCard, SettingsPage } from "@/ui/Rows";
import { SaveError } from "@/ui/SaveError";
import { computerInView } from "@/ui/inView";
import { CONTROL_FONT_SCALE, font, makeStyles, paletteOf, radius, useColors } from "@/ui/theme";

/**
 * A theme: three lines of a terminal in its own colours, its name under them, a check in the
 * accent on the chosen one. A tap wears it.
 */
function ThemeTile({ theme, chosen, onPress }: { theme: AppTheme; chosen: boolean; onPress: () => void }) {
  const colors = useColors();
  const styles = useStyles();
  const p = paletteOf(theme);
  const ink = (color: string) => ({ color });
  const oneLine = {
    numberOfLines: 1,
    ellipsizeMode: "clip",
    allowFontScaling: false,
  } as const;
  return (
    <Pressable
      accessibilityRole="radio"
      accessibilityLabel={theme.name}
      accessibilityState={{ checked: chosen }}
      aria-checked={chosen}
      onPress={onPress}
      style={({ pressed }) => [styles.tile, pressed && styles.pressed]}
    >
      <View style={[styles.screen, { backgroundColor: p.bg, borderColor: p.hairline }]} importantForAccessibility="no-hide-descendants" accessibilityElementsHidden>
        <Text {...oneLine} style={[styles.code, { color: p.textBright }]}>
          <Text style={ink(p.accent)}>api</Text> <Text style={ink(p.success)}>main</Text> ❯ cargo test
        </Text>
        <Text {...oneLine} style={[styles.code, { color: p.textBright }]}>
          <Text style={ink(p.success)}>24 passed</Text>; <Text style={ink(p.error)}>1 failed</Text>
        </Text>
        <Text {...oneLine} style={[styles.code, { color: p.textBright }]}>
          <Text style={ink(p.warning)}>warning</Text> unused import
        </Text>
      </View>
      <View style={styles.caption}>
        <Text style={styles.name} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
          {theme.name}
        </Text>
        {chosen ? <Icon name="check" size={18} color={colors.accent} /> : null}
      </View>
    </Pressable>
  );
}

/**
 * Settings › Appearance: the phone's setting or the computer's theme, followed as it changes; or one
 * of the themes, the phone's own Dark and Light first. One of them all is chosen. The choice stays
 * on this phone.
 */
export default function AppearanceScreen() {
  const styles = useStyles();
  const s = useApp();
  const a = s.settings.appearance;
  const host = computerInView(s);
  const set = (appearance: Appearance) => void fleet.updateSettings({ appearance });
  const chosen = a.mode === "theme" ? a.theme : null;
  const grid = (themes: readonly AppTheme[], label: string) => (
    <View style={styles.grid} accessibilityRole="radiogroup" accessibilityLabel={label}>
      {themes.map((t) => (
        <View key={t.name} style={styles.cell}>
          <ThemeTile theme={t} chosen={chosen === t.name} onPress={() => set({ mode: "theme", theme: t.name })} />
        </View>
      ))}
    </View>
  );
  // with several computers and none opened yet, "the computer" is the one in view then
  const name = host?.record.name ?? (s.hosts.length > 0 ? "the computer" : "computer");
  const now = host?.theme?.name ?? s.lastTheme?.name;
  return (
    <SettingsPage title="Appearance" notice={<SaveError />} flush>
      <View accessibilityRole="radiogroup" accessibilityLabel="Follow">
        <PageGroup footer={a.mode === "computer" && s.hosts.length > 1 ? "With several computers paired, a pane uses its own computer’s theme." : undefined}>
          <RowCard>
            <ChoiceRow label="Match this phone" detail="Light by day, Dark at night" selected={a.mode === "phone"} onSelect={() => set({ mode: "phone" })} />
          </RowCard>
          <RowCard>
            <ChoiceRow
              label={`Match ${name}`}
              detail={s.hosts.length === 0 ? "Needs a computer" : host && !host.theme ? "Update Rift there to send its theme" : now ? `${now} now` : "Dark until it sends its theme"}
              selected={a.mode === "computer"}
              // the default of an older app with nothing paired stays chosen, so it can be seen
              disabled={s.hosts.length === 0 && a.mode !== "computer"}
              onSelect={() => set({ mode: "computer" })}
            />
          </RowCard>
        </PageGroup>
      </View>
      <PageGroup title="Themes" bare>
        {grid(APP_THEMES, "Themes")}
      </PageGroup>
    </SettingsPage>
  );
}

const useStyles = makeStyles((colors) => ({
  // two to a row, 12 apart, 16 between rows
  grid: { flexDirection: "row", flexWrap: "wrap", marginHorizontal: -6, rowGap: 16 },
  cell: { width: "50%", paddingHorizontal: 6 },
  tile: { gap: 8 },
  pressed: { opacity: 0.7 },
  screen: { padding: 8, borderWidth: 1, borderRadius: radius.small, overflow: "hidden" },
  code: { ...font.monoSmall },
  caption: { minHeight: 20, flexDirection: "row", alignItems: "center", gap: 4 },
  name: { ...font.labelSmall, flex: 1, minWidth: 0, color: colors.textBright },
}));
