// The app's Fleet, wired to the platform: expo-secure-store (keychain / keystore; memory only on
// web), expo-crypto randomness, the device name, local notifications, network changes
// (expo-network), the app state, and the app lock (expo-local-authentication; on Android also
// FLAG_SECURE through expo-screen-capture).

import * as Clipboard from "expo-clipboard";
import { boxAlive, pending } from "./pending";
import Constants from "expo-constants";
import { getRandomBytes } from "expo-crypto";
import * as Device from "expo-device";
import * as LocalAuthentication from "expo-local-authentication";
import * as Network from "expo-network";
import * as Notifications from "expo-notifications";
import * as ScreenCapture from "expo-screen-capture";
import * as SecureStore from "expo-secure-store";
import * as Updates from "expo-updates";
import { useEffect, useState, useSyncExternalStore } from "react";
import { AppState as RNAppState, Platform } from "react-native";
import { Connectivity, type NetworkSnapshot } from "./connectivity";
import { Fleet, type AppState, type Notifier } from "./fleet";
import { AppLock, authOutcome, biometricLabel, type AuthResult, type BiometricKind, type LockSnapshot } from "./lock";
import { liveActivities } from "../modules/rift-live";
import { livePlan, liveState, type LiveState } from "./live";
import { interruptionLevel, pushTokenProblem, type AskCategory } from "./notify";
import type { SampleAlert } from "./trySamples";
import { OTA_CHECK_INTERVAL_MS, OtaChecks, otaChecker, type OtaStatus } from "./ota";
import { Connection, stopLeftBehind } from "../modules/rift-term/connection";
import type { CoreFactory } from "./protocol/client";
import { MemoryStore, type KeyValueStore } from "./stores";
import { lastScreens } from "./ui/useLastScreen";
import { hapticsSetting } from "./haptics";
import { onKeptZoom, setKeptZoom } from "./paneView";
import { keepTextZoom } from "./textZoom";

/** Cryptographic randomness: expo-crypto (the OS generator), or Web Crypto. Never Math.random. */
export function randomBytes(n: number): Uint8Array {
  const c = (
    globalThis as {
      crypto?: { getRandomValues?: (a: Uint8Array) => Uint8Array };
    }
  ).crypto;
  if (Platform.OS === "web" && c?.getRandomValues) return c.getRandomValues(new Uint8Array(n));
  return getRandomBytes(n);
}

const secureStore: KeyValueStore = {
  get: (key) => SecureStore.getItemAsync(key),
  set: (key, value) => SecureStore.setItemAsync(key, value),
  delete: (key) => SecureStore.deleteItemAsync(key),
};

const notificationsSupported = Platform.OS === "ios" || Platform.OS === "android";

if (notificationsSupported) {
  // Shown in the foreground too: the app's own notifications already exclude the pane on screen;
  // a push alert about that pane is dropped here.
  Notifications.setNotificationHandler({
    handleNotification: async (n) => {
      const data = n.request.content.data as { host?: unknown; pane?: unknown } | undefined;
      const onScreen =
        typeof data?.host === "string" && typeof data.pane === "number" && fleet.isViewing(data.host, data.pane);
      return {
        shouldShowBanner: !onScreen,
        shouldShowList: !onScreen,
        shouldPlaySound: false,
        shouldSetBadge: false,
      };
    },
  });
}

/** How often a computer that stopped answering is tried again while the app is open. */
const STOPPED_PROBE_MS = 30_000;

/** The EAS project push tokens belong to (app.json `extra.eas.projectId`); null in a build without one. */
const pushProjectId: string | null =
  (Constants.expoConfig?.extra as { eas?: { projectId?: string } } | undefined)?.eas?.projectId ??
  Constants.easConfig?.projectId ??
  null;

/**
 * Asks the OS for this device's push token (once notifications are allowed) and gives it to the
 * fleet, which sends it to every computer; without one the app notifies only while it runs.
 */
async function refreshPushToken(): Promise<void> {
  if (!notificationsSupported) return;
  if (!(await Notifications.getPermissionsAsync()).granted) {
    fleet.setPushToken(null);
    return;
  }
  if (!pushProjectId) {
    fleet.setPushToken(null, "this build has no push project.");
    return;
  }
  try {
    fleet.setPushToken((await Notifications.getExpoPushTokenAsync({ projectId: pushProjectId })).data);
  } catch (e) {
    // the raw error (a Java stack line naming FirebaseApp and a docs URL) filled Settings: say
    // it plainly there and keep the detail in the log
    const detail = e instanceof Error ? e.message : String(e);
    console.warn(`push token: ${detail}`);
    fleet.setPushToken(null, pushTokenProblem(detail));
  }
}

/**
 * The build carries the Time Sensitive entitlement (app.config.js `extra.timeSensitive`: not in a
 * RIFT_NO_APNS build, which a free personal team signs and which cannot have it).
 */
const timeSensitive = (Constants.expoConfig?.extra as { timeSensitive?: boolean } | undefined)?.timeSensitive === true;

/** The alert categories registered this run (notify.ts `askCategory`: one per set of actions). */
const categories = new Set<string>();

/** A question's alert being posted, by `host`, `pane` and `ask`: `dismissAsk` waits for it. */
const posting = new Map<string, Promise<unknown>>();
const askAlertKey = (host: string, pane: number, ask: string) => `${host}\n${pane}\n${ask}`;

/** Whether a notification's data is about `ask` in `host`'s `pane`. */
function aboutAsk(content: { data?: unknown }, host: string, pane: number, ask: string): boolean {
  const data = content.data as { host?: unknown; pane?: unknown; ask?: unknown } | undefined;
  return data?.host === host && data.pane === pane && data.ask === ask;
}

/**
 * Posts an alert on this device once notifications are allowed (alerts while the app is closed
 * come through push instead): a question's category is registered before the alert that names it;
 * a delayed one is the system's to show, so it comes even if the app is suspended meanwhile.
 */
async function scheduleAlert(a: {
  title: string;
  subtitle?: string;
  body?: string;
  data: Record<string, unknown>;
  category?: AskCategory | null;
  urgent?: boolean;
  delayMs?: number;
  /** A repeat with the same identifier replaces the alert shown. */
  identifier?: string;
}): Promise<void> {
  if (!(await Notifications.getPermissionsAsync()).granted) return;
  if (a.category && !categories.has(a.category.id)) {
    await Notifications.setNotificationCategoryAsync(a.category.id, a.category.actions);
    categories.add(a.category.id);
  }
  await Notifications.scheduleNotificationAsync({
    ...(a.identifier ? { identifier: a.identifier } : {}),
    content: {
      title: a.title,
      subtitle: a.subtitle || undefined,
      body: a.body || undefined,
      data: a.data,
      interruptionLevel: interruptionLevel(a.urgent === true, timeSensitive),
      ...(a.category ? { categoryIdentifier: a.category.id } : {}),
    },
    trigger: a.delayMs
      ? { type: Notifications.SchedulableTriggerInputTypes.TIME_INTERVAL, seconds: Math.max(1, Math.round(a.delayMs / 1000)) }
      : null,
  });
}

/**
 * Settings › Notifications › Try it: posts `s` now, asking for permission first (the same prompt
 * as the first command's). "denied": notifications are off for Rift; "unsupported": no alerts here.
 * Its data names no computer, so its tap and buttons open and answer nothing.
 */
export async function postSampleAlert(s: SampleAlert): Promise<"posted" | "denied" | "unsupported"> {
  if (!notificationsSupported) return "unsupported";
  if (!(await notifier.requestPermission())) return "denied";
  await scheduleAlert({ ...s.parts, data: s.data, category: s.category, urgent: s.urgent, identifier: s.identifier });
  return "posted";
}

/** Whether iOS lets Rift alert: null until read, or while it was never asked (the first alert asks). */
export function useAlertsAllowed(): boolean | null {
  const [allowed, setAllowed] = useState<boolean | null>(null);
  useEffect(() => {
    if (!notificationsSupported) return;
    let live = true;
    const read = () =>
      void Notifications.getPermissionsAsync().then(
        (p) => live && setAllowed(p.granted ? true : p.canAskAgain ? null : false),
        () => undefined,
      );
    read();
    // back from the phone's Settings
    const sub = RNAppState.addEventListener("change", (s) => s === "active" && read());
    return () => {
      live = false;
      sub.remove();
    };
  }, []);
  return allowed;
}

const notifier: Notifier = {
  async requestPermission() {
    if (!notificationsSupported) return false;
    const current = await Notifications.getPermissionsAsync();
    if (current.granted) return true;
    if (!current.canAskAgain) return false;
    const granted = (await Notifications.requestPermissionsAsync()).granted;
    if (granted) void refreshPushToken();
    return granted;
  },
  async notify({ title, subtitle, body, data, category, urgent, delayMs }) {
    if (!notificationsSupported) return;
    const post = scheduleAlert({ title, subtitle, body, data, category, urgent, delayMs });
    if (!("pane" in data) || data.ask === undefined) return post;
    const key = askAlertKey(data.host, data.pane, data.ask);
    posting.set(key, post);
    try {
      await post;
    } finally {
      if (posting.get(key) === post) posting.delete(key);
    }
  },
  async dismissAsk(host, pane, ask) {
    if (!notificationsSupported) return;
    // one still being posted: take it back once it is scheduled
    await posting.get(askAlertKey(host, pane, ask))?.catch(() => undefined);
    // still delayed (answered at the desk within ASK_QUIET_MS): it never shows
    for (const r of await Notifications.getAllScheduledNotificationsAsync())
      if (aboutAsk(r.content, host, pane, ask)) await Notifications.cancelScheduledNotificationAsync(r.identifier);
    for (const n of await Notifications.getPresentedNotificationsAsync())
      if (aboutAsk(n.request.content, host, pane, ask)) await Notifications.dismissNotificationAsync(n.request.identifier);
  },
};

/** The app's key-value store (the keychain on a phone). */
export const kv: KeyValueStore = Platform.OS === "web" ? new MemoryStore() : secureStore;

/** The connections to the computers: the Rust core's (modules/rift-term), on its own thread. */
const core: CoreFactory = (config, onEvent) => new Connection(config, onEvent);

// a reload ("Restart now" after an update, a dev reload) drops the old runtime's connection
// objects unfreed, each still holding one of the computer's 8 slots: stop them first
stopLeftBehind();
export const fleet = new Fleet({
  core,
  kv,
  randomBytes,
  platform: Platform.OS,
  systemDeviceName: Device.deviceName ?? Device.modelName ?? "Phone",
  notifier,
  clipboard: (text) => Clipboard.setStringAsync(text),
});

// A development Fast Refresh runs this module again with a new Fleet while the native
// connections stay: the old Fleet's must end, or each edit adds sockets per computer until the
// gateway's MAX_CONNECTIONS are taken ("too many connections").
(module as { hot?: { dispose(f: () => void): void } }).hot?.dispose(() => fleet.shutdown());

// what waits in a message box goes with its pane or its computer; once the computers are read at
// launch, the last screens of any no longer paired go too (an unpair that failed after the
// computer was removed, or ended with the app)
let screensKept = false;
fleet.store.subscribe(() => {
  const { hosts, ready } = fleet.store.getSnapshot();
  if (ready) pending.keep((box) => boxAlive(hosts, box));
  if (ready && !screensKept) {
    screensKept = true;
    void lastScreens.keepHosts(hosts.map((h) => h.record.key));
  }
});

// Settings › Haptics and Text size, applied where they act (haptics.ts, paneView.ts `keptZoom`)
fleet.store.subscribe(() => {
  hapticsSetting.on = fleet.store.getSnapshot().settings.haptics;
});
const stopTextZoom = keepTextZoom({
  subscribe: fleet.store.subscribe,
  snapshot: () => {
    const s = fleet.store.getSnapshot();
    return { ready: s.ready, textZoom: s.settings.textZoom };
  },
  save: (textZoom) => void fleet.updateSettings({ textZoom }),
  setKept: setKeptZoom,
  onKept: onKeptZoom,
  setTimer: (fn, ms) => setTimeout(fn, ms),
  clearTimer: (t) => clearTimeout(t as ReturnType<typeof setTimeout>),
});
// paneView.ts outlives an edit of this file: its zoom listener goes with this fleet
(module as { hot?: { dispose(f: () => void): void } }).hot?.dispose(stopTextZoom);

/** The app state, re-rendering at most once per publish interval. */
export function useApp(): AppState {
  return useSyncExternalStore(fleet.store.subscribe, fleet.store.getSnapshot, fleet.store.getSnapshot);
}

// --- network and app state -----------------------------------------------------------------

export const connectivity = new Connectivity({
  suspend: (status) => fleet.suspendConnections(status),
  resume: (opts) => fleet.resumeConnections(opts),
  hasPendingNotify: () => fleet.hasPendingNotify,
});
fleet.onPendingNotifyChange(() => connectivity.notifyPendingChanged());

/** A network's identity: its type and, on a device, its address (Wi-Fi A → Wi-Fi B changes it). */
async function snapshotOf(state: Network.NetworkState): Promise<NetworkSnapshot> {
  const connected = state.isConnected !== false && state.type !== Network.NetworkStateType.NONE;
  let ip = "";
  // On the web expo-network asks a public service for the address: never call it there.
  if (connected && Platform.OS !== "web") {
    try {
      ip = await Network.getIpAddressAsync();
    } catch {
      // The type alone still tells cellular from Wi-Fi.
    }
  }
  return { connected, id: `${state.type ?? "?"}|${ip}` };
}

export const appLock = new AppLock();

/** Over-the-air update checks (ota.ts); development builds load from Metro instead. */
export const updateChecks = new OtaChecks(Updates.isEnabled && !__DEV__ ? otaChecker(Updates) : null);

export function useUpdateChecks(): OtaStatus {
  return useSyncExternalStore(updateChecks.subscribe, updateChecks.getSnapshot, updateChecks.getSnapshot);
}

let watching = false;

/** Starts the network, app-state and lock watchers (once, from the root layout). */
export function startPlatformWatchers(): () => void {
  if (watching) return () => undefined;
  watching = true;
  // Events are applied in arrival order even though each one awaits its address.
  let chain: Promise<void> = Promise.resolve();
  const feed = (state: Network.NetworkState) => {
    chain = chain.then(async () => connectivity.network(await snapshotOf(state))).catch(() => undefined);
  };
  void Network.getNetworkStateAsync().then(feed, () => undefined);
  const netSub = Network.addNetworkStateListener(feed);

  const onAppState = (s: string) => {
    fleet.setAppActive(s === "active");
    // `inactive` (Face ID prompt, Control Center, the first step to the background on iOS) is
    // still on screen; only `background` tells the computers to post about the followed pane.
    if (s === "active" || s === "background") fleet.setVisible(s === "active");
    if (s === "active") {
      appLock.enter();
      connectivity.appState("active");
    } else if (s === "background" || s === "inactive") {
      appLock.leave(s);
      connectivity.appState(s);
    }
  };
  // Automatic update checks (Settings › About › Check for updates automatically): at launch once
  // the settings are read, then every 15 minutes and on each return to the foreground.
  const autoCheck = () => {
    const s = fleet.store.getSnapshot();
    if (s.ready && s.settings.autoUpdate) void updateChecks.run();
  };
  const otaTimer = updateChecks.enabled ? setInterval(autoCheck, OTA_CHECK_INTERVAL_MS) : null;
  // a computer back while the app stays open: nothing else would notice (paused in the background)
  const probeTimer = setInterval(() => fleet.probeStopped(), STOPPED_PROBE_MS);
  const appSub = RNAppState.addEventListener("change", (s) => {
    onAppState(s);
    // Notifications may have been allowed or blocked in the system settings meanwhile.
    if (s === "active") void refreshPushToken();
    if (s === "active") autoCheck();
  });
  let launchChecked = false;
  const launchCheck = () => {
    if (launchChecked || !fleet.store.getSnapshot().ready) return;
    launchChecked = true;
    autoCheck();
  };
  const unsubLaunch = fleet.store.subscribe(launchCheck);
  launchCheck();
  void refreshPushToken();
  // Only a new device token: the system tells the listener at every registration, the one
  // getExpoPushTokenAsync makes too, so refreshing on each would ask again for ever (a request
  // storm to Expo on iOS).
  let deviceToken: unknown = null;
  const tokenSub = notificationsSupported
    ? Notifications.addPushTokenListener((t) => {
        if (JSON.stringify(t.data) === JSON.stringify(deviceToken)) return;
        deviceToken = t.data;
        void refreshPushToken();
      })
    : null;
  // Android keeps the JavaScript running after Back closes the activity; when it is opened again
  // the root mounts after `active` was already sent, so start from the state it is in now (a
  // no-op on a first launch, which starts in the foreground).
  if (RNAppState.currentState === "active") onAppState("active");

  // The lock follows the setting once the settings are loaded (the first time locks at launch).
  let lockSetting: boolean | null = null;
  const syncLock = () => {
    const s = fleet.store.getSnapshot();
    if (!s.ready || s.settings.biometricLock === lockSetting) return;
    lockSetting = s.settings.biometricLock;
    appLock.setEnabled(lockSetting);
    // Android takes the Recents thumbnail at onPause, before the JS cover can render: with the
    // lock on, FLAG_SECURE blanks it (and blocks screenshots). iOS snapshots after `inactive`,
    // where the cover is already up, so screenshots stay allowed there.
    if (Platform.OS === "android") {
      void (
        lockSetting
          ? ScreenCapture.preventScreenCaptureAsync("app-lock")
          : ScreenCapture.allowScreenCaptureAsync("app-lock")
      ).catch(() => undefined);
    }
  };
  const unsubStore = fleet.store.subscribe(syncLock);
  syncLock();
  endLeftoverLive();
  const unsubLive = fleet.store.subscribe(syncLive);
  syncLive();
  // an activity goes stale an hour after its last update (RiftLiveModule `staleDate`): while
  // this app runs it keeps them current, so stale means it no longer can (closed or suspended)
  const liveTimer = setInterval(() => {
    if (live?.id) void liveActivities.update(live.id, live.state);
  }, LIVE_REFRESH_MS);

  return () => {
    netSub.remove();
    appSub.remove();
    tokenSub?.remove();
    if (otaTimer) clearInterval(otaTimer);
    clearInterval(probeTimer);
    unsubLaunch();
    unsubStore();
    unsubLive();
    clearInterval(liveTimer);
    watching = false;
  };
}

/** How often the shown Live Activity is refreshed while the app runs (well within its stale hour). */
const LIVE_REFRESH_MS = 20 * 60_000;

/** The one Live Activity shown: its id (null while its start is in flight) and what it shows. */
let live: { id: string | null; state: LiveState } | null = null;

/**
 * Starts, updates and ends the lock screen's one Live Activity as what waits changes (live.ts):
 * the questions that need you and the "Notify me" waits still working.
 */
function syncLive(): void {
  if (Platform.OS !== "ios" || !liveActivities.supported() || !liveListed) return;
  const s = fleet.store.getSnapshot();
  const next = liveState(s.asked, s.hosts, (host, pane, w) => fleet.waitingSince(host, pane, w), s.settings.showCommandInNotification);
  const step = livePlan(live?.state ?? null, next);
  if (step === "start" && next) {
    const cur: { id: string | null; state: LiveState } = { id: null, state: next };
    live = cur;
    void liveActivities.start(next).then((id) => {
      cur.id = id;
      // it could not start: the next change tries again
      if (!id) {
        if (live === cur) live = null;
        return;
      }
      // it went while it started: end it; it changed meanwhile: show what it is now
      if (live !== cur) void liveActivities.end(id);
      else if (cur.state !== next) void liveActivities.update(id, cur.state);
    });
  } else if (step === "update" && live && next) {
    live.state = next;
    // one still starting shows it once started
    if (live.id) void liveActivities.update(live.id, next);
  } else if (step === "end" && live) {
    const id = live.id;
    live = null;
    if (id) void liveActivities.end(id);
  }
}

/**
 * Ends the activities a previous run of the app left on the lock screen (it was closed or
 * killed while something waited): nothing would ever update or end them.
 */
function endLeftoverLive(): void {
  // once per run of the JavaScript (the watchers restart with a remounted root)
  if (liveListing || Platform.OS !== "ios" || !liveActivities.supported()) return;
  liveListing = true;
  // this run starts none until they are listed, so every one listed is left over
  void liveActivities.ids().then((ids) => {
    for (const id of ids) void liveActivities.end(id);
    liveListed = true;
    syncLive();
  });
}

/** The leftover activities were ended (`endLeftoverLive`): this run's may start. */
let liveListed = false;
let liveListing = false;

export function useLock(): LockSnapshot {
  return useSyncExternalStore(appLock.subscribe, appLock.getSnapshot, appLock.getSnapshot);
}

// --- app lock ----------------------------------------------------------------------------------

export interface BiometricSupport {
  /** The switch label ("Require Face ID"); null when the lock is not available. */
  label: string | null;
  /** Why the lock is not available; null when it is. */
  reason: string | null;
}

const KIND: Record<number, BiometricKind> = {
  [LocalAuthentication.AuthenticationType.FINGERPRINT]: "fingerprint",
  [LocalAuthentication.AuthenticationType.FACIAL_RECOGNITION]: "face",
  [LocalAuthentication.AuthenticationType.IRIS]: "iris",
};

export async function biometricSupport(): Promise<BiometricSupport> {
  if (Platform.OS === "web") {
    return {
      label: null,
      reason: "The app lock needs Face ID or a fingerprint, which the web version cannot use.",
    };
  }
  // each platform's own names, as biometricLabel uses
  const ios = Platform.OS === "ios";
  try {
    if (!(await LocalAuthentication.hasHardwareAsync())) {
      return {
        label: null,
        reason: `This device has no ${ios ? "Face ID or Touch ID" : "face unlock or fingerprint sensor"}, so the app lock is not available.`,
      };
    }
    if (!(await LocalAuthentication.isEnrolledAsync())) {
      return {
        label: null,
        // the SettingsNoBiometrics board's words on iOS
        reason: ios
          ? "Set up Face ID or a passcode in the phone’s Settings first."
          : "Set up face unlock or a fingerprint in the device's settings to use the app lock.",
      };
    }
    const kinds = (await LocalAuthentication.supportedAuthenticationTypesAsync())
      .map((t) => KIND[t])
      .filter((k) => k !== undefined);
    const label = biometricLabel(kinds, Platform.OS) ?? "Require biometrics";
    return { label, reason: null };
  } catch {
    return {
      label: null,
      reason: "The app lock is not available on this device.",
    };
  }
}

export type { AuthResult };

/** Face ID / fingerprint, falling back to the device passcode. Outcomes: `authOutcome` (lock.ts). */
export async function authenticate(promptMessage: string): Promise<AuthResult> {
  if (Platform.OS === "web") return { ok: false, message: "Not available on the web." };
  try {
    const r = await LocalAuthentication.authenticateAsync({
      promptMessage,
      cancelLabel: "Cancel",
      disableDeviceFallback: false,
    });
    return r.success ? { ok: true } : authOutcome(r.error);
  } catch (e) {
    return { ok: false, message: e instanceof Error ? e.message : String(e) };
  }
}
