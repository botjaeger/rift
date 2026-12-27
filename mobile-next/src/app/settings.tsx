import Constants from "expo-constants";
import * as Updates from "expo-updates";
import { useRouter } from "expo-router";
import { useEffect, useRef, useState } from "react";
import { Platform, Pressable, Text, TextInput, View, type TextInputInstance } from "react-native";
import { appearanceLabel } from "@/appearance";
import { keptZoom, onKeptZoom, setKeptZoom, ZOOM_MAX, ZOOM_MIN, zoomPercent, zoomStep } from "@/paneView";
import { authenticate, biometricSupport, fleet, useApp, type BiometricSupport } from "@/runtime";
import { MAX_DEVICE_NAME } from "@/stores";
import { spokenLabel } from "@/ui/format";
import { AddComputerRow, HostRow } from "@/ui/HostRow";
import { Icon } from "@/ui/Icon";
import { ErrorText } from "@/ui/Notice";
import { NavRow, PageGroup, Row, RowCard, SettingsPage, SwitchRow } from "@/ui/Rows";
import { SaveError } from "@/ui/SaveError";
import { NAME_START, confirmNeeds, notifySummary, onlineFirst, shownHosts } from "@/ui/settingsText";
import { TEXT_FONT_SCALE, font, radius, TOUCH, makeStyles, useColors, useStacked } from "@/ui/theme";
import { useActionScope } from "@/ui/useActionScope";

/**
 * This phone's Name, edited in place: at the row's right with a pencil, underlined in the accent
 * while it is edited. A tap anywhere in the row edits it; it is saved when it loses focus or on done.
 */
function DeviceName({ name }: { name: string }) {
  const colors = useColors();
  const styles = useStyles();
  const input = useRef<TextInputInstance>(null);
  // The text being edited; null shows the saved name (which a load or another rename may change).
  const [draft, setDraft] = useState<string | null>(null);
  const [editing, setEditing] = useState(false);
  const save = async () => {
    if (draft === null) return;
    if (await fleet.updateSettings({ deviceName: draft })) {
      setDraft((current) => current === draft ? null : current);
    }
  };
  const shown = draft ?? name;
  // at the accessibility text sizes the name goes under the label (the value rows' rule): beside it
  // "Name" broke mid-word
  const stacked = useStacked();
  const field = (
    <>
      {stacked && !editing ? (
        // at rest: the whole name, wrapped (a one-line field cut it; a multiline one lost its
        // label); a tap puts the field in its place
        <Text
          style={[styles.nameInput, styles.nameInputUnder, styles.nameWrapped]}
          accessibilityRole="button"
          accessibilityLabel={spokenLabel("This phone's name", shown || "Phone name")}
          accessibilityHint="Edits it. Shown on your computers when this phone connects or runs a command"
          onPress={() => setEditing(true)}
        >
          {shown || "Phone name"}
        </Text>
      ) : (
        <TextInput
          selectionColor={colors.accent}
          ref={input}
          autoFocus={stacked}
          keyboardAppearance={colors.dark ? "dark" : "light"}
          value={shown}
          onChangeText={setDraft}
          selection={editing ? undefined : NAME_START}
          onFocus={() => {
            setEditing(true);
            setDraft((current) => current ?? name);
          }}
          onBlur={() => {
            setEditing(false);
            void save();
          }}
          onSubmitEditing={save}
          maxLength={MAX_DEVICE_NAME}
          returnKeyType="done"
          placeholder="Phone name"
          placeholderTextColor={colors.placeholder}
          accessibilityLabel="This phone's name"
          accessibilityHint="Shown on your computers when this phone connects or runs a command"
          style={[styles.nameInput, stacked && styles.nameInputUnder, editing && styles.nameEditing]}
        />
      )}
      <View importantForAccessibility="no">
        <Icon name="edit" size={16} color={colors.textMuted} />
      </View>
    </>
  );
  return (
    <Pressable accessible={false} onPress={() => (input.current ? input.current.focus() : setEditing(true))}>
      <Row>
        <View style={stacked ? styles.text : undefined}>
          <Text style={styles.label}>Name</Text>
          {stacked ? <View style={styles.nameUnder}>{field}</View> : null}
        </View>
        {stacked ? null : field}
      </Row>
    </Pressable>
  );
}

/**
 * Text size: the terminal's zoom every pane starts at, A− and A+ either side of it (the pane's own
 * Text size and a pinch change the same one). Kept across runs (textZoom.ts).
 */
function TextSize() {
  const styles = useStyles();
  const [zoom, setZoom] = useState(keptZoom.value);
  useEffect(() => onKeptZoom(setZoom), []);
  const change = (z: number) => setZoom(setKeptZoom(z));
  const step = (by: 1 | -1, label: string, words: string, off: boolean) => (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={label}
      accessibilityState={{ disabled: off }}
      disabled={off}
      onPress={() => change(zoomStep(zoom, by))}
      style={({ pressed }) => [styles.step, pressed && styles.stepPressed]}
    >
      <Text style={[styles.stepText, off && styles.stepOff]} maxFontSizeMultiplier={TEXT_FONT_SCALE}>
        {words}
      </Text>
    </Pressable>
  );
  return (
    <View
      accessible
      accessibilityRole="adjustable"
      accessibilityLabel="Text size"
      accessibilityValue={{ text: zoomPercent(zoom) }}
      accessibilityActions={[{ name: "increment" }, { name: "decrement" }]}
      onAccessibilityAction={(e) => change(zoomStep(zoom, e.nativeEvent.actionName === "increment" ? 1 : -1))}
      style={styles.sizeRow}
    >
      <Text style={[styles.label, styles.text]}>Text size</Text>
      {step(-1, "Smaller text", "A−", zoom <= ZOOM_MIN)}
      <Text style={styles.zoom} maxFontSizeMultiplier={TEXT_FONT_SCALE}>
        {zoomPercent(zoom)}
      </Text>
      {step(1, "Larger text", "A+", zoom >= ZOOM_MAX)}
    </View>
  );
}

/** What the phone can unlock with: its words ("Face ID"), and whether the lock rows show. */
function useBiometrics(locked: boolean) {
  const [support, setSupport] = useState<BiometricSupport | null>(null);
  useEffect(() => {
    let live = true;
    void biometricSupport().then((r) => live && setSupport(r));
    return () => {
      live = false;
    };
  }, []);
  const available = support?.label != null;
  return {
    // a lock that is on stays switchable when the biometrics went away, so it can be turned off
    shown: available || locked,
    // the reason, once known, when there is no lock to offer
    reason: support && !available ? support.reason : null,
    // "Require Face ID" → "Face ID"
    bio: support?.label?.replace(/^Require /, "") ?? (Platform.OS === "ios" ? "Face ID or Touch ID" : "face unlock or fingerprint"),
  };
}

/** App lock (without biometrics while off: the reason it is not offered). */
function AppLock() {
  const styles = useStyles();
  const s = useApp();
  const scope = useActionScope();
  const st = s.settings;
  const { shown, reason, bio } = useBiometrics(st.biometricLock);
  const [error, setError] = useState<string | null>(null);

  const setLock = async (on: boolean) => {
    const current = scope.capture();
    setError(null);
    if (on) {
      // Prove it works before relying on it, so the lock can never shut the owner out.
      const r = await authenticate("Turn on the app lock");
      if (!current()) return;
      if (!r.ok) {
        if (r.message !== "Cancelled.") setError(r.message);
        return;
      }
    }
    await fleet.updateSettings({ biometricLock: on });
  };

  return shown || reason ? (
    <RowCard>
      {shown ? (
        <SwitchRow label="App lock" aside={bio} value={st.biometricLock} onChange={(v) => void setLock(v)} />
      ) : (
        <NavRow label="App lock" detail={reason ?? undefined} />
      )}
      {error ? <ErrorText style={styles.error}>{error}</ErrorText> : null}
    </RowCard>
  ) : null;
}

/**
 * Confirm with Face ID: only where a command is shown before it runs, so with App lock and Ask
 * before running on (needsAuthBeforeRun). Otherwise it stays, dimmed, saying what it needs.
 */
function ConfirmWithLock() {
  const st = useApp().settings;
  const { bio } = useBiometrics(st.biometricLock);
  const needs = confirmNeeds(st.biometricLock, st.askBeforeRun);
  return (
    <SwitchRow
      label={`Confirm with ${bio}`}
      detail={needs}
      value={needs === undefined && st.authBeforeRun}
      disabled={needs !== undefined}
      onChange={(v) => void fleet.updateSettings({ authBeforeRun: v })}
    />
  );
}

/**
 * Settings: the computers (four at most, then All computers), this phone, what keeps it safe, and
 * About Rift. Every choice with more to it than a switch has its own page.
 */
export default function SettingsScreen() {
  const router = useRouter();
  const s = useApp();
  const st = s.settings;
  const hosts = onlineFirst(s.hosts);
  const shown = shownHosts(hosts.length);
  const { isUpdatePending } = Updates.useUpdates();
  return (
    <SettingsPage title="Settings" notice={<SaveError />}>
      {/* a downloaded update says so here and waits: never an alert over your work */}
      {isUpdatePending ? (
        <PageGroup>
          <RowCard>
            <NavRow label="Update Ready" detail="Restart Rift to use the new version" value="Restart" chevron={false} accent onPress={() => void Updates.reloadAsync()} />
          </RowCard>
        </PageGroup>
      ) : null}
      <PageGroup title="Computers">
        {hosts.slice(0, shown).map((h) => (
          <HostRow key={h.record.key} host={h} />
        ))}
        {shown < hosts.length ? (
          <RowCard>
            <NavRow
              label="All computers"
              value={String(hosts.length)}
              monoValue
              onPress={() => router.push({ pathname: "/computers", params: { manage: "1" } })}
            />
          </RowCard>
        ) : null}
        <AddComputerRow />
      </PageGroup>

      <PageGroup title="This phone">
        <RowCard>
          <DeviceName name={s.deviceName} />
        </RowCard>
        <RowCard>
          <NavRow
            label="Appearance"
            value={st.appearance.mode === "computer" ? "Match computer" : appearanceLabel(st.appearance)}
            hint="Opens the theme choices"
            onPress={() => router.push("/appearance")}
          />
        </RowCard>
        <RowCard>
          <TextSize />
        </RowCard>
        <RowCard>
          <NavRow
            label="Keys"
            hint="Choose the keys of each key row: Shell, Claude, Full screen"
            onPress={() => router.push("/control-keys")}
          />
        </RowCard>
        <RowCard>
          <NavRow label="Notifications" value={notifySummary(st)} hint="What alerts this phone" onPress={() => router.push("/notifications")} />
        </RowCard>
        <RowCard>
          <SwitchRow label="Haptics" value={st.haptics} onChange={(v) => void fleet.updateSettings({ haptics: v })} />
        </RowCard>
      </PageGroup>

      <PageGroup title="Safety">
        <AppLock />
        <RowCard>
          <SwitchRow label="Ask before running" value={st.askBeforeRun} onChange={(v) => void fleet.updateSettings({ askBeforeRun: v })} />
        </RowCard>
        <RowCard>
          <ConfirmWithLock />
        </RowCard>
      </PageGroup>

      <PageGroup>
        <RowCard>
          <NavRow label="About Rift" value={Constants.expoConfig?.version ?? "?"} monoValue hint="Version, updates and what’s new" onPress={() => router.push("/about")} />
        </RowCard>
      </PageGroup>
    </SettingsPage>
  );
}

const useStyles = makeStyles((colors) => ({
  text: { flex: 1, gap: 2 },
  label: { ...font.label, color: colors.textBright },
  error: { paddingHorizontal: 20, paddingBottom: 12 },
  // the name: muted at rest; bright over an accent line while it is edited
  nameInput: {
    ...font.bodySmall,
    flex: 1,
    minWidth: 0,
    height: 36,
    paddingVertical: 0,
    paddingHorizontal: 0,
    color: colors.textMuted,
    textAlign: "right",
    borderBottomWidth: 1,
    borderBottomColor: "transparent",
  },
  nameEditing: { color: colors.textBright, borderBottomColor: colors.accent },
  nameUnder: { flexDirection: "row", alignItems: "center", gap: 12 },
  // under the label the name takes the row's width, from its start
  nameInputUnder: { textAlign: "left", height: undefined, minHeight: 36 },
  // the whole name at rest, on as many lines as it takes
  nameWrapped: { paddingVertical: 8 },
  // Text size: the row's own 20 pt margin on the left; the steps' 44 pt targets reach 8 pt from the right
  sizeRow: { minHeight: 52, flexDirection: "row", alignItems: "center", paddingLeft: 20, paddingRight: 8 },
  step: { minWidth: TOUCH, minHeight: TOUCH, borderRadius: radius.small, alignItems: "center", justifyContent: "center" },
  stepPressed: { backgroundColor: colors.surface },
  stepText: { ...font.labelSmall, color: colors.accent },
  stepOff: { color: colors.textMuted, opacity: 0.5 },
  zoom: { ...font.mono, color: colors.textMuted, minWidth: 40, textAlign: "center" },
}));
