use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};
use rift_core::{Color, Theme};
use rift_renderer::glyphon::{Attrs, Buffer, Family, Metrics, Shaping, Weight};
use rift_renderer::{FONT_SANS, Layer, TextEngine, mono_family, text_color};

use crate::input::AppAction;
use crate::state::{ClickTarget, Hit};
use crate::views::components as ui;
use crate::views::icons::{self, Icon};

/// What running a palette row does.
#[derive(Debug, Clone, PartialEq)]
pub enum PaletteAction {
    App(AppAction),
    OpenSettings,
    SwitchTheme(usize),
    /// The active pane's own colour scheme: a theme of the `SwitchTheme`
    /// list, or `None` for the window theme ("Pane theme: default").
    PaneTheme(Option<usize>),
    RunHistory(String),
    /// ⌃R history search: Enter inserts into the editor instead of running.
    InsertCommand(String),
    /// Index into the app's loaded launch configurations.
    Launch(usize),
    ToggleVim,
    /// `mask_secrets` on or off (before sharing a screen, say).
    ToggleMaskSecrets,
    Search,
    OpenHistory,
    /// Session switcher: activate tab `.0`.
    FocusTab(usize),
    /// Session switcher: focus pane `.1` of tab `.0`.
    FocusPane(usize, rift_pty::PaneId),
    /// Session switcher: show block `.2` of pane `.1` in tab `.0`.
    ShowBlock(usize, rift_pty::PaneId, rift_core::BlockId),
    /// Pipe mode: run the typed command with the block output on stdin.
    RunPipe,
    /// Open a new tab connected to ssh profile `.0`.
    Ssh(usize),
    /// Open a tab reattached to session-service shell `.0`.
    AttachService(u64),
    /// Session switcher: raise window `.0` (pid) at tab `.1`, pane `.2`.
    FocusWindow(u32, usize, u64),
    /// Ask to install remote shell integration on ssh profile `.0`.
    SshInstall(usize),
    /// Open launch profile `.1` (a `[[profiles]]` entry).
    Profile(ProfileOpen, String),
    /// New worktree mode: create the typed branch's worktree, open a tab.
    CreateWorktree,
    /// Save mode: write the pending text to the typed path.
    SaveToPath,
    /// "Rename window…": the query becomes the window's name.
    NameWindow,
    /// Code review: compare against this base.
    ReviewBase(rift_core::review::Base),
    /// "Send to Agent…": paste the pending code into this pane.
    SendToPane(rift_pty::PaneId),
    /// Theme picker: keep this theme (config name).
    PickTheme(String),
    /// Tab colour prompt: this colour (none clears it).
    SetTabColor(Option<rift_core::tab_color::TabColor>),
}

/// Where a profile opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileOpen {
    Tab,
    SplitRight,
    SplitDown,
}

/// Palette rows for launch profiles: a new tab, and a split either way.
pub fn profile_items(profiles: &[rift_core::profiles::Profile]) -> Vec<Item> {
    let mut out = Vec::new();
    for (how, verb) in [
        (ProfileOpen::Tab, "New tab"),
        (ProfileOpen::SplitRight, "Split right"),
        (ProfileOpen::SplitDown, "Split down"),
    ] {
        for p in profiles {
            out.push(Item {
                title: format!("{verb}: {}", p.name),
                id: p.command.clone().unwrap_or_default(),
                shortcut: Vec::new(),
                section: Section::Actions,
                action: PaletteAction::Profile(how, p.name.clone()),
                mono_title: false,
            });
        }
    }
    out
}

/// Palette rows for `[[actions]]`: "Action: NAME" with its chord.
pub fn user_action_items(
    actions: &[rift_core::actions::UserAction],
    keymap: &rift_core::Keymap,
) -> Vec<Item> {
    actions
        .iter()
        .enumerate()
        .map(|(i, a)| Item {
            title: format!("Action: {}", a.name.trim()),
            id: String::new(),
            shortcut: keymap
                .preferred(&format!("{}{i}", rift_core::actions::KEYMAP_PREFIX))
                .map(|b| b.chips())
                .unwrap_or_default(),
            section: Section::Actions,
            action: PaletteAction::App(AppAction::UserAction(i as u16)),
            mono_title: false,
        })
        .collect()
}

/// Palette rows for ssh profiles: connect, and install integration.
pub fn ssh_items(profiles: &[rift_core::ssh::SshProfile]) -> Vec<Item> {
    let mut out = Vec::new();
    for (i, p) in profiles.iter().enumerate() {
        out.push(Item {
            title: format!("SSH: {}", p.name),
            id: if p.name == p.host {
                String::new()
            } else {
                p.host.clone()
            },
            shortcut: Vec::new(),
            section: Section::Actions,
            action: PaletteAction::Ssh(i),
            mono_title: false,
        });
    }
    for (i, p) in profiles.iter().enumerate() {
        out.push(Item {
            title: format!("Install Rift shell integration on {}", p.name),
            id: String::new(),
            shortcut: Vec::new(),
            section: Section::Settings,
            action: PaletteAction::SshInstall(i),
            mono_title: false,
        });
    }
    out
}

/// What the modal is searching over (Warp parity: ⌘K / ⌃R).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum PaletteMode {
    #[default]
    Commands,
    History,
    /// ⇧⌘O: tabs, panes and recent blocks of this window.
    Sessions,
    /// Block action: the query is a command; the rows preview the output
    /// that will be its stdin.
    PipeOutput,
    /// "New worktree tab…": the query is the new branch's name; the row
    /// says where its worktree goes.
    NewWorktree,
    /// Code review: what the changes are compared against (Uncommitted,
    /// the default branch, any branch).
    ReviewBase,
    /// "Send to Agent…": the pane that gets the code, agents first.
    SendTarget,
    /// "Save output…" / "Export buffer…": the query is the file's path.
    SavePath,
    /// "Rename window…": the query is the window's name.
    RenameWindow,
    /// The theme picker: every theme, the selected one previewed live.
    Themes,
    /// The tab's colour: a name or any `#rrggbb` typed.
    TabColor,
    /// "Tabs by memory": every tab, the heaviest first.
    TabMemory,
}

impl PaletteMode {
    /// A one-off picker or a free-text query for one action: no
    /// mode chips, and ⇥ and the `# @ >` prefixes do not switch modes.
    pub fn takes_text(self) -> bool {
        matches!(
            self,
            PaletteMode::PipeOutput
                | PaletteMode::NewWorktree
                | PaletteMode::ReviewBase
                | PaletteMode::SendTarget
                | PaletteMode::SavePath
                | PaletteMode::RenameWindow
                | PaletteMode::Themes
                | PaletteMode::TabColor
                | PaletteMode::TabMemory
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Section {
    Actions,
    Settings,
    Recent,
    Tabs,
    Panes,
    Blocks,
    Preview,
    /// Review base picker: Uncommitted and the default branch.
    Base,
    /// Review base picker: every local and remote branch.
    Branches,
    /// Send target picker: panes running a coding agent.
    Agents,
    /// Theme picker: the themes.
    Themes,
}

#[derive(Clone)]
pub struct Item {
    pub title: String,
    pub id: String,
    pub shortcut: Vec<String>,
    pub section: Section,
    pub action: PaletteAction,
    pub mono_title: bool,
}

impl Item {
    /// `id` is the name the action has in config.toml (`[keybindings]`),
    /// not words about the row.
    fn has_code(&self) -> bool {
        matches!(
            self.action,
            PaletteAction::App(_)
                | PaletteAction::Search
                | PaletteAction::OpenHistory
                | PaletteAction::OpenSettings
                | PaletteAction::ToggleVim
                | PaletteAction::ToggleMaskSecrets
                | PaletteAction::Launch(_)
                | PaletteAction::SwitchTheme(_)
                | PaletteAction::PaneTheme(_)
        )
    }

    /// The muted text after the title: `id`, unless it is an action's name.
    /// Those are not shown, but a search finds them ([`rank`]).
    fn detail(&self) -> &str {
        if self.has_code() { "" } else { &self.id }
    }

    /// `query` (three letters or more) is part of the action's name, with
    /// spaces or underscores.
    fn code_matches(&self, query: &str) -> bool {
        let q = query.trim().to_lowercase().replace(' ', "_");
        q.chars().count() >= 3 && self.has_code() && self.id.contains(&q)
    }
}

pub struct MatchedItem {
    pub item: Item,
    pub indices: Vec<u32>,
    pub score: u32,
}

#[derive(Default)]
pub struct PaletteState {
    pub open: bool,
    pub query: String,
    pub selected: usize,
    pub mode: PaletteMode,
    /// The whole query is selected (a prefill such as the worktree
    /// branch's `wt-<n>`): typing replaces it, Backspace clears it.
    pub query_selected: bool,
    /// Opened by ⇧⌘O: Sessions drawn as the session switcher's own modal
    /// (no mode chips, no footer).
    pub switcher: bool,
    /// The switcher's key, as its search row shows it (`⇧⌘O`).
    pub switcher_key: String,
    /// Other windows or kept shells are still being listed (set each
    /// frame): the loading state.
    pub loading: bool,
    /// The save prompt's title and one-line description ("Save block
    /// output", "Write stdout and stderr from git status to a file.").
    pub dialog: Option<(String, String)>,
    /// The folder a relative save path is in (the active pane's).
    pub save_dir: Option<std::path::PathBuf>,
    /// The save prompt names a new empty file (the explorer's New file…).
    pub new_file: bool,
    /// Tabs by memory: the tabs' order once the first numbers came, each by
    /// its focused pane (none before); the rows' numbers, by what the row
    /// does; and the sum.
    pub memory_order: Vec<rift_pty::PaneId>,
    pub memory: Vec<(PaletteAction, super::tab_memory::Numbers)>,
    pub memory_total: String,
}

/// [`render`]'s target for a dialog's body: a click there keeps it open.
pub const HIT_BODY: usize = usize::MAX;
/// [`render`]'s target for a dialog's Cancel: closes it.
pub const HIT_CANCEL: usize = usize::MAX - 1;
/// [`render`]'s target for the theme picker's Apply: keeps the selected
/// theme (a click on a theme only previews it).
pub const HIT_APPLY: usize = usize::MAX - 2;

/// The save prompt's path `typed` resolved: `~` is home, a relative path is
/// in `dir`.
pub fn resolve_save_path(typed: &str, dir: Option<&std::path::Path>) -> std::path::PathBuf {
    let path = expand_home(typed.trim());
    match dir {
        Some(d) if path.is_relative() => d.join(path),
        _ => path,
    }
}

/// The save prompt's validation: `Folder does not exist: ~/code/missing`
/// when `path`'s folder is not there (spec: Save output · error).
pub fn missing_folder(path: &std::path::Path) -> Option<String> {
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty())?;
    (!parent.is_dir()).then(|| {
        format!(
            "Folder does not exist: {}",
            crate::views::editor::shorten_home(&parent.to_string_lossy())
        )
    })
}

impl PaletteState {
    /// Text typed into the query: it replaces a selected query.
    pub fn type_text(&mut self, text: &str) {
        if std::mem::take(&mut self.query_selected) {
            self.query.clear();
        }
        self.query.push_str(text);
    }

    /// Backspace: clears a selected query, else its last grapheme.
    pub fn backspace(&mut self) {
        if std::mem::take(&mut self.query_selected) {
            self.query.clear();
        } else {
            crate::state::pop_grapheme(&mut self.query);
        }
    }
}

/// Each action's name as people read it (the palette's titles), by action
/// name; an action the palette does not list reads as its words
/// (`add_cursor_above` → "Add cursor above"), see [`action_title`].
pub fn action_titles(keymap: &rift_core::Keymap) -> std::collections::HashMap<String, String> {
    let mut titles = std::collections::HashMap::new();
    for item in base_items(&[], &[], keymap) {
        if !item.id.is_empty() {
            titles.entry(item.id).or_insert(item.title);
        }
    }
    titles
}

/// `action`'s title from [`action_titles`], else its words.
pub fn action_title(titles: &std::collections::HashMap<String, String>, action: &str) -> String {
    titles.get(action).cloned().unwrap_or_else(|| {
        let words = action.replace('_', " ");
        let mut chars = words.chars();
        chars
            .next()
            .map(|c| c.to_uppercase().collect::<String>() + chars.as_str())
            .unwrap_or_default()
    })
}

/// The history pane's fixed key (⌃R at the command line; not a keymap
/// action), shown wherever *Command history* is offered.
pub fn history_shortcut() -> Vec<String> {
    rift_core::Binding::parse("ctrl+r")
        .map(|b| b.chips())
        .unwrap_or_default()
}

/// App actions, settings and dynamic launch/theme entries.
pub fn base_items(
    theme_names: &[String],
    launch_names: &[String],
    keymap: &rift_core::Keymap,
) -> Vec<Item> {
    let shortcuts: std::collections::BTreeMap<String, Vec<String>> =
        keymap.display_rows().into_iter().collect();
    let item = |title: &str, id: &str, action: PaletteAction| Item {
        title: title.into(),
        id: id.into(),
        shortcut: shortcuts.get(id).cloned().unwrap_or_default(),
        section: Section::Actions,
        action,
        mono_title: false,
    };

    let mut items = vec![
        item("Find in Terminal", "search", PaletteAction::Search),
        Item {
            shortcut: history_shortcut(),
            ..item("Command History", "history", PaletteAction::OpenHistory)
        },
        item(
            "Go to Tab, Pane or Block",
            "session_switcher",
            PaletteAction::App(AppAction::SessionSwitcher),
        ),
        item(
            "Tabs by Memory",
            "tabs_by_memory",
            PaletteAction::App(AppAction::TabsByMemory),
        ),
        item(
            "AI Limits",
            "ai_limits",
            PaletteAction::App(AppAction::AiLimits),
        ),
        item(
            "Notifications",
            "attention_center",
            PaletteAction::App(AppAction::AttentionCenter),
        ),
        item(
            "Rich Input",
            "rich_input",
            PaletteAction::App(AppAction::RichInput),
        ),
        item(
            "Show Link and Path Hints",
            "hint_mode",
            PaletteAction::App(AppAction::HintMode),
        ),
        item(
            "Send Output to a Command…",
            "pipe_block_output",
            PaletteAction::App(AppAction::PipeBlockOutput),
        ),
        item(
            "Toggle Vertical Tabs",
            "toggle_tab_layout",
            PaletteAction::App(AppAction::ToggleTabLayout),
        ),
        item(
            "Clear Saved Block Transcripts",
            "clear_transcripts",
            PaletteAction::App(AppAction::ClearTranscripts),
        ),
        item(
            "Clear Ignored Suggestions",
            "clear_ignored_suggestions",
            PaletteAction::App(AppAction::ClearIgnoredSuggestions),
        ),
        item("New Tab", "new_tab", PaletteAction::App(AppAction::NewTab)),
        item(
            "New Worktree Tab…",
            "new_worktree_tab",
            PaletteAction::App(AppAction::NewWorktreeTab),
        ),
        item(
            "Reopen Closed Tab",
            "reopen_closed_tab",
            PaletteAction::App(AppAction::ReopenClosedTab),
        ),
        item(
            "Close Pane",
            "close_pane",
            PaletteAction::App(AppAction::ClosePane),
        ),
        item(
            "Next Tab",
            "tab_next",
            PaletteAction::App(AppAction::TabNext),
        ),
        item(
            "Previous Tab",
            "tab_prev",
            PaletteAction::App(AppAction::TabPrev),
        ),
        item(
            "Move Tab Left",
            "move_tab_left",
            PaletteAction::App(AppAction::MoveTabLeft),
        ),
        item(
            "Move Tab Right",
            "move_tab_right",
            PaletteAction::App(AppAction::MoveTabRight),
        ),
        item(
            "Split Pane Right",
            "split_vertical",
            PaletteAction::App(AppAction::SplitRight),
        ),
        item(
            "Split Pane Down",
            "split_horizontal",
            PaletteAction::App(AppAction::SplitDown),
        ),
        item(
            "Focus Pane Left",
            "navigate_left",
            PaletteAction::App(AppAction::FocusLeft),
        ),
        item(
            "Focus Pane Right",
            "navigate_right",
            PaletteAction::App(AppAction::FocusRight),
        ),
        item(
            "Focus Pane Above",
            "navigate_up",
            PaletteAction::App(AppAction::FocusUp),
        ),
        item(
            "Focus Pane Below",
            "navigate_down",
            PaletteAction::App(AppAction::FocusDown),
        ),
        item(
            "Maximize Active Pane",
            "maximize_pane",
            PaletteAction::App(AppAction::MaximizePane),
        ),
        item(
            "Resize Pane Left",
            "resize_pane_left",
            PaletteAction::App(AppAction::ResizePaneLeft),
        ),
        item(
            "Resize Pane Right",
            "resize_pane_right",
            PaletteAction::App(AppAction::ResizePaneRight),
        ),
        item(
            "Resize Pane Up",
            "resize_pane_up",
            PaletteAction::App(AppAction::ResizePaneUp),
        ),
        item(
            "Resize Pane Down",
            "resize_pane_down",
            PaletteAction::App(AppAction::ResizePaneDown),
        ),
        item(
            "Equalize Pane Sizes",
            "equalize_panes",
            PaletteAction::App(AppAction::EqualizePanes),
        ),
        item(
            "Focus Terminal Input",
            "focus_input",
            PaletteAction::App(AppAction::FocusInput),
        ),
        item(
            "Select Previous Block",
            "select_block_prev",
            PaletteAction::App(AppAction::SelectBlockPrev),
        ),
        item(
            "Select Next Block",
            "select_block_next",
            PaletteAction::App(AppAction::SelectBlockNext),
        ),
        item(
            "Toggle Block Bookmark",
            "bookmark_toggle",
            PaletteAction::App(AppAction::BookmarkToggle),
        ),
        item(
            "Previous Bookmark",
            "bookmark_prev",
            PaletteAction::App(AppAction::BookmarkPrev),
        ),
        item(
            "Next Bookmark",
            "bookmark_next",
            PaletteAction::App(AppAction::BookmarkNext),
        ),
        item(
            "Copy Block Command",
            "copy_block_command",
            PaletteAction::App(AppAction::CopyBlockCommand),
        ),
        item(
            "Copy Block Output",
            "copy_block_output",
            PaletteAction::App(AppAction::CopyBlockOutput),
        ),
        item(
            "Reinput Selected Command",
            "reinput",
            PaletteAction::App(AppAction::Reinput),
        ),
        item(
            "Open Block Actions",
            "block_menu",
            PaletteAction::App(AppAction::BlockMenu),
        ),
        item(
            "Clear All Blocks",
            "clear_blocks",
            PaletteAction::App(AppAction::ClearBlocks),
        ),
        item(
            "Scroll One Page Up",
            "scroll_page_up",
            PaletteAction::App(AppAction::ScrollPageUp),
        ),
        item(
            "Scroll One Page Down",
            "scroll_page_down",
            PaletteAction::App(AppAction::ScrollPageDown),
        ),
        item(
            "Scroll to Top",
            "scroll_top",
            PaletteAction::App(AppAction::ScrollTop),
        ),
        item(
            "Scroll to Bottom",
            "scroll_bottom",
            PaletteAction::App(AppAction::ScrollBottom),
        ),
        item(
            "Increase Font Size",
            "font_increase",
            PaletteAction::App(AppAction::FontIncrease),
        ),
        item(
            "Decrease Font Size",
            "font_decrease",
            PaletteAction::App(AppAction::FontDecrease),
        ),
        item(
            "Reset Font Size",
            "font_reset",
            PaletteAction::App(AppAction::FontReset),
        ),
        item(
            "Increase Window Opacity",
            "opacity_increase",
            PaletteAction::App(AppAction::OpacityIncrease),
        ),
        item(
            "Decrease Window Opacity",
            "opacity_decrease",
            PaletteAction::App(AppAction::OpacityDecrease),
        ),
        item(
            "Reset Window Opacity",
            "opacity_reset",
            PaletteAction::App(AppAction::OpacityReset),
        ),
        item(
            "Filter Block Output",
            "filter_block",
            PaletteAction::App(AppAction::FilterBlock),
        ),
        item(
            "Select All",
            "select_all",
            PaletteAction::App(AppAction::SelectAll),
        ),
        item(
            "Rename Tab",
            "rename_tab",
            PaletteAction::App(AppAction::RenameTab),
        ),
        item(
            "Close Other Tabs",
            "close_other_tabs",
            PaletteAction::App(AppAction::CloseOtherTabs),
        ),
        item(
            "Close Tabs to the Right",
            "close_tabs_right",
            PaletteAction::App(AppAction::CloseTabsRight),
        ),
        item(
            "Duplicate Tab",
            "duplicate_tab",
            PaletteAction::App(AppAction::DuplicateTab),
        ),
        item(
            "Group Tab",
            "group_tab",
            PaletteAction::App(AppAction::GroupTab),
        ),
        item(
            "Move Tab to New Window",
            "move_tab_to_new_window",
            PaletteAction::App(AppAction::MoveTabToNewWindow),
        ),
        item(
            "Reset Time on This Tab",
            "reset_tab_timer",
            PaletteAction::App(AppAction::ResetTabTimer),
        ),
        item(
            "Toggle Synchronized Inputs in Tab",
            "toggle_sync_inputs",
            PaletteAction::App(AppAction::ToggleSyncInputs),
        ),
        item(
            "Toggle Read-Only Pane",
            "toggle_read_only",
            PaletteAction::App(AppAction::ToggleReadOnly),
        ),
        item(
            "Restart Pane",
            "restart_pane",
            PaletteAction::App(AppAction::RestartPane),
        ),
        item(
            "Pin or Unpin Tab",
            "pin_tab",
            PaletteAction::App(AppAction::PinTab),
        ),
        item(
            "Search Tabs in the Rail",
            "focus_rail_search",
            PaletteAction::App(AppAction::FocusRailSearch),
        ),
        item(
            "Toggle Rail Rows per Pane",
            "toggle_rail_panes",
            PaletteAction::App(AppAction::ToggleRailPanes),
        ),
        item(
            "Fold or Unfold the Tab Rail",
            "toggle_rail_fold",
            PaletteAction::App(AppAction::ToggleRailFold),
        ),
        item(
            "Save Current Layout as Launch Configuration",
            "save_launch_config",
            PaletteAction::App(AppAction::SaveLaunchConfig),
        ),
        item(
            "New Window",
            "new_window",
            PaletteAction::App(AppAction::NewWindow),
        ),
        item(
            "Toggle Full Screen",
            "toggle_fullscreen",
            PaletteAction::App(AppAction::ToggleFullscreen),
        ),
        item(
            "Toggle Always on Top",
            "toggle_always_on_top",
            PaletteAction::App(AppAction::ToggleAlwaysOnTop),
        ),
        item(
            "Rename Window",
            "rename_window",
            PaletteAction::App(AppAction::RenameWindow),
        ),
        item(
            "Minimize Window",
            "minimize",
            PaletteAction::App(AppAction::Minimize),
        ),
        item("Quit Rift", "quit", PaletteAction::App(AppAction::Quit)),
        item(
            "Open Settings",
            "open_settings",
            PaletteAction::OpenSettings,
        ),
        item(
            "Open Keyboard Shortcuts",
            "open_keybindings",
            PaletteAction::App(AppAction::OpenKeybindings),
        ),
        item(
            "About Rift",
            "open_about",
            PaletteAction::App(AppAction::OpenAbout),
        ),
        item(
            "Check for Updates",
            "check_for_updates",
            PaletteAction::App(AppAction::CheckForUpdates),
        ),
        item(
            "Install 'rift' Command",
            "install_cli",
            PaletteAction::App(AppAction::InstallCli),
        ),
        item(
            "Update Rift",
            "update_rift",
            PaletteAction::App(AppAction::UpdateRift),
        ),
        item(
            "What's New",
            "whats_new",
            PaletteAction::App(AppAction::WhatsNew),
        ),
        item(
            "Theme Picker…",
            "theme_picker",
            PaletteAction::App(AppAction::ThemePicker),
        ),
        item(
            "Cycle Tab Color",
            "cycle_tab_color",
            PaletteAction::App(AppAction::CycleTabColor),
        ),
        item(
            "Set Tab Color…",
            "set_tab_color",
            PaletteAction::App(AppAction::SetTabColor),
        ),
        item(
            "Toggle Sticky Command Header in Pane",
            "toggle_sticky_header",
            PaletteAction::App(AppAction::ToggleStickyHeader),
        ),
        item(
            "Toggle Files",
            "toggle_explorer",
            PaletteAction::App(AppAction::ToggleExplorer),
        ),
        item(
            "Toggle Changes",
            "toggle_review",
            PaletteAction::App(AppAction::ToggleReview),
        ),
        item(
            "Focus Changes",
            "focus_review",
            PaletteAction::App(AppAction::FocusReview),
        ),
    ];
    items.push(Item {
        title: "Toggle Vim Mode".into(),
        id: "toggle_vim".into(),
        shortcut: Vec::new(),
        section: Section::Settings,
        action: PaletteAction::ToggleVim,
        mono_title: false,
    });
    items.push(Item {
        title: "Toggle Secret Masking".into(),
        id: "toggle_mask_secrets".into(),
        shortcut: Vec::new(),
        section: Section::Settings,
        action: PaletteAction::ToggleMaskSecrets,
        mono_title: false,
    });
    for (i, name) in launch_names.iter().enumerate() {
        items.push(Item {
            title: format!("Launch Configuration: {name}"),
            id: "launch".into(),
            shortcut: Vec::new(),
            section: Section::Actions,
            action: PaletteAction::Launch(i),
            mono_title: false,
        });
    }
    for (i, name) in theme_names.iter().enumerate() {
        items.push(Item {
            title: format!("Theme: {name}"),
            id: "set_theme".into(),
            shortcut: Vec::new(),
            section: Section::Settings,
            action: PaletteAction::SwitchTheme(i),
            mono_title: false,
        });
    }
    let pane_themes = std::iter::once((None, "default")).chain(
        theme_names
            .iter()
            .enumerate()
            .map(|(i, n)| (Some(i), n.as_str())),
    );
    for (i, name) in pane_themes {
        items.push(Item {
            title: format!("Pane Theme: {name}"),
            id: "set_pane_theme".into(),
            shortcut: Vec::new(),
            section: Section::Settings,
            action: PaletteAction::PaneTheme(i),
            mono_title: false,
        });
    }
    items
}

/// ⌃R mode: every history entry as an insertable row (newest first).
pub fn history_items(history: &[String]) -> Vec<Item> {
    history
        .iter()
        .rev()
        .take(2000)
        .map(|h| Item {
            // shown masked (`mask_secrets`); the action keeps the command
            title: rift_core::secrets::mask(h).into_owned(),
            id: String::new(),
            shortcut: Vec::new(),
            section: Section::Recent,
            action: PaletteAction::InsertCommand(h.clone()),
            mono_title: true,
        })
        .collect()
}

/// New worktree mode's row: what Enter creates (`main` = the main
/// checkout of the active pane's repository; `None` outside one).
pub fn worktree_items(query: &str, main: Option<&std::path::Path>) -> Vec<MatchedItem> {
    let branch = query.trim();
    let title = match main {
        None => "Not inside a Git repository".to_string(),
        Some(_) if branch.is_empty() => "Type a name for the new branch".to_string(),
        Some(main) => {
            let dir = rift_core::git::worktree_dir(main, branch)
                .map(|d| crate::views::editor::shorten_cwd(&d.to_string_lossy()))
                .unwrap_or_default();
            format!("Create branch {branch} from HEAD in {dir}")
        }
    };
    vec![MatchedItem {
        item: Item {
            title,
            id: String::new(),
            shortcut: Vec::new(),
            section: Section::Actions,
            action: PaletteAction::CreateWorktree,
            mono_title: false,
        },
        indices: Vec::new(),
        score: 0,
    }]
}

/// "Rename window…": one row that names the window what is typed (or,
/// with nothing typed, clears its name).
pub fn rename_window_items(query: &str) -> Vec<MatchedItem> {
    let name = query.trim();
    let title = if name.is_empty() {
        "Clear this window's name".to_string()
    } else {
        format!("Name this window \u{201c}{name}\u{201d}")
    };
    vec![MatchedItem {
        item: Item {
            title,
            id: String::new(),
            shortcut: Vec::new(),
            section: Section::Actions,
            action: PaletteAction::NameWindow,
            mono_title: false,
        },
        indices: Vec::new(),
        score: 0,
    }]
}

/// Theme picker rows: each theme by its label (`names` and `labels` are
/// `theme::available_themes` and `theme::picker_labels`), the one in use
/// marked, narrowed by the query.
pub fn theme_items(
    names: &[String],
    labels: &[String],
    current: &str,
    query: &str,
) -> Vec<MatchedItem> {
    let items: Vec<Item> = names
        .iter()
        .zip(labels)
        .map(|(name, label)| Item {
            title: label.clone(),
            id: if name == current {
                "in use".into()
            } else {
                String::new()
            },
            shortcut: Vec::new(),
            section: Section::Themes,
            action: PaletteAction::PickTheme(name.clone()),
            mono_title: false,
        })
        .collect();
    rank(&items, &[], query)
}

/// Tab colour prompt rows: a typed `#hex` as its one row (none until it is
/// a whole `#rgb` / `#rrggbb`, so Enter sets nothing half-typed), else the
/// six names and "No color" narrowed by the query.
pub fn tab_color_items(query: &str) -> Vec<MatchedItem> {
    use rift_core::tab_color::{NAMES, TabColor};
    let typed = query.trim();
    if typed.starts_with('#') {
        return TabColor::parse(typed)
            .map(|c| MatchedItem {
                item: Item {
                    title: format!("Set tab color {}", c.to_config()),
                    id: String::new(),
                    shortcut: Vec::new(),
                    section: Section::Actions,
                    action: PaletteAction::SetTabColor(Some(c)),
                    mono_title: false,
                },
                indices: Vec::new(),
                score: 0,
            })
            .into_iter()
            .collect();
    }
    let mut items: Vec<Item> = NAMES
        .iter()
        .enumerate()
        .map(|(i, n)| Item {
            title: format!("{}{}", n[..1].to_uppercase(), &n[1..]),
            id: String::new(),
            shortcut: Vec::new(),
            section: Section::Actions,
            action: PaletteAction::SetTabColor(Some(TabColor::Named(i))),
            mono_title: false,
        })
        .collect();
    items.push(Item {
        title: "No color".into(),
        id: String::new(),
        shortcut: Vec::new(),
        section: Section::Actions,
        action: PaletteAction::SetTabColor(None),
        mono_title: false,
    });
    rank(&items, &[], typed)
}

/// Save mode's row: where the text goes (`~` is the home directory), and
/// whether a file is there already (it is replaced).
pub fn save_items(query: &str, what: &str) -> Vec<MatchedItem> {
    let path = query.trim();
    let title = if path.is_empty() {
        format!("Type a path to save {what}")
    } else {
        let full = expand_home(path);
        if full.is_dir() {
            format!(
                "{} is a directory",
                crate::views::editor::shorten_home(path)
            )
        } else if full.exists() {
            format!(
                "Replace {} with {what}",
                crate::views::editor::shorten_home(path)
            )
        } else {
            format!(
                "Save {what} to {}",
                crate::views::editor::shorten_home(path)
            )
        }
    };
    vec![MatchedItem {
        item: Item {
            title,
            id: String::new(),
            shortcut: Vec::new(),
            section: Section::Actions,
            action: PaletteAction::SaveToPath,
            mono_title: false,
        },
        indices: Vec::new(),
        score: 0,
    }]
}

/// New-file prompt's row (explorer "New file…"): the file it creates
/// (`path` is what the typed text resolves to), or why it cannot.
pub fn new_file_items(path: Result<&std::path::Path, &str>) -> Vec<MatchedItem> {
    let title = match path {
        Err(why) => {
            let mut why = why.to_string();
            if let Some(first) = why.get_mut(..1) {
                first.make_ascii_uppercase();
            }
            why
        }
        Ok(p) => {
            let shown = crate::views::editor::shorten_home(&p.to_string_lossy());
            if p.exists() {
                format!("{shown} already exists")
            } else {
                format!("Create {shown}")
            }
        }
    };
    vec![MatchedItem {
        item: Item {
            title,
            id: String::new(),
            shortcut: Vec::new(),
            section: Section::Actions,
            action: PaletteAction::SaveToPath,
            mono_title: false,
        },
        indices: Vec::new(),
        score: 0,
    }]
}

/// `path` with a leading `~/` (or a lone `~`) as the home directory.
pub fn expand_home(path: &str) -> std::path::PathBuf {
    let home = rift_core::sys::home_os().map(std::path::PathBuf::from);
    match (path.strip_prefix("~/"), home) {
        (Some(rest), Some(home)) => home.join(rest),
        (None, Some(home)) if path == "~" => home,
        _ => std::path::PathBuf::from(path),
    }
}

/// Pipe mode rows: what runs, then a preview of the stdin text.
pub fn pipe_items(query: &str, output: &str) -> Vec<MatchedItem> {
    let lines: Vec<&str> = output.lines().collect();
    let row = |title: String, section: Section, mono_title: bool| MatchedItem {
        item: Item {
            title,
            id: String::new(),
            shortcut: Vec::new(),
            section,
            action: PaletteAction::RunPipe,
            mono_title,
        },
        indices: Vec::new(),
        score: 0,
    };
    let head = if query.trim().is_empty() {
        format!(
            "Type a command to receive {} on stdin",
            counted(lines.len(), "line")
        )
    } else {
        format!(
            "Run `{}` with {} on stdin",
            query.trim(),
            counted(lines.len(), "line")
        )
    };
    let mut out = vec![row(head, Section::Actions, false)];
    for l in lines.iter().take(6) {
        out.push(row(l.to_string(), Section::Preview, true));
    }
    if lines.len() > 6 {
        out.push(row(
            format!("… {} more lines", lines.len() - 6),
            Section::Preview,
            false,
        ));
    }
    out
}

/// The shell command that runs `command` with `file` as its stdin. The
/// output is never interpolated into the command line, only the (quoted)
/// path of a private file holding it.
pub fn pipe_command(command: &str, file: &str, shell: &str) -> Option<String> {
    let kind = rift_core::shell_env::ShellKind::from_program(shell);
    rift_core::shell_quote::with_input(kind, command, file)
}

/// Fuzzy-rank items + recent history against the query.
pub fn rank(items: &[Item], history: &[String], query: &str) -> Vec<MatchedItem> {
    let mut all: Vec<Item> = items.to_vec();
    for h in history.iter().rev().take(20) {
        all.push(Item {
            // shown masked (`mask_secrets`); the action keeps the command
            title: rift_core::secrets::mask(h).into_owned(),
            id: String::new(),
            shortcut: Vec::new(),
            section: Section::Recent,
            action: PaletteAction::RunHistory(h.clone()),
            mono_title: true,
        });
    }

    if query.is_empty() {
        return all
            .into_iter()
            .map(|item| MatchedItem {
                item,
                indices: vec![],
                score: 0,
            })
            .collect();
    }

    let mut matcher = Matcher::new(Config::DEFAULT);
    let pattern = Pattern::parse(query, CaseMatching::Ignore, Normalization::Smart);
    let mut out: Vec<MatchedItem> = all
        .into_iter()
        .filter_map(|item| {
            let mut buf = Vec::new();
            let hay = Utf32Str::new(&item.title, &mut buf);
            let mut indices = Vec::new();
            // an action found by its name in config.toml only comes last
            let score = pattern
                .indices(hay, &mut matcher, &mut indices)
                .or_else(|| {
                    indices.clear();
                    item.code_matches(query).then_some(0)
                })?;
            Some(MatchedItem {
                item,
                indices,
                score,
            })
        })
        .collect();
    out.sort_by_key(|a| std::cmp::Reverse(a.score));
    out
}

const MODAL_W: f32 = 640.0;
/// The session switcher's width (spec: `max-w-xl`).
const SWITCHER_W: f32 = 576.0;
const ROW_H: f32 = ui::ROW_H_TALL;
const SECTION_H: f32 = 28.0;
const SEARCH_H: f32 = 48.0;
/// The session switcher's search row (spec: `h-11`).
const SWITCHER_SEARCH_H: f32 = 44.0;
const MODES_H: f32 = 40.0;
const FOOTER_H: f32 = 34.0;
/// Placeholder rows under the results while more are being listed.
const SKELETON_ROWS: usize = 2;

/// The palette's switchable modes, their chip labels and typed prefixes.
pub const MODES: [(PaletteMode, &str, char); 3] = [
    (PaletteMode::Commands, "Actions", '>'),
    (PaletteMode::History, "History", '#'),
    (PaletteMode::Sessions, "Tabs", '@'),
];

/// The mode a typed prefix switches to (`#` history, `@` sessions, `>`
/// actions).
pub fn mode_for_prefix(c: char) -> Option<PaletteMode> {
    MODES.iter().find(|m| m.2 == c).map(|m| m.0)
}

/// ⇥: the next switchable mode, wrapping.
pub fn next_mode(mode: PaletteMode) -> PaletteMode {
    let i = MODES.iter().position(|m| m.0 == mode).unwrap_or(0);
    MODES[(i + 1) % MODES.len()].0
}

pub(crate) use super::components::{mono, sans};

/// The empty state's title and hint in `state`'s mode (spec: Command
/// palette · empty, Session switcher · empty).
fn empty_copy(state: &PaletteState) -> (&'static str, &'static str) {
    match state.mode {
        PaletteMode::Sessions if state.switcher => (
            "No matching tabs, panes, or blocks",
            "Try a folder name, branch, or command from an open session.",
        ),
        PaletteMode::Sessions => (
            "No matches",
            "Try a folder name or command, or type > for actions or # for history.",
        ),
        PaletteMode::History => (
            "No matches",
            "Try fewer letters, or type > for actions or @ for tabs.",
        ),
        PaletteMode::Commands => (
            "No matches",
            "Try a shorter action name, or type # for history or @ for tabs.",
        ),
        _ => ("No matches", "Try fewer letters."),
    }
}

/// Render the palette modal over a dimmed backdrop: the query, the mode
/// chips, grouped rows with icons and shortcut caps, and a key-hint footer;
/// its empty (no matches) and loading (still listing) states. ⇧⌘O draws
/// Sessions as the session switcher; the save prompt and the theme picker
/// are dialogs of their own. Row targets go to `row_hits` as (row_rect,
/// index); mode chips to `hits`.
#[allow(clippy::too_many_arguments)]
pub fn render(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    state: &PaletteState,
    results: &[MatchedItem],
    w: f32,
    h: f32,
    blink_on: bool,
    hits: &mut Vec<Hit>,
    row_hits: &mut Vec<([f32; 4], usize)>,
) {
    match state.mode {
        PaletteMode::SavePath => {
            return render_save(
                layer, engine, theme, state, results, w, h, blink_on, row_hits,
            );
        }
        PaletteMode::Themes => {
            return render_themes(layer, engine, theme, state, results, w, h, row_hits);
        }
        PaletteMode::TabMemory => {
            return super::tab_memory::render(
                layer, engine, theme, state, results, w, h, blink_on, row_hits,
            );
        }
        _ => {}
    }
    layer.rect([0.0, 0.0], [w, h], Color::BLACK.with_alpha(0.4), 0.0);
    let switcher = state.switcher && state.mode == PaletteMode::Sessions;
    let radius = super::confirm::card_radius();
    // still listing (other windows, kept shells): Sessions and Actions wait
    let loading = state.loading
        && matches!(state.mode, PaletteMode::Sessions | PaletteMode::Commands)
        && !switcher;

    // the modal narrows with the window (16px margin each side)
    let modal_w = if switcher { SWITCHER_W } else { MODAL_W }.min((w - 32.0).max(160.0));
    let mx = ((w - modal_w) / 2.0).round();
    let my = crate::views::tabbar::bar_h() + 54.0;
    let search_h = if switcher {
        SWITCHER_SEARCH_H
    } else {
        SEARCH_H
    };
    let modes_h = if state.mode.takes_text() || switcher {
        0.0
    } else {
        MODES_H
    };
    let footer_h = if switcher { 0.0 } else { FOOTER_H };
    let skeleton = if loading { SKELETON_ROWS } else { 0 };

    // Keep the keyboard-selected row visible when the result list is longer
    // than the modal. Row hit indices remain absolute into `results`.
    // (fewer rows when the window is short: the modal must fit under the tab bar)
    let room = h - my - search_h - modes_h - footer_h - 14.0 - 8.0 - SECTION_H;
    let max_rows = ((room / ROW_H).max(0.0) as usize)
        .saturating_sub(skeleton)
        .clamp(1, 9);
    let shown = results.len().min(max_rows);
    let start = state
        .selected
        .saturating_add(1)
        .saturating_sub(max_rows)
        .min(results.len().saturating_sub(shown));
    let visible = &results[start..start + shown];
    let section_of = |s: Section| match s {
        // the switcher lists tabs and panes under one heading
        Section::Panes if switcher => Section::Tabs,
        s => s,
    };
    // the Actions chip already names a list that starts with actions
    let named = |s: Section, first: bool| {
        !(first && !loading && s == Section::Actions && state.mode == PaletteMode::Commands)
    };
    let mut list_h = 6.0 * 2.0;
    let mut last_section = None;
    for m in visible {
        let s = section_of(m.item.section);
        if last_section != Some(s) && named(s, last_section.is_none()) {
            list_h += SECTION_H;
        }
        last_section = Some(s);
        list_h += ROW_H;
    }
    list_h += skeleton as f32 * ROW_H;
    let (empty_title, empty_hint) = empty_copy(state);
    // no results: the empty state (icon, title, what to try)
    let empty = visible.is_empty() && !loading;
    if empty {
        list_h = ui::overlay_empty_height(engine, modal_w, empty_hint);
    }
    let modal_h = search_h + modes_h + list_h + footer_h;

    layer.shadow(
        [mx, my + 12.0],
        [modal_w, modal_h],
        Color::BLACK.with_alpha(0.55),
        radius,
        24.0,
    );
    layer.bordered(
        [mx, my],
        [modal_w, modal_h],
        theme.surface,
        theme.border,
        radius,
        1.0,
    );
    layer.set_clip(Some((
        [mx + 1.0, my + 1.0, modal_w - 2.0, modal_h - 2.0],
        radius - 1.0,
    )));

    // ── search row: magnifier (a spinner while loading), query, esc ──
    let cy = my + search_h / 2.0;
    let qsize = if switcher { ui::UI_MD } else { 15.0 };
    let icon_c = [mx + 16.0 + 8.0, cy];
    if loading {
        crate::views::glyphs::draw_spinner(layer, icon_c, 14.0, theme.accent);
    } else {
        let ink = if switcher {
            theme.accent
        } else {
            theme.text_dim
        };
        icons::draw(layer, Icon::Search, icon_c, 16.0, ink);
    }
    let qx = mx + 16.0 + 16.0 + 10.0;
    let qtop = ui::text_top(my, search_h, qsize);
    if !state.query.is_empty() {
        if state.query_selected {
            let qw = engine.measure(&state.query, qsize, FONT_SANS, Weight::NORMAL);
            layer.rect(
                [qx - 1.0, cy - qsize * 0.67],
                [qw + 2.0, qsize * 1.34],
                theme.selection,
                2.0,
            );
        }
        layer.text(
            sans(engine, &state.query, qsize, Weight::NORMAL),
            qx,
            qtop,
            theme.text_bright,
        );
    } else {
        // "⏎ keeps" reads "Enter keeps" off macOS
        let placeholder = rift_core::keybindings::words_for(
            placeholder(state.mode),
            rift_core::keybindings::Platform::current(),
        );
        layer.text(
            sans(engine, &placeholder, qsize, Weight::NORMAL),
            qx + 4.0,
            qtop,
            theme.text_dim,
        );
    }
    if blink_on {
        let qw = engine.measure(&state.query, qsize, FONT_SANS, Weight::NORMAL);
        layer.rect(
            [qx + qw + 1.0, cy - qsize * 0.6],
            [2.0, qsize * 1.2],
            theme.accent,
            0.0,
        );
    }
    // the switcher's own key (else esc), then the count or "Searching…"
    let key = if switcher && !state.switcher_key.is_empty() {
        state.switcher_key.as_str()
    } else {
        "esc"
    };
    let esc_w = ui::key_cap_width(engine, key);
    let esc_x = mx + modal_w - 16.0 - esc_w;
    ui::key_cap(layer, engine, theme, key, esc_x, cy);
    let qw_now = engine.measure(&state.query, qsize, FONT_SANS, Weight::NORMAL);
    let (note, note_ink) = if loading {
        ("Searching…".to_string(), theme.accent)
    } else {
        (counted(results.len(), "result"), theme.text_dim)
    };
    let cw = engine.measure(&note, ui::UI_XS, FONT_SANS, Weight::NORMAL);
    // only a filtered list is counted: the whole catalogue's size says
    // nothing, and the empty state says it already
    let counted_list = !state.query.trim().is_empty() && !empty && !switcher;
    if (loading || counted_list) && qx + qw_now + 24.0 < esc_x - 12.0 - cw {
        layer.text(
            sans(engine, &note, ui::UI_XS, Weight::NORMAL),
            esc_x - 12.0 - cw,
            ui::text_top(my, search_h, ui::UI_XS),
            note_ink,
        );
    }
    layer.hline(
        mx + 1.0,
        my + search_h,
        modal_w - 2.0,
        1.0,
        theme.hairline(),
    );

    // ── mode chips ──
    if modes_h > 0.0 {
        let ccy = my + search_h + MODES_H / 2.0;
        let mut cx = mx + 12.0;
        for (i, (mode, label, _)) in MODES.iter().enumerate() {
            let on = state.mode == *mode;
            let lw = engine.measure(label, 12.0, FONT_SANS, Weight::MEDIUM);
            let r = [cx, ccy - 12.0, 10.0 + lw + 10.0, 24.0];
            let ink = ui::choice(layer, theme, r, on, false);
            layer.text(
                sans(engine, label, 12.0, Weight::MEDIUM),
                r[0] + 10.0,
                ccy - 8.1,
                ink,
            );
            hits.push(Hit {
                rect: r,
                target: ClickTarget::PaletteMode(i as u8),
            });
            cx += r[2] + 4.0;
        }
        layer.hline(
            mx + 1.0,
            my + search_h + MODES_H,
            modal_w - 2.0,
            1.0,
            theme.hairline(),
        );
    }

    // ── results ──
    let mut y = my + search_h + modes_h + 6.0;
    if empty {
        ui::overlay_empty(
            layer,
            engine,
            theme,
            [mx, my + search_h + modes_h, modal_w, list_h],
            Icon::Search,
            empty_title,
            empty_hint,
        );
    }
    let mut last_section = None;
    for (visible_i, m) in visible.iter().enumerate() {
        let i = start + visible_i;
        let section = section_of(m.item.section);
        if last_section != Some(section) && named(section, last_section.is_none()) {
            let label = match section {
                Section::Actions => match state.mode {
                    PaletteMode::History => "HISTORY",
                    _ => "ACTIONS",
                },
                Section::Settings => "SETTINGS",
                Section::Recent => "RECENT COMMANDS",
                Section::Tabs if switcher => "TABS & PANES",
                Section::Tabs => "TABS",
                Section::Panes if state.mode == PaletteMode::SendTarget => "OTHER PANES",
                Section::Panes => "PANES",
                Section::Blocks => "RECENT BLOCKS",
                Section::Preview => "OUTPUT (STDIN)",
                Section::Base => "COMPARE AGAINST",
                Section::Branches => "BRANCHES",
                Section::Agents => "AGENTS",
                Section::Themes => "THEMES",
            };
            layer.text(
                section_label(engine, label),
                mx + 16.0,
                y + 10.0,
                theme.text_dim,
            );
            // the first heading counts what is listed so far while loading
            if loading && last_section.is_none() {
                let so_far = format!("{} so far", counted(results.len(), "match"));
                let sw = engine.measure(&so_far, ui::UI_XS, FONT_SANS, Weight::NORMAL);
                layer.text(
                    sans(engine, &so_far, ui::UI_XS, Weight::NORMAL),
                    mx + modal_w - 16.0 - sw,
                    y + 9.0,
                    theme.text_dim,
                );
            }
            y += SECTION_H;
        }
        last_section = Some(section);

        let row_rect = [mx + 6.0, y, modal_w - 12.0, ROW_H];
        let selected = i == state.selected;
        ui::row(layer, theme, row_rect, selected, false);
        row_hits.push((row_rect, i));
        let rcy = y + ROW_H / 2.0;
        if switcher {
            switcher_row(layer, engine, theme, m, row_rect, selected);
            y += ROW_H;
            continue;
        }

        let icon_color = ui::row_icon_ink(theme, selected);
        icons::draw(
            layer,
            item_icon(&m.item),
            [row_rect[0] + 10.0 + 8.0, rcy],
            16.0,
            icon_color,
        );

        // title with match highlighting
        let tx = row_rect[0] + 10.0 + 16.0 + 12.0;
        let title_color = ui::row_ink(theme, selected);
        let (size, family) = if m.item.mono_title {
            (12.5, mono_family())
        } else {
            (13.5, FONT_SANS)
        };
        // everything left of the shortcut caps must fit the row
        let caps_w: f32 = m
            .item
            .shortcut
            .iter()
            .map(|k| ui::key_cap_width(engine, k) + 4.0)
            .sum();
        let max_right = mx + modal_w - 16.0 - caps_w - 8.0;
        // a long title keeps at least 55% of the row; the detail gets the rest
        let avail = max_right - tx;
        let detail = m.item.detail();
        let id_w = if detail.is_empty() {
            0.0
        } else {
            engine.measure(detail, 11.0, mono_family(), Weight::NORMAL) + 12.0
        };
        let full_w = engine.measure(&m.item.title, size, family, Weight::NORMAL);
        let budget = if full_w + id_w <= avail {
            avail
        } else {
            (avail - id_w).max(avail * 0.55)
        };
        let title = elide_to(engine, &m.item.title, size, family, budget);
        let tbuf = highlighted(engine, theme, &title, &m.indices, size, family, title_color);
        let title_w = engine.measure(&title, size, family, Weight::NORMAL);
        layer.text(tbuf, tx, y + (ROW_H - size * 1.35) / 2.0, title_color);

        // the detail, in whatever room is left
        let id_x = tx + title_w + 12.0;
        if !detail.is_empty() && max_right - id_x > 30.0 {
            let id = elide_to(engine, detail, 11.0, mono_family(), max_right - id_x);
            layer.text(
                mono(engine, &id, 11.0, Weight::NORMAL),
                id_x,
                y + (ROW_H - 14.85) / 2.0,
                theme.text_dim,
            );
        }

        // shortcut caps (right-aligned)
        let mut kx = mx + modal_w - 16.0 - caps_w + 4.0;
        for key in &m.item.shortcut {
            kx += ui::key_cap(layer, engine, theme, key, kx, rcy) + 4.0;
        }

        y += ROW_H;
    }
    // rows still being found: placeholder bars (spec: Command palette ·
    // loading)
    for _ in 0..skeleton {
        let rcy = y + ROW_H / 2.0;
        let bar = theme.band();
        layer.circle([mx + 6.0 + 10.0 + 4.0, rcy], 8.0, bar);
        layer.rect([mx + 6.0 + 38.0, rcy - 5.0], [180.0, 10.0], bar, 3.0);
        layer.rect(
            [mx + modal_w - 16.0 - 90.0, rcy - 5.0],
            [90.0, 10.0],
            bar,
            3.0,
        );
        y += ROW_H;
    }

    // ── footer ──
    if footer_h > 0.0 {
        let fy = my + modal_h - FOOTER_H;
        layer.rect([mx, fy], [modal_w, FOOTER_H], theme.band(), 0.0);
        layer.hline(mx + 1.0, fy, modal_w - 2.0, 1.0, theme.hairline());
        let enter = match state.mode {
            PaletteMode::Sessions => "go to",
            PaletteMode::PipeOutput => "run with output on stdin",
            PaletteMode::NewWorktree => "create worktree and open a tab",
            PaletteMode::ReviewBase => "compare",
            PaletteMode::SendTarget => "paste (no Enter)",
            PaletteMode::SavePath => "write the file",
            PaletteMode::RenameWindow => "name the window",
            PaletteMode::Themes => "keep this theme",
            PaletteMode::TabColor => "set the color",
            _ => "run",
        };
        let hints: Vec<(&[&str], &str)> = match (empty, modes_h > 0.0) {
            // nothing to move to or run: how to look elsewhere
            (true, true) => vec![(&["⇥"], "switch mode"), (&["esc"], "close")],
            (true, false) => vec![(&["esc"], "close")],
            (false, true) => vec![
                (&["↑", "↓"], "navigate"),
                (&["⏎"], enter),
                (&["⇥"], "next mode"),
            ],
            (false, false) => vec![(&["↑", "↓"], "navigate"), (&["⏎"], enter)],
        };
        let mut right = mx + modal_w - 16.0;
        if loading {
            let more = "Indexing older sessions…";
            let mw = engine.measure(more, ui::UI_XS, FONT_SANS, Weight::NORMAL);
            layer.text(
                sans(engine, more, ui::UI_XS, Weight::NORMAL),
                right - mw,
                ui::text_top(fy, FOOTER_H, ui::UI_XS),
                theme.text_dim,
            );
            right -= mw + 12.0;
        }
        super::completion::key_hints(
            layer,
            engine,
            theme,
            &hints,
            mx + 16.0,
            fy + FOOTER_H / 2.0,
            right,
        );
    }
    layer.set_clip(None);
}

/// An 11 px upper-case section heading (spaced 6 %).
fn section_label(engine: &mut TextEngine, label: &str) -> Buffer {
    let mut lb = Buffer::new(&mut engine.font_system, Metrics::new(11.0, 14.0));
    lb.set_text(
        &mut engine.font_system,
        label,
        &Attrs::new()
            .family(Family::Name(FONT_SANS))
            .weight(Weight::SEMIBOLD)
            .letter_spacing(0.06),
        Shaping::Advanced,
        None,
    );
    lb
}

/// `title` with the matched characters (`indices`) in the accent, semibold.
fn highlighted(
    engine: &mut TextEngine,
    theme: &Theme,
    title: &str,
    indices: &[u32],
    size: f32,
    family: &'static str,
    ink: Color,
) -> Buffer {
    let mut tbuf = Buffer::new(&mut engine.font_system, Metrics::new(size, size * 1.35));
    let mut spans: Vec<(String, bool)> = Vec::new();
    for (ci, ch) in title.chars().enumerate() {
        let matched = indices.contains(&(ci as u32));
        match spans.last_mut() {
            Some((s, was)) if *was == matched => s.push(ch),
            _ => spans.push((ch.to_string(), matched)),
        }
    }
    let rich: Vec<(&str, Attrs)> = spans
        .iter()
        .map(|(s, matched)| {
            let attrs = Attrs::new().family(Family::Name(family));
            if *matched {
                (
                    s.as_str(),
                    attrs
                        .weight(Weight::SEMIBOLD)
                        .color(text_color(theme.accent)),
                )
            } else {
                (s.as_str(), attrs.color(text_color(ink)))
            }
        })
        .collect();
    tbuf.set_rich_text(
        &mut engine.font_system,
        rich,
        &Attrs::new().family(Family::Name(family)),
        Shaping::Advanced,
        None,
    );
    tbuf
}

/// A session switcher row (spec: Session switcher · idle): a tab or pane
/// as a status dot, its name and its detail; a block as its command in
/// mono with its exit status at the right (`✓` success, `✕ 1` failed).
fn switcher_row(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    m: &MatchedItem,
    r: [f32; 4],
    selected: bool,
) {
    let cy = r[1] + r[3] / 2.0;
    let ink = ui::row_ink(theme, selected);
    let right = r[0] + r[2] - 10.0;
    if m.item.section == Section::Blocks {
        // the detail reads "exit 1 · ~/code/project1 · tab 1" when it failed
        let failed = m
            .item
            .id
            .strip_prefix("exit ")
            .and_then(|s| s.split(' ').next());
        let (status, tone) = match failed {
            Some(code) => (format!("✕ {code}"), theme.error),
            None => ("✓".to_string(), theme.success),
        };
        let sw = ui::tnum_width(engine, &status, ui::UI_SM, Weight::NORMAL);
        layer.text(
            ui::tnum(engine, &status, ui::UI_SM, Weight::NORMAL),
            right - sw,
            ui::text_top(r[1], r[3], ui::UI_SM),
            tone,
        );
        let tx = r[0] + 10.0;
        let title = elide_to(
            engine,
            &m.item.title,
            12.0,
            mono_family(),
            (right - sw - 16.0 - tx) * 0.6,
        );
        let tbuf = highlighted(engine, theme, &title, &m.indices, 12.0, mono_family(), ink);
        let tw = engine.measure(&title, 12.0, mono_family(), Weight::NORMAL);
        layer.text(tbuf, tx, ui::text_top(r[1], r[3], 12.0), ink);
        let detail = m
            .item
            .id
            .split(" · ")
            .filter(|p| !p.starts_with("exit "))
            .collect::<Vec<_>>()
            .join(" · ");
        let dx = tx + tw + 10.0;
        if right - sw - 16.0 - dx > 30.0 {
            let d = elide_to(engine, &detail, 11.0, mono_family(), right - sw - 16.0 - dx);
            layer.text(
                mono(engine, &d, 11.0, Weight::NORMAL),
                dx,
                ui::text_top(r[1], r[3], 11.0),
                theme.text_dim,
            );
        }
        return;
    }
    // a tab or pane: the current one's dot in success, the rest muted
    let dot = if m.item.id == "current" {
        theme.success
    } else if m.item.section == Section::Panes {
        theme.accent
    } else {
        theme.text_muted
    };
    layer.circle([r[0] + 10.0 + 4.0, cy], 8.0, dot);
    let tx = r[0] + 10.0 + 8.0 + 8.0;
    let detail_w = if m.item.id.is_empty() {
        0.0
    } else {
        engine.measure(&m.item.id, ui::UI_XS, FONT_SANS, Weight::NORMAL) + 12.0
    };
    let title = elide_to(
        engine,
        &m.item.title,
        ui::UI_SM,
        FONT_SANS,
        right - detail_w - tx,
    );
    let tbuf = highlighted(engine, theme, &title, &m.indices, ui::UI_SM, FONT_SANS, ink);
    layer.text(tbuf, tx, ui::text_top(r[1], r[3], ui::UI_SM), ink);
    if !m.item.id.is_empty() {
        let tone = if m.item.id == "current" {
            theme.accent
        } else {
            theme.text_dim
        };
        layer.text(
            sans(engine, &m.item.id, ui::UI_XS, Weight::NORMAL),
            right - detail_w + 12.0,
            ui::text_top(r[1], r[3], ui::UI_XS),
            tone,
        );
    }
}

/// Headless `fault slow_palette MS`: extra time the palette's listing of
/// other windows takes, so a script can shoot its loading state (0: none).
static SLOW_LISTING_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn set_slow_listing(ms: u64) {
    SLOW_LISTING_MS.store(ms, std::sync::atomic::Ordering::Relaxed);
}

/// On the listing thread: wait out an injected slow listing.
pub fn slow_listing() {
    let ms = SLOW_LISTING_MS.load(std::sync::atomic::Ordering::Relaxed);
    if ms > 0 {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
}

/// The save dialog's line under its field: the path's problem (an error,
/// `true`), else what Enter does (a note). Drawn and read to screen readers.
pub(crate) fn save_message(
    state: &PaletteState,
    results: &[MatchedItem],
) -> (Option<String>, bool) {
    let typed = state.query.trim();
    if state.new_file {
        match results.first().map(|m| m.item.title.as_str()) {
            Some(t) if t.starts_with("Create ") || typed.is_empty() => (None, false),
            Some(t) => (Some(t.to_string()), true),
            None => (None, false),
        }
    } else if typed.is_empty() {
        (Some("Type a path to save to.".to_string()), false)
    } else {
        let path = resolve_save_path(typed, state.save_dir.as_deref());
        if let Some(e) = missing_folder(&path) {
            (Some(e), true)
        } else if path.is_dir() {
            (Some("That is a folder: add a file name.".to_string()), true)
        } else if path.exists() {
            (
                Some("A file is there: saving asks before replacing it.".to_string()),
                false,
            )
        } else {
            (None, false)
        }
    }
}

/// The save prompt as its dialog (spec: Save output · idle / error): a
/// 448 px card with the title and what is written, the destination path in
/// a 32 px input (an error border and `Folder does not exist: …` under it
/// when its folder is missing), then Cancel and Save.
#[allow(clippy::too_many_arguments)]
fn render_save(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    state: &PaletteState,
    results: &[MatchedItem],
    w: f32,
    h: f32,
    blink_on: bool,
    row_hits: &mut Vec<([f32; 4], usize)>,
) {
    const PAD: f32 = 20.0;
    layer.rect([0.0, 0.0], [w, h], Color::BLACK.with_alpha(0.45), 0.0);
    let radius = super::confirm::card_radius();
    let modal_w = 448.0_f32.min((w - 32.0).max(200.0));
    let inner = modal_w - 2.0 * PAD;
    let (title, detail) = state.dialog.clone().unwrap_or_else(|| {
        (
            "Save to a file".to_string(),
            "Write the text to a file.".to_string(),
        )
    });
    let detail_lines = ui::wrap_words(engine, &detail, ui::UI_SM, inner);
    let typed = state.query.trim();
    let (message, error) = save_message(state, results);
    let message_h = if message.is_some() { 6.0 + 16.0 } else { 0.0 };
    let head_h = 18.0 + 2.0 + detail_lines.len() as f32 * 16.0;
    let field_h = 14.0 + 6.0 + ui::INPUT_H + message_h;
    let modal_h = PAD + head_h + 16.0 + field_h + 16.0 + ui::BUTTON_H + PAD;
    let mx = ((w - modal_w) / 2.0).round();
    let my = ((h - modal_h) / 2.0).round();
    layer.shadow(
        [mx, my + 12.0],
        [modal_w, modal_h],
        Color::BLACK.with_alpha(0.55),
        radius,
        24.0,
    );
    layer.bordered(
        [mx, my],
        [modal_w, modal_h],
        theme.surface,
        theme.border,
        radius,
        1.0,
    );
    let x = mx + PAD;
    let mut y = my + PAD;
    layer.text(
        sans(engine, &title, ui::UI_MD, Weight::MEDIUM),
        x,
        y,
        theme.text_bright,
    );
    y += 18.0 + 2.0;
    for l in &detail_lines {
        layer.text(
            sans(engine, l, ui::UI_SM, Weight::NORMAL),
            x,
            y,
            theme.text_dim,
        );
        y += 16.0;
    }
    y += 16.0;
    let label = if state.new_file {
        "File name"
    } else {
        "Destination path"
    };
    layer.text(
        sans(engine, label, ui::UI_XS, Weight::NORMAL),
        x,
        y,
        theme.text_dim,
    );
    y += 14.0 + 6.0;
    let field = [x, y, inner, ui::INPUT_H];
    ui::input(
        layer,
        engine,
        theme,
        field,
        ui::State::default().focused(true),
        None,
    );
    if error {
        // the invalid border (the message goes under it with its icon)
        layer.bordered(
            [field[0], field[1]],
            [field[2], field[3]],
            Color::TRANSPARENT,
            theme.error,
            ui::RADIUS,
            1.0,
        );
    }
    let tx = x + 12.0;
    let ty = ui::text_top(y, ui::INPUT_H, 12.0);
    let shown = elide_to(engine, &state.query, 12.0, mono_family(), inner - 28.0);
    let qw = engine.measure(&shown, 12.0, mono_family(), Weight::NORMAL);
    if state.query_selected && !state.query.is_empty() {
        layer.rect(
            [tx - 1.0, y + 7.0],
            [qw + 2.0, ui::INPUT_H - 14.0],
            theme.selection,
            2.0,
        );
    }
    layer.text(
        mono(engine, &shown, 12.0, Weight::NORMAL),
        tx,
        ty,
        theme.text_bright,
    );
    if blink_on {
        layer.rect(
            [tx + qw + 1.0, y + 8.0],
            [2.0, ui::INPUT_H - 16.0],
            theme.accent,
            0.0,
        );
    }
    y += ui::INPUT_H;
    if let Some(msg) = &message {
        y += 6.0;
        let tone = if error { theme.error } else { theme.text_dim };
        let mut mx2 = x;
        if error {
            icons::draw(layer, Icon::Alert, [x + 6.0, y + 8.0], 12.0, tone);
            mx2 += 12.0 + 6.0;
        }
        let m = elide_to(engine, msg, ui::UI_XS, FONT_SANS, inner - (mx2 - x));
        layer.text(
            sans(engine, &m, ui::UI_XS, Weight::NORMAL),
            mx2,
            y + 1.0,
            tone,
        );
        y += 16.0;
    }
    y += 16.0;
    // Cancel (esc) and Save (⏎), right-aligned
    let save_label = if state.new_file { "Create" } else { "Save" };
    let save = ui::Button::new(save_label, ui::ButtonKind::Primary);
    let cancel = ui::Button::new("Cancel", ui::ButtonKind::Secondary);
    let sw = ui::button_width(engine, &save);
    let cw = ui::button_width(engine, &cancel);
    let right = mx + modal_w - PAD;
    let save_r = ui::button(
        layer,
        engine,
        theme,
        [right - sw, y],
        &save,
        ui::State::default().disabled(error || typed.is_empty()),
    );
    let cancel_r = ui::button(
        layer,
        engine,
        theme,
        [right - sw - 8.0 - cw, y],
        &cancel,
        ui::State::default(),
    );
    if !error && !typed.is_empty() && !results.is_empty() {
        row_hits.push((save_r, 0));
    }
    row_hits.push((cancel_r, HIT_CANCEL));
    row_hits.push(([mx, my, modal_w, modal_h], HIT_BODY));
}

/// The theme picker as its dialog (spec: Theme picker): a 672 px card with
/// "Select theme" and Esc, the themes on the left (the one in use checked,
/// the previewed one the selected row) and a live preview on the right
/// (the window already wears the previewed theme), then Cancel and Apply.
#[allow(clippy::too_many_arguments)]
fn render_themes(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    state: &PaletteState,
    results: &[MatchedItem],
    w: f32,
    h: f32,
    row_hits: &mut Vec<([f32; 4], usize)>,
) {
    const HEAD_H: f32 = 40.0;
    const BODY_H: f32 = 320.0;
    const ROW: f32 = 32.0;
    layer.rect([0.0, 0.0], [w, h], Color::BLACK.with_alpha(0.45), 0.0);
    let radius = super::confirm::card_radius();
    let modal_w = 672.0_f32.min((w - 32.0).max(320.0));
    let body_h = BODY_H.min((h - 80.0 - HEAD_H).max(ROW * 3.0));
    let modal_h = HEAD_H + body_h;
    let mx = ((w - modal_w) / 2.0).round();
    let my = ((h - modal_h) / 2.0).round();
    layer.shadow(
        [mx, my + 12.0],
        [modal_w, modal_h],
        Color::BLACK.with_alpha(0.55),
        radius,
        24.0,
    );
    layer.bordered(
        [mx, my],
        [modal_w, modal_h],
        theme.surface,
        theme.border,
        radius,
        1.0,
    );
    layer.set_clip(Some((
        [mx + 1.0, my + 1.0, modal_w - 2.0, modal_h - 2.0],
        radius - 1.0,
    )));
    // ── head: the title (and what is typed), Esc ──
    let title = if state.query.is_empty() {
        "Select theme".to_string()
    } else {
        format!("Select theme · {}", state.query)
    };
    layer.text(
        sans(engine, &title, ui::UI_MD, Weight::NORMAL),
        mx + 16.0,
        ui::text_top(my, HEAD_H, ui::UI_MD),
        theme.text_bright,
    );
    let esc_w = ui::kbd_width(engine, "Esc");
    ui::kbd(
        layer,
        engine,
        theme,
        [mx + modal_w - 16.0 - esc_w, my + (HEAD_H - ui::KBD_H) / 2.0],
        "Esc",
    );
    layer.hline(mx + 1.0, my + HEAD_H, modal_w - 2.0, 1.0, theme.hairline());

    // ── the list (5 / 12 of the width) ──
    let list_w = (modal_w * 5.0 / 12.0).round();
    let by = my + HEAD_H;
    layer.rect([mx + list_w, by], [1.0, body_h], theme.hairline(), 0.0);
    let max_rows = ((body_h - 16.0 + 4.0) / (ROW + 4.0)).floor().max(1.0) as usize;
    let start = state
        .selected
        .saturating_add(1)
        .saturating_sub(max_rows)
        .min(results.len().saturating_sub(max_rows.min(results.len())));
    let mut y = by + 8.0;
    if results.is_empty() {
        layer.text(
            sans(engine, "No matching themes", ui::UI_SM, Weight::NORMAL),
            mx + 20.0,
            y + 8.0,
            theme.text_dim,
        );
    }
    for (i, m) in results.iter().enumerate().skip(start).take(max_rows) {
        let r = [mx + 8.0, y, list_w - 16.0, ROW];
        let selected = i == state.selected;
        ui::row(layer, theme, r, selected, false);
        row_hits.push((r, i));
        let ink = if selected {
            theme.text_bright
        } else {
            theme.text_dim
        };
        let in_use = m.item.id == "in use";
        let label = elide_to(engine, &m.item.title, ui::UI_SM, FONT_SANS, r[2] - 44.0);
        layer.text(
            sans(engine, &label, ui::UI_SM, Weight::NORMAL),
            r[0] + 12.0,
            ui::text_top(y, ROW, ui::UI_SM),
            ink,
        );
        if in_use {
            icons::draw(
                layer,
                Icon::Check,
                [r[0] + r[2] - 12.0 - 6.0, y + ROW / 2.0],
                12.0,
                theme.accent,
            );
        }
        y += ROW + 4.0;
    }

    // ── live preview: the window wears the previewed theme already ──
    let px = mx + list_w + 1.0;
    let pw = modal_w - list_w - 1.0;
    layer.rect([px, by], [pw, body_h], theme.card(), 0.0);
    let cx = px + 16.0;
    let cw = pw - 32.0;
    let picked = results
        .get(state.selected)
        .map(|m| m.item.title.clone())
        .unwrap_or_default();
    // the sample card: a heading, a passing block, a failing one
    let mono_h = 16.0;
    let card_h = 28.0 + 10.0 + mono_h * 2.0 + 10.0 + 1.0 + 10.0 + mono_h + 10.0;
    let cy0 = by + 16.0;
    layer.bordered(
        [cx, cy0],
        [cw, card_h],
        theme.bg,
        theme.hairline(),
        ui::RADIUS,
        1.0,
    );
    let heading = format!("LIVE PREVIEW · {}", picked.to_uppercase());
    let heading = elide_to(engine, &heading, ui::UI_XS, FONT_SANS, cw - 20.0);
    layer.text(
        section_label(engine, &heading),
        cx + 10.0,
        cy0 + 8.0,
        theme.text_dim,
    );
    let mut ly = cy0 + 28.0;
    layer.hline(cx + 1.0, ly, cw - 2.0, 1.0, theme.hairline());
    ly += 10.0;
    // ❯ cargo test ……… 42ms / its output
    preview_line(
        layer,
        engine,
        theme,
        [cx + 10.0, ly],
        cw - 20.0,
        ("❯", theme.success),
        ("cargo", " test"),
        ("42ms", theme.text_dim),
    );
    layer.text(
        mono(
            engine,
            "test result: ok. 14 passed; 0 failed",
            12.0,
            Weight::NORMAL,
        ),
        cx + 10.0 + 16.0,
        ly + mono_h,
        theme.text_ui,
    );
    ly += mono_h * 2.0 + 10.0;
    layer.hline(cx + 1.0, ly, cw - 2.0, 1.0, theme.hairline());
    // the failing block on the error wash
    layer.rect(
        [cx + 1.0, ly + 1.0],
        [cw - 2.0, 10.0 + mono_h + 10.0 - 2.0],
        theme.error_wash(),
        0.0,
    );
    ly += 10.0;
    preview_line(
        layer,
        engine,
        theme,
        [cx + 10.0, ly],
        cw - 20.0,
        ("✕", theme.error),
        ("git", " push"),
        ("exit 1", theme.error),
    );

    // Cancel and Apply theme, under a hairline at the bottom
    let apply = ui::Button::new("Apply theme", ui::ButtonKind::Primary);
    let cancel = ui::Button::new("Cancel", ui::ButtonKind::Secondary);
    let aw = ui::button_width(engine, &apply);
    let cwid = ui::button_width(engine, &cancel);
    let bottom = by + body_h - 16.0;
    let fy = bottom - ui::BUTTON_H;
    layer.hline(cx, fy - 12.0, cw, 1.0, theme.hairline());
    let right = px + pw - 16.0;
    let apply_r = ui::button(
        layer,
        engine,
        theme,
        [right - aw, fy],
        &apply,
        ui::State::default().disabled(results.is_empty()),
    );
    let cancel_r = ui::button(
        layer,
        engine,
        theme,
        [right - aw - 8.0 - cwid, fy],
        &cancel,
        ui::State::default(),
    );
    if !results.is_empty() {
        row_hits.push((apply_r, HIT_APPLY));
    }
    row_hits.push((cancel_r, HIT_CANCEL));
    row_hits.push(([mx, my, modal_w, modal_h], HIT_BODY));
    layer.set_clip(None);
}

/// One sample block header in the theme preview: its gutter mark, the
/// program in the command colour and its arguments, the status at the
/// right.
#[allow(clippy::too_many_arguments)]
fn preview_line(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    at: [f32; 2],
    width: f32,
    mark: (&str, Color),
    command: (&str, &str),
    status: (&str, Color),
) {
    layer.text(
        mono(engine, mark.0, 12.0, Weight::BOLD),
        at[0],
        at[1],
        mark.1,
    );
    let px = at[0] + 16.0;
    layer.text(
        mono(engine, command.0, 12.0, Weight::NORMAL),
        px,
        at[1],
        theme.accent,
    );
    let pw = engine.measure(command.0, 12.0, mono_family(), Weight::NORMAL);
    layer.text(
        mono(engine, command.1, 12.0, Weight::NORMAL),
        px + pw,
        at[1],
        theme.text_ui,
    );
    let sw = ui::tnum_width(engine, status.0, 12.0, Weight::NORMAL);
    layer.text(
        ui::tnum(engine, status.0, 12.0, Weight::NORMAL),
        at[0] + width - sw,
        at[1],
        status.1,
    );
}

/// The query field's hint in `mode` (also its accessible name, without `…`).
pub(crate) fn placeholder(mode: PaletteMode) -> &'static str {
    match mode {
        PaletteMode::Sessions => "Go to tab, pane or block…",
        PaletteMode::PipeOutput => "Command that reads the output on stdin…",
        PaletteMode::NewWorktree => "Name of the new branch…",
        PaletteMode::History => "Search command history…",
        PaletteMode::Commands => "Search actions",
        PaletteMode::ReviewBase => "Compare changes against…",
        PaletteMode::SendTarget => "Send to which pane…",
        PaletteMode::SavePath => "Path of the file to write…",
        PaletteMode::RenameWindow => "Name of this window…",
        PaletteMode::Themes => "Search themes: ↑ ↓ preview, ⏎ keeps, esc reverts…",
        PaletteMode::TabColor => "Tab color: a name or #rrggbb…",
        PaletteMode::TabMemory => "Tabs by memory",
    }
}

/// `n` and the noun, plural unless one: "1 result", "3 results".
pub(crate) fn counted(n: usize, noun: &str) -> String {
    format!("{n} {noun}{}", if n == 1 { "" } else { "s" })
}

/// Longest prefix of `text` (plus `…`) that fits `max_w`, a tab title's
/// ` · N` kept whole (`tabbar::number_suffix`).
pub(crate) fn elide_to(
    engine: &mut TextEngine,
    text: &str,
    size: f32,
    family: &'static str,
    max_w: f32,
) -> String {
    if engine.measure(text, size, family, Weight::NORMAL) <= max_w {
        return text.to_string();
    }
    let suffix = super::tabbar::number_suffix(text);
    let chars: Vec<char> = text[..text.len() - suffix.len()].chars().collect();
    // binary search on the prefix length
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let candidate: String = chars[..mid].iter().collect::<String>() + "…" + suffix;
        if engine.measure(&candidate, size, family, Weight::NORMAL) <= max_w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    chars[..lo].iter().collect::<String>() + "…" + suffix
}

/// The row icon of an item, from the shared icon set.
fn item_icon(item: &Item) -> Icon {
    match &item.action {
        PaletteAction::Search => Icon::Search,
        PaletteAction::App(AppAction::SplitRight) => Icon::SplitRight,
        PaletteAction::App(AppAction::SplitDown) => Icon::SplitDown,
        PaletteAction::App(AppAction::NewTab) | PaletteAction::Profile(ProfileOpen::Tab, _) => {
            Icon::Plus
        }
        PaletteAction::Profile(ProfileOpen::SplitRight, _) => Icon::SplitRight,
        PaletteAction::Profile(ProfileOpen::SplitDown, _) => Icon::SplitDown,
        PaletteAction::App(AppAction::ClosePane) => Icon::Close,
        PaletteAction::App(AppAction::AiLimits) => Icon::Gauge,
        PaletteAction::App(AppAction::AttentionCenter) => Icon::Inbox,
        PaletteAction::App(AppAction::ToggleExplorer) => Icon::Sidebar,
        PaletteAction::OpenSettings => Icon::Settings,
        PaletteAction::SwitchTheme(_) | PaletteAction::PaneTheme(_) => Icon::Themes,
        PaletteAction::Launch(_) => Icon::Launch,
        PaletteAction::InsertCommand(_)
        | PaletteAction::RunHistory(_)
        | PaletteAction::OpenHistory => Icon::History,
        PaletteAction::ToggleVim => Icon::Keyboard,
        PaletteAction::ToggleMaskSecrets => Icon::Lock,
        PaletteAction::FocusTab(_)
        | PaletteAction::FocusPane(..)
        | PaletteAction::FocusWindow(..) => Icon::Terminal,
        PaletteAction::ShowBlock(..) => Icon::ChevronRight,
        PaletteAction::RunPipe => Icon::Filter,
        PaletteAction::CreateWorktree => Icon::Terminal,
        PaletteAction::Ssh(_) | PaletteAction::SshInstall(_) | PaletteAction::AttachService(_) => {
            Icon::Open
        }
        PaletteAction::ReviewBase(rift_core::review::Base::Uncommitted) => Icon::File,
        PaletteAction::ReviewBase(_) => Icon::Branch,
        PaletteAction::SendToPane(_) => Icon::Terminal,
        _ => Icon::ChevronRight,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names config.toml uses are not shown, and still found.
    #[test]
    fn a_code_name_is_hidden_and_searchable() {
        let items = base_items(
            &[],
            &[],
            &rift_core::Keymap::from_overrides(&Default::default()),
        );
        let find = |q: &str| {
            rank(&items, &[], q)
                .into_iter()
                .map(|m| m.item.title)
                .collect::<Vec<_>>()
        };
        for item in &items {
            assert_eq!(item.detail(), "", "{}", item.title);
        }
        assert_eq!(find("attention_center"), ["Notifications"]);
        assert_eq!(find("attention center"), ["Notifications"]);
        assert!(find("pipe_block").contains(&"Send Output to a Command…".into()));
        // a title that matches comes before a name that does
        assert_eq!(find("find in")[0], "Find in Terminal");
        assert!(find("search").contains(&"Find in Terminal".to_string()));
        // two letters are not a name
        assert!(!find("nt_").contains(&"Notifications".to_string()));
        // a row's words stay
        let row = Item {
            title: "server".into(),
            id: "ssh".into(),
            shortcut: Vec::new(),
            section: Section::Actions,
            action: PaletteAction::Ssh(0),
            mono_title: false,
        };
        assert_eq!(row.detail(), "ssh");
    }

    #[test]
    fn a_selected_prefill_is_replaced_by_typing() {
        let mut s = PaletteState {
            query: "wt-2".into(),
            query_selected: true,
            ..Default::default()
        };
        s.type_text("f");
        s.type_text("ix");
        assert_eq!(s.query, "fix");
        assert!(!s.query_selected);
        s.query = "wt-3".into();
        s.query_selected = true;
        s.backspace();
        assert_eq!(s.query, "");
        s.type_text("ab");
        s.backspace();
        assert_eq!(s.query, "a", "unselected: one character");
    }

    #[test]
    fn command_palette_exposes_full_action_set_and_resolved_shortcuts() {
        let mut overrides = std::collections::BTreeMap::new();
        overrides.insert("open_settings".into(), "ctrl+,".into());
        let keymap = rift_core::Keymap::from_overrides(&overrides);
        let items = base_items(&["dark-default".into()], &[], &keymap);

        assert!(items.len() >= 42);
        // ⌃R is fixed, not in the keymap: the row still shows it, as the
        // welcome list does
        let history = items.iter().find(|i| i.title == "Command History").unwrap();
        assert_eq!(history.shortcut, history_shortcut());
        assert!(!history.shortcut.is_empty());
        assert!(items.iter().any(|i| i.title == "Maximize Active Pane"));
        assert!(items.iter().any(|i| i.title == "Copy Block Output"));

        let settings = items
            .iter()
            .find(|i| i.id == "open_settings")
            .expect("settings action");
        assert_eq!(
            settings.shortcut,
            rift_core::Binding::parse("ctrl+,").unwrap().chips()
        );
    }

    #[test]
    fn worktree_row_says_where_the_branch_goes() {
        let main = std::path::Path::new("/src/rift");
        let rows = worktree_items(" wt-2 ", Some(main));
        // shown with `/` on Windows too
        assert_eq!(
            rows[0].item.title,
            "Create branch wt-2 from HEAD in /src/rift.worktrees/wt-2"
        );
        assert_eq!(rows[0].item.action, PaletteAction::CreateWorktree);
        assert_eq!(
            worktree_items("", Some(main))[0].item.title,
            "Type a name for the new branch"
        );
        assert_eq!(
            worktree_items("x", None)[0].item.title,
            "Not inside a Git repository"
        );
        assert!(PaletteMode::NewWorktree.takes_text() && !PaletteMode::Commands.takes_text());
        // listed among the actions under its keymap name
        let items = base_items(
            &[],
            &[],
            &rift_core::Keymap::from_overrides(&Default::default()),
        );
        let item = items.iter().find(|i| i.id == "new_worktree_tab").unwrap();
        assert_eq!(item.title, "New Worktree Tab…");
    }

    #[test]
    fn pipe_rows_preview_output_and_never_embed_it() {
        let rows = pipe_items("wc -l", "a\nb\n$(rm -rf ~)\n");
        assert_eq!(rows[0].item.title, "Run `wc -l` with 3 lines on stdin");
        assert_eq!(
            pipe_items("", "one\n")[0].item.title,
            "Type a command to receive 1 line on stdin"
        );
        assert_eq!(rows[3].item.title, "$(rm -rf ~)");
        assert!(rows.iter().all(|r| r.item.action == PaletteAction::RunPipe));
        let cmd = pipe_command("grep x | wc -l", "/tmp/rift pipe/1.txt", "/bin/zsh").unwrap();
        assert_eq!(cmd, "( grep x | wc -l ) < '/tmp/rift pipe/1.txt'");
        let fish = pipe_command("wc -l", "/tmp/p.txt", "/opt/homebrew/bin/fish").unwrap();
        assert_eq!(fish, "begin; wc -l; end < /tmp/p.txt");
    }

    #[test]
    fn tab_color_rows_take_names_and_whole_hex_only() {
        use rift_core::tab_color::TabColor;
        let all = tab_color_items("");
        assert_eq!(all.len(), 7, "six names and No color");
        assert_eq!(all[6].item.action, PaletteAction::SetTabColor(None));
        let typed = tab_color_items("#123abc");
        assert_eq!(typed.len(), 1);
        assert_eq!(
            typed[0].item.action,
            PaletteAction::SetTabColor(TabColor::parse("#123abc"))
        );
        // half-typed: nothing Enter could set
        assert!(tab_color_items("#12").is_empty());
        assert!(tab_color_items("#1234").is_empty());
        let blue = tab_color_items("blu");
        assert_eq!(
            blue[0].item.action,
            PaletteAction::SetTabColor(Some(TabColor::Named(3)))
        );
        assert!(PaletteMode::TabColor.takes_text() && PaletteMode::Themes.takes_text());
    }

    #[test]
    fn theme_rows_mark_the_theme_in_use() {
        let names = vec!["dark-default".to_string(), "nord".to_string()];
        let labels = vec!["Dark Default".to_string(), "Nord".to_string()];
        let rows = theme_items(&names, &labels, "nord", "");
        let nord = rows
            .iter()
            .find(|m| m.item.title == "Nord")
            .expect("nord row");
        assert_eq!(nord.item.id, "in use");
        assert_eq!(nord.item.action, PaletteAction::PickTheme("nord".into()));
        assert_eq!(theme_items(&names, &labels, "nord", "dark").len(), 1);
    }
}
