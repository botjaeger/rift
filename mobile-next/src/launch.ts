// The New sheet: what a new tab or pane starts with (a shell, or a coding agent typed into it),
// in which folder, whether the start asks first, and the order it happens in. Pure; the sheet
// passes the phone's `open`, `run`, timer and Face ID in.

import { chipCommand } from "./chips";
import type { ActionResult } from "./fleet";
import { needsAuthBeforeRun } from "./lock";
import type { OpenKind } from "./protocol/types";
import { MAX_RECENT_FOLDERS, type Settings } from "./stores";

export interface Program {
  id: "shell" | "claude" | "codex" | "opencode";
  title: string;
  /** What is typed into the new shell (its name); null: the shell alone. */
  command: string | null;
}

/**
 * The New tab sheet's tiles, in the Stitch "Top bar · New tab" render's order: Shell (chosen
 * first), then Claude, typed into the new shell.
 */
export const PROGRAMS: readonly Program[] = [
  { id: "shell", title: "Shell", command: null },
  { id: "claude", title: "Claude", command: "claude" },
];

/** A folder's last name ("/Users/me/code/project1" → "project1"; "/" stays "/"). */
export const folderName = (path: string): string => path.replace(/\/+$/, "").split("/").pop() || "/";

/**
 * A tile's second line, one pattern for every tile: what it starts, then where: "shell · MacBook
 * Pro", "agent · MacBook Pro"; a shell asked to run a command (Home's search), what it runs:
 * "shell · runs pnpm dev".
 */
export const tileLine = (p: Program, computer: string, run: string | null = null): string =>
  `${p.command === null ? "shell" : "agent"} · ${p.command === null && run ? `runs ${run}` : computer}`;

/**
 * What a shell started to run `run` types (Home's search, "run a command"): `run` alone, or after
 * the cd joined with `&&`, so a cd that fails runs nothing in the wrong folder. No `run`: `cds`.
 */
export function withRun(cds: readonly string[], run: string | null | undefined): string[] {
  const r = run?.trim();
  if (!r) return [...cds];
  return cds.length === 0 ? [r] : [`${cds[0]} && ${r}`];
}

/**
 * Whether a typed `cd` can carry `folder` in every shell the computer may run: single quotes mean
 * the same in sh, bash, zsh, fish and PowerShell only without a `'`, a `\` or a control character
 * in them. The folder comes from the computer (a pane's cwd, a folder listing): untrusted.
 */
export const cdSafe = (folder: string): boolean =>
  [...folder].every((c) => c !== "'" && c !== "\\" && c.charCodeAt(0) >= 0x20 && c.charCodeAt(0) !== 0x7f);

/**
 * The folder chips: the folder the new tab or pane starts in first (`own`, the pane's), then the
 * computer's recent ones, each once, at most MAX_RECENT_FOLDERS. Without `opensIn` (a computer
 * whose `open` takes no folder: a cd is typed) only folders a cd can carry (`cdSafe`).
 */
export function folderChips(own: string | null, recent: readonly string[], opensIn = false): string[] {
  const others = opensIn ? recent : recent.filter(cdSafe);
  return [...new Set([...(own === null ? [] : [own]), ...others])].slice(0, MAX_RECENT_FOLDERS);
}

/**
 * What a tile types into the new shell. With `opensIn` (the computer's `open` takes the folder,
 * `open_cwd`) only the program: the folder goes with the open, never through a command line.
 * Else a cd when the chosen `folder` is not the one it starts in (`start`), joined to the program
 * with `&&`, so a cd that fails (a recent folder deleted since) starts nothing in the wrong
 * folder; the shell says why in the new pane. A shell in its own folder types nothing.
 */
export function launchCommands(p: Program, start: string | null, folder: string | null, opensIn = false): string[] {
  const cd = !opensIn && folder !== null && folder !== start ? chipCommand({ kind: "cd", name: folder }) : null;
  if (p.command === null) return cd === null ? [] : [cd];
  return [cd === null ? p.command : `${cd} && ${p.command}`];
}

/**
 * What a start that types `commands` asks first: `confirm` shows them before they are typed
 * (Settings › Ask before running), `auth` is Face ID before that (as any Run). Typing nothing
 * asks neither.
 */
export function launchAsks(commands: readonly string[], settings: Settings): { confirm: boolean; auth: boolean } {
  if (commands.length === 0) return { confirm: false, auth: false };
  return { confirm: settings.askBeforeRun, auth: needsAuthBeforeRun(settings) };
}

/**
 * What makes a sheet's visit the same one. A New tab's base pane is the host's active pane,
 * which the tab it opens changes: counting it ended the visit mid-launch, so the program was never
 * typed and the phone stayed on the sheet. A split's pane is its route's.
 */
export const launchVisit = (host: string, kind: OpenKind, pane: number | null): string =>
  kind === "pane" ? `${host}:pane:${pane}` : `${host}:tab`;

/** A new shell takes a command once it shows its prompt: a `busy` refusal is tried again this often, this long apart. */
export const READY_TRIES = 10;
export const READY_WAIT_MS = 400;

/** `run` until the new shell is ready for it (the computer says `busy` until its prompt shows). */
export async function runWhenReady(
  run: () => Promise<ActionResult>,
  wait: (ms: number) => Promise<void>,
  current: () => boolean,
  tries = READY_TRIES,
): Promise<ActionResult> {
  let r = await run();
  for (let i = 1; i < tries && !r.ok && r.code === "busy" && current(); i++) {
    await wait(READY_WAIT_MS);
    if (!current()) break;
    r = await run();
  }
  return r;
}

/** `pane`: the new pane to go to; `message`: why not (null: the user cancelled). */
export type Opened = { ok: true; pane: number | undefined } | { ok: false; message: string | null };

export type Launched =
  | { ok: true; pane: number | undefined }
  /** Nothing opened, or the user cancelled (`message` null). */
  | { ok: false; message: string | null; opened?: undefined }
  /** The pane opened and a command did not run in it. */
  | { ok: false; message: string; opened: number };

/** Opens (`open`), then types `commands` into the new pane, one after the other. */
export async function launchProgram(
  commands: readonly string[],
  d: {
    open: () => Promise<Opened>;
    run: (pane: number, command: string) => Promise<ActionResult>;
    wait: (ms: number) => Promise<void>;
    current: () => boolean;
  },
): Promise<Launched> {
  const o = await d.open();
  if (!o.ok || commands.length === 0) return o;
  const last = commands[commands.length - 1]!;
  if (o.pane === undefined) return { ok: false, message: `The computer did not say which pane it opened, so ${last} was not started.` };
  const pane = o.pane;
  for (const command of commands) {
    const r = await runWhenReady(() => d.run(pane, command), d.wait, d.current);
    if (!r.ok) return { ok: false, message: `The new pane is open, but ${command} did not start. ${r.message}`, opened: pane };
    if (!d.current()) break;
  }
  return o;
}
