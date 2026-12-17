import { useRouter } from "expo-router";
import { Text, View } from "react-native";
import { fleet, useApp } from "@/runtime";
import { NOTIFY_AFTER_CHOICES, type NotifyPolicy } from "@/stores";
import { ChoiceRow, NavRow, PageGroup, RowCard, Segmented, SettingsPage, SwitchRow } from "@/ui/Rows";
import { SaveError } from "@/ui/SaveError";
import { notifyExample, shortAfter } from "@/ui/settingsText";
import { Mark } from "@/ui/Splash";
import { font, radius, space, makeStyles } from "@/ui/theme";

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
 * long, whether an alert names its command (with an example of it), and the alerts sent while Rift
 * is closed.
 */
export default function NotificationsScreen() {
  const styles = useStyles();
  const router = useRouter();
  const s = useApp();
  const st = s.settings;
  const example = notifyExample(s.hosts[0]?.record.name ?? null, st.showCommandInNotification);
  return (
    <SettingsPage title="Notifications" notice={<SaveError />} flush>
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
      <View style={styles.shown}>
        <PageGroup>
          <RowCard>
            <SwitchRow
              label="Show the command"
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
    </SettingsPage>
  );
}

const useStyles = makeStyles((colors) => ({
  shown: { gap: space.lg },
  alert: { flexDirection: "row", alignItems: "center", gap: 12, padding: 12, borderRadius: radius.control, backgroundColor: colors.sheet },
  words: { flex: 1, minWidth: 0, gap: 2 },
  title: { ...font.labelSmall, color: colors.textBright },
  sub: { ...font.bodySmall, color: colors.textMuted },
}));
