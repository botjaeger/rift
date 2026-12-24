import { describe, expect, it, vi } from "vitest";
import * as reorder from "../src/reorder";
import { dragRange, moved, movedText, shiftOf, shiftOfHeights, slotAt, slotAtHeights, stepTo } from "../src/reorder";
import { load, react, uiDeps } from "./helpers/render";

describe("reorder maths", () => {
  it("slotAt rounds to the nearest row and stays in the list", () => {
    expect(slotAt(2, 0, 70, 5)).toBe(2);
    expect(slotAt(2, 34, 70, 5)).toBe(2);
    expect(slotAt(2, 36, 70, 5)).toBe(3);
    expect(slotAt(2, -150, 70, 5)).toBe(0);
    expect(slotAt(2, 900, 70, 5)).toBe(4);
    expect(slotAt(2, 900, 0, 5)).toBe(2);
  });

  it("shiftOf slides the rows between the dragged row and its slot", () => {
    const shifts = (from: number, slot: number) => [0, 1, 2, 3, 4].map((i) => shiftOf(i, from, slot, 10));
    expect(shifts(1, 3)).toEqual([0, 0, -10, -10, 0]);
    expect(shifts(3, 1)).toEqual([0, 10, 10, 0, 0]);
    expect(shifts(2, 2)).toEqual([0, 0, 0, 0, 0]);
  });

  it("shifted rows are where moved puts them", () => {
    const list = ["a", "b", "c", "d", "e"];
    for (const [from, slot] of [[1, 3], [3, 1], [0, 4], [4, 0], [2, 2]] as const) {
      const after = moved(list, from, slot);
      list.forEach((item, i) => expect(after.indexOf(item)).toBe(i + shiftOf(i, from, slot, 1) + (i === from ? slot - from : 0)));
    }
  });

  it("stepTo refuses past either end", () => {
    expect(stepTo(0, -1, 3)).toBeNull();
    expect(stepTo(0, 1, 3)).toBe(1);
    expect(stepTo(2, 1, 3)).toBeNull();
    expect(stepTo(2, -1, 3)).toBe(1);
  });

  it("says where it went", () => {
    expect(movedText("build", 1, 5)).toBe("Moved build to position 2 of 5");
  });
});

describe("rows of their own heights (All tabs: a split tab carries its pane lines)", () => {
  // web 52, api 124 (two pane lines), docs 52
  const h = [52, 124, 52];
  it("a row passes another once dragged over half of it", () => {
    expect(slotAtHeights(2, -61, h)).toBe(2);
    expect(slotAtHeights(2, -62, h)).toBe(1);
    expect(slotAtHeights(2, -130, h)).toBe(1);
    expect(slotAtHeights(2, -150, h)).toBe(0);
    expect(slotAtHeights(0, 62, h)).toBe(1);
    expect(slotAtHeights(0, 900, h)).toBe(2);
    expect(slotAtHeights(1, 0, h)).toBe(1);
  });
  it("the rows between slide by the dragged row's own height", () => {
    expect([0, 1, 2].map((i) => shiftOfHeights(i, 2, 0, h))).toEqual([52, 52, 0]);
    expect([0, 1, 2].map((i) => shiftOfHeights(i, 1, 2, h))).toEqual([0, 0, -124]);
  });
  it("the drag stays within the list", () => {
    expect(dragRange(2, h)).toEqual([-176, 0]);
    expect(dragRange(0, h)).toEqual([-0, 176]);
  });
});

describe("the row's drag state", () => {
  // The worklets Babel plugin gives every gesture callback its own copy of each `let` it captures
  // (even with runOnJS), so a flag set in onStart was false in onEnd and a drop moved nothing. The
  // state lives in one mutated object instead; a reassigned `let` in makeRow brings the bug back.
  it("is one mutated object, never a reassigned variable the callbacks capture", async () => {
    const { readFileSync } = await import("node:fs");
    const source = readFileSync(new URL("../src/ui/ReorderRow.tsx", import.meta.url), "utf8");
    const body = source.slice(source.indexOf("function makeRow("), source.indexOf("interface Props"));
    expect(body).toContain("box.lifted = true");
    expect(body).not.toMatch(/\blet\s+\w+/);
  });
});

describe("a tab opens or closes on the computer while a row is lifted", () => {
  it("the row under the finger is still the lifted one", () => {
    const setDrag = vi.fn();
    let pan!: { onActivate: () => void; onUpdate: (e: object) => void };
    const { ReorderRow } = load(
      "ui/ReorderRow.tsx",
      uiDeps("ios", {
        react: { ...react, useEffect: (fn: () => void) => void fn() },
        "react-native-gesture-handler": { usePanGesture: (c: typeof pan) => (pan = c), GestureDetector: "GestureDetector" },
        "@/haptics": { dragLift: () => {} },
        "@/reorder": reorder,
      }),
    ) as { ReorderRow: (p: object) => unknown };
    // lifted at place 1 over place 2; a tab before it closed: it is at 0 now, a row down is place 1
    ReorderRow({ index: 0, count: 3, rowH: 52, enabled: true, drag: { active: 1, slot: 1 }, setDrag, onMove: () => {}, children: () => null });
    pan.onActivate();
    setDrag.mockClear();
    pan.onUpdate({ translationX: 0, translationY: 52 });
    expect(setDrag).toHaveBeenCalledExactlyOnceWith({ active: 0, slot: 1 });
  });
});
