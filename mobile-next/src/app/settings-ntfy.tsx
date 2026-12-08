import * as Clipboard from "expo-clipboard";
import { useEffect, useRef, useState } from "react";
import { AccessibilityInfo, Linking, Platform, Text, TextInput, View } from "react-native";
import { ntfyUnsupported } from "@/fleet";
import { NTFY_ROTATED, normalizeNtfyServer, ntfyFooter, ntfyServerChanged, ntfySubscribeFallback, ntfySubscribeLink, pushFooter } from "@/notify";
import { fleet, useApp } from "@/runtime";
import { confirmDestructive } from "@/ui/confirm";
import { Note } from "@/ui/Notice";
import { Button } from "@/ui/Button";
import { CardBox, Group, Row, SettingsPage, SwitchRow } from "@/ui/Rows";
import { SaveError } from "@/ui/SaveError";
import { Toast } from "@/ui/useToast";
import { mono, radius, ui, makeStyles, useColors } from "@/ui/theme";

/** How long "Topic copied" stays (as the pane's toasts). */
const TOAST_MS = 1600;

/** Where the toast hangs: the NtfyCopied board's 110 pt from the screen's top. */
const TOAST_TOP = 110;

/**
 * Settings › While the app is closed › "Alerts through ntfy" (the Ntfy boards): a random topic on
 * ntfy.sh (or a self-hosted server) that the computers post alerts to; the ntfy app subscribed to
 * it shows them.
 */
export default function NtfyScreen() {
  const colors = useColors();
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
        <Group title="Alerts through ntfy" footer={footer}>
          <CardBox>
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
          </CardBox>
        </Group>

        {on && topic !== null ? (
          <Group title="Where alerts go">
            <CardBox>
              <Row first>
                <Text style={[styles.label, styles.text]}>Server</Text>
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
              </Row>
              <View style={styles.topicBlock} accessible accessibilityLabel={`Topic, keep it secret, ${topic}`}>
                <Text style={styles.label}>Topic · keep it secret</Text>
                <Text style={styles.topic} selectable>
                  {topic}
                </Text>
              </View>
            </CardBox>
            <View style={styles.buttons}>
              <Button
                variant="primary"
                size="small"
                label="Subscribe in ntfy"
                accessibilityHint="Opens the ntfy app on this topic"
                onPress={() => void subscribe()}
                style={styles.subscribe}
              />
              <Button size="small" label="Copy topic" accessibilityHint="Copies the topic" onPress={() => void copy()} style={styles.flex1} />
              <Button
                variant="destructive"
                size="small"
                label="New topic…"
                accessibilityHint="Makes a new topic; the ntfy app must subscribe again. Asks first"
                onPress={() => void rotate()}
                style={styles.flex1}
              />
            </View>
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
          </Group>
        ) : null}
      </SettingsPage>
      {toast ? (
        <View pointerEvents="none" style={styles.toast}>
          <Toast text="Topic copied" />
        </View>
      ) : null}
    </View>
  );
}

// The Ntfy board, in the page's 12 pt gutter (a Group's parts 8 apart): the buttons 12 under the
// card; the step 10 under them and 20 in, the caution 8 under and 20 in, the last note 12 under
// and 24 in.
const useStyles = makeStyles((colors) => ({
  fill: { flex: 1, backgroundColor: colors.bg },
  flex1: { flex: 1 },
  text: { flex: 1 },
  label: { fontFamily: ui(400), color: colors.textBright, fontSize: 15, lineHeight: 20 },
  foot: { fontFamily: ui(400), color: colors.textMuted, fontSize: 12.5, lineHeight: 18, paddingHorizontal: 12, marginTop: 4 },
  step: { paddingHorizontal: 8, marginTop: 2 },
  caution: { paddingHorizontal: 8 },
  // `.field` at 200 × 38: the card's ground and its line, the address in JetBrains Mono
  server: {
    width: 200,
    height: 38,
    paddingVertical: 0,
    paddingHorizontal: 12,
    borderRadius: radius.field,
    borderWidth: 1,
    borderColor: colors.hairline,
    backgroundColor: colors.surface,
    fontFamily: mono,
    color: colors.textBright,
    fontSize: 14.5,
  },
  serverFocused: { borderColor: colors.accent },
  serverError: { borderColor: colors.error },
  topicBlock: {
    gap: 8,
    paddingHorizontal: 14,
    paddingVertical: 12,
    borderTopWidth: 1,
    borderTopColor: colors.soft,
  },
  // the topic's box: on the page's ground with the card's line, JetBrains Mono 13
  topic: {
    fontFamily: mono,
    color: colors.textBright,
    fontSize: 13,
    lineHeight: 18,
    paddingVertical: 10,
    paddingHorizontal: 12,
    borderRadius: radius.card,
    borderWidth: 1,
    borderColor: colors.hairline,
    backgroundColor: colors.bg,
    overflow: "hidden",
  },
  buttons: { flexDirection: "row", gap: 8, marginTop: 4 },
  subscribe: { flex: 1.4 },
  toast: { position: "absolute", top: TOAST_TOP, left: 0, right: 0, alignItems: "center" },
}));
