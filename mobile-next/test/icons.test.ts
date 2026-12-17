import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { programMark } from "../src/paneView";
import { isShell } from "../src/programs";
import { ICONS, type IconShape } from "../src/ui/icons.data";
import { findAll, load, render, uiDeps, type Node } from "./helpers/render";
import { stubColors } from "./helpers/themeStub";

const SRC = fileURLToPath(new URL("../src", import.meta.url));
const files = (dir: string): string[] => readdirSync(dir).flatMap((n) => {
  const p = join(dir, n);
  return statSync(p).isDirectory() ? files(p) : /\.tsx$/.test(n) ? [p] : [];
});

describe("the app's one icon set (ui/icons.data.ts)", () => {
  it("every icon is a path that starts at a point and uses only path commands", () => {
    for (const [name, shape] of Object.entries(ICONS) as [string, IconShape][]) {
      const paths = [shape.d, shape.bold, shape.fill].filter((p) => p !== undefined);
      expect(paths.length, name).toBeGreaterThan(0);
      for (const p of paths) expect(p, name).toMatch(/^M[MLHVCSQTAZmlhvcsqtaz\d\s.,-]+$/);
    }
  });
  it("draws at the size asked, in one colour, a 1.5 stroke on the 24 grid", () => {
    const { Icon } = load("ui/Icon.tsx", { ...uiDeps("ios"), react: { memo: (f: unknown) => f }, "react-native-svg": { default: "Svg", Path: "Path" }, "./icons.data": { ICONS }, "./Icon": undefined }) as { Icon: (p: object) => unknown };
    const svg = render({ type: Icon, props: { name: "folder", size: 18, color: "#123456", children: [] } }) as Node;
    expect(svg.props).toMatchObject({ width: 18, height: 18, viewBox: "0 0 24 24", stroke: "#123456" });
    expect(findAll(svg, (n) => n.type === "Path").map((n) => n.props.strokeWidth)).toEqual([1.5]);
  });
  it("no screen draws an icon of another set", () => {
    for (const f of files(SRC)) expect(readFileSync(f, "utf8"), f).not.toMatch(/expo-symbols|@expo\/vector-icons/);
  });
});

describe("a tab's mark: the agent's own logo, the prompt for a shell, a window for anything else", () => {
  const { ProgramMark } = load("ui/ProgramMark.tsx", uiDeps("ios", { "@/programs": { isShell }, "@/paneView": { programMark }, "./AgentLogo": { AgentLogo: "AgentLogo" } })) as { ProgramMark: (p: object) => unknown };
  const mark = (p: object) => {
    const n = render({ type: ProgramMark, props: { children: [], ...p } }) as Node;
    return n.type === "AgentLogo" ? n.props.logo : n.props.name;
  };
  it("by program", () => {
    for (const a of ["claude", "codex", "opencode"]) expect(mark({ program: a })).toBe(a);
    for (const s of [null, "", "zsh", "-zsh", "/bin/bash", "fish", "pwsh.exe"]) expect(mark({ program: s }), String(s)).toBe("shell");
    for (const p of ["vim", "npm run dev", "node", "some-unknown-tool"]) expect(mark({ program: p }), p).toBe("program");
    // an agent the app has no logo for keeps Claude Code's
    expect(mark({ program: null, agent: true })).toBe("claude");
  });
  it("only OpenCode's one-colour mark takes the app's colour", () => {
    const tint = (program: string) => (render({ type: ProgramMark, props: { program, children: [] } }) as Node).props.tint;
    expect([tint("claude"), tint("codex"), tint("opencode")]).toEqual([undefined, undefined, stubColors.textBright]);
  });
  it("ships each logo at 1x, 2x and 3x for 16 and 20 pt, with the MIT licence beside them", () => {
    const root = new URL("../", import.meta.url);
    for (const name of ["claude", "codex", "opencode"])
      for (const pt of [16, 20])
        for (const [suffix, scale] of [["", 1], ["@2x", 2], ["@3x", 3]] as const) {
          const png = readFileSync(new URL(`assets/agents/${name}-${pt}${suffix}.png`, root));
          expect([png.readUInt32BE(16), png.readUInt32BE(20)], `${name}-${pt}${suffix}`).toEqual([pt * scale, pt * scale]);
        }
    expect(readFileSync(new URL("assets/agents/LICENSE", root), "utf8")).toContain("Copyright (c) 2023 LobeHub");
  });
});
