import { readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import { awayText, chipWords, paneMark, rowTwoShown } from "../src/topBar";
import { computerLine } from "../src/ui/connLabel";
import type { ConnState } from "../src/protocol/client";
import { stubColors } from "./helpers/themeStub";
import { findAll, flat, load, render, textOf, uiDeps, type Node } from "./helpers/render";

// The pane's top bar: row 1 always, when row 2 shows, what row 2's chips say,
// what the computer reads while it is not connected, and the ⋯ menu.

describe("row 2 goes while something is typed in", () => {
  const at = { keyboard: false, keyPanel: false, finding: false, away: false };
  it("hides for the keyboard or the key panel; shows with both closed", () => {
    expect(rowTwoShown(at)).toBe(true);
    expect(rowTwoShown({ ...at, keyboard: true })).toBe(false);
    expect(rowTwoShown({ ...at, keyPanel: true })).toBe(false);
  });
  it("stays through Find, and for what is wrong while the computer is away", () => {
    expect(rowTwoShown({ ...at, keyboard: true, finding: true })).toBe(true);
    expect(rowTwoShown({ ...at, keyboard: true, away: true })).toBe(true);
  });
  it("what it says while the computer is away: offline in words, any other reason after the name", () => {
    expect(awayText("MacBook Pro", "Offline")).toBe("MacBook Pro is offline");
    expect(awayText("MacBook Pro", "Reconnecting…")).toBe("MacBook Pro is offline");
    expect(awayText("MacBook Pro", "Pair again")).toBe("MacBook Pro · Pair again");
  });
});

describe("row 2's chips", () => {
  const short = (...p: [string, string][]) => p.map(([text, color]) => ({ text, color }));
  it("the folder says nothing (its icon), the changes their lines without the file count, a branch its short words", () => {
    expect(chipWords({ id: "cwd", short: short(["~/code/api", "text"]) })).toEqual([]);
    expect(chipWords({ id: "git_diff", short: short(["3", "text"], ["+23", "success"], ["−2", "error"]) }).map((p) => p.text)).toEqual(["+23", "−2"]);
    expect(chipWords({ id: "git_branch", short: short(["main", "text"], ["•", "textDim"]) }).map((p) => p.text)).toEqual(["main", "•"]);
  });
  it("the pill's pane mark: 1/2 for the first of two panes, none for a tab of one", () => {
    expect(paneMark(0, 2)).toBe("1/2");
    expect(paneMark(2, 3)).toBe("3/3");
    expect(paneMark(0, 1)).toBeNull();
    expect(paneMark(-1, 2)).toBeNull();
  });
});

describe("the computer in row 1 while it is not connected (Top bar · Offline)", () => {
  const conn = (c: Partial<ConnState>): ConnState =>
    ({ status: "open", attempt: 0, retryInMs: null, error: null, failure: null, address: null, path: null, paths: [], since: null, retryAt: null, closing: null, ...c }) as ConnState;
  it("connected: the name alone", () => {
    expect(computerLine(conn({}), "MacBook Pro")).toEqual({ live: true, label: "MacBook Pro", trying: false, state: null });
  });
  it("trying again: amber, Reconnecting… (connecting, or closed with a retry booked)", () => {
    for (const c of [conn({ status: "connecting", attempt: 2 }), conn({ status: "closed", retryInMs: 3000 }), conn({ status: "closed", retryAt: 1 }), conn({ status: "idle" })])
      expect(computerLine(c, "MacBook Pro")).toEqual({ live: false, label: "MacBook Pro · Reconnecting…", trying: true, state: "Reconnecting…" });
  });
  it("updating, the phone offline, and stopped for good each say so (without the cursor once stopped)", () => {
    expect(computerLine(conn({ status: "connecting", closing: { reason: "update", backInS: 5, at: 0 } }), "MacBook Pro").label).toBe("MacBook Pro · Updating…");
    expect(computerLine(conn({ status: "offline" }), "MacBook Pro")).toEqual({ live: false, label: "MacBook Pro · Offline", trying: true, state: "Offline" });
    expect(computerLine(conn({ status: "closed" }), "MacBook Pro")).toEqual({ live: false, label: "MacBook Pro · Offline", trying: false, state: "Offline" });
    // failed for a known reason: why, in the old failure card's few words
    expect(computerLine(conn({ status: "failed", failure: "gave_up" }), "MacBook Pro")).toEqual({ live: false, label: "MacBook Pro · Can’t reach", trying: false, state: "Can’t reach" });
  });
  it("stopped for good: every known reason short, after the name; an unknown one reads Offline", () => {
    const why = (failure: ConnState["failure"]) => computerLine(conn({ status: "failed", failure }), "MacBook Pro").label;
    expect(why("host_quit")).toBe("MacBook Pro · Rift quit");
    expect(why("unreachable")).toBe("MacBook Pro · Can’t reach");
    expect(why("auth")).toBe("MacBook Pro · Pair again");
    expect(why("key_mismatch")).toBe("MacBook Pro · Key mismatch");
    expect(why("version")).toBe("MacBook Pro · Update Rift");
    expect(why(null)).toBe("MacBook Pro · Offline");
    // a reason is only for a client that stopped: retrying after Rift quit still reads Reconnecting…
    expect(computerLine(conn({ status: "connecting", failure: "host_quit" }), "MacBook Pro").label).toBe("MacBook Pro · Reconnecting…");
  });
});

describe("the ⋯ menu (Top bar · ⋯ menu)", () => {
  const { MoreMenu } = load(
    "ui/MoreMenu.tsx",
    uiDeps("ios", {
      "react-native": { ...(uiDeps("ios")["react-native"] as object), Modal: "Modal" },
      "./ControlRow": { KEY_MIN_FONT_SCALE: 0.6 },
      "./LongLinesRow": { LongLinesRow: "LongLinesRow" },
      "@/paneView": { keptZoom: { value: 1 }, onKeptZoom: () => () => {}, setKeptZoom: (z: number) => z, ZOOM_MIN: 0.6, ZOOM_MAX: 2, zoomPercent: (z: number) => `${Math.round(z * 100)}%`, zoomStep: (z: number) => z },
    }),
  ) as { MoreMenu: (p: object) => unknown };
  const all = () => ({ onNewTab: vi.fn(), onSplit: vi.fn(), onClosePane: vi.fn(), onCloseTab: vi.fn(), onFind: vi.fn(), onSelectAll: vi.fn(), onSettings: vi.fn(), onThisPane: vi.fn() });
  const draw = (p: object) => render({ type: MoreMenu, props: { top: 100, visible: true, onDismiss: vi.fn(), children: [], ...p } }) as Node;
  const item = (tree: Node, label: string) => findAll(tree, (n) => n.type === "Pressable" && n.props.accessibilityRole === "menuitem" && String(n.props.accessibilityLabel).startsWith(label))[0]!;
  it("two tiles (New Tab, Split Pane), then Find, Select All Output, Text Size with its value, This Pane, Settings; Close Pane and Close Tab last, in red words", () => {
    const tree = draw(all());
    const items = findAll(tree, (n) => n.type === "Pressable" && n.props.accessibilityRole === "menuitem").map((n) => n.props.accessibilityLabel);
    expect(items).toEqual(["New Tab", "Split Pane", "Find", "Select All Output", "Text Size, 100%", "This Pane", "Settings", "Close Pane", "Close Tab"]);
    const menu = findAll(tree, (n) => n.props.accessibilityRole === "menu")[0]!;
    expect(flat(menu.props.style)).toMatchObject({ top: 100, right: 4, width: 268, borderRadius: 12, backgroundColor: stubColors.menu });
    const red = item(tree, "Close Tab");
    // destructive (R5): red words and icon on the same neutral fill as the others, never a red fill
    expect(flat(red.props.style).backgroundColor).toBe(stubColors.surface);
    expect(flat(item(tree, "New Tab").props.style).backgroundColor).toBe(stubColors.surface);
    expect(flat(findAll(red, (n) => n.type === "Text")[0]!.props.style).color).toBe(stubColors.error);
    expect(findAll(red, (n) => n.type === "Icon")[0]!.props.color).toBe(stubColors.error);
    expect(textOf(item(tree, "Text Size"))).toContain("100%");
  });
  it("each item closes the menu, then does its one thing", () => {
    const fns = all();
    const onDismiss = vi.fn();
    const tree = draw({ ...fns, onDismiss });
    for (const [label, fn] of [["New Tab", fns.onNewTab], ["Split Pane", fns.onSplit], ["Close Pane", fns.onClosePane], ["Close Tab", fns.onCloseTab], ["Find", fns.onFind], ["Select All Output", fns.onSelectAll], ["This Pane", fns.onThisPane], ["Settings", fns.onSettings]] as const) {
      onDismiss.mockClear();
      (item(tree, label).props.onPress as () => void)();
      // a close may ask in a sheet of its own: iOS drops a Modal presented while the menu still goes
      const waits = label.startsWith("Close");
      expect(fn, label).toHaveBeenCalledTimes(waits ? 0 : 1);
      (tree.props.onDismiss as () => void)();
      expect(fn, label).toHaveBeenCalledOnce();
      expect(onDismiss, label).toHaveBeenCalledOnce();
    }
  });
  it("the menu stays mounted while it goes (its going is told to it), so the close's question is asked", () => {
    const pane = readFileSync(new URL("../src/app/host/[key]/pane/[id].tsx", import.meta.url), "utf8");
    expect(pane).toMatch(/<MoreMenu\s[^>]*?visible=\{moreUp\}/);
    expect(pane).not.toMatch(/moreUp \? \(/);
    expect(draw({ ...all(), visible: false }).props.visible).toBe(false);
  });
  it("closes on a tap outside it and on VoiceOver's escape (the menu is modal to it, so the backdrop is out of reach)", () => {
    const onDismiss = vi.fn();
    const tree = draw({ ...all(), onDismiss });
    (findAll(tree, (n) => n.props.accessibilityLabel === "Close menu")[0]!.props.onPress as () => void)();
    const menu = findAll(tree, (n) => n.props.accessibilityRole === "menu")[0]!;
    expect(menu.props.accessibilityViewIsModal).toBe(true);
    (menu.props.onAccessibilityEscape as () => void)();
    expect(onDismiss).toHaveBeenCalledTimes(2);
  });
  it("a tab of one pane has no Close Pane: Close Tab closes it; an action that cannot be done is dim", () => {
    const fns = { ...all(), onClosePane: undefined };
    expect(item(draw(fns), "Close Pane")).toBeUndefined();
    const close = item(draw({ ...fns, onCloseTab: undefined }), "Close Tab");
    expect(close.props.disabled).toBe(true);
    expect(close.props.accessibilityState).toEqual({ disabled: true });
    expect(flat(close.props.style).opacity).toBe(0.4);
  });
  it("the pane wires each item: Close pane only for a tab of several, Select all output to the terminal", () => {
    const pane = readFileSync(new URL("../src/app/host/[key]/pane/[id].tsx", import.meta.url), "utf8");
    expect(pane).toContain('const menuClosePane = closeable && loc.tab.panes.length > 1 ? () => onClose(paneId, "pane") : undefined;');
    expect(pane).toContain('const menuCloseTab = closeable ? () => onClose(paneId, "tab") : undefined;');
    expect(pane).toContain("selectAll={selectAllAsk}");
    expect(pane).toContain('onSettings={() => router.push("/settings")}');
    // This pane on every pane, an agent's too (the +N chip shows only with more chips)
    expect(pane).toContain("onThisPane={host ? openThisPane : undefined}");
    expect(readFileSync(new URL("../src/ui/StreamTerminal.tsx", import.meta.url), "utf8")).toMatch(/if \(selectAll > 0\) void term\.current\?\.selectAll\(\);/);
  });
});
