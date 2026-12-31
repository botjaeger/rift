import * as Notifications from "expo-notifications";
import * as SplashScreen from "expo-splash-screen";
import { DarkTheme, DefaultTheme, Stack, ThemeProvider, useRootNavigationState, useRouter } from "expo-router";
import { StatusBar } from "expo-status-bar";
import * as SystemUI from "expo-system-ui";
import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";
import { LogBox, Platform, View } from "react-native";
import { GestureHandlerRootView } from "react-native-gesture-handler";
import { SafeAreaProvider, useSafeAreaInsets } from "react-native-safe-area-context";
import { takeAppAction, watchAppAction, watchLinkTaps } from "../../modules/rift-keys";
import { isAppAction, noteAppAction, runAppAction } from "@/appActions";
import { alertAuth, answerReason } from "@/lock";
import { programName } from "@/now";
import { findPane } from "@/topology";
import { tapTarget } from "@/notify";
import Constants from "expo-constants";
import { parseChangelog, releaseKey, releasesSince } from "@/changelog";
import { CHANGELOG } from "@/changelog.data";
import { APP_UPDATE } from "@/release";
import { appLock, authenticate, fleet, kv, startPlatformWatchers, useApp, useLock } from "@/runtime";
import { loadSeenRelease, replacedPairing, saveSeenRelease } from "@/stores";
import { paneAnimation } from "@/paneAnimation";
import { openLink, setLinkHandler } from "@/links";
import { openLink as openLinkThroughTunnel } from "@/tunnel/open";
import { LockGate } from "@/ui/LockGate";
import { useReduceMotion } from "@/ui/useReduceMotion";
import { openOnTop } from "@/ui/openOnTop";
import { Splash } from "@/ui/Splash";
import { watchHostPanes } from "@/ui/hostPanes";
import { pagePresentation, rootStack } from "@/pagePresentation";
import { PaletteProvider, radius, type Palette } from "@/ui/theme";
import { useAppPalette } from "@/ui/useAppPalette";

// expo-router builds its links from the first scheme ("rift"); "rift-remote" is the pairing
// link's scheme, kept on purpose, so the dev notice about several schemes is expected.
LogBox.ignoreLogs(["Linking found multiple possible URI schemes"]);

// The native splash (the ground only) stays until the animated one (ui/Splash.tsx) is on screen.
void SplashScreen.preventAutoHideAsync().catch(() => undefined);

// A link straight to a screen (a notification tap, rift://host/…/pane/…) keeps the root below
// it, so Back leads to All tabs instead of out of the app.
export const unstable_settings = { anchor: "index" };

// a tapped `localhost` link opens the computer's page through the tunnel (src/tunnel/open)
setLinkHandler(openLinkThroughTunnel);
// iOS opens a link detected in the output itself (Safari, the phone's own localhost): its taps come
// here instead (the LocalPageAlert board: not connected, the alert says so)
const stopLinkTaps = watchLinkTaps(openLink);
(module as { hot?: { dispose(f: () => void): void } }).hot?.dispose(stopLinkTaps);

/** The navigators' own grounds (containers, cards, the tab bar's) in the palette's colours: the
 *  navigator's own white showed around a page while it slid in or out. */
function navTheme(colors: Palette) {
  const base = colors.dark ? DarkTheme : DefaultTheme;
  return {
    ...base,
    dark: colors.dark,
    colors: {
      ...base.colors,
      background: colors.bg,
      card: colors.chrome,
      border: colors.chrome,
      text: colors.textBright,
      primary: colors.accent,
    },
  };
}

/**
 * On its side the phone's Dynamic Island and corners take the left and right edges: every page keeps
 * clear of them (the safe area's sides), as each keeps clear of the status bar on top. Pages drew from
 * the edge, All tabs' marks and the pane's cards under the island (the class "content under the sensor
 * housing on its side", test/sweep-C-landscape.test.ts).
 */
function SideSafe({ ground, children }: { ground: string; children: ReactNode }) {
  const insets = useSafeAreaInsets();
  return <View style={{ flex: 1, paddingLeft: insets.left, paddingRight: insets.right, backgroundColor: ground }}>{children}</View>;
}

/** Notifications already opened in this app run (kept across root remounts). */
const openedTaps = new Set<string>();

/** Whether `ok()` holds within `ms` (checked every 100 ms). */
async function until(ok: () => boolean, ms: number): Promise<boolean> {
  for (let waited = 0; !ok(); waited += 100) {
    if (waited >= ms) return false;
    await new Promise((r) => setTimeout(r, 100));
  }
  return true;
}

/** Opens the pane (or the AI limits) a tapped notification is about, once per notification. */
function useNotificationTaps() {
  const router = useRouter();
  useEffect(() => {
    if (Platform.OS === "web") return;
    const open = (r: Notifications.NotificationResponse | null) => {
      const target = tapTarget(r, openedTaps);
      if (!target) return;
      // Handled: a later launch-response read must not open it again.
      Notifications.clearLastNotificationResponse();
      if ("limits" in target) {
        openOnTop(router, { pathname: "/ai-limits", params: { key: target.host } });
        return;
      }
      if (target.ask === undefined) {
        openOnTop(router, { pathname: "/host/[key]/pane/[id]", params: { key: target.host, id: String(target.pane) } });
        return;
      }
      // a "Needs you" alert: its choices answer it, a tap opens the question
      const question = () => openOnTop(router, { pathname: "/answer", params: { key: target.host, pane: String(target.pane) } });
      const choice = target.choice;
      if (choice === undefined) return question();
      void (async () => {
        // a cold start: the settings, and with them the app lock, are read first
        if (!(await until(() => fleet.state.ready, 10_000))) return question();
        const auth = alertAuth(fleet.state.settings, appLock.getSnapshot().locked);
        // locked: the lock screen asks by itself; the answer waits for its unlock
        if (auth === "unlock" && !(await until(() => !appLock.getSnapshot().locked, 60_000))) return question();
        if (auth === "authenticate") {
          // an alert's action answers a menu: "Answer Claude Code on MacBook Pro" (FaceIdAnswer)
          const h = fleet.host(target.host);
          const loc = h ? findPane(h.windows, target.pane) : null;
          const r = await authenticate(answerReason(loc ? programName(loc.pane) : null, h?.record.name ?? null));
          if (!r.ok) return question();
        }
        const r = await fleet.answerFromAlert(target.host, target.pane, target.ask!, choice, target.reply);
        // not sent (moved on, not connected): show what it asks now
        if (!r.ok) question();
      })();
    };
    const sub = Notifications.addNotificationResponseReceivedListener(open);
    open(Notifications.getLastNotificationResponse());
    return () => sub.remove();
  }, [router]);
}

/**
 * An item chosen in the app icon's menu: once the settings are read and the app is unlocked (its sheets
 * would stand over the lock screen). Waiting Questions also waits a moment for a computer to answer.
 */
function useAppActions() {
  const router = useRouter();
  useEffect(() => {
    const take = () => {
      const action = takeAppAction();
      if (!isAppAction(action)) return;
      noteAppAction();
      void (async () => {
        if (!(await until(() => fleet.state.ready, 10_000))) return;
        if (!(await until(() => !appLock.getSnapshot().locked, 60_000))) return;
        const app = () => {
          const { hosts, lastView } = fleet.state;
          const records = hosts.map((h) => h.record);
          return { hosts: hosts.filter((h) => !replacedPairing(h.record, records)), lastView };
        };
        if (action === "questions") await until(() => app().hosts.some((h) => h.topology), 3000);
        runAppAction(action, app(), router, (v) => void fleet.setLastView(v));
      })();
    };
    const stop = watchAppAction(take);
    take();
    return stop;
  }, [router]);
}

/**
 * What's New once per new release (an update or a new build): after the settings are read and
 * any unlock, the notes since the release last seen. A first launch only remembers the release.
 */
function useWhatsNew() {
  const router = useRouter();
  const { ready } = useApp();
  const { locked } = useLock();
  useEffect(() => {
    if (!ready || locked || whatsNewChecked) return;
    whatsNewChecked = true;
    void (async () => {
      const current = releaseKey(Constants.expoConfig?.version ?? "", APP_UPDATE);
      const seen = await loadSeenRelease(kv);
      if (seen === current) return;
      await saveSeenRelease(kv, current).catch(() => undefined);
      if (releasesSince(parseChangelog(CHANGELOG), seen, current).length > 0) {
        router.push({ pathname: "/whats-new", params: { seen: seen ?? "" } });
      }
    })();
  }, [ready, locked, router]);
}

/** Checked once per app run (kept across root remounts). */
let whatsNewChecked = false;

/** The splash plays once per app run (kept across root remounts). */
let splashPlayed = false;

export default function RootLayout() {
  // Settings › Appearance: the computer's theme, the phone's light or dark, or a chosen one
  const colors = useAppPalette();
  const nav = useMemo(() => navTheme(colors), [colors]);
  // the root stack, from its state hook: reading the navigation's state inside options runs during render
  // and may be stale (a Metro warning). A page being pushed is not in it yet, and pagePresentation
  // counts every route below then, so a stack one render behind still presents it right.
  const stack = rootStack(useRootNavigationState());
  // a pushed page's options: no header (each draws its own), a card, or full screen over a sheet
  const page =
    (title: string, more: object = {}) =>
    ({ route }: { route: { key?: string } }) => ({
      headerShown: false,
      title,
      presentation: pagePresentation(stack, route.key ?? ""),
      ...more,
    });
  // the native ground behind the pages (a sheet's corners, a page sliding in)
  useEffect(() => {
    void SystemUI.setBackgroundColorAsync(colors.bg).catch(() => undefined);
  }, [colors.bg]);
  useEffect(() => {
    void fleet.init();
    return startPlatformWatchers();
  }, []);
  // the pane last shown on each computer: where Computers' switch lands (src/computers.ts)
  useEffect(() => watchHostPanes(), []);
  useNotificationTaps();
  useAppActions();
  useWhatsNew();
  // with Reduce Motion every page fades instead of sliding (paneAnimation, the Stack's options)
  const reduceMotion = useReduceMotion();
  const [splash, setSplash] = useState(!splashPlayed);
  const splashDone = useCallback(() => {
    splashPlayed = true;
    setSplash(false);
  }, []);
  const barStyle = colors.dark ? ("light" as const) : ("dark" as const);

  return (
    // the gesture handler's root: the Keys lists drag their rows with its pan (ui/ReorderRow.tsx),
    // the tab bar swipes with its fling (ui/TabBar.tsx)
    <GestureHandlerRootView style={{ flex: 1 }}>
    <SafeAreaProvider>
    <PaletteProvider palette={colors}>
      <StatusBar style={barStyle} />
      <ThemeProvider value={nav}>
        <LockGate>
          <SideSafe ground={colors.bg}>
          <Stack
            screenOptions={{
              headerStyle: { backgroundColor: colors.chrome },
              headerTintColor: colors.textBright,
              headerTitleStyle: { color: colors.textBright },
              headerShadowVisible: false,
              contentStyle: { backgroundColor: colors.bg },
              // iOS asks the screen on top for its status bar (UIViewControllerBasedStatusBarAppearance,
              // which the iOS 27 SDK needs): it follows the app's theme (dark or light), not the phone's setting
              statusBarStyle: barStyle,
              // Reduce Motion: every page crossfades in and out, none slides (phone plan §9)
              ...(reduceMotion ? { animation: "fade" as const } : null),
            }}
          >
            {/* Every page draws its own header, as the boards do (src/ui/Screen.tsx PageHeader). */}
            <Stack.Screen name="index" options={{ headerShown: false, title: "Tabs" }} />
            <Stack.Screen name="settings" options={{ headerShown: false, title: "Settings" }} />
            {/* R1's pushed pages: a card from a page, full screen over a sheet (src/pagePresentation.ts) */}
            <Stack.Screen name="notifications" options={page("Notifications")} />
            <Stack.Screen name="settings-ntfy" options={page("Push alerts")} />
            <Stack.Screen name="about" options={page("About")} />
            <Stack.Screen name="appearance" options={page("Appearance")} />
            <Stack.Screen name="computer" options={page("Computer")} />
            <Stack.Screen name="computers" options={page("Computers")} />
            <Stack.Screen name="connection" options={page("Connection")} />
            {/* Tabs (the Stitch Tab list render): a sheet over the pane, the old Panes route lands in it too (ui/AllTabs.tsx) */}
            <Stack.Screen
              name="tabs"
              options={{
                title: "Tabs",
                presentation: "formSheet",
                sheetAllowedDetents: "fitToContents",
                sheetGrabberVisible: true,
                sheetCornerRadius: radius.control,
                headerShown: false,
                contentStyle: { backgroundColor: colors.sheet },
              }}
            />
            <Stack.Screen
              name="panes"
              options={{
                title: "Tabs",
                presentation: "formSheet",
                sheetAllowedDetents: "fitToContents",
                sheetGrabberVisible: true,
                sheetCornerRadius: radius.control,
                headerShown: false,
                contentStyle: { backgroundColor: colors.sheet },
              }}
            />
            {/* Home's Computers (the "Computer list" boards): a sheet over the tabs it switches */}
            <Stack.Screen
              name="switch-computer"
              options={{
                title: "Computers",
                presentation: "formSheet",
                sheetAllowedDetents: "fitToContents",
                sheetGrabberVisible: true,
                sheetCornerRadius: radius.control,
                headerShown: false,
                contentStyle: { backgroundColor: colors.sheet },
              }}
            />
            {/* the New sheet (the UxNew board); the old New tab and New pane routes land in it too */}
            <Stack.Screen
              name="new"
              options={{
                title: "New",
                presentation: "formSheet",
                sheetAllowedDetents: "fitToContents",
                sheetGrabberVisible: true,
                sheetCornerRadius: radius.control,
                headerShown: false,
                contentStyle: { backgroundColor: colors.sheet },
              }}
            />
            <Stack.Screen
              name="new-tab"
              options={{
                title: "New",
                presentation: "formSheet",
                sheetAllowedDetents: "fitToContents",
                sheetGrabberVisible: true,
                sheetCornerRadius: radius.control,
                headerShown: false,
                contentStyle: { backgroundColor: colors.sheet },
              }}
            />
            <Stack.Screen
              name="local-page"
              options={{
                title: "Open a Local Page",
                presentation: "formSheet",
                sheetAllowedDetents: "fitToContents",
                sheetGrabberVisible: true,
                sheetCornerRadius: radius.control,
                headerShown: false,
                contentStyle: { backgroundColor: colors.sheet },
              }}
            />
            <Stack.Screen
              name="new-pane"
              options={{
                title: "New",
                presentation: "formSheet",
                sheetAllowedDetents: "fitToContents",
                sheetGrabberVisible: true,
                sheetCornerRadius: radius.control,
                headerShown: false,
                contentStyle: { backgroundColor: colors.sheet },
              }}
            />
            <Stack.Screen name="add" options={page("Paste a Pairing Link")} />
            <Stack.Screen name="scan" options={page("Add a Computer", { contentStyle: { backgroundColor: colors.camera }, statusBarStyle: "light" })} />
            <Stack.Screen name="pair" options={page("Pair")} />
            <Stack.Screen name="host/[key]/index" options={{ headerShown: false, title: "Tabs" }} />
            {/* Back by the edge swipe only: iOS 26 takes a swipe anywhere as Back, which the dock's
                swipe between tabs and the pane's sideways-scrolling blocks need. */}
            {/* The tab row's ‹ and › replace the pane (pane/[id].tsx, `dir`): the previous tab
                comes in from the left, the next from the right, as a swipe between them moves. */}
            <Stack.Screen
              name="host/[key]/pane/[id]"
              options={({ route }) => ({
                headerShown: false,
                title: "Pane",
                fullScreenGestureEnabled: false,
                animation: paneAnimation((route.params as { dir?: string } | undefined)?.dir, reduceMotion),
              })}
            />
            {/* Keys: Settings › Keys, the key panel's Edit row, a hold on a key */}
            <Stack.Screen name="control-keys" options={page("Keys")} />
            <Stack.Screen name="answer" options={{ headerShown: false, title: "Answer" }} />
            {/* a question card's Full diff (AskCard.tsx): its own page, not a sheet */}
            <Stack.Screen name="change" options={{ headerShown: false, title: "A change in full" }} />
            <Stack.Screen name="diagnostics" options={{ headerShown: false, title: "Diagnostics" }} />
            {/* the Debug board draws its own page header */}
            <Stack.Screen name="debug" options={{ headerShown: false, title: "Debug" }} />
            <Stack.Screen name="speed" options={page("Speed Test")} />
            <Stack.Screen name="changelog" options={{ headerShown: false, title: "What's New" }} />
            <Stack.Screen
              name="whats-new"
              options={{
                title: "What's New",
                presentation: "formSheet",
                sheetAllowedDetents: "fitToContents",
                sheetGrabberVisible: true,
                sheetCornerRadius: radius.control,
                headerShown: false,
                contentStyle: { backgroundColor: colors.sheet },
              }}
            />
            <Stack.Screen
              name="chips"
              options={{
                title: "Prompt chip",
                presentation: "formSheet",
                // every menu fits what it holds (a long list stops at the screen and scrolls);
                // Change folder has its board's height (chips.tsx)
                sheetAllowedDetents: "fitToContents",
                sheetGrabberVisible: true,
                sheetCornerRadius: radius.control,
                headerShown: false,
                contentStyle: { backgroundColor: colors.sheet },
              }}
            />
            {/* This pane (the UxThisPane board): the header's "+N" and the ⋯ menu open it; the old
                pane-chips route lands in it too */}
            <Stack.Screen
              name="this-pane"
              options={{
                title: "This Pane",
                presentation: "formSheet",
                sheetAllowedDetents: "fitToContents",
                sheetGrabberVisible: true,
                sheetCornerRadius: radius.control,
                headerShown: false,
                contentStyle: { backgroundColor: colors.sheet },
              }}
            />
            <Stack.Screen
              name="pane-chips"
              options={{
                title: "This Pane",
                presentation: "formSheet",
                sheetAllowedDetents: "fitToContents",
                sheetGrabberVisible: true,
                sheetCornerRadius: radius.control,
                headerShown: false,
                contentStyle: { backgroundColor: colors.sheet },
              }}
            />
            {/* Memory and CPU (ui: app/usage.tsx): This pane's row of that name opens it */}
            <Stack.Screen
              name="usage"
              options={{
                title: "Memory and CPU",
                presentation: "formSheet",
                sheetAllowedDetents: "fitToContents",
                sheetGrabberVisible: true,
                sheetCornerRadius: radius.control,
                headerShown: false,
                contentStyle: { backgroundColor: colors.sheet },
              }}
            />
            {/* AI limits (app/ai-limits.tsx): This pane's row of that name and an AI limit's alert open it */}
            <Stack.Screen
              name="ai-limits"
              options={{
                title: "AI Limits",
                presentation: "formSheet",
                sheetAllowedDetents: "fitToContents",
                sheetGrabberVisible: true,
                sheetCornerRadius: radius.control,
                headerShown: false,
                contentStyle: { backgroundColor: colors.sheet },
              }}
            />
            <Stack.Screen
              name="diff"
              options={{
                title: "Diff",
                presentation: "formSheet",
                sheetAllowedDetents: [1],
                sheetGrabberVisible: true,
                sheetCornerRadius: radius.control,
                headerShown: false,
                contentStyle: { backgroundColor: colors.sheet },
              }}
            />
            <Stack.Screen
              name="confirm"
              options={{
                title: "Run Command",
                presentation: "formSheet",
                sheetAllowedDetents: "fitToContents",
                sheetGrabberVisible: true,
                sheetCornerRadius: radius.control,
                headerShown: false,
                contentStyle: { backgroundColor: colors.sheet },
              }}
            />
          </Stack>
          </SideSafe>
        </LockGate>
      </ThemeProvider>
      {/* the splash continues the native one: light or dark as the phone is, then the app's theme */}
      {splash ? <Splash onDone={splashDone} /> : null}
    </PaletteProvider>
    </SafeAreaProvider>
    </GestureHandlerRootView>
  );
}
