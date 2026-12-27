import { describe, expect, it } from "vitest";
import { readFileSync } from "node:fs";
import { BUILTIN_THEMES } from "../src/themes.data";
import { APP_THEMES, PHONE_DARK, PHONE_LIGHT } from "../src/themes.phone";
import {
  CAMERA_TEXT,
  DARK_DEFAULT,
  FLAT_SURFACE,
  LIGHT_DEFAULT,
  MIN_CONTRAST,
  TEXT_ON,
  TINTED_TEXT,
  contrast,
  lift,
  luminance,
  over,
  paletteFrom,
  STRONG_LINE,
  STRONG_TEXT,
  strongerContrast,
  withAlpha,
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
      // a menu sits on the sheet's ground
      menu: "#000000",
      // border #262629 (the desktop spec's, opaque)
      hairline: "#262629",
      textBright: "#ffffff",
      text: "#e6e6e6",
      accent: "#19aad8",
      error: "#ff8272",
      warning: "#e5a01a",
      fg: "#ffffff",
      // the primary button: the accent filled, the page's ink on it
      onAccent: "#050505",
      bone: "#ffffff",
    });
    // text_muted (4.3:1 on a card) and success (on its badge) fall short somewhere: lifted, a little
    for (const [name, token] of [["textMuted", "#828282"], ["textDim", "#828282"], ["success", "#1ca05a"]] as const) {
      expect(dark[name], name).not.toBe(token);
      expect(contrast(dark[name], token), name).toBeLessThan(1.6);
    }
  });

  it("Light Default keeps its tokens where they read, lifting only what falls short", () => {
    // the desktop spec's light column: an #f8f8fa page, white cards, an #ececef chrome
    expect(light).toMatchObject({ bg: "#f8f8fa", surface: "#ffffff", sheet: "#ececef", textBright: "#09090b", text: "#18181b" });
    // text_muted reads on the page (lifted where it would not)
    expect(contrast(light.textMuted, light.bg)).toBeGreaterThanOrEqual(MIN_CONTRAST);
  });

  it("every theme's page is its own bg, its cards its surface, its accent its own; the terminal keeps the theme's colours", () => {
    for (const t of BUILTIN_THEMES) {
      const p = paletteFrom(t);
      expect(p.bg, t.name).toBe(over(`#${t.bg}`, "#000000"));
      const own = over(`#${t.surface}`, p.bg);
      // a flat theme (its surface is its page) gets its cards a step off the page (FLAT_SURFACE)
      expect(p.surface, t.name).toBe(contrast(own, p.bg) < FLAT_SURFACE ? over(withAlpha(p.textBright, 0x14), p.bg) : own);
      expect(contrast(p.surface, p.bg), t.name).toBeGreaterThan(1.05);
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

describe("the phone's own Dark and Light (the Rift Paper design system)", () => {
  const D = paletteFrom(PHONE_DARK);
  const L = paletteFrom(PHONE_LIGHT);

  it("Dark is the first theme offered; both lead the desktop's, no two share a name", () => {
    expect(APP_THEMES.map((t) => t.name)).toEqual(["Dark", "Light", ...BUILTIN_THEMES.map((t) => t.name)]);
    expect(new Set(APP_THEMES.map((t) => t.name)).size).toBe(APP_THEMES.length);
  });

  it("wears the design system's colours", () => {
    expect(D).toMatchObject({ bg: "#1c1b18", sheet: "#262420", surface: "#35322b", hairline: "#3f3b33", accent: "#8db8dc", onAccent: "#14202b", success: "#8cc79b", warning: "#e3b566" });
    expect(L).toMatchObject({ bg: "#f6f3ec", sheet: "#fcfbf7", surface: "#eae4d7", hairline: "#d6cfc0", textBright: "#1c1b18", accent: "#1e4b6e", onAccent: "#fcfbf7" });
  });

  it("keeps the terminal dark in both, on its own ground, its inks readable there", () => {
    expect([D.terminal.ground, L.terminal.ground]).toEqual(["#0d0c0a", "#1c1b18"]);
    for (const p of [D, L]) {
      expect(contrast(p.terminal.ink, p.terminal.ground)).toBeGreaterThanOrEqual(MIN_CONTRAST);
      expect(contrast(p.terminal.dim, p.terminal.ground)).toBeGreaterThanOrEqual(MIN_CONTRAST);
      // red to cyan; black and its bright half are grounds
      for (const i of [1, 2, 3, 4, 5, 6, 7, 8, 15]) expect(contrast(p.terminal.ansi[i]!, p.terminal.ground), `${p.name} ansi ${i}`).toBeGreaterThanOrEqual(MIN_CONTRAST);
    }
    // a desktop theme's terminal is the theme itself
    expect(dark.terminal.ground).toBe(dark.bg);
  });
});

describe.each(APP_THEMES.map((t) => [t.name, t] as const))("text contrast in %s (WCAG AA, 4.5:1)", (_name, theme) => {
  const colors = paletteFrom(theme);

  it("what the app writes on the terminal's ground (Home's previews, a command to confirm)", () => {
    const { ground, ink, dim, ansi } = colors.terminal;
    for (const c of [ink, dim, ...ansi]) expect(contrast(c, ground), `${c} on ${ground}`).toBeGreaterThanOrEqual(MIN_CONTRAST);
  });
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

describe.each(APP_THEMES.map((t) => [t.name, t] as const))("Increase Contrast in %s", (_name, theme) => {
  const plain = paletteFrom(theme);
  const strong = strongerContrast(plain);
  it("lines at 3:1 and quiet text at 7:1 on every ground, as near as the theme's own text gets; the rest is the theme's", () => {
    for (const ground of [strong.bg, strong.surface, strong.sheet, strong.menu]) {
      const most = contrast(plain.textBright, ground);
      for (const line of [strong.hairline, strong.menuRim]) expect(contrast(line, ground)).toBeGreaterThanOrEqual(Math.min(STRONG_LINE, most) - 0.01);
      for (const quiet of [strong.textMuted, strong.textDim, strong.placeholder]) expect(contrast(quiet, ground)).toBeGreaterThanOrEqual(Math.min(STRONG_TEXT, most) - 0.01);
    }
    const { hairline: _h, menuRim: _r, textMuted: _m, textDim: _d, placeholder: _p, ...rest } = strong;
    expect(plain).toMatchObject(rest);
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

describe("other grounds", () => {
  it("camera pages read on the camera's black, whatever the theme", () => {
    for (const fg of CAMERA_TEXT) expect(contrast(dark[fg], dark.camera), fg).toBeGreaterThanOrEqual(MIN_CONTRAST);
  });

  it("lays a tint over its ground", () => {
    expect(over("#ffffff80", "#000000")).toBe("#808080");
  });

  it("Find's marks read on the terminal in every theme: a match under the yellow's tint, the current one the page's colour on the yellow", () => {
    // the core draws them (crates/rift-mobile/src/render.rs): the tint's alpha, the current match's ink
    const render = readFileSync(new URL("../../crates/rift-mobile/src/render.rs", import.meta.url), "utf8");
    const tint = Number(/pub const FIND_TINT: f32 = ([\d.]+);/.exec(render)?.[1]);
    expect(Number(/pub const FIND_CONTRAST: f32 = ([\d.]+);/.exec(render)?.[1])).toBe(MIN_CONTRAST);
    // the current match's ink: the page's colour, moved toward white or black until it reads
    expect(render).toContain("pal.bg.with_min_contrast(find_ground(pal), FIND_CONTRAST)");
    expect(render).toContain(".map(|c| (c, current_ink));");
    // the tint thins in 0.02 steps until the text reads: every builtin theme keeps a visible one
    expect(render).toContain(".map(|step| FIND_TINT - step as f32 * 0.02)");
    const hex = (a: number) => Math.round(a * 255).toString(16).padStart(2, "0");
    for (const t of [...BUILTIN_THEMES, PHONE_DARK.terminal!, PHONE_LIGHT.terminal!]) {
      const [fg, bg, yellow] = [`#${t.fg}`, `#${t.bg}`, `#${t.ansi[3]}`];
      const alpha = [...Array(11).keys()].map((s) => tint - s * 0.02).find((a) => contrast(fg, over(`${yellow}${hex(a)}`, bg)) >= MIN_CONTRAST);
      expect(alpha, `${t.name} match`).toBeGreaterThanOrEqual(0.12);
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
