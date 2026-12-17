# Terminal protocols and rendering

What programs can ask of Rift, how shells report to it, and how it draws.

## Shell integration

Materialized to `~/.local/share/rift/` on first spawn, injected
automatically:

- **zsh** — ZDOTDIR shim that sources the user's real config first (a
  `ZDOTDIR` set in the user's `~/.zshenv` is honoured for their other files).
  The history goes to the user's own `~/.zsh_history` (macOS `/etc/zshrc`
  names it after `ZDOTDIR`, the shim; a `HISTFILE` the user's rc sets wins),
  and lines earlier versions left in the shim's `.zsh_history` move there
  once. The completion server's hidden zsh keeps no history.
  An interactive `zsh` or `exec zsh` typed at a Rift prompt gets the shim
  too (for that command only; the shell keeps the user's `ZDOTDIR`).
- **bash** — spawned with `--rcfile <data dir>/bashrc`, a shim that replays
  bash's own startup files (profile files on macOS, `~/.bashrc` on Linux),
  then sources `rift.bash`. The command-start marker uses `PS0` on bash
  4.4+ and a `DEBUG` trap before that; `PROMPT_COMMAND` may be a string or an
  array (5.1+), and entries a user rc appends after sourcing `rift.bash`
  itself are moved before Rift's last entry before the first prompt.
  `bash` and `exec bash` typed at a Rift prompt start the child with
  `--rcfile <data dir>/bashrc-child` (`~/.bashrc`, then `rift.bash`) through
  the aliases `bash` and `exec ` — not added when the user already has
  aliases of those names. `command bash`, `/bin/bash` and scripts bypass it.
- **fish** — `rift.fish` auto-loaded via a `vendor_conf.d` XDG_DATA_DIRS
  append.

Sets `TERM=xterm-256color` and `COLORTERM=truecolor` (only when not already
set), `TERM_PROGRAM=rift`, `TERM_PROGRAM_VERSION` (Rift's own),
`LC_TERMINAL=Rift` and `LC_TERMINAL_VERSION`, and `RIFT_PANE_ID` /
`RIFT_PANE_URL` (the pane's `rift://action/focus` link, below);
emits OSC 133 (blocks), OSC 7 (cwd tracking) and, when they change, OSC 1337
SetUserVar `RiftPython` (the prompt chips' Python environment) and, when PATH changes, `RiftPhpBin` / `RiftPythonBin` (the
`php` and `python3` it resolves to) and `RiftPath` (PATH itself, for
command-name completion); base64, bounded and control characters
dropped on read (`RiftPath` up to the 4 KiB OSC bound and never cut: a
longer one is dropped and the probed shell's PATH is used). Defines `rift-use`, which the PHP and Python chips run.

## Terminal protocol support

- **Keys** (raw mode): F1–F12, xterm modifier encoding for cursor/editing
  keys, DECCKM application cursor, control codes, Meta (see
  keyboard-shortcuts.md).
- **Kitty keyboard protocol**: programs that push flags with `CSI > flags u`
  (Neovim, Helix, fish, kakoune) get unambiguous `CSI u` keys —
  disambiguation, repeat/release events, shifted alternates, every key as an
  escape code, and associated text. `CSI ? u` queries are answered; programs
  that never opt in keep the legacy xterm bytes. Flags a command set on the
  main screen end with it (its `133;D`): one killed before popping them
  (Codex, Claude Code) no longer leaves the shell receiving `CSI u` codes —
  key releases such as `9;5:3u` — that its line editor kept as text.
- **Synchronized output** (DECSET 2026): a frame drawn between begin/end
  markers appears at once. A program that stalls mid-update is shown after
  150 ms rather than freezing the pane; a shell marker inside an update
  flushes it first so block anchors stay correct.
- **Inline images**: the kitty graphics protocol (APC `G`: transmit, display,
  put, delete, query; delete selectors `a`/`A`, `i`/`I` and `n`/`N` only —
  others are ignored; PNG, JPEG, GIF, WebP via `f=100`, raw RGB/RGBA `f=24/32`,
  zlib `o=z`, chunked `m=1`, source crop, cell size, z-index under/over text,
  `C=1`, quiet levels) and iTerm2 inline images (OSC 1337 `File=inline=1`, with
  `width`/`height` in cells, px, % or auto and aspect ratio). Images anchor to
  the absolute line model: they scroll with output, follow reflow on resize,
  leave with their line from the scrollback, clear with ⌘K, and alternate-screen
  images go when the program exits. Only direct transmission (`t=d`) is
  accepted — file, temp-file and shared-memory transfers would let a program
  (possibly over ssh) make the terminal read local files — and iTerm2
  downloads (`inline=0`) are ignored. Bounds: 32 MiB payload and 40 M pixels
  per image, 320 MiB decoded and 512 placements per pane, 256 MiB of GPU
  textures (least recently drawn evicted). Placements span at most 1,000 cells
  in each dimension; percentage height uses the terminal's screen rows.
  Kitty image numbers expire with their image on replacement, deletion or
  eviction, so a stale number cannot target a new image reusing its ID.
  Invalid or non-finite iTerm dimensions are rejected. Kitty animation frames
  and Unicode placeholders are not implemented. Sixel is not implemented: the
  kitty and iTerm2 protocols cover the TUIs that draw images (yazi, timg,
  chafa, icat, imgcat, viu), and a Sixel decoder would add the largest parser
  surface for the least-used format.
- **Input never freezes the window**: keys, pastes and the terminal's reports
  go to each pane's shell in order from its own queue, so a program that
  stops reading (a paused TUI, a stuck agent) holds only its own input. Up to
  16 MB waits for it; more is refused whole, never half a paste, with a
  notice.
- **Paste**: bracketed paste when the program enables it. Otherwise text with
  a newline asks first ("Paste and run?", its lines with secrets masked),
  because each newline would press Enter (`confirm_multiline_paste`). A
  paste larger than
  `large_paste_warning` KiB (0, the default, never asks) asks first, at the
  prompt too ("Paste a large amount of text?", its size, line count and
  first lines with secrets masked); *Paste* goes on into the pane that was
  active, and the newline question can follow. A read-only pane refuses it
  without asking. `trim_paste` (off) drops trailing blanks and newlines from
  pasted text, so a copied line does not run; copied or dropped files'
  paths keep the space after them. With no text on the clipboard (an image,
  say), ⌘V sends an empty bracketed paste; Claude Code answers it by reading
  the clipboard image. Files copied in Finder (or the Linux file manager)
  paste as their full paths, shell-quoted and space-separated like a drop,
  instead of the bare file name. Image files too: Claude Code and Codex
  attach an image from its pasted path (the clipboard's image of a copied
  file is only its icon); a screenshot copied as an image keeps the empty
  paste above.
- **OSC 52** copy: programs (tmux, neovim, remote shells) can set the system
  clipboard. Reading the clipboard back is refused unless
  `clipboard_access = "read_write"` (Settings › Terminal › *Copy and read*);
  `"off"` refuses copies too.
- **Middle-click** pastes the clipboard into the pane under the pointer (which
  takes focus) unless its program takes mouse clicks (`middle_click_paste`).
  One wheel notch scrolls `wheel_scroll_lines` lines (default 3).
- **Option as Meta** (macOS): the left and right Option keys are set apart
  (`option_as_meta`, `right_option_as_meta`; the right one follows the left
  until set).
- **Colors** (OSC 4/5/10–12, resets OSC 104/105/110–112): set, query and
  reset the 256-color palette, the special colors and the default
  foreground, background and cursor; queries answer from the active theme, so
  programs that probe the background (vim, delta, bat, Codex) pick matching
  colors, in order with the replies around them (`OSC 11;? CSI c` reads the
  color before the DA1 reply).
- **Color scheme** (mode 2031, `CSI ? 996 n`): a program that sets
  `CSI ? 2031 h` (Claude Code) gets `CSI ? 997 ; 1 n` (dark) or `; 2 n`
  (light) when the theme switches between dark and light; `CSI ? 996 n` asks
  for it.
  Color specs take every X11 form: names, `#rgb`…`#rrrrggggbbbb`, `rgb:`,
  `rgbi:` and the device-independent `CIEXYZ:`, `CIEuvY:`, `CIExyY:`,
  `CIELab:`, `CIELuv:` and `TekHVC:` (ported from Xlib's Xcms, with its gamut
  clipping).
- **Window operations** (XTWINOPS `CSI … t`): iconify, move, resize in
  pixels or characters (the window follows), raise, refresh, maximize,
  fullscreen, and reports of the window state, position, size in pixels and
  characters, screen size, icon label and title; the title stack (22/23).
- **OSC 0/1/2 titles** and icon names, title reset; **OSC 7** cwd; **OSC 8**
  hyperlinks.
- **VT420 emulation** (DA1 answers level 4, `CSI ? 64 ; … c`); the vendored
  `vte` and `alacritty_terminal` carry it:
  - left/right margins (DECLRMM, DECSLRM) for cursor motion, wrapping,
    scrolling, insert/delete line and character, and erase; DECBI/DECFI,
    DECIC/DECDC;
  - rectangular editing: copy (DECCRA), fill (DECFRA), erase and selective
    erase (DECERA, DECSERA), attribute change and reverse (DECCARA, DECRARA,
    extent by DECSACE);
  - protected text: DECSCA with selective erase (DECSED, DECSEL), and ISO
    protected areas (SPA/EPA);
  - double-width and double-height lines (DECDWL, DECDHL): each cell draws
    two columns wide, double-height halves at twice the size; selection and
    mouse reports map to the characters drawn;
  - 132-column mode (DECCOLM when `?40` allows it, DECNCSM), DECSLPP page
    length; the window resizes to fit;
  - reports: DECRQCRA checksums, DECRQSS, DECRQM for ANSI and DEC modes,
    presentation state (DECCIR, DECTABSR, restored by DECRSPS), DECRQTSR,
    DECXCPR, the DSR family, DA2/DA3, XTVERSION and XTGETTCAP;
  - DECSTR soft reset, DECSCL conformance levels, S7C1T/S8C1T (replies stay
    7-bit), the DEC locator, NRCS national charsets and the DEC supplemental
    and technical sets, reverse wraparound (`?45` as xterm 383+, `?1045`
    extended), XTSAVE/XTRESTORE, blinking text (SGR 5, 600 ms) and reverse
    screen (DECSCNM).
- **Unicode widths** follow wcwidth, the table ucs-detect measures against:
  VS16 widens a text-default emoji to two cells and draws it in color, VS15
  narrows an emoji to one cell and draws its text glyph, ZWJ sequences, flags
  and skin tones are one cluster, Indic conjuncts take two cells. The command
  editor wraps by the same widths. The tables are generated
  (`scripts/gen-width-tables.py`).
- **IME** composition and committed text in the editor and raw mode.

## Progress reports (OSC 9;4)

Programs that report progress the ConEmu / Windows Terminal way
(`ESC ] 9 ; 4 ; st ; pr` ended by ST or BEL — cargo, winget-style tools,
systemd, Claude Code) show it on their tab (*docs/ui.md*, tab strip) and, on
macOS, as the Dock tile's badge. `st`: 0 removes it, 1 is normal with `pr`
0–100, 2 is an error, 3 indeterminate (no `pr`), 4 paused (`pr` optional).
`pr` above 100 counts as 100; an error or paused report without `pr` keeps
the pane's previous value. Anything else (another state, a non-numeric or
signed value, extra fields, a sequence past the 4 KiB OSC bound) is ignored.

- **Clearing**: a report stands until state 0, until the running command
  finishes (OSC 133;D), until its pane closes, or — only when it was set
  while the alternate screen showed — until the program leaves the
  alternate screen.
- **Several panes**: the tab shows the most severe report (error, paused,
  then normal and indeterminate alike), the newest of equals.
- **Dock badge** (macOS): the percentage of the focused window's active tab,
  `!` for an error, nothing for indeterminate or without a report. Linux:
  no taskbar progress.
- `show_progress = false` hides the bar, the badge and the accessible
  label's progress (hot reload); panes still track reports (`dump` lists
  each pane's `progress=<state>:<pct>`).

## Rendering & performance

- wgpu SDF quad pipeline (rounded rects, borders, circles, soft shadows) +
  glyphon text; sRGB-space alpha blending matching the design mock's CSS
  compositing.
- **Shape cache**: shaped text buffers are content-addressed and reused across
  frames — scrolling only shapes lines entering the viewport; the cursor line
  reshapes alone. Ages out after 300 unused frames past 4096 entries.
  Trailing blank cells are never shaped (backgrounds are quads), which keeps
  each cached row small during output floods.
- **Baseline**: `packaging/bench.sh` measures startup, output throughput,
  scrollback memory, key-to-frame latency and TUI round trips through the
  script driver; recorded numbers live in [performance.md](performance.md).
- **Frame pacing**: frames that program output or the running-command
  spinner ask for come at most every 8.3 ms (120 Hz), so drawing never keeps
  the terminal locked away from the thread parsing the output.
- Scroll input accumulates fractional trackpad deltas — no dropped events.
- Full VT emulation via alacritty_terminal (vim/htop/alt-screen, 10k
  scrollback default; VT420 level, see [Terminal protocol
  support](#terminal-protocol-support)), theme & config hot-reload < 300 ms (a once-a-second stat check backs up
  file-system events, which a backlogged fseventsd can drop).
- Git status (branch, ahead/behind, dirty) resolved on a background git2
  worker; never blocks a frame.
- `dump` reports `scene_us frames=… mean=… max=…`: the time spent building
  each frame's scene, for scripted before/after comparisons.
