import { useSyncExternalStore } from "react";
import { draftKey } from "@/fleet";
import { runningProgram } from "@/now";
import { outbox, pending, type OutboxDeps, type OutMessage } from "@/pending";
import { fleet } from "@/runtime";
import { findPane } from "@/topology";

const hostOf = (key: string) => fleet.state.hosts.find((h) => h.record.key === key);

/** The outbox (pending.ts) on the app's fleet. */
export const outboxDeps: OutboxDeps = {
  ready: (key) => {
    const h = hostOf(key);
    return !!h && h.conn.status === "open" && h.topology;
  },
  program: (key, pane) => {
    const h = hostOf(key);
    if (!h) return null;
    const loc = findPane(h.windows, pane);
    if (loc) return runningProgram(loc.pane);
    // tabs not in yet: not known; in, without the pane: it closed
    return h.topology ? null : undefined;
  },
  sendText: (h, p, text) => fleet.sendText(h, p, text),
  sendKeys: (h, p, keys) => fleet.sendKeys(h, p, keys),
  asks: (h, p) => fleet.messageWay(h, p, { attachment: false, enter: true }) === "answer",
  // as the message box's Send (Composer): an attachment never waits here
  say: (h, p, text) => fleet.message(h, p, text, fleet.messageWay(h, p, { attachment: false, enter: true })),
  giveBack: (h, p, text, why) => {
    const key = draftKey(h, p);
    if (text !== "") {
      const draft = fleet.state.drafts[key] ?? "";
      fleet.setDraft(h, p, draft === "" ? text : `${text}\n${draft}`);
    }
    pending.fail(key, why);
  },
};

let started = false;

/**
 * Sends what waits once its computer is back: on every change of the app's state while anything
 * waits (a flush already on its way for a pane is not started again). Started by the first
 * message box; it stays for the app's run.
 */
export function startOutbox(): void {
  if (started) return;
  started = true;
  const poke = () => {
    outbox.keep((key) => !!hostOf(key));
    void outbox.flushAll(outboxDeps);
  };
  fleet.store.subscribe(poke);
  outbox.subscribe(() => {
    // a message queued while its computer is already back (it came back between the tap and here)
    if ([...fleet.state.hosts].some((h) => outbox.waits(h.record.key) && outboxDeps.ready(h.record.key))) void outbox.flushAll(outboxDeps);
  });
}

/** The pane's waiting messages, oldest first. */
export function useOutbox(host: string, pane: number): readonly OutMessage[] {
  return useSyncExternalStore(outbox.subscribe, () => outbox.view(host, pane));
}
