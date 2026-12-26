import { useFocusEffect } from "expo-router";
import { useCallback, useState } from "react";
import { AppState } from "react-native";
import type { AiAccount } from "@/protocol/types";
import { fleet } from "@/runtime";

/** How often a screen that shows the limits asks again. */
const LIMITS_EVERY_MS = 30_000;
/** No answer, or the app was not in front: asked again this soon. */
const LIMITS_RETRY_MS = 5_000;
/** Older limits are not shown when a sheet opens. */
const LIMITS_FRESH_MS = 60_000;

let last: { host: string; at: number; accounts: AiAccount[] } | null = null;

/**
 * The computer's AI accounts and their limits, asked while the screen is in front and the app is
 * open. The sheet opens with what This pane's row had. `accounts` null: no answer yet; `silent`:
 * the last question had none (the accounts of an earlier answer stay).
 */
export function useAiLimits(host: string, on: boolean): { accounts: AiAccount[] | null; silent: boolean } {
  const [seen, setSeen] = useState<{ accounts: AiAccount[] | null; silent: boolean }>(() => ({
    accounts: last && last.host === host && Date.now() - last.at < LIMITS_FRESH_MS ? last.accounts : null,
    silent: false,
  }));
  useFocusEffect(
    useCallback(() => {
      if (!on) return;
      let live = true;
      let timer: ReturnType<typeof setTimeout> | undefined;
      const ask = async () => {
        const active = AppState.currentState === "active";
        const accounts = active ? await fleet.aiLimits(host) : null;
        if (!live) return;
        if (accounts) {
          last = { host, at: Date.now(), accounts };
          setSeen({ accounts, silent: false });
        } else if (active) setSeen((s) => (s.silent ? s : { ...s, silent: true }));
        timer = setTimeout(() => void ask(), accounts ? LIMITS_EVERY_MS : LIMITS_RETRY_MS);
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
