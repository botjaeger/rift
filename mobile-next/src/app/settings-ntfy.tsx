import { copied as copyTick } from "@/haptics";
import * as Clipboard from "expo-clipboard";
import { useEffect, useRef, useState } from "react";
import { AccessibilityInfo, Linking, Platform, Text, TextInput, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { ntfyUnsupported } from "@/fleet";
import { NTFY_ROTATED, NTFY_SERVER, normalizeNtfyServer, ntfyFooter, ntfyServerChanged, ntfySubscribeFallback, ntfySubscribeLink, pushFooter, serverHost } from "@/notify";
import { fleet, useApp } from "@/runtime";
import { Button } from "@/ui/Button";
import { useConfirm } from "@/ui/ConfirmSheet";
import { spokenLabel } from "@/ui/format";
import { Icon } from "@/ui/Icon";
import { Note } from "@/ui/Notice";
import { NavRow, PageGroup, RowCard, SettingsPage, SwitchRow } from "@/ui/Rows";
import { SaveError } from "@/ui/SaveError";
import { TOAST_BOTTOM } from "@/ui/settingsText";
import { Toast, TOAST_MS } from "@/ui/useToast";
import { font, makeStyles, useColors, useStacked } from "@/ui/theme";

/** A server as the row shows it: an address without its https://. */

/**
 * Settings › Notifications › Push alerts: alerts while Rift is closed, through a random topic on
 * ntfy.sh (or a self-hosted server) that the computers post to; the ntfy app subscribed to it
 * shows them.
 */
export default function NtfyScreen() {
  const colors = useColors();
  const insets = useSafeAreaInsets();
  const styles = useStyles();
  // at the accessibility text sizes a row's value goes under its label
  const stacked = useStacked();
  const { ask, sheet } = useConfirm();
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
    // emptied: back to ntfy.sh
    const typed = draft.trim() === "" ? NTFY_SERVER : draft;
    if (normalizeNtfyServer(typed) === null) {
      setNote(null);
      setServerError("Enter a public https address");
      return;
    }
    setServerError(null);
    const before = server;
    const ok = await fleet.setNtfyServer(typed);
    if (!ok) return;
    setDraft((current) => current === draft ? null : current);
    const now = fleet.state.settings.ntfyServer;
    if (now !== before) tell(ntfyServerChanged(now));
  };
  // Copies the topic: the "Topic copied" toast, and `then` as the note under the rows (said instead of the toast).
  const copy = async (then?: string): Promise<boolean> => {
    if (topic === null) return false;
    try {
      await Clipboard.setStringAsync(topic);
      copyTick();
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
    const ok = await ask(
      "Make a new topic?",
      "Alerts stop until the ntfy app subscribes to the new one. A computer that is offline may post to the old one until it reconnects.",
      "New topic",
    );
    if (!ok) return;
    if (await fleet.rotateNtfyTopic()) tell(NTFY_ROTATED);
  };
  const old = ntfyUnsupported(s.hosts);
  return (
    <View style={styles.fill}>
      <SettingsPage title="Push alerts" notice={<SaveError />} flush>
        <PageGroup footer={on ? undefined : pushFooter(s.push, false, st.notifyAiLimit && st.showCommandInNotification)}>
          <RowCard>
            <SwitchRow
              label="Alerts through ntfy"
              detail="Free, with the ntfy app"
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
            <PageGroup>
              <RowCard>
                {/* the address, edited in place: underlined in the accent while edited, in red while unusable */}
                <View key={stacked ? "stacked" : "row"} style={[styles.row, stacked && styles.rowStacked]}>
                  <View style={styles.words}>
                    <Text style={styles.label}>Server</Text>
                    {serverError ? (
                      <Text style={styles.wrong} accessibilityRole="alert" accessibilityLiveRegion="assertive">
                        {serverError}
                      </Text>
                    ) : null}
                  </View>
                  <View key={stacked ? "stacked" : "row"} style={[styles.value, stacked && styles.valueStacked]}>
                    <TextInput
                      selectionColor={colors.accent}
                      keyboardAppearance={colors.dark ? "dark" : "light"}
                      value={draft ?? serverHost(server)}
                      onChangeText={setDraft}
                      // an unusable draft stays to be corrected
                      onFocus={() => {
                        setFocused(true);
                        setDraft((d) => d ?? serverHost(server));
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
                      placeholder="ntfy.sh"
                      placeholderTextColor={colors.placeholder}
                      accessibilityLabel="ntfy server"
                      accessibilityHint="ntfy.sh, or the address of your own ntfy server"
                      style={[styles.server, stacked && styles.left, focused && styles.serverFocused, serverError !== null && styles.serverError]}
                    />
                    <Icon name="edit" size={16} color={colors.textMuted} />
                  </View>
                </View>
              </RowCard>
              <RowCard>
                <View key={stacked ? "stacked" : "row"} style={[styles.row, styles.copyRow, stacked && styles.rowStacked]}>
                  <View style={styles.words} accessible accessibilityLabel={spokenLabel("Topic", "keep it secret", topic)}>
                    <Text style={styles.label}>Topic</Text>
                    <Text style={styles.detail}>Keep it secret</Text>
                  </View>
                  <View key={stacked ? "stacked" : "row"} style={[styles.value, stacked && styles.valueStacked]}>
                    <Text style={[styles.topic, stacked && styles.left]} selectable numberOfLines={stacked ? undefined : 1} ellipsizeMode="middle">
                      {topic}
                    </Text>
                    <Button variant="text" size="small" label="Copy" accessibilityLabel="Copy topic" accessibilityHint="Copies the topic" onPress={() => void copy()} />
                  </View>
                </View>
              </RowCard>
              <RowCard>
                <NavRow label="Subscribe in ntfy" hint="Opens the ntfy app on this topic" onPress={() => void subscribe()} />
              </RowCard>
              <RowCard>
                <NavRow destructive label="New topic" hint="Makes a new topic; the ntfy app must subscribe again. Asks first" onPress={() => void rotate()} />
              </RowCard>
            </PageGroup>
            {note ? <Note>{note}</Note> : null}
            {error ? <Note tone="red">{error}</Note> : null}
            {old.map((h) => (
              <Note key={h.record.key} tone="amber">
                Update Rift on {h.record.name} to get alerts there through ntfy.
              </Note>
            ))}
            <Note>{ntfyFooter(serverError ? null : server, st.showCommandInNotification, st.notifyAiLimit)}</Note>
          </View>
        ) : null}
      </SettingsPage>
      {sheet}
      {toast ? (
        <View pointerEvents="none" style={[styles.toast, { bottom: insets.bottom + TOAST_BOTTOM }]}>
          <Toast text="Topic copied" />
        </View>
      ) : null}
    </View>
  );
}

const useStyles = makeStyles((colors) => ({
  fill: { flex: 1, backgroundColor: colors.bg },
  group: { gap: 12 },
  row: { minHeight: 52, flexDirection: "row", alignItems: "center", gap: 12, paddingHorizontal: 20, paddingVertical: 8 },
  // Copy's own padding reaches toward the row's end
  copyRow: { paddingRight: 8 },
  rowStacked: { flexDirection: "column", alignItems: "stretch", gap: 4 },
  words: { gap: 2, flexShrink: 1 },
  label: { ...font.label, color: colors.textBright },
  detail: { ...font.bodySmall, color: colors.textMuted },
  wrong: { ...font.bodySmall, color: colors.error },
  value: { flex: 1, minWidth: 0, flexDirection: "row", alignItems: "center", gap: 12 },
  valueStacked: { flex: 0 },
  left: { textAlign: "left" },
  // the server, edited in place: no box, an underline while focused or wrong
  server: {
    ...font.mono,
    flex: 1,
    minWidth: 96,
    height: 36,
    paddingVertical: 0,
    textAlign: "right",
    color: colors.textMuted,
    borderBottomWidth: 1,
    borderBottomColor: "transparent",
  },
  serverFocused: { color: colors.textBright, borderBottomColor: colors.accent },
  serverError: { color: colors.textBright, borderBottomColor: colors.error },
  topic: { ...font.mono, flex: 1, minWidth: 0, textAlign: "right", color: colors.textMuted },
  toast: { position: "absolute", left: 0, right: 0, alignItems: "center" },
}));
