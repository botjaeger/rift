import { Pressable } from "react-native";
import { Icon } from "./Icon";
import { makeStyles, useColors } from "./theme";

/** The close button's size (R6: 28 pt round, a 12 pt ×; 44 pt to the touch). */
export const CLOSE_X = 28;

/**
 * Close on a row or a card (consistency rule R6: Home's tab cards, the Tabs sheet's tab and pane
 * rows): the same 28 pt round neutral button with a 12 pt ×, at the right. `label` says what it
 * closes ("Close api").
 */
export function CloseX({ label, hint, onPress, disabled }: { label: string; hint?: string; onPress: () => void; disabled?: boolean }) {
  const colors = useColors();
  const styles = useStyles();
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={label}
      accessibilityHint={hint}
      accessibilityState={{ disabled: !!disabled }}
      disabled={disabled}
      hitSlop={(44 - CLOSE_X) / 2}
      onPress={onPress}
      style={({ pressed }) => [styles.x, pressed && styles.pressed, disabled && styles.disabled]}
    >
      <Icon name="close" size={12} color={colors.textSoft} />
    </Pressable>
  );
}

const useStyles = makeStyles((colors) => ({
  x: { width: CLOSE_X, height: CLOSE_X, borderRadius: CLOSE_X / 2, backgroundColor: colors.raised, alignItems: "center", justifyContent: "center" },
  pressed: { opacity: 0.7 },
  disabled: { opacity: 0.4 },
}));
