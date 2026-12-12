import { usePathname, useRouter } from "expo-router";
import { useEffect } from "react";
import { View } from "react-native";
import { useApp } from "@/runtime";
import { replacedPairing, restoreTarget } from "@/stores";
import { AllTabs } from "@/ui/AllTabs";
import { FirstRun } from "@/ui/FirstRun";
import { useColors } from "@/ui/theme";

/** The last pane is reopened once per app run, on the first launch of the root. */
let restored = false;

/**
 * The root. The terminal is the app: a cold start opens the pane open last; with none, Home (the
 * Stitch Home render: the computer's tabs as live cards), under every pane, so leaving a pane
 * lands there. With no paired computer: first run.
 */
export default function Root() {
  const router = useRouter();
  const s = useApp();
  const colors = useColors();

  // A cold start goes straight back to the pane open last, while its computer is still paired.
  // Only when the root is on screen then: a pane already on top (a tapped alert, a link) is not
  // pushed a second time, whose Back would then only lead to the first.
  const path = usePathname();
  useEffect(() => {
    if (restored || !s.ready) return;
    restored = true;
    if (path !== "/") return;
    // never to an old pairing of a computer paired again: it does not connect on its own
    const all = s.hosts.map((h) => h.record);
    const target = restoreTarget(
      s.lastView,
      all.filter((r) => !replacedPairing(r, all)),
    );
    if (!target || target.pane === null) return;
    router.push({ pathname: "/host/[key]/pane/[id]", params: { key: target.host, id: String(target.pane), restored: "1" } });
  }, [s.ready, s.lastView, s.hosts, router, path]);

  // still reading the pairings (the keychain): the ground alone, never Home with no computer
  // before first run (seen on a fresh install whose read outlasted the splash)
  if (!s.ready && !s.loadError) return <View style={{ flex: 1, backgroundColor: colors.bg }} accessibilityLabel="Loading" />;
  if (s.hosts.length === 0 && !s.loadError) return <FirstRun />;
  return <AllTabs mode="page" />;
}
