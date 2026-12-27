//! Native macOS menu bar (Rift · File · Edit · View · Tab · Blocks ·
//! Window · Help). Every item names an app action or an editor chord; activating one
//! replays the item's key chord through `App::on_key`, so a menu click and
//! the keyboard shortcut take exactly the same route (overlays, editor vs
//! raw mode). Shortcut labels come from the live keymap, so `[keybindings]`
//! overrides show up in the menus after a config reload.
//!
//! [`MenuState`] is what the items say: Show or Hide, Pin or Unpin, and which
//! ones can do nothing now (dimmed). A dimmed item leaves its key to the window.

use muda::accelerator::Accelerator;
use muda::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use rift_core::Keymap;

/// What a menu item does when chosen.
#[derive(Debug, Clone, PartialEq)]
pub enum MenuCommand {
    /// A keymap action name (`new_tab`, `palette`, …).
    Action(String),
    /// A fixed editor chord that is not a keymap action (`cmd+z`).
    Chord(String),
    /// The active tab's colour (none: no colour).
    TabColor(Option<usize>),
    /// The active tab joins a group.
    JoinGroup(u64),
}

impl MenuCommand {
    fn id(&self) -> String {
        match self {
            MenuCommand::Action(a) => format!("action:{a}"),
            MenuCommand::Chord(c) => format!("chord:{c}"),
            MenuCommand::TabColor(None) => "tabcolor:none".into(),
            MenuCommand::TabColor(Some(i)) => format!("tabcolor:{i}"),
            MenuCommand::JoinGroup(id) => format!("joingroup:{id}"),
        }
    }

    pub fn from_id(id: &str) -> Option<MenuCommand> {
        if let Some(a) = id.strip_prefix("action:") {
            return Some(MenuCommand::Action(a.to_string()));
        }
        if let Some(c) = id.strip_prefix("tabcolor:") {
            return Some(MenuCommand::TabColor(match c {
                "none" => None,
                i => Some(i.parse().ok()?),
            }));
        }
        if let Some(g) = id.strip_prefix("joingroup:") {
            return Some(MenuCommand::JoinGroup(g.parse().ok()?));
        }
        id.strip_prefix("chord:")
            .map(|c| MenuCommand::Chord(c.to_string()))
    }
}

/// What the menu items say about the window in front.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MenuState {
    pub files: bool,
    pub changes: bool,
    pub notifications: bool,
    pub ai_limits: bool,
    pub full_screen: bool,
    pub on_top: bool,
    /// Find is open (in the terminal or the file viewer).
    pub finding: bool,
    pub tabs: usize,
    /// The active tab's place.
    pub tab: usize,
    pub pinned: bool,
    /// Two shells or more side by side.
    pub split: bool,
    /// Two panes or more, the file viewer's among them.
    pub panes: bool,
    /// The Settings tab shows.
    pub settings: bool,
    pub maximized: bool,
    pub sync: bool,
    pub movable: bool,
    /// The active tab's colour: none, a named one, or a custom one.
    pub color: Option<Option<usize>>,
    /// The groups the active tab can join.
    pub groups: Vec<(u64, String)>,
    pub closed_tabs: bool,
    pub blocks: bool,
    /// ⌘K clears something: no full-screen program runs.
    pub clears: bool,
}

/// What an action's item says in `s`: its own text (none: as built), and
/// whether it can do something.
fn says(action: &str, s: &MenuState) -> (Option<&'static str>, bool) {
    let shown =
        |on: bool, hide: &'static str, show: &'static str| Some(if on { hide } else { show });
    match action {
        "toggle_explorer" => (shown(s.files, "Hide Files", "Show Files"), true),
        "toggle_review" => (shown(s.changes, "Hide Changes", "Show Changes"), true),
        "attention_center" => (
            shown(s.notifications, "Hide Notifications", "Show Notifications"),
            true,
        ),
        "ai_limits" => (shown(s.ai_limits, "Hide AI Limits", "Show AI Limits"), true),
        "toggle_fullscreen" => (
            shown(s.full_screen, "Exit Full Screen", "Enter Full Screen"),
            true,
        ),
        "maximize_pane" => (shown(s.maximized, "Restore Pane", "Maximize Pane"), s.split),
        "pin_tab" => (shown(s.pinned, "Unpin", "Pin"), s.tabs > 0),
        "equalize_panes" => (None, s.panes && !s.maximized),
        "navigate_left" | "navigate_right" | "navigate_up" | "navigate_down" => (None, s.panes),
        "toggle_sync_inputs" => (None, s.split || s.sync),
        // from Settings they go back to a terminal tab
        "tab_next" | "tab_prev" => (None, s.tabs > 1 || (s.settings && s.tabs > 0)),
        "close_other_tabs" => (None, s.tabs > 1),
        "move_tab_left" => (None, s.tab > 0),
        "move_tab_right" | "close_tabs_right" => (None, s.tab + 1 < s.tabs),
        "move_tab_to_new_window" => (None, s.movable),
        "group_tab" => (None, s.tabs > 0 && !s.pinned),
        "rename_tab" | "duplicate_tab" | "set_tab_color" => (None, s.tabs > 0),
        "reopen_closed_tab" => (None, s.closed_tabs),
        "select_block_prev" | "select_block_next" | "copy_block_command" | "copy_block_output"
        | "reinput" | "block_menu" | "bookmark_toggle" | "bookmark_prev" | "bookmark_next"
        | "filter_block" => (None, s.blocks),
        "clear_blocks" => (None, s.clears),
        _ => (None, true),
    }
}

/// The installed menu (kept alive for as long as the app runs).
pub struct MenuBar {
    _menu: Menu,
    /// The action items, by name.
    items: Vec<(String, MenuItem)>,
    find: [MenuItem; 2],
    on_top: CheckMenuItem,
    sync: CheckMenuItem,
    colors: Vec<(Option<usize>, CheckMenuItem)>,
    color_menu: Submenu,
    group_menu: Submenu,
    /// What the items say now.
    shown: Option<MenuState>,
}

impl MenuBar {
    /// Make the items say `s`.
    pub fn show(&mut self, s: MenuState) {
        if self.shown.as_ref() == Some(&s) {
            return;
        }
        for (action, item) in &self.items {
            let (text, enabled) = says(action, &s);
            if let Some(text) = text
                && item.text() != text
            {
                item.set_text(text);
            }
            if item.is_enabled() != enabled {
                item.set_enabled(enabled);
            }
        }
        for item in &self.find {
            item.set_enabled(s.finding);
        }
        self.on_top.set_checked(s.on_top);
        self.sync.set_checked(s.sync);
        self.sync.set_enabled(says("toggle_sync_inputs", &s).1);
        for (color, item) in &self.colors {
            item.set_checked(s.color == Some(*color));
        }
        self.color_menu.set_enabled(s.tabs > 0);
        self.group_menu.set_enabled(says("group_tab", &s).1);
        if self.shown.as_ref().map(|old| &old.groups) != Some(&s.groups) {
            // New Group stays first
            while self.group_menu.items().len() > 1 {
                let _ = self.group_menu.remove_at(1);
            }
            if !s.groups.is_empty() {
                let _ = self.group_menu.append(&PredefinedMenuItem::separator());
            }
            for (id, name) in &s.groups {
                let id = MenuCommand::JoinGroup(*id).id();
                let _ = self
                    .group_menu
                    .append(&MenuItem::with_id(id, name, true, None));
            }
        }
        self.shown = Some(s);
    }

    /// A check item toggled itself when it was chosen: say everything again.
    pub fn stale(&mut self) {
        self.shown = None;
    }
}

/// The action items of `menu`, by name.
fn collect(menu: &Submenu, out: &mut Vec<(String, MenuItem)>) {
    for kind in menu.items() {
        if let Some(item) = kind.as_menuitem()
            && let Some(MenuCommand::Action(a)) = MenuCommand::from_id(&item.id().0)
        {
            out.push((a, item.clone()));
        }
    }
}

/// Shifted US symbols → the physical key muda names.
fn physical(key: &str) -> Option<(&'static str, bool)> {
    Some(match key {
        "}" => ("]", true),
        "{" => ("[", true),
        "+" => ("=", true),
        "_" => ("-", true),
        "|" => ("\\", true),
        ":" => (";", true),
        "\"" => ("'", true),
        "<" => (",", true),
        ">" => (".", true),
        "?" => ("/", true),
        "~" => ("`", true),
        _ => return None,
    })
}

/// Menu accelerator for a chord. Only ⌘ chords become key equivalents: a
/// ctrl-only equivalent would steal the key from programs in the terminal.
fn accelerator(chord: &str) -> Option<Accelerator> {
    let b = rift_core::keybindings::Binding::parse(chord)?;
    if !b.cmd {
        return None;
    }
    let (key, extra_shift) = match physical(&b.key) {
        Some((k, s)) => (k.to_string(), s),
        None => (b.key.clone(), false),
    };
    let mut parts = Vec::new();
    if b.ctrl {
        parts.push("ctrl");
    }
    if b.alt {
        parts.push("alt");
    }
    if b.shift || extra_shift {
        parts.push("shift");
    }
    parts.push("cmd");
    let key = match key.as_str() {
        "left" => "ArrowLeft".to_string(),
        "right" => "ArrowRight".to_string(),
        "up" => "ArrowUp".to_string(),
        "down" => "ArrowDown".to_string(),
        "enter" => "Enter".to_string(),
        "tab" => "Tab".to_string(),
        k => k.to_uppercase(),
    };
    format!("{}+{key}", parts.join("+")).parse().ok()
}

/// The chord an item replays: its action's first ⌘ binding, else its first
/// binding of any kind.
pub fn chord_for(keymap: &Keymap, action: &str) -> Option<String> {
    let all = keymap.bindings_for(action);
    all.iter()
        .find(|b| b.cmd)
        .or(all.first())
        .map(|b| b.chord())
}

fn check(keymap: &Keymap, label: &str, name: &str) -> CheckMenuItem {
    let accel = chord_for(keymap, name).as_deref().and_then(accelerator);
    let id = MenuCommand::Action(name.to_string()).id();
    CheckMenuItem::with_id(id, label, true, false, accel)
}

fn item(keymap: &Keymap, label: &str, cmd: MenuCommand) -> MenuItem {
    let chord = match &cmd {
        MenuCommand::Action(a) => chord_for(keymap, a),
        MenuCommand::Chord(c) => Some(c.clone()),
        MenuCommand::TabColor(_) | MenuCommand::JoinGroup(_) => None,
    };
    let accel = chord.as_deref().and_then(accelerator);
    MenuItem::with_id(cmd.id(), label, true, accel)
}

fn action(keymap: &Keymap, label: &str, name: &str) -> MenuItem {
    item(keymap, label, MenuCommand::Action(name.to_string()))
}

fn chord(keymap: &Keymap, label: &str, chord: &str) -> MenuItem {
    item(keymap, label, MenuCommand::Chord(chord.to_string()))
}

/// Build and install the app menu for the current keymap.
pub fn install(keymap: &Keymap) -> Option<MenuBar> {
    let sep = PredefinedMenuItem::separator;
    let app = Submenu::with_items(
        "Rift",
        true,
        &[
            &action(keymap, "About Rift", "open_about"),
            &action(keymap, "Check for Updates…", "check_for_updates"),
            &sep(),
            &action(keymap, "Settings…", "open_settings"),
            &action(keymap, "Keyboard Shortcuts", "open_keybindings"),
            &sep(),
            &PredefinedMenuItem::services(None),
            &sep(),
            &action(keymap, "Hide Rift", "hide_app"),
            &PredefinedMenuItem::hide_others(None),
            &PredefinedMenuItem::show_all(None),
            &sep(),
            // through the app, so running commands still get the warning
            &action(keymap, "Quit Rift", "quit"),
        ],
    )
    .ok()?;
    let file = Submenu::with_items(
        "File",
        true,
        &[
            &action(keymap, "New Tab", "new_tab"),
            &action(keymap, "New Window", "new_window"),
            &sep(),
            &action(keymap, "Split Pane Right", "split_vertical"),
            &action(keymap, "Split Pane Down", "split_horizontal"),
            &sep(),
            &action(
                keymap,
                "Save Layout as Launch Configuration",
                "save_launch_config",
            ),
            &sep(),
            &action(keymap, "Close Pane", "close_pane"),
            &action(keymap, "Close Window", "close_window"),
        ],
    )
    .ok()?;
    let find = [
        chord(keymap, "Find Next", "cmd+g"),
        chord(keymap, "Find Previous", "shift+cmd+g"),
    ];
    let edit = Submenu::with_items(
        "Edit",
        true,
        &[
            &chord(keymap, "Undo", "cmd+z"),
            &chord(keymap, "Redo", "shift+cmd+z"),
            &sep(),
            &chord(keymap, "Cut", "cmd+x"),
            &action(keymap, "Copy", "copy"),
            &action(keymap, "Paste", "paste"),
            &action(keymap, "Select All", "select_all"),
            &sep(),
            &action(keymap, "Find…", "search"),
            &find[0],
            &find[1],
            &action(keymap, "Filter Block Output…", "filter_block"),
            &sep(),
            &action(keymap, "Clear Blocks", "clear_blocks"),
        ],
    )
    .ok()?;
    let view = Submenu::with_items(
        "View",
        true,
        &[
            &action(keymap, "Command Palette", "palette"),
            &chord(keymap, "Command History", "ctrl+r"),
            &sep(),
            &action(keymap, "Show Files", "toggle_explorer"),
            &action(keymap, "Show Changes", "toggle_review"),
            &action(keymap, "Show Notifications", "attention_center"),
            &action(keymap, "Show AI Limits", "ai_limits"),
            &sep(),
            &action(keymap, "Bigger", "font_increase"),
            &action(keymap, "Smaller", "font_decrease"),
            &action(keymap, "Actual Size", "font_reset"),
            &sep(),
            &action(keymap, "Maximize Pane", "maximize_pane"),
            &action(keymap, "Equalize Panes", "equalize_panes"),
            &action(keymap, "Enter Full Screen", "toggle_fullscreen"),
        ],
    )
    .ok()?;
    let colors: Vec<(Option<usize>, CheckMenuItem)> = [
        "No Color", "Red", "Green", "Yellow", "Blue", "Magenta", "Cyan",
    ]
    .into_iter()
    .enumerate()
    .map(|(i, name)| {
        let color = i.checked_sub(1);
        let id = MenuCommand::TabColor(color).id();
        (color, CheckMenuItem::with_id(id, name, true, false, None))
    })
    .collect();
    let color_menu = Submenu::new("Color", true);
    for (_, item) in &colors {
        color_menu.append(item).ok()?;
    }
    color_menu.append(&sep()).ok()?;
    let custom = action(keymap, "Custom Color…", "set_tab_color");
    color_menu.append(&custom).ok()?;
    let group_menu = Submenu::new("Add to Group", true);
    group_menu
        .append(&action(keymap, "New Group", "group_tab"))
        .ok()?;
    let sync = check(keymap, "Synchronize Inputs", "toggle_sync_inputs");
    let tab = Submenu::with_items(
        "Tab",
        true,
        &[
            &action(keymap, "Rename…", "rename_tab"),
            &action(keymap, "Duplicate", "duplicate_tab"),
            &action(keymap, "Pin", "pin_tab"),
            &color_menu,
            &group_menu,
            &sep(),
            &action(keymap, "Move Left", "move_tab_left"),
            &action(keymap, "Move Right", "move_tab_right"),
            &action(keymap, "Move to New Window", "move_tab_to_new_window"),
            &sep(),
            &action(keymap, "Next Tab", "tab_next"),
            &action(keymap, "Previous Tab", "tab_prev"),
            &sync,
            &sep(),
            &action(keymap, "Close Other Tabs", "close_other_tabs"),
            &action(keymap, "Close Tabs to the Right", "close_tabs_right"),
            &action(keymap, "Reopen Closed Tab", "reopen_closed_tab"),
        ],
    )
    .ok()?;
    let blocks = Submenu::with_items(
        "Blocks",
        true,
        &[
            &action(keymap, "Select Previous Block", "select_block_prev"),
            &action(keymap, "Select Next Block", "select_block_next"),
            &sep(),
            &action(keymap, "Copy Command", "copy_block_command"),
            &action(keymap, "Copy Output", "copy_block_output"),
            &action(keymap, "Reinput Command", "reinput"),
            &action(keymap, "Block Actions…", "block_menu"),
            &sep(),
            &action(keymap, "Toggle Bookmark", "bookmark_toggle"),
            &action(keymap, "Previous Bookmark", "bookmark_prev"),
            &action(keymap, "Next Bookmark", "bookmark_next"),
            &sep(),
            &action(keymap, "Scroll to Top", "scroll_top"),
            &action(keymap, "Scroll to Bottom", "scroll_bottom"),
        ],
    )
    .ok()?;
    let on_top = check(keymap, "Keep Window on Top", "toggle_always_on_top");
    let window = Submenu::with_items(
        "Window",
        true,
        &[
            &action(keymap, "Minimize", "minimize"),
            &PredefinedMenuItem::zoom(None),
            &action(keymap, "Rename Window…", "rename_window"),
            &on_top,
            &sep(),
            &action(keymap, "Select Pane Left", "navigate_left"),
            &action(keymap, "Select Pane Right", "navigate_right"),
            &action(keymap, "Select Pane Above", "navigate_up"),
            &action(keymap, "Select Pane Below", "navigate_down"),
            &sep(),
            &PredefinedMenuItem::bring_all_to_front(None),
        ],
    )
    .ok()?;
    let help = Submenu::with_items(
        "Help",
        true,
        &[
            &action(keymap, "What's New", "whats_new"),
            &action(keymap, "Keyboard Shortcuts", "open_keybindings"),
        ],
    )
    .ok()?;
    let menu =
        Menu::with_items(&[&app, &file, &edit, &view, &tab, &blocks, &window, &help]).ok()?;
    menu.init_for_nsapp();
    log::info!("menu bar installed ({} menus)", menu.items().len());
    window.set_as_windows_menu_for_nsapp();
    help.set_as_help_menu_for_nsapp();
    let mut items = Vec::new();
    for m in [&file, &edit, &view, &tab, &blocks, &window] {
        collect(m, &mut items);
    }
    items.push(("set_tab_color".into(), custom));
    Some(MenuBar {
        _menu: menu,
        items,
        find,
        on_top,
        sync,
        colors,
        color_menu,
        group_menu,
        shown: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accelerators_only_for_cmd_chords() {
        assert!(accelerator("cmd+t").is_some());
        assert!(accelerator("shift+cmd+}").is_some());
        assert!(accelerator("shift+cmd+plus").is_some());
        assert!(accelerator("alt+cmd+left").is_some());
        assert!(accelerator("cmd+,").is_some());
        assert!(accelerator("ctrl+shift+t").is_none());
        assert!(accelerator("pageup").is_none());
    }

    #[test]
    fn items_say_what_they_do_now() {
        let one = MenuState {
            tabs: 1,
            ..Default::default()
        };
        assert_eq!(says("toggle_explorer", &one), (Some("Show Files"), true));
        let open = MenuState {
            files: true,
            pinned: true,
            tabs: 3,
            tab: 1,
            ..Default::default()
        };
        assert_eq!(says("toggle_explorer", &open), (Some("Hide Files"), true));
        assert_eq!(says("pin_tab", &open), (Some("Unpin"), true));
        // what can do nothing is dimmed
        for a in [
            "close_other_tabs",
            "tab_next",
            "move_tab_left",
            "close_tabs_right",
        ] {
            assert!(!says(a, &one).1, "{a}");
            assert!(says(a, &open).1, "{a}");
        }
        assert!(!says("navigate_left", &open).1);
        assert!(!says("group_tab", &open).1, "a pinned tab is in no group");
        // the file viewer beside one shell: it takes focus and evens out,
        // while Maximize is for shells
        let viewer = MenuState {
            panes: true,
            ..one.clone()
        };
        assert!(says("navigate_left", &viewer).1 && says("equalize_panes", &viewer).1);
        assert!(!says("maximize_pane", &viewer).1);
        // Settings over the only tab: Next Tab goes back to it
        let settings = MenuState {
            settings: true,
            ..one.clone()
        };
        assert!(says("tab_next", &settings).1);
        // output without a block still clears, a full-screen program does not
        assert!(!says("clear_blocks", &one).1 && !says("bookmark_next", &one).1);
        let clears = MenuState {
            clears: true,
            ..one
        };
        assert!(says("clear_blocks", &clears).1 && !says("bookmark_next", &clears).1);
    }

    #[test]
    fn menu_ids_round_trip() {
        for c in [
            MenuCommand::Action("new_tab".into()),
            MenuCommand::Chord("cmd+z".into()),
            MenuCommand::TabColor(None),
            MenuCommand::TabColor(Some(3)),
            MenuCommand::JoinGroup(7),
        ] {
            assert_eq!(MenuCommand::from_id(&c.id()), Some(c));
        }
        assert_eq!(MenuCommand::from_id("about"), None);
    }

    #[test]
    fn chords_prefer_cmd_bindings() {
        let km = Keymap::from_overrides(&Default::default());
        assert_eq!(chord_for(&km, "new_tab").as_deref(), Some("cmd+t"));
        assert_eq!(chord_for(&km, "palette").as_deref(), Some("cmd+p"));
        // no ⌘ binding: falls back to the plain one
        assert_eq!(chord_for(&km, "scroll_top").as_deref(), Some("home"));
    }
}
