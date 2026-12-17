import { useEffect, useMemo, useRef, useState } from "react";
import { AppState, Pressable, View, type StyleProp, type ViewStyle } from "react-native";
import { GestureDetector, usePanGesture } from "react-native-gesture-handler";
import { NubDrive, nubDirection, padTap } from "@/controlKeys";
import { Icon, type IconName } from "./Icon";
import { radius, makeStyles, useColors } from "./theme";

type Arrow = "up" | "down" | "left" | "right";
const ARROWS: readonly Arrow[] = ["up", "down", "left", "right"];
const CHEVRON: Record<Arrow, IconName> = { up: "chevronUp", down: "chevronDown", left: "chevronLeft", right: "chevronRight" };

/** The pad: three by three places of 48 pt, 4 pt in from its line; the arrows take the middle of each side. */
const PAD_KEY = 48;
const PAD_IN = 4;
export const PAD = 3 * PAD_KEY + 2 * PAD_IN + 2;

/** The open pads' closers: a touch on the pane's screen closes them (`closeArrowPads`). */
const openPads = new Set<() => void>();

/** Closes any arrow pad left open by a tap (the pane calls it when its screen is touched). */
export function closeArrowPads(): void {
  for (const close of [...openPads]) close();
}

/**
 * The arrow key, the key row's first (phone plan §4). Held and slid: arrows in
 * that direction, repeating, faster the further the finger goes (controlKeys.ts `NubDrive`), the
 * pad over the row showing which one goes; letting go anywhere, a cancelled touch, disabling
 * it, leaving the view or the app leaving the foreground stops them and the pad goes. A tap (no
 * slide) opens the pad to stay: its four arrows each send one, a tap on the key again (or on the
 * screen: `closeArrowPads`) closes it. A screen reader has an action per arrow.
 */
export function ArrowNub({
  disabled,
  onKey,
  style,
}: {
  disabled: boolean;
  onKey: (arrow: Arrow) => void;
  style?: StyleProp<ViewStyle>;
}) {
  const colors = useColors();
  const styles = useStyles();
  const [drive] = useState(() => new NubDrive());
  // the pad: up while the key is slid (`drag`), or opened by a tap to stay (`tap`)
  const [pad, setPad] = useState<"drag" | "tap" | null>(null);
  // the arrow the slide points at, lit on the pad
  const [hot, setHot] = useState<Arrow | null>(null);
  // the touch in progress: when it began, whether the pad was open then, how far it went
  const touch = useRef<{ at: number; wasOpen: boolean; far: number }>({ at: 0, wasOpen: false, far: 0 });
  // the pad as last drawn, for the gesture's handlers (made once per `disabled`)
  const shown = useRef(pad);
  // the latest handler: a repeat calls the render's after a held modifier was used up
  useEffect(() => {
    drive.send(onKey);
    shown.current = pad;
  });
  // disabled (the connection went): the pad closes as it renders, the repeat stops
  const [wasDisabled, setWasDisabled] = useState(disabled);
  if (disabled !== wasDisabled) {
    setWasDisabled(disabled);
    if (disabled) setPad(null);
  }
  useEffect(() => {
    if (disabled) drive.end();
  }, [disabled, drive]);
  useEffect(() => {
    if (pad === null) return;
    const close = () => setPad(null);
    openPads.add(close);
    return () => void openPads.delete(close);
  }, [pad]);
  useEffect(() => {
    const sub = AppState.addEventListener("change", (state) => {
      if (state !== "active") {
        drive.end();
        setPad(null);
      }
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
        onBegin: () => {
          touch.current = { at: Date.now(), wasOpen: shown.current !== null, far: 0 };
          setPad("drag");
          drive.start();
        },
        onUpdate: (e: { translationX: number; translationY: number }) => {
          touch.current.far = Math.max(touch.current.far, Math.hypot(e.translationX, e.translationY));
          setHot(nubDirection(e.translationX, e.translationY));
          drive.move(e.translationX, e.translationY);
        },
        onFinalize: () => {
          drive.end();
          setHot(null);
          const t = touch.current;
          setPad(padTap({ far: t.far, ms: Date.now() - t.at, wasOpen: t.wasOpen }) ? "tap" : null);
        },
      }),
      [disabled, drive],
    ),
  );
  const open = pad !== null;
  return (
    <View style={style}>
      {open ? (
        // over the row, its left edge on the key's: a tap on an arrow sends it
        <View style={styles.pad} accessibilityLabel="Arrow pad" importantForAccessibility={pad === "tap" ? "yes" : "no-hide-descendants"}>
          {ARROWS.map((a) => (
            <Pressable
              key={a}
              accessibilityRole="button"
              accessibilityLabel={`${a[0]!.toUpperCase()}${a.slice(1)} arrow`}
              disabled={pad !== "tap"}
              onPress={() => onKey(a)}
              style={({ pressed }) => [styles.padKey, styles[a], (pressed || hot === a) && styles.padKeyHot]}
            >
              {({ pressed }) => <Icon name={CHEVRON[a]} size={20} color={pressed || hot === a ? colors.onAccent : colors.textBright} />}
            </Pressable>
          ))}
        </View>
      ) : null}
      <GestureDetector gesture={pan}>
        <View
          accessible
          accessibilityRole="button"
          accessibilityLabel="Arrows"
          accessibilityHint="Hold and slide in any direction, or tap for the arrow pad"
          accessibilityState={{ disabled, expanded: open }}
          accessibilityActions={disabled ? [] : ARROWS.map((a) => ({ name: a, label: `${a[0]!.toUpperCase()}${a.slice(1)} arrow` }))}
          onAccessibilityAction={(e) => {
            const a = e.nativeEvent.actionName as Arrow;
            if (!disabled && ARROWS.includes(a)) onKey(a);
          }}
          style={[styles.nub, open && styles.nubOn, disabled && styles.disabled]}
        >
          <Icon name="arrows" size={18} color={open ? colors.onAccent : colors.accent} />
        </View>
      </GestureDetector>
    </View>
  );
}

const useStyles = makeStyles((colors) => ({
  nub: { flex: 1, borderRadius: radius.control, backgroundColor: colors.surface, alignItems: "center", justifyContent: "center" },
  nubOn: { backgroundColor: colors.accent },
  disabled: { opacity: 0.4 },
  // 8 pt over the row, its left edge on the key's
  pad: {
    position: "absolute",
    left: 0,
    bottom: "100%",
    marginBottom: 8,
    width: PAD,
    height: PAD,
    borderRadius: radius.control,
    borderWidth: 1,
    borderColor: colors.hairline,
    backgroundColor: colors.sheet,
    zIndex: 4,
    elevation: 8,
  },
  padKey: { position: "absolute", width: PAD_KEY, height: PAD_KEY, borderRadius: radius.small, alignItems: "center", justifyContent: "center" },
  padKeyHot: { backgroundColor: colors.accent },
  up: { left: PAD_IN + PAD_KEY, top: PAD_IN },
  down: { left: PAD_IN + PAD_KEY, bottom: PAD_IN },
  left: { left: PAD_IN, top: PAD_IN + PAD_KEY },
  right: { right: PAD_IN, top: PAD_IN + PAD_KEY },
}));
