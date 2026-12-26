import { useFocusEffect } from "expo-router";
import { useCallback, useState } from "react";
import { AppState } from "react-native";
import { fleet } from "@/runtime";
import type { UsageMap } from "@/usage";

/** How often an open sheet asks again. */
const EVERY_MS = 2000;
/** The processor's share needs two looks: the second one comes this soon. */
const SECOND_LOOK_MS = 600;
/** Older numbers are not shown when a sheet opens. */
const FRESH_MS = 6000;

let last: { host: string; at: number; panes: UsageMap } | null = null;

/**
 * What the computer's panes use, asked while the screen is in front and the app is open (the
 * computer measures only when asked). `first`: the first answer this screen had (the last one of
 * the sheet before it, when that is fresh). Null: no answer yet.
 */
export function useUsage(host: string, on: boolean): { now: UsageMap | null; first: UsageMap | null } {
  const [seen, setSeen] = useState<{ now: UsageMap | null; first: UsageMap | null }>(() => {
    const panes = last && last.host === host && Date.now() - last.at < FRESH_MS ? last.panes : null;
    return { now: panes, first: panes };
  });
  useFocusEffect(
    useCallback(() => {
      if (!on) return;
      let live = true;
      let timer: ReturnType<typeof setTimeout> | undefined;
      const ask = async () => {
        const panes = AppState.currentState === "active" ? await fleet.usage(host) : null;
        if (!live) return;
        if (panes) {
          const now: UsageMap = new Map(panes.map((p) => [p.pane, p]));
          last = { host, at: Date.now(), panes: now };
          setSeen((s) => ({ now, first: s.first ?? now }));
        }
        const half = panes?.some((p) => p.memory !== undefined && p.cpu === undefined);
        timer = setTimeout(() => void ask(), half ? SECOND_LOOK_MS : EVERY_MS);
      };
      void ask();
      return () => {
        live = false;
        clearTimeout(timer);
      };
    }, [host, on]),
  );
  return seen;
}
