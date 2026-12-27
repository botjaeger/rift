import { useActionScope } from "@/ui/useActionScope";
import { useRouter } from "expo-router";
import { useRef } from "react";
import { afterClose, closeConfirm, closesCurrent, runningCount } from "@/closing";
import type { CloseKind } from "@/protocol/types";
import { fleet } from "@/runtime";
import { findPane, tabTitle } from "@/topology";

/**
 * Close a pane or tab of a computer (feature `close`): asks first when a command runs in it, else closes
 * at once. The phone holds the close for 5 s with Undo (fleet.ts `holdClose`; ui/UndoClose.tsx says so
 * on every page). When the pane on screen (`current`) is among what closed, the screen moves to a pane
 * beside it, else to Home; `beforeMove` runs first (the Tabs sheet closes itself, so the pane beside
 * takes the closed one's place under it). Refusals go to `onError`. `confirm`: the page's or the
 * sheet's `useConfirm().ask`, one question everywhere.
 */
export function useClose(
  hostKey: string,
  current: number,
  onError: (message: string | null) => void,
  confirm: (title: string, message: string, action: string) => Promise<boolean>,
  beforeMove?: () => void,
): (paneId: number, kind: CloseKind) => void {
  const router = useRouter();
  const scope = useActionScope(`${hostKey}:${current}`);
  // one at a time: a second tap while the first question is open would close two
  const busy = useRef(false);
  return (paneId, kind) => {
    if (busy.current) return;
    const windows = fleet.state.hosts.find((h) => h.record.key === hostKey)?.windows ?? [];
    const loc = findPane(windows, paneId);
    if (!loc) return;
    const title = kind === "tab" ? tabTitle(loc.tab) : `${tabTitle(loc.tab)} · pane ${loc.paneIndex + 1}`;
    const ask = closeConfirm(kind, title, runningCount(loc.tab, paneId, kind));
    const isCurrent = scope.capture();
    busy.current = true;
    void (async () => {
      try {
        if (ask && !(await confirm(ask.title, ask.message, ask.action))) return;
        if (!isCurrent()) return;
        onError(null);
        const shown = closesCurrent(loc.tab, current, paneId, kind);
        // the pane Undo opens again is the one that was on screen
        const next = afterClose(windows, paneId, kind);
        const r = fleet.holdClose({ host: hostKey, pane: shown ? current : paneId, kind, title, shown });
        if (!r.ok) return onError(r.message);
        if (!shown) return;
        beforeMove?.();
        if (next === null) router.dismissTo("/");
        else router.replace({ pathname: "/host/[key]/pane/[id]", params: { key: hostKey, id: String(next) } });
      } finally {
        busy.current = false;
      }
    })();
  };
}
