import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import * as model from "../src/aiLimits";
import { tapTarget } from "../src/notify";
import type { AiAccount, AiLimit } from "../src/protocol/types";
import { flat, findAll, load, render, textOf, uiDeps, type Node } from "./helpers/render";
import { stubColors, themeStub } from "./helpers/themeStub";
import { paletteFrom } from "../src/ui/palette";
import { PHONE_LIGHT } from "../src/themes.phone";

// AI limits (the LimitsPhone boards): the texts are the computer's, the phone lays them out.

const limit = (extra: Partial<AiLimit> = {}): AiLimit => ({ name: "5-hour", used: 0.62, pace: 0.67, percent: "62% used", reset: "resets 11:20", near: false, ...extra });
const account = (extra: Partial<AiAccount> = {}): AiAccount => ({ name: "Claude", who: "user@example.com", age: "2 min ago", rows: [limit()], ...extra });
const many = (n: number) => Array.from({ length: n }, (_, i) => account({ who: `user${i}@example.com` }));

describe("the words", () => {
  it("each limit is read as one sentence, an account as its name, address and age", () => {
    expect(model.limitSpoken(limit({ runs_out: "Runs out at 10:50, 30 min early" }))).toBe("5-hour limit, 62% used, resets 11:20, Runs out at 10:50, 30 min early");
    expect(model.limitSpoken({ name: "7-day", used: 0, percent: "0% used", near: false })).toBe("7-day limit, 0% used");
    expect(model.accountSpoken(account())).toBe("Claude, user@example.com, 2 min ago");
    expect(model.accountSpoken({ name: "Claude", who: "", rows: [] })).toBe("Claude");
  });
  it("an expired sign-in names the computer; another note is the computer's own", () => {
    expect(model.accountNote(account({ sign_in: true, note: "The sign-in has expired." }), "MacBook Pro")).toBe("The sign-in has expired. Sign in again on MacBook Pro.");
    expect(model.accountNote(account({ name: "OpenCode", sign_in: true, note: "The API key is not accepted." }), "MacBook Pro")).toBe("The API key is not accepted. Enter a new key on MacBook Pro.");
    expect(model.accountNote(account({ note: "ChatGPT did not answer. Rift tries again by itself." }), "x")).toBe("ChatGPT did not answer. Rift tries again by itself.");
    expect(model.accountNote(account(), "x")).toBeNull();
  });
});

describe("a tapped alert", () => {
  const tap = (data: unknown, id = "n1") => ({ notification: { request: { identifier: id, content: { data } } } });
  it("opens the limits once, without a pane; a pane's alert still opens its pane", () => {
    const seen = new Set<string>();
    expect(tapTarget(tap({ host: "K", limits: true }), seen)).toEqual({ host: "K", limits: true });
    expect(tapTarget(tap({ host: "K", limits: true }), seen)).toBeNull();
    expect(tapTarget(tap({ limits: true }, "n2"), seen)).toBeNull();
    expect(tapTarget(tap({ host: "K", limits: false }, "n3"), seen)).toBeNull();
    expect(tapTarget(tap({ host: "K", pane: 12 }, "n4"), seen)).toEqual({ host: "K", pane: 12 });
  });
});

function screen({ status = "open", features = ["ai-limits"], accounts = [account()] as AiAccount[] | null, silent = false, paired = true, ready = true, stacked = false, colors = stubColors } = {}) {
  const host = { record: { key: "mbp", name: "MacBook Pro" }, conn: { status, failure: null }, welcome: { features } };
  const router = { back: vi.fn() };
  const useAiLimits = vi.fn((_h: string, _on: boolean) => ({ accounts, silent }));
  const deps = uiDeps("ios", {
    react: { memo: (c: unknown) => c, useEffect: () => {} },
    "expo-router": { useRouter: () => router, useLocalSearchParams: () => ({ key: "mbp" }) },
    "@/aiLimits": model,
    "@/fleet": { hasFeature: (h: typeof host | undefined, f: string) => !!h?.welcome.features.includes(f) },
    "@/runtime": { useApp: () => ({ ready, hosts: paired ? [host] : [] }), useLock: () => ({ locked: false, covered: false }) },
    "@/ui/connStatus": { awayTitle: (_c: unknown, name: string) => `Can’t reach ${name}` },
    "@/ui/SheetFrame": { SheetFrame: "SheetFrame" },
    "@/ui/StatusMark": { WaitCursor: "WaitCursor" },
    "@/ui/theme": { ...(themeStub as object), makeStyles: (f: (c: typeof colors) => object) => () => f(colors), useStacked: () => stacked },
    "@/ui/useActionScope": { useActionScope: () => ({ leave: () => true }) },
    "@/ui/useAiLimits": { useAiLimits },
  });
  // the route is the sheet for its `key`
  deps["@/ui/AiLimitsSheet"] = load("ui/AiLimitsSheet.tsx", deps);
  const { default: Screen } = load("app/ai-limits.tsx", deps) as { default: () => unknown };
  const tree = render({ type: Screen, props: { children: [] } }) as Node;
  const limits = findAll(tree, (n) => n.type === "View" && / limit, /.test(String(n.props.accessibilityLabel)));
  const heads = findAll(tree, (n) => n.props?.accessibilityRole === "header");
  return { tree, router, useAiLimits, limits, heads, waits: findAll(tree, (n) => n.type === "WaitCursor").length };
}
const styleOf = (n: Node, i: number) => flat((n.props.children as Node[]).flat().filter(Boolean)[i]!.props.style);
/** A limit's bar: its track, the fill and the pace mark. */
const bar = (l: Node) => findAll(l, (n) => n.type === "View" && flat(n.props.style).height === 4 && flat(n.props.style).marginTop === 8)[0]!;

describe("the sheet", () => {
  it("the computer under the title; an account's name, address and age; a limit's percent, reset and bar", () => {
    const t = screen();
    expect(t.tree.props).toMatchObject({ title: "AI Limits", subtitle: "MacBook Pro", board: "allTabs", fit: true });
    expect(textOf(t.heads[0])).toBe("Claudeuser@example.com2 min ago");
    expect(textOf(t.limits[0])).toBe("5-hour62% usedResets 11:20");
    expect(t.limits[0]!.props).toMatchObject({ accessible: true, accessibilityLabel: "5-hour limit, 62% used, resets 11:20" });
    expect(styleOf(bar(t.limits[0]!), 0)).toMatchObject({ width: "62%", height: 4, backgroundColor: stubColors.textBright });
    expect(styleOf(bar(t.limits[0]!), 1)).toMatchObject({ left: "67%", width: 2, height: 12, marginLeft: -1 });
    (t.tree.props.onClose as () => void)();
    expect(t.router.back).toHaveBeenCalledOnce();
  });
  it("pacing off: no mark; no reset: no words for it", () => {
    const t = screen({ accounts: [account({ rows: [limit({ pace: undefined, reset: undefined })] })] });
    expect((bar(t.limits[0]!).props.children as unknown[]).filter(Boolean)).toHaveLength(1);
    expect(textOf(t.limits[0])).toBe("5-hour62% used");
  });
  it("near: the bar and the percent in amber; Runs out in amber under a plain bar", () => {
    const [near, early] = screen({ accounts: [account({ rows: [limit({ used: 0.92, percent: "92% used", near: true }), limit({ runs_out: "Runs out at 10:50, 30 min early" })] })] }).limits;
    const ink = (l: Node, text: string) => flat(findAll(l, (n) => n.type === "Text" && textOf(n) === text)[0]!.props.style).color;
    expect([styleOf(bar(near!), 0).backgroundColor, ink(near!, "92% used")]).toEqual([stubColors.warning, stubColors.warning]);
    expect([styleOf(bar(early!), 0).backgroundColor, ink(early!, "62% used")]).toEqual([stubColors.textBright, stubColors.textBright]);
    expect(ink(early!, "Runs out at 10:50, 30 min early")).toBe(stubColors.warning);
  });
  it("0, 1, 4, 20 and 100 accounts", () => {
    expect([1, 4, 20, 100].map((n) => screen({ accounts: many(n) }).heads.length)).toEqual([1, 4, 20, 100]);
    const none = screen({ accounts: [] });
    expect(textOf(none.tree)).toBe("No accounts yet. Add one on MacBook Pro: Settings, AI limits.");
    expect(none.heads).toHaveLength(0);
  });
  it("an expired sign-in and a note stand under the account, with the limits that were read before", () => {
    const text = textOf(screen({ accounts: [account({ rows: [], sign_in: true, note: "The sign-in has expired." }), account({ note: "ChatGPT did not answer. Rift tries again by itself." })] }).tree);
    expect(text).toContain("The sign-in has expired. Sign in again on MacBook Pro.");
    expect(text).toContain("Resets 11:20ChatGPT did not answer. Rift tries again by itself.");
  });
  it("a very long address is cut in its middle on one line; at large text sizes the parts stand under each other", () => {
    const who = `${"long-address-".repeat(20)}@example.com`;
    const cell = (stacked: boolean) => {
      const t = screen({ stacked, accounts: [account({ who })] });
      return { who: findAll(t.heads[0], (n) => n.type === "Text" && textOf(n) === who)[0]!, head: flat(t.heads[0]!.props.style), line: styleOf(t.limits[0]!, 0) };
    };
    expect(cell(false).who.props).toMatchObject({ numberOfLines: 1, ellipsizeMode: "middle" });
    expect([cell(false).head.flexDirection, cell(false).line.flexDirection]).toEqual(["row", "row"]);
    expect(cell(true).who.props.numberOfLines).toBe(2);
    expect([cell(true).head.flexDirection, cell(true).line.flexDirection]).toEqual(["column", "column"]);
  });
  it("light: the colours of the light palette", () => {
    const light = paletteFrom(PHONE_LIGHT);
    const t = screen({ colors: light, accounts: [account({ rows: [limit(), limit({ near: true })] })] });
    expect(t.limits.map((l) => styleOf(bar(l), 0).backgroundColor)).toEqual([light.textBright, light.warning]);
    expect(light.textBright).not.toBe(stubColors.textBright);
  });
  it("offline, an older computer, one no longer paired: a sentence, no limits, nothing asked", () => {
    const cases: [ReturnType<typeof screen>, string][] = [
      [screen({ status: "closed" }), "Can’t reach MacBook Pro"],
      [screen({ features: ["usage"] }), "Update Rift on MacBook Pro to see its AI limits here."],
      [screen({ paired: false }), "Computer not found"],
    ];
    for (const [t, words] of cases) {
      expect(textOf(t.tree)).toBe(words);
      expect(t.waits).toBe(0);
      expect(t.useAiLimits).toHaveBeenLastCalledWith("mbp", false);
    }
  });
  it("waits for the first answer, for the connection, and for the app's start (an alert's tap); then says that none came", () => {
    for (const t of [screen({ accounts: null }), screen({ status: "connecting" }), screen({ ready: false, paired: false })]) {
      expect(t.waits).toBe(1);
      expect(textOf(t.tree)).toBe("");
    }
    expect(textOf(screen({ accounts: null, silent: true }).tree)).toBe("MacBook Pro did not answer. Rift tries again by itself.");
    // a later question without an answer keeps what there is
    expect(screen({ silent: true }).limits).toHaveLength(1);
  });
});

describe("useAiLimits asks only while its screen is in front", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  const app = { currentState: "active" };
  type Seen = { accounts: AiAccount[] | null; silent: boolean };
  function hook(answers: (AiAccount[] | null)[]) {
    let focus: (() => (() => void) | undefined) | undefined;
    let state: unknown;
    const aiLimits = vi.fn(async () => answers.shift() ?? null);
    const m = load("ui/useAiLimits.ts", {
      "expo-router": { useFocusEffect: (f: typeof focus) => void (focus = f) },
      react: {
        useCallback: (f: unknown) => f,
        useState: (init: () => unknown) => ((state = init()), [state, (f: unknown) => void (state = typeof f === "function" ? (f as (s: unknown) => unknown)(state) : f)]),
      },
      "react-native": { AppState: app },
      "@/runtime": { fleet: { aiLimits } },
    });
    const mount = (on = true, h = "mbp") => {
      (m.useAiLimits as (h: string, on: boolean) => unknown)(h, on);
      return focus!();
    };
    return { aiLimits, mount, state: () => state as Seen };
  }

  it("at once, then every 30 s; none after it leaves", async () => {
    const h = hook([many(1), many(2)]);
    const leave = h.mount()!;
    await vi.advanceTimersByTimeAsync(0);
    expect(h.state().accounts).toHaveLength(1);
    await vi.advanceTimersByTimeAsync(29_900);
    expect(h.aiLimits).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(100);
    expect(h.state().accounts).toHaveLength(2);
    leave();
    await vi.advanceTimersByTimeAsync(120_000);
    expect(h.aiLimits).toHaveBeenCalledTimes(2);
  });
  it("no answer: says so, keeps the accounts, asks again after 5 s", async () => {
    const h = hook([many(1), null, many(3)]);
    const leave = h.mount()!;
    await vi.advanceTimersByTimeAsync(30_000);
    expect(h.state()).toMatchObject({ silent: true, accounts: [{}] });
    await vi.advanceTimersByTimeAsync(5_000);
    expect(h.state()).toMatchObject({ silent: false, accounts: [{}, {}, {}] });
    leave();
  });
  it("nothing asked while off or with the app in the background, and that is no missing answer", async () => {
    const h = hook([many(1)]);
    expect(h.mount(false)).toBeUndefined();
    app.currentState = "background";
    const leave = h.mount()!;
    await vi.advanceTimersByTimeAsync(5_000);
    expect(h.aiLimits).not.toHaveBeenCalled();
    expect(h.state()).toEqual({ accounts: null, silent: false });
    app.currentState = "active";
    await vi.advanceTimersByTimeAsync(5_000);
    expect(h.state().accounts).toHaveLength(1);
    leave();
  });
  it("the sheet opens with the row's accounts, not with old ones or another computer's", async () => {
    const h = hook([many(4)]);
    const leave = h.mount()!;
    await vi.advanceTimersByTimeAsync(0);
    leave();
    h.mount()!();
    expect(h.state().accounts).toHaveLength(4);
    h.mount(true, "other")!();
    expect(h.state().accounts).toBeNull();
    await vi.advanceTimersByTimeAsync(61_000);
    h.mount()!();
    expect(h.state().accounts).toBeNull();
  });
});
