// Connection to one Rift remote gateway (docs/remote-protocol.md). The Rust core
// (crates/rift-mobile, modules/rift-term/connection.ts) owns the socket, the Noise handshake, the
// paths (LAN addresses, then the relay), reconnecting with backoff, pings and the idle timeout,
// key pinning, and the followed pane's byte stream, which goes straight into an attached terminal
// view. This class keeps what the screens need on top of it: the subscribed pane's blocks (resume
// by `seq`, gap detection), requests that wait for their answer (output, chip menus, completions),
// input pacing, image uploads, and what the Connection speed page shows.

import type { ConnConfig, ConnEvent } from "../../modules/rift-term/connection";
import { fromBase64Url, toBase64Url } from "../noise/bytes";
import type { KeyPair, RandomBytes } from "../noise/noise";
import { holdsTall } from "../paneView";
import { findPane } from "../topology";
import type { Endpoint } from "./relay";
import { SpeedMeter } from "./speed";
import {
  MAX_CLIENT_MESSAGE_BYTES,
  MAX_UPLOAD_MESSAGE_BYTES,
  decodeServer,
  utf8Length,
  type AckMsg,
  type AiLimitAlertMsg,
  type AiLimitsMsg,
  type AiLimitsRequestMsg,
  type ClientHello,
  type ClientMsg,
  type DoneMsg,
  type ErrorMsg,
  type GatewayHello,
  type OlderMsg,
  type CloseKind,
  type MoveKind,
  type OpenKind,
  type OutputMsg,
  type OwnerMsg,
  type ChipAnswerMsg,
  type ChipDetailKind,
  type ChipMsg,
  type ChipRequestMsg,
  type ChipDetailRequestMsg,
  type CompleteMsg,
  type CompleteRequestMsg,
  type DiffMsg,
  type DiffRequestMsg,
  type ServerMsg,
  type SnapshotMsg,
  type StreamEndMsg,
  type Theme,
  type TopologyMsg,
  type UpdateMsg,
  type UsageMsg,
  type UsageRequestMsg,
  type ViewMsg,
  type WelcomeMsg,
} from "./types";

/** The keep-alive ping's interval (the core pings; the tunnel's own connection pings alike). */
export const PING_INTERVAL_MS = 15_000;
/** The gateway drops a client silent for 45 s; the client gives up on a silent gateway alike. */
export const IDLE_TIMEOUT_MS = 45_000;
/** From opening the socket to a finished handshake (the tunnel's connection). */
export const HANDSHAKE_TIMEOUT_MS = 8_000;
/** Reconnect rounds after a failed one, before the core stops and waits for the user. */
export const MAX_RETRIES = 5;
/**
 * `keys` and `text` messages per second per connection: the gateway's KEYS_RATE (20 within any
 * second; `text` counts against it). Sends past it wait in order, never dropped.
 */
export const INPUT_RATE = 20;
/** The window the client counts INPUT_RATE in: a second plus a margin for network jitter. */
export const INPUT_WINDOW_MS = 1_100;

/** The subset of the WebSocket API the tunnel's connection uses (the React Native global, or a fake). */
export interface SocketLike {
  binaryType?: string;
  onopen: ((ev: unknown) => void) | null;
  onmessage: ((ev: { data: unknown }) => void) | null;
  onerror: ((ev: unknown) => void) | null;
  onclose: ((ev: unknown) => void) | null;
  send(data: ArrayBuffer): void;
  close(code?: number, reason?: string): void;
}

export type SocketFactory = (url: string) => SocketLike;

/** `offline`: the device has no network; nothing is tried until it returns. */
export type ConnStatus = "idle" | "connecting" | "open" | "closed" | "failed" | "offline";

/** Why a client stopped for good (status `failed`). */
export type Failure =
  /** The gateway refused this device (revoked, or a spent/expired pairing secret). */
  | "auth"
  /** The relay, or every path of a round, answered with another key than the pinned one. */
  | "key_mismatch"
  /** The gateway speaks another protocol version. */
  | "version"
  /** No address answered (only when retrying is off, i.e. pairing). */
  | "unreachable"
  /** [MAX_RETRIES] reconnect rounds in a row found no answer, or the user cancelled the retrying. */
  | "gave_up"
  /** Rift quit on the computer (its gateway said `closing` with `quit`, then went away). */
  | "host_quit"
  /** Rift runs on the computer, but its remote access was turned off (`closing` with `remote_off`). */
  | "remote_off";

/** `trying`: connecting now; `failed`: this path ended the last round without a welcome. */
export type PathState = "idle" | "trying" | "ok" | "failed";

/** What is known of one path (a LAN address, the relay), for the Connection sheet. */
export interface PathStatus {
  path: Endpoint;
  state: PathState;
  /** `failed`: the error that ended the attempt (a socket error, the relay's close reason). */
  error: string | null;
  /** `failed`: how long the attempt waited, in ms. */
  waitedMs: number | null;
  /** `ok`: the round trip of the last ping, in ms (null until one has been answered). */
  latencyMs: number | null;
  /** A socket to it opened in the last attempt (the relay answered, whatever its gateway did). */
  reached: boolean;
}

/** The `error` of an attempt whose handshake timer ran out (the paths' "No answer" notes match on it). */
export const NO_ANSWER = "no answer from the computer";

/** The connection as the core reports it (its `state` event). */
export interface ConnState {
  status: ConnStatus;
  /** Reconnect rounds since the last successful welcome. */
  attempt: number;
  /** Milliseconds until the next attempt while `closed` and retrying, else null. */
  retryInMs: number | null;
  /** Last error the gateway or the socket reported, for display. */
  error: string | null;
  failure: Failure | null;
  /** The address (or relay URL) of the current or last connection attempt. */
  address: string | null;
  /** The path of the current or last connection attempt: a LAN address or the relay. */
  path: Endpoint | null;
  /** Every path in trying order, with how its last attempt went. */
  paths: PathStatus[];
  /** Epoch ms the current stretch of connecting (or of being cut off) began; null while open. */
  since: number | null;
  /** Epoch ms of the next attempt while `closed` and retrying, else null. */
  retryAt: number | null;
  /** The gateway said it is about to stop (`closing`): why, about when it is back, and when it said so. */
  closing: { reason: "quit" | "update" | "remote_off"; backInS: number | null; at: number } | null;
}

/** The core's connection (modules/rift-term/connection.ts `Connection`), or a test's fake. */
export interface CoreConn {
  start(): void;
  stop(): void;
  suspend(offline: boolean): void;
  restart(lanFirst: boolean): void;
  reconnectNow(): void;
  /** The app came back: an open connection that does not answer within 2 s is replaced at once. */
  check(): void;
  giveUp(): void;
  probe(): void;
  setProbing(on: boolean): void;
  /** A ClientMsg; false when not open, too large, or one the core owns. */
  send(msg: object): boolean;
  follow(pane: number | null): void;
  /** The pane whose full-screen program may be held tall on the computer, or null. */
  tallOk(pane: number | null): void;
  attach(pane: number, viewTag: number): Promise<boolean>;
  detach(pane: number): Promise<void>;
  close(): void;
}

/** Makes a core connection: the native one in the app, a fake in the tests. Throws on a bad config. */
export type CoreFactory = (config: ConnConfig, onEvent: (e: ConnEvent) => void) => CoreConn;

export interface ClientEvents {
  onState?(state: ConnState): void;
  onGatewayHello?(hello: GatewayHello): void;
  onWelcome?(msg: WelcomeMsg): void;
  onTopology?(msg: TopologyMsg): void;
  /** A snapshot or an in-order update for the subscribed pane, ready to apply. */
  onPane?(msg: SnapshotMsg | UpdateMsg | OlderMsg): void;
  onAck?(msg: AckMsg): void;
  onDone?(msg: DoneMsg): void;
  /** A limit of an AI account is nearly reached (feature `ai-limits`). */
  onAiLimitAlert?(msg: AiLimitAlertMsg): void;
  /** A program on the computer copied this (feature `clipboard`). */
  onClipboard?(text: string): void;
  /** The desktop's theme changed (feature `theme`); the welcome carries the first one. */
  onTheme?(theme: Theme): void;
  onError?(msg: ErrorMsg): void;
  /** The followed pane's byte stream ended (`gone`, `stopped`, `denied`). */
  onStreamEnd?(msg: StreamEndMsg): void;
  /** Who has the followed pane's full-screen program (feature `owner`). */
  onOwner?(msg: OwnerMsg): void;
  /** How the agent view of a pane stands (feature `views`): the answer to `view`, or a change by itself. */
  onView?(msg: ViewMsg): void;
  /** The computer answered a ping: the connection is alive. */
  onPong?(): void;
  /** The gateway has no byte stream (an older Rift): its screens cannot be shown. */
  onStreamUnsupported?(): void;
}

/** An `output` request that has not been answered by then fails with `timeout`. */
export const OUTPUT_TIMEOUT_MS = 10_000;

export type OutputResult = { ok: true; msg: OutputMsg } | { ok: false; code: string; message: string };

/** The answer to a chip request (`dirs` / `branches` / `changes` / `diff`), or why there is none. */
export type ChipResult<M> = { ok: true; msg: M } | { ok: false; code: string; message: string };

export interface ClientOptions {
  /** `host:port` addresses, tried in order. */
  addresses: string[];
  /** The gateway's relay (normalized URL), tried after the addresses; null or absent: none. */
  relay?: string | null;
  /** Start at the relay: it was the last path that worked. */
  preferRelay?: boolean;
  /** This device's static key pair. */
  identity: KeyPair;
  /** The gateway static key pinned at pairing. */
  gatewayKey: Uint8Array;
  /** Handshake message 3 payload, without `v`. */
  hello: () => Omit<ClientHello, "v">;
  events: ClientEvents;
  core: CoreFactory;
  /** For the tunnel's own connection (src/tunnel): its handshake's randomness and its socket. */
  randomBytes: RandomBytes;
  socket?: SocketFactory;
  /** false: one pass over the paths, then fail with `unreachable` (pairing). Default true. */
  retry?: boolean;
}

/** [RiftClient.tunnelTarget]: how a tunnel connection reaches the session's computer. */
export interface TunnelTarget {
  path: Endpoint;
  identity: KeyPair;
  gatewayKey: Uint8Array;
  hello: () => Omit<ClientHello, "v">;
  randomBytes: RandomBytes;
  socket: SocketFactory;
}

/** `host:port` → WebSocket URL (IPv6 hosts keep their brackets). */
export function wsUrl(address: string): string {
  return `ws://${address}`;
}

const defaultSocket: SocketFactory = (url) => new WebSocket(url) as unknown as SocketLike;

/** The largest input message of its kind: a `paste` and a `say` may pass the usual limit, as an `upload` chunk does. */
const inputLimit = (msg: ClientMsg) => (msg.t === "paste" || msg.t === "say" ? MAX_UPLOAD_MESSAGE_BYTES : MAX_CLIENT_MESSAGE_BYTES);

const initialState: ConnState = {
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

export class RiftClient {
  private readonly core: CoreConn;
  private readonly identity: KeyPair;
  private readonly gatewayKey: Uint8Array;
  private readonly hello: () => Omit<ClientHello, "v">;
  private readonly events: ClientEvents;
  private readonly randomBytes: RandomBytes;
  private readonly makeSocket: SocketFactory;
  private state: ConnState = initialState;
  private authed = false;
  private answeredBy: Uint8Array | null = null;
  private lan: string[];
  private preferred: Endpoint;
  private preferredLan: string;
  private idN = 0;
  /** What this connection measures (the Connection speed page). */
  readonly meter = new SpeedMeter();

  private pane: number | null = null;
  /** The pane whose bytes stream into an attached view (feature `stream`), or null. */
  private streamed: number | null = null;
  /** The last topology's windows: what runs in the streamed pane. */
  private windows: TopologyMsg["windows"] = [];
  /** The pane the core was last told may be held tall (`holdsTall`), or null. */
  private tallPane: number | null = null;
  /** Last `seq` applied for `pane`; null until a snapshot arrives. */
  private lastSeq: number | null = null;
  /** A re-subscribe for a gap is in flight; further gaps wait for it. */
  private resyncing = false;
  /** When the last INPUT_RATE `keys` / `text` messages went out (epoch ms). */
  private inputTimes: number[] = [];
  /** `keys` / `text` messages waiting for the rate, in order. */
  private inputQueue: ClientMsg[] = [];
  private inputTimer: ReturnType<typeof setTimeout> | null = null;
  /** An image's `upload` chunks going out, one per turn of the event loop. */
  private uploadTimer: ReturnType<typeof setTimeout> | null = null;
  private uploadId: string | null = null;
  /** Chip requests waiting for their answer, by id: what fits the request, and who waits. */
  private readonly chipAsks = new Map<
    string,
    { fits: (m: ChipAnswerMsg) => boolean; resolve: (r: ChipResult<ChipAnswerMsg>) => void; timer: ReturnType<typeof setTimeout> }
  >();
  /** `output` requests waiting for their answer, by id, with what was asked. */
  private readonly outputs = new Map<
    string,
    {
      resolve: (r: OutputResult) => void;
      timer: ReturnType<typeof setTimeout>;
      pane: number;
      block: number;
      from: number;
      limit: number;
    }
  >();

  /** Throws when there is no address or the core refuses the config (a bad key). */
  constructor(opts: ClientOptions) {
    if (opts.addresses.length === 0) throw new Error("no gateway address");
    this.identity = opts.identity;
    this.gatewayKey = opts.gatewayKey;
    this.hello = opts.hello;
    this.events = opts.events;
    this.randomBytes = opts.randomBytes;
    this.makeSocket = opts.socket ?? defaultSocket;
    this.lan = [...opts.addresses];
    this.preferredLan = opts.addresses[0]!;
    this.preferred =
      opts.preferRelay && opts.relay ? { kind: "relay", url: opts.relay } : { kind: "lan", address: opts.addresses[0]! };
    this.core = opts.core(
      {
        addresses: opts.addresses,
        relay: opts.relay ?? null,
        preferRelay: !!opts.preferRelay,
        identity: toBase64Url(opts.identity.privateKey),
        gatewayKey: toBase64Url(opts.gatewayKey),
        hello: this.hello(),
        retry: opts.retry ?? true,
      },
      (e) => this.onEvent(e),
    );
  }

  /**
   * What a tunnel connection (src/tunnel) needs to reach the same computer the same way: the
   * path this session is on and the keys. Null while the session is not connected.
   */
  tunnelTarget(): TunnelTarget | null {
    const path = this.state.path;
    if (!this.authed || this.state.status !== "open" || !path) return null;
    return {
      path,
      identity: this.identity,
      gatewayKey: this.gatewayKey,
      hello: this.hello,
      randomBytes: this.randomBytes,
      socket: this.makeSocket,
    };
  }

  get connState(): ConnState {
    return this.state;
  }

  get subscribedPane(): number | null {
    return this.pane;
  }

  get appliedSeq(): number | null {
    return this.lastSeq;
  }

  /**
   * Who answered in place of the paired computer, proven (it holds that key), since this client
   * started; null when none did. The same key as another paired computer's: this pairing is an
   * old one of a computer paired again.
   */
  get answeredByKey(): Uint8Array | null {
    return this.answeredBy;
  }

  /** The LAN address that last reached `welcome` (the first address until one has). */
  get preferredAddress(): string {
    return this.preferredLan;
  }

  /** The path that last reached `welcome`, where the next round starts. */
  get preferredPath(): Endpoint {
    return this.preferred;
  }

  /** Every LAN address in trying order (the pairing link's and what welcomes named since). */
  get lanAddresses(): string[] {
    return this.lan;
  }

  get isOpen(): boolean {
    return this.authed;
  }

  start(): void {
    this.core.start();
  }

  /** Closes the socket and stops reconnecting. */
  stop(): void {
    this.core.stop();
    this.dropped();
  }

  /** Stops for good and frees the core's connection; the client is unusable after. */
  close(): void {
    this.dropped();
    this.core.close();
  }

  /**
   * Closes the socket and stops reconnecting until `restart`: `offline` while the device has no
   * network, `closed` otherwise (the app is in the background). A `failed` state is kept.
   */
  suspend(status: "closed" | "offline"): void {
    this.core.suspend(status === "offline");
    this.dropped();
  }

  /** Stops retrying now (the user cancelled): the client ends as `failed` with `gave_up`. */
  giveUp(): void {
    this.core.giveUp();
  }

  /** While waiting to retry, tries again now with the backoff reset (the app came to the foreground). */
  reconnectNow(): void {
    this.core.reconnectNow();
  }

  /** The app came to the foreground: an open connection that does not answer soon is replaced. */
  check(): void {
    this.core.check();
  }

  /**
   * Drops the current socket, open or not, and connects again at once with the backoff reset (the
   * network changed). `lanFirst` starts at the first LAN address instead of the last path that
   * worked. A client that failed with auth or version stays failed.
   */
  restart(opts: { lanFirst?: boolean } = {}): void {
    this.core.restart(!!opts.lanFirst);
  }

  /** One more round for a client that stopped because nothing answered. */
  probe(): void {
    this.core.probe();
  }

  /** Pings every second while `on` (the Connection speed page is open). */
  setProbing(on: boolean): void {
    this.core.setProbing(on);
  }

  // --- the subscribed pane ---------------------------------------------------------------------

  /** Follows `pane` (replacing the previous subscription). Resumes when it is the same pane. */
  subscribe(pane: number): void {
    if (this.pane !== pane) {
      this.pane = pane;
      this.lastSeq = null;
    }
    this.resyncing = false;
    this.sendSubscribe();
  }

  unsubscribe(): void {
    this.pane = null;
    this.lastSeq = null;
    this.resyncing = false;
    if (this.authed) this.core.send({ t: "unsubscribe" });
  }

  /**
   * Streams `pane`'s bytes into the view attached to it (feature `stream`), or stops with null.
   * The core asks again after every reconnect, resuming where the view's terminal is.
   */
  stream(pane: number | null): void {
    this.streamed = pane;
    this.syncTall();
    this.core.follow(pane);
  }

  /**
   * Tells the core whether the streamed pane's full-screen program may be held tall (a coding
   * agent's or a pager's document, scrolled here); any other program (vim, htop) gets the phone's
   * rows. Follows the program as the topology changes.
   */
  private syncTall(): void {
    const loc = this.streamed === null ? null : findPane(this.windows, this.streamed);
    const want = loc && holdsTall(loc.pane) ? loc.pane.id : null;
    if (want === this.tallPane) return;
    this.tallPane = want;
    this.core.tallOk(want);
  }

  get streamedPane(): number | null {
    return this.streamed;
  }

  /** The pane's bytes go into the terminal view with this tag (findNodeHandle). */
  attach(pane: number, viewTag: number): Promise<boolean> {
    return this.core.attach(pane, viewTag);
  }

  detach(pane: number): Promise<void> {
    return this.core.detach(pane);
  }

  private sendSubscribe(): void {
    if (this.pane === null || !this.authed) return;
    this.core.send({ t: "subscribe", pane: this.pane, after: this.lastSeq });
  }

  // --- input -----------------------------------------------------------------------------------

  /**
   * Types printable text into the pane's program; returns the `ack` id, or null when not sent.
   * Paced with `keys` (INPUT_RATE): it may go out a moment later.
   */
  text(pane: number, text: string): string | null {
    if (!this.authed) return null;
    const id = `x${++this.idN}`;
    return this.sendInput({ t: "text", id, pane, text }) ? id : null;
  }

  /** A click at a cell of the pane's screen; returns the `ack` id, or null when not sent. Paced with `keys`. */
  mouse(pane: number, col: number, row: number): string | null {
    if (!this.authed) return null;
    const id = `x${++this.idN}`;
    return this.sendInput({ t: "mouse", id, pane, col, row }) ? id : null;
  }

  /**
   * Pastes text into the pane's program as one paste (feature `paste`); returns the `ack` id, or
   * null when not sent. Paced with `keys`, in order with them.
   */
  paste(pane: number, text: string): string | null {
    if (!this.authed) return null;
    const id = `x${++this.idN}`;
    return this.sendInput({ t: "paste", id, pane, text }) ? id : null;
  }

  /**
   * Opens the agent view of `pane` at this phone's size, or gives an open one a new size (feature
   * `views`); false when not connected. No id: a `view` answers it (`onView`), or an `error` `rate`.
   */
  view(pane: number, size: { cols: number; rows: number }): boolean {
    return this.authed && this.core.send({ t: "view", pane, cols: size.cols, rows: size.rows });
  }

  /** Closes the agent view of `pane`; false when not connected. */
  unview(pane: number): boolean {
    return this.authed && this.core.send({ t: "unview", pane });
  }

  /**
   * One message for the coding agent in `pane` (feature `views`): the computer types and sends it, and
   * keeps the draft it has. Returns the `ack` id, or null when not sent. Paced with `keys`.
   */
  say(pane: number, text: string): string | null {
    if (!this.authed) return null;
    const id = `x${++this.idN}`;
    return this.sendInput({ t: "say", id, pane, text }) ? id : null;
  }

  /**
   * Sizes the pane's program to `cols` x `rows` (null: release); returns the `ack` id, or null
   * when not connected. Not paced: it is a state, re-sent while held (feature `fit`).
   */
  fit(pane: number, size: { cols: number; rows: number } | null): string | null {
    if (!this.authed) return null;
    const id = `f${++this.idN}`;
    return this.core.send({ t: "fit", id, pane, cols: size?.cols ?? null, rows: size?.rows ?? null }) ? id : null;
  }

  /**
   * Takes the pane's full-screen program for this phone (feature `owner`); false when not
   * connected. No `ack`: the `owner` that follows says it.
   */
  take(pane: number): boolean {
    return this.authed && this.core.send({ t: "take", pane });
  }

  /**
   * Scrolls the pane as the desktop's wheel would, `lines` up (negative: down; feature `scroll`);
   * returns the `ack` id, or null when not connected. The terminal view paces its wheel steps.
   */
  scroll(pane: number, lines: number): string | null {
    if (!this.authed) return null;
    const id = `s${++this.idN}`;
    if (!this.core.send({ t: "scroll", id, pane, lines })) return null;
    this.meter.input(Date.now());
    return id;
  }

  /**
   * Sends an image's `upload` chunks, which `chunks` builds for the request id it is given
   * (upload.ts `uploadChunks`), in order; returns that id, which the `ack` carries, or null when
   * not connected or the first chunk could not be sent. The first goes at once, the rest one per
   * turn of the event loop (the core queues them and keeps the connection alive until the ack).
   * One image at a time: a new one replaces what is left of the last.
   */
  upload(chunks: (id: string) => ClientMsg[]): string | null {
    if (!this.authed) return null;
    const id = `u${++this.idN}`;
    const msgs = chunks(id);
    if (msgs.length === 0) return null;
    this.stopUpload();
    if (!this.core.send(msgs[0]!)) return null;
    this.uploadId = id;
    const next = (i: number) => {
      this.uploadTimer = null;
      if (!this.authed || this.uploadId !== id || i >= msgs.length) return;
      // a failed send is a closing connection: its state change follows
      if (!this.core.send(msgs[i]!)) return;
      this.uploadTimer = setTimeout(() => next(i + 1), 0);
    };
    this.uploadTimer = setTimeout(() => next(1), 0);
    return id;
  }

  /** Pastes a held upload into the pane's program; returns the request id, or null when not connected. */
  attachHeld(pane: number, file: string): string | null {
    if (!this.authed) return null;
    const id = `a${++this.idN}`;
    return this.core.send({ t: "attach", id, pane, file }) ? id : null;
  }

  /** Deletes a held upload; returns the request id, or null when not connected. */
  dropHeld(file: string): string | null {
    if (!this.authed) return null;
    const id = `d${++this.idN}`;
    return this.core.send({ t: "drop", id, file }) ? id : null;
  }

  private stopUpload(): void {
    if (this.uploadTimer) clearTimeout(this.uploadTimer);
    this.uploadTimer = null;
    this.uploadId = null;
  }

  /**
   * Milliseconds until a `keys` / `text` message would go out (0: at once). Input that can wait
   * (the terminal view's) waits for this, merging what is typed meanwhile.
   */
  get inputDelayMs(): number {
    const wait = this.inputWait();
    return this.inputQueue.length > 0 ? Math.max(1, wait) : wait;
  }

  private inputWait(): number {
    const now = Date.now();
    while (this.inputTimes.length > 0 && now - this.inputTimes[0]! >= INPUT_WINDOW_MS) this.inputTimes.shift();
    return this.inputTimes.length < INPUT_RATE ? 0 : this.inputTimes[0]! + INPUT_WINDOW_MS - now;
  }

  /** Queues a `keys` / `text` message and sends what the rate allows; false when it cannot be sent. */
  private sendInput(msg: ClientMsg): boolean {
    if (!this.authed || utf8Length(JSON.stringify(msg)) > inputLimit(msg)) return false;
    this.meter.input(Date.now());
    this.inputQueue.push(msg);
    this.drainInput();
    return true;
  }

  private drainInput(): void {
    while (this.inputQueue.length > 0) {
      const wait = this.inputWait();
      if (wait > 0) {
        this.inputTimer ??= setTimeout(() => {
          this.inputTimer = null;
          this.drainInput();
        }, wait);
        return;
      }
      this.inputTimes.push(Date.now());
      const msg = this.inputQueue.shift()!;
      if (!this.core.send(msg) && msg.t === "say") this.refuseSay(msg.id);
    }
  }

  /** The core did not take a `say` (its size limit): answered as refused, after the caller has its id. No answer would come. */
  private refuseSay(id: string): void {
    setTimeout(() => {
      if (this.authed) this.events.onAck?.({ t: "ack", id, ok: false, error: "too_large" });
    }, 0);
  }

  // --- requests with an answer -----------------------------------------------------------------

  /**
   * Asks for `limit` lines of a block's output from line `from` on. Resolves with the answer,
   * or with `no_block` / `no_pane` / `rate` (the gateway's `ack`), `timeout`, or
   * `disconnected` (not connected, or the connection dropped before the answer).
   */
  output(pane: number, block: number, from: number, limit: number): Promise<OutputResult> {
    const id = this.authed ? `o${++this.idN}` : null;
    if (id === null || !this.core.send({ t: "output", id, pane, block, from, limit })) {
      return Promise.resolve({ ok: false, code: "disconnected", message: "not connected" });
    }
    return new Promise((resolve) => {
      const timer = setTimeout(() => {
        this.outputs.delete(id);
        resolve({ ok: false, code: "timeout", message: "no answer" });
      }, OUTPUT_TIMEOUT_MS);
      this.outputs.set(id, { resolve, timer, pane, block, from, limit });
    });
  }

  /**
   * A prompt chip's menu of `pane` (feature `chips`): resolves with the answer, or with the
   * gateway's refusal (`no_pane`, `rate`), `timeout`, `disconnected` or `bad_data` (an answer
   * of another kind or pane).
   */
  chipMenu<T extends "dirs" | "branches" | "changes">(
    pane: number,
    t: T,
    /** `dirs` only (feature `dirs_path`): another folder to list. */
    path?: string,
  ): Promise<ChipResult<Extract<ChipAnswerMsg, { t: T }>>> {
    return this.askChip({ t, id: "", pane, ...(path !== undefined ? { path } : {}) }, (m) => m.t === t && m.pane === pane) as Promise<
      ChipResult<Extract<ChipAnswerMsg, { t: T }>>
    >;
  }

  /**
   * What a pull request, interpreter, Docker or Time on tab chip opens (feature `prompt_chips`):
   * resolves like `chipMenu`.
   */
  chipDetail<K extends ChipDetailKind>(pane: number, kind: K): Promise<ChipResult<Extract<ChipMsg, { kind: K }>>> {
    return this.askChip(
      { t: "chip", id: "", pane, kind },
      (m) => m.t === "chip" && m.pane === pane && m.kind === kind,
    ) as Promise<ChipResult<Extract<ChipMsg, { kind: K }>>>;
  }

  /** What every pane uses now (feature `usage`): resolves like `chipMenu`. */
  usage(): Promise<ChipResult<UsageMsg>> {
    return this.askChip({ t: "usage", id: "" }, (m) => m.t === "usage") as Promise<ChipResult<UsageMsg>>;
  }

  /** The limits of the computer's AI accounts (feature `ai-limits`): resolves like `chipMenu`. */
  aiLimits(): Promise<ChipResult<AiLimitsMsg>> {
    return this.askChip({ t: "ai_limits", id: "" }, (m) => m.t === "ai_limits") as Promise<ChipResult<AiLimitsMsg>>;
  }

  /** Restarts the pane's tab clock (feature `prompt_chips`); returns the `ack` id, or null when not connected. */
  resetElapsed(pane: number): string | null {
    if (!this.authed) return null;
    const id = `e${++this.idN}`;
    return this.core.send({ t: "reset_elapsed", id, pane }) ? id : null;
  }

  /** One changed file's diff (`no_block` when it is no longer a change). */
  diff(pane: number, path: string, staged: boolean): Promise<ChipResult<DiffMsg>> {
    return this.askChip(
      { t: "diff", id: "", pane, path, staged },
      (m) => m.t === "diff" && m.pane === pane && m.path === path && m.staged === staged,
    ) as Promise<ChipResult<DiffMsg>>;
  }

  /**
   * Completions and history for `line` with the cursor at JS index `cursor` (feature
   * `complete`); the wire cursor is the UTF-8 byte offset of that index.
   */
  complete(pane: number, line: string, cursor: number = line.length): Promise<ChipResult<CompleteMsg>> {
    const at = utf8Length(line.slice(0, Math.max(0, Math.min(cursor, line.length))));
    return this.askChip(
      { t: "complete", id: "", pane, line, cursor: at },
      (m) => m.t === "complete" && m.pane === pane,
    ) as Promise<ChipResult<CompleteMsg>>;
  }

  private askChip(
    req: ChipRequestMsg | ChipDetailRequestMsg | DiffRequestMsg | CompleteRequestMsg | UsageRequestMsg | AiLimitsRequestMsg,
    fits: (m: ChipAnswerMsg) => boolean,
  ): Promise<ChipResult<ChipAnswerMsg>> {
    const id = this.authed ? `c${++this.idN}` : null;
    if (id === null || !this.core.send({ ...req, id })) {
      return Promise.resolve({ ok: false, code: "disconnected", message: "not connected" });
    }
    return new Promise((resolve) => {
      const timer = setTimeout(() => {
        this.chipAsks.delete(id);
        resolve({ ok: false, code: "timeout", message: "no answer" });
      }, OUTPUT_TIMEOUT_MS);
      this.chipAsks.set(id, { fits, resolve, timer });
    });
  }

  private settleChip(id: string, r: ChipResult<ChipAnswerMsg> | ChipAnswerMsg): boolean {
    const p = this.chipAsks.get(id);
    if (!p) return false;
    this.chipAsks.delete(id);
    clearTimeout(p.timer);
    if ("t" in r)
      p.resolve(p.fits(r) ? { ok: true, msg: r } : { ok: false, code: "bad_data", message: "The computer's answer did not fit the request." });
    else p.resolve(r);
    return true;
  }

  private settleOutput(id: string, r: OutputResult): boolean {
    const p = this.outputs.get(id);
    if (!p) return false;
    this.outputs.delete(id);
    clearTimeout(p.timer);
    p.resolve(r);
    return true;
  }

  // --- commands --------------------------------------------------------------------------------

  /** Submits a command line; returns the `ack` id, or null when not connected or not sendable. */
  run(pane: number, command: string): string | null {
    if (!this.authed) return null;
    const id = `r${++this.idN}`;
    if (!this.core.send({ t: "run", id, pane, command })) return null;
    this.meter.input(Date.now());
    return id;
  }

  /**
   * Sends keys to a pane; returns the `ack` id, or null when not connected or not sendable.
   * Paced (INPUT_RATE): it may go out a moment later.
   */
  keys(pane: number, keys: string[]): string | null {
    if (!this.authed) return null;
    const id = `k${++this.idN}`;
    return this.sendInput({ t: "keys", id, pane, keys }) ? id : null;
  }

  /** Starts a shell while no Rift window is open (feature `start`); the `ack` id, or null when not connected. */
  startShell(): string | null {
    if (!this.authed) return null;
    const id = `n${++this.idN}`;
    return this.core.send({ t: "start", id }) ? id : null;
  }

  /**
   * Opens a new tab or split next to a pane (feature `open`), in `cwd` when given (feature
   * `open_cwd`); returns the `ack` id, or null when not connected.
   */
  openShell(pane: number, kind: OpenKind, cwd?: string): string | null {
    if (!this.authed) return null;
    const id = `n${++this.idN}`;
    return this.core.send(cwd === undefined ? { t: "open", id, pane, kind } : { t: "open", id, pane, kind, cwd }) ? id : null;
  }

  /** Closes a pane or its whole tab (feature `close`); returns the `ack` id, or null when not connected. */
  closeShell(pane: number, kind: CloseKind): string | null {
    if (!this.authed) return null;
    const id = `n${++this.idN}`;
    return this.core.send({ t: "close", id, pane, kind }) ? id : null;
  }

  /** Restarts an ended pane's program, or reconnects to its shell (feature `restart`); returns the `ack` id, or null when not connected. */
  restartShell(pane: number): string | null {
    if (!this.authed) return null;
    const id = `n${++this.idN}`;
    return this.core.send({ t: "restart", id, pane }) ? id : null;
  }

  /** Moves a pane's tab, or the pane, to position `to` (feature `move`); returns the `ack` id, or null when not connected. */
  moveShell(pane: number, kind: MoveKind, to: number): string | null {
    if (!this.authed) return null;
    const id = `n${++this.idN}`;
    return this.core.send({ t: "move", id, pane, kind, to }) ? id : null;
  }

  /**
   * Registers (or with neither a token nor an ntfy URL stops) alerts while the app is closed; false
   * when not connected. `ntfy` undefined leaves the field out (a gateway without `push_ntfy`).
   */
  setPush(reg: {
    token: string | null;
    ntfy?: string | null;
    longMs: number | null;
    showCommand: boolean;
    failuresOnly: boolean;
    /** Only true, and only to a gateway with `ai-limits`. */
    aiLimits?: true;
  }): boolean {
    return (
      this.authed &&
      this.core.send({
        t: "push",
        token: reg.token,
        ...(reg.ntfy !== undefined ? { ntfy: reg.ntfy } : {}),
        long_ms: reg.longMs,
        show_command: reg.showCommand,
        failures_only: reg.failuresOnly,
        ...(reg.aiLimits ? { ai_limits: true as const } : {}),
      })
    );
  }

  /** Tells the gateway whether the app is on screen (`push_ntfy` gateways only); false when not connected. */
  setVisible(on: boolean): boolean {
    return this.authed && this.core.send({ t: "visible", on });
  }

  /** Asks for an alert when the next command in `pane` finishes; false when not connected. */
  notify(pane: number, off = false): boolean {
    return this.authed && this.core.send(off ? { t: "notify", pane, off: true } : { t: "notify", pane });
  }

  /** Asks the gateway to remove this device; it then closes the connection. */
  forget(): boolean {
    return this.authed && this.core.send({ t: "forget" });
  }

  // --- what the core reports -------------------------------------------------------------------

  private onEvent(e: ConnEvent): void {
    switch (e.e) {
      case "state": {
        const state = e.state as ConnState;
        this.answeredBy = e.answeredBy ? fromBase64Url(e.answeredBy) : null;
        if (e.lanAddresses.length > 0) this.lan = e.lanAddresses;
        if (e.preferredPath) this.preferred = e.preferredPath;
        if (e.preferredAddress) this.preferredLan = e.preferredAddress;
        // not open: the requests on the old socket never get their answer
        if (state.status !== "open" && this.authed) this.dropped();
        this.state = state;
        this.events.onState?.(state);
        return;
      }
      case "hello":
        this.events.onGatewayHello?.(e.hello as GatewayHello);
        return;
      case "msg": {
        const msg = decodeServer(e.msg);
        if (msg) this.handle(msg);
        return;
      }
      case "stream_unsupported":
        this.events.onStreamUnsupported?.();
        return;
      case "echo":
        this.meter.echoed(e.what, e.ms);
        return;
      case "pong":
        this.meter.pong(e.ms);
        this.events.onPong?.();
        return;
      case "traffic":
        this.meter.traffic(e.in, e.out, e.frames);
        return;
    }
  }

  private handle(msg: ServerMsg): void {
    switch (msg.t) {
      case "welcome":
        this.authed = true;
        // a new connection's numbers start over
        this.meter.reset(Date.now());
        // the pane first: what is on screen comes back before anything else is sent
        if (this.pane !== null) this.sendSubscribe();
        this.events.onWelcome?.(msg);
        return;
      case "topology":
        this.windows = msg.windows;
        this.syncTall();
        this.events.onTopology?.(msg);
        return;
      case "snapshot":
        if (msg.pane !== this.pane) return;
        this.lastSeq = msg.seq;
        this.resyncing = false;
        this.events.onPane?.(msg);
        return;
      case "update":
        this.onUpdate(msg);
        return;
      case "older":
        if (msg.pane === this.pane) this.events.onPane?.(msg);
        return;
      case "ack":
        // an image's answer (its last chunk, or a refusal part-way): nothing more of it goes out
        if (this.uploadId === msg.id) this.stopUpload();
        // an `output` request is refused with an `ack` carrying its id
        if (!msg.ok && this.settleOutput(msg.id, { ok: false, code: msg.error ?? "error", message: msg.message ?? "" }))
          return;
        // and so is a chip request
        if (!msg.ok && this.settleChip(msg.id, { ok: false, code: msg.error ?? "error", message: msg.message ?? "" })) return;
        this.events.onAck?.(msg);
        return;
      case "output": {
        // an answer for another pane or block, or starting past the range asked for, is bad data
        const p = this.outputs.get(msg.id);
        if (!p) return;
        const fits = msg.pane === p.pane && msg.block === p.block && msg.from <= p.from + p.limit;
        this.settleOutput(
          msg.id,
          fits ? { ok: true, msg } : { ok: false, code: "bad_data", message: "The computer's answer did not fit the request." },
        );
        return;
      }
      case "dirs":
      case "branches":
      case "changes":
      case "chip":
      case "usage":
      case "ai_limits":
      case "diff":
      case "complete":
        this.settleChip(msg.id, msg);
        return;
      case "stream_end":
        if (msg.pane === this.streamed && msg.reason !== "stopped") this.streamed = null;
        this.events.onStreamEnd?.(msg);
        return;
      case "owner":
        this.events.onOwner?.(msg);
        return;
      case "view":
        this.events.onView?.(msg);
        return;
      case "done":
        this.events.onDone?.(msg);
        return;
      case "ai_limit_alert":
        this.events.onAiLimitAlert?.(msg);
        return;
      case "clipboard":
        this.events.onClipboard?.(msg.text);
        return;
      case "theme":
        this.events.onTheme?.(msg.theme);
        return;
      case "error":
        this.events.onError?.(msg);
        return;
      default:
        // closing and pong are the core's (its state carries them); stream_start and
        // stream_resize go to the attached view
        return;
    }
  }

  private onUpdate(msg: UpdateMsg): void {
    if (msg.pane !== this.pane || this.lastSeq === null) return;
    if (msg.seq <= this.lastSeq) return; // replayed or duplicate
    if (msg.seq !== this.lastSeq + 1) {
      if (!this.resyncing) {
        this.resyncing = true;
        this.sendSubscribe();
      }
      return;
    }
    this.lastSeq = msg.seq;
    this.resyncing = false;
    this.events.onPane?.(msg);
  }

  /** The connection is gone: what waited on it fails, input and uploads for it are dropped. */
  private dropped(): void {
    this.authed = false;
    this.resyncing = false;
    if (this.inputTimer) clearTimeout(this.inputTimer);
    this.inputTimer = null;
    // input waiting for the rate belonged to this connection: its requests fail as disconnected
    this.inputQueue = [];
    this.inputTimes = [];
    this.stopUpload();
    for (const id of [...this.outputs.keys()])
      this.settleOutput(id, { ok: false, code: "disconnected", message: "the connection dropped" });
    for (const id of [...this.chipAsks.keys()])
      this.settleChip(id, { ok: false, code: "disconnected", message: "the connection dropped" });
  }
}
