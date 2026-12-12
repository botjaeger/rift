import { useEffect, useMemo, useRef, useState } from "react";
import { AppState, Pressable, View, type StyleProp, type ViewStyle } from "react-native";
import { GestureDetector, usePanGesture } from "react-native-gesture-handler";
import { NubDrive, nubDirection, padTap } from "@/controlKeys";
import { Icon, type IconName } from "./Icon";
import { makeStyles, useColors } from "./theme";

type Arrow = "up" | "down" | "left" | "right";
const ARROWS: readonly Arrow[] = ["up", "down", "left", "right"];
const CHEVRON: Record<Arrow, IconName> = { up: "chevronUp", down: "chevronDown", left: "chevronLeft", right: "chevronRight" };

/** The round pad (the Stitch arrow pad, the prototype's `.pad`): 156 pt, its four 48 pt arrows 4 pt in. */
export const PAD = 156;
const PAD_KEY = 48;
const KNOB = 40;

/** The open pads' closers: a touch on the pane's screen closes them (`closeArrowPads`). */
const openPads = new Set<() => void>();

/** Closes any arrow pad left open by a tap (the pane calls it when its screen is touched). */
export function closeArrowPads(): void {
  for (const close of [...openPads]) close();
}

/**
 * The arrow key, the key row's first (phone plan §4, the Stitch arrow pad). Held and slid: arrows in
 * that direction, repeating, faster the further the finger goes (controlKeys.ts `NubDrive`), the
 * round pad over the row showing which one goes; letting go anywhere, a cancelled touch, disabling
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
        // over the row, its left edge on the key's (the Stitch arrow pad): a tap on an arrow sends it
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
              {({ pressed }) => <Icon name={CHEVRON[a]} size={18} weight="medium" color={pressed || hot === a ? colors.onAccent : colors.text} />}
            </Pressable>
          ))}
          <View style={[styles.knob, pad === "drag" ? styles.knobOn : null]} pointerEvents="none">
            <View style={[styles.knobDot, { backgroundColor: pad === "drag" ? colors.onAccent : colors.textMuted }]} />
          </View>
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
          <Icon name="arrows" size={16} weight="medium" color={open ? colors.onAccent : colors.accent} />
        </View>
      </GestureDetector>
    </View>
  );
}

// `.k.nub`: the row's 36 pt key with 10 pt corners, the four-way arrows (16 pt) in the accent, filled
// with it while the pad is up; the pad a round menu 8 pt over the row, its arrows 48 pt round 4 pt in,
// the lit one in the accent, the knob in the middle
const useStyles = makeStyles((colors) => ({
  nub: { flex: 1, borderRadius: 10, backgroundColor: colors.surface, alignItems: "center", justifyContent: "center" },
  nubOn: { backgroundColor: colors.accent },
  disabled: { opacity: 0.4 },
  pad: {
    position: "absolute",
    left: 0,
    bottom: "100%",
    marginBottom: 8,
    width: PAD,
    height: PAD,
    borderRadius: PAD / 2,
    backgroundColor: colors.menu,
    zIndex: 4,
    shadowColor: "#000",
    shadowOpacity: 0.4,
    shadowRadius: 15,
    shadowOffset: { width: 0, height: 10 },
    elevation: 8,
  },
  padKey: { position: "absolute", width: PAD_KEY, height: PAD_KEY, borderRadius: PAD_KEY / 2, alignItems: "center", justifyContent: "center", backgroundColor: colors.raised },
  padKeyHot: { backgroundColor: colors.accent },
  up: { left: (PAD - PAD_KEY) / 2, top: 4 },
  down: { left: (PAD - PAD_KEY) / 2, bottom: 4 },
  left: { left: 4, top: (PAD - PAD_KEY) / 2 },
  right: { right: 4, top: (PAD - PAD_KEY) / 2 },
  knob: { position: "absolute", left: (PAD - KNOB) / 2, top: (PAD - KNOB) / 2, width: KNOB, height: KNOB, borderRadius: KNOB / 2, backgroundColor: colors.raised, alignItems: "center", justifyContent: "center" },
  knobOn: { backgroundColor: colors.accent },
  knobDot: { width: 10, height: 10, borderRadius: 5 },
}));
