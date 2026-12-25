# Automation

Everything that starts, drives or links into Rift from outside a keystroke:
launch configurations, profiles, actions, links and the control socket.

## Launch configurations

Warp-compatible YAML or TOML Tab Configs in `~/.config/rift/launch_configs/`
(and, read-only, Warp's own `tab_configs` directory) — a named set
of tabs, each with a (possibly nested) split layout, cwds and startup commands.
⌘P → `Launch configuration: <name>` opens one: tabs are appended, splits are
rebuilt, and each pane's `commands[].exec` are sent **at that pane's first
prompt**. A launch configuration opens in the current window; the tabs of
all `windows:` entries are appended in document order; `~` in a `cwd` is expanded and a non-existent directory is
ignored. Warp's own files drop in unchanged. "Save current layout as launch
configuration" writes one TOML Tab Config per open tab. A pane may name its
own program (`shell`, as in Warp), a profile (`profile`) and arguments
(`args`); a pane whose profile or program cannot open stops the whole
configuration with a toast.

## Profiles

Named launch settings (`[[profiles]]` in config.toml, Windows Terminal
profiles): program, arguments, start directory, environment, tab title and
colour. The shells in `/etc/shells` are profiles too (`zsh`, `fish`, …;
`discover_shells`); on Windows, PowerShell 7, Windows PowerShell, Command
Prompt, Git Bash and each WSL distribution; `admin = true` there opens one as administrator. `default_profile` is what ⌘T, + and splits open, and
every other new tab too (the first tab, ⌘N, links, `rift-terminal <path>`,
`ctl open`, the phone, the drop-down window): its directory unless a folder
was named, its title and colour. Duplicate tab keeps the source's folder,
title and colour (the profile's where the source has none). The ⌄
beside + (or right-click +) lists them with ⌃⇧1…⌃⇧9 shortcuts, then
Settings, the command palette and About; the palette has `New tab: <name>`
and `Split right/down: <name>`. Each pane runs its own program with its own
shell integration and completions; a profile's environment reaches only its
panes. A pane remembers its profile through duplicate, save layout and
restore; a reattached shell is never started twice. An unknown profile or a
missing program is a toast naming both, and nothing opens. A profile's
`theme` gives its panes their own colour scheme (terminal content only; the
chrome keeps the window theme); the palette's `Pane theme: <name>` sets the
active pane's, `Pane theme: default` restores the window theme, and the
session keeps it. **Settings › Profiles** manages them: the default
profile, the installed-shells switch, and a row per profile (Default,
Detected, Hidden and Not found tags) with an edit form, Duplicate, Hide /
Show, Delete (asked; a deleted detected shell never comes back) and Set as
default; drag a row or press ⌥↑ / ⌥↓ to reorder. Changes are validated
and written into config.toml in place, comments kept. Reference:
[configuration.md › Profiles](configuration.md#profiles).

## User actions

`[[actions]]` in config.toml (Windows Terminal `sendInput` and
`multipleActions`): a name, an optional chord and steps that run an action,
type text into the pane (`\n` runs the line) or open a launch configuration,
in order; a step may name another user action, which runs inline (at most
32 steps once expanded). Each is a palette row "Action: <name>" with its
chord (a `[keybindings]` entry on the same chord wins; the action's chord
wins over a default). A step that
opens a pane makes it the target of the next ones, and text sent to it waits
for its first prompt (including a new window), so it lands in the new pane whatever you focus
meanwhile. The first step that fails stops the rest with a toast naming the
action and the step; earlier steps stay done. Invalid or cyclic actions make
config.toml not apply. Reference: [configuration.md › User actions](configuration.md#user-actions).

## Pane focus links (`RIFT_PANE_URL`)

Every shell Rift starts gets `RIFT_PANE_ID` and
`RIFT_PANE_URL=rift://action/focus?pane=<RIFT_PANE_ID>`. Opening that link
(`open "$RIFT_PANE_URL"` on macOS, `rift-terminal "$RIFT_PANE_URL"` or
`xdg-open` anywhere) raises the window holding the pane and focuses its tab
and pane, the drop-down window included. A local shell's id is
`<run token>.<pane>`: it names a pane of that Rift run only (after a restart
the shell is gone, and the link says so in a toast). A shell in the session
service (`durable_sessions`) is named by its service session,
`service.<session id>`, so the link still finds the pane after Rift restarts
and reattaches it. The link focuses; it never runs or opens anything.

A Claude Code hook that brings you back to the pane that needs you
(`~/.claude/settings.json`):

```json
{
  "hooks": {
    "Notification": [
      { "hooks": [ { "type": "command", "command": "open \"$RIFT_PANE_URL\"" } ] }
    ]
  }
}
```

An ntfy notification whose click returns to the pane (the ntfy app opens the
`Click` URL on the computer that has Rift):

```sh
long-job; curl -H "Title: long-job finished" -H "Click: $RIFT_PANE_URL" -d "exit $?" ntfy.sh/my-topic
```

## Links (`rift://`)

Finder, Raycast, an editor or a README can open Rift through `rift://`
links (Warp's `warp://` paths):

| Link | Opens |
|---|---|
| `rift://action/new_tab?path=<folder>` | A tab in that folder (no `path`: where a new tab starts) |
| `rift://action/new_window?path=<folder>` | A window, its tab in that folder |
| `rift://launch/<name>` or `rift://tab_config/<name>` | The launch configuration or Tab Config of that name (case ignored); `?new_window=true` opens it in a window of its own |
| `rift://settings?q=<text>` | Settings, its search filled in |
| `rift://action/focus?pane=<RIFT_PANE_ID>` | Raise the window holding that pane and focus its tab and pane (every shell has its own link in `RIFT_PANE_URL`); a pane that is gone, or a local shell of an earlier Rift run, says so in a toast |
| `rift://action/open_file?path=<file>&line=<n>[&col=<n>]` | The file where `link_editor` says, at that line: an editor's CLI on `PATH` takes the line (`code --goto f:12:3`, `zed f:12:3`, `subl f:12:3`, JetBrains `--line 12 --column 3 f`; an app bundle without its CLI opens the file without the line), the viewer (`link_editor = "rift"`, or the editor is not installed) scrolls to it |

`path` is percent-decoded (`+` is a space), `~` is expanded, and it must be
an absolute path to an existing folder (`open_file`: an existing regular
file; `line` and `col` are whole numbers from 1, `col` counts only with a
`line`). A link runs no command of its own: `open_file` opens the file in an
editor or the viewer and never runs it (`link_editor = "system"` reveals a
program instead of running it); a file in a tab link (a script included) or
an unknown action is refused with a toast saying
why (control characters removed, cut at 120 characters). The link opens in the last focused window (never
the drop-down window while another is open) and brings Rift to the front.
macOS registers the scheme with `Rift.app` and delivers the link as an Apple
Event (also to a Rift it launches); on Linux the `.desktop` file registers
`x-scheme-handler/rift`, and `rift-terminal rift://…` hands the link to the
running Rift over the control socket (with `control_api = "off"` it takes
links and nothing else) or opens it itself when none answers. A layout
whose panes run commands or customize the startup program, arguments or
environment asks first (*Open this layout from a link?*, its commands and
startup arguments listed, custom environment values kept private, Cancel
focused), and more than ten links in three
seconds are dropped. A link while only the drop-down window exists opens
an ordinary window for it.

## Opening Rift from other apps

A folder opens in Rift from wherever it is named; a file opens its folder.
Each becomes a `rift://action/new_tab` link (`new_window` with
`--new-window`), so it reaches the running Rift the way a link does.

- **Command line and scripts:** `rift-terminal <path>…` opens each folder in
  a new tab of the running Rift (`--new-window`: a window). A relative path
  is resolved against the caller's directory; a path that does not exist
  prints `rift-terminal: <path>: no such file or directory` and exits 2, and
  nothing opens. `file://` URLs are taken too (a Linux launcher's `%U`). The
  running Rift is reached over its control socket (macOS: needs
  `control_api` at `navigate` or `full`, the default; Linux: always); when
  none answers, the process starts Rift itself and its first tab opens in
  the first folder (a restored session keeps its tabs and gets a new one).
  `--new-window` alone opens a window where a new tab starts (on a cold
  start, that window is the first one). A folder named like a subcommand
  (`ctl`, `remote`, `relay`) is opened by its path: `rift-terminal ./remote`.
- **The `rift` command:** the palette's *Install 'rift' command*
  (`install_cli`) links `~/.local/bin/rift` to the running Rift binary, so
  `rift .` works in any shell; JetBrains IDEs and VS Code can use it as
  their external terminal. An earlier link to a Rift binary is replaced; any
  other file at that path is never replaced (an error toast says so). When
  the folder is not on the shell's `PATH`, the toast says to add it.
  `RIFT_CLI_DIR` installs into another folder (tests).
- **macOS — Finder, the Dock, editors:** `Rift.app` declares folders
  (`CFBundleDocumentTypes`, `public.folder`, role Shell, rank Alternate: it
  never becomes the default for opening folders). A folder dropped on the
  Dock icon, *Open With → Rift* in Finder, and `open -a Rift <dir>` (VS
  Code's and JetBrains' external terminal on macOS) arrive as an
  open-documents event and open a tab there; one that launches Rift opens
  its first tab there.
- **Linux — launchers:** the `.desktop` entry runs `rift-terminal %U`, so a
  folder dropped on the launcher opens a tab there. It does not claim
  `inode/directory`: that would let Rift replace the file manager as the
  folder default on desktops without a set preference.

## Control API

The Rift process listens on `~/.local/share/rift/control/<pid>.sock`
(`control_api`, Settings → General → Automation). It answers for every
window it holds: `list` and `status` return every window's tabs, window by
window, each with `index` (counting from 0 across windows) and `window`
(from 0, in opening order; left out for the first, so older clients read
one window); a request naming a pane acts in that pane's window,
`focus --tab N` raises the window of tab N, and `split`, `open` and the rest
act in the window that last had focus. A drop-down hotkey window is listed
in `windows` (`{"window": N, "kind": "dropdown"}`); `focus` on one of its
panes drops it down. `list` and `status` also carry `theme`: the theme in
use (light or dark as the system is), with the tokens phones get
(docs/remote-protocol.md, Theme).

- `"navigate"` (default): `list`, `status`, `focus`, `blocks` (a pane's
  last command blocks, read-only: up to 30 per request, each output cut to
  its last 500 lines and 64 KiB; `--before ID` pages back), and
  `prepare-restart`, which an updating window sends to the others (save
  the layout, keep durable shells, quit). It must carry the token from that
  update's marker (`update-pending.json`, readable by you only, under 60 s
  old); without it, or while the receiving window is updating itself, it
  is refused and the window stays.
- `"full"`: also `split`, `open` (optionally running a command) and
  `send-text` (types into a shell).
- `"off"`: no socket. Any unrecognised value (`"false"`, a typo) is
  treated as `"off"` and logs a warning. While `remote_access` is on, the
  socket stays open for the remote gateway's requests only: `status`,
  `blocks`, `screen`, `output`, `menu`, `diff`, `complete`, `remote-input`,
  `remote-open`, `remote-close`, `remote-restart` and `remote-status` (the
  gateway's notice that a phone connected or left).
- `remote-input` (types a command at a pane's prompt, sends keys, or types
  text into a running program), `remote-open` (a new tab or split next to a
  pane), `remote-restart` (starts the program of an ended pane again, or
  reconnects a pane that lost the session service) and `remote-close` (closes a pane or its whole tab, without the
  running-command dialog: the phone asked its user first; the window toasts
  "<device> closed a pane") are accepted only while `remote_access` is on,
  whatever `control_api` says.
- `blocks` with `"meta": true` leaves the output out.
- `ctl focus --tab N` / `--pane ID`: tabs count from 0 across windows, as
  in `ctl list`; a non-numeric value is rejected with exit code 2.

`rift-terminal ctl [--pid PID] list|status|focus|blocks|split|open|send-text|request JSON` is
the client (`ctl help` for flags); the newest Rift process answers unless
`--pid` names one. `rift-terminal --version` and `--help` print the version and usage; requests are newline-delimited JSON, answered on the
UI thread. The session switcher (⇧⌘O) uses it to list and focus tabs of
other Rift processes. Permission changes from Settings or config reload revoke
existing connections and queued requests before execution. Connections are
limited to 32, with five-second read/write inactivity timeouts; request lines
are bounded to 1 MiB while reading.
