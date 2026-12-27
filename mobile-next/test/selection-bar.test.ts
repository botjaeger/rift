import { describe, expect, it, vi } from "vitest";
import { findAll, flat, load, react, render, textOf, uiDeps } from "./helpers/render";
import { stubColors } from "./helpers/themeStub";

// The selection bar at the pane's foot, run as the app's own SelectionBar: Copy, Insert, Find, All;
// Insert and Find only where they can act; Android's Back ending the selection.

function draw(props: Record<string, unknown>) {
  const back: (() => boolean)[] = [];
  const deps = uiDeps("android");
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

describe("the selection bar", () => {
  it("has Copy, Insert, Find and All, 44 pt words in the accent, no fills", () => {
    const onCopy = vi.fn();
    const onInsert = vi.fn();
    const onFind = vi.fn();
    const onAll = vi.fn();
    const { tree } = draw({ onCopy, onInsert, onFind, onAll });
    expect(labels(tree)).toEqual(["Copy", "Insert", "Find", "All"]);
    expect(textOf(tree)).toBe("CopyInsertFindAll");
    for (const k of keys(tree)) {
      expect(flat(k.props.style).minHeight).toBe(44);
      expect(flat(k.props.style).backgroundColor).toBeUndefined();
      expect(flat(findAll(k, (n) => n.type === "Text")[0]!.props.style).color).toBe(stubColors.accent);
    }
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

describe("the terminal's selection", () => {
  it("has 18 pt knobs, taken within 44 pt; the bar's All selects all output, Copy writes the clipboard", async () => {
    const { readFileSync } = await import("node:fs");
    const core = (f: string) => readFileSync(new URL(`../../crates/rift-mobile/src/${f}`, import.meta.url), "utf8");
    expect(core("render.rs")).toContain("pub const KNOB: f32 = 18.0;");
    expect(core("view.rs")).toContain("const HANDLE_REACH: f32 = 44.0;");
    const st = readFileSync(new URL("../src/ui/StreamTerminal.tsx", import.meta.url), "utf8");
    expect(st).toContain("onAll: () => void term.current?.selectAll(),");
    expect(st).toContain("void Clipboard.setStringAsync(text)");
    // iOS: the system's own menu has the same four, and Share and Look Up; Insert and Find only where they can act
    expect(st).toContain('["copy", ...(operate ? (["insert"] as const) : []), ...(canFind ? (["find"] as const) : []), "all"]');
    expect(st).toContain("menuActions={menuActions}");
    // the menu, Share and Look Up wear the theme's look, not the phone's
    expect(st).toContain("dark={colors.dark}");
    for (const [action, fn] of [["copy", "copySelection"], ["insert", "toPrompt"], ["find", "findSelection"]]) expect(st).toContain(`if (action === "${action}") ${fn}();`);
    // iOS: the system's loupe over a dragged end, the core's own off
    const swift = readFileSync(new URL("../modules/rift-term/ios/RiftTermView.swift", import.meta.url), "utf8");
    expect(swift).toContain("rift_view_set_system_loupe(core, true)");
    expect(swift).toContain("UITextLoupeSession.begin(at: p, fromSelectionWidgetView: nil, in: self)");
    for (const t of ["Copy", "Insert", "Find", "Select All", "Share…", "Look Up"]) expect(swift).toContain(`"${t}"`);
    // Share and Look Up stand over the app's lock screen: they close when the app leaves the screen
    expect(swift).toMatch(/leftScreen\(\) \{\s*editMenu\.dismissMenu\(\)\s*presented\?\.dismiss\(animated: false\)/);
    expect(swift).not.toContain("UIPasteboard.general.string = text\n    onCopy([\"text\": text])\n  }\n\n  func clearSelection");
  });
});

describe("where the bar sits", () => {
  it("over the pane's foot, the composer mounted under it; once the finger lifts the foot is the bar's height, no empty row under it", async () => {
    const { readFileSync } = await import("node:fs");
    const pane = readFileSync(new URL("../src/app/host/[key]/pane/[id].tsx", import.meta.url), "utf8");
    const footer = pane.slice(pane.indexOf("const footer = ("), pane.indexOf("// the one line under the screen"));
    expect(footer.indexOf("{shownComposer}")).toBeLessThan(footer.indexOf("<SelectionBar {...bar} />"));
    expect(pane).not.toMatch(/shownComposer = .*selecting/);
    expect(pane).toMatch(/selection: \{ position: "absolute", left: 0, right: 0, top: 0, bottom: 0,/);
    expect(pane).toContain("footerSelecting: { minHeight: SELECTION_BAR_H }");
    expect(pane).toContain("gestureEnabled: selecting === null");
    // never on iOS: its menu leaves the command line in sight
    expect(pane).toContain('const bar = Platform.OS === "ios" ? null : selecting;');
    // while the finger is down the foot keeps its height, so no output moves under it
    expect(pane).toContain("bar && lifted && { height: selectionFoot(keyboard ? 0 : insets.bottom) }");
    expect(pane).toContain("setLifted(!touching.current);");
    const { selectionFoot } = load("ui/SelectionBar.tsx", uiDeps("ios")) as { selectionFoot: (inset: number) => number };
    expect(selectionFoot(34)).toBe(78);
    expect(selectionFoot(0)).toBe(60);
    // the taller view is not sent as the pane's size
    const st = readFileSync(new URL("../src/ui/StreamTerminal.tsx", import.meta.url), "utf8");
    expect(st).toContain("if (selecting && width === measured.width) return;");
  });
});
