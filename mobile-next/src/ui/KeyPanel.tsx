import { useState } from "react";
import { Pressable, ScrollView, Text, View, type LayoutChangeEvent } from "react-native";
import { controlKey, heldMods, keyName, KEY_PANEL, latchTap, LETTER_KEYS, letterFace, PANEL_TABS, type Mods, type PanelTab } from "@/controlKeys";
import { latch as latchTick } from "@/haptics";
import { Icon } from "./Icon";
import { Segmented } from "./Rows";
import { KEY_GAP, KEY_H, KEY_MIN_FONT_SCALE, keyIconSize } from "./ControlRow";
import { CONTROL_FONT_SCALE, font, radius, makeStyles, useColors } from "./theme";

/** The tab the panel opened on last, this run: fn brings it back as it was. */
const lastTab: { tab: PanelTab } = { tab: "Control" };

/** The terminal's least height over the panel: a line of it. */
const TERMINAL_LINE = 40;

/**
 * The panel's height: the keyboard's, or its `own` where that is more; never more than what is left
 * of the `window` under the header and the message box and key row (`above`). The keyboard's height
 * is the one last seen: upright, it is most of a phone on its side. The grid scrolls in what is left.
 */
export function panelHeight(o: { keyboard: number; own: number; window: number; header: number; above: number }): number {
  return Math.max(0, Math.min(Math.max(o.keyboard, o.own), o.window - o.header - o.above - TERMINAL_LINE));
}

/**
 * The key panel (phone plan §4): fn puts it in the keyboard's place, under the key row, and fn
 * takes it away again. On top the tabs (Control / Letters / Move / Fn / Symbols); then the tab's keys,
 * six to a line (Symbols eight, Letters ten: they go to the program at once); at its foot ABC (the keyboard back: the only one), space, delete and
 * return, which act as the keyboard's own would (on Letters as the letters do), and Edit row (the Keys page).
 * `height`: the keyboard's, so nothing above it moves (`panelHeight`); `onTop`: where it starts in its parent.
 */
export function KeyPanel({
  height,
  onTop,
  bottom,
  disabled,
  mods,
  onMods,
  onLetter,
  onKey,
  onChar,
  onAbc,
  onDirect,
  onSpace,
  onDelete,
  onReturn,
  onEdit,
}: {
  height: number;
  onTop: (y: number) => void;
  /** The home indicator's room at its foot. */
  bottom: number;
  disabled: boolean;
  /** The key row's held modifiers: the Letters tab shows what they make of a letter, and has its own shift. */
  mods: Mods;
  onMods: (mods: Mods) => void;
  /** A character of the Letters tab: to the program at once, never into the message box. */
  onLetter: (ch: string) => void;
  /** A key's protocol name (⌃C, an arrow, F5). */
  onKey: (id: string) => void;
  /** A symbol: typed where the keyboard would type it. */
  onChar: (ch: string) => void;
  onAbc: () => void;
  /** A key by its name, straight to the program: the Letters page's delete and return. */
  onDirect: (id: string) => void;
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
  // Letters types into the program, thus its space, delete and return do too (never the message box)
  const direct = tab === "Letters";
  const columns = tab === "Letters" ? 10 : tab === "Symbols" ? 8 : 6;
  const keyW = gridW > 0 ? Math.floor((gridW - KEY_GAP * (columns - 1)) / columns) : 0;
  return (
    <View style={[styles.panel, { height, paddingBottom: Math.max(bottom, 8) }]} onLayout={(e: LayoutChangeEvent) => onTop(e.nativeEvent.layout.y)} accessibilityLabel="All keys">
      <Segmented label="Keys" options={PANEL_TABS.map((t) => ({ value: t, label: t }))} value={tab} onChange={setTab} byLabel />
      <ScrollView style={styles.flex} contentContainerStyle={styles.grid} keyboardShouldPersistTaps="always" onLayout={(e: LayoutChangeEvent) => setGridW(e.nativeEvent.layout.width)}>
        {tab === "Letters"
          ? LETTER_KEYS.map((ch) => {
              const shift = ch === "shift";
              const on = shift && mods.shift !== "off";
              const face = shift ? { label: "", name: keyName(controlKey(ch)!) } : letterFace(ch, heldMods(mods));
              return (
                <Pressable
                  key={ch}
                  accessibilityRole="button"
                  accessibilityLabel={face.name}
                  accessibilityState={shift ? { disabled, selected: on } : { disabled }}
                  disabled={disabled}
                  onPress={() => {
                    if (!shift) return onLetter(ch);
                    const next = latchTap(mods.shift, false);
                    onMods({ ...mods, shift: next });
                    if (next !== "off") latchTick();
                  }}
                  style={({ pressed }) => [styles.key, { width: keyW }, on && styles.held, disabled && styles.disabled, pressed && styles.keyPressed]}
                >
                  {shift ? (
                    <Icon name="shift" size={18} color={on ? colors.onAccent : colors.textBright} />
                  ) : (
                    <Text style={styles.label} numberOfLines={1} adjustsFontSizeToFit minimumFontScale={KEY_MIN_FONT_SCALE} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
                      {face.label}
                    </Text>
                  )}
                </Pressable>
              );
            })
          : KEY_PANEL[tab].map((p) => {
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
        <Pressable accessibilityRole="button" accessibilityLabel="Space" disabled={disabled} onPress={direct ? () => onLetter(" ") : onSpace} style={({ pressed }) => [styles.footKey, styles.space, pressed && styles.keyPressed]}>
          <Text style={styles.label} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            space
          </Text>
        </Pressable>
        <Pressable accessibilityRole="button" accessibilityLabel="Delete" disabled={disabled} onPress={direct ? () => onDirect("backspace") : onDelete} style={({ pressed }) => [styles.footKey, pressed && styles.keyPressed]}>
          <Icon name="backspace" size={keyIconSize("backspace")} color={colors.textBright} />
        </Pressable>
        <Pressable accessibilityRole="button" accessibilityLabel="Return" disabled={disabled} onPress={direct ? () => onDirect("enter") : onReturn} style={({ pressed }) => [styles.footKey, pressed && styles.keyPressed]}>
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
  // shift, held for the next letter: as a held key of the row
  held: { backgroundColor: colors.accent },
  keyPressed: { opacity: 0.7 },
  disabled: { opacity: 0.4 },
  label: { ...font.monoStrong, color: colors.textBright },
  foot: { flexDirection: "row", gap: KEY_GAP, height: KEY_H, marginTop: 8 },
  footKey: { minWidth: 56, paddingHorizontal: 12, borderRadius: radius.control, backgroundColor: colors.surface, alignItems: "center", justifyContent: "center" },
  space: { flex: 1 },
  footText: { ...font.labelSmall, color: colors.textBright },
}));
