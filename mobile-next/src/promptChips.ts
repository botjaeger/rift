// The pane's prompt chips on the phone: what the desktop draws above its command line (feature
// `prompt_chips`), or, from a desktop without it, today's folder and git chips. The row fits the
// chips it has room for and folds the rest into "+N". Pure.

import { isLogsCommand, isUseCommand, promptChips } from "./chips";
import type { PaneState } from "./protocol/store";
import type { ComposeContainer, Pane, PaneChip, RuntimeVersion } from "./protocol/types";
import type { ColorName } from "./ui/palette";

/** Which menu a chip opens; the first three are the folder, branch and changes menus (feature `chips`). */
export type ChipOpen = "dirs" | "branches" | "changes" | "pr" | "python" | "php" | "docker" | "elapsed";

/** What the gateway serves that decides the chips: `git`, `chips` (the folder / branch / changes menus), `prompt_chips`. */
export interface ChipFeatures {
  git: boolean;
  menus: boolean;
  promptChips: boolean;
}

/** A run of a chip's text with its colour (a palette name: the palette in use draws it). */
export interface ChipText {
  text: string;
  color: ColorName;
}

/** The glyphs the chips use (src/ui/Icon.tsx); a kind this app does not know gets `terminal`. */
export type ChipIcon =
  | "folder"
  | "branch"
  | "diff"
  | "user"
  | "laptop"
  | "code"
  | "pullRequest"
  | "docker"
  | "calendar"
  | "clock"
  | "hourglass"
  | "terminal";

export interface ChipItem {
  /** The chip's kind (`cwd`, `docker`, …): one per pane. */
  id: string;
  /** What the "This pane" sheet calls it. */
  name: string;
  icon: ChipIcon;
  iconColor: ColorName;
  /** What the desktop draws. */
  full: ChipText[];
  /** What the narrow row shows. */
  short: ChipText[];
  /** What the row shows when the chip is cut short: whole parts, never a count cut mid-number
   * ("± 2" rather than "± 2 +2…"); absent: `short`, ending in …. */
  tight?: ChipText[];
  /** Needs a look: the "+N" chip shows a dot for it while it is folded away. */
  attention: boolean;
  /** The menu a tap opens; null: the chip only shows. */
  opens: ChipOpen | null;
  /** What a screen reader says for the chip. */
  spoken: string;
}

const NAMES: Record<string, string> = {
  cwd: "Folder",
  git_branch: "Branch",
  git_diff: "Changes",
  user: "User",
  host: "Host",
  python: "Python",
  php: "PHP",
  github_pr: "Pull request",
  docker: "Docker",
  date: "Date",
  time12: "Time",
  time24: "Time",
  elapsed: "Time on tab",
};

const ICONS: Record<string, ChipIcon> = {
  cwd: "folder",
  git_branch: "branch",
  git_diff: "diff",
  user: "user",
  host: "laptop",
  python: "code",
  php: "code",
  github_pr: "pullRequest",
  docker: "docker",
  date: "calendar",
  time12: "clock",
  time24: "clock",
  elapsed: "hourglass",
};

/** What a tap does, per chip kind (feature `chips` gates the first three). */
const OPENS: Record<string, ChipOpen> = {
  cwd: "dirs",
  git_branch: "branches",
  git_diff: "changes",
  github_pr: "pr",
  python: "python",
  php: "php",
  docker: "docker",
  elapsed: "elapsed",
};

const OPENS_SPOKEN: Record<ChipOpen, string> = {
  dirs: "Opens the sub-folders",
  branches: "Opens the branches",
  changes: "Opens the changes",
  pr: "Opens the pull request",
  python: "Opens the versions",
  php: "Opens the versions",
  docker: "Opens the containers",
  elapsed: "Opens the time card",
};

/** The desktop's colour roles in this app's palette (docs/ui.md; palette.ts maps `dim` / `muted` the other way round). */
const TONES: Record<string, ColorName> = {
  bright: "textBright",
  ui: "text",
  dim: "textMuted",
  muted: "textDim",
  success: "success",
  error: "error",
  warning: "warning",
  accent: "accent",
  magenta: "magenta",
  indigo: "indigo",
};


/**
 * A timer's words after the chips: Time on tab as "2m on tab" (the New Blocks board's "last 2m"
 * read as "the last command, 2 minutes ago", which it is not), the clock and the date as they are.
 */
export function timerText(c: Pick<ChipItem, "id" | "short">): string {
  const value = c.short.map((p) => p.text).join(" ");
  return c.id === "elapsed" ? `${value} on tab` : value;
}

/** A tone's colour; a tone this app does not know (a newer desktop) is drawn as ordinary text. */
export const toneColor = (tone: string): ColorName => TONES[tone] ?? "text";

const styled = (parts: { text: string; tone: string }[]): ChipText[] => parts.map((p) => ({ text: p.text, color: toneColor(p.tone) }));

/** `2086` → `2.1k`, `970` → `970`, `12400` → `12k` (the desktop's short diff). */
export function compact(n: number): string {
  if (n < 1000) return String(n);
  if (n < 10_000) return `${(n / 1000).toFixed(1)}k`;
  return `${Math.floor(n / 1000)}k`;
}

/** What a screen reader says for a chip's value; the glyphs the desktop draws (↑ ↓ •) are spelt out. */
export function spokenValue(kind: string, full: readonly ChipText[]): string {
  const t = full.map((p) => p.text);
  if (kind === "git_branch") {
    const marks = t.slice(1).join(" ");
    return [
      t[0],
      /↑(\d+)/.exec(marks)?.[1] ? `${/↑(\d+)/.exec(marks)![1]} ahead` : null,
      /↓(\d+)/.exec(marks)?.[1] ? `${/↓(\d+)/.exec(marks)![1]} behind` : null,
      marks.includes("•") ? "uncommitted changes" : null,
    ]
      .filter(Boolean)
      .join(", ");
  }
  if (kind === "git_diff") {
    const files = Number(t[0]);
    const added = /\+(\d+)/.exec(t.join(" "))?.[1];
    const removed = /[−-](\d+)/.exec(t.slice(1).join(" "))?.[1];
    if (Number.isFinite(files) && added !== undefined && removed !== undefined)
      return `${files} ${files === 1 ? "file" : "files"} changed, ${added} lines added, ${removed} removed`;
  }
  if (kind === "docker") {
    const m = /^(\d+)\/(\d+)$/.exec(t.at(-1) ?? "");
    if (m) return `${t.slice(0, -1).join(" ")}, ${m[1]} of ${m[2]} containers running`;
  }
  return t.join(", ");
}

function item(kind: string, w: { icon: string; full: ChipText[]; short: ChipText[]; attention: boolean }, features: ChipFeatures): ChipItem {
  // the folder, branch and changes menus need the `chips` feature; the rest come with `prompt_chips`
  const open = OPENS[kind] ?? null;
  const opens = open && (open === "dirs" || open === "branches" || open === "changes" ? features.menus : features.promptChips) ? open : null;
  const name = NAMES[kind] ?? kind;
  const value = spokenValue(kind, w.full);
  return {
    id: kind,
    name,
    icon: ICONS[kind] ?? "terminal",
    // the folder's glyph in the accent, the branch's and the rest in their tones (the New Blocks board)
    iconColor: kind === "cwd" ? "accent" : toneColor(w.icon),
    full: w.full,
    // the folder reads as its whole path, "~/code/project1" (the New Blocks board); the row folds what does not fit
    short: kind === "cwd" ? w.full : w.short,
    // the changes cut short: the file count alone (the sheet it opens has the lines)
    ...(kind === "git_diff" && w.short.length > 1 ? { tight: w.short.slice(0, 1) } : {}),
    attention: w.attention,
    opens,
    spoken: `${name}: ${value}${w.attention ? ", needs attention" : ""}${opens ? `. ${OPENS_SPOKEN[opens]}` : ""}`,
  };
}

/**
 * The pane's chips. With the desktop's `prompt_chips` they are exactly what it draws, in its
 * order (none when it draws none); without, the folder, the branch and the changed files from
 * what the gateway does send (`cwd`, `git`), styled as the desktop styles them.
 */
export function chipItems(pane: Pane | null, state: PaneState | null, features: ChipFeatures): ChipItem[] {
  if (features.promptChips && pane?.chips) {
    return pane.chips
      .filter((c: PaneChip) => c.full.length > 0)
      .map((c) => item(c.kind, { icon: c.icon, full: styled(c.full), short: styled(c.short.length > 0 ? c.short : c.full), attention: c.attention === true }, features));
  }
  const c = promptChips(pane, state, features.git);
  const out: ChipItem[] = [];
  if (c.cwd) {
    out.push(
      item(
        "cwd",
        {
          icon: "accent",
          full: [{ text: c.cwd, color: "text" }],
          short: [{ text: c.cwd, color: "text" }],
          attention: false,
        },
        features,
      ),
    );
  }
  if (c.branch) {
    const b = c.branch;
    const marks = [b.ahead > 0 ? `↑${b.ahead}` : null, b.behind > 0 ? `↓${b.behind}` : null, b.dirty ? "•" : null].filter(Boolean).join(" ");
    out.push(
      item(
        "git_branch",
        {
          icon: "success",
          full: [{ text: b.name, color: "text" }, ...(marks ? [{ text: marks, color: "textDim" as const }] : [])],
          short: [{ text: b.name, color: "text" }, ...(b.dirty ? [{ text: "•", color: "textDim" as const }] : [])],
          attention: false,
        },
        features,
      ),
    );
  }
  if (c.diff) {
    const d = c.diff;
    out.push(
      item(
        "git_diff",
        {
          icon: "success",
          full: [
            { text: String(d.files), color: "text" },
            { text: "•", color: "textDim" },
            { text: `+${d.added}`, color: "success" },
            { text: `−${d.removed}`, color: "error" },
          ],
          short: [
            { text: String(d.files), color: "text" },
            { text: `+${compact(d.added)}`, color: "success" },
            { text: `−${compact(d.removed)}`, color: "error" },
          ],
          attention: false,
        },
        features,
      ),
    );
  }
  return out;
}

// --- the menus of the new chips -----------------------------------------------------------------

export interface VersionRow {
  label: string;
  /** Where it comes from. */
  source: string;
  current: boolean;
  /** Null: not offered (the command is not one the desktop's menu builds). */
  command: string | null;
}

/** The Python or PHP menu's rows for `query` (case-insensitive over the version and its source), as the desktop lists them. */
export function versionRows(versions: readonly RuntimeVersion[], query: string): VersionRow[] {
  const q = query.trim().toLowerCase();
  return versions
    .filter((v) => q === "" || v.version.toLowerCase().includes(q) || v.source.toLowerCase().includes(q))
    .map((v) => ({ label: v.version, source: v.source, current: v.current, command: isUseCommand(v.command) ? v.command : null }));
}

export interface ContainerRow {
  service: string;
  running: boolean;
  /** `8080→8080 · up 2 hours`, or the whole status when stopped. */
  detail: string;
  health: { word: string; color: ColorName } | null;
  /** Null: not offered. */
  command: string | null;
}

const HEALTH_COLORS = { healthy: "success", starting: "warning", unhealthy: "error" } as const satisfies Record<string, ColorName>;

/** The Docker menu's rows: the service, then its ports and uptime, then its health check's verdict. */
export function containerRows(containers: readonly ComposeContainer[]): ContainerRow[] {
  return containers.map((c) => ({
    service: c.service,
    running: c.running,
    detail: [c.ports.length > 0 ? c.ports.join(", ") : null, c.uptime].filter(Boolean).join(" · "),
    health: c.health ? { word: c.health, color: HEALTH_COLORS[c.health] } : null,
    command: isLogsCommand(c.logs) ? c.logs : null,
  }));
}

/** A PR url the phone opens in the browser: `https` only, one line. */
export const isPrUrl = (u: string): boolean => /^https:\/\/[^\s/]+\/\S*$/.test(u);

/** The Docker menu's title: `flow · 3 of 4 running`. */
export function dockerTitle(project: string | null, containers: readonly ComposeContainer[], error: string | null): string {
  const name = project ?? "Docker";
  if (error) return name;
  return `${name} · ${containers.filter((c) => c.running).length} of ${containers.length} running`;
}

/** The Time on tab card's body: the desktop's line, and for a running count what it counts. */
export function elapsedBody(line: string): string {
  return line.startsWith("Counted") ? `${line}. Counts only while a command runs in this tab.` : line;
}

/** The chips over a shell pane's command line (the Main board): the folder, the branch and the changes, in the pane's order; every other chip stays in This pane. */
const ROW_CHIPS: readonly string[] = ["cwd", "git_branch", "git_diff"];
export function rowChips(items: readonly ChipItem[]): ChipItem[] {
  return items.filter((c) => ROW_CHIPS.includes(c.id));
}

/** A chip's parts as This pane reads them: its folder, branch (with ↑/↓, no dirty mark) and changed lines, each null when the pane has none. */
export interface ContextParts {
  folder: string | null;
  branch: string | null;
  added: string | null;
  removed: string | null;
}

/** The parts of the pane's folder, branch and changes chips (This pane's rows, `paneRow`). */
export function contextParts(items: readonly ChipItem[]): ContextParts {
  const text = (id: string) => items.find((c) => c.id === id)?.full ?? null;
  const folder = text("cwd");
  const branch = text("git_branch");
  const diff = text("git_diff");
  const branchWords = branch
    ?.map((t) => t.text.replace(/•/g, "").trim())
    .filter((t) => t !== "")
    .join(" ");
  return {
    folder: folder ? folder.map((t) => t.text).join("") || null : null,
    branch: branchWords || null,
    added: diff?.find((t) => /^\+\d/.test(t.text))?.text ?? null,
    removed: diff?.find((t) => /^[−-]\d/.test(t.text))?.text.replace(/^-/, "−") ?? null,
  };
}

/** What This pane's caption says after the chip's name, for the three rows the UxThisPane board draws. */
const ROW_VERBS: Partial<Record<ChipOpen, string>> = { dirs: "tap to change", branches: "tap to switch", changes: "review the diff" };

/**
 * A chip as a row of This pane (the UxThisPane board): its value, read as the context line reads
 * it ("~/code/project1", "main ↑1", "2 files · +14 −2"), and its caption ("Branch · tap to switch").
 */
export function paneRow(c: ChipItem): { value: string; caption: string } {
  const parts = contextParts([c]);
  const plain = c.full.map((t) => t.text).join(" ");
  const files = c.full[0]?.text ?? "";
  const lines = [parts.added, parts.removed].filter((t) => t !== null).join(" ");
  const value =
    c.id === "cwd"
      ? (parts.folder ?? plain)
      : c.id === "git_branch"
        ? (parts.branch ?? plain)
        : c.id === "git_diff" && /^\d+$/.test(files)
          ? `${files} ${files === "1" ? "file" : "files"}${lines ? ` · ${lines}` : ""}`
          : plain;
  const verb = c.opens ? ROW_VERBS[c.opens] : undefined;
  return { value, caption: verb ? `${c.name} · ${verb}` : c.name };
}
