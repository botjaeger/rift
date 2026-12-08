import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { resolveTheme } from "../src/appearance";
import type { HostView } from "../src/fleet";
import { BUILTIN_THEMES } from "../src/themes.data";
import { computerInView } from "../src/ui/inView";

const theme = (name: string) => BUILTIN_THEMES.find((t) => t.name === name)!;
const host = (key: string, name: string) => ({ record: { key }, theme: theme(name) }) as unknown as HostView;

describe("Same as the computer follows the computer the phone has", () => {
  it("with nothing opened yet, the only paired computer's theme, not the last one shown", () => {
    const s = { lastView: null, hosts: [host("mbp", "Light Default")] };
    const t = resolveTheme({ mode: "computer" }, { computer: computerInView(s)?.theme, last: theme("Graphite"), scheme: "dark" });
    expect(t.name).toBe("Light Default");
  });
  it("the one in view wins; with several and none in view, the last one shown", () => {
    const hosts = [host("a", "Paper"), host("b", "Dracula")];
    expect(computerInView({ lastView: { host: "b", pane: null } as never, hosts })?.theme?.name).toBe("Dracula");
    expect(computerInView({ lastView: null, hosts })).toBeUndefined();
  });
  it("the palette and Appearance's detail read the same computer", () => {
    const src = (f: string) => readFileSync(new URL(`../src/${f}`, import.meta.url), "utf8");
    expect(src("ui/useAppPalette.ts")).toContain("computerInView(s)");
    expect(src("app/appearance.tsx")).toContain("const host = computerInView(s);");
  });
});

describe("All tabs: a computer that refused this device (AllTabsHostStates)", () => {
  const src = readFileSync(new URL("../src/ui/AllTabs.tsx", import.meta.url), "utf8");
  it("its header says it no longer accepts this device, its sentence in red under it", () => {
    expect(src).toContain('text: "This computer no longer accepts this device"');
    expect(src).toMatch(/refused \? <ErrorText style=\{styles\.notice\}>\{refused\}<\/ErrorText>/);
  });
});
