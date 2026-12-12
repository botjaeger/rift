import { useLocalSearchParams, useRouter } from "expo-router";
import { useRef, useState, type ComponentRef } from "react";
import { Pressable, Text, TextInput, View } from "react-native";
import { keyGroups, pairedDate, roundTrip } from "@/computers";
import { canOperate } from "@/fleet";
import { MAX_HOST_NAME } from "@/pairing";
import { fleet, useApp } from "@/runtime";
import { Button } from "@/ui/Button";
import { ConfirmSheet } from "@/ui/ConfirmSheet";
import { osName, spokenLabel } from "@/ui/format";
import { refusal } from "@/ui/connStatus";
import { hostDot } from "@/ui/hostDot";
import { Icon } from "@/ui/Icon";
import { ErrorText } from "@/ui/Notice";
import { RefusedPill } from "@/ui/RefusedPill";
import { NavRow, PageGroup, RowCard, SettingsPage, SwitchRow } from "@/ui/Rows";
import { PageHeader } from "@/ui/Screen";
import { placeWord, unpairFooter } from "@/ui/settingsText";
import { CONTROL_FONT_SCALE, mono, ui, makeStyles, useColors, useStacked } from "@/ui/theme";
import { useHostNotifications } from "@/ui/useHostNotifications";
import { lastScreens } from "@/ui/useLastScreen";
import { useSingleFlight } from "@/ui/useSingleFlight";

/**
 * A computer's page (the Stitch "Top bar · Computer" render, R1): its name (editable here, kept
 * over the name it sends), system, when it was paired, its key in groups of four; how it is
 * reached (Connection) and how fast (Speed test); what this phone may do, its theme and alerts;
 * then Remove this computer (R5: red words on the neutral fill), which asks first (R3).
 */
export default function ComputerScreen() {
  const colors = useColors();
  const stacked = useStacked();
  const styles = useStyles();
  const router = useRouter();
  const { key } = useLocalSearchParams<{ key: string }>();
  const s = useApp();
  const host = s.hosts.find((h) => h.record.key === key);
  const [asking, setAsking] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // the name being typed; null shows the saved one
  const [draft, setDraft] = useState<string | null>(null);
  // the field shows while it is edited; at rest at the accessibility sizes the name is wrapped text
  const [editing, setEditing] = useState(false);
  const nameField = useRef<ComponentRef<typeof TextInput>>(null);
  const once = useSingleFlight();
  const notifications = useHostNotifications(key, setError);

  if (!host) {
    return (
      // the ComputerNotFound board: the words centred on the page, as a title (`empty` in the boards)
      <View style={styles.fill}>
        <PageHeader title="Computer" back={() => (router.canGoBack() ? router.back() : router.replace("/"))} />
        <View style={styles.emptyBox}>
          <Text style={styles.empty} accessibilityRole="header">
            {s.ready ? "This computer is not paired." : "Loading…"}
          </Text>
        </View>
      </View>
    );
  }

  const name = host.record.name;
  const connected = host.conn.status === "open";
  const os = host.welcome?.os ?? host.record.os;
  const version = host.welcome?.version ?? host.record.version;
  const system = [os ? osName(os) : null, version ? `Rift ${version}` : null].filter(Boolean).join(" · ");
  const rtt = connected ? roundTrip(host.conn) : null;
  const reach = [placeWord(host.conn), rtt === null ? null : `${rtt} ms`].filter(Boolean).join(" · ");
  // a refusal: its name in the red pill (the pane's top bar's); the row's tap opens Connection
  const refused = refusal(host.conn);
  const operate = canOperate(host);

  const saveName = () =>
    once(async () => {
      if (draft === null) return;
      const ok = await fleet.renameHost(host.record.key, draft);
      setDraft(null);
      setError(ok ? null : "This phone could not save the name. Try again.");
    });
  const remove = () =>
    once(async () => {
      setBusy(true);
      setError(null);
      try {
        await fleet.unpair(host.record.key);
        // its panes' last screens stay on the phone no longer
        void lastScreens.forget(host.record.key);
        setAsking(false);
        if (router.canGoBack()) router.back();
        else router.replace("/");
      } catch {
        setAsking(false);
        setError("This phone could not remove the computer. Try again.");
      } finally {
        setBusy(false);
      }
    });

  return (
    <SettingsPage title={name} notice={error ? <ErrorText style={styles.error}>{error}</ErrorText> : undefined}>
      <PageGroup>
        <RowCard>
          {/* the render's Name row: the name at the right with a pencil; a tap edits it in place */}
          <Pressable style={[styles.nameRow, stacked && styles.nameRowUnder]} onPress={() => (nameField.current ? nameField.current.focus() : setEditing(true))} accessible={false}>
            <Text style={styles.label}>Name</Text>
            {/* at the accessibility text sizes the name goes under the label (the value rows' rule) */}
            <View style={stacked ? styles.nameUnder : styles.nameBeside}>
              {stacked && !editing ? (
                // at rest: the whole name, wrapped (a one-line field cut a long one; a multiline one
                // lost its label); a tap puts the field in its place
                <Text
                  style={[styles.nameInput, styles.nameInputUnder, styles.nameWrapped]}
                  accessibilityRole="button"
                  accessibilityLabel={spokenLabel("Name", draft ?? name)}
                  accessibilityHint="Edits the name this phone shows for the computer"
                  onPress={() => setEditing(true)}
                >
                  {draft ?? name}
                </Text>
              ) : (
              <TextInput
                ref={nameField}
                autoFocus={stacked}
                value={draft ?? name}
                onChangeText={setDraft}
                onFocus={() => {
                  setEditing(true);
                  setDraft((d) => d ?? name);
                }}
                onBlur={() => {
                  setEditing(false);
                  void saveName();
                }}
                onSubmitEditing={() => void saveName()}
                returnKeyType="done"
                maxLength={MAX_HOST_NAME}
                autoCorrect={false}
                placeholder={host.welcome?.host ?? name}
                placeholderTextColor={colors.placeholder}
                keyboardAppearance={colors.dark ? "dark" : "light"}
                accessibilityLabel="Name"
                accessibilityHint="The name this phone shows for the computer. Empty: the computer's own"
                style={[styles.nameInput, stacked && styles.nameInputUnder]}
              />
              )}
              <Icon name="edit" size={14} color={colors.textMuted} />
            </View>
          </Pressable>
        </RowCard>
        {system ? (
          <RowCard>
            <NavRow first label="System" value={system} monoValue />
          </RowCard>
        ) : null}
        <RowCard>
          <NavRow first label="Paired" value={pairedDate(host.record.pairedAt)} monoValue />
        </RowCard>
      </PageGroup>

      <PageGroup title="Key" bare>
        <View style={styles.key} accessible accessibilityLabel={spokenLabel("Key", keyGroups(host.record.key))}>
          <Text style={styles.keyText} selectable maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            {keyGroups(host.record.key)}
          </Text>
        </View>
      </PageGroup>

      <PageGroup>
        <RowCard>
          {/* opens Connection: its paths and how fast */}
          <NavRow
            first
            label="Connection"
            value={refused ? undefined : reach}
            monoValue
            trailing={refused ? <RefusedPill word={refused} name={name} /> : <View style={[styles.dot, { backgroundColor: colors[hostDot(host)] }]} />}
            accessibilityLabel={spokenLabel("Connection", reach)}
            hint="Opens Connection"
            onPress={() => router.push({ pathname: "/connection", params: { key: host.record.key } })}
          />
        </RowCard>
        <RowCard>
          <NavRow first label="Speed test" hint="Round trip, traffic and typing delay" onPress={() => router.push({ pathname: "/speed", params: { key: host.record.key } })} />
        </RowCard>
        <RowCard>
          <NavRow first label="Access" value={operate ? "Can run commands" : "View only"} />
        </RowCard>
        <RowCard>
          {/* the theme it sends (Settings › Appearance chooses whether the app follows it) */}
          <NavRow first label="Theme" value={host.theme?.name ?? "None sent yet"} monoValue hint="Opens Appearance" onPress={() => router.push("/appearance")} />
        </RowCard>
        <RowCard>
          <SwitchRow
            first
            label="Notifications"
            detail="Finished, failed and questions"
            value={host.record.notifications !== false}
            disabled={notifications.saving || busy}
            onChange={notifications.change}
          />
        </RowCard>
      </PageGroup>

      {/* R5: red words on the neutral fill, asked first (R3) */}
      <Button
        variant="destructive"
        label="Remove this computer"
        accessibilityLabel={`Remove this computer, ${name}`}
        accessibilityHint="Asks first"
        disabled={busy}
        onPress={() => setAsking(true)}
      />
      <ConfirmSheet
        visible={asking}
        title={`Remove ${name}?`}
        message={unpairFooter(true, name, connected)}
        action="Remove"
        variant="destructive"
        busy={busy}
        onConfirm={() => void remove()}
        onCancel={() => setAsking(false)}
      />
    </SettingsPage>
  );
}

const useStyles = makeStyles((colors) => ({
  error: { paddingTop: 4, paddingHorizontal: 20 },
  fill: { flex: 1, backgroundColor: colors.bg },
  emptyBox: { flex: 1, alignItems: "center", justifyContent: "center", paddingHorizontal: 40 },
  empty: { fontFamily: ui(600), color: colors.textBright, fontSize: 16, lineHeight: 21, textAlign: "center" },
  nameRow: { minHeight: 52, flexDirection: "row", alignItems: "center", gap: 10, paddingHorizontal: 14, paddingVertical: 8 },
  nameRowUnder: { flexDirection: "column", alignItems: "stretch", gap: 2 },
  nameBeside: { flex: 1, minWidth: 0, flexDirection: "row", alignItems: "center", gap: 10 },
  nameUnder: { flexDirection: "row", alignItems: "center", gap: 10 },
  label: { fontFamily: ui(400), color: colors.textBright, fontSize: 15, lineHeight: 20 },
  nameInput: { flex: 1, minWidth: 0, textAlign: "right", fontFamily: ui(500), color: colors.textBright, fontSize: 15, paddingVertical: 4 },
  nameInputUnder: { textAlign: "left" },
  // the whole name at rest, on as many lines as it takes
  nameWrapped: { flex: 1, minWidth: 0, paddingVertical: 4, lineHeight: 22 },
  dot: { width: 8, height: 8, borderRadius: 4 },
  // the render's key: JetBrains Mono, bright, on the row card's ground
  key: { backgroundColor: colors.surface, borderRadius: 14, paddingHorizontal: 14, paddingVertical: 14 },
  keyText: { fontFamily: mono, color: colors.textBright, fontSize: 17, lineHeight: 22, letterSpacing: 0.5 },
}));
