// The app's TypeScript spells a few values the Rust side owns (the core's reconnect rounds, the
// gateway's timers and rates): the screens word them, the tunnel's own connection keeps them. They
// cannot import Rust, so this holds each to its Rust home (docs/workstreams/mobile-defect-classes.md,
// "Twin constants across crates").
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { STREAM_RETRY_MS } from "../src/fleet";
import { HANDSHAKE_TIMEOUT_MS, IDLE_TIMEOUT_MS, INPUT_RATE, MAX_RETRIES, PING_INTERVAL_MS } from "../src/protocol/client";

const read = (path: string) => readFileSync(fileURLToPath(new URL(`../../${path}`, import.meta.url)), "utf8");
const remote = read("crates/rift-remote/src/lib.rs");
const core = read("crates/rift-mobile/src/conn/client.rs");

/** `pub const NAME: T = <number>;` (underscores allowed), or `Duration::from_secs(n)` / `from_millis(n)` in ms. */
function rustConst(src: string, name: string): number {
  const m = new RegExp(`pub const ${name}: [^=]+= ([^;]+);`).exec(src);
  if (!m) throw new Error(`no pub const ${name}`);
  const v = m[1]!.trim();
  const secs = /^Duration::from_secs\(([\d_]+)\)$/.exec(v);
  if (secs) return Number(secs[1]!.replace(/_/g, "")) * 1000;
  const ms = /^Duration::from_millis\(([\d_]+)\)$/.exec(v);
  if (ms) return Number(ms[1]!.replace(/_/g, ""));
  if (!/^[\d_]+$/.test(v)) throw new Error(`${name} is not a plain number: ${v}`);
  return Number(v.replace(/_/g, ""));
}

describe("values the Rust side owns", () => {
  it("the reconnect rounds the screens name are the core's", () => {
    expect(MAX_RETRIES).toBe(rustConst(core, "MAX_RETRIES"));
  });

  it("the tunnel's connection keeps the gateway's timers", () => {
    expect(PING_INTERVAL_MS).toBe(rustConst(remote, "PING_INTERVAL"));
    expect(IDLE_TIMEOUT_MS).toBe(rustConst(remote, "IDLE_TIMEOUT"));
    expect(HANDSHAKE_TIMEOUT_MS).toBe(rustConst(core, "HANDSHAKE_TIMEOUT_MS"));
  });

  it("input is paced at the gateway's keys rate", () => {
    expect(INPUT_RATE).toBe(rustConst(remote, "KEYS_RATE"));
  });

  it("a stream refused for its rate is asked again after the gateway's one-second window", () => {
    // the gateway counts STREAM_RATE requests within any second (server.rs `Rate`)
    expect(rustConst(remote, "STREAM_RATE")).toBeGreaterThan(0);
    expect(STREAM_RETRY_MS).toBeGreaterThan(1000);
  });
});
