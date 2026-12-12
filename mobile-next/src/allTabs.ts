import type { HostView } from "./fleet";
import type { Tab } from "./protocol/types";
import { tildePath } from "./chips";
import { focusPane, isAgentPane, paneKind, paneName, programName, sheetCounts, tabRow, type RowContext, type SheetFilter, type TabKind, type TabRow } from "./now";

// --- the Tabs sheet and Home (the Stitch "Top bar" Tab list and Home renders) ---------------------
// One computer's tabs: the Tabs sheet lists them in the computer's order (a split tab's panes
// indented under it, a search past five tabs); Home shows them as live cards under a state filter,
// what asks for you first as its own cards.

const firstLine = (s: string) => s.split("\n")[0]!.trim();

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
  /** It holds the pane under the sheet: tinted, with a ✓. */
  current: boolean;
  /** A split tab's panes, its indented rows (none for a tab of one pane, or past `TAB_LIST_SEARCH_FROM` tabs). */
  panes: PaneLine[];
  /** The pane on screen when it is one of this tab's. */
  onScreen: number | null;
  band: Band | null;
}

/** From this many tabs the Tabs sheet has its search and its "Showing 1–9 of 40" count, and a split tab says "2 panes" instead of listing them. */
export const TAB_LIST_SEARCH_FROM = 6;

export interface TabListModel {
  /** Every tab of the computer (the title's count). */
  total: number;
  /** The search field and the count show. */
  search: boolean;
  items: TabListItem[];
}

/**
 * The Tabs sheet (the Stitch "Top bar · Tab list" renders): one computer's tabs in its own order
 * (the desktop's), the current one tinted with a ✓, a split tab's panes indented under it; past
 * five tabs a search narrows them and a split tab says its pane count instead.
 */
export function tabList(host: HostView, ctx: RowContext, o: { query: string; current: Current | null }): TabListModel {
  const key = host.record.key;
  const rows = host.conn.status === "open" ? host.windows.flatMap((w) => w.tabs.map((t) => tabRow(host, t, ctx))) : [];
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
      current: here,
      panes: !search && r.tab.panes.length > 1 ? paneLines(r.tab) : [],
      onScreen: here ? o.current!.pane : null,
      band: narrowed ? null : { id: `${key}:${band}`, index: run.indexOf(r), count: run.length },
    };
  });
  return { total: rows.length, search, items };
}

/** The Tabs sheet's title: "Tabs · 4 on MacBook Pro". */
export const tabListTitle = (total: number, computer: string): string => `Tabs · ${total} on ${computer}`;

/** "Showing 1–9 of 40" (the Tab list 40 render's foot), for the rows `first`..`last` (0-based) in view. */
export function showingText(first: number, last: number, total: number): string {
  if (total === 0) return "Showing 0 of 0";
  const a = Math.min(Math.max(0, first), total - 1) + 1;
  const b = Math.min(Math.max(last, first), total - 1) + 1;
  return `Showing ${a}–${b} of ${total}`;
}

/** A state's badge on a Tabs row (the renders' pill): idle, working, needs you, failed. */
export const BADGE: Record<TabKind, string> = { idle: "idle", working: "working", needs: "needs you", failed: "failed" };

// --- Home (the Stitch "Top bar · Home" renders) -----------------------------------------------------

/** Home's filter (R7: the one segmented control): All, Needs you, Working, Failed. */
export type HomeFilter = Exclude<SheetFilter, "idle">;

export const HOME_FILTERS: readonly { filter: HomeFilter; text: string }[] = [
  { filter: "all", text: "All" },
  { filter: "needs", text: "Needs you" },
  { filter: "working", text: "Working" },
  { filter: "failed", text: "Failed" },
];

/**
 * Needs-you cards shown at once over the grid: one (the Stitch top-bar-home render; two pushed the
 * grid off a small phone at 100 tabs); the rest are one tap away ("3 more need you ›").
 */
export const NEEDS_SHOWN = 1;

export interface HomeModel {
  /** Every tab by state (the filter's counts; All is their sum). */
  counts: Record<SheetFilter, number>;
  /** The questions over the grid (All, no search): what asks, in the computer's order. */
  needs: TabRow[];
  /** Questions beyond `needs`. */
  moreNeeds: number;
  /** The live cards: the tabs the filter and the search leave, in the computer's order. */
  cards: TabRow[];
}

/**
 * Home: one computer's tabs as live cards, narrowed by the filter and the search; the tabs whose
 * question this device can answer get a Needs-you card over the grid (on All, not while
 * searching; the first `NEEDS_SHOWN`, then "3 more need you", which is the Needs you filter).
 */
export function homeModel(host: HostView | null, ctx: RowContext, o: { filter: HomeFilter; query: string }): HomeModel {
  const rows = host && host.conn.status === "open" ? host.windows.flatMap((w) => w.tabs.map((t) => tabRow(host, t, ctx))) : [];
  const cards = rows.filter((r) => (o.filter === "all" || r.kind === o.filter) && matchesSearch(r, o.query));
  // on All only: Needs you shows those tabs as the grid itself
  const asking = o.query.trim() === "" && o.filter === "all" ? rows.filter((r) => r.kind === "needs" && r.ask !== null && r.operate) : [];
  return { counts: sheetCounts(rows), needs: asking.slice(0, NEEDS_SHOWN), moreNeeds: Math.max(0, asking.length - NEEDS_SHOWN), cards };
}

/**
 * Whether Home's filter shows icons and numbers instead of words (R7, "when tight"): each of the
 * four equal segments must hold its words, the number and a dot, at the window's width.
 */
export function compactFilter(counts: Record<SheetFilter, number>, width: number, fontScale = 1): boolean {
  // the track: 16 pt screen margins, 4 pt in, 4 between; a segment's words in Geist 12 (≈ 6.4 pt a character), 8 pt for the dot, 12 pt in
  const segment = (width - 32 - 8 - 12) / 4;
  return HOME_FILTERS.some((f) => {
    const words = `${f.text} ${counts[f.filter]}`.length * 6.4 * fontScale + (f.filter === "all" ? 0 : 12);
    return words + 16 > segment;
  });
}

/** One run of a card's preview line, in a tone the card colours. */
export interface CardRun {
  text: string;
  tone: "dir" | "accent" | "text" | "muted" | "success" | "warning" | "error";
}

/** What a tab's live card shows of it (at most three lines, newest last), from what its pane reports. */
export function cardLines(r: Pick<TabRow, "tab" | "kind" | "agent" | "program">, home: string | null = null): CardRun[][] {
  const p = focusPane(r.tab);
  if (!p) return [];
  const folder = p.cwd ? tildePath(p.cwd, home) : null;
  const command = p.running ? (p.job ?? p.last_command) : (p.last_command ?? p.job);
  const lines: CardRun[][] = [];
  if (r.agent) lines.push([{ text: "◆ ", tone: "warning" }, { text: agentTitle(r.program), tone: "text" }]);
  else if (folder || command) lines.push([...(folder ? [{ text: folder, tone: "dir" as const }] : []), { text: folder ? " ❯ " : "❯ ", tone: "accent" }, { text: command ?? "", tone: "text" }]);
  switch (r.kind) {
    case "needs": {
      const w = p.waiting;
      if (w) lines.push([{ text: firstLine(w.prompt), tone: "text" }]);
      lines.push([{ text: "awaiting approval", tone: "warning" }]);
      break;
    }
    case "working": {
      const line = p.running?.line || p.running?.title || "";
      lines.push([{ text: "● ", tone: "accent" }, { text: line || "running…", tone: "muted" }]);
      break;
    }
    case "failed": {
      const f = r.tab.panes.find((q) => paneKind(q) === "failed") ?? p;
      lines.push([{ text: "✕ ", tone: "error" }, { text: `exit code ${f.last_exit ?? 1}`, tone: "error" }]);
      break;
    }
    case "idle":
      if (p.last_command && p.last_exit === 0) lines.push([{ text: "✓ ", tone: "success" }, { text: "done", tone: "muted" }]);
      else if (folder && !command) lines.push([{ text: "idle", tone: "muted" }]);
      break;
  }
  return lines.slice(-3);
}

const agentTitle = (program: string | null) => (program === "claude" || program === null ? "Claude" : program === "codex" ? "Codex" : program === "opencode" ? "OpenCode" : program);

/** The computer Home shows: the one whose pane was open last, else the first one reached, else the first paired. */
export function homeHost<T extends { record: { key: string }; conn: { status: string } }>(hosts: readonly T[], last: string | null): T | null {
  return hosts.find((h) => h.record.key === last) ?? hosts.find((h) => h.conn.status === "open") ?? hosts[0] ?? null;
}

/** "+1 other computer", "+2 other computers" (Home's computer card); "" with none. */
export const otherComputers = (n: number): string => (n <= 0 ? "" : `+${n} other ${n === 1 ? "computer" : "computers"}`);

/** From this many cards Home's title says which are in view. */
export const HOME_RANGE_FROM = 9;

/** Home's count of the cards in view when there are many ("12–19 of 100"); null when they all fit. */
export function rangeText(first: number, last: number, total: number, from = HOME_RANGE_FROM): string | null {
  if (total < from) return null;
  const a = Math.min(Math.max(0, first), total - 1) + 1;
  const b = Math.min(Math.max(last, first), total - 1) + 1;
  return `${a}–${b} of ${total}`;
}

/**
 * Home's cards in view, two to a row (a card counts once half of it shows): `y` the scroll offset,
 * `seen` the height of the list not under the dock, `top` where the first row starts, `row` a row's
 * height with its gap. Null when no card is half in view (the header fills the screen) or nothing is measured yet.
 */
export function cardsInView(y: number, seen: number, top: number, row: number, total: number): { first: number; last: number } | null {
  if (![y, seen, top, row].every(Number.isFinite) || row <= 0 || seen <= 0 || total <= 0) return null;
  const rows = Math.ceil(total / 2);
  const firstRow = Math.max(0, Math.ceil((y - top - row / 2) / row));
  const lastRow = Math.min(rows - 1, Math.floor((y + seen - top - row / 2) / row));
  if (lastRow < firstRow) return null;
  return { first: firstRow * 2, last: Math.min(total - 1, lastRow * 2 + 1) };
}
