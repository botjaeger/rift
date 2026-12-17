import { useLocalSearchParams, useNavigation, useRouter } from "expo-router";
import { Pressable, Text, View } from "react-native";
import { connectedLine, needsYouCount, switchTarget } from "@/computers";
import { needYou } from "@/ui/needYou";
import type { HostView } from "@/fleet";
import { fleet, useApp } from "@/runtime";
import { replacedPairing } from "@/stores";
import { Button } from "@/ui/Button";
import { hostLine, lastSeenAt, refusal, updating } from "@/ui/connStatus";
import { RefusedPill } from "@/ui/RefusedPill";
import { spokenLabel } from "@/ui/format";
import { hostDot } from "@/ui/hostDot";
import { hostPanes } from "@/ui/hostPanes";
import { Icon } from "@/ui/Icon";
import { openOnTop } from "@/ui/openOnTop";
import { AddComputerRow, HostRow } from "@/ui/HostRow";
import { Note } from "@/ui/Notice";
import { CHEVRON, PageGroup, RowCard, RowGlyph, SettingsPage } from "@/ui/Rows";
import { onlineFirst } from "@/ui/settingsText";
import { CONTROL_FONT_SCALE, font, makeStyles, useColors, useStacked } from "@/ui/theme";
import { useNow } from "@/ui/useNow";

/**
 * Computers: Add a computer, then every paired one. Opened from a pane or Home it switches: each
 * with how it is reached, its round trip and tabs and what needs you, the one on screen (`key`)
 * with a ✓; a tap goes to that computer's last pane (src/computers.ts), from Home to its tabs there, a long press (or the screen
 * reader's action) opens its page, and one that cannot be reached has its Try again. From Settings
 * (`manage`) it is the rest of that list: each opens its page.
 */
export default function ComputersPage() {
  const router = useRouter();
  const navigation = useNavigation();
  const s = useApp();
  const { key, manage, from } = useLocalSearchParams<{ key?: string; manage?: string; from?: string }>();
  const now = useNow(s.hosts.some((h) => h.conn.status === "closed" && h.conn.retryAt !== null) ? 1000 : 30_000);
  const records = s.hosts.map((h) => h.record);

  const fromHome = from === "home";
  const switchTo = (h: HostView) => {
    const pane = switchTarget(h.windows, h.topology, hostPanes.get(h.record.key));
    // opened over that very pane: back to it, not a second copy of it
    const routes = navigation.getState()?.routes ?? [];
    const below = routes[routes.length - 2] as { name?: string; params?: { key?: string; id?: string } } | undefined;
    if (below?.name === "host/[key]/pane/[id]" && below.params?.key === h.record.key && (pane === null || below.params?.id === String(pane))) {
      router.back();
      return;
    }
    // opened from Home, which lists one computer's tabs: back there with this one's
    if (fromHome) {
      void fleet.setLastView({ host: h.record.key, pane });
      router.back();
      return;
    }
    if (pane === null) openOnTop(router, { pathname: "/host/[key]", params: { key: h.record.key } });
    else openOnTop(router, { pathname: "/host/[key]/pane/[id]", params: { key: h.record.key, id: String(pane) } });
  };
  const settings = (h: HostView) => router.push({ pathname: "/computer", params: { key: h.record.key } });

  return (
    <SettingsPage title="Computers" flush>
      <PageGroup>
        <AddComputerRow />
        {manage
          ? onlineFirst(s.hosts).map((h) => <HostRow key={h.record.key} host={h} />)
          : s.hosts.map((h) => (
              <ComputerRow
                key={h.record.key}
                host={h}
                current={h.record.key === key}
                fromHome={fromHome}
                now={now}
                replaced={replacedPairing(h.record, records)}
                onPress={() => switchTo(h)}
                onSettings={() => settings(h)}
                onConnection={() => router.push({ pathname: "/connection", params: { key: h.record.key } })}
              />
            ))}
      </PageGroup>
      {s.hosts.length === 0 ? <Note>No computer is paired yet. Add one with the code Rift shows under Settings › Remote access › Pair a phone.</Note> : null}
    </SettingsPage>
  );
}

/** One computer: its icon in its state's colour, its name and what needs you, its line, ✓ when on screen, else ›. */
function ComputerRow({
  host: h,
  current,
  fromHome,
  now,
  replaced,
  onPress,
  onSettings,
  onConnection,
}: {
  host: HostView;
  current: boolean;
  fromHome: boolean;
  now: number;
  replaced: boolean;
  onPress: () => void;
  onSettings: () => void;
  onConnection: () => void;
}) {
  const colors = useColors();
  const styles = useStyles();
  const stacked = useStacked();
  const online = h.conn.status === "open";
  const tabs = online ? h.windows.reduce((n, w) => n + w.tabs.length, 0) : null;
  const line = online && tabs !== null ? { text: connectedLine(h.conn, tabs), retry: false } : hostLine(h.conn, now, tabs, lastSeenAt(h), replaced);
  // a refusal: its name in the red pill, whose tap opens Connection (trying again never answers it)
  const refused = refusal(h.conn);
  const retry = !online && !updating(h.conn) && line.retry && refused === null;
  const needs = online ? needsYouCount(h.windows) : 0;
  return (
    <RowCard selected={current}>
      <View key={stacked ? "stacked" : "row"} style={[styles.row, stacked && styles.rowStacked]}>
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={spokenLabel(h.record.name, needs > 0 && needYou(needs), line.text, current && "on screen")}
          accessibilityHint={fromHome ? "Shows its tabs. Hold for its settings" : "Opens its last pane. Hold for its settings"}
          accessibilityActions={[{ name: "settings", label: "Computer settings" }]}
          onAccessibilityAction={(e) => e.nativeEvent.actionName === "settings" && onSettings()}
          onPress={onPress}
          onLongPress={onSettings}
          style={({ pressed }) => [styles.main, pressed && styles.pressed]}
        >
          <RowGlyph name="computer" tint={colors[hostDot(h)]} />
          <View style={styles.text}>
            <View style={styles.nameLine}>
              <Text style={styles.name} numberOfLines={1}>
                {h.record.name}
              </Text>
              {needs > 0 ? (
                <Text style={styles.needs} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
                  {needYou(needs)}
                </Text>
              ) : null}
            </View>
            <Text style={styles.line} numberOfLines={stacked ? undefined : 1}>
              {line.text}
            </Text>
          </View>
          {current ? <Icon name="check" size={20} color={colors.accent} /> : retry || refused ? null : <Icon name="forward" size={CHEVRON} color={colors.textMuted} />}
        </Pressable>
        {retry ? (
          <Button
            label="Try again"
            size="small"
            variant="text"
            accessibilityLabel={`Try again to reach ${h.record.name}`}
            onPress={() => fleet.retry(h.record.key)}
            style={stacked ? styles.retryUnder : styles.retry}
          />
        ) : refused ? (
          <View style={stacked ? styles.retryUnder : styles.retry}>
            <RefusedPill word={refused} name={h.record.name} onPress={onConnection} />
          </View>
        ) : null}
      </View>
    </RowCard>
  );
}

const useStyles = makeStyles((colors) => ({
  row: { flexDirection: "row", alignItems: "center" },
  rowStacked: { flexDirection: "column", alignItems: "stretch" },
  main: { flex: 1, minHeight: 52, flexDirection: "row", alignItems: "center", gap: 12, paddingHorizontal: 20, paddingVertical: 8 },
  pressed: { backgroundColor: colors.surface },
  text: { flex: 1, minWidth: 0, gap: 2 },
  nameLine: { flexDirection: "row", alignItems: "center", gap: 8, flexWrap: "wrap" },
  name: { ...font.label, flexShrink: 1, color: colors.textBright },
  line: { ...font.bodySmall, color: colors.textMuted },
  // "1 needs you", in the caution's colour
  needs: { ...font.mono, color: colors.warning },
  retry: { marginRight: 20 },
  // under the words: past the icon and its gap
  retryUnder: { alignSelf: "flex-start", marginLeft: 52, marginBottom: 12 },
}));
