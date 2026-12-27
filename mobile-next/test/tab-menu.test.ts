import { describe, expect, it, vi } from "vitest";
import { homeMoves } from "../src/allTabs";
import type { TabRow } from "../src/now";
import { stubColors } from "./helpers/themeStub";
import { findAll, flat, load, render, textOf, uiDeps, type Node } from "./helpers/render";

// What a hold on a tab opens (ui/TabMenu.tsx, the HigHoldNew board).

function menu(os: "ios" | "android", o: { inSheet?: boolean; visible?: boolean } = {}) {
  const deps = uiDeps(os, { "./useCloseOnLock": { useCloseOnLock: () => {} } });
  deps["react-native"] = { ...(deps["react-native"] as object), Modal: "Modal", StyleSheet: { absoluteFill: {} } };
  const { TabMenu } = load("ui/TabMenu.tsx", deps) as { TabMenu: unknown };
  const calls: string[] = [];
  const onDismiss = vi.fn(() => void calls.push("dismiss"));
  const act = (label: string) => () => void calls.push(label);
  const items = [
    { icon: "terminal", label: "Open", onPress: act("Open") },
    { icon: "newPane", label: "Split Pane", onPress: act("Split Pane") },
    { icon: "arrowUp", label: "Move Up" },
    { icon: "arrowDown", label: "Move Down", onPress: act("Move Down") },
    { icon: "close", label: "Close Tab", destructive: true, onPress: act("Close Tab") },
  ];
  const tree = render({ type: TabMenu, props: { title: "project1", head: { mark: null, state: null }, preview: null, items, visible: o.visible ?? true, inSheet: o.inSheet, onDismiss, children: [] } }) as Node;
  const item = (label: string) => findAll(tree, (n) => n.props.accessibilityRole === "menuitem" && n.props.accessibilityLabel === label)[0]!;
  const press = (label: string) => (item(label).props.onPress as () => void)();
  return { tree, item, press, calls, onDismiss };
}

describe("the tab menu", () => {
  it("the items in order at 44 pt, Close Tab last and red, one that cannot be done dim", () => {
    const m = menu("ios");
    const all = findAll(m.tree, (n) => n.props.accessibilityRole === "menuitem");
    expect(all.map(textOf)).toEqual(["Open", "Split Pane", "Move Up", "Move Down", "Close Tab"]);
    for (const i of all) expect(flat(i.props.style).minHeight).toBe(44);
    expect(flat(findAll(m.item("Close Tab"), (n) => n.type === "Text")[0]!.props.style).color).toBe(stubColors.error);
    expect(m.item("Move Up").props).toMatchObject({ disabled: true, accessibilityState: { disabled: true } });
  });

  it("each closes the menu, then acts; on iOS Close Tab waits until the menu is gone (it can ask in a sheet)", () => {
    const m = menu("ios");
    m.press("Open");
    expect(m.calls).toEqual(["dismiss", "Open"]);
    m.press("Close Tab");
    expect(m.calls).toEqual(["dismiss", "Open", "dismiss"]);
    (m.tree.props.onDismiss as () => void)();
    (m.tree.props.onDismiss as () => void)();
    expect(m.calls).toEqual(["dismiss", "Open", "dismiss", "Close Tab"]);
    // neither tells that it has gone: at once
    for (const at of [menu("android"), menu("ios", { inSheet: true })]) {
      at.press("Close Tab");
      expect(at.calls).toEqual(["dismiss", "Close Tab"]);
    }
  });

  it("inside a sheet no second Modal, and nothing while it is shut", () => {
    expect(findAll(menu("ios", { inSheet: true }).tree, (n) => n.type === "Modal")).toHaveLength(0);
    expect(menu("ios", { inSheet: true, visible: false }).tree).toBeNull();
  });

  it("a tap beside it and VoiceOver's escape close it", () => {
    const m = menu("ios");
    (findAll(m.tree, (n) => n.props.accessibilityLabel === "Close menu")[0]!.props.onPress as () => void)();
    const box = findAll(m.tree, (n) => n.props.accessibilityViewIsModal === true)[0]!;
    (box.props.onAccessibilityEscape as () => void)();
    expect(m.calls).toEqual(["dismiss", "dismiss"]);
  });
});

describe("Move Up and Move Down on Tabs (sorted by state first)", () => {
  const row = (key: string, kind: string, index: number, pinned = false) => ({ key, kind, tab: { index, pinned } }) as unknown as TabRow;
  const rows = [row("a", "needs", 5), row("b", "idle", 0, true), row("c", "idle", 1), row("d", "idle", 3), row("e", "idle", 4)];
  it("go to the computer's place of the row beside it", () => {
    expect(homeMoves(rows, rows[3]!)).toEqual({ up: 1, down: 4 });
  });
  it("are off where the list would not change: another state, pinned beside not pinned, the ends, a row that is gone", () => {
    expect(homeMoves(rows, rows[0]!)).toEqual({ up: null, down: null });
    expect(homeMoves(rows, rows[1]!)).toEqual({ up: null, down: null });
    expect(homeMoves(rows, rows[2]!)).toEqual({ up: null, down: 3 });
    expect(homeMoves(rows, rows[4]!)).toEqual({ up: 3, down: null });
    expect(homeMoves(rows, row("x", "idle", 9))).toEqual({ up: null, down: null });
  });
});
