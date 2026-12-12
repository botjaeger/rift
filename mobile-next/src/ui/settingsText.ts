// The words of the Settings pages (the Settings board), free of React Native imports (tested in node).

import type { ConnState } from "../protocol/client";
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

/** A computer's line on Settings: "This network · can run commands"; one it cannot reach says only that. */
export function hostMeta(host: { conn: Place; viewOnly: boolean }): string {
  const where = placeWord(host.conn);
  return host.conn.status === "open" ? `${where} · ${host.viewOnly ? "view only" : "can run commands"}` : where;
}

/**
 * "Show the command"'s detail: what the switch changes, with the alert's title as the app posts it
 * with the command shown (a sample of the current value alone did not say what turning it does).
 */
export function notifyExample(hostName: string, showCommand: boolean): string {
  const on = doneText({ host: hostName, tab: null, command: "npm test", exit: 1, durationMs: 8400, showCommand: true });
  const off = doneText({ host: hostName, tab: null, command: "npm test", exit: 1, durationMs: 8400, showCommand: false });
  const hidden = off.title.replace(/^.*· /, "");
  return showCommand ? `Alerts say what ran: “${on.title}”` : `Alerts say what ran (“${on.title}”), not just “${hidden}”`;
}

/**
 * The "Updates" line: its text, whether it is the green "just checked" line, and whether it is the
 * red "Could not check" one (the SettingsUpdateFailed board).
 */
export function updateLine(
  check: { state: "idle" | "checking" | "downloaded" | "none" | "failed"; at: number | null },
  pending: boolean,
  now: number,
): { text: string; fresh: boolean; failed: boolean } {
  if (pending) return { text: updateStatusText(check, pending), fresh: false, failed: false };
  if (check.state === "checking") return { text: "Checking…", fresh: false, failed: false };
  if (check.state === "none" && check.at !== null && now - check.at < 60_000) return { text: "Up to date · checked just now", fresh: true, failed: false };
  return { text: updateStatusText(check, pending), fresh: false, failed: check.state === "failed" };
}

/** The unpair page's note: what the second tap does, and what is still to do on the computer. */
export function unpairFooter(armed: boolean, name: string, connected: boolean): string {
  if (!armed) return "To pair again you need a new code from Rift on the computer.";
  return connected
    ? `${name} forgets this phone. Pairing again needs a new code.`
    : `This phone forgets ${name}. It is not connected now, so remove this phone on the computer too (Settings › Remote access).`;
}

/** The ntfy row's value on Settings. */
export const ntfySummary = (on: boolean) => (on ? "On" : "Off");
