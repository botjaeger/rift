// What the pane screen shares of the terminal: the cell's proportions (the fit's size), what a
// tap does, the program's name, the palette. Pure; the
// screen itself is the Rust core's (modules/rift-term).

import type { Theme } from "./protocol/types";

/** A monospace cell is about this wide per point of font size (Menlo, Roboto Mono, Courier). */
export const CELL_RATIO = 0.6;

/** A screen row is this tall per point of font size: the program screen board's 15 pt rows at its 10.5 and 11 pt. */
export const LINE_RATIO = 1.4;

/** What a tap on the screen does: a program at its own size (`fullScreen`) gets a click; one held tall
 *  (`altScreen`, the phone's own size) gets a click first, and the keyboard when it answers that it does not
 *  track the mouse (vim); any other screen opens the keyboard. */
export function tapAction(t: { fullScreen: boolean; altScreen?: boolean }): "click" | "click-or-keyboard" | "keyboard" {
  if (t.fullScreen) return "click";
  return t.altScreen ? "click-or-keyboard" : "keyboard";
}

/** The gateway's refusal of a click for a program that does not track the mouse (`NOT_TRACKING`). */
export const notTracking = (message: string) => /does not track the mouse/i.test(message);

/** How long the not-tracking refusal stays under the screen: it says why one tap did nothing. */
export const NOT_TRACKING_MS = 4000;

/** The pane's error without a not-tracking refusal (it goes on the next tap, after `NOT_TRACKING_MS`, with its program). */
export const dropNotTracking = (cur: string | null) => (cur && notTracking(cur) ? null : cur);

/** The full-screen program's name for the banner: the running command's first word, or the pane's job. */
export function screenProgram(running: string | null, job: string | null): string {
  const word = running?.trim().split(/\s+/)[0];
  const name = word ? (word.split("/").at(-1) ?? word) : null;
  return name || job || "A program";
}

/** A theme token the core reads (`rrggbb` or `rrggbbaa`, the protocol's spelling). */
const TOKEN = /^#?[0-9a-f]{6}([0-9a-f]{2})?$/i;

/**
 * The palette the core draws the pane's terminal with (rift_view_set_palette): the computer's
 * theme tokens as its own terminal draws them, `fg bg accent text_dim selection`, the 16 ANSI
 * colours, the cursor, then `text_muted success error` (the command blocks' duration, ok mark and
 * failed mark, status and wash). The accent is the selection's handles, the cursor the theme's own
 * (a desktop that does not send one: the accent), `text_dim` the default text of SGR 2 (the
 * desktop's DimForeground). Never the app's palette: that one lifts colours to read on the
 * app's own grounds (Solarized Dark's accent turns grey), which would draw the screen unlike the
 * desktop's. A theme with any token the core cannot read is "": the core's Dark Default.
 */
export function terminalPalette(theme: Theme): string {
  const tokens = [
    theme.fg,
    theme.bg,
    theme.accent,
    theme.text_dim,
    theme.selection,
    ...theme.ansi,
    theme.cursor ?? theme.accent,
    theme.text_muted,
    theme.success,
    theme.error,
  ];
  return tokens.length === 25 && tokens.every((t) => typeof t === "string" && TOKEN.test(t)) ? tokens.join(" ") : "";
}
