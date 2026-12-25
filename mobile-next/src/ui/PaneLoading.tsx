import { useEffect } from "react";
import { AccessibilityInfo, Pressable, Text, View } from "react-native";
import { Button } from "./Button";
import { spokenLabel } from "./format";
import { Icon } from "./Icon";
import type { EndedWords, PaneBanner, PaneStep } from "./paneLoad";
import { WaitCursor } from "./StatusMark";
import { DOCKED_FONT_SCALE, font, fromPalette, radius, space, makeStyles, useColors, useStacked } from "./theme";

const bannerFg = fromPalette((colors) => ({ busy: colors.warning, quiet: colors.textMuted, bad: colors.error }));

/**
 * The one line under the blocks or the screen while the pane is not live (the PaneReconnecting …
 * PaneAuth boards): a card 12 pt in, its mark (↻ in amber while trying, else the warning mark in
 * the tone's colour), the title with " · try 2 of 5" dim after it, what is known under it, and Try again (a small button) beside the words. A tap on the words
 * opens Connection (the steps and paths). It is not a live region (its try counts as it goes);
 * what it says is announced once when it changes.
 */
export function ReconnectBanner({ banner, onPress, onTry }: { banner: PaneBanner; onPress: () => void; onTry: () => void }) {
  const colors = useColors();
  const styles = useStyles();
  const fg = bannerFg(colors)[banner.tone];
  const stacked = useStacked();
  const said = `${banner.title}${banner.suffix ? `, ${banner.suffix}` : ""}. ${banner.detail}`;
  useEffect(() => {
    AccessibilityInfo.announceForAccessibility(banner.title);
  }, [banner.title]);
  return (
    // Try again beside the words, not inside them: a button in a button is one element to a screen reader
    <View key={stacked ? "stacked" : "row"} style={[styles.banner, stacked && styles.bannerStacked]}>
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={said}
        accessibilityHint="Opens Connection"
        onPress={onPress}
        style={({ pressed }) => [styles.words, stacked && styles.flat, pressed && styles.pressed]}
      >
        <Icon name={banner.tone === "busy" ? "rerun" : "warning"} size={16} color={fg} />
        <View style={styles.text}>
          <Text style={styles.title} maxFontSizeMultiplier={DOCKED_FONT_SCALE}>
            {banner.title}
            {banner.suffix ? <Text style={styles.suffix}>{` · ${banner.suffix}`}</Text> : null}
          </Text>
          {banner.detail ? (
            <Text style={styles.detail} maxFontSizeMultiplier={DOCKED_FONT_SCALE}>
              {banner.detail}
            </Text>
          ) : null}
        </View>
      </Pressable>
      {banner.action ? <Button label={banner.action} size="small" onPress={onTry} style={stacked ? styles.tryStacked : null} /> : null}
    </View>
  );
}

/**
 * The card in the command line's place while the pane's program has ended on the computer (the
 * Reconnect boards): the warning mark, what happened, and the one action under the words, as wide
 * as the card. `busy`: the computer has not answered the press yet.
 */
export function EndedCard({ words, busy, onPress }: { words: EndedWords; busy: boolean; onPress: () => void }) {
  const colors = useColors();
  const styles = useStyles();
  useEffect(() => {
    AccessibilityInfo.announceForAccessibility(words.title);
  }, [words.title]);
  return (
    <View style={[styles.banner, styles.ended]}>
      <View accessible accessibilityRole="text" accessibilityLabel={spokenLabel(words.title, words.detail)} style={styles.endedWords}>
        <View style={styles.endedMark}>
          <Icon name="warning" size={16} color={bannerFg(colors)[words.tone]} />
        </View>
        <View style={styles.text}>
          <Text style={styles.title} maxFontSizeMultiplier={DOCKED_FONT_SCALE}>
            {words.title}
          </Text>
          {words.detail ? (
            <Text style={styles.detail} maxFontSizeMultiplier={DOCKED_FONT_SCALE}>
              {words.detail}
            </Text>
          ) : null}
        </View>
      </View>
      {words.action ? (
        <Button
          label={busy ? words.action.busy : words.action.label}
          variant="primary"
          onPress={onPress}
          busy={busy}
          maxFontSizeMultiplier={DOCKED_FONT_SCALE}
          style={busy ? styles.pressed : null}
        />
      ) : null}
    </View>
  );
}

// a step's mark colour (✓, the ring, ✕ and the waiting cursor; decorative: the label says it) and its
// label's: bright, a step still to do muted; the note under it always muted (the Connection* boards)
const stepColors = fromPalette((colors): Record<PaneStep["tone"], { fg: string; label: string }> => ({
  done: { fg: colors.success, label: colors.textBright },
  now: { fg: colors.accent, label: colors.textBright },
  todo: { fg: colors.textDim, label: colors.textMuted },
  bad: { fg: colors.error, label: colors.textBright },
}));

/**
 * The pane's steps in Connection (they left the pane, the UxReconnect board): reach the computer,
 * open the pane, get its screen; the current one with the shared waiting cursor; a hint under them.
 */
export function PaneSteps({ steps, hint }: { steps: PaneStep[]; hint: string | null }) {
  const colors = useColors();
  const styles = useStyles();
  return (
    <View accessibilityLiveRegion="polite">
      {steps.map((st, i) => {
        const c = stepColors(colors)[st.tone];
        return (
          <View key={st.label} style={[styles.step, i > 0 && styles.stepRule]} accessible accessibilityLabel={`${st.label}${st.note ? `. ${st.note}` : ""}`}>
            <View style={styles.markBox}>
              {st.tone === "now" ? (
                <WaitCursor size={14} color={c.fg} />
              ) : st.tone === "todo" ? (
                <Icon name="idle" size={16} color={c.fg} />
              ) : (
                <Icon name={st.tone === "done" ? "check" : "close"} size={16} color={c.fg} />
              )}
            </View>
            <View style={styles.stepText}>
              <Text style={[styles.stepLabel, { color: c.label }]}>{st.label}</Text>
              {st.note ? <Text style={styles.stepNote}>{st.note}</Text> : null}
            </View>
          </View>
        );
      })}
      {hint ? <Text style={styles.hint}>{hint}</Text> : null}
    </View>
  );
}

const useStyles = makeStyles((colors) => ({
  pressed: { opacity: 0.7 },
  banner: {
    flexDirection: "row",
    alignItems: "center",
    gap: 8,
    marginHorizontal: 12,
    marginTop: 8,
    padding: 12,
    borderRadius: radius.control,
    backgroundColor: colors.surface,
  },
  bannerStacked: { flexDirection: "column", alignItems: "stretch" },
  ended: { flexDirection: "column", alignItems: "stretch", gap: 12 },
  endedWords: { flexDirection: "row", alignItems: "flex-start", gap: 8 },
  // the mark on the title's line, whatever is under it
  endedMark: { height: 20, justifyContent: "center" },
  words: { flex: 1, minWidth: 0, flexDirection: "row", alignItems: "center", gap: 8 },
  // a row's `flex: 1` part in the stacked column: its own height
  flat: { flex: 0 },
  text: { flex: 1, minWidth: 0 },
  title: { ...font.labelSmall, color: colors.textBright },
  suffix: { ...font.bodySmall, color: colors.textMuted },
  detail: { ...font.bodySmall, color: colors.textMuted },
  tryStacked: { alignSelf: "flex-start", marginLeft: 24 },
  // a step: a list row, its mark on the label's line, a note under the label when it waits on something
  step: { flexDirection: "row", alignItems: "flex-start", gap: space.md, minHeight: 52, paddingVertical: 14, paddingHorizontal: space.lg },
  stepRule: { borderTopWidth: 1, borderTopColor: colors.hairline },
  markBox: { width: 16, height: 22, alignItems: "center", justifyContent: "center" },
  stepText: { flex: 1, minWidth: 0 },
  stepLabel: { ...font.label },
  stepNote: { ...font.bodySmall, color: colors.textMuted },
  hint: { ...font.bodySmall, color: colors.textMuted, paddingHorizontal: space.lg },
}));
