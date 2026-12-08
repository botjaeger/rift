import { useEffect, useState } from "react";
import { AccessibilityInfo } from "react-native";

/**
 * The system's Reduce Motion, read at once and followed while mounted: the one home for every
 * animation that must hold still (the wait cursor, the loading pulse, the tab-to-tab slide).
 */
export function useReduceMotion(): boolean {
  const [reduce, setReduce] = useState(false);
  useEffect(() => {
    let live = true;
    void AccessibilityInfo.isReduceMotionEnabled()
      .then((r) => live && setReduce(r))
      .catch(() => undefined);
    const sub = AccessibilityInfo.addEventListener("reduceMotionChanged", (r) => live && setReduce(r));
    return () => {
      live = false;
      sub.remove();
    };
  }, []);
  return reduce;
}
