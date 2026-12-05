// The relay's routing id and URL and the path labels; which path the connection takes is the
// Rust core's (crates/rift-mobile/src/conn), tested on the host.
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { fromBase64Url } from "../src/noise/bytes";
import { parsePairLink } from "../src/pairing";
import { addressHost, pathLabel, relayConnectUrl, relayHost, routingId } from "../src/protocol/relay";

const relayLink = readFileSync(fileURLToPath(new URL("../../crates/rift-remote/fixtures/pairing-link-relay.txt", import.meta.url)), "utf8");

describe("routing id and relay URL", () => {
  it("is base64url(SHA-256(gateway key)[0..16]) for the fixture key", () => {
    const link = parsePairLink(relayLink)!;
    const key = fromBase64Url(link.key)!;
    const expected = createHash("sha256").update(key).digest().subarray(0, 16).toString("base64url");
    expect(routingId(key)).toBe(expected);
    expect(routingId(key)).toMatch(/^[A-Za-z0-9_-]{22}$/);
    expect(relayConnectUrl(link.relay!, key)).toBe(`wss://relay.example.com/connect?id=${expected}`);
  });

  it("labels the path for status lines", () => {
    expect(pathLabel({ kind: "lan", address: "192.168.1.29:7878" })).toBe("LAN 192.168.1.29");
    expect(pathLabel({ kind: "lan", address: "[fe80::1]:7878" })).toBe("LAN fe80::1");
    expect(pathLabel({ kind: "relay", url: "wss://relay.example.com:8443/rift" })).toBe("Relay relay.example.com");
    expect(relayHost("ws://[2001:db8::1]:80")).toBe("[2001:db8::1]");
    expect(addressHost("studio.local:9000")).toBe("studio.local");
  });
});
