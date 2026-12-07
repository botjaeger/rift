import { useLocalSearchParams, useRouter } from "expo-router";
import { useEffect } from "react";
import { useLock } from "@/runtime";
import { ConnectionSheet } from "@/ui/ConnectionSheet";

/** "Connection": how a computer is being reached (opened from a computer's header in All tabs, This pane and the pane's reconnect line, which pass the pane for its steps). */
export default function ConnectionScreen() {
  const { key, pane, view } = useLocalSearchParams<{ key: string; pane?: string; view?: string }>();
  const router = useRouter();
  const lock = useLock();
  // The sheet is presented natively above the app's lock screen: when the app locks, close it.
  useEffect(() => {
    if (lock.locked) router.back();
  }, [lock.locked, router]);
  const paneId = pane !== undefined && /^\d+$/.test(pane) ? Number(pane) : null;
  return <ConnectionSheet hostKey={key} paneId={paneId} view={view === "blocks" ? "blocks" : "screen"} />;
}
