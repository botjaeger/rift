import { useLocalSearchParams } from "expo-router";
import { useEffect, useState } from "react";
import { Text, View } from "react-native";
import { bytesText, PROBE_INTERVAL_MS, rates, rateText, summarize, verdict, type Rates, type SpeedSnapshot, type Summary } from "@/protocol/speed";
import { fleet, useApp } from "@/runtime";
import { Button } from "@/ui/Button";
import { spokenLabel } from "@/ui/format";
import { Note } from "@/ui/Notice";
import { PageGroup, RowCard, SettingsPage } from "@/ui/Rows";
import { mono, ui, makeStyles, useColors } from "@/ui/theme";

const ms = (v: number) => `${Math.round(v)} ms`;

/** How full a measure's bar is: 1 at no delay, down to a sliver at `slow` ms or more (the render's bars). */
export const barFill = (v: number, slow: number) => Math.max(0.04, Math.min(1, 1 - v / slow));

/** One measure in its row card (R9: the label, the number in JetBrains Mono, muted). Read as one. */
function Stat({ label, value }: { label: string; value: string }) {
  const styles = useStyles();
  return (
    <RowCard>
      <View style={styles.stat} accessible accessibilityLabel={spokenLabel(label, value)}>
        <Text style={styles.statLabel}>{label}</Text>
        <Text style={styles.statValue}>{value}</Text>
      </View>
    </RowCard>
  );
}

/** A headline measure (the render's rows): its label and value over a bar, full when fast, in the verdict's colour. */
function Meter({ label, sum, slow, empty }: { label: string; sum: Summary | null; slow: number; empty: string }) {
  const colors = useColors();
  const styles = useStyles();
  const tone = sum ? verdict((sum.median * 200) / slow).tone : null;
  const color = tone === "bad" ? colors.error : tone === "warn" ? colors.warning : colors.accent;
  return (
    <RowCard>
      <View style={styles.meter} accessible accessibilityLabel={spokenLabel(label, sum ? `median ${ms(sum.median)}` : empty)}>
        <View style={styles.meterTop}>
          <Text style={styles.statLabel}>{label}</Text>
          <Text style={styles.statValue}>{sum ? ms(sum.median) : "—"}</Text>
        </View>
        <View style={styles.track}>
          {sum ? <View style={[styles.bar, { width: `${barFill(sum.median, slow) * 100}%`, backgroundColor: color }]} /> : null}
        </View>
        {sum ? null : <Text style={styles.empty}>{empty}</Text>}
      </View>
    </RowCard>
  );
}

/**
 * "Speed test" (the Stitch "Top bar · Speed test" render, R1 page; the Speed boards): what the
 * connection to one computer measures, live (opened from Connection and a computer's page).
 * While it is open the app pings every second; the delays from typing and scrolling to the next
 * screen update are timed as you use the pane. The headline measures with their bars (round
 * trip, typing echo, scroll frame time), then each one's figures and the traffic. Run again (the
 * one primary, pinned) starts the counts over.
 */
export default function SpeedScreen() {
  const { key } = useLocalSearchParams<{ key: string }>();
  const styles = useStyles();
  const colors = useColors();
  const s = useApp();
  const host = s.hosts.find((h) => h.record.key === key);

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
    <PageGroup title={title} footer={lead}>
      {sum ? (
        <>
          <Stat label="Last" value={ms(sum.last)} />
          <Stat label="Median" value={ms(sum.median)} />
          <Stat label="Slowest 5 %" value={ms(sum.p95)} />
          <Stat label="Range" value={`${Math.round(sum.min)} – ${ms(sum.max)}`} />
          <Stat label="Jitter" value={ms(sum.jitter)} />
          <Stat label="Samples" value={String(sum.count)} />
        </>
      ) : (
        <Stat label={empty} value="—" />
      )}
    </PageGroup>
  );
  const again = () => {
    if (!key) return;
    fleet.resetSpeed(key);
    setView({ snap: fleet.speed(key), rate: null });
  };

  return (
    <SettingsPage
      title="Speed test"
      subtitle={host ? `${host.record.name} · ${status === "open" ? via : "not connected"}` : undefined}
      footer={<Button label="Run again" variant="primary" disabled={!live} accessibilityHint="Starts the counts over" onPress={again} />}
    >
      {!live ? (
        <Note style={styles.lead}>Not connected to this computer. The numbers start when it connects.</Note>
      ) : (
        <View style={styles.verdict} accessible accessibilityLabel={rtt ? `Round trip ${ms(rtt.median)}, ${judged!.word}` : "Measuring the round trip"}>
          <Text style={[styles.verdictText, { color: judged ? toneColor[judged.tone] : colors.textMuted }]}>
            {judged ? `${judged.word} · median round trip ${ms(rtt!.median)}` : "Measuring the round trip…"}
          </Text>
        </View>
      )}
      <PageGroup>
        <Meter label="Round trip" sum={rtt} slow={250} empty="Waiting for the first ping" />
        <Meter label="Typing echo" sum={echo} slow={400} empty="Type or send in a pane" />
        <Meter label="Scroll frame time" sum={scroll} slow={120} empty="Scroll a full-screen program" />
      </PageGroup>
      {series("Round trip", rtt, "Waiting for the first ping", "A ping every second while this page is open.")}
      <PageGroup title="Traffic" footer="Encrypted bytes on the socket, since this connection began.">
        <Stat label="Down" value={rate ? rateText(rate.inPerSec) : live ? "…" : "—"} />
        <Stat label="Up" value={rate ? rateText(rate.outPerSec) : live ? "…" : "—"} />
        <Stat label="Screen updates" value={rate ? `${rate.framesPerSec.toFixed(1)} /s` : live ? "…" : "—"} />
        {snap ? <Stat label="Received" value={bytesText(snap.bytesIn)} /> : null}
        {snap ? <Stat label="Sent" value={bytesText(snap.bytesOut)} /> : null}
      </PageGroup>
      {series(
        "Typing to screen",
        echo,
        "Type or send in a pane",
        "From what you type, send or tap in a pane to its next screen update, timed after a second without input.",
      )}
      {snap
        ? series("Scrolling to screen", scroll, "Scroll a full-screen program", "From a scroll to the next screen update, timed after a second without input.")
        : null}
    </SettingsPage>
  );
}

// The render: rows 52 pt in their cards, the label 15 in the bright text, the value JetBrains
// Mono 14 in the muted grey; a headline's 4 pt bar under its label, on the raised ground.
const useStyles = makeStyles((colors) => ({
  lead: { paddingHorizontal: 4 },
  verdict: { paddingHorizontal: 4, marginBottom: -12 },
  verdictText: { fontFamily: ui(500), fontSize: 14, lineHeight: 19 },
  stat: { minHeight: 52, flexDirection: "row", alignItems: "center", gap: 12, paddingHorizontal: 14, paddingVertical: 8 },
  statLabel: { flex: 1, fontFamily: ui(400), color: colors.textBright, fontSize: 15, lineHeight: 20 },
  statValue: { fontFamily: mono, color: colors.textMuted, fontSize: 14, lineHeight: 19, fontVariant: ["tabular-nums"] },
  meter: { paddingHorizontal: 14, paddingVertical: 10, gap: 8 },
  meterTop: { flexDirection: "row", alignItems: "center", gap: 12 },
  track: { height: 4, borderRadius: 2, backgroundColor: colors.raised, overflow: "hidden" },
  bar: { height: 4, borderRadius: 2 },
  empty: { fontFamily: ui(400), color: colors.textMuted, fontSize: 12.5, lineHeight: 17 },
}));
