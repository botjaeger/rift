//! Local control API: each Rift process listens on
//! `<data dir>/control/<pid>.sock` (a 0700 directory; other uids are
//! refused) for newline-delimited JSON requests, one response line each.
//! One process holds all its windows: `list`/`status` answer every
//! window's tabs (numbered across windows, `window` says whose), a request
//! naming a pane acts in that pane's window, and `focus --tab N` raises the
//! window of tab N; the rest act in the window that last had focus.
//!
//! `control_api` in config.toml gates what is accepted:
//!
//! | level | commands |
//! |---|---|
//! | `"off"` | no socket, unless `remote_access` is on: then only the remote gateway's requests: `status`, `blocks`, `screen`, `output`, `menu`, `diff`, `complete`, `remote-status`, `remote-input`, `remote-paste`, `remote-mouse`, `remote-clipboard`, `remote-agent-alerts`, `remote-scroll`, `remote-upload`, `remote-open`, `remote-close`, `remote-restart` and `remote-stream` |
//! | `"navigate"` (default) | the gateway's requests, `list`, `focus`, `prepare-restart` |
//! | `"full"` | also `split`, `open`, `send-text` (types into a shell) |
//!
//! `remote-input`, `remote-paste`, `remote-mouse`, `remote-clipboard`,
//! `remote-scroll`, `remote-upload`, `remote-open`, `remote-close`,
//! `remote-restart` and `remote-stream` are accepted only while
//! `remote_access` is on, whatever the level.
//!
//! `remote-stream` is the one request that keeps its connection: after its
//! response line the window pushes the pane's byte stream as binary frames
//! until either side hangs up (`remote_stream.rs`).
//!
//! `prepare-restart` is sent by a process that installs an update: the
//! receiver saves every window's layout to `<data dir>/restart/<pid>.toml`,
//! leaves its durable shells running and quits (the updated app reopens
//! its windows). It must
//! carry the token from that update's marker (`update-pending.json`,
//! readable by the user only, under 60 s old); without it the request is
//! refused.
//!
//! `rift-terminal ctl …` is the client. Requests are answered on the UI
//! thread, so a response reflects exactly what the window shows — except
//! `menu`, `diff` and `complete`, which read the filesystem and Git: the
//! UI thread reads the pane's folder (and history), a thread of their own
//! answers; and `remote-stream`, which the connection's thread answers
//! itself, so a phone can follow a pane while the UI thread hangs.
//!
use rift_pty::uds::UnixListener;
use rift_pty::uds::UnixStream;
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Off,
    /// No `control_api` on Linux: only `rift://` links a second
    /// `rift-terminal rift://…` process hands over (macOS delivers them as
    /// an Apple Event and needs no socket).
    Links,
    /// No `control_api`, but `remote_access` is on: only what the remote
    /// gateway asks (`status`, `blocks`, `remote-input`).
    Remote,
    Navigate,
    Full,
}

impl Level {
    /// An unknown value ("Off", "false", a typo) never grants access: it
    /// parses as `Off`, with a warning.
    pub fn parse(s: &str) -> Level {
        match s.trim().to_ascii_lowercase().as_str() {
            "off" => Level::Off,
            "navigate" => Level::Navigate,
            "full" => Level::Full,
            other => {
                log::warn!("control_api = {other:?} is not off|navigate|full; control is off");
                Level::Off
            }
        }
    }

    /// The socket's level: `control_api`, raised to [`Level::Remote`] while
    /// `remote_access` is on (the gateway needs a socket even with
    /// `control_api = "off"`).
    pub fn effective(control_api: &str, remote_access: bool) -> Level {
        let level = Level::parse(control_api);
        let level = if cfg!(target_os = "macos") {
            level
        } else {
            level.max(Level::Links)
        };
        if remote_access {
            level.max(Level::Remote)
        } else {
            level
        }
    }

    /// The `control_api` value that grants this level.
    pub fn name(self) -> &'static str {
        match self {
            Level::Off | Level::Links => "off",
            Level::Remote | Level::Navigate => "navigate",
            Level::Full => "full",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "kebab-case")]
pub enum Request {
    List,
    Status,
    /// Read one pane's command blocks (output bounded like the remote
    /// gateway's): older than block id `before` when given, at most `limit`
    /// (capped at 30), newest last.
    Blocks {
        pane: u64,
        #[serde(default)]
        before: Option<u64>,
        #[serde(default = "blocks_limit")]
        limit: usize,
        /// Leave the output out (`output` empty, `dropped` 0): the remote
        /// gateway's `done` probe needs only ids, states and exits.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        meta: bool,
    },
    Focus {
        #[serde(default)]
        tab: Option<usize>,
        #[serde(default)]
        pane: Option<u64>,
    },
    Split {
        /// "right" or "down".
        direction: String,
        #[serde(default)]
        cwd: Option<String>,
    },
    Open {
        #[serde(default)]
        cwd: Option<String>,
        #[serde(default)]
        command: Option<String>,
    },
    SendText {
        pane: u64,
        text: String,
    },
    /// One pane's visible terminal screen for the remote gateway (text runs
    /// with resolved colours, at most 300 × 120): none unless the pane
    /// shows the alternate screen or `force`. Read-only. `since`: the
    /// `generation` of the screen the gateway holds; while the pane's is
    /// still that, the answer is `unchanged` (no screen built).
    Screen {
        pane: u64,
        #[serde(default)]
        force: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        since: Option<u64>,
    },
    /// Up to `limit` (1 to 500) output lines of block `block` of `pane`
    /// from line `from` on, numbered like the gateway's `dropped`.
    /// Read-only.
    Output {
        pane: u64,
        block: u64,
        from: u64,
        limit: usize,
    },
    /// Lines `from` … `to - 1` of the styled view of `pane` (a paired
    /// phone's `history`), numbered as its screens' `scrollback` in
    /// numbering `epoch`. Read-only.
    History {
        pane: u64,
        epoch: u64,
        from: u64,
        to: u64,
    },
    /// A prompt chip's menu for `pane` (a paired phone's chips): what the
    /// folder and branch chip menus and the code review panel list.
    /// Read-only.
    Menu {
        pane: u64,
        kind: rift_remote::MenuKind,
    },
    /// The diff of one changed file of `pane`'s repository (`path` and
    /// `staged` as `menu` `changes` lists it). Read-only.
    Diff {
        pane: u64,
        path: String,
        #[serde(default)]
        staged: bool,
    },
    /// Completions and history for a command line in `pane` (a paired
    /// phone's Run sheet): what the editor would complete for `line` with
    /// the cursor at byte `cursor`, and the commands that ran before.
    /// Read-only.
    Complete {
        pane: u64,
        line: String,
        cursor: usize,
    },
    /// Input from a paired phone, sent by the remote gateway: exactly one
    /// of `command` (a command line for a pane at its prompt, as if typed
    /// and Enter pressed), `keys` (protocol key names, as if pressed) or
    /// `text` (typed into the running program). `device` is the phone's
    /// name for the desktop's toast. The window accepts it only while
    /// `remote_access` is on (answering `remote access is off`), and
    /// answers `busy` for a command to a pane that is running something and
    /// for text to a pane at its prompt.
    RemoteInput {
        pane: u64,
        device: String,
        /// The phone's registry id (`pane_owner`); empty from a gateway of an
        /// earlier version.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        phone: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        command: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        keys: Option<Vec<String>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
    },
    /// A paired phone's `paste`, sent by the remote gateway: `text` goes to
    /// the program running in `pane` as one paste. Accepted only while
    /// `remote_access` is on, like `remote-input`.
    RemotePaste {
        pane: u64,
        device: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        phone: String,
        text: String,
    },
    /// A paired phone's tap, sent by the remote gateway: a left click at a
    /// cell of `pane`'s screen, to a program that tracks the mouse. Accepted
    /// only while `remote_access` is on, like `remote-input`.
    RemoteMouse {
        pane: u64,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        phone: String,
        col: u16,
        row: u16,
    },
    /// What a program copied (OSC 52) after copy number `since`, when
    /// `remote_clipboard` lets phones have it.
    RemoteClipboard {
        since: u64,
    },
    /// The coding-agent turns you asked to hear about on the phone
    /// (`/rift-notify`) after alert number `since` (`None`: only the newest
    /// number).
    RemoteAgentAlerts {
        #[serde(default)]
        since: Option<u64>,
    },
    /// A paired phone's `scroll`, sent by the remote gateway: `lines`
    /// (positive: up, 1 to 50 either way) of the desktop's wheel over
    /// `pane`. `operate`: the device may send the program input (wheel
    /// reports, arrow keys); without it only the pane's view moves, and a
    /// wheel that would reach the program answers `view only: …`. Accepted
    /// only while `remote_access` is on, like `remote-input`.
    /// `phone`: the phone whose finger it was; absent for the gateway's own
    /// steps through a document (stitching), which are no use of the pane.
    RemoteScroll {
        pane: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        phone: Option<String>,
        lines: i32,
        #[serde(default)]
        operate: bool,
    },
    /// A paired phone's pasted image, which the gateway saved in the
    /// uploads folder as `name` (a name it made; `remote::upload_path`
    /// takes nothing else): its path is pasted into the program running in
    /// `pane` as a dropped file's is. `device` names the phone for the
    /// toast. Answers `busy` at a prompt; accepted only while
    /// `remote_access` is on, like `remote-input`. `check`: only answer
    /// whether `pane` would take an image now (`name` is not read; the
    /// gateway asks at an upload's first chunk).
    RemoteUpload {
        pane: u64,
        device: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        phone: String,
        #[serde(default)]
        name: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        check: bool,
    },
    /// A paired phone's `open`, sent by the remote gateway: a new tab in
    /// this window, or a new pane split right from `pane`, starting in
    /// `cwd` when the phone named one, else where a new pane from `pane`
    /// would; answers the new pane. Accepted only while `remote_access` is
    /// on, like `remote-input`.
    RemoteOpen {
        pane: u64,
        device: String,
        kind: rift_remote::protocol::OpenKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cwd: Option<String>,
    },
    /// A paired phone's `close`, sent by the remote gateway: `pane` ends
    /// (as ⌘W), or the whole tab holding it, without the desktop's
    /// running-command confirmation (the phone asked its user). Accepted
    /// only while `remote_access` is on, like `remote-input`.
    RemoteClose {
        pane: u64,
        device: String,
        kind: rift_remote::protocol::CloseKind,
    },
    /// A paired phone's `restart`, sent by the remote gateway: the Restart
    /// (or Reconnect) button of the bar over `pane`, whose program ended.
    /// Nothing happens to a pane that runs. Accepted only while
    /// `remote_access` is on, like `remote-input`.
    RemoteRestart {
        pane: u64,
        device: String,
    },
    /// A paired phone's `move`, sent by the remote gateway: the tab holding
    /// `pane` moves to position `to` among this window's tabs, or `pane` to
    /// position `to` among its tab's panes (as the desktop's tab drag and
    /// pane swap). Accepted only while `remote_access` is on, like
    /// `remote-input`.
    RemoteMove {
        pane: u64,
        device: String,
        kind: rift_remote::protocol::MoveKind,
        to: usize,
    },
    /// What a paired phone holds of `pane` (the gateway's `fit`, clamped):
    /// its size, `cols` × `rows`; with `keep` only that it is still there;
    /// else (`null` both) that it let go. Kept until `FIT_LEASE` passes
    /// without another. A full-screen program has the size while that phone
    /// owns it (`pane_owner`), the shell never. Accepted only while
    /// `remote_access` is on, like `remote-input`.
    RemoteFit {
        pane: u64,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        phone: String,
        #[serde(default)]
        cols: Option<u16>,
        #[serde(default)]
        rows: Option<u16>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        keep: bool,
    },
    /// A paired phone's `take`, sent by the remote gateway: it owns the
    /// full-screen program of `pane` from here on, as after input of its.
    /// Accepted only while `remote_access` is on, like `remote-input`.
    RemoteTake {
        pane: u64,
        phone: String,
    },
    /// The gateway reads a full-screen program's document for `phone`
    /// (stitching): the pane's program is held at `rows` rows (its columns
    /// stay) so it draws that much of the document at once, until released
    /// (`null`) or `TALL_LEASE` passes. Refused (`busy`) unless that phone
    /// owns the program (`pane_owner`). Accepted only while `remote_access`
    /// is on, like `remote-input`.
    RemoteTall {
        pane: u64,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        phone: String,
        #[serde(default)]
        rows: Option<u16>,
    },
    /// A paired phone asks for a view of the coding agent in `pane` at its
    /// own size, or (`open` false) the gateway asks how that view stands
    /// (`agent_views`). Like the next two, sent by the remote gateway and
    /// accepted only while `remote_access` is on, like `remote-input`.
    RemoteView {
        pane: u64,
        phone: String,
        cols: u16,
        rows: u16,
        #[serde(default)]
        operate: bool,
        #[serde(default)]
        open: bool,
    },
    /// The phone closes its view of `pane`.
    RemoteUnview {
        pane: u64,
        phone: String,
    },
    /// A paired phone's message to the coding agent in `pane` (`app/say.rs`).
    /// Answered once it was sent.
    RemoteSay {
        pane: u64,
        phone: String,
        device: String,
        text: String,
    },
    /// A paired phone's Reset on the Time on tab card, sent by the remote
    /// gateway: restarts the clock of the tab holding `pane`, as the
    /// card's own Reset does. Accepted only while `remote_access` is on,
    /// like `remote-input`.
    RemoteResetElapsed {
        pane: u64,
        device: String,
    },
    /// The shells of every pane, for the remote gateway to measure (feature
    /// `usage`). Accepted only while `remote_access` is on, like
    /// `remote-input`.
    RemoteUsage,
    /// The AI accounts and their limits as last read, for the remote
    /// gateway (feature `ai-limits`); it starts no read. Accepted only while
    /// `remote_access` is on, like `remote-input`.
    RemoteAiLimits,
    /// The AI limits nearly reached after alert number `since` (`None`: the
    /// ones of the last minute). Accepted only while `remote_access` is on,
    /// like `remote-input`.
    RemoteAiAlerts {
        #[serde(default)]
        since: Option<u64>,
    },
    /// A paired phone follows `pane`'s output as a byte stream (feature
    /// `stream`), sent by the remote gateway: after the response line the
    /// connection carries the stream's frames (`remote_stream.rs`),
    /// resuming after stream offset `after` while the pane's ring holds
    /// what followed. Accepted only while `remote_access` is on, like
    /// `remote-input`.
    RemoteStream {
        pane: u64,
        #[serde(default)]
        after: Option<u64>,
        /// Who follows it: a view (`remote-view`) only its own phone.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        phone: String,
        /// The gateway knows the owner frames.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        owner: bool,
    },
    /// Sent by the remote gateway whenever its `status.json` changed (it
    /// started, a phone connected or left): the window re-reads it at once
    /// (the tab-bar chip), even when idle. Read-only.
    RemoteStatus,
    /// Open a `rift://` link (a second `rift-terminal rift://…` process
    /// hands it to the running one). A link runs no command of its own.
    OpenLink {
        link: String,
    },
    /// Save this window's layout for the restart after an update, keep its
    /// durable shells running, and quit (see `updater.rs`). Only honored
    /// with the token of an update in flight: the updating window writes it
    /// into its 0600 update marker, so a program in a pane cannot make
    /// windows quit.
    PrepareRestart {
        #[serde(default)]
        token: String,
    },
}

impl Request {
    /// Least level that may run this request.
    pub fn level(&self) -> Level {
        match self {
            // what the remote gateway asks; `remote-input` and `remote-open`
            // are also gated by `remote_access` in the window
            Request::Status
            | Request::Blocks { .. }
            | Request::Screen { .. }
            | Request::Output { .. }
            | Request::History { .. }
            | Request::Menu { .. }
            | Request::Diff { .. }
            | Request::Complete { .. }
            | Request::RemoteStatus
            | Request::RemoteInput { .. }
            | Request::RemotePaste { .. }
            | Request::RemoteMouse { .. }
            | Request::RemoteClipboard { .. }
            | Request::RemoteAgentAlerts { .. }
            | Request::RemoteScroll { .. }
            | Request::RemoteUpload { .. }
            | Request::RemoteFit { .. }
            | Request::RemoteTake { .. }
            | Request::RemoteTall { .. }
            | Request::RemoteStream { .. }
            | Request::RemoteView { .. }
            | Request::RemoteUnview { .. }
            | Request::RemoteSay { .. }
            | Request::RemoteResetElapsed { .. }
            | Request::RemoteUsage
            | Request::RemoteAiLimits
            | Request::RemoteAiAlerts { .. }
            | Request::RemoteOpen { .. }
            | Request::RemoteMove { .. }
            | Request::RemoteRestart { .. }
            | Request::RemoteClose { .. } => Level::Remote,
            // what a click on a link anywhere does
            Request::OpenLink { .. } => Level::Links,
            Request::List | Request::Focus { .. } | Request::PrepareRestart { .. } => {
                Level::Navigate
            }
            _ => Level::Full,
        }
    }
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

fn blocks_limit() -> usize {
    rift_remote::MAX_BLOCKS
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PaneInfo {
    pub id: u64,
    pub active: bool,
    pub cwd: Option<String>,
    /// Foreground job other than the shell.
    pub job: Option<String>,
    pub last_command: Option<String>,
    pub last_exit: Option<i32>,
    pub durable: bool,
    /// `powershell`, `cmd` or `wsl` (POSIX quoting, other paths); absent for
    /// any other shell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shell: Option<String>,
    /// The pane's prompt-chip git status (absent from older windows, outside
    /// a repository, and before the window looked).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git: Option<rift_remote::protocol::PaneGit>,
    /// The prompt chips the pane shows, as the desktop renders them (a
    /// paired phone's chip row); absent from older windows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chips: Option<Vec<rift_remote::protocol::PaneChip>>,
    /// What the pane's running command waits for (a password, an agent's
    /// menu, an unread "needs your input"); absent when nothing waits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiting: Option<rift_remote::protocol::Waiting>,
    /// The running command's start and last line; absent at the prompt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub running: Option<rift_remote::protocol::PaneRunning>,
    /// Whether the pane's shell has come to its first prompt; absent when
    /// that is not known (and from older windows).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<rift_remote::protocol::PaneStart>,
    /// How the pane's program ended, for a pane that stayed; absent while it
    /// runs (and from older windows).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<rift_remote::protocol::PaneEnded>,
}

/// A window that is not an ordinary one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindowInfo {
    /// From 0 in opening order, as [`TabInfo::window`] counts.
    pub window: usize,
    /// `dropdown`: the drop-down hotkey window (`hotkey_window`).
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TabInfo {
    /// Counts from 0 across every window of the process, window by window
    /// (`focus --tab` takes it).
    pub index: usize,
    /// The window it is in, from 0 in opening order (absent: the first, and
    /// in answers from versions with one window per process).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub window: usize,
    pub title: String,
    pub active: bool,
    /// Pinned on the tab bar (absent: not pinned, and in answers from
    /// versions before pinning was reported).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
    pub panes: Vec<PaneInfo>,
}

/// Where a pane's programs are to be measured (`remote-usage`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PaneShell {
    pub pane: u64,
    pub shell: rift_pty::session::ShellRef,
    /// They run where this computer cannot measure them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elsewhere: Option<rift_remote::protocol::Elsewhere>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Response {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tabs: Vec<TabInfo>,
    /// `status`/`list`: the windows that are not ordinary ones (the
    /// drop-down hotkey window, `"kind":"dropdown"`); absent when every
    /// window is ordinary.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub windows: Vec<WindowInfo>,
    /// `status`: the app's resolved theme, as phones get it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<rift_remote::protocol::Theme>,
    /// `status`: shells that ended before their first prompt.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub failed: Vec<rift_remote::protocol::PaneFailed>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pane: Option<u64>,
    /// `blocks`: the pane's blocks, newest last.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<rift_remote::protocol::Block>,
    /// `blocks`: older blocks exist.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_older: Option<bool>,
    /// `blocks`: the pane's oldest block id (any page); lower ids are gone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oldest: Option<u64>,
    /// `remote-agent-alerts`: the newest alert's number, and the alerts
    /// after the one asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_alerts_seq: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_alerts: Option<Vec<rift_remote::AgentAlert>>,
    /// `remote-clipboard`: the newest copy's number, with its text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clipboard_seq: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clipboard: Option<String>,
    /// `screen`: the pane's screen, when it has one to show.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen: Option<rift_remote::Screen>,
    /// `screen`: the pane's output generation the answer is of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generation: Option<u64>,
    /// `screen`: the generation is still `since`; the screen is the one the
    /// gateway holds (not sent again).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unchanged: bool,
    /// `output`: the requested lines.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<rift_remote::OutputPage>,
    /// `history`: the requested lines of the pane's styled view.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history: Option<rift_remote::HistoryPage>,
    /// `menu`: the chip menu.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub menu: Option<rift_remote::Menu>,
    /// `diff`: the file's lines.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff: Option<rift_remote::DiffPage>,
    /// `complete`: completions and history.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub complete: Option<rift_remote::CompletePage>,
    /// `remote-usage`: every pane whose program has not ended.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shells: Vec<PaneShell>,
    /// `remote-ai-limits`: every account, in the user's order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_limits: Option<Vec<rift_remote::protocol::AiAccount>>,
    /// `remote-ai-alerts`: the newest alert's number, and the alerts after
    /// the one asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_alerts_seq: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ai_alerts: Vec<rift_remote::AiLimitAlert>,
    /// `remote-view`: how the phone's view stands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<rift_remote::View>,
    /// `remote-stream`: the history rows the pane keeps at most (its
    /// `scrollback`), for the phone's terminal to keep as many.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scrollback: Option<u32>,
    /// `remote-stream`: the pane's follower, which the connection pushes
    /// after the response line (never on the wire).
    #[serde(skip)]
    pub stream: Option<StreamHandle>,
}

/// A pane's byte-stream follower handed from the window to its control
/// connection ([`Response::stream`]).
#[derive(Clone)]
pub struct StreamHandle(pub Arc<Mutex<Option<Box<dyn rift_remote::StreamFeed>>>>);

impl StreamHandle {
    pub fn new(feed: Box<dyn rift_remote::StreamFeed>) -> Self {
        StreamHandle(Arc::new(Mutex::new(Some(feed))))
    }
}

impl std::fmt::Debug for StreamHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StreamHandle")
    }
}

impl PartialEq for StreamHandle {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Response {
    pub fn error(msg: impl Into<String>) -> Response {
        Response {
            ok: false,
            error: Some(msg.into()),
            ..Default::default()
        }
    }
}

/// A request waiting for the UI thread.
#[derive(Debug)]
pub struct Pending {
    pub request: Request,
    pub reply: mpsc::Sender<Response>,
    active: Arc<AtomicBool>,
    /// The caller stopped waiting ([`REPLY_TIMEOUT`]): the request is
    /// dropped, never carried out late (a phone's keys or command arriving
    /// after it was told the window did not answer).
    abandoned: Arc<AtomicBool>,
    /// When the caller stops waiting.
    until: std::time::Instant,
}

impl Pending {
    /// How long the caller still waits. Work in steps starts only when all
    /// of them fit: told "did not answer", the user sends it again.
    pub fn left(&self) -> Duration {
        self.until
            .saturating_duration_since(std::time::Instant::now())
    }

    /// Whether the window may carry it out: the socket still serves this
    /// level and the caller still waits for the answer.
    pub fn allowed(&self, level: Level) -> bool {
        self.active.load(Ordering::Acquire)
            && !self.abandoned.load(Ordering::Acquire)
            && self.request.level() <= level
    }
}

/// How long a connection waits for the window's answer to one request.
pub const REPLY_TIMEOUT: Duration = Duration::from_secs(5);
/// The error of a request the window left unanswered that long.
pub const NO_ANSWER: &str = "window did not answer";

/// The window's answer on `rx` within `timeout`; past it the request is
/// marked `abandoned` (the window then drops it) and answered "window did
/// not answer".
fn await_reply(
    rx: &mpsc::Receiver<Response>,
    abandoned: &AtomicBool,
    timeout: Duration,
) -> Response {
    rx.recv_timeout(timeout).unwrap_or_else(|_| {
        abandoned.store(true, Ordering::Release);
        // answered in the moment between: that answer stands
        rx.try_recv().unwrap_or_else(|_| Response::error(NO_ANSWER))
    })
}

pub fn dir() -> Option<PathBuf> {
    rift_pty::ipc::socket_dir("control")
}

fn own_path() -> Option<PathBuf> {
    dir().map(|d| d.join(format!("{}.sock", std::process::id())))
}

/// Start listening; every request is handed to `deliver` (which forwards
/// it to the UI thread). The socket file is removed by [`Server`]'s drop.
pub struct Server {
    path: PathBuf,
    pub level: Level,
    active: Arc<AtomicBool>,
    connections: Arc<Mutex<Vec<Weak<UnixStream>>>>,
    listener: Option<std::thread::JoinHandle<()>>,
    wake: UnixStream,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.active.store(false, Ordering::Release);
        let _ = self.wake.shutdown(std::net::Shutdown::Both);
        if let Some(listener) = self.listener.take() {
            let _ = listener.join();
        }
        for stream in self
            .connections
            .lock()
            .unwrap()
            .iter()
            .filter_map(Weak::upgrade)
        {
            let _ = stream.shutdown(std::net::Shutdown::Both);
        }
        let _ = std::fs::remove_file(&self.path);
    }
}

pub fn serve(level: Level, deliver: impl Fn(Pending) + Send + Sync + 'static) -> Option<Server> {
    if level == Level::Off {
        return None;
    }
    let dir = dir()?;
    std::fs::create_dir_all(&dir).ok()?;
    rift_core::sys::set_mode(&dir, 0o700).ok()?;
    // sockets of windows that are gone
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten() {
            let p = e.path();
            if UnixStream::connect(&p).is_err() {
                let _ = std::fs::remove_file(p);
            }
        }
    }
    let path = own_path()?;
    let _ = std::fs::remove_file(&path);
    start(path, level, deliver)
}

const MAX_CONNECTIONS: usize = 32;
const MAX_REQUEST: usize = 1 << 20;
const IO_TIMEOUT: Duration = Duration::from_secs(5);

fn start(
    path: PathBuf,
    level: Level,
    deliver: impl Fn(Pending) + Send + Sync + 'static,
) -> Option<Server> {
    let listener = UnixListener::bind(&path).ok()?;
    listener.set_nonblocking(true).ok()?;
    let (wake, stop) = UnixStream::pair().ok()?;
    let deliver = Arc::new(deliver);
    let active = Arc::new(AtomicBool::new(true));
    let connections = Arc::new(Mutex::new(Vec::<Weak<UnixStream>>::new()));
    let running = active.clone();
    let clients = connections.clone();
    let listener = std::thread::Builder::new()
        .name("control".into())
        .spawn(move || {
            let me = rift_pty::ipc::my_uid();
            while running.load(Ordering::Acquire) {
                let waited = rift_pty::uds::wait_accept_or_stop(&listener, &stop);
                if !running.load(Ordering::Acquire) {
                    break;
                }
                if let Err(e) = waited {
                    if e.kind() == std::io::ErrorKind::Interrupted {
                        continue;
                    }
                    break;
                }
                let stream = match listener.accept() {
                    Ok((stream, _)) => stream,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        continue;
                    }
                    // transient (ECONNABORTED, EMFILE, EINTR ...): keep serving
                    Err(e) => {
                        log::warn!("control: accept failed: {e}");
                        std::thread::sleep(Duration::from_millis(50));
                        continue;
                    }
                };
                if rift_pty::ipc::peer_uid(&stream) != Some(me) {
                    continue;
                }
                let stream = Arc::new(stream);
                let mut clients = clients.lock().unwrap();
                clients.retain(|c| c.strong_count() > 0);
                if clients.len() >= MAX_CONNECTIONS {
                    continue;
                }
                clients.push(Arc::downgrade(&stream));
                let deliver = deliver.clone();
                let active = running.clone();
                std::thread::spawn(move || handle_conn(stream, level, active, &*deliver));
            }
        })
        .ok()?;
    Some(Server {
        path,
        level,
        active,
        connections,
        listener: Some(listener),
        wake,
    })
}

/// `take` bounds allocation even when no newline ever arrives.
fn read_line_bounded(reader: &mut impl BufRead, limit: usize) -> std::io::Result<Option<String>> {
    let mut line = String::new();
    let n = reader.take(limit as u64 + 1).read_line(&mut line)?;
    if n > limit {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "control line too large",
        ));
    }
    Ok((n != 0).then_some(line))
}

fn handle_conn(
    stream: Arc<UnixStream>,
    level: Level,
    active: Arc<AtomicBool>,
    deliver: &dyn Fn(Pending),
) {
    // macOS (BSD) accepted sockets inherit the listener's O_NONBLOCK; the
    // bounded reader below needs blocking reads with a timeout, not WouldBlock
    if stream.set_nonblocking(false).is_err()
        || stream.set_read_timeout(Some(IO_TIMEOUT)).is_err()
        || stream.set_write_timeout(Some(IO_TIMEOUT)).is_err()
    {
        return;
    }
    let Ok(mut out) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(&*stream);
    while active.load(Ordering::Acquire) {
        let Ok(Some(line)) = read_line_bounded(&mut reader, MAX_REQUEST) else {
            break;
        };
        if line.trim().is_empty() {
            continue;
        }
        let response = match serde_json::from_str::<Request>(&line) {
            Err(e) => Response::error(format!("bad request: {e}")),
            Ok(req) if req.level() > level => Response::error(format!(
                "not allowed: set control_api = \"{}\" in config.toml to use {:?}",
                req.level().name(),
                req
            )),
            Ok(request) => {
                let (tx, rx) = mpsc::channel();
                if !active.load(Ordering::Acquire) {
                    break;
                }
                let abandoned = Arc::new(AtomicBool::new(false));
                deliver(Pending {
                    request,
                    reply: tx,
                    active: active.clone(),
                    abandoned: abandoned.clone(),
                    until: std::time::Instant::now() + REPLY_TIMEOUT,
                });
                await_reply(&rx, &abandoned, REPLY_TIMEOUT)
            }
        };
        let Ok(mut body) = serde_json::to_string(&response) else {
            break;
        };
        body.push('\n');
        if out.write_all(body.as_bytes()).is_err() {
            break;
        }
        // `remote-stream`: the connection is the stream's from here on
        let feed = response
            .stream
            .and_then(|h| h.0.lock().ok().and_then(|mut f| f.take()));
        if let Some(mut feed) = feed {
            let hung_up = || gateway_hung_up(&stream);
            let active = || active.load(Ordering::Acquire);
            crate::remote_stream::push(&mut *feed, &mut out, &active, &hung_up);
            return;
        }
    }
}

/// Whether the gateway closed a stream's connection (it sends nothing
/// after its request: readable means closed).
fn gateway_hung_up(stream: &UnixStream) -> bool {
    rift_pty::uds::readable_now(stream)
}

/// Every window's socket, newest first.
pub fn sockets() -> Vec<PathBuf> {
    let Some(dir) = dir() else { return Vec::new() };
    let mut socks: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().extension().is_some_and(|x| x == "sock"))
                .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
                .collect()
        })
        .unwrap_or_default();
    socks.sort_by_key(|a| std::cmp::Reverse(a.0));
    socks.into_iter().map(|(_, p)| p).collect()
}

/// Hand a `rift://` link to the running Rift (newest first); false when
/// none takes it.
pub fn forward_link(link: &str) -> bool {
    let req = Request::OpenLink {
        link: link.to_string(),
    };
    sockets()
        .iter()
        .any(|p| request_within(p, &req, Duration::from_secs(2)).is_ok_and(|r| r.ok))
}

/// One request to one window's socket.
pub fn request(path: &std::path::Path, req: &Request) -> std::io::Result<Response> {
    request_within(path, req, Duration::from_secs(6))
}

/// [`request`] that gives up after `timeout` per read or write.
pub fn request_within(
    path: &std::path::Path,
    req: &Request,
    timeout: Duration,
) -> std::io::Result<Response> {
    let mut s = UnixStream::connect(path)?;
    s.set_read_timeout(Some(timeout))?;
    s.set_write_timeout(Some(timeout))?;
    let mut body = serde_json::to_string(req).map_err(std::io::Error::other)?;
    body.push('\n');
    s.write_all(body.as_bytes())?;
    let line = read_line_bounded(&mut BufReader::new(s), 16 << 20)?
        .ok_or_else(|| std::io::Error::other("window disconnected"))?;
    serde_json::from_str(&line).map_err(std::io::Error::other)
}

/// Why [`open_stream`] has no stream.
#[derive(Debug)]
pub enum StreamRefused {
    /// The window answered no (its error).
    Refused(String),
    Io(std::io::Error),
}

/// Send `remote-stream` to one window's socket: its frames from then on
/// ([`crate::remote_stream::RemoteFeed`]).
pub fn open_stream(
    path: &std::path::Path,
    req: &Request,
) -> Result<crate::remote_stream::RemoteFeed, StreamRefused> {
    let io = StreamRefused::Io;
    let mut s = UnixStream::connect(path).map_err(io)?;
    s.set_read_timeout(Some(Duration::from_secs(6)))
        .map_err(io)?;
    s.set_write_timeout(Some(Duration::from_secs(6)))
        .map_err(io)?;
    let mut body = serde_json::to_string(req)
        .map_err(std::io::Error::other)
        .map_err(io)?;
    body.push('\n');
    s.write_all(body.as_bytes()).map_err(io)?;
    let mut reader = BufReader::new(s.try_clone().map_err(io)?);
    let line = read_line_bounded(&mut reader, 1 << 20)
        .map_err(io)?
        .ok_or_else(|| std::io::Error::other("window disconnected"))
        .map_err(io)?;
    let r: Response = serde_json::from_str(&line)
        .map_err(std::io::Error::other)
        .map_err(io)?;
    if !r.ok {
        return Err(StreamRefused::Refused(r.error.unwrap_or_default()));
    }
    // frames come whenever the pane writes: the reader waits (a window that
    // already closed, a stream that ended as it started, still gives its frames)
    rift_pty::uds::wait_without_timeout(&s).map_err(io)?;
    crate::remote_stream::RemoteFeed::new(reader, s, r.scrollback).map_err(io)
}

/// Other windows' tabs (for the session switcher): (pid, socket, tabs).
pub fn visit_other_windows(mut found: impl FnMut((u32, PathBuf, Vec<TabInfo>))) {
    let me = std::process::id();
    for window in sockets().into_iter().filter_map(|p| {
        let pid: u32 = p.file_stem()?.to_str()?.parse().ok()?;
        if pid == me {
            return None;
        }
        let r = request(&p, &Request::List).ok()?;
        Some((pid, p, r.tabs))
    }) {
        found(window);
    }
}

const CLI_HELP: &str = "usage: rift-terminal ctl [--pid PID] <command>

  list                          tabs and panes of every Rift process (JSON)
  status                        this process's pid, version, tabs (of all
                                its windows; `window` numbers them from 0)
  blocks --pane ID [--before ID] [--limit N]
                                a pane's command blocks, newest last (at most
                                30; output: last 500 lines, 64 KiB)
  focus [--tab N] [--pane ID]   raise the pane's or tab's window, select the tab
                                (N counts from 0 across windows, as in `list`)
                                or the pane
  split right|down [--cwd DIR]  split the active pane of the focused window
                                                             (control_api = \"full\")
  open [--cwd DIR] [-- CMD…]    new tab in the focused window, optionally
                                running CMD                  (\"full\")
  send-text --pane ID TEXT      type TEXT into a pane         (\"full\")
  request JSON                  send one raw request line, e.g.
                                '{\"cmd\":\"blocks\",\"pane\":3,\"meta\":true}'

The newest Rift process answers unless --pid names one.";

/// `rift-terminal ctl …`. Returns the process exit code.
pub fn cli(args: &[String]) -> i32 {
    let mut args: Vec<String> = args.to_vec();
    let mut pid: Option<String> = None;
    if let Some(i) = args.iter().position(|a| a == "--pid") {
        pid = args.get(i + 1).cloned();
        args.drain(i..(i + 2).min(args.len()));
    }
    let flag = |args: &mut Vec<String>, name: &str| -> Option<String> {
        let i = args.iter().position(|a| a == name)?;
        let v = args.get(i + 1).cloned();
        args.drain(i..(i + 2).min(args.len()));
        v
    };
    let Some(cmd) = args.first().cloned() else {
        println!("{CLI_HELP}");
        return 2;
    };
    if matches!(cmd.as_str(), "help" | "--help" | "-h") {
        println!("{CLI_HELP}");
        return 0;
    }
    let mut rest: Vec<String> = args[1..].to_vec();
    let req = match cmd.as_str() {
        "list" => {
            // every window
            let mut all = Vec::new();
            for p in sockets() {
                if let Ok(r) = request(&p, &Request::Status) {
                    all.push(r);
                }
            }
            println!("{}", serde_json::to_string_pretty(&all).unwrap_or_default());
            return 0;
        }
        "status" => Request::Status,
        "blocks" => {
            let mut number = |name: &str| flag(&mut rest, name).and_then(|v| v.parse::<u64>().ok());
            let Some(pane) = number("--pane") else {
                eprintln!("blocks needs --pane ID");
                return 2;
            };
            Request::Blocks {
                pane,
                before: number("--before"),
                limit: number("--limit").map_or(rift_remote::MAX_BLOCKS, |n| n as usize),
                meta: false,
            }
        }
        "request" => match serde_json::from_str::<Request>(&rest.join(" ")) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("request: not a control request: {e}");
                return 2;
            }
        },
        "focus" => {
            // a given but unusable value is an error, never "focus the
            // current tab"
            let number = |rest: &mut Vec<String>, name: &str| -> Result<Option<u64>, String> {
                let given = rest.iter().any(|a| a == name);
                match flag(rest, name) {
                    None if given => Err(format!("{name} needs a number")),
                    None => Ok(None),
                    Some(v) => v
                        .parse()
                        .map(Some)
                        .map_err(|_| format!("{name} needs a number, got {v:?}")),
                }
            };
            match (number(&mut rest, "--tab"), number(&mut rest, "--pane")) {
                (Ok(tab), Ok(pane)) => Request::Focus {
                    tab: tab.map(|t| t as usize),
                    pane,
                },
                (Err(e), _) | (_, Err(e)) => {
                    eprintln!("focus: {e}");
                    return 2;
                }
            }
        }
        "split" => Request::Split {
            cwd: flag(&mut rest, "--cwd"),
            direction: rest.first().cloned().unwrap_or_else(|| "right".into()),
        },
        "open" => {
            let command = rest
                .iter()
                .position(|a| a == "--")
                .map(|i| rest[i + 1..].join(" "))
                .filter(|c| !c.is_empty());
            Request::Open {
                cwd: flag(&mut rest, "--cwd"),
                command,
            }
        }
        "send-text" => {
            let Some(pane) = flag(&mut rest, "--pane").and_then(|v| v.parse().ok()) else {
                eprintln!("send-text needs --pane ID");
                return 2;
            };
            Request::SendText {
                pane,
                text: rest.join(" "),
            }
        }
        _ => {
            println!("{CLI_HELP}");
            return 2;
        }
    };
    let target = match &pid {
        Some(p) => dir().map(|d| d.join(format!("{p}.sock"))),
        None => sockets().into_iter().next(),
    };
    let Some(target) = target else {
        eprintln!("no running Rift window (or control_api = \"off\")");
        return 1;
    };
    match request(&target, &req) {
        Ok(r) => {
            println!("{}", serde_json::to_string_pretty(&r).unwrap_or_default());
            if r.ok { 0 } else { 1 }
        }
        Err(e) => {
            eprintln!("{}: {e}", target.display());
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_whose_caller_stopped_waiting_is_not_carried_out() {
        let (tx, rx) = mpsc::channel();
        let abandoned = Arc::new(AtomicBool::new(false));
        let pending = Pending {
            request: Request::RemoteStatus,
            reply: tx,
            active: Arc::new(AtomicBool::new(true)),
            abandoned: abandoned.clone(),
            until: std::time::Instant::now() + Duration::from_millis(20),
        };
        assert!(pending.allowed(Level::Remote) && !pending.left().is_zero());
        // the window was too slow: the caller gives up ...
        let r = await_reply(&rx, &abandoned, Duration::from_millis(20));
        assert_eq!(r.error.as_deref(), Some(NO_ANSWER));
        // ... and the window, reaching it late, drops it
        assert!(!pending.allowed(Level::Remote) && pending.left().is_zero());
        // an answer in time stands, and the request stays the window's
        let (tx, rx) = mpsc::channel();
        let abandoned = AtomicBool::new(false);
        tx.send(Response::error("from the window")).unwrap();
        let r = await_reply(&rx, &abandoned, Duration::from_millis(20));
        assert_eq!(r.error.as_deref(), Some("from the window"));
        assert!(!abandoned.load(Ordering::Acquire));
    }

    #[test]
    fn unterminated_requests_stop_at_the_limit() {
        let mut infinite = BufReader::new(std::io::repeat(b'x'));
        assert_eq!(
            read_line_bounded(&mut infinite, MAX_REQUEST)
                .unwrap_err()
                .kind(),
            std::io::ErrorKind::InvalidData
        );
        let mut lines = std::io::Cursor::new(b"one\ntwo\n");
        assert_eq!(
            read_line_bounded(&mut lines, 4).unwrap().as_deref(),
            Some("one\n")
        );
        assert_eq!(
            read_line_bounded(&mut lines, 4).unwrap().as_deref(),
            Some("two\n")
        );
        assert!(read_line_bounded(&mut lines, 4).unwrap().is_none());
    }

    #[test]
    fn dropping_server_revokes_queued_work_and_open_connections() {
        let path = std::env::temp_dir().join(format!("rift-revoke-{}.sock", std::process::id()));
        let (tx, rx) = mpsc::channel();
        let server = start(path.clone(), Level::Full, move |p| {
            let _ = tx.send(p);
        })
        .unwrap();
        let mut peer = UnixStream::connect(&path).unwrap();
        peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        peer.write_all(b"{\"cmd\":\"send-text\",\"pane\":1,\"text\":\"x\"}\n")
            .unwrap();
        let pending = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(pending.allowed(Level::Full));
        assert!(!pending.allowed(Level::Navigate));
        drop(server);
        assert!(!pending.allowed(Level::Full));
        assert!(!path.exists());
        assert_eq!(peer.read(&mut [0]).unwrap(), 0);
        let _ = pending.reply.send(Response::error("revoked"));
        let server = start(path.clone(), Level::Navigate, |p| {
            let _ = p.reply.send(Response {
                ok: true,
                ..Default::default()
            });
        })
        .unwrap();
        assert!(request(&path, &Request::Status).unwrap().ok);
        assert!(
            !pending.allowed(Level::Full),
            "rebinding cannot revive old work"
        );
        drop(server);
    }

    #[test]
    fn delayed_split_and_repeated_requests_are_served() {
        let path = std::env::temp_dir().join(format!("rift-delay-{}.sock", std::process::id()));
        let server = start(path.clone(), Level::Navigate, |p| {
            let _ = p.reply.send(Response {
                ok: true,
                pid: Some(7),
                ..Default::default()
            });
        })
        .unwrap();
        let mut peer = UnixStream::connect(&path).unwrap();
        peer.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let mut lines = BufReader::new(peer.try_clone().unwrap()).lines();
        // first byte arrives after accept
        std::thread::sleep(Duration::from_millis(150));
        peer.write_all(b"{\"cmd\":\"status\"}\n").unwrap();
        let r: Response = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
        assert!(r.ok && r.pid == Some(7));
        // one request split across writes, then a later second request
        peer.write_all(b"{\"cmd\":").unwrap();
        std::thread::sleep(Duration::from_millis(150));
        peer.write_all(b"\"status\"}\n").unwrap();
        let r: Response = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
        assert!(r.ok);
        std::thread::sleep(Duration::from_millis(150));
        peer.write_all(b"{\"cmd\":\"status\"}\n").unwrap();
        let r: Response = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
        assert!(r.ok);
        // a healthy idle connection is still revoked when the server goes
        drop(server);
        assert_eq!(peer.read(&mut [0]).unwrap(), 0);
    }

    #[test]
    fn requests_parse_and_levels_gate() {
        let r: Request = serde_json::from_str(r#"{"cmd":"focus","pane":3}"#).unwrap();
        assert_eq!(
            r,
            Request::Focus {
                tab: None,
                pane: Some(3)
            }
        );
        assert_eq!(r.level(), Level::Navigate);
        let r: Request =
            serde_json::from_str(r#"{"cmd":"send-text","pane":1,"text":"ls\n"}"#).unwrap();
        assert_eq!(r.level(), Level::Full);
        assert!(serde_json::from_str::<Request>(r#"{"cmd":"rm-rf"}"#).is_err());
        let r: Request = serde_json::from_str(r#"{"cmd":"prepare-restart"}"#).unwrap();
        assert_eq!(
            r,
            Request::PrepareRestart {
                token: String::new()
            }
        );
        assert_eq!(r.level(), Level::Navigate);
        // the remote gateway's read: navigate, limit defaults to 30
        let r: Request =
            serde_json::from_str(r#"{"cmd":"blocks","pane":12,"before":null,"limit":5}"#).unwrap();
        assert_eq!(
            r,
            Request::Blocks {
                pane: 12,
                before: None,
                limit: 5,
                meta: false
            }
        );
        assert_eq!(r.level(), Level::Remote);
        // the `done` probe's metadata-only read
        let line = r#"{"cmd":"blocks","pane":3,"limit":4,"meta":true}"#;
        let r: Request = serde_json::from_str(line).unwrap();
        assert_eq!(
            r,
            Request::Blocks {
                pane: 3,
                before: None,
                limit: 4,
                meta: true
            }
        );
        assert_eq!(
            serde_json::to_string(&r).unwrap(),
            r#"{"cmd":"blocks","pane":3,"before":null,"limit":4,"meta":true}"#
        );
        // false is the default and is not written
        let r = Request::Blocks {
            pane: 3,
            before: None,
            limit: 4,
            meta: false,
        };
        assert!(!serde_json::to_string(&r).unwrap().contains("meta"));
        let r: Request = serde_json::from_str(r#"{"cmd":"blocks","pane":3,"before":87}"#).unwrap();
        assert_eq!(
            r,
            Request::Blocks {
                pane: 3,
                before: Some(87),
                limit: 30,
                meta: false
            }
        );
        assert!(serde_json::from_str::<Request>(r#"{"cmd":"blocks"}"#).is_err());
        // the remote gateway's input, exactly as docs/remote-protocol.md shows it
        let line =
            r#"{"cmd":"remote-input","pane":12,"device":"Sam's iPhone","command":"cargo test"}"#;
        let r: Request = serde_json::from_str(line).unwrap();
        assert_eq!(
            r,
            Request::RemoteInput {
                pane: 12,
                device: "Sam's iPhone".into(),
                phone: String::new(),
                command: Some("cargo test".into()),
                keys: None,
                text: None
            }
        );
        assert_eq!(r.level(), Level::Remote);
        assert_eq!(serde_json::to_string(&r).unwrap(), line);
        for line in [
            r#"{"cmd":"remote-input","pane":12,"device":"d","keys":["ctrl+c","enter"]}"#,
            r#"{"cmd":"remote-input","pane":12,"device":"Sam's iPhone","text":":wq"}"#,
            r#"{"cmd":"remote-fit","pane":12,"cols":64,"rows":40}"#,
            r#"{"cmd":"remote-fit","pane":12,"cols":null,"rows":null}"#,
            r#"{"cmd":"remote-tall","pane":12,"rows":1000}"#,
            r#"{"cmd":"remote-tall","pane":12,"rows":null}"#,
            r#"{"cmd":"remote-stream","pane":12,"after":4096}"#,
            r#"{"cmd":"remote-ai-limits"}"#,
            r#"{"cmd":"remote-ai-alerts","since":3}"#,
            r#"{"cmd":"remote-stream","pane":12,"after":null}"#,
            // which phone it is (`pane_owner`)
            r#"{"cmd":"remote-input","pane":12,"device":"d","phone":"p1","text":"x"}"#,
            r#"{"cmd":"remote-paste","pane":12,"device":"d","phone":"p1","text":"x"}"#,
            r#"{"cmd":"remote-mouse","pane":12,"phone":"p1","col":1,"row":2}"#,
            r#"{"cmd":"remote-scroll","pane":12,"phone":"p1","lines":2,"operate":true}"#,
            r#"{"cmd":"remote-fit","pane":12,"phone":"p1","cols":null,"rows":null,"keep":true}"#,
            r#"{"cmd":"remote-take","pane":12,"phone":"p1"}"#,
            r#"{"cmd":"remote-tall","pane":12,"phone":"p1","rows":1000}"#,
            r#"{"cmd":"remote-stream","pane":12,"after":null,"owner":true}"#,
            // an agent's view (`agent_views`), and a message to it
            r#"{"cmd":"remote-stream","pane":12,"after":null,"phone":"p1","owner":true}"#,
            r#"{"cmd":"remote-view","pane":12,"phone":"p1","cols":50,"rows":38,"operate":true,"open":true}"#,
            r#"{"cmd":"remote-unview","pane":12,"phone":"p1"}"#,
            r#"{"cmd":"remote-say","pane":12,"phone":"p1","device":"d","text":"a\nb"}"#,
            r#"{"cmd":"screen","pane":12,"force":false}"#,
            r#"{"cmd":"screen","pane":12,"force":true,"since":41}"#,
            r#"{"cmd":"output","pane":12,"block":86,"from":0,"limit":500}"#,
        ] {
            let r: Request = serde_json::from_str(line).unwrap();
            assert_eq!(serde_json::to_string(&r).unwrap(), line);
            assert_eq!(r.level(), Level::Remote, "{line}");
        }
        assert_eq!(
            serde_json::from_str::<Request>(r#"{"cmd":"screen","pane":3}"#).unwrap(),
            Request::Screen {
                pane: 3,
                force: false,
                since: None
            }
        );
        assert!(serde_json::from_str::<Request>(r#"{"cmd":"remote-input","pane":1}"#).is_err());
        assert!(serde_json::from_str::<Request>(r#"{"cmd":"output","pane":1,"block":2}"#).is_err());
        // blocks travel in the response, omitted when empty
        let resp = Response {
            ok: true,
            blocks: vec![rift_remote::protocol::Block {
                id: 1,
                command: "ls".into(),
                state: rift_remote::protocol::BlockState::Done,
                exit: Some(0),
                duration_ms: 3,
                cwd: None,
                branch: None,
                output: "a\n".into(),
                dropped: 0,
                restored: false,
            }],
            has_older: Some(false),
            oldest: Some(1),
            ..Default::default()
        };
        let line = serde_json::to_string(&resp).unwrap();
        assert_eq!(serde_json::from_str::<Response>(&line).unwrap(), resp);
        // a screen and an output page travel the same way
        let resp = Response {
            ok: true,
            screen: Some(rift_remote::Screen {
                cols: 80,
                rows: 1,
                alt: true,
                cursor: Some([0, 3]),
                fg: Some("d4d4d4".into()),
                bg: Some("1e1e1e".into()),
                rules: vec![(0, "3fb950".into())],
                lines: vec![vec![rift_remote::protocol::Run::plain("vim")]],
                age_ms: Some(4000),
                scrollback: Some(rift_remote::protocol::Scrollback {
                    epoch: 3,
                    first: 10,
                    top: 40,
                }),
            }),
            history: Some(rift_remote::HistoryPage {
                epoch: 3,
                first: 10,
                from: 38,
                lines: vec![vec![rift_remote::protocol::Run::plain("a")]; 2],
                rules: vec![(1, "3fb950".into())],
            }),
            generation: Some(7),
            output: Some(rift_remote::OutputPage {
                from: 2,
                text: "a\n".into(),
                total: 9,
            }),
            ..Default::default()
        };
        let line = serde_json::to_string(&resp).unwrap();
        assert_eq!(serde_json::from_str::<Response>(&line).unwrap(), resp);
        let empty = serde_json::to_string(&Response {
            ok: true,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(empty, r#"{"ok":true}"#);
        // the screen the gateway holds is not sent again
        let same = r#"{"ok":true,"generation":7,"unchanged":true}"#;
        let resp = serde_json::from_str::<Response>(same).unwrap();
        assert!(resp.unchanged && resp.screen.is_none());
        assert_eq!(serde_json::to_string(&resp).unwrap(), same);
        assert_eq!(Level::parse("full"), Level::Full);
        assert_eq!(Level::parse("navigate"), Level::Navigate);
        assert_eq!(Level::parse("Full"), Level::Full);
        for bad in ["nonsense", "false", "", "OFF "] {
            assert_eq!(Level::parse(bad), Level::Off, "{bad:?}");
        }
        // "remote" is no control_api value
        assert_eq!(Level::parse("remote"), Level::Off);
    }

    #[test]
    fn remote_access_opens_only_the_gateways_requests() {
        // off: no socket on macOS; on Linux one for rift:// links only
        let off = if cfg!(target_os = "macos") {
            Level::Off
        } else {
            Level::Links
        };
        assert_eq!(Level::effective("off", false), off);
        let link = Request::OpenLink {
            link: "rift://settings".into(),
        };
        assert_eq!(link.level(), Level::Links);
        assert!(Request::List.level() > Level::Links);
        assert_eq!(Level::effective("off", true), Level::Remote);
        assert_eq!(Level::effective("navigate", true), Level::Navigate);
        assert_eq!(Level::effective("full", true), Level::Full);
        assert_eq!(Level::effective("navigate", false), Level::Navigate);
        assert_eq!(Level::effective("bogus", true), Level::Remote);
        let parse = |s: &str| serde_json::from_str::<Request>(s).unwrap();
        let r = parse(r#"{"cmd":"remote-status"}"#);
        assert_eq!(r, Request::RemoteStatus);
        assert_eq!(r.level(), Level::Remote);
        assert_eq!(
            serde_json::to_string(&r).unwrap(),
            r#"{"cmd":"remote-status"}"#
        );
        for ok in [
            r#"{"cmd":"status"}"#,
            r#"{"cmd":"blocks","pane":1}"#,
            r#"{"cmd":"remote-input","pane":1,"device":"d","keys":["ctrl+c"]}"#,
            r#"{"cmd":"screen","pane":1}"#,
            r#"{"cmd":"output","pane":1,"block":2,"from":0,"limit":10}"#,
            r#"{"cmd":"menu","pane":1,"kind":"changes"}"#,
            r#"{"cmd":"menu","pane":1,"kind":"docker"}"#,
            r#"{"cmd":"remote-reset-elapsed","pane":1,"device":"d"}"#,
            r#"{"cmd":"remote-usage"}"#,
            r#"{"cmd":"diff","pane":1,"path":"a.rs"}"#,
            r#"{"cmd":"complete","pane":1,"line":"ls","cursor":2}"#,
            r#"{"cmd":"remote-open","pane":1,"device":"d","kind":"tab"}"#,
            r#"{"cmd":"remote-open","pane":1,"device":"d","kind":"pane"}"#,
            r#"{"cmd":"remote-close","pane":1,"device":"d","kind":"pane"}"#,
            r#"{"cmd":"remote-close","pane":1,"device":"d","kind":"tab"}"#,
            r#"{"cmd":"remote-restart","pane":1,"device":"d"}"#,
            r#"{"cmd":"remote-scroll","pane":1,"lines":-3,"operate":false}"#,
            r#"{"cmd":"remote-stream","pane":1,"after":null}"#,
            r#"{"cmd":"remote-upload","pane":1,"device":"d","name":"rift-paste-1-00.png"}"#,
        ] {
            assert!(parse(ok).level() <= Level::Remote, "{ok}");
        }
        // a scroll that does not say may not operate
        assert_eq!(
            parse(r#"{"cmd":"remote-scroll","pane":1,"lines":2}"#),
            Request::RemoteScroll {
                pane: 1,
                phone: None,
                lines: 2,
                operate: false
            }
        );
        for denied in [
            r#"{"cmd":"list"}"#,
            r#"{"cmd":"focus","pane":1}"#,
            r#"{"cmd":"prepare-restart"}"#,
            r#"{"cmd":"send-text","pane":1,"text":"x"}"#,
            r#"{"cmd":"split","direction":"right"}"#,
            r#"{"cmd":"open"}"#,
        ] {
            assert!(parse(denied).level() > Level::Remote, "{denied}");
        }
        // over a socket served at Remote: the denial names the level to set
        let path =
            std::env::temp_dir().join(format!("rift-remote-lvl-{}.sock", std::process::id()));
        let server = start(path.clone(), Level::Remote, |p| {
            let _ = p.reply.send(Response {
                ok: true,
                ..Default::default()
            });
        })
        .unwrap();
        assert!(request(&path, &Request::Status).unwrap().ok);
        let r = request(
            &path,
            &Request::Focus {
                tab: None,
                pane: None,
            },
        )
        .unwrap();
        assert!(r.error.unwrap().contains(r#"control_api = "navigate""#));
        let r = request(
            &path,
            &Request::SendText {
                pane: 1,
                text: "x".into(),
            },
        )
        .unwrap();
        assert!(r.error.unwrap().contains(r#"control_api = "full""#));
        drop(server);
    }

    #[test]
    fn socket_round_trip_and_permission_gate() {
        let dir = std::env::temp_dir().join(format!("rift-ctl-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.sock");
        let listener = UnixListener::bind(&path).unwrap();
        std::thread::spawn(move || {
            let (s, _) = listener.accept().unwrap();
            handle_conn(
                Arc::new(s),
                Level::Navigate,
                Arc::new(AtomicBool::new(true)),
                &|p: Pending| {
                    let _ = p.reply.send(Response {
                        ok: true,
                        pid: Some(42),
                        ..Default::default()
                    });
                },
            );
        });
        let mut s = UnixStream::connect(&path).unwrap();
        s.write_all(
            b"{\"cmd\":\"status\"}\n{\"cmd\":\"send-text\",\"pane\":1,\"text\":\"x\"}\nnot json\n",
        )
        .unwrap();
        let mut lines = BufReader::new(s).lines();
        let ok: Response = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
        assert!(ok.ok && ok.pid == Some(42));
        let denied: Response = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
        assert!(!denied.ok && denied.error.unwrap().contains("not allowed"));
        let bad: Response = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
        assert!(bad.error.unwrap().starts_with("bad request"));
        std::fs::remove_dir_all(&dir).ok();
    }

    /// `remote-stream`: the pane's `scrollback` rides the response line and
    /// reaches the gateway on every start the window's frames carry.
    #[test]
    fn a_stream_start_carries_the_panes_scrollback() {
        use rift_remote::{StreamEvent, StreamFeed};
        struct Once(Option<StreamEvent>);
        impl StreamFeed for Once {
            fn next(&mut self, _: Duration) -> StreamEvent {
                self.0.take().unwrap_or(StreamEvent::End(
                    rift_remote::protocol::StreamEndReason::Gone,
                ))
            }
        }
        let dir = std::env::temp_dir().join(format!("rift-ctl-sb-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.sock");
        let listener = UnixListener::bind(&path).unwrap();
        std::thread::spawn(move || {
            let (s, _) = listener.accept().unwrap();
            handle_conn(
                Arc::new(s),
                Level::Remote,
                Arc::new(AtomicBool::new(true)),
                &|p: Pending| {
                    let start = StreamEvent::Start {
                        seq: 7,
                        cols: 80,
                        rows: 24,
                        resume: false,
                        ambiguous_wide: false,
                        scrollback: None,
                        repaint: b"hi".to_vec(),
                    };
                    let _ = p.reply.send(Response {
                        ok: true,
                        scrollback: Some(1234),
                        stream: Some(StreamHandle::new(Box::new(Once(Some(start))))),
                        ..Default::default()
                    });
                },
            );
        });
        let req = Request::RemoteStream {
            pane: 1,
            after: None,
            phone: String::new(),
            owner: true,
        };
        let mut feed = open_stream(&path, &req)
            .map_err(|e| format!("{e:?}"))
            .unwrap();
        assert!(matches!(
            feed.next(Duration::from_secs(5)),
            StreamEvent::Start {
                seq: 7,
                scrollback: Some(1234),
                ..
            }
        ));
        std::fs::remove_dir_all(&dir).ok();
    }

    /// A window whose UI thread hangs still starts a phone's stream with the
    /// pane's present screen; a closed pane has none and leaves nothing
    /// behind; remote access off refuses it, whatever level the socket has;
    /// a pane nobody registered is asked of the UI thread.
    #[cfg(unix)]
    #[test]
    fn a_pane_is_followed_while_the_ui_thread_hangs() {
        use crate::remote_stream::{answer_pending, register, set_remote_access};
        use rift_remote::{StreamEvent, StreamFeed};
        let spawn = |id: u64, text: &str| {
            rift_pty::Session::spawn(rift_pty::SpawnOptions {
                id,
                size: rift_pty::GridSize { cols: 40, rows: 10 },
                cell_size: (8, 16),
                shell: Some("/bin/sh".into()),
                args: vec!["-c".into(), "exec cat".into()],
                working_directory: None,
                env: Default::default(),
                scrollback: 1234,
                observer: Arc::new(|_, _| {}),
                replay: Some((text.as_bytes().to_vec(), Vec::new())),
                service: None,
                kept: None,
                clipboard: rift_pty::ClipboardAccess::Off,
                ambiguous_wide: false,
            })
            .unwrap()
        };
        let path = std::env::temp_dir().join(format!("rift-hang-{}.sock", std::process::id()));
        let (tx, ui) = mpsc::channel();
        // the UI thread takes nothing from its queue unless the test does
        let server = start(path.clone(), Level::Navigate, move |p| {
            if let Some(p) = answer_pending(p) {
                let _ = tx.send(p);
            }
        })
        .unwrap();
        let open = |pane: u64| {
            open_stream(
                &path,
                &Request::RemoteStream {
                    pane,
                    after: None,
                    phone: "p1".into(),
                    owner: true,
                },
            )
        };
        let refused = |pane: u64| match open(pane) {
            Err(StreamRefused::Refused(e)) => e,
            Err(StreamRefused::Io(e)) => panic!("{e}"),
            Ok(_) => panic!("a stream"),
        };

        let session = spawn(1, "on the screen");
        register(1, session.stream_source());
        assert_eq!(refused(1), "remote access is off");
        set_remote_access(true);
        let begun = std::time::Instant::now();
        let mut feed = open(1).map_err(|e| format!("{e:?}")).unwrap();
        let StreamEvent::Start {
            resume: false,
            scrollback: Some(1234),
            repaint,
            ..
        } = feed.next(Duration::from_secs(2))
        else {
            panic!("no fresh start")
        };
        assert!(String::from_utf8_lossy(&repaint).contains("on the screen"));
        assert!(
            begun.elapsed() < Duration::from_secs(2),
            "{:?}",
            begun.elapsed()
        );
        // and what the shell prints from here on
        session.write(b"live\n");
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let mut live = Vec::new();
        while !String::from_utf8_lossy(&live).contains("live") {
            assert!(std::time::Instant::now() < deadline, "no live bytes");
            if let StreamEvent::Bytes { data, .. } = feed.next(Duration::from_millis(100)) {
                live.extend(data);
            }
        }

        // turned off while the socket stays at its level: an open stream
        // ends, a new one is refused; and on again
        set_remote_access(false);
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            assert!(std::time::Instant::now() < deadline, "the stream goes on");
            if let StreamEvent::End(why) = feed.next(Duration::from_millis(100)) {
                assert_eq!(why, rift_remote::protocol::StreamEndReason::Denied);
                break;
            }
        }
        drop(feed);
        assert_eq!(refused(1), "remote access is off");
        set_remote_access(true);

        // the pane's shell started anew: the new one, though the old one
        // closes after it; an open stream goes on with it
        let mut kept = open(1).map_err(|e| format!("{e:?}")).unwrap();
        assert!(matches!(
            kept.next(Duration::from_secs(2)),
            StreamEvent::Start { .. }
        ));
        session.stream_exit(Some(3));
        let again = spawn(1, "the new shell");
        register(1, again.stream_source());
        let old = Arc::downgrade(&session.term);
        drop(session);
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let mut last = Vec::new();
        loop {
            assert!(std::time::Instant::now() < deadline, "no second start");
            match kept.next(Duration::from_millis(100)) {
                StreamEvent::Bytes { data, .. } => last.extend(data),
                StreamEvent::Start {
                    resume, repaint, ..
                } => {
                    assert!(!resume);
                    assert!(String::from_utf8_lossy(&repaint).contains("the new shell"));
                    break;
                }
                StreamEvent::End(why) => panic!("the stream ended: {why:?}"),
                _ => {}
            }
        }
        // the end of the old shell's command came first
        assert!(String::from_utf8_lossy(&last).ends_with("\x1b]133;D;3\x07"));
        drop(kept);
        let mut feed = open(1).map_err(|e| format!("{e:?}")).unwrap();
        assert!(matches!(
            feed.next(Duration::from_secs(2)),
            StreamEvent::Start { repaint, .. }
                if String::from_utf8_lossy(&repaint).contains("the new shell")
        ));
        drop(feed);

        // closed: gone, and its terminal with it
        let term = Arc::downgrade(&again.term);
        drop(again);
        assert_eq!(refused(1), "no such pane");
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while term.strong_count() + old.strong_count() > 0 {
            assert!(
                std::time::Instant::now() < deadline,
                "a closed pane's terminal is still held"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(ui.try_recv().is_err(), "none of it needed the UI thread");

        // an id nobody registered: the UI thread's answer
        let answered = std::thread::spawn(move || {
            let p: Pending = ui.recv_timeout(Duration::from_secs(5)).unwrap();
            assert!(matches!(p.request, Request::RemoteStream { pane: 2, .. }));
            let _ = p.reply.send(Response::error("no such pane"));
        });
        assert_eq!(refused(2), "no such pane");
        answered.join().unwrap();
        set_remote_access(false);
        drop(server);
    }
}
