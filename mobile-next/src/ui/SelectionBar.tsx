import { useEffect } from "react";
import { BackHandler, Pressable, Text, View } from "react-native";
import { countLabel, selectionCount } from "@/selection";
import { Icon } from "./Icon";
import { glyph } from "./Screen";
import { CONTROL_FONT_SCALE, ui, makeStyles, useColors } from "./theme";

/**
 * The bar a selection shows (the "Redesign: selection" board), one for block output and a program's
 * screen: Word, Line, All, To prompt and ✕, always in the same places. All is the whole block or the
 * whole screen (`of`). It is docked over the pane's controls (the message box, the key row), which
 * stay in place under it, hidden, so it never covers the selected text, a handle or the cursor, and
 * nothing moves when it comes.
 *
 * Its first line says how much is selected and, once that is on the clipboard, "✓ Copied" (kept in
 * view while the selection stays copied; the caller announces each copy once, so this line is not
 * a live region), else `note`. To prompt is disabled, with `promptOff` as its screen reader hint, when the
 * selection cannot go into a command line here. Android's Back ends the selection, not the pane.
 */
export function SelectionBar({
  selected,
  copied,
  of,
  note,
  onWord,
  onLine,
  onAll,
  onPrompt,
  promptOff,
  onCancel,
}: {
  selected: string;
  copied: boolean;
  /** What All selects: the block's text or the program's screen. */
  of: "block" | "screen";
  note?: string;
  onWord: () => void;
  onLine: () => void;
  onAll: () => void;
  /** Puts the selection in the command line; omitted, To prompt is disabled and `promptOff` says why. */
  onPrompt?: () => void;
  promptOff?: string;
  onCancel: () => void;
}) {
  const colors = useColors();
  const styles = useStyles();
  useEffect(() => {
    const sub = BackHandler.addEventListener("hardwareBackPress", () => {
      onCancel();
      return true;
    });
    return () => sub.remove();
  }, [onCancel]);
  const key = (label: string, hint: string, onPress: (() => void) | undefined, prompt = false) => (
    <Pressable
      key={label}
      accessibilityRole="button"
      accessibilityLabel={label}
      accessibilityHint={onPress ? hint : promptOff}
      accessibilityState={{ disabled: !onPress }}
      disabled={!onPress}
      onPress={onPress}
      hitSlop={5}
      style={({ pressed }) => [styles.key, prompt && styles.promptKey, !onPress && styles.disabled, pressed && styles.pressed]}
    >
      <Text style={[styles.keyText, prompt && styles.promptText]} numberOfLines={1} adjustsFontSizeToFit minimumFontScale={0.75} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
        {label}
      </Text>
    </Pressable>
  );
  return (
    <View style={styles.bar} accessibilityRole="toolbar" accessibilityLabel="Selection">
      <View style={styles.info}>
        <Text style={styles.count}>{countLabel(selectionCount(selected))}</Text>
        <View style={styles.flex} />
        {/* the screen's "Screen held" (the PaneSelectScreen board), then what is on the clipboard */}
        {note ? <Text style={styles.note}>{note}</Text> : null}
        {copied ? <Text style={styles.copied}>✓ Copied</Text> : null}
      </View>
      <View style={styles.keys}>
        {key("Word", "Select whole words", onWord)}
        {key("Line", "Select whole lines", onLine)}
        {key("All", of === "block" ? "Select all of this block" : "Select the whole screen", onAll)}
        {key("To prompt", "Put the selection in the command line", onPrompt, true)}
        <Pressable accessibilityRole="button" accessibilityLabel="End the selection" onPress={onCancel} hitSlop={5} style={({ pressed }) => [styles.key, styles.close, pressed && styles.pressed]}>
          {/* the board's 16 pt Material ✕; iOS's symbol draws larger at a size */}
          <Icon name="close" size={glyph(15, 11)} color={colors.textSoft} />
        </Pressable>
      </View>
      <Text style={styles.foot}>{`All selects the whole ${of}.`}</Text>
    </View>
  );
}

// The PaneSelect board's `selbar`: edge to edge on the sheet's ground under a line, 10 pt over and
// 12 in; the count line (muted 13), then the small buttons 6 apart (`.btn.sm`: 34 pt, radius 8, the
// surface with its line; To prompt in the accent), the round ✕ (`.x`, 34 pt), the hint under them.
const useStyles = makeStyles((colors) => ({
  bar: { paddingHorizontal: 12, paddingTop: 10, paddingBottom: 8, borderTopWidth: 1, borderTopColor: colors.hairline, backgroundColor: colors.sheet },
  info: { flexDirection: "row", alignItems: "center", gap: 10, paddingHorizontal: 2, paddingBottom: 8 },
  flex: { flex: 1 },
  count: { fontFamily: ui(400), color: colors.textMuted, fontSize: 13, lineHeight: 18 },
  copied: { fontFamily: ui(400), color: colors.success, fontSize: 13, lineHeight: 18 },
  note: { fontFamily: ui(400), color: colors.textMuted, fontSize: 13, lineHeight: 18 },
  keys: { flexDirection: "row", gap: 6, alignItems: "center" },
  key: { flex: 1, height: 34, paddingHorizontal: 8, borderRadius: 8, alignItems: "center", justifyContent: "center", backgroundColor: colors.surface, borderWidth: 1, borderColor: colors.hairline },
  promptKey: { flex: 1.4, borderColor: `${colors.accent}55` },
  close: { flex: 0, width: 34, borderRadius: 17, borderWidth: 0, backgroundColor: colors.raised },
  keyText: { fontFamily: ui(500), color: colors.textBright, fontSize: 13.5 },
  promptText: { color: colors.accent },
  foot: { fontFamily: ui(400), color: colors.textMuted, fontSize: 12, lineHeight: 16, paddingHorizontal: 2, paddingTop: 8 },
  disabled: { opacity: 0.45 },
  pressed: { opacity: 0.7 },
}));
