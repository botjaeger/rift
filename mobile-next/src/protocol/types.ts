// Wire format of the Rift remote gateway, version 2 (docs/remote-protocol.md). Every file in
// crates/rift-remote/fixtures/ decodes with these guards (test/protocol.test.ts).

import { isAddress, MAX_ADDRESSES } from "../pairing";

export const PROTOCOL_VERSION = 2;
/** Noise prologue; both sides mix it in, so a peer speaking another version fails the handshake. */
export const PROLOGUE = "rift-remote/2";

export type BlockState = "running" | "done";

export interface Block {
  id: number;
  command: string;
  state: BlockState;
  exit: number | null;
  duration_ms: number;
  cwd: string | null;
  branch: string | null;
  output: string;
  dropped: number;
  restored: boolean;
}

export interface Pane {
  id: number;
  active: boolean;
  cwd: string | null;
  job: string | null;
  last_command: string | null;
  last_exit: number | null;
  /** The pane's shell when it does not read POSIX quoting (`powershell`, `cmd`) or names paths otherwise than `cwd` (`wsl`); a newer desktop may add more. Absent otherwise. */
  shell?: string;
  /** The desktop's prompt-chip git status (feature `git`); absent outside a repository. */
  git?: PaneGit;
  /**
   * The prompt chips the desktop shows for the pane, in its order (feature `prompt_chips`); absent
   * from a desktop without the feature.
   */
  chips?: PaneChip[];
  /** What the pane's running command waits for (feature `waiting`); absent when nothing waits. */
  waiting?: Waiting;
  /** The running command's start and last line (feature `running`); absent at the prompt. */
  running?: PaneRunning;
  /** How far the pane's shell is; absent when the desktop cannot tell, and from an older one. */
  start?: PaneStart;
  /** The pane's program ended and the pane stayed (feature `restart`); absent while it runs. */
  ended?: PaneEnded;
}

/** A pane that stays without its program. */
export interface PaneEnded {
  /** Its exit code; null when it is not known. */
  exit: number | null;
  /** The computer's session service stopped answering: the shell may still run, and `restart` reconnects to it. */
  lost?: boolean;
}

/** A pane's shell: `starting` until its first prompt, then `ready` (at its prompt while nothing is `running`). */
export interface PaneStart {
  /** The shell's name ("zsh"). */
  shell: string;
  /** A newer desktop may add more. */
  state: "starting" | "ready" | (string & {});
  /** `starting`: seconds since it was started. */
  seconds?: number;
  /** `starting`: the phone's command that runs at the first prompt. */
  queued?: string;
}

/** A shell that ended before its first prompt; its pane is closed as a rule. */
export interface PaneFailed {
  pane: number;
  shell: string;
  exit: number | null;
  /** The last lines it printed. */
  lines: string[];
  /** The phone's command that waited and never ran. */
  queued?: string;
}

/** `failed` bounds (crates/rift-remote/src/lib.rs): shells, lines of each, characters of a line. */
export const MAX_FAILED = 8;
export const MAX_FAILED_LINES = 8;
export const MAX_FAILED_LINE = 200;

/**
 * The colour role of a chip's text, named after the desktop theme's tokens (docs/ui.md, Prompt
 * context). A name this app does not know is drawn as `ui`.
 */
export type ChipTone = "bright" | "ui" | "dim" | "muted" | "success" | "error" | "warning" | "accent" | "magenta" | "indigo";

/** A run of a chip's text in one tone. */
export interface ChipPart {
  text: string;
  tone: ChipTone | (string & {});
}

/** One prompt chip as the desktop renders it (docs/remote-protocol.md, `topology`). */
export interface PaneChip {
  /** `cwd`, `git_branch`, `git_diff`, `user`, `host`, `python`, `php`, `github_pr`, `docker`, `date`, `time12`, `time24`, `elapsed`; a newer desktop may add more. */
  kind: string;
  /** The colour of the chip's glyph. */
  icon: ChipTone | (string & {});
  /** What the desktop draws. */
  full: ChipPart[];
  /** The same, shortened for a narrow row. */
  short: ChipPart[];
  /** Needs a look: a Docker container down or unhealthy. */
  attention?: boolean;
}

/** `chips` bounds (crates/rift-remote/src/lib.rs): chips per pane, parts per text, characters per part. */
export const MAX_PANE_CHIPS = 16;
export const MAX_CHIP_PARTS = 6;
export const MAX_CHIP_TEXT = 200;

/** A pane's running command: when it started (Unix seconds, the desktop's clock) and its last line. */
export interface PaneRunning {
  started: number | null;
  line: string;
  /** A coding agent's name for its session ("Code changes overview"); absent for other programs. */
  title?: string;
  /** A coding agent waits at its own prompt: it runs, but is not working. */
  idle?: boolean;
  /** The desktop identifies the program as a coding agent (Claude Code, Codex), title or not. */
  agent?: boolean;
}
/** Characters of `running.line`. */
export const MAX_RUNNING_LINE = 200;

/**
 * A pane waiting for the user (docs/remote-protocol.md, `topology`): a password read without
 * echo, a coding agent's menu (`choice`), or an unread "needs your input" (`input`).
 */
export interface Waiting {
  kind: "password" | "choice" | "input";
  prompt: string;
  /** A `choice`'s entries without their numbers. */
  choices: string[];
  /** The entry under the menu's selector. */
  selected: number;
  /** Entries are numbered: digit n picks entry n; otherwise arrows from `selected`, then Enter. */
  numbered: boolean;
  /** Screen lines above the question (never for a password). */
  context: string[];
}

/** `waiting` bounds: prompt characters, choices and characters per choice, context lines. */
export const MAX_WAITING_PROMPT = 300;
export const MAX_WAITING_CHOICES = 9;
export const MAX_WAITING_CHOICE = 200;
export const MAX_WAITING_CONTEXT = 12;

/** A pane's git status (docs/remote-protocol.md, `topology`). */
export interface PaneGit {
  /** The branch, or a short commit id when detached. */
  branch: string;
  ahead: number;
  behind: number;
  dirty: boolean;
  /** Uncommitted diff against HEAD: files changed, lines added and removed. */
  files: number;
  added: number;
  removed: number;
}

export interface Tab {
  index: number;
  title: string;
  active: boolean;
  /** Pinned on the computer's tab bar; absent when not (and from desktops before 0.26). */
  pinned?: boolean;
  panes: Pane[];
}

export interface Window {
  pid: number;
  /**
   * The shells the gateway keeps while no Rift window is open (feature `start`; `pid` 0): Rift shows
   * them as tabs when it opens.
   */
  background?: boolean;
  tabs: Tab[];
}

export type ErrorCode =
  "auth" | "version" | "bad_request" | "busy" | "forbidden" | "no_pane" | "no_block" | "no_file" | "too_large" | "rate";

export type Permission = "operate" | "view";

/** What a gateway serves beyond Phase 2 (`welcome.features`; absent: none). */
export type Feature =
  | "screen"
  | "text"
  | "fit"
  | "tall"
  // who has a pane's full-screen program: it has the size of the phone or window that used it last
  | "owner"
  // an agent's own view at the phone's size, and `say`: a message to the agent
  | "views"
  | "output"
  | "push_failures"
  | "push_ntfy"
  | "git"
  | "notify_off"
  | "chips"
  | "waiting"
  | "complete"
  | "running"
  | "open"
  | "close"
  // a pane whose program ended says so (`ended`), and `restart` starts it again or reconnects to it
  | "restart"
  // what every pane's programs use now: memory and processor
  | "usage"
  // the limits of the computer's AI accounts, and `push` with `ai_limits`
  | "ai-limits"
  | "move"
  | "prompt_chips"
  | "start"
  | "scroll"
  | "upload"
  | "upload_files"
  // `upload` with `hold`, then `attach` or `drop`: an attachment goes ahead of Send
  | "upload_hold"
  | "paste"
  | "mouse"
  | "clipboard"
  | "theme"
  | "history"
  | "stitch"
  // `dirs` with a `path`: the Change folder sheet browses before one cd
  | "dirs_path"
  // `open` with a `cwd`: the new tab or pane starts in the folder the phone names
  | "open_cwd"
  // a second connection carries the browser's requests to the computer's local ports (src/tunnel)
  | "tunnel"
  // a pane's output as a byte stream for a terminal on the phone (docs/remote-protocol.md, Byte stream)
  | "stream";

/** `complete` bounds: line bytes, entries per list, bytes per entry. */
export const MAX_COMPLETE_LINE = 1024;
export const MAX_COMPLETE_ITEMS = 50;
export const MAX_COMPLETE_TEXT = 1024;

/** Chip menu bounds (docs/remote-protocol.md, Prompt chip menus): entries, name length, diff size. */
export const MAX_MENU_ITEMS = 500;
export const MAX_MENU_NAME = 1024;
export const MAX_DIFF_LINES = 2000;
export const MAX_DIFF_LINE_CHARS = 1000;

/** Base keys that take any modifiers or none (docs/remote-protocol.md, `keys`). */
const NAMED_KEYS: ReadonlySet<string> = new Set([
  "esc",
  "tab",
  "enter",
  "backspace",
  "delete",
  "insert",
  "up",
  "down",
  "left",
  "right",
  "home",
  "end",
  "pageup",
  "pagedown",
  ...Array.from({ length: 12 }, (_, i) => `f${i + 1}`),
]);

/**
 * Whether `name` is a key `keys` may carry: optional `ctrl+`, `alt+`, `shift+` (in this order,
 * each at most once), then a named key (esc, tab, enter, backspace, delete, insert, arrows,
 * home, end, pageup, pagedown, f1 … f12), or `a` … `z` / `space` with ctrl and/or alt and
 * without shift (plain letters are `text`).
 */
export function isKeyName(name: string): boolean {
  const m = /^(ctrl\+)?(alt\+)?(shift\+)?([a-z0-9]+)$/.exec(name);
  if (!m) return false;
  const [, ctrl, alt, shift, base] = m;
  if (NAMED_KEYS.has(base!)) return true;
  return (base === "space" || /^[a-z]$/.test(base!)) && (!!ctrl || !!alt) && !shift;
}

export const MAX_KEYS_PER_MESSAGE = 20;
/** UTF-8 bytes of a `run` command (one line, no control characters). */
export const MAX_COMMAND_BYTES = 2048;
/** UTF-8 bytes of a `text` message (one line, no control characters). */
export const MAX_TEXT_BYTES = 1024;
/** Lines one `output` request may ask for. */
export const MAX_OUTPUT_LINES = 500;
/** Lines one `history` answer holds at most (a longer range keeps its end). */
export const MAX_HISTORY_LINES = 200;
/** The largest screen a gateway sends (a larger one is cut to its top-left part). */
export const MAX_SCREEN_COLS = 300;
export const MAX_SCREEN_ROWS = 120;
/** Client messages larger than this close the connection (an `upload` chunk excepted). */
export const MAX_CLIENT_MESSAGE_BYTES = 4096;
/** Lines one `scroll` moves at most (the gateway clamps a larger one). */
export const MAX_SCROLL_LINES = 50;
/** The largest image or file an `upload` carries, in bytes. */
export const MAX_UPLOAD_BYTES = 10 * 1024 * 1024;
/** An `upload`'s `ext`: the extension a file is saved with (feature `upload_files`). */
export const UPLOAD_EXT = /^[a-z0-9]{1,8}$/;
/** Bytes per `upload` chunk: 60 000 characters of base64 (a multiple of 3 bytes, so no chunk splits a quantum). */
export const MAX_UPLOAD_CHUNK = 45_000;
/** The largest `upload` chunk message. */
export const MAX_UPLOAD_MESSAGE_BYTES = 62 * 1024;
/** The largest `paste`, in UTF-8 bytes; its message may be as large as an `upload` chunk's. */
export const MAX_PASTE_BYTES = 48 * 1024;
export const MAX_ID_CHARS = 64;

// Handshake payloads.
export interface GatewayHello {
  v: number;
  host: string;
  os: string;
  version: string;
}
export interface ClientHello {
  v: number;
  name: string;
  platform: string;
  /** The pairing secret (base64url), only on the pairing connection. */
  pair?: string;
  /** `tunnel`: the binary tunnel to the computer's local ports (feature `tunnel`, src/tunnel). */
  role?: "tunnel";
  /**
   * When the connection object was made (epoch ms; the Rust core sets it): of one device's
   * sessions the gateway keeps the newest object's and ends those a reloaded app left behind.
   */
  started?: number;
}

// Client → gateway.
export interface SubscribeMsg {
  t: "subscribe";
  pane: number;
  after: number | null;
}
export interface OlderRequestMsg {
  t: "older";
  pane: number;
  before: number;
}
export interface UnsubscribeMsg {
  t: "unsubscribe";
}
export interface RunMsg {
  t: "run";
  id: string;
  pane: number;
  command: string;
}
export interface KeysMsg {
  t: "keys";
  id: string;
  pane: number;
  keys: string[];
}
export interface ForgetMsg {
  t: "forget";
}
/** What `open` makes (feature `open`): a new tab in the pane's window, or a split of the pane. */
export type OpenKind = "tab" | "pane";
export interface OpenMsg {
  t: "open";
  id: string;
  pane: number;
  kind: OpenKind;
  /** Where the new shell starts (feature `open_cwd`; absolute); absent: where a new pane from `pane` would. */
  cwd?: string;
}
/** What `close` ends (feature `close`): one pane, or the pane's whole tab. */
export type CloseKind = "pane" | "tab";
export interface CloseMsg {
  t: "close";
  id: string;
  pane: number;
  kind: CloseKind;
}
/** Starts the program of a pane with `ended` again in its place, or reconnects to its shell (feature `restart`). */
export interface RestartMsg {
  t: "restart";
  id: string;
  pane: number;
}
/**
 * What `move` reorders (feature `move`): the pane's tab among its window's tabs (`to` counts tabs
 * as `topology` lists them), or the pane among its tab's panes.
 */
export type MoveKind = "tab" | "pane";
export interface MoveMsg {
  t: "move";
  id: string;
  pane: number;
  kind: MoveKind;
  to: number;
}
/** Starts a shell while no Rift window is open (feature `start`); the ack carries the new pane. */
export interface StartMsg {
  t: "start";
  id: string;
}
/**
 * Whether the app is on screen; only to a gateway with `push_ntfy` (a connection starts visible).
 * While not, the computer posts ntfy alerts about the pane this device follows again.
 */
export interface VisibleMsg {
  t: "visible";
  on: boolean;
}
export interface PingMsg {
  t: "ping";
  n: number;
}
/** Alerts while the app is closed: an Expo push token, an ntfy topic URL, both, or neither (stop). */
export interface PushMsg {
  t: "push";
  token: string | null;
  /** `https://<host>[:port]/<topic>`; only to a gateway with `push_ntfy` (others: left out). */
  ntfy?: string | null;
  /** Alert for every command at least this long; null: only for `notify`. */
  long_ms: number | null;
  show_command: boolean;
  /** The `long_ms` alerts only for commands that failed (an exit status other than 0). */
  failures_only: boolean;
  /** Alert when a limit of an AI account is nearly reached; only to a gateway with `ai-limits`, and left out when off. */
  ai_limits?: true;
}
/** Alert when the next command in `pane` finishes ("Notify me"); `off`: stop waiting (feature `notify_off`). */
export interface NotifyMsg {
  t: "notify";
  pane: number;
  off?: true;
}
/** Printable text typed into the program running in the pane (one line, no control characters). */
export interface TextMsg {
  t: "text";
  id: string;
  pane: number;
  text: string;
}
/** Text pasted into the pane's program as one paste (feature `paste`): line breaks and tabs stay. */
export interface PasteMsg {
  t: "paste";
  id: string;
  pane: number;
  text: string;
}
/** A left click at a cell of the pane's screen, 0-based (feature `mouse`), for a program that tracks the mouse. */
export interface MouseMsg {
  t: "mouse";
  id: string;
  pane: number;
  col: number;
  row: number;
}
/**
 * Follows `pane`'s output as a byte stream (feature `stream`; view devices too): `after` is the last
 * stream `seq` the phone applied (the end offset of the bytes it holds), to resume. A new `stream`
 * replaces the old one; `pane` null stops.
 */
export interface StreamMsg {
  t: "stream";
  pane: number | null;
  after?: number | null;
}
/**
 * Sizes the pane's program to the phone's view (feature `fit`, operate only): `cols` x `rows`
 * (the desktop clamps to 20..300 x 5..120), or both null to release. The desktop drops a fit that
 * is not sent again within 30 s. With feature `owner` it only keeps the size, and the pane takes it
 * while this phone has the pane's full-screen program; a release gives that back too.
 */
export interface FitMsg {
  t: "fit";
  id: string;
  pane: number;
  cols: number | null;
  rows: number | null;
}
/**
 * This phone takes the pane's full-screen program (feature `owner`, operate only): the use a key
 * is, with nothing sent to the program. The `owner` of the change answers it, a refusal an `error`.
 */
export interface TakeMsg {
  t: "take";
  pane: number;
}
/**
 * Asks for this phone's view of the pane's coding agent at the phone's size (feature `views`): a
 * `view` answers, and comes again on each change until `unview` or the end of the connection.
 */
export interface AskViewMsg {
  t: "view";
  pane: number;
  cols: number;
  rows: number;
}
/** Closes this phone's view of the pane (feature `views`). */
export interface UnviewMsg {
  t: "unview";
  pane: number;
}
/** Sends one message to the coding agent in the pane (feature `views`, operate only); an `ack` answers. */
export interface SayMsg {
  t: "say";
  id: string;
  pane: number;
  text: string;
}
/**
 * Holds the pane's full-screen program 1000 rows tall (feature `tall`, operate only), its columns
 * kept, so a phone following its byte stream scrolls the document locally; `on` false gives its
 * size back. A lease the desktop drops 8 s after the last `on`; `busy` while its window is in use.
 */
export interface TallMsg {
  t: "tall";
  id: string;
  pane: number;
  on: boolean;
}
/**
 * Scrolls the pane as the desktop's wheel over it would (feature `scroll`): `lines` up (negative:
 * down), at most 50 either way. A view device moves the pane's own view only; a wheel that reaches
 * the program (one that tracks the mouse, or arrows under alternate scroll) is `forbidden` for it.
 */
export interface ScrollMsg {
  t: "scroll";
  id: string;
  pane: number;
  lines: number;
}
/**
 * One chunk of an image, or with `ext` of a file (feature `upload_files`), pasted into the pane's program (feature `upload`, operate only): `size`
 * bytes in all, `data` (standard base64) from byte `offset`, chunks in order. The last chunk is
 * answered with an `ack` once the desktop saved it and pasted its path; the first failing chunk
 * with its error.
 */
export interface UploadMsg {
  t: "upload";
  id: string;
  pane: number;
  size: number;
  offset: number;
  data: string;
  /** A file's extension, the same on every chunk; without it an image, told by its first bytes. */
  ext?: string;
  /** Feature `upload_hold`, the same on every chunk: saved, not pasted; the `ack` names it (`file`). */
  hold?: true;
}
/** Pastes the path of `file`, an upload this phone sent with `hold` (feature `upload_hold`). */
export interface AttachMsg {
  t: "attach";
  id: string;
  pane: number;
  file: string;
}
/** Deletes `file`, an upload this phone sent with `hold` and did not attach (feature `upload_hold`). */
export interface DropMsg {
  t: "drop";
  id: string;
  file: string;
}
export type ScreenMode = "off" | "auto" | "on";
/** What the gateway sends of the subscribed pane's screen. */
export interface ScreenModeMsg {
  t: "screen";
  pane: number;
  mode: ScreenMode;
}
/** Lines `from` … `from + limit - 1` of a block's output. */
export interface OutputRequestMsg {
  t: "output";
  id: string;
  pane: number;
  block: number;
  from: number;
  limit: number;
}
/** Lines `from` … `to - 1` of the pane's numbered lines in numbering `epoch` (feature `history`). */
export interface HistoryRequestMsg {
  t: "history";
  id: string;
  pane: number;
  epoch: number;
  from: number;
  to: number;
}
/**
 * Stitch `rows` more rows of the pane's full-screen program past the page's end in `dir` (feature
 * `stitch`): the computer scrolls the program and answers with `page` messages. `epoch` 0, or one
 * it no longer holds, starts a new page from the screen as it is.
 */
export interface PageAheadMsg {
  t: "page_ahead";
  id: string;
  pane: number;
  epoch: number;
  dir: "up" | "down";
  rows: number;
}
/** Scroll the program so that page row `at` is the first of its area: where the phone's view stopped. */
export interface PageSeekMsg {
  t: "page_seek";
  id: string;
  pane: number;
  epoch: number;
  at: number;
}
/** Most rows one `page_ahead` asks for (the computer's MAX_PAGE_AHEAD). */
export const MAX_PAGE_AHEAD = 500;
/** A prompt chip's menu (feature `chips`): the folder's directories, the branches, the changed files. */
export interface ChipRequestMsg {
  t: "dirs" | "branches" | "changes";
  id: string;
  pane: number;
  /** `dirs` only (feature `dirs_path`): list this absolute folder instead of the pane's. */
  path?: string;
}
/** What a pull request, interpreter, Docker or Time on tab chip opens (feature `prompt_chips`). */
export type ChipDetailKind = "pr" | "python" | "php" | "docker" | "elapsed";
export interface ChipDetailRequestMsg {
  t: "chip";
  id: string;
  pane: number;
  kind: ChipDetailKind;
}
/** What every pane's programs use now (feature `usage`); asked again while the numbers show. */
export interface UsageRequestMsg {
  t: "usage";
  id: string;
}
/** Most `panes` in one `usage` answer (the computer's MAX_USAGE_PANES). */
export const MAX_USAGE_PANES = 1000;
/** The limits of the computer's AI accounts (feature `ai-limits`); asked again while they show. */
export interface AiLimitsRequestMsg {
  t: "ai_limits";
  id: string;
}
/** Most `accounts` in one `ai_limits` answer, and limits of one account (the computer's MAX_AI_ACCOUNTS, MAX_AI_ROWS). */
export const MAX_AI_ACCOUNTS = 100;
export const MAX_AI_ROWS = 20;
/** Restarts the clock of the pane's tab (feature `prompt_chips`, operate only); answered with an `ack`. */
export interface ResetElapsedMsg {
  t: "reset_elapsed";
  id: string;
  pane: number;
}
/** One changed file's diff (`path` and `staged` as `changes` listed it). */
export interface DiffRequestMsg {
  t: "diff";
  id: string;
  pane: number;
  path: string;
  staged: boolean;
}
/** Completions and history for `line` (feature `complete`); `cursor` is a UTF-8 byte offset. */
export interface CompleteRequestMsg {
  t: "complete";
  id: string;
  pane: number;
  line: string;
  cursor: number;
}
export type ClientMsg =
  | CompleteRequestMsg
  | ChipRequestMsg
  | ChipDetailRequestMsg
  | UsageRequestMsg
  | AiLimitsRequestMsg
  | ResetElapsedMsg
  | DiffRequestMsg
  | SubscribeMsg
  | OlderRequestMsg
  | UnsubscribeMsg
  | RunMsg
  | KeysMsg
  | OpenMsg
  | CloseMsg
  | RestartMsg
  | MoveMsg
  | StartMsg
  | ForgetMsg
  | PingMsg
  | VisibleMsg
  | PushMsg
  | NotifyMsg
  | TextMsg
  | PasteMsg
  | MouseMsg
  | StreamMsg
  | FitMsg
  | TakeMsg
  | AskViewMsg
  | UnviewMsg
  | SayMsg
  | TallMsg
  | ScrollMsg
  | UploadMsg
  | AttachMsg
  | DropMsg
  | ScreenModeMsg
  | OutputRequestMsg
  | HistoryRequestMsg
  | PageAheadMsg
  | PageSeekMsg;

// Gateway → client.
export interface WelcomeMsg {
  t: "welcome";
  v: number;
  host: string;
  os: string;
  version: string;
  device: string;
  permission: Permission;
  /** What this gateway serves beyond Phase 2; [] when it leaves the field out. Unknown names are kept. */
  features: string[];
  /** The desktop's theme (feature `theme`); absent from an older computer (or a malformed one, dropped). */
  theme?: Theme;
  /**
   * Where the phone can reach the computer now, `host:port`: it changes networks, and the pairing
   * link's addresses go stale. Absent from an older computer (or a malformed list, dropped).
   */
  addresses?: string[];
}
/**
 * A desktop theme: its name, whether its ground is dark, and its tokens as `rrggbb` / `rrggbbaa`
 * (no `#`), named as the desktop's theme files name them. A computer sends its own (welcome,
 * `theme`); the builtin ones are in themes.data.ts.
 */
export interface Theme {
  name: string;
  dark: boolean;
  bg: string;
  bg_chrome: string;
  surface: string;
  border: string;
  fg: string;
  text_bright: string;
  text_ui: string;
  text_dim: string;
  text_muted: string;
  accent: string;
  success: string;
  error: string;
  warning: string;
  selection: string;
  /** The 16 ANSI colours. */
  ansi: string[];
  /** The terminal cursor's colour; absent from a desktop before it was sent (the cursor is `accent` then). */
  cursor?: string;
}
/** The desktop's theme changed (feature `theme`). */
export interface ThemeMsg {
  t: "theme";
  theme: Theme;
}
export interface TopologyMsg {
  t: "topology";
  windows: Window[];
  /** The shells that did not start a short time ago; absent for none, and from an older desktop. */
  failed?: PaneFailed[];
}
export interface SnapshotMsg {
  t: "snapshot";
  pane: number;
  seq: number;
  blocks: Block[];
  has_older: boolean;
}
export interface UpdateMsg {
  t: "update";
  pane: number;
  seq: number;
  blocks: Block[];
  removed: number[];
}
export interface OlderMsg {
  t: "older";
  pane: number;
  blocks: Block[];
  has_older: boolean;
}
export interface AckMsg {
  t: "ack";
  id: string;
  ok: boolean;
  error?: ErrorCode | (string & {});
  message?: string;
  /** `open`: the new tab's or split's pane. */
  pane?: number;
  /** An `upload` with `hold`: the saved file's name, for `attach`. */
  file?: string;
  /** With `busy`: the computer did not answer. Nothing was carried out, nor will it be (absent from an older one). */
  not_answering?: boolean;
}
export interface DoneMsg {
  t: "done";
  pane: number;
  block: number;
  command: string;
  exit: number | null;
  duration_ms: number;
}
/** What a program copied, with the desktop's `remote_clipboard` on (feature `clipboard`). */
export interface ClipboardMsg {
  t: "clipboard";
  text: string;
}
export interface PongMsg {
  t: "pong";
  n: number;
}
/**
 * The gateway is about to stop (feature `closing`): `quit` when Rift quit on the computer (gone for
 * good), `update` when Rift is updating and restarting (back in about `back_in_s` seconds),
 * `remote_off` when remote access was turned off there (Rift still runs).
 */
export interface ClosingMsg {
  t: "closing";
  reason: "quit" | "update" | "remote_off";
  back_in_s?: number;
}
/**
 * A byte stream of `pane` starts (feature `stream`). `resume` false: reset the terminal to
 * `cols` x `rows`; the repaint follows as binary frames of kind 0, then live bytes from `seq`.
 * `resume` true: keep the terminal; live bytes go on at `seq`. `ambiguous_wide`: the desktop
 * measures East Asian Ambiguous characters two cells wide; the terminal must measure as it says.
 * A change of the setting ends the live bytes: a fresh `stream_start` follows. A desktop from
 * before the field sends none: decoded as false. `scrollback`: the history rows the desktop's
 * pane keeps at most (the native terminal keeps as many); absent from an older desktop.
 */
export interface StreamStartMsg {
  t: "stream_start";
  pane: number;
  seq: number;
  cols: number;
  rows: number;
  resume: boolean;
  ambiguous_wide: boolean;
  scrollback?: number;
}
/** The pane was resized after the stream's bytes up to `seq` (in order between binary frames). */
export interface StreamResizeMsg {
  t: "stream_resize";
  pane: number;
  seq: number;
  cols: number;
  rows: number;
}
/** The stream of `pane` ended: the pane closed, the phone stopped it, or it is not allowed. */
export interface StreamEndMsg {
  t: "stream_end";
  pane: number;
  reason: "gone" | "stopped" | "denied";
}
/**
 * Who has the full-screen program of `pane`, whose stream this phone follows (feature `owner`):
 * `yours` when this phone used it last, false when the computer or another phone did. `none`: the
 * pane shows no full-screen program. After each `stream_start`, and on each change.
 */
export interface OwnerMsg {
  t: "owner";
  pane: number;
  yours: boolean;
  none?: boolean;
}
/**
 * This phone's view of `pane` (feature `views`): stream the id `view`. `feed`: keys go to the pane;
 * `program`: they go to the view. `none` has no id: the pane's own screen is all there is.
 */
export type ViewMsg =
  | { t: "view"; pane: number; view: number; kind: "feed" | "program" }
  | { t: "view"; pane: number; view?: undefined; kind: "none" };
export interface ErrorMsg {
  t: "error";
  code: ErrorCode | (string & {});
  message: string;
}
/** `[text, fg, bg, flags]`: colours `rrggbb` or null (the default), flags 1 bold, 2 italic, 4 underline, 8 dim, 16 strikethrough. */
export type ScreenRun = [text: string, fg: string | null, bg: string | null, flags: number];
/** The subscribed pane's visible screen: every row when `full`, else the rows that changed. */
export interface ScreenMsg {
  t: "screen";
  pane: number;
  cols: number;
  rows: number;
  alt: boolean;
  /** `[row, column]` while the program shows its cursor. */
  cursor: [number, number] | null;
  full: boolean;
  /** The desktop theme's default text and ground colours (`rrggbb`); absent from older desktops. */
  fg?: string;
  bg?: string;
  /** `[row, colour]`: rows beside which the desktop draws a block's 2 px left rule; absent from older desktops. */
  rules?: [number, string][];
  lines: [number, ScreenRun[]][];
  /** A capture the pane's output has moved on from, this long ago; absent from a live frame and from older desktops. */
  age_ms?: number;
  /** Rift's view of a primary screen: where its rows sit among the pane's numbered lines (feature `history`). */
  scrollback?: Scrollback;
}
/**
 * Where a screen sits among its pane's numbered lines: a line keeps its number while the numbering
 * (`epoch`) lasts; the oldest leave (`first` grows), new ones come at the end.
 */
export interface Scrollback {
  epoch: number;
  /** The oldest line still held. */
  first: number;
  /** The number of screen row 0. */
  top: number;
}
/** The answer to `history`: lines from `from` on; another `epoch` than asked: out of date, no lines. */
export interface HistoryMsg {
  t: "history";
  id: string;
  pane: number;
  epoch: number;
  first: number;
  from: number;
  lines: ScreenRun[][];
  /** `[index in lines, colour]`: the lines carrying a block rule. */
  rules?: [number, string][];
}
/**
 * Rows of the pane's stitched page (feature `stitch`): `lines` are page rows `from…` of the
 * scrolling area (`area`: screen rows `[0]..[1]`, columns `[2]..[3]`); the page spans
 * `top..bottom` and the program shows row `at` first. `ends`: its start and end were reached.
 * `state`: `stopped` (a screen could not be joined safely; what came before holds) or `flat`
 * (nothing on the screen scrolls like a document: no page).
 */
export interface PageMsg {
  t: "page";
  pane: number;
  epoch: number;
  area: [number, number, number, number];
  top: number;
  bottom: number;
  at: number;
  from: number;
  lines: ScreenRun[][];
  ends: [boolean, boolean];
  state: "ok" | "stopped" | "flat";
}
/** Most rows one `page` message carries (the computer's PAGE_CHUNK). */
export const PAGE_CHUNK = 200;
/** Screens stopped (mode `auto` and the pane left the alternate screen, or mode `off`). */
export interface ScreenEndMsg {
  t: "screen_end";
  pane: number;
}
/** The answer to an `output` request: lines from `from` on (`from` is the first one it holds). */
export interface OutputMsg {
  t: "output";
  id: string;
  pane: number;
  block: number;
  from: number;
  text: string;
  /** The block's output lines so far. */
  total: number;
}
/** The answer to `dirs`. */
export interface DirsMsg {
  t: "dirs";
  id: string;
  pane: number;
  cwd: string | null;
  parent: boolean;
  dirs: string[];
  more: boolean;
}
/** The answer to `branches`: `current` is the checked-out one (listed first). */
export interface BranchesMsg {
  t: "branches";
  id: string;
  pane: number;
  current: string | null;
  branches: string[];
  more: boolean;
}
export interface ChangedFile {
  path: string;
  /** `M` `A` `D` `R` `C` `T`, `?` untracked, `U` conflicted. */
  status: string;
  added: number;
  removed: number;
  staged: boolean;
}
/** The answer to `changes`; `branch` is null outside a repository. */
export interface ChangesMsg {
  t: "changes";
  id: string;
  pane: number;
  branch: string | null;
  files: ChangedFile[];
  more: boolean;
}
/** `[kind, text]`: `@` hunk header, `" "` context, `+` added, `-` removed. */
export type DiffLine = [kind: "@" | " " | "+" | "-", text: string];
/** The answer to `diff`. */
export interface DiffMsg {
  t: "diff";
  id: string;
  pane: number;
  path: string;
  staged: boolean;
  binary: boolean;
  truncated: boolean;
  lines: DiffLine[];
}
export type CompletionKind = "command" | "subcommand" | "option" | "path" | "history" | "value";
/** One completion: the whole resulting command line. */
export interface Completion {
  text: string;
  kind: CompletionKind;
}
/** A command that ran before; `at` when it finished (Unix seconds), null when unknown. */
export interface HistoryEntry {
  text: string;
  at: number | null;
}
/** The answer to `complete`. */
export interface CompleteMsg {
  t: "complete";
  id: string;
  pane: number;
  items: Completion[];
  history: HistoryEntry[];
  more: boolean;
}
/** An interpreter a `python` / `php` chip menu offers. */
export interface RuntimeVersion {
  version: string;
  /** Where it comes from (`pyenv`, `php@8.3`). */
  source: string;
  /** The one the shell runs now. */
  current: boolean;
  /** The desktop menu's own command to pick it (`rift-use …`). */
  command: string;
}
/** A container of the `docker` chip menu. */
export interface ComposeContainer {
  service: string;
  state: string;
  running: boolean;
  /** `8080→8080` (`/udp` for UDP). */
  ports: string[];
  /** `2 hours`, or the whole status when stopped. */
  uptime: string;
  health: "healthy" | "starting" | "unhealthy" | null;
  /** The desktop menu's own command for the row: follow the service's logs. */
  logs: string;
}
interface ChipAnswer {
  t: "chip";
  id: string;
  pane: number;
  more: boolean;
}
/** The answer to `chip`; `kind` as asked. */
export type ChipMsg =
  | (ChipAnswer & { kind: "pr"; number: number; state: "open" | "draft" | "merged" | "closed"; url: string })
  | (ChipAnswer & { kind: "python" | "php"; current: string | null; versions: RuntimeVersion[] })
  | (ChipAnswer & { kind: "docker"; project: string | null; error: string | null; containers: ComposeContainer[] })
  | (ChipAnswer & { kind: "elapsed"; seconds: number; counting: boolean; line: string });
/** What one pane's shell and everything started in it use. */
export interface PaneUsage {
  pane: number;
  /** Bytes; absent with `elsewhere`. */
  memory?: number;
  /** Percent of one core; absent until the computer has looked twice. */
  cpu?: number;
  /** Its programs run where the computer cannot measure them: over ssh, or in WSL's Linux. */
  elsewhere?: "remote" | "wsl" | (string & {});
}
/** The answer to `usage`: the panes with an open shell. */
export interface UsageMsg {
  t: "usage";
  id: string;
  panes: PaneUsage[];
  more: boolean;
}
/** One limit of an AI account; the computer words every text. */
export interface AiLimit {
  /** "5-hour" */
  name: string;
  /** The used share, 0 to 1 (also where `percent` says what is left). */
  used: number;
  /** The share of the limit's time that is over, 0 to 1; absent with pacing off. */
  pace?: number;
  /** "62% used", "38% left" */
  percent: string;
  /** "resets 11:20", "resets in 1 h 39 min" */
  reset?: string;
  /** "Runs out at 10:50, 2 h 14 min early" */
  runs_out?: string;
  /** 90% or more is used. */
  near: boolean;
}
export interface AiAccount {
  /** "Claude" */
  name: string;
  /** Its address; "" when it is not known. */
  who: string;
  /** "2 min ago": when its limits were read. */
  age?: string;
  rows: AiLimit[];
  /** Why there are no limits, or why they are old. */
  note?: string;
  /** The sign-in has expired: sign in again on the computer. */
  sign_in?: boolean;
}
/** The answer to `ai_limits`, in the computer's order. */
export interface AiLimitsMsg {
  t: "ai_limits";
  id: string;
  accounts: AiAccount[];
}
/** A limit of an AI account is nearly reached: sent once for each limit until it resets. */
export interface AiLimitAlertMsg {
  t: "ai_limit_alert";
  title: string;
  text: string;
}
export type ChipAnswerMsg = DirsMsg | BranchesMsg | ChangesMsg | ChipMsg | DiffMsg | CompleteMsg | HistoryMsg | UsageMsg | AiLimitsMsg;
export type ServerMsg =
  | ChipAnswerMsg
  | WelcomeMsg
  | TopologyMsg
  | SnapshotMsg
  | UpdateMsg
  | OlderMsg
  | AckMsg
  | DoneMsg
  | AiLimitAlertMsg
  | PongMsg
  | ClipboardMsg
  | ThemeMsg
  | ClosingMsg
  | ErrorMsg
  | ScreenMsg
  | ScreenEndMsg
  | OutputMsg
  | StreamStartMsg
  | StreamResizeMsg
  | StreamEndMsg
  | OwnerMsg
  | ViewMsg
  | PageMsg;

type Obj = Record<string, unknown>;

const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);
const isUint = (v: unknown): v is number => typeof v === "number" && Number.isSafeInteger(v) && v >= 0;
const isInt = (v: unknown): v is number => typeof v === "number" && Number.isSafeInteger(v);
const isStr = (v: unknown): v is string => typeof v === "string";
const isBool = (v: unknown): v is boolean => typeof v === "boolean";
const orNull =
  <T>(g: (v: unknown) => v is T) =>
  (v: unknown): v is T | null =>
    v === null || g(v);
const arrayOf =
  <T>(g: (v: unknown) => v is T) =>
  (v: unknown): v is T[] =>
    Array.isArray(v) && v.every(g);

const isPaneUsage = (v: unknown): v is PaneUsage =>
  isObj(v) &&
  isUint(v.pane) &&
  (v.memory === undefined || isUint(v.memory)) &&
  (v.cpu === undefined || isUint(v.cpu)) &&
  (v.elsewhere === undefined || isStr(v.elsewhere)) &&
  // numbers, or why there are none
  (v.memory !== undefined) !== (v.elsewhere !== undefined);

const optional = (v: unknown, g: (v: unknown) => boolean) => v === undefined || g(v);
const isShare = (v: unknown): v is number => typeof v === "number" && v >= 0 && v <= 1;
const isAiLimit = (v: unknown): v is AiLimit =>
  isObj(v) && isStr(v.name) && isShare(v.used) && optional(v.pace, isShare) && isStr(v.percent) && optional(v.reset, isStr) && optional(v.runs_out, isStr) && isBool(v.near);
const isAiAccount = (v: unknown): v is AiAccount =>
  isObj(v) &&
  isStr(v.name) &&
  isStr(v.who) &&
  optional(v.age, isStr) &&
  Array.isArray(v.rows) &&
  v.rows.length <= MAX_AI_ROWS &&
  v.rows.every(isAiLimit) &&
  optional(v.note, isStr) &&
  optional(v.sign_in, isBool);

const isStrOrNull = orNull(isStr);
const isIntOrNull = orNull(isInt);
const isOptStr = (v: unknown) => v === undefined || isStr(v);

/** Longest theme name kept. */
export const MAX_THEME_NAME = 64;
const THEME_TOKENS = [
  "bg",
  "bg_chrome",
  "surface",
  "border",
  "fg",
  "text_bright",
  "text_ui",
  "text_dim",
  "text_muted",
  "accent",
  "success",
  "error",
  "warning",
  "selection",
] as const;
const isWireColor = (v: unknown) => isStr(v) && /^[0-9a-fA-F]{6}([0-9a-fA-F]{2})?$/.test(v);

/** A well-formed theme: a short name, every token a colour, 16 ANSI colours. */
export function isTheme(v: unknown): v is Theme {
  return (
    isObj(v) &&
    isStr(v.name) &&
    v.name.length > 0 &&
    v.name.length <= MAX_THEME_NAME &&
    isBool(v.dark) &&
    THEME_TOKENS.every((k) => isWireColor(v[k])) &&
    Array.isArray(v.ansi) &&
    v.ansi.length === 16 &&
    v.ansi.every(isWireColor) &&
    (v.cursor === undefined || isWireColor(v.cursor))
  );
}

export function isBlock(v: unknown): v is Block {
  return (
    isObj(v) &&
    isUint(v.id) &&
    isStr(v.command) &&
    (v.state === "running" || v.state === "done") &&
    isIntOrNull(v.exit) &&
    isUint(v.duration_ms) &&
    isStrOrNull(v.cwd) &&
    isStrOrNull(v.branch) &&
    isStr(v.output) &&
    isUint(v.dropped) &&
    isBool(v.restored)
  );
}

export function isPaneGit(v: unknown): v is PaneGit {
  return (
    isObj(v) &&
    isStr(v.branch) &&
    isUint(v.ahead) &&
    isUint(v.behind) &&
    isBool(v.dirty) &&
    isUint(v.files) &&
    isUint(v.added) &&
    isUint(v.removed)
  );
}

const isParts = (v: unknown): v is ChipPart[] =>
  Array.isArray(v) && v.length <= MAX_CHIP_PARTS && v.every((p) => isObj(p) && lineWithin(MAX_CHIP_TEXT)(p.text) && isStr(p.tone));

/** A pane's `chips` within the wire bounds; kinds and tones this app does not know pass (a newer desktop). */
export function isPaneChips(v: unknown): v is PaneChip[] {
  return (
    Array.isArray(v) &&
    v.length <= MAX_PANE_CHIPS &&
    v.every(
      (c) =>
        isObj(c) && isStr(c.kind) && isStr(c.icon) && isParts(c.full) && isParts(c.short) && (c.attention === undefined || isBool(c.attention)),
    )
  );
}

/** An absolute path on the computer: `/…`, or a Windows drive's (`C:/…`, as its shells report it). */
export const isAbsolute = (path: string): boolean => /^(?:\/|[A-Za-z]:[\\/])/.test(path);

function isPane(v: unknown): v is Pane {
  return (
    isObj(v) &&
    isUint(v.id) &&
    isBool(v.active) &&
    isStrOrNull(v.cwd) &&
    isStrOrNull(v.job) &&
    isStrOrNull(v.last_command) &&
    isIntOrNull(v.last_exit) &&
    (v.shell === undefined || isStr(v.shell)) &&
    (v.git === undefined || isPaneGit(v.git)) &&
    (v.chips === undefined || isPaneChips(v.chips)) &&
    (v.waiting === undefined || isWaiting(v.waiting)) &&
    (v.running === undefined ||
      (isObj(v.running) &&
        (v.running.started === null || isUint(v.running.started)) &&
        lineWithin(MAX_RUNNING_LINE)(v.running.line) &&
        (v.running.title === undefined || lineWithin(MAX_RUNNING_LINE)(v.running.title)) &&
        (v.running.idle === undefined || isBool(v.running.idle)) &&
        (v.running.agent === undefined || isBool(v.running.agent)))) &&
    (v.start === undefined || isPaneStart(v.start)) &&
    (v.ended === undefined || (isObj(v.ended) && isIntOrNull(v.ended.exit) && (v.ended.lost === undefined || isBool(v.ended.lost))))
  );
}

function isPaneStart(v: unknown): v is PaneStart {
  return (
    isObj(v) &&
    isStr(v.shell) &&
    isStr(v.state) &&
    (v.seconds === undefined || isUint(v.seconds)) &&
    (v.queued === undefined || isStr(v.queued))
  );
}

function isPaneFailed(v: unknown): v is PaneFailed {
  return (
    isObj(v) &&
    isUint(v.pane) &&
    isStr(v.shell) &&
    isIntOrNull(v.exit) &&
    Array.isArray(v.lines) &&
    v.lines.length <= MAX_FAILED_LINES &&
    v.lines.every(lineWithin(MAX_FAILED_LINE)) &&
    (v.queued === undefined || isStr(v.queued))
  );
}

const lineWithin = (max: number) => (v: unknown): v is string => isStr(v) && [...v].length <= max && !/[\n\r]/.test(v);

/** A pane's `waiting` within the wire bounds; a password never carries choices or context. */
export function isWaiting(v: unknown): v is Waiting {
  if (!isObj(v)) return false;
  if (v.kind !== "password" && v.kind !== "choice" && v.kind !== "input") return false;
  if (!lineWithin(MAX_WAITING_PROMPT)(v.prompt)) return false;
  if (!(Array.isArray(v.choices) && v.choices.length <= MAX_WAITING_CHOICES && v.choices.every(lineWithin(MAX_WAITING_CHOICE))))
    return false;
  if (!(Array.isArray(v.context) && v.context.length <= MAX_WAITING_CONTEXT && v.context.every(lineWithin(MAX_WAITING_CHOICE))))
    return false;
  if (!isUint(v.selected) || !isBool(v.numbered)) return false;
  if (v.kind === "choice") return v.choices.length >= 1 && v.selected < v.choices.length;
  return v.choices.length === 0 && v.context.length === 0;
}

const isCompletion = (v: unknown): v is Completion =>
  isObj(v) &&
  isStr(v.text) &&
  utf8Length(v.text) <= MAX_COMPLETE_TEXT &&
  !/[\n\r]/.test(v.text) &&
  (v.kind === "command" || v.kind === "subcommand" || v.kind === "option" || v.kind === "path" || v.kind === "history" || v.kind === "value");

const isHistoryEntry = (v: unknown): v is HistoryEntry =>
  isObj(v) && isStr(v.text) && utf8Length(v.text) <= MAX_COMPLETE_TEXT && !/[\n\r]/.test(v.text) && (v.at === null || isUint(v.at));

function isTab(v: unknown): v is Tab {
  return isObj(v) && isUint(v.index) && isStr(v.title) && isBool(v.active) && (v.pinned === undefined || isBool(v.pinned)) && arrayOf(isPane)(v.panes);
}

function isWindow(v: unknown): v is Window {
  return (
    isObj(v) &&
    isUint(v.pid) &&
    (v.background === undefined || typeof v.background === "boolean") &&
    arrayOf(isTab)(v.tabs)
  );
}

const isBlocks = arrayOf(isBlock);

const isColor = (v: unknown) => v === null || (isStr(v) && /^[0-9a-f]{6}$/.test(v));

function isRun(v: unknown): v is ScreenRun {
  return Array.isArray(v) && v.length === 4 && isStr(v[0]) && isColor(v[1]) && isColor(v[2]) && isUint(v[3]);
}

/** Characters (code points) in a row's runs, stopping once past `max`. */
function rowChars(runs: ScreenRun[], max: number): number {
  let n = 0;
  for (const run of runs) {
    for (const _ of run[0]) if (++n > max) return n;
  }
  return n;
}

/** A screen's place among its pane's numbered lines: its first row at or past the oldest held. */
function isScrollback(v: unknown): v is Scrollback {
  return isObj(v) && isUint(v.epoch) && isUint(v.first) && isUint(v.top) && v.top >= v.first;
}

/**
 * A `page` inside its bounds: at most PAGE_CHUNK rows, each no longer than a screen row may be; an
 * area inside the largest screen; the rows inside the page's span, and the program's row too.
 */
function isPage(m: Obj): boolean {
  if (!(isUint(m.pane) && isUint(m.epoch) && isInt(m.top) && isInt(m.bottom) && isInt(m.at) && isInt(m.from))) return false;
  if (!(m.top <= m.bottom && m.from >= m.top && m.at >= m.top && m.at <= m.bottom)) return false;
  if (!(Array.isArray(m.area) && m.area.length === 4 && m.area.every(isUint))) return false;
  const [r0, r1, c0, c1] = m.area as [number, number, number, number];
  if (!(r0 <= r1 && r1 <= MAX_SCREEN_ROWS && c0 <= c1 && c1 <= MAX_SCREEN_COLS)) return false;
  if (!(Array.isArray(m.ends) && m.ends.length === 2 && m.ends.every(isBool))) return false;
  if (!(m.state === "ok" || m.state === "stopped" || m.state === "flat")) return false;
  if (!(Array.isArray(m.lines) && m.lines.length <= PAGE_CHUNK && m.from + m.lines.length <= m.bottom)) return false;
  const max = MAX_SCREEN_COLS * 2;
  return m.lines.every((l) => arrayOf(isRun)(l) && rowChars(l as ScreenRun[], max) <= max);
}

/**
 * A `history` answer inside its bounds: at most MAX_HISTORY_LINES lines, each no longer than a
 * screen row may be (two characters per column of the widest screen), rules on its own lines.
 */
function isHistory(m: Obj): boolean {
  if (!(isStr(m.id) && isUint(m.pane) && isUint(m.epoch) && isUint(m.first) && isUint(m.from))) return false;
  if (!(Array.isArray(m.lines) && m.lines.length <= MAX_HISTORY_LINES)) return false;
  const n = m.lines.length;
  const max = MAX_SCREEN_COLS * 2;
  if (!m.lines.every((l) => arrayOf(isRun)(l) && rowChars(l as ScreenRun[], max) <= max)) return false;
  return (
    m.rules === undefined ||
    (Array.isArray(m.rules) &&
      m.rules.every((r) => Array.isArray(r) && r.length === 2 && isUint(r[0]) && r[0] < n && isStr(r[1]) && /^[0-9a-f]{6}$/.test(r[1])))
  );
}

/**
 * A screen inside its own bounds: the cursor on the screen, and no row with more than two
 * characters per column (a wide character is one character in two columns; combining marks
 * add some), so a hostile gateway cannot make one row arbitrarily long.
 */
function isScreen(m: Obj): boolean {
  if (!(isUint(m.pane) && isUint(m.cols) && isUint(m.rows) && isBool(m.alt) && isBool(m.full))) return false;
  const rows = m.rows as number;
  const cols = m.cols as number;
  if (cols > MAX_SCREEN_COLS || rows > MAX_SCREEN_ROWS) return false;
  const c = m.cursor;
  if (c !== null && !(Array.isArray(c) && c.length === 2 && isUint(c[0]) && isUint(c[1]) && c[0] < rows && c[1] < cols))
    return false;
  const colour = (v: unknown) => isStr(v) && /^[0-9a-f]{6}$/.test(v);
  if (m.fg !== undefined && !colour(m.fg)) return false;
  if (m.bg !== undefined && !colour(m.bg)) return false;
  if (m.age_ms !== undefined && !isUint(m.age_ms)) return false;
  if (m.scrollback !== undefined && !isScrollback(m.scrollback)) return false;
  if (
    m.rules !== undefined &&
    !(
      Array.isArray(m.rules) &&
      m.rules.length <= rows &&
      m.rules.every((r) => Array.isArray(r) && r.length === 2 && isUint(r[0]) && r[0] < rows && colour(r[1]))
    )
  )
    return false;
  return (
    Array.isArray(m.lines) &&
    m.lines.every(
      (l) =>
        Array.isArray(l) &&
        l.length === 2 &&
        isUint(l[0]) &&
        (l[0] as number) < rows &&
        arrayOf(isRun)(l[1]) &&
        rowChars(l[1] as ScreenRun[], cols * 2) <= cols * 2,
    )
  );
}

/**
 * Validates one gateway message (already JSON-parsed). Returns null for a malformed object and
 * for an unknown `t` (the client ignores types it does not know, for forward compatibility).
 */
export function decodeServer(json: unknown): ServerMsg | null {
  if (!isObj(json)) return null;
  const m = json;
  switch (m.t) {
    case "welcome": {
      if (
        !(
          isUint(m.v) &&
          isStr(m.host) &&
          isStr(m.os) &&
          isStr(m.version) &&
          isStr(m.device) &&
          (m.permission === "operate" || m.permission === "view") &&
          (m.features === undefined || arrayOf(isStr)(m.features))
        )
      )
        return null;
      // a malformed theme or address list is left out: the welcome itself still counts
      const { theme, addresses, ...rest } = m;
      const goodAddresses =
        Array.isArray(addresses) && addresses.length > 0 && addresses.length <= MAX_ADDRESSES && addresses.every((a) => isStr(a) && isAddress(a));
      return {
        ...rest,
        features: m.features ?? [],
        ...(isTheme(theme) ? { theme } : {}),
        ...(goodAddresses ? { addresses } : {}),
      } as unknown as WelcomeMsg;
    }
    case "topology":
      return arrayOf(isWindow)(m.windows) &&
        (m.failed === undefined || (arrayOf(isPaneFailed)(m.failed) && m.failed.length <= MAX_FAILED))
        ? (m as unknown as TopologyMsg)
        : null;
    case "snapshot":
      return isUint(m.pane) && isUint(m.seq) && isBlocks(m.blocks) && isBool(m.has_older)
        ? (m as unknown as SnapshotMsg)
        : null;
    case "update":
      return isUint(m.pane) && isUint(m.seq) && isBlocks(m.blocks) && arrayOf(isUint)(m.removed)
        ? (m as unknown as UpdateMsg)
        : null;
    case "older":
      return isUint(m.pane) && isBlocks(m.blocks) && isBool(m.has_older) ? (m as unknown as OlderMsg) : null;
    case "ack":
      return isStr(m.id) && isBool(m.ok) && isOptStr(m.error) && isOptStr(m.message) && (m.pane === undefined || isUint(m.pane)) && isOptStr(m.file) && (m.not_answering === undefined || isBool(m.not_answering)) && (m.ok || isStr(m.error))
        ? (m as unknown as AckMsg)
        : null;
    case "done":
      return isUint(m.pane) && isUint(m.block) && isStr(m.command) && isIntOrNull(m.exit) && isUint(m.duration_ms)
        ? (m as unknown as DoneMsg)
        : null;
    case "pong":
      return isUint(m.n) ? (m as unknown as PongMsg) : null;
    case "clipboard":
      return isStr(m.text) ? (m as unknown as ClipboardMsg) : null;
    case "theme":
      return isTheme(m.theme) ? (m as unknown as ThemeMsg) : null;
    case "closing":
      return (m.reason === "quit" || m.reason === "update" || m.reason === "remote_off") && (m.back_in_s === undefined || isUint(m.back_in_s))
        ? (m as unknown as ClosingMsg)
        : null;
    case "error":
      return isStr(m.code) && isStr(m.message) ? (m as unknown as ErrorMsg) : null;
    case "screen":
      return isScreen(m) ? (m as unknown as ScreenMsg) : null;
    case "screen_end":
      return isUint(m.pane) ? (m as unknown as ScreenEndMsg) : null;
    case "stream_start":
      return isUint(m.pane) &&
        isUint(m.seq) &&
        isUint(m.cols) &&
        isUint(m.rows) &&
        isBool(m.resume) &&
        (m.ambiguous_wide === undefined || isBool(m.ambiguous_wide)) &&
        (m.scrollback === undefined || isUint(m.scrollback))
        ? ({ ...m, ambiguous_wide: m.ambiguous_wide === true } as unknown as StreamStartMsg)
        : null;
    case "stream_resize":
      return isUint(m.pane) && isUint(m.seq) && isUint(m.cols) && isUint(m.rows) ? (m as unknown as StreamResizeMsg) : null;
    case "stream_end":
      return isUint(m.pane) && (m.reason === "gone" || m.reason === "stopped" || m.reason === "denied")
        ? (m as unknown as StreamEndMsg)
        : null;
    case "owner":
      return isUint(m.pane) && isBool(m.yours) && (m.none === undefined || isBool(m.none)) ? (m as unknown as OwnerMsg) : null;
    case "view":
      return isUint(m.pane) &&
        (m.kind === "none" ? m.view === undefined : (m.kind === "feed" || m.kind === "program") && isUint(m.view))
        ? (m as unknown as ViewMsg)
        : null;
    case "output":
      return isStr(m.id) && isUint(m.pane) && isUint(m.block) && isUint(m.from) && isStr(m.text) && isUint(m.total)
        ? (m as unknown as OutputMsg)
        : null;
    case "history":
      return isHistory(m) ? (m as unknown as HistoryMsg) : null;
    case "page":
      return isPage(m) ? (m as unknown as PageMsg) : null;
    case "dirs":
      return isStr(m.id) &&
        isUint(m.pane) &&
        (m.cwd === null || isName(m.cwd)) &&
        isBool(m.parent) &&
        isNames(m.dirs) &&
        isBool(m.more)
        ? (m as unknown as DirsMsg)
        : null;
    case "branches":
      return isStr(m.id) &&
        isUint(m.pane) &&
        (m.current === null || isName(m.current)) &&
        isNames(m.branches) &&
        isBool(m.more)
        ? (m as unknown as BranchesMsg)
        : null;
    case "changes":
      return isStr(m.id) &&
        isUint(m.pane) &&
        (m.branch === null || isName(m.branch)) &&
        Array.isArray(m.files) &&
        m.files.length <= MAX_MENU_ITEMS &&
        m.files.every(isChangedFile) &&
        isBool(m.more)
        ? (m as unknown as ChangesMsg)
        : null;
    case "usage":
      return isStr(m.id) && Array.isArray(m.panes) && m.panes.length <= MAX_USAGE_PANES && m.panes.every(isPaneUsage) && isBool(m.more)
        ? (m as unknown as UsageMsg)
        : null;
    case "ai_limits":
      return isStr(m.id) && Array.isArray(m.accounts) && m.accounts.length <= MAX_AI_ACCOUNTS && m.accounts.every(isAiAccount)
        ? (m as unknown as AiLimitsMsg)
        : null;
    case "ai_limit_alert":
      return isStr(m.title) && isStr(m.text) ? (m as unknown as AiLimitAlertMsg) : null;
    case "chip":
      return isStr(m.id) && isUint(m.pane) && isBool(m.more) && isChipDetail(m) ? (m as unknown as ChipMsg) : null;
    case "complete":
      return isStr(m.id) &&
        isUint(m.pane) &&
        Array.isArray(m.items) &&
        m.items.length <= MAX_COMPLETE_ITEMS &&
        m.items.every(isCompletion) &&
        Array.isArray(m.history) &&
        m.history.length <= MAX_COMPLETE_ITEMS &&
        m.history.every(isHistoryEntry) &&
        isBool(m.more)
        ? (m as unknown as CompleteMsg)
        : null;
    case "diff":
      return isStr(m.id) &&
        isUint(m.pane) &&
        isName(m.path) &&
        isBool(m.staged) &&
        isBool(m.binary) &&
        isBool(m.truncated) &&
        Array.isArray(m.lines) &&
        m.lines.length <= MAX_DIFF_LINES &&
        m.lines.every(isDiffLine)
        ? (m as unknown as DiffMsg)
        : null;
    default:
      return null;
  }
}

const isRuntimeVersion = (v: unknown): v is RuntimeVersion =>
  isObj(v) && isName(v.version) && isStr(v.source) && v.source.length <= MAX_MENU_NAME && isBool(v.current) && isName(v.command);

const isContainer = (v: unknown): v is ComposeContainer =>
  isObj(v) &&
  isName(v.service) &&
  isStr(v.state) &&
  isBool(v.running) &&
  arrayOf(isName)(v.ports) &&
  isStr(v.uptime) &&
  v.uptime.length <= MAX_MENU_NAME &&
  (v.health === null || v.health === "healthy" || v.health === "starting" || v.health === "unhealthy") &&
  isName(v.logs);

/** The kind-specific fields of a `chip` answer. */
function isChipDetail(m: Obj): boolean {
  switch (m.kind) {
    case "pr":
      return isUint(m.number) && (m.state === "open" || m.state === "draft" || m.state === "merged" || m.state === "closed") && isName(m.url);
    case "python":
    case "php":
      return (
        (m.current === null || isName(m.current)) &&
        Array.isArray(m.versions) &&
        m.versions.length <= MAX_MENU_ITEMS &&
        m.versions.every(isRuntimeVersion)
      );
    case "docker":
      return (
        (m.project === null || isName(m.project)) &&
        (m.error === null || (isStr(m.error) && m.error.length <= MAX_MENU_NAME)) &&
        Array.isArray(m.containers) &&
        m.containers.length <= MAX_MENU_ITEMS &&
        m.containers.every(isContainer)
      );
    case "elapsed":
      return isUint(m.seconds) && isBool(m.counting) && isStr(m.line) && m.line.length <= MAX_MENU_NAME && !/[\n\r]/.test(m.line);
    default:
      return false;
  }
}

/** A name or path from a chip menu: within the wire bound, one line. */
const isName = (v: unknown): v is string => isStr(v) && v.length > 0 && v.length <= MAX_MENU_NAME && !/[\n\r]/.test(v);
const isNames = (v: unknown): v is string[] => Array.isArray(v) && v.length <= MAX_MENU_ITEMS && v.every(isName);

function isChangedFile(v: unknown): v is ChangedFile {
  return (
    isObj(v) &&
    isName(v.path) &&
    isStr(v.status) &&
    /^[MADRCTU?]$/.test(v.status) &&
    isUint(v.added) &&
    isUint(v.removed) &&
    isBool(v.staged)
  );
}

function isDiffLine(v: unknown): v is DiffLine {
  return (
    Array.isArray(v) &&
    v.length === 2 &&
    (v[0] === "@" || v[0] === " " || v[0] === "+" || v[0] === "-") &&
    isStr(v[1]) &&
    v[1].length <= MAX_DIFF_LINE_CHARS
  );
}

/** Parses one decoded JSON message; null when it is not JSON or not a known, well-formed message. */
export function parseServerFrame(text: string): ServerMsg | null {
  try {
    return decodeServer(JSON.parse(text));
  } catch {
    return null;
  }
}

const isId = (v: unknown): v is string => isStr(v) && v.length > 0 && v.length <= MAX_ID_CHARS;

/** Shape check for messages this app sends; the tests run it over the client fixtures. */
export function isClientMsg(v: unknown): v is ClientMsg {
  if (!isObj(v)) return false;
  switch (v.t) {
    case "subscribe":
      return isUint(v.pane) && (v.after === null || isUint(v.after));
    case "older":
      return isUint(v.pane) && isUint(v.before);
    case "unsubscribe":
      return true;
    case "run":
      return isId(v.id) && isUint(v.pane) && isStr(v.command) && commandProblem(v.command) === null;
    case "keys":
      return (
        isId(v.id) &&
        isUint(v.pane) &&
        Array.isArray(v.keys) &&
        v.keys.length > 0 &&
        v.keys.length <= MAX_KEYS_PER_MESSAGE &&
        v.keys.every((k) => isStr(k) && isKeyName(k))
      );
    case "open":
      return (
        isId(v.id) &&
        isUint(v.pane) &&
        (v.kind === "tab" || v.kind === "pane") &&
        (v.cwd === undefined || (isStr(v.cwd) && isAbsolute(v.cwd) && v.cwd.length <= 1024 && !v.cwd.includes("\0")))
      );
    case "close":
      return isId(v.id) && isUint(v.pane) && (v.kind === "pane" || v.kind === "tab");
    case "restart":
      return isId(v.id) && isUint(v.pane);
    case "move":
      return isId(v.id) && isUint(v.pane) && isUint(v.to) && (v.kind === "tab" || v.kind === "pane");
    case "start":
      return isId(v.id);
    case "forget":
      return true;
    case "visible":
      return typeof v.on === "boolean";
    case "ping":
      return isUint(v.n);
    case "push":
      return (
        (v.token === null || (isStr(v.token) && isPushToken(v.token))) &&
        (v.ntfy === undefined || v.ntfy === null || (isStr(v.ntfy) && isNtfyUrl(v.ntfy))) &&
        (v.long_ms === null || (isUint(v.long_ms) && v.long_ms <= MAX_LONG_MS)) &&
        typeof v.show_command === "boolean" &&
        typeof v.failures_only === "boolean" &&
        (v.ai_limits === undefined || v.ai_limits === true)
      );
    case "notify":
      return isUint(v.pane) && (v.off === undefined || v.off === true);
    case "text":
      return isId(v.id) && isUint(v.pane) && isStr(v.text) && textProblem(v.text) === null;
    case "paste":
      return isId(v.id) && isUint(v.pane) && isStr(v.text) && pasteProblem(v.text) === null;
    case "mouse":
      return isId(v.id) && isUint(v.pane) && isUint(v.col) && isUint(v.row);
    case "stream":
      return (v.pane === null || isUint(v.pane)) && (v.after === undefined || v.after === null || isUint(v.after));
    case "take":
    case "unview":
      return isUint(v.pane);
    case "view":
      return isUint(v.pane) && isUint(v.cols) && isUint(v.rows) && v.cols > 0 && v.rows > 0;
    case "say":
      return isId(v.id) && isUint(v.pane) && isStr(v.text) && pasteProblem(v.text) === null;
    case "tall":
      return isId(v.id) && isUint(v.pane) && typeof v.on === "boolean";
    case "fit":
      return (
        isId(v.id) &&
        isUint(v.pane) &&
        ((v.cols === null && v.rows === null) || (isUint(v.cols) && isUint(v.rows) && v.cols > 0 && v.rows > 0))
      );
    case "screen":
      return isUint(v.pane) && (v.mode === "off" || v.mode === "auto" || v.mode === "on");
    case "scroll":
      return (
        isId(v.id) &&
        isUint(v.pane) &&
        typeof v.lines === "number" &&
        Number.isInteger(v.lines) &&
        v.lines !== 0 &&
        Math.abs(v.lines) <= MAX_SCROLL_LINES
      );
    case "upload":
      return (
        isId(v.id) &&
        isUint(v.pane) &&
        isUint(v.size) &&
        v.size > 0 &&
        v.size <= MAX_UPLOAD_BYTES &&
        isUint(v.offset) &&
        v.offset < v.size &&
        isStr(v.data) &&
        v.data.length > 0 &&
        v.data.length <= (MAX_UPLOAD_CHUNK / 3) * 4 &&
        /^[A-Za-z0-9+/]*={0,2}$/.test(v.data) &&
        (v.ext === undefined || (isStr(v.ext) && UPLOAD_EXT.test(v.ext))) &&
        (v.hold === undefined || v.hold === true)
      );
    case "attach":
      return isId(v.id) && isUint(v.pane) && isStr(v.file);
    case "drop":
      return isId(v.id) && isStr(v.file);
    case "output":
      return (
        isId(v.id) &&
        isUint(v.pane) &&
        isUint(v.block) &&
        isUint(v.from) &&
        isUint(v.limit) &&
        v.limit >= 1 &&
        v.limit <= MAX_OUTPUT_LINES
      );
    case "history":
      return isId(v.id) && isUint(v.pane) && isUint(v.epoch) && isUint(v.from) && isUint(v.to) && v.from < v.to;
    case "page_ahead":
      return (
        isId(v.id) &&
        isUint(v.pane) &&
        isUint(v.epoch) &&
        (v.dir === "up" || v.dir === "down") &&
        isUint(v.rows) &&
        v.rows >= 1 &&
        v.rows <= MAX_PAGE_AHEAD
      );
    case "page_seek":
      return isId(v.id) && isUint(v.pane) && isUint(v.epoch) && isInt(v.at);
    case "dirs":
      return isId(v.id) && isUint(v.pane) && (v.path === undefined || (isStr(v.path) && isAbsolute(v.path) && v.path.length <= 1024));
    case "branches":
    case "changes":
      return isId(v.id) && isUint(v.pane);
    case "complete":
      return (
        isId(v.id) &&
        isUint(v.pane) &&
        isStr(v.line) &&
        utf8Length(v.line) <= MAX_COMPLETE_LINE &&
        isUint(v.cursor) &&
        v.cursor <= utf8Length(v.line)
      );
    case "chip":
      return isId(v.id) && isUint(v.pane) && (v.kind === "pr" || v.kind === "python" || v.kind === "php" || v.kind === "docker" || v.kind === "elapsed");
    case "usage":
    case "ai_limits":
      return isId(v.id);
    case "reset_elapsed":
      return isId(v.id) && isUint(v.pane);
    case "diff":
      return isId(v.id) && isUint(v.pane) && isStr(v.path) && v.path.length > 0 && v.path.length <= MAX_MENU_NAME && typeof v.staged === "boolean";
    default:
      return false;
  }
}

/** Longest `push.long_ms` the gateway accepts (a day). */
export const MAX_LONG_MS = 24 * 3600 * 1000;

/** An Expo push token as the gateway accepts it (`crates/rift-remote/src/push.rs`). */
export function isPushToken(t: string): boolean {
  return t.length <= 200 && /^(ExponentPushToken|ExpoPushToken)\[[A-Za-z0-9_-]+\]$/.test(t);
}

/**
 * An ntfy topic URL as the gateway accepts it (`valid_ntfy` in crates/rift-remote/src/push.rs):
 * `https://<host>[:port]/<topic>`, topic `[A-Za-z0-9_-]{1,64}`, at most 200 characters, no
 * user, query or fragment.
 */
export function isNtfyUrl(u: string): boolean {
  if (u.length > 200) return false;
  const m = /^https:\/\/([A-Za-z0-9.-]+)(?::([0-9]{1,5}))?\/([A-Za-z0-9_-]{1,64})$/.exec(u);
  if (!m) return false;
  const host = m[1]!;
  if (/^[-.]|[-.]$|\.\./.test(host)) return false;
  if (m[2] !== undefined) {
    const port = Number(m[2]);
    if (port < 1 || port > 65535) return false;
  }
  return publicEnough(host.toLowerCase());
}

/**
 * Whether the gateway may post to `host` (`public_enough` in push.rs): never `localhost` /
 * `*.localhost`, nor an IPv4 address that is loopback, 0/8, link-local, broadcast or multicast;
 * a numeric last label (`127.1`, `2130706433`, `0x7f.1`) must be a plain dotted quad. Private LAN
 * and 100.64/10 (Tailscale) addresses stay allowed.
 */
function publicEnough(host: string): boolean {
  if (host === "localhost" || host.endsWith(".localhost")) return false;
  const last = host.slice(host.lastIndexOf(".") + 1);
  if (!/^[0-9]*$/.test(last) && !last.startsWith("0x")) return true;
  const quad = /^(0|[1-9][0-9]{0,2})\.(0|[1-9][0-9]{0,2})\.(0|[1-9][0-9]{0,2})\.(0|[1-9][0-9]{0,2})$/.exec(host);
  if (!quad) return false;
  const [a, b, c, d] = quad.slice(1).map(Number) as [number, number, number, number];
  if ([a, b, c, d].some((o) => o > 255)) return false;
  return !(a === 127 || a === 0 || (a === 169 && b === 254) || (a >= 224 && a <= 239) || (a === 255 && b === 255 && c === 255 && d === 255));
}

/** C0 and C1 control characters and DEL: the gateway refuses them in `run` and `text` (Rust's `char::is_control`). */
// eslint-disable-next-line no-control-regex
export const CONTROL_CHARS = /[\u0000-\u001f\u007f-\u009f]/;

/** Why `command` cannot be sent with `run`, or null when it can. */
export function commandProblem(command: string): "empty" | "too_long" | "control" | null {
  if (command.trim() === "") return "empty";
  if (CONTROL_CHARS.test(command)) return "control";
  if (utf8Length(command) > MAX_COMMAND_BYTES) return "too_long";
  return null;
}

/** Why `text` cannot be sent with `text`, or null when it can. */
export function textProblem(text: string): "empty" | "too_long" | "control" | null {
  if (text === "") return "empty";
  if (CONTROL_CHARS.test(text)) return "control";
  if (utf8Length(text) > MAX_TEXT_BYTES) return "too_long";
  return null;
}

/** Why `text` cannot go as a `paste`, or null when it can: line breaks and tabs are its only control characters. */
export function pasteProblem(text: string): "empty" | "too_long" | "control" | null {
  if (text === "") return "empty";
  if (CONTROL_CHARS.test(text.replace(/[\n\r\t]/g, ""))) return "control";
  if (utf8Length(text) > MAX_PASTE_BYTES) return "too_long";
  return null;
}

export function utf8Length(s: string): number {
  let n = 0;
  for (const ch of s) {
    const cp = ch.codePointAt(0)!;
    n += cp < 0x80 ? 1 : cp < 0x800 ? 2 : cp < 0x10000 ? 3 : 4;
  }
  return n;
}

export function isGatewayHello(v: unknown): v is GatewayHello {
  return isObj(v) && isUint(v.v) && isStr(v.host) && isStr(v.os) && isStr(v.version);
}

export function isClientHello(v: unknown): v is ClientHello {
  return (
    isObj(v) &&
    isUint(v.v) &&
    isStr(v.name) &&
    isStr(v.platform) &&
    isOptStr(v.pair) &&
    (v.role === undefined || v.role === "tunnel") &&
    (v.started === undefined || isUint(v.started))
  );
}
