import { describe, expect, it, vi } from "vitest";
import * as allTabs from "../src/allTabs";
import { paneLink } from "../src/live";
import { redirectSystemPath } from "../src/app/+native-intent";
import { load, react, type Node } from "./helpers/render";

// The old Tabs, Panes and host routes, which land on Home or the Tabs sheet (its own tests:
// tabs-sheet.test.ts).

// --- every old entry point lands in the sheet --------------------------------------------------------

describe("old entry points land on Home or the Tabs sheet", () => {
  const routeDeps = { react, "@/ui/AllTabs": { AllTabs: "AllTabs" } };

  it("the Tabs and Panes routes are the sheet", () => {
    for (const r of ["app/tabs.tsx", "app/panes.tsx"]) {
      const { default: Page } = load(r, routeDeps) as { default: () => Node };
      expect(Page(), r).toMatchObject({ type: "AllTabs", props: { mode: "sheet" } });
    }
  });

  it("a computer's old page (rift://host/<key>) redirects to the sheet", () => {
    const { default: Page } = load("app/host/[key]/index.tsx", { react, "expo-router": { Redirect: "Redirect", useLocalSearchParams: () => ({ key: "abc" }) } }) as { default: () => Node };
    expect(Page()).toMatchObject({ type: "Redirect", props: { href: { pathname: "/tabs", params: { key: "abc" } } } });
    expect(redirectSystemPath({ path: "/host/abc", initial: true })).toBe("/host/abc");
  });

  it("the root: first run with no computer, else All tabs; a cold start reopens the last pane", () => {
    const push = vi.fn();
    const root = (hosts: object[], lastView: object | null, ready = true, o: { splash?: boolean; locked?: boolean; action?: boolean } = {}) => {
      const deps = {
        react: { ...react, useEffect: (fn: () => void) => fn() },
        "react-native": { View: "View" },
        "@/ui/theme": { useColors: () => ({ bg: "#050505" }) },
        "expo-router": { useRouter: () => ({ push }), usePathname: () => "/" },
        "@/allTabs": allTabs,
        "@/appActions": { startedByAction: () => o.action ?? false },
        "@/ui/Splash": { useSplashShown: () => o.splash ?? false },
        "@/runtime": { useApp: () => ({ ready, loadError: null, hosts, lastView }), useLock: () => ({ locked: o.locked ?? false }) },
        "@/stores": { replacedPairing: () => false, restoreTarget: (l: object | null) => l },
        "@/ui/AllTabs": { AllTabs: "AllTabs" },
        "@/ui/FirstRun": { FirstRun: "FirstRun" },
      };
      const { default: Root } = load("app/index.tsx", deps) as { default: () => Node };
      return Root();
    };
    expect(root([], null)).toMatchObject({ type: "FirstRun" });
    expect(push).not.toHaveBeenCalled();
    // the pairings still being read: the ground alone, never All tabs with "0 computers" before first run
    expect(root([], null, false)).toMatchObject({ type: "View", props: { style: { backgroundColor: "#050505" } } });
    const at = { host: "mbp", pane: 7 };
    // its last tabs are known and it has not answered: Home shows them, and no pane covers it later
    const away = { record: { key: "mbp" }, conn: { status: "connecting" }, topology: false, windows: [], remembered: [{ pid: 0, tabs: [] }] };
    expect(root([away], at, true, { splash: true })).toMatchObject({ type: "AllTabs" });
    root([away], at, true, { locked: true });
    root([away], at);
    expect(push).not.toHaveBeenCalled();
    // the app icon's menu leads elsewhere
    root([{ record: { key: "mbp" }, conn: { status: "open" }, topology: true }], at, true, { action: true });
    expect(push).not.toHaveBeenCalled();
    // it answered while the splash or the lock still covers the app: the pane open last
    expect(root([{ ...away, conn: { status: "open" }, topology: true }], at, true, { splash: true })).toMatchObject({ type: "AllTabs", props: { mode: "page" } });
    expect(push).toHaveBeenCalledWith({ pathname: "/host/[key]/pane/[id]", params: { key: "mbp", id: "7", restored: "1" } });
  });

  it("a pane's link stays rift://host/<key>/pane/<id>, routed as it is", () => {
    expect(paneLink("mbp", 7)).toBe("rift://host/mbp/pane/7");
    expect(redirectSystemPath({ path: "/host/mbp/pane/7", initial: true })).toBe("/host/mbp/pane/7");
  });
});
