import { readdirSync, readFileSync, statSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { join, relative } from "node:path";
import { describe, expect, it, vi } from "vitest";

vi.mock("react-native", () => ({ Platform: { OS: "ios" }, Pressable: "Pressable", Text: "Text", View: "View", useWindowDimensions: () => ({ width: 390, height: 844 }), StyleSheet: { create: <T>(s: T) => s } }));
vi.mock("react-native-safe-area-context", () => ({ useSafeAreaInsets: () => ({ top: 0, bottom: 0, left: 0, right: 0 }) }));
vi.mock("../src/ui/Icon", () => ({ Icon: "Icon" }));
vi.mock("../src/ui/theme", () => ({ CONTROL_FONT_SCALE: 1.35, TOUCH: 44, monoBold: () => "", monoSemibold: () => "", ui: () => "", makeStyles: () => () => ({}), useColors: () => ({}) }));
vi.mock("../src/ui/toggle", () => ({ toggleA11y: () => ({}) }));
import { headerTop, statusBand } from "../src/ui/Screen";
import { findAll, load, render, uiDeps, type Node } from "./helpers/render";

// The class "board's status-bar band on its side": the boards draw a 47 pt status bar over an
// upright phone, and a page kept that band on its side too, where iOS hides the status bar (inset 0):
// All tabs, every page header and the first-run page lost a seventh of a 390 pt-high screen to it.
// One home, statusBand(inset, onSide): the upright band, or the safe area (4 pt at least) on its side.
describe("the class: a status-bar band kept on its side", () => {
  it("upright: the board's band; on its side: the safe area only", () => {
    expect(statusBand(0, false)).toBe(47);
    expect(statusBand(62, false)).toBe(62);
    expect(statusBand(0, true)).toBe(4);
    expect(statusBand(0, false, 54)).toBe(54);
    expect(headerTop(0, false)).toBe(55);
    expect(headerTop(0, true)).toBe(12);
  });

  it("no page spells its own band: every top inset goes through statusBand / headerTop with the phone's side", () => {
    const src = fileURLToPath(new URL("../src", import.meta.url));
    const files: string[] = [];
    const walk = (dir: string) => {
      for (const name of readdirSync(dir)) {
        const p = join(dir, name);
        if (statSync(p).isDirectory()) walk(p);
        else if (/\.tsx?$/.test(p)) files.push(p);
      }
    };
    walk(src);
    const misses: string[] = [];
    for (const f of files) {
      const text = readFileSync(f, "utf8");
      const name = relative(src, f);
      for (const m of text.matchAll(/Math\.max\(insets?\.top, \d+\)/g)) if (!name.endsWith("ui/Screen.tsx")) misses.push(`${name}: ${m[0]}`);
      for (const m of text.matchAll(/headerTop\(([^()]*)\)/g)) if (!m[1]!.includes(",")) misses.push(`${name}: ${m[0]}`);
    }
    expect(misses).toEqual([]);
  });
});

// The class "content under the sensor housing on its side": on its side the Dynamic Island and the
// rounded corners take the left and right edges. Pages drew from the edge (All tabs' marks, the
// pane's cards under the island). One home: the root layout keeps every page inside the safe area's
// sides (SideSafe), as statusBand keeps them under the status bar.
describe("the class: content under the island on its side", () => {
  it("the root layout pads every page by the safe area's left and right", () => {
    const text = readFileSync(new URL("../src/app/_layout.tsx", import.meta.url), "utf8");
    expect(text).toMatch(/paddingLeft: insets\.left, paddingRight: insets\.right/);
    // the stack of pages sits inside it
    expect(text).toMatch(/<SideSafe ground=\{colors\.bg\}>\s*<Stack\b/);
    expect(text).toMatch(/<\/Stack>\s*<\/SideSafe>/);
  });
});

// A menu hangs in a Modal, outside the root layout's padding: on its side the pane's ⋯ menu ran
// past its button into the housing, and its last rows (This pane, Settings) off the screen.
describe("the class: a tile menu on its side", () => {
  it("hangs inside the safe area's sides and scrolls when it is taller than the room there", () => {
    const menu = (at: object, window: object, insets: object, items = 0) => {
      const deps = uiDeps("ios");
      const { TileMenu } = load("ui/TileMenu.tsx", { ...deps, react: { ...(deps.react as object), useState: () => [items, () => {}] }, "react-native": { ...(deps["react-native"] as object), Modal: "Modal", ScrollView: "ScrollView", useWindowDimensions: () => window }, "react-native-safe-area-context": { useSafeAreaInsets: () => insets } }) as { TileMenu: (p: object) => unknown };
      const tree = render({ type: TileMenu, props: { label: "Pane actions", at, tiles: [{ icon: "add", label: "New tab" }], onDismiss: () => {}, children: [] } }) as Node;
      const box = findAll(tree, (n) => n.props.accessibilityRole === "menu")[0]!;
      expect(findAll(box, (n) => n.type === "ScrollView")).toHaveLength(1);
      return Object.assign({}, ...([box.props.style].flat(3).filter(Boolean) as object[])) as Record<string, number>;
    };
    const side = { top: 0, bottom: 20, left: 62, right: 62 };
    expect(menu({ top: 52, right: 4 }, { width: 874, height: 402 }, side)).toMatchObject({ top: 52, right: 66, maxHeight: 322 });
    expect(menu({ bottom: 120, left: 12 }, { width: 874, height: 402 }, side)).toMatchObject({ bottom: 120, left: 74, maxHeight: 274 });
    expect(menu({ top: 110, right: 4 }, { width: 402, height: 874 }, { top: 62, bottom: 34, left: 0, right: 0 })).toMatchObject({ right: 4, maxHeight: 722 });
    // over the + with the key panel open: 44 pt were left above it, so it comes down over the button
    expect(menu({ bottom: 350, left: 12 }, { width: 874, height: 402 }, side, 172)).toMatchObject({ bottom: 222, maxHeight: 172 });
  });
});

// The key panel takes the keyboard's height as last seen. Upright that is most of a phone on its side:
// the panel went past the screen's foot, with ABC, space, delete, return and Edit row.
describe("the class: a remembered keyboard height on its side", () => {
  const { panelHeight } = load("ui/KeyPanel.tsx", uiDeps("ios", { "@/controlKeys": { KEY_PANEL: {}, LETTER_KEYS: [], PANEL_TABS: [] }, "@/haptics": {}, "./Icon": { Icon: "Icon" }, "./Rows": { Segmented: "Segmented" }, "./ControlRow": { KEY_GAP: 3, KEY_H: 44, KEY_MIN_FONT_SCALE: 0.6, keyIconSize: () => 18 } })) as {
    panelHeight: (o: { keyboard: number; own: number; window: number; header: number; above: number }) => number;
  };
  const above = 60 + 52;
  it("the key panel leaves the header, the message box, the key row and a line of the terminal", () => {
    for (const keyboard of [0, 209, 336, 380]) for (const window of [402, 375, 440]) {
      const h = panelHeight({ keyboard, own: 262, window, header: 48, above });
      expect(h + 48 + above).toBeLessThanOrEqual(window - 40);
      // its tabs and its foot row fit in it
      expect(h).toBeGreaterThanOrEqual(44 + 4 + 8 + 44 + 21);
    }
  });
  it("upright it is the keyboard's height, or its own where that is more", () => {
    for (const window of [667, 874, 956]) for (const [keyboard, h] of [[336, 336], [0, 275], [209, 275]] as const) expect(panelHeight({ keyboard, own: 275, window, header: 106, above })).toBe(h);
  });
  it("only the key panel reads it, through panelHeight, and the page gives the panel the room it gives the keyboard", () => {
    const composer = readFileSync(new URL("../src/ui/Composer.tsx", import.meta.url), "utf8");
    expect(composer.match(/\bseenHeight\b/g)).toHaveLength(2);
    expect(composer).toMatch(/<KeyPanel\s+height=\{panelHeight\(\{ keyboard: seenHeight,/);
    const page = readFileSync(new URL("../src/app/host/[key]/pane/[id].tsx", import.meta.url), "utf8");
    // what steps aside for the keyboard on its side steps aside for the panel too
    expect([...page.matchAll(/onSide && \(?keyboard\b[^)]*/g)].map((m) => m[0])).toEqual(["onSide && (keyboard || keyPanel"]);
    expect([...page.matchAll(/askStepsAside\(\{[^}]*\}/g)].map((m) => m[0])).toEqual(["askStepsAside({ onSide, keyboard: keyboard || keyPanel, replying }"]);
  });
});

// A Modal that names no orientation is portrait only: the confirm sheet turned a phone on its side upright.
describe("the class: a Modal that turns the phone upright", () => {
  it("every Modal opens on its side too", () => {
    const misses: string[] = [];
    const walk = (dir: string) => {
      for (const name of readdirSync(dir)) {
        const p = join(dir, name);
        if (statSync(p).isDirectory()) walk(p);
        else if (p.endsWith(".tsx")) for (const m of readFileSync(p, "utf8").matchAll(/<Modal\b.*/g)) if (!m[0].includes('supportedOrientations={["portrait", "landscape"]}')) misses.push(`${name}: ${m[0]}`);
      }
    };
    walk(fileURLToPath(new URL("../src", import.meta.url)));
    expect(misses).toEqual([]);
  });
});
