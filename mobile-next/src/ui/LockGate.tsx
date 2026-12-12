import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { Keyboard, ScrollView, StyleSheet, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { dismissKeyboard } from "../../modules/rift-keys";
import { appLock, authenticate, biometricSupport, useApp, useLock } from "@/runtime";
import { Button } from "./Button";
import { Icon } from "./Icon";
import { Mark } from "./Splash";
import { CONTROL_FONT_SCALE, ui, makeStyles, useColors } from "./theme";

/**
 * The app lock over everything (Settings › Security). While locked, the screens stay mounted
 * (connections and drafts survive) but are hidden from sight and from screen readers. While the
 * app is not in the foreground, a plain cover hides them too, so the app switcher snapshot
 * shows no terminal output.
 */
export function LockGate({ children }: { children: ReactNode }) {
  const styles = useStyles();
  const { locked, covered } = useLock();
  const hidden = locked || covered;
  // A field focused when the app locked keeps the keyboard up over the lock screen, and its keys
  // still type into the hidden screen; a sheet the lock closes hands focus back to the field under
  // it afterwards. While locked, no keyboard stays up.
  useEffect(() => {
    if (!locked) return;
    // the terminal's own raw keyboard too (a native responder React Native's own dismiss never reaches)
    dismissKeyboard();
    const sub = Keyboard.addListener("keyboardDidShow", () => dismissKeyboard());
    return () => sub.remove();
  }, [locked]);
  return (
    <View style={styles.fill}>
      <View
        style={styles.fill}
        accessibilityElementsHidden={hidden}
        importantForAccessibility={hidden ? "no-hide-descendants" : "auto"}
      >
        {children}
      </View>
      {locked ? (
        <LockScreen covered={covered} />
      ) : covered ? (
        // the PrivacyCover board: the app switcher shows the mark alone, no terminal
        <View style={[styles.cover, styles.centred]}>
          <Mark />
        </View>
      ) : null}
    </View>
  );
}

/**
 * The lock screen's line under its title, true for every state: a computer connected, the tabs
 * stay connected; none (refused, offline, reconnecting), they keep running there; no computer
 * paired, no line.
 */
export function lockLine(hosts: readonly { conn: { status: string } }[]): string | null {
  if (hosts.length === 0) return null;
  if (hosts.some((h) => h.conn.status === "open")) return "Your tabs stay connected.";
  return hosts.length === 1 ? "Your tabs keep running on your computer." : "Your tabs keep running on your computers.";
}

function LockScreen({ covered }: { covered: boolean }) {
  const styles = useStyles();
  const line = lockLine(useApp().hosts);
  const colors = useColors();
  const insets = useSafeAreaInsets();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const asked = useRef(false);
  // what unlocks it, in the button's words ("Unlock with Face ID")
  const [bio, setBio] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    void biometricSupport().then((r) => live && setBio(r.label?.replace(/^Require /, "") ?? null));
    return () => {
      live = false;
    };
  }, []);

  const unlock = useCallback(async () => {
    setBusy(true);
    setError(null);
    const r = await authenticate("Unlock Rift");
    setBusy(false);
    if (r.ok) appLock.unlock();
    else if (r.message !== "Cancelled.") setError(r.message);
  }, []);

  // Ask once by itself when the lock screen comes to the foreground; the button asks again.
  useEffect(() => {
    if (covered || asked.current) return;
    asked.current = true;
    void unlock();
  }, [covered, unlock]);

  return (
    <View style={styles.lock} accessibilityViewIsModal>
      {/* the Lock boards: the mark and its lines in the middle, the error under them, Unlock at the foot */}
      <ScrollView style={styles.fill} contentContainerStyle={[styles.lockContent, { paddingTop: insets.top }]}>
        <Mark />
        <Text style={styles.title} accessibilityRole="header">
          Rift is locked
        </Text>
        {line ? <Text style={styles.text}>{line}</Text> : null}
        {error ? (
          // the kit's red note, centred under the lines (Not recognized, Too many attempts)
          <Text style={styles.error} accessibilityRole="alert" accessibilityLiveRegion="assertive">
            {error}
          </Text>
        ) : null}
      </ScrollView>
      <View style={[styles.actions, { paddingBottom: Math.max(16, insets.bottom) }]}>
        <Button
          label={busy ? "Unlocking…" : bio ? `Unlock with ${bio}` : "Unlock"} maxFontSizeMultiplier={CONTROL_FONT_SCALE}
          variant="primary"
          // the Lock board's Face ID glyph, only when Face ID is what unlocks it
          icon={bio === "Face ID" && !busy ? <Icon name="faceId" size={16} color={colors.onAccent} /> : undefined}
          disabled={busy}
          accessibilityHint="Asks for Face ID, a fingerprint or the device passcode"
          onPress={() => void unlock()}
        />
      </View>
    </View>
  );
}

const useStyles = makeStyles((colors) => ({
  fill: { flex: 1 },
  cover: { ...StyleSheet.absoluteFill, backgroundColor: colors.bg },
  centred: { alignItems: "center", justifyContent: "center" },
  lock: { ...StyleSheet.absoluteFill, backgroundColor: colors.bg },
  // centred in the room over the button; the title 22 under the mark, the line 6 under it
  lockContent: { flexGrow: 1, justifyContent: "center", alignItems: "center", paddingHorizontal: 24, paddingBottom: 24, maxWidth: 480, width: "100%", alignSelf: "center" },
  title: { fontFamily: ui(600), color: colors.textBright, fontSize: 20, lineHeight: 26, textAlign: "center", marginTop: 22 },
  text: { fontFamily: ui(400), color: colors.textMuted, fontSize: 14.5, lineHeight: 21, textAlign: "center", marginTop: 6 },
  // the red line 14 under, 30 in from the screen's edges
  error: { fontFamily: ui(400), color: colors.error, fontSize: 14, lineHeight: 20, textAlign: "center", marginTop: 14, paddingHorizontal: 6 },
  // no hairline over the button (the board)
  actions: { paddingTop: 10, paddingHorizontal: 16, maxWidth: 560, width: "100%", alignSelf: "center" },
}));
