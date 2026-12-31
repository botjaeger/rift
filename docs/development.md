# Development

How to build, test, verify and release Rift. How it is put together:
[architecture.md](architecture.md); what with: [tech-stack.md](tech-stack.md). Agent-specific rules are in
[CLAUDE.md](../CLAUDE.md) (identical to `AGENTS.md`); visual rules are in
[DESIGN.md](../DESIGN.md).

## Setup

| Need | Version / package |
|---|---|
| Rust | 1.98.0, pinned in `rust-toolchain.toml` (rustup installs it and rustfmt + clippy on first use) |
| macOS | 11 or newer, Xcode Command Line Tools (`xcode-select --install`) |
| Linux build packages | `libxkbcommon-dev libwayland-dev libxcb1-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev pkg-config` |
| Gate tools | `python3` (test gate: `release-manifest.py --self-test`; ui gate); `shellcheck`, `zsh`, `fish` (shell gate); Node 22 + pnpm via `corepack enable` (mobile and site gates; the site's pnpm fetches the Node 24 it pins); `docker` (linux and windows gates); `mingw-w64` and `rustup target add x86_64-pc-windows-gnu` (windows gate); `cargo-ndk` (`cargo install cargo-ndk`), the Android NDK (`ANDROID_NDK_HOME`) and Xcode (mobile-core gate, macOS only) |
| Packaging (optional) | `python3` + Pillow (`gen-icon.py`), `dpkg-dev`, `file`, `libfuse2` (AppImage) |

```sh
git clone <repo> && cd rift
cargo run                             # builds and opens a window
git config core.hooksPath .githooks   # optional: fmt + clippy + docs before each commit
```

## Build

```sh
cargo build                      # debug: target/debug/rift-terminal
cargo build --release            # release (thin LTO): target/release/rift-terminal
packaging/make-app.sh            # macOS: target/Rift.app
cargo build --release --target x86_64-pc-windows-gnu   # Windows (cross, mingw-w64): rift-terminal.exe
```

### Clean

Rust build output lives only in `target/`:

```sh
cargo clean                            # delete target/ (all builds, packages, test artifacts)
docker rmi rift-linux-verify rift-ci-ubuntu  # Linux gate images, if you ran it
docker volume rm rift-cargo-registry  # Linux gate crate cache
```

Rift keeps your settings in `~/.config/rift/` and its session, shell
integration and saved output in `~/.local/share/rift/`. Delete those two
directories only to reset Rift completely — this removes your settings,
themes and launch configurations.

### Windows

Rift builds for Windows 10 1809+ (ConPTY) and its platform layer is
tested under Wine (the `windows` gate). It runs on Windows 11 (checked in
a Windows 11 ARM virtual machine, Rift's x64 build under emulation, with
Microsoft's software renderer): `scripts/win-vm.sh` copies a cross-built
binary to such a machine over SSH, runs a `--script` file in its desktop
session and fetches the shots, dump and desktop capture. `scripts/gates.sh`
also runs natively on a Windows host (Git for Windows' bash first on `PATH`,
not WSL's; `rift-mobile` and the zsh/fish shell checks are left out there).
Releases carry a download, `Rift-VERSION-windows-x86_64.zip` (`Rift.exe` and the README;
`packaging/make-windows-zip.sh`, run by `scripts/release-local.sh`): built
with mingw-w64, the icon and version embedded by `crates/rift-terminal/build.rs`
(`windres`) and not signed (SmartScreen asks once); `latest.json` lists it as
`windows-x86_64`, kind `zip`, under `more_assets`: Rift up to 0.47 refuses a
manifest with a kind it does not know in `assets`.

`python scripts/windows-smoke.py` drives PowerShell, Command Prompt and Git
Bash in a real window on a Windows computer (blocks, exit codes, clear,
completion, the close question). It is no gate: Wine has no ConPTY.

What differs there:

- Shells: the default is PowerShell 7 (`pwsh`), else Windows PowerShell,
  else `%ComSpec%` (cmd). PowerShell gets command blocks through
  `shell/rift.ps1`, run as text after the user's profile (Windows'
  default execution policy refuses to load a `.ps1` file); cmd gets them
  through its `PROMPT` (`shell/rift.cmd`, `cmd /k call`; no exit status,
  and a command's time runs from its submission to the next prompt).
  Enter is sent as CR. A command for Git Bash starts with Ctrl+E: ConPTY
  can drop the first byte sent to it, and that one is harmless to lose.
- What Rift writes into a command line (a dropped file, a chip's `cd`, a
  completion, block output piped to a command) is quoted for the shell that
  reads it (`rift_core::shell_quote`). cmd has no way to write some names
  literally (a `"`, two `%`): those are refused.
- WSL (`rift_core::wsl`): `wsl.exe --exec sh` reads `shell/rift-wsl-start`
  from Rift's data directory (`WSLENV` passes its path), which becomes the
  login shell with the usual hooks. The hooks report folders through
  `wslpath`, so Rift opens them as `//wsl.localhost/<name>/…`, the one share
  that output may name. Completion lists files and `$PATH` there. The branch
  chip and menu, Changes and new worktrees ask the distribution's own git
  (`rift_core::wsl_git`): to Windows those files have another owner and no
  mode bits, so git2 refuses or misreads them. git2 only parses the patches.
  Files takes the branch and what is ignored from the review
  (`Review::ignored`), so it never waits for WSL. The shell's own completion
  functions do not work there yet. To test against a real
  distribution: `RIFT_WSL_HOME='\\wsl.localhost\Ubuntu\home\me' cargo test
  -p rift-core --lib in_a_distribution -- --ignored`.
- A profile with `admin = true` starts another Rift through `ShellExecute`'s
  `runas` (`elevate.rs`) with `--admin-profile <name>`.
- `shell/complete.ps1` answers completions in PowerShell; PSReadLine's
  history file is where its history is imported from.
- A pane's foreground program comes from the process list (no process groups).
- ConPTY does not tell whether a program turned echo off, so a password
  prompt is known by its text alone (`Password:`, `Enter passphrase …:`).
- Paths read from output that name a network share or a device
  (`\\server\x`) are never opened or looked up: Windows would sign in to that
  server. Only known kinds of document open on a click; anything else is
  shown in Explorer.
- Windows' own tools (`explorer`, `powershell`, `taskkill`, `curl`) run by
  their full path, and `conpty.dll` loads only from Rift's folder or System32.
- A Rift run as administrator keeps its shells in its own process and does
  not talk to an ordinary Rift, nor that one to it (`sys::is_elevated_apart`).
  It saves no session, leaves the crash marker alone and starts no phone
  gateway: those are the ordinary Rift's, which may be open beside it.
- Installed shells: PowerShell 7, Windows PowerShell, Command Prompt, Git
  Bash and each WSL distribution become profiles (`profiles::discover`),
  shown in the ⌄ menu with the program's own icon (`shell_icon.rs`).
- ConPTY repaints the whole screen from its top after every resize, so a
  pane that grows keeps its history where it is (alacritty's
  `grow_from_history`, off on Windows); pulled into the screen, it put the
  first prompt's block a line below its text. `RIFT_PTY_TRACE=<file>`
  records what a pane's shell sent and every resize, in the form the
  session tests replay (`fixtures/conpty-first-prompt.trace`).
- ConPTY wraps only its own screen: the row at the top starts a line there
  even when it goes on from the history. A resize that changes the width cuts
  the line at the screen's top and keeps that row on top
  (`Grid::split_history`, `pin_top`; `fixtures/conpty-reflow.trace`).
- Such a repaint fits only the size it was made for, so the session service
  notes the size each part of its log was drawn at and sends it with a replay
  (`Event::Size`, Windows only).
- A socket read that times out just as data arrives can fail on Windows and
  lose it, so the gateway waits for data first (`transport::Timed`).
- A console outlives its shell until it is closed, and its output pipe with
  it: the vendored backend closes it when the shell exits, which is how the
  pane and the session service learn of the exit.
- cmd runs each line of a longer command on its own
  (`block::cmd_commands`): one block per line, or per `( … )` group.
- The GPU draws through a DirectComposition visual (wgpu's
  `DxgiFromVisual`, premultiplied alpha, no redirection surface), so
  `window_opacity` shows the desktop; `window_blur` above 1 turns on
  Windows 11's acrylic backdrop (it falls back to a solid colour without a
  GPU, as in a virtual machine).
- The tab strip is the title bar (docs/ui.md, "Windows title bar").
- The session service (durable sessions), the control socket
  (`rift-terminal ctl`) and the phone gateway use AF_UNIX sockets
  (`rift_pty::uds`, the `uds_windows` crate; Windows 10 1803+). A peer is
  checked by its process token's user SID and its pid
  (`SIO_AF_UNIX_GETPEERPID`); the service ends a shell's tree with
  `rift_core::sys::kill_tree`. Sockets live under the data directory.
- Updates: the zip's `Rift.exe` is replaced in place (a running executable
  can be renamed, so the new one is staged beside it and renamed over the
  old, which stays as `.Rift-old.exe` until the new version confirms). The
  zip is unpacked with Windows' own `tar`, its digest taken with `certutil`,
  and the relaunch/rollback helper is a hidden PowerShell script
  (`update::HELPER_PS`, same protocol as the shell helper of the other
  platforms). Backups still in use then are removed at a later launch.
- The `rift` command is a `rift.cmd` shim in
  `%LOCALAPPDATA%\Microsoft\WindowsApps` (symlinks need privileges); only a
  file carrying its `:: rift-cli-shim` line is ever replaced.
- `~` is `%USERPROFILE%` when `HOME` is unset (`rift_core::sys::home_os`);
  config and data stay under `~/.config/rift` and `~/.local/share/rift`.
- Platform differences live in `rift_core::sys` (and `rift_remote::sys`):
  process groups (`CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW`, `taskkill
  /T`), liveness, file modes, PATHEXT, `\\?\`-free `canonicalize`, renames
  retried while another process holds the file.
- The vendored `alacritty_terminal` ConPTY backend keeps its pipes as plain
  blocking files (`Pty::reader_file`, `writer_file`, `child_pid`): Rift reads
  them on its own thread, as on Unix.

Dev builds optimize dependencies (`[profile.dev.package."*"] opt-level = 2`
in `Cargo.toml`): text shaping and the GPU path dominate a debug frame, and a
fully unoptimized build scrolls a large diff at ~11 ms per frame instead of
~2 ms. Rift's own crates stay unoptimized, so incremental rebuilds stay
around 1–2 s; the first build after a clean takes longer.

The binary has no runtime assets: fonts, themes and shell hooks are embedded.
`rift-terminal --help` prints the usage; `--version` the version. On macOS,
`crates/rift-terminal/build.rs` embeds a minimal Info.plist in the binary so an
unbundled run shows "Rift" in the menu bar instead of `rift-terminal`. The
Dock and ⌘Tab name a process after its bundle, so `cargo run` goes through
`scripts/cargo-runner.sh` (`.cargo/config.toml`): it launches the binary from a
dev bundle, `target/<profile>/Rift.app`, hard-linked to the fresh build.
Running `target/debug/rift-terminal` directly still shows `rift-terminal`
in the Dock.

## Test

```sh
cargo test --workspace           # every unit test (headless)
cargo test -p rift-core osc     # one module
cargo test -p rift-pty daemon   # the session service
```

Unit tests cover the core model (blocks, OSC scanner, keymap, config,
themes, completions, tokenizer, transcripts, SSH config), the PTY layer
(session feed, graphics, IPC, session service), image decoding and sprite
clipping in the renderer, and app logic that does not draw (panes, keyboard
encoding, accessibility tree, control API, editor, vim, palette ranking,
display-line building). Rendering is verified with the script driver below.

A phone that ends up with different cells from the window can be traced
offline. Run the window with `RIFT_PTY_TRACE=<file>` (every chunk the
pane's program sent, and every resize) and `RIFT_STREAM_TRACE=<file>`
(every start, byte and resize event it sent the gateway for a phone). Then
replay them with the ignored tests:

```sh
RIFT_REPLAY_TRACE=pty.trace RIFT_REPLAY_STREAM=stream.trace \
  cargo test -p rift-pty followed_pane -- --ignored --nocapture   # pane vs stream at every resize
RIFT_REPLAY_TRACE=pty.trace cargo test -p rift-pty recorded -- --ignored  # a phone joining anywhere
RIFT_REPLAY_STREAM=stream.trace \
  cargo test -p rift-mobile --test replay_stream -- --ignored --nocapture  # the phone's digests
```

Both traces hold everything the pane printed: never set them where that
output is private.

## Gates

`scripts/gates.sh` is the one gate runner, used locally and by CI:

| Gate | Runs |
|---|---|
| `fmt` | `cargo fmt --all --check`, and on each vendored crate |
| `clippy` | `cargo clippy --workspace --all-targets --locked -- -D warnings`, on each vendored crate (all features), and on `rift-remote --no-default-features` (the relay image's build, no TLS) |
| `test` | `cargo test --workspace --locked`, and each vendored crate (all features; built into `target/vendor`); `scripts/release-manifest.py --self-test`. Locally on macOS the workspace tests run once, throttled (`taskpolicy -c background`, 32 threads, after a full-speed build), which reproduces the timing of CI's few slow cores; CI and Linux run them plainly |
| `doc` | `cargo doc --workspace --no-deps --locked` with rustdoc warnings denied |
| `shell` | `shellcheck` on packaging, scripts, git hooks and the bash hooks; `zsh -n` and `fish --no-execute` on the zsh and fish hooks |
| `docs` | `CLAUDE.md` and `AGENTS.md` are identical; relative Markdown links resolve, with the heading their `#anchor` names (`scripts/doc-links.py`; the vendored crates' upstream docs excepted); every value DESIGN.md's metric tables give a named constant equals the constant in the source (`scripts/doc-metrics.py`: a row whose numbers do not pair up with its constants one to one is paired in its `ROWS`, never skipped); the user docs and the website match the app: UI labels in italics, config values, `ctl` commands, coding agents and the measured numbers (`scripts/doc-truth.py`), and config keys, default values, examples, default shortcuts and built-in themes (`crates/rift-core/tests/docs.rs`) |
| `mobile` | In `mobile-next/`: `pnpm install --frozen-lockfile`, `pnpm typecheck`, `pnpm lint`, `pnpm test` (vitest; decodes `crates/rift-remote/fixtures/`, the files the Rust protocol tests decode too) |
| `mobile-core` | The phone's Rust core (`crates/rift-mobile`) for the phones' targets, which it installs with `rustup target add`: `clippy` for Android (`arm64-v8a`, `x86_64`) and a linked `arm64-v8a` build through `cargo ndk`, `clippy` for `aarch64-apple-ios` and `aarch64-apple-ios-sim`. macOS only (the iOS SDK); its host tests run in `test` |
| `site` | In `site/`: `pnpm install --frozen-lockfile`, `pnpm test` (the docs transforms, key tables, feature rows and terminal comparison), `pnpm check`, `pnpm build` (syncs the docs pages from `docs/`, reads the latest public release: needs the network) |
| `release` | `cargo build --release --locked` |
| `ui` | `scripts/ui-smoke.sh`, which runs `scripts/ui-smoke.py`: isolated scripted input, state assertions and PNG capture, in `RIFT_UI_SHARDS` (default 2) parallel shards (`RIFT_UI_SHARDS=1`: the file serially); `--only NAME[,NAME]` (or `RIFT_UI_ONLY`) runs only the groups holding those sections, in one process; requires Python 3 and a display (or `xvfb-run`) |
| `ssh` | `scripts/ssh-ui-smoke.py`: actual palette install/cancel, SSH profile timeout/retry, remote blocks and path/shell completions, and the instant typing echo over a link made 400 ms slow (`scripts/ssh-delay.py`), against a disposable Docker SSH server. Scratch keys, HOME and XDG roots; requires Docker and OpenSSH clients. Captures remain in `target/ssh-ui-*`; fixture keys, control masters and container are removed |
| `leak` | `scripts/leak-soak.py` on the release build: a program redrawing every 20 ms, output far past the scrollback limit, one command printing lines without end, and opening and closing windows, tabs, splits, the palette, Settings, find and the explorer, each repeated in one isolated instance; after a warm-up the memory footprint (macOS `phys_footprint`, which counts GPU buffers; Linux `VmRSS`) must not grow more than 8 MB over the measured cycles. An over-budget result is measured once more in a fresh instance and fails if it repeats. Headless on macOS (the display-asleep path); with the window shown under Xvfb (`RIFT_LEAK_SHOWN=1`) in CI and the `linux` gate. `RIFT_LEAK_CYCLES=N` soaks longer |
| `windows` | Cross-compiled for `x86_64-pc-windows-gnu` (mingw-w64): `clippy` on the workspace and the vendored `alacritty_terminal`, a release build, then every test binary under Wine in `packaging/windows-wine.Dockerfile` (`scripts/wine-tests.sh`; the repository is mounted at its own path so compiled-in fixture paths resolve through Wine's `Z:`). One test thread, and a binary is run again only when Docker's x86 emulation itself crashed (`rosetta error`). Wine has no ConPTY or GPU: those need a Windows machine. So do 25 tests of Unix sockets, PowerShell, `tar`, `certutil` and the replacement of an open file, which Wine lacks: the script skips them by name and prints each one |
| `linux` | `clippy`, `test`, `doc` and a release build (with `examples/phone` and `rift-relay`) inside the Linux docker image (which also carries PowerShell, for the `rift.ps1` test), then `shell`, the scripted UI regressions and the memory soak (Xvfb, software Vulkan) in `packaging/ci-ubuntu.Dockerfile`, which installs the CI runner's packages from `packaging/ci-apt.txt` |

```sh
scripts/gates.sh                 # fmt clippy test doc shell docs mobile mobile-core site
scripts/gates.sh all             # + release + ui + ssh + leak + windows + linux
scripts/gates.sh clippy test     # a subset
scripts/gates.sh ui --only NAME  # only these ui-smoke.py sections
scripts/gates.sh --list
```

Every requested gate runs even after one fails; the summary lists each result
with its time, start and end clock times, the total, and the commit. Each
gate prints one line (`-- test pass 212s`); its output goes to
`target/gates/<gate>.log`, and the summary ends with the last 25 lines of
every failed gate's log. `RIFT_GATES_VERBOSE=1` (and CI) streams every
gate's output too. Every gate has a wall-clock limit (`limit_for` in the
script: 5 min for fmt/shell/docs, 15 for test, 20 for clippy/doc/mobile/mobile-core/site/leak,
30 for release/ui/ssh, 60 for windows, 90 for linux; `RIFT_GATE_TIMEOUT=<seconds>` overrides
them): past it, the processes still running are listed in the log (naming
the hung test binary), stopped, and the gate fails. Interrupting the run
stops the running gate and the background `linux` run with everything
under them. With other gates,
`linux` runs beside them: it starts once `test` is done (the
timing-sensitive unit tests run alone), on all but two cores, into
`target/gates/linux.log`; the moment it ends it is reported with each of its
steps timed (images, clippy/test/doc and the release builds, then
shell/ui/leak under Xvfb) and, on a failure, the end of its log. That cuts
`all` from about 33 to about 19 minutes. `RIFT_GATES_SERIAL=1` runs it in
turn instead. A gate whose tool is missing fails instead of
passing silently. CI (`.github/workflows/ci.yml`) runs `scripts/gates.sh`
on macOS 14 (fmt clippy test doc docs release) and Ubuntu 24.04 (the same plus
`shell`, `mobile`, `ui` and `leak` under Xvfb/Mesa). Only `scripts/gates.sh all`
covers both (the `linux` gate is the Ubuntu job): run it before every push,
so CI is a formality. The Release workflow (started by hand) runs that same
reusable validation workflow on the tagged revision before it writes
`latest.json`.

The `ui` gate checks, among others: command blocks, palette input while
another window's socket is stalled, background file preview, theme-only hot
reload, automation config reload (polled, not timed: file-system events can
arrive late), pane splitting, where the next block lands after `clear`, the
completion panel moving the output out from under it, mouse and hint
geometry, drag selection, the review diff (hunk expand and gap rows), DEC
double-width/double-height lines, shell-syntax file names, Unicode and
partial lines, the Settings Files/Terminal pages and keyboard reach, agent
idle titles (Claude Code, Codex), ⌘⌫ in raw mode, the font picker, and
updates (the tab bar's chip from a `file://` manifest, the dialog, *Later*
across a relaunch, Settings › About for an up-to-date and a malformed
manifest), and remote access (`remote-input` refused while off; a command
and Ctrl-C from a device with `control_api = "off"`; *busy* while a command
runs; the managed gateway starting and stopping with the setting; the
tab-bar chip appearing on an idle window within 2 s of a phone connecting;
a phone's `scroll` moving a prompt's view and reaching a mouse-tracking
program as SGR wheel reports, and its `upload` saved and its path pasted;
driven by `examples/phone`, which `scripts/ui-smoke.sh` builds unless
`RIFT_PHONE_BIN` names one). It uses scratch XDG
config/data directories with notifications disabled and retains captures, state dumps and logs under
`/tmp/rift-ui-*`. Set `RIFT_TEST_BIN` to test an already built binary;
otherwise it builds the debug binary first.

`scripts/ui-smoke.py` is one file that runs top to bottom (`RIFT_UI_SHARDS=1`
runs it that way), but its sections are independent enough to run apart:
`scripts/ui_smoke_sections.py` parses it at run time. Everything above the
`# === sections:` line is the preamble; after it, a top-level comment block
that follows a blank line (or opens with `# ---`) starts a section named after
its first line. Sections that share state join one group: a name one reads
whose last assignment (or `del`, `+=`, `x.append`, `x[k] =`, import, `def`) is
in another, counting what a called function's body reads and changes; a
directory variable (`x = scratch / "name"`) and its files; the same literal
path under `scratch`; the preamble's own profile (`cfg`, `data`). Imports,
`def`s and pure assignments of preamble names (`env = dict(os.environ, …)`)
run in every shard, and so does the closing epilogue.

```sh
python3 scripts/ui-smoke.py target/debug/rift-terminal --list          # groups, sections, line ranges, weights
python3 scripts/ui-smoke.py target/debug/rift-terminal --only dec,mark-mode  # those sections' groups
python3 scripts/ui-smoke.py target/debug/rift-terminal --shard 2/3     # one shard of three
scripts/gates.sh ui --only multi-cursor                                # the same through the gate
```

`--only` takes section names as `--list` prints them, or any part of a
section's name; the groups holding them run, nothing else. The gate starts
`RIFT_UI_SHARDS` shards at once (default 2: more loads a laptop past its UI
timeouts), each with its own scratch directory and log in
`target/ui-shards/shard-K.log`; shards share groups out by weight (line
counts, then the seconds each group took, kept in
`target/ui-smoke-timings.json`), heaviest first, the same way in every
shard. A failed group is reported with its section, line and the end of its
traceback, and its shard goes on with the next group, so one run shows every
failure; the gate fails when any shard failed. Every resource a section uses
is per run, so shards never meet: a scratch directory from `mkdtemp`, its own
XDG directories, port 0 for every listener, launchd labels and socket
directories derived from the data directory. A section that must not run
beside another goes in `SERIAL` in `scripts/ui_smoke_sections.py` (pinned to
shard 1; empty today). Adding a section needs nothing but its comment block
and its own directory (`xx = scratch / "name"`); reading another section's
variables or files joins its group.

## Verifying UI changes

`rift-terminal --script <file>` drives the real app. Each step goes through
the same key and mouse routing as a user's input; `shot` renders the next
frame offscreen and writes a PNG; `dump` writes the app state, including the
accessibility tree and the attention center.

```sh
mkdir -p /tmp/rift-t/cfg /tmp/rift-t/data
cat > /tmp/rift-t/t.rift <<'EOF'
resize 1200 700
wait_prompt              # wait for the shell's first prompt
type echo hi\n           # \n presses Enter
wait 500
key cmd+p                # open the palette
shot /tmp/rift-t/a.png
dump /tmp/rift-t/a.txt
quit
EOF
XDG_CONFIG_HOME=/tmp/rift-t/cfg XDG_DATA_HOME=/tmp/rift-t/data RIFT_NO_NOTIFY=1 \
  ./target/debug/rift-terminal --script /tmp/rift-t/t.rift --headless
```

Always isolate config and data directories: otherwise the scripted instance
uses your real config, session file, session service and control sockets.
A scripted run does not import your shell history (`$HISTFILE`,
`~/.zsh_history`, …) into ⌃R and the palette, so dumps and shots never show
your real commands; a test that needs an imported history points `HOME` or
`HISTFILE` at a fixture and sets `RIFT_SCRIPT_HISTORY=1`. It records nothing
in Rift's own command history (`history.json`) unless it sets
`RIFT_SCRIPT_RECORD_HISTORY=1` with its own `XDG_DATA_HOME`, and neither
reads nor writes the ignored suggestions (`ignored-suggestions.json`, the
ghost text's ✕) unless it sets `RIFT_SCRIPT_RECORD_IGNORED=1` with its own
`XDG_DATA_HOME` (its ignores otherwise last for the run).
Settings › Permissions (macOS) reads the system's real grants; a test fixes
them with `RIFT_SCRIPT_PERMISSIONS` (scripted runs only), words of `key=value`:
`host=helper|service|window`, `window=` and `service=`
`granted|missing|unknown|restart|down`, `notifications=allowed|off|unasked`.
Nor does it read `/etc/shells`: config.toml gets no generated shell profiles
and none is marked orphaned, unless `RIFT_SHELLS_FILE` names a fixture shells
file, which then stands in for `/etc/shells` (the startup sync and the orphan
check on every load).
macOS's display options are off in a scripted run;
`RIFT_A11Y_DISPLAY="contrast,transparency"` turns on *Increase Contrast*,
*Reduce Transparency* or both. A run without a `config.toml` writes none,
unless `RIFT_SCRIPT_FIRST_RUN=1` asks for the first launch's file.
The command list is the module comment of `crates/rift-terminal/src/script.rs`.

**`--headless`** (debugging and testing only; needs `--script`). The window
is created but never shown or focused, so you can keep working while a script
runs and your typing cannot land in it. `shot` still renders offscreen (Windows
paints no hidden window, so there Rift draws it every 20 ms) and
`dump` reports `headless=true window_visible=Some(false)`. The run uses a
private clipboard (copy, paste and `dump`'s `clipboard=` never touch the
system clipboard). It does not open links (a toast says `Headless: …`
instead), never minimizes, maximizes or goes fullscreen, ignores the control
API's `focus` raise, and registers no global hotkey. New windows (⌘N,
`new_window`) open in the same process and stay hidden too. On macOS it has
no Dock icon and launching does not activate it.
`scripts/gates.sh ui` runs headless.

**Accessibility and failure paths.** `a11y <action> <label>` sends an
assistive technology's action request (`click`, `focus`, `blur`, `expand`,
`collapse`, `scroll_into_view`, `show_context_menu`) to the node with that
label, through the handler VoiceOver's and Orca's requests reach; only
`click` presses. Headless, `fault clipboard` makes the clipboard backend
unavailable and `fault opener` the OS opener missing, so their error toasts
can be asserted; `fault slow_load MS` makes the file viewer's background
read take MS longer and `fault slow_palette MS` the palette's listing of
other windows, so their loading states can be shot (`fault none` clears
all).

**Pointer anchors.** Any pointer step (`move`, `click`, `dblclick`,
`rclick`, `mclick`, `press`, `release`) takes an anchor in place of `x y`:
`tab:N` is the centre of tab N as last drawn (`tab:2+30`: 30 px right of
it), whatever the tab widths; `on:LABEL` the centre of the control the
accessibility tree names (`dblclick on:Group 1 group, 2 tabs`).

**Links.** `link rift://…` opens a `rift://` link through the same handler
the macOS Apple Event and a second process's control request reach.

**Several windows.** Steps act on the focused window, as typing does:
`new_window` (or `key cmd+n`) opens one and focuses it, `window <n>` focuses
window n (0 = the first, in opening order), `close_window` closes the
focused one. `dump` starts with `windows=N window=I focused_window=Some(F)`
and one `window i: tabs=… active=… panes=[…] titles=[…] kind=…` line per
window; the rest of it is the targeted window's state. `hotkey` runs the
global hotkey's toggle (no key is registered): with `hotkey_window = true` it
creates, shows and hides the drop-down window, which `dump` lists as
`kind=dropdown shown=… sliding=… frame=[x, y, w, h] screen=[…] size=[w, h]`
(ordinary windows: `kind=normal`). Headless, it never slides, and `focus on`
then `focus off` stands for a focus loss (`hotkey_window_hide_on_blur`).

**Headless Linux.** `packaging/linux-verify.Dockerfile` has Xvfb and Mesa's
software Vulkan, so the same scripts render on a machine without a GPU. The
header of the Dockerfile has the `docker build` / `docker run` lines.

**Shell and remote completions.** `cargo test -p rift-core --test
shell_complete` runs the completion servers against the installed zsh, bash
(and macOS's `/bin/bash` 3.2) and fish with a scratch home (a shell that is
not installed is reported `BLOCKED` and skipped). Remote completions need
docker: `cargo test -p rift-core --test remote_complete -- --ignored` builds
`packaging/sshd-fixture.Dockerfile`, starts an sshd on `127.0.0.1` with a
throwaway key and a scratch ssh config (`-F`; `~/.ssh` is never read),
connects the way an SSH profile does and completes over the shared
connection in bash, zsh and fish.

**Performance.** `packaging/bench.sh` measures startup, a second window,
output throughput, memory, key-to-frame latency and TUI round trips;
compare against
[performance.md](performance.md) on the same machine.

## Packaging and releases

`make-app.sh`, `make-deb.sh`, `make-appimage.sh` and `make-tarball.sh` take
`--target <triple>`, `--target-dir <dir>` and `--no-build`; `make-dmg.sh`
takes `--target-dir <dir>` and `--arch <arch>`. They honor
`CARGO_TARGET_DIR` and print the artifact path; `gen-icon.py` takes no
options. `make-app.sh` also takes `--sign <identity>` (default
`$RIFT_SIGN_IDENTITY`, else ad hoc). `release-local.sh` signs with the
self-signed `Rift Signing` code-signing certificate from the login keychain
and stops without it: macOS ties privacy grants (Full Disk Access, Files and
Folders, Accessibility) to the signature, and an ad-hoc one changes with every
build, so each update lost them.

| Script | Platform | Produces |
|---|---|---|
| `packaging/gen-icon.py` | any | `assets/icon/`: 1024 PNG, `.iconset`, `.icns` (macOS), hicolor PNGs (Linux), `.ico` (Windows), `rift-window.png` (embedded window icon) |
| `packaging/make-app.sh` | macOS | `target/Rift.app` (ad hoc, or `--sign`) |
| `packaging/make-dmg.sh` | macOS | `target/Rift-<version>-<arch>.dmg` (run `make-app.sh` first) |
| `packaging/make-deb.sh` | Linux | `target/rift-terminal_<version>_<arch>.deb` |
| `packaging/make-appimage.sh` | Linux | `target/Rift-<version>-<arch>.AppImage` (pins appimagetool 1.9.1 and verifies SHA-256 before every execution, including cached copies) |
| `packaging/make-tarball.sh` | both | `target/rift-terminal-<version>-<os>-<arch>.tar.gz`, named for the `--target` triple (`macos-arm64`, `linux-x86_64`), not the build host |

The version lives only in `[workspace.package]` of `Cargo.toml`. Every bump
needs a matching `## <version> — <date>` entry at the top of `CHANGELOG.md`:
the app embeds that file as its What's New page, and
`changelog::tests::embedded_changelog_lists_the_running_version_first` fails
without it.

Releases are published to the **public** repository
[botjaeger/rift-releases](https://github.com/botjaeger/rift-releases)
(this source repository is private, so nothing attached to it can be
downloaded). The app's updater reads
`https://github.com/botjaeger/rift-releases/releases/latest/download/latest.json`.

1. Bump `[workspace.package] version`, add the `CHANGELOG.md` section, run
   `scripts/gates.sh all`, commit, and push a tag `vX.Y.Z` (the tag must
   equal the Cargo.toml version). The tag builds nothing by itself.
2. Build it, either way. Both make the same packages (the DMG and tarball for
   Apple silicon, Intel Macs not being supported after v0.35.0; the `.deb`,
   AppImage and tarball for Linux; the Windows zip) and `latest.json`, which
   `scripts/release-manifest.py` writes from them (version, date and summary
   from `CHANGELOG.md`, `protocol` = `ipc::PROTOCOL_VERSION`, each asset's URL
   in the public release and its SHA-256) and checks with `--verify`.
   - **On your machines** (no Actions minutes): `scripts/release-local.sh
     vX.Y.Z` checks out the tag in a temporary worktree and builds into
     `target/release-local/vX.Y.Z`. A Mac builds everything. Windows (Git
     Bash) and Linux build the Linux and Windows packages; the macOS part
     needs a Mac: run it there with `--only macos`, copy its
     `target/release-local/vX.Y.Z/macos-arm64` folder into the same folder
     here, then run it here with `--manifest`. Linux and Windows packages are
     built in docker (`linux/amd64`: native on a PC, emulated on Apple
     silicon). It builds without checking: run `scripts/gates.sh all` on the
     tag first.
   - **On GitHub**: `gh workflow run release.yml --ref vX.Y.Z` starts
     `.github/workflows/release.yml`, which runs the validation workflow
     beside the builds and keeps everything as workflow artifacts. It
     publishes nothing. It needs two repository secrets: `RIFT_SIGN_P12` (the
     `Rift Signing` certificate with its key, exported from Keychain Access as
     `.p12`, in base64) and `RIFT_SIGN_P12_PASSWORD`. Whoever can change
     workflows in this repository can use that certificate.
3. Publish it from a machine logged in with `gh` (access to both
   repositories) that has the release signing key (below):
   `scripts/publish-release.sh vX.Y.Z --dist target/release-local/vX.Y.Z` for
   a local build, or without `--dist` for the newest successful workflow run
   on the tag (`--run ID` picks another). It refuses unless `latest.json`
   names the tag's version and every asset matches its SHA-256, signs
   `latest.json`, and creates the release `vX.Y.Z` in
   `botjaeger/rift-releases` with every package, `latest.json`,
   `latest.json.sig`, and the CHANGELOG section as notes (`--draft` to review
   first).

   It also refuses a DMG whose Rift.app is not signed by a certificate. A Mac
   opens the DMG to see; elsewhere it reads `dmg-signature.txt`, which the
   build wrote beside the DMG with the DMG's SHA-256.
4. Running copies see the release within 6 hours (or at once via *Check for
   updates*).

The maintainer's `/release` skill (`.claude/skills/release/`) runs this end to
end. `.claude/skills/release/plan.sh` prints, per product, the last tag, the
user-facing files changed since it and, for the phone app, whether its expo
fingerprint still matches the last native build's. The terminal and the
phone app release independently:

| Product | Tag | Version | Changelog | Reaches users as |
|---|---|---|---|---|
| Terminal | `vX.Y.Z` | `[workspace.package]` in `Cargo.toml` | `CHANGELOG.md` | the steps above |
| Phone app (`mobile-next/`) | `app-vX.Y.Z` (native build), `app-vX.Y.Z-uN` (over-the-air update N to it) | `mobile-next/app.json` (+ `mobile-next/package.json`); `APP_UPDATE` in `mobile-next/src/release.ts` | `mobile-next/CHANGELOG.md` | an EAS update (`mobile-next/scripts/eas.sh update`) while the native code is unchanged, else a native build installed on the devices |

Each app tag is annotated with the `runtime ios=<fp> android=<fp>`
fingerprints it targets (`runtimeVersion` policy `fingerprint`): an update
reaches only the installed builds with the same fingerprint, so an OTA
release keeps the version, and a change to native code, the version or
`package.json` `scripts` needs a native build.

**Native builds.** `mobile-next/ios/` and `android/` are generated
(`npx expo prebuild`, git-ignored); never edit them by hand. The app links
the Rust core, so build it first (`pnpm core:ios`, `pnpm core:android`;
`mobile-next/README.md` › Run).

### Release signing

The asset digests in `latest.json` come from the same public repository as
the assets, so anyone who can write to `botjaeger/rift-releases` could
otherwise ship code to every install. The updater therefore fetches
`latest.json.sig` next to the manifest — base64 of an Ed25519 signature over
`latest.json`'s exact bytes — and refuses the manifest (*Couldn't check for
updates*; the log says `release signature is missing` or `is invalid`)
unless it verifies against one of `RELEASE_KEYS` in
`crates/rift-core/src/update.rs`. The cached copy in `update.json` is
re-verified every time it is read.

- **The private key** lives only at
  `~/.config/rift-release/signing-key.pem` on the maintainer's machine
  (directory `0700`, file `0600`; on Windows the user folder's own access
  list, without Everyone or Users; `RIFT_SIGNING_KEY` points elsewhere). It
  is never committed and never given to CI. **Back it up** offline (a
  password manager or an encrypted drive): losing it means installed copies
  cannot verify any new release until they are updated by hand.
- `scripts/sign-manifest.sh latest.json` writes `latest.json.sig` with
  `openssl pkeyutl -sign -rawin` (OpenSSL 3 or newer; macOS's LibreSSL has no
  Ed25519 — `brew install openssl@3`), refuses a key readable by group or
  others, and checks the signature against `RELEASE_KEYS` before it
  finishes; `--verify latest.json` only checks an existing signature.
  `publish-release.sh` runs both.
- **A new key pair**: `openssl genpkey -algorithm ed25519 -out
  signing-key.pem`; the public key for `RELEASE_KEYS` is the last 32 bytes
  of `openssl pkey -in signing-key.pem -pubout -outform DER`, base64.
- **Rotation**: add the new public key to `RELEASE_KEYS` and ship a release
  signed with the old key; sign later releases with the new key; drop the
  old public key once installs have moved past that release. A compromised
  key is removed the same way, but copies that never installed the rotating
  release keep trusting it.

When a change alters the session service's wire format,
`ipc::tests::protocol_matches_the_golden_wire_format` fails: bump
`PROTOCOL_VERSION` and update the golden. The manifest then carries the new
protocol, and the update dialog warns that running shells cannot be
reattached across that update. Prefer an addition both sides tolerate
instead: an optional field (`#[serde(default, skip_serializing_if = …)]`)
that an older peer ignores, plus a `FEATURE_*` name the service lists in its
hello when the window must know the service honours it (profile `args`:
a service without `FEATURE_ARGS` is not asked to start such a shell; the
window starts it locally; `FEATURE_PRIVACY`: only a service that lists it is
asked `Request::Privacy`, Settings › Permissions shows "Unknown · restart
Rift" for the others). Update the golden; the version stays. Check it
against the installed release's service with
`scripts/service-compat.py`.

`scripts/release-manifest.py VERSION DIR --base-url file://DIR
--allow-missing` writes a manifest for local files; sign it with
`scripts/sign-manifest.sh`, or with a throwaway test key whose public half
goes in `RIFT_UPDATE_TEST_KEY` (trusted for `file://` manifests only;
`scripts/ui-smoke.py` signs its manifests that way). With
`RIFT_UPDATE_URL=file://…/latest.json` a scratch copy of Rift.app (built
twice with `make-app.sh`, the newer one packed by `make-dmg.sh`) can run a
whole update headless (`RIFT_RELAUNCH_SCRIPT` names the script the
restarted app runs).

The helper starts the new version only once the old process is gone. Every
quit goes through `quit::exit` (`crates/rift-terminal/src/quit.rs`): on macOS
`event_loop.exit()` cannot stop the app while a menu opened from the menu bar
is open (the loop spins, and memory grows, until the menu closes), so after
3 s a watchdog ends the process. Every caller has saved the session by then.

## Conventions

- Update `docs/` in the same change as the behavior it describes.
- Every new action gets a keymap entry (bound or unbound), a palette row, and
  a row in [keyboard-shortcuts.md](keyboard-shortcuts.md).
- Every new interactive surface gets an AccessKit node (`a11y.rs`).
- Terminal output, images, socket requests and restored files are untrusted:
  bound their sizes and never interpolate them into commands.
- Commits follow Conventional Commits (`feat:`, `fix:`, `chore:`, `docs:`).
