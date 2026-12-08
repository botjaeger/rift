import type { ReactNode } from "react";
import { Text, View, type StyleProp, type ViewStyle } from "react-native";
import { ui, makeStyles, useColors } from "./theme";

/** A note's tone (the boards' `note`): `dim` (the muted grey), `amber` (a caution), `red` (an error). */
export type NoteTone = "dim" | "amber" | "red";

/**
 * A note line (the boards' `note`): Geist 13.5 at 1.45 in its tone, no mark and never a coloured
 * edge bar. A red one is announced at once, an amber one politely; the theme's red and amber are
 * lifted where they would not read (palette.ts).
 */
export function Note({ tone = "dim", children, style }: { tone?: NoteTone; children: ReactNode; style?: StyleProp<ViewStyle> }) {
  const colors = useColors();
  const styles = useStyles();
  const color = tone === "red" ? colors.error : tone === "amber" ? colors.warning : colors.textMuted;
  return (
    <View
      style={style}
      accessible
      accessibilityRole={tone === "red" ? "alert" : undefined}
      accessibilityLiveRegion={tone === "red" ? "assertive" : tone === "amber" ? "polite" : undefined}
    >
      <Text style={[styles.text, { color }]}>{children}</Text>
    </View>
  );
}

/** An error or refusal message (Could not reach the computer.): a red note, announced at once. */
export function ErrorText({ children, style }: { children: ReactNode; style?: StyleProp<ViewStyle> }) {
  return (
    <Note tone="red" style={style}>
      {children}
    </Note>
  );
}

/** A caution (view only, pairing replaces a computer): an amber note, announced politely. */
export function WarningText({ children, style }: { children: ReactNode; style?: StyleProp<ViewStyle> }) {
  return (
    <Note tone="amber" style={style}>
      {children}
    </Note>
  );
}

const useStyles = makeStyles((colors) => ({
  // `note`: 13.5 at 1.45
  text: { fontFamily: ui(400), color: colors.textMuted, fontSize: 13.5, lineHeight: 20 },
}));
