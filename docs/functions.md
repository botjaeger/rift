# Functions

Everything Rift does, one row each, with what reaches it. The website's features
page is built from this table.

## Features

Shortcuts are macOS defaults; on Linux, ⌘ is the Super key and most actions
also have a ⌃⇧ chord. Every action is in the command palette (⌘P) and can be
rebound. Full list: [keyboard shortcuts](keyboard-shortcuts.md).

| Feature | How to use it |
|---|---|
| **Command blocks** — header with a ❯ / ✕ mark, command, directory, git branch, exit status and duration (`exit 1 · 26ms`) | Automatic in zsh, bash and fish. Select with ⌘↑ / ⌘↓ or a click |
| Copy a block's command / output | ⇧⌘C / ⌥⇧⌘C, or the copy button that appears when you hover the header |
| Exact run time of a block | Hover its duration: how long it took and when it finished |
| Block menu — copy, re-run, bookmark, collapse, filter, send output, copy as HTML or Markdown, save output | Right-click a block, or ⌃M |
| Bookmarks | ⌘B marks a block; ⇧⌘↑ / ⇧⌘↓ jump between marks |
| Filter a block's output — text or regex, match case, invert, context lines | ⌥⇧F, then type: only matching lines stay visible |
| Several blocks at once — copy, insert, bookmark, collapse | ⌘-click blocks (⇧-click a range), then the block menu |
| Compare two outputs side by side | Two selected blocks → *Compare Outputs*, or block menu → *More* → *Compare with Previous Run* |
| Save output or the whole buffer to a file | Block menu → *More* → *Save Output…*; right-click the terminal → *More* → *Export Output…* |
| Send block output to a command | Block menu → *More* → *Send Output to Command…*: runs `cmd < output` without pasting it |
| Clear | `clear` hides old output but keeps it; ⌘K wipes blocks and scrollback |
| **Command editor** — highlighting, ghost suggestions, completion menu | Type at the prompt; Tab completes, → accepts the suggestion, ⌃→ one word |
| Multi-line commands | ⇧⏎ adds a line, ⏎ runs |
| History search; its Results tab searches past output (`is:failed`, `since:7d`, `host:`, `dir:`) | ⌃R |
| Vim keys in the editor, with registers | Settings → Input → *Vim keybindings*; `vim_clipboard = "unnamed"` shares the clipboard |
| Compose a long prompt for a coding agent or any full-screen program | ⌃⇧G or ⌘E |
| Smart selection — a URL, path, email, IP, hash or UUID whole | Double-click |
| Fonts — embedded JetBrains Mono and Hack, or any installed monospace font (Menlo, Monaco, SF Mono…) | Settings → Appearance → *Font family* (each previewed in itself) |
| **Command palette** — every action, setting, theme, launch config | ⌘P |
| Find in scrollback (case and regex toggles), or inside one block | ⌘F; with a block selected it searches that block |
| Select scrollback from the keyboard (mark mode) | ⇧⌘M |
| Several carets in the command editor | ⌃⇧↑ / ⌃⇧↓, ⌃G next occurrence, ⌘-click |
| What each part of a command is (command inspector) | ⇧⌘I, or rest the pointer on it |
| **Tabs and split panes** | ⌘T tab, ⌘D split right, ⇧⌘D split down, ⌥⌘arrows move, ⇧⌘⏎ zoom |
| Profiles — a program, arguments, folder, environment, title, colour and theme per tab | `[[profiles]]` in config.toml; the ⌄ beside + or ⌃⇧1…9 |
| Your own actions — Rift actions, typed text and launch configurations in one step | `[[actions]]` in config.toml; palette → *Action: name*, or its chord |
| Tab groups and pinned tabs | Right-click a tab → *Pin* / *Add to Group*; ⌘-click tabs first to group several |
| Tab colours — any hex, cycled, or by folder | Right-click a tab → *Color*; `[[tab_color_rules]]` |
| Vertical tabs — a rail listing every pane with its folder, branch and changes, searchable | Settings → Appearance → *Tab position: Side*, or palette → *Toggle Vertical Tabs*; ⇧⌘F searches |
| Read-only panes, restart a pane | Right-click the terminal → *More* → *Make Read-Only* / *Restart Pane* |
| Keep a pane after its shell exits, with a Restart button | `close_on_exit = "never"` (or `"graceful"`) |
| A colour scheme per pane | Palette → *Pane Theme: name*, or `theme` in a profile |
| Session switcher (tabs, panes, other windows, recent blocks) | ⇧⌘O |
| Memory and CPU of every tab — which one uses the most, and the program behind it | Palette → *Tabs by memory* lists them, the heaviest first; rest the pointer on a tab for its own |
| Hint mode (open or copy visible links, paths, blocks by letter) | ⇧⌘H |
| Synchronized input to every pane of a tab | ⌥⌘I |
| Notifications — finished and failed commands, Claude Code / Codex and program notifications, password prompts; toasts, sounds per event | ⇧⌘A or the inbox button at the top right; Settings → Notifications |
| AI limits — how much of each Claude, ChatGPT, OpenCode and Antigravity plan is used, when it resets, and whether it runs out early; an alert at 90% | The gauge button at the top right, or palette → *AI limits*; add accounts in Settings → AI limits |
| **File explorer** — the project tree with git status, a read-only file viewer that renders Markdown | ⇧⌘E or the sidebar button next to the traffic lights; click a file to view it, ⌥-click to insert its path, right-click to copy its path, add a file or reveal it |
| Run a Markdown shell block, or open a printed `.md` file in the viewer | The code block's *Run…* button (asks first); block menu → *Open in viewer* after `cat file.md` |
| **Code review** — staged and unstaged diffs; stage, unstage or revert a file or hunk; commit and push | ⇧⌘G or the `± +N −M` button at the top right |
| Send code to a coding agent in another pane | Review panel or file viewer → *Send to Agent…* |
| Session restore (tabs, splits, directories, window position) | On by default (`restore_session`) |
| Saved block output across restarts | Settings → General → *Save block output for restore* |
| Durable sessions (the main window's shells keep running through an update or a crash; quitting ends them and the next launch starts fresh) | On by default; Settings → General → *Keep shells running through updates* (`durable_sessions`); crash recovery reattaches surviving shells even with `restore_session` off |
| Updates — checked at launch and every 6 hours; tabs and running shells survive the restart | *Update Rift* in the tab bar; Settings → About; Settings → General → *Check for updates* |
| Links and paths | ⌘-click URLs, OSC 8 links and file paths (`file:line:col`, `file(line,col)`, Python tracebacks too); right-click one to open, copy or reveal it; Settings → Files picks the editor they open in |
| Links back to a pane — `RIFT_PANE_URL` in every shell focuses its pane | `open "$RIFT_PANE_URL"`, e.g. from a Claude Code hook or an ntfy click |
| Terminal behavior — mouse reporting, middle-click paste, wheel speed, OSC 52 clipboard access, Option as Meta | Settings → Terminal |
| Coding agents — Claude Code / Codex tabs spin only while the agent works; ⌘⌫ clears its input line | Automatic |
| Inline images (kitty graphics, iTerm2) | Automatic: `kitten icat`, `imgcat`, `timg`, `yazi`, `chafa` |
| Paste safety | A multi-line paste into a program without bracketed paste asks before running it; `large_paste_warning` asks before a large paste, `trim_paste` drops trailing newlines |
| Secret masking — keys and tokens hidden on screen, in copies, exports, search and notifications | `mask_secrets = true`, or palette → *Toggle secret masking* |
| Progress reports (OSC 9;4) | Automatic: a bar under the tab, and the Dock icon badge on macOS |
| Instant typing echo — on a slow SSH connection a letter shows before the server answers | Automatic; Settings → Terminal → *Instant typing echo* |
| SSH profiles with remote blocks | Palette → *SSH: host*; *Install Rift shell integration on host* once |
| Automation socket | `rift-terminal ctl list`, `focus`, `blocks`, `split`, `open`, `send-text` |
| Phone companion | Settings → *Remote access*: pair an iPhone or Android phone by QR code, follow panes live, switch tabs by swiping, answer an agent's question, run commands and send keys from it; end-to-end encrypted, directly on your network, or from anywhere through Rift's relay (or your own) that only sees ciphertext (app in `mobile-next/`) |
| Themes — 13 built in, your TOML or Warp YAML (gradients too), OS light/dark sync | Settings → Themes, palette → *Theme picker (live preview)*, or `~/.config/rift/themes/` |
| Text and cursor — font weight, OpenType features, minimum contrast, bold is bright; block, bar, underline, hollow or double underline cursor | Cursor: Settings → Appearance; text: `font_weight`, `font_features`, `minimum_contrast`, `bold_is_bright` in config.toml |
| Window — padding per side, default size, maximized or fullscreen launch, always on top, named windows, snap to cells | Settings → Appearance; palette → *Toggle always on top*, *Rename window* |
| Launch configurations (Warp YAML) | Palette → *Launch configuration: name* |
| Alert when a long command finishes out of view (toast, or desktop notification in the background) | On by default, after 10 s; `request_attention` also bounces the Dock icon on a bell |
| Screen readers (VoiceOver, Orca) | Automatic (AccessKit) |
| Global hotkey to show or hide Rift, or a drop-down window from any screen edge | `global_hotkey = "alt+space"` in config.toml; Settings → General → *Drop-down hotkey window*, `hotkey_window_edge` |
| The `rift` command (`rift .` opens a folder in Rift) | Palette → *Install 'rift' command* |
