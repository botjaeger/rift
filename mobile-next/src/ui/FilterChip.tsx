import { Pressable, Text, View } from "react-native";
import { Icon, type IconName } from "./Icon";
import { CONTROL_FONT_SCALE, mono, radius, ui, makeStyles, useColors } from "./theme";
import { toggleA11y } from "./toggle";

/**
 * The one filter (the boards' `filters`): a 32 pt pill, the chosen one filled with the bright
 * text's tone, the others a chip (`.chip`: the raised ground with a line), a count in JetBrains Mono
 * after the word. A count that is only a count, not a filter, is a summary
 * line's text instead. A toggle for screen readers ("Working 2", selected).
 */
export function FilterChip({
  label,
  count,
  selected,
  onPress,
  dot,
  icon,
  disabled,
  spokenLabel,
  middle,
  mono: monoLabel,
}: {
  label: string;
  count?: number;
  selected: boolean;
  onPress: () => void;
  /** A status dot before the word (the needs-you colour). */
  dot?: string;
  /** A 13 pt icon before the word (the New sheet's folder chip). */
  icon?: IconName;
  disabled?: boolean;
  /** What a screen reader says, when the word alone is not enough (a folder's full path). */
  spokenLabel?: string;
  /** A word longer than the row (a folder's path) is cut in the middle: its end, the folder's name, stays. */
  middle?: boolean;
  /** The word in JetBrains Mono 12 (the New board's folder chips: a path, typed as in a shell). */
  mono?: boolean;
}) {
  const styles = useStyles();
  const colors = useColors();
  const spoken = count === undefined ? label : `${label} ${count}`;
  return (
    <Pressable
      {...toggleA11y(selected, !!disabled)}
      accessibilityLabel={spokenLabel ?? spoken}
      // 32 pt, 44 to the touch
      hitSlop={{ top: 6, bottom: 6 }}
      disabled={disabled}
      onPress={onPress}
      style={({ pressed }) => [styles.chip, selected ? styles.on : styles.off, pressed && styles.pressed, disabled && styles.disabled]}
    >
      {dot ? <View style={[styles.dot, { backgroundColor: dot }]} /> : null}
      {icon ? <Icon name={icon} size={13} color={selected ? colors.onBone : colors.textSoft} /> : null}
      {/* the 32 pt pill: its words grow as far as a control's, or they were cut in half */}
      <Text style={[styles.text, selected && styles.textOn, monoLabel && styles.textMono]} maxFontSizeMultiplier={CONTROL_FONT_SCALE} numberOfLines={middle ? 1 : undefined} ellipsizeMode={middle ? "middle" : undefined}>
        {label}
        {count === undefined ? null : (
          <Text style={styles.count} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            {` ${count}`}
          </Text>
        )}
      </Text>
    </Pressable>
  );
}

const useStyles = makeStyles((colors) => ({
  // 32 pt, 12 pt in, radius 16; `.chip`: the raised ground and the line; the chosen one bright
  // never wider than its row: a long word is cut (`middle`), never run past the sheet's edge
  chip: { height: 32, maxWidth: "100%", flexDirection: "row", alignItems: "center", gap: 6, paddingHorizontal: 12, borderRadius: radius.chip, borderWidth: 1 },
  on: { backgroundColor: colors.bone, borderColor: colors.bone },
  off: { backgroundColor: colors.raised, borderColor: colors.rim },
  pressed: { opacity: 0.75 },
  disabled: { opacity: 0.4 },
  dot: { width: 7, height: 7, borderRadius: 4 },
  text: { flexShrink: 1, fontFamily: ui(400), color: colors.textSoft, fontSize: 13 },
  textOn: { fontFamily: ui(500), color: colors.onBone },
  textMono: { fontFamily: mono, fontSize: 12 },
  // the count: JetBrains Mono 11.5 at .7
  count: { fontFamily: mono, fontSize: 11.5, opacity: 0.7 },
}));
