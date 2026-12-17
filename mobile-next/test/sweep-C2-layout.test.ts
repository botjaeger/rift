import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { pagePresentation, rootStack, SHEET_ROUTES } from "../src/pagePresentation";

// Sweep C2 (2026-12-11): the pushed pages' options read `navigation.getState()` while rendering
// (Metro: "navigation.getState() was called during render, which can return a stale value"). The
// stack now comes from the root's state hook. Which presentation each page gets is pinned here,
// before and after that change.

const layout = readFileSync(new URL("../src/app/_layout.tsx", import.meta.url), "utf8");

/** Each `<Stack.Screen name=…>` and how it is presented: a pushed page (page()), a sheet, or plain. */
function screens(): Record<string, "page" | "formSheet" | "plain"> {
  const out: Record<string, "page" | "formSheet" | "plain"> = {};
  const parts = layout.split("<Stack.Screen").slice(1);
  for (const part of parts) {
    const body = part.slice(0, part.indexOf("/>") + 2);
    const name = /name="([^"]+)"/.exec(body)![1]!;
    out[name] = /options=\{page\(/.test(body) ? "page" : /presentation: "formSheet"/.test(body) ? "formSheet" : "plain";
  }
  return out;
}

describe("each route keeps its presentation", () => {
  it("pushed pages (R1), sheets (R2) and plain screens", () => {
    const s = screens();
    const of = (k: string) => Object.keys(s).filter((n) => s[n] === k).sort();
    expect(of("page")).toEqual(["about", "add", "appearance", "computer", "computers", "connection", "control-keys", "notifications", "pair", "scan", "settings-ntfy", "speed"]);
    expect(of("formSheet")).toEqual([...SHEET_ROUTES].sort());
    expect(of("plain")).toEqual(["answer", "change", "changelog", "debug", "diagnostics", "host/[key]/index", "host/[key]/pane/[id]", "index", "settings"].sort());
  });
  it("a page is a card from a page, full screen over a sheet", () => {
    const r = (name: string) => ({ key: `${name}-1`, name });
    expect(pagePresentation([r("index"), r("settings")], "computer-1")).toBe("card");
    expect(pagePresentation([r("index"), r("this-pane"), r("connection")], "connection-1")).toBe("fullScreenModal");
    // being pushed (not in the stack yet): everything below counts
    expect(pagePresentation([r("index"), r("tabs")], "computers-9")).toBe("fullScreenModal");
  });
  it("reads the stack from the root's state hook, never navigation.getState() while rendering", () => {
    expect(layout).not.toMatch(/navigation\.getState\(\)/);
    expect(layout).toContain("useRootNavigationState()");
    expect(layout).toMatch(/presentation: pagePresentation\(stack, route\.key \?\? ""\)/);
  });
  it("the stack under the router's own root route", () => {
    const routes = [{ key: "index-1", name: "index" }, { key: "tabs-1", name: "tabs" }];
    expect(rootStack({ routes })).toEqual(routes);
    expect(rootStack({ routes: [{ key: "r", name: "__root", state: { routes } }] })).toEqual(routes);
    expect(rootStack(undefined)).toEqual([]);
  });
});

describe("Settings: this phone's name at the largest text (sweep C2)", () => {
  const settings = readFileSync(new URL("../src/app/settings.tsx", import.meta.url), "utf8");
  it("shows whole at rest as wrapped text with its label, and the field only while it is edited", () => {
    expect(settings).toContain("{stacked && !editing ? (");
    expect(settings).toContain(`accessibilityLabel={spokenLabel("This phone's name", shown || "Phone name")}`);
    expect(settings).toContain("autoFocus={stacked}");
  });
});
