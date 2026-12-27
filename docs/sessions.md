# Sessions and updates

What happens when Rift starts, restarts, crashes or updates, and what each
keeps.

## Startup

If the `rift` config or data directory does not exist but one from an earlier
name of the app does (`shift`, then `runway`), Rift keeps using that directory.

`Starting zsh…` placeholder on the prompt chips' row until the shell's first prompt; no terminal
cursor shows while it is up. For a shell without integration, the placeholder leaves and the
cursor shows 1.5 s after its first byte. What is typed meanwhile goes to the command line and
is there at the first prompt (a shell's own startup no longer swallows it); a command entered
then runs at that prompt. A shell without integration gets the typed text, and the Enter, once
its placeholder leaves. Session restore
respawns tabs at their saved cwds. The shell's history is imported at launch
(and again, replacing the imported history, when `shell` changes in
`config.toml`) for the history pane and the palette's History mode, from the configured shell's own file: zsh
(`$HISTFILE`, else `~/.zsh_history`; EXTENDED format, multiline entries,
0x83 unmetafy), bash (`$HISTFILE`, else `~/.bash_history`; `#<epoch>`
timestamp lines are entry boundaries, so a multiline command is one entry;
without them each line is one) or fish (`$XDG_DATA_HOME/fish/fish_history`, else
`~/.local/share/fish/fish_history`). Only the last 4 MiB of the file is
read. The first launch after an update opens What's New (release notes
from `CHANGELOG.md`); the last seen version lives in
`~/.local/share/rift/last-seen-version`, and a first install only records
it.

## Stopping Rift

Quit with ⌘Q (Linux: Super+Q) or close the last window: every
shell ends and the next launch starts fresh (macOS with Remote access on:
the gateway and a menu bar icon stay for the phone; *Quit Rift Completely*
ends them). ⌃C in the terminal that ran
`cargo run` (or a crash) stops only the window: with durable sessions on (the
default; Settings → General → *Keep shells running through updates*), the main window's shells keep
running in the background session
service, which exits by itself 10 s after its last shell is closed, and the
next launch restores the saved tabs and reattaches them even with
`restore_session` off. A computer reboot ends the service and shells;
restoring the layout then starts fresh shells.

## Durable sessions

With `durable_sessions = true` (the default; Settings → General → *Keep
shells running through updates*), new shells run in a
per-user **session service** (`rift-terminal --session-daemon`, started on
demand) instead of the window process. On macOS the service and the phone
gateway run as **Rift Helper.app**, an app of its own inside Rift.app
(`Contents/Library/LoginItems`, its own bundle identifier, no Dock icon):
the window asks LaunchServices to start each as a new instance of it (`open
-n -g -j`), so they are not children of the window and a quit Rift leaves the
Dock instead of staying there as "Running in Background" (macOS 27 keeps an
app there while a launchd job it bootstrapped runs). Because it is a
separate app, macOS never takes a helper for the running Rift (a launch of
Rift from the Dock, Spotlight or `open -a` always reaches a window process),
and nothing is registered with launchd, so no build is pinned (a registered
helper of an older build was killed on the first launch after an update:
"rift-terminal quit unexpectedly"). Runs with their own
`XDG_DATA_HOME`/`XDG_CONFIG_HOME` (scripted and test runs), runs outside
Rift.app and a failed `open` bootstrap launchd jobs instead
(`<data dir>/launchd/*.plist`, run once). A pane asks the service on its
own thread, never the window's: starting the service or the gateway, and a
slow or stalled service, never hold the window (⌘T, typing and splits go
on; the pane shows `Starting zsh…` and keeps what is typed). A service that does
not answer a request within 5 s (hello, spawn, attach) counts as
unavailable: that pane starts a local shell in its place with a notice (it
runs what was typed meanwhile), and the rest of the window's run stays
local instead of waiting on it again. A reattach whose shell ended while
detached starts a fresh one in the service.

**macOS privacy.** macOS holds the app that runs a shell responsible for what
the shell touches, so with the service as Rift Helper.app, "Operation not
permitted" in `~/Downloads` or `~/Documents` needs Full Disk Access for *Rift
Helper* (granting only *Rift* helps the window, not the shells). Settings ›
Permissions lists the switches with their live status and a button into the
right System Settings pane: Full Disk Access per app that runs shells (the
helper's status is read inside the service, over its socket; a service older
than this Rift reads `Unknown · restart Rift`, and once it runs no shell the
next shell replaces it with this release's; while it is off, `Show in Finder`
reveals Rift Helper.app to drag into the list, and `Restart` ends the service
and starts its panes' shells again in a new one, after asking: macOS gives a
switch turned on only to processes started after it, and the service
outlives Rift's own restarts) and Notifications. The page
exists on macOS only. Five seconds after the start Rift reads both switches
once: when *Rift* has Full Disk Access and *Rift Helper* has not, a notice
(*Your shells have no Full Disk Access* · *Switch on Rift Helper, then
restart it*) stays until dismissed, and a click on it opens Settings ›
Permissions; both off stays quiet. One grant cannot cover both: the helper is
started by launchd, so macOS asks it on its own. Releases are signed with one fixed identity, so a grant
survives updates.

**Quitting** ends every tab. ⌘Q, Quit Rift in the menu or the palette, or
closing the last window ends every shell, and the session file keeps only the
window's frame, so the next launch starts fresh with one tab where the window
was (saved block output goes too), whatever *Restore saved sessions on normal
launches* (`restore_session`) says. While a phone is connected, the quit
dialog names it first (*iPhone is connected and loses its tabs.*), with the
running commands when *Warn before closing running commands* is on. The phone
is told Rift quit (`closing`, below). On macOS with Remote access on (and
durable sessions), the gateway and the menu bar icon stay after a quit, so a
phone that can run commands can still open shells; they appear as tabs when
Rift opens again. (Rift 0.17–0.23 kept the shells running after ⌘Q here and
restored the tabs; `confirm_background_quit` and the session file's `kept`
are now ignored.)

*Quit Rift Completely* (the icon's menu, or the quit dialog's note) ends
everything: every shell, the gateway and the session service. The phone is told with `closing` (reason
`quit`): it shows "<computer> quit Rift" instead of retrying.

**Menu bar icon** (macOS, with Remote access on and `remote_menu_bar_icon` not
turned off; it also lets phones open
tabs while Rift is closed): the app icon as a line drawing in the menu bar
(a template image, tinted by macOS). While Rift runs its menu has *New Window*, *Settings…* and
*Quit Rift Completely*. After the window quits, the phone gateway shows it
for as long as it runs (`remote_access`; until *Quit Rift Completely*),
with *Open Rift* and *Quit Rift
Completely*. *Quit Rift Completely* is the usual quit (the same warnings)
that also stops the gateway (`<data dir>/remote/stop`, seen within 0.5 s)
and ends the shells phones started in the session service, which then
exits; nothing of Rift keeps running. ⌘Q leaves the gateway as before.
*Launch at login* (`launch_at_login`, beside it) adds or removes Rift's
login item. Opening Rift again while only its helpers run (the Dock icon,
Spotlight, Finder or the icon's *Open Rift*) starts a window: the helpers
are a separate app (`Rift Helper`), so the launch always reaches Rift itself.

An update's restart, a crash or a killed window process leave the shells
running while the session service survives; the next launch
restores the layout and **reattaches** each pane (after a crash whatever
`restore_session` says, with a toast: *Rift didn't quit normally last time.
Your tabs are back.*; every ordinary way out removes `<data dir>/running`,
and a leftover one whose process is gone is what says it crashed): the service replays the output it kept (the newest 8 MiB per
shell) into a fresh terminal, with the original timing so block durations
stay right, then continues live. Nothing is shown twice, and automatic
terminal replies (device attributes, image OKs) are not re-sent during the
replay. Commands that finished before the reattach keep their own finish
time and do not appear again in Notifications.
An update's restart also keeps each durable pane's whole scrollback: just
before it quits, the window writes every pane's lines (styled text, the
primary screen's) to `<data dir>/restart/scrollback-<shell>.json` (0600),
with the output position each line was drawn at; the new window shows the
lines from before the replay's first byte above the replay, so a program
that redraws all the time (an agent's spinner fills the 8 MiB with
redraws) still comes back with all its history. Those older lines are
plain text with their colors: no block headers or images. The file is
deleted once read, and one a failed restart left behind after an hour.
A computer reboot ends the service and its shells: the saved layout starts
fresh shells, with saved block output when enabled.

- Closing a pane (⌘W) ends its shell, as without the service. ⌘K also drops
  the retained output, so a reattach does not bring it back.
- Turning off `restore_session` does not prevent an update restart or crash
  recovery from bringing the tabs back. A quit ends the shells and clears the
  tabs either way.
- Palette → "Attach detached session: …" opens a tab on any shell the
  service keeps that no window shows.
- The service listens on `~/.local/share/rift/sessiond/sock` (a 0700
  directory; other users' connections are refused) and exits 10 s after its
  last shell and window are gone. A slow window is disconnected rather than
  buffering without bound; the pane reattaches on its own and replays only
  what it missed (it closes only when the service says the shell is gone). A
  service that does not answer is retried for 30 s; after that the pane
  stays with "Lost the session service; the shell may still be running" and
  *Reconnect* (⏎), which reattaches the same shell — it is never closed or
  hung up for it. A click on the bar is the bar's even when the program had
  mouse reporting on (Claude Code): a program that ended, or whose service
  was lost, gets no mouse reports, so its output can be selected. Input typed
  meanwhile is held (up to 64 KiB) and sent, in order, once reconnected; a
  toast says so if some of it did not fit, or if output produced meanwhile
  had already left the 8 MiB the service keeps. A lock file
  next to the socket keeps concurrent starts from replacing each other's
  socket. If the configured data
  directory is too long for a Unix socket path, the `sessiond/` and
  `control/` directories both move to `/tmp/rift-<uid>-<hash>/…`, specific
  to that data directory.
- If the service cannot start, the shell runs locally and a toast says so.
- Scripted runs (`--script`) keep their shells local unless
  `RIFT_PERSIST_SESSION` is set.

## Updates

Rift looks for a new release at launch and every 6 hours
(`check_for_updates`, Settings → General → *Updates*): it fetches
`latest.json` from the public
[rift-releases](https://github.com/botjaeger/rift-releases) repository with
the system `curl` (https only, 15 s, at most 64 KiB) and remembers the answer
in `update.json`, so several windows check once.

The manifest must be signed: Rift also fetches `latest.json.sig` and
verifies its Ed25519 signature over the manifest's exact bytes against the
release keys built into the app (the private key stays with the maintainer,
never in CI or the releases repository) before reading anything in it. A
missing or invalid signature offers no update and Settings → About shows
*Couldn't check for updates* (the log says why). The cached answer in
`update.json` is re-verified whenever it is read, so editing that file
cannot inject a release either. The asset's SHA-256 then comes from the
signed manifest.

- A newer version downloads in the background first (verified like the
  install below, into `updates/ready.dmg`, `ready.AppImage` or `ready.zip`; two windows
  fetching at once never leave a half-written file there). Nothing shows
  while it downloads except Settings, which reads *Downloading vX.Y.Z…*.
  Once it is here, a notification card says *Rift vX.Y.Z is ready —
  Downloaded · click to restart into it* (top right, with the app icon; it
  stays until clicked or dismissed; a desktop notification instead while
  another app is in front; it shows even with notification cards off,
  `notifications.toasts`), once per version, and **Update Rift** shows in
  the tab bar (left of the inbox; tooltip `vX.Y.Z available`). A copy that
  cannot update itself has nothing to download and is told at once
  (*Click to see how to update*); a download that fails is offered anyway
  and the install downloads it. Settings → About shows *Up to date*, *vX.Y.Z
  available* with an **Update…** button, *Installing vX.Y.Z…*, or
  *Couldn't check for updates*. The palette has *Check for updates*
  (`check_for_updates`; the answer is a status toast in the pane: *Rift is
  up to date*, *Couldn't check for updates*, or the ready card once it
  downloaded) and
  *Update Rift* (`update_rift`).
- The chip, **Update…** and `update_rift` open a dialog that says what the
  restart keeps: with durable sessions, *Your N tabs and M shells keep running
  and come back where they were*; without them, open shells end (set
  `durable_sessions = true` in config.toml to keep them). When the new
  version's session service speaks another protocol, running shells keep
  running but cannot be reattached; the dialog says so. **Later** (Esc)
  hides the chip until a newer version.
- **Update** installs the download made ahead (its SHA-256 checked again),
  or downloads this computer's asset now (macOS: the DMG for its
  architecture; Linux: the AppImage; Windows: the zip, unpacked with
  Windows' own `tar`) from the public releases only (any
  other URL in the manifest is rejected), checks its size (512 MiB at most)
  and its SHA-256 against the manifest (a mismatch changes nothing), checks
  that the new binary reports the expected version, and swaps it in
  atomically (the app path is never missing): macOS keeps the old bundle
  as `.Rift-old.app` beside `Rift.app`, Linux as `<AppImage>.old`, Windows as `.Rift-old.exe` beside `Rift.exe`
  (a running executable can be renamed, not overwritten; the helper there is
  a hidden PowerShell script). Only
  one window installs at a time (*Another window is updating Rift*);
  closing or quitting the window meanwhile waits for the update (*Rift is
  updating… it quits when the update is done*). Leftovers of an
  interrupted install are cleared at the next one (Windows: at the next launch).
- Every window restarts: Rift writes the rollback marker, saves every
  window's layout to its restart file and starts the relaunch helper (any
  failure there puts the old version back and changes nothing else), then
  asks each other Rift process (a separate launch, or a window of a version
  that ran one process per window) over its control socket to save its
  layout and quit, and quits with durable shells still running; the new
  version reopens every window in its one process, tabs, splits and
  directories included, and reattaches the shells. Processes whose control
  socket is off cannot be asked; the dialog counts them and they stay open
  on the old version.
- The new version counts as started 10 s after its first frame (30 s after
  startup if no frame is presented): it then
  deletes the old copy, shows the card *Updated to Rift vX.Y.Z* (a click
  opens What's New) and opens the other
  processes' windows beside its own. If it crashes before that, the
  helper puts the old version back and starts it (*Couldn't update to
  Rift vX.Y.Z*), and that one reopens the windows. Quitting it (or closing
  its last window) before then keeps the new version; the other windows'
  layouts reopen at the next launch. A crash mid-update
  leaves the layouts in `restart/` (files of older versions, one per
  window, included); the next plain launch reopens them as its windows.
- Updating in place needs Rift.app in a writable folder (macOS) or an
  AppImage in a writable folder (Linux) or `Rift.exe` in a writable folder
  (Windows; a copy named otherwise is not updated). A copy running from the disk
  image or from macOS's temporary translocated copy says *Move Rift to
  Applications to update it*. Development builds, the `.deb` and the
  tarball get **Open Download Page** instead.
