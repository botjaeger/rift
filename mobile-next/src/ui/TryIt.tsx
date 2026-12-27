import { useEffect, useRef, useState } from "react";
import { Pressable, Text, View } from "react-native";
import { copied } from "@/haptics";
import { postSampleAlert } from "@/runtime";
import { MESSAGE_SAMPLE_MS, sampleAlerts, sampleMessages, type SampleMessageId } from "@/trySamples";
import { Message } from "./Home";
import { Icon, type IconName } from "./Icon";
import { ErrorText, Note } from "./Notice";
import { ReconnectBanner } from "./PaneLoading";
import { PageGroup } from "./Rows";
import { NO_ALERTS, NOTIFY_OFF } from "./settingsText";
import { TEXT_FONT_SCALE, font, radius, space, makeStyles, useColors } from "./theme";
import { useNow } from "./useNow";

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
      <Text style={styles.tileText} numberOfLines={1} adjustsFontSizeToFit minimumFontScale={0.7} maxFontSizeMultiplier={TEXT_FONT_SCALE}>
        {label}
      </Text>
    </Pressable>
  );
}

const noop = () => {};

/**
 * The samples on Diagnostics: each alert, posted on this phone as the real one (its words, its buttons),
 * and of each message the app shows, in place for a few seconds; and the haptic. None reaches a
 * computer, and an alert's tap or button answers nothing: they work with no computer paired.
 */
export function TryIt({ host, showCommand }: { host: string; showCommand: boolean }) {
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
                  (r) => setNotice(r === "denied" ? NOTIFY_OFF : r === "unsupported" ? NO_ALERTS : null),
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
          {shown === "offline" ? <Message title={messages.offline.title} text={messages.offline.text} action="Try Again" onPress={noop} /> : null}
          {shown === "reconnecting" ? <ReconnectBanner banner={messages.reconnecting} onPress={noop} onTry={noop} /> : null}
          {shown === null ? <Note>Tap a message to see it here.</Note> : null}
        </View>
      </PageGroup>
    </>
  );
}

const useStyles = makeStyles((colors) => ({
  grid: { flexDirection: "row", flexWrap: "wrap", justifyContent: "space-between", rowGap: space.sm },
  tile: { width: "48.5%", minHeight: 72, gap: 8, padding: 12, borderRadius: radius.control, backgroundColor: colors.surface, alignItems: "flex-start" },
  tileText: { ...font.labelSmall, color: colors.textBright },
  pressed: { opacity: 0.7 },
  preview: { minHeight: 96, marginTop: space.sm, padding: space.md, borderRadius: radius.control, backgroundColor: colors.bg, borderWidth: 1, borderColor: colors.hairline, justifyContent: "center" },
}));
