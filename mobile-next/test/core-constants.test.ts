// The app's TypeScript spells a few values the Rust side owns (the core's reconnect rounds, the
// gateway's timers and rates): the screens word them, the tunnel's own connection keeps them. They
// cannot import Rust, so this holds each to its Rust home (docs/workstreams/mobile-defect-classes.md,
// "Twin constants across crates").
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { STREAM_RETRY_MS } from "../src/fleet";
import { HANDSHAKE_TIMEOUT_MS, IDLE_TIMEOUT_MS, INPUT_RATE, MAX_RETRIES, PING_INTERVAL_MS } from "../src/protocol/client";
import type { Tab } from "../src/protocol/types";
import { FIT_BASE_FONT } from "../src/paneView";
import { tabTitle } from "../src/topology";

const read = (path: string) => readFileSync(fileURLToPath(new URL(`../../${path}`, import.meta.url)), "utf8");
const remote = read("crates/rift-remote/src/lib.rs");
const core = read("crates/rift-mobile/src/conn/client.rs");
const view = read("crates/rift-mobile/src/view.rs");
const push = read("crates/rift-remote/src/push.rs");

/** `pub const NAME: T = <number>;` (underscores allowed), or `Duration::from_secs(n)` / `from_millis(n)` in ms. */
function rustConst(src: string, name: string): number {
  const m = new RegExp(`pub const ${name}: [^=]+= ([^;]+);`).exec(src);
  if (!m) throw new Error(`no pub const ${name}`);
  const v = m[1]!.trim();
  const secs = /^Duration::from_secs\(([\d_]+)\)$/.exec(v);
  if (secs) return Number(secs[1]!.replace(/_/g, "")) * 1000;
  const ms = /^Duration::from_millis\(([\d_]+)\)$/.exec(v);
  if (ms) return Number(ms[1]!.replace(/_/g, ""));
  if (!/^[\d_]+(\.\d+)?$/.test(v)) throw new Error(`${name} is not a plain number: ${v}`);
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

  it("shell output and a program sized for the phone are drawn at one font size", () => {
    expect(FIT_BASE_FONT).toBe(rustConst(view, "WRAP_FONT"));
  });

  it("input is paced at the gateway's keys rate", () => {
    expect(INPUT_RATE).toBe(rustConst(remote, "KEYS_RATE"));
  });

  it("a stream refused for its rate is asked again after the gateway's one-second window", () => {
    // the gateway counts STREAM_RATE requests within any second (server.rs `Rate`)
    expect(rustConst(remote, "STREAM_RATE")).toBeGreaterThan(0);
    expect(STREAM_RETRY_MS).toBeGreaterThan(1000);
  });
  it("a push names a tab as the app does: the same status marks dropped (push.rs tab_name, topology.ts tabTitle)", () => {
    const fn = /pub fn tab_name[\s\S]*?matches!\(c, ([^)]*)\)/.exec(push);
    if (!fn) throw new Error("no matches!(c, …) in push.rs tab_name");
    const rust = new Set<number>();
    for (const part of fn[1]!.split("|").map((x) => x.trim())) {
      const one = /^'\\u\{([0-9a-f]+)\}'$/i.exec(part);
      const range = /^'\\u\{([0-9a-f]+)\}'\.\.='\\u\{([0-9a-f]+)\}'$/i.exec(part);
      if (one) rust.add(parseInt(one[1]!, 16));
      else if (range) for (let c = parseInt(range[1]!, 16); c <= parseInt(range[2]!, 16); c++) rust.add(c);
      else throw new Error(`a mark push.rs spells some other way: ${part}`);
    }
    const tab = (title: string) => ({ index: 0, title, panes: [] }) as unknown as Tab;
    const app = new Set<number>();
    for (let c = 0; c < 0x30000; c++) {
      if (c >= 0xd800 && c < 0xe000) continue;
      const ch = String.fromCodePoint(c);
      if (/\s/u.test(ch)) continue; // whitespace: both trim it (char::is_whitespace, \s)
      if (tabTitle(tab(`${ch}x`)) === "x") app.add(c);
    }
    expect([...rust].sort((a, b) => a - b)).toEqual([...app].sort((a, b) => a - b));
    for (const ws of [" ", "\t", "\n", "\u00a0", "\u3000"]) expect(tabTitle(tab(`${ws}x`))).toBe("x");
  });
});
