import { useRouter } from "expo-router";
import { useState } from "react";
import { Linking, Text, View } from "react-native";
import { fleet, postSampleAlert, useAlertsAllowed, useApp } from "@/runtime";
import { NOTIFY_AFTER_CHOICES, type NotifyPolicy } from "@/stores";
import { ChoiceRow, NavRow, PageGroup, RowCard, Segmented, SettingsPage, SwitchRow } from "@/ui/Rows";
import { sampleAlerts, sampleHost } from "@/trySamples";
import { Button } from "@/ui/Button";
import { Icon } from "@/ui/Icon";
import { ErrorText } from "@/ui/Notice";
import { SaveError } from "@/ui/SaveError";
import { NO_ALERTS, NOTIFY_OFF, notifyExample, shortAfter } from "@/ui/settingsText";
import { Mark } from "@/ui/Splash";
import { font, radius, space, makeStyles, useColors } from "@/ui/theme";

const POLICIES: readonly { value: NotifyPolicy; label: string }[] = [
  { value: "off", label: "Nothing" },
  { value: "failures", label: "Failures" },
  { value: "all", label: "Everything" },
];

const AFTER = NOTIFY_AFTER_CHOICES.map((ms) => ({ value: String(ms), label: shortAfter(ms) }));

/** How an alert looks with the current choice, worded as the app posts it. */
function Example({ title, sub }: { title: string; sub: string }) {
  const styles = useStyles();
  return (
    <View style={styles.alert} accessible accessibilityRole="image" accessibilityLabel={`Example alert: ${title}. ${sub}`}>
      <Mark scale={0.5} />
      <View style={styles.words}>
        <Text style={styles.title} numberOfLines={1}>
          {title}
        </Text>
        <Text style={styles.sub} numberOfLines={1}>
          {sub}
        </Text>
      </View>
    </View>
  );
}

/**
 * Settings › Notifications: the commands this phone ran, which of the others alert and after how
 * long, the AI limits, whether an alert names its command (with an example of it), the alerts sent
 * while Rift is closed, and one test alert. While iOS shows none of Rift's alerts, a card says so first,
 * with the way to its settings, and the rest is dimmed (the HigNotifyNew board). A sample of every alert
 * and message is on Diagnostics (ui/TryIt.tsx).
 */
export default function NotificationsScreen() {
  const styles = useStyles();
  const router = useRouter();
  const s = useApp();
  const st = s.settings;
  const colors = useColors();
  const off = useAlertsAllowed() === false;
  const [notice, setNotice] = useState<string | null>(null);
  const test = () =>
    void postSampleAlert(sampleAlerts(sampleHost(s.hosts[0]?.record.name), st.showCommandInNotification)[0]!).then(
      (r) => setNotice(r === "denied" ? NOTIFY_OFF : r === "unsupported" ? NO_ALERTS : null),
      () => setNotice("The alert could not be shown."),
    );
  const example = notifyExample(s.hosts[0]?.record.name ?? null, st.showCommandInNotification);
  return (
    <SettingsPage title="Notifications" notice={<SaveError />} flush>
      {off ? (
        <View style={styles.off}>
          <View style={styles.offWords} accessible accessibilityRole="alert">
            <Icon name="bell" size={20} color={colors.warning} />
            <View style={styles.words}>
              <Text style={styles.offTitle}>Notifications Are Off</Text>
              <Text style={styles.sub}>iOS does not let Rift send alerts.</Text>
            </View>
          </View>
          <Button label="Open Settings" variant="primary" accessibilityHint="Opens Rift in the phone’s Settings" onPress={() => void Linking.openSettings()} />
        </View>
      ) : null}
      {/* dimmed, not disabled: a choice made now holds when alerts are back */}
      <View style={[styles.groups, off && styles.dim]}>
      <PageGroup>
        <RowCard>
          <SwitchRow label="Commands I ran here" value={st.notifyMyCommands} onChange={(v) => void fleet.updateSettings({ notifyMyCommands: v })} />
        </RowCard>
      </PageGroup>
      <PageGroup title="Other commands">
        <View accessibilityRole="radiogroup" accessibilityLabel="Notify for other commands">
          {POLICIES.map((p) => (
            <RowCard key={p.value}>
              <ChoiceRow label={p.label} selected={st.notifyPolicy === p.value} onSelect={() => void fleet.updateSettings({ notifyPolicy: p.value })} />
            </RowCard>
          ))}
        </View>
      </PageGroup>
      {st.notifyPolicy === "off" ? null : (
        <PageGroup title="Only if it ran longer than" bare>
          <Segmented
            label="Only if it ran longer than"
            options={AFTER}
            value={String(st.notifyAfterMs)}
            onChange={(v) => void fleet.updateSettings({ notifyAfterMs: Number(v) })}
          />
        </PageGroup>
      )}
      <PageGroup title="AI limits">
        <RowCard>
          <SwitchRow
            label="A limit reaches 90%"
            detail="Once for each limit, until it resets"
            value={st.notifyAiLimit}
            onChange={(v) => void fleet.updateSettings({ notifyAiLimit: v })}
          />
        </RowCard>
      </PageGroup>
      <View style={styles.shown}>
        <PageGroup title="Privacy">
          <RowCard>
            <SwitchRow
              label="Show the command"
              detail="In alerts and on the Lock Screen"
              value={st.showCommandInNotification}
              onChange={(v) => void fleet.updateSettings({ showCommandInNotification: v })}
            />
          </RowCard>
        </PageGroup>
        <Example {...example} />
      </View>
      <PageGroup>
        <RowCard>
          <NavRow label="Push alerts" detail="While Rift is closed" value={st.ntfyEnabled ? "On" : "Off"} onPress={() => router.push("/settings-ntfy")} />
        </RowCard>
      </PageGroup>
      <PageGroup>
        <RowCard>
          <NavRow label="Send a Test Alert" accent chevron={false} hint="Shows a sample alert on this phone" disabled={off} onPress={test} />
        </RowCard>
        {notice ? <ErrorText style={styles.notice}>{notice}</ErrorText> : null}
      </PageGroup>
      </View>
    </SettingsPage>
  );
}

const useStyles = makeStyles((colors) => ({
  groups: { gap: 24 },
  dim: { opacity: 0.5 },
  off: { gap: 12, padding: space.lg, borderRadius: radius.control, backgroundColor: colors.sheet },
  offWords: { flexDirection: "row", alignItems: "center", gap: 12 },
  offTitle: { ...font.name, color: colors.textBright },
  notice: { paddingHorizontal: space.lg },
  shown: { gap: space.lg },
  alert: { flexDirection: "row", alignItems: "center", gap: 12, padding: 12, borderRadius: radius.control, backgroundColor: colors.sheet },
  words: { flex: 1, minWidth: 0, gap: 2 },
  title: { ...font.labelSmall, color: colors.textBright },
  sub: { ...font.bodySmall, color: colors.textMuted },
}));
