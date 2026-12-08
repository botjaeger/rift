// Which computer "Same as the computer" follows, free of React Native imports (tested in node).
import type { AppState, HostView } from "@/fleet";

/**
 * The computer "Same as the computer" follows: the one in view (the pane's or host page's;
 * elsewhere the last one opened), else the only one paired. Without the second, a phone paired
 * but with nothing opened yet kept the theme it last showed, though its one computer sent another.
 */
export function computerInView(s: Pick<AppState, "lastView" | "hosts">): HostView | undefined {
  if (s.lastView) return s.hosts.find((h) => h.record.key === s.lastView!.host);
  return s.hosts.length === 1 ? s.hosts[0] : undefined;
}
