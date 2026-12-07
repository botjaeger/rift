// The last screen each pane showed, kept on the phone across a launch (the UxReconnect board):
// opening a pane paints it first, dimmed with its time, until the computer's own screen comes.
// The screen itself is the Rust core's snapshot (crates/rift-mobile/src/snapshot.rs: the rows as
// text with their colours); this is where it is kept: one file a pane, at most SCREEN_MAX_BYTES
// each and SCREENS_MAX_BYTES / SCREENS_MAX in all (the oldest go first), dropped when the pane
// closes or its computer is unpaired. What comes back from a file is untrusted: anything that is
// not a screen this version wrote for that very pane is deleted, never shown. Free of React
// Native imports (tested in node); the files are modules/rift-term's (`screenFiles`).

/** The stored format; another one is ignored (and deleted). */
export const SCREEN_VERSION = 1;
/** The snapshot asked of the core for one pane, in bytes. */
export const SCREEN_MAX_BYTES = 64 * 1024;
/** Every stored screen together, in bytes (the oldest go first past it). */
export const SCREENS_MAX_BYTES = 1024 * 1024;
/** Stored screens at most. */
export const SCREENS_MAX = 24;
/** A screen stored at most this often while the pane is live. */
export const SCREEN_SAVE_EVERY_MS = 10_000;
/** The core's snapshot tag (snapshot.rs `TAG`). */
const SNAPSHOT_TAG = "RIFTSCR1 ";

export interface StoredScreen {
  host: string;
  pane: number;
  /** Epoch ms the screen was current (shown as "This is the screen from 9:38"). */
  at: number;
  /** The core's snapshot. */
  data: string;
}

/** The files (modules/rift-term `ScreenFiles`). */
export interface ScreenFileStore {
  screenList(): Promise<{ name: string; bytes: number; at: number }[]>;
  screenRead(name: string): Promise<string | null>;
  screenWrite(name: string, text: string): Promise<boolean>;
  screenDelete(name: string): Promise<void>;
}

const hex = (s: string) => Array.from(new TextEncoder().encode(s), (b) => b.toString(16).padStart(2, "0")).join("");

/** The host part of a file's name. */
const hostPart = (host: string) => `s${hex(host)}_`;

/** A pane's file name: only letters, digits and `_` (the native side refuses anything else). */
export function screenName(host: string, pane: number): string {
  return `${hostPart(host)}${pane}`;
}

export function encodeScreen(s: StoredScreen): string {
  return JSON.stringify({ v: SCREEN_VERSION, host: s.host, pane: s.pane, at: s.at, data: s.data });
}

/**
 * A stored screen read back, or null when it is not one this version wrote for `host`'s `pane`:
 * unreadable, another version, another pane, a time in the future or none, a snapshot too large
 * or not the core's.
 */
export function decodeScreen(text: string | null, host: string, pane: number, now: number): StoredScreen | null {
  // JSON spells each escape as \u001b: a snapshot of SGR runs grows up to about three times
  if (text === null || text.length > SCREEN_MAX_BYTES * 3) return null;
  let v: unknown;
  try {
    v = JSON.parse(text);
  } catch {
    return null;
  }
  if (typeof v !== "object" || v === null) return null;
  const o = v as Record<string, unknown>;
  if (o.v !== SCREEN_VERSION || o.host !== host || o.pane !== pane) return null;
  const at = o.at;
  if (typeof at !== "number" || !Number.isFinite(at) || at <= 0 || at > now + 60_000) return null;
  const data = o.data;
  if (typeof data !== "string" || !data.startsWith(SNAPSHOT_TAG) || new TextEncoder().encode(data).length > SCREEN_MAX_BYTES) return null;
  return { host, pane, at, data };
}

/** The last screens, by pane; every file operation in order, one at a time. */
export class LastScreens {
  /** What this run read or wrote, by file name: a pane opened again paints at once. */
  private cache = new Map<string, StoredScreen>();
  private chain: Promise<unknown> = Promise.resolve();

  constructor(
    private readonly files: ScreenFileStore | null,
    private readonly clock: () => number = Date.now,
  ) {}

  private queue<T>(op: (files: ScreenFileStore) => Promise<T>, none: T): Promise<T> {
    const files = this.files;
    if (!files) return Promise.resolve(none);
    const run = this.chain.then(() => op(files));
    this.chain = run.catch(() => undefined);
    return run.catch(() => none);
  }

  /** What this run already has for the pane (undefined: not read yet). */
  peek(host: string, pane: number): StoredScreen | undefined {
    return this.cache.get(screenName(host, pane));
  }

  /** The pane's stored screen, or null; one that does not check out is deleted. */
  load(host: string, pane: number): Promise<StoredScreen | null> {
    const name = screenName(host, pane);
    const held = this.cache.get(name);
    if (held) return Promise.resolve(held);
    return this.queue(async (files) => {
      const text = await files.screenRead(name);
      const s = decodeScreen(text, host, pane, this.clock());
      if (s) this.cache.set(name, s);
      else if (text !== null) await files.screenDelete(name);
      return s;
    }, null);
  }

  /** Keeps `data` (the core's snapshot) as the pane's last screen, current at `at`; then the oldest go past the caps. */
  save(host: string, pane: number, data: string, at = this.clock()): Promise<void> {
    const s: StoredScreen = { host, pane, at, data };
    // what would not come back is not kept
    if (decodeScreen(encodeScreen(s), host, pane, this.clock()) === null) return Promise.resolve();
    const name = screenName(host, pane);
    this.cache.set(name, s);
    return this.queue(async (files) => {
      if (!(await files.screenWrite(name, encodeScreen(s)))) return;
      const list = (await files.screenList()).filter((f) => f.name !== name).sort((a, b) => a.at - b.at);
      let total = list.reduce((n, f) => n + f.bytes, encodeScreen(s).length);
      let count = list.length + 1;
      for (const f of list) {
        if (total <= SCREENS_MAX_BYTES && count <= SCREENS_MAX) break;
        await files.screenDelete(f.name);
        this.cache.delete(f.name);
        total -= f.bytes;
        count -= 1;
      }
    }, undefined);
  }

  /** Drops `host`'s pane `pane` (it closed), or every pane of `host` (unpaired). */
  forget(host: string, pane?: number): Promise<void> {
    const match = (name: string) => (pane === undefined ? name.startsWith(hostPart(host)) : name === screenName(host, pane));
    for (const name of [...this.cache.keys()]) if (match(name)) this.cache.delete(name);
    return this.queue(async (files) => {
      for (const f of await files.screenList()) if (match(f.name)) await files.screenDelete(f.name);
    }, undefined);
  }

  /** Drops the screens of `host`'s panes it no longer has (closed while this phone was away). */
  keepPanes(host: string, panes: readonly number[]): Promise<void> {
    const prefix = hostPart(host);
    const live = new Set(panes.map((p) => screenName(host, p)));
    const gone = (name: string) => name.startsWith(prefix) && !live.has(name);
    for (const name of [...this.cache.keys()]) if (gone(name)) this.cache.delete(name);
    return this.queue(async (files) => {
      for (const f of await files.screenList()) if (gone(f.name)) await files.screenDelete(f.name);
    }, undefined);
  }

  /** Drops the screens of computers no longer paired. */
  keepHosts(hosts: readonly string[]): Promise<void> {
    const prefixes = hosts.map(hostPart);
    const gone = (name: string) => !prefixes.some((p) => name.startsWith(p));
    for (const name of [...this.cache.keys()]) if (gone(name)) this.cache.delete(name);
    return this.queue(async (files) => {
      for (const f of await files.screenList()) if (gone(f.name)) await files.screenDelete(f.name);
    }, undefined);
  }
}
