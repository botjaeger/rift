import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Animated, Easing, Pressable, StyleSheet, Text, View, type AccessibilityActionEvent } from "react-native";
import { GestureDetector, usePanGesture } from "react-native-gesture-handler";
import { swipeEnd, swipeOffset, SWIPE_WIDTH } from "@/swipe";
import { Icon } from "./Icon";
import { CONTROL_FONT_SCALE, font, makeStyles, useColors } from "./theme";
import { useReduceMotion } from "./useReduceMotion";

/** What the row's pressable takes, so that a screen reader can close it without the swipe. */
export interface SwipeHandle {
  accessibilityActions: { name: string; label: string }[];
  onAccessibilityAction: (e: AccessibilityActionEvent) => void;
}

interface Props {
  /** What Close closes ("project1"). */
  name: string;
  /** Close shows: one row of a list at a time, so the list holds it. */
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onClose: () => void;
  /** false: the row does not slide (this device may only view). */
  enabled?: boolean;
  children: (handle: SwipeHandle) => ReactNode;
}

/** The row's drag, made once. Its state lives in one object (ReorderRow.tsx says why). */
function makeSwipe(first: Props) {
  const box = { props: first, base: 0, dragging: false };
  const dx = new Animated.Value(first.open ? -SWIPE_WIDTH : 0);
  const settle = (open: boolean, ms: number) =>
    Animated.timing(dx, { toValue: open ? -SWIPE_WIDTH : 0, duration: ms, easing: Easing.out(Easing.quad), useNativeDriver: true }).start();
  function onActivate() {
    box.dragging = true;
    box.base = box.props.open ? -SWIPE_WIDTH : 0;
  }
  function onUpdate(e: { translationX: number }) {
    if (box.dragging) dx.setValue(swipeOffset(box.base, e.translationX));
  }
  function onDeactivate(e: { translationX: number }) {
    if (!box.dragging) return;
    box.dragging = false;
    const open = swipeEnd(box.base, e.translationX);
    settle(open, 120);
    if (open !== box.props.open) box.props.onOpenChange(open);
  }
  // a cancelled drag (the list scrolled, the page closed) puts the row back
  function onFinalize() {
    if (!box.dragging) return;
    box.dragging = false;
    settle(box.props.open, 0);
  }
  return {
    dx,
    settle,
    update: (p: Props) => (box.props = p),
    gesture: (enabled: boolean) => ({ runOnJS: true, enabled, activeOffsetX: [-8, 8] as [number, number], failOffsetY: [-10, 10] as [number, number], onActivate, onUpdate, onDeactivate, onFinalize }),
  };
}

/**
 * A list row that slides left over a Close button (96 pt). A tap on an open row only puts it back;
 * a screen reader gets Close as the row's own action.
 */
export function SwipeRow(props: Props) {
  const { name, open, onOpenChange, onClose, enabled = true, children } = props;
  const colors = useColors();
  const styles = useStyles();
  const still = useReduceMotion();
  const [row] = useState(() => makeSwipe(props));
  useEffect(() => {
    row.update(props);
  });
  // opened or closed from outside (another row opened, the list scrolled)
  const was = useRef(open);
  useEffect(() => {
    if (was.current === open) return;
    was.current = open;
    row.settle(open, still ? 0 : 120);
  }, [open, still, row]);
  const pan = usePanGesture(useMemo(() => row.gesture(enabled), [row, enabled]));
  const handle: SwipeHandle = {
    accessibilityActions: enabled ? [{ name: "close", label: `Close ${name}` }] : [],
    onAccessibilityAction: (e) => {
      if (e.nativeEvent.actionName === "close") onClose();
    },
  };
  return (
    <View style={styles.row}>
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={`Close ${name}`}
        accessibilityElementsHidden={!open}
        importantForAccessibility={open ? "yes" : "no-hide-descendants"}
        disabled={!open}
        onPress={onClose}
        style={({ pressed }) => [styles.close, pressed && styles.pressed]}
      >
        <Icon name="close" size={20} color={colors.error} />
        <Text style={styles.word} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
          Close
        </Text>
      </Pressable>
      <GestureDetector gesture={pan}>
        <Animated.View style={[styles.face, { transform: [{ translateX: row.dx }] }]}>
          {children(handle)}
          {open ? <Pressable style={StyleSheet.absoluteFill} accessibilityRole="button" accessibilityElementsHidden importantForAccessibility="no" onPress={() => onOpenChange(false)} /> : null}
        </Animated.View>
      </GestureDetector>
    </View>
  );
}

const useStyles = makeStyles((colors) => ({
  row: { overflow: "hidden", backgroundColor: colors.surface },
  // its own opaque ground: the button lies under it
  face: { backgroundColor: colors.bg },
  close: { position: "absolute", top: 0, right: 0, bottom: 0, width: SWIPE_WIDTH, alignItems: "center", justifyContent: "center", gap: 4 },
  word: { ...font.labelSmall, color: colors.error },
  pressed: { opacity: 0.7 },
}));
