import { useEffect, useState } from "react";

/**
 * How long a pane's ended block still holds its program. The block's end reaches the phone with
 * the pane's own updates (the gateway reads a followed pane every 100 ms), the pane's `job` and
 * `running` with the topology (`TOPOLOGY_POLL`, 1 s): for up to a second after a command ends the
 * pane still names its program. Read as "a program no block holds", that stale name flashed the
 * pane's screen up at every command's end, which fitted the desktop's pane to the phone and back.
 */
export const JOB_LAG_MS = 1_500;

/**
 * Whether the pane's blocks hold its running program: the last block runs (or the blocks are not
 * loaded yet), or it ended less than `JOB_LAG_MS` ago (`endedAt`, the phone's clock), while the
 * pane's job may still be the one that ended.
 */
export function blocksHold(lastRunning: boolean, endedAt: number | null, now: number): boolean {
  return lastRunning || (endedAt !== null && now - endedAt < JOB_LAG_MS);
}

/** `blocksHold` over time: true while the last block runs and for `JOB_LAG_MS` after it ends. */
export function useBlockHold(lastRunning: boolean): boolean {
  // `lag`: the last block ended less than JOB_LAG_MS ago (set as it ends, cleared by the timer)
  const [lag, setLag] = useState(false);
  const [prev, setPrev] = useState(lastRunning);
  if (prev !== lastRunning) {
    setPrev(lastRunning);
    setLag(!lastRunning);
  }
  useEffect(() => {
    if (!lag) return;
    const t = setTimeout(() => setLag(false), JOB_LAG_MS);
    return () => clearTimeout(t);
  }, [lag]);
  return lastRunning || lag;
}
