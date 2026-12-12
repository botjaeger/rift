import { HostPaneMemory } from "@/computers";
import { fleet, kv } from "@/runtime";

/** The pane last shown on each computer (src/computers.ts): where Computers' switch lands. */
export const hostPanes = new HostPaneMemory(kv);

/** Follows the pane on screen (the app's `lastView`) for the whole app run; the root starts it. */
export function watchHostPanes(): () => void {
  void hostPanes.load();
  const seen = () => {
    const s = fleet.store.getSnapshot();
    if (s.ready && !s.loadError) hostPanes.note(s.lastView, s.hosts.map((h) => h.record.key));
  };
  seen();
  return fleet.store.subscribe(seen);
}
