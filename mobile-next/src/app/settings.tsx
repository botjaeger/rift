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
import { refusal } from "@/ui/connStatus";
import { appVersionText, spokenLabel } from "@/ui/format";
import { hostDot } from "@/ui/hostDot";
import { Icon } from "@/ui/Icon";
import { ErrorText } from "@/ui/Notice";
import { Button } from "@/ui/Button";
import { RefusedPill } from "@/ui/RefusedPill";
import { keptZoom, onKeptZoom, setKeptZoom, ZOOM_MAX, ZOOM_MIN, zoomPercent, zoomStep } from "@/paneView";
import { ChoiceRow, NavRow, PageGroup, Row, RowCard, RowGlyph, SettingsPage, SwitchRow, ValueRow } from "@/ui/Rows";
import { SaveError } from "@/ui/SaveError";
import { hostMeta, notifyExample, ntfySummary, shortAfter, updateLine } from "@/ui/settingsText";
import { CONTROL_FONT_SCALE, mono, radius, ui, makeStyles, useColors, useStacked } from "@/ui/theme";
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
  // at the accessibility text sizes the name goes under the label (the value rows' rule): beside it
  // "Name" broke mid-word
  const stacked = useStacked();
  const field = (
    <>
        <Text style={[styles.nameInput, styles.measure]} numberOfLines={1} onLayout={(e) => setWidth(e.nativeEvent.layout.width)} importantForAccessibility="no-hide-descendants" accessibilityElementsHidden>
          {shown || "Phone name"}
        </Text>
        {stacked && !editing ? (
          // at the accessibility sizes, at rest: the whole name, wrapped (a one-line field cut it; a
          // multiline one lost its label); a tap puts the field in its place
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
          placeholderTextColor={colors.textMuted}
          accessibilityLabel="This phone's name"
          accessibilityHint="Shown on your computers when this phone connects or runs a command"
          style={editing ? [styles.nameField, NAME_FIELD] : stacked ? [styles.nameInput, styles.nameInputUnder] : [styles.nameInput, { width: Math.min(NAME_MAX, Math.ceil(width) + 4) }]}
        />
        )}
        {editing ? null : (
          // the Computer page's Name row: a pencil (edits in place), never a › (that opens a page)
          <View style={styles.chevron} importantForAccessibility="no">
            <Icon name="edit" size={14} color={colors.textMuted} />
          </View>
        )}
    </>
  );
  return (
    <Pressable accessible={false} onPress={() => (input.current ? input.current.focus() : setEditing(true))}>
    <Row first>
      <View style={styles.text}>
        <Text style={styles.label}>Name</Text>
        {editing ? null : <Text style={styles.detail}>Computers show it in toasts and logs</Text>}
        {stacked ? <View style={styles.nameUnder}>{field}</View> : null}
      </View>
      {stacked ? null : field}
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
        first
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
        first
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

/**
 * This phone › Text size: the terminal's zoom every pane starts at, A− and A+ either side of it
 * as ⋯ › Text size shows them (MoreMenu.tsx: the same zoom, the same steps; a pinch changes it
 * too). Kept across runs (textZoom.ts).
 */
function TextSize() {
  const styles = useStyles();
  const [zoom, setZoom] = useState(keptZoom.value);
  useEffect(() => onKeptZoom(setZoom), []);
  const change = (z: number) => setZoom(setKeptZoom(z));
  return (
    <View
      accessible
      accessibilityRole="adjustable"
      accessibilityLabel="Text size"
      accessibilityValue={{ text: zoomPercent(zoom) }}
      accessibilityActions={[{ name: "increment" }, { name: "decrement" }]}
      onAccessibilityAction={(e) => change(zoomStep(zoom, e.nativeEvent.actionName === "increment" ? 1 : -1))}
    >
      <Row first>
        <View style={styles.text}>
          <Text style={styles.label}>Text size</Text>
        </View>
        <Pressable accessibilityRole="button" accessibilityLabel="Smaller text" disabled={zoom <= ZOOM_MIN} onPress={() => change(zoomStep(zoom, -1))} hitSlop={6} style={({ pressed }) => [styles.step, zoom <= ZOOM_MIN && styles.stepOff, pressed && styles.pressed]}>
          <Text style={styles.stepText} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>A−</Text>
        </Pressable>
        <Text style={styles.zoom} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>{zoomPercent(zoom)}</Text>
        <Pressable accessibilityRole="button" accessibilityLabel="Larger text" disabled={zoom >= ZOOM_MAX} onPress={() => change(zoomStep(zoom, 1))} hitSlop={6} style={({ pressed }) => [styles.step, zoom >= ZOOM_MAX && styles.stepOff, pressed && styles.pressed]}>
          <Text style={styles.stepText} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>A+</Text>
        </Pressable>
      </Row>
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

  return shown || reason ? (
    <RowCard>
      {shown ? (
        <SwitchRow first label="App lock" detail={bio} value={st.biometricLock} onChange={(v) => void setLock(v)} />
      ) : (
        <Row first>
          <View style={styles.text}>
            <Text style={styles.label}>App lock</Text>
            <Text style={styles.reason}>{reason}</Text>
          </View>
        </Row>
      )}
      {error ? (
        <Row>
          <ErrorText style={styles.flex1}>{error}</ErrorText>
        </Row>
      ) : null}
    </RowCard>
  ) : null;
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
      first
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
    <PageGroup title="About">
      <RowCard>
        <ValueRow first label="Version" value={text} />
      </RowCard>
      {updateChecks.enabled ? (
        <>
          <RowCard>
            <Row first>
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
          </RowCard>
          <RowCard>
            <SwitchRow
              first
              label="Check automatically"
              detail="At launch and every 15 minutes"
              value={autoUpdate}
              onChange={(v) => void fleet.updateSettings({ autoUpdate: v })}
            />
          </RowCard>
        </>
      ) : null}
      <RowCard>
        <NavRow first label="What’s new" hint="The changes in each version of the app" onPress={() => router.push("/changelog")} />
      </RowCard>
    </PageGroup>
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
      <PageGroup title="Computers">
        {s.hosts.map((h) => {
          // a refusal says its name in the red pill, whose tap opens Connection (the pane's top bar's)
          const refused = refusal(h.conn);
          return (
            <RowCard key={h.record.key}>
              <View style={styles.hostRow}>
                <View style={styles.hostMain}>
                  <NavRow
                    first
                    label={h.record.name}
                    detail={refused ? undefined : hostMeta({ conn: h.conn, viewOnly: !canOperate(h) })}
                    chevron={!refused}
                    accessibilityLabel={refused ? spokenLabel(h.record.name, "Can’t connect to it") : undefined}
                    hint="Opens its settings"
                    // the computer's dot, as on its All tabs header
                    leading={<View style={[styles.dot, { backgroundColor: colors[hostDot(h)] }]} />}
                    onPress={() => router.push({ pathname: "/computer", params: { key: h.record.key } })}
                  />
                </View>
                {refused ? (
                  <View style={styles.hostPill}>
                    <RefusedPill word={refused} name={h.record.name} onPress={() => router.push({ pathname: "/connection", params: { key: h.record.key } })} />
                  </View>
                ) : null}
              </View>
            </RowCard>
          );
        })}
        <RowCard>
          {/* the Computers page's action, in its words (Stitch top-bar-settings: "+ Add a computer") */}
          <NavRow
            first
            label="Add a computer"
            leading={<RowGlyph name="add" tint={colors.textBright} />}
            chevron={false}
            hint="Opens the camera to scan the code on your computer"
            onPress={() => router.push("/scan")}
          />
        </RowCard>
      </PageGroup>

      <PageGroup title="This phone">
        <RowCard>
          <DeviceName name={s.deviceName} />
        </RowCard>
        <RowCard>
          <TextSize />
        </RowCard>
        <RowCard>
          <NavRow
            first
            label="Appearance"
            value={appearanceLabel(st.appearance)}
            hint="Opens the theme choices"
            onPress={() => router.push("/appearance")}
          />
        </RowCard>
        <AppLock />
        <RowCard>
          <SwitchRow
            first
            label="Haptics"
            detail="A tick on a hold, a copy and a held key"
            value={st.haptics}
            onChange={(v) => void fleet.updateSettings({ haptics: v })}
          />
        </RowCard>
      </PageGroup>

      <PageGroup title="Notifications">
        <RowCard>
          <SwitchRow
            first
            label="Commands I ran from here"
            value={st.notifyMyCommands}
            onChange={(v) => void fleet.updateSettings({ notifyMyCommands: v })}
          />
        </RowCard>
        <RowCard>
          <OtherCommands value={st.notifyPolicy} onChange={(v) => void fleet.updateSettings({ notifyPolicy: v })} />
        </RowCard>
        {st.notifyPolicy !== "off" ? (
          <RowCard>
            <LongerThan value={st.notifyAfterMs} onChange={(ms) => void fleet.updateSettings({ notifyAfterMs: ms })} />
          </RowCard>
        ) : null}
        <RowCard>
          <SwitchRow
            first
            label="Show the command"
            detail={notifyExample(example, st.showCommandInNotification)}
            value={st.showCommandInNotification}
            onChange={(v) => void fleet.updateSettings({ showCommandInNotification: v })}
          />
        </RowCard>
        <RowCard>
          <NavRow
            first
            label="While the app is closed"
            detail="Alerts through the ntfy app"
            value={ntfySummary(st.ntfyEnabled)}
            onPress={() => router.push("/settings-ntfy")}
          />
        </RowCard>
      </PageGroup>

      <PageGroup title="Running commands">
        <RowCard>
          <SwitchRow
            first
            label="Ask before running"
            detail="Shows the command first. ⌃C always sends at once."
            value={st.askBeforeRun}
            onChange={(v) => void fleet.updateSettings({ askBeforeRun: v })}
          />
        </RowCard>
        <RowCard>
          <ConfirmWithLock />
        </RowCard>
      </PageGroup>

      <PageGroup title="Panes">
        <RowCard>
          <NavRow
            first
            label="Keys"
            monoValue
            value={st.keySets.shell.map((id) => controlKey(id)?.label ?? id).join(" ") || "None"}
            hint="Choose and order the keys of each key set: Shell, Agent, Full screen"
            onPress={() => router.push("/control-keys")}
          />
        </RowCard>
        <RowCard>
          {/* the Edit row sheet's switch, the same words (control-keys.tsx) */}
          <SwitchRow
            first
            label="Key row with the keyboard closed"
            detail="Over the keyboard it always shows: fn opens every key."
            value={st.keyRowClosed}
            onChange={(v) => void fleet.updateSettings({ keyRowClosed: v })}
          />
        </RowCard>
      </PageGroup>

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
  // a computer's row with its refusal's pill at the right, 12 pt in (Computers' Try again)
  hostRow: { flexDirection: "row", alignItems: "center" },
  hostMain: { flex: 1, minWidth: 0 },
  hostPill: { marginRight: 12 },
  // the Computer page's name (Stitch top-bar-computer): Geist 15 medium in the bright text
  nameInput: {
    fontFamily: ui(500),
    minHeight: 44,
    paddingVertical: 0,
    paddingHorizontal: 0,
    color: colors.textBright,
    fontSize: 15,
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
  // Text size's steps, as ⋯ › Text size draws them (MoreMenu.tsx `step`), on the row's card
  step: { width: 44, height: 28, borderRadius: 14, backgroundColor: colors.raised, alignItems: "center", justifyContent: "center" },
  stepOff: { opacity: 0.4 },
  stepText: { fontFamily: ui(600), color: colors.textBright, fontSize: 13 },
  pressed: { opacity: 0.7 },
  zoom: { fontFamily: mono, color: colors.textSoft, fontSize: 14, minWidth: 44, textAlign: "center" },
  chevron: { width: 14, alignItems: "center" },
  nameUnder: { flexDirection: "row", alignItems: "center", gap: 8 },
  // under the label the name takes the row's width, from its start
  nameInputUnder: { flex: 1, minWidth: 0, textAlign: "left" },
  // the whole name at rest, on as many lines as it takes
  nameWrapped: { paddingVertical: 11, lineHeight: 22 },
}));
