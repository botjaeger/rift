// The tabs Home shows at a cold start, before the computer answers (stores.ts `LastTabs`). Only what
// names and opens a tab is kept: no command, no folder, no output. Pure.

import { agentName, isAgentPane, programName, tabPane } from "./now";
import type { Window } from "./protocol/types";
import { MAX_LAST_TABS, type LastTab } from "./stores";
import { hiddenTabTitle } from "./topology";

/** What is stored of a computer's tabs. A title that can be a command line is left out ("Tab 2"). */
export function lastTabsOf(windows: readonly Window[]): LastTab[] {
  return windows
    .flatMap((w) => w.tabs)
    .filter((t) => t.panes.length > 0)
    .slice(0, MAX_LAST_TABS)
    .map((t) => {
      const agent = t.panes.map((p) => [p, programName(p)] as const).find(([p, program]) => isAgentPane(p, program));
      return {
        title: hiddenTabTitle(t).slice(0, 256),
        panes: t.panes.map((p) => p.id).slice(0, 64),
        active: tabPane(t) ?? t.panes[0]!.id,
        ...(agent ? { agent: agentName(agent[1]) } : {}),
        ...(t.pinned ? { pinned: true as const } : {}),
      };
    });
}

/** The stored tabs in the shape the lists draw, all of them quiet. */
export function rememberedWindows(tabs: readonly LastTab[]): Window[] {
  if (tabs.length === 0) return [];
  return [
    {
      pid: 0,
      tabs: tabs.map((t, index) => ({
        index,
        title: t.title,
        active: false,
        ...(t.pinned ? { pinned: true } : {}),
        panes: t.panes.map((id) => ({
          id,
          active: id === t.active,
          cwd: null,
          job: null,
          last_command: null,
          last_exit: null,
          // at its own prompt: its mark, never "working"
          ...(t.agent && id === t.active ? { job: t.agent, running: { started: null, line: "", idle: true, agent: true } } : {}),
        })),
      })),
    },
  ] as Window[];
}
