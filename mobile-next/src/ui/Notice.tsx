import type { ReactNode } from "react";
import { Text, View, type StyleProp, type ViewStyle } from "react-native";
import { Icon } from "./Icon";
import { ui, makeStyles, useColors } from "./theme";

/**
 * An error or refusal message, announced at once. The red token is too dark for text on the
 * app's grounds (palette.ts), so the text is `text` and the red is a ⚠ before it (never a
 * coloured edge bar).
 */
export function ErrorText({ children, style }: { children: ReactNode; style?: StyleProp<ViewStyle> }) {
  const colors = useColors();
  const styles = useStyles();
  return (
    <View style={[styles.row, style]} accessible accessibilityRole="alert" accessibilityLiveRegion="assertive">
      <View style={styles.mark}>
        <Icon name="warning" size={14} color={colors.error} />
      </View>
      <Text style={styles.text}>{children}</Text>
    </View>
  );
}

/** A caution (view only, pairing replaces a host): `warning` text, announced politely. */
export function WarningText({ children, style }: { children: ReactNode; style?: StyleProp<ViewStyle> }) {
  const colors = useColors();
  const styles = useStyles();
  return (
    <View style={[styles.row, style]} accessible accessibilityLiveRegion="polite">
      <View style={styles.mark}>
        <Icon name="warning" size={14} color={colors.warning} />
      </View>
      <Text style={[styles.text, { color: colors.warning }]}>{children}</Text>
    </View>
  );
}

const useStyles = makeStyles((colors) => ({
  row: { flexDirection: "row", gap: 8, alignItems: "flex-start" },
  // the ⚠ centred on the first line (20 pt)
  mark: { height: 20, justifyContent: "center" },
  text: { fontFamily: ui(400), flex: 1, color: colors.text, fontSize: 14, lineHeight: 20 },
}));
