import type { HostView } from "./fleet";
import type { Pane, Tab, Waiting } from "./protocol/types";
import { tildePath } from "./chips";
import { folderName } from "./launch";
import { focusPane, isAgentPane, paneKind, paneName, programName, sheetCounts, tabRow, type RowContext, type SheetFilter, type TabKind, type TabRow } from "./now";
import { programTitle } from "./paneView";

// --- the Tabs sheet and Home --------------------------------------------------------------------
// One computer's tabs: the Tabs sheet lists them in the computer's order (a split tab's panes as
// buttons on its line, a search past five tabs); Home shows them as a list or a grid under a state
// filter, what waits for you first.

const firstLine = (s: string) => s.split("\n")[0]!.trim();

/** One pane of a split tab, as its button on the tab's line says it. */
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

/**
 * A tab's place among the tabs it can be dragged between: the run of its computer's tabs that are
 * pinned or not, as the computer keeps pinned tabs first. Only on the whole list (a search shows a
 * part of it).
 */
export interface Band {
  id: string;
  index: number;
  count: number;
}

/** One row of the Tabs sheet. */
export interface TabListItem {
  key: string;
  row: TabRow;
  /** Another tab has its name: its row says its folder. */
  twin: boolean;
  /** It holds the pane under the sheet. */
  current: boolean;
  /** A split tab's panes, its buttons (none for a tab of one pane). */
  panes: PaneLine[];
  /** The pane on screen when it is one of this tab's. */
  onScreen: number | null;
  band: Band | null;
}

/** From this many tabs the Tabs sheet has its search. */
export const TAB_LIST_SEARCH_FROM = 6;

export interface TabListModel {
  /** Every tab of the computer. */
  total: number;
  /** The search field shows. */
  search: boolean;
  items: TabListItem[];
}

/**
 * The Tabs sheet: one computer's tabs in its own order (the desktop's), a split tab's panes as
 * buttons on its line; past five tabs a search narrows them. Two tabs of one name say their
 * folders (`twin`).
 */
export function tabList(host: HostView, ctx: RowContext, o: { query: string; current: Current | null }): TabListModel {
  const key = host.record.key;
  const rows = host.conn.status === "open" || host.quiet ? host.windows.flatMap((w) => w.tabs.map((t) => tabRow(host, t, ctx))) : [];
  const search = rows.length >= TAB_LIST_SEARCH_FROM;
  const narrowed = search && o.query.trim() !== "";
  const shown = narrowed ? rows.filter((r) => matchesSearch(r, o.query)) : rows;
  const bandOf = (r: TabRow) => (r.tab.pinned ? "pinned" : "tab");
  const members = (b: string) => rows.filter((r) => bandOf(r) === b);
  const items = shown.map((r): TabListItem => {
    const here = o.current !== null && o.current.host === key && r.tab.panes.some((p) => p.id === o.current!.pane);
    const band = bandOf(r);
    const run = members(band);
    return {
      key: `tab:${r.key}`,
      row: r,
      twin: rows.some((o) => o !== r && o.title === r.title),
      current: here,
      panes: r.tab.panes.length > 1 ? paneLines(r.tab) : [],
      onScreen: here ? o.current!.pane : null,
      band: narrowed ? null : { id: `${key}:${band}`, index: run.indexOf(r), count: run.length },
    };
  });
  return { total: rows.length, search, items };
}

/** A split tab shows up to this many pane buttons on its line; more: the first `PANE_CHIPS_SHOWN`, then "+N". */
export const PANE_CHIPS_MAX = 4;
export const PANE_CHIPS_SHOWN = 3;

const URGENT: Record<TabKind, number> = { needs: 3, failed: 2, working: 1, idle: 0 };

/** A split tab's pane buttons on its line: all of them up to `PANE_CHIPS_MAX`, else the first three and the rest folded into "+N", which carries the most urgent state it hides. */
export function paneChips(panes: readonly PaneLine[]): { shown: PaneLine[]; more: { count: number; kind: TabKind } | null } {
  if (panes.length <= PANE_CHIPS_MAX) return { shown: [...panes], more: null };
  const hidden = panes.slice(PANE_CHIPS_SHOWN);
  const kind = hidden.reduce<TabKind>((k, p) => (URGENT[p.kind] > URGENT[k] ? p.kind : k), "idle");
  return { shown: panes.slice(0, PANE_CHIPS_SHOWN), more: { count: hidden.length, kind } };
}

// --- Home -------------------------------------------------------------------------------------------

/** Home's filter: every tab, or the ones in one state. */
export type HomeFilter = SheetFilter;

export const HOME_FILTERS: readonly { filter: HomeFilter; text: string }[] = [
  { filter: "all", text: "All" },
  { filter: "needs", text: "Waiting" },
  { filter: "working", text: "Running" },
  { filter: "failed", text: "Failed" },
  { filter: "idle", text: "Idle" },
];

/** From this many tabs Home's rows are the one-line ones. */
export const HOME_COMPACT_FROM = 9;
/** Up to this many tabs a row has room for its last output. */
export const HOME_PEEK_TO = 4;

export interface HomeModel {
  /** Every tab by state (the filter's counts; All is their sum). */
  counts: Record<HomeFilter, number>;
  /** The tabs the filter and the search leave: what waits for you, then what failed, then the rest, each in the computer's order. */
  rows: TabRow[];
  /** One line a row. */
  compact: boolean;
  /** Room for each tab's last output. */
  roomy: boolean;
  /** The computer does not answer: the last tabs known, without their states (they can have changed). */
  last: boolean;
}

/** What a tab says while its computer does not answer: its name and its mark, no state. */
const stale = (r: TabRow): TabRow => ({ ...r, kind: "idle", state: "", age: "", when: "", ask: null });

/** `host`'s tabs as the phone can show them now: the computer's own, else the last ones it had. */
export function knownWindows(host: Pick<HostView, "conn" | "quiet" | "topology" | "windows" | "remembered">): { windows: HostView["windows"]; last: boolean } {
  const live = host.quiet || (host.conn.status === "open" && (host.topology || host.windows.length > 0));
  if (live) return { windows: host.windows, last: false };
  return { windows: host.windows.length > 0 ? host.windows : (host.remembered ?? []), last: true };
}

const RANK: Record<TabKind, number> = { needs: 0, failed: 1, working: 2, idle: 2 };

/** Home: one computer's tabs, narrowed by the filter and the search. */
export function homeModel(host: HostView | null, ctx: RowContext, o: { filter: HomeFilter; query: string }): HomeModel {
  const known = host ? knownWindows(host) : { windows: [], last: false };
  const made = host ? known.windows.flatMap((w) => w.tabs.map((t) => tabRow(host, t, ctx))) : [];
  const all = known.last ? made.map(stale) : made;
  const rows = all.filter((r) => (known.last || o.filter === "all" || r.kind === o.filter) && matchesSearch(r, o.query)).sort((a, b) => RANK[a.kind] - RANK[b.kind]);
  return { counts: sheetCounts(all), rows, compact: all.length >= HOME_COMPACT_FROM, roomy: all.length <= HOME_PEEK_TO && !known.last, last: known.last };
}

/**
 * Where Move Up and Move Down take a row of Home: the place (the computer's own index) of the row
 * above or below it. Null where the list would not change by it: another state stands there (Home
 * sorts by state first), or a pinned tab beside one that is not.
 */
export function homeMoves(rows: readonly TabRow[], r: TabRow): { up: number | null; down: number | null } {
  const at = rows.findIndex((x) => x.key === r.key);
  const to = (n: number) => {
    const o = rows[n];
    return at === -1 || !o || RANK[o.kind] !== RANK[r.kind] || !!o.tab.pinned !== !!r.tab.pinned ? null : o.tab.index;
  };
  return { up: to(at - 1), down: to(at + 1) };
}

const speaker = (r: Pick<TabRow, "tab" | "pane">) => r.tab.panes.find((q) => q.id === r.pane) ?? focusPane(r.tab);

/** The pane whose command failed, in a tab that says so. */
const failedPane = (r: Pick<TabRow, "tab" | "kind">) => (r.kind === "failed" ? r.tab.panes.find((q) => paneKind(q) === "failed") : undefined);

/** What a row says under its tab's name. */
export interface RowDetail {
  /** Its folder when another tab has the same name, and its pane count when it is split ("~/a/api", "2 panes"). */
  place: string | null;
  /** The question it asks, what failed, an agent's session, the command that runs or ran last. */
  text: string;
  /** Words (a question, a session's name), not a command: set in the interface font. */
  words: boolean;
}

export function rowDetail(r: TabRow, rows: readonly TabRow[], home: string | null): RowDetail {
  const p = focusPane(r.tab);
  const cwd = speaker(r)?.cwd ?? null;
  const twin = cwd !== null && rows.some((o) => o !== r && o.title === r.title && (speaker(o)?.cwd ?? null) !== cwd);
  const place = [twin ? tildePath(cwd, home) : null, r.tab.panes.length > 1 ? `${r.tab.panes.length} panes` : null].filter(Boolean).join(" · ") || null;
  const failed = failedPane(r);
  if (r.kind === "needs" && p?.waiting) return { place, text: question(p.waiting), words: true };
  if (failed) return { place, text: `${firstLine(failed.last_command ?? "shell")} · exit ${failed.last_exit ?? 1}`, words: false };
  if (r.agent) return { place, text: firstLine(p?.running?.title ?? "") || programTitle(r.program ?? "claude"), words: true };
  // a tab remembered from the last start has no folder and no command
  return { place, text: firstLine(p?.last_command ?? "") || p?.job || (p?.cwd === null && p.last_command === null ? "" : "shell"), words: false };
}

const question = (w: Waiting) => firstLine(w.prompt) || (w.kind === "password" ? "Password:" : "Waiting for you");

/**
 * The running command's last line, unless it says nothing: the computer reads it at the cursor, where
 * an agent's is its own input ("❯ ", a box's edge).
 */
const lastLine = (p: Pane | undefined): string => {
  const line = firstLine(p?.running?.line ?? "");
  return /^[❯›>│┃|⏵╭╰╮╯─━]/.test(line) || !/[\p{L}\p{N}]/u.test(line) ? "" : line;
};

/** One run of a preview line, in a tone the terminal colours. */
export interface PreviewRun {
  text: string;
  tone: "ink" | "dim" | "red" | "green" | "yellow" | "blue" | "cyan";
}

/**
 * What a tab's pane shows, from what the computer reports of it (at most `max` lines, newest last):
 * a question and its answers, a failed command and its exit code, a running command's last line,
 * or the last command. Never an empty prompt: a shell that ran nothing says its folder.
 */
export function previewLines(r: Pick<TabRow, "tab" | "kind" | "agent" | "program">, max: number, home: string | null = null): PreviewRun[][] {
  const failed = failedPane(r);
  const p = failed ?? focusPane(r.tab);
  if (!p || max <= 0) return [];
  const run = (text: string, tone: PreviewRun["tone"] = "ink"): PreviewRun => ({ text, tone });
  const prompt = (command: string) => [...(p.cwd ? [run(`${folderName(tildePath(p.cwd, home))} `, "blue")] : []), run(`❯ ${firstLine(command)}`)];
  const w = r.kind === "needs" ? p.waiting : undefined;
  if (w) {
    const choices = w.choices.map((c, i) => run(`${i === w.selected ? "❯ " : "  "}${w.numbered ? `${i + 1}. ` : ""}${firstLine(c)}`, i === w.selected ? "cyan" : "ink"));
    const asked = [[run(question(w), "yellow")], ...(choices.length ? [choices] : [])].slice(0, max);
    const before = max > 3 ? w.context.filter((l) => l.trim() && firstLine(l) !== firstLine(w.prompt)).slice(asked.length - max) : [];
    return [...before.map((l) => [run(l)]), ...asked];
  }
  if (failed) {
    const exit = run(`exit code ${p.last_exit ?? 1}`, "red");
    return max === 1 ? [[run(`${firstLine(p.last_command ?? "")}  `), exit]] : [prompt(p.last_command ?? ""), [exit]].slice(0, max);
  }
  if (r.agent) {
    const said = lastLine(p) || p.running?.title;
    return said ? [[run("● "), run(firstLine(said))]] : [];
  }
  const command = firstLine(p.last_command ?? "") || p.job;
  const line = p.running || p.job ? lastLine(p) : "";
  if (command) return [prompt(command), ...(line ? [[run(line)]] : [])].slice(-max);
  return p.cwd ? [[run(tildePath(p.cwd, home), "blue")]] : [];
}

/**
 * A roomy row's last output, at most two lines (`HOME_PEEK_TO`): what led to a question and its
 * answers, or a running program's last line. Its second line says the rest.
 */
export function peekLines(r: Pick<TabRow, "tab" | "kind" | "agent" | "program">): PreviewRun[][] {
  if (r.kind === "failed") return [];
  const p = focusPane(r.tab);
  if (r.kind === "needs" && p?.waiting) {
    const asked = question(p.waiting);
    return previewLines(r, 5).filter((l) => l[0]?.text !== asked).slice(-2);
  }
  const line = lastLine(p);
  return line && line !== p?.running?.title ? [[...(r.agent ? [{ text: "● ", tone: "ink" as const }] : []), { text: line, tone: "ink" }]] : [];
}

/** The computer Home shows: the one whose pane was open last, else the first one reached, else the first paired. */
export function homeHost<T extends { record: { key: string }; conn: { status: string } }>(hosts: readonly T[], last: string | null): T | null {
  return hosts.find((h) => h.record.key === last) ?? hosts.find((h) => h.conn.status === "open") ?? hosts[0] ?? null;
}
