// Persistent app data over a small key-value interface: the platform keychain/keystore
// (expo-secure-store) in the app, a Map in the tests. Free of React Native imports.
//
//   rift.device.key   this device's X25519 private key (base64url)
//   rift.hosts        JSON array of paired gateway keys, in display order
//   rift.host.<key>   one paired desktop (HostRecord)
//   rift.settings     Settings
//   rift.last         LastView: the host (and pane) on screen when the app last showed one
//   rift.theme.<key>  the theme a paired desktop last sent (Theme)
//   rift.theme.last   the computer's theme the app last showed (Theme)
//   rift.recentFolders  RecentFolders: per computer, the folders last started in from the phone
//
// Hosts live one per entry so no single keychain item grows with the number of desktops.

import { fromBase64Url, toBase64Url } from "./noise/bytes";
import { keyPairFromPrivate, type KeyPair, type RandomBytes } from "./noise/noise";
import { defaultKeySets, validKeySets, type KeySets } from "./controlKeys";
import { isNtfyTopic, normalizeNtfyServer, NTFY_SERVER } from "./notify";
import { clampZoom } from "./paneView";
import { isAddress, normalizeRelayUrl } from "./pairing";
import { isAbsolute, isTheme, type Permission, type Theme } from "./protocol/types";
import { themeNamed } from "./themes.phone";

export interface KeyValueStore {
  /** null when absent; throws when the store cannot be read (e.g. a locked keychain). */
  get(key: string): Promise<string | null>;
  set(key: string, value: string): Promise<void>;
  delete(key: string): Promise<void>;
}

export class MemoryStore implements KeyValueStore {
  readonly data = new Map<string, string>();
  async get(key: string) {
    return this.data.get(key) ?? null;
  }
  async set(key: string, value: string) {
    this.data.set(key, value);
  }
  async delete(key: string) {
    this.data.delete(key);
  }
}

// --- device identity -----------------------------------------------------------------------

const IDENTITY_KEY = "rift.device.key";

export class IdentityError extends Error {
  constructor(message: string) {
    super(message);
    this.name = "IdentityError";
  }
}

/**
 * This device's static key pair, created on first use. A stored key that cannot be read or
 * decoded is an error, never a reason to create a new one: that would unpair every desktop.
 */
export async function loadOrCreateIdentity(kv: KeyValueStore, randomBytes: RandomBytes): Promise<KeyPair> {
  const stored = await kv.get(IDENTITY_KEY);
  if (stored !== null) {
    const key = fromBase64Url(stored);
    if (key?.length !== 32) throw new IdentityError("the stored device key is damaged");
    return keyPairFromPrivate(key);
  }
  const key = randomBytes(32);
  await kv.set(IDENTITY_KEY, toBase64Url(key));
  return keyPairFromPrivate(key);
}

// --- paired desktops -------------------------------------------------------------------------

export interface HostRecord {
  /** The pinned gateway static public key (base64url); identifies the host. */
  key: string;
  name: string;
  addresses: string[];
  permission: Permission;
  /** RFC 3339. */
  pairedAt: string;
  /** The gateway's relay URL from the pairing link (normalized); absent: none. */
  relay?: string;
  /** The path that last reached `welcome`; the next connection starts there. Absent: LAN. */
  via?: "lan" | "relay";
  /** false: no finish notifications from this computer except "Notify me". Absent: on. */
  notifications?: boolean;
  /** The computer's OS and Rift version from its last `welcome` (Portals shows them while offline). */
  os?: string;
  version?: string;
  /** Epoch milliseconds of the last `welcome` ("last seen"). */
  seenAt?: number;
  /**
   * The key (base64url) of another paired computer that answered at this one's address, proving
   * it holds that key: this is an old pairing of a computer paired again (`replacedPairing`).
   */
  replacedBy?: string;
  /** The name was set on this phone (Computers › a computer › Name): a `welcome` keeps it. */
  renamed?: boolean;
}

/**
 * `record` is an old pairing of a computer paired again: the computer that answered in its place
 * is still paired on this phone, under the same name, paired after it. It connects only when the
 * user asks (Try again): on its own each
 * try is a failed handshake the computer counts against this phone's address, which then refuses
 * the new pairing too.
 */
export function replacedPairing(record: HostRecord, records: readonly HostRecord[]): boolean {
  const by = record.replacedBy;
  if (by === undefined || by === record.key) return false;
  // the same computer paired later (by its name): two Macs that swapped addresses are not this
  const next = records.find((r) => r.key === by);
  return !!next && next.name === record.name && Date.parse(next.pairedAt) > Date.parse(record.pairedAt);
}

const HOSTS_INDEX = "rift.hosts";
const hostEntry = (key: string) => `rift.host.${key}`;

export function isHostRecord(v: unknown): v is HostRecord {
  if (typeof v !== "object" || v === null) return false;
  const h = v as Record<string, unknown>;
  return (
    typeof h.key === "string" &&
    fromBase64Url(h.key)?.length === 32 &&
    typeof h.name === "string" &&
    Array.isArray(h.addresses) &&
    h.addresses.length > 0 &&
    h.addresses.every((a) => typeof a === "string" && isAddress(a)) &&
    (h.permission === "operate" || h.permission === "view") &&
    typeof h.pairedAt === "string" &&
    (h.relay === undefined || (typeof h.relay === "string" && normalizeRelayUrl(h.relay) === h.relay)) &&
    (h.via === undefined || h.via === "lan" || (h.via === "relay" && h.relay !== undefined)) &&
    (h.notifications === undefined || typeof h.notifications === "boolean") &&
    (h.os === undefined || (typeof h.os === "string" && h.os.length <= 64)) &&
    (h.version === undefined || (typeof h.version === "string" && h.version.length <= 64)) &&
    (h.seenAt === undefined || (typeof h.seenAt === "number" && Number.isSafeInteger(h.seenAt) && h.seenAt >= 0)) &&
    (h.replacedBy === undefined || (typeof h.replacedBy === "string" && fromBase64Url(h.replacedBy)?.length === 32)) &&
    (h.renamed === undefined || typeof h.renamed === "boolean")
  );
}

export class HostsStore {
  constructor(private readonly kv: KeyValueStore) {}

  private writing: Promise<unknown> = Promise.resolve();

  /** The index is shared by every host: each mutation must finish before the next reads it. */
  private write<T>(change: () => Promise<T>): Promise<T> {
    const result = this.writing.then(change);
    this.writing = result.catch(() => undefined);
    return result;
  }

  private async index(): Promise<string[]> {
    const raw = await this.kv.get(HOSTS_INDEX);
    if (raw === null) return [];
    try {
      const v: unknown = JSON.parse(raw);
      return Array.isArray(v) ? v.filter((k): k is string => typeof k === "string" && fromBase64Url(k)?.length === 32) : [];
    } catch {
      return [];
    }
  }

  /** Every readable host, in display order; damaged entries are skipped. */
  async load(): Promise<HostRecord[]> {
    const out: HostRecord[] = [];
    for (const key of await this.index()) {
      const raw = await this.kv.get(hostEntry(key));
      if (raw === null) continue;
      try {
        const v: unknown = JSON.parse(raw);
        if (isHostRecord(v) && v.key === key) out.push(v);
      } catch {
        // skip a damaged entry
      }
    }
    return out;
  }

  /** Adds or replaces (same key) a host; a new host goes last. */
  async save(host: HostRecord): Promise<void> {
    if (!isHostRecord(host)) throw new Error("invalid host record");
    return this.write(async () => {
      await this.kv.set(hostEntry(host.key), JSON.stringify(host));
      const index = await this.index();
      if (!index.includes(host.key)) await this.kv.set(HOSTS_INDEX, JSON.stringify([...index, host.key]));
    });
  }

  /**
   * Changes one setting of a saved computer, applied to the record as stored when the write runs
   * (never a copy taken earlier: a rename and a notification switch in flight together both
   * stay). Resolves false when the computer is no longer saved.
   */
  async edit(key: string, change: (host: HostRecord) => HostRecord): Promise<boolean> {
    return this.write(async () => {
      const raw = await this.kv.get(hostEntry(key));
      if (raw === null) return false;
      const current: unknown = JSON.parse(raw);
      if (!isHostRecord(current) || current.key !== key) return false;
      const record = change(current);
      if (!isHostRecord(record) || record.key !== key) throw new Error("invalid host record");
      await this.kv.set(hostEntry(key), JSON.stringify(record));
      return true;
    });
  }

  /**
   * Refreshes an existing computer's metadata without changing its saved notification preference,
   * a name set on this phone (a refresh computed before a rename saved must not undo it), or
   * re-pairing it.
   */
  async refresh(host: HostRecord): Promise<void> {
    if (!isHostRecord(host)) throw new Error("invalid host record");
    return this.write(async () => {
      const raw = await this.kv.get(hostEntry(host.key));
      if (raw === null) return;
      const current: unknown = JSON.parse(raw);
      if (!isHostRecord(current) || current.key !== host.key) return;
      const { notifications: _, renamed: _r, ...metadata } = host;
      const named = current.renamed ? { ...metadata, name: current.name, renamed: true } : metadata;
      const record = current.notifications === false ? { ...named, notifications: false } : named;
      await this.kv.set(hostEntry(host.key), JSON.stringify(record));
    });
  }

  /**
   * Removes a host: its record and theme first, the index last. A keychain that fails part-way
   * leaves the host listed (Unpair can be tried again), never a record no list names any more.
   */
  async remove(key: string): Promise<void> {
    return this.write(async () => {
      await this.kv.delete(hostEntry(key));
      await this.kv.delete(themeEntry(key));
      const index = await this.index();
      await this.kv.set(HOSTS_INDEX, JSON.stringify(index.filter((k) => k !== key)));
    });
  }
}

// --- settings --------------------------------------------------------------------------------

export interface Settings {
  /** null: the system device name. */
  deviceName: string | null;
  /** "Ask before running": the Confirm sheet before every Run (off: Run sends at once). */
  askBeforeRun: boolean;
  /** "Notify me when my commands finish": every command run from this phone asks to be told. */
  notifyMyCommands: boolean;
  /** Which finished commands notify (besides "Notify me"): none, failed ones, or all. */
  notifyPolicy: NotifyPolicy;
  /** Only commands that ran at least this long notify (one of NOTIFY_AFTER_CHOICES). */
  notifyAfterMs: number;
  showCommandInNotification: boolean;
  /** "A limit reaches 90%": the computers alert about their AI accounts' limits. */
  notifyAiLimit: boolean;
  /** Face ID / fingerprint (or the device passcode) on launch and after 5 minutes away. */
  biometricLock: boolean;
  /** With the lock and "Ask before running" on: authenticate before Run ("Run with Face ID"). */
  authBeforeRun: boolean;
  /** The key row's three sets (Shell, Claude, Full screen), each its keys in order (ids from CONTROL_KEYS). */
  keySets: KeySets;
  /** "Key row with the keyboard closed" (the Keys page): over the keyboard it always shows. */
  keyRowClosed: boolean;
  /** The ntfy server alerts go through (`https://<host>[:port]`; NTFY_SERVER unless self-hosted). */
  ntfyServer: string;
  /** "Alerts through ntfy". */
  ntfyEnabled: boolean;
  /**
   * The ntfy topic alerts go to (null: none made yet). Kept while ntfy is off, so turning it on
   * again reuses the topic the ntfy app is already subscribed to.
   */
  ntfyTopic: string | null;
  /** "Check for updates automatically": at launch, every 15 minutes and on coming back (ota.ts). */
  autoUpdate: boolean;
  /** Settings › Appearance. */
  appearance: Appearance;
  /** Settings › Text size: the terminal's zoom every pane starts at (a pinch and ⋯ › Text size change it too). */
  textZoom: number;
  /**
   * ⋯ › Long lines: what a block's lines wider than the screen do. `auto`: a table scrolls sideways,
   * all else wraps. A block's own switch goes before it, until the next choice here
   * (`longLinesAsked` counts them).
   */
  longLines: LongLines;
  longLinesAsked: number;
  /** Settings › Haptics: the app's own small vibrations (haptics.ts); the system's settings still apply. */
  haptics: boolean;
  /** How Home shows the tabs: a list, or a grid of small screens. */
  tabsView: "list" | "grid";
}

export const LONG_LINES = ["auto", "wrap", "scroll"] as const;
export type LongLines = (typeof LONG_LINES)[number];

export type NotifyPolicy = "off" | "failures" | "all";

/**
 * Settings › Appearance: the paired computer's theme (`computer`), the phone's light or dark
 * (`phone`: Light / Dark), or one of the app's themes by name (`theme`; Dark is the default).
 * It stays on the phone and never changes a computer.
 */
export type Appearance = { mode: "computer" } | { mode: "phone" } | { mode: "theme"; theme: string };

export const DEFAULT_APPEARANCE: Appearance = { mode: "theme", theme: "Dark" };

/** Saved with the settings since the phone has its own Dark and Light: a choice saved before it moves once. */
const APPEARANCE_VERSION = 2;
const MOVED_THEMES: Readonly<Record<string, string>> = { "Dark Default": "Dark", "Light Default": "Light" };

/** A stored appearance as it can be used: `theme` only with the name of a theme the app has,
 * else the default. `version`: the settings' (1 before the phone's own themes: Dark Default and
 * Light Default, the old defaults, are Dark and Light now; chosen again since, they stay). */
export function validAppearance(v: unknown, version: unknown = APPEARANCE_VERSION): Appearance {
  if (typeof v !== "object" || v === null) return DEFAULT_APPEARANCE;
  const a = v as Record<string, unknown>;
  if (a.mode === "phone" || a.mode === "computer") return { mode: a.mode };
  if (a.mode === "theme" && typeof a.theme === "string") {
    const theme = (version !== APPEARANCE_VERSION && MOVED_THEMES[a.theme]) || a.theme;
    if (themeNamed(theme)) return { mode: "theme", theme };
  }
  return DEFAULT_APPEARANCE;
}

/** The "Notify after" choices: 10 s, 30 s, 1 min, 5 min. */
export const NOTIFY_AFTER_CHOICES: readonly number[] = [10_000, 30_000, 60_000, 300_000];

export const DEFAULT_SETTINGS: Settings = {
  deviceName: null,
  askBeforeRun: false,
  notifyMyCommands: true,
  notifyPolicy: "off",
  notifyAfterMs: 30_000,
  showCommandInNotification: false,
  notifyAiLimit: true,
  biometricLock: false,
  // Takes effect only with the lock on, so turning the lock on also asks before running.
  authBeforeRun: true,
  keySets: defaultKeySets(),
  keyRowClosed: true,
  ntfyServer: NTFY_SERVER,
  ntfyEnabled: false,
  ntfyTopic: null,
  autoUpdate: true,
  appearance: DEFAULT_APPEARANCE,
  textZoom: 1,
  longLines: "auto",
  longLinesAsked: 0,
  haptics: true,
  tabsView: "list",
};

const SETTINGS_KEY = "rift.settings";
export const MAX_DEVICE_NAME = 64;

/** `text` cut to at most `max` UTF-16 units, never between the two halves of an emoji (a lone half is no text). */
export function cutUnits(text: string, max: number): string {
  const cut = text.slice(0, max);
  return cut.length < text.length && /[\ud800-\udbff]$/.test(cut) ? cut.slice(0, -1) : cut;
}

export async function loadSettings(kv: KeyValueStore): Promise<Settings> {
  const raw = await kv.get(SETTINGS_KEY);
  if (raw === null) return DEFAULT_SETTINGS;
  try {
    const v = JSON.parse(raw) as Record<string, unknown>;
    const bool = (k: keyof Settings) => (typeof v[k] === "boolean" ? (v[k] as boolean) : (DEFAULT_SETTINGS[k] as boolean));
    return {
      deviceName: typeof v.deviceName === "string" && v.deviceName.trim() !== "" ? cutUnits(v.deviceName, MAX_DEVICE_NAME) : null,
      // Before the redesign "Confirm every command" (`confirmEveryCommand`, on by default). Every
      // save stored the whole object, so a stored value cannot tell a choice from the default:
      // as the user asked, it is not carried over and the new setting starts off.
      askBeforeRun: bool("askBeforeRun"),
      notifyMyCommands: bool("notifyMyCommands"),
      // "Wrap long lines" (`wrapLines`) went with the block cards: `longLines` starts at Auto
      // Before Phase 3 a boolean `notifyDone` (long commands, failed or not).
      notifyPolicy:
        v.notifyPolicy === "off" || v.notifyPolicy === "failures" || v.notifyPolicy === "all"
          ? v.notifyPolicy
          : typeof v.notifyDone === "boolean"
            ? v.notifyDone
              ? "all"
              : "off"
            : DEFAULT_SETTINGS.notifyPolicy,
      notifyAfterMs:
        typeof v.notifyAfterMs === "number" && NOTIFY_AFTER_CHOICES.includes(v.notifyAfterMs)
          ? v.notifyAfterMs
          : DEFAULT_SETTINGS.notifyAfterMs,
      showCommandInNotification: bool("showCommandInNotification"),
      // absent before AI limits: on
      notifyAiLimit: bool("notifyAiLimit"),
      biometricLock: bool("biometricLock"),
      authBeforeRun: bool("authBeforeRun"),
      // before the sets one list (`controlKeys`): a customised one is the Shell set now
      keySets: validKeySets(v.keySets, v.controlKeys),
      // absent before the fn row: on, as the prototype has it
      keyRowClosed: bool("keyRowClosed"),
      // Absent before ntfy: off, on ntfy.sh.
      ntfyServer:
        (typeof v.ntfyServer === "string" && normalizeNtfyServer(v.ntfyServer) === v.ntfyServer && v.ntfyServer) ||
        DEFAULT_SETTINGS.ntfyServer,
      // on only with a usable topic (else the switch would show on with nothing under it)
      ntfyEnabled: bool("ntfyEnabled") && typeof v.ntfyTopic === "string" && isNtfyTopic(v.ntfyTopic),
      ntfyTopic: typeof v.ntfyTopic === "string" && isNtfyTopic(v.ntfyTopic) ? v.ntfyTopic : null,
      // absent before the switch: on, as updates always were
      autoUpdate: bool("autoUpdate"),
      // absent before Appearance: the default
      appearance: validAppearance(v.appearance, v.appearanceVersion ?? 1),
      // absent before Settings › Text size (the zoom was kept for one run): 100%
      textZoom: typeof v.textZoom === "number" ? clampZoom(v.textZoom) : DEFAULT_SETTINGS.textZoom,
      // absent before ⋯ › Long lines: Auto
      longLines: LONG_LINES.find((m) => m === v.longLines) ?? DEFAULT_SETTINGS.longLines,
      longLinesAsked: Number.isSafeInteger(v.longLinesAsked) ? Math.max(0, v.longLinesAsked as number) % 0x7fffffff : 0,
      // absent before Settings › Haptics: on, as they always were
      haptics: bool("haptics"),
      tabsView: v.tabsView === "grid" ? "grid" : "list",
    };
  } catch {
    return DEFAULT_SETTINGS;
  }
}

export async function saveSettings(kv: KeyValueStore, settings: Settings): Promise<void> {
  await kv.set(SETTINGS_KEY, JSON.stringify({ ...settings, appearanceVersion: APPEARANCE_VERSION }));
}

// --- themes ----------------------------------------------------------------------------------

const themeEntry = (key: string) => `rift.theme.${key}`;
const LAST_THEME_KEY = "rift.theme.last";

async function loadTheme(kv: KeyValueStore, entry: string): Promise<Theme | null> {
  try {
    const raw = await kv.get(entry);
    if (raw === null) return null;
    const v: unknown = JSON.parse(raw);
    return isTheme(v) ? v : null;
  } catch {
    return null;
  }
}

/** The theme computer `key` last sent; null when none was (an older Rift) or it cannot be read. */
export const loadHostTheme = (kv: KeyValueStore, key: string) => loadTheme(kv, themeEntry(key));

export async function saveHostTheme(kv: KeyValueStore, key: string, theme: Theme): Promise<void> {
  await kv.set(themeEntry(key), JSON.stringify(theme));
}

/** The computer's theme the app last showed: what a computer without one keeps showing. */
export const loadLastTheme = (kv: KeyValueStore) => loadTheme(kv, LAST_THEME_KEY);

export async function saveLastTheme(kv: KeyValueStore, theme: Theme): Promise<void> {
  await kv.set(LAST_THEME_KEY, JSON.stringify(theme));
}

// --- what's new ------------------------------------------------------------------------------

const SEEN_RELEASE_KEY = "rift.seenRelease";

/** The release (changelog.ts releaseKey) whose notes were last shown; null on a first launch. */
export async function loadSeenRelease(kv: KeyValueStore): Promise<string | null> {
  try {
    const raw = await kv.get(SEEN_RELEASE_KEY);
    return raw !== null && /^[0-9A-Za-z.+-]{1,64}$/.test(raw) ? raw : null;
  } catch {
    return null;
  }
}

export async function saveSeenRelease(kv: KeyValueStore, key: string): Promise<void> {
  await kv.set(SEEN_RELEASE_KEY, key);
}

// --- spent pairing secrets -------------------------------------------------------------------

const SPENT_PAIRINGS_KEY = "rift.pairing.spent";
/** How many spent secrets are kept: the newest ones; a launching link is one of the last few. */
export const SPENT_PAIRINGS_MAX = 16;

/**
 * The pairing secrets this phone paired with, newest first. iOS hands the link that launched the
 * app to every JS start of that process (an update's Restart, a development reload), so a spent
 * one must be known after a restart too: it leads to the computer, not to a second pairing that
 * can only fail. The desktop's secrets are one-time: a spent one opens nothing.
 */
export async function loadSpentPairings(kv: KeyValueStore): Promise<string[]> {
  try {
    const raw = await kv.get(SPENT_PAIRINGS_KEY);
    const list: unknown = raw === null ? [] : JSON.parse(raw);
    return Array.isArray(list) ? list.filter((s): s is string => typeof s === "string" && s.length <= 128).slice(0, SPENT_PAIRINGS_MAX) : [];
  } catch {
    return [];
  }
}

export async function saveSpentPairings(kv: KeyValueStore, secrets: string[]): Promise<void> {
  await kv.set(SPENT_PAIRINGS_KEY, JSON.stringify(secrets.slice(0, SPENT_PAIRINGS_MAX)));
}

// --- last view -------------------------------------------------------------------------------

/** The host (and pane) on screen when the app last showed one; reopened on a cold start. */
export interface LastView {
  host: string;
  /** null: the host's tabs page. */
  pane: number | null;
}

const LAST_KEY = "rift.last";

export function isLastView(v: unknown): v is LastView {
  if (typeof v !== "object" || v === null) return false;
  const l = v as Record<string, unknown>;
  return (
    typeof l.host === "string" &&
    fromBase64Url(l.host)?.length === 32 &&
    (l.pane === null || (typeof l.pane === "number" && Number.isSafeInteger(l.pane) && l.pane >= 0))
  );
}

/** null when none is stored or it cannot be read (the app then opens Now). */
export async function loadLastView(kv: KeyValueStore): Promise<LastView | null> {
  try {
    const raw = await kv.get(LAST_KEY);
    if (raw === null) return null;
    const v: unknown = JSON.parse(raw);
    return isLastView(v) ? { host: v.host, pane: v.pane } : null;
  } catch {
    return null;
  }
}

export async function saveLastView(kv: KeyValueStore, view: LastView | null): Promise<void> {
  if (view === null) await kv.delete(LAST_KEY);
  else await kv.set(LAST_KEY, JSON.stringify({ host: view.host, pane: view.pane }));
}

// --- pane titles -----------------------------------------------------------------------------

const PANE_TITLES_KEY = "rift.paneTitles";

/** The tab title last seen for each pane, by `host:pane`: the header's title before the topology arrives. */
export type PaneTitles = Record<string, string>;

/** Empty when none is stored or it cannot be read; entries that are not short strings are dropped. */
export async function loadPaneTitles(kv: KeyValueStore): Promise<PaneTitles> {
  try {
    const raw = await kv.get(PANE_TITLES_KEY);
    if (raw === null) return {};
    const v: unknown = JSON.parse(raw);
    if (typeof v !== "object" || v === null || Array.isArray(v)) return {};
    return Object.fromEntries(Object.entries(v).filter((e): e is [string, string] => typeof e[1] === "string" && e[1].length <= 256));
  } catch {
    return {};
  }
}

export async function savePaneTitles(kv: KeyValueStore, titles: PaneTitles): Promise<void> {
  await kv.set(PANE_TITLES_KEY, JSON.stringify(titles));
}

// --- the last tabs ---------------------------------------------------------------------------

const LAST_TABS_KEY = "rift.lastTabs";
/** Stored for each computer at most. */
export const MAX_LAST_TABS = 200;

/** A tab as the phone keeps it for the next start: what the list needs to name and open it, never a command or output. */
export interface LastTab {
  title: string;
  panes: number[];
  /** The pane it opens. */
  active: number;
  /** A coding agent runs in it (its mark). */
  agent?: string;
  pinned?: true;
}

/** Each computer's tabs in its order, by its key. */
export type LastTabs = Record<string, LastTab[]>;

const isPaneId = (n: unknown): n is number => typeof n === "number" && Number.isSafeInteger(n) && n >= 0;

const isLastTab = (v: unknown): v is LastTab => {
  if (typeof v !== "object" || v === null) return false;
  const t = v as Record<string, unknown>;
  return typeof t.title === "string" && t.title.length <= 256 && Array.isArray(t.panes) && t.panes.length > 0 && t.panes.length <= 64 && t.panes.every(isPaneId) && isPaneId(t.active) && (t.agent === undefined || (typeof t.agent === "string" && t.agent.length <= 32));
};

/** Empty when none is stored or it cannot be read; what is not a tab is dropped. */
export async function loadLastTabs(kv: KeyValueStore): Promise<LastTabs> {
  try {
    const raw = await kv.get(LAST_TABS_KEY);
    if (raw === null) return {};
    const v: unknown = JSON.parse(raw);
    if (typeof v !== "object" || v === null || Array.isArray(v)) return {};
    const out: LastTabs = {};
    for (const [host, list] of Object.entries(v)) if (Array.isArray(list)) out[host] = list.filter(isLastTab).slice(0, MAX_LAST_TABS);
    return out;
  } catch {
    return {};
  }
}

export async function saveLastTabs(kv: KeyValueStore, tabs: LastTabs): Promise<void> {
  await kv.set(LAST_TABS_KEY, JSON.stringify(tabs));
}

// --- recent folders --------------------------------------------------------------------------

const RECENT_FOLDERS_KEY = "rift.recentFolders";

/** How many folders the phone keeps per computer (the New sheet's chips). */
export const MAX_RECENT_FOLDERS = 5;
/** A stored folder longer than this is dropped (a path, not a payload). */
const MAX_FOLDER_CHARS = 4096;

/** Per computer (its key), the folders tabs and panes were last started in from the phone, newest first. */
export type RecentFolders = Record<string, string[]>;

/** `list` with `path` put first: once, and at most MAX_RECENT_FOLDERS kept. */
export function addRecentFolder(list: readonly string[], path: string): string[] {
  return [path, ...list.filter((p) => p !== path)].slice(0, MAX_RECENT_FOLDERS);
}

const isFolder = (p: unknown): p is string => typeof p === "string" && isAbsolute(p) && p.length <= MAX_FOLDER_CHARS && !/[\n\r]/.test(p);

/** Empty when none is stored or it cannot be read; a computer's list is cleaned (absolute paths, once, capped). */
export async function loadRecentFolders(kv: KeyValueStore): Promise<RecentFolders> {
  try {
    const raw = await kv.get(RECENT_FOLDERS_KEY);
    if (raw === null) return {};
    const v: unknown = JSON.parse(raw);
    if (typeof v !== "object" || v === null || Array.isArray(v)) return {};
    const out: RecentFolders = {};
    for (const [host, list] of Object.entries(v)) {
      if (fromBase64Url(host)?.length !== 32 || !Array.isArray(list)) continue;
      const folders = [...new Set(list.filter(isFolder))].slice(0, MAX_RECENT_FOLDERS);
      if (folders.length > 0) out[host] = folders;
    }
    return out;
  } catch {
    return {};
  }
}

export async function saveRecentFolders(kv: KeyValueStore, folders: RecentFolders): Promise<void> {
  await kv.set(RECENT_FOLDERS_KEY, JSON.stringify(folders));
}

/**
 * Where a cold start opens: the last host (and pane) while that host is still paired; null
 * (Now) when it was unpaired, or nothing was open.
 */
export function restoreTarget(last: LastView | null, hosts: readonly { key: string }[]): LastView | null {
  return last && hosts.some((h) => h.key === last.host) ? last : null;
}
