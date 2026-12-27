import { useEffect, useRef, useState } from "react";
import { Platform, Pressable, Text, View } from "react-native";
import { keptZoom, onKeptZoom, setKeptZoom, ZOOM_MAX, ZOOM_MIN, zoomPercent, zoomStep } from "@/paneView";
import { Icon, type IconName } from "./Icon";
import { LongLinesRow } from "./LongLinesRow";
import { TileMenu } from "./TileMenu";
import { TEXT_FONT_SCALE, font, radius, TOUCH, makeStyles, useColors } from "./theme";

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
  view?: { label: "Screen" | "Agent View"; onPress: () => void };
  /** This pane: the pane's chips, connection, pages, wrapping, notifications. */
  onThisPane?: () => void;
}

/**
 * The pane's ⋯ menu, hanging under ⋯ (TileMenu.tsx, the HigMenuNew board): tiles for New Tab and
 * Split Pane, then rows for the agent view (a coding agent's pane only), Find, Select All Output,
 * Text Size (its value; a tap shows − and + in its place, the zoom a pinch changes), Long Lines
 * (LongLinesRow.tsx; not over an agent view), This Pane and Settings; apart at the end, in red
 * words, Close Pane (a split tab) and Close Tab. Each item closes the menu, then does its thing. The two closes may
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
  const run = (fn: () => void) => () => {
    onDismiss();
    fn();
  };
  const row = (icon: IconName, label: string, fn: (() => void) | undefined, value?: string) => <MenuRow icon={icon} label={label} value={value} onPress={fn} />;
  return (
    <TileMenu
      label="Pane actions"
      at={{ top, right: 4 }}
      visible={visible}
      onDismiss={onDismiss}
      onGone={gone}
      tiles={[
        { icon: "add", label: "New Tab", onPress: onNewTab },
        { icon: "newPane", label: "Split Pane", onPress: onSplit },
      ]}
    >
      <View style={styles.rows}>
        {view ? row("terminal", view.label, view.onPress && run(view.onPress)) : null}
        {row("search", "Find", onFind && run(onFind))}
        {row("selectAll", "Select All Output", onSelectAll && run(onSelectAll))}
        {sizing ? (
          // Text size open: − the size + in its row (the zoom a pinch changes, kept for the app's run)
          <View style={[styles.row, styles.stepRow]} accessible accessibilityRole="adjustable" accessibilityLabel="Text Size" accessibilityValue={{ text: zoomPercent(zoom) }}
            accessibilityActions={[{ name: "increment" }, { name: "decrement" }]}
            onAccessibilityAction={(e) => change(zoomStep(zoom, e.nativeEvent.actionName === "increment" ? 1 : -1))}
          >
            <Icon name="textSize" size={18} color={colors.textMuted} />
            <Pressable accessibilityRole="button" accessibilityLabel="Smaller text" disabled={zoom <= ZOOM_MIN} onPress={() => change(zoomStep(zoom, -1))} style={({ pressed }) => [styles.step, zoom <= ZOOM_MIN && styles.disabled, pressed && styles.pressed]}>
              <Text style={styles.stepText} maxFontSizeMultiplier={TEXT_FONT_SCALE}>A−</Text>
            </Pressable>
            <Text style={[styles.value, styles.sizeValue]} maxFontSizeMultiplier={TEXT_FONT_SCALE}>{zoomPercent(zoom)}</Text>
            <Pressable accessibilityRole="button" accessibilityLabel="Larger text" disabled={zoom >= ZOOM_MAX} onPress={() => change(zoomStep(zoom, 1))} style={({ pressed }) => [styles.step, zoom >= ZOOM_MAX && styles.disabled, pressed && styles.pressed]}>
              <Text style={styles.stepText} maxFontSizeMultiplier={TEXT_FONT_SCALE}>A+</Text>
            </Pressable>
          </View>
        ) : (
          row("textSize", "Text Size", () => setSizing(true), zoomPercent(zoom))
        )}
        {view?.label === "Screen" ? null : <LongLinesRow />}
        {row("info", "This Pane", onThisPane && run(onThisPane))}
        {row("settings", "Settings", onSettings && run(onSettings))}
      </View>
      <View style={[styles.rows, styles.closes]}>
        {onClosePane ? <MenuRow icon="closePane" label="Close Pane" destructive onPress={() => {
              onDismiss();
              onceGone(onClosePane);
            }} /> : null}
        <MenuRow icon="close" label="Close Tab" destructive onPress={onCloseTab && (() => {
            onDismiss();
            onceGone(onCloseTab);
          })} />
      </View>
    </TileMenu>
  );
}

/** A row of the menu; `destructive`: in red words. No `onPress`: it cannot be used now. */
function MenuRow({ icon, label, value, destructive, onPress }: { icon: IconName; label: string; value?: string; destructive?: boolean; onPress?: () => void }) {
  const colors = useColors();
  const styles = useStyles();
  return (
    <Pressable
      accessibilityRole="menuitem"
      accessibilityLabel={value ? `${label}, ${value}` : label}
      accessibilityState={{ disabled: !onPress }}
      disabled={!onPress}
      onPress={onPress}
      style={({ pressed }) => [styles.row, !onPress && styles.disabled, pressed && styles.pressed]}
    >
      <Icon name={icon} size={18} color={destructive ? colors.error : colors.textMuted} />
      <Text style={[styles.rowText, destructive && styles.red]} numberOfLines={2} maxFontSizeMultiplier={TEXT_FONT_SCALE}>
        {label}
      </Text>
      {value ? (
        <Text style={styles.value} maxFontSizeMultiplier={TEXT_FONT_SCALE}>
          {value}
        </Text>
      ) : null}
    </Pressable>
  );
}

// the rows under the tiles: 44 pt, 4 apart, on a control's fill
const useStyles = makeStyles((colors) => ({
  rows: { gap: 4 },
  // apart from the rest: 14 with the menu's own gap
  closes: { marginTop: 6 },
  red: { color: colors.error },
  row: { minHeight: TOUCH, paddingVertical: 6, flexDirection: "row", alignItems: "center", gap: 10, paddingHorizontal: 12, borderRadius: radius.control, backgroundColor: colors.surface },
  // − and + fill the row's height: 44 pt to the touch
  stepRow: { paddingRight: 0, paddingVertical: 0 },
  rowText: { ...font.labelSmall, flex: 1, color: colors.textBright },
  value: { ...font.mono, color: colors.textMuted },
  sizeValue: { flex: 1, textAlign: "center", color: colors.textBright },
  step: { minWidth: TOUCH, minHeight: TOUCH, alignItems: "center", justifyContent: "center" },
  stepText: { ...font.labelSmall, color: colors.accent },
  disabled: { opacity: 0.4 },
  pressed: { opacity: 0.7 },
}));
