import { useEffect } from "react";
import { BackHandler, Pressable, Text, View, type StyleProp, type ViewStyle } from "react-native";
import { TEXT_FONT_SCALE, font, TOUCH, makeStyles } from "./theme";

/** What can be done with the terminal's selection (ui/StreamTerminal.tsx makes it, the pane shows the bar). */
export interface SelectionActions {
  onCopy: () => void;
  /** Omitted: this device cannot type here, and Insert is not shown. */
  onInsert?: () => void;
  onFind?: () => void;
  onAll: () => void;
  onCancel: () => void;
}

/**
 * Android: while text is selected on the terminal (iOS shows its own menu over it): Copy, Insert, Find and All at the screen's foot, over the
 * command line and its keys, so no output is covered. Once the finger lifts the foot is only as tall
 * as the bar (`selectionFoot`). Insert puts the selection in the command line; Find opens the pane's search with it; All
 * selects the whole output. Android's Back ends the selection, not the pane.
 */
export function SelectionBar({ onCopy, onInsert, onFind, onAll, onCancel, style }: SelectionActions & { style?: StyleProp<ViewStyle> }) {
  const styles = useStyles();
  useEffect(() => {
    const sub = BackHandler.addEventListener("hardwareBackPress", () => {
      onCancel();
      return true;
    });
    return () => sub.remove();
  }, [onCancel]);
  const key = (label: string, hint: string, onPress: () => void) => (
    <Pressable key={label} accessibilityRole="button" accessibilityLabel={label} accessibilityHint={hint} onPress={onPress} style={({ pressed }) => [styles.key, pressed && styles.pressed]}>
      <Text style={styles.keyText} numberOfLines={1} maxFontSizeMultiplier={TEXT_FONT_SCALE}>
        {label}
      </Text>
    </Pressable>
  );
  return (
    <View style={[styles.bar, style]} accessibilityRole="toolbar" accessibilityLabel="Selection actions">
      {key("Copy", "Copies the selection", onCopy)}
      {onInsert ? key("Insert", "Puts the selection in the command line", onInsert) : null}
      {onFind ? key("Find", "Finds the selection in this pane", onFind) : null}
      {key("All", "Selects all of the output", onAll)}
    </View>
  );
}

/** The bar's height: what the pane's foot keeps at least while it shows. */
export const SELECTION_BAR_H = TOUCH + 16;
/** The foot's height with only the bar in it: its last 8 pt are part of the home indicator's inset (0 with the keyboard up). */
export const selectionFoot = (inset: number) => SELECTION_BAR_H - 8 + Math.max(8, inset - 8);

const useStyles = makeStyles((colors) => ({
  bar: { flexDirection: "row", justifyContent: "space-between", paddingVertical: 8, paddingHorizontal: 12, backgroundColor: colors.bg },
  key: { minWidth: TOUCH, minHeight: TOUCH, paddingHorizontal: 12, alignItems: "center", justifyContent: "center" },
  keyText: { ...font.labelSmall, color: colors.accent },
  pressed: { opacity: 0.7 },
}));
