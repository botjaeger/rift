// The Computers page's logic (app/computers.tsx), free of React Native imports: each computer's
// line and needs-you count, the pane a switch to it lands on, and the pane last shown on each
// computer (stored, so a switch after a restart still lands where you were).

import type { ConnState } from "./protocol/client";
import type { Window } from "./protocol/types";
import type { KeyValueStore, LastView } from "./stores";
import { MONTHS } from "./months";
import { tabsText } from "./ui/connStatus";

/** Where the pane last shown on each computer is kept: `{ [host]: pane }`. */
export const HOST_PANES_KEY = "rift.hostPanes";

/** At most this many computers are remembered (the phone pairs a handful; a bound for a corrupt file). */
export const HOST_PANES_MAX = 64;

export type HostPanes = Readonly<Record<string, number>>;

/** The stored map, or an empty one for anything that is not one (a corrupt or foreign value). */
export function parseHostPanes(text: string | null): HostPanes {
  if (!text) return {};
  let v: unknown;
  try {
    v = JSON.parse(text);
  } catch {
    return {};
  }
  if (typeof v !== "object" || v === null || Array.isArray(v)) return {};
  const out: Record<string, number> = {};
  for (const [k, p] of Object.entries(v).slice(0, HOST_PANES_MAX)) {
    if (typeof p === "number" && Number.isSafeInteger(p) && p >= 0 && k.length > 0 && k.length <= 256) out[k] = p;
  }
  return out;
}

/** The map with `view`'s pane as its computer's last one (unchanged, the same object, when it already is or `view` has no pane). */
export function rememberPane(map: HostPanes, view: LastView | null): HostPanes {
  if (!view || view.pane === null || map[view.host] === view.pane) return map;
  const next: Record<string, number> = { ...map, [view.host]: view.pane };
  const keys = Object.keys(next);
  // the oldest entries go first past the bound (insertion order; the newest is re-added last)
  if (keys.length > HOST_PANES_MAX) {
    delete next[view.host];
    for (const k of keys.slice(0, keys.length - HOST_PANES_MAX)) delete next[k];
    next[view.host] = view.pane;
  }
  return next;
}

/** The map without the computers no longer paired. */
export function keepPaired(map: HostPanes, paired: readonly string[]): HostPanes {
  const keep = new Set(paired);
  return Object.keys(map).every((k) => keep.has(k)) ? map : Object.fromEntries(Object.entries(map).filter(([k]) => keep.has(k)));
}

const allPanes = (windows: readonly Window[]) => windows.flatMap((w) => w.tabs.flatMap((t) => t.panes));

/** How many of a computer's panes wait for you (a question, a password). */
export function needsYouCount(windows: readonly Window[]): number {
  return allPanes(windows).filter((p) => p.waiting).length;
}

/**
 * The pane a switch to a computer lands on: the one last shown on it while that pane is still
 * there (or the computer's tabs are not known yet: offline, it reopens when it is back), else
 * its active tab's active pane, else its first pane; null when it has none (its tab list then).
 */
export function switchTarget(windows: readonly Window[], known: boolean, last: number | undefined): number | null {
  const panes = allPanes(windows);
  if (last !== undefined && (!known || panes.some((p) => p.id === last))) return last;
  for (const w of windows) {
    const tab = w.tabs.find((t) => t.active) ?? w.tabs[0];
    const pane = tab?.panes.find((p) => p.active) ?? tab?.panes[0];
    if (pane) return pane.id;
  }
  return null;
}

/** The round trip of the path in use, once a ping came back (ms, rounded), else null. */
export function roundTrip(conn: Pick<ConnState, "paths">): number | null {
  const ms = conn.paths.find((p) => p.state === "ok")?.latencyMs;
  return typeof ms === "number" && ms > 0 ? Math.round(ms) : null;
}

/**
 * A connected computer's line on the Computers page (the Stitch render's "connected · 3 ms ·
 * 4 tabs", in the app's words): how it is reached, the round trip once known, its tabs.
 */
export function connectedLine(conn: Pick<ConnState, "path" | "paths">, tabs: number): string {
  const rtt = roundTrip(conn);
  return [conn.path?.kind === "relay" ? "Over the relay" : "This network", rtt === null ? null : `${rtt}ms`, tabsText(tabs)].filter(Boolean).join(" · ");
}

/**
 * The remembered panes, loaded once and saved on change (the store is best effort: a failed write
 * keeps the map in memory). Writes go one at a time, after the read, each the whole map as it is
 * then: a view noted while the read is out never replaces the other computers' stored panes.
 */
export class HostPaneMemory {
  private map: HostPanes = {};
  private read: Promise<void> | null = null;
  private saving: Promise<void> = Promise.resolve();
  constructor(private readonly kv: KeyValueStore) {}

  load(): Promise<void> {
    this.read ??= (async () => {
      try {
        // a view seen before the read finished wins over the stored one
        this.map = { ...parseHostPanes(await this.kv.get(HOST_PANES_KEY)), ...this.map };
      } catch {
        // a locked keychain: start empty
      }
    })();
    return this.read;
  }

  get(host: string): number | undefined {
    return this.map[host];
  }

  /** Remembers `view`'s pane for its computer; drops computers no longer paired. */
  note(view: LastView | null, paired: readonly string[]): void {
    const next = keepPaired(rememberPane(this.map, view), paired);
    if (next === this.map) return;
    this.map = next;
    const read = this.read ?? Promise.resolve();
    this.saving = Promise.all([this.saving, read])
      .then(() => this.kv.set(HOST_PANES_KEY, JSON.stringify(this.map)))
      .catch(() => undefined);
  }
}

/** A computer's key as people compare it: its first 16 characters in fours ("R45t cRB3 9vYh rDdE"). */
export function keyGroups(key: string): string {
  return (key.slice(0, 16).match(/.{1,4}/g) ?? []).join(" ");
}

/** When a computer was paired, as its page shows it ("Nov 12, 2026"); "" for a date that does not parse. */
export function pairedDate(pairedAt: string): string {
  const d = new Date(pairedAt);
  return Number.isNaN(d.getTime()) ? "" : `${MONTHS[d.getMonth()]} ${d.getDate()}, ${d.getFullYear()}`;
}
