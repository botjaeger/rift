// Tabs and panes moved from the phone (feature `move`): the order the lists show until the
// computer's own list has it. Pure.

import type { MoveKind, Tab, Window } from "./protocol/types";
import { moved } from "./reorder";

/** One move, as it is sent: `to` is the tab's `index` in the topology, or the pane's place in its tab. */
export interface Move {
  pane: number;
  kind: MoveKind;
  to: number;
}

/**
 * `windows` after `m`, by the computer's own rules (tab_move.rs `remote_move`): a tab stays among
 * the pinned tabs or among the others. The same `windows` when `m` changes nothing: it is done
 * already, or its pane or its place is gone.
 */
export function withMove(windows: Window[], m: Move): Window[] {
  const w = windows.findIndex((x) => x.tabs.some((t) => t.panes.some((p) => p.id === m.pane)));
  if (w === -1) return windows;
  const tabs = windows[w]!.tabs;
  const from = tabs.findIndex((t) => t.panes.some((p) => p.id === m.pane));
  let next: Tab[];
  if (m.kind === "tab") {
    const to = tabs.findIndex((t) => t.index === m.to);
    if (to === -1 || to === from || !!tabs[to]!.pinned !== !!tabs[from]!.pinned) return windows;
    // each place keeps its index: the next move counts from what the list shows
    next = moved(tabs, from, to).map((t, i) => (t.index === tabs[i]!.index ? t : { ...t, index: tabs[i]!.index }));
  } else {
    const panes = tabs[from]!.panes;
    const at = panes.findIndex((p) => p.id === m.pane);
    if (at === m.to || m.to < 0 || m.to >= panes.length) return windows;
    next = tabs.map((t, i) => (i === from ? { ...t, panes: moved(panes, at, m.to) } : t));
  }
  return windows.map((x, i) => (i === w ? { ...x, tabs: next } : x));
}

/** `windows` after each of `moves`, in the order they were made. */
export const withMoves = (windows: Window[], moves: readonly Move[]): Window[] => moves.reduce(withMove, windows);

/** Whether `windows` has `m` already (or can never have it). */
export const hasMove = (windows: Window[], m: Move): boolean => withMove(windows, m) === windows;
