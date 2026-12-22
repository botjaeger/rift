import { readdirSync, readFileSync, statSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { join, relative } from "node:path";
import { describe, expect, it } from "vitest";
import { paneAnimation } from "../src/paneAnimation";

// The class "motion that ignores Reduce Motion": the tab row's ‹ › slid the next pane in sideways
// with Reduce Motion on (the wait cursor and the loading pulse already held still). One home for the
// setting, useReduceMotion (read at once, followed while mounted); every looping animation and the
// tab-to-tab slide go through it.
describe("the class: motion that ignores Reduce Motion", () => {
  it("with Reduce Motion every pane fades in, the tab-to-tab one too; without it a plain push stays the platform's", () => {
    expect(paneAnimation("prev")).toBe("slide_from_left");
    expect(paneAnimation("next")).toBe("slide_from_right");
    expect(paneAnimation(undefined)).toBe("default");
    expect(paneAnimation("prev", true)).toBe("fade");
    expect(paneAnimation("next", true)).toBe("fade");
    // a pane opened from Home or an alert slid in sideways with Reduce Motion on (batch 9 walk)
    expect(paneAnimation(undefined, true)).toBe("fade");
  });

  it("every page crossfades with Reduce Motion: the stack's options and the pane's entry follow it", () => {
    const layout = readFileSync(new URL("../src/app/_layout.tsx", import.meta.url), "utf8");
    expect(layout).toMatch(/const reduceMotion = useReduceMotion\(\);/);
    expect(layout).toMatch(/paneAnimation\([^\n]*, reduceMotion\)/);
    const options = layout.slice(layout.indexOf("screenOptions={{"), layout.indexOf("}}", layout.indexOf("screenOptions={{")));
    expect(options).toContain('...(reduceMotion ? { animation: "fade" as const } : null)');
  });

  it("every looping animation in src follows useReduceMotion", () => {
    const src = fileURLToPath(new URL("../src", import.meta.url));
    const files: string[] = [];
    const walk = (dir: string) => {
      for (const f of readdirSync(dir)) {
        const p = join(dir, f);
        if (statSync(p).isDirectory()) walk(p);
        else if (/\.tsx?$/.test(f)) files.push(p);
      }
    };
    walk(src);
    const loops = files.filter((f) => /Animated\.loop|withRepeat/.test(readFileSync(f, "utf8")));
    expect(loops.length).toBeGreaterThan(0);
    const deaf = loops.filter((f) => !readFileSync(f, "utf8").includes("useReduceMotion()")).map((f) => relative(src, f));
    expect(deaf).toEqual([]);
  });
});
