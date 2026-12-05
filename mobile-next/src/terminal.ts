// What the pane screen and the block output share of the terminal: the cell's proportions (the
// fit's size), following the end, links in text, the key row, the program's name. Pure; the
// screen itself is the Rust core's (modules/rift-term).

import type { Theme } from "./protocol/types";

/** A monospace cell is about this wide per point of font size (Menlo, Roboto Mono, Courier). */
export const CELL_RATIO = 0.6;

/** A screen row is this tall per point of font size: the program screen board's 15 pt rows at its 10.5 and 11 pt. */
export const LINE_RATIO = 1.4;

/** Whether a scroller sits at its end (within `slop`): "the user is following the output". */
export function atEnd(offset: number, content: number, view: number, slop: number): boolean {
  return offset + view >= content - slop;
}

const LINK_STOP = new Set([" ", "\t", '"', "'", "<", ">", ")", "]", "}", "`"]);

/** A link in plain text (block output): where it starts and ends in `text` (UTF-16 offsets) and its address. */
export interface TextLink {
  start: number;
  end: number;
  url: string;
}

/**
 * The http(s) links in plain text, as the terminal finds them on a screen (from the scheme
 * to a space, quote or closing bracket, without trailing . , ; :): block output has no columns,
 * so a long address is one run of characters, never wrapped onto a next row.
 */
export function textLinks(text: string): TextLink[] {
  const out: TextLink[] = [];
  const lower = text.toLowerCase();
  let from = 0;
  for (;;) {
    const a = lower.indexOf("http://", from);
    const b = lower.indexOf("https://", from);
    const start = a === -1 ? b : b === -1 ? a : Math.min(a, b);
    if (start === -1) break;
    const scheme = lower.startsWith("https://", start) ? 8 : 7;
    let end = start;
    while (end < text.length && !LINK_STOP.has(text[end]!) && text[end] !== "\n" && text[end] !== "\r") end++;
    let stop = end;
    while (stop - start > scheme && ".,;:".includes(text[stop - 1]!)) stop--;
    if (stop - start > scheme) out.push({ start, end: stop, url: text.slice(start, stop) });
    from = Math.max(end, start + 1);
  }
  return out;
}

/** The link a caret at `offset` stands in (a tap on its first or last character included). */
export function linkAtOffset(links: readonly TextLink[], offset: number): string | null {
  return links.find((l) => offset >= l.start && offset <= l.end)?.url ?? null;
}

/** Only web links open from the phone (the desktop's `openable_url` also takes file and mailto, which the screen never finds). */
export const openableLink = (url: string) => /^https?:\/\/\S+$/i.test(url);

/**
 * Whether the control-key row shows: always under a full-screen program (it needs the keys),
 * else as Settings › Output › Show keys above the command line says.
 */
export function showsKeyRow(showKeys: boolean, fullScreen: boolean): boolean {
  return fullScreen || showKeys;
}

/** What a tap on the screen does: a program at its own size (`fullScreen`) gets a click; one held tall
 *  (`altScreen`, the phone's own size) gets a click first, and the keyboard when it answers that it does not
 *  track the mouse (vim); any other screen opens the keyboard. */
export function tapAction(t: { fullScreen: boolean; altScreen?: boolean }): "click" | "click-or-keyboard" | "keyboard" {
  if (t.fullScreen) return "click";
  return t.altScreen ? "click-or-keyboard" : "keyboard";
}

/** The gateway's refusal of a click for a program that does not track the mouse (`NOT_TRACKING`). */
export const notTracking = (message: string) => /does not track the mouse/i.test(message);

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
 * colours, then the cursor. The accent is the selection's handles, the cursor the theme's own
 * (a desktop that does not send one: the accent, 21 tokens), `text_dim` the default text of SGR 2
 * (the desktop's DimForeground). Never the app's palette: that one lifts colours to read on the
 * app's own grounds (Solarized Dark's accent turns grey), which would draw the screen unlike the
 * desktop's. A theme with any token the core cannot read is "": the core's Dark Default.
 */
export function terminalPalette(theme: Theme): string {
  const tokens = [theme.fg, theme.bg, theme.accent, theme.text_dim, theme.selection, ...theme.ansi];
  if (theme.cursor !== undefined) tokens.push(theme.cursor);
  const count = theme.cursor === undefined ? 21 : 22;
  return tokens.length === count && tokens.every((t) => typeof t === "string" && TOKEN.test(t)) ? tokens.join(" ") : "";
}
