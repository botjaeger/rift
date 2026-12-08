import { useRouter } from "expo-router";
import { useEffect } from "react";
import { Text, View } from "react-native";
import type { ConnState } from "@/protocol/client";
import { fleet, useApp } from "@/runtime";
import { replacedPairing } from "@/stores";
import { Button } from "./Button";
import { hostLine, lastSeenAt, pathRows, REFUSALS, type LineTone, type PathRow, type PathTone } from "./connStatus";
import { spokenLabel } from "./format";
import { Icon } from "./Icon";
import { Note } from "./Notice";
import { pageLoaded, paneSteps } from "./paneLoad";
import { PaneSteps } from "./PaneLoading";
import { CardBox, Group, NavRow, RowIcon } from "./Rows";
import { SheetFrame } from "./SheetFrame";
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

/** The speed row's line: the last ping's round trip once one came back. */
const speedLine = (conn: Pick<ConnState, "paths">) => {
  const ms = conn.paths.find((p) => p.state === "ok")?.latencyMs;
  return ms ? `Last round trip ${ms} ms` : "Round trip, traffic and typing delay";
};

/** A path's address as its row shows it (the port left out: every LAN address shares its gateway's). */
const where = (r: PathRow) => r.addr.replace(/^([^:]+):\d+$/, "$1");
/** A path's why, after its address, as the board writes it: "in use · 4 ms", "Not needed on the same network". */
const why = (r: PathRow) => (r.note ? r.note.replace(/^In use\b/, "in use") : "");


/**
 * "Connection" (the Connection* boards): how a computer is being reached. Under the header,
 * while a pane is not live, THIS PANE: its steps (reach the computer, open the pane, load it) and
 * what happens next; a refusal's sentence in red; PATHS, one row per path (this network's
 * address, the relay; the address in JetBrains Mono, then where and why), the one in use ticked
 * green; Connection speed while connected; End-to-end encrypted. "Try again now" when it cannot
 * be reached, "Test again" while connected, at the sheet's foot. Opened from a computer's header
 * in All tabs and from Computers; from a pane (its reconnect line, This pane) with the pane.
 */
export function ConnectionSheet({ hostKey, paneId = null, view = "screen" }: { hostKey: string; paneId?: number | null; view?: "blocks" | "screen" }) {
  const colors = useColors();
  const styles = useStyles();
  const router = useRouter();
  // at an accessibility text size a path's line wraps: one line held only its address, cut
  const stacked = useStacked();
  const s = useApp();
  const host = s.hosts.find((h) => h.record.key === hostKey);
  const ticking = host?.conn.status === "closed";
  const now = useNow(1000, ticking);
  const gone = !host;
  const close = () => (router.canGoBack() ? router.back() : router.replace("/"));
  // the computer was unpaired while its sheet was open: nothing left to show
  useEffect(() => {
    if (gone) close();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [gone]);
  if (!host) return null;
  const tabs = host.conn.status === "open" ? host.windows.reduce((n, w) => n + w.tabs.length, 0) : null;
  const line = hostLine(host.conn, now, tabs, lastSeenAt(host), replacedPairing(host.record, s.hosts.map((h) => h.record)));
  const open = host.conn.status === "open";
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
  return (
    // the board's height, Test again (Try again now) pinned at the foot
    <SheetFrame
      board="connection"
      title="Connection"
      subtitle={`${host.record.name} · ${open ? "connected" : line.text}`}
      subtitleColor={open ? colors.textMuted : lineColor(colors)[line.tone]}
      onClose={close}
      bodyStyle={styles.body}
      footer={
        // Connected: Test again tries every path again, this network first (a phone back home leaves the relay)
        open ? (
          <Button label="Test again" accessibilityHint="Connects again, trying this network first" onPress={() => fleet.retry(hostKey, { lanFirst: true })} />
        ) : line.retry ? (
          <Button label="Try again now" variant="primary" onPress={() => fleet.retry(hostKey)} />
        ) : null
      }
    >
      {steps ? (
        <Group title="This pane" footer={steps.hint ?? undefined}>
          <CardBox>
            <PaneSteps steps={steps.steps} hint={null} />
          </CardBox>
        </Group>
      ) : null}
      {refused ? <Note tone="red" style={styles.refused}>{refused}</Note> : null}
      <Group title="Paths">
        <CardBox>
          {rows.map((r, i) => (
            <View key={r.key} style={[styles.row, i > 0 && styles.rule]} accessible accessibilityLabel={spokenLabel(r.title, where(r), TONE_WORD[r.tone], why(r))}>
              <View style={styles.rowText}>
                <Text style={styles.rowTitle}>{r.title}</Text>
                {/* the board: the address in JetBrains Mono, then where and why, muted whatever the path's state (the
                    sheet's subtitle and the tick carry it); one line, but a refusal's sentence wraps */}
                <Text style={styles.line} numberOfLines={refused || stacked ? undefined : 1}>
                  <Text style={styles.addr}>{where(r)}</Text>
                  {r.note ? ` · ${why(r)}` : ""}
                </Text>
              </View>
              {r.tone === "ok" ? <Icon name="check" size={18} color={colors.success} /> : null}
            </View>
          ))}
        </CardBox>
      </Group>
      {open ? (
        <CardBox>
          <NavRow
            first
            label="Connection speed"
            detail={speedLine(host.conn)}
            accessibilityLabel={`Connection speed, ${speedLine(host.conn)}`}
            hint="Round trip, traffic, and how long typing and scrolling take to show"
            leading={<RowIcon name="bolt" />}
            onPress={() => router.push({ pathname: "/speed", params: { key: hostKey } })}
          />
        </CardBox>
      ) : null}
      <CardBox>
        {/* the relay line only where a relay is one of the ways in */}
        <NavRow
          first
          label="End-to-end encrypted"
          detail={relay ? "The relay passes bytes it cannot read." : "Only this phone and your computer can read it."}
          leading={<RowIcon name="lock" />}
        />
      </CardBox>
    </SheetFrame>
  );
}

// The boards: lists 12 in from the sheet's edge, 12 apart; path rows 52 pt (title 15, the line 13
// with the address in JetBrains Mono 12.5), the tick green.
const useStyles = makeStyles((colors) => ({
  body: { paddingHorizontal: 12, gap: 12 },
  refused: { paddingHorizontal: 8 },
  row: { minHeight: 52, flexDirection: "row", alignItems: "center", gap: 12, paddingHorizontal: 14, paddingVertical: 8 },
  rule: { borderTopWidth: 1, borderTopColor: colors.soft },
  rowText: { flex: 1, minWidth: 0, gap: 2 },
  rowTitle: { fontFamily: ui(400), color: colors.textBright, fontSize: 15, lineHeight: 20 },
  line: { fontFamily: ui(400), color: colors.textMuted, fontSize: 13, lineHeight: 17 },
  addr: { fontFamily: mono, fontSize: 12.5 },
}));
