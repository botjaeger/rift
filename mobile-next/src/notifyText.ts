// The words of the notifications the app posts itself (a finished command, an agent's question).
// Pure. A computer that holds this device's push token words its alerts the same way
// (crates/rift-remote/src/push.rs `alert_text`), except that it never sends output.

import { agentName, askerName } from "./paneView";

/** Longest command in a title (characters, "…" included). */
export const MAX_TITLE_COMMAND = 40;

/** Longest output line in a body. */
export const MAX_BODY_LINE = 120;

/** What stands for a command that is empty. */
export const HIDDEN_COMMAND = "A command";

/** "113ms", "8.4s", "12s", "2m 5s", "1h 2m". */
export function durationText(ms: number): string {
  const t = Math.max(0, Math.floor(Number.isFinite(ms) ? ms : 0));
  if (t < 1000) return `${t}ms`;
  const tenths = Math.floor(t / 100);
  if (tenths < 100) return `${Math.floor(tenths / 10)}.${tenths % 10}s`;
  const s = Math.floor(t / 1000);
  const h = Math.floor(s / 3600);
  const m = Math.floor(s / 60) % 60;
  if (h > 0) return `${h}h ${m}m`;
  if (m > 0) return `${m}m ${s % 60}s`;
  return `${s}s`;
}

/** `text` on one line, cut to `max` characters with a trailing "…". */
export function oneLine(text: string, max: number): string {
  const chars = Array.from(text.split(/\s+/).filter(Boolean).join(" "));
  if (chars.length <= max) return chars.join("");
  return `${chars.slice(0, max - 1).join("").trimEnd()}…`;
}

/** The command for a title: one line, at most 40 characters; "A command" when empty. */
export function titleCommand(command: string): string {
  return oneLine(command, MAX_TITLE_COMMAND) || HIDDEN_COMMAND;
}

/** "✓ 0", "✕ 101"; "✓" when the shell reported no status. */
export function exitMark(exit: number | null): string {
  if (exit === null) return "✓";
  return exit === 0 ? "✓ 0" : `✕ ${exit}`;
}

export interface DoneFacts {
  /** The computer's name. */
  host: string;
  /** The tab's title, when known. */
  tab: string | null;
  command: string;
  /** The command's exit status (null: the shell reported none). */
  exit: number | null;
  /** How long it ran (null: unknown, it finished while this device was away). */
  durationMs: number | null;
  /** The command's last output line, when known. */
  lastLine?: string | null;
  /** Settings › "Show the command". Off hides the command and the output line. */
  showCommand: boolean;
}

/**
 * Where a hidden alert comes from: "project2 · MacBook Pro". With "Show the command" off an alert
 * says this and nothing of what ran, what a program asks, or an account's address (push.rs
 * `place` says the same).
 */
const hiddenPlace = (host: string, tab: string | null) => [tab, host].filter(Boolean).join(" · ");

export interface NotificationParts {
  title: string;
  subtitle: string;
  /** Absent (not empty) when there is nothing to add. */
  body?: string;
}

/**
 * A finished command: "✓ 0 · cargo test" / "Finished in 8.4s · studio-mac · rift" and the last
 * output line; "✕ 101 · …" / "Failed after 8.4s · …" when it failed. With "Show the command"
 * off: "Command Failed" / "rift · studio-mac" / "Exit code 101 after 8.4s", and no output line.
 */
export function doneText(f: DoneFacts): NotificationParts {
  const failed = f.exit !== null && f.exit !== 0;
  const took = f.durationMs === null ? null : durationText(f.durationMs);
  if (!f.showCommand) {
    const body = failed ? `Exit code ${f.exit}${took ? ` after ${took}` : ""}` : took ? `Took ${took}` : null;
    return { title: failed ? "Command Failed" : "Command Finished", subtitle: hiddenPlace(f.host, f.tab), ...(body ? { body } : {}) };
  }
  const how = failed ? (took ? `Failed after ${took}` : "Failed") : took ? `Finished in ${took}` : "Finished";
  const out: NotificationParts = {
    title: `${exitMark(f.exit)} · ${titleCommand(f.command)}`,
    subtitle: [how, f.host, f.tab].filter(Boolean).join(" · "),
  };
  const line = f.lastLine ? oneLine(f.lastLine, MAX_BODY_LINE) : "";
  if (line) out.body = line;
  return out;
}

export interface AskFacts {
  /** The program that asks ("claude"), when known. */
  program: string | null;
  /** What it waits for: a choice or confirmation, a password, or other input. */
  kind: "choice" | "password" | "input";
  host: string;
  tab: string | null;
  /** The pane's number in its tab, 1-based. */
  pane: number;
  prompt: string;
  /** Settings › "Show the command". Off hides the question, and any program but a coding agent. */
  showCommand: boolean;
}

/**
 * An agent's question: "Claude Code is asking" / "studio-mac · claude · pane 2" and the prompt (the
 * NotifyQuestion board); a question names the agent as the Answer page does (paneView
 * `askerName`), a password or input prompt the program as it runs ("sudo needs a password").
 * With "Show the command" off: "Claude Code is asking" / "claude · studio-mac", without the question.
 */
export function askText(f: AskFacts): NotificationParts {
  if (!f.showCommand) {
    const who = agentName(f.program) ?? "A program";
    const does = f.kind === "password" ? "needs a password" : f.kind === "input" ? "needs your input" : "is asking";
    return { title: `${who} ${does}`, subtitle: hiddenPlace(f.host, f.tab) };
  }
  const who = f.kind === "choice" ? askerName(f.program) : f.program || "The command";
  const title =
    f.kind === "password" ? `${who} needs a password` : f.kind === "input" ? `${who} needs your input` : `${who} is asking`;
  const out: NotificationParts = {
    title,
    subtitle: [f.host, f.tab, `pane ${f.pane}`].filter(Boolean).join(" · "),
  };
  const prompt = oneLine(f.prompt, MAX_BODY_LINE * 2);
  if (prompt) out.body = prompt;
  return out;
}

/**
 * An AI limit's alert, in the computer's words: "Claude: 90% of the 5-hour limit" and
 * "user@example.com · resets at 11:20". With "Show the command" off its account goes: only the
 * reset time stays ("Resets at 11:20"; push.rs `limit_text` cuts it the same way).
 */
export function limitText(text: string, showCommand: boolean): string {
  if (showCommand) return text;
  const last = text.split(" · ").at(-1) ?? "";
  return /^resets /i.test(last) ? last.charAt(0).toUpperCase() + last.slice(1) : "";
}
