import Constants from "expo-constants";
import * as Updates from "expo-updates";
import { useRouter } from "expo-router";
import { useEffect, useRef, useState } from "react";
import { Platform, Pressable, Text, TextInput, View, type TextInputInstance } from "react-native";
import { controlKey } from "@/controlKeys";
import { canOperate } from "@/fleet";
import { authenticate, biometricSupport, fleet, updateChecks, useApp, useUpdateChecks, type BiometricSupport } from "@/runtime";
import { MAX_DEVICE_NAME, NOTIFY_AFTER_CHOICES, type NotifyPolicy } from "@/stores";
import { APP_UPDATE } from "@/release";
import { appearanceLabel } from "@/appearance";
import { appVersionText } from "@/ui/format";
import { hostDot } from "@/ui/hostDot";
import { Icon } from "@/ui/Icon";
import { ErrorText } from "@/ui/Notice";
import { Button } from "@/ui/Button";
import { CardBox, CHEVRON, ChoiceRow, Group, NavRow, Row, SettingsPage, SwitchRow, ValueRow } from "@/ui/Rows";
import { SaveError } from "@/ui/SaveError";
import { hostMeta, notifyExample, ntfySummary, shortAfter, updateLine } from "@/ui/settingsText";
import { mono, radius, ui, makeStyles, useColors } from "@/ui/theme";
import { useNow } from "@/ui/useNow";
import { useActionScope } from "@/ui/useActionScope";

const POLICIES: { value: NotifyPolicy; label: string }[] = [
  { value: "off", label: "Nothing" },
  { value: "failures", label: "Failures" },
  { value: "all", label: "Everything" },
];

const NAME_START = { start: 0, end: 0 };

/** The Name field (a TextInput). */
type NameField = TextInputInstance;

/** The widest the Name value grows to (pt): a longer name scrolls in it. */
const NAME_MAX = 150;

/** The field while renaming (the SettingsName board): 190 × 38. */
const NAME_FIELD = { width: 190, height: 38 };

/**
 * This phone's Name. Shown (the Settings board): its line under the label, the name in JetBrains
 * Mono 14 right-aligned and as wide as it, and a ›; a tap anywhere in the row edits it. Renaming
 * (the SettingsName board): the label alone and a 190 × 38 field ringed in the accent. Saved when
 * it loses focus or on done.
 */
function DeviceName({ name }: { name: string }) {
  const colors = useColors();
  const styles = useStyles();
  const input = useRef<NameField>(null);
  // the name's own width, measured by an unseen copy: the field hugs it
  const [width, setWidth] = useState(0);
  // The text being edited; null shows the saved name (which a load or another rename may change).
  const [draft, setDraft] = useState<string | null>(null);
  // a name wider than the field shows its start, not its scrolled end, until it is edited
  const [editing, setEditing] = useState(false);
  const save = async () => {
    if (draft === null) return;
    if (await fleet.updateSettings({ deviceName: draft })) {
      setDraft((current) => current === draft ? null : current);
    }
  };
  const shown = draft ?? name;
  return (
    <Pressable accessible={false} onPress={() => input.current?.focus()}>
    <Row first>
      <View style={styles.text}>
        <Text style={styles.label}>Name</Text>
        {editing ? null : <Text style={styles.detail}>Computers show it in toasts and logs</Text>}
      </View>
      <Text style={[styles.nameInput, styles.measure]} numberOfLines={1} onLayout={(e) => setWidth(e.nativeEvent.layout.width)} importantForAccessibility="no-hide-descendants" accessibilityElementsHidden>
        {shown || "Phone name"}
      </Text>
      <TextInput
        ref={input}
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
        placeholderTextColor={colors.textMuted}
        accessibilityLabel="This phone's name"
        accessibilityHint="Shown on your computers when this phone connects or runs a command"
        style={editing ? [styles.nameField, NAME_FIELD] : [styles.nameInput, { width: Math.min(NAME_MAX, Math.ceil(width) + 4) }]}
      />
      {editing ? null : (
        <View style={styles.chevron} importantForAccessibility="no">
          <Icon name="forward" size={CHEVRON} color={colors.textMuted} />
        </View>
      )}
    </Row>
    </Pressable>
  );
}

/** "Only if it ran longer than [30 s ›]": the choices open under it. */
function LongerThan({ value, onChange }: { value: number; onChange: (ms: number) => void }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <NavRow
        label="Only if it ran longer than"
        value={shortAfter(value)}
        expanded={open}
        // open, the row keeps its value and drops the › (the SettingsNotifyDuration board)
        chevron={!open}
        hint="Shows the choices"
        onPress={() => setOpen((o) => !o)}
      />
      {open ? (
        <View accessibilityRole="radiogroup" accessibilityLabel="Only if it ran longer than">
          {NOTIFY_AFTER_CHOICES.map((ms) => (
            <ChoiceRow
              key={ms}
              label={shortAfter(ms)}
              selected={value === ms}
              onSelect={() => {
                onChange(ms);
                setOpen(false);
              }}
            />
          ))}
        </View>
      ) : null}
    </>
  );
}

/** "Other commands [Failures ›]": the choices open under it. */
function OtherCommands({ value, onChange }: { value: NotifyPolicy; onChange: (v: NotifyPolicy) => void }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <NavRow
        label="Other commands"
        value={POLICIES.find((p) => p.value === value)?.label}
        expanded={open}
        // open, the row keeps its value and drops the › (the SettingsNotifyPolicy board)
        chevron={!open}
        hint="Shows the choices"
        onPress={() => setOpen((o) => !o)}
      />
      {open ? (
        <View accessibilityRole="radiogroup" accessibilityLabel="Notify for other commands">
          {POLICIES.map((p) => (
            <ChoiceRow
              key={p.value}
              label={p.label}
              selected={value === p.value}
              onSelect={() => {
                onChange(p.value);
                setOpen(false);
              }}
            />
          ))}
        </View>
      ) : null}
    </>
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
    support,
    // a lock that is on stays switchable when the biometrics went away, so it can be turned off
    shown: available || locked,
    // the reason, once known, when there is no lock to offer
    reason: support && !available ? support.reason : null,
    // "Require Face ID" → "Face ID"
    bio: support?.label?.replace(/^Require /, "") ?? (Platform.OS === "ios" ? "Face ID or Touch ID" : "face unlock or fingerprint"),
  };
}

/** This phone's App lock row (hidden without biometrics while off, with the reason). */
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

  return (
    <>
      {shown ? (
        <SwitchRow label="App lock" detail={bio} value={st.biometricLock} onChange={(v) => void setLock(v)} />
      ) : reason ? (
        <Row>
          <View style={styles.text}>
            <Text style={styles.label}>App lock</Text>
            <Text style={styles.reason}>{reason}</Text>
          </View>
        </Row>
      ) : null}
      {error ? (
        <Row>
          <ErrorText style={styles.flex1}>{error}</ErrorText>
        </Row>
      ) : null}
    </>
  );
}

/**
 * Running commands › Confirm with Face ID: needs the lock (without biometrics there is nothing to
 * confirm with). Off while it cannot apply, which is what runs (needsAuthBeforeRun).
 */
function ConfirmWithLock() {
  const s = useApp();
  const st = s.settings;
  const { bio } = useBiometrics(st.biometricLock);
  // Only where a command is shown before it runs: with the lock and Ask before running on. Without
  // biometrics the lock is off, so it stays, dimmed, saying what it needs (the SettingsNoBiometrics board).
  const runReady = st.biometricLock && st.askBeforeRun;
  return (
    <SwitchRow
      label={`Confirm with ${bio}`}
      detail={runReady ? "Before a confirmed command runs" : "Needs App lock and Ask before running"}
      value={runReady && st.authBeforeRun}
      disabled={!runReady}
      onChange={(v) => void fleet.updateSettings({ authBeforeRun: v })}
    />
  );
}

/**
 * The build's version and the over-the-air update it runs, the update checks (automatic, and
 * Check now) and the release notes; a downloaded update applies on restart.
 */
function About({ autoUpdate }: { autoUpdate: boolean }) {
  const styles = useStyles();
  const router = useRouter();
  const { currentlyRunning, isUpdatePending } = Updates.useUpdates();
  const check = useUpdateChecks();
  const now = useNow(5000, check.state === "none");
  const text = appVersionText(Constants.expoConfig?.version ?? "?", {
    enabled: Updates.isEnabled,
    embedded: currentlyRunning.isEmbeddedLaunch,
    createdAt: currentlyRunning.createdAt ?? null,
    update: APP_UPDATE,
  });
  const checking = check.state === "checking";
  const line = updateLine(check, isUpdatePending, now);
  return (
    <Group title="About">
      <CardBox>
        <ValueRow first label="Version" value={text} />
        {updateChecks.enabled ? (
          <>
            <Row>
              <View style={styles.text}>
                <Text style={styles.label}>Updates</Text>
                <Text style={[styles.detail, line.fresh && styles.fresh, line.failed && styles.failed]} accessibilityLiveRegion="polite">
                  {line.text}
                </Text>
              </View>
              {isUpdatePending ? (
                <Button
                  label="Restart now"
                  variant="primary"
                  size="small"
                  accessibilityHint="Restarts the app on the downloaded update"
                  onPress={() => void Updates.reloadAsync()}
                />
              ) : check.state === "downloaded" ? null : (
                <Button
                  label={checking ? "Checking…" : "Check now"}
                  size="small"
                  disabled={checking}
                  accessibilityHint="Looks for an update and downloads it"
                  onPress={() => void updateChecks.run()}
                />
              )}
            </Row>
            <SwitchRow
              label="Check automatically"
              detail="At launch and every 15 minutes"
              value={autoUpdate}
              onChange={(v) => void fleet.updateSettings({ autoUpdate: v })}
            />
          </>
        ) : null}
        <NavRow label="What’s new" hint="The changes in each version of the app" onPress={() => router.push("/changelog")} />
      </CardBox>
    </Group>
  );
}

/**
 * Settings (the Settings board), sorted by what people look for: the computers, this phone (its
 * name, Appearance, App lock), notifications, running commands, panes, about.
 */
export default function SettingsScreen() {
  const colors = useColors();
  const styles = useStyles();
  const router = useRouter();
  const s = useApp();
  const st = s.settings;
  const example = s.hosts[0]?.record.name ?? "studio-mac";
  return (
    <SettingsPage title="Settings" notice={<SaveError />}>
      <Group title="Computers">
        <CardBox>
          {s.hosts.map((h, i) => (
            <NavRow
              key={h.record.key}
              first={i === 0}
              label={h.record.name}
              detail={hostMeta({ conn: h.conn, viewOnly: !canOperate(h) })}
              hint="Opens its settings"
              // the computer's dot, as on its All tabs header
              leading={<View style={[styles.dot, { backgroundColor: colors[hostDot(h)] }]} />}
              onPress={() => router.push({ pathname: "/computer", params: { key: h.record.key } })}
            />
          ))}
          <NavRow
            first={s.hosts.length === 0}
            // the board's words: "+ Pair a computer" in the accent, no tile and no ›
            label="+ Pair a computer"
            accessibilityLabel="Pair a computer"
            accent
            chevron={false}
            hint="Opens the camera to scan a code"
            onPress={() => router.push("/scan")}
          />
        </CardBox>
      </Group>

      <Group title="This phone">
        <CardBox>
          <DeviceName name={s.deviceName} />
          <NavRow
            label="Appearance"
            value={appearanceLabel(st.appearance)}
            hint="Opens the theme choices"
            onPress={() => router.push("/appearance")}
          />
          <AppLock />
        </CardBox>
      </Group>

      <Group title="Notifications">
        <CardBox>
          <SwitchRow
            first
            label="Commands I ran from here"
            value={st.notifyMyCommands}
            onChange={(v) => void fleet.updateSettings({ notifyMyCommands: v })}
          />
          <OtherCommands value={st.notifyPolicy} onChange={(v) => void fleet.updateSettings({ notifyPolicy: v })} />
          {st.notifyPolicy !== "off" ? (
            <LongerThan value={st.notifyAfterMs} onChange={(ms) => void fleet.updateSettings({ notifyAfterMs: ms })} />
          ) : null}
          <SwitchRow
            label="Show the command"
            detail={notifyExample(example, st.showCommandInNotification)}
            value={st.showCommandInNotification}
            onChange={(v) => void fleet.updateSettings({ showCommandInNotification: v })}
          />
          <NavRow
            label="While the app is closed"
            detail="Alerts through the ntfy app"
            value={ntfySummary(st.ntfyEnabled)}
            onPress={() => router.push("/settings-ntfy")}
          />
        </CardBox>
      </Group>

      <Group title="Running commands">
        <CardBox>
          <SwitchRow
            first
            label="Ask before running"
            detail="Shows the command first. ⌃C always sends at once."
            value={st.askBeforeRun}
            onChange={(v) => void fleet.updateSettings({ askBeforeRun: v })}
          />
          <ConfirmWithLock />
        </CardBox>
      </Group>

      <Group title="Panes">
        <CardBox>
          <SwitchRow
            first
            label="Wrap long lines"
            detail="Off: wide output scrolls sideways"
            value={st.wrapLines}
            onChange={(v) => void fleet.updateSettings({ wrapLines: v })}
          />
          <NavRow
            label="Keys"
            monoValue
            value={st.keySets.shell.map((id) => controlKey(id)?.label ?? id).join(" ") || "None"}
            hint="Choose and order the keys of each key set: Shell, Agent, Full screen"
            onPress={() => router.push("/control-keys")}
          />
        </CardBox>
      </Group>

      <About autoUpdate={st.autoUpdate} />
    </SettingsPage>
  );
}

const useStyles = makeStyles((colors) => ({
  flex1: { flex: 1 },
  text: { flex: 1, gap: 2 },
  // the list row's label and line (Rows.tsx)
  label: { fontFamily: ui(400), color: colors.textBright, fontSize: 15, lineHeight: 20 },
  detail: { fontFamily: ui(400), color: colors.textMuted, fontSize: 13, lineHeight: 17 },
  fresh: { color: colors.success },
  failed: { color: colors.error },
  reason: { fontFamily: ui(400), flex: 1, color: colors.textMuted, fontSize: 13, lineHeight: 17 },
  dot: { width: 8, height: 8, borderRadius: 4 },
  // the board's name: JetBrains Mono 14 in the softer text
  nameInput: {
    fontFamily: mono,
    minHeight: 44,
    paddingVertical: 0,
    paddingHorizontal: 0,
    color: colors.textSoft,
    fontSize: 14,
    textAlign: "right",
  },
  // `.field.focus` at 190 × 38: the card's ground, the accent's line, Geist 14.5 in the bright text
  nameField: {
    fontFamily: ui(400),
    paddingVertical: 0,
    paddingHorizontal: 12,
    borderRadius: radius.field,
    borderWidth: 1,
    borderColor: colors.accent,
    backgroundColor: colors.surface,
    color: colors.textBright,
    fontSize: 14.5,
    textAlign: "left",
  },
  measure: { position: "absolute", opacity: 0, minHeight: 0, right: 0, maxWidth: NAME_MAX },
  chevron: { width: 14, alignItems: "center" },
}));
