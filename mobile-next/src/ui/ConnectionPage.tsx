import { useRouter } from "expo-router";
import { useEffect } from "react";
import { Text, View } from "react-native";
import { roundTrip } from "@/computers";
import { summarize } from "@/protocol/speed";
import { fleet, useApp } from "@/runtime";
import { replacedPairing } from "@/stores";
import { Button } from "./Button";
import { hostLine, lastSeenAt, pathRows, REFUSALS, type LineTone, type PathRow, type PathTone } from "./connStatus";
import { spokenLabel } from "./format";
import { Icon } from "./Icon";
import { Note } from "./Notice";
import { pageLoaded, paneSteps } from "./paneLoad";
import { PaneSteps } from "./PaneLoading";
import { NavRow, PageGroup, RowCard, SettingsPage } from "./Rows";
import { fromPalette, mono, ui, makeStyles, useColors, useStacked } from "./theme";
import { useNow } from "./useNow";

export const lineColor = fromPalette((colors): Record<LineTone, string> => ({
  muted: colors.textMuted,
  busy: colors.accent,
  bad: colors.error,
  // textDim is 4.3:1 on the sheet and the card; the muted grey keeps AA
  dim: colors.textMuted,
}));

const TONE_WORD: Record<PathTone, string> = { ok: "in use", busy: "connecting", bad: "failed", off: "not used" };

/** A path's address as its row shows it (the port left out: every LAN address shares its gateway's). */
const where = (r: PathRow) => r.addr.replace(/^([^:]+):\d+$/, "$1");
/** A path's why, after its address, as the board writes it: "in use · 4 ms", "Not needed on the same network". */
const why = (r: PathRow) => (r.note ? r.note.replace(/^In use\b/, "in use") : "");

/**
 * "Connection" (the Stitch "Top bar · Connection" render, R1 page; the Connection* boards): how a
 * computer is being reached. While a pane is not live (opened from it), its steps first (reach
 * the computer, open the pane, load it); a refusal's sentence in red; then the paths, one row
 * each (this network's address, the relay; the address in JetBrains Mono, then where and why),
 * the one in use ticked green; the round trip and typing delay while connected; Test again (this
 * network first); what the encryption means. The one primary at the foot: Run a speed test while
 * connected, Try again when it cannot be reached. Opened from the pane's top bar, This pane,
 * a computer's page and Home's computer card.
 */
export function ConnectionPage({ hostKey, paneId = null, view = "screen" }: { hostKey: string; paneId?: number | null; view?: "blocks" | "screen" }) {
  const colors = useColors();
  const styles = useStyles();
  const router = useRouter();
  // at an accessibility text size a path's line wraps: one line held only its address, cut
  const stacked = useStacked();
  const s = useApp();
  const host = s.hosts.find((h) => h.record.key === hostKey);
  const open = host?.conn.status === "open";
  // a second's tick while waiting for a retry, or for the round trip and typing delay while connected
  const now = useNow(1000, host?.conn.status === "closed" || open);
  const gone = !host;
  const close = () => (router.canGoBack() ? router.back() : router.replace("/"));
  // the computer was unpaired while its page was open: nothing left to show
  useEffect(() => {
    if (gone) close();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [gone]);
  if (!host) return null;
  const tabs = open ? host.windows.reduce((n, w) => n + w.tabs.length, 0) : null;
  const line = hostLine(host.conn, now, tabs, lastSeenAt(host), replacedPairing(host.record, s.hosts.map((h) => h.record)));
  const rows = pathRows(host.conn);
  // the pane's steps, while it is not live: what this phone holds of it says how far it got
  const followed = paneId !== null && s.pane?.host === hostKey && s.pane.paneId === paneId ? s.pane : null;
  // the pane page's own rule (pageLoaded), so the steps never say loaded while the pane still waits
  const paneLive =
    !!followed &&
    pageLoaded({
      fullScreen: view === "screen",
      blocks: followed.state !== null,
      screen: followed.screen !== null,
      streamEnd: followed.streamEnd ?? null,
      welcomed: host.welcome != null,
      streams: host.welcome?.features.includes("stream") ?? false,
    });
  // its sentence is the line's hint (connLabel's failureLabel)
  const refused = host.conn.status === "failed" && host.conn.failure !== null && REFUSALS.has(host.conn.failure) ? line.hint : null;
  // a refusal stands alone in red (the ConnectionRefused board): steps would say it again, under a
  // hint for a computer that is not answering
  const steps =
    paneId !== null && !(open && paneLive) && refused === null
      ? paneSteps({ conn: host.conn, now, hostName: host.record.name, view, paneKnown: host.windows.some((w) => w.tabs.some((t) => t.panes.some((p) => p.id === paneId))), loaded: paneLive })
      : null;
  const relay = host.conn.paths.some((p) => p.path.kind === "relay");
  const rtt = open ? roundTrip(host.conn) : null;
  const echo = open ? summarize(fleet.speed(hostKey, now)?.echo ?? []) : null;
  return (
    <SettingsPage
      title="Connection"
      // R1: the context under the title; its state in the line's own colour below
      subtitle={host.record.name}
      footer={
        open ? (
          <Button label="Run a speed test" variant="primary" accessibilityHint="Round trip, traffic and typing delay" onPress={() => router.push({ pathname: "/speed", params: { key: hostKey } })} />
        ) : host.conn.status === "failed" && host.conn.failure === "auth" ? (
          // revoked: the fix every refused pill leads here for (R4: the one primary action)
          <Button label="Pair again" variant="primary" accessibilityHint="Opens the camera to scan a new code from Rift on the computer" onPress={() => router.push("/scan")} />
        ) : line.retry ? (
          <Button label="Try again" variant="primary" onPress={() => fleet.retry(hostKey)} />
        ) : undefined
      }
    >
      {steps ? (
        <PageGroup title="This pane" footer={steps.hint ?? undefined}>
          <RowCard>
            <PaneSteps steps={steps.steps} hint={null} />
          </RowCard>
        </PageGroup>
      ) : null}
      {refused ? <Note tone="red" style={styles.refused}>{refused}</Note> : null}
      {/* Rift quit, or remote access turned off there: under the paths, what to do on the computer
          (with a pane, its steps say it) */}
      <PageGroup
        title={open ? "Connected" : line.text}
        footer={!steps && host.conn.status === "failed" && (host.conn.failure === "host_quit" || host.conn.failure === "remote_off") ? (line.hint ?? undefined) : undefined}
      >
        {rows.map((r) => (
          <RowCard key={r.key}>
            <View style={styles.row} accessible accessibilityLabel={spokenLabel(r.title, where(r), TONE_WORD[r.tone], why(r))}>
              <View style={styles.rowText}>
                <Text style={styles.rowTitle}>{r.title}</Text>
                {/* the address in JetBrains Mono, then where and why, muted; one line, but a refusal's sentence wraps */}
                <Text style={styles.line} numberOfLines={refused || stacked ? undefined : 1}>
                  <Text style={styles.addr}>{where(r)}</Text>
                  {r.note ? ` · ${why(r)}` : ""}
                </Text>
              </View>
              {r.tone === "ok" ? <Icon name="check" size={16} color={colors.success} /> : null}
            </View>
          </RowCard>
        ))}
        {open ? (
          <>
            <RowCard>
              <NavRow first label="Round trip" value={rtt === null ? "…" : `${rtt} ms`} monoValue />
            </RowCard>
            <RowCard>
              <NavRow first label="Typing delay" value={echo ? `${Math.round(echo.median)} ms` : "Type in a pane"} monoValue={!!echo} />
            </RowCard>
            <RowCard>
              {/* Test again: every path again, this network first (a phone back home leaves the relay) */}
              <NavRow
                first
                label="Test again"
                detail="Connects again, trying this network first"
                chevron={false}
                accessibilityLabel="Test again"
                hint="Connects again, trying this network first"
                onPress={() => fleet.retry(hostKey, { lanFirst: true })}
              />
            </RowCard>
          </>
        ) : null}
      </PageGroup>
      {/* the relay line only where a relay is one of the ways in */}
      <Text style={styles.note}>
        {relay
          ? "End-to-end encrypted. On this network the phone connects directly; away from it, through the relay, which passes bytes it cannot read."
          : "End-to-end encrypted. Only this phone and your computer can read it."}
      </Text>
    </SettingsPage>
  );
}

// The render: path rows 52 pt (title 15, the line 13 with the address in JetBrains Mono 12.5), the tick green.
const useStyles = makeStyles((colors) => ({
  refused: { paddingHorizontal: 4 },
  row: { minHeight: 52, flexDirection: "row", alignItems: "center", gap: 12, paddingHorizontal: 14, paddingVertical: 8 },
  rowText: { flex: 1, minWidth: 0, gap: 2 },
  rowTitle: { fontFamily: ui(400), color: colors.textBright, fontSize: 15, lineHeight: 20 },
  line: { fontFamily: ui(400), color: colors.textMuted, fontSize: 13, lineHeight: 17 },
  addr: { fontFamily: mono, fontSize: 12.5 },
  note: { fontFamily: ui(400), color: colors.textMuted, fontSize: 13, lineHeight: 18, paddingHorizontal: 4, marginTop: -8 },
}));
