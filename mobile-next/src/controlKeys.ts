// The key row under the message box (phone plan §4): the arrow key, six keys, fn. Its three key
// sets (Shell, Claude, Full screen), picked from what the pane runs, which keys each holds (the
// Keys page, app/control-keys.tsx), the key panel fn opens, the latched modifiers and the
// arrow key's drive. Pure; the sets are stored in settings.

import type { OpenKind } from "./protocol/types";
import type { IconName } from "./ui/Icon";

/**
 * A key of the row: a protocol key name sent with `keys`, a character typed as text (`char`), a
 * sticky modifier for the next key, an action on the computer (`open`: a new tab or pane, feature
 * `open`), or the clipboard (`paste`).
 */
export interface ControlKey {
  /** Stored id: the protocol key name, the character itself for a typed one, `ctrl` / `alt` / `shift` for the sticky modifiers, `new_tab` / `new_pane`, `paste`. */
  id: string;
  /** What the key shows when it has no icon ("Esc", "⌃C", "|", "F5"). */
  label: string;
  /** The key's icon (Return, the modifiers, paste); drawn instead of the label. */
  icon?: IconName;
  /** A modifier's icon drawn before the label ("⇧" before "Tab"): no font glyph for a symbol. */
  lead?: IconName;
  /** Its full name ("Control C, interrupt"): the key's name where it has no `name` or `short`. */
  spoken: string;
  /** Its name ("Interrupt"), when shorter than `spoken`. */
  name?: string;
  /** Its short name ("Left", "End input"), when not `name`. */
  short?: string;
  /** What the key does, for the long-press tip and the screen reader's hint ("Sends Ctrl+C: stops the running command"). */
  tip: string;
  /** Applies to the next letter typed or key pressed instead of being sent. */
  sticky?: boolean;
  /** Typed as this text (feature `text`), into the message box when one is there. */
  char?: string;
  /** Opens a new tab or pane on the computer instead of sending a key. */
  open?: OpenKind;
  /** Types the phone's clipboard into the pane (feature `text`). */
  paste?: boolean;
}

const fkeys: ControlKey[] = Array.from({ length: 12 }, (_, i) => ({
  id: `f${i + 1}`,
  tip: `Sends F${i + 1}: programs give it their own meaning`,
  label: `F${i + 1}`,
  spoken: `F${i + 1}`,
}));

/** A key that types its character (the sets' | ~ - / @ : q, the tray's & *). */
const char = (ch: string, spoken: string, tip: string): ControlKey => ({ id: ch, char: ch, label: ch, spoken, tip: `Types ${ch}: ${tip}` });

/** Every key the row can hold, in the order Settings lists them. */
export const CONTROL_KEYS: readonly ControlKey[] = [
  { id: "ctrl+c", tip: "Sends Ctrl+C: stops the running command", label: "⌃C", spoken: "Control C, interrupt", name: "Interrupt" },
  // the row's words in mono, lower case (the Stitch key row: esc tab ctrl alt | ~ fn)
  { id: "esc", tip: "Sends Escape: leaves a mode, cancels a prompt, closes a menu", label: "esc", spoken: "Escape" },
  { id: "tab", tip: "Sends Tab: completes what you typed, or moves to the next field", label: "tab", spoken: "Tab" },
  { id: "shift+tab", tip: "Sends Shift+Tab: moves back, or to the previous option", label: "⇧Tab", lead: "shift", spoken: "Shift Tab", short: "Back tab" },
  { id: "enter", tip: "Sends Return: confirms a menu or a picker in the program. With text in the message box, a new line there", label: "↵", icon: "enter", spoken: "Return", name: "Return", short: "Return" },
  { id: "ctrl+j", tip: "Starts a new line in the message, without sending it", label: "New line", icon: "newLine", spoken: "New line", name: "New line", short: "New line" },
  { id: "ctrl", tip: "Holds Control for the next key you type or press: Ctrl, then R is Ctrl+R. Twice: it stays on", label: "ctrl", spoken: "Control, held for the next key", short: "Control", sticky: true },
  { id: "alt", tip: "Holds Alt for the next key you type or press: Alt, then B moves back a word. Twice: it stays on", label: "alt", spoken: "Alt, held for the next key", short: "Alt", sticky: true },
  { id: "shift", tip: "Holds Shift for the next key you type or press. Twice: it stays on", label: "shift", spoken: "Shift, held for the next key", short: "Shift", sticky: true },
  { id: "up", tip: "Sends the up arrow: the previous command, or up in a menu", label: "↑", spoken: "Up arrow", short: "Up" },
  { id: "down", tip: "Sends the down arrow: the next command, or down in a menu", label: "↓", spoken: "Down arrow", short: "Down" },
  { id: "left", tip: "Sends the left arrow: moves the cursor one character left", label: "←", spoken: "Left arrow", short: "Left" },
  { id: "right", tip: "Sends the right arrow: moves the cursor one character right", label: "→", spoken: "Right arrow", short: "Right" },
  { id: "home", tip: "Sends Home: jumps to the start of the line", label: "Home", spoken: "Home" },
  { id: "end", tip: "Sends End: jumps to the end of the line", label: "End", spoken: "End" },
  { id: "pageup", tip: "Sends Page Up: scrolls a screen up in a pager or editor", label: "PgUp", spoken: "Page up" },
  { id: "pagedown", tip: "Sends Page Down: scrolls a screen down in a pager or editor", label: "PgDn", spoken: "Page down" },
  { id: "backspace", tip: "Sends Backspace: deletes the character before the cursor", label: "⌫", icon: "backspace", spoken: "Backspace" },
  { id: "delete", tip: "Sends Delete: deletes the character under the cursor", label: "Del", icon: "deleteKey", spoken: "Delete" },
  { id: "insert", tip: "Sends Insert: switches insert and overwrite in editors", label: "Ins", spoken: "Insert" },
  { id: "ctrl+d", tip: "Sends Ctrl+D: ends input, and closes the shell on an empty line", label: "⌃D", spoken: "Control D, end of input", short: "End input" },
  { id: "ctrl+z", tip: "Sends Ctrl+Z: suspends the running command; fg resumes it", label: "⌃Z", spoken: "Control Z, suspend", short: "Suspend" },
  { id: "ctrl+l", tip: "Sends Ctrl+L: clears and redraws the screen", label: "⌃L", spoken: "Control L, redraw", short: "Redraw" },
  { id: "ctrl+r", tip: "Sends Ctrl+R: searches the command history", label: "⌃R", spoken: "Control R, search history", short: "History" },
  { id: "ctrl+a", tip: "Sends Ctrl+A: jumps to the start of the line", label: "⌃A", spoken: "Control A", short: "Line start" },
  { id: "ctrl+e", tip: "Sends Ctrl+E: jumps to the end of the line", label: "⌃E", spoken: "Control E", short: "Line end" },
  { id: "ctrl+u", tip: "Sends Ctrl+U: deletes from the cursor to the start of the line", label: "⌃U", spoken: "Control U", short: "Clear line" },
  { id: "ctrl+w", tip: "Sends Ctrl+W: deletes the word before the cursor", label: "⌃W", spoken: "Control W", short: "Delete word" },
  { id: "ctrl+k", tip: "Sends Ctrl+K: deletes from the cursor to the end of the line", label: "⌃K", spoken: "Control K", short: "Delete to end" },
  char("|", "Pipe", "sends one command's output to the next"),
  char("~", "Tilde", "your home folder"),
  char("-", "Dash", "starts an option"),
  char("/", "Slash", "a path, or a coding agent's command"),
  char("@", "At", "a file for a coding agent"),
  char(":", "Colon", "an editor's command line"),
  char("q", "Q", "quits a pager or a menu"),
  char("&", "Ampersand", "runs a command in the background"),
  char("*", "Star", "matches any name"),
  // the key panel's Symbols (the Stitch key panel), each one the row can hold too
  char("\\", "Backslash", "escapes the next character"),
  char("_", "Underscore", "joins words in a name"),
  char("=", "Equals", "sets a variable"),
  char("+", "Plus", "adds"),
  char("$", "Dollar", "a variable's value"),
  char("#", "Hash", "a comment"),
  char("!", "Bang", "history, or a coding agent's shell"),
  char("?", "Question mark", "matches one character"),
  char("`", "Backtick", "runs a command inside another"),
  char("'", "Quote", "text taken as is"),
  char('"', "Double quote", "text with variables in it"),
  char(";", "Semicolon", "runs one command after another"),
  char("<", "Less than", "reads a file in"),
  char(">", "Greater than", "writes output to a file"),
  char("{", "Left brace", "a group or a list"),
  char("}", "Right brace", "a group or a list"),
  char("[", "Left bracket", "a test or a set"),
  char("]", "Right bracket", "a test or a set"),
  char("(", "Left parenthesis", "a subshell"),
  char(")", "Right parenthesis", "a subshell"),
  char("%", "Percent", "a job"),
  char("^", "Caret", "a quick substitution"),
  { id: "paste", tip: "Puts the phone's clipboard in the message box: text, or an image or file (a screenshot) the program attaches on Send", label: "Paste", icon: "paste", spoken: "Paste the clipboard", name: "Paste", paste: true },
  { id: "new_tab", tip: "Opens a new tab on your computer", label: "+Tab", icon: "newTab", spoken: "New tab", name: "New tab on the computer", short: "New tab", open: "tab" },
  { id: "new_pane", tip: "Splits this pane: a new pane beside it on your computer", label: "+Pane", icon: "newPane", spoken: "New pane", name: "New pane beside this one", short: "New pane", open: "pane" },
  ...fkeys,
];

/**
 * A key's one name ("Interrupt", "History", "Escape"), on every surface: the row key and the key
 * panel's (what a screen reader says; the tip says which key it sends), the Keys page's slots
 * and palette, Reset's hint, the modifier announcements.
 */
export const keyName = (k: ControlKey) => k.name ?? k.short ?? k.spoken;

const BY_ID = new Map(CONTROL_KEYS.map((k) => [k.id, k]));

export function controlKey(id: string): ControlKey | undefined {
  return BY_ID.get(id);
}

/** The arrows: the nub sends them, never a key of a set. */
export const ARROW_KEYS: readonly string[] = ["up", "left", "down", "right"];
const isArrow = (id: string) => ARROW_KEYS.includes(id);

// --- the three sets ------------------------------------------------------------------------------

/** The row's sets: a shell at its prompt, a coding agent, a full-screen program (htop, vim, less). */
export type KeySetName = "shell" | "agent" | "screen";
export const KEY_SET_NAMES: readonly KeySetName[] = ["shell", "agent", "screen"];
/** What the Keys page calls each set ("Key row · Shell"). */
export const KEY_SET_TITLES: Record<KeySetName, string> = { shell: "Shell", agent: "Claude", screen: "Full screen" };
export type KeySets = Record<KeySetName, string[]>;

/**
 * The default sets (phone plan §4): a shell esc tab ctrl alt | ~; Claude esc ctrl tab / @; a
 * full-screen program (htop) esc ctrl q / F9. The arrow key comes first and fn last in every one.
 */
export const DEFAULT_KEY_SETS: Readonly<Record<KeySetName, readonly string[]>> = {
  shell: ["esc", "tab", "ctrl", "alt", "|", "~"],
  agent: ["esc", "ctrl", "tab", "/", "@"],
  screen: ["esc", "ctrl", "q", "/", "f9"],
};
export const defaultKeySets = (): KeySets => ({ shell: [...DEFAULT_KEY_SETS.shell], agent: [...DEFAULT_KEY_SETS.agent], screen: [...DEFAULT_KEY_SETS.screen] });

/**
 * Which set the row shows, from what the pane already knows: a coding agent (on either screen) has
 * the Claude set, any other program on the alternate screen the Full screen set, everything else
 * (a shell's prompt, a command in the blocks) the Shell set. Follows the program as it changes.
 */
export function keySetFor(p: { agent: boolean; alt: boolean }): KeySetName {
  return p.agent ? "agent" : p.alt ? "screen" : "shell";
}

/**
 * Whether the key row shows under the message box (phone plan §4, the prototype's `drawComposer`):
 * one set of keys at a time. Over the keyboard it always shows; with the keyboard closed only while
 * Settings' "Key row with the keyboard closed" is on (`closedRow`); over the key panel always: its
 * fn puts the panel away again.
 */
export function keyRowShown(p: { keyboard: boolean; closedRow: boolean; panel: boolean }): boolean {
  return p.panel || p.keyboard || p.closedRow;
}

/** Keys a set holds at most (the Keys page's six slots); the arrow key and fn come on top. */
export const MAX_ROW_KEYS = 6;

/** What a tap on a full row's key that is not in it says (the prototype's toast). */
export const ROW_FULL = "Row is full: remove a key first";

/** Whether the set has room for another key. */
export const canAddKey = (ids: readonly string[]) => ids.length < MAX_ROW_KEYS;

const sameIds = (a: readonly string[], b: readonly string[]) => a.length === b.length && a.every((id, i) => id === b[i]);

/** A stored list: known ids, each once, in order, the arrows left out (the arrow key has them), at most a row's worth; null for anything not a list. */
function knownIds(v: unknown): string[] | null {
  if (!Array.isArray(v)) return null;
  const seen = new Set<string>();
  const out: string[] = [];
  for (const id of v) {
    if (typeof id !== "string" || !BY_ID.has(id) || seen.has(id) || isArrow(id)) continue;
    seen.add(id);
    out.push(id);
  }
  return out.slice(0, MAX_ROW_KEYS);
}

/**
 * The one list before the sets (`controlKeys`), each default it ever had: a list stored as exactly
 * one of them was never customised. Arrows already left out, as `knownIds` reads them.
 */
const EARLIER_DEFAULTS: readonly (readonly string[])[] = [
  ["ctrl+c", "esc", "tab", "ctrl"],
  ["esc", "tab", "ctrl+c", "ctrl"],
  ["esc", "tab", "ctrl+c", "ctrl", "enter", "ctrl+j"],
  ["esc", "tab", "ctrl+c", "ctrl", "enter"],
  ["esc", "tab", "ctrl", "enter", "paste"],
];

/** Each set's default before the fn row (eight keys at most): a set stored as one was never customised. */
const EARLIER_SET_DEFAULTS: Readonly<Record<KeySetName, readonly string[]>> = {
  shell: ["tab", "ctrl+c", "ctrl+r", "|", "~", "-"],
  agent: ["esc", "shift+tab", "enter", "/", "@", "ctrl+c"],
  screen: ["esc", ":", "ctrl", "tab", "q", "ctrl+c"],
};

/**
 * The stored sets as they can be used: each set's own list (known ids, once, no arrows, six at
 * most), its default where it is missing or still an earlier default. Before the sets there was
 * one list (`legacy`, Settings' old `controlKeys`): a customised one becomes the Shell set, one
 * never changed (any earlier default) leaves every set at its default.
 */
export function validKeySets(v: unknown, legacy?: unknown): KeySets {
  const sets = defaultKeySets();
  if (typeof v === "object" && v !== null && !Array.isArray(v)) {
    const o = v as Record<string, unknown>;
    for (const name of KEY_SET_NAMES) {
      const raw = Array.isArray(o[name]) ? (o[name] as unknown[]).filter((id) => typeof id === "string" && BY_ID.has(id) && !isArrow(id)) : null;
      if (raw === null || sameIds(raw as string[], EARLIER_SET_DEFAULTS[name])) continue;
      sets[name] = knownIds(raw)!;
    }
    return sets;
  }
  const old = knownIds(legacy);
  if (old !== null && !EARLIER_DEFAULTS.some((d) => sameIds(old, d.slice(0, MAX_ROW_KEYS)))) sets.shell = old;
  return sets;
}

/**
 * The Keys page's tap on a key: one in the row goes, one not in it goes to the end. Refused
 * (`full`) when the row has no room; unknown ids and arrows change nothing.
 */
export function toggleRowKey(ids: readonly string[], id: string): { ids: string[]; full: boolean } {
  if (ids.includes(id)) return { ids: ids.filter((k) => k !== id), full: false };
  if (!BY_ID.has(id) || isArrow(id)) return { ids: [...ids], full: false };
  if (!canAddKey(ids)) return { ids: [...ids], full: true };
  return { ids: [...ids, id], full: false };
}

// --- the key panel (fn) and the Keys page's palette ----------------------------------------

/** The key panel's tabs: Control / Letters / Move / Fn / Symbols. */
export type PanelTab = "Control" | "Letters" | "Move" | "Fn" | "Symbols";
export const PANEL_TABS: readonly PanelTab[] = ["Control", "Letters", "Move", "Fn", "Symbols"];

/** A key of the panel: the key's id. */
export interface PanelKey {
  id: string;
}

const SYMBOLS = [..."|~/\\-_=+*&$#!?`'\";:<>{}[]()%^@"];

/** The other tabs' keys, in the panel's order (the prototype's DECK); Letters has `LETTER_KEYS`. */
export const KEY_PANEL: Readonly<Record<Exclude<PanelTab, "Letters">, readonly PanelKey[]>> = {
  Control: ["esc", "tab", "ctrl+c", "ctrl+d", "ctrl+z", "ctrl+r", "ctrl+l", "ctrl+a", "ctrl+e", "ctrl+u", "ctrl+w", "ctrl+k"].map((id) => ({ id })),
  Move: ["up", "down", "left", "right", "home", "end", "pageup", "pagedown", "shift+tab", "enter"].map((id) => ({ id })),
  Fn: fkeys.map((k) => ({ id: k.id })),
  Symbols: SYMBOLS.map((id) => ({ id })),
};

/** The Letters tab: four lines of ten characters, `shift` the modifier. Each goes to the program at once. */
export const LETTER_KEYS: readonly string[] = [..."1234567890", ..."qwertyuiop", ..."asdfghjkl/", "shift", ..."zxcvbnm.-"];

const LETTER_NAMES: Readonly<Record<string, string>> = { "/": "Slash", ".": "Period", "-": "Dash" };

/** What a character of the Letters tab shows and is called with `held`: `^X`, "Control X". A digit or a symbol takes no modifier. */
export function letterFace(ch: string, held: { ctrl: boolean; alt: boolean; shift: boolean }): { label: string; name: string } {
  if (!/^[a-z]$/.test(ch)) return { label: ch, name: LETTER_NAMES[ch] ?? ch };
  const upper = ch.toUpperCase();
  if (held.ctrl || held.alt) return { label: held.ctrl ? `^${upper}` : ch, name: `${held.ctrl ? "Control " : ""}${held.alt ? "Alt " : ""}${upper}` };
  return held.shift ? { label: upper, name: `Capital ${upper}` } : { label: ch, name: upper };
}

/** The Keys page's palette groups: every key a row can hold, once (the prototype's KPAL). */
export const ROW_PALETTE: readonly { title: string; ids: readonly string[] }[] = [
  { title: "Control", ids: ["esc", "tab", "ctrl", "alt", "shift", "ctrl+c", "ctrl+d", "ctrl+z", "ctrl+r", "ctrl+l", "ctrl+a", "ctrl+e", "ctrl+u", "ctrl+w", "ctrl+k", "shift+tab"] },
  { title: "Move", ids: ["enter", "home", "end", "pageup", "pagedown", "backspace", "delete", "insert"] },
  { title: "Fn", ids: fkeys.map((k) => k.id) },
  { title: "Symbols", ids: SYMBOLS },
  { title: "More", ids: ["q", "ctrl+j", "paste", "new_tab", "new_pane"] },
];

/**
 * One touch on a key: a press that lasted long enough to open the Keys page is not a tap.
 * The row calls `begin` when the finger goes down, `longPress` when the hold is taken, `release`
 * when a tap ends and `lift` whenever the finger lifts. `release` says whether the key is sent (a
 * short press) or not; `lift` says, once, whether the hold asked for the Keys page: the sheet
 * opens when the finger is up, since a sheet pushed under a finger still down lost the next tap
 * on it (the touch the key held was still live).
 */
export class PressGate {
  private long = false;
  private edit = false;
  /** A finger went down: a new touch. */
  begin(): void {
    this.long = false;
    this.edit = false;
  }
  longPress(): void {
    this.long = true;
    this.edit = true;
  }
  release(): "send" | "none" {
    const sent = this.long ? "none" : "send";
    this.long = false;
    return sent;
  }
  /** The finger lifted: true once after a hold (open the Keys page now). */
  lift(): boolean {
    const edit = this.edit;
    this.edit = false;
    return edit;
  }
}

// --- latched modifiers ---------------------------------------------------------------------------

/** A modifier key's state: off, latched for the next key (`once`), or locked on (a double tap). */
export type Latch = "off" | "once" | "locked";
export interface Mods {
  ctrl: Latch;
  alt: Latch;
  shift: Latch;
}
export type Mod = keyof Mods;
export const NO_MODS: Mods = { ctrl: "off", alt: "off", shift: "off" };

/** A sticky key's modifier ("ctrl", "alt", "shift"). */
export const modOf = (id: string): Mod => (id === "alt" ? "alt" : id === "shift" ? "shift" : "ctrl");

/**
 * A tap on a modifier key (`double`: soon after its previous one, paneView.ts `isDoubleTap`): off
 * latches it for the next key; latched, a double tap locks it, a later tap lets it go; locked, a tap lets it go.
 */
export function latchTap(cur: Latch, double: boolean): Latch {
  if (cur === "off") return "once";
  if (cur === "once") return double ? "locked" : "off";
  return "off";
}

/** The modifiers a key or letter takes now (latched or locked), as keyboard.ts applies them. */
export const heldMods = (m: Mods) => ({ ctrl: m.ctrl !== "off", alt: m.alt !== "off", shift: m.shift !== "off" });
export const anyHeld = (m: Mods) => m.ctrl !== "off" || m.alt !== "off" || m.shift !== "off";

/** After a key or letter went with them: a latched modifier lets go, a locked one stays. */
export const spendMods = (m: Mods): Mods => ({
  ctrl: m.ctrl === "locked" ? "locked" : "off",
  alt: m.alt === "locked" ? "locked" : "off",
  shift: m.shift === "locked" ? "locked" : "off",
});

/**
 * The modifiers with a key in the row (`ids`): with the panel gone, its Letters tab's shift would stay
 * held unseen where the row has no shift, and the next Return would be a new line. The same object
 * when nothing changes.
 */
export function shownMods(m: Mods, ids: readonly string[]): Mods {
  const unseen = (["ctrl", "alt", "shift"] as const).filter((mod) => m[mod] !== "off" && !ids.includes(mod));
  return unseen.length === 0 ? m : { ...m, ...Object.fromEntries(unseen.map((mod) => [mod, "off"])) };
}

// --- the arrow nub -------------------------------------------------------------------------------

/** How far (points) the finger must slide from where it went down before an arrow goes. */
export const NUB_DEAD = 8;
/** At this distance and beyond, the arrows repeat their fastest. */
export const NUB_FAR = 64;
/** The slowest and fastest repeats (milliseconds between arrows). */
export const NUB_SLOW_MS = 220;
export const NUB_FAST_MS = 35;

/** The arrow a slide points at: its larger axis; null inside the dead zone. */
export function nubDirection(dx: number, dy: number): "up" | "down" | "left" | "right" | null {
  if (Math.hypot(dx, dy) < NUB_DEAD) return null;
  return Math.abs(dx) > Math.abs(dy) ? (dx > 0 ? "right" : "left") : dy > 0 ? "down" : "up";
}

/** A touch shorter than this that never left the dead zone is a tap on the arrow key. */
export const PAD_TAP_MS = 350;

/**
 * Whether a touch on the arrow key leaves the round pad open (the prototype's `nubEnd`): a tap
 * (never past the dead zone, `far`; quicker than PAD_TAP_MS) when the pad was not open already. A
 * slide, a long hold or a tap on an open pad's key closes it.
 */
export function padTap(t: { far: number; ms: number; wasOpen: boolean }): boolean {
  return t.far < NUB_DEAD && t.ms < PAD_TAP_MS && !t.wasOpen;
}

/** Milliseconds to the next arrow at `distance` from the start: slower near, faster further; null inside the dead zone. */
export function nubInterval(distance: number): number | null {
  if (!(distance >= NUB_DEAD)) return null;
  const t = Math.min(1, (distance - NUB_DEAD) / (NUB_FAR - NUB_DEAD));
  return Math.round(NUB_SLOW_MS - (NUB_SLOW_MS - NUB_FAST_MS) * t);
}

/**
 * The nub held and slid: the first arrow goes as the finger leaves the dead zone, then repeats in
 * the direction it points now, at the rate its distance gives, until `end` (lifted, cancelled, the
 * key disabled, the view gone or the app in the background). Back inside the dead zone it pauses.
 * A touch that never leaves the dead zone sends nothing; a quick flick sends one arrow.
 */
export class NubDrive {
  private dx = 0;
  private dy = 0;
  private timer: ReturnType<typeof setTimeout> | null = null;
  private active = false;
  private fire: (arrow: "up" | "down" | "left" | "right") => void = () => {};
  /** What sends an arrow: the latest handler (a repeat after a held modifier was used up sends plain). */
  send(fire: (arrow: "up" | "down" | "left" | "right") => void): void {
    this.fire = fire;
  }
  /** The finger went down. */
  start(): void {
    this.end();
    this.active = true;
    this.dx = 0;
    this.dy = 0;
  }
  move(dx: number, dy: number): void {
    if (!this.active) return;
    this.dx = dx;
    this.dy = dy;
    if (this.timer === null) this.tick();
  }
  end(): void {
    this.active = false;
    if (this.timer !== null) clearTimeout(this.timer);
    this.timer = null;
  }
  private tick(): void {
    const arrow = nubDirection(this.dx, this.dy);
    const every = nubInterval(Math.hypot(this.dx, this.dy));
    if (!this.active || arrow === null || every === null) {
      this.timer = null;
      return;
    }
    this.fire(arrow);
    this.timer = setTimeout(() => {
      this.timer = null;
      this.tick();
    }, every);
  }
  /** Whether arrows are going (tests). */
  get repeating(): boolean {
    return this.timer !== null;
  }
}
