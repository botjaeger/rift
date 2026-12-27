import { useRouter } from "expo-router";
import { memo, useEffect } from "react";
import { Text, View } from "react-native";
import { accountNote, accountSpoken, limitSpoken, resetText } from "@/aiLimits";
import { hasFeature } from "@/fleet";
import type { AiAccount, AiLimit } from "@/protocol/types";
import { useApp, useLock } from "@/runtime";
import { awayTitle } from "@/ui/connStatus";
import { SheetFrame } from "@/ui/SheetFrame";
import { WaitCursor } from "@/ui/StatusMark";
import { font, makeStyles, space, useColors, useStacked } from "@/ui/theme";
import { useActionScope } from "@/ui/useActionScope";
import { useAiLimits } from "@/ui/useAiLimits";

/**
 * AI Limits (the LimitsPhone boards): the computer's AI accounts, each with its limits as bars,
 * a page of This Pane's sheet (`onBack`: ‹ leads back to its list), and a sheet of its own from an AI
 * limit's alert (app/ai-limits.tsx).
 */
export function AiLimitsSheet({ hostKey: key, onBack }: { hostKey: string; onBack?: () => void }) {
  const colors = useColors();
  const styles = useStyles();
  const router = useRouter();
  const s = useApp();
  const lock = useLock();
  const scope = useActionScope(key);
  const host = s.hosts.find((h) => h.record.key === key);
  const open = host?.conn.status === "open";
  const has = open && hasFeature(host, "ai-limits");
  const { accounts, silent } = useAiLimits(key, has);

  // Presented natively above the app's lock screen: when the app locks, close it.
  useEffect(() => {
    if (lock.locked && scope.leave()) router.back();
  }, [lock.locked, router, scope]);

  const name = host?.record.name ?? "this computer";
  // an alert's tap can start the app: its computers are read, then connected to
  const coming = !s.ready || host?.conn.status === "connecting" || host?.conn.status === "idle";
  const words = (() => {
    if (coming) return null;
    if (!host) return "Computer not found";
    if (!open) return awayTitle(host.conn, name);
    if (!has) return `Update Rift on ${name} to see its AI limits here.`;
    if (accounts === null) return silent ? `${name} did not answer. Rift tries again by itself.` : null;
    return accounts.length === 0 ? `No accounts yet. Add one on ${name}: Settings, AI limits.` : null;
  })();

  const loading = (
    <View style={styles.loading} accessible accessibilityLabel="Loading">
      <WaitCursor color={colors.accent} />
    </View>
  );

  return (
    <SheetFrame board="allTabs" fit title="AI Limits" subtitle={name} onClose={() => scope.leave() && router.back()} onBack={onBack} backLabel="Back to This Pane">
      {words !== null ? (
        <Text style={[styles.note, styles.words]}>{words}</Text>
      ) : has && accounts ? (
        <View>
          {accounts.map((a, i) => (
            // (one address can have two accounts of one tool: the place tells them apart)
            <Account key={i} a={a} computer={name} />
          ))}
        </View>
      ) : (
        loading
      )}
    </SheetFrame>
  );
}

// (an answer brings new accounts; between two answers the app's other changes redraw none)
const Account = memo(function Account({ a, computer }: { a: AiAccount; computer: string }) {
  const styles = useStyles();
  const stacked = useStacked();
  const note = accountNote(a, computer);
  return (
    <View style={styles.account}>
      <View style={[styles.head, stacked && styles.under]} accessible accessibilityRole="header" accessibilityLabel={accountSpoken(a)}>
        <Text style={styles.name}>{a.name}</Text>
        <Text style={[styles.who, stacked && styles.whole]} numberOfLines={stacked ? 2 : 1} ellipsizeMode="middle">
          {a.who}
        </Text>
        {a.age ? <Text style={styles.age}>{a.age}</Text> : null}
      </View>
      {a.rows.map((r, i) => (
        <Limit key={i} r={r} stacked={stacked} />
      ))}
      {note ? <Text style={styles.note}>{note}</Text> : null}
    </View>
  );
});

function Limit({ r, stacked }: { r: AiLimit; stacked: boolean }) {
  const styles = useStyles();
  return (
    <View style={styles.limit} accessible accessibilityLabel={limitSpoken(r)}>
      <View style={[styles.line, stacked && styles.under]}>
        <Text style={styles.limitName}>{r.name}</Text>
        <Text style={[styles.percent, stacked && styles.whole, r.near && styles.near]}>{r.percent}</Text>
        {r.reset ? <Text style={[styles.reset, stacked && styles.left]}>{resetText(r.reset)}</Text> : null}
      </View>
      <View style={styles.track}>
        <View style={[styles.fill, { width: `${r.used * 100}%` }, r.near && styles.fillNear]} />
        {r.pace !== undefined ? <View style={[styles.pace, { left: `${r.pace * 100}%` }]} /> : null}
      </View>
      {r.runs_out ? <Text style={styles.runsOut}>{r.runs_out}</Text> : null}
    </View>
  );
}

const useStyles = makeStyles((colors) => ({
  account: { paddingTop: 12, paddingBottom: 14 },
  head: { flexDirection: "row", alignItems: "baseline", gap: 8, marginBottom: 6 },
  // the accessibility text sizes: one under the other
  under: { flexDirection: "column", alignItems: "stretch", gap: 0 },
  name: { ...font.name, color: colors.textBright },
  who: { ...font.bodySmall, color: colors.textMuted, flex: 1, minWidth: 0 },
  whole: { flex: 0 },
  age: { ...font.bodySmall, color: colors.textMuted },
  limit: { paddingTop: 6, paddingBottom: 8 },
  line: { flexDirection: "row", alignItems: "baseline", gap: space.md },
  limitName: { ...font.bodySmall, color: colors.textMuted, minWidth: 52, flexShrink: 1 },
  percent: { ...font.bodySmall, color: colors.textBright, flexGrow: 1 },
  near: { color: colors.warning },
  reset: { ...font.bodySmall, color: colors.textMuted, textAlign: "right", flexShrink: 1 },
  left: { textAlign: "left" },
  track: { height: 4, marginTop: 8, borderRadius: 2, backgroundColor: colors.hairline },
  fill: { height: 4, borderRadius: 2, backgroundColor: colors.textBright },
  fillNear: { backgroundColor: colors.warning },
  // where an even use would be now
  pace: { position: "absolute", top: -4, width: 2, height: 12, marginLeft: -1, borderRadius: 1, backgroundColor: colors.textMuted },
  runsOut: { ...font.bodySmall, color: colors.warning, marginTop: 8 },
  note: { ...font.bodySmall, color: colors.textMuted },
  // the sheet's only text
  words: { paddingTop: space.md },
  loading: { paddingVertical: 28, alignItems: "center" },
}));
