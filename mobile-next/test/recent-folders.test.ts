import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Fleet } from "../src/fleet";
import { toBase64Url } from "../src/noise/bytes";
import { addRecentFolder, HostsStore, loadRecentFolders, MAX_RECENT_FOLDERS, MemoryStore, saveRecentFolders, type HostRecord } from "../src/stores";
import { fakeCores } from "./helpers/core";
import { gatewayKey, rng } from "./helpers/gateway";

// The New sheet's recent folders (decision 6): the phone keeps the last few folders per computer
// it started a tab or pane in, newest first.

const A = toBase64Url(gatewayKey().publicKey);
const B = toBase64Url(gatewayKey().publicKey);

describe("addRecentFolder", () => {
  it("puts the folder first", () => {
    expect(addRecentFolder(["/a", "/b"], "/c")).toEqual(["/c", "/a", "/b"]);
  });
  it("keeps a folder once: a repeat moves to the front", () => {
    expect(addRecentFolder(["/a", "/b", "/c"], "/b")).toEqual(["/b", "/a", "/c"]);
    expect(addRecentFolder(["/a"], "/a")).toEqual(["/a"]);
  });
  it("keeps five, dropping the oldest", () => {
    expect(MAX_RECENT_FOLDERS).toBe(5);
    expect(addRecentFolder(["/1", "/2", "/3", "/4", "/5"], "/6")).toEqual(["/6", "/1", "/2", "/3", "/4"]);
  });
});

describe("stored recent folders", () => {
  it("are none before any start, and none when damaged", async () => {
    const kv = new MemoryStore();
    expect(await loadRecentFolders(kv)).toEqual({});
    await kv.set("rift.recentFolders", "{not json");
    expect(await loadRecentFolders(kv)).toEqual({});
    await kv.set("rift.recentFolders", "[1,2]");
    expect(await loadRecentFolders(kv)).toEqual({});
  });
  it("round-trip per computer", async () => {
    const kv = new MemoryStore();
    await saveRecentFolders(kv, { [A]: ["/a", "/b"], [B]: ["/x"] });
    expect(await loadRecentFolders(kv)).toEqual({ [A]: ["/a", "/b"], [B]: ["/x"] });
  });
  it("drop what is not an absolute one-line path, repeats, extras, and keys that are not computers", async () => {
    const kv = new MemoryStore();
    await kv.set(
      "rift.recentFolders",
      JSON.stringify({ [A]: ["/a", "rel", "/a", 7, "/b\nrm -rf", "/c", "/d", "/e", "/f", "/g"], nope: ["/z"], [B]: "not a list" }),
    );
    expect(await loadRecentFolders(kv)).toEqual({ [A]: ["/a", "/c", "/d", "/e", "/f"] });
  });
});

const record = (key: string): HostRecord => ({ key, name: key === A ? "MacBook Pro" : "Mac mini", addresses: ["10.0.0.5:7878"], permission: "operate", pairedAt: "2026-10-12T10:00:00.000Z" });

async function fleetWith(kv = new MemoryStore()) {
  const hosts = new HostsStore(kv);
  await hosts.save(record(A));
  await hosts.save(record(B));
  const fleet = new Fleet({
    kv,
    randomBytes: rng,
    platform: "ios",
    systemDeviceName: "iPhone",
    notifier: { requestPermission: async () => true, notify: async () => undefined },
    core: fakeCores().factory,
  });
  await fleet.init();
  return { kv, fleet };
}

describe("Fleet.noteFolder", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it("keeps each computer's own list, newest first, and stores it", async () => {
    const { kv, fleet } = await fleetWith();
    fleet.noteFolder(A, "/code/project1");
    fleet.noteFolder(A, "/code/api");
    fleet.noteFolder(B, "/srv");
    fleet.noteFolder(A, "/code/project1");
    expect(fleet.state.recentFolders).toEqual({ [A]: ["/code/project1", "/code/api"], [B]: ["/srv"] });
    await vi.runAllTimersAsync();
    expect(await loadRecentFolders(kv)).toEqual({ [A]: ["/code/project1", "/code/api"], [B]: ["/srv"] });
  });

  it("are read back on the next launch", async () => {
    const kv = new MemoryStore();
    await saveRecentFolders(kv, { [A]: ["/code/api"] });
    const { fleet } = await fleetWith(kv);
    expect(fleet.state.recentFolders).toEqual({ [A]: ["/code/api"] });
  });

  it("go with the computer when it is unpaired", async () => {
    const { kv, fleet } = await fleetWith();
    fleet.noteFolder(A, "/a");
    fleet.noteFolder(B, "/b");
    await fleet.unpair(A);
    expect(fleet.state.recentFolders).toEqual({ [B]: ["/b"] });
    await vi.runAllTimersAsync();
    expect(await loadRecentFolders(kv)).toEqual({ [B]: ["/b"] });
  });
});
