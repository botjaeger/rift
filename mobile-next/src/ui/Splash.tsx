import { useIsFocused, useRouter } from "expo-router";
import * as SplashScreen from "expo-splash-screen";
import { useCallback, useEffect, useRef, useState, useSyncExternalStore, type ComponentRef } from "react";
import { AccessibilityInfo, Animated, Easing, StyleSheet, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { handoffAt, SPLASH, splashFrame, splashReady, splashSteps, splashWait, waitingFor, type SplashApp } from "@/splash";
import { fleet, useApp, useLock } from "@/runtime";
import { knownWindows } from "@/allTabs";
import { Button } from "./Button";
import { REFUSALS } from "./connStatus";
import { WaitCursor } from "./StatusMark";
import { TEXT_FONT_SCALE, font, monoMedium, radius, makeStyles } from "./theme";

/** A rectangle in window coordinates. */
interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

// --- the handoff's target: the mark in Home's title (TitleMark) -----------------------------------

/** Measures the title's mark now (null: not on screen). */
type Measure = () => Promise<Rect | null>;
let target: Measure | null = null;
let shown = true;
const listeners = new Set<() => void>();
const subscribe = (l: () => void) => {
  listeners.add(l);
  return () => listeners.delete(l);
};
const setShown = (v: boolean) => {
  if (shown === v) return;
  shown = v;
  listeners.forEach((l) => l());
};
/** Whether the splash is over the app (the title's mark hides meanwhile: the splash's glides into its place). */
export function useSplashShown(): boolean {
  return useSyncExternalStore(subscribe, () => shown, () => shown);
}

/** The scale of the mark in Home's title (the Stitch handoff render: about half the splash's). */
export const TITLE_MARK_SCALE = 0.5;

/**
 * The mark `>▌` before Home's title (the Stitch "Top bar · Splash 3 handoff" render): where the
 * splash's mark glides at launch. Hidden while the splash shows; only Home's focused title is a
 * target (a cold start that reopens a pane crossfades instead).
 */
export function TitleMark({ scale = TITLE_MARK_SCALE }: { scale?: number }) {
  const ref = useRef<ComponentRef<typeof View>>(null);
  const focused = useIsFocused();
  const splash = useSplashShown();
  useEffect(() => {
    if (!focused) return;
    const measure: Measure = () =>
      new Promise((resolve) => {
        const v = ref.current;
        if (!v) return resolve(null);
        v.measureInWindow((x, y, width, height) => resolve(width > 0 ? { x, y, width, height } : null));
      });
    target = measure;
    return () => {
      if (target === measure) target = null;
    };
  }, [focused]);
  return (
    <View ref={ref} collapsable={false} style={splash ? styles0.hidden : null}>
      <Mark scale={scale} />
    </View>
  );
}
const styles0 = StyleSheet.create({ hidden: { opacity: 0 } });

// --- the splash -----------------------------------------------------------------------------------

/** What the splash waits for, from the app's state. */
function useWaitingFor() {
  const s = useApp();
  const { locked } = useLock();
  const app: SplashApp = {
    ready: s.ready,
    loadError: s.loadError,
    locked,
    lastView: s.lastView,
    hosts: s.hosts.map((h) => ({
      key: h.record.key,
      name: h.record.name,
      status: h.conn.status as SplashApp["hosts"][number]["status"],
      topology: h.topology,
      refused: h.conn.status === "failed" && h.conn.failure !== null && REFUSALS.has(h.conn.failure),
      known: knownWindows(h).windows.length > 0,
    })),
  };
  return waitingFor(app);
}

/**
 * The opening animation over the app's first screen (src/splash.ts has its timeline). The native
 * splash is the same ground with nothing on it, so it hands over without a jump: the mark `>▌`
 * waits at an empty prompt, "rift" is typed after it, then the mark glides into Home's title while
 * Home fades in (a reopened pane: a crossfade). Home shows the last tabs known at once; only for a
 * computer with none kept, while it still connects, the typed prompt stays with "Connecting to …"; past 5 s, "Couldn't reach …" with Try again (the
 * primary) and Continue offline under it (neutral, R3/R4): Home, the computer shown offline.
 */
export function Splash({ onDone }: { onDone: () => void }) {
  const styles = useStyles();
  const insets = useSafeAreaInsets();
  const router = useRouter();
  // ms since the launch, read in timers and handlers only; `now` is the last step rendered
  const [start] = useState(() => Date.now());
  const [now, setNow] = useState(0);
  const [reduce, setReduce] = useState<boolean | null>(null);
  const frame = splashFrame(now, reduce ?? false);
  const [since, setSince] = useState(0);
  const [readyAt, setReadyAt] = useState<number | null>(null);
  // Continue offline chosen: hand over to Home without the computer
  const [offline, setOffline] = useState(false);
  const [handing, setHanding] = useState(false);
  // the glide into Home's title (not a crossfade): the word folds away
  const [gliding, setGliding] = useState(false);
  const waiting = useWaitingFor();
  const [ground] = useState(() => new Animated.Value(1));
  const [all] = useState(() => new Animated.Value(1));
  const [move] = useState(() => new Animated.ValueXY({ x: 0, y: 0 }));
  const [scale] = useState(() => new Animated.Value(1));
  const [word] = useState(() => new Animated.Value(0));
  const [wordWidth, setWordWidth] = useState(0);
  const markRef = useRef<ComponentRef<typeof View>>(null);

  useEffect(() => {
    setShown(true);
    void SplashScreen.hideAsync();
    let live = true;
    void AccessibilityInfo.isReduceMotionEnabled()
      .catch(() => false)
      .then((r) => live && setReduce(r));
    return () => {
      live = false;
      setShown(false);
    };
  }, []);

  // ready: the computer connected (or nothing to wait for; pairings unread past the failure time)
  const ready = splashReady(waiting, now, since, offline);
  // the moment it became ready, kept (set while rendering, React's pattern for state from props)
  if (ready && readyAt === null) setReadyAt(now);

  // the steps: each letter and blink edge; while waiting, "Connecting to …" at 0.9 s and
  // "Couldn't reach …" 5 s after the launch or Try again
  useEffect(() => {
    if (reduce === null) return;
    const t = Date.now() - start;
    const steps = [...splashSteps(reduce), ...(ready ? [] : [SPLASH.slowAt, since + SPLASH.failAfter])].filter((at) => at > t);
    // a tick now too: a slow start (Reduce Motion read late) shows the steps already passed
    const timers = [0, ...steps.map((at) => at - t + 2)].map((ms) => setTimeout(() => setNow(Date.now() - start), ms));
    return () => timers.forEach(clearTimeout);
  }, [reduce, ready, since, start]);

  const finish = useCallback(() => {
    setShown(false);
    onDone();
  }, [onDone]);

  // the handoff
  useEffect(() => {
    if (reduce === null || readyAt === null || handing) return;
    const at = handoffAt(readyAt, reduce)!;
    const timer = setTimeout(() => {
      setHanding(true);
      void (async () => {
        const to = reduce ? null : ((await target?.()) ?? null);
        const from = to ? await measure(markRef.current) : null;
        const ease = Easing.bezier(0.2, 0.9, 0.25, 1);
        const timing = (v: Animated.Value | Animated.ValueXY, toValue: number | { x: number; y: number }) =>
          Animated.timing(v, { toValue, duration: SPLASH.handoff, easing: ease, useNativeDriver: false });
        if (to && from) {
          // the row stays centred while the word folds away: its centre glides to the title mark's
          word.setValue(wordWidth);
          setGliding(true);
          const k = to.height / from.height;
          Animated.parallel([
            timing(word, 0),
            timing(move, { x: to.x + to.width / 2 - (from.x + from.width / 2), y: to.y + to.height / 2 - (from.y + from.height / 2) }),
            timing(scale, k),
            timing(ground, 0),
          ]).start(finish);
        } else {
          // Reduce Motion, or a reopened pane: a crossfade
          Animated.timing(all, { toValue: 0, duration: SPLASH.handoff, useNativeDriver: false }).start(finish);
        }
      })();
    }, Math.max(0, at - (Date.now() - start)));
    return () => clearTimeout(timer);
  }, [reduce, readyAt, handing, all, ground, move, scale, word, wordWidth, finish, start]);

  const stage = ready || handing ? "none" : splashWait(now, since);
  const name = waiting?.name ?? null;
  useEffect(() => {
    if (stage === "connecting" && name) AccessibilityInfo.announceForAccessibility(`Connecting to ${name}`);
    if (stage === "failed" && name) AccessibilityInfo.announceForAccessibility(`Couldn't reach ${name}`);
  }, [stage, name]);

  const retry = () => {
    if (waiting?.key) fleet.retry(waiting.key);
    const t = Date.now() - start;
    setNow(t);
    setSince(t);
  };
  // Home, never the pane a cold start reopened under the splash (it would only say offline too)
  const goOffline = () => {
    if (router.canDismiss()) router.dismissAll();
    setNow(Date.now() - start);
    setOffline(true);
  };

  return (
    <Animated.View
      // it takes the touches over the app while it covers it; none while it hands over
      pointerEvents={handing ? "none" : "auto"}
      style={[StyleSheet.absoluteFill, { opacity: all }]}
      accessibilityViewIsModal={!handing}
      testID="splash"
    >
      <Animated.View style={[StyleSheet.absoluteFill, styles.ground, { opacity: ground }]} />
      <View style={styles.centre}>
        <Animated.View
          ref={markRef}
          collapsable={false}
          style={[styles.prompt, { transform: [{ translateX: move.x }, { translateY: move.y }, { scale }] }]}
          accessible
          accessibilityLabel="Rift"
        >
          <Chevron scale={1} />
          <Animated.View
            style={gliding ? [styles.wordBox, { width: word, marginLeft: word.interpolate({ inputRange: [0, Math.max(1, wordWidth)], outputRange: [-MARK_GAP, 0], extrapolate: "clamp" }) }] : styles.wordBox}
          >
            <Text style={styles.word} onLayout={(e) => !handing && setWordWidth(e.nativeEvent.layout.width)} numberOfLines={1}>
              {SPLASH.word.slice(0, frame.typed)}
            </Text>
          </Animated.View>
          <View style={[styles.cursor, { opacity: frame.cursor ? 1 : 0 }]} />
        </Animated.View>
        {stage === "connecting" && name ? (
          // the Stitch "slow connection" render: the wait under the prompt, as the app's one wait (WaitCursor), then the words
          <View style={styles.connecting} accessibilityLiveRegion="polite">
            <WaitCursor size={14} maxScale={TEXT_FONT_SCALE} />
            <Text style={styles.connectingText} maxFontSizeMultiplier={TEXT_FONT_SCALE}>
              Connecting to {name}…
            </Text>
          </View>
        ) : null}
        {stage === "failed" && name ? (
          // the Stitch "reconnect failed" render: the card under the prompt, Try again (R4) and Continue offline at the foot
          <View style={styles.card} accessibilityLiveRegion="polite">
            <View style={styles.cardTitleRow}>
              <View style={styles.redDot} />
              <Text style={styles.cardTitle} accessibilityRole="header" maxFontSizeMultiplier={TEXT_FONT_SCALE}>
                Couldn’t reach {name}
              </Text>
            </View>
            <Text style={styles.cardText}>Check that {name} is awake and on the network, then try again.</Text>
          </View>
        ) : null}
      </View>
      {stage === "failed" && name ? (
        <View style={[styles.foot, { paddingBottom: Math.max(16, insets.bottom) }]}>
          <Button label="Try Again" variant="primary" maxFontSizeMultiplier={TEXT_FONT_SCALE} onPress={retry} />
          <Button label="Continue Offline" maxFontSizeMultiplier={TEXT_FONT_SCALE} accessibilityHint={`Opens your tabs without ${name}`} onPress={goOffline} />
        </View>
      ) : null}
    </Animated.View>
  );
}

/** A view's rectangle in the window, or null. */
function measure(v: { measureInWindow(cb: (x: number, y: number, width: number, height: number) => void): void } | null): Promise<Rect | null> {
  return new Promise((resolve) => {
    if (!v) return resolve(null);
    v.measureInWindow((x, y, width, height) => resolve(width > 0 ? { x, y, width, height } : null));
  });
}

/** Rift's mark `>▌` at rest (the lock screen, the privacy cover, Home's title): the chevron and the cursor, no word. */
export function Mark({ scale = 1 }: { scale?: number }) {
  const styles = useStyles();
  return (
    <View style={[styles.prompt, { gap: MARK_GAP * scale }]} accessibilityElementsHidden importantForAccessibility="no-hide-descendants">
      <Chevron scale={scale} />
      <View style={[styles.cursor, { width: 18 * scale, height: 36 * scale, borderRadius: 2 * scale }]} />
    </View>
  );
}

// The chevron is the mark's path M6 6 L22 20 L6 34 in a 30 × 40 box, stroke 6 with round caps:
// two arms of length √(16² + 14²) ≈ 21.3, each a pill turned ±41.2° about its midpoint.
const ARM = Math.hypot(16, 14);
const MARK_STROKE = 6;
const ANGLE = `${(Math.atan2(14, 16) * 180) / Math.PI}deg`;
/** The room between the chevron, the word and the cursor. */
const MARK_GAP = 12;

function Chevron({ scale }: { scale: number }) {
  const styles = useStyles();
  const arm = { width: (ARM + MARK_STROKE) * scale, height: MARK_STROKE * scale, borderRadius: (MARK_STROKE / 2) * scale, left: (14 - (ARM + MARK_STROKE) / 2) * scale };
  return (
    <View style={{ width: 30 * scale, height: 40 * scale }}>
      <View style={[styles.arm, arm, { top: (13 - MARK_STROKE / 2) * scale, transform: [{ rotate: ANGLE }] }]} />
      <View style={[styles.arm, arm, { top: (27 - MARK_STROKE / 2) * scale, transform: [{ rotate: `-${ANGLE}` }] }]} />
    </View>
  );
}

const useStyles = makeStyles((colors) => ({
  // the Splash board's ground: the page's bg (the mark is the real one, not the board's thin chevron)
  ground: { backgroundColor: colors.bg },
  centre: { flex: 1, alignItems: "center", justifyContent: "center", paddingHorizontal: 16 },
  prompt: { flexDirection: "row", alignItems: "center", gap: MARK_GAP },
  arm: { position: "absolute", backgroundColor: colors.accent },
  wordBox: { overflow: "hidden" },
  word: { fontFamily: monoMedium, fontSize: 34, lineHeight: 40, color: colors.textBright },
  cursor: { width: 18, height: 36, borderRadius: 2, backgroundColor: colors.bone },
  // the slow-connection line under the prompt, the wait 8 before the words
  connecting: { position: "absolute", top: "50%", marginTop: 32, flexDirection: "row", alignItems: "center", gap: 8 },
  connectingText: { ...font.bodySmall, color: colors.textMuted },
  // the failure card: a flat card, 20 pt in from the screen's edges, under the prompt
  card: {
    position: "absolute",
    top: "50%",
    marginTop: 36,
    left: 20,
    right: 20,
    backgroundColor: colors.sheet,
    borderRadius: radius.control,
    padding: 12,
    gap: 4,
  },
  cardTitleRow: { flexDirection: "row", alignItems: "center", gap: 8 },
  redDot: { width: 8, height: 8, borderRadius: 4, backgroundColor: colors.error },
  cardTitle: { ...font.name, flexShrink: 1, color: colors.textBright },
  cardText: { ...font.bodySmall, color: colors.textMuted },
  // the one primary action, full width, pinned at the foot, the neutral second under it
  foot: { position: "absolute", left: 20, right: 20, bottom: 0, gap: 8 },
}));
