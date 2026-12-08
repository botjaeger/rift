import type { ReactNode } from "react";
import { Pressable, Text, type StyleProp, type ViewStyle } from "react-native";
import { WaitCursor } from "./StatusMark";
import { CONTROL_FONT_SCALE, mono, radius, TOUCH, ui, makeStyles } from "./theme";
import { toggleA11y } from "./toggle";

/**
 * The redesign boards' buttons (`.btn`): `primary` (filled with the accent, the page's ink on it:
 * the one action a screen asks for, once per screen), `secondary` (a quiet card button), `text`
 * (the accent's words only: Scan the code instead), `destructive` (a card button with red words,
 * only for what ends something: Close…, Unpair; `armed` lays the red's tint and line on it: Tap
 * again to unpair), `secondaryAccent` (the quiet card button with the accent's words: a reset
 * beside its stepper, TextSizeMenu's Reset on the ThisPaneScreen board) and `pairing` (the
 * primary's look, kept for its callers). Amber is never a button's colour: it means "needs you".
 */
export type ButtonVariant = "primary" | "secondary" | "secondaryAccent" | "text" | "destructive" | "pairing";

/**
 * regular: 46 pt (pages, sheets, cards); small: 34 pt with a 44 pt hit area (Copy error, Run
 * again). In a row of buttons each takes `style={{ flex: 1 }}`; in a column none does: a column
 * keeps each button its own height (SheetButtons `column`).
 */
export type ButtonSize = "regular" | "small";

/** A regular button's height and a small one's (the board's `.btn` 46 and `.btn.sm` 34). */
export const BUTTON_HEIGHT = { regular: 46, small: 34 } as const;

/** The hit slop that takes a small button's 34 pt to the 44 pt touch target. */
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
  /** A toggle (Notify when done): its state is spoken, and on draws the accent tint. */
  pressed?: boolean;
  /** Lines the label may take; given, a longer label shrinks to fit (an answer's choices). */
  numberOfLines?: number;
  /** It is doing what it says ("Opening"): the waiting cursor after the label, and no second press. */
  busy?: boolean;
  /**
   * An answer to a program's question (the board's `.ab`): the key the program numbers it with,
   * set small over the label in a 50 pt button.
   */
  answerKey?: string;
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
  pressed: toggle,
  numberOfLines,
  busy,
  answerKey,
  maxFontSizeMultiplier,
  armed,
  style,
}: Props) {
  const styles = useStyles();
  const small = size === "small";
  // a small button is a pill (34 pt): its words capped as every pill's (the ledger's fixed-size
  // text growth), else "Run again" stood 40 pt tall beside its 12 pt icon at AX5
  const textScale = maxFontSizeMultiplier ?? (small ? CONTROL_FONT_SCALE : undefined);
  return (
    <Pressable
      {...(toggle === undefined
        ? { accessibilityRole: "button" as const, accessibilityState: busy ? { disabled: !!disabled, busy } : { disabled: !!disabled } }
        : toggleA11y(toggle, !!disabled))}
      accessibilityLabel={accessibilityLabel ?? label}
      accessibilityHint={accessibilityHint}
      disabled={disabled || busy}
      onPress={onPress}
      hitSlop={small ? { top: SMALL_SLOP, bottom: SMALL_SLOP } : undefined}
      style={({ pressed }) => [
        styles.base,
        small ? styles.small : styles.regular,
        answerKey !== undefined && styles.answer,
        styles[variant],
        armed && styles.armed,
        toggle && styles.on,
        pressed && styles.pressed,
        disabled && styles.disabled,
        style,
      ]}
    >
      {icon}
      {answerKey !== undefined ? (
        <Text style={[styles.answerKey, variant === "primary" && styles.answerKeyPrimary]} maxFontSizeMultiplier={textScale} importantForAccessibility="no" accessibilityElementsHidden>
          {answerKey}
        </Text>
      ) : null}
      <Text
        style={[styles.label, small && styles.smallLabel, answerKey !== undefined && styles.answerLabel, styles[`${variant}Label`]]}
        maxFontSizeMultiplier={textScale}
        numberOfLines={numberOfLines}
        adjustsFontSizeToFit={numberOfLines !== undefined}
        minimumFontScale={0.75}
      >
        {label}
      </Text>
      {busy ? <WaitCursor size={small ? 13.5 : 15} color={variant === "primary" || variant === "pairing" ? styles.primaryLabel.color : undefined} /> : null}
    </Pressable>
  );
}

const useStyles = makeStyles((colors) => ({
  // the board's `.btn`: 46 pt, radius 10, 16 pt in, Geist 500 15, 8 pt to an icon; `.btn.sm`
  // 34 pt, radius 8, 12 pt in, 13.5
  base: { flexDirection: "row", gap: 8, alignItems: "center", justifyContent: "center", borderRadius: radius.button, borderWidth: 1, borderColor: "transparent" },
  regular: { minHeight: BUTTON_HEIGHT.regular, paddingHorizontal: 16 },
  small: { minHeight: BUTTON_HEIGHT.small, paddingHorizontal: 12, borderRadius: radius.small },
  // `.btn.pri`: the accent, the ink on it
  primary: { backgroundColor: colors.accent, borderColor: colors.accent },
  secondary: { backgroundColor: colors.surface, borderColor: colors.rim },
  secondaryAccent: { backgroundColor: colors.surface, borderColor: colors.rim },
  text: {},
  // `.btn.danger`: the card button with red words
  destructive: { backgroundColor: colors.surface, borderColor: colors.rim },
  armed: { backgroundColor: colors.tints.errorBadge, borderColor: `${colors.error}66` },
  pairing: { backgroundColor: colors.accent, borderColor: colors.accent },
  on: { backgroundColor: colors.tints.accentBadge, borderColor: `${colors.accent}33` },
  // `.btn.press`: brightness .82
  pressed: { filter: [{ brightness: 0.82 }] },
  disabled: { opacity: 0.38 },
  label: { fontFamily: ui(500), color: colors.text, fontSize: 15, textAlign: "center", flexShrink: 1 },
  smallLabel: { fontFamily: ui(500), fontSize: 13.5 },
  primaryLabel: { color: colors.onAccent },
  secondaryLabel: {},
  secondaryAccentLabel: { color: colors.accent },
  textLabel: { color: colors.accent },
  destructiveLabel: { color: colors.error },
  pairingLabel: { color: colors.onAccent },
  // `.ab`: 50 pt, radius 10, the key in JetBrains Mono 10.5 over a 14 pt label, 1 pt apart
  answer: { minHeight: 50, borderRadius: 10, flexDirection: "column", gap: 1, paddingHorizontal: 10 },
  answerKey: { fontFamily: mono, color: colors.textMuted, fontSize: 10.5, lineHeight: 13 },
  answerKeyPrimary: { color: colors.onAccent, opacity: 0.6 },
  answerLabel: { fontFamily: ui(500), fontSize: 14, lineHeight: 18 },
}));
