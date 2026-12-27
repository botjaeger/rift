// Lookups over a host's topology and pane state, shared by the screens. Pure.

import type { PaneState } from "./protocol/store";
import type { Pane, Tab, Window } from "./protocol/types";

export interface PaneLocation {
  window: Window;
  windowIndex: number;
  tab: Tab;
  pane: Pane;
  paneIndex: number;
}

export function findPane(windows: Window[], paneId: number): PaneLocation | null {
  for (const [windowIndex, window] of windows.entries())
    for (const tab of window.tabs)
      for (const [paneIndex, pane] of tab.panes.entries())
        if (pane.id === paneId) return { window, windowIndex, tab, pane, paneIndex };
  return null;
}

/**
 * A coding agent's status mark at the start of a title (Claude Code's ✳, its ◐ and braille spinners,
 * Codex's •). A computer's push names the tab alike (push.rs `tab_name`; core-constants.test.ts).
 */
const STATUS_MARK = /^(?:[\u2733\u25d0-\u25d3\u2800-\u28ff\u2022\u00b7\s]|\ufe0e|\ufe0f)+/u;

/** The tab's title without an agent's status mark ("✳ review" → "review"), else "Tab N". */
export const tabTitle = (tab: Tab) => tab.title.replace(STATUS_MARK, "") || `Tab ${tab.index + 1}`;

/**
 * The tab's name for an alert that hides the command: its given name or its focused pane's folder.
 * When that pane has no known folder the computer names the tab by the title its program set, which
 * can be the command line itself (a shell over ssh), so such a tab is "Tab N" (push.rs `tab_names`).
 */
export const hiddenTabTitle = (tab: Tab) => (tab.panes.some((p) => p.active && p.cwd) ? tabTitle(tab) : `Tab ${tab.index + 1}`);

/** The tab's name for an alert, by Settings › "Show the command". */
export const alertTabTitle = (tab: Tab, showCommand: boolean) => (showCommand ? tabTitle(tab) : hiddenTabTitle(tab));

/** "rift · pane 2" (the pane boards: the pane number always). */
export function paneTitle(loc: PaneLocation): string {
  return `${tabTitle(loc.tab)} · pane ${loc.paneIndex + 1}`;
}

/** What the pane is running, or null when it is at a prompt. */
export function runningCommand(pane: Pane | null, state: PaneState | null): string | null {
  const last = state?.blocks.at(-1);
  if (last?.state === "running") return last.command || pane?.job || "a program";
  if (state && last?.state === "done") return null;
  return pane?.job ?? null;
}

/** The newest branch the pane's blocks report, if any. */
export function paneBranch(state: PaneState | null): string | null {
  const blocks = state?.blocks ?? [];
  for (let i = blocks.length - 1; i >= 0; i--) if (blocks[i]!.branch) return blocks[i]!.branch;
  return null;
}
