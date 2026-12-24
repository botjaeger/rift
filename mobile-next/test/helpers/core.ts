// A fake of the Rust core's connection (modules/rift-term/connection.ts) at the message level:
// the socket, the Noise handshake, the paths and the backoff are the core's (tested on the host
// in crates/rift-mobile/tests); this fake gives the app what the core gives it, in the same order,
// so the client and the fleet are tested on top of it. Each connection attempt is a FakeSession,
// with the test API the old fake gateway socket had: connect(), recv(msg), drop(), sent.

import type { ConnConfig, ConnEvent } from "../../modules/rift-term/connection";
import { fromBase64Url } from "../../src/noise/bytes";
import type { ConnState, CoreConn, CoreFactory, Failure, PathStatus } from "../../src/protocol/client";
import { MAX_RETRIES, NO_ANSWER } from "../../src/protocol/client";
import { relayConnectUrl, type Endpoint } from "../../src/protocol/relay";
import { MAX_CLIENT_MESSAGE_BYTES, MAX_UPLOAD_MESSAGE_BYTES, isClientMsg, type ClientHello, type ClientMsg } from "../../src/protocol/types";

/** Every path in the core's trying order: the LAN addresses, then the relay (crates/rift-mobile `conn`). */
function endpointsFor(addresses: string[], relay: string | null): Endpoint[] {
  const out: Endpoint[] = addresses.map((address) => ({ kind: "lan", address }));
  if (relay) out.push({ kind: "relay", url: relay });
  return out;
}

/** The fake's fixed wait before the next round (the core's backoff is tested on the host). */
export const FAKE_RETRY_MS = 500;

const urlOf = (path: Endpoint, gatewayKey: Uint8Array) =>
  path.kind === "lan" ? `ws://${path.address}` : relayConnectUrl(path.url, gatewayKey);

/** One connection attempt: a socket to one path, as the test drives it. */
export class FakeSession {
  /** Client messages the app sent on this connection, in order. */
  sent: ClientMsg[] = [];
  clientHello: ClientHello;
  closed = false;
  handshakeDone = false;
  authed = false;
  constructor(
    readonly url: string,
    readonly path: Endpoint,
    private readonly core: FakeCore,
  ) {
    this.clientHello = { v: 2, ...core.config.hello } as ClientHello;
  }

  /** The socket opens and the handshake completes: the gateway's hello reaches the app. */
  connect(hello: Record<string, unknown> = { v: 2, host: "studio-mac", os: "macos", version: "0.1.0" }) {
    if (this.closed) throw new Error("session closed");
    this.handshakeDone = true;
    this.core.emit({ e: "hello", hello: hello as { v: number; host: string; os: string; version: string } });
  }

  open() {}

  deliver() {}

  /** A gateway message: what the core makes of it (state first for a welcome), then the message. */
  recv(msg: unknown) {
    if (this.closed) return;
    this.core.onServer(this, msg as { t: string; [k: string]: unknown });
  }

  /** The socket closes (the gateway went, the network dropped). */
  drop() {
    if (this.closed) return;
    this.closed = true;
    this.core.onDrop(this, false);
  }

  /**
   * Another key answered the handshake (the pinned one did not): the core never sends the hello
   * there. `provenKey` (base64url): it proved it holds that key (`answeredBy`).
   */
  mismatch(provenKey?: string) {
    if (this.closed) return;
    this.closed = true;
    this.core.onDrop(this, true, provenKey);
  }
}

export class FakeCore implements CoreConn {
  readonly sessions: FakeSession[] = [];
  /** Panes followed (`follow`), in order. */
  followed: (number | null)[] = [];
  attached = new Map<number, number>();
  state: ConnState;
  private stopped = true;
  private current: FakeSession | null = null;
  private index = 0;
  private preferred = 0;
  private round = 0;
  private retryTimer: ReturnType<typeof setTimeout> | null = null;
  private lan: string[];
  private freed = false;
  /** Who answered in the pinned key's place, proven (base64url), since start. */
  private answeredBy: string | null = null;
  /** Paths of this round that answered with another key. */
  private mismatched = new Set<number>();
  private readonly paths: Endpoint[];
  private readonly gatewayKey: Uint8Array;

  constructor(
    readonly config: ConnConfig,
    private readonly onEvent: (e: ConnEvent) => void,
    private readonly onSession: (s: FakeSession) => void,
    private readonly now: () => number,
  ) {
    const key = fromBase64Url(config.gatewayKey);
    if (!key || key.length !== 32 || !fromBase64Url(config.identity)) throw new Error("invalid connection config");
    this.gatewayKey = key;
    this.paths = endpointsFor(config.addresses, config.relay ?? null);
    this.lan = [...config.addresses];
    this.preferred = config.preferRelay && config.relay ? this.paths.length - 1 : 0;
    this.state = {
      status: "idle",
      attempt: 0,
      retryInMs: null,
      error: null,
      failure: null,
      address: null,
      path: null,
      paths: this.paths.map((path) => ({ path, state: "idle", error: null, waitedMs: null, latencyMs: null, reached: false })),
      since: null,
      retryAt: null,
      closing: null,
    };
  }

  emit(e: ConnEvent) {
    if (!this.freed) this.onEvent(e);
  }

  private set(patch: Partial<ConnState>) {
    this.state = { ...this.state, ...patch };
    const p = this.paths[this.preferred]!;
    this.emit({
      e: "state",
      state: this.state,
      answeredBy: this.answeredBy,
      lanAddresses: this.lan,
      preferredPath: p,
      preferredAddress: p.kind === "lan" ? p.address : (this.lan[0] ?? ""),
    });
  }

  private pathsWith(i: number, patch: Partial<PathStatus>): PathStatus[] {
    return this.state.paths.map((p, j) => (j === i ? { ...p, ...patch } : p));
  }

  private teardown() {
    if (this.retryTimer) clearTimeout(this.retryTimer);
    this.retryTimer = null;
    if (this.current && !this.current.closed) this.current.closed = true;
    this.current = null;
  }

  /** Opens an attempt on path `i`. */
  private attempt(i: number) {
    // closed by a listener of the state just told (the core is freed then)
    if (this.freed) return;
    this.index = i;
    const path = this.paths[i]!;
    const s = new FakeSession(urlOf(path, this.gatewayKey), path, this);
    this.current = s;
    this.sessions.push(s);
    this.set({
      status: "connecting",
      address: path.kind === "lan" ? path.address : path.url,
      path,
      paths: this.pathsWith(i, { state: "trying" }),
      since: this.state.since ?? this.now(),
      retryInMs: null,
      retryAt: null,
    });
    this.onSession(s);
  }

  private fail(failure: Failure, error: string) {
    this.teardown();
    this.stopped = true;
    this.set({ status: "failed", failure, error, retryInMs: null, retryAt: null });
  }

  onServer(s: FakeSession, msg: { t: string; [k: string]: unknown }) {
    if (s !== this.current) return;
    if (msg.t === "welcome") {
      s.authed = true;
      this.preferred = this.index;
      this.round = 0;
      const addresses = Array.isArray(msg.addresses) ? (msg.addresses as string[]) : [];
      for (const a of addresses) if (!this.lan.includes(a)) this.lan = [a, ...this.lan].slice(0, 4);
      this.set({
        status: "open",
        attempt: 0,
        error: null,
        failure: null,
        since: null,
        retryAt: null,
        closing: null,
        paths: this.state.paths.map((p, j) => ({ ...p, state: j === this.index ? "ok" : "idle", error: null, waitedMs: null, reached: j === this.index })),
      });
      const followed = this.followed.at(-1);
      if (followed != null && !(msg.features as string[] | undefined)?.includes("stream")) this.emit({ e: "stream_unsupported" });
      this.emit({ e: "msg", msg });
      return;
    }
    if (msg.t === "closing") {
      this.set({ closing: { reason: msg.reason as "quit" | "update" | "remote_off", backInS: (msg.back_in_s as number | null) ?? null, at: this.now() } });
      this.emit({ e: "msg", msg });
      return;
    }
    if (msg.t === "pong") return;
    this.emit({ e: "msg", msg });
    if (msg.t === "error" && (msg.code === "auth" || msg.code === "version")) this.fail(msg.code, String(msg.message ?? ""));
    else if (msg.t === "error") this.set({ error: String(msg.message ?? "") });
  }

  onDrop(s: FakeSession, mismatch: boolean, provenKey?: string) {
    if (s !== this.current) return;
    this.current = null;
    const wasOpen = s.authed;
    const quit = this.state.closing?.reason === "quit";
    const off = this.state.closing?.reason === "remote_off";
    const update = this.state.closing?.reason === "update";
    if (provenKey) this.answeredBy = provenKey;
    if (mismatch) this.mismatched.add(this.index);
    const error = wasOpen ? null : mismatch ? "key mismatch" : NO_ANSWER;
    this.set({ paths: this.pathsWith(this.index, { state: wasOpen ? "idle" : "failed", error, reached: !wasOpen && mismatch }) });
    if (quit) return this.fail("host_quit", "Rift quit on the computer");
    if (off) return this.fail("remote_off", "Remote access is off on the computer");
    // the relay answering with another key, or every path: key mismatch
    const path = this.paths[this.index]!;
    if (mismatch && (path.kind === "relay" || this.mismatched.size === this.paths.length)) return this.fail("key_mismatch", "key mismatch");
    // the next path of this round, else the round failed
    if (!wasOpen && this.index + 1 < this.paths.length) return this.attempt(this.index + 1);
    this.mismatched.clear();
    if (this.config.retry === false) return this.fail("unreachable", NO_ANSWER);
    // an update's announced wait retries without counting
    if (!wasOpen && !update) this.round++;
    if (this.round >= MAX_RETRIES) return this.fail("gave_up", NO_ANSWER);
    this.set({ status: "closed", attempt: this.round, retryInMs: FAKE_RETRY_MS, retryAt: this.now() + FAKE_RETRY_MS, since: this.state.since ?? this.now() });
    if (this.freed) return;
    this.retryTimer = setTimeout(() => {
      this.retryTimer = null;
      this.attempt(this.preferred);
    }, FAKE_RETRY_MS);
  }

  // --- CoreConn -----------------------------------------------------------------------------

  start() {
    if (!this.stopped) return;
    this.stopped = false;
    this.round = 0;
    this.set({ attempt: 0, error: null, failure: null });
    this.attempt(this.preferred);
  }

  stop() {
    this.suspend(false);
  }

  suspend(offline: boolean) {
    this.stopped = true;
    this.teardown();
    if (this.state.status !== "failed") this.set({ status: offline ? "offline" : "closed", retryInMs: null, retryAt: null, since: null });
  }

  restart(lanFirst: boolean) {
    const f = this.state.failure;
    if (this.state.status === "failed" && f !== "key_mismatch" && f !== "gave_up" && f !== "host_quit" && f !== "remote_off") return;
    this.teardown();
    this.stopped = false;
    this.round = 0;
    this.set({ attempt: 0, error: null, failure: null, retryInMs: null, retryAt: null, since: null });
    this.attempt(lanFirst ? 0 : this.preferred);
  }

  reconnectNow() {
    if (this.stopped || this.current || !this.retryTimer) return;
    this.teardown();
    this.round = 0;
    this.attempt(this.preferred);
  }

  /** Checks of the open connection (`check`): the 2 s and the reconnect are the core's. */
  checks = 0;
  check() {
    this.checks++;
  }

  giveUp() {
    if (this.state.status === "open" || this.state.status === "failed") return;
    this.fail("gave_up", this.state.error ?? NO_ANSWER);
  }

  probe() {
    const f = this.state.failure;
    if (this.state.status !== "failed" || (f !== "gave_up" && f !== "host_quit" && f !== "remote_off")) return;
    this.teardown();
    this.stopped = false;
    this.round = MAX_RETRIES;
    this.set({ failure: null, retryInMs: null, retryAt: null, since: null });
    this.attempt(this.preferred);
  }

  probing = false;
  setProbing(on: boolean) {
    this.probing = on;
  }

  send(msg: object): boolean {
    const s = this.current;
    if (!s?.authed || s.closed) return false;
    if (!isClientMsg(msg)) throw new Error(`the app sent a malformed message: ${JSON.stringify(msg)}`);
    if (msg.t === "stream" || msg.t === "ping") return false;
    // the core's limits: an upload chunk, a paste or a `say` may be larger than the rest
    const limit = msg.t === "upload" || msg.t === "paste" || msg.t === "say" ? MAX_UPLOAD_MESSAGE_BYTES : MAX_CLIENT_MESSAGE_BYTES;
    if (new TextEncoder().encode(JSON.stringify(msg)).length > limit) return false;
    s.sent.push(msg);
    return true;
  }

  follow(pane: number | null) {
    this.followed.push(pane);
  }

  /** Panes the core was told may be held tall (`tallOk`), in order. */
  tallOks: (number | null)[] = [];
  tallOk(pane: number | null) {
    this.tallOks.push(pane);
  }

  attach(pane: number, viewTag: number): Promise<boolean> {
    this.attached.set(pane, viewTag);
    return Promise.resolve(true);
  }

  detach(pane: number): Promise<void> {
    this.attached.delete(pane);
    return Promise.resolve();
  }

  close() {
    this.teardown();
    this.stopped = true;
    this.freed = true;
  }
}

/**
 * A core factory for a test: every connection it makes is kept (`cores`), every attempt goes to
 * `sessions` (the old fake sockets' list).
 */
export function fakeCores(now: () => number = Date.now) {
  const cores: FakeCore[] = [];
  const sessions: FakeSession[] = [];
  const factory: CoreFactory = (config, onEvent) => {
    const c = new FakeCore(config, onEvent, (s) => sessions.push(s), now);
    cores.push(c);
    return c;
  };
  return { factory, cores, sessions, last: () => sessions[sessions.length - 1]! };
}
