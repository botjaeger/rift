// The pane screen's pure helpers (the Pane and PaneAsking boards): the program marks, the agent
// question's card, and the terminal view's zoom. No React, no native modules.

import { agoShort, isAgentPane, programName } from "./now";
import { pasteProblem, textProblem, type Pane, type Waiting } from "./protocol/types";
import { CELL_RATIO, LINE_RATIO } from "./terminal";

// --- the terminal view's zoom ---------------------------------------------------------------

export const ZOOM_MIN = 0.6;
export const ZOOM_MAX = 2;
/** One tap of − or +. */
export const ZOOM_STEP = 1.15;
/** Two taps this close (milliseconds) reset the zoom. */
export const DOUBLE_TAP_MS = 300;

export const clampZoom = (z: number) => (Number.isFinite(z) ? Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, z)) : 1);

/** `dir` 1 (+) or -1 (−): one step. */
export const zoomStep = (z: number, dir: 1 | -1) => clampZoom(dir === 1 ? z * ZOOM_STEP : z / ZOOM_STEP);

export const zoomPercent = (z: number) => `${Math.round(z * 100)}%`;

/** Whether a tap ending at `now` completes a double tap that began with one ending at `prev` (null: none). */
export const isDoubleTap = (prev: number | null, now: number) => prev !== null && now - prev <= DOUBLE_TAP_MS;

/** The zoom the app keeps for its run: every terminal view starts at it. */
export const keptZoom = { value: 1 };

const zoomListeners = new Set<(zoom: number) => void>();

/**
 * Keeps `zoom` (clamped) as the pinch does, and tells every view that follows it (the terminal
 * view, the ⋯ menu's Text size): the menu and a pinch change the same zoom. Returns the kept value.
 */
export function setKeptZoom(zoom: number): number {
  const z = clampZoom(zoom);
  keptZoom.value = z;
  for (const fn of zoomListeners) fn(z);
  return z;
}

/** Calls `fn` with the kept zoom whenever it changes; returns the unsubscribe. */
export function onKeptZoom(fn: (zoom: number) => void): () => void {
  zoomListeners.add(fn);
  return () => void zoomListeners.delete(fn);
}

// --- Search this pane: asked from This pane, opened by the pane once it is on top again --------

/** The pane This pane's "Search this pane" was tapped for (`key:pane`), until that pane takes it. */
let searchAsked: string | null = null;

/** This pane's "Search this pane": the pane opens its search field when it is on top again. */
export function askPaneSearch(key: string, pane: number): void {
  searchAsked = `${key}:${pane}`;
}

/** Whether a search was asked for this pane (once: the ask is spent). */
export function takePaneSearch(key: string, pane: number): boolean {
  if (searchAsked !== `${key}:${pane}`) return false;
  searchAsked = null;
  return true;
}

// --- fitting the program to the phone's view (feature `fit`) ------------------------------------

/** The font size at 100 % zoom while the program is fitted to the view; the zoom scales it. */
export const FIT_BASE_FONT = 11;
/** The desktop's bounds for a fit (it clamps to them too). */
export const FIT_COLS = { min: 20, max: 300 };
export const FIT_ROWS = { min: 5, max: 120 };
/** The desktop drops a fit not sent again within 30 s; it is re-sent this often (milliseconds). */
export const FIT_REFRESH_MS = 10_000;
/** A fit waits this long (milliseconds) after the size stops changing (a pinch, a rotation). */
export const FIT_DEBOUNCE_MS = 300;

/**
 * The view size a fit counts: the size `measured` as laid out, except a smaller height while
 * something holds it (`holding`: the keyboard up, a docked question, a selection), when the
 * program keeps the rows it had (`kept`). A new width always counts. Called again when the hold
 * ends, so a height that shrank under the hold is taken then: the keyboard leaving with a
 * full-screen program (less) and the command line coming back lay the view out once, before the
 * keyboard is told gone, and the program stayed rows taller than the view, its page's top cut.
 */
export function fitArea<A extends { width: number; height: number }>(kept: A, measured: A, holding: boolean): A {
  if (kept.width === measured.width && kept.height === measured.height) return kept;
  if (kept.width !== measured.width || measured.height >= kept.height || !holding) return measured;
  return kept;
}

/** The font size of the fitted grid: the base size scaled by the zoom, in tenths of a point. */
export const fitFontSize = (zoom: number) => Math.round(FIT_BASE_FONT * clampZoom(zoom) * 10) / 10;

/**
 * The columns and rows that fill `width` x `height` (points, padding already taken off) at
 * `fontSize`, within the desktop's bounds; null before the view is measured.
 */
export function fitSize(width: number, height: number, fontSize: number): { cols: number; rows: number } | null {
  if (!(width > 0) || !(height > 0) || !(fontSize > 0)) return null;
  const cols = Math.floor(width / (fontSize * CELL_RATIO));
  const rows = Math.floor(height / Math.round(fontSize * LINE_RATIO));
  return {
    cols: Math.min(FIT_COLS.max, Math.max(FIT_COLS.min, cols)),
    rows: Math.min(FIT_ROWS.max, Math.max(FIT_ROWS.min, rows)),
  };
}

// --- the Terminal view's default ------------------------------------------------------------

/**
 * Whether the pane runs a coding agent (Claude Code, Codex, …): what the desktop says
 * (`running.agent`, or the session title only an agent's pane carries), else the program's name.
 * Such a TUI may draw on either screen: Claude Code picks its renderer per launch (the classic one
 * on the primary screen, the fullscreen one on the alternate screen).
 */
export function runsAgent(p: Pane): boolean {
  if (!p.running && !p.job) return false;
  return isAgentPane(p);
}

/**
 * Pagers: the desktop's `job` is the foreground process group's leader, so man's pager shows as
 * `man`, git's as `git` (`GIT_PAGED`), and `… | less` by the command's last stage.
 */
const PAGERS = new Set(["less", "more", "most", "man", "bat", "delta", "journalctl"]);

/** git subcommands whose full screen is its pager; any other (commit, rebase -i) opens an editor. */
const GIT_PAGED = new Set(["log", "show", "diff", "blame", "reflog", "shortlog", "grep", "whatchanged", "help", "branch", "stash"]);

/** The git subcommand of `git -C dir log -p` ("log"), or null. */
function gitSubcommand(words: string[]): string | null {
  for (let i = 1; i < words.length; i++) {
    const w = words[i] ?? "";
    if (w === "-C" || w === "-c") i++;
    else if (!w.startsWith("-")) return w;
  }
  return null;
}

/**
 * Whether the pane's full-screen program may be held tall on the computer (feature `tall`, a
 * thousand rows scrolled here): only one that draws a document to scroll, a coding agent
 * (`runsAgent`, the Agent key set's rule) or a pager. An editor or any program with a bottom bar
 * (vim, nano, htop, lazygit) gets the phone's rows, or its last line would sit a thousand rows down.
 */
export function holdsTall(p: Pane): boolean {
  if (!p.running && !p.job) return false;
  if (runsAgent(p)) return true;
  const program = programName(p);
  if (program !== null && PAGERS.has(program)) return true;
  const stages = p.last_command?.split(/;|&&|\|\||\|/).map((s) => s.trim().split(/\s+/)) ?? [];
  const last = stages.at(-1) ?? [];
  if (PAGERS.has(last[0]?.split("/").at(-1) ?? "")) return true;
  if (program !== "git") return false;
  const git = stages.find((w) => w[0]?.split("/").at(-1) === "git");
  return !!git && GIT_PAGED.has(gitSubcommand(git) ?? "");
}

/**
 * Whether the pane's screen takes no typing of its own: a question to answer; a coding agent, on
 * either screen (it is talked to in messages); and the Terminal view at a shell's prompt. Any other
 * full-screen program (vim, less, htop) is also typed into from its screen (a tap brings the
 * keyboard). Every screen has the dock's message box (or the question) and key row under it.
 */
export function bareScreen(o: { fullScreen: boolean; asking: boolean; agent: boolean; pinned: boolean; alt: boolean }): boolean {
  return o.fullScreen && (o.asking || o.agent || (o.pinned && !o.alt));
}

/**
 * What the pane shows, by one rule and no switch: the TUI (the program's screen) for the
 * alternate screen (`alt`: vim, htop, Claude Code's fullscreen renderer), a coding agent (Claude
 * Code's classic renderer draws on the primary screen), or a program no block holds (reattached,
 * or a shell without integration); blocks for everything else, `cargo build` and `tail -f`
 * included. `blocksHoldRunning`: the pane's last block is the running program, or the blocks are
 * not loaded yet (unknown counts as held, so the view does not flash). `pinned`: the rule, not the
 * alternate screen, asks for the screen, so the gateway must send it whatever runs (mode `on`).
 * The caller passes `alt` false and expects blocks on a gateway without `screen`. `noBlocks`: the
 * pane's blocks are loaded and empty; with no working folder either, the shell has no integration
 * (it reports neither), runs nothing the gateway can name, and only its screen shows anything.
 */
export function screenView(p: Pane, alt: boolean, blocksHoldRunning: boolean, noBlocks = false): { tui: boolean; pinned: boolean } {
  const pinned = runsAgent(p) || ((!!p.running || !!p.job) && !blocksHoldRunning) || (noBlocks && !p.cwd && !p.start);
  return { tui: alt || pinned, pinned };
}

// --- the command line while a program runs -------------------------------------------------------

/**
 * What a hardware keyboard's key does in the command line (the phone keyboard's Return is a new line
 * and never reaches here): Return sends, Shift+Return starts a new line; null for any other key.
 */
export const fieldKey = (name: string): "send" | "newline" | null => (name === "enter" ? "send" : name === "shift+enter" ? "newline" : null);

/**
 * A command line placeholder for a screen `width` wide: `full` when it fits on the field's one line
 * (JetBrains Mono, 9 pt a character; the line leaves about 136 pt for the +, Send and the
 * gutters), else `short`. A placeholder longer than the line is cut mid-word.
 */
export function fitPlaceholder(full: string, short: string, width: number): string {
  return full.length <= fieldChars(width) ? full : short;
}

/** The characters the field's one line holds on a screen `width` wide (9 pt each, 136 pt for the rest). */
const fieldChars = (width: number) => Math.floor((width - 136) / 9);

/**
 * `text` cut in its middle to `max` characters at most ("gpu-ri…-node"): its start and its end
 * both stay, which tell names apart better than a start alone.
 */
export function cutMiddle(text: string, max: number): string {
  const chars = [...text];
  if (chars.length <= max) return text;
  if (max <= 1) return "…";
  // never inside a character drawn from several (an emoji joined with U+200D, a skin tone, an accent)
  const joined = (i: number) => i > 0 && i < chars.length && (joinsBack(chars[i]!) || chars[i - 1] === "\u200d");
  let head = Math.ceil((max - 1) / 2);
  while (joined(head)) head--;
  let from = chars.length - (max - 1 - Math.ceil((max - 1) / 2));
  while (from < chars.length && joined(from)) from++;
  return `${chars.slice(0, head).join("")}…${chars.slice(from).join("")}`;
}

/** A code point that belongs to the one before it: U+200D, a variation selector, a combining mark, a skin tone, a tag. */
function joinsBack(c: string): boolean {
  const n = c.codePointAt(0) ?? 0;
  return (
    n === 0x200d ||
    n === 0xfe0e ||
    n === 0xfe0f ||
    (n >= 0x0300 && n <= 0x036f) ||
    (n >= 0x20d0 && n <= 0x20ff) ||
    (n >= 0x1f3fb && n <= 0x1f3ff) ||
    (n >= 0xe0020 && n <= 0xe007f)
  );
}

/**
 * A placeholder that names something (a program, a computer): `prefix + name + suffix` when it
 * fits the field's line, else the name cut in its middle, then without the suffix. The name is
 * always said (never a bare "Waiting…").
 */
export function fitName(prefix: string, name: string, suffix: string, width: number): string {
  const room = fieldChars(width);
  const len = (t: string) => [...t].length;
  if (len(prefix) + len(name) + len(suffix) <= room) return `${prefix}${name}${suffix}`;
  const withSuffix = room - len(prefix) - len(suffix);
  if (suffix !== "" && withSuffix >= 6) return `${prefix}${cutMiddle(name, withSuffix)}${suffix}`;
  return `${prefix}${cutMiddle(name, Math.max(3, room - len(prefix)))}`;
}

/** The message box's placeholder for `program` ("Message Claude"): its name, cut in the middle when it is long. */
export function messagePlaceholder(program: string, width: number): string {
  return fitName("Message ", programTitle(program), "", width);
}

/**
 * The message box's placeholder while the computer is out of reach: what is typed waits for it. A
 * name too long for both gives way, never the promise.
 */
export function queuePlaceholder(program: string, width: number): string {
  return fitPlaceholder(`${messagePlaceholder(program, Infinity)} · sends later`, "Sends when it is back", width);
}

/** How many UTF-16 units the character before `at` takes in `text` (2 for an emoji's surrogate pair): what Delete removes. */
export function backStep(text: string, at: number): number {
  if (at <= 0) return 0;
  const low = text.charCodeAt(at - 1);
  const high = at >= 2 ? text.charCodeAt(at - 2) : 0;
  return low >= 0xdc00 && low <= 0xdfff && high >= 0xd800 && high <= 0xdbff ? 2 : 1;
}

/**
 * What the command line says about a draft at a shell prompt: Rift runs one line (the gateway
 * refuses a `run` with a line break, nothing runs), so a draft with line breaks cannot be run and
 * Run stays off. Null when it can, and always for a message to a running program.
 */
export function commandNote(draft: string, running: boolean): string | null {
  return !running && /[\r\n]/.test(draft) ? "A command runs as one line. Take out the line breaks to run it." : null;
}

/** How a message goes to a running program: typed, as one paste, or line by line. */
export type ProgramSend =
  | { ok: true; text: string; paste?: undefined; lines?: undefined }
  | { ok: true; paste: string; text?: undefined; lines?: undefined }
  | { ok: true; lines: string[]; text?: undefined; paste?: undefined }
  | { ok: false; message: string | null };

const TOO_OLD_TO_TYPE = "Rift on this computer is too old to type into programs. Update it.";

/** A tab where a program takes one line at a time (it would complete there). */
const TAB_AS_SPACES = "    ";

/**
 * What Return does in the command line of a pane that runs a program: a line goes as text, then
 * Return as its own key. Several lines, tabs or a long message go as one paste (`canPaste`), else
 * line by line with the newline key between them. `message` null: nothing to send (an empty line).
 */
export function programSend(draft: string, canType: boolean, canPaste = false): ProgramSend {
  if (draft.trim() === "") return { ok: false, message: null };
  if (!canType) return { ok: false, message: TOO_OLD_TO_TYPE };
  if (textProblem(draft) === null) return { ok: true, text: draft };
  const text = draft.replace(/\r\n?/g, "\n");
  const problem = pasteProblem(text);
  if (problem === "too_long") return { ok: false, message: "That is too long to send at once." };
  if (problem) return { ok: false, message: "The message holds characters a program cannot be sent." };
  return canPaste ? { ok: true, paste: text } : { ok: true, lines: messageLines(text) };
}

/** How a draft's text between two tokens goes: as `programSend`, and blanks count (`[Image 1] [Image 2]`). */
export function partSend(text: string, canType: boolean, canPaste = false): ProgramSend {
  if (!canType) return { ok: false, message: TOO_OLD_TO_TYPE };
  return text.trim() !== "" ? programSend(text, canType, canPaste) : { ok: true, lines: messageLines(text) };
}

/** The `[Image #N]`s in Claude Code's input box on a pane's screen (its text): below its last `❯`. */
export function boxImages(screen: string): number {
  const rows = screen.split("\n");
  let at = rows.length - 1;
  while (at >= 0 && !rows[at]!.startsWith("❯")) at--;
  return at < 0 ? 0 : (rows.slice(at).join("\n").match(/\[Image #\d+\]/g) ?? []).length;
}

/** A message as the lines of a program that takes one at a time. */
export const messageLines = (text: string): string[] => text.replace(/\r\n?/g, "\n").replace(/\t/g, TAB_AS_SPACES).split("\n");

/** The gateway's refusal of several lines to a program without bracketed paste (they go line by line instead). */
export const isOneLineRefusal = (message: string) => message.includes("one line at a time");

/** A clipboard text longer than this (or over three lines) waits in the box as a token rather than as text. */
export const MAX_FIELD_PASTE_BYTES = 4096;

// --- the picker and the program marks ---------------------------------------------------------

/** A coding agent drawn with its own logo (Lobe Icons, MIT: assets/agents). */
export type AgentLogo = "claude" | "codex" | "opencode";
const AGENT_LOGOS: readonly AgentLogo[] = ["claude", "codex", "opencode"];

/**
 * A program's mark: a coding agent's logo (Claude Code, Codex, OpenCode; `mark` null), else the
 * prompt mark `>_` as text (`logo` null).
 */
export function programMark(program: string | null): { mark: ">_" | null; logo: AgentLogo | null; claude: boolean } {
  const logo = AGENT_LOGOS.find((l) => l === program) ?? null;
  return { mark: logo ? null : ">_", logo, claude: logo === "claude" };
}

// --- output lines and times -------------------------------------------------------------------

const nonEmpty = (output: string) =>
  output
    .split("\n")
    .map((l) => l.replace(/\r$/, "").trimEnd())
    .filter((l) => l.trim() !== "");

/** The first output line, or "". */
export const firstLine = (output: string) => nonEmpty(output)[0]?.trim() ?? "";

/** A path as a shell prints it in an error: has a slash or an extension, no spaces. */
const looksLikePath = (s: string) => /^[\w@~./()[\]+-]+$/.test(s) && /[/.]/.test(s);

/** "just now", "4 min ago", "2 h ago", "yesterday". */
export function agoText(ms: number): string {
  const t = agoShort(ms);
  return t === "now" ? "just now" : t === "yesterday" ? t : `${t} ago`;
}

// --- the agent's question card --------------------------------------------------------------

/** The coding agents in a short line ("Message Claude"). */
const PROGRAM_NAMES: Record<string, string> = { claude: "Claude", codex: "Codex", opencode: "OpenCode" };

/** A program by its short name ("Claude", "Codex"), else as it is called. */
export const programTitle = (program: string): string => PROGRAM_NAMES[program] ?? program;

/** The coding agents by their full names, for a sentence that says who asks. */
const AGENT_NAMES: Record<string, string> = { claude: "Claude Code", codex: "Codex", opencode: "OpenCode" };

/** A coding agent's full name, or null for any other program. */
export const agentName = (program: string | null): string | null => (program ? (AGENT_NAMES[program] ?? null) : null);

/** Who asks, by name: "Claude Code" for the program "claude", else the program capitalized; "The command" when unknown. */
export function askerName(program: string | null): string {
  if (!program) return "The command";
  return AGENT_NAMES[program] ?? program.charAt(0).toUpperCase() + program.slice(1);
}

/**
 * The characters an answer named on one line keeps (a question alert's action, the "Sent: …"
 * toast): an alert action is one line across a 390 pt phone, where a longer title is cut at its end.
 */
export const ANSWER_LABEL_CHARS = 36;

/**
 * An answer named on one line (a question alert's action, the "Sent: …" toast): the option in the
 * program's own words, as the card shows it (`optionText`), cut in its middle when longer than
 * `ANSWER_LABEL_CHARS`, so its start and its end ("~/code/api") both stay.
 */
export function answerLabel(choice: string): string {
  return cutMiddle(optionText(choice), ANSWER_LABEL_CHARS);
}

/**
 * An option as the question card shows it (R8): the program's own words, less the key it names
 * at the end for the keyboard ("No, and tell Claude what to do differently (esc)", "(shift+tab)").
 */
export function optionText(choice: string): string {
  return choice.trim().replace(/\s*\((?:esc|tab|shift\+tab|ctrl\+\w|enter)\)$/i, "") || choice.trim();
}

/**
 * The entry of the menu `w` that `text` names: its number, or its words (as the program or the card
 * shows them, in any case). Null for any other text, and for words that two entries share.
 */
export function typedChoice(w: Waiting, text: string): number | null {
  const said = text.trim().toLowerCase();
  if (w.kind !== "choice" || said === "") return null;
  const number = w.numbered ? w.choices.findIndex((_, i) => String(i + 1) === said) : -1;
  if (number !== -1) return number;
  const named = w.choices.flatMap((c, i) => (c.trim().toLowerCase() === said || optionText(c).toLowerCase() === said ? [i] : []));
  return named.length === 1 ? named[0]! : null;
}

/**
 * What an agent's permission question is about (the Stitch Claude approval render), read from
 * the lines above it: Claude Code draws a heading ("Bash command", "Edit file", "Fetch") and
 * under it the one thing asked about (the command, the file, the address). `tool` is the
 * heading's first word ("Bash"), `detail` that line. Null for a question without that shape (a
 * plain question shows its own words).
 */
export function askApproval(w: Waiting): { tool: string; detail: string } | null {
  if (w.kind !== "choice") return null;
  const lines = w.context.map((l) => l.trim()).filter((l) => l !== "" && !/^[─━═╌┄┈-]+$/.test(l));
  const head = lines.findIndex((l) => /^(?:[A-Z][A-Za-z]* (?:command|file)|Tool use|Fetch|Web ?(?:Fetch|Search))$/.test(l));
  const detail = head === -1 ? undefined : lines[head + 1];
  if (head === -1 || detail === undefined) return null;
  return { tool: lines[head]!.split(" ")[0]!, detail };
}

/** The question card's title: "Claude needs your OK" for a permission, else "Claude Code asks". */
export function askTitle(w: Waiting, program: string | null): string {
  if (!askApproval(w)) return `${askerName(program)} asks`;
  return `${program ? shortAsker(program) : askerName(program)} needs your OK`;
}

/** Who asks, as a sentence names it ("Tell Claude what to do differently…"): "Claude", "Codex", "it" when unknown. */
export function shortAsker(program: string | null): string {
  return program ? askerName(program).replace(/ Code$/, "") : "it";
}

export interface DiffRow {
  /** The line number, or null (a plain `+x` line). */
  n: number | null;
  sign: "+" | "-" | " ";
  text: string;
  kind: "added" | "removed" | "kept";
}

/** The agent's context lines, read as the card shows them: a file, its diff rows, the rest. */
export interface AskContext {
  file: string | null;
  added: number;
  removed: number;
  rows: DiffRow[];
  /** The other lines (a heading, a hunk header), trimmed, none empty. */
  meta: string[];
}

export function askContext(lines: readonly string[]): AskContext {
  const rows: DiffRow[] = [];
  const meta: string[] = [];
  for (const l of lines) {
    const m = /^\s*(\d+)\s([+\- ])(.*)$/.exec(l);
    if (m) {
      const sign = m[2] as DiffRow["sign"];
      rows.push({ n: Number(m[1]), sign, text: m[3]!, kind: sign === "+" ? "added" : sign === "-" ? "removed" : "kept" });
    } else if (/^[+-](?![+-])/.test(l)) {
      rows.push({ n: null, sign: l[0] as "+" | "-", text: l.slice(1), kind: l[0] === "+" ? "added" : "removed" });
    } else if (l.trim() !== "") meta.push(l.trim());
  }
  let file: string | null = null;
  for (const t of meta) {
    const inner = /^\w+\((.+)\)$/.exec(t)?.[1] ?? t;
    if (looksLikePath(inner)) {
      file = inner;
      break;
    }
  }
  return {
    file,
    added: rows.filter((r) => r.kind === "added").length,
    removed: rows.filter((r) => r.kind === "removed").length,
    rows,
    meta: meta.filter((t) => t !== file && !(file && t.endsWith(`(${file})`))),
  };
}

/** A diff row's text as the card and A change in full draw it: "− TODO: ship it", "+ Done", a kept line as it is. */
export const diffRowText = (row: DiffRow) => (row.sign === " " ? row.text : `${row.sign === "-" ? "−" : "+"} ${row.text}`);

/**
 * The hunk header over A change in full: the agent's own ("@@ -1,4 +1,6 @@") when it shows one,
 * else made from the first numbered row and the rows' counts; null without line numbers.
 */
export function hunkHeader(ctx: AskContext): string | null {
  const given = ctx.meta.find((t) => t.startsWith("@@"));
  if (given) return given;
  const first = ctx.rows.find((r) => r.n !== null);
  if (!first) return null;
  const kept = ctx.rows.length - ctx.added - ctx.removed;
  return `@@ -${first.n},${kept + ctx.removed} +${first.n},${kept + ctx.added} @@`;
}
