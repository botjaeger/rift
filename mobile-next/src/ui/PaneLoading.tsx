import { useEffect, useState } from "react";
import { AccessibilityInfo, Animated, Easing, Pressable, StyleSheet, Text, View } from "react-native";
import { Button } from "./Button";
import { Icon } from "./Icon";
import type { PaneBanner, PaneStep } from "./paneLoad";
import { glyph } from "./Screen";
import { WaitCursor } from "./StatusMark";
import { useReduceMotion } from "./useReduceMotion";
import { DOCKED_FONT_SCALE, fromPalette, radius, ui, makeStyles, useColors, useStacked } from "./theme";

const bannerFg = fromPalette((colors) => ({ busy: colors.warning, quiet: colors.textMuted, bad: colors.error }));

/**
 * The one line under the blocks or the screen while the pane is not live (the PaneReconnecting …
 * PaneAuth boards): a card 12 pt in, its mark (↻ in amber while trying, else a dot in the tone's
 * colour), the title in the bright text semibold 14 with " · try 2 of 5" dim after it, what is
 * known in muted 12.5 under it, and Try now (a small button) beside the words. A tap on the words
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
    // Try now beside the words, not inside them: a button in a button is one element to a screen reader
    <View key={stacked ? "stacked" : "row"} style={[styles.banner, stacked && styles.bannerStacked]}>
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={said}
        accessibilityHint="Opens Connection"
        onPress={onPress}
        style={({ pressed }) => [styles.words, stacked && styles.flat, pressed && styles.pressed]}
      >
        {banner.tone === "busy" ? <Icon name="rerun" size={glyph(16, 13)} color={fg} /> : <View style={[styles.dot, { backgroundColor: fg }]} />}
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
                <View style={[styles.ring, { borderColor: c.fg }]} />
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

/** The board's pulse: .45 to .9 and back, still with Reduce Motion. */
function usePulse(): Animated.Value {
  const [v] = useState(() => new Animated.Value(0.6));
  // Reduce Motion read at once and followed while the pane loads
  const still = useReduceMotion();
  useEffect(() => {
    if (still) return;
    const loop = Animated.loop(
      Animated.sequence([
        Animated.timing(v, { toValue: 0.9, duration: 800, easing: Easing.inOut(Easing.ease), useNativeDriver: true }),
        Animated.timing(v, { toValue: 0.45, duration: 800, easing: Easing.inOut(Easing.ease), useNativeDriver: true }),
      ]),
    );
    loop.start();
    return () => loop.stop();
  }, [still, v]);
  return v;
}

// the PaneLoading board's four cards: height, the title bar's width, the card's fade
const BLOCKS = [
  { h: 84, w: "40%", o: 1 },
  { h: 120, w: "55%", o: 0.8 },
  { h: 70, w: "35%", o: 0.6 },
  { h: 110, w: "50%", o: 0.4 },
] as const;

/** Blocks that are not there yet (the PaneLoading board): four cards from the top, each fainter, their bars pulsing. */
export function BlockSkeleton() {
  const styles = useStyles();
  const opacity = usePulse();
  return (
    <View style={styles.blocks} pointerEvents="none" accessibilityElementsHidden importantForAccessibility="no-hide-descendants">
      {BLOCKS.map((k, i) => (
        <View key={i} style={[styles.block, { height: k.h, opacity: k.o }]}>
          <Animated.View style={[styles.bar, { width: k.w, opacity }]} />
          <Animated.View style={[styles.subBar, { opacity }]} />
        </View>
      ))}
    </View>
  );
}

// The banner (`banner` in the pane boards): 12 pt in at the sides, 8 over the chips, 10 pt corners
// on the surface with the line; Try now a small button (34 pt, 44 to the touch).
const useStyles = makeStyles((colors) => ({
  pressed: { opacity: 0.7 },
  banner: {
    flexDirection: "row",
    alignItems: "center",
    gap: 10,
    marginHorizontal: 12,
    marginBottom: 8,
    paddingHorizontal: 12,
    paddingVertical: 10,
    borderRadius: radius.field,
    borderWidth: 1,
    borderColor: colors.hairline,
    backgroundColor: colors.surface,
  },
  bannerStacked: { flexDirection: "column", alignItems: "stretch" },
  words: { flex: 1, minWidth: 0, flexDirection: "row", alignItems: "center", gap: 10 },
  // a row's `flex: 1` part in the stacked column: its own height
  flat: { flex: 0 },
  dot: { width: 8, height: 8, borderRadius: 4 },
  text: { flex: 1, minWidth: 0, gap: 2 },
  title: { fontFamily: ui(600), color: colors.textBright, fontSize: 14, lineHeight: 19 },
  suffix: { fontFamily: ui(400), color: colors.textMuted },
  detail: { fontFamily: ui(400), color: colors.textMuted, fontSize: 12.5, lineHeight: 17.5 },
  tryStacked: { alignSelf: "flex-start", marginLeft: 26 },
  // a step, a list row (the board's steps(): 48 pt, 12 pt from the top, 14 in, a line between):
  // its 16 pt mark, 12 pt, the label (15/20); a note under the label (13) when it waits on something
  step: { flexDirection: "row", alignItems: "flex-start", gap: 12, minHeight: 48, paddingTop: 12, paddingBottom: 8, paddingHorizontal: 14 },
  stepRule: { borderTopWidth: StyleSheet.hairlineWidth, borderTopColor: colors.hairline },
  markBox: { width: 16, height: 20, alignItems: "center", justifyContent: "center" },
  ring: { width: 14, height: 14, borderRadius: 7, borderWidth: 1.5 },
  stepText: { flex: 1, minWidth: 0, gap: 2 },
  stepLabel: { fontFamily: ui(400), fontSize: 15, lineHeight: 20 },
  stepNote: { fontFamily: ui(400), color: colors.textMuted, fontSize: 13, lineHeight: 17 },
  hint: { fontFamily: ui(400), color: colors.textMuted, fontSize: 13, lineHeight: 18 },
  // `card` 6 pt in and 6 pt apart, from the top; a 10 pt bar 12 pt in, an 8 pt one under it
  blocks: { ...StyleSheet.absoluteFill, paddingTop: 2 },
  block: { marginHorizontal: 6, marginTop: 6, borderRadius: radius.card, borderWidth: 1, borderColor: colors.hairline, backgroundColor: colors.surface },
  bar: { margin: 12, height: 10, borderRadius: 5, backgroundColor: colors.raised },
  subBar: { marginHorizontal: 12, width: "70%", height: 8, borderRadius: 4, backgroundColor: colors.faint },
}));
