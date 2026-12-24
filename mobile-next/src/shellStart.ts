// What a pane says of its shell (docs/remote-protocol.md, a pane's `start`): it starts, it is at its
// prompt, or it did not start; and a command sent before the first prompt. Pure.

import type { Pane } from "./protocol/types";

/** From this many seconds on, "Starting" says why it can take long. */
export const SLOW_START = 5;

/** What the line under the terminal says. */
export type ShellLine =
  | { kind: "starting"; text: string; label: string; slow: boolean; waits: string | null }
  /** `shown` false: a command runs. The line keeps its place, so the output does not move. */
  | { kind: "prompt"; folder: string | null; branch: string | null; shown: boolean };

/** The last folder of a path (`~` and `/` as they are). */
function lastFolder(path: string): string {
  return path.split(/[\\/]/).filter(Boolean).at(-1) ?? path;
}

/** The folder's name as the computer shows it (`~` at home), else from the path; null before it is known. */
function folderName(pane: Pane): string | null {
  const chip = pane.chips?.find((c) => c.kind === "cwd");
  const path = chip?.full.map((p) => p.text).join("") || pane.cwd;
  return path ? lastFolder(path) : null;
}

/**
 * The line for `pane`, or null for none: a computer that does not tell (`start` absent), an agent or
 * a full-screen program (`covered`), no connection. `busy`: a command runs. `waits`: this phone's command that the computer has not shown yet.
 */
export function shellLine(pane: Pane | null, at: { covered: boolean; busy: boolean; online: boolean; waits: string | null }): ShellLine | null {
  const start = pane?.start;
  if (!pane || !start || at.covered) return null;
  if (start.state === "ready")
    return { kind: "prompt", folder: folderName(pane), branch: pane.git?.branch ?? null, shown: at.online && !at.busy && !pane.running };
  if (start.state !== "starting" || !at.online) return null;
  const seconds = start.seconds ?? 0;
  const slow = seconds >= SLOW_START;
  const label = `Starting ${start.shell}…`;
  return { kind: "starting", text: slow ? `${label} ${seconds} s` : label, label, slow, waits: start.queued ?? at.waits };
}

/** A command this phone sent to a shell that starts, until the computer says what became of it. */
export interface Wait {
  text: string;
  /** The computer has shown it (`queued`). */
  seen: boolean;
  /** Topologies without it since. */
  missed: number;
}

/**
 * What became of `wait` as a topology shows `pane` (null: it is gone): `ran`; `back`, it never will and
 * its text goes back to the message box; else it still waits. One topology may be from before the
 * command: only the second one without it counts.
 */
export function settleWait(wait: Wait, pane: Pane | null): Wait | "ran" | "back" {
  if (pane?.start?.state === "ready") return "ran";
  if (pane?.start?.state !== "starting") return "back";
  if (pane.start.queued === wait.text) return wait.seen && wait.missed === 0 ? wait : { ...wait, seen: true, missed: 0 };
  return wait.seen || wait.missed > 0 ? "back" : { ...wait, missed: 1 };
}

/** A draft with `text` back in it: before what was typed meanwhile, never in its place. */
export const withText = (draft: string, text: string) => (draft === "" || draft === text ? text : `${text}\n${draft}`);
