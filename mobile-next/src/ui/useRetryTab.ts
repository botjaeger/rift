import { useState } from "react";
import { draftKey, type HostView } from "@/fleet";
import type { PaneFailed } from "@/protocol/types";
import { fleet } from "@/runtime";
import { useActionScope } from "@/ui/useActionScope";
import { useSingleFlight } from "@/ui/useSingleFlight";
import { folderOf, openNewTab } from "./newTab";

/**
 * Try again on a pane whose shell did not start: a new tab in the same folder, with the command that
 * did not run in its message box. The phone goes there (`onPane`) unless the user left meanwhile.
 */
export function useRetryTab(key: string, paneId: number, onPane: (pane: number) => void, onError: (message: string | null) => void): { busy: boolean; retry: (host: HostView, failed: PaneFailed) => void } {
  const scope = useActionScope(`${key}:${paneId}`);
  const [busy, setBusy] = useState(false);
  // one at a time: a second tap before the re-render would open two
  const once = useSingleFlight();
  const retry = (host: HostView, failed: PaneFailed) =>
    void once(async () => {
      const current = scope.capture();
      setBusy(true);
      onError(null);
      const r = await openNewTab(host, current, null, folderOf(key, paneId));
      setBusy(false);
      if (!r.ok) {
        if (current()) onError(r.message);
        return;
      }
      if (r.pane === undefined) return;
      const text = fleet.state.drafts[draftKey(key, paneId)] || failed.queued;
      if (text) fleet.setDraft(key, r.pane, text);
      if (current()) onPane(r.pane);
    });
  return { busy, retry };
}
