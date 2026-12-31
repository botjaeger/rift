use crate::input::{self, AppAction, EditorKey};
use crate::pane::{Axis, HandleRect, NodePath, PaneRect, VIEWER_PANE, focus_neighbor};
use crate::state::{ClickTarget, Hit, PaneState, TabState};
use crate::views::completion as completion_view;
use crate::views::completion::CompletionUi;
use crate::views::context_menu::{self, ContextMenuState, MenuAction, MenuItem, MenuPick};
use crate::views::editor::{self, EDITOR_H};
use crate::views::explorer::{ExplorerHit, ExplorerState};
use crate::views::notifications::{Kind as AttentionKind, NotificationsHits, NotificationsState};
use crate::views::palette::{self, MatchedItem, PaletteAction, PaletteState};
use crate::views::review_panel::{ReviewHit, ReviewPanelState};
use crate::views::search::{self, SearchState};
use crate::views::settings::{self, SettingsState};
use crate::views::tabbar;
use crate::views::terminal::{self, GridLayout};
use crate::views::viewer::{ViewerHit, ViewerState};
use crate::views::whats_new::{WhatsNewHits, WhatsNewState};
use rift_core::git::{GitInfo, GitWorker};
use rift_core::{BlockState, Config, Keymap, Theme};
use rift_pty::alacritty_terminal::index::{
    Column as ACol, Line as ALine, Point as APoint, Side as ASide,
};
use rift_pty::alacritty_terminal::selection::{Selection, SelectionType};
use rift_pty::{GridSize, PaneId, Session, SessionEvent, SpawnOptions};
use rift_renderer::glyphon::{TextArea, TextBounds};
use rift_renderer::{Gpu, QuadPipeline, Scene, TextEngine};
use std::sync::Arc;
use std::time::{Duration, Instant};
use unicode_segmentation::UnicodeSegmentation;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};
use winit::keyboard::ModifiersState;
use winit::window::{Window, WindowAttributes, WindowId};

mod a11y_tree;
mod actions;
mod agent_dir;
mod agent_ui;
mod ai_accounts;
mod ai_limits_ui;
mod attention;
mod block_nav;
mod block_tools;
mod chips_ui;
mod cli_agent;
mod click;
mod click_settings;
mod clipboard;
mod command_history;
mod completions;
mod composer;
mod config_apply;
mod confirm;
mod control_requests;
mod dump;
mod editor_keys;
mod event_loop;
mod explorer_menu;
mod find;
mod free_later;
mod ghost_chips;
mod history_ui;
mod hotkey_window;
mod inspector;
mod install_cli;
mod keys;
mod layout;
mod links;
mod mark_mode;
mod md_run;
mod menus;
mod mouse;
mod open_target;
mod owner_ui;
mod palette_ui;
mod pane_drag;
mod pane_life;
mod pane_theme;
mod panels;
mod pipes;
mod profiles;
mod profiles_page;
mod progress;
mod rail;
mod remote_ui;
mod results;
mod review_git;
mod say;
mod scene;
mod script_steps;
mod scroll_bar;
mod secrets;
mod selection;
mod sessions;
mod settings_collections;
mod settings_page;
mod settings_text;
mod settings_ui;
mod shell_widgets;
mod sticky;
mod strip;
mod subshell;
mod tab_colors;
mod tab_groups;
mod tab_info;
mod tab_move;
mod tab_mru;
mod theme_picker;
mod tooltips;
mod update;
mod usage_ui;
mod user_actions;
mod viewer_ui;
mod window_opts;
mod windows;

use ai_accounts::remove_account_text;
use attention::{
    AppNote, AppNoteAction, Attention, TOASTS_MAX, Toast, ToastAction, status_tab_watched,
    status_watched,
};
use clipboard::large_paste_description;
use completions::{CompletionRequest, CompletionWorker};
use config_apply::{config_error_summary, config_errors_note, delete_profile_text};
use confirm::{
    CloseScope, ConfigLeave, ConfirmAction, ConfirmClose, ConfirmFocus, close_description,
    close_text, quit_title, revert_text,
};
use editor_keys::{bracketed_paste_on, key_encoding};
use event_loop::earliest;
#[cfg(target_os = "macos")]
use event_loop::place_traffic_lights;
use free_later::FreeLater;
use keys::{option_meta, press_key};
use open_target::reveal_external;
use pipes::utc_stamp;
use remote_ui::{MAX_RELAY_URL, REMOTE_POLL, RemoteUi};
use scene::{scene_timing, welcome_entries};
pub(crate) use sessions::screen_has_text;
use sessions::{ClosedTab, stamp_submit};
use update::{UpdatePlan, UpdateUi};

pub use subshell::SubshellOffer;

/// Cross-thread wakeups.
#[derive(Debug)]
pub enum UserEvent {
    PtyWakeup(PaneId),
    PtyTitle(PaneId, String),
    PtyExit(PaneId),
    /// The pane entered or left the alternate screen.
    PtyAltScreen(PaneId),
    PtyBell(PaneId),
    /// OSC 52 copy from the program in the pane.
    PtyClipboard(PaneId, String),
    /// OSC 52 read from the program in the pane (`clipboard_access =
    /// "read_write"` only).
    PtyClipboardLoad(PaneId, rift_pty::ClipboardReply),
    /// OSC 4/10/11/12 color query to answer from the theme.
    PtyColorRequest(PaneId, usize, rift_pty::ColorReply),
    PtyWindowOp(PaneId, Vec<Option<u16>>),
    /// The phones' views of agents changed (`agent_views`).
    AgentViews,
    /// [`Self::PtyColorRequest`] of a view's program.
    ViewColorRequest(u64, usize, rift_pty::ColorReply),
    /// The system-wide `global_hotkey` was pressed.
    GlobalHotkey,
    /// macOS's Reduce Transparency or Increase Contrast changed.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    DisplayOptions,
    /// A native menu item was chosen (its id).
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Menu(String),
    /// The manual's description of a command (the inspector's lookup).
    Manual(String, Option<String>),
    /// A `rift://` link to open (macOS Apple Event, a second process's
    /// control request, or the script driver).
    OpenLink(String),
    /// AppKit was asked to quit (the Dock's Quit): quit as ⌘Q does.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    QuitRequested,
    GitStatus(PaneId, Option<GitInfo>),
    PrStatus(PaneId, Option<rift_core::github::PrInfo>),
    DockerStatus(PaneId, Option<rift_core::docker::ComposeInfo>),
    ConfigReloaded,
    ViewerLoaded(Box<crate::views::viewer::ViewerState>),
    /// A block comparison's diff (its generation, the result).
    CompareReady(u64, Box<crate::views::compare::DiffResult>),
    /// The switcher's other-process windows, for the window that asked.
    WindowsLoaded(
        Option<WindowId>,
        Vec<(u32, std::path::PathBuf, Vec<crate::control::TabInfo>)>,
        bool,
    ),
    /// What the panes asked for use (`usage_ui`), by pane.
    UsageRead(std::collections::HashMap<PaneId, Option<rift_core::usage::Usage>>),
    /// The accounts' AI limits, or a step of a sign-in (`ai_limits`).
    AiLimits(crate::ai_limits::Update),
    /// Detached service shells, for the window that asked.
    DetachedLoaded(Option<WindowId>, Vec<rift_pty::ipc::SessionInfo>),
    /// "New worktree tab…" finished, for the window that asked: the new
    /// worktree's directory, or git's message. Inside WSL its tab runs what
    /// the pane that asked does.
    WorktreeAdded(
        Option<WindowId>,
        Option<rift_core::profiles::PaneLaunch>,
        Result<std::path::PathBuf, String>,
    ),
    /// The shell the import was for, and its history.
    HistoryLoaded(String, Vec<String>),
    /// The history pane's Results search `.1` for the window that asked.
    ResultsFound(
        Option<WindowId>,
        u64,
        Box<rift_core::result_search::Outcome>,
    ),
    ShellEnvLoaded(Arc<rift_core::shell_env::ShellEnv>),
    /// Screen reader requests (initial tree, actions).
    Access(accesskit_winit::Event),
    /// A local control API request (see control.rs).
    Control(crate::control::Pending),
    /// A program asked for a notification (OSC 9 / 777 / 99).
    PtyNotify(PaneId, String, String),
    /// The coding agent in command `.1` of pane `.0` works in folder `.2`
    /// (`None`: in the shell's own).
    AgentDir(PaneId, u64, Option<String>),
    /// A desktop notification was clicked, or its Show / Rerun pressed.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    NotificationResponse(crate::notify::Response),
    /// The desktop-notification permission was read or answered.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    NotifyPermission,
    /// Settings › Permissions read the Full Disk Access of the window and the
    /// session service (window, service).
    Permissions(crate::permissions::Access, crate::permissions::Access),
    /// A pane's connection notice (see `SessionEvent::Notice`).
    PtyNotice(String),
    /// A pane's durable shell did not start in the session service.
    PtyServiceFailed(PaneId, rift_pty::ServiceFailure),
    /// A pane's durable shell has its service id now (`SessionEvent::ServiceReady`).
    PtyServiceReady(PaneId),
    /// Code review model for request `.0`; `None` outside a repository.
    ReviewLoaded(u64, Option<Result<rift_core::review::Review, String>>),
    /// A review-panel write finished in its requesting window/repository.
    ReviewWritten(
        Option<winit::window::WindowId>,
        std::path::PathBuf,
        Option<String>,
    ),
    /// The review panel's commit or push finished, for the window that
    /// started it: git's summary, or what it printed on failure.
    ReviewGit(
        Option<winit::window::WindowId>,
        crate::views::review_panel::GitBusy,
        Result<String, String>,
    ),
    /// Completions for completion request `.0`.
    Completions(u64, Vec<rift_core::completion::Completion>),
    /// Rift's own completions for request `.0` while the user's shell or
    /// the remote machine is still asked; `Completions` follows.
    CompletionsPartial(u64, Vec<rift_core::completion::Completion>),
    /// The command an SSH profile's tab `.0` runs, built off the UI thread
    /// (`ssh -G` reads the user's ssh config: up to 2 s).
    SshCommand(PaneId, String),
    /// An update check finished (`true`: asked for, so its answer toasts).
    UpdateChecked(Result<rift_core::update::Manifest, String>, bool),
    /// The other windows an update would restart.
    UpdateSurvey(crate::updater::Survey),
    /// The update is downloaded and installed (or why not); the windows
    /// to restart with this one.
    UpdateInstalled(
        Result<rift_core::update::Pending, String>,
        Vec<(u32, std::path::PathBuf)>,
    ),
    /// The other windows saved their layouts and quit: relaunch (this
    /// window's restart file).
    UpdateReady(std::path::PathBuf),
    /// This process has been up long enough (`App::confirm_start`).
    StartConfirmed,
    /// The update for version `.0` was downloaded ahead of the install
    /// (`Ok(true)`; `Ok(false)`: this copy has nothing to download) or why
    /// not.
    UpdateDownloaded(String, Result<bool, String>),
}

/// A completion key deferred until the pending request is answered.
#[derive(Clone, Copy, Debug, PartialEq)]
enum CompletionIntent {
    /// Tab (or ⌃Space): complete the word, or open the menu
    Tab,
    /// ⌃→
    AcceptGhostWord,
}

/// How much of the ghost text a key accepts.
#[derive(Clone, Copy, Debug, PartialEq)]
enum GhostPart {
    /// → ⌃F ⌃E ⌘→ End at the end of the line
    All,
    /// ⌥→ at the end of the line, ⌃→
    Word,
    /// Tab with `tab_behavior = "autosuggestion"`: a word, or a path a
    /// folder at a time
    Segment,
    /// ⌃⌥→ at the end of the line
    Subword,
}

/// Review-panel writes, applied in order: (operation, path, hunk).
type ReviewOps = Vec<(
    rift_core::review::Op,
    String,
    Option<rift_core::review::HunkId>,
)>;

/// One queued review-panel write: the requesting window, repository and operations.
type ReviewWrite = (
    Option<winit::window::WindowId>,
    std::path::PathBuf,
    ReviewOps,
);

impl From<accesskit_winit::Event> for UserEvent {
    fn from(e: accesskit_winit::Event) -> Self {
        UserEvent::Access(e)
    }
}

/// Spec metrics (logical px).
const SIDE_PAD: f32 = 8.0;
const DEFAULT_FONT_SIZE: f32 = 13.0;

/// Half-period of blinking text (SGR 5), as xterm's default.
const TEXT_BLINK: Duration = Duration::from_millis(600);

/// Shortest gap between frames that program output or the running-command
/// spinner asks for (120 Hz). Each frame locks the terminal the reader thread
/// parses into; unpaced, the spinner redrew back to back and halved output
/// throughput.
const OUTPUT_FRAME: Duration = Duration::from_micros(8333);

/// Find recounts a pane's matches at most this often while it prints.
const SEARCH_LIVE: Duration = Duration::from_millis(100);
const BLINK_INTERVAL: Duration = Duration::from_millis(550);

/// ⌘ held alone this long shows the tabs' numbers (a quick ⌘C never
/// flashes them).
const HINT_DELAY: Duration = Duration::from_millis(300);
const BELL_FLASH: Duration = Duration::from_millis(120);

/// The audible bell plays at most once per this gap.
const BELL_SOUND_GAP: Duration = Duration::from_millis(150);

/// How long the boot placeholder waits for a prompt after the first output.
const BOOT_GRACE: Duration = Duration::from_millis(1500);

/// Longest the placeholder waits for a shell's first readable text after
/// its first bytes (`screen_has_text`).
const BOOT_TEXT_WAIT: Duration = Duration::from_secs(10);

/// Padding inside a split pane (design 02).
const PANE_PAD: f32 = SIDE_PAD;

/// Title bar of a split pane (Warp pane header): title, ⋮ menu, × close.
const PANE_HEADER_H: f32 = 28.0;

/// A pane card's head in the cards layout (the cards design: 32 px).
const CARD_HEADER_H: f32 = 32.0;

/// Pointer travel before a press on a pane header becomes a pane drag.
const PANE_DRAG_SLOP: f32 = 4.0;

/// A split pane being dragged by its title bar.
struct PaneDrag {
    pane: PaneId,
    /// Tab the pane lives in.
    from_tab: usize,
    press: (f32, f32),
    /// Past the slop: drop zones show, release moves the pane.
    live: bool,
    /// Drop target under the pointer (None: release leaves it in place).
    target: Option<PaneDrop>,
    /// Tab under the pointer and since when: held there for
    /// [`TAB_HOVER_OPEN`] it opens, so the pane can land among its panes.
    hover_tab: Option<(usize, Instant)>,
}

/// How long a dragged pane hovers over a tab before that tab opens.
const TAB_HOVER_OPEN: Duration = Duration::from_millis(600);

/// What picking a history row does.
#[derive(Clone, Copy, PartialEq, Eq)]
enum HistoryUse {
    Run,
    Edit,
    RunInSplit,
}

/// A tab being reordered by dragging it along the strip.
#[derive(Clone, Copy)]
struct TabDrag {
    /// Current index (the tab moves as it passes neighbours).
    index: usize,
    /// Index at the press, restored by Esc.
    origin: usize,
    /// Pointer coordinate at the last reorder.
    start: f32,
    /// Pointer coordinate at the press.
    press: f32,
    /// Pointer offset inside the tab at the press (the lifted tab keeps it).
    grab: f32,
    /// Past the slop: the tab lifts and follows the pointer.
    live: bool,
    /// Pointer at the press, both axes: pulling a tab out of the strip
    /// across it lifts it too (`tab_move`: released outside, it moves to
    /// another window).
    at: (f32, f32),
}

/// Where a dragged pane lands on release.
#[derive(Debug, Clone, Copy, PartialEq)]
enum PaneDrop {
    /// Beside a pane of the shown tab, on that edge.
    Pane(PaneId, crate::pane::Edge),
    /// In place of a pane of the same tab (the two trade places).
    Swap(PaneId),
    /// Into another tab (split right of its focused pane).
    Tab(usize),
    /// Out into a tab of its own (the empty tab strip).
    NewTab,
}

struct DragState {
    path: NodePath,
    /// Divider index within the split at `path`.
    index: usize,
    axis: Axis,
    /// Area of the split node being resized.
    area: [f32; 4],
}

/// Armed on left-press over terminal content; becomes a live selection once
/// the pointer moves past a small threshold.
struct PendingSelection {
    pane: PaneId,
    /// Anchor row as an absolute line: a grid `Line` would drift when output
    /// scrolls the screen before the drag starts.
    abs: i64,
    col: ACol,
    side: ASide,
    origin: (f32, f32),
    started: bool,
    /// ⌥-drag: rectangular (column) selection.
    block: bool,
    /// The press focused another pane: its click only focuses, never
    /// selects the block under it.
    focusing: bool,
}

/// A press on a link held back from a mouse-tracking program
/// (`WindowState::link_drag`): pane, press cell, press position.
type LinkDrag = (PaneId, (usize, usize), (f32, f32));

const DOUBLE_CLICK_MS: u128 = 400;
const DRAG_THRESHOLD: f32 = 3.0;

pub struct App {
    /// The window being served: events, drawing and commands act on it.
    /// The others wait in `parked` (`App::enter_window` swaps one in).
    win: Box<WindowState>,
    /// The newest thing a program copied (OSC 52) for phones, numbered
    /// (`remote_clipboard`).
    phone_copy: Option<(u64, String)>,
    /// Memory and processor of the panes a surface shows (`usage_ui`).
    usage: usage_ui::UsageState,
    /// The AI accounts, their limits and a sign-in under way.
    ai_limits: crate::ai_limits::AiLimits,
    /// The tab a sign-in runs in (Settings › AI limits).
    ai_login: Option<PaneId>,
    /// Every other window (in-process, one per ⌘N or restored window).
    parked: Vec<Box<WindowState>>,
    /// Every window's id in the order they were opened (the session file
    /// and the script driver's `window <n>` count in this order).
    window_order: Vec<WindowId>,
    /// The window that last had keyboard focus: menu commands, the global
    /// hotkey and the control socket act on it.
    focused_window: Option<WindowId>,
    /// The Dock tile's badge label as last set (OSC 9;4 progress of the
    /// focused window's active tab).
    dock_badge: Option<String>,
    /// Windows by when they last took focus, newest last (closing one
    /// serves the one before it).
    focus_history: Vec<WindowId>,
    /// Saved windows to open at the next turn of the event loop (an
    /// update's restart files).
    queued_windows: Vec<rift_core::session_state::SavedWindowTabs>,
    /// Last review-panel request id, across every window.
    review_generation: u64,
    proxy: EventLoopProxy<UserEvent>,
    bg_image_opacity: f32,
    /// `[[tab_color_rules]]` resolved at config load (`tab_colors.rs`).
    tab_rules: Vec<rift_core::tab_color::TabColorRule>,
    text: Option<TextEngine>,
    git: Option<GitWorker>,
    /// Where the panes' coding agents work (`agent_dir`).
    agent_dirs: Option<agent_dir::AgentDirWorker>,
    pr_worker: Option<rift_core::github::PrWorker>,
    docker_worker: Option<rift_core::docker::DockerWorker>,
    /// The prompt chips the panes' git and Docker state was last fetched for.
    chips_applied: Vec<rift_core::PromptChip>,
    next_pane: PaneId,
    theme: Theme,
    /// The theme's color scheme as reported to programs (1 dark, 2 light).
    color_scheme: Option<u8>,
    /// The `app_icon` the Dock and the windows show (set on the first
    /// config apply; a change re-applies it).
    applied_icon: Option<rift_core::AppIcon>,
    /// When the last `rift://` links arrived (`app/links.rs` drops a flood).
    link_times: Vec<Instant>,
    /// Links this process was started with (folders named on the command
    /// line): opened once the first window is up (`app/links.rs`).
    pub start_links: Vec<String>,
    /// The profile the first tab runs (`--admin-profile`).
    pub first_profile: Option<String>,
    /// The manual's one-line description per command the inspector asked
    /// about (`None`: it has none), and the lookups still running.
    manual: std::collections::HashMap<String, Option<String>>,
    manual_pending: std::collections::HashSet<String>,
    cell_w: f32,
    /// Why the configured theme did not load (toasted once per change).
    theme_error: Option<String>,
    blink_epoch: Instant,
    config: Config,
    keymap: Keymap,
    clipboard: Option<arboard::Clipboard>,
    /// Imported shell history (shared with the completion thread).
    shell_history: Arc<Vec<String>>,
    /// The shell `shell_history` was (or is being) imported for.
    history_shell: String,
    /// Rift's own command history (`app/command_history.rs`).
    command_history: rift_core::command_history::Store,
    /// Command lines the ghost text's ✕ ignored (`ignored_suggestions`).
    ignored: rift_core::ignored_suggestions::Store,
    font_size: f32,
    line_h: f32,
    _watcher: Option<rift_core::watch::ConfigWatcher>,
    /// `--script` driver (see script.rs).
    script: Option<crate::script::Script>,
    /// `--headless`: the window is never shown, focused or raised, and no
    /// global hotkey is registered (scripts only; `shot` reads offscreen).
    headless: bool,
    /// Clipboard of a headless run: the system clipboard is never touched.
    headless_clipboard: String,
    /// HTML on the headless clipboard ("Copy as HTML"), beside the text.
    headless_clipboard_html: String,
    /// Files on the headless clipboard (script `copyfiles`).
    headless_files: Vec<std::path::PathBuf>,
    /// Script `fault` (headless only): the clipboard backend is unavailable,
    /// or the OS opener is missing, so their failure paths can be verified.
    fault_clipboard: bool,
    fault_opener: bool,
    /// OS appearance is light (drives `sync_os_theme`).
    os_light: bool,
    /// The system's display options for drawing (`display_options`).
    display: crate::display_options::DisplayOptions,
    /// The Settings page shown last, in any window: where Settings opens
    /// again (kept across launches, `settings_page.rs`).
    last_settings_page: crate::views::settings::Page,
    /// Last audible bell: a flood of BELs (`cat` of a binary) plays one sound
    /// per `BELL_SOUND_GAP`, not one process each.
    last_beep: Option<Instant>,
    /// Dock bounces / urgency hints requested (`request_attention`; the
    /// dump counts them, a headless run only counts).
    attention_requests: u32,
    /// Warp-style launch configurations (~/.config/rift/launch_configs).
    launch_configs: Vec<rift_core::launch::LaunchConfig>,
    /// Config files the palette last found unreadable: a toast names them
    /// once, not again on every palette open while the set stays the same.
    launch_skipped: Vec<rift_core::launch::Skipped>,
    /// Commands a launch configuration queued for a pane; sent at its first prompt.
    pending_commands: std::collections::HashMap<PaneId, Vec<String>>,
    /// Shells that ended before their first prompt, for paired phones.
    failed_starts: crate::starting::Failures,
    /// Keys whose press went to a program reporting key events (kitty
    /// flag 2), so their release follows them there.
    keys_down: std::collections::HashSet<(PaneId, String)>,
    /// Transcript id to replay into the next spawned pane (session restore).
    next_replay: Option<String>,
    /// Session-service shell for the next spawned pane to reattach.
    next_attach: Option<u64>,
    /// What the next spawned pane runs (profile, own shell and args);
    /// `None`: the default launch. See `app/profiles.rs`.
    next_launch: Option<rift_core::profiles::PaneLaunch>,
    /// The last spawned pane's launch identity and program, for `new_pane`.
    spawned: Option<(PaneId, rift_core::profiles::PaneLaunch, String)>,
    /// The history pane's Results search (`crate::results`).
    results_worker: crate::results::Worker,
    /// Local control API socket (removed on drop).
    control_server: Option<crate::control::Server>,
    /// Attention center entries, newest last.
    attention: Vec<Attention>,
    next_attention_id: u64,
    /// Attention entries raised by Settings › Notifications › Try it: their
    /// sample command is never rerun.
    test_alerts: std::collections::HashSet<u64>,
    /// Try it's Dock bounce: when it fires.
    try_bounce: Option<Instant>,
    /// Try it's Dock progress: when it started.
    try_progress: Option<Instant>,
    /// Newest finished block already considered per pane.
    attention_seen: std::collections::HashMap<PaneId, rift_core::BlockId>,
    /// Newest finished block written to each pane's transcript.
    transcript_saved: std::collections::HashMap<PaneId, rift_core::BlockId>,
    /// Panes open when saved transcripts were cleared: their restored
    /// blocks are neither saved again nor searched (Results scope).
    transcripts_cleared: std::collections::HashSet<PaneId>,
    /// ssh profiles listed in the palette (config + ~/.ssh/config).
    ssh_profiles: Vec<rift_core::ssh::SshProfile>,
    /// `RIFT_LATENCY_LOG`: log key-to-frame latency of raw keystrokes.
    latency_log: bool,
    /// Raw key sent at .0; .1 = the program's output has arrived since.
    latency_probe: Option<(Instant, bool)>,
    /// The releases What's New lists.
    releases: Vec<rift_core::changelog::Release>,
    /// The tab label's shell name for the configured shell: resolving it
    /// stats the shell binaries, too slow for every frame.
    shell_label: Option<(Option<String>, String)>,
    /// When the session file last took the counted time while a tab was
    /// counting (None while none is): a crash loses at most a minute of it.
    clock_saved: Option<Instant>,
    /// How many tabs were counting at the last wake (a drop saves the file).
    clock_counting: usize,
    /// Every tab's focused pane at the last wake: a change saves the
    /// session file (None until the first wake).
    saved_focus: Option<Vec<PaneId>>,
    /// Aliases/functions/builtins probed from the user's shell (background).
    shell_env: Option<Arc<rift_core::shell_env::ShellEnv>>,
    /// Session file is read/written (off for scripts, and for a Rift run as
    /// administrator).
    persist_session: bool,
    /// Not a script (or one with `RIFT_PERSIST_SESSION`): may take the global
    /// hotkey and finish an update.
    main_launch: bool,
    /// Windows: run as administrator, apart from the ordinary Rift
    /// (`rift_core::sys::is_elevated_apart`).
    admin_apart: bool,
    /// New shells may run in the session service (`durable_sessions`, and
    /// a scripted run only with `RIFT_PERSIST_SESSION`: tests leave no
    /// service behind).
    durable_allowed: bool,
    /// Windows: Rift runs as administrator (the strip's shield).
    elevated: bool,
    /// Settings › Permissions has a probe running (it ends in
    /// `UserEvent::Permissions`).
    permissions_probing: bool,
    /// The check at start waits for the grants: the next answer may post
    /// the Rift Helper notice (`hint_helper_grant`), once.
    helper_grant_check: bool,
    update: UpdateUi,
    /// Remote access: the gateway's status, its start, pairing.
    remote: RemoteUi,
    /// The next look at what the views need of the panes (`agent_ui`).
    views_next: Option<Instant>,
    /// The phones' messages to agents that are being sent, oldest first.
    says: Vec<say::Say>,
    /// A `prepare-restart` request was answered: quit, keeping durable
    /// shells.
    restart_requested: bool,
    next_toast_id: u64,
    /// Queue of the completion thread (started on the first request).
    completion_worker: CompletionWorker<CompletionRequest>,
    /// Latest completion request not yet answered.
    completion_pending: Option<CompletionRequest>,
    /// Key that read the menu or ghost while `completion_pending` was in
    /// flight: applied once, when that request's answer arrives.
    completion_intent: Option<CompletionIntent>,
    /// The pending request follows a typed edit: a menu set to open as
    /// you type (`completions_open_while_typing`) may open on its answer.
    completion_typed: bool,
    /// The next `update_completions` follows a typed edit (set by the
    /// editor keys that type or delete).
    edit_typed: bool,
    /// Counter identifying completion requests.
    completion_gen: u64,
    /// The pending request whose partial answer (Rift's own candidates) is
    /// shown while the shell or remote machine is asked.
    completion_partial: Option<u64>,
    /// The pane the shown completions belong to.
    completion_pane: Option<PaneId>,
    /// Queue of the review writer thread (started on the first write).
    review_writer: Option<std::sync::mpsc::Sender<ReviewWrite>>,
    /// What the review compares against, per repository root, for this
    /// session (absent: Uncommitted).
    review_bases: std::collections::HashMap<std::path::PathBuf, rift_core::review::Base>,
    /// Why config.toml was last rejected (unreadable or invalid). While set,
    /// the live config is the last good one and Settings does not save, so
    /// the user's file is never overwritten with defaults.
    config_error: Option<String>,
    /// Registered `global_hotkey` (re-registered when the setting changes).
    global_hotkey: Option<crate::hotkey::GlobalHotkey>,
    /// Native menu bar and the keybindings it was built for.
    #[cfg(target_os = "macos")]
    menubar: Option<(
        crate::menubar::MenuBar,
        std::collections::BTreeMap<String, String>,
    )>,
    /// The menu bar icon (`remote_access`) while this process runs; the
    /// phone gateway shows its own once no window is left.
    #[cfg(target_os = "macos")]
    status_item: Option<crate::status_item::StatusItem>,
    /// This quit came from "Quit Rift Completely": the phone gateway and
    /// the session service's remaining shells end with the app.
    quit_completely: bool,
}

/// Everything one window owns: its winit window and GPU surface, tabs and
/// panes, overlays, menus, panels and per-frame hit rects. Shared state
/// (config, fonts, workers, the control socket) stays on [`App`].
struct WindowState {
    window: Option<Arc<Window>>,
    gpu: Option<Gpu>,
    quads: Option<QuadPipeline>,
    /// Theme `background_image` (Warp-style), drawn under every layer.
    bg_image: Option<rift_renderer::ImagePipeline>,
    /// Inline images (kitty graphics / iTerm2) on the GPU.
    sprites: Option<rift_renderer::SpritePipeline>,
    tabs: Vec<TabState>,
    active: usize,
    scene: Scene,
    modifiers: ModifiersState,
    /// Left and right Option (Alt) held, where the platform tells them
    /// apart (macOS); both false otherwise.
    alt_sides: (bool, bool),
    hits: Vec<Hit>,
    mouse: (f32, f32),
    /// Where the left button went down, while it is held.
    press_at: Option<(f32, f32)>,
    /// The Settings page this window noted last (`remember_settings_page`).
    noted_page: Option<crate::views::settings::Page>,
    any_running: bool,
    editor_active: bool,
    /// Panes whose command typed while their shell started is due now
    /// (their first prompt came; `take_typed_ahead`).
    typed_ahead_ready: Vec<PaneId>,
    /// Earliest end of a pane's boot-placeholder grace (repaint then).
    boot_until: Option<Instant>,
    drag: Option<DragState>,
    palette: PaletteState,
    palette_results: Vec<MatchedItem>,
    palette_row_hits: Vec<([f32; 4], usize)>,
    /// `[[actions]]` sequences still running (a step waits for its pane).
    action_runs: Vec<user_actions::ActionRun>,
    /// ⌃Tab's most-recently-used switcher while ⌃ is held.
    tab_switcher: Option<tab_mru::TabSwitcher>,
    /// The switcher's rows last frame (a11y).
    tab_switcher_rows: Vec<(usize, [f32; 4])>,
    /// Keyboard selection in the scrollback (mark mode).
    mark: Option<mark_mode::MarkState>,
    /// Accessible names of the settings controls drawn last frame.
    settings_names: Vec<([f32; 4], String)>,
    /// Settings controls Tab can reach, also scrolled away (page coords).
    settings_stops: Vec<(ClickTarget, [f32; 4])>,
    completion: CompletionUi,
    editor_anchor: (f32, f32),
    /// Soft-wrap columns of the active pane's editor (last frame).
    editor_cols: usize,
    /// Find-bar toggle chips: [match case, regex] (last frame).
    search_chips: Vec<[f32; 4]>,
    /// Find-bar buttons: [previous match, next match, close] (last frame;
    /// empty while the block filter edits).
    search_nav: Vec<[f32; 4]>,
    settings: SettingsState,
    slider_drag: Option<(&'static str, [f32; 4])>,
    search: SearchState,
    pending_sel: Option<PendingSelection>,
    /// When a selection dragged past its pane's edge last scrolled it.
    select_scrolled: Option<Instant>,
    last_click: Option<(Instant, (f32, f32), u8)>,
    context_menu: ContextMenuState,
    /// The OS title last set (`apply_window_title`).
    title_applied: Option<String>,
    context_menu_hits: Vec<context_menu::MenuHit>,
    /// The prompt chips' directory / branch picker, its card and rows.
    chip_menu: Option<crate::views::chip_menu::ChipMenu>,
    chip_menu_card: [f32; 4],
    chip_menu_rows: Vec<([f32; 4], usize)>,
    /// "Edit prompt" (Settings › prompt chips) and its last layout.
    prompt_editor: Option<crate::views::prompt_editor::PromptEditor>,
    prompt_editor_layout: crate::views::prompt_editor::Layout,
    /// "Edit toolbar" (Settings › Toolbar buttons, the strip's "Rearrange
    /// toolbar items") and its last layout.
    toolbar_editor: Option<crate::views::toolbar_editor::ToolbarEditor>,
    toolbar_editor_layout: crate::views::toolbar_editor::Layout,
    scroll_accum: f32,
    /// [`Self::scroll_accum`] sideways (wheel reports 66/67).
    scroll_accum_x: f32,
    /// Recently closed tabs (⇧⌘T reopens, newest last).
    closed_tabs: Vec<ClosedTab>,
    /// A block header's copy button just copied (pane, block, when): its
    /// icon shows a check for [`COPIED_SHOWN`].
    copied: Option<(PaneId, rift_core::BlockId, Instant)>,
    /// Next frame is also rendered offscreen and written to this PNG.
    capture: Option<std::path::PathBuf>,
    /// Window has keyboard focus (completion notifications fire only when it doesn't).
    focused: bool,
    /// Pane that was last told it has focus (DECSET 1004), if any.
    focus_pane: Option<PaneId>,
    /// Visual bell flash start.
    bell_flash: Option<Instant>,
    /// Running-process close/quit warning awaiting a decision.
    confirm: Option<ConfirmClose>,
    /// Hint mode labels while active (⇧⌘H).
    hints: Option<HintState>,
    /// Other windows' tabs, fetched when the session switcher opens.
    other_windows: Vec<(u32, std::path::PathBuf, Vec<crate::control::TabInfo>)>,
    /// Detached session-service shells, fetched when the palette opens.
    detached: Vec<rift_pty::ipc::SessionInfo>,
    windows_loading: bool,
    detached_loading: bool,
    /// In-window notification toasts: (attention id, shown since), newest
    /// first; hovering resets the time.
    note_toasts: Vec<(u64, Instant)>,
    note_toast_hits: Vec<crate::views::notifications::ToastHit>,
    /// Rift's own notices (updates) among `note_toasts`: no pane, no inbox
    /// row; they go when their toast goes.
    app_notes: Vec<AppNote>,
    /// Pipe modal target: (pane, block, the block's output text).
    pipe_target: Option<(PaneId, rift_core::BlockId, String)>,
    /// "Save output…" / "Export buffer…": what the typed path gets (its
    /// label and the text, read when the prompt opened).
    save_target: Option<(String, String)>,
    /// The theme picker is open: the theme it previews over, put back
    /// unless one is kept (`theme_picker.rs`).
    theme_preview: Option<theme_picker::Preview>,
    /// The tab colour prompt: the tab it colours, by a pane of it.
    tab_color_target: Option<PaneId>,
    /// "New file…" from the explorer: the directory it goes in.
    new_file_dir: Option<std::path::PathBuf>,
    /// The explorer row a right-click opened the menu on.
    explorer_menu: Option<crate::views::explorer::Row>,
    /// Compare two blocks' outputs (views/compare.rs) and its click targets.
    compare: crate::views::compare::CompareState,
    compare_hits: crate::views::compare::CompareHits,
    /// "New worktree tab…": the active pane's directory and its
    /// repository's main checkout (`None` outside a repository).
    worktree_from: Option<(std::path::PathBuf, Option<std::path::PathBuf>)>,
    /// Screen reader bridge (AccessKit); created before the window shows.
    a11y: Option<accesskit_winit::Adapter>,
    /// Rects behind actionable accessibility nodes (click targets).
    a11y_targets: std::collections::HashMap<accesskit::NodeId, [f32; 4]>,
    /// Last pushed tree (unchanged frames push nothing); empty = resend.
    a11y_fingerprint: String,
    /// Newest finished block announced per pane.
    a11y_done: std::collections::HashMap<PaneId, rift_core::BlockId>,
    a11y_announcement: Option<String>,
    /// [cancel, destructive] button rects of the confirm modal.
    confirm_rects: [[f32; 4]; 3],
    /// What's New modal (views/whats_new.rs) and the releases it lists.
    whats_new: WhatsNewState,
    whats_new_hits: WhatsNewHits,
    /// Notifications popover (views/notifications.rs) under the inbox button.
    notifications: NotificationsState,
    notifications_hits: NotificationsHits,
    /// AI limits popover (views/ai_limits.rs) under the gauge button.
    ai_panel: crate::views::ai_limits::AiPanel,
    ai_panel_hits: crate::views::ai_limits::AiHits,
    /// Settings › AI limits' dialog (views/ai_dialog.rs).
    ai_dialog: Option<crate::views::ai_dialog::AiDialog>,
    ai_dialog_hits: crate::views::ai_dialog::Hits,
    /// Side panels (views/explorer.rs, views/review_panel.rs) and the file
    /// viewer over the pane area, with their last frame's click targets.
    explorer: ExplorerState,
    explorer_hits: Vec<([f32; 4], ExplorerHit)>,
    review: ReviewPanelState,
    review_hits: Vec<([f32; 4], ReviewHit)>,
    /// This frame's prompt chips that do nothing when clicked but explain
    /// themselves on hover (Elapsed: when its clock started).
    info_chips: Vec<([f32; 4], PaneId, rift_core::PromptChip)>,
    /// XTWINOPS state: iconified by a program, the last requested position
    /// (a hidden window reports none), the size before a one-way maximize.
    iconified: bool,
    /// When the last frame was drawn, and the frame output asked for that
    /// waits out [`OUTPUT_FRAME`].
    last_frame: Instant,
    output_frame_due: Option<Instant>,
    /// The active pane printed since find counted its matches, and when
    /// it last counted them (live output recounts at most every
    /// [`SEARCH_LIVE`]).
    search_stale: bool,
    search_counted: Instant,
    fullscreen_op: bool,
    window_pos: Option<(f64, f64)>,
    restore_size: Option<winit::dpi::LogicalSize<f64>>,
    /// The frame last seen while not minimised (Windows gives a minimised
    /// window no size and a place off the screen).
    normal_frame: std::cell::Cell<Option<rift_core::session_state::SavedWindow>>,
    /// The hit rects under the pointer (folded indices into `hits`) and how
    /// often a change of them repainted: hover styling follows the mouse.
    hover_sig: u64,
    hover_repaints: u32,
    /// Every visible block's rows (last frame): a block's header shows its
    /// buttons while the pointer is anywhere on it, so crossing into
    /// another block repaints like entering a hit rect.
    block_spans: Vec<[f32; 4]>,
    /// Unfocused panes the last frame washed (`dim_inactive_panes`; dump).
    dimmed_panes: usize,
    /// What each pane's head drew the last frame (dump).
    pane_heads: Vec<(PaneId, crate::views::pane_header::Head)>,
    /// Tooltips of this frame's controls, in click priority
    /// (`views::tooltip`); a tip with no text blocks the ones under it.
    tips: Vec<crate::views::tooltip::Tip>,
    /// The control under the pointer and since when it rests there.
    tip_hover: Option<([f32; 4], Instant)>,
    /// The tooltip drawn in the last frame.
    tip_shown: Option<crate::views::tooltip::Tip>,
    /// Whole minutes the Elapsed chip showed last (a change repaints it).
    elapsed_minutes: Option<u64>,
    /// Where that tooltip's card and its button were drawn.
    tip_drawn: Option<crate::views::tooltip::Drawn>,
    /// A plain press on a link or an existing file path, acted on at its
    /// release (`click_link`).
    link_press: Option<(PaneId, PressedLink)>,
    /// A left press on a link over a mouse-tracking program, held back from
    /// it: (pane, press cell, press position). A drag past the threshold
    /// hands the gesture to the program from that cell (`hand_link_drag`);
    /// a release without one is a click on the link.
    link_drag: Option<LinkDrag>,
    /// When a shown tooltip last went away (the next one shows at once).
    tip_hidden_at: Option<Instant>,
    /// A press, key or wheel hid it until the pointer moves to another control.
    tip_suppressed: bool,
    /// The pointer is over the window.
    pointer_in: bool,
    /// ⇧⌘I: the command inspector's card shows at the cursor (until the
    /// next key).
    inspect_pinned: bool,
    /// A hidden tab strip (`tab_bar`) slid in over the panes: the pointer
    /// reached the window's top edge and has not left the strip since.
    bar_revealed: bool,
    /// Directory the review model was last requested for.
    review_cwd: Option<String>,
    /// Code "Send to Agent…" holds while its target is picked.
    send_source: Option<crate::views::send_agent::SendSource>,
    /// The link or file path a context menu was opened on: the URL or the
    /// resolved path, the line and column printed with a path, and whether
    /// it is a path.
    link_menu: Option<(String, crate::file_link::At, bool)>,
    /// The code review file a row menu was opened on (`open_review_menu`).
    review_menu: Option<String>,
    /// Last git status poll of the active tab's panes (changes made while a
    /// pane is busy, by an agent or an editor, show without a command
    /// ending), and of its Docker Compose state.
    git_polled: Option<Instant>,
    docker_polled: Option<Instant>,
    /// The pane the last status request saw focused: focusing another
    /// refreshes it at once.
    status_pane: Option<PaneId>,
    viewer: ViewerState,
    viewer_hits: Vec<([f32; 4], ViewerHit)>,
    /// Pane area the viewer covers (last frame).
    viewer_rect: [f32; 4],
    /// The viewer shows `config.toml` beside the Settings page, in the
    /// Settings tab, instead of in a terminal tab's split.
    config_viewer: bool,
    /// The viewer pane (`VIEWER_PANE` leaf) has keyboard focus rather than
    /// its tab's `active_pane` shell.
    viewer_focus: bool,
    /// The tab (`TabState::uid`) whose side panels `explorer` and `review`
    /// show (`App::sync_tab_panels`).
    panels_tab: Option<u64>,
    /// Inline tab rename in progress: (tab index, edited title).
    rename: Option<(usize, String)>,
    /// Tab groups and the header being renamed (`tab_groups`).
    groups: tab_groups::TabGroups,
    /// The vertical rail's search field and panes view (`rail`).
    rail: rail::RailUi,
    /// The rail's rows last frame, described for `dump`.
    rail_dump: Vec<String>,
    /// The strip's tabs last frame (title, status, hint), for `dump`.
    strip_dump: Vec<String>,
    /// Since when the modifiers of `tab_select_1` (⌘) are held alone with no
    /// key pressed: after `HINT_DELAY` the tabs show their numbers.
    hint_hold: Option<Instant>,
    /// What a key or a wheel that took a program back from a phone still
    /// sends: its repeats, the rest of the gesture.
    spent: owner_ui::Spent,
    /// A key was pressed while they are held: no numbers until released.
    hint_spoiled: bool,
    /// The last frame drew the numbers.
    hints_drawn: bool,
    /// Rename text still fully selected (first keystroke replaces it).
    rename_fresh: bool,
    /// Search overlay edits a per-block output filter instead of find.
    filter_editing: bool,
    /// Tab being dragged in the tab bar.
    tab_drag: Option<TabDrag>,
    /// ⌃R command history pane above the command line.
    history: crate::views::history::HistoryPane,
    /// Split pane being moved by its title bar.
    pane_drag: Option<PaneDrag>,
    /// Editor mouse selection in progress (pane).
    editor_drag: Option<PaneId>,
    /// Transient status message (text, shown at).
    /// Status toasts, newest first (`App::toast_as`).
    toasts: Vec<Toast>,
    toast_hits: Vec<crate::views::confirm::ToastHit>,
    /// Editor buffer the shown completions and ghost belong to.
    completion_buffer: String,
    /// The cursor in it.
    completion_cursor: usize,
    /// Mouse button held down while reporting to a mouse-tracking app:
    /// (pane, button code, last reported cell).
    mouse_report: Option<(PaneId, u8, (usize, usize))>,
    /// Last cell a button-less motion report was sent for (mode 1003).
    mouse_hover_cell: Option<(PaneId, (usize, usize))>,
    /// IME composition in progress (preedit text, shown at the cursor).
    preedit: String,
    /// Cursor position of the active pane last frame (IME candidate window).
    ime_spot: Option<(f32, f32)>,
    /// Last position handed to the OS input method.
    ime_area_sent: Option<(f32, f32)>,
    /// Pointer shape currently set on the window.
    cursor_icon: winit::window::CursorIcon,
    /// The drop-down hotkey window's state; `None` for an ordinary window.
    dropdown: Option<hotkey_window::Dropdown>,
    /// Its name ("Rename window…"): its title, saved with the session.
    name: Option<String>,
    /// It floats above other apps' windows, and the `always_on_top` value
    /// last applied (a toggled window keeps its state until that changes).
    on_top: bool,
    on_top_applied: Option<bool>,
    /// The `launch_mode` it opened with.
    launch: rift_core::LaunchMode,
    /// The last window resize, the active grid's size last frame, and the
    /// columns × rows overlay shown since (`resize_overlay`).
    resized_at: Option<Instant>,
    overlay_grid: Option<(usize, usize)>,
    resize_overlay: Option<((usize, usize), Instant)>,
    /// Trackpad pixels toward the next `wheel_zoom` step.
    wheel_zoom_px: f32,
    /// A headless window's place on a pretend desktop (physical px): hidden
    /// windows have no real one, and a dragged tab's release is matched to
    /// the window under it (`tab_move`).
    headless_origin: (f64, f64),
}

/// What a plain press in output landed on (`App::press_link`).
#[derive(Debug, Clone, PartialEq)]
enum PressedLink {
    Url(String),
    /// An existing file or folder (resolved), printed in the output.
    Path(String),
}

/// What a hint label acts on.
#[derive(Debug, Clone, PartialEq)]
enum HintTarget {
    /// A URL or an existing path: open it (⇧: copy it).
    Open(String),
    /// A block header: select it (⇧: copy its output).
    Block(PaneId, rift_core::BlockId),
}

struct HintState {
    /// (label, on-screen rect, target)
    items: Vec<(String, [f32; 4], HintTarget)>,
    /// Label characters typed so far.
    typed: String,
}

/// How long after the start Rift asks whether Rift Helper has Full Disk
/// Access: the session service is up by then.
const HELPER_GRANT_WAIT: Duration = Duration::from_secs(5);

/// How long a header's copy button shows its check after a copy.
const COPIED_SHOWN: Duration = Duration::from_millis(1500);

/// How often the session file takes the counted time while a tab counts.
const CLOCK_SAVE_EVERY: Duration = Duration::from_secs(60);

/// How often the focused window's active tab is asked for its git status
/// (the branch and diff chips, the review panel) between commands.
const GIT_POLL: Duration = Duration::from_secs(3);

/// The same for its Docker Compose state (a `docker compose` call, dearer).
const DOCKER_POLL: Duration = Duration::from_secs(10);

/// A selection dragged past its pane's edge scrolls on this beat...
const SELECT_SCROLL_EVERY: Duration = Duration::from_millis(50);

/// ...by up to this many lines a step (one per line height out).
const SELECT_SCROLL_MAX: usize = 8;

/// The Operate confirmation's description.
const ALLOW_OPERATE: &str =
    "It can run commands and send keys in your tabs. Its open connections reconnect.";

/// The release page when a manifest names none.
const RELEASES_PAGE: &str = "https://github.com/botjaeger/rift-releases/releases";

impl WindowState {
    /// A window not yet created (`App::create_window` fills it in);
    /// `first`: the launch window, which shows What's New after an update.
    fn new(first: bool) -> Self {
        WindowState {
            window: None,
            gpu: None,
            quads: None,
            bg_image: None,
            sprites: None,
            tabs: Vec::new(),
            active: 0,
            scene: Scene::default(),
            modifiers: ModifiersState::empty(),
            alt_sides: (false, false),
            hits: Vec::new(),
            mouse: (0.0, 0.0),
            any_running: false,
            editor_active: false,
            typed_ahead_ready: Vec::new(),
            boot_until: None,
            drag: None,
            palette: PaletteState::default(),
            palette_results: Vec::new(),
            palette_row_hits: Vec::new(),
            action_runs: Vec::new(),
            tab_switcher: None,
            tab_switcher_rows: Vec::new(),
            mark: None,
            settings_names: Vec::new(),
            settings_stops: Vec::new(),
            completion: CompletionUi::default(),
            editor_anchor: (0.0, 0.0),
            editor_cols: 80,
            search_chips: Vec::new(),
            search_nav: Vec::new(),
            settings: SettingsState::default(),
            slider_drag: None,
            search: SearchState::default(),
            pending_sel: None,
            select_scrolled: None,
            last_click: None,
            context_menu: ContextMenuState::default(),
            title_applied: None,
            context_menu_hits: Vec::new(),
            chip_menu: None,
            chip_menu_card: [0.0; 4],
            chip_menu_rows: Vec::new(),
            prompt_editor: None,
            prompt_editor_layout: Default::default(),
            toolbar_editor: None,
            toolbar_editor_layout: Default::default(),
            scroll_accum: 0.0,
            scroll_accum_x: 0.0,
            closed_tabs: Vec::new(),
            copied: None,
            capture: None,
            focused: true,
            focus_pane: None,
            bell_flash: None,
            confirm: None,
            pipe_target: None,
            save_target: None,
            theme_preview: None,
            tab_color_target: None,
            new_file_dir: None,
            explorer_menu: None,
            compare: Default::default(),
            compare_hits: Default::default(),
            worktree_from: None,
            hints: None,
            windows_loading: false,
            detached_loading: false,
            other_windows: Vec::new(),
            detached: Vec::new(),
            note_toasts: Vec::new(),
            app_notes: Vec::new(),
            note_toast_hits: Vec::new(),
            a11y: None,
            a11y_targets: Default::default(),
            a11y_fingerprint: String::new(),
            a11y_done: Default::default(),
            a11y_announcement: None,
            confirm_rects: [[0.0; 4]; 3],
            whats_new: if first {
                WhatsNewState::on_launch()
            } else {
                WhatsNewState::default()
            },
            whats_new_hits: WhatsNewHits::default(),
            notifications: NotificationsState::default(),
            notifications_hits: NotificationsHits::default(),
            ai_panel: Default::default(),
            ai_panel_hits: Default::default(),
            ai_dialog: None,
            ai_dialog_hits: Default::default(),
            explorer: ExplorerState::default(),
            explorer_hits: Vec::new(),
            review: ReviewPanelState::default(),
            review_hits: Vec::new(),
            info_chips: Vec::new(),
            iconified: false,
            last_frame: Instant::now(),
            output_frame_due: None,
            search_stale: false,
            search_counted: Instant::now(),
            fullscreen_op: false,
            window_pos: None,
            restore_size: None,
            normal_frame: std::cell::Cell::new(None),
            hover_sig: 0,
            block_spans: Vec::new(),
            hover_repaints: 0,
            dimmed_panes: 0,
            pane_heads: Vec::new(),
            tips: Vec::new(),
            tip_hover: None,
            tip_shown: None,
            tip_drawn: None,
            elapsed_minutes: None,
            link_press: None,
            link_drag: None,
            tip_hidden_at: None,
            press_at: None,
            noted_page: None,
            tip_suppressed: false,
            pointer_in: true,
            bar_revealed: false,
            inspect_pinned: false,
            review_cwd: None,
            send_source: None,
            link_menu: None,
            review_menu: None,
            git_polled: None,
            docker_polled: None,
            status_pane: None,
            viewer: ViewerState::default(),
            viewer_hits: Vec::new(),
            viewer_rect: [0.0; 4],
            config_viewer: false,
            viewer_focus: false,
            panels_tab: None,
            rename: None,
            rename_fresh: false,
            groups: Default::default(),
            rail: Default::default(),
            rail_dump: Vec::new(),
            strip_dump: Vec::new(),
            hint_hold: None,
            spent: Default::default(),
            hint_spoiled: false,
            hints_drawn: false,
            filter_editing: false,
            tab_drag: None,
            history: Default::default(),
            pane_drag: None,
            editor_drag: None,
            toasts: Vec::new(),
            toast_hits: Vec::new(),
            completion_buffer: String::new(),
            completion_cursor: 0,
            mouse_report: None,
            mouse_hover_cell: None,
            preedit: String::new(),
            ime_spot: None,
            ime_area_sent: None,
            cursor_icon: winit::window::CursorIcon::Default,
            dropdown: None,
            name: None,
            on_top: false,
            on_top_applied: None,
            launch: rift_core::LaunchMode::Default,
            resized_at: None,
            overlay_grid: None,
            resize_overlay: None,
            wheel_zoom_px: 0.0,
            headless_origin: (0.0, 0.0),
        }
    }
}

impl App {
    pub fn new(
        proxy: EventLoopProxy<UserEvent>,
        script: Option<crate::script::Script>,
        headless: bool,
    ) -> Self {
        // scripted runs never touch the user's session file (a script run
        // used to overwrite it)
        let persist_session =
            script.is_none() || std::env::var_os("RIFT_PERSIST_SESSION").is_some();
        // the session service, the session file and the phone gateway belong
        // to the ordinary Rift, which may be open too: one run as
        // administrator keeps its shells in its own process and saves nothing
        #[cfg(windows)]
        let admin_apart = rift_core::sys::is_elevated_apart(None);
        #[cfg(not(windows))]
        let admin_apart = false;
        let main_launch = persist_session;
        let persist_session = persist_session && !admin_apart;
        let durable_allowed = persist_session;
        agent_ui::install(proxy.clone());
        App {
            win: Box::new(WindowState::new(true)),
            parked: Vec::new(),
            window_order: Vec::new(),
            focused_window: None,
            dock_badge: None,
            focus_history: Vec::new(),
            queued_windows: Vec::new(),
            review_generation: 0,
            proxy,
            bg_image_opacity: 1.0,
            tab_rules: Vec::new(),
            text: None,
            git: None,
            agent_dirs: None,
            pr_worker: None,
            docker_worker: None,
            chips_applied: Vec::new(),
            next_pane: 1,
            theme: Theme::default(),
            color_scheme: None,
            applied_icon: None,
            link_times: Vec::new(),
            start_links: Vec::new(),
            first_profile: None,
            manual: std::collections::HashMap::new(),
            manual_pending: std::collections::HashSet::new(),
            cell_w: DEFAULT_FONT_SIZE * 0.6,
            theme_error: None,
            blink_epoch: Instant::now(),
            config: Config::default(),
            keymap: Keymap::from_overrides(&Default::default()),
            clipboard: None,
            shell_history: Arc::default(),
            history_shell: String::new(),
            command_history: command_history::open(script.is_some()),
            ignored: command_history::open_ignored(script.is_some()),
            font_size: DEFAULT_FONT_SIZE,
            line_h: DEFAULT_FONT_SIZE * 1.2,
            _watcher: None,
            script,
            headless,
            headless_clipboard: String::new(),
            headless_clipboard_html: String::new(),
            headless_files: Vec::new(),
            fault_clipboard: false,
            fault_opener: false,
            os_light: false,
            display: crate::display_options::DisplayOptions::default(),
            last_settings_page: crate::views::settings::Page::default(),
            last_beep: None,
            attention_requests: 0,
            launch_configs: Vec::new(),
            launch_skipped: Vec::new(),
            pending_commands: std::collections::HashMap::new(),
            failed_starts: Default::default(),
            keys_down: Default::default(),
            ssh_profiles: Vec::new(),
            next_replay: None,
            next_attach: None,
            next_launch: None,
            spawned: None,
            results_worker: Default::default(),
            control_server: None,
            attention: Vec::new(),
            phone_copy: None,
            usage: Default::default(),
            ai_limits: Default::default(),
            ai_login: None,
            next_attention_id: 0,
            test_alerts: Default::default(),
            try_bounce: None,
            try_progress: None,
            attention_seen: Default::default(),
            transcript_saved: Default::default(),
            transcripts_cleared: Default::default(),
            latency_log: std::env::var_os("RIFT_LATENCY_LOG").is_some(),
            latency_probe: None,
            releases: rift_core::changelog::releases(),
            shell_label: None,
            clock_saved: None,
            clock_counting: 0,
            saved_focus: None,
            shell_env: None,
            persist_session,
            main_launch,
            admin_apart,
            durable_allowed,
            elevated: rift_core::sys::is_elevated(),
            permissions_probing: false,
            helper_grant_check: false,
            update: UpdateUi::default(),
            remote: RemoteUi::default(),
            views_next: None,
            says: Default::default(),
            restart_requested: false,
            next_toast_id: 0,
            config_error: None,
            review_writer: None,
            review_bases: Default::default(),
            completion_worker: CompletionWorker::default(),
            completion_pending: None,
            completion_intent: None,
            completion_typed: false,
            edit_typed: false,
            completion_gen: 0,
            completion_partial: None,
            completion_pane: None,
            global_hotkey: None,
            #[cfg(target_os = "macos")]
            menubar: None,
            #[cfg(target_os = "macos")]
            status_item: None,
            quit_completely: false,
        }
    }

    /// A pane for a new shell, with the editor settings applied (vim mode
    /// was only set on panes that existed when the config was applied).
    fn new_pane(&self, session: Session) -> PaneState {
        let mut pane = PaneState::new(session);
        pane.editor.set_vim_enabled(self.config.vim_mode);
        pane.editor.word_delimiters = self.config.word_delimiters.clone();
        if let Some((_, launch, program)) = self
            .spawned
            .as_ref()
            .filter(|(id, ..)| *id == pane.session.id)
        {
            pane.launch = launch.clone();
            pane.program = program.clone();
        }
        pane.theme = self.launch_theme(&pane.launch);
        pane_theme::sync_query_colors(&pane);
        pane
    }

    /// Option sends Meta for the Option key held now: the left key follows
    /// `option_as_meta`, the right one `right_option_as_meta`. Without side
    /// information (Linux, synthesized input) `option_as_meta` decides.
    fn option_meta(&self) -> bool {
        option_meta(
            self.win.alt_sides,
            self.config.option_as_meta,
            self.config.right_option_meta(),
        )
    }
}

impl App {
    fn find_tab_of_pane(&mut self, pane: PaneId) -> Option<(usize, &mut TabState)> {
        self.win
            .tabs
            .iter_mut()
            .enumerate()
            .find(|(_, t)| t.panes.iter().any(|p| p.session.id == pane))
    }
}

impl App {
    fn active_pane_id(&self) -> Option<PaneId> {
        Some(self.win.tabs.get(self.win.active)?.active()?.session.id)
    }

    /// Keep programs that asked for focus events (DECSET 1004: vim autoread,
    /// tmux) told which pane has focus: focus-out to the pane that lost it
    /// (window deactivated, other pane or tab selected), focus-in to the one
    /// that gained it. Independent of the mouse-reporting setting.
    fn sync_focus(&mut self) {
        use rift_pty::alacritty_terminal::term::TermMode;
        let want = if self.win.focused {
            self.active_pane_id()
        } else {
            None
        };
        if want == self.win.focus_pane {
            return;
        }
        let notify = |tabs: &[TabState], id: PaneId, seq: &[u8]| {
            if let Some(p) = tabs.iter().find_map(|t| t.pane(id))
                && p.session
                    .term
                    .lock()
                    .mode()
                    .contains(TermMode::FOCUS_IN_OUT)
            {
                p.session.write_report(seq);
            }
        };
        if let Some(old) = self.win.focus_pane {
            notify(&self.win.tabs, old, b"\x1b[O");
        }
        if let Some(new) = want {
            notify(&self.win.tabs, new, b"\x1b[I");
        }
        self.win.focus_pane = want;
    }
}

#[cfg(test)]
mod tests {
    /// The explorer and review panel are the active tab's (`TabPanels`):
    /// every way into the app syncs them before reading them, and so does
    /// every function that makes another tab the active one by switching or
    /// spawning. A new entry point or tab switcher that skips the sync shows
    /// one tab's panels over another.
    #[test]
    fn every_entry_point_syncs_the_tab_panels() {
        let sources = crate::source_scan::app_files();
        // the method's lines: up to the next one at the same indent
        let body = |sig: &str| {
            let starts = |l: &str| {
                let l = l.strip_prefix("    ")?;
                Some(l.strip_prefix("pub(super) ").unwrap_or(l).to_owned())
            };
            let mut found = sources.iter().filter_map(|(_, src)| {
                let lines: Vec<&str> = src.lines().collect();
                let is = |l: &&str, head: &str| starts(l).is_some_and(|l| l.starts_with(head));
                let at = lines.iter().position(|l| is(l, sig))?;
                let rest = &lines[at + 1..];
                let end = rest.iter().position(|l| is(l, "fn ")).unwrap_or(rest.len());
                Some(rest[..end].join("\n"))
            });
            let body = found.next().unwrap_or_else(|| panic!("{sig} not found"));
            assert!(found.next().is_none(), "{sig} found twice");
            body
        };
        for sig in [
            "fn window_event(",
            "fn user_event(",
            "fn about_to_wait(",
            "fn redraw(&mut self",
            "fn handle_action(",
            "fn switch_tab(",
            "fn spawn_tab_at(",
        ] {
            assert!(
                body(sig).contains("sync_tab_panels()"),
                "{sig} does not call sync_tab_panels"
            );
        }
    }
}
