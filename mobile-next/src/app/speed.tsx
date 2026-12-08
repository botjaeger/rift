import { useLocalSearchParams, useRouter } from "expo-router";
import { useEffect, useState } from "react";
import { ScrollView, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { bytesText, PROBE_INTERVAL_MS, rates, rateText, summarize, verdict, type Rates, type SpeedSnapshot, type Summary } from "@/protocol/speed";
import { fleet, useApp } from "@/runtime";
import { spokenLabel } from "@/ui/format";
import { Note } from "@/ui/Notice";
import { CardBox, Group } from "@/ui/Rows";
import { PageHeader } from "@/ui/Screen";
import { mono, monoMedium, ui, makeStyles, useColors } from "@/ui/theme";

const ms = (v: number) => `${Math.round(v)} ms`;

/** One measure (the board's `vrow` with a mono value): the label in the bright text, the number in JetBrains Mono, muted. Read as one. */
function Stat({ label, value, first }: { label: string; value: string; first?: boolean }) {
  const styles = useStyles();
  return (
    <View style={[styles.stat, !first && styles.rule]} accessible accessibilityLabel={spokenLabel(label, value)}>
      <Text style={styles.statLabel}>{label}</Text>
      <Text style={styles.statValue}>{value}</Text>
    </View>
  );
}

/**
 * "Connection speed" (the Speed boards): what the connection to one computer measures, live
 * (opened from the Connection sheet). While it is open the app pings every second; the delays
 * from typing and scrolling to the next screen update are timed as you use the pane, and shown
 * here. The board's groups (round trip, traffic, typing to screen); Received, Sent and Scrolling
 * to screen are kept from before: they measure what the board's rows do not.
 */
export default function SpeedScreen() {
  const { key } = useLocalSearchParams<{ key: string }>();
  const styles = useStyles();
  const colors = useColors();
  const router = useRouter();
  const insets = useSafeAreaInsets();
  const s = useApp();
  const host = s.hosts.find((h) => h.record.key === key);
  const close = () => (router.canGoBack() ? router.back() : router.replace("/"));

  useEffect(() => {
    if (!key) return;
    fleet.probe(key, true);
    return () => fleet.probe(key, false);
  }, [key]);
  // a reconnect makes a new client: probe that one too
  const status = host?.conn.status;
  useEffect(() => {
    if (key && status === "open") fleet.probe(key, true);
  }, [key, status]);

  // a snapshot a second, and the rates since the one before (none across a reconnect); half a
  // probe after each ping, so this page's own render never delays a pong (and its round trip)
  const [view, setView] = useState<{ snap: SpeedSnapshot | null; rate: Rates | null }>(() => ({
    snap: key ? fleet.speed(key) : null,
    rate: null,
  }));
  useEffect(() => {
    if (!key) return;
    const read = () => {
      const next = fleet.speed(key);
      setView((v) => ({
        snap: next,
        rate: next && v.snap?.since === next.since ? (rates(v.snap, next) ?? v.rate) : null,
      }));
    };
    let t: ReturnType<typeof setInterval> | undefined;
    const start = setTimeout(() => {
      read();
      t = setInterval(read, PROBE_INTERVAL_MS);
    }, PROBE_INTERVAL_MS / 2);
    return () => {
      clearTimeout(start);
      clearInterval(t);
    };
  }, [key]);
  // the page follows the connection, not the last snapshot read (up to a second old): a
  // reconnect shows the measuring hero at once, a drop the not-connected note at once
  const live = status === "open";
  const snap = live ? view.snap : null;
  const rate = live ? view.rate : null;

  const rtt = snap ? summarize(snap.rtt) : null;
  const echo = snap ? summarize(snap.echo) : null;
  const scroll = snap ? summarize(snap.scroll) : null;
  const path = host?.conn.path;
  const via = !path ? "—" : path.kind === "relay" ? "Over the relay" : "This network";
  const judged = rtt ? verdict(rtt.median) : null;
  const toneColor = { ok: colors.success, warn: colors.warning, bad: colors.error };

  const series = (title: string, sum: Summary | null, empty: string, lead: string) => (
    <Group title={title} footer={lead}>
      <CardBox>
        {sum ? (
          <>
            <Stat first label="Last" value={ms(sum.last)} />
            <Stat label="Median" value={ms(sum.median)} />
            <Stat label="Slowest 5 %" value={ms(sum.p95)} />
            <Stat label="Range" value={`${Math.round(sum.min)} – ${ms(sum.max)}`} />
            <Stat label="Jitter" value={ms(sum.jitter)} />
            <Stat label="Samples" value={String(sum.count)} />
          </>
        ) : (
          <Stat first label={empty} value="—" />
        )}
      </CardBox>
    </Group>
  );

  return (
    <View style={styles.fill}>
      <PageHeader
        title="Connection speed"
        subtitle={host ? `${host.record.name} · ${status === "open" ? via : "not connected"}` : undefined}
        back={close}
      />
      <ScrollView style={styles.fill} contentContainerStyle={[styles.content, { paddingBottom: insets.bottom + 24 }]}>
        {!live ? (
          <Note style={styles.lead}>Not connected to this computer. The numbers start when it connects.</Note>
        ) : (
          // the board's hero: the median in JetBrains Mono 52, " ms" 22 in the muted grey, the verdict 14 under it
          <View style={styles.hero} accessible accessibilityLabel={rtt ? `Round trip ${ms(rtt.median)}, ${judged!.word}` : "Measuring the round trip"}>
            <Text style={styles.heroValue}>
              {rtt ? Math.round(rtt.median) : "…"}
              <Text style={styles.heroUnit}> ms</Text>
            </Text>
            <Text style={[styles.heroWord, { color: judged ? toneColor[judged.tone] : colors.textMuted }]}>
              {judged ? `${judged.word} · median round trip` : "Measuring the round trip"}
            </Text>
          </View>
        )}
        {series("Round trip", rtt, "Waiting for the first ping", "A ping every second while this page is open.")}
        <Group title="Traffic" footer="Encrypted bytes on the socket, since this connection began.">
          <CardBox>
            <Stat first label="Down" value={rate ? rateText(rate.inPerSec) : live ? "…" : "—"} />
            <Stat label="Up" value={rate ? rateText(rate.outPerSec) : live ? "…" : "—"} />
            <Stat label="Screen updates" value={rate ? `${rate.framesPerSec.toFixed(1)} /s` : live ? "…" : "—"} />
            {snap ? <Stat label="Received" value={bytesText(snap.bytesIn)} /> : null}
            {snap ? <Stat label="Sent" value={bytesText(snap.bytesOut)} /> : null}
          </CardBox>
        </Group>
        {series(
          "Typing to screen",
          echo,
          "Type or send in a pane",
          "From what you type, send or tap in a pane to its next screen update, timed after a second without input.",
        )}
        {snap
          ? series("Scrolling to screen", scroll, "Scroll a full-screen program", "From a scroll to the next screen update, timed after a second without input.")
          : null}
      </ScrollView>
    </View>
  );
}

// The boards: lists 12 in, captions 18 apart; 52 pt rows, the label 15 in the bright text, the
// value JetBrains Mono 14 in the muted grey.
const useStyles = makeStyles((colors) => ({
  fill: { flex: 1, backgroundColor: colors.bg },
  content: { paddingHorizontal: 12, gap: 18, maxWidth: 720, width: "100%", alignSelf: "center" },
  hero: { alignItems: "center", paddingTop: 22, paddingBottom: 0 },
  heroValue: { color: colors.textBright, fontFamily: monoMedium, fontSize: 52, lineHeight: 62 },
  heroUnit: { color: colors.textMuted, fontFamily: monoMedium, fontSize: 22 },
  heroWord: { fontFamily: ui(400), fontSize: 14, lineHeight: 18, marginTop: 4 },
  lead: { paddingTop: 18, paddingHorizontal: 8 },
  stat: { minHeight: 52, flexDirection: "row", alignItems: "center", gap: 12, paddingHorizontal: 14, paddingVertical: 8 },
  rule: { borderTopWidth: 1, borderTopColor: colors.soft },
  statLabel: { flex: 1, fontFamily: ui(400), color: colors.textBright, fontSize: 15, lineHeight: 20 },
  statValue: { fontFamily: mono, color: colors.textMuted, fontSize: 14, lineHeight: 19, fontVariant: ["tabular-nums"] },
}));
