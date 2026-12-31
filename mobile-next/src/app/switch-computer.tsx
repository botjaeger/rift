import { useLocalSearchParams, useRouter } from "expo-router";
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
import { AddComputerRow } from "@/ui/HostRow";
import { Note } from "@/ui/Notice";
import { RowCard, RowGlyph } from "@/ui/Rows";
import { SheetFrame } from "@/ui/SheetFrame";
import { TEXT_FONT_SCALE, font, makeStyles, space, useColors, useStacked } from "@/ui/theme";
import { useNow } from "@/ui/useNow";

/**
 * The Computers sheet over Home (the "Computer list" boards), opened by the computer in its header:
 * every paired computer with how it is reached, its round trip and tabs and what needs you, the one
 * whose tabs show (`key`) with a ✓. A tap shows that computer's tabs and closes the sheet; a long
 * press (or the screen reader's action) opens its page; one that cannot be reached has its Try
 * Again. Add a Computer stays at the foot while the list scrolls; at the large text sizes, where it
 * would take half the sheet, it is the end of the list. Settings › All Computers is a page of its
 * own (computers.tsx).
 */
export default function SwitchComputerSheet() {
  const router = useRouter();
  const styles = useStyles();
  const stacked = useStacked();
  const s = useApp();
  const { key } = useLocalSearchParams<{ key?: string }>();
  const now = useNow(s.hosts.some((h) => h.conn.status === "closed" && h.conn.retryAt !== null) ? 1000 : 30_000);
  const records = s.hosts.map((h) => h.record);

  const switchTo = (h: HostView) => {
    void fleet.setLastView({ host: h.record.key, pane: switchTarget(h.windows, h.topology, hostPanes.get(h.record.key)) });
    router.back();
  };

  return (
    <SheetFrame board="computers" fit title="Computers" onClose={() => router.back()} bodyStyle={styles.list} footer={stacked ? undefined : <AddComputerRow />} footerStyle={styles.foot}>
      {s.hosts.map((h) => (
        <ComputerRow
          key={h.record.key}
          host={h}
          current={h.record.key === key}
          now={now}
          replaced={replacedPairing(h.record, records)}
          onPress={() => switchTo(h)}
          onSettings={() => router.push({ pathname: "/computer", params: { key: h.record.key } })}
          onConnection={() => router.push({ pathname: "/connection", params: { key: h.record.key } })}
        />
      ))}
      {s.hosts.length === 0 ? (
        <View style={styles.none}>
          <Note>No computer is paired yet. Add one with the code Rift shows under Settings › Remote access › Pair a phone.</Note>
        </View>
      ) : null}
      {stacked ? (
        <View style={styles.footUnder}>
          <AddComputerRow />
        </View>
      ) : null}
    </SheetFrame>
  );
}

/** One computer: its icon in its state's colour, its name and what needs you, its line, ✓ when on screen. */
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
          accessibilityHint="Shows its tabs. Hold for its settings"
          accessibilityActions={[{ name: "settings", label: "Computer settings" }]}
          onAccessibilityAction={(e) => e.nativeEvent.actionName === "settings" && onSettings()}
          onPress={onPress}
          onLongPress={onSettings}
          style={({ pressed }) => [styles.main, pressed && styles.pressed]}
        >
          <RowGlyph name="computer" tint={colors[hostDot(h)]} />
          <View style={styles.text}>
            <View style={styles.nameLine}>
              <Text style={styles.name} numberOfLines={stacked ? undefined : 1}>
                {h.record.name}
              </Text>
              {needs > 0 ? (
                <Text style={styles.needs} maxFontSizeMultiplier={TEXT_FONT_SCALE}>
                  {needYou(needs)}
                </Text>
              ) : null}
            </View>
            <Text style={styles.line} numberOfLines={stacked ? undefined : 1}>
              {line.text}
            </Text>
          </View>
          {current ? <Icon name="check" size={20} color={colors.accent} /> : null}
        </Pressable>
        {retry ? (
          <Button
            label="Try Again"
            size="small"
            variant="text"
            accessibilityLabel={`Try again to reach ${h.record.name}`}
            onPress={() => fleet.retry(h.record.key)}
            style={stacked ? styles.againUnder : styles.retry}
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
  // the rows run to the sheet's edges
  list: { gap: 0, paddingTop: 8, paddingHorizontal: 0 },
  foot: { paddingTop: 8, paddingHorizontal: 0, borderTopWidth: 1, borderTopColor: colors.hairline },
  footUnder: { marginTop: 8, paddingTop: 8, borderTopWidth: 1, borderTopColor: colors.hairline },
  none: { paddingHorizontal: space.lg, paddingBottom: 8 },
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
  // its own padding (12) stands before the words
  againUnder: { alignSelf: "flex-start", marginLeft: 40, marginBottom: 12 },
  retryUnder: { alignSelf: "flex-start", marginLeft: 52, marginBottom: 12 },
}));
