import { useEffect, useState } from "react";
import { AccessibilityInfo, Animated, Easing, Pressable, StyleSheet, Text, View } from "react-native";
import { Icon } from "./Icon";
import type { PaneBanner, PaneStep } from "./paneLoad";
import { glyph } from "./Screen";
import { WaitCursor } from "./StatusMark";
import { CONTROL_FONT_SCALE, fromPalette, radius, tint, ui, makeStyles, useColors, useStacked } from "./theme";

const bannerFg = fromPalette((colors) => ({ busy: colors.warning, quiet: colors.textMuted, bad: colors.error }));
const bannerBg = fromPalette((colors) => ({ busy: tint(colors.warning, 0x14), quiet: colors.surface, bad: tint(colors.error, 0x14) }));
const bannerRim = fromPalette((colors) => ({ busy: tint(colors.warning, 0x66), quiet: colors.hairline, bad: tint(colors.error, 0x66) }));

/**
 * The one line under the last screen (the UxReconnect board): ↻, "Reconnecting to MacBook Pro ·
 * try 2 of 5", what is known under it ("Your programs keep running there. This is the screen from
 * 9:38."), and Try now. A tap on the words opens Connection (the steps and paths). It is not a
 * live region (its try counts as it goes); what it says is announced once when it changes.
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
    <View style={[styles.banner, stacked && styles.bannerStacked, { backgroundColor: bannerBg(colors)[banner.tone], borderColor: bannerRim(colors)[banner.tone] }]}>
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={said}
        accessibilityHint="Opens Connection"
        onPress={onPress}
        style={({ pressed }) => [styles.words, stacked && styles.flat, pressed && styles.pressed]}
      >
        {banner.tone === "busy" ? <Icon name="rerun" size={glyph(14, 12)} color={fg} /> : <View style={[styles.dot, { backgroundColor: fg }]} />}
        <View style={styles.text}>
          <Text style={[styles.line, { color: fg }]}>
            <Text style={styles.title}>{banner.title}</Text>
            {banner.suffix ? ` · ${banner.suffix}` : ""}
          </Text>
          {banner.detail ? <Text style={[styles.line, { color: fg }]}>{banner.detail}</Text> : null}
        </View>
      </Pressable>
      {banner.action ? (
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={banner.action}
          hitSlop={{ top: 6, bottom: 6, left: 4, right: 4 }}
          onPress={onTry}
          style={({ pressed }) => [styles.try, stacked && styles.tryStacked, pressed && styles.pressed]}
        >
          <Text style={styles.tryText} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            {banner.action}
          </Text>
        </Pressable>
      ) : null}
    </View>
  );
}

// a step's mark colour (✓ ○ ✕ and the waiting cursor; decorative: the label says it) and its note's
const stepColors = fromPalette((colors): Record<PaneStep["tone"], { fg: string; note: string }> => ({
  done: { fg: colors.success, note: colors.textMuted },
  now: { fg: colors.accent, note: colors.accent },
  todo: { fg: colors.textDim, note: colors.textMuted },
  bad: { fg: colors.error, note: colors.error },
}));

/**
 * The pane's steps in Connection (they left the pane, the UxReconnect board): reach the computer,
 * open the pane, get its screen; the current one with the shared waiting cursor; a hint under them.
 */
export function PaneSteps({ steps, hint }: { steps: PaneStep[]; hint: string | null }) {
  const colors = useColors();
  const styles = useStyles();
  return (
    <View style={styles.steps} accessibilityLiveRegion="polite">
      {steps.map((st) => {
        const c = stepColors(colors)[st.tone];
        return (
          <View key={st.label} style={styles.step} accessible accessibilityLabel={`${st.label}${st.note ? `. ${st.note}` : ""}`}>
            <View style={styles.markBox}>
              {st.tone === "now" ? <WaitCursor size={14} color={c.fg} /> : <Text style={[styles.stepMark, { color: c.fg }]}>{st.mark}</Text>}
            </View>
            <View style={styles.stepText}>
              <Text style={styles.stepLabel}>{st.label}</Text>
              {st.note ? <Text style={[styles.stepNote, { color: c.note }]}>{st.note}</Text> : null}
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
  const [still, setStill] = useState(false);
  useEffect(() => {
    void AccessibilityInfo.isReduceMotionEnabled()
      .then(setStill)
      .catch(() => undefined);
  }, []);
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

const BLOCKS = [
  { a: "52%", b: "86%", c: "40%" },
  { a: "34%", b: "70%", c: "62%" },
  { a: "60%", b: "92%", c: "28%" },
  { a: "44%", b: "58%", c: "74%" },
] as const;

/** Blocks that are not there yet: four cards of pulsing bars, at the bottom as the real ones sit. */
export function BlockSkeleton() {
  const styles = useStyles();
  const opacity = usePulse();
  return (
    <View style={styles.blocks} pointerEvents="none" accessibilityElementsHidden importantForAccessibility="no-hide-descendants">
      {BLOCKS.map((k, i) => (
        <View key={i} style={styles.block}>
          <View style={styles.blockHead}>
            <Animated.View style={[styles.bar, { width: k.a, height: 12, opacity }]} />
            <Animated.View style={[styles.bar, { width: 40, height: 12, opacity }]} />
          </View>
          <Animated.View style={[styles.bar, { width: k.b, height: 10, opacity }]} />
          <Animated.View style={[styles.bar, { width: k.c, height: 10, opacity }]} />
        </View>
      ))}
    </View>
  );
}

// The UxReconnect board's banner: 6 pt in at the sides, a 12 pt corner, the tone's rim and tint;
// 13/18 words, the title semibold; Try now a 32 pt outlined pill on the surface (44 to the touch).
const useStyles = makeStyles((colors) => ({
  pressed: { opacity: 0.7 },
  banner: {
    flexDirection: "row",
    alignItems: "center",
    gap: 10,
    marginHorizontal: 6,
    marginTop: 6,
    paddingLeft: 12,
    paddingRight: 10,
    paddingVertical: 10,
    borderRadius: radius.card,
    borderWidth: 1,
  },
  bannerStacked: { flexDirection: "column", alignItems: "stretch" },
  words: { flex: 1, minWidth: 0, flexDirection: "row", alignItems: "center", gap: 10 },
  // a row's `flex: 1` part in the stacked column: its own height
  flat: { flex: 0 },
  dot: { width: 8, height: 8, borderRadius: 4 },
  text: { flex: 1, minWidth: 0, gap: 1 },
  line: { fontFamily: ui(400), fontSize: 13, lineHeight: 18 },
  title: { fontFamily: ui(600) },
  try: { height: 32, paddingHorizontal: 14, borderRadius: 9, borderWidth: 1, borderColor: colors.borderStrong, justifyContent: "center", backgroundColor: colors.surface },
  tryStacked: { alignSelf: "flex-start", marginLeft: 24 },
  tryText: { fontFamily: ui(600), color: colors.textBright, fontSize: 13 },
  steps: { gap: 12 },
  // a step: its 18 pt mark, 10 pt, the label (14/20); a note under the label when it waits on something
  step: { flexDirection: "row", alignItems: "flex-start", gap: 10 },
  markBox: { width: 18, height: 22, alignItems: "center", justifyContent: "center" },
  stepMark: { fontFamily: ui(400), fontSize: 16, lineHeight: 22, textAlign: "center" },
  stepText: { flex: 1, minWidth: 0, gap: 2 },
  stepLabel: { fontFamily: ui(400), color: colors.text, fontSize: 14, lineHeight: 20 },
  stepNote: { fontFamily: ui(400), fontSize: 12, lineHeight: 16 },
  hint: { fontFamily: ui(400), color: colors.textMuted, fontSize: 13, lineHeight: 18 },
  blocks: { ...StyleSheet.absoluteFill, justifyContent: "flex-end", gap: 10, paddingHorizontal: 12, paddingTop: 12, paddingBottom: 10 },
  block: { gap: 8, padding: 12, borderRadius: radius.card, borderWidth: 1, borderColor: colors.faint, backgroundColor: colors.skeleton },
  blockHead: { flexDirection: "row", justifyContent: "space-between" },
  bar: { borderRadius: 6, backgroundColor: colors.faint },
}));
