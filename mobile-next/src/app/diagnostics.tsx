import { useState } from "react";
import { runCryptoBench, type BenchResult } from "@/bench";
import { randomBytes } from "@/runtime";
import { Button } from "@/ui/Button";
import { ErrorText } from "@/ui/Notice";
import { NavRow, PageGroup, RowCard, SettingsPage } from "@/ui/Rows";

/**
 * Hidden diagnostics (rift://diagnostics): how fast this device's JavaScript engine runs the
 * transport. A snapshot is at most 1 MiB; the gateway's frames are this size or smaller. The
 * app's own page header: the system bar it had named Back after the page under it.
 */
export default function DiagnosticsScreen() {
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
    <SettingsPage
      title="Diagnostics"
      footer={<Button variant="primary" label={busy ? "Running…" : "Run"} accessibilityLabel={busy ? "Running the crypto benchmark" : "Run the crypto benchmark"} disabled={busy} onPress={run} />}
    >
      <PageGroup title="Encryption">
        <RowCard>
          <NavRow label="Crypto benchmark" detail="One handshake, then 1 MiB in 65 000-byte chunks" />
        </RowCard>
      </PageGroup>
      {error ? <ErrorText>{error}</ErrorText> : null}
      {runs.map((r, n) => (
        <PageGroup key={n} title={`Run ${n + 1} · ${r.engine}`}>
          <RowCard>
            <NavRow label="Handshake" value={`${r.handshakeMs.toFixed(1)}ms`} monoValue accessibilityLabel={`handshake ${r.handshakeMs.toFixed(1)} ms`} />
          </RowCard>
          <RowCard>
            <NavRow label="Seal 1 MiB" value={`${r.sealMs.toFixed(1)}ms`} monoValue accessibilityLabel={`seal ${r.sealMs.toFixed(1)} ms`} />
          </RowCard>
          <RowCard>
            <NavRow label="Open 1 MiB" value={`${r.openMs.toFixed(1)}ms`} monoValue accessibilityLabel={`open ${r.openMs.toFixed(1)} ms`} />
          </RowCard>
          <RowCard>
            <NavRow label="Throughput" value={`${r.mibPerSecond.toFixed(0)} MiB/s`} monoValue accessibilityLabel={`throughput ${r.mibPerSecond.toFixed(0)} MiB per second`} />
          </RowCard>
        </PageGroup>
      ))}
    </SettingsPage>
  );
}
