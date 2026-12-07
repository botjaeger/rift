import { Pressable, Text, View } from "react-native";
import type { ContextParts } from "@/promptChips";
import type { ColorName } from "./palette";
import { spokenLabel } from "./format";
import { Icon } from "./Icon";
import { CONTROL_FONT_SCALE, mono, ui, makeStyles, useColors } from "./theme";

/**
 * The pane's one line on top (the UxPane board): the computer with its status dot, the folder, the
 * branch and the changed lines. Read-only: nothing on it acts alone; a tap opens This pane. A long
 * folder gives way first (cut at its end, down to 90 pt); past that the words are clipped at their end, as the board,
 * the ⌄ kept in sight (at the accessibility sizes the changed lines ran under it).
 */
export function ContextLine({
  host,
  dot,
  parts,
  open,
  onPress,
}: {
  host: string;
  /** The computer's status colour (hostDot). */
  dot: ColorName;
  parts: ContextParts;
  /** What it opens is open: its ⌄ points up. */
  open: boolean;
  onPress: () => void;
}) {
  const colors = useColors();
  const styles = useStyles();
  const { folder, branch, added, removed } = parts;
  const changes = added !== null || removed !== null;
  const sep = (
    <Text style={styles.sep} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
      ·
    </Text>
  );
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={`This pane: ${spokenLabel(host, folder, branch, changes ? `${added ?? ""} ${removed ?? ""}`.trim() : null)}`}
      accessibilityState={{ expanded: open }}
      onPress={onPress}
      hitSlop={{ top: 5, bottom: 5 }}
      style={({ pressed }) => [styles.line, pressed && styles.pressed]}
    >
      <View style={[styles.dot, { backgroundColor: colors[dot] }]} />
      <View style={styles.words}>
        <Text style={styles.host} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
          {host}
        </Text>
        {folder !== null ? (
          <>
            {sep}
            <Text style={styles.folder} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
              {folder}
            </Text>
          </>
        ) : null}
        {branch !== null ? (
          <>
            {sep}
            <Text style={styles.branch} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
              {branch}
            </Text>
          </>
        ) : null}
        {changes ? (
          <>
            {sep}
            <Text style={styles.fixed} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
              {added !== null ? <Text style={styles.added} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>{added}</Text> : null}
              {added !== null && removed !== null ? " " : null}
              {removed !== null ? <Text style={styles.removed} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>{removed}</Text> : null}
            </Text>
          </>
        ) : null}
      </View>
      <View style={styles.chevron}>
        <Icon name={open ? "chevronUp" : "chevronDown"} size={13} color={colors.textMuted} />
      </View>
    </Pressable>
  );
}

// `.ctx`: 34 pt, 12 pt in, 6 between; JetBrains Mono 11.5 in txt3, the computer in Geist 500 12.5
const useStyles = makeStyles((colors) => ({
  line: { height: 34, flexDirection: "row", alignItems: "center", gap: 6, paddingHorizontal: 12, overflow: "hidden" },
  dot: { width: 7, height: 7, borderRadius: 4 },
  host: { flexShrink: 0, maxWidth: "50%", fontFamily: ui(500), color: colors.textSoft, fontSize: 12.5 },
  sep: { flexShrink: 0, fontFamily: mono, color: colors.hairline, fontSize: 11.5 },
  folder: { flexShrink: 1, minWidth: 90, fontFamily: mono, color: colors.accent, fontSize: 11.5 },
  branch: { flexShrink: 0, fontFamily: mono, color: colors.textMuted, fontSize: 11.5 },
  fixed: { flexShrink: 0, fontFamily: mono, fontSize: 11.5 },
  added: { color: colors.success },
  removed: { color: colors.error },
  // the words clip inside their own run; the ⌄ stays at the end
  words: { flex: 1, minWidth: 0, flexDirection: "row", alignItems: "center", gap: 6, overflow: "hidden" },
  chevron: { flexShrink: 0, paddingLeft: 2 },
  pressed: { opacity: 0.7 },
}));
