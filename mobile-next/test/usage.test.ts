import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { HostView } from "../src/fleet";
import type { PaneUsage } from "../src/protocol/types";
import { cpuText, memoryText, paneUsageValue, tabUsage, usageModel, type UsageMap } from "../src/usage";
import * as usageText from "../src/usage";
import { flat, findAll, load, render, textOf, uiDeps, type Node } from "./helpers/render";
import { themeStub } from "./helpers/themeStub";

const MB = 1024 * 1024;
const GB = 1024 * MB;

type P = { id: number; job?: string | null; last_command?: string | null };
const pane = (p: P) => ({ active: true, cwd: "/Users/me/code/project1", job: null, last_command: null, last_exit: null, ...p });
const tab = (index: number, title: string, panes: P[]) => ({ index, title, active: index === 0, panes: panes.map(pane) });
const host = (...tabs: ReturnType<typeof tab>[]) =>
  ({
    record: { key: "mbp", name: "MacBook Pro" },
    conn: { status: "open" },
    welcome: { features: ["usage"] },
    windows: [{ pid: 1, background: false, tabs }],
  }) as unknown as HostView;
const map = (...u: PaneUsage[]): UsageMap => new Map(u.map((x) => [x.pane, x]));

describe("the numbers read as on the computer (rift_core::usage)", () => {
  it("memory", () => {
    expect([0, 1, 9 * MB, 640.4 * MB, 999.4 * MB, 999.5 * MB, 1000 * MB, GB, 2254857830, 128 * GB].map(memoryText)).toEqual([
      "0 MB", "1 MB", "9 MB", "640 MB", "999 MB", "1.0 GB", "1.0 GB", "1.0 GB", "2.1 GB", "128.0 GB",
    ]);
  });
  it("CPU: … until the computer looked twice", () => {
    expect([undefined, 0, 140].map(cpuText)).toEqual(["…", "0%", "140%"]);
  });
});

describe("a pane's and a tab's numbers", () => {
  const p = (extra: object = {}) => pane({ id: 7, ...extra }) as never;
  it("a pane: … at first, then its own; none on a server or once its shell ended", () => {
    expect(paneUsageValue(p(), null)).toBe("…");
    expect(paneUsageValue(p({ job: "ssh" }), null)).toBeNull();
    expect(paneUsageValue(p(), map({ pane: 7, memory: 9 * MB }))).toBe("9 MB · …");
    expect(paneUsageValue(p(), map({ pane: 7, elsewhere: "remote" }))).toBeNull();
    expect(paneUsageValue(p(), map({ pane: 8, memory: MB }))).toBeNull();
  });
  it("a split tab: its panes' sum, a server's pane left out", () => {
    const split = tab(0, "a", [{ id: 1 }, { id: 2 }, { id: 3 }]) as never;
    expect(tabUsage(split, map({ pane: 1, memory: GB, cpu: 90 }, { pane: 2, memory: MB, cpu: 50 }, { pane: 3, elsewhere: "remote" }))).toEqual({ kind: "measured", memory: GB + MB, cpu: 140 });
    expect(tabUsage(split, map({ pane: 1, elsewhere: "wsl" }))).toEqual({ kind: "elsewhere", where: "wsl" });
    expect(tabUsage(split, null)).toEqual({ kind: "unknown" });
  });
});

describe("the list", () => {
  const h = host(tab(0, "idle1", [{ id: 1 }]), tab(1, "db1", [{ id: 2, job: "ssh" }]), tab(2, "web", [{ id: 3 }, { id: 4 }]), tab(3, "idle2", [{ id: 5 }]), tab(4, "linux", [{ id: 6 }]));
  const first = map({ pane: 1, memory: 9 * MB + 5, cpu: 0 }, { pane: 2, elsewhere: "remote" }, { pane: 3, memory: 2 * GB, cpu: 140 }, { pane: 4, memory: 700 * MB, cpu: 12 }, { pane: 5, memory: 9 * MB + 900, cpu: 0 }, { pane: 6, elsewhere: "wsl" });
  const names = (now: UsageMap | null, f = now) => usageModel(h, now, f, 1).rows.map((r) => r.name);

  it("the heaviest first; idle shells of the same MB in the computer's order; what is not measured last", () => {
    expect(names(first)).toEqual(["web", "idle1", "idle2", "db1", "linux"]);
  });
  it("sorted by the megabytes shown: no 3 MB under a 2 MB", () => {
    const two = host(tab(0, "a", [{ id: 1 }]), tab(1, "b", [{ id: 2 }]));
    const now = map({ pane: 1, memory: 2.4 * MB, cpu: 0 }, { pane: 2, memory: 2.6 * MB, cpu: 0 });
    expect(usageModel(two, now, now, null).rows.map((r) => r.memory)).toEqual(["3 MB", "2 MB"]);
  });
  it("the first answer keeps the order: later numbers change, no row moves", () => {
    const later = map({ pane: 1, memory: 8 * GB, cpu: 5 }, { pane: 3, memory: MB, cpu: 0 });
    expect(names(later, first)).toEqual(["web", "idle1", "idle2", "db1", "linux"]);
    expect(usageModel(h, later, first, 1).rows[1]!.memory).toBe("8.0 GB");
  });
  it("each row's words and its spoken label", () => {
    const { rows, total } = usageModel(h, first, first, 1);
    expect(total).toBe("2.7 GB in 5 tabs");
    expect(rows.map((r) => [r.memory, r.cpu, r.split, r.current])).toEqual([["2.7 GB", "152%", true, false], ["9 MB", "0%", false, true], ["9 MB", "0%", false, false], ["Remote", "", false, false], ["WSL", "", false, false]]);
    expect(rows.map((r) => r.spoken)).toEqual(["web, 2.7 GB memory, 152% CPU", "idle1, 9 MB memory, 0% CPU, current tab", "idle2, 9 MB memory, 0% CPU", "db1, on a server, not measured", "linux, in WSL, not measured"]);
  });
  it("before the first answer: the computer's order, …, and only the tabs' count", () => {
    const { rows, total } = usageModel(h, null, null, 1);
    expect(rows.map((r) => r.name)).toEqual(["idle1", "db1", "web", "idle2", "linux"]);
    expect(rows[0]).toMatchObject({ memory: "…", cpu: "", spoken: "idle1, current tab" });
    expect(total).toBe("5 tabs");
    expect(usageModel(host(tab(0, "a", [{ id: 1 }])), null, null, null).total).toBe("1 tab");
  });
});

describe("the sheet", () => {
  function screen({ status = "open", stacked = false, usage = map({ pane: 1, memory: 9 * MB, cpu: 0 }, { pane: 2, memory: GB, cpu: 99 }) as UsageMap | null, paired = true, tabs = true } = {}) {
    const h = { ...(tabs ? host(tab(0, "idle", [{ id: 1 }]), tab(1, "web", [{ id: 2 }])) : host()), conn: { status } };
    const router = { back: vi.fn(), replace: vi.fn(), dismiss: vi.fn() };
    const useUsage = vi.fn((_h: string, _on: boolean) => ({ now: usage, first: usage }));
    const deps = uiDeps("ios", {
      react: { memo: (c: unknown) => c, useEffect: () => {} },
      "expo-router": { useRouter: () => router, useLocalSearchParams: () => ({ key: "mbp", pane: "1" }) },
      "@/runtime": { useApp: () => ({ hosts: paired ? [h] : [] }), useLock: () => ({ locked: false, covered: false }) },
      "@/usage": usageText,
      "@/ui/connStatus": { awayTitle: (_c: unknown, name: string) => `${name} is not reached` },
      "@/ui/Icon": { Icon: "Icon" },
      "@/ui/ProgramMark": { ProgramMark: "ProgramMark" },
      "@/ui/Rows": { ROW_HEIGHT: { regular: 52 }, RowStack: "RowStack" },
      "@/ui/SheetFrame": { SheetFrame: "SheetFrame" },
      "@/ui/theme": { ...(themeStub as object), useStacked: () => stacked },
      "@/ui/useActionScope": { useActionScope: () => ({ leave: () => true }) },
      "@/ui/useUsage": { useUsage },
    });
    const { default: Usage } = load("app/usage.tsx", deps) as { default: () => unknown };
    const tree = render({ type: Usage, props: { children: [] } }) as Node;
    return { tree, router, useUsage, rows: findAll(tree, (n) => n.type === "Pressable") };
  }

  it("the computer and the total under the title; a tap goes to the tab, and the current one only closes the sheet", () => {
    const t = screen();
    expect(t.tree.props).toMatchObject({ title: "Memory and CPU", subtitle: "MacBook Pro · 1.0 GB in 2 tabs", board: "allTabs", fit: true });
    expect(t.rows.map((r) => textOf(r))).toEqual([expect.stringMatching(/web.*1\.0 GB.*99%/s), expect.stringMatching(/idle.*9 MB.*0%/s)]);
    (t.rows[1]!.props.onPress as () => void)();
    expect(t.router.dismiss).toHaveBeenCalledOnce();
    expect(t.router.replace).not.toHaveBeenCalled();
    (t.rows[0]!.props.onPress as () => void)();
    expect(t.router.replace).toHaveBeenCalledWith({ pathname: "/host/[key]/pane/[id]", params: { key: "mbp", id: "2" } });
  });
  it("the current tab has the fill and says so", () => {
    const [web, idle] = screen().rows;
    expect(idle!.props.accessibilityState).toEqual({ selected: true });
    expect(flat(idle!.props.style).backgroundColor).toBeDefined();
    expect(flat(web!.props.style).backgroundColor).toBeUndefined();
  });
  it("large text: the numbers under the name", () => {
    const under = (n: Node) => findAll(n, (x) => x.type === "View" && textOf(x).includes("web") && textOf(x).includes("1.0 GB")).length;
    expect(under(screen({ stacked: true }).rows[0]!)).toBe(1);
    expect(under(screen().rows[0]!)).toBe(0);
  });
  it("the computer is not reached, or no longer paired: a sentence, no old numbers, nothing asked", () => {
    const away = screen({ status: "closed" });
    expect(away.rows).toHaveLength(0);
    expect(textOf(away.tree)).toContain("MacBook Pro is not reached");
    expect(away.useUsage).toHaveBeenLastCalledWith("mbp", false);
    expect(textOf(screen({ paired: false }).tree)).toContain("Computer not found");
    // its last window closed while the connection still stands
    expect(textOf(screen({ tabs: false }).tree)).toContain("No tabs on MacBook Pro");
  });
});

describe("useUsage asks only while its screen is in front", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  const app = { currentState: "active" };
  function hook(answers: (PaneUsage[] | null)[], mod?: Record<string, unknown>) {
    let focus: (() => (() => void) | undefined) | undefined;
    let state: unknown;
    const usage = vi.fn(async () => answers.shift() ?? null);
    const m =
      mod ??
      load("ui/useUsage.ts", {
        "expo-router": { useFocusEffect: (f: typeof focus) => void (focus = f) },
        react: { useCallback: (f: unknown) => f, useState: (init: () => unknown) => ((state = init()), [state, (f: (s: unknown) => unknown) => void (state = f(state))]) },
        "react-native": { AppState: app },
        "@/runtime": { fleet: { usage } },
      });
    const mount = (on = true, h = "mbp") => {
      (m.useUsage as (h: string, on: boolean) => unknown)(h, on);
      return focus!();
    };
    return { usage, mount, state: () => state as { now: UsageMap | null; first: UsageMap | null } };
  }

  it("a second look soon, then every 2 s; none after it leaves", async () => {
    const half = [{ pane: 1, memory: MB }];
    const whole = [{ pane: 1, memory: MB, cpu: 3 }];
    const h = hook([half, whole, whole]);
    const leave = h.mount()!;
    await vi.advanceTimersByTimeAsync(0);
    expect(h.usage).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(600);
    expect(h.usage).toHaveBeenCalledTimes(2);
    expect(h.state().now!.get(1)!.cpu).toBe(3);
    await vi.advanceTimersByTimeAsync(1900);
    expect(h.usage).toHaveBeenCalledTimes(2);
    await vi.advanceTimersByTimeAsync(100);
    expect(h.usage).toHaveBeenCalledTimes(3);
    leave();
    await vi.advanceTimersByTimeAsync(10_000);
    expect(h.usage).toHaveBeenCalledTimes(3);
  });
  it("nothing asked while off or with the app in the background; a refusal keeps the last numbers", async () => {
    const h = hook([[{ pane: 1, memory: MB, cpu: 1 }], null]);
    expect(h.mount(false)).toBeUndefined();
    app.currentState = "background";
    const leave = h.mount()!;
    await vi.advanceTimersByTimeAsync(2000);
    expect(h.usage).not.toHaveBeenCalled();
    app.currentState = "active";
    await vi.advanceTimersByTimeAsync(4000);
    expect(h.usage).toHaveBeenCalledTimes(2);
    expect(h.state().now!.size).toBe(1);
    leave();
  });
  it("the list opens with the row's fresh numbers, not with old ones or another computer's", async () => {
    const h = hook([[{ pane: 1, memory: MB, cpu: 1 }]]);
    h.mount()!();
    await vi.advanceTimersByTimeAsync(0);
    h.mount()!();
    expect(h.state().now).toBeNull(); // the first one left before its answer
    const h2 = hook([[{ pane: 1, memory: MB, cpu: 1 }]]);
    const leave = h2.mount()!;
    await vi.advanceTimersByTimeAsync(0);
    leave();
    h2.mount()!();
    expect(h2.state().now!.size).toBe(1);
    h2.mount(true, "other")!();
    expect(h2.state().now).toBeNull();
    await vi.advanceTimersByTimeAsync(7000);
    h2.mount()!();
    expect(h2.state().now).toBeNull();
  });
});
