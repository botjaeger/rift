import { Pressable, Text, View } from "react-native";
import { spokenLabel } from "./format";
import { CONTROL_FONT_SCALE, font, radius, makeStyles } from "./theme";

/**
 * A computer that refused this phone (Pair again, Key mismatch, Update Rift: connStatus's
 * `refusal`): why, in red on the red tint.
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
  pill: { flexShrink: 0, height: 32, flexDirection: "row", alignItems: "center", paddingHorizontal: 10, borderRadius: radius.small, backgroundColor: colors.tints.errorBadge },
  pressed: { opacity: 0.7 },
  text: { ...font.labelSmall, color: colors.error },
}));
