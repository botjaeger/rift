import { useEffect, useState } from "react";
import { Animated, Easing, useWindowDimensions, type StyleProp, type ViewStyle } from "react-native";
import type { TabKind } from "@/now";
import { Icon, type IconName } from "./Icon";
import type { ColorName } from "./palette";
import { useColors } from "./theme";
import { useReduceMotion } from "./useReduceMotion";

/** A state's colour: waiting for you warning, at work success, failed error, at rest muted. */
export const KIND_COLOR: Record<TabKind, ColorName> = {
  needs: "warning",
  working: "success",
  failed: "error",
  idle: "textMuted",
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
  const still = useReduceMotion();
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

/** A state's drawn mark: each a different shape, so colour is never the only sign. */
export const KIND_ICON: Record<TabKind, IconName> = { needs: "waiting", working: "running", failed: "failed", idle: "idle" };

/** One round of the ring at work. */
export const TURN_MS = 1000;

/** The open ring of something at work, turning; still under Reduce Motion. */
export function WorkingRing({ size, color }: { size: number; color: string }) {
  const [turn] = useState(() => new Animated.Value(0));
  const still = useReduceMotion();
  useEffect(() => {
    turn.setValue(0);
    if (still) return;
    const loop = Animated.loop(
      Animated.timing(turn, { toValue: 1, duration: TURN_MS, easing: Easing.linear, useNativeDriver: true, isInteraction: false }),
    );
    loop.start();
    return () => loop.stop();
  }, [still, turn]);
  const rotate = turn.interpolate({ inputRange: [0, 1], outputRange: ["0deg", "360deg"] });
  return (
    <Animated.View style={{ width: size, height: size, transform: [{ rotate }] }}>
      <Icon name={KIND_ICON.working} size={size} color={color} />
    </Animated.View>
  );
}

/**
 * A tab's or pane's status: a speech mark while it waits for you, an open ring turning at work, a
 * circled "!" failed (never Close's ✕), a circle at rest, each in its state's colour. `still`: a legend, where nothing is
 * at work. Decorative: the row says the state.
 */
export function StatusMark({ kind, size = 16, still = false }: { kind: TabKind; size?: number; still?: boolean }) {
  const colors = useColors();
  if (kind === "working" && !still) return <WorkingRing size={size} color={colors[KIND_COLOR.working]} />;
  return <Icon name={KIND_ICON[kind]} size={size} color={colors[KIND_COLOR[kind]]} />;
}
