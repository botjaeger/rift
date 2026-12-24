# Tech stack

What Rift is built with. How the parts fit together: [architecture.md](architecture.md).

| Part | Where | Built with |
|---|---|---|
| Terminal | `crates/` | Rust 1.98.0 (edition 2024), winit, wgpu, glyphon, alacritty_terminal |
| Phone app | `mobile-next/` | Expo SDK 58, React Native 0.88, React 19, TypeScript; the terminal is the Rust core `rift-mobile` behind Swift and Kotlin views |
| Website | `site/` | Astro 7, static, plain CSS and TypeScript, on GitHub Pages |
| Shell integration | `shell/` | zsh, bash, fish and PowerShell hooks, embedded in the binary |
| Tooling | `scripts/`, `packaging/` | bash, Python 3, Docker; pnpm 11 for the phone app and the website |

The phone app's and the website's packages are in their own `package.json`.

## Rust dependencies

Workspace dependencies (`Cargo.toml`):

| Crate | Used for | Note |
|---|---|---|
| `wgpu` 29 | GPU rendering | Pinned: glyphon 0.11 requires `^29` |
| `glyphon` 0.11 | Text shaping and glyph atlas | |
| `ttf-parser` 0.25 (renderer) | Font picker: fixed-width and outline checks | Already built for glyphon |
| `winit` 0.30 | Windows, input, IME | 0.31 is beta |
| `alacritty_terminal` 0.26, `vte` 0.15 | VT emulation, PTY spawn | Vendored in `vendor/` with the VT420 emulation, Xcms colors, wcwidth cluster widths, `Term::primary_grid` and compacted scrollback rows; only `tty`, `Term`, `vte`, `FairMutex` are used. rift-core uses `vte` and the cell widths for the agent views |
| `bytemuck`, `pollster` | GPU buffers, blocking on adapter setup | |
| `image`, `png`, `flate2` | Inline images, screenshots, kitty zlib payloads | |
| `serde`, `toml`, `serde_yaml_ng`, `serde_json` | Config, themes, Warp YAML, IPC | |
| `toml_edit` | Settings saves edit `config.toml` in place (comments, order, unknown keys) | |
| `arc-swap`, `notify` | Lock-free config snapshot, hot reload | |
| `nucleo-matcher` | Fuzzy ranking in the palette | |
| `arboard` | Clipboard (Wayland data-control) | |
| `git2` (no default features) | Branch, ahead/behind, dirty | Background thread |
| `uds_windows` 1.2 (Windows only; already in the tree through `zbus`) | AF_UNIX sockets for the session service, control socket and gateway on Windows 10 1803+ | `rift_pty::uds` re-exports it; Unix uses `std` |
| `dirs` | Home and standard directories | |
| `ed25519-compact` (no default features) | Verifies the release manifest's signature | No dependencies; verify only |
| `log`, `env_logger` | Logging (`RUST_LOG=info`) | |
| `tungstenite` 0.30 (`handshake` only) | The remote gateway's WebSocket server (`rift-remote`) | Synchronous, thread per client like the control socket; no TLS features |
| `snow` 0.10 (pure-Rust resolver: curve25519, chacha20poly1305, blake2, getrandom) | Noise XX for the remote gateway | No `std` feature, so no `ring` |
| `qrcode` 0.14 (no default features), `sha2` 0.10, `base64` 0.22 | Pairing QR matrix, hashed pairing secrets, key encoding | |
| `rustls` 0.23 (`std`, `ring`, `tls12`; via `tungstenite/rustls-tls-webpki-roots`) | The gateway dialing a `wss://` relay | `rift-remote`'s default `tls` feature; no OpenSSL or cmake; the relay binary builds without it |

App-only: `accesskit` / `accesskit_winit` (screen readers), `global-hotkey`,
`regex` (find), `libc`, `unicode-segmentation` (grapheme-aware editing), `unicode-normalization` (find matches canonically equivalent text), `zeno` (rasterizes brand marks Nerd Fonts lacks,
such as the Claude mark; already built for glyphon); on macOS `muda` (menu bar), `objc2`,
`objc2-app-kit`, `objc2-foundation`, `objc2-user-notifications` and `block2`
(desktop notifications posted by Rift.app). `rift-pty` also uses `libc` for PTY
and socket calls, and on macOS `objc2` / `objc2-foundation`; `rift-core` uses
`regex` (secret masking) and `libc`; `rift-remote` uses `libc`.

Before adding a dependency, check whether the standard library or an existing
crate covers it. Keep default features off where the crate allows.

## Version pins

- wgpu stays on major 29: glyphon 0.11 requires `^29`. Bump only when glyphon
  releases against the new major.
- winit stays on 0.30 (`ApplicationHandler`; 0.31 is beta).
- alacritty_terminal 0.26 and vte 0.15 are vendored in `vendor/` (wired in by
  `[patch.crates-io]`, outside the workspace) and carry the VT420 emulation,
  the Xcms color parser (`vendor/vte/src/xcms.rs`) and wcwidth-compatible
  cluster widths (`term/width.rs`; regenerate `width_tables.rs` with
  `scripts/gen-width-tables.py`), `Term::primary_grid` (the remote
  gateway reads block output from the primary grid under the alternate
  screen), and compacted scrollback rows (`grid/row.rs`: a row entering the
  history drops its run of equal trailing cells; reads clamp to the last
  stored cell, writes restore the row, and row slices exist only through
  `cells_mut`. The trailing-cell scan trusts `Row::occ` — every cell from
  it on equals the last — so a new row mutation must keep that true), and
  `Config::grow_from_history` (`Grid::resize_with`: off under Windows'
  ConPTY, which repaints the screen after a resize). The
  fmt, clippy and test gates run on them too. Only `tty`, `Term`,
  re-exported `vte` and `FairMutex` are used — never alacritty's
  `event_loop`.
- Rust 1.98.0 (`rust-toolchain.toml`); bump together with the `FROM` line of
  `packaging/linux-verify.Dockerfile`.

## Updating the toolchain

1. Change `channel` in `rust-toolchain.toml`.
2. Change the `FROM rust:<version>` line of `packaging/linux-verify.Dockerfile`.
3. Run `scripts/gates.sh all` and fix new clippy lints.
