import { readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import { DEFAULT_SETTINGS, loadSettings, saveSettings, type KeyValueStore } from "../src/stores";
import { findAll, load, render, textOf, uiDeps, type Node } from "./helpers/render";

// ⋯ › Long lines: the row, when it is there, what a choice saves, and that the terminal gets it.

const src = (p: string) => readFileSync(new URL(`../src/${p}`, import.meta.url), "utf8");

function row(settings: object, alt = false) {
  const updateSettings = vi.fn(async (_: object) => true);
  const { LongLinesRow } = load(
    "ui/LongLinesRow.tsx",
    uiDeps("ios", {
      "expo-router": { useRouter: () => ({}) },
      "@/runtime": { useApp: () => ({ settings: { ...DEFAULT_SETTINGS, ...settings }, pane: { screen: { alt, wheel: false, text: "" } } }), fleet: { updateSettings } },
    }),
  ) as { LongLinesRow: unknown };
  const tree = render({ type: LongLinesRow, props: { children: [] } }) as Node | null;
  return { tree, updateSettings, choices: findAll(tree, (n) => n.props?.accessibilityRole === "radio") };
}

describe("the Long lines row", () => {
  it("Auto, Wrap and Scroll, the saved one chosen, 44 pt high", () => {
    const { tree, choices } = row({ longLines: "scroll" });
    expect(textOf(tree)).toBe("Long linesAutoWrapScroll");
    expect(choices.map((c) => [c.props.accessibilityLabel, (c.props.accessibilityState as { checked: boolean }).checked])).toEqual([["Auto", false], ["Wrap", false], ["Scroll", true]]);
  });
  it("a choice is saved and counted, the same one again too: the blocks' own switches end", () => {
    const { choices, updateSettings } = row({ longLines: "wrap", longLinesAsked: 4 });
    (choices[1]!.props.onPress as () => void)();
    (choices[2]!.props.onPress as () => void)();
    expect(updateSettings.mock.calls).toEqual([[{ longLines: "wrap", longLinesAsked: 5 }], [{ longLines: "scroll", longLinesAsked: 5 }]]);
  });
  it("is absent over a full-screen program and an agent view", () => {
    expect(row({}, true).tree).toBeNull();
    const menu = (view?: object) => {
      const { MoreMenu } = load(
        "ui/MoreMenu.tsx",
        uiDeps("ios", {
          "react-native": { ...(uiDeps("ios")["react-native"] as object), Modal: "Modal" },
          "./LongLinesRow": { LongLinesRow: "LongLinesRow" },
          "@/paneView": { keptZoom: { value: 1 }, onKeptZoom: () => () => {}, setKeptZoom: (z: number) => z, ZOOM_MIN: 0.6, ZOOM_MAX: 2, zoomPercent: () => "100%", zoomStep: (z: number) => z },
        }),
      ) as { MoreMenu: unknown };
      const tree = render({ type: MoreMenu, props: { top: 0, visible: true, onDismiss: () => {}, onSettings: () => {}, view, children: [] } });
      return findAll(tree, (n) => n.type === "LongLinesRow").length;
    };
    expect(menu()).toBe(1);
    expect(menu({ label: "Agent view", onPress: () => {} })).toBe(1);
    expect(menu({ label: "Screen", onPress: () => {} })).toBe(0);
  });
});

describe("the saved choice", () => {
  const store = (raw?: object) => {
    const data = new Map<string, string>(raw ? [["rift.settings", JSON.stringify(raw)]] : []);
    return { get: async (k: string) => data.get(k) ?? null, set: async (k: string, v: string) => void data.set(k, v), delete: async (k: string) => void data.delete(k) } as KeyValueStore;
  };
  it("is kept, Auto before it was there, whatever the old Wrap long lines said; a broken one is Auto", async () => {
    const kv = store();
    await saveSettings(kv, { ...DEFAULT_SETTINGS, longLines: "wrap", longLinesAsked: 3 });
    expect(await loadSettings(kv)).toMatchObject({ longLines: "wrap", longLinesAsked: 3 });
    for (const raw of [{ wrapLines: false }, { wrapLines: true }, { longLines: "sideways", longLinesAsked: -1 }, { longLines: 1, longLinesAsked: "2" }])
      expect(await loadSettings(store(raw))).toMatchObject({ longLines: "auto", longLinesAsked: 0 });
  });
  it("reaches the terminal and the picture kept over it", () => {
    const st = src("ui/StreamTerminal.tsx");
    expect(st).toMatch(/longLines=\{s\.settings\.longLines\}\s*longLinesAsked=\{s\.settings\.longLinesAsked\}/);
    expect(st).toMatch(/const look = \{[^\n]*longLines: s\.settings\.longLines, longLinesAsked: s\.settings\.longLinesAsked \}/);
    // both platforms take both
    for (const file of ["ios/RiftTermModule.swift", "android/src/main/java/dev/botjaeger/rift/term/RiftTermModule.kt"]) {
      const native = readFileSync(new URL(`../modules/rift-term/${file}`, import.meta.url), "utf8");
      expect(native).toContain('Prop("longLines")');
      expect(native).toContain('Prop("longLinesAsked")');
    }
  });
});
