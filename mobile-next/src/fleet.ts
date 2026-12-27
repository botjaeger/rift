// Every paired desktop and its live connection: the protocol clients feed one app state, which
// the batched store publishes to React at most once per 100 ms. Free of React Native imports;
// the platform pieces (storage, randomness, notifications) come in as dependencies
// (src/runtime.ts in the app, fakes in the tests).

import {
  answerView,
  askView,
  endsPane,
  endView,
  inputPane,
  leaveView,
  messageWay,
  nothingTyped,
  ownsScreen,
  silentView,
  startView,
  VIEW_AGAIN_MS,
  VIEW_ANSWER_MS,
  VIEW_ENDS_MS,
  wantsView,
  type AgentView,
  type MessageWay,
} from "./agentView";
import { answerPlan, questionKey, sameQuestion, type Pick as AnswerPick } from "./answer";
import { askText, doneText, limitText } from "./notifyText";
import { UNDO_MS, withoutHeld, type HeldClose } from "./closing";
import { lastTabsOf, rememberedWindows } from "./lastTabs";
import { programName } from "./now";
import { folderName } from "./launch";
import { fromBase64Url, toBase64Url } from "./noise/bytes";
import type { KeyPair, RandomBytes } from "./noise/noise";
import {
  ASK_QUIET_MS,
  askCategory,
  newNtfyTopic,
  normalizeNtfyServer,
  ntfyUrl,
  pushCovers,
  pushRegistration,
  shouldNotify,
  type AskCategory,
  type PushRegistration,
} from "./notify";
import { hasMove, withMoves, type Move } from "./moves";
import { MAX_HOST_NAME, type PairLink } from "./pairing";
import { BatchedStore, FRAME_MS } from "./protocol/batch";
import { MAX_TEXT_BYTES, MAX_UPLOAD_BYTES, textProblem } from "./protocol/types";
import { UPLOAD_GAP_MS, UPLOAD_TIMEOUT_MS, uploadChunks, uploadRefusal } from "./upload";
import { IDLE_TIMEOUT_MS, RiftClient, type ConnState, type CoreFactory, type Failure, type SocketFactory, type TunnelTarget } from "./protocol/client";
import type { SpeedSnapshot } from "./protocol/speed";
import { reducePane, type PaneState } from "./protocol/store";
import { runsAgent } from "./paneView";
import { settleWait, withText, type Wait } from "./shellStart";
import { alertTabTitle, findPane, tabTitle } from "./topology";
import {
  isPushToken,
  type AckMsg,
  type AiAccount,
  type AiLimitAlertMsg,
  type ChipAnswerMsg,
  type ChipDetailKind,
  type ChipMsg,
  type CompleteMsg,
  type DiffMsg,
  type DoneMsg,
  type Feature,
  type GatewayHello,
  type CloseKind,
  type MoveKind,
  type OpenKind,
  type PaneUsage,
  type Theme,
  type Waiting,
  type WelcomeMsg,
  type PaneFailed,
  type Window,
} from "./protocol/types";
import {
  DEFAULT_SETTINGS,
  HostsStore,
  MAX_DEVICE_NAME,
  cutUnits,
  loadHostTheme,
  loadLastTabs,
  loadLastTheme,
  loadLastView,
  loadOrCreateIdentity,
  loadPaneTitles,
  loadRecentFolders,
  loadSettings,
  loadSpentPairings,
  addRecentFolder,
  saveSpentPairings,
  saveHostTheme,
  saveLastTabs,
  saveLastTheme,
  saveLastView,
  savePaneTitles,
  saveRecentFolders,
  saveSettings,
  replacedPairing,
  type HostRecord,
  type KeyValueStore,
  type LastTabs,
  type LastView,
  type PaneTitles,
  type RecentFolders,
  type Settings,
} from "./stores";

export const MAX_ACTIVITY = 100;

/** Whether two themes are the same (name and every token). */
export function sameTheme(a: Theme, b: Theme): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}
/**
 * An `ack` that has not arrived by then is reported as unanswered. As long as the link's own silence
 * limit: while the connection lives the answer is only late (a busy computer, a weak signal), and a
 * connection that ends says so at once. At 10 s the pane could show the reply over "No answer".
 */
export const ACK_TIMEOUT_MS = IDLE_TIMEOUT_MS;
/**
 * A `stream` refused past the gateway's rate (four a second, `error` `rate`: quick pane switches)
 * is asked again this long after: the second is over by then.
 */
export const STREAM_RETRY_MS = 1_100;
/**
 * A stream that ended `denied` is asked again this long after, for as long as the pane is followed:
 * the computer's window did not answer (it was busy), and it answers again once it is free.
 */
export const DENIED_RETRY_MS = 2_000;
/** "Notify me" requests waiting for their `done`. */
const MAX_ASKED = 50;
/**
 * A "Notify me" whose `done` has not come by then is dropped: `done` is not replayed, so one
 * that finished while this device was disconnected never arrives. 24 h covers long builds.
 */
export const ASKED_TTL_MS = 24 * 60 * 60_000;

/**
 * A question this phone answered that is still asked this long after is a new ask of the same
 * words (an agent asking the same again): it alerts again and its age starts over. The topology
 * (polled every second on the computer) has shown the answer by then; it is sent only when it
 * changes, so an unchanged one is looked at again by a timer.
 */
export const ANSWER_SETTLE_MS = 2_500;

/**
 * A connection that was up and dropped is reconnected in silence for this long (`HostView.quiet`):
 * iOS closes the sockets of an app in the background, so each return to the app starts with a
 * reconnect. Room for an address on this network that does not answer (1.5 s) and then the relay.
 */
export const QUIET_RECONNECT_MS = 5_000;

/**
 * An accepted move that the computer's list does not show is dropped after this time. The list
 * comes before the answer, but a busy window's part of it can be old: the next poll, a second
 * later, has the move.
 */
export const MOVE_SETTLE_MS = 2_500;

/** A pull on the tab list ends at the latest after this time (`refreshTabs`). */
export const REFRESH_TIMEOUT_MS = 5_000;

/** A pull that waits for one computer (`refreshTabs`). */
interface Refresh {
  done: Promise<void>;
  end: () => void;
  /** A dial was seen since the pull: a `closed` after it is the end of that round. */
  dialing: boolean;
}

/** What the user moved on one computer and its list does not show yet (`moveShell`). */
interface Moving {
  /** The computer's last list, without the moves. */
  list: Window[];
  /** Oldest first; the computer carries them out in this order. */
  moves: (Move & { accepted?: ReturnType<typeof setTimeout> })[];
}

interface Asked {
  host: string;
  pane: number;
  command: string;
  /** The process of the pane's window when asked (null: no topology yet). */
  pid: number | null;
  /** Epoch milliseconds. */
  at: number;
  /** The `notify` reached the computer (a push host): it alerts by itself. */
  sent: boolean;
  /** A topology showed the pane running a command since it was asked. */
  seen?: boolean;
}

export interface Notifier {
  /** Asks the OS for permission (once); true when granted. */
  requestPermission(): Promise<boolean>;
  /**
   * `category`: the alert's actions (notify.ts `askCategory`); `data.ask`: the question it is about
   * (answer.ts `questionKey`), `data.limits`: an AI limit, no pane; `urgent`: a blocked agent (Time Sensitive where the build may);
   * `delayMs`: shown this much later, unless `dismissAsk` takes it back first.
   */
  notify(n: {
    title: string;
    subtitle?: string;
    body: string;
    data: { host: string; pane: number; ask?: string } | { host: string; limits: true };
    category?: AskCategory;
    urgent?: boolean;
    delayMs?: number;
  }): Promise<void>;
  /** Removes the "Needs you" alerts about `ask` (its `data.ask`) in `host`'s `pane`, delivered or still delayed: the question went. */
  dismissAsk?(host: string, pane: number, ask: string): Promise<void>;
}

export interface FleetDeps {
  kv: KeyValueStore;
  randomBytes: RandomBytes;
  platform: string;
  /** The system device name, used until the user sets one. */
  systemDeviceName: string;
  notifier: Notifier;
  /** Puts what a program on the computer copied on the phone's clipboard. */
  clipboard?: (text: string) => Promise<unknown>;
  /** The connections to the computers: the Rust core's (runtime.ts), a fake in the tests. */
  core: CoreFactory;
  /** The tunnel's own connections (src/tunnel): its WebSocket (tests inject a fake). */
  socket?: SocketFactory;
  now?: () => number;
}

export interface HostView {
  record: HostRecord;
  conn: ConnState;
  gateway: GatewayHello | null;
  welcome: WelcomeMsg | null;
  windows: Window[];
  /** The tabs it had when the app last ran (names only, stored), until its first topology. */
  remembered?: Window[];
  /** A topology came on this connection: `windows` is the computer's, even when empty (else not yet known). */
  topology: boolean;
  /** The computer's shells that ended before their first prompt (absent: none, or an older computer). */
  failed?: PaneFailed[];
  /** Last gateway error other than auth (busy, no_pane, …). */
  notice: string | null;
  /** When a program on the computer last copied to this phone (`clipboard`). */
  copiedAt?: number;
  /** Epoch milliseconds the connection was last open, this app run (null: not yet). */
  lastSeen: number | null;
  /** It was connected a moment ago and is being reached again (`QUIET_RECONNECT_MS`): the pages keep what they show and do not call it offline yet. */
  quiet?: boolean;
  /** The theme the computer last sent (this run, or stored from an earlier one); absent: none yet. */
  theme?: Theme;
}

/** A "Notify me" waiting for its command (the bell on a running block). */
export interface AskedView {
  host: string;
  pane: number;
  command: string;
  /** Epoch milliseconds it was asked (about when the command started, when run from here). */
  at: number;
}

export interface PaneView {
  host: string;
  paneId: number;
  /** Blocks once the snapshot arrives. */
  state: PaneState | null;
  /**
   * What the pane's terminal shows (its byte stream, feature `stream`), as the terminal view
   * last reported it; null until it has.
   */
  screen: PaneScreen | null;
  /** The pane's byte stream ended (`gone`: the pane closed; `denied`: the computer does not stream). */
  streamEnd: "gone" | "denied" | null;
  /**
   * Who has the pane's full-screen program (feature `owner`): this phone, or the computer or
   * another phone (`theirs`), when it has the size of theirs; `none` without one, null until told.
   */
  owner: "none" | "mine" | "theirs" | null;
  /** The agent view (feature `views`, agentView.ts), and with it the pane id whose bytes are streamed. */
  view: AgentView;
}

/** What the followed pane's terminal shows (the terminal view's `onScreen`). */
export interface PaneScreen {
  /** A full-screen program (vim, less, an agent's TUI), at its own size or held tall. */
  alt: boolean;
  /** One at its own size: drags are its wheel, taps its clicks. */
  wheel: boolean;
  /** The screen's text (not its history): its last rows with text, one a line. */
  text: string;
}

export interface ActivityItem {
  /** Unique within the session. */
  id: string;
  host: string;
  hostName: string;
  pane: number;
  block: number;
  /** The pane's tab title when it finished (null: not in the topology). */
  tab: string | null;
  command: string;
  exit: number | null;
  durationMs: number;
  /** Epoch milliseconds. */
  at: number;
}

export interface AppState {
  ready: boolean;
  /** The device key or the hosts could not be read. */
  loadError: string | null;
  settings: Settings;
  /** settings.deviceName or the system name. */
  deviceName: string;
  hosts: HostView[];
  pane: PaneView | null;
  /** Newest first, at most MAX_ACTIVITY. */
  activity: ActivityItem[];
  /** Unsent command text per `host:pane`. */
  drafts: Record<string, string>;
  /** Commands sent to a shell that starts, per `host:pane`, until the computer says what became of them. */
  waits?: Record<string, Wait>;
  /** Tabs and panes closed here a moment ago: hidden from `windows`, held for Undo, then sent (absent: none). */
  closing?: readonly HeldClose[];
  /** A close that did not happen: its tab is back, and the words say so until they were seen. */
  closeFailed?: string | null;
  /** Alerts while the app is closed (push): on, or why not. */
  push: PushStatus;
  /** "Notify me" requests waiting for their command to finish. */
  asked: readonly AskedView[];
  /** The host (and pane) open when the app last showed one (stored; a cold start reopens it). */
  lastView: LastView | null;
  /** The tab title last seen for each pane (`host:pane`), shown in a pane's header before the topology arrives. */
  paneTitles: PaneTitles;
  /** Per computer, the folders tabs and panes were last started in from the phone (stored; the New sheet's chips). */
  recentFolders: RecentFolders;
  /** The last settings change could not be saved (it was put back); shown in Settings until one saves. */
  settingsError: string | null;
  /** The computer's theme the app last showed (stored): what a computer that sends none keeps. */
  lastTheme: Theme | null;
}

/** Whether the computers must hear of a settings change (what they alert about, and where). */
function pushChanged(a: Settings, b: Settings): boolean {
  return (
    a.notifyPolicy !== b.notifyPolicy ||
    a.notifyAfterMs !== b.notifyAfterMs ||
    a.showCommandInNotification !== b.showCommandInNotification ||
    a.notifyAiLimit !== b.notifyAiLimit ||
    a.ntfyServer !== b.ntfyServer ||
    a.ntfyEnabled !== b.ntfyEnabled ||
    a.ntfyTopic !== b.ntfyTopic
  );
}

/**
 * Push alerts: `on` (a token, sent to every computer), `off` (notifications not allowed, or
 * nothing to alert about), or `unavailable` with the reason (this build has no push set up, or
 * the OS gave no token). Without push, notifications come only while the app runs.
 */
export type PushStatus = { state: "on" } | { state: "off" } | { state: "unavailable"; reason: string };

/**
 * `pane`: the new pane of an `open`. `unanswered`: `busy` because the computer did not answer (an
 * older one never says so); nothing was carried out, and `message` is its sentence. `untyped`: a
 * `say` refused before anything was typed (agentView.ts `nothingTyped`).
 */
export type ActionResult =
  | { ok: true; pane?: number; file?: string }
  | { ok: false; code: string; message: string; unanswered?: true; untyped?: true };

/** `storage`: paired, but this device could not save the host (keychain / keystore refused). */
export type PairFailure = Failure | "invalid" | "storage";

export type PairResult = { ok: true; host: HostRecord } | { ok: false; failure: PairFailure; message: string };

export const draftKey = (host: string, pane: number) => `${host}:${pane}`;

/** One question of one pane (the same wording asked again about other lines is another). */
const askKey = (pane: number, w: Waiting) => `${pane}\n${questionKey(w)}`;

const initialConn: ConnState = {
  status: "idle",
  attempt: 0,
  retryInMs: null,
  error: null,
  failure: null,
  address: null,
  path: null,
  paths: [],
  since: null,
  retryAt: null,
  closing: null,
};

/** Short, human error text for an `ack` or `error` code. */
/** describeCode for a request that fetches something to show: too_large is the answer, not a command. */
function describeShowCode(code: string, hostName: string, fallback: string): string {
  return code === "too_large" ? "Too large to show on the phone." : describeCode(code, hostName, fallback);
}

/** Said after a request that was on its way when the connection dropped or the wait ran out. */
const CHECK_BEFORE_RESENDING = "It may have gone through: check the pane before sending it again.";

export function describeCode(code: string, hostName: string, fallback: string): string {
  switch (code) {
    case "busy":
      // "busy" also carries a refusal with its own reason (a program taking one line at a time, a tap
      // on a capture): only "pane N is running a command", or none, is this sentence
      if (fallback === "" || /^pane \d+ is running/.test(fallback))
        return "This pane is running a command. Commands only run at a prompt; the command line sends text to the program.";
      return `${fallback.replace(/^pane \d+/, "This pane").replace(/ in pane \d+$/, " in this pane").replace(/^./, (c) => c.toUpperCase())}.`;
    case "forbidden":
      // the gateway's words when the desktop turned remote access off (server.rs)
      return fallback === "remote access is off on the desktop"
        ? `Remote access is off on ${hostName}.`
        : "This device may only view this computer.";
    case "rate":
      return "Too many at once. Wait a moment and try again.";
    case "no_pane":
      return "This pane has closed.";
    case "too_large":
      return "The command is too long.";
    case "timeout":
      return `No answer from ${hostName}.`;
    case "disconnected":
      return `Not connected to ${hostName}.`;
    default:
      return fallback || `${hostName} refused it (${code}).`;
  }
}

/**
 * Whether this device may run commands and send keys on `host`: the permission of the current
 * welcome when there is one (a desktop that changes it reconnects with the new one), else the
 * stored record's.
 */
export function canOperate(host: HostView): boolean {
  return (host.welcome?.permission ?? host.record.permission) === "operate";
}

/** Whether the phone offers dragging tabs and panes into another order: it may operate and its Rift serves `move`. */
export function canMove(host: HostView | undefined): boolean {
  return !!host && canOperate(host) && hasFeature(host, "move");
}

/**
 * Whether the phone opens this computer's `localhost` pages through the tunnel: it may operate
 * and its Rift serves `tunnel` (a view-only device's tunnel is refused).
 */
export function canTunnel(host: HostView | undefined): boolean {
  return !!host && canOperate(host) && hasFeature(host, "tunnel");
}

/** Whether the phone offers Close pane / Close tab for this computer: it may operate and its Rift serves `close`. */
export function canClose(host: HostView | undefined): boolean {
  return !!host && canOperate(host) && hasFeature(host, "close");
}

/** Whether the phone offers Restart / Reconnect for an ended pane: it may operate and the computer's Rift serves `restart`. */
export function canRestart(host: HostView | undefined): boolean {
  return !!host && canOperate(host) && hasFeature(host, "restart");
}

/**
 * The paired computers whose last welcome (this app run) lacks `push_ntfy`: their Rift is too old
 * to send ntfy alerts. Computers not reached yet are left out (their version is unknown).
 */
export function ntfyUnsupported(hosts: HostView[]): HostView[] {
  return hosts.filter((h) => h.welcome !== null && !hasFeature(h, "push_ntfy"));
}

/** Whether the gateway's last welcome lists `feature` (an older gateway, or no welcome yet: no). */
export function hasFeature(host: HostView | undefined, feature: Feature): boolean {
  return host?.welcome?.features.includes(feature) ?? false;
}

/** Whether `open` on `host` takes the folder to start in (`open_cwd`); else a cd is typed after it opens. */
export const opensIn = (host: HostView | undefined): boolean => hasFeature(host, "open_cwd");

/** A computer's name as typed on this phone: one line, trimmed, at most MAX_HOST_NAME characters ("" resets it). */
export function hostNameInput(input: string): string {
  // eslint-disable-next-line no-control-regex
  return [...input.replace(/[\u0000-\u001f\u007f]+/g, " ").trim()].slice(0, MAX_HOST_NAME).join("").trim();
}

export function describePairFailure(failure: PairFailure, name: string, viaRelay = false): string {
  switch (failure) {
    case "auth":
      return "This pairing code has expired or was already used. Create a new one on the computer.";
    case "unreachable":
      return viaRelay
        ? `Could not reach ${name} directly or through its relay. Check that remote access is on.`
        : `Could not reach ${name}. Check that this device is on the same network and that remote access is on.`;
    case "key_mismatch":
      return `The computer that answered is not ${name}: its key differs from the pairing code. Nothing was sent.`;
    case "version":
      return `${name} runs a Rift version this app cannot talk to. Update both.`;
    case "gave_up":
      return `Could not reach ${name}.`;
    case "host_quit":
      return `Rift quit on ${name}. Open Rift there and try again.`;
    case "remote_off":
      return `Remote access is off on ${name}. Turn it on in Rift there and try again.`;
    case "invalid":
      return "This is not a Rift pairing link.";
    case "storage":
      return `${name} accepted this device, but it could not be saved here. Unlock the device, create a new pairing code on the computer and try again.`;
  }
}

interface Pending {
  host: string;
  resolve: (r: ActionResult) => void;
  timer: ReturnType<typeof setTimeout>;
  /** A refusal resolves with the gateway's own message (the caller words it by its reason). */
  raw?: boolean;
}

export class Fleet {
  readonly store: BatchedStore<AppState>;
  private readonly deps: FleetDeps;
  private readonly hostsStore: HostsStore;
  private readonly now: () => number;
  private identity: KeyPair | null = null;
  private readonly clients = new Map<string, RiftClient>();
  private readonly pending = new Map<string, Pending>();
  private asked: Asked[] = [];
  /** When each host's last welcome came, until the topology that follows it. */
  private readonly welcomedAt = new Map<string, number>();
  /** The OS's alert permission being asked: every caller meanwhile waits for that one answer. */
  private asking: Promise<boolean> | null = null;
  private appActive = true;
  /** The app is not in the background (`setVisible`); the computers know it (`visible`). */
  private visible = true;
  /** Each quiet host's timer, while the app is on screen. */
  private readonly quietTimers = new Map<string, ReturnType<typeof setTimeout>>();
  /** The computers a pull on the tab list waits for (`refreshTabs`). */
  private readonly refreshes = new Map<string, Refresh>();
  /** The moves each computer has not shown yet: `HostView.windows` has them already. */
  private readonly moving = new Map<string, Moving>();
  /** The size a pane was last asked to take (`sendFit`), until released. */
  private fitted: { host: string; pane: number; size: { cols: number; rows: number } } | null = null;
  private viewing: { host: string; pane: number } | null = null;
  private activityN = 0;
  private initStarted = false;
  /** Connections are held closed: no network (`offline`), or the app is in the background. */
  private paused: "offline" | "closed" | null = null;
  private askedListener: (() => void) | null = null;
  /** Hosts unpaired in this app run (until paired again): a record save in flight must not bring one back. */
  private readonly unpaired = new Set<string>();
  /** This device's Expo push token (null: none). */
  private pushToken: string | null = null;
  /**
   * Hosts that hold this device's push token or ntfy topic, with what they were told to alert about: they alert
   * through push even while the app runs, so for a `done` they cover the app posts no
   * notification of its own (one alert per command).
   */
  private readonly pushHosts = new Map<string, PushRegistration>();
  /** The questions each host's panes asked in its last topology (pane id, then the question), with when each was first seen: new ones alert. */
  private readonly asks = new Map<string, Map<string, number>>();
  /** Hosts told "no token" in this app run (once, in case one still holds a token of an earlier run). */
  private readonly pushCleared = new Set<string>();
  /** The settings write in flight (each waits for the one before it). */
  private settingsWrite: Promise<boolean> = Promise.resolve(true);
  /** The settings as last saved (loaded at launch): what a failed write puts back. */
  private settingsSaved: Settings | null = null;
  /** Which settings change last set each setting (a failed write puts back only its own). */
  private readonly settingsBy = new Map<keyof Settings, number>();
  private settingsChanges = 0;
  /** Newer choices win even while an earlier change waits for the OS permission prompt. */
  private readonly settingsIntents = new Map<keyof Settings, number>();
  private settingsIntent = 0;
  /** Navigation snapshots share keys: keep their saves in arrival order, including removals. */
  private navigationWrite: Promise<void> = Promise.resolve();

  private saveNavigation(save: () => Promise<void>): Promise<void> {
    const writing = this.navigationWrite.then(save);
    this.navigationWrite = writing.catch(() => undefined);
    return writing;
  }

  constructor(deps: FleetDeps) {
    this.deps = deps;
    this.hostsStore = new HostsStore(deps.kv);
    this.now = deps.now ?? Date.now;
    this.store = new BatchedStore<AppState>({
      ready: false,
      loadError: null,
      settings: DEFAULT_SETTINGS,
      deviceName: deps.systemDeviceName,
      hosts: [],
      pane: null,
      activity: [],
      drafts: {},
      push: { state: "off" },
      asked: [],
      lastView: null,
      paneTitles: {},
      recentFolders: {},
      settingsError: null,
      lastTheme: null,
    });
  }

  /** Loads identity, settings and hosts, then connects every host. Runs once. */
  async init(): Promise<void> {
    if (this.initStarted) return;
    this.initStarted = true;
    try {
      const settings = await loadSettings(this.deps.kv);
      this.settingsSaved = settings;
      this.identity = await loadOrCreateIdentity(this.deps.kv, this.deps.randomBytes);
      const records = await this.hostsStore.load();
      const lastView = await loadLastView(this.deps.kv);
      const paneTitles = await loadPaneTitles(this.deps.kv);
      const recentFolders = await loadRecentFolders(this.deps.kv);
      this.lastTabs = await loadLastTabs(this.deps.kv);
      const lastTheme = await loadLastTheme(this.deps.kv);
      // the set holds them oldest first (the order a pairing adds them in)
      for (const s of (await loadSpentPairings(this.deps.kv)).reverse()) this.spentSecrets.add(s);
      const themes = new Map<string, Theme>();
      for (const r of records) {
        const t = await loadHostTheme(this.deps.kv, r.key);
        if (t) themes.set(r.key, t);
      }
      this.store.update((s) => ({
        ...s,
        lastView,
        paneTitles,
        recentFolders,
        lastTheme,
        settings,
        deviceName: settings.deviceName ?? this.deps.systemDeviceName,
        hosts: records.map((record) => ({
          record,
          conn: initialConn,
          gateway: null,
          welcome: null,
          windows: [],
          topology: false,
          notice: null,
          lastSeen: null,
          ...(this.lastTabs[record.key] ? { remembered: rememberedWindows(this.lastTabs[record.key]!) } : {}),
          ...(themes.has(record.key) ? { theme: themes.get(record.key)! } : {}),
        })),
      }));
      // an old pairing of a computer paired again waits for the user (replacedPairing)
      for (const r of records) if (!replacedPairing(r, records)) this.connect(r);
      this.store.update((s) => ({ ...s, ready: true }));
      // a computer paired before the app asked: its "Needs you" alerts are on
      if (records.some((r) => r.notifications !== false)) this.askAlertPermission();
    } catch (e) {
      this.store.update((s) => ({
        ...s,
        ready: true,
        loadError: e instanceof Error ? e.message : String(e),
      }));
    }
    this.store.flush();
  }

  /** Loads again after a `loadError` (the keychain was locked, say). */
  retryInit(): Promise<void> {
    if (!this.store.peek().loadError) return Promise.resolve();
    this.initStarted = false;
    this.store.update((s) => ({ ...s, ready: false, loadError: null }));
    return this.init();
  }

  get state(): AppState {
    return this.store.peek();
  }

  host(key: string): HostView | undefined {
    return this.store.peek().hosts.find((h) => h.record.key === key);
  }

  // --- connections -----------------------------------------------------------------------------

  private hello = () => ({
    name: this.store.peek().deviceName,
    platform: this.deps.platform,
  });

  private connect(record: HostRecord): void {
    const gatewayKey = fromBase64Url(record.key);
    if (!this.identity || gatewayKey?.length !== 32) return;
    this.clients.get(record.key)?.close();
    this.clients.delete(record.key);
    const key = record.key;
    // the name the computer is told is fixed for the connection: a new one connects anew
    const helloName = this.store.peek().deviceName;
    let client: RiftClient;
    let streamRetry: ReturnType<typeof setTimeout> | null = null;
    const askStreamAgain = (ms: number) => {
      streamRetry ??= setTimeout(() => {
        streamRetry = null;
        if (this.clients.get(key) === client && client.isOpen) this.restream(key);
      }, ms);
    };
    try {
      client = new RiftClient({
      addresses: record.addresses,
      relay: record.relay ?? null,
      preferRelay: record.via === "relay",
      identity: this.identity,
      gatewayKey,
      hello: this.hello,
      core: this.deps.core,
      randomBytes: this.deps.randomBytes,
      socket: this.deps.socket,
      events: {
        onState: (conn) => {
          const was = this.host(key)?.conn.status;
          this.patchHost(key, conn.status === "open" || was === "open" ? { conn, lastSeen: this.now() } : { conn });
          this.followQuiet(key, conn, was === "open");
          if (was === "open" && conn.status !== "open") void this.saveSeen(key);
          this.followRefresh(key, conn);
          if (conn.status !== "open") this.failPending(key, "disconnected");
          if (conn.status !== "open") this.failHeld(key);
          // a round that ended without a welcome (the relay may still have reached it)
          const ended = conn.status === "closed" || conn.status === "failed";
          if (ended && client.answeredByKey && this.clients.get(key) === client) void this.markReplaced(key, client.answeredByKey);
          // the device was renamed while this connection was open: the next one says the new name
          else if (conn.status === "closed" && conn.retryInMs !== null && this.clients.get(key) === client && helloName !== this.store.peek().deviceName)
            this.reconnectRenamed(key);
        },
        onGatewayHello: (gateway) => this.patchHost(key, { gateway }),
        onWelcome: (welcome) => {
          // a new connection: its topology is still to come
          this.patchHost(key, { welcome, notice: null, topology: false });
          this.welcomedAt.set(key, this.now());
          this.sendVisible(key, client, true);
          this.sendPush(key, client);
          void this.refreshRecord(key, welcome, client);
          // a computer without a theme keeps the one it last sent (none: the app's last)
          if (welcome.theme) this.setHostTheme(key, welcome.theme);
          // the core resumes the stream it follows; one that ended (gone, denied) it dropped
          if (client.streamedPane === null) this.restream(key);
          // the agent view is asked for on each connection, once its tabs are in
          if (this.store.peek().pane?.host === key) this.viewSent = null;
          this.syncView(key);
        },
        onTheme: (theme) => this.setHostTheme(key, theme),
        // alive: its list is the present one, unless this connection has had none yet
        onPong: () => {
          if (this.host(key)?.topology) this.refreshes.get(key)?.end();
        },
        onTopology: (msg) => {
          const shown = this.store.peek().pane;
          const wasEnded = shown?.host === key && !!findPane(this.host(key)?.windows ?? [], shown.paneId)?.pane.ended;
          this.dropGone(key, msg.windows);
          this.showWindows(key, this.withMoving(key, msg.windows), { topology: true, failed: msg.failed, remembered: undefined });
          this.settleWaits(key, msg.windows);
          this.refreshes.get(key)?.end();
          this.rememberTitles(key, msg.windows);
          this.rememberTabs(key, msg.windows);
          this.syncView(key);
          // restarted or reconnected, here or on the computer: another shell's blocks and bytes
          if (wasEnded) {
            const now = findPane(msg.windows, shown.paneId)?.pane;
            if (now && !now.ended) this.refreshPane(key, shown.paneId);
          }
          const since = this.welcomedAt.get(key);
          // the questions already waiting when it connected are on Now, not news
          this.alertAsks(key, msg.windows, since !== undefined);
          this.markSeenAsks(key, msg.windows);
          if (since === undefined) return;
          this.welcomedAt.delete(key);
          this.dropUnreachableAsks(key, msg.windows, since);
          this.finishMissedAsks(key, msg.windows, since);
        },
        // within a frame while the program answers this device's typing or scrolling (the
        // gateway then reads the pane every 16 ms); else at the store's pace
        onPane: (msg) =>
          this.store.update(
            (s) => {
              if (s.pane?.host !== key || s.pane.paneId !== msg.pane) return s;
              const state = reducePane(s.pane.state, msg);
              return {
                ...s,
                pane: {
                  ...s.pane,
                  state,
                },
              };
            },
            client.meter.answering(Date.now()) ? FRAME_MS : undefined,
          ),
        // the pane closed, or the computer does not stream: the page says so
        onStreamEnd: (msg) => {
          if (msg.reason === "stopped") return;
          const reason = msg.reason;
          const p = this.store.peek().pane;
          if (p?.host !== key) return;
          const left = endView(p.view, msg.pane);
          if (left !== p.view) return this.viewEnded(left);
          if (!endsPane(p.view, p.paneId, msg.pane)) return;
          this.store.update((s) =>
            s.pane?.host === key && s.pane.paneId === msg.pane ? { ...s, pane: { ...s.pane, streamEnd: reason } } : s,
          );
          if (reason === "denied") askStreamAgain(DENIED_RETRY_MS);
        },
        onView: (msg) => {
          const p = this.store.peek().pane;
          if (p?.host !== key || p.paneId !== msg.pane) return;
          this.stopViewTimers();
          this.setView(answerView(p.view, msg, p.paneId));
        },
        onOwner: (msg) => {
          const owner = msg.none ? "none" : msg.yours ? "mine" : "theirs";
          this.store.update((s) =>
            s.pane?.host === key && s.pane.paneId === msg.pane ? { ...s, pane: { ...s.pane, owner } } : s,
          );
        },
        onAck: (msg) => this.onAck(key, msg),
        onDone: (msg) => this.onDone(key, msg),
        onAiLimitAlert: (msg) => this.onAiLimitAlert(key, msg),
        onClipboard: (text) => {
          // only what reached the clipboard is said to have
          void Promise.resolve(this.deps.clipboard?.(text)).then(
            () => this.patchHost(key, { copiedAt: this.now() }),
            () => undefined,
          );
        },
        onError: (msg) => {
          if (msg.code === "auth" || msg.code === "version") return;
          // Only a `stream` (quick pane switches) and a `view` are refused with a top-level `rate`: the
          // screen would stay empty, so what waits is asked again once the second is over, unannounced.
          if (msg.code === "rate") {
            if (this.viewSilent && this.store.peek().pane?.host === key) this.askViewIn(STREAM_RETRY_MS);
            askStreamAgain(STREAM_RETRY_MS);
            return;
          }
          // An older gateway refuses a view device's run/keys with a top-level error instead of
          // an ack: fail what waits rather than letting it time out.
          if (msg.code === "forbidden") this.failPending(key, "forbidden");
          // a pane that closed: its page says so in words ("This pane has closed.")
          if (msg.code !== "no_pane") this.patchHost(key, { notice: msg.message });
        },
      },
      });
    } catch (e) {
      // the core refused the record (a key it cannot read): the host shows why
      this.patchHost(key, { notice: e instanceof Error ? e.message : String(e) });
      return;
    }
    this.clients.set(key, client);
    // the followed pane's bytes, on this host
    const p = this.store.peek().pane;
    if (p?.host === key && p.view.stream !== null) client.stream(p.view.stream);
    if (this.paused) client.suspend(this.paused);
    else client.start();
  }

  /**
   * Keeps the tab title of every pane of `host` (replacing that host's earlier ones), so a pane
   * opened before the topology arrives (a cold start, a reconnect) still has its name. Saved
   * only when something changed.
   */
  private rememberTitles(host: string, windows: Window[]): void {
    const prefix = `${host}:`;
    const mine: PaneTitles = {};
    for (const w of windows) for (const t of w.tabs) for (const p of t.panes) mine[draftKey(host, p.id)] = tabTitle(t);
    const cur = this.store.peek().paneTitles;
    const old = Object.keys(cur).filter((k) => k.startsWith(prefix));
    if (old.length === Object.keys(mine).length && old.every((k) => cur[k] === mine[k])) return;
    const next: PaneTitles = { ...Object.fromEntries(Object.entries(cur).filter(([k]) => !k.startsWith(prefix))), ...mine };
    this.store.update((s) => ({ ...s, paneTitles: next }));
    void this.saveNavigation(() => savePaneTitles(this.deps.kv, next)).catch(() => undefined);
  }

  /** The tabs of each computer, as stored. */
  private lastTabs: LastTabs = {};

  /** Keeps `host`'s tabs for the next cold start: their names and panes, no command and no output. Saved only when they changed. */
  private rememberTabs(host: string, windows: Window[]): void {
    const tabs = lastTabsOf(windows);
    if (JSON.stringify(this.lastTabs[host] ?? []) === JSON.stringify(tabs)) return;
    this.lastTabs = { ...this.lastTabs, [host]: tabs };
    const all = this.lastTabs;
    void this.saveNavigation(() => saveLastTabs(this.deps.kv, all)).catch(() => undefined);
  }

  /**
   * Another paired computer answered in this one's place, proving it holds its key (`answeredBy`):
   * this is an old pairing of a computer paired again. It stops trying at once (each try is a
   * failed handshake that computer counts against this phone's address, which it then refuses
   * for a minute, the new pairing too) and is remembered, so the next launch does not try it.
   */
  private async markReplaced(key: string, answeredBy: Uint8Array | null): Promise<void> {
    const view = this.host(key);
    if (!view || !answeredBy) return;
    const by = toBase64Url(answeredBy);
    // only another paired computer's key: an unknown one may be anything on this network
    const records = this.store.peek().hosts.map((h) => h.record);
    const record: HostRecord = { ...view.record, replacedBy: by };
    if (!replacedPairing(record, records)) return;
    const client = this.clients.get(key);
    this.clients.delete(key);
    client?.close();
    if (view.record.replacedBy === by) return;
    this.patchHost(key, { record });
    try {
      await this.hostsStore.refresh(record);
      if (this.unpaired.has(key)) await this.hostsStore.remove(key);
    } catch {
      // kept for this run; the next launch learns it again on its first try
    }
  }

  /**
   * Keeps the stored record in step with what the gateway says: name, permission (a desktop
   * that changes it closes the connection, and the next welcome carries the new one), and the
   * path that worked (address order, LAN or relay).
   */
  private async refreshRecord(key: string, welcome: WelcomeMsg, client: RiftClient): Promise<void> {
    const view = this.host(key);
    if (!view) return;
    // it answered as itself: not an old pairing after all
    const { replacedBy, ...r } = view.record;
    const address = client.preferredAddress;
    // what the client tries now: the pairing link's and the addresses a welcome named since
    const lan = client.lanAddresses;
    const addresses = address ? [address, ...lan.filter((a) => a !== address)] : lan;
    const via = client.preferredPath.kind;
    const os = cutUnits(welcome.os, 64);
    const version = cutUnits(welcome.version, 64);
    // "last seen" while offline: saved at most once an hour here, not on every reconnect (`saveSeen` at its end)
    const seenAt = this.now();
    const seenStale = r.seenAt === undefined || seenAt - r.seenAt >= 60 * 60_000;
    // a name set on this phone stays; otherwise the computer's own
    const name = r.renamed ? r.name : welcome.host || r.name;
    if (
      r.name === name &&
      r.permission === welcome.permission &&
      addresses.join(",") === r.addresses.join(",") &&
      (r.via ?? "lan") === via &&
      r.os === os &&
      r.version === version &&
      !seenStale &&
      replacedBy === undefined
    ) {
      return;
    }
    const record: HostRecord = {
      ...r,
      name,
      permission: welcome.permission,
      addresses,
      via,
      os,
      version,
      seenAt: seenStale ? seenAt : r.seenAt!,
    };
    this.patchHost(key, { record });
    try {
      await this.hostsStore.refresh(record);
      // Finish an unpair that started while the metadata refresh was in flight.
      if (this.unpaired.has(key)) await this.hostsStore.remove(key);
    } catch {
      // Kept in memory; the next welcome tries again.
    }
  }

  /** Stores that `key` was connected until now: a start while it is away says "Last seen …" from it. */
  private async saveSeen(key: string): Promise<void> {
    const view = this.host(key);
    if (!view) return;
    const record = { ...view.record, seenAt: this.now() };
    this.patchHost(key, { record });
    try {
      await this.hostsStore.refresh(record);
      if (this.unpaired.has(key)) await this.hostsStore.remove(key);
    } catch {
      // kept in memory: the next drop or welcome stores it
    }
  }

  private patchHost(key: string, patch: Partial<HostView>): void {
    this.store.update((s) => {
      const i = s.hosts.findIndex((h) => h.record.key === key);
      if (i === -1) return s;
      const hosts = [...s.hosts];
      hosts[i] = { ...hosts[i]!, ...patch };
      return { ...s, hosts };
    });
  }

  /** `conn` is `host`'s new state: a dropped connection starts its quiet reconnect; an open one, or one with something to say, ends it. */
  private followQuiet(host: string, conn: ConnState, wasOpen: boolean): void {
    const trying = (conn.status === "connecting" || conn.status === "closed" || conn.status === "idle") && !conn.closing;
    if (trying && wasOpen) {
      this.patchHost(host, { quiet: true });
      this.armQuiet(host);
    } else if (!trying && this.host(host)?.quiet) this.endQuiet(host);
  }

  /** The quiet time counts only while the app is on screen: it starts when the user is back. */
  private armQuiet(host: string): void {
    clearTimeout(this.quietTimers.get(host));
    if (this.visible) this.quietTimers.set(host, setTimeout(() => this.endQuiet(host), QUIET_RECONNECT_MS));
  }

  private endQuiet(host: string): void {
    clearTimeout(this.quietTimers.get(host));
    this.quietTimers.delete(host);
    this.patchHost(host, { quiet: false });
  }

  /** The app came to the foreground (true) or left it (false); notifications depend on it. */
  setAppActive(active: boolean): void {
    this.appActive = active;
  }

  /**
   * The app went to the background (false) or came back (true). Only `background` counts: an
   * `inactive` app (Face ID prompt, Control Center) is still on screen. A backgrounded app keeps
   * its sockets for a while but cannot notify (iOS suspends it): the computers then post ntfy
   * alerts about the pane it follows again (`visible`). In the background no program keeps this
   * phone's size: the fit held is released, and asked again on the return.
   */
  setVisible(visible: boolean): void {
    if (this.visible === visible) return;
    this.visible = visible;
    // a held close goes out now: iOS stops the timer with the app
    if (!visible) this.sendHeld();
    // iOS can end a suspended app without a word
    if (!visible) for (const h of this.store.peek().hosts) if (h.conn.status === "open") void this.saveSeen(h.record.key);
    for (const h of this.store.peek().hosts) if (h.quiet) this.armQuiet(h.record.key);
    for (const [key, c] of this.clients) this.sendVisible(key, c, false);
    const f = this.fitted;
    if (f) void this.request(f.host, (c) => c.fit(f.pane, visible ? f.size : null));
  }

  /**
   * Tells `host` whether the app is on screen, when it understands it (`push_ntfy`). `onWelcome`:
   * a new connection starts visible, so only "not on screen" needs saying then.
   */
  private sendVisible(host: string, client: RiftClient, onWelcome: boolean): void {
    if (!hasFeature(this.host(host), "push_ntfy") || (onWelcome && this.visible)) return;
    client.setVisible(this.visible);
  }

  /**
   * Closes every connection and holds them closed: `offline` (no network; hosts show Offline)
   * or `closed` (the app is in the background). Hosts that failed keep their failure.
   */
  suspendConnections(status: "offline" | "closed"): void {
    this.paused = status;
    for (const c of this.clients.values()) c.suspend(status);
    this.endRefreshes();
  }

  /**
   * Connects again at once with the backoff reset; connections that are open are asked whether
   * they still are. `force` drops those too (the network changed under them); `lanFirst` tries
   * the LAN addresses before the last path that worked. Hosts that failed wait for the user, except
   * a key mismatch on a network change: on the new network the addresses may reach the right computer.
   */
  resumeConnections(opts: { lanFirst: boolean; force: boolean }): void {
    this.paused = null;
    for (const c of this.clients.values()) {
      const st = c.connState.status;
      // a host that gave up, where Rift quit or remote access was turned off, tries again whenever the phone is back online or the app opens
      const f = c.connState.failure;
      const again = f === "gave_up" || f === "host_quit" || f === "remote_off" || (opts.force && f === "key_mismatch");
      if (st === "failed" && !again) continue;
      if (!opts.force && st === "connecting") continue;
      // an open one may have died while the app was away, with no word from its socket
      if (!opts.force && st === "open") c.check();
      else if (!opts.force && st === "closed" && c.connState.retryInMs !== null) c.reconnectNow();
      else c.restart({ lanFirst: opts.lanFirst });
    }
  }

  /**
   * A pull on the tab list: asks each computer in `keys` now. Resolves when each one answered or
   * failed, after `REFRESH_TIMEOUT_MS` at the latest, and at once while connections are held closed
   * (no network, background). It never rejects. A second pull joins the one that waits.
   */
  async refreshTabs(keys: readonly string[]): Promise<void> {
    await Promise.all(keys.map((key) => this.refreshHost(key)));
    // the new list shows before the control ends
    this.store.flush();
  }

  private refreshHost(key: string): Promise<void> {
    const waiting = this.refreshes.get(key);
    if (waiting) return waiting.done;
    const client = this.clients.get(key);
    if (!client || this.paused) return Promise.resolve();
    const { status, failure, retryInMs } = client.connState;
    // The gateway sends each change of the tabs to an open connection (it looks each second). Only a
    // dead connection can have an old list. The core replaces it, and the new one starts with a list.
    const ask =
      status === "open"
        ? () => client.check()
        : status === "closed" && retryInMs !== null
          ? () => client.reconnectNow()
          : // one quiet round: "Rift quit" stays said unless the computer answers
            failure === "gave_up" || failure === "host_quit" || failure === "remote_off"
            ? () => client.probe()
            : null;
    const dialing = status === "connecting" || status === "idle";
    // stopped, or a failure that needs the user
    if (!ask && !dialing) return Promise.resolve();
    let resolve!: () => void;
    const done = new Promise<void>((r) => (resolve = r));
    const end = () => {
      clearTimeout(timer);
      this.refreshes.delete(key);
      resolve();
    };
    const timer = setTimeout(end, REFRESH_TIMEOUT_MS);
    this.refreshes.set(key, { done, end, dialing });
    ask?.();
    return done;
  }

  /** `conn` is `host`'s new state: a pull that waits for it ends when the round found no answer. */
  private followRefresh(host: string, conn: ConnState): void {
    const r = this.refreshes.get(host);
    if (!r) return;
    if (conn.status === "connecting") r.dialing = true;
    // the core tells `closed` before it dials: that one is not the end
    const closed = conn.status === "closed" && (r.dialing || conn.retryInMs === null);
    if (closed || conn.status === "offline" || (conn.status === "failed" && conn.failure !== null)) r.end();
  }

  private endRefreshes(): void {
    for (const r of [...this.refreshes.values()]) r.end();
  }

  /** One quiet round for each computer that stopped answering: called now and then while the app is open. */
  probeStopped(): void {
    if (this.paused) return;
    for (const c of this.clients.values()) c.probe();
  }

  /** A "Notify me" is waiting for its command to finish (keeps the socket up in the background). */
  get hasPendingNotify(): boolean {
    return this.asked.some(this.askLive);
  }

  private askLive = (a: Asked) => this.now() - a.at < ASKED_TTL_MS;

  /**
   * The first topology after a welcome: asks made before it whose pane is gone, or now lives in
   * another process (the gateway restarted), can never see their `done`, so they are dropped.
   */
  private dropUnreachableAsks(host: string, windows: Window[], since: number): void {
    const keep = (a: Asked) => {
      if (a.host !== host || a.at > since) return true;
      const loc = findPane(windows, a.pane);
      return loc !== null && (a.pid === null || loc.window.pid === a.pid);
    };
    if (!this.asked.every(keep)) this.setAsked(this.asked.filter(keep));
  }

  /** Marks the asks whose pane the topology shows running a command (`seen`). */
  private markSeenAsks(host: string, windows: Window[]): void {
    let changed = false;
    const list = this.asked.map((a) => {
      if (a.host !== host || a.seen || !findPane(windows, a.pane)?.pane.running) return a;
      changed = true;
      return { ...a, seen: true };
    });
    if (changed) this.setAsked(list);
  }

  /**
   * The first topology after a welcome: an ask made before it whose pane was seen running and now
   * sits at its prompt finished while this device was away. Its `done` went to nobody (it is not
   * replayed), so it ends here: told as finished (the exit status from the pane's last command
   * when that is the one asked), unless the computer alerted through push by itself.
   */
  private finishMissedAsks(host: string, windows: Window[], since: number): void {
    const done = (a: Asked) => {
      if (a.host !== host || a.at > since || !a.seen) return false;
      const loc = findPane(windows, a.pane);
      return loc !== null && !loc.pane.running;
    };
    const gone = this.asked.filter(done);
    if (gone.length === 0) return;
    this.setAsked(this.asked.filter((a) => !done(a)));
    const name = this.host(host)?.record.name ?? "your computer";
    const settings = this.store.peek().settings;
    const reg = this.pushHosts.get(host);
    for (const a of gone) {
      const loc = findPane(windows, a.pane)!;
      const watching = this.appActive && this.viewing?.host === host && this.viewing.pane === a.pane;
      if (watching || (reg && a.sent)) continue;
      const text = doneText({
        host: name,
        tab: alertTabTitle(loc.tab, settings.showCommandInNotification),
        command: a.command,
        exit: loc.pane.last_command === a.command ? loc.pane.last_exit : null,
        durationMs: null,
        showCommand: settings.showCommandInNotification,
      });
      void this.deps.notifier.notify({ ...text, body: text.body ?? "", data: { host, pane: a.pane } }).catch(() => undefined);
    }
  }

  /** Called whenever hasPendingNotify may have changed. */
  onPendingNotifyChange(listener: (() => void) | null): void {
    this.askedListener = listener;
  }

  private setAsked(list: Asked[]): void {
    this.asked = list.filter(this.askLive);
    const asked = this.asked.map(({ host, pane, command, at }) => ({ host, pane, command, at }));
    this.store.update((s) => ({ ...s, asked }));
    this.store.flush();
    this.askedListener?.();
  }

  /** Stops retrying a computer that cannot be reached (Cancel on its pane): it waits for Try again. */
  cancelRetry(key: string): void {
    this.clients.get(key)?.giveUp();
  }

  /**
   * Retries a host that stopped (auth or key failure shown to the user), or waits less. While
   * connections are paused (offline, background), a stopped host is set up again but held
   * until they resume, and a waiting one is left alone. `lanFirst`: a connected one (Connection's
   * Test again) starts over at this network's addresses, not the last path that worked.
   */
  retry(key: string, opts: { lanFirst?: boolean } = {}): void {
    const view = this.host(key);
    if (!view) return;
    const c = this.clients.get(key);
    if (c && c.connState.status !== "failed") {
      if (!this.paused) c.restart(opts);
    } else {
      this.connect(view.record);
    }
  }

  /** What the connection to `key` measured so far (the Connection speed page); null without one. */
  /** Speed test's Run again: the connection's counts and samples start over (as on a new connection). */
  resetSpeed(key: string): void {
    const c = this.clients.get(key);
    if (c && c.connState.status === "open") c.meter.reset(this.now());
  }

  speed(key: string, now: number = Date.now()): SpeedSnapshot | null {
    const c = this.clients.get(key);
    return c && c.connState.status === "open" ? c.meter.snapshot(now) : null;
  }

  /** How a tunnel connection (src/tunnel) reaches `key`: null while its session is down or it serves no tunnel to this phone. */
  tunnelTarget(key: string): TunnelTarget | null {
    if (!canTunnel(this.host(key))) return null;
    return this.clients.get(key)?.tunnelTarget() ?? null;
  }

  /** The computer whose pane is open, if any. */
  get paneHost(): string | null {
    return this.store.peek().pane?.host ?? null;
  }

  /** Pings `key` every second while the Connection speed page is open (`on`). */
  probe(key: string, on: boolean): void {
    this.clients.get(key)?.setProbing(on);
  }

  // --- pairing ---------------------------------------------------------------------------------

  /** Pairing secrets this phone has spent (kept: stores.ts loadSpentPairings). Android re-delivers
   * the launching deep link when it recreates the activity (rotation, font size), iOS at every JS
   * start of the process (an update's Restart, a development reload); a spent link then leads to
   * its host, not to a second pairing attempt that could only fail. */
  private readonly spentSecrets = new Set<string>();

  /** Whether `link`'s secret was spent by a pairing on this phone. */
  pairedWith(link: PairLink): boolean {
    return this.spentSecrets.has(link.secret);
  }

  /**
   * Pairs with the desktop in `link`: tries its addresses in order once, with the secret in the
   * client hello. On `welcome` the host is stored and connected like any other.
   */
  pair(link: PairLink): { result: Promise<PairResult>; cancel: () => void } {
    const gatewayKey = fromBase64Url(link.key);
    if (!this.identity || gatewayKey?.length !== 32) {
      const message = this.identity ? describePairFailure("invalid", link.name) : "This device's key is not loaded.";
      return {
        result: Promise.resolve({ ok: false, failure: "invalid", message }),
        cancel: () => undefined,
      };
    }
    const identity = this.identity;
    let cancel = () => undefined as void;
    const result = new Promise<PairResult>((resolve) => {
      let settled = false;
      const finish = (r: PairResult) => {
        if (settled) return;
        settled = true;
        client.close();
        resolve(r);
      };
      cancel = () => finish({ ok: false, failure: "unreachable", message: "Cancelled." });
      let client: RiftClient;
      try {
        client = new RiftClient({
        addresses: link.addresses,
        relay: link.relay,
        identity,
        gatewayKey,
        hello: () => ({ ...this.hello(), pair: link.secret }),
        core: this.deps.core,
        randomBytes: this.deps.randomBytes,
        socket: this.deps.socket,
        retry: false,
        events: {
          onState: (conn) => {
            if (conn.status === "failed" && conn.failure) {
              finish({
                ok: false,
                failure: conn.failure,
                message: describePairFailure(conn.failure, link.name, link.relay !== null),
              });
            }
          },
          onWelcome: (welcome) => {
            if (settled) return;
            settled = true;
            const address = client.preferredAddress;
            const via = client.preferredPath.kind;
            client.close();
            const record: HostRecord = {
              key: link.key,
              name: welcome.host || link.name,
              addresses: [address, ...link.addresses.filter((a) => a !== address)],
              permission: welcome.permission,
              pairedAt: new Date(this.now()).toISOString(),
              ...(link.relay ? { relay: link.relay } : {}),
              via,
            };
            // Paired on the computer; it counts here only once the keychain holds it.
            this.adopt(record).then(
              () => {
                // its "Needs you" alerts start on (`alertAsks`): the OS must allow them
                this.askAlertPermission();
                this.spentSecrets.delete(link.secret);
                this.spentSecrets.add(link.secret);
                void saveSpentPairings(this.deps.kv, [...this.spentSecrets].reverse()).catch(() => undefined);
                resolve({ ok: true, host: record });
              },
              () =>
                resolve({
                  ok: false,
                  failure: "storage",
                  message: describePairFailure("storage", record.name),
                }),
            );
          },
        },
        });
      } catch {
        settled = true;
        resolve({ ok: false, failure: "invalid", message: describePairFailure("invalid", link.name) });
        return;
      }
      client.start();
    });
    return { result, cancel: () => cancel() };
  }

  /** Stores a newly paired host (replacing one with the same key) and connects it. */
  private async adopt(record: HostRecord): Promise<void> {
    this.unpaired.delete(record.key);
    await this.hostsStore.save(record);
    this.store.update((s) => {
      const view: HostView = {
        record,
        conn: initialConn,
        gateway: null,
        welcome: null,
        windows: [],
        topology: false,
        notice: null,
        lastSeen: null,
      };
      const i = s.hosts.findIndex((h) => h.record.key === record.key);
      const hosts = i === -1 ? [...s.hosts, view] : s.hosts.map((h, j) => (j === i ? view : h));
      return { ...s, hosts };
    });
    this.connect(record);
    this.store.flush();
  }

  /** Removes a desktop: tells it to forget this device when connected, then deletes it here. */
  async unpair(key: string): Promise<void> {
    this.unpaired.add(key);
    const client = this.clients.get(key);
    if (client) {
      // WebSocket close() sends queued data first, so the forget goes out before the close.
      client.forget();
      client.close();
      this.clients.delete(key);
    }
    this.failPending(key, "disconnected");
    this.refreshes.get(key)?.end();
    this.forgetMoves(key);
    this.known.delete(key);
    this.setClosing(key, (c) => c.host !== key);
    if (this.store.peek().pane?.host === key) this.forgetView();
    for (const k of [...this.screenChosen]) if (k.startsWith(`${key}:`)) this.screenChosen.delete(k);
    await this.hostsStore.remove(key);
    this.setAsked(this.asked.filter((a) => a.host !== key));
    for (const a of this.answered.keys()) if (a.startsWith(`${key}\n`)) this.answered.delete(a);
    this.store.update((s) => ({
      ...s,
      hosts: s.hosts.filter((h) => h.record.key !== key),
      pane: s.pane?.host === key ? null : s.pane,
      activity: s.activity.filter((a) => a.host !== key),
      drafts: Object.fromEntries(Object.entries(s.drafts).filter(([k]) => !k.startsWith(`${key}:`))),
      waits: Object.fromEntries(Object.entries(s.waits ?? {}).filter(([k]) => !k.startsWith(`${key}:`))),
      paneTitles: Object.fromEntries(Object.entries(s.paneTitles).filter(([k]) => !k.startsWith(`${key}:`))),
      recentFolders: Object.fromEntries(Object.entries(s.recentFolders).filter(([k]) => k !== key)),
    }));
    const titles = this.store.peek().paneTitles;
    void this.saveNavigation(() => savePaneTitles(this.deps.kv, titles)).catch(() => undefined);
    this.lastTabs = Object.fromEntries(Object.entries(this.lastTabs).filter(([k]) => k !== key));
    const tabs = this.lastTabs;
    void this.saveNavigation(() => saveLastTabs(this.deps.kv, tabs)).catch(() => undefined);
    const folders = this.store.peek().recentFolders;
    void this.saveNavigation(() => saveRecentFolders(this.deps.kv, folders)).catch(() => undefined);
    if (this.viewing?.host === key) this.viewing = null;
    if (this.store.peek().lastView?.host === key) await this.setLastView(null);
    this.store.flush();
  }

  /** Computer `key`'s theme, kept for the next cold start (saved only when it changed). */
  private setHostTheme(key: string, theme: Theme): void {
    const was = this.host(key)?.theme;
    if (!this.host(key) || (was && sameTheme(was, theme))) return;
    this.patchHost(key, { theme });
    void this.saveNavigation(() => saveHostTheme(this.deps.kv, key, theme)).catch(() => undefined);
    this.noteShownTheme();
  }

  /** The theme of the computer in view becomes the app's last (what a computer without one keeps). */
  private noteShownTheme(): void {
    const s = this.store.peek();
    const theme = s.lastView ? this.host(s.lastView.host)?.theme : undefined;
    if (!theme || (s.lastTheme && sameTheme(s.lastTheme, theme))) return;
    this.store.update((st) => ({ ...st, lastTheme: theme }));
    void this.saveNavigation(() => saveLastTheme(this.deps.kv, theme)).catch(() => undefined);
  }

  /**
   * The host (and pane) on screen, kept for the next cold start; null when Hosts (or another
   * tab) shows. Saved only when it changes.
   */
  async setLastView(view: LastView | null): Promise<void> {
    const cur = this.store.peek().lastView;
    if (cur?.host === view?.host && cur?.pane === view?.pane) return;
    this.store.update((s) => ({ ...s, lastView: view }));
    this.noteShownTheme();
    try {
      await this.saveNavigation(() => saveLastView(this.deps.kv, view));
    } catch {
      // kept in memory; the app opens Hosts next time
    }
  }

  /** A tab or pane was started from the phone in `folder` on `host`: it leads that computer's recent folders (stored). */
  noteFolder(host: string, folder: string): void {
    const cur = this.store.peek().recentFolders;
    const list = addRecentFolder(cur[host] ?? [], folder);
    if (list.length === (cur[host] ?? []).length && list.every((p, i) => cur[host]![i] === p)) return;
    const next: RecentFolders = { ...cur, [host]: list };
    this.store.update((s) => ({ ...s, recentFolders: next }));
    this.store.flush();
    void this.saveNavigation(() => saveRecentFolders(this.deps.kv, next)).catch(() => undefined);
  }

  /** `folder` is gone on `host`: it leaves that computer's recent folders (stored). */
  forgetFolder(host: string, folder: string): void {
    const cur = this.store.peek().recentFolders;
    const list = (cur[host] ?? []).filter((p) => p !== folder);
    if (list.length === (cur[host] ?? []).length) return;
    const next: RecentFolders = { ...cur };
    if (list.length > 0) next[host] = list;
    else delete next[host];
    this.store.update((s) => ({ ...s, recentFolders: next }));
    this.store.flush();
    void this.saveNavigation(() => saveRecentFolders(this.deps.kv, next)).catch(() => undefined);
  }

  // --- panes -----------------------------------------------------------------------------------

  /** The screens holding the followed pane open ([openPane]). */
  private readonly paneHolders = new Set<object>();

  /**
   * Follows pane `paneId` on `host` (one pane at a time across hosts) for `holder` (the screen
   * showing it): the pane is left only when every screen holding it has closed it, so the same
   * pane pushed twice and popped once keeps following.
   */
  openPane(host: string, paneId: number, holder: object = this): void {
    const cur = this.store.peek().pane;
    const client = this.clients.get(host);
    const same = cur?.host === host && cur.paneId === paneId;
    if (!same) this.paneHolders.clear();
    this.paneHolders.add(holder);
    if (same && client?.subscribedPane === paneId) return;
    if (!same) this.forgetView();
    const view = same ? cur.view : startView(this.viewWanted(host, paneId), paneId);
    if (cur && cur.host !== host) {
      this.clients.get(cur.host)?.unsubscribe();
      this.clients.get(cur.host)?.stream(null);
    }
    this.store.update((s) => ({
      ...s,
      pane: {
        host,
        paneId,
        state: s.pane?.host === host && s.pane.paneId === paneId ? s.pane.state : null,
        screen: s.pane?.host === host && s.pane.paneId === paneId ? s.pane.screen : null,
        streamEnd: null,
        owner: s.pane?.host === host && s.pane.paneId === paneId ? s.pane.owner : null,
        view,
      },
    }));
    this.patchHost(host, { notice: null });
    client?.subscribe(paneId);
    // its bytes too (the core asks again after every reconnect, and says when the computer cannot);
    // none while its agent's view may come
    client?.stream(view.stream);
    if (view.phase === "asking") this.waitForView();
    this.syncView(host);
  }

  // --- the agent view (feature `views`, agentView.ts) --------------------------------------------

  /** The panes whose own screen the user chose over their agent's view (`draftKey`), until the agent quits. */
  private readonly screenChosen = new Set<string>();
  /** The phone's size as last counted: a pane opened later asks with it at once. */
  private viewSize: { cols: number; rows: number } | null = null;
  /** The size the open pane's `view` was last sent with on this connection; null: not sent. */
  private viewSent: { cols: number; rows: number } | null = null;
  /** No answer to `view` by then: the pane's own screen. Set while an answer is waited for. */
  private viewSilent: ReturnType<typeof setTimeout> | null = null;
  /** The `view` to send again (its stream ended, or the computer's rate). */
  private viewAgain: ReturnType<typeof setTimeout> | null = null;
  /** When a view of the open pane last ended by itself. */
  private viewEndedAt = -Infinity;
  /** Who waits for what *Agent view* brings (`showAgentView`). */
  private viewAsker: ((shown: boolean | null) => void) | null = null;

  private stopViewTimers(): void {
    if (this.viewSilent) clearTimeout(this.viewSilent);
    if (this.viewAgain) clearTimeout(this.viewAgain);
    this.viewSilent = this.viewAgain = null;
  }

  /** The open pane is left. Its view stays for 30 s on the computer: back by then, it shows at once. */
  private forgetView(): void {
    this.stopViewTimers();
    this.viewSent = null;
    this.viewEndedAt = -Infinity;
    this.tellAsker(null);
  }

  private tellAsker(shown: boolean | null): void {
    const tell = this.viewAsker;
    this.viewAsker = null;
    tell?.(shown);
  }

  /** Whether `host`'s `pane` is to show its agent's view; null while the computer or its tabs are not in. */
  private viewWanted(host: string, pane: number): boolean | null {
    const h = this.host(host);
    if (!h?.welcome) return null;
    const loc = h?.topology ? findPane(h.windows, pane) : null;
    const agent = h?.topology ? !!loc && runsAgent(loc.pane) : null;
    // the next agent in the pane opens in its view again
    if (agent === false) this.screenChosen.delete(draftKey(host, pane));
    return wantsView({ views: hasFeature(h, "views"), agent, screen: this.screenChosen.has(draftKey(host, pane)) });
  }

  /** Asks for the open pane's view, or leaves it, as what runs there, the user and the connection say. */
  private syncView(host: string): void {
    const p = this.store.peek().pane;
    if (p?.host !== host) return;
    const want = this.viewWanted(host, p.paneId);
    if (want === null) {
      if (p.view.phase === "asking") this.waitForView();
      return;
    }
    if (!want) {
      if (p.view.phase === "off") return;
      // an older computer does not know the message: it answers with an error, which would show
      if (hasFeature(this.host(host), "views")) this.clients.get(host)?.unview(p.paneId);
      this.stopViewTimers();
      this.viewSent = null;
      this.setView(leaveView(p.paneId));
      return;
    }
    if (p.view.phase === "off") this.setView(askView(p.view));
    if (this.viewSent === null) this.sendView();
  }

  /** Sends `view` for the open pane and waits for its answer; without a size yet it only waits (`setViewSize`). */
  private sendView(): void {
    const p = this.store.peek().pane;
    const client = p ? this.clients.get(p.host) : undefined;
    if (!p || !client?.isOpen) return;
    if (this.viewAgain) clearTimeout(this.viewAgain);
    this.viewAgain = null;
    this.waitForView();
    if (!this.viewSize) return;
    if (client.view(p.paneId, this.viewSize)) this.viewSent = this.viewSize;
  }

  /** Without a `view` from the computer within VIEW_ANSWER_MS the pane's own screen shows. */
  private waitForView(): void {
    this.viewSilent ??= setTimeout(() => {
      this.viewSilent = null;
      const p = this.store.peek().pane;
      // out of reach: what shows stays, and the next connection asks again; a view that shows and
      // only waits for its new size stays too
      if (p?.view.phase === "asking" && this.clients.get(p.host)?.isOpen) this.setView(silentView(p.view, p.paneId));
    }, VIEW_ANSWER_MS);
  }

  private askViewIn(ms: number): void {
    this.stopViewTimers();
    this.viewAgain = setTimeout(() => {
      this.viewAgain = null;
      const phase = this.store.peek().pane?.view.phase;
      if (phase && phase !== "off") this.sendView();
    }, ms);
  }

  /** The view that showed ended by itself (`left`: without it): unused for 30 s, replaced, or its agent quit. */
  private viewEnded(left: AgentView): void {
    const p = this.store.peek().pane!;
    const soon = this.now() - this.viewEndedAt < VIEW_ENDS_MS;
    this.viewEndedAt = this.now();
    if (soon) return this.setView(silentView(left, p.paneId));
    this.setView(left);
    this.askViewIn(VIEW_AGAIN_MS);
  }

  /** The open pane's view is now `v`: its stream follows. */
  private setView(v: AgentView): void {
    const p = this.store.peek().pane;
    if (!p) return;
    const was = p.view;
    if (v.phase !== was.phase || v.id !== was.id || v.stream !== was.stream) {
      const moved = v.stream !== was.stream;
      this.store.update((s) => (s.pane ? { ...s, pane: { ...s.pane, view: v, ...(moved ? { streamEnd: null, owner: null } : {}) } } : s));
      const client = this.clients.get(p.host);
      // the pane is the computer's again: no `fit` goes out while a view is open or asked for
      if (!ownsScreen(v) && this.fitted?.host === p.host && this.fitted.pane === p.paneId) {
        this.fitted = null;
        void this.request(p.host, (c) => c.fit(p.paneId, null));
      }
      // an ended stream is not asked for again while its follower is on its way
      if (moved || (v.phase !== "asking" && client?.streamedPane !== v.stream)) client?.stream(v.stream);
      this.store.flush();
    }
    if (v.phase !== "asking") this.tellAsker(v.id !== null);
  }

  /**
   * The size the pane's agent view is to have: what `fit` counts, once it settled. A new one goes to
   * the computer (the view keeps its id); any device, a view-only one too.
   */
  setViewSize(host: string, pane: number, size: { cols: number; rows: number }): void {
    this.viewSize = size;
    const p = this.store.peek().pane;
    if (p?.host !== host || p.paneId !== pane || p.view.phase === "off" || !this.viewWanted(host, pane)) return;
    if (this.viewSent?.cols === size.cols && this.viewSent.rows === size.rows) return;
    this.sendView();
  }

  /** *Screen*: the open pane's own screen in place of its agent's view, until *Agent view* or the agent quits. */
  showScreen(host: string, pane: number): void {
    this.screenChosen.add(draftKey(host, pane));
    this.syncView(host);
  }

  /** *Agent view*: asks for the open pane's again. Resolves with whether it shows; null when the pane was left first. */
  showAgentView(host: string, pane: number): Promise<boolean | null> {
    this.screenChosen.delete(draftKey(host, pane));
    const p = this.store.peek().pane;
    if (p?.host !== host || p.paneId !== pane) return Promise.resolve(null);
    if (!this.viewWanted(host, pane)) return Promise.resolve(false);
    this.tellAsker(null);
    return new Promise((resolve) => {
      this.viewAsker = resolve;
      this.setView(askView(p.view));
      // what waited for an answer waits anew
      this.stopViewTimers();
      this.viewSent = null;
      this.waitForView();
      this.syncView(host);
    });
  }

  /** The pane id that takes `what` typed or pointed into `pane` (agentView.ts `inputPane`); null: nothing takes it. */
  private inputTo(host: string, pane: number, what: "type" | "point"): number | null {
    const p = this.store.peek().pane;
    return p?.host === host && p.paneId === pane ? inputPane(p.view, pane, what) : pane;
  }

  /** Whether an agent view of `pane` is open or asked for: the pane's own screen is not this phone's. */
  private viewOpen(host: string, pane: number): boolean {
    const p = this.store.peek().pane;
    return p?.host === host && p.paneId === pane && !ownsScreen(p.view);
  }

  /** How a message for what runs in the pane goes as things stand now (agentView.ts `messageWay`). */
  messageWay(host: string, pane: number, o: { attachment: boolean; enter: boolean }): MessageWay {
    const h = this.host(host);
    const at = h ? findPane(h.windows, pane)?.pane : undefined;
    const p = this.store.peek().pane;
    return messageWay({
      ...o,
      views: hasFeature(h, "views"),
      agent: !!at && runsAgent(at),
      phase: p?.host === host && p.paneId === pane ? p.view.phase : "off",
      asks: at?.waiting?.kind ?? null,
    });
  }

  /** A message by `way`. Null: it is to be typed, into the pane itself (nothing of it went). */
  async message(host: string, pane: number, text: string, way: MessageWay): Promise<ActionResult | null> {
    if (way === "type" || way === "answer") return null;
    const r = await this.say(host, pane, text);
    return way === "sayElseType" && !r.ok && r.untyped ? null : r;
  }

  /**
   * One message for the coding agent in the pane: the computer types and sends it, and the draft it has
   * stays. A refusal says why, and nothing says it again by itself.
   */
  async say(host: string, pane: number, text: string): Promise<ActionResult> {
    const r = await (this.operating(host) ?? this.request(host, (c) => c.say(pane, text)));
    return !r.ok && r.code === "too_large" ? { ...r, message: "That is too long to send at once." } : r;
  }

  /** Asks the followed pane again (a page still waiting for it: Try again), from the start. */
  refreshPane(host: string, paneId: number): void {
    const cur = this.store.peek().pane;
    if (cur?.host !== host || cur.paneId !== paneId) return;
    this.clients.get(host)?.subscribe(paneId);
    // its bytes too: a stream that ended (`denied` by a window that could not answer) or never
    // started is what the screen still waits for
    this.restream(host);
    if (cur.view.phase === "asking") this.sendView();
  }

  /** Asks the followed pane's byte stream of `host` again, its last end forgotten. */
  private restream(host: string): void {
    const p = this.store.peek().pane;
    if (p?.host !== host || p.view.stream === null) return;
    // a view that ended is not streamed again: its next id is on its way
    if (p.view.phase === "asking" && p.view.stream !== p.paneId) return;
    this.clients.get(host)?.stream(p.view.stream);
    if (p.streamEnd !== null)
      this.store.update((s) =>
        s.pane?.host === host && s.pane.paneId === p.paneId ? { ...s, pane: { ...s.pane, streamEnd: null } } : s,
      );
  }

  closePane(host: string, paneId: number, holder: object = this): void {
    const cur = this.store.peek().pane;
    if (cur?.host !== host || cur.paneId !== paneId) return;
    this.paneHolders.delete(holder);
    if (this.paneHolders.size > 0) return;
    this.forgetView();
    this.clients.get(host)?.unsubscribe();
    this.clients.get(host)?.stream(null);
    this.store.update((s) => ({ ...s, pane: null }));
  }

  /**
   * The bytes of `pane` (the followed pane's id, or its agent view's) go into the terminal view with
   * tag `viewTag` (findNodeHandle); false when the host is not connected here or the view is not a terminal.
   */
  attachTerminal(host: string, pane: number, viewTag: number): Promise<boolean> {
    return this.clients.get(host)?.attach(pane, viewTag) ?? Promise.resolve(false);
  }

  /** The terminal view of `pane` went. */
  detachTerminal(host: string, pane: number): Promise<void> {
    return this.clients.get(host)?.detach(pane) ?? Promise.resolve();
  }

  /**
   * What the followed pane's terminal shows (its view's `onScreen`). A change of program (alt, wheel)
   * goes to everyone; new text alone is taken quietly (the composer and the local pages read it
   * when they need it).
   */
  setScreen(host: string, pane: number, screen: PaneScreen): void {
    const p = this.store.peek().pane;
    if (p?.host !== host || p.paneId !== pane) return;
    const apply = (s: AppState): AppState =>
      s.pane?.host === host && s.pane.paneId === pane ? { ...s, pane: { ...s.pane, screen } } : s;
    if (p.screen && p.screen.alt === screen.alt && p.screen.wheel === screen.wheel) this.store.quiet(apply);
    else this.store.update(apply);
  }

  /** The device was renamed: every connection not open now connects anew with the new name. */
  private reconnectRenamed(key: string): void {
    const record = this.host(key)?.record;
    if (record && !replacedPairing(record, this.store.peek().hosts.map((h) => h.record))) this.connect(record);
  }

  /** The pane on screen, for notifications (null when none is). */
  setViewing(view: { host: string; pane: number } | null): void {
    this.viewing = view;
  }

  /** The screen of `host`'s `pane` went: no pane is on screen, unless another screen took over meanwhile. */
  leaveViewing(host: string, pane: number): void {
    if (this.viewing?.host === host && this.viewing.pane === pane) this.viewing = null;
  }

  setDraft(host: string, pane: number, text: string): void {
    const k = draftKey(host, pane);
    this.store.update((s) => (s.drafts[k] === text ? s : { ...s, drafts: { ...s.drafts, [k]: text } }));
    // The command field is controlled by this value: publish at once, or keystrokes typed
    // within one batching interval would be overwritten by the stale value.
    this.store.flush();
  }

  /**
   * Clears the pane's draft once `sent` went out, only while the draft still holds it: text typed
   * while the request was on its way is the next command, not the spent one.
   */
  clearDraft(host: string, pane: number, sent: string): void {
    if (this.store.peek().drafts[draftKey(host, pane)] === sent) this.setDraft(host, pane, "");
  }

  /** Each command that waits for a first prompt, as this topology shows its pane: one that never runs goes back to the message box. */
  private settleWaits(host: string, windows: Window[]): void {
    for (const [k, wait] of Object.entries(this.store.peek().waits ?? {})) {
      if (!k.startsWith(`${host}:`)) continue;
      const pane = Number(k.slice(host.length + 1));
      const now = settleWait(wait, findPane(windows, pane)?.pane ?? null);
      if (now === wait) continue;
      this.setWait(k, typeof now === "string" ? null : now);
      if (now === "back") this.setDraft(host, pane, withText(this.store.peek().drafts[k] ?? "", wait.text));
    }
  }

  private setWait(k: string, wait: Wait | null): void {
    this.store.update((s) => {
      const { [k]: _, ...others } = s.waits ?? {};
      return { ...s, waits: wait ? { ...others, [k]: wait } : others };
    });
  }

  // --- operate ---------------------------------------------------------------------------------

  /**
   * Runs `command` at the pane's prompt; resolves with the gateway's `ack` after any notification
   * permission dialog closes, so the caller can safely dismiss its native sheet. On success the
   * pane's draft is cleared if it still holds `command`, unless `fromDraft` is false (a chip's
   * command, a launch config's).
   */
  run(
    host: string,
    pane: number,
    command: string,
    opts: { notify?: boolean; fromDraft?: boolean } = {},
  ): Promise<ActionResult> {
    const refused = this.operating(host);
    if (refused) return refused;
    // "Notify me when my commands finish": every command run from this phone asks by default
    const notify = opts.notify ?? this.store.peek().settings.notifyMyCommands;
    const result = this.request(host, (c) => c.run(pane, command));
    const permission = notify ? this.notifyWhenDone(host, pane, command) : Promise.resolve();
    return result.then(async (r) => {
      // sent before the shell's first prompt: the computer keeps it for then
      const h = r.ok ? this.host(host) : undefined;
      if (h && findPane(h.windows, pane)?.pane.start?.state === "starting") this.setWait(draftKey(host, pane), { text: command, seen: false, missed: 0 });
      if (r.ok && opts.fromDraft !== false) this.clearDraft(host, pane, command);
      else if (!r.ok && notify) this.dropAsk(host, pane, command, r.code);
      await permission;
      return r;
    });
  }

  /**
   * "Notify me when it finishes": one notification when `command` in `pane` finishes, whatever
   * the settings say (also from the computer through push when the app is closed by then).
   */
  notifyWhenDone(host: string, pane: number, command: string): Promise<void> {
    const loc = findPane(this.host(host)?.windows ?? [], pane);
    const pid = loc?.window.pid ?? null;
    const sent = this.pushHosts.has(host) && (this.clients.get(host)?.notify(pane) ?? false);
    // asked on a command the topology already shows running (the card's bell): that is `seen` now;
    // no later topology need arrive (a quiet `sleep` sends none) for it to end as finished-while-away
    const seen = loc?.pane.running ? { seen: true } : {};
    this.setAsked([...this.asked, { host, pane, command, pid, at: this.now(), sent, ...seen }].slice(-MAX_ASKED));
    return this.alertPermission().then(() => undefined);
  }

  /**
   * The ask of a run that failed with `code`. The computer waits for the pane's next command,
   * whatever it is, so a refused run's wait is taken back there too, unless another ask still
   * needs it. A run whose answer never came may have started: its wait stays.
   */
  private dropAsk(host: string, pane: number, command: string, code: string): void {
    const i = this.asked.findLastIndex((a) => a.host === host && a.pane === pane && a.command === command);
    if (i === -1) return;
    const { sent } = this.asked[i]!;
    this.setAsked(this.asked.filter((_, j) => j !== i));
    if (!sent || code === "timeout" || code === "disconnected") return;
    if (this.asked.some((a) => a.host === host && a.pane === pane)) return;
    if (hasFeature(this.host(host), "notify_off")) this.clients.get(host)?.notify(pane, true);
  }

  /** Sends the "Notify me" requests a push host has not received yet (asked while disconnected). */
  private sendAsked(host: string, client: RiftClient): void {
    if (!this.pushHosts.has(host)) return;
    let changed = false;
    const list = this.asked.map((a) => {
      if (a.host !== host || a.sent || !this.askLive(a) || !client.notify(a.pane)) return a;
      changed = true;
      return { ...a, sent: true };
    });
    if (changed) this.setAsked(list);
  }

  /** Milliseconds until keys or text to `host` would go out (the gateway's input rate; 0: now). */
  inputDelay(host: string): number {
    return this.clients.get(host)?.inputDelayMs ?? 0;
  }

  /**
   * Sends keys to the program in the pane, or its agent view's. `own`: to the pane itself in any case,
   * as an attachment goes there and the words around it belong with it (`sendText`, `sendPaste` too).
   */
  sendKeys(host: string, pane: number, keys: string[], own = false): Promise<ActionResult> {
    return this.operating(host) ?? this.request(host, (c) => c.keys(own ? pane : this.inputTo(host, pane, "type")!, keys));
  }

  /**
   * A prompt chip's menu for the pane (feature `chips`), or a sentence saying why there is none.
   */
  async chipMenu<T extends "dirs" | "branches" | "changes">(
    host: string,
    pane: number,
    t: T,
    /** `dirs` only (feature `dirs_path`): another folder to list, browsing before a cd. */
    path?: string,
  ): Promise<{ ok: true; msg: Extract<ChipAnswerMsg, { t: T }> } | { ok: false; message: string }> {
    const name = this.host(host)?.record.name ?? "the computer";
    const client = this.clients.get(host);
    if (!client) return { ok: false, message: describeCode("disconnected", name, "") };
    const r = await client.chipMenu(pane, t, path);
    return r.ok ? r : { ok: false, message: describeShowCode(r.code, name, r.message) };
  }

  /**
   * What a pull request, interpreter, Docker or Time on tab chip opens (feature `prompt_chips`),
   * or a sentence saying why there is nothing.
   */
  async chipDetail<K extends ChipDetailKind>(
    host: string,
    pane: number,
    kind: K,
  ): Promise<{ ok: true; msg: Extract<ChipMsg, { kind: K }> } | { ok: false; message: string }> {
    const name = this.host(host)?.record.name ?? "the computer";
    const client = this.clients.get(host);
    if (!client) return { ok: false, message: describeCode("disconnected", name, "") };
    const r = await client.chipDetail(pane, kind);
    if (r.ok) return r;
    // the window had nothing behind the chip any more (the pull request closed, Docker went down): not a closed pane
    if (r.code === "no_pane" && r.message.includes("unavailable:")) return { ok: false, message: "This chip has nothing to show now." };
    return { ok: false, message: describeShowCode(r.code, name, r.message) };
  }

  /** What every pane of the computer uses now (feature `usage`); null when there is no answer. */
  async usage(host: string): Promise<PaneUsage[] | null> {
    const r = await this.clients.get(host)?.usage();
    return r?.ok ? r.msg.panes : null;
  }

  /** The computer's AI accounts and their limits (feature `ai-limits`); null when there is no answer. */
  async aiLimits(host: string): Promise<AiAccount[] | null> {
    const r = await this.clients.get(host)?.aiLimits();
    return r?.ok ? r.msg.accounts : null;
  }

  /** Restarts the tab clock behind the Time on tab chip (feature `prompt_chips`, operate only). */
  async resetElapsed(host: string, pane: number): Promise<ActionResult> {
    const h = this.host(host);
    const name = h?.record.name ?? "the computer";
    if (!hasFeature(h, "prompt_chips"))
      return { ok: false, code: "unsupported", message: `Rift on ${name} cannot reset the time from the phone. Update it.` };
    const r = await (this.operating(host) ?? this.request(host, (c) => c.resetElapsed(pane)));
    if (!r.ok && r.code === "busy" && !r.unanswered) return { ...r, message: `${name} could not reset it. Try again.` };
    return r;
  }

  /** One changed file's diff, or a sentence saying why there is none. */
  async fileDiff(
    host: string,
    pane: number,
    path: string,
    staged: boolean,
  ): Promise<{ ok: true; msg: DiffMsg } | { ok: false; message: string }> {
    const name = this.host(host)?.record.name ?? "the computer";
    const client = this.clients.get(host);
    if (!client) return { ok: false, message: describeCode("disconnected", name, "") };
    const r = await client.diff(pane, path, staged);
    if (r.ok) return r;
    if (r.code === "no_block") return { ok: false, message: "This file is no longer changed." };
    // the gateway shows a new (untracked) file's content only to a device that may operate
    if (r.code === "forbidden") return { ok: false, message: "A new file's content needs a device that may operate this computer." };
    return { ok: false, message: describeShowCode(r.code, name, r.message) };
  }

  /**
   * Completions and history for a command line in the pane (feature `complete`), or a sentence
   * saying why there are none. `cursor` is a JS index into `line` (default: its end).
   */
  async complete(
    host: string,
    pane: number,
    line: string,
    cursor?: number,
  ): Promise<{ ok: true; msg: CompleteMsg } | { ok: false; message: string }> {
    const name = this.host(host)?.record.name ?? "the computer";
    const client = this.clients.get(host);
    const h = this.host(host);
    if (!client || !hasFeature(h, "complete")) return { ok: false, message: describeCode("disconnected", name, "") };
    // completion reads history and the file system: the gateway answers it for operating devices only
    if (h && !canOperate(h)) return { ok: false, message: describeCode("forbidden", name, "") };
    const r = await client.complete(pane, line, cursor);
    return r.ok ? r : { ok: false, message: describeShowCode(r.code, name, r.message) };
  }

  /**
   * Answers the pane's `waiting` question `asked` with `pick` (answer.ts `answerPlan`): only
   * while the pane still asks the same question, step by step, each step's `ack` before the
   * next. Planned from the question as the pane asks it now (an unnumbered menu's selected entry
   * may have moved), and every text checked before the first step goes out. One answer per pane
   * at a time. A password goes out as `text` and is kept nowhere.
   */
  async answer(host: string, pane: number, asked: Waiting, pick: AnswerPick): Promise<ActionResult> {
    const h = this.host(host);
    const name = h?.record.name ?? "the computer";
    if (!h || h.conn.status !== "open") return { ok: false, code: "disconnected", message: describeCode("disconnected", name, "") };
    if (!canOperate(h)) return { ok: false, code: "forbidden", message: describeCode("forbidden", name, "") };
    const now = findPane(h.windows, pane)?.pane.waiting;
    if (!now || !sameQuestion(now, asked))
      return { ok: false, code: "answered", message: "This question was already answered, or the program moved on." };
    const plan = answerPlan(now, pick);
    if (!plan) return { ok: false, code: "bad_request", message: "That answer does not fit the question." };
    if (plan.some((s) => "text" in s) && !hasFeature(h, "text"))
      return { ok: false, code: "unsupported", message: `Update Rift on ${name} to type answers from this phone.` };
    for (const step of plan) {
      const problem = "text" in step ? textProblem(step.text) : null;
      if (problem === "too_long")
        return { ok: false, code: "too_large", message: `The answer is too long (${MAX_TEXT_BYTES} bytes at most).` };
      if (problem) return { ok: false, code: "bad_request", message: "The answer must be one line of text." };
    }
    const k = draftKey(host, pane);
    if (this.answering.has(k)) return { ok: false, code: "busy", message: "An answer to this pane is still on its way." };
    this.answering.add(k);
    // every step goes to the same place, also when the agent view changes meanwhile
    const to = this.inputTo(host, pane, "type")!;
    try {
      for (const step of plan) {
        const r =
          "pauseMs" in step
            ? await new Promise<ActionResult>((resolve) => setTimeout(() => resolve({ ok: true }), step.pauseMs))
            : "text" in step
              ? await this.sendText(host, to, step.text, true)
              : await this.sendKeys(host, to, step.keys, true);
        if (!r.ok) return r;
      }
      this.noteAnswered(host, pane, now);
      return { ok: true };
    } finally {
      this.answering.delete(k);
    }
  }

  /** The panes an answer is going out to (`draftKey`): a second tap must not send it twice. */
  private readonly answering = new Set<string>();

  /** The questions this phone answered (`host`, then `askKey`), with when: see ANSWER_SETTLE_MS. */
  private readonly answered = new Map<string, number>();

  /**
   * `w` in `pane` was answered from here: once ANSWER_SETTLE_MS has passed, the questions are
   * looked at again (an unchanged topology is not sent again), so one still asked alerts anew.
   */
  private noteAnswered(host: string, pane: number, w: Waiting): void {
    const k = `${host}\n${askKey(pane, w)}`;
    this.answered.set(k, this.now());
    setTimeout(() => {
      const h = this.host(host);
      // a connection that has not had its first topology: that topology looks
      if (!this.answered.has(k) || !h || h.conn.status !== "open" || this.welcomedAt.has(host)) return;
      this.alertAsks(host, h.windows, false);
    }, ANSWER_SETTLE_MS);
  }

  /** Types text into the program running in the pane, or its agent view's (only a gateway with `text`). */
  sendText(host: string, pane: number, text: string, own = false): Promise<ActionResult> {
    return this.operating(host) ?? this.request(host, (c) => c.text(own ? pane : this.inputTo(host, pane, "type")!, text));
  }

  /** Pastes text into the program running in the pane as one paste (only a gateway with `paste`). */
  sendPaste(host: string, pane: number, text: string, own = false): Promise<ActionResult> {
    return this.operating(host) ?? this.request(host, (c) => c.paste(own ? pane : this.inputTo(host, pane, "type")!, text));
  }

  /** A tap on the pane's screen as a click, for a program that tracks the mouse (only a gateway with `mouse`). */
  sendMouse(host: string, pane: number, col: number, row: number): Promise<ActionResult> {
    const to = this.inputTo(host, pane, "point");
    if (to === null) return Promise.resolve({ ok: true });
    return this.operating(host) ?? this.request(host, (c) => c.mouse(to, col, row));
  }

  /**
   * Sizes the pane's program to the phone's view, or releases it with null (only a gateway with
   * `fit`). In the background the size waits for the return (`setVisible`). Nothing goes out while an
   * agent view of the pane is open: it gave the size back before it was asked for.
   */
  sendFit(host: string, pane: number, size: { cols: number; rows: number } | null): Promise<ActionResult> {
    const refused = this.operating(host);
    if (refused) return refused;
    if (this.viewOpen(host, pane)) return Promise.resolve({ ok: true });
    if (size) this.fitted = { host, pane, size };
    else if (this.fitted?.host === host && this.fitted.pane === pane) this.fitted = null;
    if (size && !this.visible) return Promise.resolve({ ok: true });
    return this.request(host, (c) => c.fit(pane, size));
  }

  /** Takes the pane's full-screen program for this phone, nothing sent to it (only a gateway with `owner`). */
  takePane(host: string, pane: number): boolean {
    return this.operating(host) === null && !this.viewOpen(host, pane) && (this.clients.get(host)?.take(pane) ?? false);
  }

  /**
   * Scrolls the pane on the computer `lines` up (negative: down), as its wheel would (feature
   * `scroll`). Any device: a view-only one moves the pane's view, and is refused (`forbidden`)
   * where the wheel would go to the program.
   */
  async sendScroll(host: string, pane: number, lines: number): Promise<ActionResult> {
    const h = this.host(host);
    const name = h?.record.name ?? "the computer";
    if (!hasFeature(h, "scroll"))
      return { ok: false, code: "unsupported", message: `Rift on ${name} cannot scroll from the phone. Update it.` };
    const to = this.inputTo(host, pane, "point");
    if (to === null) return { ok: true };
    const r = await this.request(host, (c) => c.scroll(to, lines));
    if (!r.ok && r.code === "forbidden" && h && !canOperate(h))
      return { ...r, message: "View only: scrolling this program sends it input." };
    return r;
  }

  /**
   * Pastes the image `b64` (PNG or JPEG, base64), or with `ext` a file of any bytes (feature
   * `upload_files`), into the program running in the pane (feature `upload`, operate only): the
   * computer saves it and pastes its path, as a dropped file's.
   */
  uploadImage(host: string, pane: number, b64: string, ext?: string): Promise<ActionResult> {
    return this.upload(host, pane, b64, ext, false);
  }

  /** Whether the computer takes an attachment ahead of Send now (feature `upload_hold`, operate, connected). */
  canHold(host: string, ext?: string): boolean {
    const h = this.host(host);
    return !!h && h.conn.status === "open" && hasFeature(h, "upload_hold") && hasFeature(h, ext ? "upload_files" : "upload") && canOperate(h);
  }

  /** `uploadImage` without the paste: the result's `file` names what the computer saved, for `attachHeld`. */
  holdUpload(host: string, pane: number, b64: string, ext?: string): Promise<ActionResult> {
    return this.upload(host, pane, b64, ext, true);
  }

  /** Pastes what `holdUpload` sent; `no_file` when the computer no longer has it. */
  async attachHeld(host: string, pane: number, file: string, what: "image" | "file"): Promise<ActionResult> {
    const refused = this.operating(host);
    if (refused) return refused;
    const r = await this.request(host, (c) => c.attachHeld(pane, file), ACK_TIMEOUT_MS, true);
    if (r.ok) return r;
    return { ...r, message: (r.unanswered ? null : uploadRefusal(r.code, r.message, undefined, what)) ?? describeCode(r.code, this.host(host)?.record.name ?? "the computer", r.message) };
  }

  /** Deletes what `holdUpload` sent and nothing attached. Out of reach, the computer deletes it itself within a day. */
  dropHeld(host: string, file: string): void {
    void this.request(host, (c) => c.dropHeld(file));
  }

  /** Runs `send` once `host`'s upload before it is answered and the gateway's rate allows another: at once when nothing is in the way. */
  private uploadTurn(host: string, send: () => Promise<ActionResult>): Promise<ActionResult> {
    const last = this.uploads.get(host);
    const start = () => {
      this.uploadAt.set(host, this.now());
      return send();
    };
    const wait = () => (this.uploadAt.get(host) ?? -UPLOAD_GAP_MS) + UPLOAD_GAP_MS - this.now();
    const turn =
      !last && wait() <= 0
        ? start()
        : (last ?? Promise.resolve()).then(async () => {
            const ms = wait();
            if (ms > 0) await new Promise<void>((done) => setTimeout(done, Math.min(ms, UPLOAD_GAP_MS)));
            return start();
          });
    const ended = turn.then(
      () => undefined,
      () => undefined,
    );
    this.uploads.set(host, ended);
    void ended.then(() => {
      if (this.uploads.get(host) === ended) this.uploads.delete(host);
    });
    return turn;
  }

  private async upload(host: string, pane: number, b64: string, ext: string | undefined, hold: boolean): Promise<ActionResult> {
    const h = this.host(host);
    const name = h?.record.name ?? "the computer";
    const what = ext ? "file" : "image";
    if (!hasFeature(h, ext ? "upload_files" : "upload"))
      return { ok: false, code: "unsupported", message: `Rift on ${name} cannot take ${what}s from the phone. Update it.` };
    const refused = this.operating(host);
    if (refused) return refused;
    // built once: the client gives the id, which only replaces the placeholder
    const built = uploadChunks("", pane, b64, ext, hold);
    if (!built.ok)
      return built.code === "too_large"
        ? { ok: false, code: "too_large", message: `The ${what} is larger than ${MAX_UPLOAD_BYTES >> 20} MB.` }
        : { ok: false, code: "bad_request", message: ext ? "The file is empty." : "The clipboard's image is empty." };
    const r = await this.uploadTurn(host, () =>
      this.request(
        host,
        (c) => c.upload((id) => built.msgs.map((m) => ({ ...m, id }))),
        UPLOAD_TIMEOUT_MS,
        true,
      ),
    );
    if (r.ok) return r;
    // worded by the gateway's reason, not only its code (a pane at its prompt, a slow link, …)
    return { ...r, message: (r.unanswered ? null : uploadRefusal(r.code, r.message, undefined, what)) ?? describeCode(r.code, name, r.message) };
  }

  /**
   * Opens a new tab in the pane's window, or a split of the pane (feature `open`); the result's
   * `pane` is the new pane, already in the host's topology (the gateway sends it before the ack).
   * `cwd` is where it starts (sent only to a computer with `open_cwd`: `opensIn`); a folder the
   * computer no longer has leaves its recent folders.
   */
  async openShell(host: string, pane: number, kind: OpenKind, cwd: string | null = null): Promise<ActionResult> {
    const h = this.host(host);
    const name = h?.record.name ?? "the computer";
    if (h?.welcome && !hasFeature(h, "open"))
      return { ok: false, code: "unsupported", message: `Rift on ${name} cannot open tabs from the phone. Update it.` };
    const folder = cwd !== null && opensIn(h) ? cwd : undefined;
    const r = await (this.operating(host) ?? this.request(host, (c) => c.openShell(pane, kind, folder)));
    // busy is the desktop's own reason here, not a running command
    if (!r.ok && r.code === "busy" && !r.unanswered) return { ...r, message: `${name} could not open it. Try again.` };
    // the gateway checks the folder before anything opens: bad_request is the folder
    if (!r.ok && r.code === "bad_request" && folder !== undefined) {
      this.forgetFolder(host, folder);
      return { ...r, message: `${folderName(folder)} is no longer on ${name}, so nothing opened.` };
    }
    return r;
  }

  /** Closes a pane or its whole tab on the computer (feature `close`); the topology update follows the ack. */
  async closeShell(host: string, pane: number, kind: CloseKind): Promise<ActionResult> {
    const h = this.host(host);
    const name = h?.record.name ?? "the computer";
    if (!hasFeature(h, "close"))
      return { ok: false, code: "unsupported", message: `Rift on ${name} cannot close panes from the phone. Update it.` };
    const r = await (this.operating(host) ?? this.request(host, (c) => c.closeShell(pane, kind)));
    if (!r.ok && r.code === "busy" && !r.unanswered) return { ...r, message: `${name} could not close it. Try again.` };
    return r;
  }

  // --- a close held for Undo ---------------------------------------------------------------------

  /** Each computer's tabs with the moves, before what is closed here is taken out (`HeldClose`). */
  private readonly known = new Map<string, Window[]>();
  private undoTimer: ReturnType<typeof setTimeout> | undefined;

  private held = () => this.store.peek().closing ?? [];

  /** Shows `host`'s tabs without the ones closed here. */
  private showWindows(host: string, windows: Window[], more: Partial<HostView> = {}): void {
    this.known.set(host, windows);
    this.patchHost(host, { ...more, windows: withoutHeld(windows, this.held().filter((c) => c.host === host)) });
  }

  /** Keeps the closes that pass `keep`, and shows `host`'s tabs again. */
  private setClosing(host: string, keep: (c: HeldClose) => boolean): void {
    const was = this.held();
    const now = was.filter(keep);
    if (now.length === was.length) return;
    this.store.update((s) => ({ ...s, closing: now }));
    const windows = this.known.get(host);
    if (windows) this.showWindows(host, windows);
    this.store.flush();
  }

  /**
   * Closes a pane or its tab with 5 s to undo it: it is gone from the lists at once, and goes to the
   * computer when the time ends, when something else is closed, or when the app leaves the screen.
   * Refused at once when the computer cannot be asked now.
   */
  holdClose(c: Omit<HeldClose, "sent">): ActionResult {
    const h = this.host(c.host);
    const name = h?.record.name ?? "the computer";
    if (h?.conn.status !== "open") return { ok: false, code: "disconnected", message: describeCode("disconnected", name, "") };
    if (!canOperate(h)) return { ok: false, code: "forbidden", message: describeCode("forbidden", name, "") };
    if (!hasFeature(h, "close")) return { ok: false, code: "unsupported", message: `Rift on ${name} cannot close panes from the phone. Update it.` };
    this.sendHeld();
    this.store.update((s) => ({ ...s, closeFailed: null, closing: [...(s.closing ?? []), { ...c, sent: false }] }));
    this.showWindows(c.host, this.known.get(c.host) ?? h.windows);
    this.store.flush();
    this.undoTimer = setTimeout(() => this.sendHeld(), UNDO_MS);
    return { ok: true };
  }

  /** Takes the close back while it is held; what it was, or null when it is too late. */
  undoClose(): HeldClose | null {
    const c = this.held().find((x) => !x.sent);
    if (!c) return null;
    clearTimeout(this.undoTimer);
    this.setClosing(c.host, (x) => x !== c);
    return c;
  }

  /** Sends the held close now. */
  sendHeld(): void {
    clearTimeout(this.undoTimer);
    const c = this.held().find((x) => !x.sent);
    if (!c) return;
    const sent = { ...c, sent: true };
    this.store.update((s) => ({ ...s, closing: (s.closing ?? []).map((x) => (x === c ? sent : x)) }));
    this.store.flush();
    void this.closeShell(c.host, c.pane, c.kind).then((r) => {
      // gone already: closed on the computer meanwhile
      if (r.ok || r.code === "no_pane") {
        // the list without it comes with the answer; should none come, the tab shows again
        setTimeout(() => this.setClosing(sent.host, (x) => x !== sent), MOVE_SETTLE_MS);
        return;
      }
      if (!this.held().includes(sent)) return;
      this.setClosing(sent.host, (x) => x !== sent);
      this.closeDidNotHappen(sent, r.message);
    });
  }

  /** The connection to `host` ended: a close still held never went out. */
  private failHeld(host: string): void {
    const c = this.held().find((x) => !x.sent && x.host === host);
    if (!c) return;
    clearTimeout(this.undoTimer);
    this.setClosing(host, (x) => x !== c);
    this.closeDidNotHappen(c, `The connection to ${this.host(host)?.record.name ?? "the computer"} was lost.`);
  }

  private closeDidNotHappen(c: HeldClose, why: string): void {
    this.store.update((s) => ({ ...s, closeFailed: `“${c.title}” did not close. ${why}` }));
    this.store.flush();
  }

  /** The words about a close that did not happen were seen. */
  clearCloseFailed(): void {
    if (this.store.peek().closeFailed) this.store.update((s) => ({ ...s, closeFailed: null }));
  }

  /** Forgets the closes whose pane the computer's new list no longer has. */
  private dropGone(host: string, windows: Window[]): void {
    const was = this.held();
    const now = was.filter((c) => c.host !== host || findPane(windows, c.pane) !== null);
    if (now.length === was.length) return;
    if (!now.some((c) => !c.sent)) clearTimeout(this.undoTimer);
    this.store.update((s) => ({ ...s, closing: now }));
  }

  /** A pane's place among the panes shown is its place among the computer's own (one closed here still counts there). */
  private placeOf(host: string, pane: number, kind: MoveKind, to: number): number {
    const all = this.known.get(host);
    if (kind !== "pane" || !all) return to;
    const shown = findPane(this.host(host)?.windows ?? [], pane)?.tab.panes;
    const own = findPane(all, pane)?.tab.panes;
    const at = own && shown?.[to] ? own.findIndex((p) => p.id === shown[to]!.id) : -1;
    return at === -1 ? to : at;
  }

  /**
   * Starts an ended pane's program again on the computer, or reconnects to the shell of a lost one
   * (feature `restart`); the topology update comes before the ack, and the pane is asked for anew then.
   */
  async restartShell(host: string, pane: number): Promise<ActionResult> {
    const h = this.host(host);
    const name = h?.record.name ?? "the computer";
    if (!hasFeature(h, "restart"))
      return { ok: false, code: "unsupported", message: `Rift on ${name} cannot restart panes from the phone. Update it.` };
    const r = await (this.operating(host) ?? this.request(host, (c) => c.restartShell(pane)));
    if (!r.ok && r.code === "busy" && !r.unanswered) return { ...r, message: `${name} could not restart it. Try again.` };
    return r;
  }

  /**
   * Moves the pane's tab (`kind` tab; `to` is the tab's place in the topology) or the pane (`to` is
   * its place in its tab) on the computer (feature `move`); the topology update follows before the ack.
   * `windows` shows the new order at once, and the computer's own again when the move fails.
   */
  async moveShell(host: string, pane: number, kind: MoveKind, to: number): Promise<ActionResult> {
    const h = this.host(host);
    const name = h?.record.name ?? "the computer";
    if (!hasFeature(h, "move"))
      return { ok: false, code: "unsupported", message: `Rift on ${name} cannot reorder tabs from the phone. Update it.` };
    const refused = this.operating(host);
    const m: Move = { pane, kind, to: this.placeOf(host, pane, kind, to) };
    if (!refused && h?.conn.status === "open") this.startMove(host, m);
    const r = await (refused ?? this.request(host, (c) => c.moveShell(pane, kind, m.to)));
    this.answerMove(host, m, r.ok);
    if (!r.ok && r.code === "busy" && !r.unanswered) return { ...r, message: `${name} could not move it. Try again.` };
    return r;
  }

  private startMove(host: string, m: Move): void {
    const at = this.moving.get(host) ?? { list: this.known.get(host) ?? this.host(host)?.windows ?? [], moves: [] };
    at.moves.push(m);
    this.moving.set(host, at);
    this.showMoves(host);
  }

  /** The computer answered `m`, or nothing did: a refused or lost move goes, an accepted one stays until the list has it. */
  private answerMove(host: string, m: Move, ok: boolean): void {
    const at = this.moving.get(host);
    // the list that has it came first, as it does unless the computer's window is busy
    if (!at?.moves.includes(m)) return;
    const drop = () => {
      at.moves = at.moves.filter((x) => x !== m);
      if (this.moving.get(host) === at) this.showMoves(host);
    };
    if (!ok) return drop();
    at.moves[at.moves.indexOf(m)]!.accepted = setTimeout(drop, MOVE_SETTLE_MS);
    this.showMoves(host);
  }

  /** `list`, the computer's new one, with the moves it does not have yet. */
  private withMoving(host: string, list: Window[]): Window[] {
    const at = this.moving.get(host);
    if (!at) return list;
    at.list = list;
    // Carried out in order: the list has the oldest one, or an accepted one and all before it.
    for (let n = at.moves.length; n > 0; n--) {
      const m = at.moves[n - 1]!;
      if ((n > 1 && !m.accepted) || !hasMove(list, m)) continue;
      for (const x of at.moves.splice(0, n)) clearTimeout(x.accepted);
      n = at.moves.length + 1;
    }
    if (at.moves.length === 0) this.moving.delete(host);
    return withMoves(list, at.moves);
  }

  /** Shows `host`'s list with its moves in the same render as the drop. */
  private showMoves(host: string): void {
    const at = this.moving.get(host);
    if (at) this.showWindows(host, this.withMoving(host, at.list));
    this.store.flush();
  }

  private forgetMoves(host: string): void {
    for (const m of this.moving.get(host)?.moves ?? []) clearTimeout(m.accepted);
    this.moving.delete(host);
  }

  /**
   * Starts a shell on a computer where Rift is closed (feature `start`, which the computer offers
   * only when its owner allows it); the result's `pane` is in the background window.
   */
  async startShell(host: string): Promise<ActionResult> {
    const h = this.host(host);
    const name = h?.record.name ?? "the computer";
    if (h?.welcome && !hasFeature(h, "start"))
      return {
        ok: false,
        code: "unsupported",
        message: `${name} does not open tabs while Rift is closed. Turn it on in Rift's Settings › Remote access.`,
      };
    const r = await (this.operating(host) ?? this.request(host, (c) => c.startShell()));
    if (!r.ok && r.code === "forbidden" && h && canOperate(h))
      return { ...r, message: `${name} no longer opens tabs while Rift is closed.` };
    if (!r.ok && r.code === "busy" && !r.unanswered) return { ...r, message: `${name} could not open it. Try again.` };
    return r;
  }

  /** A view-only device's refusal, before anything goes out (the gateway refuses it too); null when it may operate. */
  private operating(host: string): Promise<ActionResult> | null {
    const h = this.host(host);
    if (!h || canOperate(h)) return null;
    return Promise.resolve({ ok: false, code: "forbidden", message: describeCode("forbidden", h.record.name, "") });
  }

  private request(
    host: string,
    send: (c: RiftClient) => string | null,
    timeoutMs = ACK_TIMEOUT_MS,
    raw = false,
  ): Promise<ActionResult> {
    const name = this.host(host)?.record.name ?? "the computer";
    const client = this.clients.get(host);
    const id = client ? send(client) : null;
    if (id === null) {
      return Promise.resolve({
        ok: false,
        code: "disconnected",
        message: describeCode("disconnected", name, ""),
      });
    }
    return new Promise((resolve) => {
      const timer = setTimeout(() => {
        this.pending.delete(this.pendingKey(host, id));
        resolve({
          ok: false,
          code: "timeout",
          message: `${describeCode("timeout", name, "")} ${CHECK_BEFORE_RESENDING}`,
        });
      }, timeoutMs);
      this.pending.set(this.pendingKey(host, id), { host, resolve, timer, raw });
    });
  }

  /** The last upload to each computer until it is answered, and when it started (`uploadTurn`). */
  private uploads = new Map<string, Promise<void>>();
  private uploadAt = new Map<string, number>();

  private pendingKey = (host: string, id: string) => `${host}\n${id}`;

  private onAck(host: string, msg: AckMsg): void {
    // Ids are unique per client; the host part keeps two hosts' "r1" apart.
    const k = this.pendingKey(host, msg.id);
    const p = this.pending.get(k);
    if (!p) return;
    this.pending.delete(k);
    clearTimeout(p.timer);
    const name = this.host(host)?.record.name ?? "the computer";
    const code = msg.error ?? "error";
    p.resolve(
      msg.ok
        ? { ok: true, ...(msg.pane !== undefined ? { pane: msg.pane } : {}), ...(msg.file !== undefined ? { file: msg.file } : {}) }
        : {
            ok: false,
            code,
            message: p.raw ? (msg.message ?? "") : describeCode(code, name, msg.message ?? ""),
            ...(msg.not_answering ? { unanswered: true as const } : {}),
            ...(code === "busy" && nothingTyped(msg.message ?? "") ? { untyped: true as const } : {}),
          },
    );
  }

  private failPending(host: string, code: string): void {
    const name = this.host(host)?.record.name ?? "the computer";
    for (const [k, p] of this.pending) {
      if (p.host !== host) continue;
      this.pending.delete(k);
      clearTimeout(p.timer);
      // a request already sent may have been carried out: nothing resends it, and the user
      // is told to look before sending it again
      const lost = code === "disconnected" ? `Lost the connection to ${name} before it answered. ${CHECK_BEFORE_RESENDING}` : describeCode(code, name, "");
      p.resolve({ ok: false, code, message: lost });
    }
  }

  // --- done → activity and notifications --------------------------------------------------------

  private onDone(host: string, msg: DoneMsg): void {
    const view = this.host(host);
    const hostName = view?.record.name ?? "your computer";
    const item: ActivityItem = {
      id: `a${++this.activityN}`,
      host,
      hostName,
      pane: msg.pane,
      block: msg.block,
      tab: (() => {
        const loc = findPane(view?.windows ?? [], msg.pane);
        return loc ? tabTitle(loc.tab) : null;
      })(),
      command: msg.command,
      exit: msg.exit,
      durationMs: msg.duration_ms,
      at: this.now(),
    };
    this.store.update((s) => ({
      ...s,
      activity: [item, ...s.activity].slice(0, MAX_ACTIVITY),
    }));

    const i = this.asked.findIndex(
      (a) => a.host === host && a.pane === msg.pane && a.command === msg.command && this.askLive(a),
    );
    const asked = i !== -1;
    const askSent = asked && this.asked[i]!.sent;
    if (asked) this.setAsked(this.asked.filter((_, j) => j !== i));
    const settings = this.store.peek().settings;
    const notify = shouldNotify({
      appActive: this.appActive,
      viewing: this.viewing,
      host,
      pane: msg.pane,
      durationMs: msg.duration_ms,
      exit: msg.exit,
      asked,
      policy: settings.notifyPolicy,
      afterMs: settings.notifyAfterMs,
      muted: view?.record.notifications === false,
    });
    // A computer with this device's push token alerts by itself (also while the app runs) for
    // what it was told: a "Notify me" it received, or a long command its registration covers.
    const reg = this.pushHosts.get(host);
    // the gateway skips ntfy only for the pane followed by an app on screen (`visible`)
    const followed = this.visible && this.clients.get(host)?.subscribedPane === msg.pane;
    if (!notify || (reg && pushCovers(reg, { askSent, durationMs: msg.duration_ms, exit: msg.exit, followed }))) return;
    const at = view ? findPane(view.windows, msg.pane) : null;
    const text = doneText({
      host: hostName,
      tab: at ? alertTabTitle(at.tab, settings.showCommandInNotification) : null,
      command: msg.command,
      exit: msg.exit,
      durationMs: msg.duration_ms,
      // the topology's last line of the command, while it still holds it
      lastLine: at?.pane.running?.line ?? null,
      showCommand: settings.showCommandInNotification,
    });
    void this.deps.notifier.notify({ ...text, body: text.body ?? "", data: { host, pane: msg.pane } }).catch(() => undefined);
  }

  /**
   * An AI limit is nearly reached: the app shows it while it runs, unless it is turned off (here or
   * for this computer) or the computer sends it to this phone itself.
   */
  private onAiLimitAlert(host: string, msg: AiLimitAlertMsg): void {
    if (!this.store.peek().settings.notifyAiLimit || this.host(host)?.record.notifications === false) return;
    if (this.pushHosts.get(host)?.aiLimits) return;
    void this.deps.notifier.notify({ title: msg.title, body: limitText(msg.text, this.store.peek().settings.showCommandInNotification), data: { host, limits: true } }).catch(() => undefined);
  }

  // --- settings --------------------------------------------------------------------------------

  /**
   * Applies `patch` at once and saves the settings; resolves false when the save failed and its
   * values were put back to the saved ones (not those a newer change set, nor those an earlier
   * write already saved), with `settingsError` saying so: the screen never shows a setting, such
   * as the app lock, that a restart would lose.
   */
  async updateSettings(patch: Partial<Settings>): Promise<boolean> {
    const intent = ++this.settingsIntent;
    const keys = Object.keys(patch) as (keyof Settings)[];
    for (const k of keys) this.settingsIntents.set(k, intent);
    if (patch.notifyPolicy && patch.notifyPolicy !== "off" && this.store.peek().settings.notifyPolicy === "off") {
      // Asked lazily, on first enable; the setting stays off when the OS refuses.
      const granted = await this.alertPermission();
      if (!granted) patch = { ...patch, notifyPolicy: "off" };
    }
    if (patch.notifyAiLimit && !this.store.peek().settings.notifyAiLimit && !(await this.alertPermission())) patch = { ...patch, notifyAiLimit: false };
    // Read after the await, and apply only choices that have not since been replaced.
    const currentPatch = Object.fromEntries(keys.filter((k) => this.settingsIntents.get(k) === intent).map((k) => [k, patch[k]]));
    const cur = this.store.peek().settings;
    const next: Settings = { ...cur, ...currentPatch };
    if (next.deviceName !== null) {
      const name = cutUnits(next.deviceName.trim(), MAX_DEVICE_NAME);
      next.deviceName = name === "" ? null : name;
    }
    this.store.update((s) => ({
      ...s,
      settings: next,
      deviceName: next.deviceName ?? this.deps.systemDeviceName,
    }));
    this.store.flush();
    if (pushChanged(cur, next)) for (const [key, c] of this.clients) this.sendPush(key, c);
    // a connection says the device's name once, at its start: one on its way says the new one
    const sys = this.deps.systemDeviceName;
    if ((next.deviceName ?? sys) !== (cur.deviceName ?? sys))
      for (const [key, c] of [...this.clients])
        if (c.connState.status === "closed" || c.connState.status === "connecting") this.reconnectRenamed(key);
    const change = ++this.settingsChanges;
    for (const k of Object.keys(currentPatch) as (keyof Settings)[]) this.settingsBy.set(k, change);
    // One write at a time, each of the settings as they are then: a write finishing late cannot
    // replace a newer one, and a failed one is put back before the next write reads them.
    const write = this.settingsWrite.then(async () => {
      const saving = this.store.peek().settings;
      try {
        await saveSettings(this.deps.kv, saving);
      } catch {
        return !this.revertSettings(change, cur);
      }
      this.settingsSaved = saving;
      this.store.update((s) => (s.settingsError === null ? s : { ...s, settingsError: null }));
      this.store.flush();
      return true;
    });
    this.settingsWrite = write;
    return write;
  }

  /**
   * A failed save of settings change `change`: puts back the settings it was the last to set, to
   * their saved values (else `before`, the ones it replaced). True when one was put back; none is
   * when every one was set again since, or an earlier write already saved it.
   */
  private revertSettings(change: number, before: Settings): boolean {
    const shown = this.store.peek().settings;
    const saved = this.settingsSaved ?? before;
    const back: Settings = { ...shown };
    let reverted = false;
    for (const k of Object.keys(shown) as (keyof Settings)[]) {
      if (this.settingsBy.get(k) !== change) continue;
      this.settingsBy.delete(k);
      if (shown[k] === saved[k]) continue;
      (back as Record<keyof Settings, unknown>)[k] = saved[k];
      reverted = true;
    }
    if (!reverted) return false;
    this.store.update((s) => ({
      ...s,
      settings: back,
      deviceName: back.deviceName ?? this.deps.systemDeviceName,
      settingsError: "This phone could not save that setting, so it was put back. Try again.",
    }));
    this.store.flush();
    if (pushChanged(shown, back)) for (const [key, c] of this.clients) this.sendPush(key, c);
    return true;
  }

  /**
   * A paired computer's Notifications switch: off, it alerts only for "Notify me" (here and
   * through push). Saved with the host.
   */
  /**
   * Names a computer on this phone (Computers › a computer › Name): kept over the name its
   * `welcome` says. An empty name goes back to the computer's own (now, while connected; else at
   * its next welcome). False when the name could not be saved (the old one stays).
   */
  async renameHost(key: string, input: string): Promise<boolean> {
    const view = this.host(key);
    if (!view) return false;
    const name = hostNameInput(input);
    const own = view.welcome?.host || view.record.name;
    const named = ({ renamed: _, ...rest }: HostRecord): HostRecord =>
      name === "" ? { ...rest, name: own } : { ...rest, name, renamed: true };
    const record = named(view.record);
    if (record.name === view.record.name && !!record.renamed === !!view.record.renamed) return true;
    try {
      // the name alone, on the record as saved then (a notification switch in flight stays)
      if (!(await this.hostsStore.edit(key, named))) return false;
    } catch {
      return false;
    }
    if (this.unpaired.has(key)) {
      await this.hostsStore.remove(key);
      return false;
    }
    const current = this.host(key);
    if (!current) return false;
    this.patchHost(key, { record: named(current.record) });
    this.store.flush();
    return true;
  }

  async setHostNotifications(key: string, on: boolean): Promise<void> {
    const view = this.host(key);
    if (!view || (view.record.notifications !== false) === on) return;
    const switched = ({ notifications: _, ...rest }: HostRecord): HostRecord =>
      on ? rest : { ...rest, notifications: false };
    // the switch alone, on the record as saved then (a rename in flight stays)
    if (!(await this.hostsStore.edit(key, switched))) return;
    if (this.unpaired.has(key)) {
      await this.hostsStore.remove(key);
      return;
    }
    const current = this.host(key);
    if (!current) return;
    this.patchHost(key, { record: switched(current.record) });
    this.store.flush();
    const c = this.clients.get(key);
    if (c) this.sendPush(key, c);
    if (on) this.askAlertPermission();
  }

  /**
   * Asks the OS to allow alerts (once: the notifier returns at once when it was answered). A
   * computer's "Needs you" alerts are on from pairing, whatever `notifyPolicy` says; without the
   * OS's yes every one of them is dropped unseen.
   */
  private askAlertPermission(): void {
    void this.alertPermission();
  }

  /**
   * Whether the OS allows alerts, asking when it has not been asked. Asked once at a time (pairing,
   * launch and a switch can ask together); a notifier that fails counts as a no.
   */
  private alertPermission(): Promise<boolean> {
    this.asking ??= this.deps.notifier
      .requestPermission()
      .catch(() => false)
      .finally(() => {
        this.asking = null;
      });
    return this.asking;
  }

  // --- push --------------------------------------------------------------------------------------

  /**
   * Settings › "Alerts through ntfy": on uses the stored topic (the secret that lets the ntfy app
   * read the alerts), making a random one the first time; off tells the computers to stop posting
   * there and keeps the topic, so on again needs no new subscription in the ntfy app.
   */
  async setNtfy(on: boolean): Promise<void> {
    const cur = this.store.peek().settings;
    if (cur.ntfyEnabled === on && (!on || cur.ntfyTopic !== null)) return;
    await this.updateSettings(
      on ? { ntfyEnabled: true, ntfyTopic: cur.ntfyTopic ?? newNtfyTopic(this.deps.randomBytes) } : { ntfyEnabled: false },
    );
  }

  /**
   * "New topic": a new random topic, sent to every computer at once. Computers that get it stop
   * posting to the old one; one that is offline may post there until it reconnects, one unpaired
   * while offline may keep posting there. The ntfy app needs a new subscription.
   */
  rotateNtfyTopic(): Promise<boolean> {
    return this.updateSettings({ ntfyTopic: newNtfyTopic(this.deps.randomBytes) });
  }

  /** The ntfy server (self-hosted, or ntfy.sh); false when invalid or not saved. */
  async setNtfyServer(input: string): Promise<boolean> {
    const server = normalizeNtfyServer(input);
    if (server === null) return false;
    return this.updateSettings({ ntfyServer: server });
  }

  /** This device's push token (null: none) and, without one, why (shown in Settings). */
  setPushToken(token: string | null, reason: string | null = null): void {
    const valid = token !== null && isPushToken(token) ? token : null;
    this.pushToken = valid;
    const push: PushStatus = valid ? { state: "on" } : reason ? { state: "unavailable", reason } : { state: "off" };
    this.store.update((s) => ({ ...s, push }));
    for (const [key, c] of this.clients) this.sendPush(key, c);
  }

  /**
   * "Needs you" alerts (the UxLock board): one for each question a pane starts asking, unless
   * it is on screen or the computer's notifications are off; `quiet` only records them. A menu
   * gets its own choices as actions (notify.ts `askCategory`), anything else none (a tap opens
   * it). Time Sensitive, and shown `ASK_QUIET_MS` later: one answered at the desk meanwhile
   * never alerts the phone (its alert is taken back below).
   */
  private alertAsks(host: string, windows: Window[], quiet: boolean): void {
    const prev = this.asks.get(host) ?? new Map<string, number>();
    const seen = new Map<string, number>();
    const view = this.host(host);
    const showCommand = this.store.peek().settings.showCommandInNotification;
    for (const w of windows)
      for (const t of w.tabs)
        for (const p of t.panes) {
          const ask = p.waiting;
          if (!ask) continue;
          const k = askKey(p.id, ask);
          // answered here and still asked after the settle: the same words asked again
          const answeredAt = this.answered.get(`${host}\n${k}`);
          const again = answeredAt !== undefined && this.now() - answeredAt >= ANSWER_SETTLE_MS;
          if (again) this.answered.delete(`${host}\n${k}`);
          const first = again ? undefined : prev.get(k);
          seen.set(k, first ?? this.now());
          if (quiet || first !== undefined || this.isViewing(host, p.id) || view?.record.notifications === false) continue;
          const text = askText({
            program: programName(p),
            kind: ask.kind,
            host: view?.record.name ?? "your computer",
            tab: alertTabTitle(t, showCommand),
            pane: t.panes.indexOf(p) + 1,
            prompt: ask.prompt,
            showCommand,
          });
          // a view-only device cannot answer: no actions, a tap opens it
          const category = view && canOperate(view) ? askCategory(ask, showCommand) : null;
          void this.deps.notifier
            .notify({
              ...text,
              body: text.body ?? "",
              data: { host, pane: p.id, ask: questionKey(ask) },
              ...(category ? { category } : {}),
              urgent: true,
              delayMs: ASK_QUIET_MS,
            })
            .catch(() => undefined);
        }
    // an answer that took (the question went): nothing to look at again
    for (const a of this.answered.keys()) {
      const nl = a.indexOf("\n");
      if (a.slice(0, nl) === host && !seen.has(a.slice(nl + 1))) this.answered.delete(a);
    }
    // answered, or the program moved on: its alert no longer offers anything
    for (const k of prev.keys()) {
      if (seen.has(k)) continue;
      const nl = k.indexOf("\n");
      void this.deps.notifier.dismissAsk?.(host, Number(k.slice(0, nl)), k.slice(nl + 1)).catch(() => undefined);
    }
    this.asks.set(host, seen);
  }

  /** Epoch milliseconds the pane's question `ask` was first seen (Now's "1 min"), or null. */
  waitingSince(host: string, pane: number, ask: Waiting): number | null {
    return this.asks.get(host)?.get(askKey(pane, ask)) ?? null;
  }

  /**
   * An alert's action: once `host` is connected again (the app was just opened by it) and the
   * pane still asks `ask` (answer.ts `questionKey`: the same wording, choices and lines),
   * answers with the menu entry `choice`, then the `reply` typed into the alert when there is
   * one (an empty one sends the choice alone, answer.ts `answerPlan`). Waits at most `waitMs`.
   */
  async answerFromAlert(
    host: string,
    pane: number,
    ask: string,
    choice: number,
    reply?: string,
    waitMs = 15_000,
  ): Promise<ActionResult> {
    const asking = () => {
      const h = this.host(host);
      const w = h?.conn.status === "open" ? findPane(h.windows, pane)?.pane.waiting : undefined;
      return w && questionKey(w) === ask ? w : undefined;
    };
    let w = asking();
    for (let waited = 0; !w && waited < waitMs; waited += 250) {
      await new Promise((r) => setTimeout(r, 250));
      w = asking();
    }
    const name = this.host(host)?.record.name ?? "the computer";
    if (!w) return { ok: false, code: "answered", message: `${name} no longer asks that.` };
    return this.answer(host, pane, w, reply ? { choice, reply } : { choice });
  }

  /** Whether an alert about `host`'s `pane` would show what is already on screen. */
  isViewing(host: string, pane: number): boolean {
    return this.appActive && this.viewing?.host === host && this.viewing.pane === pane;
  }

  /**
   * Tells `host` where to alert while the app is closed (or to stop: no token and no ntfy topic).
   * The ntfy topic goes only to a computer with `push_ntfy`; an older one gets the message as before.
   * With ntfy on, ntfy replaces Expo push there (no token): one alert per command, not two.
   */
  private sendPush(host: string, client: RiftClient): void {
    const settings = this.store.peek().settings;
    const ntfySupported = hasFeature(this.host(host), "push_ntfy");
    const ntfy = ntfySupported ? ntfyUrl(settings) : null;
    const token = ntfy ? null : this.pushToken;
    if (!token && !ntfy && !this.pushHosts.has(host) && this.pushCleared.has(host)) return;
    const muted = this.host(host)?.record.notifications === false;
    const reg: PushRegistration = {
      ...pushRegistration(settings.notifyPolicy, settings.notifyAfterMs, muted, hasFeature(this.host(host), "push_failures")),
      ...(settings.notifyAiLimit && !muted && hasFeature(this.host(host), "ai-limits") ? { aiLimits: true as const } : {}),
    };
    const sent = client.setPush({
      token,
      ...(ntfySupported ? { ntfy } : {}),
      ...reg,
      showCommand: settings.showCommandInNotification,
    });
    if (!sent) return;
    if (token || ntfy) {
      this.pushHosts.set(host, token ? reg : { ...reg, ntfyOnly: true });
      this.sendAsked(host, client);
    } else {
      this.pushHosts.delete(host);
      this.pushCleared.add(host);
    }
  }

  /** Stops every connection for good (tests; a Fleet replaced by a development Fast Refresh). */
  shutdown(): void {
    for (const c of this.clients.values()) c.close();
    this.clients.clear();
    this.forgetView();
    this.endRefreshes();
    for (const host of [...this.moving.keys()]) this.forgetMoves(host);
  }
}

/** A pane that waits for an answer, the one a Next leads to (the UxAsk board). */
export interface WaitingPane {
  host: string;
  /** The computer's name (said to a screen reader: tabs on two computers may share a name). */
  hostName: string;
  pane: number;
  /** Its tab's title ("api"). */
  tab: string;
}

/**
 * Next waiting (the UxAsk board): the question to go to after the pane `here`, and how many others
 * wait besides it (`more` counts every other one, the next included: "1 more waits"). Needs you,
 * oldest first (`since`: when the phone first saw the question, fleet.waitingSince; one not yet seen
 * goes last), across every computer connected now (an unreachable one's question may be gone);
 * a tie keeps the computers', windows', tabs' and panes' order. Null when nothing else waits.
 * Read from the live topology, so a question answered elsewhere drops out at once.
 */
export function nextWaiting(
  hosts: readonly Pick<HostView, "record" | "conn" | "windows">[],
  here: { host: string; pane: number },
  since: (host: string, pane: number, w: Waiting) => number | null,
): { next: WaitingPane; more: number } | null {
  const waits: { p: WaitingPane; at: number; order: number }[] = [];
  for (const h of hosts) {
    if (h.conn.status !== "open") continue;
    for (const w of h.windows)
      for (const t of w.tabs)
        for (const p of t.panes) {
          if (!p.waiting || (h.record.key === here.host && p.id === here.pane)) continue;
          waits.push({
            p: { host: h.record.key, hostName: h.record.name, pane: p.id, tab: tabTitle(t) },
            at: since(h.record.key, p.id, p.waiting) ?? Number.POSITIVE_INFINITY,
            order: waits.length,
          });
        }
  }
  if (waits.length === 0) return null;
  waits.sort((a, b) => a.at - b.at || a.order - b.order);
  return { next: waits[0]!.p, more: waits.length };
}
