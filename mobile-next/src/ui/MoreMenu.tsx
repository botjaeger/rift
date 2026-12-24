import { useEffect, useRef, useState } from "react";
import { Platform, Pressable, Text, View } from "react-native";
import { keptZoom, onKeptZoom, setKeptZoom, ZOOM_MAX, ZOOM_MIN, zoomPercent, zoomStep } from "@/paneView";
import { Icon, type IconName } from "./Icon";
import { LongLinesRow } from "./LongLinesRow";
import { TileMenu } from "./TileMenu";
import { CONTROL_FONT_SCALE, font, radius, TOUCH, makeStyles, useColors } from "./theme";

interface Props {
  /** Where the menu hangs from the top of the screen (under row 1's ⋯). */
  top: number;
  visible: boolean;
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
  /** A coding agent's pane (feature `views`): *Screen* or *Agent view*, what it changes to. Absent anywhere else, with its row. */
  view?: { label: "Screen" | "Agent view"; onPress: () => void };
  /** This pane: the pane's chips, connection, pages, wrapping, notifications. */
  onThisPane?: () => void;
}

/**
 * The pane's ⋯ menu, hanging under ⋯ (TileMenu.tsx): tiles for New tab, Split pane, Close pane and
 * Close tab (red words on the same tile: destructive is never a red fill), then rows for the agent view (a coding agent's pane only), Find,
 * Select all output, Text size (its value; a tap shows − and + in its place, the zoom a pinch
 * changes), Long lines (LongLinesRow.tsx; not over an agent view), This pane and Settings. Each item closes the menu, then does its thing. The two closes may
 * ask in a ConfirmSheet, a Modal as this menu is: iOS drops one presented over the other still going
 * away, so they wait until the menu is gone (the menu stays mounted and turns `visible` off).
 */
export function MoreMenu({ top, visible, onDismiss: dismiss, onNewTab, onSplit, onClosePane, onCloseTab, onFind, onSelectAll, onSettings, view, onThisPane }: Props) {
  const colors = useColors();
  const styles = useStyles();
  const [sizing, setSizing] = useState(false);
  const [zoom, setZoom] = useState(keptZoom.value);
  useEffect(() => onKeptZoom(setZoom), []);
  const change = (z: number) => setZoom(setKeptZoom(z));
  const onDismiss = () => {
    setSizing(false);
    dismiss();
  };
  const asking = useRef<(() => void) | null>(null);
  const gone = () => {
    const fn = asking.current;
    asking.current = null;
    fn?.();
  };
  // only iOS tells when a menu has gone
  const onceGone = (fn: () => void) => {
    asking.current = fn;
    if (Platform.OS !== "ios") gone();
  };
  const run = (fn: (() => void) | undefined) => () => {
    if (!fn) return;
    onDismiss();
    fn();
  };
  const row = (icon: IconName, label: string, fn: (() => void) | undefined, value?: string) => (
    <Pressable
      accessibilityRole="menuitem"
      accessibilityLabel={value ? `${label}, ${value}` : label}
      accessibilityState={{ disabled: !fn }}
      disabled={!fn}
      onPress={fn === undefined ? undefined : label === "Text size" ? fn : run(fn)}
      style={({ pressed }) => [styles.row, !fn && styles.disabled, pressed && styles.pressed]}
    >
      <Icon name={icon} size={18} color={colors.textMuted} />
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
    <TileMenu
      label="Pane actions"
      at={{ top, right: 4 }}
      visible={visible}
      onDismiss={onDismiss}
      onGone={gone}
      tiles={[
        { icon: "add", label: "New tab", onPress: onNewTab },
        { icon: "newPane", label: "Split pane", onPress: onSplit },
        { icon: "closePane", label: "Close pane", onPress: onClosePane && (() => onceGone(onClosePane)) },
        { icon: "close", label: "Close tab", onPress: onCloseTab && (() => onceGone(onCloseTab)), destructive: true },
      ]}
    >
      <View style={styles.rows}>
        {view ? row("terminal", view.label, view.onPress) : null}
        {row("search", "Find", onFind)}
        {row("selectAll", "Select all output", onSelectAll)}
        {sizing ? (
          // Text size open: − the size + in its row (the zoom a pinch changes, kept for the app's run)
          <View style={[styles.row, styles.stepRow]} accessible accessibilityRole="adjustable" accessibilityLabel="Text size" accessibilityValue={{ text: zoomPercent(zoom) }}
            accessibilityActions={[{ name: "increment" }, { name: "decrement" }]}
            onAccessibilityAction={(e) => change(zoomStep(zoom, e.nativeEvent.actionName === "increment" ? 1 : -1))}
          >
            <Icon name="textSize" size={18} color={colors.textMuted} />
            <Pressable accessibilityRole="button" accessibilityLabel="Smaller text" disabled={zoom <= ZOOM_MIN} onPress={() => change(zoomStep(zoom, -1))} style={({ pressed }) => [styles.step, zoom <= ZOOM_MIN && styles.disabled, pressed && styles.pressed]}>
              <Text style={styles.stepText} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>A−</Text>
            </Pressable>
            <Text style={[styles.value, styles.sizeValue]} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>{zoomPercent(zoom)}</Text>
            <Pressable accessibilityRole="button" accessibilityLabel="Larger text" disabled={zoom >= ZOOM_MAX} onPress={() => change(zoomStep(zoom, 1))} style={({ pressed }) => [styles.step, zoom >= ZOOM_MAX && styles.disabled, pressed && styles.pressed]}>
              <Text style={styles.stepText} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>A+</Text>
            </Pressable>
          </View>
        ) : (
          row("textSize", "Text size", () => setSizing(true), zoomPercent(zoom))
        )}
        {view?.label === "Screen" ? null : <LongLinesRow />}
        {row("terminal", "This pane", onThisPane)}
        {row("settings", "Settings", onSettings)}
      </View>
    </TileMenu>
  );
}

// the rows under the tiles: 44 pt, 4 apart, on a control's fill
const useStyles = makeStyles((colors) => ({
  rows: { gap: 4 },
  row: { height: TOUCH, flexDirection: "row", alignItems: "center", gap: 10, paddingHorizontal: 12, borderRadius: radius.control, backgroundColor: colors.surface },
  // − and + fill the row's height: 44 pt to the touch
  stepRow: { paddingRight: 0 },
  rowText: { ...font.labelSmall, flex: 1, color: colors.textBright },
  value: { ...font.mono, color: colors.textMuted },
  sizeValue: { flex: 1, textAlign: "center", color: colors.textBright },
  step: { width: TOUCH, height: TOUCH, alignItems: "center", justifyContent: "center" },
  stepText: { ...font.labelSmall, color: colors.accent },
  disabled: { opacity: 0.4 },
  pressed: { opacity: 0.7 },
}));
