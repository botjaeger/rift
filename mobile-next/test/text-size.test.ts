import { readFileSync } from "node:fs";
import { afterEach, describe, expect, it, vi } from "vitest";
import * as paneView from "../src/paneView";
import { keptZoom, onKeptZoom, setKeptZoom, ZOOM_MAX, ZOOM_MIN, zoomStep } from "../src/paneView";
import { findAll, load, react, render, textOf, uiDeps, type Node } from "./helpers/render";
import { stubColors } from "./helpers/themeStub";

// Text size in This pane over a full-screen program (the UxThisPane board: "Text size  100 %  ›";
// pinch stays): the same kept zoom the pinch changes, within its bounds.

afterEach(() => {
  setKeptZoom(1);
});

describe("the kept zoom", () => {
  it("is set clamped, as a pinch keeps it, and every follower hears the change", () => {
    const heard = vi.fn();
    const off = onKeptZoom(heard);
    expect(setKeptZoom(1.3)).toBe(1.3);
    expect(keptZoom.value).toBe(1.3);
    expect(setKeptZoom(9)).toBe(ZOOM_MAX);
    expect(setKeptZoom(0.1)).toBe(ZOOM_MIN);
    expect(setKeptZoom(NaN)).toBe(1);
    expect(heard.mock.calls.map((c) => c[0])).toEqual([1.3, ZOOM_MAX, ZOOM_MIN, 1]);
    off();
    setKeptZoom(1.5);
    expect(heard).toHaveBeenCalledTimes(4);
  });

  it("the terminal view keeps its zoom through it and follows it (the menu's change shows at once)", () => {
    const view = readFileSync(new URL("../src/ui/StreamTerminal.tsx", import.meta.url), "utf8");
    expect(view).toContain("useEffect(() => onKeptZoom(setZoomState), [])");
    expect(view).toContain("setKeptZoom(z);");
    // the native view takes the kept zoom, and a pinch there comes back to it
    expect(view).toContain("zoom={zoom}");
    expect(view).toContain("onZoom={onZoom}");
    expect(view).not.toMatch(/keptZoom\.value = /);
  });

  it("the terminal view's − and + stop at the kept zoom's bounds, as the menu's do", () => {
    const view = readFileSync(new URL("../src/ui/StreamTerminal.tsx", import.meta.url), "utf8");
    expect(view).toContain("disabled={zoom <= ZOOM_MIN}");
    expect(view).toContain("disabled={zoom >= ZOOM_MAX}");
    expect(view).toContain("zoom <= ZOOM_MIN && styles.disabled");
    expect(view).toContain("zoom >= ZOOM_MAX && styles.disabled");
    // no copy of the bounds
    expect(view).not.toMatch(/zoom [<>]= (0\.6|2)\b/);
  });
});

/** The menu row, opened (`open` is the component's one boolean state) or not. */
function draw(open: boolean) {
  const deps = uiDeps("ios", { "@/paneView": paneView, "expo-router": { useRouter: () => ({}) } });
  deps.react = { ...react, useState: (initial: unknown) => [initial === false ? open : typeof initial === "function" ? (initial as () => unknown)() : initial, () => {}] };
  const { TextSizeMenu } = load("ui/TextSizeMenu.tsx", deps) as { TextSizeMenu: (p: object) => unknown };
  return render({ type: TextSizeMenu, props: { children: [] } });
}
const byLabel = (tree: unknown, label: string): Node => {
  // the first: "Text size" is the row, then (opened) the adjustable control
  const found = findAll(tree, (n) => n.props.accessibilityLabel === label);
  expect(found.length, label).toBeGreaterThan(0);
  return found[0]!;
};

describe("Text size in This pane", () => {
  it("is a settings row (no icon: the ThisPaneScreen board), its detail, the size as its value and a chevron, closed until tapped", () => {
    const tree = draw(false);
    const row = byLabel(tree, "Text size, 100%");
    expect(row.props.accessibilityRole).toBe("button");
    expect(row.props.accessibilityHint).toBe("Pinch the screen, or here");
    expect(row.props.accessibilityState).toEqual({ expanded: false, disabled: false });
    expect(textOf(row)).toBe("Text sizePinch the screen, or here100%");
    expect(findAll(row, (n) => n.type === "Icon").map((n) => n.props.name)).toEqual(["forward"]);
    expect(findAll(tree, (n) => n.props.accessibilityRole === "adjustable")).toHaveLength(0);
  });

  it("opened: − size + as one adjustable control, and Reset", () => {
    setKeptZoom(1.3);
    const tree = draw(true);
    const adj = findAll(tree, (n) => n.props.accessibilityRole === "adjustable");
    expect(adj).toHaveLength(1);
    const a = adj[0]!;
    expect(a.props.accessible).toBe(true);
    expect(a.props.accessibilityLabel).toBe("Text size");
    expect(a.props.accessibilityValue).toEqual({ min: 60, max: 200, now: 130, text: "130%" });
    expect((a.props.accessibilityActions as { name: string }[]).map((x) => x.name)).toEqual(["increment", "decrement"]);
    expect(textOf(a)).toBe("−130%+");
    expect(byLabel(tree, "Reset text size").props.accessibilityRole).toBe("button");
  });

  it("− and + step the kept zoom as the terminal view's buttons, within the bounds", () => {
    const tree = draw(true);
    (byLabel(tree, "Larger text").props.onPress as () => void)();
    expect(keptZoom.value).toBeCloseTo(zoomStep(1, 1));
    (byLabel(tree, "Smaller text").props.onPress as () => void)();
    expect(keptZoom.value).toBeCloseTo(zoomStep(1, -1));
    setKeptZoom(ZOOM_MAX);
    const top = draw(true);
    expect(byLabel(top, "Larger text").props.disabled).toBe(true);
    expect(byLabel(top, "Smaller text").props.disabled).toBeFalsy();
    (byLabel(top, "Reset text size").props.onPress as () => void)();
    expect(keptZoom.value).toBe(1);
    expect(byLabel(draw(true), "Reset text size").props.disabled).toBe(true);
  });

  it("a screen reader's increment and decrement change it too", () => {
    const heard = vi.fn();
    const off = onKeptZoom(heard);
    const act = (name: string) =>
      (findAll(draw(true), (n) => n.props.accessibilityRole === "adjustable")[0]!.props.onAccessibilityAction as (e: object) => void)({ nativeEvent: { actionName: name } });
    act("increment");
    expect(keptZoom.value).toBeCloseTo(1.15);
    act("decrement");
    expect(keptZoom.value).toBeCloseTo(1);
    act("activate");
    expect(heard).toHaveBeenCalledTimes(2);
    off();
  });
});

describe("Text size opened (the ThisPaneScreen board)", () => {
  it("drops the › and draws − size + and Reset as the kit's small buttons, the size in mono", () => {
    const tree = draw(true);
    const row = byLabel(tree, "Text size, 100%");
    expect(findAll(row, (n) => n.type === "Icon")).toHaveLength(0);
    const buttons = findAll(tree, (n) => n.type === "Pressable" && ["Smaller text", "Larger text", "Reset text size"].includes(n.props.accessibilityLabel as string));
    expect(buttons.map((n) => textOf(n))).toEqual(["−", "+", "Reset"]);
    // the kit's small button: 34 pt (its 44 by hit slop), − and + 52 wide
    for (const b of buttons) expect(JSON.stringify(b.props.style)).toContain(`"minHeight":34`);
    // the size in mono twice, as the board draws it: the row's value (`.v.mono`) and the stepper's
    const size = findAll(tree, (n) => n.type === "Text" && textOf(n) === "100%" && JSON.stringify(n.props.style).includes("mono"));
    expect(size).toHaveLength(2);
    // Reset: the quiet button with the accent's words (the board's `color:#a7b4c6`)
    const reset = buttons.find((n) => n.props.accessibilityLabel === "Reset text size")!;
    const resetText = findAll(reset, (n) => n.type === "Text")[0]!;
    expect(JSON.stringify(resetText.props.style)).toContain(`"color":"${stubColors.accent}"`);
  });
});
