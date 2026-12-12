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
import { CHEVRON, PageGroup, RowCard, SettingsPage } from "@/ui/Rows";
import { CONTROL_FONT_SCALE, mono, ui, makeStyles, useColors, useStacked } from "@/ui/theme";
import { useNow } from "@/ui/useNow";

/**
 * Computers (the Stitch "Top bar · Computers" render, R1 page): every paired computer with its
 * state dot, how it is reached and its round trip, its tabs and a needs-you badge; the one on
 * screen (`key`) tinted with a ✓. A tap switches to that computer's last pane (src/computers.ts);
 * a long press (or the screen reader's action) opens its page. A computer that cannot be reached
 * has its Try again. Add a computer, the page's one primary action, is pinned at the foot.
 * Opened from the pane's computer ⌄ and from Home's computer card.
 */
export default function ComputersPage() {
  const colors = useColors();
  const styles = useStyles();
  const router = useRouter();
  const navigation = useNavigation();
  const s = useApp();
  const { key } = useLocalSearchParams<{ key?: string }>();
  const now = useNow(s.hosts.some((h) => h.conn.status === "closed" && h.conn.retryAt !== null) ? 1000 : 30_000);
  const records = s.hosts.map((h) => h.record);

  const switchTo = (h: HostView) => {
    const pane = switchTarget(h.windows, h.topology, hostPanes.get(h.record.key));
    // opened over that very pane: back to it, not a second copy of it
    const routes = navigation.getState()?.routes ?? [];
    const below = routes[routes.length - 2] as { name?: string; params?: { key?: string; id?: string } } | undefined;
    if (below?.name === "host/[key]/pane/[id]" && below.params?.key === h.record.key && (pane === null || below.params?.id === String(pane))) {
      router.back();
      return;
    }
    if (pane === null) openOnTop(router, { pathname: "/host/[key]", params: { key: h.record.key } });
    else openOnTop(router, { pathname: "/host/[key]/pane/[id]", params: { key: h.record.key, id: String(pane) } });
  };
  const settings = (h: HostView) => router.push({ pathname: "/computer", params: { key: h.record.key } });

  return (
    <SettingsPage
      title="Computers"
      footer={
        <Button
          label="Add a computer"
          variant="primary"
          maxFontSizeMultiplier={CONTROL_FONT_SCALE}
          icon={<Icon name="add" size={14} color={colors.onAccent} />}
          accessibilityHint="Opens the camera to scan the code on your computer"
          onPress={() => router.push("/scan")}
        />
      }
    >
      {s.hosts.length > 0 ? (
        <PageGroup>
          {s.hosts.map((h) => (
            <ComputerRow
              key={h.record.key}
              host={h}
              current={h.record.key === key}
              now={now}
              replaced={replacedPairing(h.record, records)}
              onPress={() => switchTo(h)}
              onSettings={() => settings(h)}
              onConnection={() => router.push({ pathname: "/connection", params: { key: h.record.key } })}
            />
          ))}
        </PageGroup>
      ) : (
        <Text style={styles.empty}>No computer is paired yet. Add one with the code Rift shows under Settings › Remote access › Pair a phone.</Text>
      )}
    </SettingsPage>
  );
}

/** One computer: its dot, name and needs-you badge, its line (mono, muted), ✓ when on screen, else ›. */
function ComputerRow({
  host: h,
  current,
  now,
  replaced,
  onPress,
  onSettings,
  onConnection,
}: {
  host: HostView;
  current: boolean;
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
          accessibilityHint="Opens its last pane. Hold for its settings"
          accessibilityActions={[{ name: "settings", label: "Computer settings" }]}
          onAccessibilityAction={(e) => e.nativeEvent.actionName === "settings" && onSettings()}
          onPress={onPress}
          onLongPress={onSettings}
          style={({ pressed }) => [styles.main, pressed && styles.pressed]}
        >
          <View style={[styles.dot, { backgroundColor: colors[hostDot(h)] }]} />
          <View style={styles.text}>
            <View style={styles.nameLine}>
              <Text style={[styles.name, current && styles.nameCurrent]} numberOfLines={1}>
                {h.record.name}
              </Text>
              {needs > 0 ? (
                <View style={styles.badge}>
                  <Text style={styles.badgeText} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
                    {needYou(needs)}
                  </Text>
                </View>
              ) : null}
            </View>
            <Text style={[styles.line, current && styles.lineCurrent]} numberOfLines={stacked ? undefined : 1}>
              {line.text}
            </Text>
          </View>
          {current ? <Icon name="check" size={16} color={colors.accent} /> : retry || refused ? null : <Icon name="forward" size={CHEVRON} color={colors.textMuted} />}
        </Pressable>
        {retry ? (
          <Button
            label="Try again"
            size="small"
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
  // the render's row: 10 pt in, the dot 10 pt before the words, the ✓ or › at the end
  main: { flex: 1, minHeight: 52, flexDirection: "row", alignItems: "center", gap: 10, paddingHorizontal: 12, paddingVertical: 8 },
  pressed: { opacity: 0.7 },
  dot: { width: 8, height: 8, borderRadius: 4 },
  text: { flex: 1, minWidth: 0, gap: 2 },
  nameLine: { flexDirection: "row", alignItems: "center", gap: 8, flexWrap: "wrap" },
  name: { flexShrink: 1, fontFamily: ui(500), color: colors.textBright, fontSize: 15, lineHeight: 20 },
  nameCurrent: { color: colors.accent },
  // R9: the value in JetBrains Mono, muted
  line: { fontFamily: mono, color: colors.textMuted, fontSize: 12, lineHeight: 16 },
  lineCurrent: { color: colors.accent },
  // "1 needs you": the caution's tint, fully round (R13 pills)
  badge: { borderRadius: 999, paddingHorizontal: 8, paddingVertical: 2, backgroundColor: colors.tints.warningBadge },
  badgeText: { fontFamily: mono, color: colors.warning, fontSize: 11.5, lineHeight: 15 },
  retry: { marginRight: 10 },
  retryUnder: { alignSelf: "flex-start", marginLeft: 30, marginBottom: 10 },
  empty: { fontFamily: ui(400), color: colors.textMuted, fontSize: 14, lineHeight: 20, paddingHorizontal: 4, paddingTop: 8 },
}));
