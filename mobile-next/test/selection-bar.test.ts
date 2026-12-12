import { describe, expect, it, vi } from "vitest";
import * as selection from "../src/selection";
import { selectionBarSpot } from "../src/selection";
import { findAll, flat, load, react, render, textOf, uiDeps } from "./helpers/render";
import { stubColors } from "./helpers/themeStub";

// The floating selection bar over the terminal (Stitch "Top bar · Selection"), run as the app's own
// SelectionBar: Copy (the solid accent), Insert, Find, All in one pill; Insert and Find only where
// they can act; Android's Back ending the selection. Where it goes is selectionBarSpot's.

function draw(props: Record<string, unknown>) {
  const back: (() => boolean)[] = [];
  const deps = uiDeps("android", { "@/selection": selection });
  // effects run at once, so the Back listener is registered
  deps.react = { ...react, useEffect: (fn: () => void) => void fn() };
  deps["react-native"] = {
    ...(deps["react-native"] as object),
    BackHandler: { addEventListener: (_e: string, fn: () => boolean) => (back.push(fn), { remove: () => {} }) },
  };
  const { SelectionBar } = load("ui/SelectionBar.tsx", deps) as { SelectionBar: (p: object) => unknown };
  const onCancel = vi.fn();
  const tree = render({
    type: SelectionBar,
    props: { onCopy: () => {}, onAll: () => {}, onCancel, children: [], ...props },
  });
  return { tree, back, onCancel };
}
const keys = (tree: unknown) => findAll(tree, (n) => n.type === "Pressable");
const labels = (tree: unknown) => keys(tree).map((n) => n.props.accessibilityLabel);

describe("the floating selection bar", () => {
  it("has Copy, Insert, Find and All, Copy first on the solid accent (Stitch: top-bar-selection)", () => {
    const onCopy = vi.fn();
    const onInsert = vi.fn();
    const onFind = vi.fn();
    const onAll = vi.fn();
    const { tree } = draw({ onCopy, onInsert, onFind, onAll });
    expect(labels(tree)).toEqual(["Copy", "Insert", "Find", "All"]);
    expect(textOf(tree)).toBe("CopyInsertFindAll");
    const [copy, insert] = keys(tree);
    const style = (n: { props: Record<string, unknown> }) => flat(n.props.style);
    expect(style(copy!).backgroundColor).toBe(stubColors.accent);
    expect(style(insert!).backgroundColor).not.toBe(stubColors.accent);
    for (const [i, fn] of [onCopy, onInsert, onFind, onAll].entries()) {
      (keys(tree)[i]!.props.onPress as () => void)();
      expect(fn).toHaveBeenCalledOnce();
    }
  });

  it("leaves out Insert where this device cannot type, and Find where there is none", () => {
    expect(labels(draw({}).tree)).toEqual(["Copy", "All"]);
    expect(labels(draw({ onFind: () => {} }).tree)).toEqual(["Copy", "Find", "All"]);
  });

  it("ends the selection on Android's Back, which then does not leave the pane", () => {
    const { back, onCancel } = draw({});
    expect(back).toHaveLength(1);
    expect(back[0]!()).toBe(true);
    expect(onCancel).toHaveBeenCalledOnce();
  });
});

describe("where the floating bar goes (selectionBarSpot)", () => {
  const bar = { width: 200, height: 40 };
  const area = { width: 390, height: 600 };
  it("sits 10 pt above the selection, centred on it", () => {
    expect(selectionBarSpot({ left: 100, top: 300, right: 300, bottom: 360 }, bar, area)).toEqual({ left: 100, top: 250 });
  });
  it("goes under a selection too near the top for it to fit above", () => {
    expect(selectionBarSpot({ left: 16, top: 20, right: 380, bottom: 80 }, bar, area)).toEqual({ left: 98, top: 90 });
  });
  it("stays inside the area: 8 pt from the sides, 6 from the top and bottom", () => {
    // a selection at the right edge
    expect(selectionBarSpot({ left: 360, top: 300, right: 390, bottom: 320 }, bar, area).left).toBe(182);
    // a selection that fills the view: the bar at the bottom edge, never past it
    expect(selectionBarSpot({ left: 0, top: 0, right: 390, bottom: 900 }, bar, area).top).toBe(554);
    // a selection scrolled above the view
    expect(selectionBarSpot({ left: 0, top: -400, right: 390, bottom: -300 }, bar, area).top).toBe(6);
  });
  it("without a box (Android tells none) sits at the top, centred", () => {
    expect(selectionBarSpot(null, bar, area)).toEqual({ left: 95, top: 6 });
  });
});

describe("the terminal's selection", () => {
  it("has 18 pt knobs, taken within 44 pt; the bar's All selects all output, Copy writes the clipboard", async () => {
    const { readFileSync } = await import("node:fs");
    const core = (f: string) => readFileSync(new URL(`../../crates/rift-mobile/src/${f}`, import.meta.url), "utf8");
    expect(core("render.rs")).toContain("pub const KNOB: f32 = 18.0;");
    expect(core("view.rs")).toContain("const HANDLE_REACH: f32 = 44.0;");
    const st = readFileSync(new URL("../src/ui/StreamTerminal.tsx", import.meta.url), "utf8");
    expect(st).toContain("onAll={() => void term.current?.selectAll()}");
    expect(st).toContain("void Clipboard.setStringAsync(text)");
    // iOS: the system's loupe over a dragged end, the core's own off
    const swift = readFileSync(new URL("../modules/rift-term/ios/RiftTermView.swift", import.meta.url), "utf8");
    expect(swift).toContain("rift_view_set_system_loupe(core, true)");
    expect(swift).toContain("UITextLoupeSession.begin(at: p, fromSelectionWidgetView: nil, in: self)");
    expect(swift).not.toContain("UIPasteboard.general.string = text\n    onCopy([\"text\": text])\n  }\n\n  func clearSelection");
  });
});
