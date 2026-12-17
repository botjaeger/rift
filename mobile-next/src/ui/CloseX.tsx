import { Pressable } from "react-native";
import { Icon } from "./Icon";
import { makeStyles, useColors } from "./theme";

/** The close button's size: 44 pt to the touch. */
export const CLOSE_X = 28;

/** Close on a row: a 16 pt ✕ with no ground of its own, at the right. `label` says what it closes ("Close api"). */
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
      <Icon name="close" size={16} color={colors.textMuted} />
    </Pressable>
  );
}

const useStyles = makeStyles(() => ({
  x: { width: CLOSE_X, height: CLOSE_X, alignItems: "center", justifyContent: "center" },
  pressed: { opacity: 0.7 },
  disabled: { opacity: 0.4 },
}));
