<p align="center">
  <img src="assets/icon/rift-1024.png" alt="Rift logo" width="128">
</p>

<h1 align="center">Rift</h1>

<p align="center">
  <a href="https://github.com/botjaeger/rift">github.com/botjaeger/rift</a> ·
  <a href="https://github.com/botjaeger/rift-releases/releases">Releases</a> ·
  <a href="docs.md">Documentation</a>
</p>

A GPU-accelerated terminal for macOS, Linux and Windows that turns every command into a
**block** — its command, output, exit status and duration in one unit you can
select, copy, search, bookmark, re-run or send to another command.

Rust · wgpu · glyphon · winit · alacritty_terminal. No account, no cloud, no
telemetry, no AI features: a local terminal configured with one TOML file.

![Rift: command blocks with exit badges, durations and the owned command editor](assets/screenshot.png)

## Why Rift

- **Output has structure.** A classic terminal is one long scroll. Rift
  knows where each command starts and ends (shell integration, OSC 133), so
  "copy the output of that failed build" or "jump to the last error" is one
  keystroke.
- **The command line is a real editor.** Syntax highlighting, completions with
  descriptions, multi-line editing, undo, and optional vim keys — before the
  shell sees anything.
- **Full terminal underneath.** vim, tmux, htop, ssh and every TUI run
  unchanged: Rift hands the keyboard straight to the program whenever one is
  running.
- **Warp's habits without Warp's account.** Warp's default keys, and its
  theme and launch-configuration files work unchanged; profiles, actions and
  kept exited panes work as in Windows Terminal.
- **Modern protocols.** Kitty keyboard and graphics, iTerm2 images,
  synchronized output, OSC 8 links, OSC 52 clipboard, bracketed paste,
  notifications (OSC 9/777/99).
- **Fast and small.** One binary with embedded fonts, themes and shell hooks.
  GPU rendering with a shaped-text cache; 500,000 lines of output render in
  0.54 s with a 138 MiB peak ([baseline](docs/performance.md)).

## What it does

- **Blocks**: copy, filter, bookmark, compare, re-run or save any command's output.
- **Command editor**: highlighting, suggestions, completions, multi-line, vim keys.
- **Tabs, splits and windows**: groups, pinned tabs, profiles, launch configurations.
- **Files and code review**: the project tree, a Markdown viewer, staged and
  unstaged diffs, commit and push.
- **Coding agents**: Claude Code and Codex tabs show when an agent works or
  needs you.
- **Phone companion**: follow panes, run commands and answer agents from an
  iPhone or Android phone, end-to-end encrypted.
- **Themes**: built in, your own TOML, or Warp YAML.
- **Automation**: `rift://` links and a control socket.

Everything, with the shortcut, menu or setting that reaches it:
[functions](docs/functions.md). Shortcuts in these docs are the macOS defaults;
on Linux ⌘ is the Super key, and most actions also have a ⌃⇧ chord.

## Install

Prebuilt packages are attached to each
[release](https://github.com/botjaeger/rift-releases/releases). The app
from the DMG (in a writable folder such as Applications) and the AppImage
update themselves: *Update Rift* appears in the tab bar when a new release
is out, and updating keeps your tabs and running shells.

**macOS** (Apple silicon) — download `Rift-<version>-arm64.dmg`, open it and
drag Rift to Applications. The app is
signed but not notarized, so macOS refuses the first launch ("Apple could
not verify “Rift”"). Allow it once: click *Done*, then System Settings →
Privacy & Security → *Open Anyway*, or run
`xattr -dr com.apple.quarantine /Applications/Rift.app`. Updates installed
from inside Rift need neither.

**Debian / Ubuntu** — download `rift-terminal_<version>_amd64.deb`:

```sh
sudo dpkg -i rift-terminal_<version>_amd64.deb
sudo apt-get install -f        # only if dpkg reports missing dependencies
```

**AppImage** (any distribution):

```sh
chmod +x Rift-<version>-x86_64.AppImage
./Rift-<version>-x86_64.AppImage
```

AppImages need FUSE 2, which Ubuntu 24.04 no longer installs. If you see
`Cannot mount AppImage, please check your FUSE setup`, run
`sudo apt install libfuse2t64`, or start it with
`--appimage-extract-and-run`.

**Tarball** — `rift-terminal-<version>-<os>-<arch>.tar.gz` (`macos-arm64`,
`linux-x86_64`) holds the binary,
the `.desktop` file, the icon and `docs/`; put `rift-terminal` on your
`PATH`.

## Quick start

1. Open Rift. Your login shell (`$SHELL`) starts with Rift's integration
   loaded — nothing to add to your rc files.
2. Type a command and press ⏎. It becomes a block.
3. Press ⌘↑ to select it, ⌥⇧⌘C to copy its output, ⌘P to open the command palette.
4. Change settings with ⌘, — they are saved to `~/.config/rift/config.toml`
   and apply instantly. Editing the file by hand works too.

More in [getting started](docs/getting-started.md).

## Requirements

To run a release:

- **macOS** 11 or newer on Apple silicon. Intel Macs are not supported
  after v0.35.0, their last release (it keeps working; it gets no updates).
- **Linux** x86_64 with a Vulkan, OpenGL or software (Mesa) GPU driver, on
  X11 or Wayland.
- **Windows** 10 (1809) or newer, x64 (Windows on ARM runs it too).
  Unzip `Rift-VERSION-windows-x86_64.zip` and run `Rift.exe`; it is not
  signed, so the first launch asks once (More info › Run anyway). It updates itself like the other builds, keeps shells
  running across a restart, and works with the phone app and
  `rift-terminal ctl` ([development notes](docs/development.md#windows)).
- A shell: zsh, bash, fish, PowerShell or Command Prompt. Command blocks
  need one of these; any other shell still runs as a plain terminal. On
  Windows the shells inside WSL work too.

## Build from source

[rustup](https://rustup.rs) installs the pinned Rust on first use; macOS also
needs the Xcode Command Line Tools. Linux packages and the gates' tools are in
the [development guide](docs/development.md#setup).

```sh
git clone https://github.com/botjaeger/rift.git && cd rift
cargo run                 # build and open a window
packaging/make-app.sh     # macOS app bundle: target/Rift.app
scripts/gates.sh          # format, lint, tests, docs, phone app, website
```

## Documentation

[docs.md](docs.md) lists every document by domain: using Rift, behavior, UI,
architecture, tech stack and the remote protocol.

## License

[MIT](LICENSE) © 2026 botjaeger.
