import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { Animated, Easing, Modal, Pressable, StyleSheet, Text, useWindowDimensions, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { Button, type ButtonVariant } from "./Button";
import { useCloseOnLock } from "./useCloseOnLock";
import { useReduceMotion } from "./useReduceMotion";
import { TEXT_FONT_SCALE, font, radius, space, tint, makeStyles } from "./theme";

/**
 * A confirmation sheet drawn over a page (Remove computer): the title, what it means, then the
 * action (full width, 44 pt) with a full-width quiet Cancel under it. A tap on the dimmed page or the system's back gesture cancels
 * too, and so does the app locking; nothing cancels while it is `busy`.
 * `variant`: the action's look (a removal is red words on a control's fill, never a red fill).
 */
export function ConfirmSheet({
  visible,
  title,
  message,
  action,
  variant = "primary",
  busy,
  onConfirm,
  onCancel,
  inSheet,
  children,
}: {
  visible: boolean;
  title: string;
  message?: string;
  action: string;
  variant?: ButtonVariant;
  busy?: boolean;
  onConfirm: () => void;
  onCancel: () => void;
  /** Drawn inside a presented sheet, at its foot: iOS shows no second Modal over one. */
  inSheet?: boolean;
  children?: ReactNode;
}) {
  const styles = useStyles();
  const cancel = busy ? () => {} : onCancel;
  const locked = useCloseOnLock(visible, cancel);
  const insets = useSafeAreaInsets();
  const { height } = useWindowDimensions();
  // The dimmed page fades in place while the sheet alone slides up from the foot (a Modal's own
  // "slide" would carry the scrim up with it); the Modal stays mounted until the sheet is down.
  const [shown, setShown] = useState(visible);
  if (visible && !shown) setShown(true);
  const still = useReduceMotion();
  const [progress] = useState(() => new Animated.Value(0));
  useEffect(() => {
    Animated.timing(progress, {
      toValue: visible ? 1 : 0,
      duration: still ? 0 : 220,
      easing: visible ? Easing.out(Easing.cubic) : Easing.in(Easing.cubic),
      useNativeDriver: true,
    }).start(({ finished }) => {
      if (finished && !visible) setShown(false);
    });
  }, [visible, still, progress]);
  const translateY = progress.interpolate({ inputRange: [0, 1], outputRange: [height, 0] });
  const body = (
    <>
      <Animated.View style={[StyleSheet.absoluteFill, { opacity: progress }]}>
        <Pressable style={styles.scrim} accessibilityLabel="Cancel" accessibilityRole="button" onPress={cancel} />
      </Animated.View>
      <Animated.View
        style={[styles.sheet, { paddingBottom: Math.max(28, insets.bottom), transform: [{ translateY }] }]}
        accessibilityViewIsModal
      >
        <Text style={styles.title} accessibilityRole="header" maxFontSizeMultiplier={TEXT_FONT_SCALE}>
          {title}
        </Text>
        {message ? <Text style={styles.message}>{message}</Text> : null}
        {children}
        <View style={styles.buttons}>
          <Button label={action} variant={variant} busy={busy} maxFontSizeMultiplier={TEXT_FONT_SCALE} onPress={onConfirm} />
          <Button label="Cancel" variant="quiet" maxFontSizeMultiplier={TEXT_FONT_SCALE} disabled={busy} onPress={onCancel} />
        </View>
      </Animated.View>
    </>
  );
  if (inSheet) return shown && !locked ? <View style={styles.over}>{body}</View> : null;
  return (
    <Modal visible={shown && !locked} transparent animationType="none" onRequestClose={cancel} statusBarTranslucent supportedOrientations={["portrait", "landscape"]}>
      {body}
    </Modal>
  );
}

/**
 * A ConfirmSheet as a question: `ask` resolves true on the action, false on Cancel; `sheet` goes
 * last in the screen. `inSheet`: the screen is a presented sheet, and the question shows inside it.
 */
export function useConfirm(inSheet = false): { ask: (title: string, message: string, action: string) => Promise<boolean>; sheet: ReactNode } {
  // the words stay while the sheet slides down
  const [asked, setAsked] = useState({ visible: false, title: "", message: "", action: "" });
  const answer = useRef<((yes: boolean) => void) | null>(null);
  const done = useCallback((yes: boolean) => {
    answer.current?.(yes);
    answer.current = null;
    setAsked((a) => ({ ...a, visible: false }));
  }, []);
  // the screen left with the question open: not confirmed
  useEffect(() => () => answer.current?.(false), []);
  const ask = useCallback((title: string, message: string, action: string) => {
    answer.current?.(false);
    setAsked({ visible: true, title, message, action });
    return new Promise<boolean>((resolve) => {
      answer.current = resolve;
    });
  }, []);
  const sheet = <ConfirmSheet {...asked} inSheet={inSheet} variant="destructive" onConfirm={() => done(true)} onCancel={() => done(false)} />;
  return { ask, sheet };
}

const useStyles = makeStyles((colors) => ({
  // the page dimmed under the sheet
  scrim: { ...StyleSheet.absoluteFill, backgroundColor: tint(colors.camera, colors.dark ? 0x99 : 0x66) },
  // clipped: the question slides up from under the sheet's foot
  over: { ...StyleSheet.absoluteFill, zIndex: 10, overflow: "hidden" },
  sheet: {
    // no left and right: with them the 560 pt sheet of a phone on its side stood at the left edge
    position: "absolute",
    bottom: 0,
    maxWidth: 560,
    width: "100%",
    alignSelf: "center",
    backgroundColor: colors.sheet,
    borderTopLeftRadius: radius.control,
    borderTopRightRadius: radius.control,
    paddingTop: space.lg,
    paddingHorizontal: space.lg,
    gap: 8,
    shadowColor: "#000",
    shadowOpacity: 0.35,
    shadowRadius: 24,
    shadowOffset: { width: 0, height: -8 },
  },
  title: { ...font.name, color: colors.textBright },
  message: { ...font.bodySmall, color: colors.textMuted },
  buttons: { gap: 8, marginTop: 12 },
}));
