import type { HostView } from "@/fleet";
import { updating } from "./connStatus";
import type { ColorName } from "./palette";

/**
 * A computer's status dot (a palette name): green while connected, the accent while trying (a
 * connect under way, or a closed link waiting for its next try: the PaneReconnecting board), grey
 * while it cannot be reached (the UxTabs and IdComputers boards: an asleep or away computer is not
 * a fault, nor giving up on it), red when the computer refused the phone (Pair again, a changed
 * key or protocol).
 */
export function hostDot(host: HostView): ColorName {
  // an update restart is not a fault, and a quit or remote access turned off is the user's own doing
  if (updating(host.conn)) return "accent";
  if (host.conn.failure === "host_quit" || host.conn.failure === "remote_off") return host.conn.retryAt !== null || host.conn.retryInMs !== null ? "accent" : "textDim";
  switch (host.conn.status) {
    case "open":
      return "success";
    case "connecting":
      return "accent";
    case "closed":
      // a retry is booked: still trying
      return host.conn.retryAt !== null || host.conn.retryInMs !== null ? "accent" : "textDim";
    case "failed":
      // gave up looking (asleep, away, another network): grey as any unreachable computer; red
      // only for a refusal the user must act on (Pair again, another key, another version)
      return host.conn.failure === "gave_up" || host.conn.failure === "unreachable" ? host.conn.retryAt !== null || host.conn.retryInMs !== null ? "accent" : "textDim" : "error";
    default:
      return host.conn.retryAt !== null || host.conn.retryInMs !== null ? "accent" : "textDim";
  }
}
