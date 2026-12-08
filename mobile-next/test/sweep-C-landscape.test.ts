import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import { describe, expect, it, vi } from "vitest";

vi.mock("react-native", () => ({ Platform: { OS: "ios" }, Pressable: "Pressable", Text: "Text", View: "View", useWindowDimensions: () => ({ width: 390, height: 844 }), StyleSheet: { create: <T>(s: T) => s } }));
vi.mock("react-native-safe-area-context", () => ({ useSafeAreaInsets: () => ({ top: 0, bottom: 0, left: 0, right: 0 }) }));
vi.mock("../src/ui/Icon", () => ({ Icon: "Icon" }));
vi.mock("../src/ui/theme", () => ({ CONTROL_FONT_SCALE: 1.35, TOUCH: 44, monoBold: () => "", monoSemibold: () => "", ui: () => "", makeStyles: () => () => ({}), useColors: () => ({}) }));
vi.mock("../src/ui/toggle", () => ({ toggleA11y: () => ({}) }));
import { headerTop, statusBand } from "../src/ui/Screen";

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
    expect(headerTop(0, false)).toBe(54);
    expect(headerTop(0, true)).toBe(11);
  });

  it("no page spells its own band: every top inset goes through statusBand / headerTop with the phone's side", () => {
    const src = new URL("../src", import.meta.url).pathname;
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
