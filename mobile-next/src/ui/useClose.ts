import { useActionScope } from "@/ui/useActionScope";
import { useRouter } from "expo-router";
import { useRef } from "react";
import { AccessibilityInfo } from "react-native";
import { afterClose, closedText, closeConfirm, closesCurrent, runningCount } from "@/closing";
import type { CloseKind } from "@/protocol/types";
import { fleet } from "@/runtime";
import { findPane, tabTitle } from "@/topology";
import { confirmDestructive } from "./confirm";

/**
 * Close a pane or tab of a computer (feature `close`): asks first when a command runs in it (or `always`),
 * closes, and says so (`onDone`, else the screen reader). When the pane on screen (`current`) is
 * among what closed, the screen moves to a pane beside it, else to Home; `beforeMove` runs first
 * (the Tabs sheet closes itself, so the pane beside takes the closed one's place under it).
 * Refusals go to `onError`.
 */
export function useClose(
  hostKey: string,
  current: number,
  onError: (message: string | null) => void,
  onDone?: (text: string) => void,
  beforeMove?: () => void,
  /** How it asks: a page passes its `useConfirm().ask`, a sheet keeps the system's alert. */
  confirm: (title: string, message: string, action: string) => Promise<boolean> = confirmDestructive,
): (paneId: number, kind: CloseKind, always?: boolean) => void {
  const router = useRouter();
  const scope = useActionScope(`${hostKey}:${current}`);
  // one at a time: a second tap while the first is out would close two
  const busy = useRef(false);
  return (paneId, kind, always) => {
    if (busy.current) return;
    const windows = fleet.state.hosts.find((h) => h.record.key === hostKey)?.windows ?? [];
    const loc = findPane(windows, paneId);
    if (!loc) return;
    const title = kind === "tab" ? tabTitle(loc.tab) : `${tabTitle(loc.tab)} · pane ${loc.paneIndex + 1}`;
    const ask = closeConfirm(kind, title, runningCount(loc.tab, paneId, kind), always);
    const isCurrent = scope.capture();
    busy.current = true;
    void (async () => {
      try {
        if (ask && !(await confirm(ask.title, ask.message, ask.action))) return;
        if (!isCurrent()) return;
        onError(null);
        const r = await fleet.closeShell(hostKey, paneId, kind);
        if (!isCurrent()) return;
        if (!r.ok) return onError(r.message);
        const text = closedText(kind, title);
        if (!closesCurrent(loc.tab, current, paneId, kind)) {
          if (onDone) onDone(text);
          else AccessibilityInfo.announceForAccessibility(text);
          return;
        }
        AccessibilityInfo.announceForAccessibility(text);
        beforeMove?.();
        const next = afterClose(windows, paneId, kind);
        if (next === null) router.dismissTo("/");
        else
          router.replace({
            pathname: "/host/[key]/pane/[id]",
            params: { key: hostKey, id: String(next), toast: text },
          });
      } finally {
        busy.current = false;
      }
    })();
  };
}
