import { useRouter } from "expo-router";
import { useState } from "react";
import { ScrollView, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { runCryptoBench, type BenchResult } from "@/bench";
import { randomBytes } from "@/runtime";
import { Button } from "@/ui/Button";
import { ErrorText } from "@/ui/Notice";
import { CardBox, Group, NavRow, Row } from "@/ui/Rows";
import { PageHeader } from "@/ui/Screen";
import { ui, makeStyles } from "@/ui/theme";

/**
 * Hidden diagnostics (rift://diagnostics): how fast this device's JavaScript engine runs the
 * transport. A snapshot is at most 1 MiB; the gateway's frames are this size or smaller. The
 * app's own page header: the system bar it had named Back after the page under it.
 */
export default function DiagnosticsScreen() {
  const styles = useStyles();
  const router = useRouter();
  const insets = useSafeAreaInsets();
  const [runs, setRuns] = useState<BenchResult[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const run = () => {
    setBusy(true);
    setError(null);
    // Let the button show its busy state before the synchronous work starts.
    setTimeout(() => {
      try {
        setRuns((r) => [...r, runCryptoBench(randomBytes, () => performance.now())]);
      } catch (e) {
        setError(e instanceof Error ? e.message : String(e));
      } finally {
        setBusy(false);
      }
    }, 50);
  };

  return (
    <View style={styles.fill}>
      <PageHeader title="Diagnostics" back={() => (router.canGoBack() ? router.back() : router.replace("/"))} />
      <ScrollView style={styles.fill} contentContainerStyle={[styles.content, { paddingBottom: insets.bottom + 24 }]}>
        {/* the Diagnostics board: what it measures as a row under Encryption, then Run */}
        <Group title="Encryption">
          <CardBox>
            <Row first>
              <View style={styles.text}>
                <Text style={styles.label}>Crypto benchmark</Text>
                <Text style={styles.lead}>One handshake, then 1 MiB in 65 000-byte chunks</Text>
              </View>
            </Row>
          </CardBox>
        </Group>
        <View style={styles.run}>
          <Button variant="primary" label={busy ? "Running…" : "Run"} accessibilityLabel={busy ? "Running the crypto benchmark" : "Run the crypto benchmark"} disabled={busy} onPress={run} />
        </View>
        {error ? <ErrorText style={styles.error}>{error}</ErrorText> : null}
        {/* the board's RUN 1 · RUST: label/value rows, the numbers in JetBrains Mono */}
        {runs.map((r, n) => (
          <Group key={n} title={`Run ${n + 1} · ${r.engine}`} style={styles.result}>
            <CardBox>
              <NavRow first label="Handshake" value={`${r.handshakeMs.toFixed(1)} ms`} monoValue accessibilityLabel={`handshake ${r.handshakeMs.toFixed(1)} ms`} />
              <NavRow label="Seal 1 MiB" value={`${r.sealMs.toFixed(1)} ms`} monoValue accessibilityLabel={`seal ${r.sealMs.toFixed(1)} ms`} />
              <NavRow label="Open 1 MiB" value={`${r.openMs.toFixed(1)} ms`} monoValue accessibilityLabel={`open ${r.openMs.toFixed(1)} ms`} />
              <NavRow
                label="Throughput"
                value={`${r.mibPerSecond.toFixed(0)} MiB/s`}
                monoValue
                accessibilityLabel={`throughput ${r.mibPerSecond.toFixed(0)} MiB per second`}
              />
            </CardBox>
          </Group>
        ))}
      </ScrollView>
    </View>
  );
}

const useStyles = makeStyles((colors) => ({
  fill: { flex: 1, backgroundColor: colors.bg },
  // the Diagnostics board, in a 12 pt gutter (captions 20 in): the caption 18 under the header,
  // Run 16 pt from the page's edge and 12 under the card, a run's caption 18 under Run
  content: { paddingTop: 18, paddingHorizontal: 12, maxWidth: 720, width: "100%", alignSelf: "center" },
  text: { flex: 1, gap: 2 },
  // `.row .a` and `.s`
  label: { fontFamily: ui(400), color: colors.textBright, fontSize: 15, lineHeight: 20 },
  lead: { fontFamily: ui(400), color: colors.textMuted, fontSize: 13, lineHeight: 17 },
  run: { paddingTop: 12, paddingHorizontal: 4 },
  error: { paddingTop: 8, paddingHorizontal: 8 },
  result: { marginTop: 18 },
}));
