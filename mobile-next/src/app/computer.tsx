import { useLocalSearchParams, useRouter } from "expo-router";
import { useState } from "react";
import { Text, View } from "react-native";
import { canOperate } from "@/fleet";
import { fleet, useApp } from "@/runtime";
import { pairedText } from "@/ui/connStatus";
import { osName } from "@/ui/format";
import { ErrorText } from "@/ui/Notice";
import { Button } from "@/ui/Button";
import { CardBox, Group, NavRow, SettingsPage, SwitchRow, ValueRow } from "@/ui/Rows";
import { PageHeader } from "@/ui/Screen";
import { placeWord, unpairFooter } from "@/ui/settingsText";
import { ui, makeStyles } from "@/ui/theme";
import { useHostNotifications } from "@/ui/useHostNotifications";
import { lastScreens } from "@/ui/useLastScreen";
import { useNow } from "@/ui/useNow";

/**
 * Settings › a computer (the Settings board): its system and when it was paired under the name,
 * where it is, what this phone may do, its theme, its alerts; Unpair as an outlined red button
 * (the New Portals board), what it means under it.
 */
export default function ComputerScreen() {
  const styles = useStyles();
  const router = useRouter();
  const { key } = useLocalSearchParams<{ key: string }>();
  const s = useApp();
  const host = s.hosts.find((h) => h.record.key === key);
  // the first tap arms Unpair, the second runs it
  const [armed, setArmed] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const notifications = useHostNotifications(key, setError);
  // the year of "paired 3 Nov" (left out for this year): a day is plenty
  const now = useNow(24 * 3_600_000);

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
  const operate = canOperate(host);
  const unpair = async () => {
    if (!armed) {
      setArmed(true);
      return;
    }
    setBusy(true);
    setError(null);
    try {
      await fleet.unpair(host.record.key);
      // its panes' last screens stay on the phone no longer
      void lastScreens.forget(host.record.key);
      if (router.canGoBack()) router.back();
      else router.replace("/");
    } catch {
      // the ComputerErrors board: the button back to "Unpair this computer", as the sentence says
      setArmed(false);
      setError("This phone could not remove the computer. Try Unpair again.");
    } finally {
      setBusy(false);
    }
  };
  return (
    <SettingsPage
      title={name}
      subtitle={[os ? osName(os) : null, pairedText(host.record.pairedAt, now)].filter(Boolean).join(" · ") || undefined}
      notice={error ? <ErrorText style={styles.error}>{error}</ErrorText> : undefined}
    >
      <Group title="This computer">
        <CardBox>
          {/* opens the Connection sheet, as a computer's All tabs header does: its paths and its speed */}
          <NavRow
            first
            label="Connection"
            value={placeWord(host.conn)}
            hint="Opens Connection"
            onPress={() => router.push({ pathname: "/connection", params: { key: host.record.key } })}
          />
          <ValueRow label="Access" value={operate ? "Can run commands" : "View only"} />
          {/* the theme it sends (Settings › Appearance chooses whether the app follows it) */}
          <NavRow
            label="Theme"
            value={host.theme?.name ?? "None sent yet"}
            hint="Opens Appearance"
            onPress={() => router.push("/appearance")}
          />
          <SwitchRow
            label="Notifications"
            detail="Finished, failed and questions"
            value={host.record.notifications !== false}
            disabled={notifications.saving || busy}
            onChange={notifications.change}
          />
        </CardBox>
      </Group>

      <View style={styles.unpair}>
        {/* destructive: the error red (palette.ts holds it to 4.5:1 on the page) */}
        <Button
          variant="destructive"
          label={busy ? "Unpairing…" : armed ? "Tap again to unpair" : "Unpair this computer"}
          accessibilityLabel={busy ? "Unpairing" : armed ? "Tap again to unpair" : `Unpair this computer, ${name}`}
          accessibilityHint={armed ? undefined : "Asks you to tap again"}
          disabled={busy}
          armed={armed && !busy}
          onPress={() => void unpair()}
        />
        <Text style={styles.footer}>{unpairFooter(armed, name, connected)}</Text>
      </View>
    </SettingsPage>
  );
}

const useStyles = makeStyles((colors) => ({
  // the ComputerErrors board: 12 pt under the header, 20 pt in (SaveError's place)
  error: { paddingTop: 12, paddingHorizontal: 20 },
  fill: { flex: 1, backgroundColor: colors.bg },
  emptyBox: { flex: 1, alignItems: "center", justifyContent: "center", paddingHorizontal: 40 },
  empty: { fontFamily: ui(600), color: colors.textBright, fontSize: 16, lineHeight: 21, textAlign: "center" },
  // the board: 24 pt under the card (the page's 18 pt gap and 6), the button 16 in, the note 8
  // under it, 24 in, 12.5
  unpair: { marginTop: 6, gap: 8, paddingHorizontal: 4 },
  footer: { fontFamily: ui(400), color: colors.textMuted, fontSize: 12.5, lineHeight: 18, paddingHorizontal: 8 },
}));
