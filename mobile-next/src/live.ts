// The lock screen's one Live Activity (the UxLock board): how many questions need you and how
// many "Notify me" waits are still working, the newest question's line (else the newest working
// command's), and an Answer that opens its pane. Pure; runtime.ts applies the plan.

import type { AskedView, HostView } from "./fleet";
import { oneLine } from "./notifyText";
import type { Waiting } from "./protocol/types";
import { findPane, tabTitle } from "./topology";

/** The pane's screen in the app (the deep link a notification tap opens; push.rs `pane_link`). */
export const paneLink = (host: string, pane: number) => `rift://host/${encodeURIComponent(host)}/pane/${pane}`;

/** Longest line the activity shows (it cuts to one line on screen anyway). */
const MAX_LIVE_LINE = 80;

/** What the activity shows: "<need> need you · <working> working", one line, and the pane it opens. */
export interface LiveState {
  need: number;
  working: number;
  /** "project2: Create file docs/json.md?" / "project1: cargo test". */
  line: string;
  link: string;
}

/**
 * What the activity shows now, or null when nothing waits or works for this phone: the questions
 * the panes ask on computers whose notifications are on (the ones that alert), and the "Notify
 * me" waits (`asked`, what the phone tracks today) whose pane is not asking. The line is the
 * newest question (by `since`, when it was first seen), else the newest working command.
 */
export function liveState(
  asked: readonly AskedView[],
  hosts: readonly HostView[],
  since: (host: string, pane: number, w: Waiting) => number | null,
): LiveState | null {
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
            newest = { at, line: oneLine(`${tabTitle(t)}: ${p.waiting.prompt}`, MAX_LIVE_LINE), link: paneLink(h.record.key, p.id) };
        }
  }
  const working = asked.filter((a) => !asking.has(`${a.host}\n${a.pane}`));
  if (need === 0) {
    newest = null;
    for (const a of working) {
      if (newest && a.at < newest.at) continue;
      const loc = findPane(hosts.find((x) => x.record.key === a.host)?.windows ?? [], a.pane);
      const command = loc ? `${tabTitle(loc.tab)}: ${a.command}` : a.command;
      newest = { at: a.at, line: oneLine(command, MAX_LIVE_LINE), link: paneLink(a.host, a.pane) };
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
