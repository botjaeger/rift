import { useEffect } from "react";
import { BackHandler, Pressable, Text, View, type LayoutChangeEvent, type StyleProp, type ViewStyle } from "react-native";
import { CONTROL_FONT_SCALE, ui, makeStyles } from "./theme";

/**
 * The floating bar over a selection on the terminal (Stitch "Top bar · Selection"): one pill of
 * Copy (the solid accent: the bar's primary action), Insert, Find and All. The caller places it
 * over the selection (selection.ts `selectionBarSpot`). Insert puts the selection in the command
 * line and is left out where this device cannot type; Find opens the pane's search with it; All
 * selects the whole output. Android's Back ends the selection, not the pane.
 */
export function SelectionBar({
  onCopy,
  onInsert,
  onFind,
  onAll,
  onCancel,
  onLayout,
  style,
}: {
  onCopy: () => void;
  /** Omitted: this device cannot type here, and Insert is not shown. */
  onInsert?: () => void;
  onFind?: () => void;
  onAll: () => void;
  onCancel: () => void;
  onLayout?: (e: LayoutChangeEvent) => void;
  style?: StyleProp<ViewStyle>;
}) {
  const styles = useStyles();
  useEffect(() => {
    const sub = BackHandler.addEventListener("hardwareBackPress", () => {
      onCancel();
      return true;
    });
    return () => sub.remove();
  }, [onCancel]);
  const key = (label: string, hint: string, onPress: () => void, primary = false) => (
    <Pressable
      key={label}
      accessibilityRole="button"
      accessibilityLabel={label}
      accessibilityHint={hint}
      onPress={onPress}
      hitSlop={{ top: 6, bottom: 6 }}
      style={({ pressed }) => [styles.key, primary && styles.primary, pressed && styles.pressed]}
    >
      <Text style={[styles.keyText, primary && styles.primaryLabel]} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
        {label}
      </Text>
    </Pressable>
  );
  return (
    <View style={[styles.bar, style]} accessibilityRole="toolbar" accessibilityLabel="Selection actions" onLayout={onLayout}>
      {key("Copy", "Copies the selection", onCopy, true)}
      {onInsert ? key("Insert", "Puts the selection in the command line", onInsert) : null}
      {onFind ? key("Find", "Finds the selection in this pane", onFind) : null}
      {key("All", "Selects all of the output", onAll)}
    </View>
  );
}

// The Stitch bar: a full pill on the menu's opaque ground (the surface) with a soft shadow (an opaque ground: Fabric draws its shadow fast), 4 pt in
// and apart; each button 32 pt high, 10 in, a full pill on the raised ground, Geist 12/600; Copy
// on the solid accent.
const useStyles = makeStyles((colors) => ({
  bar: {
    position: "absolute",
    flexDirection: "row",
    alignItems: "center",
    gap: 4,
    padding: 4,
    borderRadius: 999,
    backgroundColor: colors.menu,
    shadowColor: "#000",
    shadowOpacity: 0.45,
    shadowRadius: 18,
    shadowOffset: { width: 0, height: 8 },
    elevation: 12,
  },
  key: { height: 32, paddingHorizontal: 10, borderRadius: 999, alignItems: "center", justifyContent: "center", backgroundColor: colors.raised },
  primary: { backgroundColor: colors.accent },
  keyText: { fontFamily: ui(600), color: colors.textBright, fontSize: 12, lineHeight: 16 },
  primaryLabel: { color: colors.onAccent },
  pressed: { opacity: 0.85 },
}));
