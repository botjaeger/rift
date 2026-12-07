import { useEffect, useState } from "react";
import { screenFiles } from "../../modules/rift-term";
import { LastScreens, type StoredScreen } from "@/lastScreen";

/** The app's last screens (lastScreen.ts) in the native files (none on Android or the web). */
export const lastScreens = new LastScreens(screenFiles);

/**
 * The pane's stored last screen: undefined while it is read (a pane opened again this run has it
 * at once), then the screen or null.
 */
export function useLastScreen(host: string, pane: number): StoredScreen | null | undefined {
  const [got, setGot] = useState<{ key: string; screen: StoredScreen | null } | null>(null);
  const key = `${host}:${pane}`;
  useEffect(() => {
    let live = true;
    void lastScreens.load(host, pane).then((screen) => {
      if (live) setGot({ key, screen });
    });
    return () => {
      live = false;
    };
  }, [host, pane, key]);
  if (got?.key === key) return got.screen;
  return lastScreens.peek(host, pane);
}
