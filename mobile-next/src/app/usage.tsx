import { useLocalSearchParams, useRouter } from "expo-router";
import { memo, useEffect } from "react";
import { Pressable, Text, View } from "react-native";
import { useApp, useLock } from "@/runtime";
import { usageModel, type UsageRow } from "@/usage";
import { awayTitle } from "@/ui/connStatus";
import { Icon } from "@/ui/Icon";
import { ProgramMark } from "@/ui/ProgramMark";
import { ROW_HEIGHT, RowStack } from "@/ui/Rows";
import { SheetFrame } from "@/ui/SheetFrame";
import { font, makeStyles, space, useColors, useStacked } from "@/ui/theme";
import { useActionScope } from "@/ui/useActionScope";
import { useUsage } from "@/ui/useUsage";

/**
 * Memory and CPU: every tab of the computer with what its programs use, the heaviest first, opened
 * by This pane's row of that name in its place. A tap goes to the tab. params: `key`, `pane` (the
 * pane under it, whose tab is on a control's fill).
 */
export default function UsageScreen() {
  const styles = useStyles();
  const router = useRouter();
  const { key, pane } = useLocalSearchParams<{ key: string; pane: string }>();
  const here = Number(pane);
  const s = useApp();
  const lock = useLock();
  const scope = useActionScope(`${key}:${pane}`);
  const host = s.hosts.find((h) => h.record.key === key);
  const online = host?.conn.status === "open";
  const usage = useUsage(key, online);

  // Presented natively above the app's lock screen: when the app locks, close it.
  useEffect(() => {
    if (lock.locked && scope.leave()) router.back();
  }, [lock.locked, router, scope]);

  const model = host && online ? usageModel(host, usage.now, usage.first, here) : null;
  const name = host?.record.name ?? "this computer";
  // the tab under the sheet stays; another takes its place, so Back leads where it led
  const open = (r: UsageRow) => {
    if (r.pane === null || !scope.leave()) return;
    router.dismiss();
    if (!r.current) router.replace({ pathname: "/host/[key]/pane/[id]", params: { key, id: String(r.pane) } });
  };

  return (
    <SheetFrame board="allTabs" fit title="Memory and CPU" subtitle={model ? `${name} · ${model.total}` : name} subtitleLines={2} onClose={() => scope.leave() && router.back()}>
      {model && model.rows.length > 0 ? (
        <RowStack>
          {model.rows.map((r) => (
            <Line key={r.key} r={r} onPress={open} />
          ))}
        </RowStack>
      ) : (
        <Text style={styles.away}>{!host ? "Computer not found" : online ? `No tabs on ${name}` : awayTitle(host.conn, name)}</Text>
      )}
    </SheetFrame>
  );
}

const Line = memo(
  function Line({ r, onPress }: { r: UsageRow; onPress: (r: UsageRow) => void }) {
    const colors = useColors();
    const styles = useStyles();
    const stacked = useStacked();
    const ink = r.current ? colors.textBright : colors.textMuted;
    const numbers = (
      <View style={styles.numbers}>
        <Text style={[styles.memory, !r.measured && styles.muted, stacked && styles.under]}>{r.memory}</Text>
        {r.cpu ? <Text style={[styles.cpu, stacked && styles.under]}>{r.cpu}</Text> : null}
      </View>
    );
    return (
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={r.spoken}
        accessibilityState={{ selected: r.current }}
        disabled={r.pane === null}
        onPress={() => onPress(r)}
        style={({ pressed }) => [styles.row, (r.current || pressed) && styles.rowOn]}
      >
        <View style={styles.lead}>{r.split ? <Icon name="newPane" size={18} color={ink} /> : <ProgramMark program={r.program} agent={r.agent} size={18} color={ink} />}</View>
        <View style={styles.text}>
          <Text style={styles.name} numberOfLines={stacked ? 2 : 1} ellipsizeMode="middle">
            {r.name}
          </Text>
          {stacked ? numbers : null}
        </View>
        {stacked ? null : numbers}
      </Pressable>
    );
  },
  // (`onPress` only reads the row it is given and the route)
  (a, b) => a.r.spoken === b.r.spoken && a.r.memory === b.r.memory && a.r.cpu === b.r.cpu && a.r.pane === b.r.pane && a.r.program === b.r.program && a.r.split === b.r.split && a.r.current === b.r.current,
);

// the Tabs sheet's rows (ui/AllTabs.tsx), with two columns of numbers at the end
const useStyles = makeStyles((colors) => ({
  row: { minHeight: ROW_HEIGHT.regular, flexDirection: "row", alignItems: "center", gap: space.md, paddingVertical: 8, paddingHorizontal: space.lg },
  rowOn: { backgroundColor: colors.surface },
  lead: { width: 20, alignItems: "center" },
  text: { flex: 1, minWidth: 0 },
  name: { ...font.name, color: colors.textBright },
  numbers: { flexDirection: "row", gap: space.md },
  memory: { ...font.mono, color: colors.textBright, minWidth: 60, textAlign: "right" },
  cpu: { ...font.mono, color: colors.textMuted, minWidth: 40, textAlign: "right" },
  muted: { color: colors.textMuted, marginRight: 40 + space.md },
  under: { minWidth: 0, marginRight: 0, textAlign: "left" },
  away: { ...font.bodySmall, color: colors.textMuted, paddingTop: space.md },
}));
