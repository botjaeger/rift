import type { Pick } from "@/answer";
import { answerReason, needsAuthBeforeRun } from "@/lock";
import type { Waiting } from "@/protocol/types";
import { authenticate, fleet } from "@/runtime";
import type { Settings } from "@/stores";

/**
 * Answers a pane's question from the pane screen (a tap on the card's option, or its number or words
 * sent from the message box): the authentication Settings asks for, then `fleet.answer`. `current`:
 * the visit still holds after the authentication. `onSend`: the answer goes out now. A refusal's
 * `message` is null when there is nothing to say (cancelled, or the pane was left).
 */
export async function answerAsk(o: {
  hostKey: string;
  paneId: number;
  w: Waiting;
  pick: Pick;
  program: string | null;
  hostName: string | null;
  settings: Settings;
  current: () => boolean;
  onSend?: () => void;
}): Promise<{ ok: true } | { ok: false; message: string | null }> {
  if (needsAuthBeforeRun(o.settings)) {
    const auth = await authenticate(answerReason(o.program, o.hostName, o.w.kind === "choice"));
    if (!o.current()) return { ok: false, message: null };
    if (!auth.ok) return { ok: false, message: auth.message === "Cancelled." ? null : auth.message };
  }
  o.onSend?.();
  const r = await fleet.answer(o.hostKey, o.paneId, o.w, o.pick);
  return r.ok ? { ok: true } : { ok: false, message: r.message };
}
