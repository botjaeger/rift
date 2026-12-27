// The words of the Settings pages (the Settings board), free of React Native imports (tested in node).

import type { ConnState } from "../protocol/client";
import type { NotifyPolicy } from "../stores";
import { MAX_ROW_KEYS } from "../controlKeys";
import { doneText } from "../notifyText";
import { failureShort } from "./connLabel";
import { updateStatusText } from "./format";

/** "30 s", "1 min", "5 min": the "Only if it ran longer than" value. */
export const shortAfter = (ms: number) => (ms < 60_000 ? `${Math.round(ms / 1000)} s` : `${Math.round(ms / 60_000)} min`);

type Place = Pick<ConnState, "status" | "path"> & Partial<Pick<ConnState, "failure">>;

/**
 * Where a computer is, in words: "This network" or "Over the relay" while connected, else what
 * stops it, in the pane's top bar's words: a refusal by name ("Key mismatch", "Pair again", the
 * RefusedPill's), "Rift quit", "Remote access off"; "Can’t reach it" only for a computer that does
 * not answer.
 */
export function placeWord(conn: Place): string {
  switch (conn.status) {
    case "open":
      return conn.path?.kind === "relay" ? "Over the relay" : "This network";
    case "connecting":
      return "Connecting…";
    case "offline":
      return "Offline";
    case "idle":
      return "Not connected";
    case "closed":
      return "Can’t reach it";
    case "failed": {
      const why = conn.failure ?? null;
      return (why === "gave_up" || why === "unreachable" ? null : failureShort({ failure: why })) ?? "Can’t reach it";
    }
  }
}

/**
 * A computer's value on Settings: its round trip while connected ("114ms"; "Connected" until one is
 * measured), "Connecting…" while it tries, else "Offline". A refusal has its own words (RefusedPill);
 * Rift quit or remote access turned off there says so.
 */
export function hostValue(conn: Place, rtt: number | null): { text: string; mono: boolean } {
  if (conn.status === "open") return rtt === null ? { text: "Connected", mono: false } : { text: `${rtt}ms`, mono: true };
  if (conn.status === "connecting") return { text: "Connecting…", mono: false };
  const why = conn.status === "failed" ? (conn.failure ?? null) : null;
  const named = why === "gave_up" || why === "unreachable" ? null : failureShort({ failure: why });
  return { text: named ?? "Offline", mono: false };
}

/** Connected computers first, each part in its own order. */
export function onlineFirst<T extends { conn: Pick<ConnState, "status"> }>(hosts: readonly T[]): T[] {
  const on = (h: T) => h.conn.status === "open";
  return [...hosts.filter(on), ...hosts.filter((h) => !on(h))];
}

/** The computers Settings lists itself: all of them up to 4, else 3 over "All computers". */
export const shownHosts = (count: number) => (count > 4 ? 3 : count);

/** Settings' Notifications value: what alerts, beside the commands this phone ran. */
export function notifySummary(s: { notifyPolicy: NotifyPolicy; notifyMyCommands: boolean; notifyAiLimit: boolean }): string {
  if (s.notifyPolicy === "off") return s.notifyMyCommands ? "Mine only" : s.notifyAiLimit ? "AI limits" : "Off";
  return s.notifyPolicy === "all" ? "Everything" : "Failures";
}

/** The Notifications page's example alert, worded as the app posts it. */
export function notifyExample(hostName: string | null, showCommand: boolean): { title: string; sub: string } {
  const t = doneText({ host: hostName ?? "your computer", tab: "api", command: "npm test", exit: 1, durationMs: 42_000, showCommand });
  return { title: t.title, sub: [t.subtitle, t.body].filter(Boolean).join(" · ") };
}

/** Why a test alert did not show. */
export const NOTIFY_OFF = "Notifications are off for Rift. Turn them on in the Settings app.";
export const NO_ALERTS = "This device shows no alerts.";

/** Under Confirm with Face ID while it cannot apply: what it still needs. */
export function confirmNeeds(lock: boolean, ask: boolean): string | undefined {
  if (lock && ask) return undefined;
  if (lock) return "Needs Ask before running";
  return ask ? "Needs App lock" : "Needs App lock and Ask before running";
}

/**
 * About's "Check for updates": its short value ("Checking…", "Up to date"), and the line under the
 * label when there is more to say (an update downloading or ready, a check that failed).
 */
export function updateLine(
  check: { state: "idle" | "checking" | "downloaded" | "none" | "failed"; at: number | null },
  pending: boolean,
): { value?: string; detail?: string; failed: boolean } {
  if (pending || check.state === "downloaded") return { detail: updateStatusText(check, pending), failed: false };
  if (check.state === "checking") return { value: "Checking…", failed: false };
  if (check.state === "none") return { value: "Up to date", failed: false };
  if (check.state === "failed") return { detail: "Could not check. Tap to try again.", failed: true };
  return { failed: false };
}

/** Remove this computer's question: what it does, and what is still to do on the computer. */
export function unpairFooter(name: string, connected: boolean): string {
  return connected
    ? `${name} forgets this phone. Pairing again needs a new code.`
    : `This phone forgets ${name}. It is offline, so remove this phone there too.`;
}

/** Under the key row on Keys: what a tap does now. */
export function keyRowStatus(count: number): string {
  const room = MAX_ROW_KEYS - count;
  return room <= 0 ? "Row is full. Tap a key to take it out." : `Room for ${room} more. Tap a key below.`;
}

/** A name field's selection at rest: a name wider than its field shows its first letters until it is edited. */
export const NAME_START = { start: 0, end: 0 };

/** Where a Settings page's toast hangs: 12 pt over the screen's bottom, past the home indicator. */
export const TOAST_BOTTOM = 12;
