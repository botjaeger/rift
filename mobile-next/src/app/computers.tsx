import { useLocalSearchParams, useRouter } from "expo-router";
import { Text, View } from "react-native";
import { canTunnel } from "@/fleet";
import { homeSummary, tabRow, type RowContext } from "@/now";
import { fleet, useApp } from "@/runtime";
import { replacedPairing } from "@/stores";
import { tunnelAvailable } from "@/tunnel";
import { Button } from "@/ui/Button";
import { hostLine, lastSeenAt, updating } from "@/ui/connStatus";
import { hostDot } from "@/ui/hostDot";
import { Icon } from "@/ui/Icon";
import { CardBox, Group, NavRow } from "@/ui/Rows";
import { SheetFrame } from "@/ui/SheetFrame";
import { KIND_COLOR } from "@/ui/StatusMark";
import { ui, makeStyles, useColors } from "@/ui/theme";
import { useNow } from "@/ui/useNow";

/**
 * Computers (the IdComputers board), from the All tabs sheet's foot: what needs you across them in
 * one line, every paired computer with how it is reached (its settings a tap away: alerts,
 * Unpair) and its Try again; then Connection and Open a local page for the one on screen
 * (`key`), Pair a computer and Settings. What the computer menu and Portals' header held.
 * `over`: "sheet" when All tabs is under it (a page opens after both sheets close).
 */
export default function ComputersSheet() {
  const colors = useColors();
  const styles = useStyles();
  const router = useRouter();
  const s = useApp();
  const { key, over } = useLocalSearchParams<{ key?: string; over?: string }>();
  const now = useNow(s.hosts.some((h) => h.conn.status === "closed" && h.conn.retryAt !== null) ? 1000 : 30_000);
  const here = s.hosts.find((h) => h.record.key === key) ?? null;
  const records = s.hosts.map((h) => h.record);
  const ctx: RowContext = { now, multi: s.hosts.length > 1, waitingSince: (h, p, w) => fleet.waitingSince(h, p, w), asked: s.asked };
  const rows = s.hosts.filter((h) => h.conn.status === "open").flatMap((h) => h.windows.flatMap((w) => w.tabs.map((t) => tabRow(h, t, ctx))));
  // the board's line: what needs you, works, failed; idle tabs are not news
  const summary = homeSummary(rows).filter((p) => p.kind !== "idle");

  // a page (a computer's settings, Settings, the camera) opens on the stack once the sheets close
  const page = (route: Parameters<typeof router.push>[0]) => {
    router.dismiss(over === "sheet" ? 2 : 1);
    router.push(route);
  };

  return (
    <SheetFrame board="computers" fit title="Computers" onClose={() => router.back()}>
      {summary.length > 0 ? (
        <Text style={styles.summary} accessibilityLabel={summary.map((p) => p.text).join(", ")}>
          {summary.map((p, i) => (
            <Text key={p.kind}>
              {i > 0 ? "   " : ""}
              <Text style={{ color: colors[KIND_COLOR[p.kind]] }}>● </Text>
              {p.text}
            </Text>
          ))}
        </Text>
      ) : null}
      <Group>
        <CardBox>
          {s.hosts.map((h, i) => {
            const online = h.conn.status === "open";
            const tabs = online ? h.windows.reduce((n, w) => n + w.tabs.length, 0) : null;
            const line = hostLine(h.conn, now, tabs, lastSeenAt(h), replacedPairing(h.record, records));
            const retry = !online && !updating(h.conn) && line.retry;
            return (
              <View key={h.record.key} style={[styles.host, h.record.key === key && styles.current]}>
                <View style={styles.grow}>
                  <NavRow
                    first={i === 0}
                    label={h.record.name}
                    detail={line.text}
                    hint="Opens its settings: alerts, Unpair"
                    accessibilityLabel={`${h.record.name}, ${line.text}${h.record.key === key ? ", on screen" : ""}`}
                    leading={<View style={[styles.dot, { backgroundColor: colors[hostDot(h)] }]} />}
                    chevron={!retry}
                    onPress={() => page({ pathname: "/computer", params: { key: h.record.key } })}
                  />
                </View>
                {retry ? (
                  <Button label="Try again" accessibilityLabel={`Try again to reach ${h.record.name}`} size="small" onPress={() => fleet.retry(h.record.key)} style={styles.retry} />
                ) : null}
              </View>
            );
          })}
        </CardBox>
      </Group>
      <Group>
        <CardBox>
          {here ? (
            <NavRow
              first
              label="Connection"
              detail="How it is reached, and how fast"
              accessibilityLabel={`Connection: how this phone reaches ${here.record.name}`}
              leading={<Icon name="wifi" size={18} color={colors.accent} />}
              onPress={() => router.push({ pathname: "/connection", params: { key: here.record.key } })}
            />
          ) : null}
          {here && canTunnel(here) && tunnelAvailable ? (
            <NavRow
              label="Open a local page"
              detail="A localhost port, in the browser"
              accessibilityLabel={`Open a local page of ${here.record.name}`}
              leading={<Icon name="globe" size={18} color={colors.accent} />}
              onPress={() => router.push({ pathname: "/local-page", params: { key: here.record.key } })}
            />
          ) : null}
          <NavRow
            first={!here}
            label="Pair a computer"
            accent
            hint="Opens the camera to scan a code"
            leading={<Icon name="scan" size={18} color={colors.accent} />}
            onPress={() => page("/scan")}
          />
          <NavRow label="Settings" leading={<Icon name="settings" size={18} color={colors.accent} />} onPress={() => page("/settings")} />
        </CardBox>
      </Group>
    </SheetFrame>
  );
}

const useStyles = makeStyles((colors) => ({
  summary: { fontFamily: ui(400), color: colors.textSoft, fontSize: 13, lineHeight: 18 },
  host: { flexDirection: "row", alignItems: "center" },
  // the computer on screen: the raised ground only, no edge bar
  current: { backgroundColor: colors.tints.selected },
  grow: { flex: 1, minWidth: 0 },
  dot: { width: 7, height: 7, borderRadius: 4 },
  retry: { marginRight: 14 },
}));
