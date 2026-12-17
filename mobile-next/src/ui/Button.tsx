import type { ReactNode } from "react";
import { Pressable, Text, type StyleProp, type ViewStyle } from "react-native";
import { WaitCursor } from "./StatusMark";
import { CONTROL_FONT_SCALE, font, radius, TOUCH, makeStyles } from "./theme";

/**
 * The app's buttons: `primary` (filled with the accent: the one action a screen asks for, once per
 * screen), `secondary` (a control's fill), `quiet` (no fill, a hairline round it: Cancel under an
 * action), `text` (the accent's words only), `destructive` (a control's fill with red words, only
 * for what ends something; `armed` lays the red's tint on it: Tap again to unpair),
 * `secondaryAccent` (a control's fill with the accent's words: Try again, a reset). Amber is never a button's colour: it means "waiting".
 */
export type ButtonVariant = "primary" | "secondary" | "secondaryAccent" | "quiet" | "text" | "destructive";

/**
 * regular: 44 pt (pages, sheets); small: 36 pt with a 44 pt hit area (Copy error, Run
 * again). In a row of buttons each takes `style={{ flex: 1 }}`; in a column none does: a column
 * keeps each button its own height (SheetButtons `column`).
 */
export type ButtonSize = "regular" | "small";

/** A regular button's height and a small one's. */
export const BUTTON_HEIGHT = { regular: 44, small: 36 } as const;

/** The hit slop that takes a small button's 36 pt to the 44 pt touch target. */
export const SMALL_SLOP = (TOUCH - BUTTON_HEIGHT.small) / 2;

interface Props {
  label: string;
  onPress: () => void;
  variant?: ButtonVariant;
  size?: ButtonSize;
  icon?: ReactNode;
  disabled?: boolean;
  /** What a screen reader says, when it says more than the label ("Stop, sends control C"). */
  accessibilityLabel?: string;
  accessibilityHint?: string;
  /** Lines the label may take; given, a longer label shrinks to fit. */
  numberOfLines?: number;
  /** It is doing what it says ("Opening"): the waiting cursor after the label, and no second press. */
  busy?: boolean;
  /** The most the label grows with the system's text size (a docked answer's: the output above keeps its room). */
  maxFontSizeMultiplier?: number;
  /** A destructive button asking for its second tap (Tap again to unpair): the red's tint and line. */
  armed?: boolean;
  style?: StyleProp<ViewStyle>;
}

export function Button({
  label,
  onPress,
  variant = "secondary",
  size = "regular",
  icon,
  disabled,
  accessibilityLabel,
  accessibilityHint,
  numberOfLines,
  busy,
  maxFontSizeMultiplier,
  armed,
  style,
}: Props) {
  const styles = useStyles();
  const small = size === "small";
  // a small button keeps its 36 pt: its words capped as every fixed-size control's (the ledger's fixed-size
  // text growth), else "Run again" stood 40 pt tall beside its 12 pt icon at AX5
  const textScale = maxFontSizeMultiplier ?? (small ? CONTROL_FONT_SCALE : undefined);
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityState={busy ? { disabled: !!disabled, busy } : { disabled: !!disabled }}
      accessibilityLabel={accessibilityLabel ?? label}
      accessibilityHint={accessibilityHint}
      disabled={disabled || busy}
      onPress={onPress}
      hitSlop={small ? { top: SMALL_SLOP, bottom: SMALL_SLOP } : undefined}
      style={({ pressed }) => [
        styles.base,
        small ? styles.small : styles.regular,
        styles[variant],
        armed && styles.armed,
        pressed && styles.pressed,
        disabled && styles.disabled,
        style,
      ]}
    >
      {icon}
      <Text
        style={[styles.label, small && styles.smallLabel, styles[`${variant}Label`]]}
        maxFontSizeMultiplier={textScale}
        numberOfLines={numberOfLines}
        adjustsFontSizeToFit={numberOfLines !== undefined}
        minimumFontScale={0.75}
      >
        {label}
      </Text>
      {busy ? <WaitCursor size={14} color={variant === "primary" ? styles.primaryLabel.color : undefined} /> : null}
    </Pressable>
  );
}

const useStyles = makeStyles((colors) => ({
  base: { flexDirection: "row", gap: 8, alignItems: "center", justifyContent: "center", borderRadius: radius.control, borderWidth: 1, borderColor: "transparent" },
  regular: { minHeight: BUTTON_HEIGHT.regular, paddingHorizontal: 20 },
  small: { minHeight: BUTTON_HEIGHT.small, paddingHorizontal: 12 },
  primary: { backgroundColor: colors.accent, borderColor: colors.accent },
  secondary: { backgroundColor: colors.surface },
  secondaryAccent: { backgroundColor: colors.surface },
  quiet: { borderColor: colors.hairline },
  text: {},
  destructive: { backgroundColor: colors.surface },
  armed: { backgroundColor: colors.tints.errorBadge },
  pressed: { opacity: 0.7 },
  disabled: { opacity: 0.4 },
  label: { ...font.labelSmall, color: colors.textBright, textAlign: "center", flexShrink: 1 },
  smallLabel: {},
  primaryLabel: { color: colors.onAccent },
  secondaryLabel: {},
  secondaryAccentLabel: { color: colors.accent },
  quietLabel: {},
  textLabel: { color: colors.accent },
  destructiveLabel: { color: colors.error },
}));
