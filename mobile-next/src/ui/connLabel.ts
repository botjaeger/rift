// Connection status text for the status lines, free of React Native imports (tested in node).

import type { ConnState } from "../protocol/client";
import { pathLabel } from "../protocol/relay";
import type { ColorName } from "./palette";

/** What turns remote access back on: the computer's own setting (its Settings › Remote access). */
export const REMOTE_OFF_FIX = "Turn it on in Rift there (Settings › Remote access), then tap Try again.";

/** Why a client stopped for good, in full (the Connection sheet, the pane's failure card). */
export function failureLabel(conn: ConnState): string {
  switch (conn.failure) {
    case "auth":
      return "This computer no longer accepts this device. Pair it again.";
    case "key_mismatch":
      return "A different computer answered at this address (its key does not match). Not connected.";
    case "version":
      return "This computer runs a Rift version this app cannot talk to.";
    case "unreachable":
      return "Could not reach the computer.";
    case "gave_up":
      return "Rift stopped trying to reach the computer. Check that it is on and Rift is running there.";
    case "host_quit":
      return "Rift quit on this computer. Open Rift there, then tap Try again.";
    case "remote_off":
      return `Remote access is off on this computer. ${REMOTE_OFF_FIX}`;
    default:
      return conn.error ?? "Stopped";
  }
}

/**
 * Why a client stopped for good, in the few words row 1 has room for (the pane's old failure
 * card's titles, failureLabel's sentences cut short); null when it is not known.
 */
export function failureShort(conn: Pick<ConnState, "failure">): string | null {
  switch (conn.failure) {
    case "host_quit":
      return "Rift quit";
    case "remote_off":
      return "Remote access off";
    case "gave_up":
    case "unreachable":
      return "Can’t reach";
    case "auth":
      return "Pair again";
    case "key_mismatch":
      return "Key mismatch";
    case "version":
      return "Update Rift";
    default:
      return null;
  }
}

/**
 * The pane's top bar, row 1 (Top bar · Offline): the computer's name alone while connected (its
 * green dot), else the name and what goes on, in amber with the waiting cursor while it tries again
 * ("MacBook Pro · Reconnecting…"); once it stopped trying, why when that is known ("MacBook Pro ·
 * Rift quit"), else Offline.
 */
export function computerLine(conn: ConnState, name: string): { live: boolean; label: string; trying: boolean; state: string | null } {
  if (conn.status === "open") return { live: true, label: name, trying: false, state: null };
  const retrying = conn.status === "connecting" || conn.status === "idle" || (conn.status === "closed" && (conn.retryInMs !== null || conn.retryAt !== null));
  // `state`: the words after the name, which row 1 keeps whole while it cuts a long name
  const line = (state: string, trying: boolean) => ({ live: false, label: `${name} · ${state}`, trying, state });
  if (conn.closing?.reason === "update" && retrying) return line("Updating…", true);
  if (conn.status === "offline") return line("Offline", true);
  if (retrying) return line("Reconnecting…", true);
  return line((conn.status === "failed" ? failureShort(conn) : null) ?? "Offline", false);
}

/** The status text and dot color (a palette name); the dot is decoration, the text carries the meaning. */
export function describeConn(conn: ConnState): { label: string; color: ColorName } {
  const via = conn.path ? ` · ${pathLabel(conn.path)}` : "";
  if (conn.closing?.reason === "update" && (conn.status === "connecting" || (conn.status === "closed" && conn.retryInMs !== null)))
    return { label: "Rift is updating on the computer · reconnecting by itself", color: "accent" };
  switch (conn.status) {
    case "open":
      return { label: `Connected${via}`, color: "success" };
    case "connecting":
      return {
        label: `${conn.attempt > 0 ? `Reconnecting (attempt ${conn.attempt + 1})` : "Connecting"}${via}…`,
        color: "accent",
      };
    case "failed":
      return { label: failureLabel(conn), color: "error" };
    case "offline":
      return { label: "Offline: this device has no network", color: "textDim" };
    case "closed":
      return conn.retryInMs !== null
        ? {
            label: `Disconnected${conn.error ? ` (${conn.error})` : ""}, retrying in ${Math.ceil(conn.retryInMs / 1000)} s`,
            color: "error",
          }
        : { label: "Disconnected", color: "textDim" };
    case "idle":
      return { label: "Not connected", color: "textDim" };
  }
}

