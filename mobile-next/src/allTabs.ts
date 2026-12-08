import type { HostView } from "./fleet";
import type { Pane, Tab } from "./protocol/types";
import { focusPane, isAgentPane, paneKind, paneName, programName, sheetCounts, tabRow, type RowContext, type SheetFilter, type TabKind, type TabRow } from "./now";

// --- the All tabs sheet (the UxTabs board) -----------------------------------------------------
// Every tab of every paired computer in one list: grouped by computer, what waits for you first
// in each, the panes of a split tab under it, narrowed by a state filter and a search.

/** A tab's place in its computer's group: what needs you, then what works, what failed, what idles. */
const RANK: Record<TabKind, number> = { needs: 0, working: 1, failed: 2, idle: 3 };

/**
 * A row's second line as the board writes it: the state's word in its tone, then what it is
 * about. "Needs you · Create file docs/json.md?", "Working · Running tests…", "exit 1 · pnpm
 * test --run"; an idle tab has no word, only what it last did.
 */
export interface StateLine {
  /** "Needs you", "Working", "exit 1"; null for an idle tab. */
  word: string | null;
  tone: TabKind;
  /** What follows the word ("" when nothing is known). */
  rest: string;
}

const firstLine = (s: string) => s.split("\n")[0]!.trim();

/** The pane that failed and runs nothing now (the tab's red). */
const failedPane = (tab: Tab): Pane | undefined => tab.panes.find((p) => paneKind(p) === "failed");

export function stateLine(r: Pick<TabRow, "tab" | "kind" | "paneLine">): StateLine {
  const tab = r.tab;
  switch (r.kind) {
    case "needs": {
      const p = tab.panes.find((q) => q.waiting);
      return { word: "Needs you", tone: "needs", rest: p?.waiting ? firstLine(p.waiting.prompt) : "" };
    }
    case "working": {
      const p = tab.panes.find((q) => paneKind(q) === "working") ?? focusPane(tab);
      if (!p) return { word: "Working", tone: "working", rest: "" };
      const agent = isAgentPane(p);
      const command = p.last_command ?? p.job ?? "";
      const detail = p.running?.line || p.running?.title || "";
      // an agent says what it does; a shell names its command first
      const rest = agent ? detail : [command, p.running?.line].filter(Boolean).join(" · ");
      return { word: "Working", tone: "working", rest };
    }
    case "failed": {
      const p = failedPane(tab);
      return { word: p ? `exit ${p.last_exit}` : "Failed", tone: "failed", rest: p?.last_command ?? p?.job ?? "" };
    }
    case "idle": {
      // the AllTabs boards: "Idle" in the idle green, then the last command or the folder
      const m = /^Idle(?: · (.*))?$/s.exec(r.paneLine);
      return m ? { word: "Idle", tone: "idle", rest: m[1] ?? "" } : { word: null, tone: "idle", rest: r.paneLine };
    }
  }
}

/** One pane of a split tab, as its line under the tab says it. */
export interface PaneLine {
  id: number;
  /** 1-based, in the tab. */
  number: number;
  name: string;
  program: string | null;
  agent: boolean;
  kind: TabKind;
}

export function paneLines(tab: Tab): PaneLine[] {
  return tab.panes.map((p, i) => {
    const program = programName(p);
    return { id: p.id, number: i + 1, name: paneName(p, i), program, agent: isAgentPane(p, program), kind: paneKind(p) };
  });
}

/** Whether a row answers the search: its name, what it does, any pane's folder or program, or its computer's name. */
export function matchesSearch(r: TabRow, q: string): boolean {
  const s = q.trim().toLowerCase();
  if (!s) return true;
  const panes = r.tab.panes.flatMap((p) => [p.cwd ?? "", programName(p) ?? ""]);
  return [r.title, r.line, r.hostName, ...panes].some((t) => t.toLowerCase().includes(s));
}

/** The pane on screen under the sheet (or opened last), which marks its tab as the current one. */
export interface Current {
  host: string;
  pane: number;
}

/** Where a tab sits in its computer's card: the first and the last draw its rounded ends. */
interface Edge {
  first: boolean;
  last: boolean;
}

/**
 * A tab's place among the tabs it can be dragged between: the run of its computer's tabs in the
 * same state (the sheet's order puts what needs you first) and pinned or not, as the computer
 * keeps pinned tabs first. Only on the whole list (a filter or a search shows a part of it).
 */
export interface Band {
  id: string;
  index: number;
  count: number;
}

export type SheetItem =
  | { type: "group"; key: string; host: HostView; reachable: boolean; tabs: number }
  | ({
      type: "tab";
      key: string;
      row: TabRow;
      current: boolean;
      /** A split tab's panes, its lines under it (none for a tab of one pane). */
      panes: PaneLine[];
      /** The pane on screen when it is one of this tab's. */
      onScreen: number | null;
      band: Band | null;
    } & Edge);

export interface AllTabsModel {
  /** Every tab of every reachable computer, by state (the filter chips' counts). */
  counts: Record<SheetFilter, number>;
  /** Paired computers. */
  computers: number;
  /** Tabs of the reachable computers. */
  tabs: number;
  /** The list: each computer's header, then its tabs (and the panes of a split one). */
  items: SheetItem[];
  /** Tabs the filter and the search leave (0 with a filter or search on: the empty line shows). */
  shown: number;
}

/** A computer's tabs in the sheet's order: what waits for you first, then the computer's tab order. */
export function groupOrder<T extends { kind: TabKind }>(rows: readonly T[]): T[] {
  return rows
    .map((r, i) => ({ r, i }))
    .sort((a, b) => RANK[a.r.kind] - RANK[b.r.kind] || a.i - b.i)
    .map((x) => x.r);
}

/**
 * The All tabs sheet's list. Computers it reaches come first (paired order otherwise). With the
 * whole list showing, every computer has its header (one it cannot reach carries its fix there);
 * a filter or a search shows only the computers with a tab that answers it.
 */
export function allTabs(
  hosts: readonly HostView[],
  ctx: RowContext,
  o: { filter: SheetFilter; query: string; current: Current | null },
): AllTabsModel {
  const reachable = (h: HostView) => h.conn.status === "open";
  const ordered = [...hosts.filter(reachable), ...hosts.filter((h) => !reachable(h))];
  const groups = ordered.map((h) => ({
    host: h,
    rows: reachable(h) ? h.windows.flatMap((w) => w.tabs.map((t) => tabRow(h, t, ctx))) : [],
  }));
  const all = groups.flatMap((g) => g.rows);
  const narrowed = o.filter !== "all" || o.query.trim() !== "";
  const items: SheetItem[] = [];
  let shown = 0;
  for (const g of groups) {
    const key = g.host.record.key;
    const rows = groupOrder(g.rows.filter((r) => (o.filter === "all" || r.kind === o.filter) && matchesSearch(r, o.query)));
    if (narrowed && rows.length === 0) continue;
    shown += rows.length;
    items.push({ type: "group", key: `group:${key}`, host: g.host, reachable: reachable(g.host), tabs: g.rows.length });
    // the runs of tabs dragged among each other (whole list only)
    const bandOf = (r: TabRow) => `${r.kind}:${r.tab.pinned ? "pinned" : "tab"}`;
    const bands: string[] = [];
    rows.forEach((r, i) => bands.push(i > 0 && bandOf(r) === bandOf(rows[i - 1]!) ? bands[i - 1]! : `${key}:${i}`));
    rows.forEach((r, i) => {
      const here = o.current !== null && o.current.host === key && r.tab.panes.some((p) => p.id === o.current!.pane);
      const band = bands[i]!;
      const members = bands.filter((b) => b === band).length;
      items.push({
        type: "tab",
        key: `tab:${r.key}`,
        row: r,
        current: here,
        panes: r.tab.panes.length > 1 ? paneLines(r.tab) : [],
        onScreen: here ? o.current!.pane : null,
        band: narrowed ? null : { id: band, index: i - bands.indexOf(band), count: members },
        first: i === 0,
        last: i === rows.length - 1,
      });
    });
  }
  return { counts: sheetCounts(all), computers: hosts.length, tabs: all.length, items, shown };
}

/** "2 computers · 7 tabs". */
export function sheetSubtitle(computers: number, tabs: number): string {
  return `${computers} ${computers === 1 ? "computer" : "computers"} · ${tabs} ${tabs === 1 ? "tab" : "tabs"}`;
}
