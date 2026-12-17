import { useState } from "react";
import { Pressable, TextInput, View, type StyleProp, type TextInputProps, type ViewStyle } from "react-native";
import { Icon, type IconName } from "./Icon";
import { CONTROL_FONT_SCALE, font, radius, TOUCH, makeStyles, useColors } from "./theme";

/** The field's height, with its 1 pt line. */
export const FIELD_HEIGHT = TOUCH;

/**
 * The one text field: 44 pt, on the page's ground with a hairline round it, an optional leading
 * icon (18 pt, muted), words in Geist 16 (JetBrains Mono 13 for a link or a command: `mono`),
 * its line in the accent while it has focus, in the red while it holds an
 * `error`, and a ✕ that clears it while it holds text. Search tabs, Search folders and the pairing
 * link use it; the command line is its own control. Every other TextInput prop
 * passes through.
 */
export function Field({
  icon,
  value,
  onChangeText,
  label,
  style,
  onFocus,
  onBlur,
  error,
  mono: monoText,
  ...input
}: Omit<TextInputProps, "style" | "value" | "onChangeText" | "accessibilityLabel"> & {
  icon?: IconName;
  /** The value is wrong (Not a Rift pairing link): the red line, whatever the focus. */
  error?: boolean;
  /** The words are a link, a path or a command: JetBrains Mono. */
  mono?: boolean;
  value: string;
  onChangeText: (text: string) => void;
  /** What a screen reader calls the field ("Search tabs"). */
  label: string;
  style?: StyleProp<ViewStyle>;
}) {
  const colors = useColors();
  const styles = useStyles();
  const [focused, setFocused] = useState(false);
  return (
    <View style={[styles.field, focused && styles.focused, error && styles.error, style]}>
      {icon ? <Icon name={icon} size={18} color={colors.textMuted} /> : null}
      <TextInput
        selectionColor={colors.accent}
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
        style={[styles.input, monoText && styles.mono]}
      />
      {value !== "" ? (
        <Pressable
          accessibilityRole="button"
          accessibilityLabel="Clear"
          onPress={() => onChangeText("")}
          style={({ pressed }) => [styles.clear, pressed && styles.pressed]}
        >
          <Icon name="close" size={16} color={colors.textMuted} />
        </Pressable>
      ) : null}
    </View>
  );
}

const useStyles = makeStyles((colors) => ({
  field: {
    height: FIELD_HEIGHT,
    flexDirection: "row",
    alignItems: "center",
    gap: 8,
    paddingLeft: 12,
    borderRadius: radius.control,
    borderWidth: 1,
    borderColor: colors.hairline,
    backgroundColor: colors.bg,
  },
  focused: { borderColor: colors.accent },
  error: { borderColor: colors.error },
  // no line height: iOS sets a one-line field's text off its middle with one
  input: { flex: 1, minWidth: 0, height: FIELD_HEIGHT - 2, paddingVertical: 0, paddingRight: 12, fontFamily: font.body.fontFamily, fontSize: font.body.fontSize, color: colors.textBright },
  mono: { fontFamily: font.mono.fontFamily, fontSize: font.mono.fontSize },
  clear: { width: FIELD_HEIGHT - 2, height: FIELD_HEIGHT - 2, marginLeft: -12, alignItems: "center", justifyContent: "center" },
  pressed: { opacity: 0.6 },
}));
