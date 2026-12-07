import { useEffect, useState } from "react";
import { AccessibilityInfo, Animated, useWindowDimensions, View, type StyleProp, type ViewStyle } from "react-native";
import type { TabKind } from "@/now";
import type { ColorName } from "./palette";
import { useColors } from "./theme";

/** A state's colour, as the desktop's tab marks: needs you warning, failed error, working accent, idle success. */
export const KIND_COLOR: Record<TabKind, ColorName> = {
  needs: "warning",
  working: "accent",
  failed: "error",
  idle: "success",
};

/** How long the waiting cursor stays at each of its two tones. */
export const BLINK_MS = 530;

/**
 * Waiting (the IdKitFeedback board: "waiting is a blinking cursor, never a spinner"): the
 * cursor block, `.6em` wide and `1.15em` tall for text of `size`, in the bone tone, blinking
 * between full and the board's `.cur.blink` .55. Still (lit) under Reduce Motion. It grows with
 * the system's text size, as the words beside it (`maxScale`: as far as theirs, where they stop).
 * Decorative: the words say what is awaited.
 */
export function WaitCursor({ size = 15, color, maxScale, style }: { size?: number; color?: string; maxScale?: number; style?: StyleProp<ViewStyle> }) {
  const colors = useColors();
  const { fontScale } = useWindowDimensions();
  const em = size * (maxScale === undefined ? fontScale : Math.min(fontScale, maxScale));
  const [fade] = useState(() => new Animated.Value(1));
  const [still, setStill] = useState(false);
  useEffect(() => {
    let live = true;
    void AccessibilityInfo.isReduceMotionEnabled()
      .then((r) => live && setStill(r))
      .catch(() => undefined);
    const sub = AccessibilityInfo.addEventListener("reduceMotionChanged", (r) => live && setStill(r));
    return () => {
      live = false;
      sub.remove();
    };
  }, []);
  useEffect(() => {
    if (still) {
      fade.setValue(1);
      return;
    }
    const step = (toValue: number) => Animated.timing(fade, { toValue, duration: 0, delay: BLINK_MS, useNativeDriver: true });
    const loop = Animated.loop(Animated.sequence([step(0.55), step(1)]));
    loop.start();
    return () => loop.stop();
  }, [still, fade]);
  return (
    <Animated.View
      accessibilityElementsHidden
      importantForAccessibility="no-hide-descendants"
      style={[{ width: Math.round(em * 0.6), height: Math.round(em * 1.15), backgroundColor: color ?? colors.bone, opacity: fade }, style]}
    />
  );
}

/**
 * A tab's or pane's status on a list row: a plain 7 pt dot in its state's colour, working too
 * (the UxTabs board draws no ring, newer than the identity's `.st`; not a spinner). Decorative:
 * rows say the state in words.
 */
export function StatusMark({ kind, size = 7 }: { kind: TabKind; size?: number }) {
  const colors = useColors();
  return (
    <View
      accessibilityElementsHidden
      importantForAccessibility="no-hide-descendants"
      style={{ width: size, height: size, borderRadius: size / 2, backgroundColor: colors[KIND_COLOR[kind]] }}
    />
  );
}
