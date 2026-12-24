// The app's TypeScript over an older build's native module: an over-the-air update reaches builds
// whose module lacks a function added since.
import { beforeEach, expect, it, vi } from "vitest";

const calls: string[] = [];
const base = {
  create: () => 7,
  reconnectNow: (id: number) => void calls.push(`reconnectNow ${id}`),
  addListener: () => ({ remove: () => undefined }),
};
let native: Record<string, unknown> = base;
vi.mock("expo", () => ({ requireNativeModule: () => native }));

const connection = async (module: Record<string, unknown>) => {
  native = module;
  vi.resetModules();
  const { Connection } = await import("../modules/rift-term/connection");
  return new Connection({ addresses: ["10.0.0.5:7878"], identity: "", gatewayKey: "", hello: { name: "x", platform: "ios" } }, () => undefined);
};

beforeEach(() => void (calls.length = 0));

it("asks the core to check an open connection", async () => {
  const c = await connection({ ...base, check: (id: number) => void calls.push(`check ${id}`) });
  c.check();
  expect(calls).toEqual(["check 7"]);
});

it("a build without `check` keeps its connection as before, with no crash", async () => {
  const c = await connection(base);
  expect(() => c.check()).not.toThrow();
  expect(calls).toEqual([]);
});
