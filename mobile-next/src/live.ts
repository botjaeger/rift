// The lock screen's one Live Activity (the UxLock board): how many questions need you and how
// many "Notify me" waits are still working, the newest question's line (else the newest working
// command's), and an Answer that opens its pane. Pure; runtime.ts applies the plan.

import type { AskedView, HostView } from "./fleet";
import { oneLine } from "./notifyText";
import type { Tab, Waiting } from "./protocol/types";
import { alertTabTitle, findPane } from "./topology";

/** The pane's screen in the app (the deep link a notification tap opens; push.rs `pane_link`). */
export const paneLink = (host: string, pane: number) => `rift://host/${encodeURIComponent(host)}/pane/${pane}`;

/** Longest line the activity shows (it cuts to one line on screen anyway). */
const MAX_LIVE_LINE = 80;

/** What the activity shows: "<need> questions waiting · <working> working", one line, and the pane it opens. */
export interface LiveState {
  need: number;
  working: number;
  /** "project2: Create file docs/json.md?" / "project1: cargo test"; the tab alone with "Show the command" off. */
  line: string;
  link: string;
}

/**
 * What the activity shows now, or null when nothing waits or works for this phone: the questions
 * the panes ask on computers whose notifications are on (the ones that alert), and the "Notify
 * me" waits (`asked`, what the phone tracks today) whose pane is not asking. The line is the
 * newest question (by `since`, when it was first seen), else the newest working command. With
 * `showCommand` off (Settings › "Show the command") the line is the tab's name alone.
 */
export function liveState(
  asked: readonly AskedView[],
  hosts: readonly HostView[],
  since: (host: string, pane: number, w: Waiting) => number | null,
  showCommand: boolean,
): LiveState | null {
  const lineOf = (tab: Tab | null, what: string) => {
    const name = tab && alertTabTitle(tab, showCommand);
    return oneLine(showCommand ? [name, what].filter(Boolean).join(": ") : (name ?? ""), MAX_LIVE_LINE);
  };
  let need = 0;
  let newest: { at: number; line: string; link: string } | null = null;
  const asking = new Set<string>();
  for (const h of hosts) {
    if (h.record.notifications === false) continue;
    for (const w of h.windows)
      for (const t of w.tabs)
        for (const p of t.panes) {
          if (!p.waiting) continue;
          need++;
          asking.add(`${h.record.key}\n${p.id}`);
          const at = since(h.record.key, p.id, p.waiting) ?? 0;
          if (!newest || at >= newest.at)
            newest = { at, line: lineOf(t, p.waiting.prompt), link: paneLink(h.record.key, p.id) };
        }
  }
  const working = asked.filter((a) => !asking.has(`${a.host}\n${a.pane}`));
  if (need === 0) {
    newest = null;
    for (const a of working) {
      if (newest && a.at < newest.at) continue;
      const loc = findPane(hosts.find((x) => x.record.key === a.host)?.windows ?? [], a.pane);
      newest = { at: a.at, line: lineOf(loc?.tab ?? null, a.command), link: paneLink(a.host, a.pane) };
    }
  }
  if (!newest) return null;
  return { need, working: working.length, line: newest.line, link: newest.link };
}

/** What to do with the activity: start it, update it, end it, or nothing (it already shows `next`). */
export function livePlan(shown: LiveState | null, next: LiveState | null): "start" | "update" | "end" | null {
  if (!shown) return next ? "start" : null;
  if (!next) return "end";
  return shown.need === next.need && shown.working === next.working && shown.line === next.line && shown.link === next.link
    ? null
    : "update";
}
