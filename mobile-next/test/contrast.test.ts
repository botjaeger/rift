import { describe, expect, it } from "vitest";
import { readFileSync } from "node:fs";
import { AVATAR_COLORS } from "../src/avatar";
import { BUILTIN_THEMES } from "../src/themes.data";
import {
  CAMERA_TEXT,
  DAY,
  MARK_CONTRAST,
  NIGHT,
  avatarInk,
  DARK_DEFAULT,
  LIGHT_DEFAULT,
  MIN_CONTRAST,
  TEXT_ON,
  TINTED_TEXT,
  contrast,
  lift,
  luminance,
  over,
  paletteFrom,
  type Ground,
} from "../src/ui/palette";

const dark = paletteFrom(DARK_DEFAULT);
const light = paletteFrom(LIGHT_DEFAULT);

describe("the identity's Night and Day sets (the Id boards' .ph and .day blocks)", () => {
  it("holds the boards' values", () => {
    expect(NIGHT).toMatchObject({ ink: "#0c0d10", surf: "#14161b", raise: "#1b1e24", line: "#2a2e37", txt: "#e8eaf0", txt2: "#a9afbb", txt3: "#868c9a", blue: "#5aa2e0", bone: "#ebe6da", amber: "#f2b33d", coral: "#f0706a", mint: "#5fd39a", sheet: "#111318" });
    expect(DAY).toMatchObject({ ink: "#f4f3ee", surf: "#ffffff", raise: "#ebe9e2", line: "#d9d6cc", txt: "#15171c", txt2: "#474d5a", txt3: "#5f6574", blue: "#2466a8", bone: "#15171c", amber: "#8a5800", coral: "#b3302a", mint: "#1c7148", sheet: "#f8f7f3" });
  });

  it.each([
    ["Night", dark, NIGHT],
    ["Day", light, DAY],
  ] as const)("%s: the app's own colours are the set's, none lifted (every text token reads as drawn)", (_n, p, id) => {
    expect(p).toMatchObject({
      bg: id.ink,
      chrome: id.ink,
      surface: id.surf,
      raised: id.raise,
      sheet: id.sheet,
      menu: id.sheet,
      hairline: id.line,
      soft: id.soft,
      textBright: id.txt,
      text: id.txt,
      textSoft: id.txt2,
      textMuted: id.txt3,
      textDim: id.txt3,
      placeholder: id.txt3,
      accent: id.blue,
      warning: id.amber,
      error: id.coral,
      success: id.mint,
      bone: id.bone,
      onBone: id.onbone,
      onAccent: id.onfill,
      askGround: id.amberd,
    });
    expect(p.tints).toMatchObject({ accentBadge: id.blued, successBadge: id.mintd, warningBadge: id.amberd, errorBadge: id.corald, selected: id.raise, diffAdded: id.tadd, diffRemoved: id.tdel });
  });

  it("a dark theme wears Night, a light one Day; the terminal keeps the theme's colours", () => {
    for (const t of BUILTIN_THEMES) {
      const p = paletteFrom(t);
      expect(p.bg, t.name).toBe(t.dark ? NIGHT.ink : DAY.ink);
      expect(p.ansi[1], t.name).toBe(`#${t.ansi[1]}`);
    }
    expect(dark.name).toBe("Dark Default");
    expect(dark.dark).toBe(true);
    expect(light.dark).toBe(false);
  });
});

describe.each(BUILTIN_THEMES.map((t) => [t.name, t] as const))("text contrast in %s (WCAG AA, 4.5:1)", (_name, theme) => {
  const colors = paletteFrom(theme);
  const pairs = Object.entries(TEXT_ON).flatMap(([ground, fgs]) => fgs.map((fg) => [fg, ground as Ground] as const));

  it.each(pairs)("%s on %s", (fg, ground) => {
    expect(contrast(colors[fg], colors[ground])).toBeGreaterThanOrEqual(MIN_CONTRAST);
  });

  it.each(TINTED_TEXT.map((t) => [t.fg, t.tint, t.ground, t.under] as const))("%s on %s over %s (under %s)", (fg, tint, ground, under) => {
    const base = under ? over(colors.tints[under], colors[ground]) : colors[ground];
    expect(contrast(colors[fg], over(colors.tints[tint], base))).toBeGreaterThanOrEqual(MIN_CONTRAST);
  });

  it("is dark or light as its ground is", () => {
    expect(colors.dark).toBe(theme.dark);
    expect(colors.bg).toBe(theme.dark ? NIGHT.ink : DAY.ink);
  });
});

describe("contrast lifting", () => {
  it("leaves a colour that reads as it is", () => {
    expect(lift("#ffffff", ["#000000"], "#e6e6e6")).toBe("#ffffff");
  });

  it("moves a colour that falls short toward the text colour until it reads on every ground", () => {
    // Light Default's text_muted (#888888) is 3.5:1 on white
    const lifted = lift("#888888", ["#ffffff", "#f3f3f3"], "#292929");
    expect(lifted).not.toBe("#888888");
    expect(contrast(lifted, "#ffffff")).toBeGreaterThanOrEqual(MIN_CONTRAST);
    expect(contrast(lifted, "#f3f3f3")).toBeGreaterThanOrEqual(MIN_CONTRAST);
    // the least it takes: one step less still falls short
    expect(contrast(lifted, "#f3f3f3")).toBeLessThan(5.2);
  });

  it("goes on past the text colour to black or white when that is not enough", () => {
    // #888888 is only 1.4:1 on #666666: on toward white
    const lifted = lift("#777777", ["#666666"], "#888888");
    expect(contrast(lifted, "#666666")).toBeGreaterThanOrEqual(MIN_CONTRAST);
    expect(luminance(lifted)).toBeGreaterThan(luminance("#888888"));
  });

  it("lifts a theme's block text only where it falls short on the identity's page", () => {
    let lifted = 0;
    for (const t of BUILTIN_THEMES) {
      const p = paletteFrom(t);
      const raw = `#${t.fg}`;
      if (contrast(raw, p.bg) >= MIN_CONTRAST) expect(p.fg, t.name).toBe(raw);
      else {
        lifted++;
        expect(p.fg, t.name).not.toBe(raw);
      }
      expect(contrast(p.fg, p.bg), t.name).toBeGreaterThanOrEqual(MIN_CONTRAST);
    }
    expect(lifted).toBeLessThan(BUILTIN_THEMES.length);
  });

  it("a malformed token takes Dark Default's", () => {
    const broken = paletteFrom({ ...DARK_DEFAULT, accent: "nope", ansi: ["x"] });
    expect(broken.accent).toBe(dark.accent);
    expect(broken.magenta).toBe(dark.magenta);
  });
});

describe("avatars", () => {
  it("keep their colour in Dark Default and show in every theme (3:1, a decorative mark)", () => {
    for (const c of AVATAR_COLORS) expect(avatarInk(c, dark)).toBe(c);
    for (const t of BUILTIN_THEMES) {
      const p = paletteFrom(t);
      for (const c of AVATAR_COLORS) {
        const ink = avatarInk(c, p);
        for (const under of [p.bg, p.surface])
          expect(contrast(ink, over(`${c}2e`, under)), `${t.name} ${c}`).toBeGreaterThanOrEqual(MARK_CONTRAST);
      }
    }
    // a pale yellow on Light Default is lifted
    expect(avatarInk("#fefdc2", paletteFrom(LIGHT_DEFAULT))).not.toBe("#fefdc2");
  });

  it("a coding agent's logo keeps its own colours (a brand mark is never recoloured), on its tile's tint", () => {
    // the logos are images (ui/AgentLogo.tsx): only OpenCode's one-colour mark takes a colour, the accent
    const logo = readFileSync(new URL("../src/ui/AgentLogo.tsx", import.meta.url), "utf8");
    expect(logo).toContain('logo === "opencode" ? colors.accent : undefined');
    expect(logo).not.toContain("avatarInk");
    const avatar = readFileSync(new URL("../src/ui/Avatar.tsx", import.meta.url), "utf8");
    expect(avatar).toContain('logo === "claude" ? `${CLAUDE_COLOR}1f`');
    const tabs = readFileSync(new URL("../src/ui/AllTabs.tsx", import.meta.url), "utf8");
    expect(tabs).toContain("<Tile agent={r.agent} program={r.program}");
    expect(tabs).toContain("<Tile agent={p.agent} program={p.program}");
    expect(tabs).not.toContain("CLAUDE_COLOR");
  });
});

describe("other grounds", () => {
  it("camera pages read on the camera's black (Dark Default, whatever the theme)", () => {
    for (const fg of CAMERA_TEXT) expect(contrast(dark[fg], dark.camera), fg).toBeGreaterThanOrEqual(MIN_CONTRAST);
  });

  it("lays a tint over its ground", () => {
    expect(over("#ffffff80", "#000000")).toBe("#808080");
  });

  it("a Search output match reads on every card: the plain card and the running one (its tint over the page)", () => {
    for (const t of BUILTIN_THEMES) {
      const c = paletteFrom(t);
      expect(contrast(c.textBright, over(c.tints.match, c.surface)), `${t.name} surface`).toBeGreaterThanOrEqual(MIN_CONTRAST);
      expect(contrast(c.textBright, over(c.tints.match, over(c.tints.running, c.bg))), `${t.name} running`).toBeGreaterThanOrEqual(MIN_CONTRAST);
    }
    // the mark draws its text bright on the match tint (ui/Marked.tsx)
    const marked = readFileSync(new URL("../src/ui/Marked.tsx", import.meta.url), "utf8");
    expect(marked).toMatch(/mark: \{ backgroundColor: colors\.tints\.match, color: colors\.textBright \}/);
  });

  it("computes WCAG ratios (black/white 21, equal colors 1)", () => {
    expect(contrast("#000000", "#ffffff")).toBeCloseTo(21, 5);
    expect(contrast("#569cd6", "#569cd6")).toBe(1);
  });

  it("a field's placeholder is the boards' grey (txt3) and reads on a field and a sheet, Night and Day", () => {
    for (const c of [dark, light]) {
      expect(c.placeholder).toBe(c.textMuted);
      expect(contrast(c.placeholder, c.surface)).toBeGreaterThanOrEqual(MIN_CONTRAST);
      expect(contrast(c.placeholder, c.sheet)).toBeGreaterThanOrEqual(MIN_CONTRAST);
    }
  });
});
