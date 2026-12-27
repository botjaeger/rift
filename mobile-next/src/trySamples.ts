// Settings › Notifications › Try it: a sample of every alert and message the app shows, worded by
// the same code as the real ones (notifyText.ts, notify.ts `askCategory`, fleet `describeCode`,
// paneLoad, Home's offline title). Pure. Every sample is made on this phone: none reaches a
// computer, and an alert's data names no computer or pane, so its tap and its buttons open
// nothing and answer nothing (`isSampleAlert`, notify.ts `tapTarget`).

import { describeCode } from "./fleet";
import { askCategory, type AskCategory } from "./notify";
import { askText, doneText, type NotificationParts } from "./notifyText";
import type { IconName } from "./ui/icons.data";
import { agoText } from "./ui/connStatus";
import { paneLoad, type PaneBanner } from "./ui/paneLoad";
import type { Waiting } from "./protocol/types";

/** The computer a sample names when none is paired. */
export const SAMPLE_HOST = "your computer";

/** The name in the samples: the first paired computer's, else `SAMPLE_HOST`. */
export const sampleHost = (name: string | null | undefined): string => name?.trim() || SAMPLE_HOST;

export type SampleAlertId = "finished" | "failed" | "asking" | "password" | "input";

/** The question the "Agent asking" sample carries: Claude Code's own menu. */
export const SAMPLE_QUESTION: Waiting = {
  kind: "choice",
  prompt: "Do you want to run npm test?",
  choices: ["Yes", "Yes, and don't ask again for npm test", "No, and tell Claude what to do differently (esc)"],
  selected: 0,
  numbered: true,
  context: [],
};

export interface SampleAlert {
  id: SampleAlertId;
  /** The tile's words. */
  label: string;
  icon: IconName;
  parts: NotificationParts;
  /** The question's action buttons (the "Agent asking" sample). */
  category: AskCategory | null;
  /** Time Sensitive where the build may, as a waiting agent's real alert. */
  urgent: boolean;
  /** The alert's data: the sample's id only, never a computer or a pane. */
  data: { sample: SampleAlertId };
  /** One per sample: a repeat tap replaces the alert shown, never stacks another. */
  identifier: string;
}

/** Every local alert's sample, worded as the real ones with `host` and Settings › "Show the command". */
export function sampleAlerts(host: string, showCommand: boolean): SampleAlert[] {
  const alert = (id: SampleAlertId, label: string, icon: IconName, parts: NotificationParts, category: AskCategory | null = null): SampleAlert => ({
    id,
    label,
    icon,
    parts,
    category,
    urgent: id === "asking" || id === "password" || id === "input",
    data: { sample: id },
    identifier: `try-${id}`,
  });
  return [
    alert("finished", "Finished", "check", doneText({ host, tab: "api", command: "npm run build", exit: 0, durationMs: 125_000, lastLine: "Compiled successfully in 41.2s", showCommand })),
    alert("failed", "Failed", "failed", doneText({ host, tab: "api", command: "npm test", exit: 1, durationMs: 8_400, lastLine: "1 failing: checkout › applies the coupon", showCommand })),
    alert(
      "asking",
      "Agent asking",
      "program",
      askText({ program: "claude", kind: "choice", host, tab: "project2", pane: 2, prompt: SAMPLE_QUESTION.prompt, showCommand }),
      askCategory(SAMPLE_QUESTION, showCommand),
    ),
    alert("password", "Password", "lock", askText({ program: "sudo", kind: "password", host, tab: "api", pane: 1, prompt: "Password:", showCommand })),
    alert("input", "Needs input", "keyboard", askText({ program: "npm", kind: "input", host, tab: "api", pane: 1, prompt: "Ok to proceed? (y)", showCommand })),
  ];
}

/** Whether a notification's data is a Try it sample's (its tap opens nothing). */
export function isSampleAlert(data: unknown): boolean {
  return typeof (data as { sample?: unknown } | null | undefined)?.sample === "string";
}

export type SampleMessageId = "sendFailed" | "offline" | "reconnecting";

/** The in-app messages, worded as the app shows them. */
export interface SampleMessages {
  /** Under the command line when a send got no reply (fleet `describeCode` "timeout"). */
  sendFailed: string;
  /** Home in place of a computer's tabs (Home `Away`). */
  offline: { title: string; text: string };
  /** The line under a pane's last screen while the link is retried (paneLoad). */
  reconnecting: PaneBanner;
}

/** How long a message sample shows in place before it goes. */
export const MESSAGE_SAMPLE_MS = 4_000;

export function sampleMessages(host: string, now: number): SampleMessages {
  const conn = { status: "connecting", attempt: 2, retryInMs: null, error: null, failure: null, address: null, path: null, paths: [], since: null, retryAt: null, closing: null } as const;
  const banner = paneLoad({ conn: { ...conn, paths: [] }, now, waitingSince: now, hostName: host, view: "screen", loaded: false, heldSince: now - 3 * 60_000 }).banner!;
  return {
    sendFailed: describeCode("timeout", host, ""),
    offline: { title: `${host.charAt(0).toUpperCase()}${host.slice(1)} is offline`, text: `Last seen ${agoText(2 * 60_000)}. Your tabs keep running there and come back when it connects.` },
    reconnecting: banner,
  };
}
