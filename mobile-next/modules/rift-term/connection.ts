// The connection to the desktop: the Rust core (crates/rift-mobile/src/conn)
// owns the sockets, the Noise handshake, reconnecting and the followed pane's
// byte stream, which goes straight into an attached RiftTermView. JS gets the
// state, the gateway's hello and every gateway message as events, and sends
// the app's own messages (ClientMsg JSON) down. Native: ios/RiftConnModule.swift,
// android/…/RiftConnModule.kt.
import { requireNativeModule } from "expo";

export type Endpoint = { kind: "lan"; address: string } | { kind: "relay"; url: string };

export type ConnStatus = "idle" | "connecting" | "open" | "closed" | "failed" | "offline";

export type Failure = "auth" | "key_mismatch" | "version" | "unreachable" | "gave_up" | "host_quit" | "remote_off";

export type PathStatus = {
  path: Endpoint;
  state: "idle" | "trying" | "ok" | "failed";
  error: string | null;
  waitedMs: number | null;
  latencyMs: number | null;
  reached: boolean;
};

export type ConnState = {
  status: ConnStatus;
  attempt: number;
  retryInMs: number | null;
  error: string | null;
  failure: Failure | null;
  address: string | null;
  path: Endpoint | null;
  paths: PathStatus[];
  since: number | null;
  retryAt: number | null;
  closing: { reason: "update" | "quit" | "remote_off"; backInS: number | null; at: number } | null;
};

export type ConnEvent =
  | {
      e: "state";
      state: ConnState;
      answeredBy: string | null;
      lanAddresses: string[];
      preferredPath: Endpoint | null;
      preferredAddress: string;
    }
  | { e: "hello"; hello: { v: number; host: string; os: string; version: string } }
  /** A gateway message (ServerMsg JSON), as it came. */
  | { e: "msg"; msg: { t: string; [key: string]: unknown } }
  | { e: "stream_unsupported" }
  /** From an input or a scroll to the followed pane's next bytes (Typing / Scrolling to screen). */
  | { e: "echo"; what: "input" | "scroll"; ms: number }
  /** A ping's round trip, every pong (equal ones too). */
  | { e: "pong"; ms: number }
  /** Encrypted WebSocket payload bytes each way and the followed pane's stream frames since the
   *  welcome (reset there, one report at once); at most once a second, only after a change. */
  | { e: "traffic"; in: number; out: number; frames: number };

export type ConnConfig = {
  /** `host:port`, tried in order. */
  addresses: string[];
  relay?: string | null;
  preferRelay?: boolean;
  /** This device's private key, base64url. */
  identity: string;
  /** The gateway's public key pinned at pairing, base64url. */
  gatewayKey: string;
  hello: { name: string; platform: string; pair?: string };
  /** False while pairing: one pass, then `unreachable`. */
  retry?: boolean;
};

export type PairLink = {
  addresses: string[];
  key: string;
  secret: string;
  name: string | null;
  permission: string | null;
  relay: string | null;
};

type Native = {
  newIdentity(): string | null;
  parseLink(link: string): string | null;
  create(config: string): number;
  free(id: number): void;
  stopAll(): void;
  start(id: number): void;
  stop(id: number): void;
  suspend(id: number, offline: boolean): void;
  restart(id: number, lanFirst: boolean): void;
  reconnectNow(id: number): void;
  /** Missing in builds from before it: an over-the-air update reaches those too. */
  check?(id: number): void;
  giveUp(id: number): void;
  probe(id: number): void;
  setProbing(id: number, on: boolean): void;
  send(id: number, json: string): boolean;
  follow(id: number, pane: number): void;
  tallOk(id: number, pane: number): void;
  digest(id: number, pane: number): string | null;
  attach(id: number, pane: number, viewTag: number): Promise<boolean>;
  detach(id: number, pane: number): Promise<void>;
  addListener(
    name: "onConnEvent",
    f: (e: { id: number; event: string }) => void,
  ): { remove(): void };
};

const native = requireNativeModule<Native>("RiftConn");

/** A new identity key pair, base64url. */
export function newIdentity(): { private: string; public: string } {
  const s = native.newIdentity();
  if (!s) throw new Error("no randomness for a key");
  return JSON.parse(s);
}

/** Stops every connection a reloaded JS runtime left behind (call once, before the first `Connection`). */
export function stopLeftBehind(): void {
  native.stopAll();
}

/** A `rift-remote://pair?…` link's parts, or null when it is not one. */
export function parseLink(link: string): PairLink | null {
  const s = native.parseLink(link);
  return s ? JSON.parse(s) : null;
}

export class Connection {
  readonly id: number;
  private sub: { remove(): void };

  /** Throws when the config is invalid. Events start once `start` is called. */
  constructor(config: ConnConfig, onEvent: (e: ConnEvent) => void) {
    const id = native.create(JSON.stringify(config));
    if (!id) throw new Error("invalid connection config");
    this.id = id;
    this.sub = native.addListener("onConnEvent", (e) => {
      if (e.id === id) onEvent(JSON.parse(e.event));
    });
  }

  start() {
    native.start(this.id);
  }
  stop() {
    native.stop(this.id);
  }
  /** Closes without retrying: offline, or the app went to the background. */
  suspend(offline: boolean) {
    native.suspend(this.id, offline);
  }
  restart(lanFirst: boolean) {
    native.restart(this.id, lanFirst);
  }
  reconnectNow() {
    native.reconnectNow(this.id);
  }
  /** The app came back: an open connection that does not answer within 2 s is replaced at once. */
  check() {
    native.check?.(this.id);
  }
  giveUp() {
    native.giveUp(this.id);
  }
  probe() {
    native.probe(this.id);
  }
  setProbing(on: boolean) {
    native.setProbing(this.id, on);
  }
  /** A ClientMsg. False when not open, too large, or one the core owns (stream, ping). */
  send(msg: { t: string; [key: string]: unknown }): boolean {
    return native.send(this.id, JSON.stringify(msg));
  }
  /** The pane whose bytes stream into its attached view; null stops. */
  follow(pane: number | null) {
    native.follow(this.id, pane ?? -1);
  }
  /** The pane whose full-screen program may be held tall on the computer (an agent's, a pager's); null: none. */
  tallOk(pane: number | null) {
    native.tallOk(this.id, pane ?? -1);
  }
  /** The pane's bytes go into the RiftTermView with this tag (findNodeHandle). */
  attach(pane: number, viewTag: number): Promise<boolean> {
    return native.attach(this.id, pane, viewTag);
  }
  detach(pane: number): Promise<void> {
    return native.detach(this.id, pane);
  }
  /** The attached terminal's text digest, as the desktop dump's term_digest. */
  digest(pane: number): string | null {
    return native.digest(this.id, pane);
  }
  /** Stops and frees the connection; the object is unusable after. */
  close() {
    this.sub.remove();
    native.free(this.id);
  }
}
