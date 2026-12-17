import { useEffect } from "react";
import { useLock } from "@/runtime";

/**
 * For a `Modal`: it is presented above the lock screen, so an `open` one closes when the app locks
 * (a sheet closes itself the same way). Returns whether the app is locked.
 */
export function useCloseOnLock(open: boolean, close: () => void): boolean {
  const { locked } = useLock();
  useEffect(() => {
    if (open && locked) close();
  }, [open, locked, close]);
  return locked;
}
