// The limits of the computer's AI accounts (feature `ai-limits`): This pane's AI limits row and the
// sheet it opens. The computer words every text (used or left, date or time left, pacing are its
// settings); the phone only lays them out.

import type { AiAccount, AiLimit } from "./protocol/types";
import { spokenLabel } from "./ui/format";

/** This pane's AI limits value: "4 accounts", "1 account", "None"; `…` until the first answer. */
export function accountsValue(accounts: readonly AiAccount[] | null): string {
  if (accounts === null) return "…";
  if (accounts.length === 0) return "None";
  return accounts.length === 1 ? "1 account" : `${accounts.length} accounts`;
}

/** "resets 11:20" as its own words at the row's end: "Resets 11:20". */
export const resetText = (reset: string): string => reset.charAt(0).toUpperCase() + reset.slice(1);

/** The line under an account's limits: why there are none or why they are old; null: nothing to say. */
export function accountNote(a: AiAccount, computer: string): string | null {
  // (OpenCode has an API key, not a sign-in)
  if (a.sign_in) return a.name === "OpenCode" ? `The API key is not accepted. Enter a new key on ${computer}.` : `The sign-in has expired. Sign in again on ${computer}.`;
  return a.note ?? null;
}

/** An account's heading for a screen reader: "Claude, user@example.com, 2 min ago". */
export const accountSpoken = (a: AiAccount): string => spokenLabel(a.name, a.who, a.age);

/** One limit as one sentence: "5-hour limit, 62% used, resets 11:20, Runs out at 10:50, 30 min early". */
export const limitSpoken = (r: AiLimit): string => spokenLabel(`${r.name} limit`, r.percent, r.reset, r.runs_out);
