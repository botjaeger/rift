use winit::event::KeyEvent;
use winit::keyboard::{Key, KeyLocation, ModifiersState, NamedKey};

use rift_core::shell_env::ShellKind;
use rift_core::shell_quote::quote;

/// A key press decoupled from winit's `KeyEvent` (which cannot be
/// constructed outside winit) so the script driver can synthesize input
/// through the exact same routing as real keyboard events.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyPress {
    pub logical_key: Key,
    pub text: Option<String>,
    /// The key with modifiers ignored (macOS Option-composed characters map
    /// back to the physical letter) — drives ctrl/meta chords.
    pub unmodified: Option<Key>,
    /// Auto-repeat of a held key.
    pub repeat: bool,
    /// Key release (only forwarded to programs using the kitty keyboard
    /// protocol's event reporting).
    pub released: bool,
    /// Left/right/numpad variant of the key.
    pub location: KeyLocation,
    /// Text committed by an input method, with no physical press or release.
    /// Programs in kitty mode receive synthesized text keys and releases.
    pub committed: bool,
}

impl KeyPress {
    /// A press of `logical_key` producing `text` (standard location, no repeat).
    pub fn new(logical_key: Key, text: Option<String>, unmodified: Option<Key>) -> Self {
        KeyPress {
            logical_key,
            text,
            unmodified,
            repeat: false,
            released: false,
            location: KeyLocation::Standard,
            committed: false,
        }
    }
}

/// The modifier app gestures use: ⌘ on macOS, Ctrl on Windows and Linux
/// (Ctrl+click opens a link, Ctrl+Enter commits, as in Warp, VS Code and
/// Windows Terminal there). The one home for "⌘ or Ctrl": gesture code
/// never reads `super_key()` itself (`super_key_sites_are_platform_aware`).
pub fn primary(mods: ModifiersState) -> bool {
    primary_on(rift_core::keybindings::Platform::current(), mods)
}

/// [`primary`] on `platform`.
pub fn primary_on(platform: rift_core::keybindings::Platform, mods: ModifiersState) -> bool {
    if platform == rift_core::keybindings::Platform::Mac {
        mods.super_key()
    } else {
        mods.control_key()
    }
}

/// [`primary`] with none of the other chord modifiers (Ctrl, Alt, ⌘ /
/// Win); Shift may be held.
pub fn primary_only(mods: ModifiersState) -> bool {
    primary_only_on(rift_core::keybindings::Platform::current(), mods)
}

/// [`primary_only`] on `platform`.
pub fn primary_only_on(platform: rift_core::keybindings::Platform, mods: ModifiersState) -> bool {
    let other = if platform == rift_core::keybindings::Platform::Mac {
        mods.control_key()
    } else {
        mods.super_key()
    };
    primary_on(platform, mods) && !other && !mods.alt_key()
}

/// Windows reports AltGr as Ctrl+Alt (winit sets both): a Ctrl+Alt press
/// whose character differs from its unmodified key's typed that character
/// (German AltGr+E = €, Polish AltGr+A = ą). It is text, never a Ctrl+Alt
/// chord. A real Ctrl+Alt+T on a US layout keeps its letter (or a control
/// character), so it still binds; and a layout without AltGr types no
/// `text` for a Ctrl+Alt chord (Ctrl+Alt+Shift+1 reports "!" as its key but
/// types nothing), so that binds too.
pub fn altgr_typed(
    platform: rift_core::keybindings::Platform,
    mods: ModifiersState,
    unmodified: Option<&Key>,
    logical: &Key,
    text: Option<&str>,
) -> bool {
    platform == rift_core::keybindings::Platform::Windows
        && mods.control_key()
        && mods.alt_key()
        && !mods.super_key()
        && text.is_some_and(|t| !t.is_empty() && !t.chars().any(char::is_control))
        && matches!((unmodified, logical), (Some(Key::Character(u)), Key::Character(l))
            if !l.is_empty()
                && !l.chars().any(char::is_control)
                && l.to_lowercase() != u.to_lowercase())
}

/// `mods` with the Ctrl+Alt that AltGr reported taken off (see
/// [`altgr_typed`]); Shift stays (AltGr+Shift types another character).
pub fn without_altgr(mods: ModifiersState) -> ModifiersState {
    mods - ModifiersState::CONTROL - ModifiersState::ALT
}

/// Stable identity of a physical key across press and release (the key
/// without modifiers, so a Shift change mid-press still matches).
pub fn key_identity(event: &KeyPress) -> String {
    let key = event.unmodified.as_ref().unwrap_or(&event.logical_key);
    let key = match key {
        Key::Character(s) => Key::Character(s.to_lowercase().into()),
        other => other.clone(),
    };
    format!("{key:?}{:?}", event.location)
}

impl From<&KeyEvent> for KeyPress {
    fn from(e: &KeyEvent) -> Self {
        use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;
        KeyPress {
            logical_key: e.logical_key.clone(),
            text: e.text.as_ref().map(|t| t.to_string()),
            unmodified: Some(e.key_without_modifiers()),
            repeat: e.repeat,
            released: e.state == winit::event::ElementState::Released,
            location: e.location,
            committed: false,
        }
    }
}

/// App-level shortcuts (spec §4 default keybindings; user overrides in M7).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AppAction {
    NewTab,
    ClosePane,
    TabNext,
    TabPrev,
    ScrollUp,
    ScrollDown,
    SplitRight,
    SplitDown,
    FocusLeft,
    FocusRight,
    FocusUp,
    FocusDown,
    TogglePalette,
    OpenSettings,
    /// The command inspector's card at the cursor (⇧⌘I).
    InspectCommand,
    /// Multi-cursor: a caret on the line above / below, a caret at the
    /// selection's next occurrence (Ctrl-⇧-↑ / ↓, Ctrl-G).
    AddCursorAbove,
    AddCursorBelow,
    AddNextOccurrence,
    Copy,
    Paste,
    Search,
    BookmarkToggle,
    BookmarkPrev,
    BookmarkNext,
    /// ⌥↑ / ⌥↓: the bookmark jumps on keys programs also read.
    BookmarkClosestPrev,
    BookmarkClosestNext,
    ClearBlocks,
    TabSelect(u8),
    /// ⌃⇧1…⌃⇧9: a new tab with the nth profile of the + menu.
    NewTabProfile(u8),
    MoveTabLeft,
    MoveTabRight,
    ReopenClosedTab,
    FontIncrease,
    FontDecrease,
    FontReset,
    /// Window opacity ±5 %, or back to the default (`window_opacity`).
    OpacityIncrease,
    OpacityDecrease,
    OpacityReset,
    /// The window floats above other apps' windows, or stops.
    ToggleAlwaysOnTop,
    /// Name the window (its title, saved with the session).
    RenameWindow,
    FocusInput,
    ScrollPageUp,
    ScrollPageDown,
    ScrollTop,
    ScrollBottom,
    OpenKeybindings,
    /// Settings › About.
    OpenAbout,
    /// Look for a new release now (the answer toasts).
    CheckForUpdates,
    /// A `rift` command (`~/.local/bin/rift` → this binary) for shells and
    /// editors: `rift .` opens a folder in Rift.
    InstallCli,
    /// The update dialog (an available release), else a check.
    UpdateRift,
    /// What's New modal (release notes).
    WhatsNew,
    /// File explorer panel (left).
    ToggleExplorer,
    /// Code review panel (right).
    ToggleReview,
    /// Open the code review panel if needed and give it the keyboard.
    FocusReview,
    MaximizePane,
    ResizePaneLeft,
    ResizePaneRight,
    ResizePaneUp,
    ResizePaneDown,
    /// Every split of the tab back to equal shares.
    EqualizePanes,
    SelectBlockPrev,
    SelectBlockNext,
    CopyBlockCommand,
    CopyBlockOutput,
    Reinput,
    BlockMenu,
    FilterBlock,
    ToggleSyncInputs,
    /// Refuse (or allow again) typing, pastes and drops into the pane.
    ToggleReadOnly,
    /// Start the pane's program again in place (asks first over a job).
    RestartPane,
    /// Pin (or unpin) the active tab: it moves to the pinned tabs first.
    PinTab,
    /// Focus the vertical rail's search field.
    FocusRailSearch,
    /// The vertical rail: one row per pane ↔ one row per tab.
    ToggleRailPanes,
    /// The vertical rail: folded to its tiles ↔ open.
    ToggleRailFold,
    SelectAll,
    NewWindow,
    CloseWindow,
    Minimize,
    HideApp,
    ToggleFullscreen,
    Quit,
    RenameTab,
    CloseOtherTabs,
    CloseTabsRight,
    DuplicateTab,
    /// A new group with the active tab (and the picked ones).
    GroupTab,
    /// The active tab leaves for a window of its own.
    MoveTabToNewWindow,
    /// Zero the tab's "Time on this tab" chip.
    ResetTabTimer,
    SaveLaunchConfig,
    /// Searchable switcher over tabs, panes and recent blocks.
    SessionSwitcher,
    /// Every tab with the memory and processor its programs use.
    TabsByMemory,
    /// The popover with how much of each AI plan is used.
    AiLimits,
    /// Letter hints over visible links, paths and block headers.
    HintMode,
    /// Send the selected block's output to a new command's stdin.
    PipeBlockOutput,
    /// Ask for a branch name, add a git worktree for it, open a tab there.
    NewWorktreeTab,
    /// Tabs on top ↔ vertical rail.
    ToggleTabLayout,
    /// Delete saved block transcripts.
    ClearTranscripts,
    /// Suggest again every command line the ghost text's ✕ ignored.
    ClearIgnoredSuggestions,
    /// Finished commands, failures, notifications and bells.
    AttentionCenter,
    /// Rich input: Rift's editor over the running program (a coding agent,
    /// any TUI); its text goes to the program as one paste.
    RichInput,
    /// `[[actions]]` entry `.0`: its steps, in order.
    UserAction(u16),
    /// Keyboard selection in the scrollback (Windows Terminal mark mode).
    MarkMode,
    /// Meta+.: the last word of the previous command (again: older ones).
    InsertLastArgument,
    /// ⌃⌥← / ⌃⌥→: camelCase, snake_case and kebab-case word parts.
    SubwordLeft,
    SubwordRight,
    /// The theme picker: the palette over every theme, previewing the
    /// selected one live; Enter keeps it, Esc puts the old one back.
    ThemePicker,
    /// The active tab's colour: none, red … cyan, none again.
    CycleTabColor,
    /// Ask for the active tab's colour (a name or any `#rrggbb`).
    SetTabColor,
    /// The active pane's sticky command header: minimized ↔ shown.
    ToggleStickyHeader,
    /// Accept the whole ghost text (unbound by default; Warp's "Accept
    /// autosuggestion").
    AcceptAutosuggestion,
}

impl AppAction {
    /// Actions bound to plain terminal keys (PageUp, Home, ⌃M…) that must
    /// fall through to the PTY when the owned editor is not active.
    /// Whether holding the key keeps firing the action. Everything else
    /// (close, quit, split, new tab, palette ...) runs once per press: an
    /// OS auto-repeat of ⌘W must not close panes down to quitting.
    pub fn repeatable(self) -> bool {
        matches!(
            self,
            AppAction::ScrollUp
                | AppAction::ScrollDown
                | AppAction::ScrollPageUp
                | AppAction::ScrollPageDown
                | AppAction::ScrollTop
                | AppAction::ScrollBottom
                | AppAction::FontIncrease
                | AppAction::FontDecrease
                | AppAction::OpacityIncrease
                | AppAction::OpacityDecrease
                | AppAction::TabNext
                | AppAction::TabPrev
                | AppAction::FocusLeft
                | AppAction::FocusRight
                | AppAction::FocusUp
                | AppAction::FocusDown
                | AppAction::ResizePaneLeft
                | AppAction::ResizePaneRight
                | AppAction::ResizePaneUp
                | AppAction::ResizePaneDown
                | AppAction::SelectBlockPrev
                | AppAction::SelectBlockNext
                | AppAction::BookmarkPrev
                | AppAction::BookmarkNext
                | AppAction::BookmarkClosestPrev
                | AppAction::BookmarkClosestNext
        )
    }

    pub fn needs_editor(self) -> bool {
        matches!(
            self,
            AppAction::ScrollPageUp
                | AppAction::ScrollPageDown
                | AppAction::ScrollTop
                | AppAction::ScrollBottom
                | AppAction::BlockMenu
                // ⌥ chords: Codex reads ⌥↑/⌥↓, and a filter opened over a
                // running program would swallow its typing
                | AppAction::BookmarkClosestPrev
                | AppAction::BookmarkClosestNext
                | AppAction::FilterBlock
                // ⌃G and ⌃⇧↑/↓: emacs, nano, less and fzf read them
                | AppAction::AddCursorAbove
                | AppAction::AddCursorBelow
                | AppAction::AddNextOccurrence
                | AppAction::InspectCommand
                // ⌥. and ⌃⌥←/→ are a shell's or an editor's own keys
                | AppAction::InsertLastArgument
                | AppAction::SubwordLeft
                | AppAction::SubwordRight
                | AppAction::AcceptAutosuggestion
        )
    }
}

/// Normalize a winit key for keymap lookup: lowercase char or named key.
pub fn key_string(event: &KeyPress) -> Option<String> {
    match &event.logical_key {
        Key::Named(named) => {
            let s = match named {
                NamedKey::Tab => "tab",
                NamedKey::ArrowLeft => "left",
                NamedKey::ArrowRight => "right",
                NamedKey::ArrowUp => "up",
                NamedKey::ArrowDown => "down",
                NamedKey::PageUp => "pageup",
                NamedKey::PageDown => "pagedown",
                NamedKey::Home => "home",
                NamedKey::End => "end",
                NamedKey::Enter => "enter",
                NamedKey::Escape => "escape",
                NamedKey::Space => "space",
                NamedKey::Backspace => "backspace",
                NamedKey::Delete => "delete",
                NamedKey::Insert => "insert",
                NamedKey::F1 => "f1",
                NamedKey::F2 => "f2",
                NamedKey::F3 => "f3",
                NamedKey::F4 => "f4",
                NamedKey::F5 => "f5",
                NamedKey::F6 => "f6",
                NamedKey::F7 => "f7",
                NamedKey::F8 => "f8",
                NamedKey::F9 => "f9",
                NamedKey::F10 => "f10",
                NamedKey::F11 => "f11",
                NamedKey::F12 => "f12",
                _ => return None,
            };
            Some(s.to_string())
        }
        Key::Character(s) => Some(s.to_lowercase()),
        _ => None,
    }
}

pub fn action_from_name(name: &str) -> Option<AppAction> {
    if let Some(n) = name.strip_prefix("tab_select_") {
        return n
            .parse::<u8>()
            .ok()
            .filter(|n| (1..=9).contains(n))
            .map(AppAction::TabSelect);
    }
    if let Some(n) = name.strip_prefix("new_tab_profile_") {
        return n
            .parse::<u8>()
            .ok()
            .filter(|n| (1..=9).contains(n))
            .map(AppAction::NewTabProfile);
    }
    if let Some(i) = rift_core::actions::keymap_index(name) {
        return u16::try_from(i).ok().map(AppAction::UserAction);
    }
    Some(match name {
        "new_tab" => AppAction::NewTab,
        "close_pane" => AppAction::ClosePane,
        "split_vertical" => AppAction::SplitRight,
        "split_horizontal" => AppAction::SplitDown,
        "navigate_left" => AppAction::FocusLeft,
        "navigate_right" => AppAction::FocusRight,
        "navigate_up" => AppAction::FocusUp,
        "navigate_down" => AppAction::FocusDown,
        "tab_next" => AppAction::TabNext,
        "tab_prev" => AppAction::TabPrev,
        "scroll_up" => AppAction::ScrollUp,
        "scroll_down" => AppAction::ScrollDown,
        "open_settings" => AppAction::OpenSettings,
        "inspect_command" => AppAction::InspectCommand,
        "add_cursor_above" => AppAction::AddCursorAbove,
        "add_cursor_below" => AppAction::AddCursorBelow,
        "add_next_occurrence" => AppAction::AddNextOccurrence,
        "palette" => AppAction::TogglePalette,
        "copy" => AppAction::Copy,
        "paste" => AppAction::Paste,
        "search" => AppAction::Search,
        "bookmark_toggle" => AppAction::BookmarkToggle,
        "bookmark_prev" => AppAction::BookmarkPrev,
        "bookmark_next" => AppAction::BookmarkNext,
        "bookmark_closest_prev" => AppAction::BookmarkClosestPrev,
        "bookmark_closest_next" => AppAction::BookmarkClosestNext,
        "clear_blocks" => AppAction::ClearBlocks,
        "move_tab_left" => AppAction::MoveTabLeft,
        "move_tab_right" => AppAction::MoveTabRight,
        "reopen_closed_tab" => AppAction::ReopenClosedTab,
        "font_increase" => AppAction::FontIncrease,
        "font_decrease" => AppAction::FontDecrease,
        "font_reset" => AppAction::FontReset,
        "opacity_increase" => AppAction::OpacityIncrease,
        "opacity_decrease" => AppAction::OpacityDecrease,
        "opacity_reset" => AppAction::OpacityReset,
        "toggle_always_on_top" => AppAction::ToggleAlwaysOnTop,
        "rename_window" => AppAction::RenameWindow,
        "focus_input" => AppAction::FocusInput,
        "scroll_page_up" => AppAction::ScrollPageUp,
        "scroll_page_down" => AppAction::ScrollPageDown,
        "scroll_top" => AppAction::ScrollTop,
        "scroll_bottom" => AppAction::ScrollBottom,
        "open_keybindings" => AppAction::OpenKeybindings,
        "open_about" => AppAction::OpenAbout,
        "check_for_updates" => AppAction::CheckForUpdates,
        "install_cli" => AppAction::InstallCli,
        "update_rift" => AppAction::UpdateRift,
        "whats_new" => AppAction::WhatsNew,
        "toggle_explorer" => AppAction::ToggleExplorer,
        "toggle_review" => AppAction::ToggleReview,
        "focus_review" => AppAction::FocusReview,
        "maximize_pane" => AppAction::MaximizePane,
        "resize_pane_left" => AppAction::ResizePaneLeft,
        "resize_pane_right" => AppAction::ResizePaneRight,
        "resize_pane_up" => AppAction::ResizePaneUp,
        "resize_pane_down" => AppAction::ResizePaneDown,
        "equalize_panes" => AppAction::EqualizePanes,
        "select_block_prev" => AppAction::SelectBlockPrev,
        "select_block_next" => AppAction::SelectBlockNext,
        "copy_block_command" => AppAction::CopyBlockCommand,
        "copy_block_output" => AppAction::CopyBlockOutput,
        "reinput" => AppAction::Reinput,
        "block_menu" => AppAction::BlockMenu,
        "filter_block" => AppAction::FilterBlock,
        "toggle_sync_inputs" => AppAction::ToggleSyncInputs,
        "toggle_read_only" => AppAction::ToggleReadOnly,
        "restart_pane" => AppAction::RestartPane,
        "pin_tab" => AppAction::PinTab,
        "focus_rail_search" => AppAction::FocusRailSearch,
        "toggle_rail_panes" => AppAction::ToggleRailPanes,
        "toggle_rail_fold" => AppAction::ToggleRailFold,
        "select_all" => AppAction::SelectAll,
        "new_window" => AppAction::NewWindow,
        "close_window" => AppAction::CloseWindow,
        "minimize" => AppAction::Minimize,
        "hide_app" => AppAction::HideApp,
        "toggle_fullscreen" => AppAction::ToggleFullscreen,
        "quit" => AppAction::Quit,
        "rename_tab" => AppAction::RenameTab,
        "close_other_tabs" => AppAction::CloseOtherTabs,
        "close_tabs_right" => AppAction::CloseTabsRight,
        "duplicate_tab" => AppAction::DuplicateTab,
        "group_tab" => AppAction::GroupTab,
        "move_tab_to_new_window" => AppAction::MoveTabToNewWindow,
        "reset_tab_timer" => AppAction::ResetTabTimer,
        "save_launch_config" => AppAction::SaveLaunchConfig,
        "session_switcher" => AppAction::SessionSwitcher,
        "tabs_by_memory" => AppAction::TabsByMemory,
        "ai_limits" => AppAction::AiLimits,
        "hint_mode" => AppAction::HintMode,
        "pipe_block_output" => AppAction::PipeBlockOutput,
        "new_worktree_tab" => AppAction::NewWorktreeTab,
        "toggle_tab_layout" => AppAction::ToggleTabLayout,
        "clear_transcripts" => AppAction::ClearTranscripts,
        "clear_ignored_suggestions" => AppAction::ClearIgnoredSuggestions,
        "attention_center" => AppAction::AttentionCenter,
        "rich_input" => AppAction::RichInput,
        "mark_mode" => AppAction::MarkMode,
        "insert_last_argument" => AppAction::InsertLastArgument,
        "subword_left" => AppAction::SubwordLeft,
        "subword_right" => AppAction::SubwordRight,
        "theme_picker" => AppAction::ThemePicker,
        "cycle_tab_color" => AppAction::CycleTabColor,
        "set_tab_color" => AppAction::SetTabColor,
        "toggle_sticky_header" => AppAction::ToggleStickyHeader,
        "accept_autosuggestion" => AppAction::AcceptAutosuggestion,
        _ => return None,
    })
}

/// The app action of a key press: the (config-driven) keymap's, and on
/// Windows Ctrl+C / Ctrl+V as copy / paste where the keymap leaves them free.
/// A pane asks [`bound_action`] and decides about those two itself.
pub fn app_action(
    event: &KeyPress,
    mods: ModifiersState,
    keymap: &rift_core::Keymap,
) -> Option<AppAction> {
    bound_action(event, mods, keymap).or_else(|| {
        cfg!(windows)
            .then(|| clipboard_chord(event, mods))
            .flatten()
    })
}

/// Windows' own copy and paste keys.
pub fn clipboard_chord(event: &KeyPress, mods: ModifiersState) -> Option<AppAction> {
    let Key::Character(s) = &event.logical_key else {
        return None;
    };
    match s.to_ascii_lowercase().as_str() {
        "c" if mods == ModifiersState::CONTROL => Some(AppAction::Copy),
        "v" if mods == ModifiersState::CONTROL => Some(AppAction::Paste),
        _ => None,
    }
}

/// Resolve a key press through the (config-driven) keymap alone.
pub fn bound_action(
    event: &KeyPress,
    mods: ModifiersState,
    keymap: &rift_core::Keymap,
) -> Option<AppAction> {
    // macOS Option composes characters (⌥⇧F = "Ï"); bindings name the
    // physical key, so resolve Option chords through the unmodified key
    let key = match (&event.unmodified, &event.logical_key) {
        (Some(Key::Character(s)), Key::Character(_)) if mods.alt_key() => s.to_lowercase(),
        _ => key_string(event)?,
    };
    let lookup = |key: &str| {
        keymap.lookup(
            mods.control_key(),
            mods.shift_key(),
            mods.alt_key(),
            mods.super_key(),
            key,
        )
    };
    // ⌃⇧1 arrives as "!" on most layouts: bindings name the physical key,
    // so a shifted chord that names nothing tries the unshifted key
    let name = lookup(&key).or_else(|| match &event.unmodified {
        Some(Key::Character(s)) if mods.shift_key() && s.to_lowercase() != key => {
            lookup(&s.to_lowercase())
        }
        _ => None,
    })?;
    action_from_name(name)
}

/// Keys consumed by the owned input editor.
#[derive(Debug, Clone, PartialEq)]
pub enum EditorKey {
    Insert(String),
    Left,
    Right,
    Home,
    End,
    Backspace,
    Delete,
    DeleteWordBack,
    DeleteWordForward,
    KillToEnd,
    KillToStart,
    WordLeft,
    WordRight,
    ClearLine,
    HistoryUp,
    HistoryDown,
    Submit,
    Interrupt,       // ⌃C
    Eof,             // ⌃D on empty line
    Complete,        // ⇥
    PrevCompletion,  // ⇧⇥ (the completion menu's previous row)
    OpenCompletions, // ⌃Space (opens the completion menu)
    Dismiss,         // esc
    HistorySearch,   // ⌃R (editor mode only — passthrough keeps raw 0x12)
    AcceptGhostWord, // ⌃→
    ClearScreen,     // ⌃L (passes \x0c to the shell)
    Undo,            // ⌘Z
    Redo,            // ⇧⌘Z
    Cut,             // ⌘X (editor selection)
    SelectLeft,      // ⇧←
    SelectRight,     // ⇧→
    SelectWordLeft,  // ⌥⇧←
    SelectWordRight, // ⌥⇧→
    SelectHome,      // ⇧⌘← / ⇧Home
    SelectEnd,       // ⇧⌘→ / ⇧End
    InsertLastArg,   // ⌥. (insert_last_argument)
    SubwordLeft,     // ⌃⌥← (subword_left)
    SubwordRight,    // ⌃⌥→ (subword_right)
}

impl EditorKey {
    /// Moves the caret or the selection and changes nothing (what a
    /// read-only pane's command line still takes).
    pub fn only_moves(&self) -> bool {
        matches!(
            self,
            EditorKey::Left
                | EditorKey::Right
                | EditorKey::Home
                | EditorKey::End
                | EditorKey::WordLeft
                | EditorKey::WordRight
                | EditorKey::Dismiss
                | EditorKey::SelectLeft
                | EditorKey::SelectRight
                | EditorKey::SelectWordLeft
                | EditorKey::SelectWordRight
                | EditorKey::SelectHome
                | EditorKey::SelectEnd
        )
    }
}

pub fn editor_key(event: &KeyPress, mods: ModifiersState) -> Option<EditorKey> {
    editor_key_on(rift_core::keybindings::Platform::current(), event, mods)
}

/// [`editor_key`] on `platform`. Off macOS the ⌘ editing chords are Warp's
/// Windows/Linux keys: Ctrl+← / Ctrl+→ by word (⇧ selects), Ctrl+Backspace /
/// Ctrl+Delete delete a word, Ctrl+Z / Ctrl+Shift+Z undo / redo; the other
/// Ctrl+letters stay the shell's (⌃A ⌃E ⌃K …).
pub fn editor_key_on(
    platform: rift_core::keybindings::Platform,
    event: &KeyPress,
    mods: ModifiersState,
) -> Option<EditorKey> {
    let ctrl = mods.control_key();
    let alt = mods.alt_key();
    let cmd = mods.super_key();

    if platform != rift_core::keybindings::Platform::Mac && primary_only_on(platform, mods) {
        let shift = mods.shift_key();
        let key = match &event.logical_key {
            Key::Named(NamedKey::ArrowLeft) if shift => Some(EditorKey::SelectWordLeft),
            Key::Named(NamedKey::ArrowRight) if shift => Some(EditorKey::SelectWordRight),
            Key::Named(NamedKey::ArrowLeft) => Some(EditorKey::WordLeft),
            // at the end of the line it takes a word of the ghost text
            Key::Named(NamedKey::ArrowRight) => Some(EditorKey::WordRight),
            Key::Named(NamedKey::Backspace) => Some(EditorKey::DeleteWordBack),
            Key::Named(NamedKey::Delete) => Some(EditorKey::DeleteWordForward),
            Key::Character(s) if s.eq_ignore_ascii_case("z") && shift => Some(EditorKey::Redo),
            Key::Character(s) if s.eq_ignore_ascii_case("z") => Some(EditorKey::Undo),
            _ => None,
        };
        if key.is_some() {
            return key;
        }
    }

    if let Key::Named(named) = &event.logical_key
        && mods.shift_key()
        && !ctrl
    {
        let key = match named {
            NamedKey::ArrowLeft if cmd => Some(EditorKey::SelectHome),
            NamedKey::ArrowLeft if alt => Some(EditorKey::SelectWordLeft),
            NamedKey::ArrowLeft => Some(EditorKey::SelectLeft),
            NamedKey::ArrowRight if cmd => Some(EditorKey::SelectEnd),
            NamedKey::ArrowRight if alt => Some(EditorKey::SelectWordRight),
            NamedKey::ArrowRight => Some(EditorKey::SelectRight),
            NamedKey::Home => Some(EditorKey::SelectHome),
            NamedKey::End => Some(EditorKey::SelectEnd),
            _ => None,
        };
        if key.is_some() {
            return key;
        }
    }

    if let Key::Named(named) = &event.logical_key {
        let key = match named {
            // ⇧⏎ / ⌥⏎: newline inside the command (multi-line editing)
            NamedKey::Enter if mods.shift_key() || alt => Some(EditorKey::Insert("\n".into())),
            NamedKey::Enter => Some(EditorKey::Submit),
            NamedKey::Tab if mods.shift_key() => Some(EditorKey::PrevCompletion),
            NamedKey::Tab => Some(EditorKey::Complete),
            NamedKey::Escape => Some(EditorKey::Dismiss),
            NamedKey::Backspace if cmd => Some(EditorKey::KillToStart),
            NamedKey::Backspace if alt => Some(EditorKey::DeleteWordBack),
            NamedKey::Backspace => Some(EditorKey::Backspace),
            NamedKey::Delete if cmd => Some(EditorKey::KillToEnd),
            NamedKey::Delete if alt => Some(EditorKey::DeleteWordForward),
            NamedKey::Delete => Some(EditorKey::Delete),
            NamedKey::ArrowLeft if cmd => Some(EditorKey::Home),
            NamedKey::ArrowLeft if alt => Some(EditorKey::WordLeft),
            NamedKey::ArrowLeft => Some(EditorKey::Left),
            NamedKey::ArrowRight if cmd => Some(EditorKey::End),
            NamedKey::ArrowRight if ctrl => Some(EditorKey::AcceptGhostWord),
            NamedKey::ArrowRight if alt => Some(EditorKey::WordRight),
            NamedKey::ArrowRight => Some(EditorKey::Right),
            NamedKey::ArrowUp => Some(EditorKey::HistoryUp),
            NamedKey::ArrowDown => Some(EditorKey::HistoryDown),
            NamedKey::Home => Some(EditorKey::Home),
            NamedKey::End => Some(EditorKey::End),
            NamedKey::Space if !ctrl => Some(EditorKey::Insert(" ".into())),
            NamedKey::Space if !alt && !mods.shift_key() => Some(EditorKey::OpenCompletions),
            _ => None,
        };
        if key.is_some() {
            return key;
        }
    }

    // cmd chords never insert text; unbound ones are swallowed (not typed,
    // not leaked to the PTY — see key_to_bytes)
    if cmd {
        if let Key::Character(s) = &event.logical_key {
            match s.to_ascii_lowercase().as_str() {
                "z" if mods.shift_key() => return Some(EditorKey::Redo),
                "z" => return Some(EditorKey::Undo),
                "x" => return Some(EditorKey::Cut),
                _ => {}
            }
        }
        return None;
    }

    if ctrl {
        if let Key::Character(s) = &event.logical_key {
            return match s.to_ascii_lowercase().as_str() {
                "c" => Some(EditorKey::Interrupt),
                "r" => Some(EditorKey::HistorySearch),
                "d" => Some(EditorKey::Eof),
                "u" => Some(EditorKey::ClearLine),
                "a" => Some(EditorKey::Home),
                "e" => Some(EditorKey::End),
                "b" => Some(EditorKey::Left),
                "f" => Some(EditorKey::Right),
                "k" => Some(EditorKey::KillToEnd),
                "w" => Some(EditorKey::DeleteWordBack),
                "l" => Some(EditorKey::ClearScreen),
                _ => None,
            };
        }
        return None;
    }

    if let Some(text) = &event.text
        && !text.is_empty()
        && !text.chars().any(|c| c.is_control())
    {
        return Some(EditorKey::Insert(text.to_string()));
    }
    None
}

/// The editor key a shell may bind to a widget of its own: ⌃R, ⌃T, and
/// ⌥C where Option is Meta (macOS composes `ç` otherwise; elsewhere Alt is
/// always Meta).
pub fn widget_key(
    event: &KeyPress,
    mods: ModifiersState,
    option_as_meta: bool,
) -> Option<rift_core::shell_widget::WidgetKey> {
    use rift_core::shell_widget::WidgetKey;
    if mods.shift_key() || mods.super_key() || event.released {
        return None;
    }
    let letter = match (&event.unmodified, &event.logical_key) {
        (Some(Key::Character(s)), _) | (None, Key::Character(s)) => s.to_ascii_lowercase(),
        _ => return None,
    };
    match (mods.control_key(), mods.alt_key(), letter.as_str()) {
        (true, false, "r") => Some(WidgetKey::History),
        (true, false, "t") => Some(WidgetKey::Files),
        (false, true, "c") if option_as_meta || !cfg!(target_os = "macos") => Some(WidgetKey::Cd),
        _ => None,
    }
}

/// Terminal-input options that change the bytes a key produces.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct KeyEncoding {
    /// DECCKM application cursor mode (`\x1bOA` instead of `\x1b[A`).
    pub app_cursor: bool,
    /// macOS Option acts as Meta (ESC prefix) instead of composing
    /// characters (Warp "Left Option key is Meta").
    pub option_as_meta: bool,
    /// Active kitty keyboard protocol flags (0 = legacy xterm encoding).
    pub kitty_flags: u8,
}

/// xterm modifier parameter: 1 + shift(1) + alt(2) + ctrl(4).
fn modifier_param(mods: ModifiersState) -> u8 {
    1 + u8::from(mods.shift_key()) + 2 * u8::from(mods.alt_key()) + 4 * u8::from(mods.control_key())
}

/// Bytes for a cursor/function key: `\x1b[1;{m}X` / `\x1b[N;{m}~` when a
/// modifier is held, the plain (or SS3) form otherwise.
fn special_key(named: &NamedKey, m: u8, app_cursor: bool) -> Option<Vec<u8>> {
    let letter = |c: char, ss3: bool| -> Vec<u8> {
        if m > 1 {
            format!("\x1b[1;{m}{c}").into_bytes()
        } else if ss3 {
            format!("\x1bO{c}").into_bytes()
        } else {
            format!("\x1b[{c}").into_bytes()
        }
    };
    let tilde = |n: u8| -> Vec<u8> {
        if m > 1 {
            format!("\x1b[{n};{m}~").into_bytes()
        } else {
            format!("\x1b[{n}~").into_bytes()
        }
    };
    Some(match named {
        NamedKey::ArrowUp => letter('A', app_cursor),
        NamedKey::ArrowDown => letter('B', app_cursor),
        NamedKey::ArrowRight => letter('C', app_cursor),
        NamedKey::ArrowLeft => letter('D', app_cursor),
        NamedKey::Home => letter('H', app_cursor),
        NamedKey::End => letter('F', app_cursor),
        NamedKey::F1 => letter('P', true),
        NamedKey::F2 => letter('Q', true),
        NamedKey::F3 => letter('R', true),
        NamedKey::F4 => letter('S', true),
        NamedKey::Insert => tilde(2),
        NamedKey::Delete => tilde(3),
        NamedKey::PageUp => tilde(5),
        NamedKey::PageDown => tilde(6),
        NamedKey::F5 => tilde(15),
        NamedKey::F6 => tilde(17),
        NamedKey::F7 => tilde(18),
        NamedKey::F8 => tilde(19),
        NamedKey::F9 => tilde(20),
        NamedKey::F10 => tilde(21),
        NamedKey::F11 => tilde(23),
        NamedKey::F12 => tilde(24),
        _ => return None,
    })
}

/// `c` with Shift held on a US layout (letters upper-cased, digits and
/// punctuation mapped to their shifted symbol).
fn shifted_char(c: char) -> char {
    match c {
        '1' => '!',
        '2' => '@',
        '3' => '#',
        '4' => '$',
        '5' => '%',
        '6' => '^',
        '7' => '&',
        '8' => '*',
        '9' => '(',
        '0' => ')',
        '-' => '_',
        '=' => '+',
        '[' => '{',
        ']' => '}',
        '\\' => '|',
        ';' => ':',
        '\'' => '"',
        ',' => '<',
        '.' => '>',
        '/' => '?',
        '`' => '~',
        c => c.to_ascii_uppercase(),
    }
}

/// Control code for ctrl+`c` (`None` when the key has none).
fn control_byte(c: char) -> Option<u8> {
    match c.to_ascii_lowercase() {
        c @ 'a'..='z' => Some(c as u8 - b'a' + 1),
        '@' | '2' | ' ' => Some(0),
        '[' | '3' => Some(0x1b),
        '\\' | '4' => Some(0x1c),
        ']' | '5' => Some(0x1d),
        '^' | '6' => Some(0x1e),
        '_' | '7' | '/' | '-' => Some(0x1f),
        '8' => Some(0x7f),
        _ => None,
    }
}

/// Translate a key press into the byte sequence written to the PTY.
/// Returns None when the key is not terminal input (handled elsewhere).
pub fn key_to_bytes(event: &KeyPress, mods: ModifiersState, enc: KeyEncoding) -> Option<Vec<u8>> {
    // ⌘⌫ deletes to the start of the line, ⌘← / ⌘→ go to its start / end,
    // as in Warp, iTerm2 and Ghostty: the program gets ctrl+u / ctrl+a /
    // ctrl+e, the line editors' keys for them (readline, zle, Claude Code,
    // Codex), encoded for its keyboard mode
    let line_key = match &event.logical_key {
        Key::Named(NamedKey::Backspace) => Some("u"),
        Key::Named(NamedKey::ArrowLeft) => Some("a"),
        Key::Named(NamedKey::ArrowRight) => Some("e"),
        _ => None,
    };
    if mods == ModifiersState::SUPER
        && let Some(letter) = line_key
    {
        let key = || Key::Character(letter.into());
        let ctrl_key = KeyPress {
            repeat: event.repeat,
            released: event.released,
            ..KeyPress::new(key(), None, Some(key()))
        };
        return key_to_bytes(&ctrl_key, ModifiersState::CONTROL, enc);
    }
    // other cmd chords are app territory — never leak them to the PTY
    if mods.super_key() {
        return None;
    }
    if enc.kitty_flags != 0 {
        return crate::keyboard::encode(event, mods, enc);
    }
    if event.released {
        return None;
    }
    let ctrl = mods.control_key();
    let alt = mods.alt_key();
    let shift = mods.shift_key();
    // Option composes characters on macOS unless it is configured as Meta
    let meta = alt && (enc.option_as_meta || !cfg!(target_os = "macos"));
    let esc = |mut b: Vec<u8>| {
        if meta {
            b.insert(0, 0x1b);
        }
        b
    };

    if let Key::Named(named) = &event.logical_key {
        if let Some(bytes) = special_key(named, modifier_param(mods), enc.app_cursor) {
            return Some(bytes);
        }
        let bytes = match named {
            NamedKey::Enter => Some(esc(b"\r".to_vec())),
            NamedKey::Backspace if ctrl => Some(esc(vec![0x08])),
            NamedKey::Backspace => Some(esc(vec![0x7f])),
            NamedKey::Tab if shift => Some(b"\x1b[Z".to_vec()),
            NamedKey::Tab => Some(esc(b"\t".to_vec())),
            NamedKey::Escape => Some(esc(vec![0x1b])),
            NamedKey::Space if ctrl => Some(esc(vec![0])),
            NamedKey::Space => Some(esc(b" ".to_vec())),
            _ => None,
        };
        if bytes.is_some() {
            return bytes;
        }
    }

    // the key as printed without modifiers (Option-composed characters on
    // macOS resolve back to the physical letter for ctrl/meta chords)
    let single = |s: &str| {
        let mut cs = s.chars();
        match (cs.next(), cs.next()) {
            (Some(c), None) => Some(c),
            _ => None,
        }
    };
    let base = match (&event.unmodified, &event.logical_key) {
        (Some(Key::Character(s)), _) | (None, Key::Character(s)) => single(s),
        _ => None,
    };

    // ctrl-<key> control codes
    if ctrl {
        let c = match &event.logical_key {
            Key::Character(s) => single(s).filter(|c| control_byte(*c).is_some()),
            _ => None,
        }
        .or(base);
        return c.and_then(control_byte).map(|b| esc(vec![b]));
    }

    // Meta+key: ESC + the unmodified character (shifted when shift is held)
    if meta && let Some(c) = base {
        let c = if shift { shifted_char(c) } else { c };
        let mut bytes = vec![0x1b];
        let mut tmp = [0u8; 4];
        bytes.extend_from_slice(c.encode_utf8(&mut tmp).as_bytes());
        return Some(bytes);
    }

    // plain text (IME-composed or direct)
    match &event.text {
        Some(text) if !text.is_empty() => Some(text.as_bytes().to_vec()),
        _ => None,
    }
}

/// How `session`'s program wants keys encoded.
pub fn session_encoding(session: &rift_pty::Session, option_as_meta: bool) -> KeyEncoding {
    use rift_pty::alacritty_terminal::term::TermMode;
    let mode = *session.term.lock().mode();
    KeyEncoding {
        app_cursor: mode.contains(TermMode::APP_CURSOR),
        option_as_meta,
        kitty_flags: crate::keyboard::flags_from_mode(mode),
    }
}

/// Bracketed paste (DECSET 2004): the text between the markers, with any
/// embedded end marker removed so it cannot terminate the paste early.
pub fn bracketed_paste(text: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(text.len() + 12);
    bytes.extend_from_slice(b"\x1b[200~");
    // Strip to a fixpoint: removing one marker can splice a new one together.
    let mut clean = text.to_string();
    while clean.contains("\x1b[201~") {
        clean = clean.replace("\x1b[201~", "");
    }
    bytes.extend_from_slice(clean.as_bytes());
    bytes.extend_from_slice(b"\x1b[201~");
    bytes
}

/// Text for the owned command editor: line breaks become `\n`, tabs stay,
/// and every other control character (ESC, ^C, ^U, DEL, C1 ...) is dropped so
/// a paste cannot smuggle keystrokes into the submitted command.
pub fn sanitize_editor_paste(text: &str) -> String {
    text.replace("\r\n", "\n")
        .chars()
        .filter_map(|c| match c {
            '\r' => Some('\n'),
            '\n' | '\t' => Some(c),
            c if c.is_control() => None,
            c => Some(c),
        })
        .collect()
}

/// Unbracketed paste: newlines become Enter (CR), like typing them would.
pub fn unbracketed_paste(text: &str) -> Vec<u8> {
    text.replace("\r\n", "\r").replace('\n', "\r").into_bytes()
}

/// Paste bytes for one recipient, framed for its own paste mode.
pub fn paste_bytes(text: &str, bracketed: bool) -> Vec<u8> {
    if bracketed {
        bracketed_paste(text)
    } else {
        unbracketed_paste(text)
    }
}

/// Whether an unbracketed paste of `text` would press Enter.
pub fn paste_submits_lines(text: &str) -> bool {
    text.contains(['\n', '\r'])
}

/// Files as one line for a `kind` shell: each path quoted, separated and
/// followed by a space (a drop, or files copied in the file manager and
/// pasted). A shell inside `wsl` gets the paths it sees.
pub fn paths_text(kind: ShellKind, wsl: bool, paths: &[std::path::PathBuf]) -> String {
    let mut text = String::new();
    for p in paths {
        let mut p = p.to_string_lossy();
        if wsl {
            p = rift_core::wsl::to_posix(&p).into();
        }
        // nothing runs until Enter, so a name the shell cannot take
        // literally is typed all the same
        text.push_str(&quote(kind, &p).unwrap_or_else(|| format!("\"{p}\"")));
        text.push(' ');
    }
    text
}

/// What pasting copied files types: their paths, images included (Claude
/// Code and Codex attach an image from its pasted path; the clipboard's own
/// image of a copied file is only its icon). `None`: no files.
pub fn pasted_files_text(
    kind: ShellKind,
    wsl: bool,
    paths: &[std::path::PathBuf],
) -> Option<String> {
    (!paths.is_empty()).then(|| paths_text(kind, wsl, paths))
}

/// The press a paired phone's key (`rift_remote::Key`, docs/remote-protocol.md)
/// stands for: what the desktop keyboard would deliver for it, so it goes
/// through the same editor keys ([`editor_key`]) or terminal encoding
/// ([`key_to_bytes`], kitty keyboard mode included) as a real key.
///
/// `alt` is the terminal's Meta (an ESC prefix, or the kitty encoder's alt
/// bit): the caller encodes with `option_as_meta` for it, since a phone's
/// alt never composes characters the way macOS Option does.
pub fn remote_key_press(key: rift_remote::Key) -> (KeyPress, ModifiersState) {
    use rift_remote::KeyBase as B;
    let named = |n: NamedKey, text: Option<&str>| {
        KeyPress::new(Key::Named(n), text.map(String::from), Some(Key::Named(n)))
    };
    let press = match key.base {
        B::Letter(c) => {
            let k = Key::Character(c.to_string().into());
            KeyPress::new(k.clone(), None, Some(k))
        }
        B::Space => named(NamedKey::Space, Some(" ")),
        B::Esc => named(NamedKey::Escape, None),
        B::Tab => named(NamedKey::Tab, Some("\t")),
        B::Enter => named(NamedKey::Enter, Some("\r")),
        B::Backspace => named(NamedKey::Backspace, None),
        B::Delete => named(NamedKey::Delete, None),
        B::Insert => named(NamedKey::Insert, None),
        B::Up => named(NamedKey::ArrowUp, None),
        B::Down => named(NamedKey::ArrowDown, None),
        B::Left => named(NamedKey::ArrowLeft, None),
        B::Right => named(NamedKey::ArrowRight, None),
        B::Home => named(NamedKey::Home, None),
        B::End => named(NamedKey::End, None),
        B::PageUp => named(NamedKey::PageUp, None),
        B::PageDown => named(NamedKey::PageDown, None),
        B::F(n) => named(
            [
                NamedKey::F1,
                NamedKey::F2,
                NamedKey::F3,
                NamedKey::F4,
                NamedKey::F5,
                NamedKey::F6,
                NamedKey::F7,
                NamedKey::F8,
                NamedKey::F9,
                NamedKey::F10,
                NamedKey::F11,
                NamedKey::F12,
            ][usize::from(n.clamp(1, 12)) - 1],
            None,
        ),
    };
    let mut mods = ModifiersState::empty();
    mods.set(ModifiersState::CONTROL, key.ctrl);
    mods.set(ModifiersState::ALT, key.alt);
    mods.set(ModifiersState::SHIFT, key.shift);
    (press, mods)
}

/// A phone's `text` as presses for a program in keyboard mode `enc`: the
/// whole text as one press (committed text), except under the kitty flag
/// "report all keys" (8), where text keys are escape codes too: one press
/// per character then, never dropped, with shift for uppercase letters and
/// the US layout's shifted symbols (the encoder attaches the text when the
/// program asked for it, flag 16).
pub fn remote_text_presses(text: &str, enc: KeyEncoding) -> Vec<(KeyPress, ModifiersState)> {
    if enc.kitty_flags & crate::keyboard::ALL_KEYS == 0 {
        let press = KeyPress::new(Key::Character(text.into()), Some(text.into()), None);
        return vec![(press, ModifiersState::empty())];
    }
    const SHIFTED: &str = "~!@#$%^&*()_+{}|:\"<>?";
    const BASE: &str = "`1234567890-=[]\\;',./";
    text.chars()
        .map(|c| {
            let lower = c.to_lowercase().next().filter(|l| *l != c);
            let base = lower.or_else(|| SHIFTED.find(c).and_then(|i| BASE[i..].chars().next()));
            let s = c.to_string();
            let press = KeyPress::new(
                Key::Character(s.as_str().into()),
                Some(s.clone()),
                Some(Key::Character(base.map_or(s, String::from).into())),
            );
            let mut mods = ModifiersState::empty();
            mods.set(ModifiersState::SHIFT, base.is_some());
            (press, mods)
        })
        .collect()
}

/// The bytes of a phone's `presses` for a program in keyboard mode `enc`:
/// each press, and right after it its release when the program asked for
/// key events (a phone's press has no release of its own).
pub fn remote_bytes(presses: &[(KeyPress, ModifiersState)], enc: KeyEncoding) -> Vec<u8> {
    let mut out = Vec::new();
    for (press, mods) in presses {
        let Some(bytes) = key_to_bytes(press, *mods, enc) else {
            continue;
        };
        out.extend(bytes);
        if enc.kitty_flags & crate::keyboard::EVENT_TYPES != 0 {
            let up = KeyPress {
                released: true,
                ..press.clone()
            };
            out.extend(key_to_bytes(&up, *mods, enc).unwrap_or_default());
        }
    }
    out
}

/// What a phone's key does in the command editor at a prompt: the
/// desktop's editor key for the same press, except that no key puts text
/// there (typed, recalled from history, completed, the ghost suggestion,
/// undone): a command line comes only through `run`.
pub fn remote_editor_key(key: rift_remote::Key) -> Option<EditorKey> {
    let (press, mods) = remote_key_press(key);
    editor_key(&press, mods).filter(|k| {
        !matches!(
            k,
            EditorKey::Insert(_)
                | EditorKey::HistoryUp
                | EditorKey::HistoryDown
                | EditorKey::HistorySearch
                | EditorKey::Complete
                | EditorKey::OpenCompletions
                | EditorKey::AcceptGhostWord
                | EditorKey::Undo
                | EditorKey::Redo
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ⌘ gestures (⌘-click, ⌘⏎, ⌘⌫) are Ctrl off macOS: gesture code asks
    /// `primary` / `primary_only`, never `super_key()` alone. Allowed: this
    /// file and keyboard.rs (the helpers, chord lookup, byte encoders), a
    /// chord record (`cmd: m.super_key()`), a check that names Ctrl too (any
    /// chord), an exclusion beside Ctrl / Alt ones, and a macOS-only branch.
    #[test]
    fn super_key_sites_are_platform_aware() {
        let mut bare = Vec::new();
        for (f, src) in crate::source_scan::files() {
            if f == "input.rs" || f == "keyboard.rs" {
                continue;
            }
            let src = crate::source_scan::without_tests(&src);
            let lines: Vec<&str> = src.lines().collect();
            for (i, line) in lines.iter().enumerate() {
                let t = line.trim_start();
                if t.starts_with("//") || !line.contains("super_key()") {
                    continue;
                }
                let near = |w: &str| {
                    lines[i.saturating_sub(1)..(i + 2).min(lines.len())]
                        .iter()
                        .any(|l| l.contains(w))
                };
                let negated = line.split("super_key()").next().is_some_and(|before| {
                    before
                        .trim_end_matches(|c: char| c.is_alphanumeric() || c == '.' || c == '_')
                        .ends_with('!')
                });
                // `super || ctrl …` over several lines
                let any_chord = near("control_key()")
                    && (t.starts_with("||")
                        || lines
                            .get(i + 1)
                            .is_some_and(|n| n.trim_start().starts_with("||")));
                let ok = line.contains("cmd:")
                    || line.contains("control_key()")
                    || any_chord
                    || (negated && (near("control_key()") || near("alt_key()")))
                    || lines[i.saturating_sub(2)..=i]
                        .iter()
                        .any(|l| l.contains("cfg!(target_os = \"macos\")"));
                if !ok {
                    bare.push(format!("{}:{}: {t}", f, i + 1));
                }
            }
        }
        assert!(
            bare.is_empty(),
            "⌘-only checks (use input::primary / primary_only):\n{}",
            bare.join("\n")
        );
    }

    #[test]
    fn the_primary_modifier_is_cmd_on_macos_and_ctrl_elsewhere() {
        use rift_core::keybindings::Platform::{Linux, Mac, Windows};
        let (c, s, a, w) = (
            ModifiersState::CONTROL,
            ModifiersState::SHIFT,
            ModifiersState::ALT,
            ModifiersState::SUPER,
        );
        assert!(primary_on(Mac, w) && !primary_on(Mac, c));
        for p in [Windows, Linux] {
            assert!(primary_on(p, c) && !primary_on(p, w));
            assert!(primary_only_on(p, c) && primary_only_on(p, c | s));
            assert!(!primary_only_on(p, c | a) && !primary_only_on(p, c | w));
        }
        assert!(primary_only_on(Mac, w | s) && !primary_only_on(Mac, w | c));
        let hint = rift_core::keybindings::primary_hint_for;
        assert_eq!(hint("enter", Mac), "⌘⏎");
        assert_eq!(hint("enter", Windows), "Ctrl+Enter");
        assert_eq!(hint("backspace", Linux), "Ctrl+Backspace");

        // the editor's ⌘ chords: Warp's Windows/Linux keys off macOS
        let named = |k| KeyPress::new(Key::Named(k), None, None);
        let z = KeyPress::new(
            Key::Character("z".into()),
            None,
            Some(Key::Character("z".into())),
        );
        for p in [Windows, Linux] {
            let ed = |e: &KeyPress, m| editor_key_on(p, e, m);
            assert_eq!(
                ed(&named(NamedKey::ArrowLeft), c),
                Some(EditorKey::WordLeft)
            );
            assert_eq!(
                ed(&named(NamedKey::ArrowRight), c),
                Some(EditorKey::WordRight)
            );
            assert_eq!(
                ed(&named(NamedKey::ArrowLeft), c | s),
                Some(EditorKey::SelectWordLeft)
            );
            assert_eq!(
                ed(&named(NamedKey::Backspace), c),
                Some(EditorKey::DeleteWordBack)
            );
            assert_eq!(
                ed(&named(NamedKey::Delete), c),
                Some(EditorKey::DeleteWordForward)
            );
            assert_eq!(ed(&z, c), Some(EditorKey::Undo));
            assert_eq!(ed(&z, c | s), Some(EditorKey::Redo));
            // the shell's ⌃ keys stay
            let a_key = KeyPress::new(Key::Character("a".into()), None, None);
            assert_eq!(ed(&a_key, c), Some(EditorKey::Home));
        }
        // macOS unchanged: ⌘← is Home, ⌃→ takes a ghost word, ⌃Z is not undo
        assert_eq!(
            editor_key_on(Mac, &named(NamedKey::ArrowLeft), w),
            Some(EditorKey::Home)
        );
        assert_eq!(
            editor_key_on(Mac, &named(NamedKey::ArrowRight), c),
            Some(EditorKey::AcceptGhostWord)
        );
        assert_eq!(editor_key_on(Mac, &z, w), Some(EditorKey::Undo));
        assert_eq!(editor_key_on(Mac, &z, c), None);
    }

    #[test]
    fn altgr_characters_are_text_not_ctrl_alt_chords() {
        use rift_core::keybindings::Platform;
        let ch = |s: &str| Key::Character(s.into());
        let ca = ModifiersState::CONTROL | ModifiersState::ALT;
        let win = Platform::Windows;
        // a press that typed its key's character (`text` = the key)
        let typed = |p: Platform, m: ModifiersState, u: &str, l: &str| {
            altgr_typed(p, m, Some(&ch(u)), &ch(l), Some(l))
        };
        // German AltGr+E = €, AltGr+Q = @, Polish AltGr+A = ą, AltGr+Shift+A = Ą
        assert!(typed(win, ca, "e", "€"));
        assert!(typed(win, ca, "q", "@"));
        assert!(typed(win, ca, "a", "ą"));
        assert!(typed(win, ca | ModifiersState::SHIFT, "a", "Ą"));
        // a real Ctrl+Alt+T (US layout): its letter, or a control character
        assert!(!typed(win, ca, "t", "t"));
        assert!(!altgr_typed(win, ca, Some(&ch("t")), &ch("\u{14}"), None));
        assert!(!typed(win, ca | ModifiersState::SHIFT, "t", "T"));
        // a US Ctrl+Alt+Shift+1 reports "!" as its key but types nothing:
        // a chord, not AltGr
        assert!(!altgr_typed(
            win,
            ca | ModifiersState::SHIFT,
            Some(&ch("1")),
            &ch("!"),
            None
        ));
        // only Windows reports AltGr as Ctrl+Alt; only Ctrl+Alt is AltGr
        for p in [Platform::Mac, Platform::Linux] {
            assert!(!typed(p, ca, "e", "€"));
        }
        assert!(!typed(win, ModifiersState::ALT, "e", "€"));
        assert!(!typed(win, ModifiersState::CONTROL, "e", "€"));
        assert_eq!(
            without_altgr(ca | ModifiersState::SHIFT),
            ModifiersState::SHIFT
        );

        // end to end: € types, Ctrl+Alt+T still reopens a tab
        let km = rift_core::Keymap::from_overrides_for(&Default::default(), win);
        let mut o = std::collections::BTreeMap::new();
        o.insert("attention_center".to_string(), "ctrl+alt+e".to_string());
        let km_e = rift_core::Keymap::from_overrides_for(&o, win);
        let euro = KeyPress::new(ch("€"), Some("€".into()), Some(ch("e")));
        let mods = if altgr_typed(
            win,
            ca,
            euro.unmodified.as_ref(),
            &euro.logical_key,
            euro.text.as_deref(),
        ) {
            without_altgr(ca)
        } else {
            ca
        };
        let c = KeyPress::new(ch("c"), None, Some(ch("c")));
        let ctrl = ModifiersState::CONTROL;
        assert_eq!(bound_action(&c, ctrl, &km), None);
        assert_eq!(clipboard_chord(&c, ctrl), Some(AppAction::Copy));
        assert_eq!(clipboard_chord(&c, ctrl | ModifiersState::ALT), None);
        assert_eq!(app_action(&euro, mods, &km_e), None);
        assert_eq!(editor_key(&euro, mods), Some(EditorKey::Insert("€".into())));
        let t = KeyPress::new(ch("t"), None, Some(ch("t")));
        assert!(!altgr_typed(
            win,
            ca,
            t.unmodified.as_ref(),
            &t.logical_key,
            t.text.as_deref()
        ));
        assert_eq!(app_action(&t, ca, &km), Some(AppAction::ReopenClosedTab));
    }

    /// Every key of the protocol's grammar (each one's name parses back to
    /// it).
    fn every_remote_key() -> Vec<rift_remote::Key> {
        use rift_remote::{Key as R, KeyBase as B};
        let mut named = vec![
            B::Esc,
            B::Tab,
            B::Enter,
            B::Backspace,
            B::Delete,
            B::Insert,
            B::Up,
            B::Down,
            B::Left,
            B::Right,
            B::Home,
            B::End,
            B::PageUp,
            B::PageDown,
        ];
        named.extend((1..=12).map(B::F));
        let key = |m: u8, base| R {
            ctrl: m & 1 != 0,
            alt: m & 2 != 0,
            shift: m & 4 != 0,
            base,
        };
        let mut all: Vec<R> = (0..8)
            .flat_map(|m| named.iter().map(move |&b| key(m, b)))
            .collect();
        for m in 1..4 {
            all.extend(
                ('a'..='z')
                    .map(B::Letter)
                    .chain([B::Space])
                    .map(|b| key(m, b)),
            );
        }
        for k in &all {
            assert_eq!(R::parse(&k.name()), Some(*k), "{k:?}");
        }
        assert_eq!(all.len(), 289);
        all
    }

    fn remote(name: &str) -> (KeyPress, ModifiersState) {
        remote_key_press(rift_remote::Key::parse(name).unwrap())
    }

    /// Option chords bound to block actions reach a running program (Codex
    /// reads ⌥↑ / ⌥↓); their ⌘ / ⌃⇧ twins stay app shortcuts.
    #[test]
    fn option_block_chords_pass_to_programs() {
        let km = rift_core::Keymap::from_overrides(&Default::default());
        let press = |key: Key, unmod: Key| KeyPress::new(key, None, Some(unmod));
        let up = || Key::Named(NamedKey::ArrowUp);
        let down = || Key::Named(NamedKey::ArrowDown);
        let f = || Key::Character("f".into());
        let alt = ModifiersState::ALT;
        let alt_shift = ModifiersState::ALT | ModifiersState::SHIFT;
        for (event, mods) in [
            (press(up(), up()), alt),
            (press(down(), down()), alt),
            (press(Key::Character("Ï".into()), f()), alt_shift),
        ] {
            let action = app_action(&event, mods, &km).expect("bound");
            assert!(action.needs_editor(), "{action:?}");
        }
        let twin = app_action(
            &press(up(), up()),
            ModifiersState::SUPER | ModifiersState::SHIFT,
            &km,
        );
        assert_eq!(twin, Some(AppAction::BookmarkPrev));
        assert!(!AppAction::BookmarkPrev.needs_editor());
    }

    /// ⌃⇧1…⌃⇧9 open the + menu's profiles, also when Shift turned the
    /// digit into its symbol (`!` on most layouts); a shifted chord bound
    /// as the symbol keeps its own action.
    #[test]
    fn ctrl_shift_digits_open_profiles_through_the_shifted_symbol() {
        let km = rift_core::Keymap::from_overrides(&Default::default());
        let ctrl_shift = ModifiersState::CONTROL | ModifiersState::SHIFT;
        let press = |key: &str, unmod: &str| {
            KeyPress::new(
                Key::Character(key.into()),
                None,
                Some(Key::Character(unmod.into())),
            )
        };
        assert_eq!(
            app_action(&press("!", "1"), ctrl_shift, &km),
            Some(AppAction::NewTabProfile(1))
        );
        assert_eq!(
            app_action(&press("(", "9"), ctrl_shift, &km),
            Some(AppAction::NewTabProfile(9))
        );
        assert_eq!(
            app_action(&press("2", "2"), ctrl_shift, &km),
            Some(AppAction::NewTabProfile(2))
        );
        assert_eq!(action_from_name("new_tab_profile_10"), None);
        // a binding that names the symbol itself still wins
        let mut over = std::collections::BTreeMap::new();
        over.insert("open_about".to_string(), "ctrl+shift+!".to_string());
        let km = rift_core::Keymap::from_overrides(&over);
        assert_eq!(
            app_action(&press("!", "1"), ctrl_shift, &km),
            Some(AppAction::OpenAbout)
        );
    }

    #[test]
    fn remote_keys_at_a_prompt_are_the_editors_keys() {
        let editor = |name: &str| remote_editor_key(rift_remote::Key::parse(name).unwrap());
        for (name, want) in [
            ("ctrl+c", Some(EditorKey::Interrupt)),
            ("ctrl+d", Some(EditorKey::Eof)),
            ("ctrl+u", Some(EditorKey::ClearLine)),
            ("ctrl+a", Some(EditorKey::Home)),
            ("ctrl+e", Some(EditorKey::End)),
            ("ctrl+k", Some(EditorKey::KillToEnd)),
            ("ctrl+w", Some(EditorKey::DeleteWordBack)),
            ("ctrl+l", Some(EditorKey::ClearScreen)),
            ("enter", Some(EditorKey::Submit)),
            ("shift+tab", Some(EditorKey::PrevCompletion)),
            ("esc", Some(EditorKey::Dismiss)),
            ("backspace", Some(EditorKey::Backspace)),
            ("left", Some(EditorKey::Left)),
            ("right", Some(EditorKey::Right)),
            ("home", Some(EditorKey::Home)),
            ("end", Some(EditorKey::End)),
            ("delete", Some(EditorKey::Delete)),
            ("alt+backspace", Some(EditorKey::DeleteWordBack)),
            ("alt+delete", Some(EditorKey::DeleteWordForward)),
            ("alt+left", Some(EditorKey::WordLeft)),
            ("alt+right", Some(EditorKey::WordRight)),
            ("shift+left", Some(EditorKey::SelectLeft)),
            ("shift+home", Some(EditorKey::SelectHome)),
            // these would put text on the line (history, history search,
            // completion, the ghost suggestion): nothing happens
            ("up", None),
            ("down", None),
            ("ctrl+r", None),
            ("tab", None),
            // macOS: ⌃→ takes a word of the ghost text (nothing here);
            // Windows and Linux: Ctrl+→ moves by word (`primary`)
            (
                "ctrl+right",
                (!cfg!(target_os = "macos")).then_some(EditorKey::WordRight),
            ),
            // no editor meaning: nothing happens (never typed as text)
            ("ctrl+z", None),
            ("pageup", None),
            ("pagedown", None),
            ("insert", None),
            ("f1", None),
            ("ctrl+space", None),
            ("alt+b", None),
            // the desktop inserts a newline or a space for these; a phone's
            // command line comes only through `run`
            ("shift+enter", None),
            ("alt+enter", None),
            ("alt+space", None),
        ] {
            assert_eq!(editor(name), want, "{name}");
        }
        // no key puts text on the command line
        for key in every_remote_key() {
            assert!(
                !matches!(
                    remote_editor_key(key),
                    Some(
                        EditorKey::Insert(_)
                            | EditorKey::HistoryUp
                            | EditorKey::HistoryDown
                            | EditorKey::HistorySearch
                            | EditorKey::Complete
                            | EditorKey::OpenCompletions
                            | EditorKey::AcceptGhostWord
                            | EditorKey::Undo
                            | EditorKey::Redo
                    )
                ),
                "{key:?}"
            );
        }
        // the keys that submit the line (the window refuses them while it
        // has text)
        let submits: Vec<String> = every_remote_key()
            .into_iter()
            .filter(|k| remote_editor_key(*k) == Some(EditorKey::Submit))
            .map(|k| k.name())
            .collect();
        assert!(submits.contains(&"enter".to_string()), "{submits:?}");
    }

    #[test]
    fn remote_text_in_kitty_all_keys_mode_is_one_press_per_character() {
        let text = |t: &str, flags: u8| {
            let enc = KeyEncoding {
                kitty_flags: flags,
                option_as_meta: true,
                ..KeyEncoding::default()
            };
            String::from_utf8(remote_bytes(&remote_text_presses(t, enc), enc)).unwrap()
        };
        // committed text without "report all keys"
        assert_eq!(text("hello", 0), "hello");
        assert_eq!(text("hello", 1), "hello");
        // 9 (+ all keys): each character a key, uppercase shifted
        assert_eq!(
            text("hello", 9),
            "\x1b[104u\x1b[101u\x1b[108u\x1b[108u\x1b[111u"
        );
        assert_eq!(text("A", 9), "\x1b[97;2u");
        // 11 (+ event types): each press followed by its release
        assert_eq!(
            text("hello", 11),
            "\x1b[104u\x1b[104;1:3u\x1b[101u\x1b[101;1:3u\x1b[108u\x1b[108;1:3u\
             \x1b[108u\x1b[108;1:3u\x1b[111u\x1b[111;1:3u"
        );
        assert_eq!(text("A", 11), "\x1b[97;2u\x1b[97;2:3u");
        // 25 (+ associated text): the text rides along
        assert_eq!(
            text("hello", 25),
            "\x1b[104;1;104u\x1b[101;1;101u\x1b[108;1;108u\x1b[108;1;108u\x1b[111;1;111u"
        );
        assert_eq!(text("A", 25), "\x1b[97;2;65u");
        // shifted symbols on their US keys (13: + alternate keys); other
        // characters are their own key
        assert_eq!(text("!", 13), "\x1b[49:33;2u");
        assert_eq!(text("é", 9), "\x1b[233u");
        assert_eq!(text("a b", 9), "\x1b[97u\x1b[32u\x1b[98u");
    }

    #[test]
    fn remote_keys_in_a_program_are_the_terminals_bytes() {
        // a phone's alt is always Meta (the app encodes with option_as_meta)
        let legacy = KeyEncoding {
            option_as_meta: true,
            ..KeyEncoding::default()
        };
        let bytes = |name: &str, enc: KeyEncoding| {
            let (press, mods) = remote(name);
            key_to_bytes(&press, mods, enc)
        };
        for (name, want) in [
            ("alt+b", &b"\x1bb"[..]),
            ("alt+f", b"\x1bf"),
            ("ctrl+alt+c", b"\x1b\x03"),
            ("ctrl+space", b"\0"),
            ("alt+space", b"\x1b "),
            ("ctrl+alt+space", b"\x1b\0"),
            ("alt+backspace", b"\x1b\x7f"),
            ("alt+enter", b"\x1b\r"),
            ("delete", b"\x1b[3~"),
            ("insert", b"\x1b[2~"),
            ("ctrl+alt+delete", b"\x1b[3;7~"),
            ("f1", b"\x1bOP"),
            ("f12", b"\x1b[24~"),
            ("shift+f5", b"\x1b[15;2~"),
            ("ctrl+alt+shift+f2", b"\x1b[1;8Q"),
            ("alt+up", b"\x1b[1;3A"),
            ("shift+tab", b"\x1b[Z"),
        ] {
            assert_eq!(bytes(name, legacy).as_deref(), Some(want), "{name}");
        }
        for (name, want) in [
            ("ctrl+c", &b"\x03"[..]),
            ("ctrl+z", b"\x1a"),
            ("ctrl+a", b"\x01"),
            ("esc", b"\x1b"),
            ("tab", b"\t"),
            ("shift+tab", b"\x1b[Z"),
            ("enter", b"\r"),
            ("backspace", b"\x7f"),
            ("up", b"\x1b[A"),
            ("left", b"\x1b[D"),
            ("home", b"\x1b[H"),
            ("end", b"\x1b[F"),
            ("pageup", b"\x1b[5~"),
            ("pagedown", b"\x1b[6~"),
        ] {
            assert_eq!(bytes(name, legacy).as_deref(), Some(want), "{name}");
        }
        // the program's cursor mode applies
        let app = KeyEncoding {
            app_cursor: true,
            ..legacy
        };
        assert_eq!(bytes("up", app).as_deref(), Some(&b"\x1bOA"[..]));
        // kitty keyboard mode: the encoder's sequences, not legacy bytes
        let kitty = KeyEncoding {
            kitty_flags: 1,
            ..legacy
        };
        assert_eq!(bytes("ctrl+c", kitty).as_deref(), Some(&b"\x1b[99;5u"[..]));
        assert_eq!(bytes("esc", kitty).as_deref(), Some(&b"\x1b[27u"[..]));
        assert_eq!(bytes("alt+b", kitty).as_deref(), Some(&b"\x1b[98;3u"[..]));
        assert_eq!(
            bytes("ctrl+space", kitty).as_deref(),
            Some(&b"\x1b[32;5u"[..])
        );
        // every protocol key reaches a program, in both encodings
        for key in every_remote_key() {
            let (press, mods) = remote_key_press(key);
            for enc in [legacy, kitty] {
                assert!(
                    key_to_bytes(&press, mods, enc).is_some_and(|b| !b.is_empty()),
                    "{key:?} {enc:?}"
                );
            }
        }
    }

    #[test]
    fn pasted_files_type_their_paths() {
        use std::path::PathBuf;
        let p = |s: &str| PathBuf::from(s);
        assert_eq!(
            pasted_files_text(ShellKind::Zsh, false, &[p("/Users/me/notes.txt")]).as_deref(),
            Some("/Users/me/notes.txt ")
        );
        assert_eq!(
            pasted_files_text(
                ShellKind::Zsh,
                false,
                &[p("/tmp/my file.pdf"), p("/tmp/shot.PNG")]
            )
            .as_deref(),
            Some("'/tmp/my file.pdf' /tmp/shot.PNG ")
        );
        assert_eq!(
            pasted_files_text(ShellKind::Zsh, false, &[p("/tmp/shot.png")]).as_deref(),
            Some("/tmp/shot.png ")
        );
        assert_eq!(pasted_files_text(ShellKind::Zsh, false, &[]), None);
    }

    #[test]
    fn paste_encoding() {
        assert_eq!(
            bracketed_paste("a\x1b[201~b\n"),
            b"\x1b[200~ab\n\x1b[201~".to_vec()
        );
        // a marker spliced together by the removal of another is stripped too
        assert_eq!(
            bracketed_paste("\x1b[2\x1b[201~01~"),
            b"\x1b[200~\x1b[201~".to_vec()
        );
        assert_eq!(
            sanitize_editor_paste("a\x15b\x1b[31m\x03\r\nc\rd\te\x7f"),
            "ab[31m\nc\nd\te"
        );
        assert_eq!(unbracketed_paste("a\r\nb\nc"), b"a\rb\rc".to_vec());
        assert!(paste_submits_lines("ls\n"));
        assert!(paste_submits_lines("a\rb"));
        assert!(!paste_submits_lines("echo one line"));
    }

    fn named(k: NamedKey) -> KeyPress {
        KeyPress::new(Key::Named(k), None, None)
    }

    fn ch(c: &str, text: Option<&str>, unmodified: &str) -> KeyPress {
        KeyPress::new(
            Key::Character(c.into()),
            text.map(str::to_string),
            Some(Key::Character(unmodified.into())),
        )
    }

    const PLAIN: KeyEncoding = KeyEncoding {
        app_cursor: false,
        option_as_meta: false,
        kitty_flags: 0,
    };
    const NONE: ModifiersState = ModifiersState::empty();

    #[test]
    fn shell_widget_keys() {
        use rift_core::shell_widget::WidgetKey;
        let ctrl = ModifiersState::CONTROL;
        let alt = ModifiersState::ALT;
        assert_eq!(
            widget_key(&ch("r", None, "r"), ctrl, false),
            Some(WidgetKey::History)
        );
        assert_eq!(
            widget_key(&ch("t", None, "t"), ctrl, false),
            Some(WidgetKey::Files)
        );
        // ⌥C composes ç unless Option is Meta (macOS)
        let opt_c = ch("ç", Some("ç"), "c");
        assert_eq!(widget_key(&opt_c, alt, true), Some(WidgetKey::Cd));
        assert_eq!(
            widget_key(&opt_c, alt, false),
            (!cfg!(target_os = "macos")).then_some(WidgetKey::Cd)
        );
        // other chords and plain letters are not widget keys
        assert_eq!(widget_key(&ch("r", Some("r"), "r"), NONE, true), None);
        assert_eq!(
            widget_key(&ch("r", None, "r"), ctrl | ModifiersState::SHIFT, true),
            None
        );
        assert_eq!(widget_key(&ch("c", None, "c"), ctrl, true), None);
        assert_eq!(widget_key(&ch("r", None, "r"), ctrl | alt, true), None);
    }

    #[test]
    fn cmd_backspace_kills_to_line_start() {
        let bs = named(NamedKey::Backspace);
        assert_eq!(
            key_to_bytes(&bs, ModifiersState::SUPER, PLAIN),
            Some(vec![0x15])
        );
        // kitty keyboard mode: ctrl+u in CSI u form
        let kitty = KeyEncoding {
            kitty_flags: 1,
            ..PLAIN
        };
        assert_eq!(
            key_to_bytes(&bs, ModifiersState::SUPER, kitty),
            Some(b"\x1b[117;5u".to_vec())
        );
        // other cmd chords stay with the app
        let shifted = ModifiersState::SUPER | ModifiersState::SHIFT;
        assert_eq!(key_to_bytes(&bs, shifted, PLAIN), None);
        assert_eq!(
            key_to_bytes(&ch("k", Some("k"), "k"), ModifiersState::SUPER, PLAIN),
            None
        );
    }

    #[test]
    fn cmd_arrows_go_to_line_start_and_end() {
        let (left, right) = (named(NamedKey::ArrowLeft), named(NamedKey::ArrowRight));
        assert_eq!(
            key_to_bytes(&left, ModifiersState::SUPER, PLAIN),
            Some(vec![0x01])
        );
        assert_eq!(
            key_to_bytes(&right, ModifiersState::SUPER, PLAIN),
            Some(vec![0x05])
        );
        // kitty keyboard mode (Codex, Claude Code): ctrl+a / ctrl+e as CSI u
        let kitty = KeyEncoding {
            kitty_flags: 1,
            ..PLAIN
        };
        assert_eq!(
            key_to_bytes(&left, ModifiersState::SUPER, kitty),
            Some(b"\x1b[97;5u".to_vec())
        );
        assert_eq!(
            key_to_bytes(&right, ModifiersState::SUPER, kitty),
            Some(b"\x1b[101;5u".to_vec())
        );
        // ⇧⌘← (select to line start) and ⌘↑ stay with the app
        let shifted = ModifiersState::SUPER | ModifiersState::SHIFT;
        assert_eq!(key_to_bytes(&left, shifted, PLAIN), None);
        assert_eq!(
            key_to_bytes(&named(NamedKey::ArrowUp), ModifiersState::SUPER, PLAIN),
            None
        );
    }

    #[test]
    fn arrows_follow_app_cursor_mode() {
        let up = named(NamedKey::ArrowUp);
        assert_eq!(key_to_bytes(&up, NONE, PLAIN).unwrap(), b"\x1b[A");
        let app = KeyEncoding {
            app_cursor: true,
            ..PLAIN
        };
        assert_eq!(key_to_bytes(&up, NONE, app).unwrap(), b"\x1bOA");
        assert_eq!(
            key_to_bytes(&named(NamedKey::Home), NONE, app).unwrap(),
            b"\x1bOH"
        );
        // modified arrows always use the CSI form
        assert_eq!(
            key_to_bytes(&up, ModifiersState::CONTROL, app).unwrap(),
            b"\x1b[1;5A"
        );
        assert_eq!(
            key_to_bytes(&named(NamedKey::ArrowLeft), ModifiersState::SHIFT, PLAIN).unwrap(),
            b"\x1b[1;2D"
        );
    }

    #[test]
    fn function_keys() {
        let key = |k| key_to_bytes(&named(k), NONE, PLAIN).unwrap();
        assert_eq!(key(NamedKey::F1), b"\x1bOP");
        assert_eq!(key(NamedKey::F4), b"\x1bOS");
        assert_eq!(key(NamedKey::F5), b"\x1b[15~");
        assert_eq!(key(NamedKey::F10), b"\x1b[21~");
        assert_eq!(key(NamedKey::F12), b"\x1b[24~");
        assert_eq!(
            key_to_bytes(&named(NamedKey::F2), ModifiersState::SHIFT, PLAIN).unwrap(),
            b"\x1b[1;2Q"
        );
        assert_eq!(
            key_to_bytes(&named(NamedKey::Delete), ModifiersState::CONTROL, PLAIN).unwrap(),
            b"\x1b[3;5~"
        );
    }

    #[test]
    fn control_codes() {
        let c = ch("c", None, "c");
        assert_eq!(
            key_to_bytes(&c, ModifiersState::CONTROL, PLAIN).unwrap(),
            [3]
        );
        let bs = named(NamedKey::Backspace);
        assert_eq!(
            key_to_bytes(&bs, ModifiersState::CONTROL, PLAIN).unwrap(),
            [8]
        );
        assert_eq!(key_to_bytes(&bs, NONE, PLAIN).unwrap(), [0x7f]);
        assert_eq!(
            key_to_bytes(&named(NamedKey::Space), ModifiersState::CONTROL, PLAIN).unwrap(),
            [0]
        );
    }

    #[test]
    fn ctrl_minus_and_meta_shift_symbols() {
        let minus = ch("-", Some("-"), "-");
        assert_eq!(
            key_to_bytes(&minus, ModifiersState::CONTROL, PLAIN).unwrap(),
            [0x1f]
        );
        let one = ch("!", Some("!"), "1");
        let meta = KeyEncoding {
            option_as_meta: true,
            ..PLAIN
        };
        assert_eq!(
            key_to_bytes(&one, ModifiersState::ALT | ModifiersState::SHIFT, meta).unwrap(),
            b"\x1b!"
        );
        // ctrl+space must not type a space into the editor: it opens the
        // completions (`tab_behavior = "autosuggestion"`)
        assert_eq!(
            editor_key(&named(NamedKey::Space), ModifiersState::CONTROL),
            Some(EditorKey::OpenCompletions)
        );
        assert_eq!(
            editor_key(&named(NamedKey::Space), NONE),
            Some(EditorKey::Insert(" ".into()))
        );
    }

    #[test]
    fn option_as_meta_sends_escape_prefix() {
        // macOS Option+b composes "∫"; as Meta it must send ESC b
        let press = ch("∫", Some("∫"), "b");
        let meta = KeyEncoding {
            option_as_meta: true,
            ..PLAIN
        };
        assert_eq!(
            key_to_bytes(&press, ModifiersState::ALT, meta).unwrap(),
            b"\x1bb"
        );
        assert_eq!(
            key_to_bytes(&named(NamedKey::Backspace), ModifiersState::ALT, meta).unwrap(),
            b"\x1b\x7f"
        );
        if cfg!(target_os = "macos") {
            // composing Option keeps the composed character
            assert_eq!(
                key_to_bytes(&press, ModifiersState::ALT, PLAIN).unwrap(),
                "∫".as_bytes()
            );
        }
    }

    #[test]
    fn held_shortcuts_do_not_repeat_destructive_actions() {
        assert!(!AppAction::ClosePane.repeatable());
        assert!(!AppAction::Quit.repeatable());
        assert!(!AppAction::NewTab.repeatable());
        assert!(AppAction::ScrollUp.repeatable());
        assert!(AppAction::FontIncrease.repeatable());
    }

    #[test]
    fn plain_text_and_cmd() {
        let a = ch("a", Some("a"), "a");
        assert_eq!(key_to_bytes(&a, NONE, PLAIN).unwrap(), b"a");
        assert!(key_to_bytes(&a, ModifiersState::SUPER, PLAIN).is_none());
    }
}
