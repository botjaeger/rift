// The phone-first views' models (the P1 Now, P3 Pane and P4 Computers boards): what needs the
// user, what runs, what finished; the pane pager. Pure.

import type { AskedView, HostView } from "./fleet";
import type { Pane, Tab, Waiting } from "./protocol/types";
import { paneHome, tildePath } from "./chips";
import { tabTitle } from "./topology";
import { formatClock } from "./ui/format";

/**
 * What runs in the pane, as people call it: its foreground program, unless that is no name
 * (Claude Code's process is called by its version, "2.1.296", and an agent installed with npm
 * "node"): then the first word of its command's last part ("cd x && claude" → "claude"); with no
 * program (a shell builtin such as `read`), the command's first word.
 */
export function programName(p: Pick<Pane, "job" | "last_command">): string | null {
  const parts = p.last_command?.split(/;|&&|\|\||\|/).map((x) => x.trim()).filter(Boolean) ?? [];
  const first = (s: string | undefined) => s?.split(/\s+/)[0]?.split("/").at(-1) || null;
  if (!p.job) return first(parts[0]);
  if (/^[\d.]+$/.test(p.job)) return first(parts.at(-1)) ?? p.job;
  const last = first(parts.at(-1));
  if (/^(node|bun|deno)$/i.test(p.job) && isAgentPane({ job: null, last_command: null }, last)) return last;
  return p.job;
}

/**
 * The program that runs in the pane now (`programName`), or null at its prompt: a mark follows
 * what runs, so the shell's `>_` comes back once Claude Code quits (its command stays the last one).
 */
export function runningProgram(p: Pick<Pane, "job" | "last_command" | "running">): string | null {
  return p.job || p.running ? programName(p) : null;
}

/**
 * When each idle agent stopped working (Now › Idle "12 min"), by row key: set when a row seen
 * working turns idle, dropped when it works again or leaves; an agent idle since before the app
 * saw it work has no time.
 */
export function trackIdle(
  since: Map<string, number>,
  seenWorking: Set<string>,
  working: readonly { key: string }[],
  idle: readonly { key: string }[],
  now: number,
): void {
  for (const r of working) {
    seenWorking.add(r.key);
    since.delete(r.key);
  }
  const idleKeys = new Set(idle.map((r) => r.key));
  for (const key of [...since.keys()]) if (!idleKeys.has(key)) since.delete(key);
  for (const key of idleKeys) if (!since.has(key) && seenWorking.has(key)) since.set(key, now);
}

/** When each agent was last seen to start working: `trackIdle` the other way round. */
export const workingSince = new Map<string, number>();
export const seenIdle = new Set<string>();

/** "now", "1 min", "4 min", "2 h", "yesterday", "3 d": how long ago, Now and Run style. */
export function agoShort(ms: number): string {
  const min = Math.floor(Math.max(0, ms) / 60_000);
  if (min < 1) return "now";
  if (min < 60) return `${min} min`;
  const h = Math.floor(min / 60);
  if (h < 24) return `${h} h`;
  const d = Math.floor(h / 24);
  return d === 1 ? "yesterday" : `${d} d`;
}

// --- the pane ------------------------------------------------------------------------------

/** What a pane is called in the pager ("claude"): its program, else its last command's first word. */
export function paneName(p: Pane, index: number): string {
  return programName(p) ?? `pane ${index + 1}`;
}

/** The pane a tab opens: its active pane, else its first. */
export function tabPane(tab: Tab): number | null {
  return (tab.panes.find((p) => p.active) ?? tab.panes[0])?.id ?? null;
}

// --- Portals and the Tabs sheet --------------------------------------------------------------
// One row per tab, in a state: what needs the user, what works, what failed, what waits.

/** A tab's state on Portals and the Tabs sheet. */
export type TabKind = "needs" | "working" | "failed" | "idle";

/** Idle agents' "since" (Idle 12m), kept across remounts for the app run. */
export const idleSince = new Map<string, number>();
export const seenWorking = new Set<string>();

const isLive = (p: Pane) => !!(p.running || p.job);
const isWorking = (p: Pane) => isLive(p) && !p.running?.idle;

/** Panes whose last command failed and that run nothing now. */
export function failedCount(tab: Tab): number {
  return tab.panes.filter((p) => !isLive(p) && p.last_exit !== null && p.last_exit !== 0).length;
}

/** Needs you, then working, then failed; a coding agent at its own prompt (or a quiet shell) is idle. */
export function tabKind(tab: Tab): TabKind {
  if (tab.panes.some((p) => p.waiting)) return "needs";
  if (tab.panes.some(isWorking)) return "working";
  if (failedCount(tab) > 0) return "failed";
  return "idle";
}

/** The pane that speaks for the tab: the one that asks, else works, else idles, else the active one. */
export function focusPane(tab: Tab): Pane | undefined {
  return (
    tab.panes.find((p) => p.waiting) ??
    tab.panes.find(isWorking) ??
    tab.panes.find((p) => p.running?.idle) ??
    tab.panes.find((p) => p.active) ??
    tab.panes[0]
  );
}

/** Coding agents get a logo tile, everything else the `>_` one. */
export const isAgentProgram = (program: string | null) => program === "claude" || program === "codex" || program === "opencode";
/** The agent an agent's pane is drawn as: its own name, else Claude (a wrapper's name can be a command). */
export const agentName = (program: string | null) => (isAgentPane({ job: null, last_command: null }, program) ? program! : "claude");

/**
 * The one test of whether a pane runs a coding agent: what the desktop says (`running.agent`, or
 * the session title only an agent's pane carries), else the program's name (`program`: the name
 * the caller already read, by default the pane's own).
 */
export function isAgentPane(p: Pick<Pane, "job" | "last_command" | "running">, program: string | null = programName(p)): boolean {
  return p.running?.agent === true || p.running?.title !== undefined || isAgentProgram(program);
}

/** "now", "2m", "3h", "4d": a short age for the state texts. */
export function agoCompact(ms: number): string {
  const min = Math.floor(Math.max(0, ms) / 60_000);
  if (min < 1) return "now";
  if (min < 60) return `${min}m`;
  const h = Math.floor(min / 60);
  return h < 24 ? `${h}h` : `${Math.floor(h / 24)}d`;
}

/** "Needs you · 2m", "Working 3:56", "Idle 12m", "2 failed": a row's state text (time parts only when known). */
export function stateText(kind: TabKind, o: { ageMs: number | null; elapsedMs: number | null; failed: number }): string {
  switch (kind) {
    case "needs":
      return o.ageMs === null ? "Needs you" : `Needs you · ${agoCompact(o.ageMs)}`;
    case "working":
      return o.elapsedMs === null ? "Working" : `Working ${formatClock(o.elapsedMs)}`;
    case "failed":
      return `${o.failed} failed`;
    case "idle":
      return o.ageMs === null ? "Idle" : `Idle ${agoCompact(o.ageMs)}`;
  }
}


/** One tab's row on Portals and in the Tabs sheet. */
export interface TabRow {
  /** `host:pane` of the pane that speaks for the tab, else `host:tabN`. */
  key: string;
  host: string;
  hostName: string;
  tab: Tab;
  /** The pane it opens, or null. */
  pane: number | null;
  title: string;
  kind: TabKind;
  agent: boolean;
  /** The program in the row's pane, for its mark. */
  program: string | null;
  /** The state in words ("Working 3:56"), for screen readers. */
  state: string;
  /** What the pane that speaks for the tab does, its pane count first: "2 panes · Waiting for you · Allow edits?". */
  line: string;
  /** The same without the pane count (a list that shows the count as its own mark). */
  paneLine: string;
  /** The short time beside the status mark: "3:56", "2m", "✕ 101", or "". */
  when: string;
  /**
   * How long it runs or rests, in minutes at least ("4m", "2h"), or "": a command since it started,
   * an agent since this phone saw it begin (the computer says only when the agent was opened).
   */
  age: string;
  /** The question of the asking pane, with the pane it was asked in. */
  ask: { pane: number; waiting: Waiting; program: string | null } | null;
  /** Whether this device may answer it. */
  operate: boolean;
  panes: number;
}

export interface RowContext {
  now: number;
  /** Several computers on screen: the lines drop what the computer's name already says. */
  multi: boolean;
  /** Epoch ms a question was first seen (fleet.waitingSince). */
  waitingSince: (host: string, pane: number, w: Waiting) => number | null;
  asked: readonly AskedView[];
}

const firstLine = (s: string) => s.split("\n")[0]!.trim();

/** One pane's state: what it asks, runs, failed at or waits on. */
export function paneKind(p: Pane): TabKind {
  if (p.waiting) return "needs";
  if (isWorking(p)) return "working";
  if (!isLive(p) && p.last_exit !== null && p.last_exit !== 0) return "failed";
  return "idle";
}

/** One pane as a row says it: its state, what it does (its program left out) and since when. */
export interface PaneSummary {
  kind: TabKind;
  program: string | null;
  agent: boolean;
  /** In words: "Waiting for you · Allow edits?", "cargo test · running", "cargo test · failed with 101", "Idle · last: ls". */
  activity: string;
  /** "Needs you · 2m": the state in words, for screen readers. */
  state: string;
  /** "2m", "3:56", "✕ 101", or "" when unknown. */
  when: string;
  /** `TabRow.age`. */
  age: string;
}

/** A pane's summary; `key`: its idle-since key (`host:pane`). */
export function paneSummary(host: string, p: Pane, ctx: RowContext, idle: ReadonlyMap<string, number> = idleSince): PaneSummary {
  const kind = paneKind(p);
  const program = runningProgram(p);
  const agent = isAgentPane(p, program);
  const cwd = p.cwd ? tildePath(p.cwd, paneHome(p)) : null;
  const command = p.last_command ?? p.job ?? "";
  let elapsedMs: number | null = null;
  if (kind === "working") {
    const at =
      p.running?.started != null
        ? p.running.started * 1000
        : (ctx.asked.find((a) => a.host === host && a.pane === p.id && a.command === command)?.at ?? null);
    elapsedMs = at === null ? null : ctx.now - at;
  }
  const since = kind === "needs" && p.waiting ? ctx.waitingSince(host, p.id, p.waiting) : kind === "idle" ? (idle.get(`${host}:${p.id}`) ?? null) : null;
  const ageMs = since === null ? null : ctx.now - since;
  const state = stateText(kind, { ageMs, elapsedMs, failed: kind === "failed" ? 1 : 0 });
  const detail = p.running?.line || p.running?.title || "";
  let activity: string;
  if (kind === "needs" && p.waiting) activity = ["Waiting for you", firstLine(p.waiting.prompt)].filter(Boolean).join(" · ");
  else if (kind === "working") activity = agent ? ["running", detail].filter(Boolean).join(" · ") : [command || p.job, "running", p.running?.line].filter(Boolean).join(" · ");
  else if (kind === "failed") activity = `${command} · failed with ${p.last_exit}`;
  else if (agent) activity = ["Idle", p.running?.title || "waiting for your prompt"].join(" · ");
  // an idle shell: the command it ran last, else where it is
  else activity = p.last_command ? `Idle · last: ${p.last_command}` : cwd ? `Idle · ${cwd}` : "Idle";
  const when =
    kind === "working" ? (elapsedMs === null ? "" : formatClock(elapsedMs)) : kind === "failed" ? `✕ ${p.last_exit}` : ageMs === null ? "" : agoCompact(ageMs);
  const begun = workingSince.get(`${host}:${p.id}`);
  const ms = kind === "idle" ? ageMs : kind !== "working" ? null : agent ? (begun === undefined ? null : ctx.now - begun) : elapsedMs;
  return { kind, program, agent, activity, state, when, age: ms === null || ms < 60_000 ? "" : agoCompact(ms) };
}

/**
 * Whether two builds of a row draw the same. Rows are built afresh on every publish of the app's
 * store and every clock tick; a list re-renders only the rows this says changed (a long list
 * re-rendered whole kept a phone's JS thread busy, and taps and drags waited behind it).
 */
export function sameTabRow(a: TabRow, b: TabRow): boolean {
  return (
    a.key === b.key &&
    a.host === b.host &&
    a.hostName === b.hostName &&
    a.pane === b.pane &&
    a.title === b.title &&
    a.kind === b.kind &&
    a.agent === b.agent &&
    a.program === b.program &&
    a.state === b.state &&
    a.line === b.line &&
    a.paneLine === b.paneLine &&
    a.when === b.when &&
    a.age === b.age &&
    a.operate === b.operate &&
    a.panes === b.panes &&
    a.tab.pinned === b.tab.pinned &&
    a.tab.index === b.tab.index &&
    a.ask?.pane === b.ask?.pane &&
    a.ask?.program === b.ask?.program &&
    a.ask?.waiting === b.ask?.waiting
  );
}

/** The tab's row. `idle`: the since-map of idle agents (`idleSince`). */
export function tabRow(h: HostView, tab: Tab, ctx: RowContext, idle: ReadonlyMap<string, number> = idleSince): TabRow {
  const host = h.record.key;
  const p = focusPane(tab);
  const kind = tabKind(tab);
  const pane = tabPane(tab) ?? p?.id ?? null;
  const key = tabKey(host, tab);
  const s = p ? paneSummary(host, p, ctx, idle) : null;
  const failed = failedCount(tab);
  // the tab's words come from its state (several panes can fail); the line from its lead pane
  const state = kind === "failed" ? stateText(kind, { ageMs: null, elapsedMs: null, failed }) : (s?.state ?? stateText(kind, { ageMs: null, elapsedMs: null, failed }));
  // the mark is the tab's: a failed tab whose speaking pane did not fail shows a failed pane's
  // time, and its line ("make · failed with 2"), so the words never say Idle beside a red ✕
  const failing = kind === "failed" && s?.kind !== "failed" ? tab.panes.find((q) => !isLive(q) && q.last_exit !== null && q.last_exit !== 0) : undefined;
  const fs = failing ? paneSummary(host, failing, ctx, idle) : null;
  const when = fs ? fs.when : (s?.when ?? "");
  const said = fs ?? s;
  const more = tab.panes.length > 1 ? `${tab.panes.length} panes · ` : "";
  // a tab named after its folder ("~", "rift") says no more for the folder leading its line
  const title = tabTitle(tab);
  const place = p?.cwd ? tildePath(p.cwd, paneHome(p)) : null;
  if (s && place && (place === title || place.split("/").at(-1) === title) && s.activity === `Idle · ${place}`) s.activity = "Idle";
  return {
    key,
    host,
    hostName: h.record.name,
    tab,
    pane,
    title,
    kind,
    agent: s?.agent ?? false,
    program: s?.program ?? null,
    state,
    // what the lead pane does, its program left to the row's tile (the New Portals board)
    line: said ? more + said.activity : more.replace(/ · $/, ""),
    paneLine: said?.activity ?? "",
    when,
    age: s?.age ?? "",
    ask: p?.waiting ? { pane: p.id, waiting: p.waiting, program: s?.program ?? null } : null,
    operate: (h.welcome?.permission ?? h.record.permission) === "operate",
    panes: tab.panes.length,
  };
}


/** A state filter (Home's, src/allTabs.ts), and the counts by state. */
export type SheetFilter = "all" | TabKind;

export function sheetCounts(rows: readonly { kind: TabKind }[]): Record<SheetFilter, number> {
  const n = { all: rows.length, needs: 0, working: 0, failed: 0, idle: 0 };
  for (const r of rows) n[r.kind]++;
  return n;
}

/** A tab's row key (`host:pane` of the pane that speaks for it): the keys of `trackIdle`. */
export function tabKey(host: string, tab: Tab): string {
  return `${host}:${focusPane(tab)?.id ?? `tab${tab.index}`}`;
}

// --- the pane's top: Back's badge and the tab switcher (the Main board) ------------------------

/** Back's badge: the tabs that need you, on every paired computer (the pane's own tab too). */
export function needTabs(hosts: readonly Pick<HostView, "windows">[]): number {
  let n = 0;
  for (const h of hosts) for (const w of h.windows) for (const t of w.tabs) if (t.panes.some((p) => p.waiting)) n++;
  return n;
}

/**
 * The switcher's second line (the Main, PaneAgent and PaneAsk boards): the tab's state, its place
 * and its panes, "Working · tab 1 of 3 · 2 panes"; an idle tab says its place alone, "tab 2 of 3".
 * One pane says nothing of panes. `program`: a full-screen program with its own keys on screen
 * (vim; the tab's name says it) says no state, "tab 3 of 3" (the PaneProgram board). `ageMs`: how
 * long its question has waited, "Needs you · 2m · tab 1 of 3" (the card above the command line
 * says no time of its own).
 */
export function switcherLine(tab: Tab, number: number, count: number, program: string | null = null, ageMs: number | null = null): string {
  const kind = tabKind(tab);
  const state = program !== null || kind === "idle" ? null : stateText(kind, { ageMs: kind === "needs" ? ageMs : null, elapsedMs: null, failed: failedCount(tab) });
  const panes = tab.panes.length;
  return [state, `tab ${number} of ${count}`, panes > 1 ? `${panes} panes` : null].filter((p) => p !== null).join(" · ");
}

/** The tab a swipe leads to from the `index`-th of `count` (0-based): the next or the previous, none past either end (no wrap). */
export function switcherStep(index: number, count: number, dir: 1 | -1): number | null {
  const to = index + dir;
  return index < 0 || to < 0 || to >= count ? null : to;
}
