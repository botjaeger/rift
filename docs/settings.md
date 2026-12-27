# Settings tab

Every page of Settings (⌘,). The keys behind them are in
[configuration.md](configuration.md).

## Settings tab (⌘,)

Settings opens as a tab after the shell tabs (settings icon); the shells keep
running and the tab strip stays live. ⌘, again goes back to the shell tab;
clicking any tab switches; the tab's ×, ⌘W or Esc closes it. Going back to
the Settings tab (its tab, ⌘, or *Open Settings* in the palette) shows the
page it showed; once closed, it opens again on the page you used last, also
after Rift starts again. Other app
shortcuts (new tab, next tab, palette…) work from it and leave it.

A 224 px sidebar: a search field, the thirteen pages (fourteen on macOS, with Permissions) with icons (arrow keys
navigate pages; PageUp/PageDown scroll the body; in a short window the page
rows close their 2 px gaps, then shorten to as little as 20 px). For 3 s after
config.toml is written or reloaded, `✓ Updated` shows at the right of the
page's title. When the settings area is
under 700 px wide the sidebar shrinks to 56 px of icons, with no search
field or labels. The body (at most 1024 px wide, centred right of the sidebar like Warp's)
has the page title and description, group labels, and flat rows: label (and
description) left, control right; it runs to the bottom edge. A description
too long beside its control wraps onto more lines, evened out (never cut
with `…`); the row grows to fit.

- **Search**: typing anywhere outside Keyboard Shortcuts fills the search field and
  lists the matching settings of General, Profiles (its two settings, not
  the list), Appearance, Input, Terminal, Files, AI limits, Notifications, Remote
  access's switch (by name or description; not Keyboard Shortcuts) and the themes
  by name (a theme's row applies it, `active` on the one in use), each
  with its `Page › Group`, under the title `Results for “q”` and the subtitle
  `Settings on every page whose name or description match.`; no match shows
  `No settings match`. ⌫ edits, Esc clears it (the next Esc closes the tab).
- **Changed settings**: a setting that differs from its default shows an
  accent dot after its name and ↺ left of its control, which resets it.
- **Selects** open a list (check on the current value, theme swatches); ↑ ↓
  ⏎ pick, Esc or a click outside closes it. A list shows at most 12 rows and
  scrolls, with an `a–b of n` note at the top right.
- Keyboard: Tab / ⇧Tab move a focus ring over the page's controls (the
  page scrolls to bring a control below or above the fold into view; Open
  config.toml comes last), Space or Enter presses the focused control (a
  pressed ↺ hands the focus to its row's control), ← / → adjust a focused slider, and Esc
  drops the focus. The arrow keys change page unless a slider is focused;
  Home opens General; End opens Themes. Scalar controls write that file
  live (the hot-reload watcher applies changes < 300 ms, including external
  edits); while config.toml is invalid, controls do not save and a toast says
  to fix it first; the wheel scrolls the page body (24 px per line, clamped
  to the content) and switching pages resets the scroll. Clicks elsewhere in
  the page are swallowed rather than reaching the terminal.
- **Text fields** (the relay's, `Shell path`, `Global hotkey`, a profile's
  fields, …): a click edits one (accent border, caret at the end); typing
  and ⌘V fill it, ⌫ deletes (⌘⌫ / ⌥⌫ clear it), ⌘A selects the text (a
  `selection` band; typing, ⌫ or a paste replaces it), ⏎ saves, Esc cancels, Tab
  or a click elsewhere saves. A value that is not valid is never written:
  ⏎ keeps it in the field to fix, a click away drops it; a toast (a
  profile's: a red line in its form) says why. Lists (`Font features`,
  `More subshell commands`, a profile's arguments and environment) are
  words separated by spaces, quoted as in a shell when one has spaces.
- Scalar config.toml keys have rows; structured collections have dedicated
  editors: SSH profiles on Profiles, custom actions on Actions, secret patterns
  on Terminal, and tab color rules on Appearance. Profiles and Keyboard Shortcuts have
  their own pages. `settings::ROWS` and the dedicated-editor coverage list guard
  new keys. Internal metadata and generated state follow the
  [Settings UI exposure policy](configuration.md#settings-ui-exposure-policy).
- Structured editors use the same fields, buttons, separators and focus order
  as Settings: each entry is a row with **Edit** at its right, and a
  **New …** row ends the list with **Add**, as on Profiles. **Add/Edit** opens a draft; **Save** validates and persists it,
  **Cancel** discards it, and **Delete** asks for confirmation. **Move up/down**
  saves valid edits and changes order. Stale drafts remain visible with an error
  after another window or external editor changes their list. Search finds each
  collection. The Actions page includes shortcut recording and ordered step
  editing: each step's row has **Edit step** (**Editing** on the one the fields
  below edit) and a **Step type** segmented control picks Run action, Send text
  or Open layout; Send text is multiline (Shift+Enter for a newline). Secret
  patterns have a temporary sample and a preview of what that pattern alone
  masks, updated as you type either field. Tab color rules have RGB sliders,
  named colors (the picked one drawn selected), hex input and a color preview. SSH's **Connect** saves valid edits
  before opening the normal SSH connection.

- **Actions** — named command sequences with an optional shortcut. Add, edit,
  reorder or delete an action; its ordered steps run an existing action, send
  multiline terminal input, or open a saved launch configuration. Save reports
  shortcut conflicts, missing references and cycles without executing the steps.

- **General** — *Shell and session behavior*.
  - App: `Launch at login` toggle (macOS and Windows; `launch_at_login`: adds or
    removes Rift's login item; shows the login item as it is). There is no
    background-processes row: Remote access decides whether a quit keeps Rift
    running (see *Menu bar icon* above).
  - Settings file: its path and *Open config.toml*, which opens the file beside
    the page, in the Settings tab (✕ closes it).
  - Shell: `Shell path` text field (`shell`; empty shows the login shell
    as its placeholder; a bare name is looked up on PATH and saved as its
    path; not an executable: refused), then the `Scrollback` stepper (lines,
    ±1000 within 1,000–1,000,000, shown as `10,000`; described *Maximum
    lines kept in the buffer*). Profiles have a page of their own.
  - Session: `Restore saved sessions on normal launches` toggle (crash
    recovery and updates restore regardless), `New tabs start in` segmented
    `Previous | Home | Custom` (Custom shows a `Folder` text field under it,
    focused on the switch and filled with `~` until a path is typed; a path
    that is not an existing folder is refused with the reason, empty goes
    back to Previous),
    `Warn before closing running commands` toggle,
    `Save block output for restore` toggle (*Output can contain secrets;
    turning this off deletes it*; `save_transcripts`), `Keep shells running
    through updates` toggle (*An update or a crash leaves them running*;
    `durable_sessions`).
  - Hotkey window: `Global hotkey` text field (`global_hotkey`, e.g.
    `alt+space`; placeholder `Off`; a chord that does not parse is refused),
    `Drop-down hotkey window` toggle (*The global hotkey
    slides a window down from the top of the screen*; `hotkey_window`),
    `Hotkey window height` stepper (%, ±5 within 20–100; *Share of the
    screen it covers*), `Screen edge` segmented `Top | Bottom | Left |
    Right` (`hotkey_window_edge`), `Hotkey window width` stepper (%, ±5
    within 20–100; `hotkey_window_width`), `Screen` text field (`pointer`,
    `primary` or a screen's number; `hotkey_window_screen`), `Hide it when
    it loses focus` toggle (`hotkey_window_hide_on_blur`).
  - Updates: `Check for updates` toggle (*At launch and every 6 hours;
    the update downloads, then Update Rift appears in the tab bar*; `check_for_updates`), then a
    `Rift <version>` row whose description is the update status (`Not
    checked yet`, `Checking for updates…`, `Up to date`, `Downloading
    vX.Y.Z…`, `vX.Y.Z available`, `Installing vX.Y.Z…` or `Couldn't check
    for updates`) and a `Check now` button (one check at once, disabled
    while one runs, downloads or installs; it works with the toggle off too), then a
    `What's New` row (*The changes in each version of Rift*) whose `Open`
    button opens What's New.
  - Automation: `Control socket` segmented `Off | Navigate | Full`
    (*Lets scripts control Rift (rift-terminal ctl); Full also lets them
    type*; `control_api`).
- **Profiles** (launch icon) — *The shells and programs tabs open with. Drag
  a row (or ⌥↑ ⌥↓) to reorder.*
  - New tabs: `Default profile` select (`Shell path`, then every profile;
    `default_profile`), `Add installed shells as profiles` toggle (*Each
    shell in /etc/shells, once; a deleted one stays deleted*;
    `discover_shells`; turned on, the shells not offered yet are added at
    once).
  - Your profiles: one row per `[[profiles]]` entry in file order — a grip,
    the name over what it runs (command and arguments, or `Shell path`),
    tags left of the button (`Default` in accent, `Detected` for a shell
    from /etc/shells, `Hidden`, `Not found` in error for a detected shell
    that is gone) and `Edit` (`Done` while open). A click on the row (or
    Edit) opens its form under it; a drag moves it (a 2 px accent caret
    shows where it lands); ⌥↑ / ⌥↓ move the focused row or Edit button.
  - The form: `Name`, `Command` (a detected profile's is shown, not
    editable: *Duplicate to change the command*), `Arguments`, `Directory`,
    `Environment` (`NAME=value …`) and `Tab title` text fields; `Tab color`
    (`None` and the six tab colours), `Icon` (`Terminal` and the Nerd Font
    marks: folder, git, python, php, github, docker, user, laptop) and
    `Colour scheme` (`Window theme` and every theme) selects; then `Set as
    default` (disabled on the default one), `Duplicate` (`<name> copy`,
    the user's own: no `source`), `Hide` / `Show` and a destructive
    `Delete`. A change that `profiles::validate` refuses (a name used
    twice, an empty command) is not written and says why in red above the
    buttons. Renaming the default profile keeps it the default.
  - `Delete` asks first: *Delete <name>?* with what it runs; a detected
    profile *Rift found this shell installed and won't add it again. Hide
    keeps it in the file instead.* (its shell joins the seen list), any
    other *It is removed from config.toml.*; deleting the default one adds
    *New tabs then run the Shell path.* and clears `default_profile`.
  - `New profile` → `Add`: `New profile` (then `New profile 2`, …) running
    the login shell, its form open.
  - Every change writes config.toml in place: every entry keeps its
    comments, which move with it through a reorder or a rename.
  - Another window's Settings, or the file changing on disk, reorders or
    removes profiles: an open form follows its profile (closed, draft
    dropped, when it is gone).
  - While config.toml does not load, the list is not the file's: Add, the
    form's buttons, a field and a move are refused (*Settings not saved:
    fix config.toml first*).
- **Appearance** — *Fonts, cursor, window and theme*.
  - Font: `Font family` select (JetBrains Mono first, then the embedded
    Hack and the installed fixed-width families, each shown in itself),
    `Font size` stepper (px, 8–28), `Line height` slider (1.0–2.2, default
    1.2), `Font weight` and `Bold font weight` steppers (±100 within
    100–900), `Bold text in bright colors` toggle (`bold_is_bright`),
    `Minimum contrast` stepper (±0.5 within 1–21, `Off` at 1;
    `minimum_contrast`), `Font features` text field (`font_features`, e.g.
    `ss01 zero -calt`; an unknown feature is refused), `Font ligatures` toggle
    (*Render -> >= != as combined glyphs*),
    `Ambiguous-width characters` segmented `Narrow | Wide`
    (`ambiguous_width`).
  - Cursor: `Cursor style` segmented `Block | Bar | Underline | Hollow |
    Double`, `Hollow when unfocused` toggle (*Outline the cursor while its
    window or pane is not focused*; `cursor_hollow_unfocused`),
    `Cursor blink` toggle (*Pulse the cursor when the editor is focused*).
  - Theme (first on the page): `Appearance` segmented `Match Mac | Light |
    Dark` (`Match system` on Linux and Windows; `sync_os_theme`), `Light
    theme` and `Dark theme` selects (background swatch ringed in the theme's
    accent + display name; each lists only the themes of its lightness;
    `theme_light`, and `theme` or `theme_dark`; see
    [configuration.md](configuration.md#light-and-dark)).
  - Window: `Window opacity`
    slider (1–100 %, value boxed right of the track; *Always 100% while
    Reduce Transparency is on in macOS*), `Window blur radius`
    slider (1–64 px, macOS; on Windows 11 a `Window blur` toggle, since the
    acrylic backdrop has no radius (on is `window_blur` 20, off 1; it hides `Window opacity`),
    `Window padding` stepper (px, ±2: the left and right padding in
    effect; a step or its reset sets `window_padding` and removes
    `window_padding_left`/`_right`), `Top padding` and `Bottom padding`
    steppers (px, ±2 within 0–40; `window_padding_top` / `_bottom`), `Pad
    full-screen programs` toggle (`alt_screen_padding`), `App icon` select (a picture of
    each colourway before its name; `app_icon`).
  - New windows: `Open new windows` segmented `As saved | Maximized | Full
    screen` (`launch_mode`), `Window width` / `Window height` steppers (px,
    ±20; *Without a saved size*), `Keep windows on top`
    (`always_on_top`), `Resize in whole cells` (`snap_to_cells`) and `Show
    the size while resizing` (`resize_overlay`) toggles.
  - Tabs: `Tab position` segmented `Top | Side` (`tab_layout`), `Tab style`
    (*How a tab shows what its panes are doing*; three picture
    cards in a row, each two small tabs drawn in that style — one needing
    you, one done — over a radio, its name and a line: **Dot** (tagged
    *Default*) *A dot by the title*, **Underline** *The title
    underlined*, **Detailed** *The state in words*; a click or Space/Enter
    on a focused card picks it; `tab_style`), `Close
    buttons` segmented `On hover | Always | Never` (*On hover shows × only on
    the tab under the pointer*; `tab_close_button`), `Close button side`
    segmented `Right | Left` (`tab_close_side`), `Show the tab bar` segmented
    `Always | When windowed | Only on hover` (*Out of sight, it slides in at the
    window's top edge*; `tab_bar`), `New tabs open`
    segmented `At the end | After the current tab` (`new_tab_placement`),
    `⌃Tab switches` segmented `In order | Last used first`
    (`tab_switch_order`),
    `Show tabs with only one tab open` toggle (*Off hides the lone tab; the
    bar's buttons stay*; `tab_bar_with_one_tab`).
  - Toolbar: `Toolbar buttons` (*Click to choose and arrange them*;
    `toolbar_left` / `toolbar_right`, one changed dot and ↺ for both): a
    preview of the strip — traffic lights, the left buttons, two sample
    tabs, the right buttons — with `✎ Edit` at its right end (brighter on
    hover, as the box lifts); a click opens **Edit toolbar**.
  - Panes: `Dim inactive panes` toggle (`dim_inactive_panes`), `Dimming
    strength` slider (1–40 %, shown while dimming is on;
    `inactive_pane_dim`), `Focus follows mouse` toggle (*The split pane under
    the pointer takes focus*; `focus_follows_mouse`).
    Font size and line height show the applied (clamped) value. A theme file
    that does not load is listed as `<name> (invalid theme file)`, choosing it
    toasts why and Dark Default is used; themes sharing a display name carry
    their file name.
- **Input** — *The command line and blocks*.
  - Input: `Vim keybindings` toggle, `Vim's unnamed register` segmented
    `Rift only | System clipboard` (`vim_clipboard`), `⌃R, ⌃T and ⌥C run`
    segmented `The shell's | Rift's` (`shell_widgets`),
    `Autosuggestions (ghost text)` toggle, `Tab key` segmented
    `Completions | Ghost text` (`tab_behavior`), `Show the accept-key hint`
    toggle (`autosuggestion_hint`), `Show the ignore button` toggle
    (`autosuggestion_ignore_button`), `Open completions as you
    type` toggle (`completions_open_while_typing`), `Completions from your
    shell` toggle
    (`shell_completions`), `Autocomplete quotes and brackets` toggle,
    `Input position` segmented `Bottom | Top`, `Blocks start` segmented
    `Bottom | Top`, `Sticky command header` toggle (*Pins a long block's
    command to the top while you scroll its output*;
    `sticky_command_header`), `Block spacing` segmented `Compact | Normal`
    (*Normal leaves a blank row above each block*; `block_spacing`), `Show
    block dividers` toggle (`block_dividers`), `Jump to bottom of block
    button` toggle (*Over a block that runs past the bottom of the pane*;
    `jump_to_bottom_button`), `Prompt` segmented
    `Rift | Shell (PS1)`, `Prompt chips` (a preview of the chips with
    sample values and `✎ Edit` at its right end; a click opens **Edit
    prompt**; changed dot and ↺ like other rows), `Time on this tab counts`
    segmented `Since first command | Only while running`, `Expand aliases as you type`, `Underline unknown
    commands`, `Suggest corrections for failed commands` toggles, `Offer Rift
    in subshells` toggle (*docker exec … bash, poetry shell, and the
    commands below*; `subshell_offer`), `More subshell commands` text field
    (regular expressions; one that does not compile is refused;
    `subshell_commands`), `Never offer it for` text field
    (`subshell_denylist`), `Rich input sends with`
    segmented `⏎ | ⌘⏎` (`rich_input_submit`), `Open rich input when an agent
    waits` toggle (*Claude Code, Codex, OpenCode, Gemini CLI at their
    prompt*; `rich_input_auto`).
- **Terminal** (copy icon) — *Mouse, clipboard and keys inside the
  terminal*.
  - Mouse: `Mouse reporting to programs (Shift selects)` toggle,
    `Middle-click to paste` toggle (*Pastes the clipboard into the pane under
    the pointer*; `middle_click_paste`), `Clicking a link` segmented
    `Show it | Open it` (*Show where it goes first, or open it at once, file
    paths in their default app (⌘-click always opens)*; `link_click`), `Lines per wheel notch` stepper
    (1–20, ±1; `wheel_scroll_lines`), `⌘-scroll zooms the font` (Linux:
    `Ctrl-scroll`; `wheel_zoom`) toggle, `Word characters` and `Word
    delimiters` text fields (`word_chars`, `word_delimiters`; kept as typed).
  - Clipboard: `Copy on select` toggle, `Ask before pasting lines that would
    run` toggle, `Programs' clipboard access (OSC 52)` segmented
    `Off | Copy | Copy and read` (*Read lets any program or ssh host see your
    clipboard*; `clipboard_access`), `Ask before pasting more than` stepper
    (`Off`, then 16 KiB doubling; `large_paste_warning`), `Trim trailing
    blanks from pastes` toggle (`trim_paste`).
  - Panes: `Scrollbar` segmented `Auto | Always | Never` (`scrollbar`),
    `When its program exits` segmented `Close | Close on success | Keep`
    (`close_on_exit`), `Mask secrets` toggle (`mask_secrets`), `Instant
    typing echo` segmented `Automatic | Always | Off` (`typing_echo`) and
    `Show programs' progress` toggle (`show_progress`).
  - Keys (macOS only): `Left Option key is Meta` (`option_as_meta`) and
    `Right Option key is Meta` (`right_option_as_meta`; shows the left one's
    value until set) toggles. Turning the left one changes only the left key.
- **Files** (file icon) — *Where files open, and the file explorer*.
  - Editor: `Open file links in` select (`link_editor`: ⌘-clicked paths,
    file links and hint-mode paths) and `Open files from the explorer and
    code review in` select (`file_editor`). Each lists `System default`,
    `Rift viewer`, then the editors installed here (VS Code, Cursor,
    Windsurf, Zed, Sublime Text, IntelliJ IDEA, PhpStorm, WebStorm,
    RustRover). A folder never opens in the viewer (it goes to the system
    opener); an editor that is no longer installed falls back to the viewer
    (or the system opener for a folder) with a toast.
  - File explorer: `Show hidden files` toggle (dotfiles; `.git`, `.DS_Store`
    and git-ignored entries stay hidden).
- **AI limits** (gauge icon) — *How much of each AI plan is used*.
  - Display: `Percentages` segmented `Used | Left` (`ai_limits.percent`),
    `Reset times` segmented `Date and time | Time left` (`ai_limits.reset`),
    `Pacing` toggle (*Marks where even use would be now, and says when a limit
    runs out early*; `ai_limits.pacing`).
  - Accounts: `New account` with *Add account…*, then a row for each account:
    a grip, the provider and the address, *Remove…* (asks first; the tool
    itself stays signed in). An expired sign-in shows in `warning` with *Sign
    in again…* (OpenCode: *Change key…*). Drag a row, or press ⌥↑ / ⌥↓ on it,
    to change the order; the panel and the phone use it. The search finds an
    account by its address. The dialogs: [ui.md](ui.md#dialogs-and-toasts).
- **Notifications** (inbox icon) — *Toasts, desktop notifications and sounds;
  everything also lands in the inbox*.
  - Alerts: `Notifications` master toggle, `Notification cards` toggle,
    `Toast duration` stepper (s, 2–60), `Bounce the Dock icon` (Linux: `Mark
    the window urgent`, Windows: `Flash the taskbar button`; `request_attention`) toggle.
  - Desktop notifications: Rift's icon beside `macOS permission` with a
    status pill (`Allowed`, `Off`, `Not asked yet`) and `Allow…` (not asked
    yet: macOS asks) or `Open System Settings` (its Notifications page for
    Rift); read again when Rift comes back to the front. Outside an app
    bundle it says banners come from Script Editor; on Linux the row is
    `Desktop notifications` (notify-send; Windows: toasts). `Banners show` explains the
    title / subtitle / body.
  - Notify me when: `A long command finishes` toggle, `Long command
    threshold` stepper (s, ±5 within 0–3600), `A command fails`, `An agent finishes its
    task`, `A program or agent needs attention`, `A password prompt appears`,
    `An AI limit reaches 90%` (*Once for each limit, until it resets*;
    `notify_ai_limit`) toggles.
  - Sounds: `Play notification sounds` toggle; `Sound`, `Finished`, `Failed`,
    `Needs attention` selects — the list holds `Default`, `None`, then every
    sound file found, and picking one plays it; the per-event ones start at
    `Same as Sound`. ▷ before each select plays its sound without opening
    the list (also with sounds off); `None`, or a file that is gone, says so
    in a toast.
  - Try it: rows `Command cards` (`Finished`, `Failed`, `Password`),
    `Agent cards` (`Done`, `Error`, `Approval`, `Input`), `Program and Rift
    cards` (`Program`, `Update ready`), the same three as banners (the
    desktop banner, also while Rift is in front), `Dock` (`Bounce` 3 s
    later, for Rift to be in the background; `Progress` fills the Dock
    badge 10 % to 100 % over 4 s, then clears; on Windows `Taskbar` with
    `Flash` alone) and `Status toasts`
    (`Success`, `Error`). Each is shown the real way with its sound while
    sounds are on; an alert lands in the inbox read, its Rerun only says it
    works, and the sample update card's click only says what a real one
    does. The bell's sample is *Ring* under Terminal bell.
  - Terminal bell: `Bell` segmented `Visual | Audible | Both | None`
    (Visual flashes the whole window, Audible plays the system's Tink sound,
    whatever the sounds above say); `Try the bell` → `Ring` rings it as set.
- **Keyboard Shortcuts** — *Click a shortcut to record a new one · type to filter*:
  a filter row (placeholder `Type to filter actions or shortcuts`; `No matching
  actions` when nothing matches), then every bindable action (including ones that ship unbound),
  by the palette's name for it (an action the palette does not list reads as
  its words, *Add cursor above*) with the action name muted after it where it
  fits (what `[keybindings]` takes), and its first chord as chips; overridden rows get accent-edged chips and a
  ↺ reset button, unbound rows say `unbound`. Typing filters by name, action
  name or shortcut (⌫ edits, Esc clears). Clicking a row records: the next chord with
  ⌘/⌃/⌥ (or a function/navigation key) becomes the shortcut, Esc cancels,
  ⌫ unbinds; a chord taken by another action moves over with a toast naming
  it. While recording, the row reads `Press a shortcut · Esc cancels · ⌫
  unbinds`. ⌃⌘K (Ctrl+Shift+, on Windows and Linux) jumps straight here.
  Off macOS every shortcut on this page, in the palette, menus, the welcome
  list, footers and tooltips reads as words, one chip per key (Ctrl, Shift,
  D; Win or Super for ⌘; Enter, Backspace, Esc), and the recording hint as
  `Press a shortcut · Esc cancels · Backspace unbinds`.
- **Themes** — *Built-in themes plus `~/.config/rift/themes` (TOML or Warp
  YAML)*: an `All N | Dark N | Light N` filter (a theme file that does not
  load counts under All only) with `Active: <name>` at its right, then a
  grid of cards (three across, two or one in a narrow body), one per theme:
  a small Rift window in that theme's own colours — the chrome strip with
  three dots, an active tab (accent top edge) and an inactive one, a passing
  block (`cargo test`, ❯ in the gutter, accent command), a failing one (`git
  push`, ✕ in the error colour), a hairline between them, and the prompt's
  chevron with a cursor in the theme's cursor colour — then its name and a
  `Dark` / `Light` tag. The active theme's card takes the selected fill
  (no check or label); a file that does not load draws `This file
  does not load` in the error colour and an `Invalid` tag (its accessible
  name says `(invalid theme file)`); the `theme_light` theme carries a `light
  mode` tag and the dark one a `dark mode` tag while `sync_os_theme` is on.
  Clicking a card then sets the light or the dark theme, by the card's own
  lightness (a toast says when it shows); else it sets `theme`. With
  a card focused (Tab), ← → move to the previous / next card, ↑ ↓ to the
  nearest card in the row above / below, and Space or Enter applies it. The
  last card, dashed, is `Add your own`: *Drop a .toml or a Warp .yaml theme
  into the folder; it shows here at once.* and `Open themes folder`, which
  makes the folder when it is missing and opens it with the system opener.
  The palette's *Theme Picker…* (`theme_picker`) lists the
  same themes (the one in use tagged *in use*) and applies the selected row
  live; ⏎ keeps it, Esc puts the previous theme back.
- **Remote access** (open icon) — *Watch and run commands from a paired phone, at home or away.*:
  - A card at the top: a phone icon, a title and a line, and the `Allow
    remote access` switch (`remote_access`; changed dot and ↺ beside it).
    Off: *Remote access is off — Turn it on to watch and run commands from
    your phone. Until then nothing listens and no phone can reach this
    computer.* On: *Ready for your phone* (or *Starting remote access…*,
    *Not on a network*, *N phones connected*), then two tiles — `On this
    Wi-Fi` (the listening addresses; `Starting…`, or `Listening, but on no
    network`) and `Away from home` (the relay's host and its ping round trip
    as a tag: `Registering this computer at the relay…`, `Phones away from
    home connect through it`, `No relay set: phones connect only on this
    Wi-Fi`, or `Can’t reach the relay, so phones away from home can’t
    connect. Retrying in N s.` with the whole error wrapped under it, never
    cut off, and a `Try again` button that ends the retry wait at once;
    with the Cloudflare tunnel, `Waiting for the tunnel` until it is ready
    and then the tunnel relay's state) — and a lock line: `End-to-end
    encrypted: the relay passes bytes it cannot read.`
  - Off, nothing else shows but `Paired phones (N)` when there are any: *They
    can't connect while remote access is off. Revoke one to remove it for
    good.*, each phone's name, `Can’t connect while off · <platform> ·
    paired <date>` and `Revoke`.
  - `Pair a phone` (on): `Add a phone` — *Show a code to scan with the Rift
    app · one use, valid 2 minutes* — with the `Pair a phone` button, and
    the check box `The new phone can only watch` (*It sees your tabs but
    can't run commands or send keys*; changing it withdraws a shown code).
    Pairing shows the code inline in an accent-edged panel: the QR code
    (black 4 px modules on a white plate with a 4-module quiet zone, so phone
    cameras read it in any theme), `Scan with the Rift app` and how (*It will
    be able to run commands.* / *It will only be able to watch.*), `Expires
    in m:ss`, `Copy link` and `Cancel` (which withdraws the code: it stops
    working at once), and the wrapped link. At zero, `The code expired` with
    `Show a new code`. While the gateway has no address yet (or the tunnel
    is not ready), a `Pairing` row waits for it.
  - `Paired phones (N)` (on): per phone its name with a dot (green while
    connected) and `Connected on this network|Connected through the
    relay|Not connected · last seen … · platform (iOS, Android) · paired
    <date>`, a `Can run commands` / `View only` segmented control (raising
    a phone to run commands asks first), and an outlined `Revoke` (error
    outline and label), which opens the confirm dialog `Revoke <name>? It
    disconnects now and cannot reconnect without pairing again.`; `No phones
    yet` when none.
  - `When you quit` (on): what a quit does, in full: *Your shells end; the
    menu bar icon stays — Phones that can run commands can still open tabs.
    Quit Rift completely from the menu bar icon.* (macOS), *Rift quits —
    Keep shells running through updates is off in General, so nothing stays
    behind.*, or *Rift quits — Phones can no longer reach it until you open
    Rift again.* (Linux). On macOS `Show Rift in the menu bar`
    (`remote_menu_bar_icon`) follows: off, the row above reads *Your shells
    end; remote access stays on*.
  - `Recent connections (N)` (on; folded away, a click opens it): the newest
    20, each with the device (or `Unknown device`), `LAN` or `Relay`, the
    address, the start time, the duration or `connected`, and why it ended.
    Five rows show at once; with more, the wheel over the list scrolls it a
    row at a time (a thumb at its right edge shows where), and past either
    end the page scrolls on.
  - `Connection settings` (on; folded away): `Listen address` — a text field
    for `remote_listen` (`IP:PORT`; anything else is refused); `Relay
    address` — a text field for `remote_relay` (click or Enter edits; typing
    and ⌘V fill it; Enter saves a valid `ws://`/`wss://` URL, an invalid one
    stays with a toast; Esc cancels; Tab or a click elsewhere saves; Rift's
    public relay by default; not shown while the tunnel replaces it); `Use a
    Cloudflare tunnel instead` (not on Windows) — the `remote_tunnel` switch; on, a checklist
    follows: `cloudflared` (`Installed · <path>` with a green check, or `Not
    installed` with an `Install` button when Homebrew is present, else
    `Download`) and `Tunnel` (`Starting…`, `Waiting for cloudflared`, `Ready
    · <host> · pair phones again after a restart` or `Failed, retrying:
    <reason>`).
  - The page refreshes its data at most once a second.
  - The phone app draws with its own *Dark* theme unless its *Settings ›
    Appearance* says otherwise: *Light*, any builtin desktop theme, *Match this
    phone* (Light by day, Dark at night), or *Match* this computer (Settings →
    Themes, light or dark as the system is). The phone's choice never changes
    the computer.
- **Permissions** (macOS only; lock icon, between Remote access and About) —
  *macOS privacy switches Rift can use. Status refreshes when you return from
  System Settings.* A checklist, each row with a status pill (`Granted` green,
  `Not granted` red, neutral otherwise) and an `Open Settings` button into the
  System Settings pane:
  - `Recommended` › `Full Disk Access` — *Desktop, Documents, Downloads, iCloud
    Drive, external and network volumes*; its button opens Privacy & Security ›
    Full Disk Access. Under it, one indented row per app that needs the
    switch, the app that runs the shells first. With `durable_sessions` the
    shells run in the session service, so there are two: `Rift Helper` (*Runs
    your shells*; on an installed bundle the service is Rift Helper.app, which
    macOS treats as its own app, so the switch for `Rift` alone does not help
    the shells; without the helper bundle the row reads `Rift session
    service`) and `Rift` (*This window: file explorer, editor, drops*). With
    shells in the window process (`durable_sessions = false`) there is one,
    `Rift` (*Runs your shells and this window*). A row whose switch is off adds
    *· switch it on, or add it with +*; the `Rift Helper` row then also has
    `Show in Finder`, which reveals Rift Helper.app (inside
    `Rift.app/Contents/Library/LoginItems`) to drag into the list, since
    macOS lists an app there only once it was added. The service's row
    (`Rift Helper` or `Rift session service`) adds *, then restart it* and a
    `Restart` button: macOS gives a switch turned on only to processes started
    after it, and the service outlives Rift's own restarts. `Restart` asks
    first (*Restart Rift Helper?*, listing what runs), then ends the service
    and starts every pane it ran again in its folder, in a new one; panes with
    local shells stay. Pill words: `Checking…`, `Granted`, `Not
    granted`, `Unknown` (the app could not tell), `Unknown · restart Rift` (the
    running session service is older than this Rift and cannot be asked; once
    it runs no shell, the next shell replaces it with this release's) and
    `Not running` (no session service). At start, when `Rift` reads `Granted`
    and `Rift Helper` `Not granted`, a sticky notice *Your shells have no Full
    Disk Access* · *Switch on Rift Helper, then restart it* opens this page on
    a click (once per start).
  - `Optional` › `Notifications` — *Banners when a command finishes or an agent
    needs you*; the pill follows the system's notification permission
    (`Granted`, `Not granted`, `Not asked yet`, or `Unknown · not running as
    Rift.app`); the button opens System Settings › Notifications on Rift's
    page, or reads `Allow…` and asks macOS while it has not been asked.
  - Full Disk Access is read by opening a TCC database for reading (the
    system one, then the user one: a Mac may have no user one), which
    succeeds only with the grant and never prompts; the window probes
    itself, the session service answers for itself over its socket. The page
    reads when it opens and when the window regains focus while it is shown;
    the service is asked off the UI thread. Settings search finds its rows
    (`disk`, `downloads`). A headless run's `Open Settings` and `Show in
    Finder` only log. Rift does not need, and the page does not list, Accessibility,
    Screen Recording, Automation, Local Network or Developer Tools.
- **About** — no title: the app icon (64 px) beside the `Rift` wordmark,
  centred a little above the middle of the body; under it the version
  (`v0.1.0`) with a copy button (tooltip *Copy version*; copies the version
  and toasts `Copied version`), the update status — `Up to date`,
  `Checking for updates…` or `Couldn't check for updates` (muted), or
  `vX.Y.Z available` (`warning`) with an `Update…` button that opens the
  update dialog, or else a `Check now` button (none while a check runs) —
  and `Copyright 2026 botjaeger · MIT License`. Before any check, only
  `Check now` shows.
  Opens from Rift → About Rift and the palette (`open_about`).
