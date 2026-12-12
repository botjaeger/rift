import { useState } from "react";
import { Pressable, ScrollView, Text, View, type LayoutChangeEvent } from "react-native";
import { controlKey, keyName, KEY_PANEL, PANEL_TABS, panelCaption, type PanelTab } from "@/controlKeys";
import { Icon } from "./Icon";
import { Segmented } from "./Rows";
import { KEY_MIN_FONT_SCALE } from "./ControlRow";
import { CONTROL_FONT_SCALE, monoSemibold, ui, makeStyles, useColors } from "./theme";

/** The gap between the panel's keys. */
const GAP = 6;

/** The tab the panel opened on last, this run: fn brings it back as it was. */
const lastTab: { tab: PanelTab } = { tab: "Control" };

/**
 * The key panel (phone plan §4, the Stitch key panel): fn puts it in the keyboard's place and the
 * key row hides. On top the tabs (Control / Move / Fn / Symbols, the one segmented control R7) and
 * Edit row (the Edit row sheet); then the tab's keys (Control's with what each does under it);
 * at its foot ABC (the keyboard back: the only one), space, delete and return, which act as the
 * keyboard's own would, and hide (the panel goes, no keyboard in its place). `height`: the keyboard's, so nothing above it moves.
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
  onHide,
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
  /** Puts the panel away, no keyboard in its place. */
  onHide: () => void;
}) {
  const colors = useColors();
  const styles = useStyles();
  const [tab, setTabState] = useState<PanelTab>(lastTab.tab);
  const setTab = (t: PanelTab) => {
    lastTab.tab = t;
    setTabState(t);
  };
  const big = tab === "Control";
  // the grid's width, shared out: three keys to a line on Control, six on the others
  const [gridW, setGridW] = useState(0);
  const columns = big ? 3 : 6;
  const keyW = gridW > 0 ? Math.floor((gridW - GAP * (columns - 1)) / columns) : 0;
  return (
    <View style={[styles.panel, { height, paddingBottom: Math.max(bottom, 8) }]} accessibilityLabel="All keys">
      <View style={styles.head}>
        <View style={styles.tabs}>
          <Segmented label="Keys" options={PANEL_TABS.map((t) => ({ value: t, label: t }))} value={tab} onChange={setTab} />
        </View>
        <Pressable accessibilityRole="button" accessibilityLabel="Edit row" accessibilityHint="Picks the key row's keys" onPress={onEdit} hitSlop={4} style={({ pressed }) => [styles.edit, pressed && styles.pressed]}>
          <Text style={styles.editText} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            Edit row
          </Text>
        </Pressable>
      </View>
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
              style={({ pressed }) => [styles.key, big ? styles.keyBig : styles.keySmall, { width: keyW }, disabled && styles.disabled, pressed && styles.keyPressed]}
            >
              <Text style={styles.label} numberOfLines={1} adjustsFontSizeToFit minimumFontScale={KEY_MIN_FONT_SCALE} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
                {k.label}
              </Text>
              {big && panelCaption(p) ? (
                <Text style={styles.caption} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
                  {panelCaption(p)}
                </Text>
              ) : null}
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
          <Text style={styles.footText} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            space
          </Text>
        </Pressable>
        <Pressable accessibilityRole="button" accessibilityLabel="Delete" disabled={disabled} onPress={onDelete} style={({ pressed }) => [styles.footKey, pressed && styles.keyPressed]}>
          <Text style={styles.footText} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            delete
          </Text>
        </Pressable>
        <Pressable accessibilityRole="button" accessibilityLabel="Return" disabled={disabled} onPress={onReturn} style={({ pressed }) => [styles.footKey, pressed && styles.keyPressed]}>
          <Text style={[styles.footText, { color: colors.textBright }]} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            return
          </Text>
        </Pressable>
        <Pressable accessibilityRole="button" accessibilityLabel="Hide keys" onPress={onHide} style={({ pressed }) => [styles.footKey, styles.hide, pressed && styles.keyPressed]}>
          <Icon name="hideKeyboard" size={18} color={colors.textBright} />
        </Pressable>
      </View>
    </View>
  );
}

// The Stitch key panel: the sheet's ground edge to edge in the keyboard's place, 8 pt in, 8 pt
// between its parts; Control's keys three to a line, 44 pt, the rest six to a line, 40 pt; the
// keys flat on the surface, 10 pt corners; the foot 44 pt, space taking what is left
const useStyles = makeStyles((colors) => ({
  panel: { backgroundColor: colors.sheet, paddingTop: 8, paddingHorizontal: 8, gap: 8, borderTopLeftRadius: 14, borderTopRightRadius: 14 },
  head: { flexDirection: "row", alignItems: "center", gap: 6 },
  tabs: { flex: 1, minWidth: 0 },
  edit: { height: 36, paddingHorizontal: 12, borderRadius: 14, backgroundColor: colors.surface, alignItems: "center", justifyContent: "center" },
  hide: { minWidth: 44, paddingHorizontal: 0 },
  editText: { fontFamily: ui(600), color: colors.textBright, fontSize: 13 },
  pressed: { opacity: 0.7 },
  flex: { flex: 1 },
  grid: { flexDirection: "row", flexWrap: "wrap", gap: GAP },
  key: { borderRadius: 10, backgroundColor: colors.surface, alignItems: "center", justifyContent: "center", gap: 1 },
  keyBig: { height: 44 },
  keySmall: { height: 40 },
  keyPressed: { backgroundColor: colors.raised },
  disabled: { opacity: 0.4 },
  label: { fontFamily: monoSemibold, color: colors.textBright, fontSize: 14 },
  caption: { fontFamily: ui(400), color: colors.textMuted, fontSize: 11 },
  foot: { flexDirection: "row", gap: 6, height: 44 },
  footKey: { minWidth: 56, paddingHorizontal: 10, borderRadius: 10, backgroundColor: colors.surface, alignItems: "center", justifyContent: "center" },
  space: { flex: 1 },
  footText: { fontFamily: ui(500), color: colors.text, fontSize: 15 },
}));
