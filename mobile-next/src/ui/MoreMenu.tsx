import { useEffect, useState } from "react";
import { Modal, Pressable, Text, View } from "react-native";
import { keptZoom, onKeptZoom, setKeptZoom, ZOOM_MAX, ZOOM_MIN, zoomPercent, zoomStep } from "@/paneView";
import { KEY_MIN_FONT_SCALE } from "./ControlRow";
import { Icon, type IconName } from "./Icon";
import { CONTROL_FONT_SCALE, makeStyles, mono, ui, useColors } from "./theme";

interface Props {
  /** Where the menu hangs from the top of the screen (under row 1's ⋯). */
  top: number;
  onDismiss: () => void;
  /** Each action, absent where it cannot be done here (drawn dim, does nothing). */
  onNewTab?: () => void;
  onSplit?: () => void;
  /** Absent for a tab of one pane: Close tab closes it. */
  onClosePane?: () => void;
  onCloseTab?: () => void;
  onFind?: () => void;
  onSelectAll?: () => void;
  onSettings: () => void;
  /** This pane: the pane's chips, connection, pages, wrapping, notifications. */
  onThisPane?: () => void;
}

/**
 * The pane's ⋯ menu (Top bar · ⋯ menu): a card hanging under ⋯ at the top right. A 2×2 grid of New
 * tab, Split pane, Close pane and Close tab (red words on the same neutral tile: destructive is never
 * a red fill), then rows for Find, Select all output, Text size (its value; a tap shows − and + in its
 * place, the zoom a pinch changes), This pane and Settings. Each item
 * closes the menu, then does its thing; a tap outside closes it.
 */
export function MoreMenu({ top, onDismiss, onNewTab, onSplit, onClosePane, onCloseTab, onFind, onSelectAll, onSettings, onThisPane }: Props) {
  const colors = useColors();
  const styles = useStyles();
  const [sizing, setSizing] = useState(false);
  const [zoom, setZoom] = useState(keptZoom.value);
  useEffect(() => onKeptZoom(setZoom), []);
  const change = (z: number) => setZoom(setKeptZoom(z));
  const run = (fn: (() => void) | undefined) => () => {
    if (!fn) return;
    onDismiss();
    fn();
  };
  const tile = (icon: IconName, label: string, fn: (() => void) | undefined, red = false) => (
    <Pressable
      accessibilityRole="menuitem"
      accessibilityLabel={label}
      accessibilityState={{ disabled: !fn }}
      disabled={!fn}
      onPress={run(fn)}
      style={({ pressed }) => [styles.tile, !fn && styles.disabled, pressed && styles.pressed]}
    >
      <Icon name={icon} size={17} color={red ? colors.error : icon === "add" ? colors.accent : colors.textBright} />
      {/* a half-width tile: its words shrink to fit ("Close pane" was cut at AX5), never "Close pa…" */}
      <Text style={[styles.tileText, red && styles.redText]} numberOfLines={1} adjustsFontSizeToFit minimumFontScale={KEY_MIN_FONT_SCALE} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
        {label}
      </Text>
    </Pressable>
  );
  const row = (icon: IconName, label: string, fn: (() => void) | undefined, value?: string) => (
    <Pressable
      accessibilityRole="menuitem"
      accessibilityLabel={value ? `${label}, ${value}` : label}
      accessibilityState={{ disabled: !fn }}
      disabled={!fn}
      onPress={fn === undefined ? undefined : label === "Text size" ? fn : run(fn)}
      style={({ pressed }) => [styles.row, !fn && styles.disabled, pressed && styles.pressed]}
    >
      <Icon name={icon} size={15} color={colors.textMuted} />
      <Text style={styles.rowText} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
        {label}
      </Text>
      {value ? (
        <Text style={styles.value} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
          {value}
        </Text>
      ) : null}
    </Pressable>
  );
  return (
    <Modal transparent visible animationType="fade" onRequestClose={onDismiss} supportedOrientations={["portrait", "landscape"]}>
      <Pressable style={styles.backdrop} accessibilityLabel="Close menu" accessibilityRole="button" onPress={onDismiss} />
      <View style={[styles.menu, { top }]} accessibilityRole="menu" accessibilityLabel="Pane actions" accessibilityViewIsModal onAccessibilityEscape={onDismiss}>
        <View style={styles.grid}>
          {tile("add", "New tab", onNewTab)}
          {tile("newPane", "Split pane", onSplit)}
          {tile("closePane", "Close pane", onClosePane)}
          {tile("close", "Close tab", onCloseTab, true)}
        </View>
        <View style={styles.rows}>
          {row("search", "Find", onFind)}
          {row("selectAll", "Select all output", onSelectAll)}
          {sizing ? (
            // Text size open: − the size + in its row (the zoom a pinch changes, kept for the app's run)
            <View style={styles.row} accessible accessibilityRole="adjustable" accessibilityLabel="Text size" accessibilityValue={{ text: zoomPercent(zoom) }}
              accessibilityActions={[{ name: "increment" }, { name: "decrement" }]}
              onAccessibilityAction={(e) => change(zoomStep(zoom, e.nativeEvent.actionName === "increment" ? 1 : -1))}
            >
              <Icon name="textSize" size={15} color={colors.textMuted} />
              <Pressable accessibilityRole="button" accessibilityLabel="Smaller text" disabled={zoom <= ZOOM_MIN} onPress={() => change(zoomStep(zoom, -1))} hitSlop={6} style={({ pressed }) => [styles.step, zoom <= ZOOM_MIN && styles.disabled, pressed && styles.pressed]}>
                <Text style={styles.stepText} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>A−</Text>
              </Pressable>
              <Text style={[styles.value, styles.sizeValue]} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>{zoomPercent(zoom)}</Text>
              <Pressable accessibilityRole="button" accessibilityLabel="Larger text" disabled={zoom >= ZOOM_MAX} onPress={() => change(zoomStep(zoom, 1))} hitSlop={6} style={({ pressed }) => [styles.step, zoom >= ZOOM_MAX && styles.disabled, pressed && styles.pressed]}>
                <Text style={styles.stepText} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>A+</Text>
              </Pressable>
            </View>
          ) : (
            row("textSize", "Text size", () => setSizing(true), zoomPercent(zoom))
          )}
          {row("terminal", "This pane", onThisPane)}
          {row("settings", "Settings", onSettings)}
        </View>
      </View>
    </Modal>
  );
}

// the Stitch ⋯ menu: 268 pt, 10 from the right, radius 28 (the sheet's soft shadow), 10 in; the
// tiles radius 16, 12 in, 8 apart; the rows 40 pt, radius 16, 4 apart
const useStyles = makeStyles((colors) => ({
  backdrop: { position: "absolute", left: 0, right: 0, top: 0, bottom: 0 },
  menu: {
    position: "absolute",
    right: 10,
    width: 268,
    padding: 10,
    gap: 8,
    borderRadius: 28,
    backgroundColor: colors.menu,
    shadowColor: "#000",
    shadowOpacity: 0.45,
    shadowRadius: 24,
    shadowOffset: { width: 0, height: 12 },
    elevation: 12,
  },
  grid: { flexDirection: "row", flexWrap: "wrap", gap: 6 },
  tile: { width: 121, gap: 8, paddingHorizontal: 12, paddingVertical: 12, borderRadius: 16, backgroundColor: colors.raised, alignItems: "flex-start" },
  tileText: { fontFamily: ui(500), color: colors.textBright, fontSize: 14 },
  redText: { color: colors.error },
  rows: { gap: 4 },
  row: { height: 40, flexDirection: "row", alignItems: "center", gap: 10, paddingHorizontal: 12, borderRadius: 16, backgroundColor: colors.raised },
  rowText: { flex: 1, fontFamily: ui(500), color: colors.textBright, fontSize: 14 },
  value: { fontFamily: mono, color: colors.textMuted, fontSize: 11 },
  sizeValue: { flex: 1, textAlign: "center", fontFamily: mono, color: colors.textBright, fontSize: 12 },
  step: { width: 44, height: 28, borderRadius: 14, backgroundColor: colors.surface, alignItems: "center", justifyContent: "center" },
  stepText: { fontFamily: ui(600), color: colors.textBright, fontSize: 13 },
  disabled: { opacity: 0.4 },
  pressed: { opacity: 0.7 },
}));
