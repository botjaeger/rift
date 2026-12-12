import { useLocalSearchParams, useNavigation, useRouter } from "expo-router";
import { useEffect } from "react";
import { pagePresentation } from "@/pagePresentation";
import { useLock } from "@/runtime";
import { ConnectionPage } from "@/ui/ConnectionPage";

/**
 * "Connection": how a computer is being reached (opened from the pane's top bar and reconnect
 * line, This pane, a computer's page and Home's computer card; from the pane with the pane, for
 * its steps).
 */
export default function ConnectionScreen() {
  const { key, pane, view } = useLocalSearchParams<{ key: string; pane?: string; view?: string }>();
  const router = useRouter();
  const navigation = useNavigation();
  const lock = useLock();
  // Over a sheet (This pane) the page is presented natively above the app's lock screen: when the
  // app locks, close it. As a card it is under the lock screen like every page.
  useEffect(() => {
    if (!lock.locked) return;
    const state = navigation.getState();
    const self = state?.routes[state.index ?? state.routes.length - 1];
    if (state && self && pagePresentation(state.routes, self.key) === "fullScreenModal") router.back();
  }, [lock.locked, router, navigation]);
  const paneId = pane !== undefined && /^\d+$/.test(pane) ? Number(pane) : null;
  return <ConnectionPage hostKey={key} paneId={paneId} view={view === "blocks" ? "blocks" : "screen"} />;
}
