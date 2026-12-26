// What the programs in a computer's tabs use (feature `usage`): This pane's Memory and CPU row and
// the sheet it opens. The numbers read as the computer's own card reads them
// (crates/rift-core/src/usage.rs).

import type { HostView } from "./fleet";
import { runningProgram, tabRow, type RowContext } from "./now";
import type { Pane, PaneUsage, Tab } from "./protocol/types";
import { spokenLabel } from "./ui/format";

/** Programs that only show another computer's shell: the desktop's own list (typing.rs, REMOTE). */
const REMOTE = new Set(["ssh", "autossh", "sshpass", "slogin", "telnet", "kubectl", "aws", "gcloud"]);

/** The last answer, by pane. */
export type UsageMap = ReadonlyMap<number, PaneUsage>;

const MB = 1024 * 1024;

/** Whole megabytes, rounded as shown: what the list sorts by, so no `3 MB` stands under a `2 MB`. */
const shownMb = (bytes: number): number => (bytes === 0 ? 0 : Math.max(1, Math.round(bytes / MB)));

/** `9 MB`, `640 MB`, `2.1 GB`. */
export function memoryText(bytes: number): string {
  const mb = bytes / MB;
  if (mb >= 999.5) return `${(mb / 1024).toFixed(1)} GB`;
  return `${shownMb(bytes)} MB`;
}

/** `140%`; `…` until the computer has looked twice. */
export const cpuText = (cpu: number | undefined): string => (cpu === undefined ? "…" : `${cpu}%`);

/** What a tab's panes use together: `kind` says why there are no numbers. */
export type TabUsage =
  | { kind: "measured"; memory: number; cpu: number | undefined }
  /** Every pane of it runs over ssh, or in WSL's Linux. */
  | { kind: "elsewhere"; where: string }
  /** No answer names it: the first one is on its way, or its shell ended. */
  | { kind: "unknown" };

export function tabUsage(tab: Pick<Tab, "panes">, usage: UsageMap | null): TabUsage {
  const known = tab.panes.flatMap((p) => usage?.get(p.id) ?? []);
  const measured = known.filter((u) => u.memory !== undefined);
  if (measured.length > 0) {
    const cpus = measured.flatMap((u) => u.cpu ?? []);
    return {
      kind: "measured",
      memory: measured.reduce((n, u) => n + u.memory!, 0),
      cpu: cpus.length > 0 ? cpus.reduce((n, c) => n + c, 0) : undefined,
    };
  }
  return known[0]?.elsewhere !== undefined ? { kind: "elsewhere", where: known[0].elsewhere } : { kind: "unknown" };
}

/**
 * This pane's Memory and CPU value ("2.1 GB · 140%"), `…` until the first answer; null: no row (a
 * pane on a server, or one whose shell ended). A pane that runs ssh has none from the start: no
 * row that comes and goes.
 */
export function paneUsageValue(pane: Pane, usage: UsageMap | null): string | null {
  if (usage === null) return REMOTE.has(runningProgram(pane) ?? "") ? null : "…";
  const u = usage.get(pane.id);
  return u?.memory === undefined ? null : `${memoryText(u.memory)} · ${cpuText(u.cpu)}`;
}

/** One tab of the Memory and CPU sheet. */
export interface UsageRow {
  key: string;
  name: string;
  /** The pane a tap opens. */
  pane: number | null;
  program: string | null;
  agent: boolean;
  split: boolean;
  /** It holds the pane under the sheet. */
  current: boolean;
  /** "2.7 GB"; "Remote" or "WSL" for a tab that is not measured; "…" before the first answer. */
  memory: string;
  /** "" for a tab that is not measured. */
  cpu: string;
  measured: boolean;
  spoken: string;
}

export interface UsageModel {
  rows: UsageRow[];
  /** "11.7 GB in 20 tabs". */
  total: string;
}

const CTX: RowContext = { now: 0, multi: false, waitingSince: () => null, asked: [] };

/**
 * The computer's tabs, the heaviest first. `first`, the sheet's first answer, sets the order and
 * keeps it: only the numbers change, so no row moves under the finger. A tab that came later is
 * last.
 */
export function usageModel(host: HostView, usage: UsageMap | null, first: UsageMap | null, here: number | null): UsageModel {
  const rows = host.windows.flatMap((w) =>
    w.tabs.map((tab) => {
      const r = tabRow(host, tab, CTX);
      const use = tabUsage(tab, usage);
      const current = here !== null && tab.panes.some((p) => p.id === here);
      const memory = use.kind === "measured" ? memoryText(use.memory) : use.kind === "elsewhere" ? (use.where === "wsl" ? "WSL" : "Remote") : usage === null ? "…" : "";
      const cpu = use.kind === "measured" ? cpuText(use.cpu) : "";
      const said =
        use.kind === "measured"
          ? [`${memory} memory`, use.cpu === undefined ? null : `${cpu} CPU`]
          : use.kind === "elsewhere"
            ? [use.where === "wsl" ? "in WSL, not measured" : "on a server, not measured"]
            : [];
      const was = tabUsage(tab, first);
      return {
        // whole megabytes, as shown: idle shells stay in the computer's order
        weight: was.kind === "measured" ? shownMb(was.memory) : was.kind === "unknown" ? -1 : -2,
        use,
        row: {
          key: r.key,
          name: r.title,
          pane: r.pane,
          program: r.program,
          agent: r.agent,
          split: tab.panes.length > 1,
          current,
          memory,
          cpu,
          measured: use.kind === "measured",
          spoken: spokenLabel(r.title, ...said, current && "current tab"),
        } satisfies UsageRow,
      };
    }),
  );
  const tabs = `${rows.length} ${rows.length === 1 ? "tab" : "tabs"}`;
  const measured = rows.flatMap((r) => (r.use.kind === "measured" ? [r.use.memory] : []));
  return {
    // (a stable sort: equal ones in the computer's order)
    rows: [...rows].sort((a, b) => b.weight - a.weight).map((r) => r.row),
    total: measured.length > 0 ? `${memoryText(measured.reduce((n, m) => n + m, 0))} in ${tabs}` : tabs,
  };
}
