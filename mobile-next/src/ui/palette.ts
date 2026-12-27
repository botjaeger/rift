// The app's colours, free of React Native imports so the contrast test runs in node. Every colour
// comes from the theme in use (a computer's `theme`, or one of the builtin themes in
// themes.data.ts, or the phone's own Dark and Light in themes.phone.ts; Dark when no theme is
// known): nothing lays another colour set over it. The theme's tokens, as the boards' CSS uses them: bg = the page's ground (`.ph`), chrome =
// bg (the bars sit on the page: the boards draw no band under them), surface = a card, a field, a
// secondary button, a boxed icon button (a control's fill), sheet = bg_chrome (a sheet's and a
// menu's ground), hairline = border laid over a card (`.card`'s
// line), textBright = text_bright (titles, a
// row's label), text = text_ui (body text), textMuted, textDim and placeholder = text_muted (`.s`, `.v`, `.lab`), accent (prompts,
// links, focus, the primary button's fill), success, error, warning, the ANSI colours, `fg` (block
// output), magenta (ANSI magenta), indigo (the accent mixed half with magenta, as the desktop mixes
// it), the selection and `term` (the pane's palette for the core). Derived: raised = text_bright
// at 6 % over a card (an icon tile), bone = textBright (the waiting cursor), onAccent = bg or text_bright, whichever reads on the filled
// accent, amber, red and green (dark words on a dark theme's primary button), askGround and the
// tints (TINT_OF: badges, the current row, the diffs, the chips' fill, the running block). Every text colour
// is then held to 4.5:1 on each ground it is drawn on (TEXT_ON, TINTED_TEXT): one that falls
// short is lifted toward the text colour (`text`, then black or white), as the desktop does for
// its hint text (test/contrast.test.ts).

import type { Theme } from "../protocol/types";
import type { AppTheme } from "../themes.phone";
import { terminalPalette } from "../terminal";
import { BUILTIN_THEMES } from "../themes.data";

/** The app's colour names (the contrast pairs name them). */
export type ColorName =
  | "bg"
  | "chrome"
  | "surface"
  | "hairline"
  | "textBright"
  | "text"
  | "textMuted"
  | "textDim"
  | "accent"
  | "success"
  | "error"
  | "warning"
  | "magenta"
  | "indigo"
  | "fg"
  | "onAccent"
  | "placeholder"
  | "camera"
  | "viewfinder"
  | "selection"
  | "raised"
  | "menu"
  | "segmentOn"
  | "askGround"
  | "sheet"
  | "bone"
  | "menuRim";

export type TintName =
  | "accentBadge"
  | "successBadge"
  | "warningBadge"
  | "errorBadge"
  | "chipFill"
  | "running"
  | "selected"
  | "bellOn"
  | "diffAdded"
  | "diffRemoved"
  | "answerAdded"
  | "answerRemoved"
  | "match"
  | "group";

/** The terminal's own colours, for what the app draws of it (a tab's thumbnail, a theme's preview). */
export interface TerminalInk {
  readonly ground: string;
  readonly ink: string;
  readonly dim: string;
  readonly cursor: string;
  readonly ansi: readonly string[];
}

/** What `useColors()` gives: every colour by name, the tints, and the theme it came from. */
export type Palette = Readonly<Record<ColorName, string>> & {
  readonly tints: Readonly<Record<TintName, string>>;
  /** The theme's 16 ANSI colours (`#rrggbb`). */
  readonly ansi: readonly string[];
  readonly terminal: TerminalInk;
  /** A dark ground: light status bar and keyboard. */
  readonly dark: boolean;
  /** The theme's name ("Dark Default"). */
  readonly name: string;
  /** The pane terminal's palette for the core: the theme's raw tokens (`terminalPalette`), never the lifted ones above. */
  readonly term: string;
};

/** Grounds text is drawn on (TEXT_ON's keys). */
export type Ground =
  | "bg"
  | "chrome"
  | "surface"
  | "menu"
  | "raised"
  | "askGround"
  | "sheet"
  | "accent"
  | "warning"
  | "error"
  | "success"
  | "camera";

/**
 * Every text colour the app draws, on each ground it is drawn on. test/contrast.test.ts holds
 * each pair to WCAG AA (4.5:1) in every builtin theme; paletteFrom lifts a colour that falls
 * short. Camera pages draw on the camera's black in the phone's Dark whatever the theme
 * (CAMERA_TEXT).
 */
export const TEXT_ON: Readonly<Record<Exclude<Ground, "camera">, readonly ColorName[]>> = {
  // the command field's placeholder too (the field is the page's ground)
  bg: ["textBright", "text", "fg", "textMuted", "textDim", "placeholder", "accent", "success", "warning", "error", "magenta", "indigo"],
  chrome: ["textBright", "text", "textMuted", "textDim", "accent", "success", "warning", "error", "magenta", "indigo"],
  // a field's placeholder too
  surface: ["textBright", "text", "textMuted", "textDim", "placeholder", "accent", "success", "warning", "error"],
  // menus, key tips and toasts (Close Pane and Close Tab in the destructive red, Undo in the accent)
  menu: ["textBright", "textMuted", "accent", "success", "warning", "error"],
  // the pane's loading card, a chosen segment, a list's current row
  raised: ["textBright", "text", "textMuted", "accent", "error"],
  // a sheet's ground (the boards' --sheet)
  sheet: ["textBright", "text", "textMuted", "placeholder", "accent", "success", "warning", "error", "fg"],
  // a folded question
  askGround: ["textBright", "warning"],
  // a filled button or badge's label
  accent: ["onAccent"],
  // the count on a back badge (the panes that need you)
  warning: ["onAccent"],
  error: ["onAccent"],
  success: ["onAccent"],
};

/** What a camera page (Add a computer) draws on the camera's black, in the phone's Dark. */
export const CAMERA_TEXT: readonly ColorName[] = ["textBright", "text", "textMuted", "warning"];

/** The Search output's match colour: the boards' gold in every theme (no theme token holds it). */
const MATCH_GOLD = "#ffd700";

/**
 * The tinted grounds, each a token at low alpha over a card or the page (the boards' badges,
 * `.row.sel`, `.add`, `.del`). TINTED_TEXT lists each text drawn on one; test/contrast.test.ts
 * checks them.
 */
const TINT_OF: Readonly<Record<TintName, readonly [ColorName | typeof MATCH_GOLD, number]>> = {
  /** A prompt chip's fill (text_bright 4 %, on chrome), as the desktop's `chip_fill`. */
  chipFill: ["textBright", 0x0a],
  /** The running block's ground (on bg). */
  running: ["accent", 0x14],
  /** The bell that is on (on the running block's ground). */
  bellOn: ["accent", 0x33],
  /** A Search output match in a block's command or output: the New Blocks board's `#ffd70055`, in every theme. */
  match: [MATCH_GOLD, 0x55],
  /** A badge's or banner's ground, an armed destructive button's: its colour at 14 %. */
  accentBadge: ["accent", 0x24],
  successBadge: ["success", 0x24],
  warningBadge: ["warning", 0x24],
  errorBadge: ["error", 0x24],
  /** A list's current row and a chosen radio (`.row.sel`): text_bright at 5 %. */
  selected: ["textBright", 0x0d],
  /** The diffs' added and removed lines (`.add`, `.del`), and an answer's. */
  diffAdded: ["success", 0x2e],
  diffRemoved: ["error", 0x2e],
  answerAdded: ["success", 0x2e],
  answerRemoved: ["error", 0x2e],
  /** A pushed page's list group (R13: Computers, a computer, Connection), round its row cards: text_bright at 4 % over the page. */
  group: ["textBright", 0x0a],
};

/** Text on a tint over a ground; `under`: a second tint between them (a mark on the running card). */
export const TINTED_TEXT: readonly { fg: ColorName; tint: TintName; ground: "bg" | "chrome" | "surface"; under?: TintName }[] = [
  // the prompt chips' parts, on the chip fill over the command line's chrome ground
  ...(["textBright", "text", "textMuted", "textDim", "accent", "success", "warning", "error", "magenta", "indigo"] as const).map(
    (fg) => ({ fg, tint: "chipFill" as const, ground: "chrome" as const }),
  ),
  { fg: "accent", tint: "accentBadge", ground: "surface" },
  { fg: "accent", tint: "accentBadge", ground: "chrome" },
  // the Run sheet's first completion (surface) and its kind
  { fg: "textBright", tint: "accentBadge", ground: "surface" },
  { fg: "textMuted", tint: "accentBadge", ground: "surface" },
  // the command line's first completion and its source (on the chrome)
  { fg: "textBright", tint: "accentBadge", ground: "chrome" },
  { fg: "textMuted", tint: "accentBadge", ground: "chrome" },
  { fg: "success", tint: "successBadge", ground: "surface" },
  { fg: "warning", tint: "warningBadge", ground: "surface" },
  { fg: "textBright", tint: "errorBadge", ground: "surface" },
  { fg: "textBright", tint: "running", ground: "bg" },
  { fg: "fg", tint: "running", ground: "bg" },
  // the running card's latest line
  { fg: "text", tint: "running", ground: "bg" },
  { fg: "accent", tint: "running", ground: "bg" },
  { fg: "success", tint: "running", ground: "bg" },
  // a list's current row (on the page) and Portals' needs-you row (on its card): title, line, mark's time
  ...(["textBright", "textMuted", "accent", "success", "warning", "error"] as const).flatMap((fg) =>
    (["bg", "surface"] as const).map((ground) => ({ fg, tint: "selected" as const, ground })),
  ),
  { fg: "fg", tint: "diffAdded", ground: "chrome" },
  { fg: "success", tint: "diffAdded", ground: "chrome" },
  { fg: "fg", tint: "diffRemoved", ground: "chrome" },
  { fg: "textBright", tint: "diffRemoved", ground: "chrome" },
  // the Diff sheet's removed lines in red, every line's number muted (Stitch top-bar-diff)
  { fg: "error", tint: "diffRemoved", ground: "chrome" },
  { fg: "textMuted", tint: "diffAdded", ground: "chrome" },
  { fg: "textMuted", tint: "diffRemoved", ground: "chrome" },
  // Changes' D on its tint (Stitch top-bar-changes)
  { fg: "error", tint: "errorBadge", ground: "surface" },
  { fg: "textBright", tint: "answerAdded", ground: "chrome" },
  { fg: "textBright", tint: "answerRemoved", ground: "chrome" },
  // a Search output match on a block card, and on the running card (its tint over the page)
  { fg: "textBright", tint: "match", ground: "surface" },
  { fg: "textBright", tint: "match", ground: "bg", under: "running" },
];

/** The least contrast every text and ground pair keeps (WCAG AA). */
export const MIN_CONTRAST = 4.5;

/** Below this ratio to the page a theme's `surface` is the page itself (paletteFrom lifts it). */
export const FLAT_SURFACE = 1.05;

/** Below this ratio to the page a menu on the sheet's ground keeps a line round it. */
export const FLAT_SHEET = 1.1;

const HEX = /^[0-9a-f]{6}([0-9a-f]{2})?$/i;

/** A wire colour (`rrggbb` / `rrggbbaa`) as `#rrggbb` / `#rrggbbaa`; null when it is not one. */
export function cssColor(wire: string): string | null {
  return HEX.test(wire) ? `#${wire.toLowerCase()}` : null;
}

const channel = (hex: string, i: number) => parseInt(hex.slice(1 + i * 2, 3 + i * 2), 16);
const toHex = (rgb: readonly number[]) => `#${rgb.map((v) => Math.round(v).toString(16).padStart(2, "0")).join("")}`;

/** `#rrggbbaa` over the opaque `ground`, as one opaque `#rrggbb` (`#rrggbb` stays as it is). */
export function over(rgba: string, ground: string): string {
  if (rgba.length === 7) return rgba;
  const a = parseInt(rgba.slice(7, 9), 16) / 255;
  return toHex([0, 1, 2].map((i) => channel(rgba, i) * a + channel(ground, i) * (1 - a)));
}

/** `#rrggbb` with an alpha byte: the mockups' tinted grounds. */
export const withAlpha = (hex: string, alpha: number) => `${hex.slice(0, 7)}${alpha.toString(16).padStart(2, "0")}`;

/** `a` moved `t` (0–1) of the way to `b` (opaque `#rrggbb`). */
export function mix(a: string, b: string, t: number): string {
  return toHex([0, 1, 2].map((i) => channel(a, i) + (channel(b, i) - channel(a, i)) * t));
}

/** WCAG 2 relative luminance of an `#rrggbb` color. */
export function luminance(hex: string): number {
  const ch = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
  const [r, g, b] = ch.map((v) => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)) as [number, number, number];
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** WCAG 2 contrast ratio of two opaque `#rrggbb` colors. */
export function contrast(a: string, b: string): number {
  const x = luminance(a);
  const y = luminance(b);
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
}

/**
 * `fg` as it reads on every one of `grounds` (opaque): itself when it does, else moved toward
 * `toward` (the text colour) and on toward black or white, whichever the grounds need, in small
 * steps until it holds MIN_CONTRAST on all of them.
 */
export function lift(fg: string, grounds: readonly string[], toward: string, minimum = MIN_CONTRAST): string {
  const reads = (c: string) => grounds.every((g) => contrast(c, g) >= minimum);
  if (reads(fg)) return fg;
  // the extreme the grounds have most contrast with, judged by the darkest and lightest of them
  const lum = grounds.map(luminance);
  const black = (Math.min(...lum) + 0.05) / 0.05;
  const white = 1.05 / (Math.max(...lum) + 0.05);
  const extreme = black >= white ? "#000000" : "#ffffff";
  const STEPS = 32;
  for (let i = 1; i <= STEPS; i++) {
    const c = mix(fg, toward, i / STEPS);
    if (reads(c)) return c;
  }
  for (let i = 1; i <= STEPS; i++) {
    const c = mix(toward, extreme, i / STEPS);
    if (reads(c)) return c;
  }
  return extreme;
}

/** `#rrggbb` of a ground token: one with alpha is laid over `under`. */
const opaque = (c: string, under: string) => over(c, under);

/** Of `candidates`, the one with the most contrast on its least-contrasting ground in `grounds`. */
const mostLegible = (candidates: readonly string[], grounds: readonly string[]) =>
  candidates.reduce((best, c) => (Math.min(...grounds.map((g) => contrast(c, g))) > Math.min(...grounds.map((g) => contrast(best, g))) ? c : best));

/** The text drawn on a filled colour (a filled button, a badge): judged on the fills as drawn. */
const ON_FILL: readonly ColorName[] = ["onAccent"];

/**
 * The app's palette for `theme`: the theme's own tokens for every surface and text, the derived
 * colours and tints, and every text colour lifted where a pair falls short. A token that is not
 * a colour takes Dark Default's.
 */
export function paletteFrom(theme: AppTheme): Palette {
  const base = DARK_DEFAULT;
  const tok = (k: keyof Omit<Theme, "name" | "dark" | "ansi" | "cursor">) => cssColor(theme[k]) ?? cssColor(base[k])!;
  const ansiOf = (t: Theme) =>
    Array.from({ length: 16 }, (_, i) => cssColor(t.ansi[i] ?? "") ?? cssColor(base.ansi[i]!)!).map((c) => c.slice(0, 7));
  const ansi = ansiOf(theme);
  // every token opaque: one with alpha is laid over the page (a border over a card)
  const bg = opaque(tok("bg"), "#000000");
  const textBright = opaque(tok("text_bright"), bg);
  // A card, a round button, the message box and the key row stand on the page by their fill. Light
  // Default, Catppuccin Latte, Gruvbox Light and Solarized Light give `surface` the page's own
  // colour (the desktop draws its cards with lines): there every one of them vanished into the
  // page, so a flat theme's cards are text_bright at 8 % over it, a step the sheet's ground keeps too.
  const surfaceTok = opaque(tok("surface"), bg);
  const surface = contrast(surfaceTok, bg) < FLAT_SURFACE ? over(withAlpha(textBright, 0x14), bg) : surfaceTok;
  const text = opaque(tok("text_ui"), bg);
  const muted = opaque(tok("text_muted"), bg);
  const accent = opaque(tok("accent"), bg);
  const sheet = opaque(tok("bg_chrome"), bg);
  const hairline = over(tok("border"), surface);
  const raised = over(withAlpha(textBright, 0x0f), surface);
  const magenta = ansi[5]!;
  const raw: Record<ColorName, string> = {
    bg,
    // the bars sit on the page (the boards draw no band under them)
    chrome: bg,
    surface,
    hairline,
    textBright,
    text,
    textMuted: muted,
    textDim: muted,
    accent,
    success: opaque(tok("success"), bg),
    error: opaque(tok("error"), bg),
    warning: opaque(tok("warning"), bg),
    magenta,
    // floor, as the desktop's integer mix
    indigo: toHex([0, 1, 2].map((i) => Math.floor((channel(accent, i) + channel(magenta, i)) / 2))),
    // block output on the page: the theme's terminal text
    fg: opaque(tok("fg"), bg),
    // chosen once the fills are known (ON_FILL)
    onAccent: bg,
    bone: textBright,
    placeholder: muted,
    // the camera is black in every theme
    camera: "#000000",
    viewfinder: "#121212",
    selection: tok("selection"),
    raised,
    // menus (the filter, ⋯, +): the sheet's ground, their tiles a control's fill
    menu: sheet,
    // where the sheet's ground hardly stands off the page (Dark Default's black) a menu keeps a line
    menuRim: contrast(sheet, bg) < FLAT_SHEET ? hairline : sheet,
    // a sheet's ground (`.sheet`): the theme's chrome
    sheet,
    // a chosen segment, with a hairline round it
    segmentOn: sheet,
    // a question card's ground (`.ask`): the caution at 8 % over the page
    askGround: over(withAlpha(opaque(tok("warning"), bg), 0x14), bg),
  };
  const tints = Object.fromEntries(
    Object.entries(TINT_OF).map(([name, [color, alpha]]) => [name, withAlpha(color === MATCH_GOLD ? color : raw[color], alpha)]),
  ) as Record<TintName, string>;
  // every opaque ground each text colour is drawn on: plain grounds, then tints over theirs
  const groundsOf = (c: Record<ColorName, string>) => {
    const grounds = new Map<ColorName, string[]>();
    const add = (fg: ColorName, g: string) => grounds.set(fg, [...(grounds.get(fg) ?? []), g]);
    for (const [ground, fgs] of Object.entries(TEXT_ON)) for (const fg of fgs) add(fg, c[ground as ColorName]);
    for (const t of TINTED_TEXT) add(t.fg, over(tints[t.tint], t.under ? over(tints[t.under], c[t.ground]) : c[t.ground]));
    return grounds;
  };
  const colors = { ...raw };
  for (const [fg, gs] of groundsOf(raw)) {
    if (ON_FILL.includes(fg)) continue;
    // the text colours themselves head straight for black or white
    const toward = fg === "text" || fg === "textBright" || fg === "fg" ? raw[fg] : raw.text;
    colors[fg] = lift(raw[fg], gs, toward);
  }
  // the waiting cursor is the bright text's tone, as drawn
  colors.bone = colors.textBright;
  // a field's placeholder is the muted text, as drawn (one grey for both)
  colors.placeholder = colors.textMuted;
  // the words on a fill, judged on the fills as drawn (lifted): the page's ground or the bright
  // text, whichever reads better, then lifted if that still falls short
  const onFill = groundsOf(colors);
  for (const fg of ON_FILL) {
    const gs = onFill.get(fg) ?? [];
    const own = fg === "onAccent" && theme.on_accent ? cssColor(theme.on_accent) : null;
    const pick = own ?? mostLegible([bg, textBright], gs);
    colors[fg] = lift(pick, gs, pick);
  }
  const screen = theme.terminal ?? theme;
  const ground = opaque(cssColor(screen.bg) ?? cssColor(base.bg)!, "#000000");
  const ink = opaque(cssColor(screen.fg) ?? cssColor(base.fg)!, ground);
  // the app's own words on the terminal's ground: held to the same contrast (the pane itself keeps the raw ones, `term`)
  const read = (c: string) => lift(c, [ground], ink);
  const terminal: TerminalInk = {
    ground,
    ink,
    dim: read(opaque(cssColor(screen.text_dim) ?? cssColor(base.text_dim)!, ground)),
    cursor: opaque(cssColor(screen.cursor ?? screen.accent) ?? ink, ground),
    ansi: ansiOf(screen).map(read),
  };
  return { ...colors, tints, ansi, terminal, dark: theme.dark, name: theme.name, term: terminalPalette(screen) };
}

/** The least contrast of a line, and of quiet text, with the phone's Increase Contrast on. */
export const STRONG_LINE = 3;
export const STRONG_TEXT = 7;

/**
 * `p` with Increase Contrast (iOS) or High contrast text (Android) on: lines at 3:1 on every ground
 * they are drawn on, and the quiet text at 7:1. The terminal keeps its theme's colours.
 */
export function strongerContrast(p: Palette): Palette {
  const grounds = [p.bg, p.surface, p.sheet, p.menu];
  const quiet = (c: string) => lift(c, grounds, p.textBright, STRONG_TEXT);
  const hairline = lift(p.hairline, grounds, p.textBright, STRONG_LINE);
  return { ...p, hairline, menuRim: hairline, textMuted: quiet(p.textMuted), textDim: quiet(p.textDim), placeholder: quiet(p.placeholder) };
}

const builtin = (name: string): Theme => {
  const t = BUILTIN_THEMES.find((x) => x.name === name);
  if (!t) throw new Error(`no builtin theme ${name}`);
  return t;
};

/** The desktop's default dark and light themes; Dark Default fills in for a token that is not a colour. */
export const DARK_DEFAULT: Theme = builtin("Dark Default");
export const LIGHT_DEFAULT: Theme = builtin("Light Default");
