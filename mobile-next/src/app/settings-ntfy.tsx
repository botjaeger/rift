import * as Clipboard from "expo-clipboard";
import { useEffect, useRef, useState } from "react";
import { AccessibilityInfo, Linking, Platform, Text, TextInput, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { ntfyUnsupported } from "@/fleet";
import { NTFY_ROTATED, normalizeNtfyServer, ntfyFooter, ntfyServerChanged, ntfySubscribeFallback, ntfySubscribeLink, pushFooter } from "@/notify";
import { fleet, useApp } from "@/runtime";
import { confirmDestructive } from "@/ui/confirm";
import { Note } from "@/ui/Notice";
import { Button } from "@/ui/Button";
import { NavRow, PageGroup, RowCard, SettingsPage, SwitchRow } from "@/ui/Rows";
import { SaveError } from "@/ui/SaveError";
import { Toast, TOAST_MS } from "@/ui/useToast";
import { mono, ui, makeStyles, useColors } from "@/ui/theme";

/** Where the toast hangs (R11): 12 pt over the screen's bottom, past the home indicator. */
const TOAST_BOTTOM = 12;

/**
 * Settings › While the app is closed › "Alerts through ntfy" (the Ntfy boards): a random topic on
 * ntfy.sh (or a self-hosted server) that the computers post alerts to; the ntfy app subscribed to
 * it shows them.
 */
export default function NtfyScreen() {
  const colors = useColors();
  const insets = useSafeAreaInsets();
  const styles = useStyles();
  const s = useApp();
  const st = s.settings;
  const { ntfyServer: server, ntfyEnabled: on, ntfyTopic: topic } = st;
  // The server being edited; null shows the saved one.
  const [draft, setDraft] = useState<string | null>(null);
  const [focused, setFocused] = useState(false);
  // A server that is not usable (kept until a usable one is saved), and other failures.
  const [serverError, setServerError] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [toast, setToast] = useState(false);
  const toastTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  useEffect(() => () => clearTimeout(toastTimer.current), []);
  const tell = (text: string) => {
    setNote(text);
    AccessibilityInfo.announceForAccessibility(text);
  };
  const saveServer = async () => {
    if (draft === null) return;
    if (normalizeNtfyServer(draft) === null) {
      // the error alone under the buttons (the NtfyBadServer board), no earlier step
      setNote(null);
      setServerError("Enter an https server address, like ntfy.example.com. localhost and loopback addresses are not allowed.");
      return;
    }
    setServerError(null);
    const before = server;
    const ok = await fleet.setNtfyServer(draft);
    if (!ok) return;
    setDraft((current) => current === draft ? null : current);
    const now = fleet.state.settings.ntfyServer;
    if (now !== before) tell(ntfyServerChanged(now));
  };
  // Copies the topic: the "Topic copied" toast, and `then` as the note under the buttons (said instead of the toast).
  const copy = async (then?: string): Promise<boolean> => {
    if (topic === null) return false;
    try {
      await Clipboard.setStringAsync(topic);
      setError(null);
      if (then) tell(then);
      else {
        setNote(null);
        // iOS reads no live region: the toast's words are announced here
        AccessibilityInfo.announceForAccessibility("Topic copied");
      }
      clearTimeout(toastTimer.current);
      setToast(true);
      toastTimer.current = setTimeout(() => setToast(false), TOAST_MS);
      return true;
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
      return false;
    }
  };
  const subscribe = async () => {
    if (topic === null) return;
    setNote(null);
    try {
      await Linking.openURL(ntfySubscribeLink(server, topic));
    } catch {
      // Android: ntfy is not installed; iPhone: ntfy has no subscribe link
      const fallback = ntfySubscribeFallback(Platform.OS, server);
      if (fallback.copy) await copy(fallback.text);
      else tell(fallback.text);
    }
  };
  const rotate = async () => {
    const ok = await confirmDestructive(
      "Make a new topic?",
      "The ntfy app must subscribe to the new topic. Computers that get it stop posting to the old one; an offline one may still post there until it reconnects, and one unpaired while offline may keep posting there.",
      "New topic",
    );
    if (!ok) return;
    if (await fleet.rotateNtfyTopic()) tell(NTFY_ROTATED);
  };
  const old = ntfyUnsupported(s.hosts);
  const footer = on ? ntfyFooter(server, st.showCommandInNotification) : pushFooter(s.push, false);
  const failure = serverError ?? error;
  return (
    <View style={styles.fill}>
      <SettingsPage title="While the app is closed" notice={<SaveError />}>
        <PageGroup title="ntfy push" footer={footer}>
          <RowCard>
            <SwitchRow
              first
              label="Alerts through ntfy"
              detail="Free, with the ntfy app. Works while Rift is closed."
              value={on}
              onChange={(v) => {
                setNote(null);
                void fleet.setNtfy(v);
              }}
            />
          </RowCard>
        </PageGroup>

        {on && topic !== null ? (
          <View style={styles.group}>
            <PageGroup title="Where alerts go">
              <RowCard>
                {/* the render's Server row: the address at the right in JetBrains Mono, edited in place */}
                <View style={styles.row}>
                  <Text style={styles.label}>Server</Text>
                  <TextInput
                    keyboardAppearance={colors.dark ? "dark" : "light"}
                    value={draft ?? server}
                    onChangeText={setDraft}
                    // an unusable draft stays to be corrected
                    onFocus={() => {
                      setFocused(true);
                      setDraft((d) => d ?? server);
                    }}
                    onBlur={() => {
                      setFocused(false);
                      void saveServer();
                    }}
                    onSubmitEditing={() => void saveServer()}
                    autoCapitalize="none"
                    autoCorrect={false}
                    spellCheck={false}
                    keyboardType="url"
                    returnKeyType="done"
                    placeholder="https://ntfy.sh"
                    placeholderTextColor={colors.placeholder}
                    accessibilityLabel="ntfy server"
                    accessibilityHint="ntfy.sh, or the address of your own ntfy server"
                    style={[styles.server, focused && styles.serverFocused, serverError !== null && styles.serverError]}
                  />
                </View>
              </RowCard>
              <RowCard>
                {/* the render's Topic row: the topic in JetBrains Mono and a small neutral Copy (R4) */}
                <View style={styles.row}>
                  <View style={styles.topicText} accessible accessibilityLabel={`Topic, keep it secret, ${topic}`}>
                    <Text style={styles.label}>Topic</Text>
                    <Text style={styles.secret}>Keep it secret</Text>
                  </View>
                  <Text style={styles.topic} selectable numberOfLines={1} ellipsizeMode="middle">
                    {topic}
                  </Text>
                  <Button size="small" label="Copy" accessibilityLabel="Copy topic" accessibilityHint="Copies the topic" onPress={() => void copy()} />
                </View>
              </RowCard>
              <RowCard>
                <NavRow first label="Subscribe in ntfy" hint="Opens the ntfy app on this topic" onPress={() => void subscribe()} />
              </RowCard>
            </PageGroup>
            {/* R5: red words on the neutral fill, as Remove this computer; it asks first */}
            <Button
              variant="destructive"
              label="New topic…"
              accessibilityHint="Makes a new topic; the ntfy app must subscribe again. Asks first"
              onPress={() => void rotate()}
            />
            {note ? <Note style={styles.step}>{note}</Note> : null}
            {/* the NtfyBadServer board: the server's error takes the caution's place */}
            {failure ? (
              <Note tone="red" style={styles.caution}>
                {failure}
              </Note>
            ) : (
              old.map((h) => (
                <Note key={h.record.key} tone="amber" style={styles.caution}>
                  Update Rift on {h.record.name} to get alerts there through ntfy.
                </Note>
              ))
            )}
            <Text style={styles.foot}>A new topic stops alerts until the ntfy app subscribes to it.</Text>
          </View>
        ) : null}
      </SettingsPage>
      {toast ? (
        <View pointerEvents="none" style={[styles.toast, { bottom: insets.bottom + TOAST_BOTTOM }]}>
          <Toast text="Topic copied" />
        </View>
      ) : null}
    </View>
  );
}

// The render, in the page's 16 pt gutter: rows 52 pt in their cards (R13), the server and the
// topic in JetBrains Mono at the right (R9); the notes under the group, 4 in.
const useStyles = makeStyles((colors) => ({
  fill: { flex: 1, backgroundColor: colors.bg },
  group: { gap: 8 },
  row: { minHeight: 52, flexDirection: "row", alignItems: "center", gap: 10, paddingHorizontal: 14, paddingVertical: 8 },
  label: { fontFamily: ui(400), color: colors.textBright, fontSize: 15, lineHeight: 20 },
  secret: { fontFamily: ui(400), color: colors.textMuted, fontSize: 12, lineHeight: 16 },
  topicText: { gap: 1 },
  foot: { fontFamily: ui(400), color: colors.textMuted, fontSize: 13, lineHeight: 18, paddingHorizontal: 4 },
  step: { paddingHorizontal: 4 },
  caution: { paddingHorizontal: 4 },
  // the server, edited in place: no box, an underline while focused or wrong
  server: {
    flex: 1,
    minWidth: 0,
    height: 36,
    paddingVertical: 0,
    textAlign: "right",
    fontFamily: mono,
    color: colors.textMuted,
    fontSize: 13.5,
    borderBottomWidth: 1,
    borderBottomColor: "transparent",
  },
  serverFocused: { color: colors.textBright, borderBottomColor: colors.accent },
  serverError: { color: colors.textBright, borderBottomColor: colors.error },
  topic: { flex: 1, minWidth: 0, textAlign: "right", fontFamily: mono, color: colors.textBright, fontSize: 13, lineHeight: 18 },
  toast: { position: "absolute", left: 0, right: 0, alignItems: "center" },
}));
