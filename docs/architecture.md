# Architecture

How Rift is put together and what must stay true. Dependencies and pins are in
[tech-stack.md](tech-stack.md).

## Overview

```
rift-terminal     winit app, views, input routing, a11y, control socket, script driver, update restarts, `remote` command
  ├── rift-renderer   wgpu quad + sprite pipelines, glyphon text, Scene layers
  ├── rift-pty        PTY sessions, reader threads, vte, images, session service
  ├── rift-core       config, themes, keymap, OSC scanner, blocks, completions, git, update check/install
  └── rift-remote     mobile wire protocol, Noise XX transport, device registry, WebSocket gateway (over a Source trait), relay client and relay (`rift-relay`)
rift-mobile       the phone's core: alacritty Term + rift-renderer into a CAMetalLayer / Android Surface, the connection (Noise, byte stream), C ABI + JNI
  ├── rift-renderer
  ├── rift-remote
  ├── rift-echo       the guesses of the instant typing echo, shared with rift-terminal
  └── rift-color      the Color type alone, shared by rift-core and rift-renderer

mobile-next/      the phone app (iOS, Android): Expo, pnpm, outside the Cargo workspace; hosts rift-mobile in the rift-term module (modules/rift-term)
site/             the website (Astro, pnpm): docs pages built from docs/, deployed by .github/workflows/site.yml
```

**One process, many windows.** `App` (`app.rs`; its methods are in `app/`, see
[Where App's code is](#where-apps-code-is)) holds what every window
shares — config and its watcher, the theme and font metrics, the
`TextEngine` (fonts, glyph atlas, shape cache), the git/PR/Docker and
completion workers, the global hotkey, menu bar, update state, control
socket and attention center — and `win: Box<WindowState>`, the window being
served: its winit window, GPU surface (`Gpu::for_window` shares the first
window's device and queue), quad/sprite/image pipelines, scene, tabs,
overlays, panels, menus, selection, toasts and accessibility adapter. The
other windows wait in `App::parked`. `app/windows.rs` routes: a window event
serves its `WindowId`'s window, a PTY event or a control request naming a
pane serves that pane's window (pane ids come from one counter), and
everything else (menu commands, the hotkey, `split`/`open`) serves the
window that last had focus; `each_window` runs per-window work (config
changes, timers, repaints) over all of them. Code reads the window it
serves as `self.win.<field>`; anything that must cover every window uses
`all_tabs`/`all_panes`.

The remote gateway (`rift-terminal remote`) is a separate process, started
by Rift while `remote_access` is on: it reads and drives every window
through the control socket (`status`, `blocks`, `screen`, `output`,
`menu`, `diff`, `complete`, `remote-input`, `remote-open`,
`remote-close`, `remote-restart`, `remote-reset-elapsed`), so
networking never runs inside a window. Its format is
[remote-protocol.md](remote-protocol.md); the app and the crate decode the
same fixtures, and the TypeScript Noise implementation replays the
transcript `snow` writes to `crates/rift-remote/fixtures/noise/xx.json`
(regenerate with `RIFT_UPDATE_FIXTURES=1 cargo test -p rift-remote
--test noise_fixture`). `crates/rift-remote/examples/phone.rs` is a scripted
phone for live checks (`--relay-only` forces the relay path).
`rift-terminal ctl request '<json>'` sends any raw control request.

The relay (`rift_remote::relay`) builds as the standalone `rift-relay`
binary with `cargo build -p rift-remote --no-default-features --bin
rift-relay`: without the default `tls` feature (rustls with `ring` and
webpki roots, which only the gateway needs to dial `wss://` relays) it has
no TLS or GUI dependencies. `packaging/relay.Dockerfile` builds it into a
slim non-root image; its header has a compose snippet with Caddy in front
for TLS. The `ui` gate uses `RIFT_RELAY_BIN` (built by
`scripts/ui-smoke.sh` when unset).

Checking the companion against a real `wss://` relay without a domain: run
`rift-relay --listen 127.0.0.1:PORT --trust-forwarded` and
`cloudflared tunnel --url http://127.0.0.1:PORT` (a temporary
`*.trycloudflare.com` address with a real certificate), and set
`remote_relay` to its `wss://` form. The app's hidden `rift://diagnostics`
screen times a Noise handshake and 1 MiB sealed and opened in gateway-sized
chunks on the device's JavaScript engine (Hermes on an arm64 emulator and
the iOS 27 simulator: about 90 ms per handshake and 220–280 ms per MiB each
way, so about 15–18 ms per 65 000-byte frame). Only the web tunnel
(`mobile-next/src/tunnel/`) uses this JavaScript cipher. The session and its
panes use the native one in `rift-mobile` (`snow`), which the screen does not
time. Android emulators need `-dns-server 1.1.1.1` when headless for a
working network; a phone image (`system-images;android-35;google_apis`) has
the cellular radio that `svc wifi disable` hands over to.

Dependencies flow downward only; `rift-core` has no graphics dependencies.
Read the [load-bearing invariants](#load-bearing-invariants) before changing
`rift-pty` or the terminal view.

## The crates

- **rift-color** — the `Color` type alone (hex parse, serde), shared by
  rift-core and rift-renderer so the renderer builds for phones without
  rift-core's desktop dependencies.
- **rift-echo** — the guesses of the instant typing echo (`Echo`) and the row
  they make (`Overlay::on`), for the desktop (`typing.rs`) and the phone
  (`rift-mobile/src/typing.rs`). It needs only the terminal's grid.
- **rift-core** — no graphics deps, unit-tested: theme tokens and TOML/Warp
  themes (`theme/`), config + hot-reload watcher, keymap (`[keybindings]`
  overrides win and unbind the default), OSC/APC byte scanner (`osc.rs`),
  block model (`block.rs`), shell tokenizer, completion providers, git2
  worker, shell-integration materializer, transcripts (`transcript.rs`), Rift's
  own command history ranked by directory (`command_history.rs`), SSH
  profiles (`ssh.rs`), session state, update check and install (`update.rs`),
  the steps of a coding agent from its hooks and session file, painted as
  terminal bytes (`agent_view/`: `parse_hook` and `Assembler` read the events,
  `SessionFile` the file, `Feed` holds the steps, `Painter` draws them),
  the limits of the user's AI plans (`ai_limits.rs`: what each tool answers,
  pacing, every text, the 90% rule and the account file; it starts no process),
  and every Unix/Windows difference (`sys.rs`: process groups, liveness, file
  modes, PATHEXT, home, `canonicalize`, `rename`) — platform code goes there,
  not inline `cfg` in feature modules.
- **rift-pty** — one `Session` per pane. Spawns through
  `alacritty_terminal::tty` (ConPTY on Windows), or, with `durable_sessions`,
  through the per-user session service (`daemon.rs`, `service.rs`, `ipc.rs`;
  AF_UNIX sockets on every platform: `uds.rs` re-exports `std`'s on Unix and
  the `uds_windows` crate on Windows). A reader thread
  splits output at marker boundaries (`feed`), feeds segments to the vte
  parser, and applies markers to the `BlockStore` and the inline-image model
  (`graphics.rs`).
- **rift-renderer** — wgpu SDF quad pipeline (`quad.wgsl`: rounded rects,
  borders, circles, line strokes, soft shadows, rounded clips), image sprites
  (`sprite.rs`), glyphon text. What the desktop and the phone must decide alike
  about a row's characters is here too, as plain functions: box drawing, block
  elements, and which cells are a link (`links.rs`, wrapped addresses whole).
  `Scene` is a per-frame list of layers; within a layer quads draw first, then
  text, so a surface that floats over others of its layer starts a new sheet
  (`Scene::surface`, `Layer::raise`); later layers composite over earlier ones (0 chrome, 1 terminal +
  editor, 2 completion/sticky headers, 3 settings/find bar, 4 palette, 5 context menu/hints,
  6 toasts/dialogs, 7 tooltips).
- **rift-terminal** — winit `ApplicationHandler` (`app/event_loop.rs`), views, input
  routing, per-frame `Hit` rects, kitty keyboard encoder (`keyboard.rs`),
  AccessKit tree (`a11y.rs`), control socket and `ctl` client (`control.rs`), script
  driver, offscreen capture, update restarts across processes (`updater.rs`),
  the remote gateway's control-socket source (`remote.rs`). One process holds
  every window: `App` keeps the shared state (config, fonts and glyph atlas,
  workers, hotkey, menu bar, control socket) and `win: Box<WindowState>`, the
  window being served (winit window, GPU surface on the shared device,
  pipelines, tabs, overlays); the rest wait in `App::parked`, and
  `app/windows.rs` swaps the right one in per event (window id, pane id, or
  the last focused window). Per-window code reads `self.win.<field>`;
  whatever must cover every window uses `each_window` / `all_panes`.
  `app/hotkey_window.rs` is the drop-down hotkey window (`hotkey_window`), a
  `WindowState` with `dropdown` set: show, hide, slide, focus loss; it does
  not keep the app open (`ordinary_window_count`, `App::quits`).
  `dropdown.rs` holds its geometry and the macOS hooks (window level,
  Spaces, pointer screen, reduced motion, handing focus back).
  `agent_views/` holds the phones' views of coding agents: hidden terminals
  that no list of panes knows. One worker thread owns the feeds, reads the
  session files and paints; the PTY readers and the UI thread
  (`app/agent_ui.rs`) only send it messages, and control connections answer
  from its shared state. `app/say.rs` types a phone's message into an agent.
  `ai_limits/` reads the limits of the user's AI plans. One worker thread runs
  `claude`, `codex` and `agy`, each with a time limit, and reports with
  `UserEvent::AiLimits`; the window never waits for a tool. Claude Code is
  asked by its own control requests (`initialize`, `get_usage`), as its SDK
  does: that costs nothing, keeps no session and changes none of its files.
- **rift-remote** — no app or graphics deps: the mobile wire protocol
  (`protocol.rs`, fixtures shared with `mobile-next/` in `fixtures/`), the Noise
  transport (`transport.rs`), the device registry (`registry.rs`), the
  WebSocket gateway (`server.rs`: auth, limits, diff, replay ring) over a
  `Source` trait (an open connection's own thread never calls it: its worker
  does, and a stream's pump; the welcome before it reads only the theme and
  what the source can do), its relay client (`uplink.rs`) and the relay itself
  (`relay.rs`, also the standalone `rift-relay` binary). Spec:
  `docs/remote-protocol.md`; a protocol change edits the fixtures first.
- **rift-mobile** — the phone's terminal core, built as a static library for
  iOS (`build-ios.sh`: an xcframework) and a shared library for Android
  (`build-android.sh`, cargo-ndk): an alacritty `Term` fed the pane's bytes
  (`term.rs`), drawn with rift-renderer (`render.rs`, `view.rs`) into a
  CAMetalLayer or an Android Surface. Its C ABI is `ffi.rs` (header in
  `include/`), its JNI entry points `android.rs`. The native views that host
  it are the `rift-term` module in `mobile-next/modules/`.

### Where App's code is

`app.rs` declares `App`, `WindowState` and how both start. Everything `App`
does is an `impl App` block in a file of `crates/rift-terminal/src/app/`, named
for what it serves. The `docs` gate keeps `app.rs` under 2,000 lines: a new
method goes in the file of its subject, or in a new one.

| Subject | Files |
|---|---|
| Events and frames | `event_loop`, `windows`, `layout`, `scene` (the order a frame is drawn in), `scene/frame` (what is read once per frame), `scene/panes`, `scene/surfaces`, `scene/dialogs`, `free_later` |
| Keyboard and commands | `keys`, `editor_keys`, `actions` (every keymap and menu command), `user_actions`, `mark_mode`, `shell_widgets` |
| Pointer | `click` (a press, in the order surfaces take it), `click_settings`, `mouse`, `selection`, `scroll_bar`, `tooltips`, `open_target`, `links`, `pane_drag` |
| Tabs, panes, windows | `sessions`, `pane_life`, `pane_theme`, `profiles`, `tab_info`, `tab_colors`, `tab_groups`, `tab_move`, `tab_mru`, `strip`, `rail`, `window_opts`, `hotkey_window`, `confirm` |
| Command line | `completions`, `ghost_chips`, `chips_ui`, `composer`, `inspector`, `history_ui`, `command_history`, `results` |
| Blocks | `block_nav`, `block_tools`, `find`, `pipes`, `sticky`, `subshell`, `clipboard`, `secrets`, `progress` |
| Panels and pages | `panels`, `explorer_menu`, `review_git`, `viewer_ui`, `md_run`, `menus`, `palette_ui`, `theme_picker`, `settings_ui`, `settings_text`, `settings_collections`, `profiles_page` |
| Outside the window | `control_requests`, `remote_ui`, `agent_ui`, `say`, `attention`, `update`, `config_apply`, `install_cli`, `a11y_tree` |
| Scripted runs | `script_steps`, `dump` |

## Data flow

1. The shell writes to the PTY. A reader thread in `rift-pty` reads it,
   splits it at OSC 133 / OSC 7 / APC markers (`feed`), and passes each part
   to alacritty's vte parser through `abs_term.rs`, which counts lines moved
   into scrollback.
2. Markers update the `BlockStore` (prompt, command, output, exit) and the
   image model; the reader wakes the UI thread.
3. The UI thread builds a `Scene` from the terminal grid, the blocks and the
   overlays, and the renderer draws it with wgpu.
4. Keys go to the owned editor while the shell is at a prompt, and raw to the
   PTY otherwise.

## Load-bearing invariants

- **Absolute line model.** Blocks and images anchor to monotone line indices
  that survive scrollback trim. `rift-pty/src/abs_term.rs` is a GENERATED
  wrapper over every vte `Handler` method that counts lines pushed into
  history (`scrolled`): `abs = scrolled + screen_row`, grid
  `Line = abs - scrolled` (negative = history). A method it does not forward
  silently runs the trait's no-op default; `every_handler_method_is_forwarded`
  fails then. Add the delegation; do not hand-patch the existing ones.
- **Resize compensation.** Row-count changes move lines between history and
  screen; `Session::resize` folds the delta into `scrolled` and remaps block
  and image anchors across column reflow. Without it every anchor drifts when
  the editor shows or hides.
- **PTY fd blocking.** alacritty_terminal makes the master fd non-blocking;
  `Session::spawn` resets it to blocking for the reader thread. Removing that
  silently breaks all reads.
- **The app owns the viewport.** Rendering builds a filtered display-line
  list (prompt echoes replaced by synthesized headers, collapsed output
  skipped, live prompt hidden while the editor is active). `view_offset`
  counts display lines from the bottom; alacritty's `display_offset` is never
  used for UI scroll.
- **Editor mode vs raw passthrough.** The app owns the command line only while
  the last block is in `Prompt` state and not in alt-screen; otherwise keys go
  raw to the PTY (vim, password prompts, shells without integration).
- **sRGB compositing.** The surface format is deliberately non-sRGB and
  glyphon uses `ColorMode::Web`, so blending happens in sRGB space like the
  design mock's CSS. Do not "fix" this to linear.
- **Selection and row cache.** Mouse-to-grid mapping reads the per-frame
  `PaneState.rows` cache filled by `terminal::render`; it never recomputes
  layout. `EditorState::replace_range` is the single buffer-mutation point
  (undo snapshots, selection reset).
- **One owner of a full-screen program.** A program on the alternate screen
  has one size at a time, so one side owns it: the side that used the pane
  last (`pane_owner.rs` decides, `PaneState::settle_owner` applies). Use is
  input that reaches the pane, or a phone's `take`; never focus, watching or
  time. Every phone input goes through `App::phone_used`, every input at the
  computer through `App::mac_used` (`app/owner_ui.rs`): do not mark a use
  anywhere else. The shell is nobody's and never gets a phone's size.
  `settle_owner` runs after every change of the owner and on
  `SessionEvent::AltScreen`, so a pane that is not drawn is sized too. It
  tells the stream the owner before it resizes: a phone must know whose the
  new size is. While a phone owns the program the window draws
  `PaneState::still`, a copy of the screen it had, never the live `Term`.
- **A guess is paint.** The instant typing echo (`rift-echo`) is an overlay of
  one frame. It never goes into a block, a transcript, a phone's stream, a
  stored snapshot or a text digest, and it shows only on a row where the
  program echoed a letter since the last key that is not guessed: that rule
  keeps passwords off the screen. The desktop draws the row beside the
  `Term`. The phone lays its rows out from the grid, so a view's look
  (`typing::Shown`) puts the guess on the grid and takes it off before the
  lock is given back; what feeds the terminal takes it off first.
- **Held tall.** A stitch job holds a pane's program at 1000 rows
  (`remote-tall`, `PaneOwner::hold_tall`) so it draws its document a thousand
  rows at a time. Only for the phone that owns the program, for `TALL_LEASE`
  at most, and never the columns: a width change lays every line out anew.
- **Marker idempotence.** Users' own iTerm2 integration emits OSC 133 next to
  ours; `BlockStore` handlers tolerate duplicated A/B/C/D markers. Keep new
  handlers idempotent.
- **Locks.** `std::sync::Mutex` is not re-entrant: never call a function that
  locks `blocks` while holding the `blocks` lock — take a snapshot first.
- **Untrusted input.** Terminal output, image payloads, control-socket
  requests, restored transcripts and the saved command history are untrusted:
  keep the size bounds in `graphics.rs`, `ipc.rs`, `transcript.rs` and
  `command_history.rs`, only direct image transmission (`t=d`), and never
  interpolate block output into a command line.

- **A window can hang.** The gateway's connection thread (`session` in
  `server.rs`) never calls the `Source` (only the welcome before it does, for
  `theme`, `can_start` and `can_stream`, which ask no window), waits for its worker 10 ms at most
  per request, and the worker never holds the connection's slot: one frozen
  window would else stop pings, live output and reconnects. `remote-stream` is answered on the
  control connection's thread through `rift_pty::StreamSource`, which holds
  the pane weakly. `remote-view`, `remote-unview` and what goes to a view's id
  are answered there too.
- **A view never touches its pane.** A phone's view of an agent has its own
  `Term` and size. A phone with an open view never owns the pane
  (`pane_owner.rs`), and a view's id (from 2^23 up) is never in the topology,
  the session or a dump.
- **What starts for a phone.** Only `agent_views/program.rs` starts a program
  because a phone looked. Its binary is the one that runs in the pane, its
  argument a session id in a strict pattern, and it ends with its view, with
  Rift, and with a crash of Rift (`sys::bound_to_this_process`).

## Assets

Fonts (JetBrains Mono ×6 faces, Hack ×4 faces, Geist variable, a Nerd
Font symbols subset), builtin themes and shell hooks are embedded with `include_bytes!`/`include_str!`; the binary has no
runtime assets. Shell-integration files are materialized to
`~/.local/share/rift/` on first spawn; zsh loads through a ZDOTDIR shim that
sources the user's real config first.
