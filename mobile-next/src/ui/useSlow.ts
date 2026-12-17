import { useEffect, useState } from "react";

/** True once `on` has lasted `ms`, until it ends: a loader that a quick answer never flashes. */
export function useSlow(on: boolean, ms: number): boolean {
  const [slow, setSlow] = useState(false);
  useEffect(() => {
    if (!on) return;
    const t = setTimeout(() => setSlow(true), ms);
    return () => {
      clearTimeout(t);
      setSlow(false);
    };
  }, [on, ms]);
  return on && slow;
}
