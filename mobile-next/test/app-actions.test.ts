import { readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import { takeAppAction, watchAppAction } from "../modules/rift-keys/src/appAction";
import { APP_ACTIONS, askHomeFilter, isAppAction, onHomeFilter, runAppAction, type ActionApp } from "../src/appActions";
import { ask, conn, host, pane, tab } from "./helpers/hosts";

// The menu a hold on the app's icon opens (hig-phoneMore, change 6).

vi.mock("expo", () => ({ requireOptionalNativeModule: () => null }));

const src = (p: string) => readFileSync(new URL(`../${p}`, import.meta.url), "utf8");
const quiet = host("mbp", "MacBook Pro", conn(), [tab(0, "project1", [pane(1)])]);
const asks = host("mini", "Mac mini", conn(), [tab(0, "project2", [pane(8), pane(9, { waiting: ask("Go?") })])]);

const run = (action: (typeof APP_ACTIONS)[number], app: ActionApp) => {
  const calls: unknown[] = [];
  const router = { canDismiss: () => true, dismissAll: () => void calls.push("dismissAll"), push: (h: object) => void calls.push(h), dismissTo: (h: string) => void calls.push(["to", h]) };
  const show = vi.fn();
  let filter: string | null = null;
  runAppAction(action, app, router as never, show);
  onHomeFilter((f) => (filter = f))();
  return { calls, show, filter };
};

describe("the app icon's menu", () => {
  it("New Tab, Last Tab, Waiting Questions and Scan Code in app.json, each one the app knows", () => {
    const items = JSON.parse(src("app.json")).expo.ios.infoPlist.UIApplicationShortcutItems as Record<string, string>[];
    expect(items.map((i) => i.UIApplicationShortcutItemTitle)).toEqual(["New Tab", "Last Tab", "Waiting Questions", "Scan Code"]);
    expect(items.map((i) => i.UIApplicationShortcutItemType)).toEqual([...APP_ACTIONS]);
    expect([isAppAction(null), isAppAction("other"), isAppAction("scan")]).toEqual([false, false, true]);
  });

  it("each leads to its page over Home; open sheets close first", () => {
    const app = { hosts: [quiet, asks], lastView: { host: "mbp", pane: 1 } };
    expect(run("new-tab", app).calls).toEqual(["dismissAll", { pathname: "/new", params: { key: "mbp", from: "home" } }]);
    expect(run("last-tab", app).calls).toEqual(["dismissAll", { pathname: "/host/[key]/pane/[id]", params: { key: "mbp", id: "1" } }]);
    expect(run("scan", app).calls).toEqual(["dismissAll", { pathname: "/scan", params: {} }]);
  });

  it("Waiting Questions: Home with that filter, on the computer that has one", () => {
    const other = run("questions", { hosts: [quiet, asks], lastView: { host: "mbp", pane: 1 } });
    expect([other.calls, other.filter]).toEqual([[["to", "/"]], "needs"]);
    expect(other.show).toHaveBeenCalledExactlyOnceWith({ host: "mini", pane: 9 });
    expect(run("questions", { hosts: [quiet, asks], lastView: { host: "mini", pane: 8 } }).show).not.toHaveBeenCalled();
    expect(run("questions", { hosts: [quiet], lastView: null })).toMatchObject({ calls: [["to", "/"]], filter: "needs" });
  });

  it("no computer, no tab open last, or its computer gone: Home (the first run without a computer)", () => {
    for (const [action, app] of [["new-tab", { hosts: [], lastView: null }], ["last-tab", { hosts: [quiet], lastView: null }], ["last-tab", { hosts: [quiet], lastView: { host: "mbp", pane: null } }], ["last-tab", { hosts: [quiet], lastView: { host: "old", pane: 3 } }], ["questions", { hosts: [], lastView: null }]] as const) {
      const r = run(action, app as ActionApp);
      expect([r.calls, r.filter], action).toEqual([[["to", "/"]], null]);
    }
  });

  it("Home on screen takes the filter at once, and each once", () => {
    const got: string[] = [];
    const stop = onHomeFilter((f) => got.push(f));
    askHomeFilter("needs");
    stop();
    expect(got).toEqual(["needs"]);
    onHomeFilter((f) => got.push(f))();
    expect(got).toEqual(["needs"]);
  });

  it("waits for the settings and the unlock: its sheets would stand over the lock screen", () => {
    const layout = src("src/app/_layout.tsx");
    const at = layout.slice(layout.indexOf("function useAppActions"), layout.indexOf("What's New once per new release"));
    expect(at.indexOf("fleet.state.ready")).toBeGreaterThan(0);
    expect(at.indexOf("!appLock.getSnapshot().locked")).toBeGreaterThan(at.indexOf("fleet.state.ready"));
    expect(at.indexOf("runAppAction(")).toBeGreaterThan(at.indexOf("!appLock.getSnapshot().locked"));
  });

  it("a build without the native part: nothing taken, nothing watched", () => {
    expect(takeAppAction(null)).toBeNull();
    expect(() => watchAppAction(() => {}, {})()).not.toThrow();
    const remove = vi.fn();
    const mod = { takeAppAction: () => "scan", addListener: vi.fn(() => ({ remove })) };
    expect(takeAppAction(mod)).toBe("scan");
    watchAppAction(() => {}, mod)();
    expect(remove).toHaveBeenCalledOnce();
  });
});
