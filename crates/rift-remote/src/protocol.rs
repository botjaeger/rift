//! Wire types of the remote protocol, version 2 (`docs/remote-protocol.md`).
//!
//! Every message object carries `"t"`. Nullable fields are always present
//! (`null`), as in the fixtures under `crates/rift-remote/fixtures/`; fields
//! a message only sometimes has (`ack.error`, the client hello's `pair`) are
//! left out when absent.

use serde::{Deserialize, Serialize};

/// Protocol version carried by both handshake payloads and `welcome`.
pub const VERSION: u32 = 2;

/// At most this many `welcome` addresses (the app's `MAX_ADDRESSES`).
pub const MAX_WELCOME_ADDRESSES: usize = 16;

/// Handshake message 2 payload (gateway → client).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GatewayHello {
    pub v: u32,
    pub host: String,
    pub os: String,
    pub version: String,
}

/// Handshake message 3 payload (client → gateway).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientHello {
    pub v: u32,
    pub name: String,
    pub platform: String,
    /// A pairing secret (base64url) on the first connection of a device.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pair: Option<String>,
    /// What the connection is for: absent for the app's session, `tunnel`
    /// for the binary tunnel to the computer's local ports (feature
    /// `tunnel`, [`crate::tunnel`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<Role>,
    /// When the app's connection object was made (epoch ms), the same on
    /// each of its reconnects: of one device's sessions the newest object
    /// wins, and an older one (an object a reloaded app left behind, still
    /// connected) is ended. Absent (an older app): only the silent ones
    /// are (`server.rs`, `displace`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started: Option<u64>,
}

/// [`ClientHello::role`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Tunnel,
}

/// What a paired device may do: `view` gets `forbidden` for `run` / `keys`
/// / `text`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    Operate,
    View,
}

impl Permission {
    pub fn as_str(self) -> &'static str {
        match self {
            Permission::Operate => "operate",
            Permission::View => "view",
        }
    }

    pub fn parse(s: &str) -> Option<Permission> {
        match s {
            "operate" => Some(Permission::Operate),
            "view" => Some(Permission::View),
            _ => None,
        }
    }
}

/// Client → gateway. An unknown `"t"` fails to decode (the gateway answers
/// `error` `bad_request`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ClientMsg {
    /// Follow one pane; `after` is the last `seq` the client applied.
    Subscribe {
        pane: u64,
        #[serde(default)]
        after: Option<u64>,
    },
    /// Up to 30 blocks older than block id `before`.
    Older {
        pane: u64,
        before: u64,
    },
    Unsubscribe,
    /// Submit a command line to a pane at its prompt.
    Run {
        id: String,
        pane: u64,
        command: String,
    },
    /// Send keys (names as in [`crate::Key`]) to a pane.
    Keys {
        id: String,
        pane: u64,
        keys: Vec<String>,
    },
    /// Remove this device from the paired devices and close.
    Forget,
    Ping {
        n: u64,
    },
    /// Whether the app is on screen (`push_ntfy` gateways; a new connection
    /// starts visible). While it is not, the pane it follows gets ntfy
    /// alerts again: a backgrounded app keeps its socket for a while but
    /// cannot notify. No reply.
    Visible {
        on: bool,
    },
    /// Where to alert while the app is closed: an Expo push token, an ntfy
    /// topic URL, both, or neither (`null` both: stop). `long_ms`: alert
    /// for every command at least this long (`null`: only for `notify`).
    /// No reply.
    Push {
        token: Option<String>,
        /// `https://<host>[:port]/<topic>` (`push_ntfy` feature; older
        /// clients leave it out).
        #[serde(default)]
        ntfy: Option<String>,
        long_ms: Option<u64>,
        #[serde(default)]
        show_command: bool,
        /// The `long_ms` alerts only for commands that failed.
        #[serde(default)]
        failures_only: bool,
        /// Alert also when a limit of an AI account is nearly reached
        /// (feature `ai-limits`; an app without it leaves it out).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        ai_limits: bool,
    },
    /// Alert when the next command in `pane` finishes, whatever its length
    /// ("Notify me"); with `off` (feature `notify_off`), stop waiting on it.
    /// Needs a `push` registration. No reply.
    Notify {
        pane: u64,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        off: bool,
    },
    /// Type printable text (one line, no control characters) into the
    /// program running in `pane`.
    Text {
        id: String,
        pane: u64,
        text: String,
    },
    /// The phone's size for `pane` (feature `fit`). The desktop remembers it
    /// and applies it only while this phone owns a full-screen program in
    /// the pane (feature `owner`); shell output never changes the pane's
    /// size. `cols` and `rows` both `null`: release, which also gives the
    /// program back to the desktop. Counts only while the client follows
    /// `pane`; the client re-sends it every 10 s (a lease the desktop drops
    /// after 30 s without one).
    Fit {
        id: String,
        pane: u64,
        cols: Option<u16>,
        rows: Option<u16>,
    },
    /// What to send of the subscribed pane's terminal screen.
    Screen {
        pane: u64,
        mode: ScreenMode,
    },
    /// Lines `from` … `from + limit - 1` of a block's output.
    Output {
        id: String,
        pane: u64,
        block: u64,
        from: u64,
        limit: usize,
    },
    /// Lines `from` … `to - 1` of the subscribed pane's numbered lines in
    /// numbering `epoch` (its `screen`'s `scrollback`, feature `history`):
    /// the phone scrolls them itself. At most
    /// [`crate::MAX_HISTORY_LINES`]; a longer range keeps its end.
    History {
        id: String,
        pane: u64,
        epoch: u64,
        from: u64,
        to: u64,
    },
    /// The pane's folder chip menu: its directory's sub-directories
    /// (feature `chips`), or another folder's when `path` names one
    /// (feature `dirs_path`, operate devices only: browsing before a `cd`).
    Dirs {
        id: String,
        pane: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        path: Option<String>,
    },
    /// The pane's branch chip menu: the repository's local branches.
    Branches {
        id: String,
        pane: u64,
    },
    /// The pane's changed-files chip: the code review panel's files.
    Changes {
        id: String,
        pane: u64,
    },
    /// One changed file's diff (`path` and `staged` as `changes` lists it).
    Diff {
        id: String,
        pane: u64,
        path: String,
        staged: bool,
    },
    /// What the desktop's command line completes for `line` with the
    /// cursor at byte `cursor`, and what ran before (feature `complete`).
    Complete {
        id: String,
        pane: u64,
        line: String,
        cursor: usize,
    },
    /// Open a shell next to `pane` (feature `open`): a new tab in its
    /// window, or a new pane split from it. The ack carries the new pane.
    /// `cwd` (feature `open_cwd`; absolute, a folder on the computer) is
    /// where the new shell starts; without it, where a new pane from `pane`
    /// would.
    Open {
        id: String,
        pane: u64,
        kind: OpenKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cwd: Option<String>,
    },
    /// Close `pane` (its shell ends) or its whole tab (feature `close`),
    /// without the desktop's running-command confirmation: the phone asks
    /// its user first.
    Close {
        id: String,
        pane: u64,
        kind: CloseKind,
    },
    /// Start the program of `pane`, which `ended`, again in place, or
    /// reconnect to its shell when only the session service was lost
    /// (feature `restart`). A pane that runs is left as it is. Answered with
    /// `ack`, after the topology.
    Restart {
        id: String,
        pane: u64,
    },
    /// Move the tab holding `pane` (`kind` `tab`) to position `to` among its
    /// window's tabs, or `pane` itself (`kind` `pane`) to position `to`
    /// among its tab's panes, positions counted from 0 as `topology` lists
    /// them (feature `move`). Answered with `ack`.
    Move {
        id: String,
        pane: u64,
        kind: MoveKind,
        to: usize,
    },
    /// What the pane's `kind` chip opens (feature `prompt_chips`): `pr`,
    /// `python`, `php`, `docker` or `elapsed` (the other menus have their own
    /// requests). Answered with `chip`.
    Chip {
        id: String,
        pane: u64,
        kind: crate::MenuKind,
    },
    /// What every pane's programs use now (feature `usage`): memory and
    /// processor. Answered with `usage`; the phone asks again while it shows
    /// the numbers, and nothing is measured otherwise.
    Usage {
        id: String,
    },
    /// The limits of the computer's AI accounts (feature `ai-limits`).
    /// Answered with `ai_limits`.
    AiLimits {
        id: String,
    },
    /// Restart the clock of the tab holding `pane`: the Time on tab card's
    /// Reset (feature `prompt_chips`; operate devices only). Answered with
    /// `ack`.
    ResetElapsed {
        id: String,
        pane: u64,
    },
    /// Start a shell while no Rift window is open (feature `start`, only
    /// where the computer allows it): a tab in the background window, which
    /// Rift shows when it opens. The ack carries the new pane.
    Start {
        id: String,
    },
    /// Scroll `pane` by `lines` (positive: up, toward older output) as the
    /// desktop's mouse wheel over it would (feature `scroll`): wheel reports
    /// to a program that tracks the mouse, arrow keys to a full-screen
    /// program under alternate scroll, else the pane's own view. Clamped to
    /// ±[`crate::MAX_SCROLL_LINES`]. A `view` device may move the view, not
    /// send the program anything.
    Scroll {
        id: String,
        pane: u64,
        lines: i32,
    },
    /// Stitch `rows` more rows of `pane`'s alternate screen past the page's
    /// end in `dir` (feature `stitch`): the gateway scrolls the program and
    /// answers with `page` messages. `epoch` 0, or one the gateway no longer
    /// holds, starts a new page from the screen as it is.
    PageAhead {
        id: String,
        pane: u64,
        epoch: u64,
        dir: PageDir,
        rows: u32,
    },
    /// Scroll the program so that page row `at` is the first row of its
    /// area (feature `stitch`): where the phone's view stopped, so keys and
    /// the screen carry on from there. Answered with a `page` (its `at`
    /// where the program landed).
    PageSeek {
        id: String,
        pane: u64,
        epoch: u64,
        at: i64,
    },
    /// One chunk of an image pasted into the program running in `pane`
    /// (feature `upload`): `size` bytes in all, this chunk's `data`
    /// (standard base64) starting at byte `offset`. Chunks come in order;
    /// the last one is answered with `ack` once the desktop saved the image
    /// and pasted its path, an error at the first chunk that fails.
    Upload {
        id: String,
        pane: u64,
        size: u64,
        offset: u64,
        data: String,
        /// With it (feature `upload_files`): a file of any bytes, saved with
        /// this extension (1 to 8 of `a-z0-9`; the same on every chunk).
        /// Without it: an image, its type told by its first bytes.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ext: Option<String>,
        /// With it (feature `upload_hold`; the same on every chunk): saved
        /// and not pasted. The `ack` names it (`file`) for an `attach`.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        hold: bool,
    },
    /// Paste the path of `file`, an upload this device sent with `hold`,
    /// into the program running in `pane` (feature `upload_hold`).
    Attach {
        id: String,
        pane: u64,
        file: String,
    },
    /// Delete `file`, an upload this device sent with `hold` and did not
    /// attach (feature `upload_hold`).
    Drop {
        id: String,
        file: String,
    },
    /// Text pasted into the program running in `pane` as one paste (feature
    /// `paste`): bracketed when the program asked for that, so its line
    /// breaks submit nothing. Refused when the text has line breaks and the
    /// program takes no bracketed paste.
    Paste {
        id: String,
        pane: u64,
        text: String,
    },
    /// A left click at a cell of `pane`'s screen, 0-based (feature `mouse`):
    /// a press and a release to a program that tracks the mouse; refused for
    /// any other.
    Mouse {
        id: String,
        pane: u64,
        col: u16,
        row: u16,
    },
    /// Follow `pane`'s output as a byte stream (feature `stream`): the
    /// gateway answers [`ServerMsg::StreamStart`], then binary frames. A new
    /// `stream` replaces the old one; `pane` null stops. `after`: the last
    /// stream `seq` the phone applied (the end offset of the bytes it
    /// holds), to resume.
    Stream {
        pane: Option<u64>,
        #[serde(default)]
        after: Option<u64>,
    },
    /// Hold `pane`'s full-screen program [`crate::TALL_ROWS`] rows tall
    /// (feature `tall`, operate only), its columns kept, so the phone
    /// following its byte stream scrolls the program's document locally;
    /// `on` false gives its size back. A lease: the desktop gives it back
    /// [`crate::TALL_LEASE`] after the last `on`, and refuses (`busy`)
    /// unless this phone owns a full-screen program in the pane.
    Tall {
        id: String,
        pane: u64,
        on: bool,
    },
    /// The user takes `pane`'s full-screen program for this phone (feature
    /// `owner`, operate only, limited as `fit`): the same use as a key, with
    /// nothing sent to the program. The answer is the [`ServerMsg::Owner`]
    /// of the change; a refusal is an `error`.
    Take {
        pane: u64,
    },
    /// Show `pane`'s coding agent on this phone at the phone's own size
    /// (feature `views`), `cols` × `rows` clamped as in `fit`. The answer is
    /// a [`ServerMsg::View`], and another one follows each change until
    /// `unview` or the end of the connection: the phone asks again on each
    /// connection, and for a new size. The phone then streams the view's id.
    View {
        pane: u64,
        cols: u16,
        rows: u16,
    },
    /// This phone's view of `pane` closes (feature `views`). No reply.
    Unview {
        pane: u64,
    },
    /// Send `text` to the coding agent in `pane` as one message (feature
    /// `views`, operate only, limited as `paste`). A draft in the agent's
    /// input box stays. The `ack` comes when the message was sent; `busy`
    /// with a message for the user when it was not.
    Say {
        id: String,
        pane: u64,
        text: String,
    },
}

/// What a view of a pane shows ([`ServerMsg::View`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewKind {
    /// The pane has no view now: its own screen is all there is.
    #[default]
    None,
    /// What the agent says and does, painted by the computer. Keys go to
    /// the pane.
    Feed,
    /// The agent's own program again, at the phone's size. Keys go to the
    /// view.
    Program,
}

/// What `open` makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpenKind {
    /// A new tab in the pane's window.
    Tab,
    /// A new pane split from the pane.
    Pane,
}

/// What `close` ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CloseKind {
    /// The pane alone (as ⌘W on the desktop).
    Pane,
    /// The whole tab containing the pane.
    Tab,
}

/// What `move` moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MoveKind {
    /// The tab containing the pane, within its window.
    Tab,
    /// The pane, within its tab.
    Pane,
}

/// One completion of `complete`: the whole resulting command line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Completion {
    pub text: String,
    pub kind: CompletionKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompletionKind {
    Command,
    Subcommand,
    Option,
    Path,
    History,
    Value,
}

/// A command that ran before (`complete`'s `history`); `at` is when it
/// started (Unix seconds), unknown for imported shell history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub text: String,
    pub at: Option<u64>,
}

/// A file of `changes` (the code review panel's list).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangedFile {
    /// Repository-relative, `/`-separated.
    pub path: String,
    /// `M` `A` `D` `R` `C` `T`, `?` untracked, `U` conflicted.
    pub status: String,
    pub added: u64,
    pub removed: u64,
    /// HEAD → index (else index → working tree).
    pub staged: bool,
}

/// One line of a `diff`: `[kind, text]`, kind `@` hunk header, `" "`
/// context, `+` added, `-` removed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffLine(pub String, pub String);

/// Where a styled `screen` sits among its pane's numbered lines (feature
/// `history`). Lines are numbered in the order Rift shows them, and a line
/// keeps its number while the numbering (`epoch`) lasts: the oldest ones
/// leave (scrollback trimmed, `first` grows), new ones come at the end. A
/// change in the middle (a block folded, the width reflowed) starts a new
/// numbering.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scrollback {
    pub epoch: u64,
    /// The oldest line still held.
    pub first: u64,
    /// The number of screen row 0.
    pub top: u64,
}

/// `screen` modes: never, while the pane shows the alternate screen, or
/// always.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScreenMode {
    #[default]
    Off,
    Auto,
    On,
}

/// Which way `page_ahead` stitches: toward the program's start or its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageDir {
    Up,
    Down,
}

/// How a `page` answer ended: all that was asked (or an end of the
/// program) stitched; stopped at a screen that could not be joined safely
/// (`stopped`: what came before still holds); or nothing on the screen
/// scrolls like a document (`flat`: htop, a menu), so there is no page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageState {
    Ok,
    Stopped,
    Flat,
}

/// A run of equally styled cells of a `screen` row; on the wire the array
/// `[text, fg, bg, flags]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "RunArray", into = "RunArray")]
pub struct Run {
    pub text: String,
    /// `"rrggbb"`, or `None` for the default foreground / background.
    pub fg: Option<String>,
    pub bg: Option<String>,
    /// [`Run::BOLD`] | [`Run::ITALIC`] | …
    pub flags: u8,
}

type RunArray = (String, Option<String>, Option<String>, u8);

impl Run {
    pub const BOLD: u8 = 1;
    pub const ITALIC: u8 = 2;
    pub const UNDERLINE: u8 = 4;
    pub const DIM: u8 = 8;
    pub const STRIKE: u8 = 16;

    /// Text in the default style.
    pub fn plain(text: impl Into<String>) -> Run {
        Run {
            text: text.into(),
            fg: None,
            bg: None,
            flags: 0,
        }
    }
}

impl From<RunArray> for Run {
    fn from((text, fg, bg, flags): RunArray) -> Run {
        Run {
            text,
            fg,
            bg,
            flags,
        }
    }
}

impl From<Run> for RunArray {
    fn from(r: Run) -> RunArray {
        (r.text, r.fg, r.bg, r.flags)
    }
}

/// Gateway → client.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ServerMsg {
    Welcome {
        v: u32,
        host: String,
        os: String,
        version: String,
        /// This device's id in the desktop's paired devices.
        device: String,
        permission: Permission,
        /// What the gateway serves beyond Phase 2 (`screen`, `text`,
        /// `output`); none when absent.
        #[serde(default)]
        features: Vec<String>,
        /// The desktop's theme (feature `theme`); absent from older
        /// gateways, whose phones keep their last theme.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        theme: Option<Theme>,
        /// Where the phone can reach the gateway now, `host:port` (at most
        /// [`MAX_WELCOME_ADDRESSES`]): the computer changes networks, the
        /// pairing link's addresses go stale and only the relay is left.
        /// Absent from older gateways and when there is no network.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        addresses: Vec<String>,
    },
    /// The desktop's theme changed (feature `theme`; sent to every
    /// connection).
    Theme {
        theme: Theme,
    },
    Topology {
        windows: Vec<Window>,
        /// Shells that ended before their first prompt a short time ago
        /// (their panes are closed as a rule); absent when there are none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        failed: Vec<PaneFailed>,
    },
    Snapshot {
        pane: u64,
        seq: u64,
        blocks: Vec<Block>,
        has_older: bool,
    },
    Update {
        pane: u64,
        seq: u64,
        blocks: Vec<Block>,
        removed: Vec<u64>,
    },
    Older {
        pane: u64,
        blocks: Vec<Block>,
        has_older: bool,
    },
    /// The answer to `run` / `keys` / `text` / `open` / `close` (and a refused
    /// `output`) with the client's `id`.
    Ack {
        id: String,
        ok: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<ErrorCode>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<String>,
        /// `open`: the new tab's or split's pane.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pane: Option<u64>,
        /// An `upload` with `hold`: the saved file's name, for `attach`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        file: Option<String>,
        /// With `busy`: the computer did not get to the request, or its window
        /// did not answer in time. Nothing was carried out, nor will it be.
        /// Absent when false.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        not_answering: bool,
    },
    /// A pane's command finished (sent to every connection).
    Done {
        pane: u64,
        block: u64,
        command: String,
        exit: Option<i32>,
        duration_ms: u64,
    },
    Pong {
        n: u64,
    },
    /// A program in a pane copied this (OSC 52), with the desktop's
    /// `remote_clipboard` on (feature `clipboard`). `operate` devices only.
    Clipboard {
        text: String,
    },
    Error {
        code: ErrorCode,
        message: String,
    },
    /// The subscribed pane's screen: every row when `full`, else the rows
    /// that changed since the previous one (`[row, runs]`).
    Screen {
        pane: u64,
        cols: u16,
        rows: u16,
        alt: bool,
        /// `[row, column]` while the program shows its cursor.
        cursor: Option<[u16; 2]>,
        full: bool,
        /// The theme's default foreground / background (`"rrggbb"`), which
        /// runs with a `null` fg / bg are drawn in.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fg: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bg: Option<String>,
        /// Every screen row that carries a block rule, `[row, "rrggbb"]`
        /// (always the whole list, also in diff frames).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        rules: Vec<(u16, String)>,
        lines: Vec<(u16, Vec<Run>)>,
        /// A capture the pane's output has moved on from, by this much.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        age_ms: Option<u64>,
        /// Rift's view of a primary screen: where its rows sit among the
        /// pane's numbered lines (feature `history`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        scrollback: Option<Scrollback>,
    },
    /// The answer to `history`: lines from `from` on, one per entry of
    /// `lines` (their rules by index). Another `epoch` than the one asked
    /// for: the asker's numbered lines are out of date (`lines` is empty).
    History {
        id: String,
        pane: u64,
        epoch: u64,
        first: u64,
        from: u64,
        lines: Vec<Vec<Run>>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        rules: Vec<(u16, String)>,
    },
    /// Rows of `pane`'s stitched page (feature `stitch`): `lines` are page
    /// rows `from..from + len` of the scrolling area (`area`: screen rows
    /// `[0]..[1]`, columns `[2]..[3]`); the page spans `top..bottom` and
    /// the program shows row `at` first. `ends`: the program's start and
    /// end were reached (it no longer moved). `state` says why stitching
    /// stopped short of what was asked.
    Page {
        pane: u64,
        epoch: u64,
        area: [u16; 4],
        top: i64,
        bottom: i64,
        at: i64,
        from: i64,
        lines: Vec<Vec<Run>>,
        ends: [bool; 2],
        state: PageState,
    },
    /// Screens of `pane` stopped (left the alternate screen in `auto`, or
    /// `off`).
    ScreenEnd {
        pane: u64,
    },
    /// The answer to `output`: lines from `from` on.
    Output {
        id: String,
        pane: u64,
        block: u64,
        from: u64,
        text: String,
        /// The block's output lines so far.
        total: u64,
    },
    /// The answer to `dirs`.
    Dirs {
        id: String,
        pane: u64,
        cwd: Option<String>,
        parent: bool,
        dirs: Vec<String>,
        /// Some were left out (bounds).
        more: bool,
    },
    /// The answer to `branches`; `current` is the checked-out one.
    Branches {
        id: String,
        pane: u64,
        current: Option<String>,
        branches: Vec<String>,
        more: bool,
    },
    /// The answer to `changes`; `branch` is null outside a repository.
    Changes {
        id: String,
        pane: u64,
        branch: Option<String>,
        files: Vec<ChangedFile>,
        more: bool,
    },
    /// The answer to `diff`.
    Diff {
        id: String,
        pane: u64,
        path: String,
        staged: bool,
        binary: bool,
        truncated: bool,
        lines: Vec<DiffLine>,
    },
    /// The answer to `chip`: what the chip's menu lists (`kind` and the
    /// fields of [`ChipDetail`]); `more`: some entries were left out.
    Chip {
        id: String,
        pane: u64,
        #[serde(flatten)]
        detail: ChipDetail,
        more: bool,
    },
    /// The answer to `usage`: the panes with an open shell; `more`: some
    /// were left out.
    Usage {
        id: String,
        panes: Vec<PaneUsage>,
        more: bool,
    },
    /// The answer to `ai_limits`, in the computer's order.
    AiLimits {
        id: String,
        accounts: Vec<AiAccount>,
    },
    /// A limit of an AI account is nearly reached (feature `ai-limits`; sent
    /// to every connection, once for each limit until it resets).
    AiLimitAlert {
        title: String,
        text: String,
    },
    /// The answer to `complete`.
    Complete {
        id: String,
        pane: u64,
        items: Vec<Completion>,
        history: Vec<HistoryEntry>,
        more: bool,
    },
    /// The gateway is about to stop (feature `closing`; sent to every
    /// connection just before). `back_in_s`: about when it is back
    /// (`update`); absent when unknown.
    Closing {
        reason: ClosingReason,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        back_in_s: Option<u32>,
    },
    /// A byte stream of `pane` starts (feature `stream`). `resume` false:
    /// reset the terminal to `cols` × `rows`; the repaint follows as binary
    /// kind 0, then live bytes from `seq`. `resume` true: keep the terminal,
    /// live bytes go on at `seq`. `ambiguous_wide`: the desktop measures
    /// East Asian Ambiguous characters two cells wide (`ambiguous_width =
    /// "wide"`), and the terminal must measure them as it does. A change of
    /// the setting ends the live bytes: a fresh `stream_start` follows.
    /// `scrollback`: the history rows the pane keeps at most; the phone's
    /// terminal keeps as many (up to [`crate::STREAM_HISTORY`] plus
    /// [`crate::STREAM_MAX_ROWS`]), so a resize at the cap drops the same
    /// rows on both.
    StreamStart {
        pane: u64,
        seq: u64,
        cols: u16,
        rows: u16,
        resume: bool,
        /// Absent from a desktop older than the field: narrow.
        #[serde(default)]
        ambiguous_wide: bool,
        /// Absent from a desktop older than the field: more than the phone
        /// keeps.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        scrollback: Option<u32>,
    },
    /// The pane was resized after the stream's bytes up to `seq`: in order
    /// between the binary frames.
    StreamResize {
        pane: u64,
        seq: u64,
        cols: u16,
        rows: u16,
    },
    /// The stream of `pane` ended.
    StreamEnd {
        pane: u64,
        reason: StreamEndReason,
    },
    /// Who owns the full-screen program of `pane`, which this connection
    /// streams (feature `owner`): `yours` when this phone used it last, so
    /// the program has this phone's size. Sent after every `stream_start`
    /// and on every change. `none`: the pane shows no full-screen program,
    /// so nobody owns one (`yours` is true then). Absent when false.
    Owner {
        pane: u64,
        yours: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        none: bool,
    },
    /// This phone's view of `pane` (feature `views`): the answer to `view`,
    /// and sent again when it changes. `view` is what the phone streams (a
    /// pane id that only `stream` and input know, and only from this phone);
    /// absent with `kind` `none`.
    View {
        pane: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        view: Option<u64>,
        kind: ViewKind,
    },
}

/// Why a stream ended ([`ServerMsg::StreamEnd`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StreamEndReason {
    /// The pane closed (or never was).
    Gone,
    /// The phone stopped it, or a new `stream` replaced it.
    Stopped,
    /// Not allowed (remote access off, the pane not shared).
    Denied,
}

/// Noise plaintext flag of a stream frame (feature `stream`): a whole
/// message in one chunk, `kind` u8, `pane` u64 LE, `seq` u64 LE, then at
/// most [`STREAM_FRAME_BYTES`] bytes.
pub const STREAM_FLAG: u8 = 0x02;
/// Stream bytes one binary frame carries at most.
pub const STREAM_FRAME_BYTES: usize = 64_000;
/// The header after the flag byte: kind, pane, seq.
pub const STREAM_HEADER_BYTES: usize = 17;

/// What a stream frame carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum StreamKind {
    /// The repaint after a fresh `stream_start`; `seq` is the offset
    /// within the repaint.
    Repaint = 0,
    /// Live bytes; `seq` is the stream offset of the first.
    Live = 1,
}

/// A stream frame's plaintext (flag byte first).
pub fn stream_frame(kind: StreamKind, pane: u64, seq: u64, bytes: &[u8]) -> Vec<u8> {
    debug_assert!(bytes.len() <= STREAM_FRAME_BYTES);
    let mut out = Vec::with_capacity(1 + STREAM_HEADER_BYTES + bytes.len());
    out.push(STREAM_FLAG);
    out.push(kind as u8);
    out.extend_from_slice(&pane.to_le_bytes());
    out.extend_from_slice(&seq.to_le_bytes());
    out.extend_from_slice(bytes);
    out
}

/// A stream frame's parts (after the flag byte): kind, pane, seq, bytes.
pub fn parse_stream_frame(body: &[u8]) -> Option<(StreamKind, u64, u64, &[u8])> {
    if body.len() < STREAM_HEADER_BYTES || body.len() > STREAM_HEADER_BYTES + STREAM_FRAME_BYTES {
        return None;
    }
    let kind = match body[0] {
        0 => StreamKind::Repaint,
        1 => StreamKind::Live,
        _ => return None,
    };
    let pane = u64::from_le_bytes(body[1..9].try_into().ok()?);
    let seq = u64::from_le_bytes(body[9..17].try_into().ok()?);
    Some((kind, pane, seq, &body[17..]))
}

/// The desktop's resolved theme ([`ServerMsg::Welcome`], [`ServerMsg::Theme`]):
/// its name, whether its ground is dark, and its tokens as `"rrggbb"` /
/// `"rrggbbaa"` (no `#`, as the screen's colours), named as the desktop's
/// theme files name them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Theme {
    pub name: String,
    pub dark: bool,
    pub bg: String,
    pub bg_chrome: String,
    pub surface: String,
    pub border: String,
    pub fg: String,
    pub text_bright: String,
    pub text_ui: String,
    pub text_dim: String,
    pub text_muted: String,
    pub accent: String,
    pub success: String,
    pub error: String,
    pub warning: String,
    pub selection: String,
    /// The 16 ANSI colours.
    pub ansi: Vec<String>,
    /// The terminal cursor's colour (the theme's `cursor`). Absent from a
    /// desktop before it was sent: a phone draws the cursor in `accent` then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
}

/// Why the gateway stops ([`ServerMsg::Closing`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClosingReason {
    /// Rift quit on the computer: the gateway is gone for good.
    Quit,
    /// Rift is updating and restarting: the gateway comes back.
    Update,
    /// `remote_access` was turned off on the computer: Rift still runs
    /// there, but takes no phone until it is turned on again. A phone that
    /// does not know this reason ignores the message and sees the
    /// connection drop as any other.
    RemoteOff,
}

impl ServerMsg {
    pub fn error(code: ErrorCode, message: impl Into<String>) -> ServerMsg {
        ServerMsg::Error {
            code,
            message: message.into(),
        }
    }

    pub fn ack_ok(id: impl Into<String>) -> ServerMsg {
        ServerMsg::Ack {
            id: id.into(),
            ok: true,
            error: None,
            message: None,
            pane: None,
            file: None,
            not_answering: false,
        }
    }

    /// A held `upload`'s ack: the saved file's name.
    pub fn ack_held(id: impl Into<String>, file: String) -> ServerMsg {
        ServerMsg::Ack {
            id: id.into(),
            ok: true,
            error: None,
            message: None,
            pane: None,
            file: Some(file),
            not_answering: false,
        }
    }

    /// `open`'s ack: the new pane.
    pub fn ack_opened(id: impl Into<String>, pane: u64) -> ServerMsg {
        ServerMsg::Ack {
            id: id.into(),
            ok: true,
            error: None,
            message: None,
            pane: Some(pane),
            file: None,
            not_answering: false,
        }
    }

    /// The refusal of a request the computer did not get to, or whose window
    /// did not answer ([`crate::NOT_ANSWERING`]).
    pub fn ack_not_answering(id: impl Into<String>) -> ServerMsg {
        ServerMsg::Ack {
            id: id.into(),
            ok: false,
            error: Some(ErrorCode::Busy),
            message: Some(crate::NOT_ANSWERING.into()),
            pane: None,
            file: None,
            not_answering: true,
        }
    }

    pub fn ack_err(
        id: impl Into<String>,
        code: ErrorCode,
        message: impl Into<String>,
    ) -> ServerMsg {
        ServerMsg::Ack {
            id: id.into(),
            ok: false,
            error: Some(code),
            message: Some(message.into()),
            pane: None,
            file: None,
            not_answering: false,
        }
    }
}

/// A relay's control message (text frames of at most 1 KiB on the
/// gateway's `/gateway` connection; `docs/remote-protocol.md` § Relay).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum RelayMsg {
    /// Gateway → relay: claim `id` (routing id) for the static public key
    /// `key`, with `secret` for its `/accept` connections (32 bytes each,
    /// base64url).
    Register {
        id: String,
        key: String,
        secret: String,
    },
    /// Relay → gateway: prove you hold `key`'s private half: `m` is message
    /// 1 of a `Noise_NK_25519_ChaChaPoly_BLAKE2s` handshake (prologue
    /// `rift-relay/1`) to it, base64url.
    Prove { m: String },
    /// Gateway → relay: message 2 of that handshake, base64url.
    Proof { m: String },
    /// Relay → gateway: the registration holds.
    Registered,
    /// Relay → gateway: a phone waits on `conn`; dial `/accept`.
    Open { conn: String },
    /// Relay → gateway, then the relay closes.
    Error { code: RelayError },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelayError {
    /// The relay holds its maximum of ids, none of them offline.
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    Auth,
    Version,
    BadRequest,
    Busy,
    Forbidden,
    NoPane,
    NoBlock,
    /// `attach`: no such held upload of this device (any more).
    NoFile,
    TooLarge,
    Rate,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Window {
    pub pid: u32,
    /// The shells the gateway itself keeps while no Rift window is open
    /// (feature `start`; `pid` 0): Rift shows them as tabs when it opens.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub background: bool,
    pub tabs: Vec<Tab>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tab {
    pub index: usize,
    pub title: String,
    pub active: bool,
    /// Pinned on the computer's tab bar; absent when not.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
    pub panes: Vec<Pane>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pane {
    pub id: u64,
    pub active: bool,
    pub cwd: Option<String>,
    /// Foreground job other than the shell.
    pub job: Option<String>,
    pub last_command: Option<String>,
    pub last_exit: Option<i32>,
    /// The pane's shell when it does not read POSIX quoting (`powershell`,
    /// `cmd`) or names paths otherwise than `cwd` does (`wsl`): a phone
    /// writes the names it types for it. Absent otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shell: Option<String>,
    /// The git status the desktop's prompt chips show for the pane (feature
    /// `git`); absent outside a repository or before the desktop looked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git: Option<PaneGit>,
    /// The prompt chips the desktop shows for the pane, in its configured
    /// order (feature `prompt_chips`); absent from a desktop without the
    /// feature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chips: Option<Vec<PaneChip>>,
    /// The running command waits for the user (feature `waiting`); absent
    /// when nothing waits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiting: Option<Waiting>,
    /// The running command's start and last line (feature `running`);
    /// absent at the prompt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub running: Option<PaneRunning>,
    /// Whether the pane's shell has come to its first prompt; absent when the
    /// desktop cannot tell (a shell without shell integration).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<PaneStart>,
    /// The pane's program ended and the pane stayed, with its last output
    /// (feature `restart`); absent while it runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<PaneEnded>,
}

/// How a pane's program ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneEnded {
    /// Its exit code; null when it is not known.
    pub exit: Option<i32>,
    /// The computer's session service stopped answering: the shell may still
    /// run there, and `restart` reconnects to it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lost: bool,
}

/// How far a pane's shell is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneStart {
    /// The shell's name (`zsh`).
    pub shell: String,
    pub state: StartState,
    /// `starting`: seconds since the shell was started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<u64>,
    /// `starting`: a phone's command that runs at the first prompt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queued: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartState {
    /// No prompt yet.
    Starting,
    /// The shell has shown a prompt: the pane is at one while nothing is
    /// `running` in it.
    Ready,
}

/// A shell that ended before its first prompt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneFailed {
    pub pane: u64,
    pub shell: String,
    /// Its exit code; null when it is not known.
    pub exit: Option<i32>,
    /// The last lines it printed, oldest first.
    pub lines: Vec<String>,
    /// A phone's command that waited for the prompt and never ran.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queued: Option<String>,
}

/// A pane's running command, for lists of everything running.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneRunning {
    /// When it started (Unix seconds, the desktop's clock); null without
    /// shell integration.
    pub started: Option<u64>,
    /// The screen's last non-empty line at or above the cursor.
    pub line: String,
    /// A coding agent's name for its session: the pane's own title without
    /// the agent's status mark ("Code changes overview"); absent for any
    /// other program.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// A coding agent that waits at its own prompt: it runs, but is not
    /// working.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub idle: bool,
    /// The desktop identifies the program as a coding agent (Claude Code,
    /// Codex), with or without a `title`: the phone gives it a message
    /// input, whichever screen it draws on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub agent: bool,
}

/// What a pane's running command waits for, and how it is answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Waiting {
    pub kind: WaitingKind,
    /// The question (or the password prompt).
    pub prompt: String,
    /// A `choice`'s entries, without their numbers.
    #[serde(default)]
    pub choices: Vec<String>,
    /// The entry under the menu's selector.
    #[serde(default)]
    pub selected: usize,
    /// Entries are numbered: the digit *n* picks entry *n*; otherwise the
    /// arrow keys move the selector from `selected` and Enter picks.
    #[serde(default)]
    pub numbered: bool,
    /// Screen lines above the question; never for `password`.
    #[serde(default)]
    pub context: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WaitingKind {
    /// A line read without echo: answered with `text` and `enter`.
    Password,
    /// A coding agent's menu.
    Choice,
    /// An unread "needs your input" in the desktop's attention center.
    Input,
}

/// A pane's git status, as the desktop computes it for its prompt chips
/// (`rift_core::git::GitInfo`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneGit {
    /// The branch, or a short commit id when detached.
    pub branch: String,
    pub ahead: u64,
    pub behind: u64,
    /// Any change against HEAD, untracked files included.
    pub dirty: bool,
    /// Uncommitted diff against HEAD: files changed, lines added and removed.
    pub files: u64,
    pub added: u64,
    pub removed: u64,
}

/// A prompt chip's kind (`rift_core::PromptChip`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChipKind {
    Cwd,
    GitBranch,
    GitDiff,
    User,
    Host,
    Python,
    Php,
    GithubPr,
    Docker,
    Date,
    Time12,
    Time24,
    Elapsed,
}

/// The colour role of a chip's text, named after the desktop theme's own
/// tokens (`docs/ui.md` § Prompt context); the app maps them to its palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    Bright,
    Ui,
    Dim,
    Muted,
    Success,
    Error,
    Warning,
    Accent,
    /// ANSI magenta (a merged pull request).
    Magenta,
    /// The PHP mark's indigo.
    Indigo,
}

/// A run of a chip's text in one colour.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Part {
    pub text: String,
    pub tone: Tone,
}

/// One prompt chip as the desktop renders it for a pane.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneChip {
    pub kind: ChipKind,
    /// The colour of the chip's glyph.
    pub icon: Tone,
    /// What the desktop draws.
    pub full: Vec<Part>,
    /// The same, shortened for a narrow row (a folder's name, a version
    /// without its patch, a container count).
    pub short: Vec<Part>,
    /// Needs a look: a Docker container down or unhealthy.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub attention: bool,
}

/// What one pane's shell and everything started in it use (`usage`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneUsage {
    pub pane: u64,
    /// Bytes; absent with `elsewhere`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory: Option<u64>,
    /// Percent of one core (above 100 with more than one busy); absent until
    /// the computer has looked twice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu: Option<u32>,
    /// Why there are no numbers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elsewhere: Option<Elsewhere>,
}

/// Where a pane's programs run when this computer cannot measure them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Elsewhere {
    /// ssh and its like: on another computer.
    Remote,
    /// In the Linux machine, which Windows sees as one program.
    Wsl,
}

/// One AI account and its limits (`ai_limits`). The computer words every
/// text: it owns the settings for them (used or left, date or time left,
/// pacing).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AiAccount {
    /// "Claude".
    pub name: String,
    /// Its address; empty when it is not known.
    pub who: String,
    /// "2 min ago": when the limits were read; absent before the first time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub age: Option<String>,
    pub rows: Vec<AiLimit>,
    /// Why there are no limits, or why they are old: "ChatGPT did not
    /// answer. Rift tries again by itself."
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// The sign-in has expired: sign in again on the computer. Absent when
    /// false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sign_in: bool,
}

/// One limit of an [`AiAccount`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AiLimit {
    /// "5-hour".
    pub name: String,
    /// The used share, 0 to 1: the bar's fill, also where `percent` says
    /// what is left.
    pub used: f64,
    /// The share of the limit's time that is over, 0 to 1: the bar's mark.
    /// Absent with pacing off, and for a limit without a length.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pace: Option<f64>,
    /// "62% used" or "38% left".
    pub percent: String,
    /// "resets 11:20" or "resets in 1 h 39 min".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reset: Option<String>,
    /// "Runs out at 10:50, 2 h 14 min early".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runs_out: Option<String>,
    /// 90% or more is used.
    #[serde(default)]
    pub near: bool,
}

/// One installed interpreter of a `python` or `php` chip menu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeVersion {
    pub version: String,
    /// Where it comes from (`pyenv`, `php@8.3`, …).
    pub source: String,
    /// The one the shell runs now.
    pub current: bool,
    /// The command the desktop's menu runs to pick it (`rift-use …`).
    pub command: String,
}

/// One container of a `docker` chip menu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComposeContainer {
    pub service: String,
    /// `running`, `exited`, …
    pub state: String,
    pub running: bool,
    /// Published ports as the desktop lists them (`3306→3306`).
    pub ports: Vec<String>,
    /// `5 hours`, or the whole status when stopped.
    pub uptime: String,
    /// `healthy`, `starting` or `unhealthy`; null without a health check.
    pub health: Option<String>,
    /// The command the desktop's menu runs for the row: follow the logs.
    pub logs: String,
}

/// What a `chip` request answers (`kind` as asked).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ChipDetail {
    Pr {
        number: u64,
        /// `open`, `draft`, `merged` or `closed`.
        state: String,
        url: String,
    },
    Python {
        current: Option<String>,
        versions: Vec<RuntimeVersion>,
    },
    Php {
        current: Option<String>,
        versions: Vec<RuntimeVersion>,
    },
    Docker {
        project: Option<String>,
        /// Why there are no containers (Docker is not running).
        error: Option<String>,
        containers: Vec<ComposeContainer>,
    },
    Elapsed {
        seconds: u64,
        counting: bool,
        /// The hover card's line: `Started 03:48 pm`, or `Counted 2h 05m ·
        /// running now`.
        line: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockState {
    Running,
    Done,
}

/// One command block (a prompt being typed is never sent).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Block {
    pub id: u64,
    pub command: String,
    pub state: BlockState,
    /// Exit status once `done` (may stay `None`).
    pub exit: Option<i32>,
    /// Elapsed while running, final duration when done.
    pub duration_ms: u64,
    pub cwd: Option<String>,
    pub branch: Option<String>,
    /// Plain text, soft-wrapped rows joined, bounded by
    /// [`crate::bound_output`].
    pub output: String,
    /// Lines cut from the head of `output`.
    pub dropped: u64,
    pub restored: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::path::Path;

    fn fixtures(side: &str) -> Vec<(String, Value)> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("fixtures")
            .join(side);
        let mut out: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
            .map(|e| {
                let text = std::fs::read_to_string(e.path()).unwrap();
                (
                    e.file_name().to_string_lossy().into_owned(),
                    serde_json::from_str(&text).unwrap(),
                )
            })
            .collect();
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    #[test]
    fn every_client_fixture_round_trips() {
        let all = fixtures("client");
        assert_eq!(all.len(), 61, "client fixtures");
        for (name, value) in all {
            let msg: ClientMsg =
                serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(serde_json::to_value(&msg).unwrap(), value, "{name}");
        }
    }

    /// `{"t":"stream","pane":null}` (no `after`) stops too.
    #[test]
    fn a_stream_stop_needs_no_after() {
        let msg: ClientMsg = serde_json::from_str(r#"{"t":"stream","pane":null}"#).unwrap();
        assert_eq!(
            msg,
            ClientMsg::Stream {
                pane: None,
                after: None
            }
        );
    }

    /// A desktop from before `ambiguous_wide` measures them narrow.
    #[test]
    fn a_stream_start_without_ambiguous_width_is_narrow() {
        let msg: ServerMsg = serde_json::from_str(
            r#"{"t":"stream_start","pane":1,"seq":0,"cols":80,"rows":24,"resume":false}"#,
        )
        .unwrap();
        assert!(matches!(
            msg,
            ServerMsg::StreamStart {
                ambiguous_wide: false,
                ..
            }
        ));
    }

    #[test]
    fn stream_frames_round_trip_and_bad_ones_are_refused() {
        let f = stream_frame(StreamKind::Live, 12, 4096, b"hi");
        assert_eq!(f[0], STREAM_FLAG);
        assert_eq!(
            parse_stream_frame(&f[1..]),
            Some((StreamKind::Live, 12, 4096, &b"hi"[..]))
        );
        assert_eq!(parse_stream_frame(&f[1..10]), None, "short");
        let mut bad = f.clone();
        bad[1] = 2;
        assert_eq!(parse_stream_frame(&bad[1..]), None, "unknown kind");
        let big = vec![0u8; STREAM_FRAME_BYTES + 1];
        let mut f = stream_frame(StreamKind::Repaint, 1, 0, &[]);
        f.extend_from_slice(&big);
        assert_eq!(parse_stream_frame(&f[1..]), None, "too long");
    }

    #[test]
    fn every_server_fixture_round_trips() {
        let all = fixtures("server");
        assert_eq!(all.len(), 58, "server fixtures");
        for (name, value) in all {
            let msg: ServerMsg =
                serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(serde_json::to_value(&msg).unwrap(), value, "{name}");
        }
    }

    #[test]
    fn every_handshake_fixture_round_trips() {
        let all = fixtures("handshake");
        assert_eq!(all.len(), 4, "handshake fixtures");
        for (name, value) in all {
            let back = if name.starts_with("gateway") {
                let h: GatewayHello =
                    serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{name}: {e}"));
                assert_eq!(h.v, VERSION);
                serde_json::to_value(&h).unwrap()
            } else {
                let h: ClientHello =
                    serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{name}: {e}"));
                assert_eq!(h.v, VERSION);
                assert_eq!(h.pair.is_some(), name.contains("pair"), "{name}");
                serde_json::to_value(&h).unwrap()
            };
            assert_eq!(back, value, "{name}");
        }
    }

    #[test]
    fn every_relay_fixture_round_trips() {
        let all = fixtures("relay");
        assert_eq!(all.len(), 6, "relay fixtures");
        for (name, value) in all {
            let msg: RelayMsg =
                serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(serde_json::to_value(&msg).unwrap(), value, "{name}");
            // control messages are text frames of at most 1 KiB
            assert!(
                value.to_string().len() <= crate::relay::MAX_CONTROL,
                "{name}"
            );
        }
    }

    #[test]
    fn unknown_or_malformed_client_messages_are_rejected() {
        for bad in [
            r#"{"t":"send_text","pane":1,"text":"rm -rf /\n"}"#,
            r#"{"t":"write","pane":1}"#,
            r#"{"pane":1}"#,
            r#"{"t":"subscribe"}"#,
            r#"{"t":"hello","v":1,"token":"x"}"#,
            r#"{"t":"run","pane":1,"command":"ls"}"#,
            r#"{"t":"keys","id":"k","pane":1}"#,
            r#"{"t":"text","pane":1,"text":"x"}"#,
            r#"{"t":"screen","pane":1,"mode":"always"}"#,
            r#"{"t":"screen","pane":1}"#,
            r#"{"t":"output","id":"o","pane":1,"block":2,"from":0}"#,
            r#"{"t":"output","id":"o","pane":1,"block":2,"from":-1,"limit":5}"#,
            r#"{"t":"scroll","pane":1,"lines":1}"#,
            r#"{"t":"scroll","id":"s","pane":1,"lines":1.5}"#,
            r#"{"t":"scroll","id":"s","pane":1,"lines":3000000000}"#,
            r#"{"t":"upload","id":"u","pane":1,"offset":0,"data":"AA=="}"#,
            r#"{"t":"upload","id":"u","pane":1,"size":-1,"offset":0,"data":"AA=="}"#,
            "not json",
        ] {
            assert!(serde_json::from_str::<ClientMsg>(bad).is_err(), "{bad}");
        }
        // Phase 2 clients leave `failures_only` (and `ntfy`) out: every long
        // command alerts, through Expo only
        assert_eq!(
            serde_json::from_str::<ClientMsg>(
                r#"{"t":"push","token":null,"long_ms":null,"show_command":false}"#
            )
            .unwrap(),
            ClientMsg::Push {
                token: None,
                ntfy: None,
                long_ms: None,
                show_command: false,
                failures_only: false,
                ai_limits: false
            }
        );
        // `after` may be omitted: a fresh subscription
        assert_eq!(
            serde_json::from_str::<ClientMsg>(r#"{"t":"subscribe","pane":3}"#).unwrap(),
            ClientMsg::Subscribe {
                pane: 3,
                after: None
            }
        );
    }

    #[test]
    fn closing_says_why_and_when_it_is_back() {
        assert_eq!(
            serde_json::to_string(&ServerMsg::Closing {
                reason: ClosingReason::Quit,
                back_in_s: None
            })
            .unwrap(),
            r#"{"t":"closing","reason":"quit"}"#
        );
        assert_eq!(
            serde_json::from_str::<ServerMsg>(
                r#"{"t":"closing","reason":"update","back_in_s":60}"#
            )
            .unwrap(),
            ServerMsg::Closing {
                reason: ClosingReason::Update,
                back_in_s: Some(60)
            }
        );
        // Remote access turned off while Rift runs: its own reason, never `quit`
        assert_eq!(
            serde_json::to_string(&ServerMsg::Closing {
                reason: ClosingReason::RemoteOff,
                back_in_s: None
            })
            .unwrap(),
            r#"{"t":"closing","reason":"remote_off"}"#
        );
        for bad in [
            r#"{"t":"closing"}"#,
            r#"{"t":"closing","reason":"crash"}"#,
            r#"{"t":"closing","reason":"update","back_in_s":-1}"#,
            r#"{"t":"closing","reason":"update","back_in_s":1.5}"#,
        ] {
            assert!(serde_json::from_str::<ServerMsg>(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn phase_two_gateways_have_no_features_and_runs_are_arrays() {
        // a welcome without `features` (an older gateway) serves none of them
        let w: ServerMsg = serde_json::from_str(
            r#"{"t":"welcome","v":2,"host":"h","os":"linux","version":"0","device":"d","permission":"view"}"#,
        )
        .unwrap();
        assert!(matches!(w, ServerMsg::Welcome { features, .. } if features.is_empty()));
        // a pane from a gateway (or window) without `git` has none, and
        // none is left out on the wire
        let p: Pane = serde_json::from_str(
            r#"{"id":1,"active":true,"cwd":null,"job":null,"last_command":null,"last_exit":null}"#,
        )
        .unwrap();
        assert_eq!(p.git, None);
        assert!(!serde_json::to_string(&p).unwrap().contains("git"));
        let run = Run {
            text: "ok".into(),
            fg: Some("e5c07b".into()),
            bg: None,
            flags: Run::BOLD | Run::UNDERLINE,
        };
        assert_eq!(
            serde_json::to_string(&run).unwrap(),
            r#"["ok","e5c07b",null,5]"#
        );
        assert!(serde_json::from_str::<Run>(r#"["ok",null,null]"#).is_err());
        assert!(serde_json::from_str::<Run>(r#"{"text":"ok"}"#).is_err());
    }
}
