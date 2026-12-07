import { useEffect, useMemo, useState } from "react";
import { AppState, View, type StyleProp, type ViewStyle } from "react-native";
import { GestureDetector, usePanGesture } from "react-native-gesture-handler";
import { NubDrive } from "@/controlKeys";
import { Icon } from "./Icon";
import { makeStyles, useColors } from "./theme";

type Arrow = "up" | "down" | "left" | "right";
const ARROWS: readonly Arrow[] = ["up", "down", "left", "right"];

/**
 * The arrow nub (the UxKeys board): one round key for the four arrows. Hold it and slide: arrows
 * in that direction, repeating, faster the further the finger goes (controlKeys.ts `NubDrive`);
 * letting go anywhere, a cancelled touch, disabling it, leaving the view or the app leaving the
 * foreground stops them. A tap without a slide sends nothing. A screen reader has an action per arrow.
 */
export function ArrowNub({ disabled, onKey, style }: { disabled: boolean; onKey: (arrow: Arrow) => void; style?: StyleProp<ViewStyle> }) {
  const colors = useColors();
  const styles = useStyles();
  const [drive] = useState(() => new NubDrive());
  // the latest handler: a repeat calls the render's after a held modifier was used up
  useEffect(() => {
    drive.send(onKey);
  });
  useEffect(() => {
    if (disabled) drive.end();
  }, [disabled, drive]);
  useEffect(() => {
    const sub = AppState.addEventListener("change", (state) => {
      if (state !== "active") drive.end();
    });
    return () => {
      sub.remove();
      drive.end();
    };
  }, [drive]);
  // a native pan that takes the touch at once (no Back swipe from it) and keeps it outside the key
  const pan = usePanGesture(
    useMemo(
      () => ({
        runOnJS: true,
        enabled: !disabled,
        minDistance: 0,
        shouldCancelWhenOutside: false,
        onBegin: () => drive.start(),
        onUpdate: (e: { translationX: number; translationY: number }) => drive.move(e.translationX, e.translationY),
        onFinalize: () => drive.end(),
      }),
      [disabled, drive],
    ),
  );
  return (
    <GestureDetector gesture={pan}>
      <View
        accessible
        accessibilityRole="button"
        accessibilityLabel="Arrows"
        accessibilityHint="Hold and slide in any direction"
        accessibilityState={{ disabled }}
        accessibilityActions={disabled ? [] : ARROWS.map((a) => ({ name: a, label: `${a[0]!.toUpperCase()}${a.slice(1)} arrow` }))}
        onAccessibilityAction={(e) => {
          const a = e.nativeEvent.actionName as Arrow;
          if (!disabled && ARROWS.includes(a)) onKey(a);
        }}
        style={[styles.nub, disabled && styles.disabled, style]}
      >
        <Icon name="chevronUp" size={13} weight="medium" color={colors.accent} />
        <Icon name="chevronDown" size={13} weight="medium" color={colors.accent} />
      </View>
    </GestureDetector>
  );
}

// `.k.nub`: the 42 pt key with 21 pt corners, the blue chevrons stacked
const useStyles = makeStyles((colors) => ({
  nub: {
    height: 42,
    borderRadius: 21,
    borderWidth: 1,
    borderColor: colors.hairline,
    backgroundColor: colors.surface,
    alignItems: "center",
    justifyContent: "center",
  },
  disabled: { opacity: 0.4 },
}));
