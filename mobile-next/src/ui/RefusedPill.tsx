import { Pressable, Text, View } from "react-native";
import { spokenLabel } from "./format";
import { CONTROL_FONT_SCALE, makeStyles, ui } from "./theme";

/**
 * A computer that refused this phone (Pair again, Key mismatch, Update Rift: connStatus's
 * `refusal`), as the pane's top bar draws it: its name in red on the red tint, a 32 pt round pill.
 * `onPress` opens Connection (why, and its fix); without it the pill only shows, inside a row
 * whose own tap opens Connection (a computer's page).
 */
export function RefusedPill({ word, name, onPress }: { word: string; name: string; onPress?: () => void }) {
  const styles = useStyles();
  const text = (
    <Text style={styles.text} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
      {word}
    </Text>
  );
  if (!onPress) {
    return (
      <View style={styles.pill} importantForAccessibility="no-hide-descendants" accessibilityElementsHidden>
        {text}
      </View>
    );
  }
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={spokenLabel(name, word)}
      accessibilityHint="Shows why it refused this phone and how to connect again."
      onPress={onPress}
      hitSlop={6}
      style={({ pressed }) => [styles.pill, pressed && styles.pressed]}
    >
      {text}
    </Pressable>
  );
}

const useStyles = makeStyles((colors) => ({
  // the top bar's refused pill: 32 pt, 10 in, fully round (R13), red on its tint
  pill: { flexShrink: 0, height: 32, flexDirection: "row", alignItems: "center", paddingHorizontal: 10, borderRadius: 16, backgroundColor: colors.tints.errorBadge },
  pressed: { opacity: 0.7 },
  text: { fontFamily: ui(600), color: colors.error, fontSize: 12 },
}));
