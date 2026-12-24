# Agent guide — Rift

For coding agents (Claude Code, Codex, others). `CLAUDE.md` and `AGENTS.md` are
identical copies: edit both (`scripts/gates.sh docs` fails when they differ).

Rift is a GPU-accelerated, block-based terminal for macOS, Linux and Windows, in
Rust (winit, wgpu, glyphon, alacritty_terminal), with a phone app
(`mobile-next/`, Expo) and a website (`site/`, Astro).

Read before you change something; every document is listed in [docs.md](docs.md):

| Working on | Read |
|---|---|
| Crates, data flow, anything in `rift-pty` or the terminal view | [docs/architecture.md](docs/architecture.md), its invariants above all |
| A dependency or version | [docs/tech-stack.md](docs/tech-stack.md) |
| Anything drawn | [DESIGN.md](DESIGN.md), then [docs/ui.md](docs/ui.md) or [docs/settings.md](docs/settings.md) |
| Behavior of a feature | [docs/features.md](docs/features.md) and the domain file docs.md names |
| The phone, the gateway or the relay | [docs/remote-access.md](docs/remote-access.md), [docs/remote-protocol.md](docs/remote-protocol.md), [mobile-next/DESIGN.md](mobile-next/DESIGN.md) |
| Gates, scripted UI runs, releases | [docs/development.md](docs/development.md) |

## Safety when an agent runs here

- The user may be running an agent **inside a Rift window**. Never send
  OS-wide keystrokes, close terminal windows or tabs, or signal (`kill`,
  `pkill`, `killall`) the user's Rift, shell or agent processes. Do not use
  job control (`fg`, `bg`) on the parent shell; report suspended jobs instead.
- Every `--script` run must be isolated: set `XDG_CONFIG_HOME` and
  `XDG_DATA_HOME` to scratch directories and `RIFT_NO_NOTIFY=1`. Without
  them it reads the user's config, writes their session file, and can attach
  to their live session service and control sockets.
- Add `--headless` to every agent run. Without it the run opens a real window
  that takes focus, and the user's typing lands in it. Headless shows no
  window, keeps its clipboard private, and skips links and the global hotkey.
  On a machine without a display, use the Linux docker image.
- Scripted runs keep shells local, skip update checks and never import the
  user's shell history. `RIFT_PERSIST_SESSION`, `RIFT_UPDATE_URL` and
  `RIFT_SCRIPT_HISTORY=1` turn those on: a test that sets one of the first two
  must kill the `--session-daemon` it started (confirm its `XDG_DATA_HOME`
  with `ps eww`), and a history test points `HOME`/`HISTFILE` at a fixture.
- Close what you or a subagent started as soon as you are done with it
  (scripted instance, gateway, simulator, emulator, Metro, browser, container,
  background task) by its own PID, name or id. `playwright-cli -s=<name>
  close`, then its daemon by PID if it survives. Check `ps` before reporting.
  Never a pattern kill, and never what the user or another session started.

## Commands

```sh
scripts/gates.sh                 # fmt clippy test doc shell docs mobile mobile-core site
scripts/gates.sh all             # + release, ui, ssh, leak, windows, linux (docker): what CI covers
scripts/gates.sh ui --only NAME  # one scripted UI section's group
scripts/gates.sh --list          # what each gate runs
cargo run                        # dev build + launch (binary: rift-terminal)
cargo test -p rift-core osc      # one module's tests
packaging/make-app.sh            # macOS Rift.app (release)
packaging/bench.sh               # performance baseline (docs/performance.md)
```

Run `scripts/gates.sh all` before every push: only it covers both CI jobs.
Run the gates before reporting work done, and name the ones you ran.

## Verifying UI changes

Rendering has no unit tests. Drive the app with a script
(`crates/rift-terminal/src/script.rs`): keys and mouse go through the app's
real routing, `shot` writes a PNG (works with the display asleep), `dump`
writes a state snapshot with the accessibility tree.

```sh
mkdir -p /tmp/rift-t/cfg /tmp/rift-t/data
printf '%s\n' wait_prompt 'type echo hi\n' 'wait 500' 'shot /tmp/rift-t/a.png' \
  'dump /tmp/rift-t/a.txt' quit > /tmp/rift-t/t.rift
XDG_CONFIG_HOME=/tmp/rift-t/cfg XDG_DATA_HOME=/tmp/rift-t/data RIFT_NO_NOTIFY=1 \
  ./target/debug/rift-terminal --script /tmp/rift-t/t.rift --headless
```

Every command is in the `script.rs` module doc and
[docs/development.md](docs/development.md#verifying-ui-changes). Prefer
`click_on LABEL` and the `tab:N` / `on:LABEL` anchors to coordinates; `menu`
is macOS only. Config hot-reload needs no keystrokes: write the scratch
`config.toml` while the app runs.

Lasting UI regressions belong in `scripts/ui-smoke.py` (the `ui` gate), each
section in its own scratch directory.

## Rules that break things silently

The reasons are in
[docs/architecture.md](docs/architecture.md#load-bearing-invariants).

- `rift-pty/src/abs_term.rs` is generated: add a missing `Handler` delegation,
  never hand-patch the existing ones.
- Never remove the resize compensation in `Session::resize`, or the reset of
  the PTY master to blocking in `Session::spawn`.
- UI scroll is `view_offset`, never alacritty's `display_offset`.
- Blending is sRGB on a non-sRGB surface on purpose. Do not switch to linear.
- `EditorState::replace_range` is the only place the editor buffer changes.
- Never call a function that locks `blocks` while holding that lock.
- Marker handlers (OSC 133) stay idempotent.
- A phone never resizes a shell, and a full-screen program only while it owns it
  (`pane_owner.rs`: the side that used the pane last).
- Terminal output, images, socket requests, transcripts and history are
  untrusted: keep their size bounds, and never put block output in a command line.
- Platform differences go in `rift-core/src/sys.rs`, not inline `cfg`.
- Per-window code reads `self.win.<field>`; what must cover every window uses
  `each_window` / `all_panes`.
- A protocol change edits `crates/rift-remote/fixtures/` first.
- Do not bump `wgpu`, `winit`, `alacritty_terminal`, `vte` or Rust on their own
  ([pins](docs/tech-stack.md#version-pins)).

## Design decisions that hold

Metrics come from the spec in DESIGN.md: never improvise a colour, size or
radius. Owner rulings: Cards is the default layout and Classic keeps the
Runway look; one block anatomy; no coloured side stripes, rings or outlines
except keyboard focus and a split's focused pane; Files and Changes are icon
buttons; keys follow Warp's macOS layout (⌘K clears blocks, ⌘P is the palette).

## Releases

Rift is in use as an installed app: users get changes only through a release.
`/release` (`.claude/skills/release/`) decides whether the terminal (tags
`vX.Y.Z`), the phone app (tags `app-vX.Y.Z[-uN]`) or both ship, then versions,
tags, builds and publishes.

- After pushing to `main`, run `.claude/skills/release/plan.sh`. When it shows
  unreleased user-facing changes, end the report with one line naming what
  would ship. Docs, tests, CI and scripts alone never prompt a release.
- Never tag, publish or run `pnpm ota` without the user's yes or `/release`.
- Never edit a released `CHANGELOG.md` section or move a pushed tag.
- A push to `main` that changes `site/`, `docs/` or the keymap deploys the website.

## Documentation

Update `docs/` in the same change as the behavior. A new document gets a row in
[docs.md](docs.md). Audits, sweeps, comparisons and their evidence stay local
under `docs/audit/` or `docs/workstreams/` (git-ignored), never in committed docs.
