import type { ReactNode } from "react";
import { Modal, Pressable, StyleSheet, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { Button, type ButtonVariant } from "./Button";
import { CONTROL_FONT_SCALE, tint, ui, makeStyles } from "./theme";

/**
 * A confirmation sheet drawn over a page (consistency rule R3: Remove computer): the grabber, the
 * title, what it means, then the action (full width, 48 pt) with a full-width neutral Cancel under
 * it, pinned at the foot; no Done. A tap on the dimmed page or the system's back gesture cancels.
 * `variant`: the action's look (R5: a removal is red words on the neutral fill, never a red fill).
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
  children?: ReactNode;
}) {
  const styles = useStyles();
  const insets = useSafeAreaInsets();
  return (
    <Modal visible={visible} transparent animationType="slide" onRequestClose={onCancel} statusBarTranslucent>
      <Pressable style={styles.scrim} accessibilityLabel="Cancel" accessibilityRole="button" onPress={onCancel} />
      <View style={[styles.sheet, { paddingBottom: Math.max(16, insets.bottom) }]} accessibilityViewIsModal>
        <View style={styles.grabber} importantForAccessibility="no" accessibilityElementsHidden />
        <Text style={styles.title} accessibilityRole="header" maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
          {title}
        </Text>
        {message ? <Text style={styles.message}>{message}</Text> : null}
        {children}
        <View style={styles.buttons}>
          <Button label={action} variant={variant} busy={busy} maxFontSizeMultiplier={CONTROL_FONT_SCALE} onPress={onConfirm} />
          <Button label="Cancel" maxFontSizeMultiplier={CONTROL_FONT_SCALE} disabled={busy} onPress={onCancel} />
        </View>
      </View>
    </Modal>
  );
}

const useStyles = makeStyles((colors) => ({
  // the page dimmed under the sheet (the camera's black, half)
  scrim: { ...StyleSheet.absoluteFill, backgroundColor: tint(colors.camera, 0x80) },
  // R13: a sheet's 28 pt top corners on the sheet's ground, 16 pt in; its soft shadow
  sheet: {
    position: "absolute",
    left: 0,
    right: 0,
    bottom: 0,
    backgroundColor: colors.sheet,
    borderTopLeftRadius: 28,
    borderTopRightRadius: 28,
    paddingHorizontal: 16,
    gap: 12,
    shadowColor: "#000",
    shadowOpacity: 0.35,
    shadowRadius: 24,
    shadowOffset: { width: 0, height: -8 },
  },
  grabber: { alignSelf: "center", width: 36, height: 5, borderRadius: 3, marginTop: 8, backgroundColor: colors.switchOff },
  // R2's sheet title: Geist 600 17
  title: { fontFamily: ui(600), color: colors.textBright, fontSize: 17, lineHeight: 22, marginTop: 6 },
  message: { fontFamily: ui(400), color: colors.textMuted, fontSize: 14, lineHeight: 20 },
  buttons: { gap: 8, marginTop: 8 },
}));
