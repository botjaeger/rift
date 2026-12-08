import { describe, expect, it } from "vitest";
import { readFileSync } from "node:fs";
import { AVATAR_COLORS } from "../src/avatar";
import { BUILTIN_THEMES } from "../src/themes.data";
import {
  CAMERA_TEXT,
  MARK_CONTRAST,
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

describe("the app wears the theme's own colours (decision 1: no colour set of the phone's own)", () => {
  it("Dark Default: every surface and text is the theme's token, none lifted", () => {
    // crates/rift-core/src/theme/dark-default.toml
    expect(dark).toMatchObject({
      bg: "#050505",
      chrome: "#050505",
      surface: "#1e1e1e",
      sheet: "#000000",
      menu: "#1e1e1e",
      // border #ffffff1a over a card
      hairline: over("#ffffff1a", "#1e1e1e"),
      textBright: "#ffffff",
      text: "#e6e6e6",
      textSoft: "#9b9b9b",
      accent: "#19aad8",
      error: "#ff8272",
      warning: "#e5a01a",
      fg: "#ffffff",
      // the primary button: the accent filled, the page's ink on it; a toast: the bright text, the ink on it
      onAccent: "#050505",
      bone: "#ffffff",
      onBone: "#050505",
    });
    // text_muted (4.3:1 on a card) and success (on its badge) fall short somewhere: lifted, a little
    for (const [name, token] of [["textMuted", "#828282"], ["textDim", "#828282"], ["success", "#1ca05a"]] as const) {
      expect(dark[name], name).not.toBe(token);
      expect(contrast(dark[name], token), name).toBeLessThan(1.6);
    }
  });

  it("Light Default keeps its tokens where they read, lifting only what falls short", () => {
    expect(light).toMatchObject({ bg: "#ffffff", surface: "#ffffff", sheet: "#f3f3f3", textBright: "#000000", text: "#292929" });
    // text_muted #888888 is 3.5:1 on white: lifted
    expect(light.textMuted).not.toBe("#888888");
    expect(contrast(light.textMuted, light.bg)).toBeGreaterThanOrEqual(MIN_CONTRAST);
  });

  it("every theme's page is its own bg, its cards its surface, its accent its own; the terminal keeps the theme's colours", () => {
    for (const t of BUILTIN_THEMES) {
      const p = paletteFrom(t);
      expect(p.bg, t.name).toBe(over(`#${t.bg}`, "#000000"));
      expect(p.surface, t.name).toBe(over(`#${t.surface}`, p.bg));
      expect(p.sheet, t.name).toBe(over(`#${t.bg_chrome}`, p.bg));
      expect(p.ansi[1], t.name).toBe(`#${t.ansi[1]}`);
    }
    expect(dark.name).toBe("Dark Default");
    expect(dark.dark).toBe(true);
    expect(light.dark).toBe(false);
  });

  it("negative control: a theme's own colours move the app (no fixed set over them)", () => {
    const red = paletteFrom({ ...DARK_DEFAULT, bg: "200000", surface: "300000", accent: "ff5555" });
    expect([red.bg, red.surface, red.accent]).toEqual(["#200000", "#300000", "#ff5555"]);
    expect(red.tints.accentBadge).toBe("#ff555524");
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
    expect(colors.bg).toBe(over(`#${theme.bg}`, "#000000"));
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

  it("lifts a theme's block text only where it falls short on a ground it is drawn on", () => {
    let lifted = 0;
    for (const t of BUILTIN_THEMES) {
      const p = paletteFrom(t);
      const raw = `#${t.fg}`;
      // the page, and the tints block text is drawn on (TINTED_TEXT)
      const grounds = [p.bg, ...TINTED_TEXT.filter((x) => x.fg === "fg").map((x) => over(p.tints[x.tint], p[x.ground]))];
      if (grounds.every((g) => contrast(raw, g) >= MIN_CONTRAST)) expect(p.fg, t.name).toBe(raw);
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
    // the mark fills the match amber, its text the fill's ink (ui/Marked.tsx, the PaneSearch board)
    const marked = readFileSync(new URL("../src/ui/Marked.tsx", import.meta.url), "utf8");
    expect(marked).toMatch(/mark: \{ backgroundColor: colors\.warning, color: colors\.onAccent \}/);
    for (const t of BUILTIN_THEMES) {
      const c = paletteFrom(t);
      expect(contrast(c.onAccent, c.warning), `${t.name} mark`).toBeGreaterThanOrEqual(MIN_CONTRAST);
    }
  });

  it("computes WCAG ratios (black/white 21, equal colors 1)", () => {
    expect(contrast("#000000", "#ffffff")).toBeCloseTo(21, 5);
    expect(contrast("#569cd6", "#569cd6")).toBe(1);
  });

  it("a field's placeholder is the boards' grey (txt3) and reads on a field and a sheet, dark and light", () => {
    for (const c of [dark, light]) {
      expect(c.placeholder).toBe(c.textMuted);
      expect(contrast(c.placeholder, c.surface)).toBeGreaterThanOrEqual(MIN_CONTRAST);
      expect(contrast(c.placeholder, c.sheet)).toBeGreaterThanOrEqual(MIN_CONTRAST);
    }
  });
});
