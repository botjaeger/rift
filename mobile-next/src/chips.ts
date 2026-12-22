// What the pane's chips above the command line show, as the desktop's prompt chips do: the
// folder, the branch with ahead/behind and a dirty dot, and the changed files. Also the
// facts on a host's card (Hosts). Pure.

import type { PaneState } from "./protocol/store";
import { isAbsolute, type Pane } from "./protocol/types";
import { paneBranch } from "./topology";

export interface PromptChips {
  /** The pane's directory, home shortened to `~`; null when unknown. */
  cwd: string | null;
  branch: { name: string; ahead: number; behind: number; dirty: boolean } | null;
  /** The uncommitted diff (`3 • +42 −7`); null when clean or unknown. */
  diff: { files: number; added: number; removed: number } | null;
}

/**
 * `/Users/me/rift` → `~/rift`, as the desktop shortens it. With the computer's home known (`home`,
 * from its folder chip: `paneHome`, `hostHome`) exactly that home is `~`, wherever it lives;
 * without, it goes by where homes live (macOS and Linux home folders, and root's). Anything else as is.
 */
export function tildePath(path: string, home?: string | null): string {
  if (home) {
    if (path === home) return "~";
    if (path.startsWith(`${home}/`)) return `~${path.slice(home.length)}`;
    return path;
  }
  const m = /^(\/Users\/[^/]+|\/home\/[^/]+|\/root)(\/.*)?$/.exec(path);
  return m ? `~${m[2] ?? ""}` : path;
}

/**
 * The computer's home folder, from what its folder chip says of `pane` (feature `prompt_chips`):
 * the desktop draws the pane's folder with its own home as `~` ("~/code/api" for
 * `/Volumes/work/me/code/api`), so the home is the folder less the chip's rest. Null when the
 * chip is missing or names the folder some other way.
 */
export function paneHome(pane: Pick<Pane, "cwd" | "chips"> | null | undefined): string | null {
  const cwd = pane?.cwd?.replace(/(.)\/+$/, "$1");
  const chip = pane?.chips?.find((c) => c.kind === "cwd");
  if (!cwd || !isAbsolute(cwd) || !chip) return null;
  const text = chip.full.map((p) => p.text).join("").trim();
  if (text === "~") return cwd;
  if (!text.startsWith("~/")) return null;
  const rest = text.slice(1);
  if (!cwd.endsWith(rest) || cwd.length === rest.length) return null;
  const home = cwd.slice(0, cwd.length - rest.length);
  return isAbsolute(home) ? home : null;
}

/** The computer's home, from the first of its panes whose folder chip tells it (`paneHome`); null when none does. */
export function hostHome(windows: readonly { tabs: readonly { panes: readonly Pick<Pane, "cwd" | "chips">[] }[] }[] | null | undefined): string | null {
  for (const w of windows ?? []) for (const t of w.tabs) for (const p of t.panes) {
    const home = paneHome(p);
    if (home) return home;
  }
  return null;
}

/**
 * The chips for `pane`. The git chips come from the gateway's `git` (feature `git`); without it
 * the branch falls back to the newest block's branch (no ahead/behind, no dirty dot) and the
 * changed-files chip is hidden.
 */
export function promptChips(pane: Pane | null, state: PaneState | null, gitFeature: boolean): PromptChips {
  const cwd = pane?.cwd ?? state?.blocks.at(-1)?.cwd ?? null;
  const git = gitFeature ? (pane?.git ?? null) : null;
  const home = paneHome(pane);
  if (git) {
    return {
      cwd: cwd ? tildePath(cwd, home) : null,
      branch: { name: git.branch, ahead: git.ahead, behind: git.behind, dirty: git.dirty },
      diff: git.dirty && git.files > 0 ? { files: git.files, added: git.added, removed: git.removed } : null,
    };
  }
  // with the feature, no `git` means the pane is not in a repository
  const fallback = gitFeature ? null : paneBranch(state);
  return {
    cwd: cwd ? tildePath(cwd, home) : null,
    branch: fallback ? { name: fallback, ahead: 0, behind: 0, dirty: false } : null,
    diff: null,
  };
}

/**
 * A word for the shell, as the desktop quotes it (crates/rift-terminal/src/input.rs
 * `shell_quote`): plain when it is only safe characters, else single-quoted with each `'`
 * written as `'\''` and each `\` as `'\\'` (fish reads `\'` and `\\` inside single quotes as
 * escapes; sh, bash and zsh read both forms alike). Names from the computer are untrusted: they
 * only ever reach a command through this.
 */
export function shellQuote(s: string): string {
  if (s !== "" && /^[A-Za-z0-9/._\-+,:@%~=]+$/.test(s)) return s;
  return `'${s.replace(/['\\]/g, (c) => (c === "'" ? "'\\''" : "'\\\\'"))}'`;
}

// PowerShell ends a single-quoted string at a typographic quote too
const PS_QUOTES = "'\u2018\u2019\u201a\u201b";

/**
 * A word for the pane's shell (`shell` of its topology entry), as the desktop quotes it
 * (crates/rift-core/src/shell_quote.rs `quote`); null when that shell cannot take it literally:
 * cmd has no escape for `"` and expands `%NAME%` inside quotes. A shell this app does not know: null.
 */
export function quoteFor(shell: string | undefined, s: string): string | null {
  if (shell === undefined || shell === "wsl") return shellQuote(s);
  // eslint-disable-next-line no-control-regex
  if (/[\u0000-\u001f\u007f-\u009f]/.test(s)) return null;
  if (shell === "powershell") {
    if (/^[A-Za-z0-9/\\._\-+:~=]+$/.test(s)) return s;
    return `'${s.replace(new RegExp(`[${PS_QUOTES}]`, "g"), "$&$&")}'`;
  }
  if (shell === "cmd") {
    if (s.includes('"') || s.split("%").length > 2) return null;
    return /^[A-Za-z0-9\\._\-+:~]+$/.test(s) ? s : `"${s}"`;
  }
  return null;
}

// a quoted word as shellQuote writes it (a desktop from before the fish form may leave a \ inside)
const QUOTED = String.raw`'(?:[^'\n\r]|'\\''|'\\\\')*'`;
const PLAIN = String.raw`[A-Za-z0-9/._\-+,:@%~=]+`;
const USE = new RegExp(`^rift-use (?:php|python|pyenv) ${QUOTED}$`);
const LOGS = new RegExp(`^docker compose --project-directory (?:${QUOTED}|${PLAIN}) logs --follow --tail 200 (?:${QUOTED}|${PLAIN})$`);

const windowsLogs = (word: string) => new RegExp(`^docker compose --project-directory ${word} logs --follow --tail 200 ${word}$`, "u");
const PS_DOUBLED = [...PS_QUOTES].map((q) => q + q).join("|");
const WINDOWS_LOGS: Record<string, RegExp | undefined> = {
  powershell: windowsLogs(String.raw`(?:'(?:[^${PS_QUOTES}\n\r]|${PS_DOUBLED})*'|[\p{L}\p{N}/\\._\-+:~=]+)`),
  cmd: windowsLogs(String.raw`(?:"[^"%\n\r]*"|[\p{L}\p{N}\\._\-+:~]+)`),
};

/** `rift-use <tool> '<path or version>'`: what the desktop's Python and PHP menus run. */
export const isUseCommand = (c: string): boolean => USE.test(c);
/** `docker compose --project-directory <dir> logs --follow --tail 200 <service>`: what its Docker menu runs. */
export const isLogsCommand = (c: string, shell?: string): boolean => (shell === undefined || shell === "wsl" ? LOGS : WINDOWS_LOGS[shell])?.test(c) ?? false;

/**
 * A command the desktop's version and container menus run. The desktop sends the whole command,
 * so only the two shapes its menus build are accepted: anything else, from a gateway that
 * misbehaves or a link, is no row and no command.
 */
export const isMenuCommand = (c: string, shell?: string): boolean => USE.test(c) || isLogsCommand(c, shell);

/** A Windows computer's folder as a shell inside WSL names it (`rift_core::wsl::to_posix`); any other name as is. */
const wslPath = (path: string): string =>
  /^\/\/wsl(?:\.localhost|\$)\/[^/]+/i.test(path)
    ? path.replace(/^\/\/[^/]+\/[^/]+/, "") || "/"
    : path.replace(/^([A-Za-z]):(?=\/)/, (_, d: string) => `/mnt/${d.toLowerCase()}`);

/** Said instead of running a pick whose name the pane's shell has no way to take. */
export const UNQUOTABLE = "This pane's shell cannot take that name in a command.";

/** What a chip menu row does (the desktop's `ChipAction`); `run` is a version or container pick (`isMenuCommand`). */
export type ChipAction =
  | { kind: "cd"; name: string }
  | { kind: "checkout"; branch: string }
  | { kind: "create"; branch: string }
  | { kind: "run"; command: string };

/**
 * The command a picked row runs, as the desktop's chip menus build it
 * (crates/rift-terminal/src/views/chip_menu.rs `command`): `cd ..`, `cd ./<name>` (`./` keeps
 * a name starting with `-` from reading as an option), `git checkout <branch>` and
 * `git checkout -b <branch>`. Quoted for the pane's `shell`; null when it cannot take the name.
 */
export function chipCommand(a: ChipAction): string;
export function chipCommand(a: ChipAction, shell: string | undefined): string | null;
export function chipCommand(a: ChipAction, shell?: string): string | null {
  if (shell === "wsl") return chipCommand(a.kind === "cd" ? { kind: "cd", name: wslPath(a.name) } : a);
  if (shell !== undefined && a.kind !== "run") {
    if (a.kind === "cd" && a.name === "..") return "cd ..";
    const name = a.kind !== "cd" ? a.branch : isAbsolute(a.name) ? a.name : `.\\${a.name}`;
    const word = quoteFor(shell, name);
    if (word === null) return null;
    if (a.kind !== "cd") return `git checkout ${a.kind === "create" ? "-b " : ""}${word}`;
    // PowerShell's cd reads these as a pattern; cmd's needs /d to change the drive too
    if (shell === "powershell" && /[[\]*?`]/.test(name)) return `Set-Location -LiteralPath ${word}`;
    return shell === "cmd" && isAbsolute(a.name) ? `cd /d ${word}` : `cd ${word}`;
  }
  switch (a.kind) {
    case "cd":
      // an absolute name is a folder browsed to in the sheet (a listed name never holds a /)
      return a.name === ".." ? "cd .." : a.name.startsWith("/") ? `cd ${shellQuote(a.name)}` : `cd ${shellQuote(`./${a.name}`)}`;
    case "checkout":
      return `git checkout ${shellQuote(a.branch)}`;
    case "create":
      return `git checkout -b ${shellQuote(a.branch)}`;
    case "run":
      return a.command;
  }
}

/** The folder above `path` ("/Users/me/code" → "/Users/me", "/Users" → "/"). */
export function parentPath(path: string): string {
  const trimmed = path.replace(/\/+$/, "");
  // a drive's root keeps its slash: `C:` alone is another folder
  if (/^[A-Za-z]:(?:\/[^/]*)?$/.test(trimmed)) return `${trimmed.slice(0, 2)}/`;
  const i = trimmed.lastIndexOf("/");
  return i <= 0 ? "/" : trimmed.slice(0, i);
}

/** `name` inside the folder `path`. */
export const childPath = (path: string, name: string): string => `${path.replace(/\/+$/, "")}/${name}`;

/** The branch menu's rows for `query`: matching branches, then "Create" when no branch is named so. */
export function branchRows(branches: readonly string[], query: string): { name: string; create: boolean }[] {
  const q = query.trim();
  const rows = branches.filter((b) => b.toLowerCase().includes(q.toLowerCase())).map((name) => ({ name, create: false }));
  // a plausible new name only: git refuses the rest anyway, but the row should not offer them
  if (q !== "" && !branches.includes(q) && /^[^\s~^:?*[\\]+$/.test(q) && !q.startsWith("-")) rows.push({ name: q, create: true });
  return rows;
}

/** The folder menu's rows for `query`: the parent (only without a query), then matching names. */
export function dirRows(parent: boolean, dirs: readonly string[], query: string): string[] {
  const q = query.trim().toLowerCase();
  return [...(parent && q === "" ? [".."] : []), ...dirs.filter((d) => d.toLowerCase().includes(q))];
}

/** "2 h ago", "5 min ago", "just now", "3 days ago". */
export function agoText(ms: number): string {
  const min = Math.floor(ms / 60_000);
  if (min < 1) return "just now";
  if (min < 60) return `${min} min ago`;
  const h = Math.floor(min / 60);
  if (h < 24) return `${h} h ago`;
  const d = Math.floor(h / 24);
  return d === 1 ? "1 day ago" : `${d} days ago`;
}

// --- suggestions above the message box ----------------------------------------------------------

/** Suggestions show only while typing (the UxPane board): text in the field, and the field focused. */
export const suggesting = (draft: string, focused: boolean): boolean => focused && draft !== "";

/** The completions row when nothing matches. */
export const NO_COMPLETIONS = "No completions · Run runs it as typed";
/** The same while a program runs: the line goes to it, not to the shell. */
export const NO_COMPLETIONS_PROGRAM = "No completions · Send sends it as typed";

/** One completion as the row draws it: what is typed (bright), the rest (dim), and where it comes from. */
export interface CompletionRow {
  /** The whole resulting command line (what tapping fills in). */
  text: string;
  typed: string;
  rest: string;
  /** "history", "branch", "folder" (or the desktop's kind: "command", "subcommand", "option", "value"). */
  source: string;
}

/** Splits `text` at what `draft` already typed: the shared start, bright; the remainder, dim. */
export function splitTyped(draft: string, text: string): { typed: string; rest: string } {
  let n = 0;
  while (n < draft.length && n < text.length && draft[n] === text[n]) n++;
  return { typed: text.slice(0, n), rest: text.slice(n) };
}

/** A completion's source label: path → folder, a value of a `git` command → branch, history, else the desktop's kind. */
export function completionSource(c: { text: string; kind: string }): string {
  if (c.kind === "path") return "folder";
  if (c.kind === "value" && /^git\s/.test(c.text)) return "branch";
  return c.kind;
}

/**
 * The completions for `draft`: the desktop's items, then its history, then the pane's own recent
 * commands (`recent`, newest first) that start with it; each line once, never the draft itself,
 * at most `max`.
 */
export function completionRows(
  draft: string,
  items: readonly { text: string; kind: string }[],
  history: readonly { text: string }[],
  recent: readonly string[],
  max: number,
): CompletionRow[] {
  const out: CompletionRow[] = [];
  const add = (text: string, source: string) => {
    if (text === draft || out.length >= max || out.some((r) => r.text === text)) return;
    out.push({ text, ...splitTyped(draft, text), source });
  };
  for (const c of items) add(c.text, completionSource(c));
  for (const h of history) add(h.text, "history");
  for (const r of recent) if (r.startsWith(draft)) add(r, "history");
  return out;
}

/**
 * The phone keyboard's Return at a prompt (the field puts a new line in, `typed`): the first
 * completion (`first`, marked) takes the draft's place, since a command is one line. Null when the
 * change is not one new line put into `draft`, or there is no completion: the field takes it as it is.
 */
export function returnTakes(draft: string, typed: string, first: string | undefined): string | null {
  if (first === undefined || typed.length !== draft.length + 1) return null;
  for (let i = typed.indexOf("\n"); i >= 0; i = typed.indexOf("\n", i + 1)) {
    if (typed.slice(0, i) + typed.slice(i + 1) === draft) return first;
  }
  return null;
}

// --- chip sheets: blocked actions and diff line numbers -----------------------------------------

/**
 * Why a chip action cannot run now, or null: a folder or branch pick types `cd` / `git checkout`
 * at the pane's prompt, so while Claude or another program runs there (`program`, now.ts
 * `runningProgram`; `agent`: it is a coding agent) the line would go to that program instead.
 * Browsing the folders and branches still works; only the action is held ("Quit Claude to cd").
 */
export function chipBlocked(program: string | null, agent: boolean, action: ChipAction["kind"]): string | null {
  if (program === null && !agent) return null;
  const who = agent ? "Claude" : program!;
  return action === "cd" ? `Quit ${who} to cd` : action === "run" ? `Quit ${who} to run this` : `Quit ${who} to switch branch`;
}

/** A diff line as the Diff sheet draws it: its number in the file (the new file's; a removed line the old one's), none for a hunk header. */
export interface DiffRow {
  kind: "@" | " " | "+" | "-";
  text: string;
  num: number | null;
}

/**
 * Numbers the lines of a diff from its hunk headers (`@@ -14,6 +14,10 @@`): a removed line counts
 * in the old file, an added or kept one in the new. Lines before any header, or under a header it
 * cannot read, have no number.
 */
export function diffRows(lines: readonly (readonly ["@" | " " | "+" | "-", string])[]): DiffRow[] {
  let oldN: number | null = null;
  let newN: number | null = null;
  return lines.map(([kind, text]) => {
    if (kind === "@") {
      const m = /^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@/.exec(text);
      oldN = m ? Number(m[1]) : null;
      newN = m ? Number(m[2]) : null;
      return { kind, text, num: null };
    }
    if (kind === "-") {
      const num = oldN;
      if (oldN !== null) oldN++;
      return { kind, text, num };
    }
    const num = newN;
    if (newN !== null) newN++;
    if (kind === " " && oldN !== null) oldN++;
    return { kind, text, num };
  });
}
