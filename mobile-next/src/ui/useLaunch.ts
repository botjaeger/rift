import { useActionScope } from "@/ui/useActionScope";
import { useRouter } from "expo-router";
import { useEffect, useRef, useState } from "react";
import { AccessibilityInfo } from "react-native";
import type { HostView } from "@/fleet";
import { launchAsks, launchProgram, launchVisit, type Opened, type Program } from "@/launch";
import type { OpenKind } from "@/protocol/types";
import { authenticate, fleet, useApp, useLock } from "@/runtime";
import { openNewTab } from "./newTab";

const sleep = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));

/** A tile tapped: the program, what it types (a cd first when another folder was chosen) and the folder it starts in. */
export interface Start {
  program: Program;
  commands: string[];
  /** Where the new tab or pane ends up (kept among the computer's recent folders); null: not known. */
  folder: string | null;
  /** Sent with the open (the computer takes the folder: `open_cwd`); null/absent: a cd is typed instead. */
  cwd?: string | null;
}

/**
 * The New sheet's work: a tile tapped (`pick`) asks first when it types something and Settings ›
 * Ask before running is on (`ask`, then `go`), Face ID as any Run, opens the tab beside `pane`
 * (else the computer's active one) or splits `pane`, types the commands into it, keeps the folder among the computer's recent ones,
 * and goes to the new pane. `from` is where the sheet was opened: "home" (the All tabs page, one
 * sheet to close, the pane opens over it), "sheet" (the All tabs sheet over a pane: two to close)
 * or a pane itself (absent: its ⋯ menu, ⌘T; one to close). Over a pane the new pane takes that
 * pane's place, so Back still leads where it led.
 */
export function useLaunch({ host, kind, pane, from }: { host: HostView | undefined; kind: OpenKind; pane: number | null; from: string | undefined }) {
  const router = useRouter();
  const s = useApp();
  const lock = useLock();
  const hostKey = host?.record.key ?? "";
  const scope = useActionScope(launchVisit(hostKey, kind, pane));
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [ask, setAsk] = useState<Start | null>(null);
  // the pane that opened although its program did not start: the sheet offers to go there
  const [opened, setOpened] = useState<number | null>(null);
  // one at a time: a second tap while the first is out would open two
  const out = useRef(false);
  const home = from === "home";

  const close = () => {
    if (scope.leave()) router.back();
  };
  // Presented natively above the app's lock screen: when the app locks, close it.
  useEffect(() => {
    if (lock.locked) close();
  });

  const finish = (target: number | undefined) => {
    if (!scope.leave()) return;
    router.dismiss(from === "sheet" ? 2 : 1);
    if (target === undefined) return;
    const route = { pathname: "/host/[key]/pane/[id]", params: { key: hostKey, id: String(target) } } as const;
    if (home) router.push(route);
    else router.replace(route);
  };

  const go = async (start: Start) => {
    if (!host || out.current) return;
    out.current = true;
    setBusy(true);
    setError(null);
    setOpened(null);
    setAsk(null);
    const current = scope.capture();
    try {
      if (launchAsks(start.commands, s.settings).auth) {
        const auth = await authenticate(`Run ${start.commands.join(" then ")} on ${host.record.name}`);
        if (!current()) return;
        if (!auth.ok) {
          if (auth.message !== "Cancelled.") setError(auth.message);
          return;
        }
      }
      const open = async (): Promise<Opened> => {
        if (kind === "tab") return openNewTab(host, current, pane, start.cwd ?? null);
        if (pane === null) return { ok: false, message: "This pane has closed." };
        const r = await fleet.openShell(hostKey, pane, "pane", start.cwd ?? null);
        return r.ok ? { ok: true, pane: r.pane } : { ok: false, message: r.message };
      };
      const r = await launchProgram(start.commands, {
        open,
        run: (target, command) => fleet.run(hostKey, target, command, { notify: false, fromDraft: false }),
        wait: sleep,
        current,
      });
      // kept even when the sheet went away meanwhile: the tab did start there
      if (r.ok && start.folder !== null) fleet.noteFolder(hostKey, start.folder);
      if (!current()) return;
      if (r.ok) {
        AccessibilityInfo.announceForAccessibility(kind === "tab" ? "New tab opened" : "New pane opened");
        return finish(r.pane);
      }
      if (r.opened !== undefined) setOpened(r.opened);
      if (r.message) setError(r.message);
    } finally {
      out.current = false;
      setBusy(false);
    }
  };

  const pick = (start: Start) => {
    if (out.current) return;
    if (launchAsks(start.commands, s.settings).confirm) {
      setError(null);
      setOpened(null);
      return setAsk(start);
    }
    void go(start);
  };

  return { error, busy, ask, setAsk, opened, pick, go, close, finish };
}
