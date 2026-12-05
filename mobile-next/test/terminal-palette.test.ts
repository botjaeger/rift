import { describe, expect, it } from "vitest";
import { terminalPalette } from "../src/terminal";
import { BUILTIN_THEMES } from "../src/themes.data";
import { DARK_DEFAULT, contrast, over } from "../src/ui/palette";

const hex = (t: string) => `#${t.replace(/^#/, "")}`;

describe.each(BUILTIN_THEMES.map((t) => [t.name, t] as const))("the terminal palette of %s", (_name, theme) => {
  const tokens = terminalPalette(theme).split(" ");
  const [fg, bg, accent, , selection] = tokens.map(hex) as [string, string, string, string, string];

  it("is the desktop's own tokens, in the core's order, its cursor last (the phone's screen is the desktop's)", () => {
    expect(theme.cursor).toBeDefined();
    expect(tokens).toEqual([theme.fg, theme.bg, theme.accent, theme.text_dim, theme.selection, ...theme.ansi, theme.cursor]);
  });

  it("selected text reads on the selection (3:1), the handles' accent on the ground and on their black ring (the cursor is the desktop's own, above)", () => {
    expect(contrast(fg, over(selection, bg))).toBeGreaterThanOrEqual(3);
    expect(contrast(accent, bg)).toBeGreaterThanOrEqual(3);
    // render.rs: a knob is the accent inside a black ring
    expect(contrast(accent, "#000000")).toBeGreaterThanOrEqual(3);
  });
});

describe("terminalPalette", () => {
  it("a theme with a token the core cannot read is none: the core draws its Dark Default", () => {
    expect(terminalPalette({ ...DARK_DEFAULT, accent: "nope" })).toBe("");
    expect(terminalPalette({ ...DARK_DEFAULT, ansi: DARK_DEFAULT.ansi.slice(0, 15) })).toBe("");
    expect(terminalPalette({ ...DARK_DEFAULT, cursor: "nope" })).toBe("");
  });

  it("a desktop that sends no cursor gets 21 tokens: the core draws the cursor in the accent", () => {
    const { cursor: _, ...older } = BUILTIN_THEMES[0]!;
    expect(terminalPalette(older).split(" ")).toHaveLength(21);
    expect(terminalPalette(BUILTIN_THEMES[0]!).split(" ")).toHaveLength(22);
  });
});

describe("the pane's terminal", () => {
  it("draws with the app palette's `term`: the theme's raw tokens, never the lifted ones", async () => {
    const { paletteFrom } = await import("../src/ui/palette");
    for (const theme of BUILTIN_THEMES) expect(paletteFrom(theme).term).toBe(terminalPalette(theme));
    const { readFileSync } = await import("node:fs");
    const source = readFileSync(new URL("../src/ui/StreamTerminal.tsx", import.meta.url), "utf8");
    expect(source.match(/palette=\{[^}]*\}/g)).toEqual(["palette={colors.term}"]);
  });
});
