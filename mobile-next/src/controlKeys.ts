// The key row under the message box and under a full-screen program's screen (the UxKeys board):
// its three key sets (Shell, Agent, Full screen), picked from what the pane runs, which keys each
// holds and in what order (Settings › Keys and the row's own edit mode), the latched modifiers and
// the arrow nub's drive. Pure; the sets are stored in settings.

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
  /** What screen readers say. */
  spoken: string;
  /** What Settings › Keys calls it, when shorter than `spoken` ("Interrupt"). */
  name?: string;
  /** The Add chip's word beside the key ("Left", "End input"), when not `name`. */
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
  { id: "esc", tip: "Sends Escape: leaves a mode, cancels a prompt, closes a menu", label: "Esc", spoken: "Escape" },
  { id: "tab", tip: "Sends Tab: completes what you typed, or moves to the next field", label: "Tab", spoken: "Tab" },
  { id: "shift+tab", tip: "Sends Shift+Tab: moves back, or to the previous option", label: "⇧Tab", lead: "shift", spoken: "Shift Tab", short: "Back tab" },
  { id: "enter", tip: "Sends Return: confirms a menu or a picker in the program. With text in the message box, a new line there", label: "↵", icon: "enter", spoken: "Return", name: "Return", short: "Return" },
  { id: "ctrl+j", tip: "Starts a new line in the message, without sending it", label: "New line", icon: "newLine", spoken: "New line", name: "New line", short: "New line" },
  { id: "ctrl", tip: "Holds Control for the next key you type or press: Ctrl, then R is Ctrl+R. Twice: it stays on", label: "⌃", icon: "control", spoken: "Control, held for the next key", short: "Control", sticky: true },
  { id: "alt", tip: "Holds Alt for the next key you type or press: Alt, then B moves back a word. Twice: it stays on", label: "⌥", icon: "option", spoken: "Alt, held for the next key", short: "Alt", sticky: true },
  { id: "shift", tip: "Holds Shift for the next key you type or press. Twice: it stays on", label: "⇧", icon: "shift", spoken: "Shift, held for the next key", short: "Shift", sticky: true },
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
  char("|", "Pipe", "sends one command's output to the next"),
  char("~", "Tilde", "your home folder"),
  char("-", "Dash", "starts an option"),
  char("/", "Slash", "a path, or a coding agent's command"),
  char("@", "At", "a file for a coding agent"),
  char(":", "Colon", "an editor's command line"),
  char("q", "Q", "quits a pager or a menu"),
  char("&", "Ampersand", "runs a command in the background"),
  char("*", "Star", "matches any name"),
  { id: "paste", tip: "Puts the phone's clipboard in the message box: text, or an image or file (a screenshot) the program attaches on Send", label: "Paste", icon: "paste", spoken: "Paste the clipboard", name: "Paste", paste: true },
  { id: "new_tab", tip: "Opens a new tab on your computer", label: "+Tab", icon: "newTab", spoken: "New tab", name: "New tab on the computer", short: "New tab", open: "tab" },
  { id: "new_pane", tip: "Splits this pane: a new pane beside it on your computer", label: "+Pane", icon: "newPane", spoken: "New pane", name: "New pane beside this one", short: "New pane", open: "pane" },
  ...fkeys,
];

/** What Settings › Keys names a key: "Interrupt", "History" (the Keys board), "Escape". */
export const keyName = (k: ControlKey) => k.name ?? k.short ?? k.spoken;

const BY_ID = new Map(CONTROL_KEYS.map((k) => [k.id, k]));

export function controlKey(id: string): ControlKey | undefined {
  return BY_ID.get(id);
}

/** The arrows: the nub sends them, never a key of a set. */
export const ARROW_KEYS: readonly string[] = ["up", "left", "down", "right"];
const isArrow = (id: string) => ARROW_KEYS.includes(id);

// --- the three sets ------------------------------------------------------------------------------

/** The row's sets: a shell at its prompt, a coding agent, a full-screen program (vim, htop, less). */
export type KeySetName = "shell" | "agent" | "screen";
export const KEY_SET_NAMES: readonly KeySetName[] = ["shell", "agent", "screen"];
/** What the set chips and Settings › Keys call each set. */
export const KEY_SET_TITLES: Record<KeySetName, string> = { shell: "Shell", agent: "Agent", screen: "Full screen" };
export type KeySets = Record<KeySetName, string[]>;

/**
 * The default sets (the UxKeys board): Shell Tab ⌃C ⌃R | ~ -; a coding agent Esc ⇧Tab ⏎ / @ ⌃C;
 * a full-screen program Esc : ⌃ Tab q ⌃C. The nub comes first and the keyboard key last in every one.
 */
export const DEFAULT_KEY_SETS: Readonly<Record<KeySetName, readonly string[]>> = {
  shell: ["tab", "ctrl+c", "ctrl+r", "|", "~", "-"],
  agent: ["esc", "shift+tab", "enter", "/", "@", "ctrl+c"],
  screen: ["esc", ":", "ctrl", "tab", "q", "ctrl+c"],
};
export const defaultKeySets = (): KeySets => ({ shell: [...DEFAULT_KEY_SETS.shell], agent: [...DEFAULT_KEY_SETS.agent], screen: [...DEFAULT_KEY_SETS.screen] });

/**
 * Which set the row shows, from what the pane already knows: a coding agent (on either screen) has
 * the Agent set, any other program on the alternate screen the Full screen set, everything else
 * (a shell's prompt, a command in the blocks) the Shell set. Follows the program as it changes.
 */
export function keySetFor(p: { agent: boolean; alt: boolean }): KeySetName {
  return p.agent ? "agent" : p.alt ? "screen" : "shell";
}

/**
 * Whether the key row shows under the command line (decision 3 of the phone redesign, the Main,
 * PaneTyping and PaneProgram boards): always under a full-screen program (the alternate screen,
 * which is typed into with keys), else only while the command line's Control keys toggle is on
 * (`on`): at a shell's prompt and beside an agent alike.
 */
export function keyRowShown(p: { on: boolean; alt: boolean }): boolean {
  return p.alt || p.on;
}

/** Keys a set holds at most (the KeysFull board: "8 keys · the row is full"); the nub and the keyboard key come on top. */
export const MAX_ROW_KEYS = 8;

/** Settings › Keys' subtitle: the keys the set holds and the room left ("5 keys · room for 2 more"). */
export function keysSubtitle(count: number): string {
  const room = Math.max(0, MAX_ROW_KEYS - count);
  return `${count} ${count === 1 ? "key" : "keys"} · ${room === 0 ? "the row is full" : `room for ${room} more`}`;
}

/** Whether the set has room for another key. */
export const canAddKey = (ids: readonly string[]) => ids.length < MAX_ROW_KEYS;

const sameIds = (a: readonly string[], b: readonly string[]) => a.length === b.length && a.every((id, i) => id === b[i]);

/** A stored list: known ids, each once, in order, the arrows left out (the nub has them); null for anything not a list. */
function knownIds(v: unknown): string[] | null {
  if (!Array.isArray(v)) return null;
  const seen = new Set<string>();
  const out: string[] = [];
  for (const id of v) {
    if (typeof id !== "string" || !BY_ID.has(id) || seen.has(id) || isArrow(id)) continue;
    seen.add(id);
    out.push(id);
  }
  return out;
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

/**
 * The stored sets as they can be used: each set's own list (known ids, once, no arrows), its
 * default where it is missing. Before the sets there was one list (`legacy`, Settings' old
 * `controlKeys`): a customised one becomes the Shell set, one never changed (any earlier default)
 * leaves every set at its default.
 */
export function validKeySets(v: unknown, legacy?: unknown): KeySets {
  const sets = defaultKeySets();
  if (typeof v === "object" && v !== null && !Array.isArray(v)) {
    const o = v as Record<string, unknown>;
    for (const name of KEY_SET_NAMES) sets[name] = knownIds(o[name]) ?? sets[name];
    return sets;
  }
  const old = knownIds(legacy);
  if (old !== null && !EARLIER_DEFAULTS.some((d) => sameIds(old, d))) sets.shell = old;
  return sets;
}

/** `ids` with the key at `from` moved to `to` (drag to reorder); clamped to the row. */
export function moveKeyTo(ids: readonly string[], from: number, to: number): string[] {
  if (from < 0 || from >= ids.length) return [...ids];
  const target = Math.max(0, Math.min(ids.length - 1, to));
  const next = [...ids];
  const [id] = next.splice(from, 1);
  next.splice(target, 0, id!);
  return next;
}

/** What a search in Settings › Keys matches a key by: its label, its names, its id ("pgup", "page", "f5"). */
const searchText = (k: ControlKey) => [k.label, k.name, k.short, k.spoken, k.id].filter(Boolean).join(" ").toLowerCase();

/** The function keys' one Add chip ("F1–F12"): a tap lays out the twelve. */
export const FKEYS_CHIP = "F1–F12";

/**
 * The tray's and Add a key's order (the UxKeyEdit board's tray: Esc ⌃D ⌃Z ⌃L ⌥ ⇧ Home End PgUp
 * PgDn F1 & * Paste), then the sets' other keys, then the rest the app had before.
 */
const ADD_ORDER: readonly string[] = [
  "esc", "ctrl+d", "ctrl+z", "ctrl+l", "alt", "shift", "home", "end", "pageup", "pagedown",
  ...fkeys.map((k) => k.id),
  "&", "*", "paste",
  "tab", "shift+tab", "enter", "ctrl", "ctrl+c", "ctrl+r", "|", "~", "-", "/", "@", ":", "q",
  "ctrl+j", "ctrl+u", "backspace", "delete", "insert", "ctrl+a", "ctrl+e", "ctrl+w", "new_tab", "new_pane",
];
const rank = (id: string) => {
  const i = ADD_ORDER.indexOf(id);
  return i < 0 ? ADD_ORDER.length : i;
};
const isFKey = (id: string) => /^f\d+$/.test(id);

/**
 * The tray and Settings › Keys' Add a key: every key not in the set and not on the nub, matching
 * `query` (any word of its label or names; empty: all of them), in the board's order. With no
 * query the function keys left to add are one chip (`FKEYS_CHIP`, its `ids` all of them) unless
 * `everyFKey`; a search finds each one.
 */
export function addChoices(ids: readonly string[], query = "", everyFKey = false): { label: string; ids: string[] }[] {
  const q = query.trim().toLowerCase();
  const keys = CONTROL_KEYS.filter((k) => !ids.includes(k.id) && !isArrow(k.id) && (q === "" || searchText(k).includes(q))).sort((a, b) => rank(a.id) - rank(b.id));
  const out: { label: string; ids: string[] }[] = [];
  for (const k of keys) {
    if (q === "" && !everyFKey && isFKey(k.id)) {
      const group = out.find((c) => c.label === FKEYS_CHIP);
      if (group) group.ids.push(k.id);
      else out.push({ label: FKEYS_CHIP, ids: [k.id] });
    } else out.push({ label: k.label, ids: [k.id] });
  }
  return out;
}

/** `ids` with `id` added at the end (on; unchanged when it is there already or the row is full) or removed (off). */
export function toggleKey(ids: readonly string[], id: string, on: boolean): string[] {
  if (on && (ids.includes(id) || !canAddKey(ids))) return [...ids];
  const without = ids.filter((k) => k !== id);
  return on && BY_ID.has(id) && !isArrow(id) ? [...without, id] : without;
}

// --- editing in place (the UxKeyEdit board) ------------------------------------------------------

/** The row's edit mode: which set the chips chose, and the sets as they are now. */
export interface KeyEdit {
  set: KeySetName;
  sets: KeySets;
}

export type KeyEditAction =
  | { type: "pick"; set: KeySetName }
  | { type: "remove"; id: string }
  | { type: "add"; id: string }
  | { type: "move"; from: number; to: number };

/**
 * One change in edit mode, to the chosen set only: a chip picks the set, ✕ removes a key (every
 * one can go), a tray key goes to the end (refused when the set has it or is full), a drag moves one.
 */
export function editKeys(e: KeyEdit, a: KeyEditAction): KeyEdit {
  if (a.type === "pick") return { ...e, set: a.set };
  const ids = e.sets[e.set];
  const next = a.type === "remove" ? toggleKey(ids, a.id, false) : a.type === "add" ? toggleKey(ids, a.id, true) : moveKeyTo(ids, a.from, a.to);
  return sameIds(next, ids) ? e : { ...e, sets: { ...e.sets, [e.set]: next } };
}

/** What a key is called in its long-press tip, as Settings › Keys lists it: "Interrupt" (the KeysTip board). */
export const keyTipTitle = (k: ControlKey) => keyName(k);

/**
 * One touch on a key: a press that lasted long enough to show the tip (or start the edit mode) is
 * not a tap. The row calls `begin` when the finger goes down, `longPress` when the hold is taken and
 * `release` when it lifts; `release` says whether the key is sent (a short press) or not.
 */
export class PressGate {
  private long = false;
  /** A finger went down: a new touch. */
  begin(): void {
    this.long = false;
  }
  longPress(): void {
    this.long = true;
  }
  release(): "send" | "none" {
    const sent = this.long ? "none" : "send";
    this.long = false;
    return sent;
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
