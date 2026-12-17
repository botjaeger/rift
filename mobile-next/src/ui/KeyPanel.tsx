import { useState } from "react";
import { Pressable, ScrollView, Text, View, type LayoutChangeEvent } from "react-native";
import { controlKey, keyName, KEY_PANEL, PANEL_TABS, type PanelTab } from "@/controlKeys";
import { Icon } from "./Icon";
import { Segmented } from "./Rows";
import { KEY_GAP, KEY_H, KEY_MIN_FONT_SCALE, keyIconSize } from "./ControlRow";
import { CONTROL_FONT_SCALE, font, radius, makeStyles, useColors } from "./theme";

/** The tab the panel opened on last, this run: fn brings it back as it was. */
const lastTab: { tab: PanelTab } = { tab: "Control" };

/**
 * The key panel (phone plan §4): fn puts it in the keyboard's place, under the key row, and fn
 * takes it away again. On top the tabs (Control / Move / Fn / Symbols); then the tab's keys, six to
 * a line (Symbols eight); at its foot ABC (the keyboard back: the only one), space, delete and
 * return, which act as the keyboard's own would, and Edit row (the Keys page).
 * `height`: the keyboard's, so nothing above it moves.
 */
export function KeyPanel({
  height,
  bottom,
  disabled,
  onKey,
  onChar,
  onAbc,
  onSpace,
  onDelete,
  onReturn,
  onEdit,
}: {
  height: number;
  /** The home indicator's room at its foot. */
  bottom: number;
  disabled: boolean;
  /** A key's protocol name (⌃C, an arrow, F5). */
  onKey: (id: string) => void;
  /** A symbol: typed where the keyboard would type it. */
  onChar: (ch: string) => void;
  onAbc: () => void;
  onSpace: () => void;
  onDelete: () => void;
  onReturn: () => void;
  onEdit: () => void;
}) {
  const colors = useColors();
  const styles = useStyles();
  const [tab, setTabState] = useState<PanelTab>(lastTab.tab);
  const setTab = (t: PanelTab) => {
    lastTab.tab = t;
    setTabState(t);
  };
  // the grid's width, shared out
  const [gridW, setGridW] = useState(0);
  const columns = tab === "Symbols" ? 8 : 6;
  const keyW = gridW > 0 ? Math.floor((gridW - KEY_GAP * (columns - 1)) / columns) : 0;
  return (
    <View style={[styles.panel, { height, paddingBottom: Math.max(bottom, 8) }]} accessibilityLabel="All keys">
      <Segmented label="Keys" options={PANEL_TABS.map((t) => ({ value: t, label: t }))} value={tab} onChange={setTab} />
      <ScrollView style={styles.flex} contentContainerStyle={styles.grid} keyboardShouldPersistTaps="always" onLayout={(e: LayoutChangeEvent) => setGridW(e.nativeEvent.layout.width)}>
        {KEY_PANEL[tab].map((p) => {
          const k = controlKey(p.id)!;
          return (
            <Pressable
              key={p.id}
              accessibilityRole="button"
              accessibilityLabel={keyName(k)}
              accessibilityHint={k.tip}
              accessibilityState={{ disabled }}
              disabled={disabled}
              onPress={() => (k.char !== undefined ? onChar(k.char) : onKey(k.id))}
              style={({ pressed }) => [styles.key, { width: keyW }, disabled && styles.disabled, pressed && styles.keyPressed]}
            >
              <Text style={styles.label} numberOfLines={1} adjustsFontSizeToFit minimumFontScale={KEY_MIN_FONT_SCALE} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
                {k.label}
              </Text>
            </Pressable>
          );
        })}
      </ScrollView>
      <View style={styles.foot}>
        <Pressable accessibilityRole="button" accessibilityLabel="Show the keyboard" onPress={onAbc} style={({ pressed }) => [styles.footKey, pressed && styles.keyPressed]}>
          <Text style={styles.footText} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            ABC
          </Text>
        </Pressable>
        <Pressable accessibilityRole="button" accessibilityLabel="Space" disabled={disabled} onPress={onSpace} style={({ pressed }) => [styles.footKey, styles.space, pressed && styles.keyPressed]}>
          <Text style={styles.label} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            space
          </Text>
        </Pressable>
        <Pressable accessibilityRole="button" accessibilityLabel="Delete" disabled={disabled} onPress={onDelete} style={({ pressed }) => [styles.footKey, pressed && styles.keyPressed]}>
          <Icon name="backspace" size={keyIconSize("backspace")} color={colors.textBright} />
        </Pressable>
        <Pressable accessibilityRole="button" accessibilityLabel="Return" disabled={disabled} onPress={onReturn} style={({ pressed }) => [styles.footKey, pressed && styles.keyPressed]}>
          <Icon name="enter" size={keyIconSize("enter")} color={colors.textBright} />
        </Pressable>
        <Pressable accessibilityRole="button" accessibilityLabel="Edit row" accessibilityHint="Picks the key row's keys" onPress={onEdit} style={({ pressed }) => [styles.footKey, pressed && styles.keyPressed]}>
          <Text style={styles.footText} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            Edit row
          </Text>
        </Pressable>
      </View>
    </View>
  );
}

// On the page's ground, 12 pt in as the row above it; every key 44 pt on the surface, 3 apart.
const useStyles = makeStyles((colors) => ({
  panel: { backgroundColor: colors.bg, paddingHorizontal: 12 },
  flex: { flex: 1, marginTop: 4 },
  grid: { flexDirection: "row", flexWrap: "wrap", gap: KEY_GAP },
  key: { height: KEY_H, borderRadius: radius.control, backgroundColor: colors.surface, alignItems: "center", justifyContent: "center" },
  keyPressed: { opacity: 0.7 },
  disabled: { opacity: 0.4 },
  label: { ...font.monoStrong, color: colors.textBright },
  foot: { flexDirection: "row", gap: KEY_GAP, height: KEY_H, marginTop: 8 },
  footKey: { minWidth: 56, paddingHorizontal: 12, borderRadius: radius.control, backgroundColor: colors.surface, alignItems: "center", justifyContent: "center" },
  space: { flex: 1 },
  footText: { ...font.labelSmall, color: colors.textBright },
}));
