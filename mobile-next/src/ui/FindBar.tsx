import { Pressable, Text, TextInput, View } from "react-native";
import { findCountLabel, findCountSpoken, type FindCount } from "@/find";
import { Icon } from "./Icon";
import { CONTROL_FONT_SCALE, font, radius, TOUCH, makeStyles, useColors } from "./theme";

/**
 * Find (phone plan §5): in the command line's place, its key row hidden.
 * The field with the count of matches at its end ("2/6", "0/0"), ↑ and ↓ to the previous and the
 * next match (Return takes the previous: from the newest, up the output), then Done, which closes
 * Find and clears its marks. The terminal finds and marks (crates/rift-mobile find.rs).
 */
export function FindBar({
  query,
  found,
  onChange,
  onStep,
  onDone,
}: {
  query: string;
  /** The terminal's count and current match (null before it answered). */
  found: FindCount | null;
  onChange: (query: string) => void;
  onStep: (dir: 1 | -1) => void;
  onDone: () => void;
}) {
  const colors = useColors();
  const styles = useStyles();
  const count = findCountLabel(query, found);
  const none = query === "" || (found?.count ?? 0) === 0;
  const step = (dir: 1 | -1, icon: "previous" | "next", label: string) => (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={label}
      accessibilityState={{ disabled: none }}
      disabled={none}
      onPress={() => onStep(dir)}
      style={({ pressed }) => [styles.step, none && styles.disabled, pressed && styles.pressed]}
    >
      <Icon name={icon} size={20} color={colors.textBright} />
    </Pressable>
  );
  return (
    <View style={styles.wrap}>
      <View style={styles.row}>
        <View style={styles.field}>
          <Icon name="search" size={18} color={colors.textMuted} />
          <TextInput
            selectionColor={colors.accent}
            value={query}
            onChangeText={onChange}
            autoFocus
            autoCapitalize="none"
            autoCorrect={false}
            spellCheck={false}
            keyboardAppearance={colors.dark ? "dark" : "light"}
            placeholder="Find in output"
            placeholderTextColor={colors.placeholder}
            returnKeyType="search"
            submitBehavior="submit"
            onSubmitEditing={() => !none && onStep(-1)}
            accessibilityLabel="Find in output"
            maxFontSizeMultiplier={CONTROL_FONT_SCALE}
            style={styles.input}
          />
          {count ? (
            <Text style={styles.count} accessibilityLabel={findCountSpoken(query, found)} accessibilityLiveRegion="polite" maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
              {count}
            </Text>
          ) : null}
        </View>
        {step(-1, "previous", "Previous match")}
        {step(1, "next", "Next match")}
        <Pressable accessibilityRole="button" accessibilityLabel="Done" accessibilityHint="Closes Find" onPress={onDone} hitSlop={6} style={({ pressed }) => [styles.done, pressed && styles.pressed]}>
          <Text style={styles.doneText} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            Done
          </Text>
        </Pressable>
      </View>
    </View>
  );
}

// In the command line's place and on its measures (Composer).
const useStyles = makeStyles((colors) => ({
  wrap: { paddingHorizontal: 12, paddingVertical: 8 },
  row: { flexDirection: "row", alignItems: "center" },
  field: {
    flex: 1,
    minWidth: 0,
    height: TOUCH,
    flexDirection: "row",
    alignItems: "center",
    gap: 8,
    paddingHorizontal: 12,
    marginRight: 4,
    borderRadius: radius.control,
    backgroundColor: colors.surface,
  },
  // no line height: iOS sets a one-line field's text off its middle with one
  input: { flex: 1, minWidth: 0, height: TOUCH, paddingVertical: 0, color: colors.textBright, fontFamily: font.body.fontFamily, fontSize: font.body.fontSize },
  count: { ...font.mono, color: colors.textMuted },
  step: { width: TOUCH, height: TOUCH, alignItems: "center", justifyContent: "center" },
  done: { height: TOUCH, paddingHorizontal: 12, justifyContent: "center" },
  doneText: { ...font.labelSmall, color: colors.accent },
  disabled: { opacity: 0.5 },
  pressed: { opacity: 0.7 },
}));
