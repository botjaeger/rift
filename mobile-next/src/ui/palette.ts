// The app's colours, free of React Native imports so the contrast test runs in node. The app's
// own surfaces wear the identity (the "Rift phone: identity" boards): the Night set on a dark
// theme, the Day set on a light one (IDENTITY), whatever the theme. The theme in use (a
// computer's `theme`, or one of the builtin themes in themes.data.ts) colours the terminal: its
// ANSI colours, `fg` (block output), magenta (ANSI magenta), indigo (the accent mixed half with
// magenta, as the desktop mixes it), the selection and `term` (the pane's palette for the core).
// The identity's names, as the boards' CSS: bg and chrome = ink, surface = surf, raised = raise
// (also the skeleton, a chosen segment, a switch that is off and a list's current row), sheet =
// sheet (sheets, menus, the pane's ⋯ menu), hairline = line, soft = soft (the hairline between a
// list's rows), textBright and text = txt, textSoft = txt2, textMuted, textDim and placeholder =
// txt3, accent = blue (prompts, links, focus), warning = amber (needs you), error = coral
// (failed), success = mint (done), bone = the cursor block's tone (the one primary button, a
// latched key, the active tab's underline, the waiting cursor) with onBone on it, onAccent = the
// text on a filled blue, amber, coral or mint ground, askGround = amberd, and the tinted grounds
// (accentBadge blued, successBadge mintd, warningBadge amberd, errorBadge corald, the diffs'
// tadd and tdel). Derived, where no board names a value: borderStrong / faint / chipFill
// (text_bright at 14 / 6 / 4 %), floating (surface at 94 %), the running block's tint. Every
// text colour is then held to 4.5:1 on each ground it is drawn on (TEXT_ON, TINTED_TEXT): one
// that falls short is lifted toward the text colour (`text`, then black or white), as the
// desktop does for its hint text. The identity's own tokens need no lift (test/contrast.test.ts).

import type { Theme } from "../protocol/types";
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
  | "borderStrong"
  | "glass"
  | "glassRim"
  | "rim"
  | "placeholder"
  | "floating"
  | "camera"
  | "viewfinder"
  | "selection"
  | "faint"
  | "switchOff"
  | "raised"
  | "menu"
  | "popover"
  | "segmentOn"
  | "skeleton"
  | "askGround"
  | "textSoft"
  | "soft"
  | "sheet"
  | "bone"
  | "onBone";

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
  | "match";

/** What `useColors()` gives: every colour by name, the tints, and the theme it came from. */
export type Palette = Readonly<Record<ColorName, string>> & {
  readonly tints: Readonly<Record<TintName, string>>;
  /** The theme's 16 ANSI colours (`#rrggbb`). */
  readonly ansi: readonly string[];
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
  | "popover"
  | "raised"
  | "askGround"
  | "sheet"
  | "accent"
  | "warning"
  | "error"
  | "success"
  | "bone"
  | "camera";

/**
 * Every text colour the app draws, on each ground it is drawn on. test/contrast.test.ts holds
 * each pair to WCAG AA (4.5:1) in every builtin theme; paletteFrom lifts a colour that falls
 * short. Camera pages draw on the camera's black in the Night set whatever the theme
 * (CAMERA_TEXT).
 */
export const TEXT_ON: Readonly<Record<Exclude<Ground, "camera">, readonly ColorName[]>> = {
  // the command field's placeholder too (the field is the page's ground)
  bg: ["textBright", "text", "textSoft", "fg", "textMuted", "textDim", "placeholder", "accent", "success", "warning", "error", "magenta", "indigo"],
  chrome: ["textBright", "text", "textSoft", "textMuted", "textDim", "accent", "success", "warning", "error", "magenta", "indigo"],
  // a field's placeholder too
  surface: ["textBright", "text", "textSoft", "textMuted", "textDim", "placeholder", "accent", "success", "warning", "error"],
  // menus and key tips (Close pane and Close tab in the destructive red)
  menu: ["textBright", "textMuted", "warning", "error"],
  // the pane's ⋯ menu: its titles, hints and Close in red
  popover: ["textBright", "text", "textMuted", "error"],
  // the pane's loading card, a chosen segment, a list's current row
  raised: ["textBright", "text", "textSoft", "textMuted", "accent", "error"],
  // a sheet's ground (the boards' --sheet)
  sheet: ["textBright", "text", "textSoft", "textMuted", "placeholder", "accent", "success", "warning", "error"],
  // a folded question
  askGround: ["textBright", "warning"],
  // a filled button or badge's label
  accent: ["onAccent"],
  // the count on a back badge (the panes that need you)
  warning: ["onAccent"],
  error: ["onAccent"],
  success: ["onAccent"],
  // the one primary button, a chosen filter, a toast
  bone: ["onBone"],
};

/** What a camera page (Pair a computer) draws on the camera's black, in the Night set. */
export const CAMERA_TEXT: readonly ColorName[] = ["textBright", "text", "textMuted", "warning"];

/** The Search output's match colour: the boards' gold in every theme (no theme token holds it). */
const MATCH_GOLD = "#ffd700";

/**
 * The tinted grounds no identity board names, as a token at low alpha over a card or page.
 * TINTED_TEXT lists each text drawn on one; test/contrast.test.ts checks them.
 */
const TINT_OF: Readonly<Record<Exclude<TintName, IdentityTint>, readonly [ColorName | typeof MATCH_GOLD, number]>> = {
  /** A prompt chip's fill (text_bright 4 %, on chrome), as the desktop's `chip_fill`. */
  chipFill: ["textBright", 0x0a],
  /** The running block's ground (on bg). */
  running: ["accent", 0x14],
  /** The bell that is on (on the running block's ground). */
  bellOn: ["accent", 0x33],
  /** A Search output match in a block's command or output: the New Blocks board's `#ffd70055`, in every theme. */
  match: [MATCH_GOLD, 0x55],
};

/** The tints the identity boards name (opaque): the badges' and banners' grounds, the current row, the diffs. */
type IdentityTint =
  | "accentBadge"
  | "successBadge"
  | "warningBadge"
  | "errorBadge"
  | "selected"
  | "diffAdded"
  | "diffRemoved"
  | "answerAdded"
  | "answerRemoved";

/** One identity set: the colours of the app's own surfaces, as the boards' CSS names them. */
interface Identity {
  ink: string;
  surf: string;
  raise: string;
  line: string;
  soft: string;
  txt: string;
  txt2: string;
  txt3: string;
  blue: string;
  blued: string;
  bone: string;
  onbone: string;
  amber: string;
  amberd: string;
  coral: string;
  corald: string;
  mint: string;
  mintd: string;
  tadd: string;
  tdel: string;
  sheet: string;
  /** Text on a filled blue, amber, coral or mint ground: `.btn.blue`'s colour. */
  onfill: string;
}

/** The identity boards' `.ph` (Night) and `.day` (Day) sets. */
export const NIGHT: Identity = {
  ink: "#0c0d10",
  surf: "#14161b",
  raise: "#1b1e24",
  line: "#2a2e37",
  soft: "#1d2027",
  txt: "#e8eaf0",
  txt2: "#a9afbb",
  txt3: "#868c9a",
  blue: "#5aa2e0",
  blued: "#16263a",
  bone: "#ebe6da",
  onbone: "#0c0d10",
  amber: "#f2b33d",
  amberd: "#2a2112",
  coral: "#f0706a",
  corald: "#2c1717",
  mint: "#5fd39a",
  mintd: "#11261c",
  tadd: "#12261b",
  tdel: "#2b1617",
  sheet: "#111318",
  onfill: "#0c0d10",
};

export const DAY: Identity = {
  ink: "#f4f3ee",
  surf: "#ffffff",
  raise: "#ebe9e2",
  line: "#d9d6cc",
  soft: "#e6e3da",
  txt: "#15171c",
  txt2: "#474d5a",
  txt3: "#5f6574",
  blue: "#2466a8",
  blued: "#dde8f4",
  bone: "#15171c",
  onbone: "#f4f3ee",
  amber: "#8a5800",
  amberd: "#f6ead2",
  coral: "#b3302a",
  corald: "#f7dfdc",
  mint: "#1c7148",
  mintd: "#dcefe4",
  tadd: "#dff0e5",
  tdel: "#f6e0dd",
  sheet: "#f8f7f3",
  onfill: "#ffffff",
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
  { fg: "textBright", tint: "answerAdded", ground: "chrome" },
  { fg: "textBright", tint: "answerRemoved", ground: "chrome" },
  // a Search output match on a block card, and on the running card (its tint over the page)
  { fg: "textBright", tint: "match", ground: "surface" },
  { fg: "textBright", tint: "match", ground: "bg", under: "running" },
];

/** The least contrast every text and ground pair keeps (WCAG AA). */
export const MIN_CONTRAST = 4.5;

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

/** The least contrast of a decorative mark (an avatar's `>_`) on its ground: WCAG's 3:1 for graphics. */
export const MARK_CONTRAST = 3;

/**
 * An avatar's mark colour (`color`, on an 18 % tint of it over the page or a card): itself where
 * it shows, lifted toward the text colour where it would not (a pale yellow on a light theme).
 */
export function avatarInk(color: string, colors: Pick<Palette, "bg" | "surface" | "text">): string {
  const ground = (under: string) => over(withAlpha(color, 0x2e), under);
  return lift(color, [ground(colors.bg), ground(colors.surface)], colors.text, MARK_CONTRAST);
}

/** `#rrggbb` of a ground token: one with alpha is laid over `under`. */
const opaque = (c: string, under: string) => over(c, under);

/**
 * The app's palette for `theme`: the identity set its darkness picks (NIGHT or DAY) for the
 * app's own surfaces, the theme's terminal colours, the derived colours and tints, and every
 * text colour lifted where a pair falls short. A terminal token that is not a colour takes Dark
 * Default's.
 */
export function paletteFrom(theme: Theme): Palette {
  const base = DARK_DEFAULT;
  const id = theme.dark ? NIGHT : DAY;
  const tok = (k: keyof Omit<Theme, "name" | "dark" | "ansi" | "cursor">) => cssColor(theme[k]) ?? cssColor(base[k])!;
  const ansi = Array.from({ length: 16 }, (_, i) => cssColor(theme.ansi[i] ?? "") ?? cssColor(base.ansi[i]!)!).map((c) =>
    c.slice(0, 7),
  );
  const bg = id.ink;
  const textBright = id.txt;
  const accent = id.blue;
  const magenta = ansi[5]!;
  const raw: Record<ColorName, string> = {
    bg,
    // the bars sit on the page's ink (the boards draw no band under them)
    chrome: bg,
    surface: id.surf,
    hairline: id.line,
    soft: id.soft,
    textBright,
    text: id.txt,
    textSoft: id.txt2,
    textMuted: id.txt3,
    textDim: id.txt3,
    accent,
    success: id.mint,
    error: id.coral,
    warning: id.amber,
    magenta,
    // floor, as the desktop's integer mix
    indigo: toHex([0, 1, 2].map((i) => Math.floor((channel(accent, i) + channel(magenta, i)) / 2))),
    // block output on the page: the theme's terminal text
    fg: opaque(tok("fg"), opaque(tok("bg"), "#000000")),
    onAccent: id.onfill,
    bone: id.bone,
    onBone: id.onbone,
    borderStrong: withAlpha(textBright, 0x24),
    // a boxed icon button (`.ib`) and its rim
    glass: id.surf,
    glassRim: id.line,
    // a secondary button's and an unchosen filter's outline
    rim: id.line,
    placeholder: id.txt3,
    floating: withAlpha(id.surf, 0xf0),
    // the camera is black in every theme
    camera: "#000000",
    viewfinder: "#121212",
    selection: tok("selection"),
    faint: withAlpha(textBright, 0x0f),
    // a switch that is off (`.tog.off`)
    switchOff: id.raise,
    skeleton: id.raise,
    raised: id.raise,
    // menus and the pane's ⋯ menu (`.menu`), on the sheets' ground
    menu: id.sheet,
    popover: id.sheet,
    sheet: id.sheet,
    // a chosen segment (`.seg button.on`)
    segmentOn: id.raise,
    // a question card's ground (`.ans`)
    askGround: id.amberd,
  };
  const tints = {
    ...Object.fromEntries(
      Object.entries(TINT_OF).map(([name, [color, alpha]]) => [name, withAlpha(color === MATCH_GOLD ? color : raw[color], alpha)]),
    ),
    accentBadge: id.blued,
    successBadge: id.mintd,
    warningBadge: id.amberd,
    errorBadge: id.corald,
    // a list's current row (`.row.sel`)
    selected: id.raise,
    diffAdded: id.tadd,
    diffRemoved: id.tdel,
    answerAdded: id.tadd,
    answerRemoved: id.tdel,
  } as Record<TintName, string>;
  // every opaque ground each text colour is drawn on: plain grounds, then tints over theirs
  const grounds = new Map<ColorName, string[]>();
  const add = (fg: ColorName, g: string) => grounds.set(fg, [...(grounds.get(fg) ?? []), g]);
  for (const [ground, fgs] of Object.entries(TEXT_ON)) for (const fg of fgs) add(fg, raw[ground as ColorName]);
  for (const t of TINTED_TEXT) add(t.fg, over(tints[t.tint], t.under ? over(tints[t.under], raw[t.ground]) : raw[t.ground]));
  const colors = { ...raw };
  for (const [fg, gs] of grounds) {
    // the text colours themselves head straight for black or white
    const toward = fg === "text" || fg === "textBright" || fg === "fg" || fg === "onAccent" || fg === "onBone" ? raw[fg] : raw.text;
    colors[fg] = lift(raw[fg], gs, toward);
  }
  return { ...colors, tints, ansi, dark: theme.dark, name: theme.name, term: terminalPalette(theme) };
}

const builtin = (name: string): Theme => {
  const t = BUILTIN_THEMES.find((x) => x.name === name);
  if (!t) throw new Error(`no builtin theme ${name}`);
  return t;
};

/** The desktop's default dark and light themes (Match this phone; Dark Default: no theme known). */
export const DARK_DEFAULT: Theme = builtin("Dark Default");
export const LIGHT_DEFAULT: Theme = builtin("Light Default");
