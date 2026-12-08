import { useState, type ReactNode } from "react";
import { Pressable, TextInput, View, type StyleProp, type TextInputProps, type ViewStyle } from "react-native";
import { Icon, type IconName } from "./Icon";
import { CONTROL_FONT_SCALE, mono, radius, ui, makeStyles, useColors } from "./theme";

/** The field's height: the boards' `.field`, 46 pt with its 1 pt line. */
export const FIELD_HEIGHT = 46;

/**
 * The one text field (the boards' `.field`): 46 pt, radius 10, on a card's ground with its line,
 * an optional leading icon (17 pt, muted), words in Geist 14.5 (JetBrains Mono for a link or a
 * command: `mono`), its line in the accent while it has focus, in the red while it holds an
 * `error`, and a ✕ that clears it while it holds text. Search tabs, Search folders, Search output
 * and the pairing link use it; the command line is its own control. Every other TextInput prop
 * passes through.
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
  /** After the text, before the clear button (Search output's "2 of 9"). */
  trailing?: ReactNode;
  style?: StyleProp<ViewStyle>;
}) {
  const colors = useColors();
  const styles = useStyles();
  const [focused, setFocused] = useState(false);
  return (
    <View style={[styles.field, focused && styles.focused, error && styles.error, style]}>
      {icon ? <Icon name={icon} size={17} color={colors.textMuted} /> : null}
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
        style={[styles.input, monoText && styles.mono]}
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
          <Icon name="close" size={11} color={colors.textMuted} />
        </Pressable>
      ) : null}
    </View>
  );
}

const useStyles = makeStyles((colors) => ({
  // 12 pt in, 8 between, 8 after the clear mark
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
  // `.field.focus`, `.field.err`: the line alone changes
  focused: { borderColor: colors.accent },
  error: { borderColor: colors.error },
  input: { flex: 1, minWidth: 0, height: FIELD_HEIGHT - 2, paddingVertical: 0, fontFamily: ui(400), color: colors.textBright, fontSize: 14.5 },
  mono: { fontFamily: mono },
  // the muted ✕ in a 28 pt button at the field's end
  clear: { width: 28, height: 28, alignItems: "center", justifyContent: "center" },
  pressed: { opacity: 0.6 },
}));
