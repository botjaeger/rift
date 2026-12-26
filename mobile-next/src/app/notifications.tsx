import { useRouter } from "expo-router";
import { useEffect, useRef, useState } from "react";
import { Pressable, Text, View } from "react-native";
import { copied } from "@/haptics";
import { fleet, postSampleAlert, useApp } from "@/runtime";
import { NOTIFY_AFTER_CHOICES, type NotifyPolicy } from "@/stores";
import { ChoiceRow, NavRow, PageGroup, RowCard, Segmented, SettingsPage, SwitchRow } from "@/ui/Rows";
import { MESSAGE_SAMPLE_MS, sampleAlerts, sampleHost, sampleMessages, type SampleMessageId } from "@/trySamples";
import { Message } from "@/ui/Home";
import { Icon, type IconName } from "@/ui/Icon";
import { ErrorText, Note } from "@/ui/Notice";
import { ReconnectBanner } from "@/ui/PaneLoading";
import { SaveError } from "@/ui/SaveError";
import { notifyExample, shortAfter } from "@/ui/settingsText";
import { Mark } from "@/ui/Splash";
import { useNow } from "@/ui/useNow";
import { CONTROL_FONT_SCALE, font, radius, space, makeStyles, useColors } from "@/ui/theme";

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

const MESSAGES: readonly { id: SampleMessageId; label: string; icon: IconName }[] = [
  { id: "sendFailed", label: "Send failed", icon: "warning" },
  { id: "offline", label: "Offline", icon: "computer" },
  { id: "reconnecting", label: "Reconnecting", icon: "rerun" },
];

/** A square tile: its icon over its words (the TileMenu's tile, two to a row across the page). */
function Tile({ icon, label, hint, onPress }: { icon: IconName; label: string; hint: string; onPress: () => void }) {
  const colors = useColors();
  const styles = useStyles();
  return (
    <Pressable accessibilityRole="button" accessibilityLabel={label} accessibilityHint={hint} onPress={onPress} style={({ pressed }) => [styles.tile, pressed && styles.pressed]}>
      <Icon name={icon} size={20} color={colors.textBright} />
      <Text style={styles.tileText} numberOfLines={1} adjustsFontSizeToFit minimumFontScale={0.7} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
        {label}
      </Text>
    </Pressable>
  );
}

const noop = () => {};

/**
 * Try it: a sample of each alert, posted on this phone as the real one (its words, its buttons),
 * and of each message the app shows, in place for a few seconds; and the haptic. None reaches a
 * computer, and an alert's tap or button answers nothing: they work with no computer paired.
 */
function TryIt({ host, showCommand }: { host: string; showCommand: boolean }) {
  const styles = useStyles();
  const [shown, setShown] = useState<SampleMessageId | null>(null);
  const now = useNow(60_000);
  const [notice, setNotice] = useState<string | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  useEffect(() => () => void (timer.current && clearTimeout(timer.current)), []);
  const show = (id: SampleMessageId) => {
    if (timer.current) clearTimeout(timer.current);
    setShown(id);
    timer.current = setTimeout(() => setShown(null), MESSAGE_SAMPLE_MS);
  };
  const messages = sampleMessages(host, now);
  return (
    <>
      <PageGroup title="Try an alert" bare footer="Shown as it comes from a computer. Its buttons answer nothing.">
        <View style={styles.grid}>
          {sampleAlerts(host, showCommand).map((a) => (
            <Tile
              key={a.id}
              icon={a.icon}
              label={a.label}
              hint="Shows a sample alert"
              onPress={() =>
                void postSampleAlert(a).then(
                  (r) => setNotice(r === "denied" ? "Notifications are off for Rift. Turn them on in the Settings app." : r === "unsupported" ? "This device shows no alerts." : null),
                  () => setNotice("The alert could not be shown."),
                )
              }
            />
          ))}
        </View>
        {notice ? <ErrorText>{notice}</ErrorText> : null}
      </PageGroup>
      <PageGroup title="Try a message" bare>
        <View style={styles.grid}>
          {MESSAGES.map((m) => (
            <Tile key={m.id} icon={m.icon} label={m.label} hint="Shows the message here for a few seconds" onPress={() => show(m.id)} />
          ))}
          <Tile icon="sparkle" label="Haptic" hint="A tap you feel, as when text is copied" onPress={copied} />
        </View>
        <View style={styles.preview}>
          {shown === "sendFailed" ? <ErrorText>{messages.sendFailed}</ErrorText> : null}
          {shown === "offline" ? <Message title={messages.offline.title} text={messages.offline.text} action="Try again" onPress={noop} /> : null}
          {shown === "reconnecting" ? <ReconnectBanner banner={messages.reconnecting} onPress={noop} onTry={noop} /> : null}
          {shown === null ? <Note>Tap a message to see it here.</Note> : null}
        </View>
      </PageGroup>
    </>
  );
}

/**
 * Settings › Notifications: the commands this phone ran, which of the others alert and after how
 * long, the AI limits, whether an alert names its command (with an example of it), and the alerts sent while Rift
 * is closed, and Try it: a sample of each.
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
      <TryIt host={sampleHost(s.hosts[0]?.record.name)} showCommand={st.showCommandInNotification} />
    </SettingsPage>
  );
}

const useStyles = makeStyles((colors) => ({
  shown: { gap: space.lg },
  alert: { flexDirection: "row", alignItems: "center", gap: 12, padding: 12, borderRadius: radius.control, backgroundColor: colors.sheet },
  words: { flex: 1, minWidth: 0, gap: 2 },
  title: { ...font.labelSmall, color: colors.textBright },
  sub: { ...font.bodySmall, color: colors.textMuted },
  grid: { flexDirection: "row", flexWrap: "wrap", justifyContent: "space-between", rowGap: space.sm },
  tile: { width: "48.5%", minHeight: 72, gap: 8, padding: 12, borderRadius: radius.control, backgroundColor: colors.surface, alignItems: "flex-start" },
  tileText: { ...font.labelSmall, color: colors.textBright },
  pressed: { opacity: 0.7 },
  preview: { minHeight: 96, marginTop: space.sm, padding: space.md, borderRadius: radius.control, backgroundColor: colors.bg, borderWidth: 1, borderColor: colors.hairline, justifyContent: "center" },
}));
