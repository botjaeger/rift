import { useState, type ReactNode } from "react";
import { Pressable, TextInput, View, type StyleProp, type TextInputProps, type ViewStyle } from "react-native";
import { Icon, type IconName } from "./Icon";
import { CONTROL_FONT_SCALE, radius, ui, makeStyles, useColors } from "./theme";

/** The field's height: the identity's `.fbox`, 46 pt with its 1 pt line. */
export const FIELD_HEIGHT = 46;

/**
 * The one text field (the identity's `.fbox`): 46 pt, radius 11, on the surface with a line, a
 * leading icon, words in Geist (the placeholder included), its line blue with a 3 pt ring of the
 * blue's dark tint while it has focus, and a
 * round clear mark while it holds text. Search tabs, Search folders, Search output and the
 * pairing link use it; the command line is its own control. Every other TextInput prop passes
 * through.
 */
export function Field({
  icon,
  value,
  onChangeText,
  label,
  trailing,
  style,
  onFocus,
  onBlur,
  ...input
}: Omit<TextInputProps, "style" | "value" | "onChangeText" | "accessibilityLabel"> & {
  icon: IconName;
  value: string;
  onChangeText: (text: string) => void;
  /** What a screen reader calls the field ("Search tabs"). */
  label: string;
  /** After the text, before the clear button (Search output's "2 of 9"). */
  trailing?: ReactNode;
  style?: StyleProp<ViewStyle>;
}) {
  const colors = useColors();
  const styles = useStyles();
  const [focused, setFocused] = useState(false);
  return (
    <View style={[styles.field, focused && styles.focused, style]}>
      <Icon name={icon} size={16} color={colors.textMuted} />
      <TextInput
        keyboardAppearance={colors.dark ? "dark" : "light"}
        placeholderTextColor={colors.placeholder}
        // the 44 pt box: its text grows as far as a control's, or the placeholder was cut in half
        maxFontSizeMultiplier={CONTROL_FONT_SCALE}
        // a search, a name, an address: no predictions over the results, nothing rewritten
        autoCorrect={false}
        spellCheck={false}
        autoComplete="off"
        {...input}
        onFocus={(e) => {
          setFocused(true);
          onFocus?.(e);
        }}
        onBlur={(e) => {
          setFocused(false);
          onBlur?.(e);
        }}
        value={value}
        onChangeText={onChangeText}
        accessibilityLabel={label}
        style={styles.input}
      />
      {trailing}
      {value !== "" ? (
        <Pressable
          accessibilityRole="button"
          accessibilityLabel="Clear"
          onPress={() => onChangeText("")}
          // the 28 pt mark, 44 to the touch
          hitSlop={8}
          style={({ pressed }) => [styles.clear, pressed && styles.pressed]}
        >
          <View style={styles.clearDot}>
            <Icon name="close" size={10} color={colors.surface} />
          </View>
        </Pressable>
      ) : null}
    </View>
  );
}

const useStyles = makeStyles((colors) => ({
  // 12 pt before the icon, 8 between, 8 after the clear mark
  field: {
    height: FIELD_HEIGHT,
    flexDirection: "row",
    alignItems: "center",
    gap: 8,
    paddingLeft: 12,
    paddingRight: 8,
    borderRadius: radius.field,
    borderWidth: 1,
    borderColor: colors.hairline,
    backgroundColor: colors.surface,
  },
  focused: { borderColor: colors.accent, boxShadow: [{ offsetX: 0, offsetY: 0, spreadDistance: 3, color: colors.tints.accentBadge }] },
  input: { flex: 1, minWidth: 0, height: FIELD_HEIGHT - 2, paddingVertical: 0, fontFamily: ui(400), color: colors.textBright, fontSize: 15 },
  // the 16 pt round mark in a 28 pt button at the field's end
  clear: { width: 28, height: 28, alignItems: "center", justifyContent: "center" },
  clearDot: { width: 16, height: 16, borderRadius: 8, backgroundColor: colors.textMuted, alignItems: "center", justifyContent: "center" },
  pressed: { opacity: 0.6 },
}));
