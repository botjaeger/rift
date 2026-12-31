# Features & Behaviors

Exact behavior of what you use in a window. Other domains have their own page:
[sessions and updates](sessions.md), [automation](automation.md),
[terminal protocols](terminal-protocols.md), [remote access](remote-access.md).
The short list is [functions.md](functions.md).

## Command blocks

Blocks are delimited by shell-integration OSC 133 markers
(`A` prompt start · `B` command start · `C` output start · `D` done + exit code):

- The shell's prompt echo is replaced by a synthesized header (a gutter
  mark, the command, prompt-time cwd/branch context, the status column —
  `exit 1 · 26ms`, `^C 130 · 1.74s`, or just the time after a success —
  and the copy and menu buttons). Failed and interrupted blocks get a faint
  red wash; a selected block is lifted (ui.md,
  Blocks).
  The command is the text the editor submitted, else the line the shell
  reports in `133;C;cmdline_url=` (a reattached shell's output is replayed
  at the new window's width, where readline's and zle's echo no longer reads
  back as the command), else the echo read from the screen. A `C` with the
  line right after a bare one (another integration's, same row) fills in the
  command; one the command's own output prints later never renames its block.
- Blocks anchor to **absolute line indices** that survive scrollback trim; a
  block whose lines fall out of scrollback is pruned.
- **Background blocks** (Warp): output a background job prints while the
  prompt waits (`sleep 5 && echo done &`, zsh's `[1] + done` notice) goes
  into a block with no command and no header, between the blocks, instead
  of under the prompt or the next command's header. It starts where the
  output starts (the prompt it landed after is left out) and grows until
  the next command or prompt; it is not saved in transcripts. Output that stays on the prompt's row (a right prompt, a
  redraw) is the prompt's, and so is the shell's echo of a line typed
  straight to it (a phone's keys, `rift-terminal ctl send-text`, ^C): that
  command gets its block as one run from the editor does.
- A submitted command the shell never marked as started (bash 3.2's DEBUG
  trap misses `cmd &`; a syntax error) still becomes a block when the next
  prompt arrives: its echoed command, then what it printed (`[1] 4242`),
  with no exit status.
- A missing `D` (e.g. `ssh` hijacking the terminal) is closed off by the next
  `A`; duplicated markers (iTerm2 integration in the user's rc alongside ours)
  are tolerated — handlers are idempotent. A prompt whose PS1 carries `A`
  (iTerm2's does) is drawn again on its row when a line is accepted; that
  redraw keeps the submitted command waiting for its `C`, so the command's
  output stays in its block.
- Prompt-time context: the app stamps cwd + git branch onto the block at
  submit; the PTY reader fills cwd for raw-passthrough commands. Old blocks
  keep the context that was true when they ran.
- Commands receive the running viewport size before starting. Closing the
  command editor cannot leave a full-screen program using its shorter grid.
- The block's command is the exact text submitted from the editor (newlines
  and combining marks included), so reinput, re-run and copy-command reuse
  it unchanged. Commands typed in raw passthrough are read back from the
  screen instead; transcripts keep the exact text.
- Output that ends without a newline (`printf x`) stays in its block: when
  the command finishes mid-row, the terminal moves to a fresh row for the
  prompt (never sent to the shell), and copying the output adds no newline
  it did not have.

When a block's header scrolls off the top, a sticky header stays there; a
click jumps back to the block, except on its buttons, which act as on the
block's own header (`sticky_command_header = false`, or Settings › Input ›
Sticky command header, turns it off). Per pane, `toggle_sticky_header` (or
the pane menu) minimizes it to a small tab at the top right; a click on the
tab restores it. Hovering the duration shows the full time and when the
command ended. A header's copy button and its ⋮ menu button (the block's
context menu, as a right-click) show while the pointer is anywhere on the
block, header or output; a copy turns the button
into a check for 1.5 s and toasts "Copied output".
Block element characters (U+2580–U+259F), the legacy-computing sextants and
eighth blocks (U+1FB00–U+1FB3B, U+1FB70–U+1FB8B), box drawing (U+2500–U+257F)
and Powerline separators (U+E0B0–U+E0BF) are drawn as geometry filling the
cell and its line height, so frames, block art and prompt segments join
without gaps.

Per-block operations: select (click / ⌘↑ / ⌘↓), copy command/output/both,
copy cwd, copy git branch, re-run (only at a prompt), reinput into the editor
(⌘I), bookmark (⌘B), collapse (a click on the header's gutter mark), jump to top/bottom of block.

**Block filter** (⌥⇧F or block menu → *Filter Output…*): the find bar,
drawn inline right under the block's header, edits
a filter for one block; only output lines containing the text (case
insensitive) stay visible. Toggles (chips at the bar's right, also ⌥ keys):
`Aa` match case (⌥C), `.*` regular expression (⌥R), `!` invert — keep the
lines that do *not* match (⌥I) — and `±N` context lines (⌥↑ / ⌥↓, 0–20; a
click adds one, ⇧-click removes one): N lines before and after each match
stay, with a dashed separator row between runs. A filter that keeps no
line says `No output lines match "q".` under the header. An invalid regular
expression shows `Invalid regex: <message>` in red under the bar and the last valid query stays
applied (the header pill names it); regexes are the `regex` crate's (linear
time, no backtracking) capped at 1 MiB compiled. Each block keeps its own
filter until it is cleared: ⌥⇧F (or *Turn off output filter*) turns it off
and keeps its query and toggles, ⌥⇧F again turns it back on with them;
Esc in the bar, or *Clear output filter*, forgets it.

**Multi-block selection**: ⌘-click a block (header or output) adds it to the
selection or takes it out; ⇧-click selects every block from the selected one
to the clicked one; ⇧↑ / ⇧↓ grow or shrink that range from the selected
block; ⌘A with a block selected selects every block; Esc clears. The
selection is by block, so it survives scrolling and new output. The block
menu of a selected block then acts on all of them, oldest first: *Copy N
Commands* (one per line), *Copy N Outputs* and *Copy Commands and Outputs*
(blocks separated by a blank line), *Insert N Commands into the Input* (one
per line, not run), *Compare Outputs* (exactly two finished blocks), *Bookmark
All* / *Remove Bookmarks*, *Collapse All* / *Expand All*. ⇧⌘C and ⌥⇧⌘C copy
the whole selection too.

**Compare two blocks** (two-block selection → *Compare Outputs*, or block
menu → *More* → *Compare with Previous Run*): a pane view over the panes with both
commands, exit codes, durations, directories and when they finished, and
their outputs side by side, *Before* (the older block) left and *After*
right, a line only in the older one tinted red, only in the newer one
green (empty lines count). Equal output says *No differences*. *Compare with Previous Run*
picks the newest earlier finished block of the same pane with the same exact
command in the same directory on the same host (the menu row names how long
ago it ran). A local directory is compared resolved, so `/tmp` and
`/private/tmp` (one before a relaunch, one after) match; a remote block
matches only runs on the same host, and has no automatic baseline when its
shell did not report the host name. The outputs are read as *Copy Output* reads them
(soft-wrapped rows joined, no added final newline) and bounded: at most
20 000 lines / 4 MB per block, a diff of at most 2 000 changes or 2 s, on a
worker thread (a newer comparison drops an older result). Anything
incomplete is labelled: rows gone from scrollback (*output unavailable* when
all are), a cut, or a diff that gave up (the changed part shown whole).
Comparing never runs anything. ↑↓ PgUp PgDn Home End scroll, Esc or ✕
closes.

**Copy as HTML / Markdown, save, export**: block menu → *Copy Other* → *As HTML* puts
the command and output on the clipboard as HTML (a monospace `<pre>` in the
theme's colours, each run's ANSI colour, bold, italic, underline and dim as
inline styles; output text escaped) with the plain text beside it. *As
Markdown*: the command in a `sh` fence, the output in a plain fence longer
than any backtick run inside it, and `… (N lines trimmed)` when scrollback
dropped its start. *Save Output…* (block menu → *More*) and *Export Output…* (pane
menu → *More*: everything scrollback still holds and the screen) ask for a path in
the palette, prefilled in the pane's directory (`~` is home; a relative path
is from the pane's directory); Enter writes the plain text; an existing file
is replaced only after *Replace the file?* is confirmed. A failed save or
cancelled replacement returns to the path prompt with the captured output
kept for retry. Destinations must be regular files (or links to them), not
pipes or devices. RTF is not offered.

## Clear semantics

- **`clear` command (soft, Warp-style)** — detected via ED3 (`\e[3J`, terminfo
  E3; full-screen TUIs never send it). Scrollback and blocks are preserved;
  the viewport is padded so old content moves above the fold and stays
  reachable by scrolling. The next commands start at the top of the
  viewport and fill it downward, as in a fresh session; the padding shrinks
  as they grow. Alacritty never sees the ED3, so its history survives.
- **⌘K Clear Blocks (destructive)** — wipes screen, scrollback, and the block
  list app-side (no shell round-trip), re-anchoring a fresh prompt block so the
  next command's header extracts correctly.
- **⌃L (editor)** — passes `\x0c` to the shell: classic screen redraw, blocks
  untouched.

## Input model

- **Editor mode**: while the last block is at `Prompt` state and the terminal
  is not in alt-screen, the app owns the command line — local editing, history,
  completions; the shell sees the command only on Enter.
- **Raw passthrough**: any other state sends keys as bytes (vim, less,
  password prompts, integration-less shells). Bound keys that would shadow
  terminal keys (PageUp/PageDown/Home/End/⌃M) automatically fall through to
  the PTY when the editor is inactive.
- **A program that died on the alternate screen** (a crash, `kill -9`) never
  switched back: when the shell prompts again after that command finished,
  Rift returns to the main screen and turns off the mouse reporting, hidden
  cursor, application keys and keyboard flags it left on, so the blocks and
  the editor come back without `reset`. A program still running (tmux, vim,
  one suspended with ⌃Z that switched back) is never touched.
- Cursor motion and deletion step over whole grapheme clusters (an emoji
  with modifiers, a letter with combining accents), never part of one.
  Mouse carets, selections and Vim operations use the same boundaries;
  Ctrl-G skips occurrences that would match only part of a cluster.
- Editor niceties: word motion & kills (whitespace-delimited), undo/redo
  (snapshot stack, cap 100, cleared on submit), the history menu (↑, below),
  ⌃R history pane, multi-source completion with
  ghost text, and configurable quote/bracket
  auto-pairing (typing a closer steps over it; Backspace removes an empty pair;
  inside a quoted string nothing pairs, so `'[a'` stays `'[a'`).
- **History menu** (↑, Warp): ↑ with the cursor on the command line's first
  line, empty or not, opens a menu docked to it: the lines that start with
  what is typed from Rift's own history (ranked by directory, below), then
  the pane's history, then the imported shell history, each once, the best
  nearest the command line. The selected line
  previews in the command line; more ↑ goes older, ↓ newer, and ↓ past the
  newest closes the menu and puts back what was typed (with its completions
  and ghost text); Esc does too. ⏎ runs the previewed line, ⇥ or → keep it
  to edit, and typing anything else keeps it and applies the key. A
  completion panel opened as you type (`completions_open_while_typing`)
  gives ↑ to the menu; one asked for (by Tab, or by ↓ into it) keeps ↑ / ↓.
  Inside a multi-line command ↑ / ↓ move between its lines. In vim mode `k`
  / `j` in Normal mode are the same keys.
- Cmd-chords never insert text into the editor nor leak bytes to the PTY,
  except ⌘⌫ in raw mode, which sends ⌃U (kitty-encoded when the program
  asked for it).
- Editor keys: ⇧←/→ select, ⌥⇧←/→ select by word, ⇧⌘←/→ and ⇧Home/End
  select to the line ends; ⌘Z / ⇧⌘Z undo and redo, ⌘X cuts; readline ⌃A ⌃E
  ⌃B ⌃F move, ⌃K kills to the end of the cursor's line (at its end, the
  newline), ⌃W deletes the word before, ⌃U clears the whole command; ⌘⌫ / ⌘⌦
  kill to the start / end of the cursor's line (at its start / end they join
  it to the line above / below), ⌥⌫ / ⌥⌦ delete a word.
- **Command corrections** (`command_corrections`, on): after a failed
  command, a "Did you mean …" suggestion shows; → / Tab / End in an empty
  editor accepts it (never runs it). From the command's output and
  directory: `git push` on a branch without an upstream → the `git push
  --set-upstream <remote> <branch>` git prints; `git <typo>` → git's first
  "most similar" command; `cd <typo>` → the closest existing directory, each
  path component within two edits; `./script` refused for want of the
  execute bit (exit 126) → `chmod +x ./script && ./script`; "Permission
  denied" / `EACCES` from a simple command (no pipes or redirections) → the
  same under `sudo`. Otherwise an unknown command word or git subcommand →
  the closest known one. Only the output's last 16 KiB is read, and only
  tokens of a git ref or subcommand shape are taken from it. `alias_expansion` (off) replaces an alias with
  its definition on Space. `error_underline` (on) underlines unknown command
  names in red.
- **Multi-line editing**: ⇧⏎ / ⌥⏎ insert a newline into the command instead of
  submitting; the editor zone grows one line (20 px) per newline and extra
  rows are marked with a dim `…` in the prompt column. Enter still submits the
  whole buffer.
- **Input position** (`input_position`): the editor sits at the bottom
  (default) or the top of the pane.
- **Blocks start** (`blocks_start`): with the editor at the bottom, blocks
  fill up from right above it (default, Warp's "Pin to the bottom"; after
  `clear` the next command sits there again) or start at the top of the pane.
- **Prompt chips** (`prompt_chips`, Warp's "Edit prompt", by mouse or
  keyboard: Tab, ← →, Delete): the context row
  shows the chosen chips in order — working directory, git branch (↑↓ and
  dirty dot), git diff stats (`3 • +10 −2`: changed files incl. untracked,
  added and removed lines, untracked files' lines as added), the branch's
  GitHub pull request (`PR #42` beside the GitHub mark, both yellow while
  open, dim draft, magenta
  merged, red closed; `gh pr view`, looked up in the background and reused
  for two minutes per branch), user, host, Python (the virtualenv, else the
  version `python3` runs: pyenv's shim resolved through `.python-version` /
  `$(pyenv root)/version`, else the install path), PHP (the version `php`
  runs, from its install path, else asked once), Docker
  Compose (the nearest `compose.yaml` / `docker-compose.yml` at or above
  the cwd, not above home: project name and running/total containers,
  `down` when none run, `off` when Docker is not running; `docker compose
  ps` in the background after each command), date,
  12- and 24-hour time, time on this tab (`elapsed`: hourglass, `2h 05m`, `<1m` in its first minute,
  since the tab's first submitted command, hidden before it; it restarts
  with each new shell and is kept only when a restart reattaches the same
  shell; its hover card says when it started, with the date after 24 hours).
  With `elapsed_counts = "running"` (Settings › Input › Time on this tab
  counts: *Only while running*) it is a time log instead: it counts only
  while a command runs in the tab (a coding agent counts until it exits;
  panes running at the same time count once, not per pane), the hourglass is
  lit while counting and dimmed while paused, and the total is kept across
  an update's restart, a crash and a reboot (it is saved when a command ends
  and every minute while one runs; quitting starts fresh, like the tabs; time
  while Rift is closed is not counted, and neither is time the Mac sleeps; a
  command still running in a reattached shell counts again from the reattach). Its
  hover card ("Counted 6h 33m · running now" or "· paused") stays open while
  the pointer moves into it and has a **Reset** button (also the palette
  action `reset_tab_timer`) that zeroes the tab's time in both modes (the
  clock restarts from now). Default: working directory, git branch, git diff
  stats. A chip with nothing to show is left out. Git, PR and Docker state
  refresh after each command, when a pane takes focus, and in every pane of
  every tab as soon as the chip list changes (Edit prompt or config.toml).
  While a Rift window is in use, its active tab's panes (every tab's, and
  also while the window is not in use, when a phone is connected) are also
  asked again every 3 s for git status and every 10 s for Docker Compose state, so files
  an agent or an editor changes while a pane is busy show without a command
  ending. Each pane reads its own directory's repository, or, while a coding
  agent runs that moved to another folder (Claude Code entering a git
  worktree), that folder's, within 3 s of the move; the review panel, the explorer and
  the top bar's `±` button (brighter, with an accent dot, while it has changes) follow the focused pane, reload when
  its status changes, and never show another repository's changes while the
  focused one's load. Settings › Input › Prompt
  chips previews them and opens the editor: click a chip to add it, drag
  chips to order them (or out of the prompt to remove them), × removes,
  Restore default, Save changes.
- **Prompt chip pickers**: click the cwd chip to `cd` into a sub-directory or
  the parent, the branch chip to check out or create a branch, the diff stats
  chip to open the code review panel on that pane's repository (Warp; a
  second click closes it), the
  PR chip to open the pull request in the browser. The PHP and Python chips
  list the installed versions (PHP: Homebrew `php` / `php@X.Y`, phpenv, asdf,
  mise; Python: pyenv's and `system`, else Homebrew `python@X.Y`, asdf,
  mise; `$HOMEBREW_PREFIX` and `$PYENV_ROOT` honoured), the active one
  checked; picking one runs `rift-use php|python <bin dir>` (that
  directory first on PATH, the previous pick removed) or `rift-use pyenv
  <version>` (`PYENV_VERSION`) — this shell only. The Docker chip lists the
  project's containers as a table — name, published ports, uptime and the
  health check's verdict (healthy / starting / unhealthy), running ones
  first; picking one runs `docker compose logs --follow --tail 200` for
  its service.
- **Shell-prompt mode** (`prompt = "shell"`): the shell's own PS1 (starship,
  p10k, …) stays visible on the grid and the editor drops the context row,
  showing a smaller muted chevron instead of the blue one.

## Vim mode

`vim_mode = true` (Settings → Input, or the palette's *Toggle Vim
Mode*) puts the owned editor into modal editing. The buffer is one
command, usually one line; when it holds several (⇧Enter), `0` `$` `^` `_`
`I` `A` `%` `J` `o` `O` `gg` `G` `>` `<` and visual-line mode work on lines,
the other motions run across the newlines, and `dd` `cc` `yy` act on the
whole buffer.

- Modes: Insert (default), Normal, Visual (`v`), Visual Line (`V`) and
  Replace (`R`). Esc leaves Insert / Replace (stepping the cursor left,
  vim-style) and the visual modes; in Normal it cancels a half-typed
  operator/count. A mode pill renders at the right of the input line —
  `NORMAL` (warning color), `INSERT` (muted), `VISUAL` / `VISUAL LINE`
  (accent), `REPLACE` (error color). Normal and the visual modes draw a solid
  block cursor, Replace an underline.
- Enter submits from any mode; submitting resets to Insert.
- Motions: `h` `l` (and Space) `0` `$` `^` `_` `w` `W` `b` `B` `e` `E` `ge`
  `gE`, `f` `F` `t` `T` + char, `;` repeats the last find and `,` repeats it
  backwards, `%` jumps to the matching bracket (the first one at or after the
  cursor on its line), `gg` / `G` go to the first / last line (`3G`, `3gg` to
  line 3). Arrows/Backspace move too.
- Search: `/` or `?` opens a prompt in the mode pill (`/text`); Enter jumps
  to the next / previous literal match (wrapping; an empty prompt reuses the
  last pattern), Esc — or ⌫ on an empty prompt — cancels. `n` / `N` repeat
  it in the same / opposite direction. Searches are motions too (`d/foo`).
- Operators: `d` `c` `y`, `gu` `gU` `g~` (lower / upper / toggle case) and
  `>` `<` (indent / outdent) with a motion or text object. Doubled, `dd` `cc`
  `yy` act on the whole buffer; `>>` `<<` `guu` `gUU` `g~~` on the cursor's
  line (a count takes more lines). `cw` behaves like `ce`; `gg` `G` `_` make
  an operator linewise.
- Indent: `>` puts two spaces in front of every non-empty line it covers;
  `<` takes one leading tab, else up to two leading spaces, off each line.
- Text objects after an operator or in visual mode: `i`/`a` + `w` `W`
  (words), `"` `'` `` ` `` (quotes), `(` `b` `[` `{` `B` `<` (brackets), `l`
  (the cursor's line; `il` without its leading and trailing blanks) —
  `ciw`, `da"`, `yi(`, `viw`, `yil`.
- `*` / `#` search the word under the cursor (else the next one on its
  line) forward / backward as a whole word; `n` / `N` repeat it.
- Visual mode selects on the editor's own selection, inclusive of the char
  under the cursor (whole lines in Visual Line), so ⌘C copies exactly it.
  Motions, searches and `j` / `k` (↑ / ↓) extend it; `o` swaps its ends;
  `v` / `V` switch or leave. Operators: `d` `x` delete, `c` `s` change, `y`
  yank, `~` `u` `U` case, `>` `<` indent, `J` join, `gu` `gU` `g~`; `D` `X`
  `Y` `C` `S` `R` take whole lines.
- Registers: `"` + name before an operator or put. `"a`–`"z` hold their own
  text (`"A`–`"Z` append to it), `"0` the last yank into the unnamed register,
  `"_` drops the text, `"+` / `"*` are the system clipboard (text ending in a
  newline puts as whole lines). The unnamed register holds the latest stored
  text; `vim_clipboard = "unnamed"` makes it the clipboard (vim's
  `clipboard=unnamed`).
- Edits: `x` `X` `s` `S` `C` `D` `r`<char> `~` `p` `P` (a register),
  `J` joins the next line (one space between; a count joins more), `o` / `O`
  open a line below / above and enter Insert.
- Replace mode (`R`): typed chars overwrite (and append past the end), ⌫
  puts back what the last one overwrote.
- `.` repeats the last change: an operator with its motion or text object,
  `x` `r` `~` `p` `J` and the rest, a visual-mode operator (from the
  cursor), a Replace session, and an Insert session with the text it typed
  (`cw` + text, `A` + text, `o` + text). A count replaces the change's count
  (`3.`).
- Insert entry: `i` `a` `I` `A` `o` `O`.
- Counts: digits before and/or after the operator, multiplied (`2d3w`).
- Undo `u`, redo ⌃R (outside Insert; in Insert ⌃R stays the history pane).
  One `u` undoes one change: a whole Insert or Replace session, a
  visual-mode operator, a `.` repeat. `U` puts back the last changed line as
  it was before its latest changes (itself a change: `U` again undoes it).
- History recall: `k` and `j` (also ↑/↓) in Normal mode are ↑ / ↓ of the
  command line: `k` opens the history menu and goes older, `j` newer (past
  the newest it puts back what was typed); in a multi-line command they
  move between its lines.

## Selection & mouse

- Drag = character selection, double-click = semantic (word) selection,
  triple-click = line selection; selection survives scrollback rotation.
- **Smart double-click**: inside a URL (any `scheme://`, `mailto:`), a file
  path (with its `:line:col`), an email address, an IPv4 address (with a
  `:port` or `/prefix`) or IPv6 address, a number (`-2.5e-3`, `1_000`,
  `0xFF`), a UUID or a git SHA (7–40 hex digits), the double-click selects
  it whole; surrounding quotes and brackets and trailing `.` `:` `!` `?`
  are left out; one soft-wrapped over several rows is selected whole.
  Elsewhere it selects a word; `word_chars` lists characters
  that then count as part of one (default boundaries: blanks and
  `` ,│`|:"'()[]{}<> ``), and `word_delimiters` characters that end one
  (they win over `word_chars`; the smart units above stay whole).
- **Word moves at the prompt** (⌥← ⌥→, ⌥⌫, ⌥D): stop at blanks, and also
  at the `word_delimiters` characters (e.g. `"/.-"`: `src/app/main.rs` is
  then four words).
- ⌘C copies the selection when one exists, else the last block's output.
  In a program that takes the mouse and draws its own selection (Claude Code,
  Codex, opencode), ⌘C with no selection of Rift's is the program's: Rift
  copies again what the program last copied (OSC 52, while it is in the
  alternate screen) and sends it ⌘C when it reads modified keys (kitty
  keyboard flags), so what it highlighted is copied even after another app
  took the clipboard. Programs that leave the mouse to Rift (agy) use Rift's
  selection.
- ⌥-drag makes a rectangular (column) selection.
- Typing clears the selection.
- **Mouse reporting** (`mouse_reporting`, on): programs that enable xterm
  mouse tracking (vim, tmux, htop, fzf) receive presses, releases, drags
  (1002), motion (1003) and the wheel, sideways too (buttons 66/67), in SGR (1006), UTF-8 (1005) or legacy
  encoding; ⇧ forces local selection. Focus in/out (1004) is reported when
  the window gains or loses focus.
- Links draw in the accent color, lighter and underlined under the pointer,
  and show a hand and a tooltip with their target; a plain click shows it or
  opens the link (`link_click`), also over a program that tracks the mouse
  (Claude Code, Codex) and on the alternate screen; a drag that starts on a
  link there still reaches the program from that cell (Claude Code selects
  from the link's first letter) and opens nothing. A URL soft-wrapped onto
  the next rows is one link, and so is one the program wrapped itself
  (Claude Code): a row that reaches the right edge (within 4 columns) and an
  indented next row that goes on with the URL's characters. File paths join
  across the same wraps; a carried word with more text after it ends the
  line there, so the next row's words never glue onto a path.
- An existing file path takes a plain click too (`link_click = "open"`, the
  default): it opens with the OS opener (`open` / `xdg-open`), so the system
  picks the app (a folder opens in the file manager, a program is revealed,
  never run); the pointer shows a hand over it, and over a program that
  tracks the mouse the click is Rift's. ⇧ and a drag still select.
- ⌘-click opens URLs, OSC 8 hyperlinks and existing file paths (see ui.md);
  files and folders open where `link_editor` says (default app, the viewer
  pane or an installed editor), and the explorer / review ↗ follow
  `file_editor` (Settings › Files).
  A relative path resolves against the directory the command that printed
  it ran in (the pane's current directory for output outside a block); hint
  mode resolves paths the same way. The line and column printed with a path
  go to the editor (`code --goto f:12:3`, `zed f:12:3`, JetBrains `--line`)
  or the viewer: `f:12:3`, `f(12,3)`, `f(12, 3)`, `f[12, 3]`, `f, line 12,
  column 3`, `File "f", line 12` (Python tracebacks) and `f line 12`.
- Right-click a link or an existing file path in output: *Open link* / *Copy
  URL*, or *Open* / *Copy path* / *Reveal in Finder* (Linux: *Show in file
  manager*), above the block or pane menu.
- A copy, paste or open that fails shows a toast with the reason (in the
  pane, until dismissed); `Copied` appears only when the clipboard took the
  text.
- Click a block header: select the block (again: deselect). A click without a drag on its output also selects it (again: deselect); a drag selects text. Click its chevron: collapse.
- **Copy on select** (`copy_on_select`, on by default): a drag-selection is
  copied to the clipboard as soon as the mouse is released.
- **Mark mode** (⇧⌘M / ⌃⇧M, Windows Terminal): a block cursor on the
  screen's cursor row (or the selected block's first row) moves with the
  arrows or hjkl, w / b, 0 / $, PgUp / PgDn and g / G over the rows the pane
  shows, scrollback included; ⇧ extends a selection, ⏎ or ⌘C copies it and
  leaves, Esc leaves with nothing selected, and any other ⌘ / ⌃ shortcut
  leaves and runs. It works over a program on the
  alternate screen too, and a screen reader hears that it started.
- **Secret masking** (`mask_secrets`, off): tokens, keys and passwords show
  as `••••` (same width) on screen and are masked in every copy (single and
  multi-block, HTML and its plain text, Markdown), Save output / Export
  buffer files, the comparison, the history pane's Results (a secret's
  value finds nothing there), palette history rows, notifications, inbox
  entries and their announcements, saved transcripts and the phone mirror; a click shows one for 5 s, and the block
  menu's *Copy Other* → *Output Unmasked* copies the real text. A display aid, not a
  guarantee: [configuration.md › Secret masking](configuration.md#secret-masking).
- **Scrollbar** (`scrollbar`, `auto`): a 6 px overlay in the pane's right
  padding, its thumb the view over the blocks as drawn (collapsed output and
  filters count as shown); ticks mark prompts (dim), failed commands
  (error), bookmarks (accent) and find matches. Drag the thumb to scroll; a
  click on the track pages. `auto` shows it while the pane scrolls (1.2 s)
  and under the pointer; `always` while there is anything to scroll.

## Editor keys from Warp

- ⌥. (Meta+.) inserts the last word of the previous command, as typed
  (quotes and `\ ` kept); pressed again it replaces it with the last word
  of the command before. ⌥ is Meta where Option is (`option_as_meta` on
  macOS, always elsewhere); otherwise ⌥. types its character.
- ⌃⌥← / ⌃⌥→ move by word parts: `camelCase` and `HTTPServer` humps,
  `snake_case`, `kebab-case` and path segments.
- ⌃U clears the command as before, and puts what it cleared on the
  clipboard.

## Multi-cursor editing

As in Warp: ⌃⇧↑ / ⌃⇧↓ add a caret on the line above or below (same
column, or the line's end), ⌃G selects the word at the cursor and then
adds a caret selecting its next occurrence (after the last caret,
wrapping), and ⌘-click (⌥-click on Linux) adds a caret where you click.
Typing, Backspace, Delete, word and line deletes, ⌘X, the arrows,
Home/End and their Shift selections act at every caret, each edit one undo
step; carets that meet merge. A paste with as many lines as there are
carets gives each caret its line, any other paste goes in whole at each.
Esc, a plain click, undo, history and Enter go back to one caret (Enter
runs the whole command). While there are several carets the completion
menu and the inline suggestion stay away; vim mode keeps one cursor.

## Command inspector

Warp's Command X-Ray. Rest the pointer on a part of the command line for
600 ms (the tooltip delay), or press ⇧⌘I (⌃⇧I) for the part at the
cursor: a card names it — command, subcommand, option, option value,
argument or operator — and says what it does. Options and subcommands come
from the completion specs at their level (`git -p log` is git's `-p`, `git
log -p` log's), an argument says what kind it is (a folder of `cd`, a git
ref), operators say what they do (`&&`, `|`, `>`). A command Rift has no
words for is looked up once with `whatis` off the UI thread (up to 10 s;
"Looking it up in the manual…" until then). The card moves with the
cursor while it is pinned; another key puts it away, and a screen reader
hears it.

## Completions

Sources merged, deduped, capped at 50: **`$PATH` command names** (first word
only, from 1 typed char, max 12 — every executable on the pane shell's `$PATH`), command specs (subcommands and flags with descriptions for common tools — git, cargo, docker, npm and more; `completion_specs.rs`) with argument generators (git refs, branches and remotes; ssh hosts from the ssh config and `known_hosts`; Makefile targets; `package.json` scripts; up to 50 each), filesystem paths (`~/` expanded;
hidden files only when the typed name starts with `.`; max 30), and command
history. A pane whose shell is on another host (or never reported a
directory) gets no path, file-based argument or command-name completions
from this machine (its `$PATH` is not the remote one); ssh hosts and history
still complete, and an SSH profile's pane completes on the remote machine
(see SSH profiles).

**Completions from your shell** (`shell_completions`, on by default;
Settings › Input). For an argument (not the command name, not a
word that looks like a path) Rift also asks your own shell, so tools Rift
has no spec for (`terraform`, `just`, your `_mycmd`) complete as they do on
Tab in the shell, with your plugins and completion functions. One warm
completion shell per shell program runs in the background (`shell/complete.
{zsh,bash,fish}`), started on the first request, reused, and started again
when it died; each request sets its directory:
- **zsh** runs your interactive zsh (rc files, `compinit`, plugins) in a
  `zpty`; a widget reads the directory and the line as data (not as keys,
  so your widgets on printable keys — autopair, magic-space, abbreviations
  — never see them), sets the editor buffer, runs complete-word (Return is
  unbound there) and captures what `compadd` adds, with descriptions (the
  technique of zsh-capture-completion). `compinit` is loaded when your rc
  does not. The `_expand` completer is disabled there: it evaluates the word
  (glob qualifiers such as `*(e:…:)`, substitutions). The server also ends
  on its own when Rift is gone while a completion function hangs.
- **bash** calls the function the command's `complete -F` spec names, with
  `COMP_WORDS` set as on Tab, after bash-completion's loader
  (`__load_completion` / `_comp_load` / `_completion_loader`) when it is
  loaded; word-list (`-W '…'`) and action specs (`-A …`, `-d`, `-f`…) go
  through `compgen`. A builtin with no spec (bash-completion not installed)
  still completes the names bash knows for it: signals (`kill -SIGT`,
  `trap`), variables (`unset`, `export`, `declare`…), aliases, jobs (`fg`,
  `kill`), help topics, `shopt` and `set -o` options, commands (`type`,
  `which`) and builtins (`builtin`, `enable`).
- **fish** runs `complete --do-complete=<line>`.

Its words are merged in as source `shell` and ranked like the rest; a word
Rift's own specs also offer keeps Rift's row. Rift's own candidates show at
once; the shell's join within 300 ms (later answers are dropped), and the
shell runs on its own thread, so a slow or hanging completion function never
delays the menu, editing or the next keystroke's candidates. A request that
misses the budget stops that shell (its process group, so the function's
children too), and a new one starts after a second. The command line is
data: lines holding a control character or a command substitution (`$( )`,
backticks, `<( )`, `>( )`, `=( )`, and in zsh and fish any `( )`: zsh glob
qualifiers and parameter flags run code) are never sent, and each server
passes the line to the shell as a variable or as the editor buffer, never
as code. Completion functions may run commands, as they do
on Tab in the shell itself. Replies are bounded (400 words, 512 bytes each)
and stripped of escape sequences and control characters. Never for a pane on
another host. A directory bash lists without its `/` (`complete -d cd`)
joins Rift's `dir/` row; bash's file-name specs (`-d`, `-o filenames`,
`-o dirnames`, `-A directory`) mark directories with `/`. Off:
`shell_completions = false` (the running shells stop, also when config.toml
turns it off or names another `shell`). The shells, and whatever their
completion functions started, stop when Rift quits.

**Ranking** (Warp's matcher). A word candidate matches the typed word by
prefix, in any case (the word itself too: `git` lists `git` before `gitk`),
else as a subsequence when the word has a letter or digit (its characters in
order, any case — `cko` finds `checkout`, `tfa` `convertformat`; from one
typed character). Candidates sort by that match kind — subsequences by score:
each matched character counts, more at a word start (after `-` `_` `.` `/`
`:` `@` or a space, or at a lower→upper case change), runs gain, gaps cost —
then by source (command names, subcommands, options, generator values,
paths), then by how recently the word appears in the history (the pane's
last 200 lines, then the shell's newest 500), then in the provider's own
order (paths and values by name; git refs branches, remote branches, tags).
The order is deterministic. At most 45 word candidates are kept, so the
history lines (at most 5) always fit in the 50. The menu orders its rows as
Warp does: the word exactly as typed, then exactly in another case, then the
prefix matches in that order, then the subsequence matches by score; the
matched characters show bold (the prefix, or each character of a
subsequence).

**Caching.** Providers run on every keystroke, so what they read is cached
and checked, not re-read: directory listings (16 kept; entry types from the
directory entry, only symlinks are `stat`ed), git refs per repository
(`HEAD`, `packed-refs` and every directory under `refs/`), git remotes
(`.git/config`), ssh hosts (`~/.ssh/config`, every file it `Include`s and
each directory an `Include` glob lists, `known_hosts`), Makefile targets and
`package.json` scripts (32 lists kept). Each request compares the
modification time, size and inode of those paths (one `stat` each) and reads
again when any changed, so a new branch, file or target shows on the next
keystroke. A value read within 2 seconds of one of its paths' modification
time is never reused (a second change in the same timestamp tick could hide).
The `$PATH` scan is cached per `$PATH` value (4 kept): a new value (the
shell probe, or the pane's own `$PATH` its hooks report after `rift-use` or
an `export PATH=…`) is scanned at once; otherwise its directories' stamps
are checked at most every 2 seconds and a changed directory rescans.

Path completions are inserted backslash-escaped as one shell word (valid in
bash, zsh and fish; a leading `~/` stays unescaped so it still expands), and
a token typed with backslashes or quotes (`My\ Dir/`, `"My Dir/`) still
completes. Names containing control characters are not offered. A command
name shaped like an assignment (`name=value`) gets its `=` escaped too, so the
shell runs the file instead of setting a variable; reserved-word names
(`time`, `[[`) stay bare, as the shell's keyword is what they usually mean.

Completion works on the whole word around the cursor, wherever the cursor
sits in it (like zsh without `complete_in_word`): accepting replaces that
word, including a closing quote or the rest of the word right of the cursor,
and leaves the following arguments untouched (`cat "./hel"` and
`cat ./hel|lo.txt --other` both become `cat ./hello.txt …`).

A typed word is read by shell rules: unquoted, a backslash escapes any
character; inside `"…"` it escapes only `$`, `` ` ``, `"`, `\` and newline and is
otherwise literal (`"./a\b"` completes `a\b.txt`, not `ab.txt`); inside `'…'`
everything is literal.

Providers run on a background thread, never on the UI thread. Tab, ⌃Space or
⌃→ pressed while an answer is still in flight is applied once, when it
arrives, and only if the pane, buffer and cursor are unchanged; Escape cancels the
request, so a late answer cannot reopen the menu. If that thread cannot start
or has died, completion pauses (no menu or ghost text; editing is unaffected)
and the first edit after 5 seconds starts a new one.

History matches drive the ghost text: whole-buffer prefix matches, max 5,
one per command. First comes what usually follows the pane's previous
command (Warp's next-command history): the last command the pane finished
from the command line in this run (a restored block never counts) is looked
up in Rift's command history — its 25 newest runs with the same command
line, directory and exit code — and the command each was followed by in its
own shell session; those starting with the typed text, most frequent first
(ties: the newer), at most 5. So in a project where every new shell runs
`cd project1`, then `bash scripts/db.sh backup`, then `… restore`,
typing `bash scripts/db.sh` after `cd project1` suggests the backup,
not the newer restore. Then Rift's own command history, ranked by
directory: commands run in the pane's directory, then in the same git
repository (its working tree; outside a repository only the directory
counts), then anywhere, newest first within each, so `pnpm de` in a project
where `pnpm dev` ran suggests that even when another project ran
`pnpm dev:web` later. Then the pane's own history (last 200), then the
imported shell history (newest 3000), which has no directories. A pane on
another machine (ssh) has no local directory and skips Rift's history. A
request shares the pane's history with the editor instead of copying it.
History lines that name a missing path are left out (Warp's autosuggestion
validation): in `cat`, `cd`, `ls`, `python` and `python3` (the commands
whose path argument must already exist) the first path argument must exist
in the pane's directory (a directory for `cd`), and the script of a script
runner (`bash`, `sh`, `zsh`, `fish`, `node`, `ruby`, `perl`, `source`, `.`:
its first argument that is not an option) must be a file there, so
`cat gone.txt` and `bash scripts/gone.sh` are skipped and the next match is
suggested. Commands without that spec, options the spec does not know, code
given inline (`bash -c`, `sh -s`, `node -e`, `ruby -e`, `perl -e`), words
with a variable, glob or `~user`, a remote `host:path` and redirections
count as valid; a pane on another machine checks nothing, and the checks stop
after 150 ms (the rest count as valid).

**Ghost text** shows the top suggestion after the cursor: the best history
line, else the rest of the first candidate going on from the word as typed.
At the end of the command line (Warp) → , ⌃F, ⌃E, ⌘→ and End take all of
it, ⌥→ one word, ⌃⌥→ one subword (camelCase, `_`, `-` parts), ⌃→ one word
wherever the cursor is; a partial accept leaves the rest as the ghost, and
typing what it shows shrinks it. Elsewhere on the line those keys only move.
Esc clears it (and closes the menu). In vim mode the ghost text (and its
chips) goes on after Normal's block cursor on the last character, where
Normal's `l` and `$` take all of it, `w` and `e` one word; Insert's Esc keeps it
(Normal mode starts), Normal's Esc clears it.

**The accept-key chip** (`autosuggestion_hint`, on by default; Warp's
keybinding hint) follows the ghost text and names the key that takes it all:
→, Tab (`tab_behavior = "autosuggestion"`), ⇧→ or the `accept_autosuggestion`
binding. Hover says *Change keybinding*; a click opens a menu of →, Tab, ⇧→
and Custom…, the current one checked (↑ ↓ ⏎ or a click pick, Esc closes).
→ is the default (Tab completes, no binding); Tab sets `tab_behavior =
"autosuggestion"`; ⇧→ binds `accept_autosuggestion = "shift+right"` (with no
ghost text to take, ⇧→ still extends the selection); each writes config.toml
like a Settings change. Custom… opens Settings › Keyboard Shortcuts filtered to
`accept_autosuggestion`. → always takes the ghost text at the end of the
line, whichever is picked.

**Ignoring a suggestion** (`autosuggestion_ignore_button`, off by default;
Warp's ignore button): a ✕ after the ghost text (*Ignore this suggestion*)
ignores the whole suggested command line — exactly that line, from every
source: what usually follows the previous command, Rift's history, the pane's
and the shell's history, and the first completion candidate. The next
suggestion takes its place at once. Ignored lines are not offered by the ↑
history menu or the phone's history rows either. Running an ignored line
suggests it again (Warp), as does the palette's *Clear Ignored Suggestions*
(`clear_ignored_suggestions`). They are kept in `ignored-suggestions.json` in
the data directory, bounded, private and merged across Rift processes like
`history.json` (configuration.md, File locations). A scripted run reads and
writes it only with `RIFT_SCRIPT_RECORD_IGNORED=1` under its own
`XDG_DATA_HOME`; otherwise its ignores last for the run.

**Rift's command history** survives restarts: every command a local pane
runs from the command line is recorded when it finishes, with its
directory, that directory's repository, the finish time, the exit code and
its shell session (a new id for every shell a pane starts, and its place in
it), in `history.json` in the data directory (configuration.md, File locations).
Not recorded: a command typed with a leading space (the shells'
`HIST_IGNORE_SPACE` / `ignorespace` convention), one run over ssh (its
directory is on the other host), one the secret patterns match (the user's
`secret_patterns` while `mask_secrets` is on, else the built-in ones), and
command text a program printed with OSC 133 rather than the editor
submitting it. It keeps the newest 10,000 commands within 2 MiB of command
and directory text (a single command or directory over 4 KiB is not kept);
the file is written atomically, readable by the user only, and merged with
what other Rift processes wrote (they take turns through a lock file). A
file that is corrupt, too large or of another version is not read, and the
next write moves it aside to `history.json.bad` rather than replacing it. A
scripted run (`--script`) reads it only with `RIFT_SCRIPT_HISTORY=1` and
writes it only with `RIFT_SCRIPT_RECORD_HISTORY=1` under its own
`XDG_DATA_HOME`.

**Tab** (Warp's default, `tab_behavior = "completions"`) completes the word
at the cursor on a line with text, one caret and no selection; it never
takes the ghost text there. One candidate starting with the word as typed
(or, with none such, one in another case) is inserted with no menu; several
insert their common prefix when it is longer than the word and open the
menu; otherwise the menu opens with the first row selected; no candidate:
nothing. In the open menu, Tab inserts the common prefix of the rows
matching as typed when it is longer than the word (one such row left: the
menu closes), else selects the next row; ⇧Tab the previous (both wrap); ↑ / ↓
move; ⏎ or a click accepts the selected row; Esc closes it. Typing with the
menu open narrows its rows to the word; it closes when none matches, when the
cursor moves before the word, or when the line no longer starts with what it
was opened on. An accepted completion that ends the command line gets a space
after it, unless it ends in `/` (a path goes on) or `=` (a value follows). A
selection keeps Tab as it was (the ghost text goes on the end).
`tab_behavior = "autosuggestion"`: Tab takes one word of the ghost text, or a path
part up to and including its `/` (→ takes the whole of it), and with none completes as above; ⌃Space then opens the completions.

The completion panel (the menu) lists the word candidates only — history
lines drive the ghost text, ↑ and ⌃R list them — under a header naming it
with its count.

**As you type** (`completions_open_while_typing = true`, off by default; it
was `completions_menu`, still read): the menu opens on a typed edit (typing
or deleting) with the cursor at the end of a line of two characters or more,
and follows every edit while open; ⏎ accepts the selected row unless the
word already is it (a trailing `/` aside), then runs the line; accepting adds
no space.

**History pane** (⌃R): this window's finished commands and Rift's command
history (exit status, directory, finish time), ranked like the ghost text
(the active pane's directory, then its repository, then anywhere; newest
first within each), then the pane's typed history and the shell's history
file, one row per command; the command line filters it, ⌃R cycles the scope
(this pane, all shells, failed, results), ⏎ runs, ⇥ edits first, ⌘⏎ runs in
a new split; Esc, or ↓ past the last row, closes it. After a restart it
lists the previous sessions' commands with their directories.

**Results** (the history pane's fourth scope): past runs found by their
command *or output*, across every window's open panes (restored blocks
included) and, while `save_transcripts` is on, the saved transcripts no open
pane shows. Each run is its own row — the same command run twice, or on two
hosts or branches, stays apart — with its status, host (`local`, the ssh
host's name, `remote host` when the name was not recorded, `unknown host`
when the shell reported no directory), branch when recorded, directory and
age (`date unknown` when not recorded). Query words filter:
`is:failed` / `is:ok`, `since:today` / `since:7d`, `dir:<text>`,
`host:<name>` (`local`, `remote`, `unknown`), `branch:<name>`; the rest is
the text searched (any case). Below the rows the selected run's output shows
around the first matching line, the match marked; previewing runs nothing and
never connects anywhere. ⇥ puts the command on this pane's command line,
⏎ reruns it here (the pane's own directory and host, under the usual prompt
rules), a click selects, a double-click edits. The search runs on a worker
thread, bounded (32 MiB of text read, 1 MiB per block, 200 results; the
pane says when it stopped at the bound); a newer query replaces an older one's
answer. There is no index: output that left the scrollback, or was never
saved, is shown as unavailable, saved transcripts are not read while
`save_transcripts` is off, and restored blocks are not searched then either;
"Clear saved block transcripts" removes them from search at once (and they
are not saved again). Imported shell history has no output and stays in the
other scopes (with no time or folder on its rows).

**Shell widgets** (Warp): where your shell config binds ⌃R, ⌃T or ⌥C to a
widget of its own (fzf, atuin, fzf.fish: a zsh user widget, a bash
`bind -x` or macro, a fish user binding in the current mode), that key in
the command line runs it instead. Rift hands the command line and cursor to
the shell, the widget's interface draws below the prompt and takes the keys,
and the line it leaves comes back into the command line, not run; a
cancelled widget leaves the line and cursor as they were. A widget that runs
a command itself (fzf's ⌥C `cd`, atuin's `enter_accept`; in fish a binding
that queues `commandline -f execute`) runs it as a block, and the command
line keeps what it held. While a widget runs, the rich input composer does
not open (⌃⇧G does nothing); in an open composer ⌃R, ⌃T and ⌥C are never
handed to the shell. Each prompt reports the bound keys, so an unbound key
keeps Rift's behaviour (⌃R the history pane). ⌥C counts only where Option is
Meta (`option_as_meta`; elsewhere Alt always is). Needs Rift's shell
integration (bash 4.3 or newer); a line over 4 KiB keeps Rift's behaviour.
`shell_widgets = "rift"` always uses Rift's own.

`autosuggestions = false` turns the ghost text off.

## Appearance

- **App icon** (`app_icon`, Settings › Appearance): Default, Light, Mono,
  Ocean, Ember, Forest or Neon — the "Prompt" icon in other colours. macOS
  shows it in the Dock at once and, through the Dock tile plugin in
  `Rift.app`, while Rift is not running (the app's own `.icns` and Finder
  icon stay the default: rewriting a signed bundle's icon breaks its
  signature). On Linux it is the window icon; docks keep the installed
  hicolor icon.
- **Themes**: fifteen builtins (`graphite` and `paper`, the defaults, written
  as four colours and ANSI with every other token derived; `dark-default`, `light-default`,
  `catppuccin-mocha`, `tokyo-night`, `catppuccin-latte`, `dracula`,
  `gruvbox-dark`, `gruvbox-light`, `monokai`, `nord`, `one-dark`,
  `solarized-dark`, `solarized-light`) plus user themes in
  `~/.config/rift/themes/` as Rift TOML **or Warp YAML** — a Warp theme
  file works unchanged, gradient `background` / `accent` included (drawn as a
  vertical or horizontal two-stop gradient behind the panes and on the
  active tab's edge); Rift derives its full token set from Warp's base
  colors. A user file named like a builtin replaces it.
- **Theme picker** (`theme_picker`, palette *Theme Picker…*):
  the selected theme applies live, nothing saved; ⏎ keeps it, Esc reverts.
- **OS theme sync** (`sync_os_theme`): follow the system appearance —
  `theme` while dark, `theme_light` while light — switching live when the OS
  does. Settings › Appearance offers it as *Match Mac | Light | Dark*; a new
  install starts with *Match Mac*.
- **Display options** (macOS): *Reduce Transparency* makes the window opaque
  and *Increase Contrast* lifts text and borders, at once when they change
  ([configuration.md › Light and dark](configuration.md#light-and-dark)).
- **Window opacity** (`window_opacity`, 1–100 %, default 50 % with a 20 px
  blur), as Warp draws it: below
  100 % the tab bar, side panels, gutter and panes lose their own fills and
  share one window ground — Warp's `surface_2` (bg + 10 % fg) at the opacity
  with `bg` at the opacity over it, so 50 % covers 75 %. Overlays, modals,
  text and non-default cell colours stay opaque. With a theme background
  image the image is drawn at the opacity and veiled by `bg` at
  `(1 − image opacity) × opacity`. The window keeps its macOS shadow.
- **Opacity steps**: `opacity_increase`, `opacity_decrease` (±5 %) and
  `opacity_reset` (back to 50 %) change `window_opacity` and save it
  (palette *Increase / Decrease / Reset Window Opacity*; no default keys).
  With `wheel_zoom`, ⌘⇧ + wheel (Ctrl+⇧ + wheel on Linux) steps it too.
- **Window blur** (`window_blur`, 1–64 px, macOS): blurs what is behind a
  translucent window (Warp's private `CGSSetWindowBackgroundBlurRadius`);
  1 is effectively none.
- **Background image**: a theme's `background_image` (path + opacity) is drawn
  under every layer; relative paths resolve against the themes directory.
- **Font family** (`font_family`): the embedded Hack (default) or
  JetBrains Mono, or any installed monospace family; an unavailable name logs a
  warning and falls back to JetBrains Mono. Settings → Appearance lists the
  families whose regular face has outline glyphs of one width (Monaco
  included, bitmap-only faces left out), each previewed in itself.
- **Text and cursor**: `font_size` 8–28, `line_height` 1.0–2.2 (default
  19/13, about 1.46: 19 px lines at 13 px), `window_padding` 0–40 px, `scrollback` 0–1,000,000 lines (default
  10,000); out-of-range values are clamped. `ligatures` (on) turns font
  ligatures on, `cursor_style` (block, bar, underline, hollow,
  double_underline), `cursor_hollow_unfocused` and `cursor_blink` set the
  cursor. Terminal output also takes `font_weight` / `bold_font_weight`,
  `font_features` (OpenType tags such as `ss01`, `zero`, `-calt`),
  `minimum_contrast` (text lifted to a WCAG ratio against its cell),
  `bold_is_bright` and `ambiguous_width` (`wide`: East Asian Ambiguous
  characters take two cells; set per pane from the next output on).
- **Padding per side**: `window_padding` is the left and right padding of
  a pane alone in its tab; `window_padding_left`, `_right`, `_top` and
  `_bottom` (0–40 px) set one side each (unset: `window_padding`, 14 at the
  top, 8 under a full-screen program's last row; the command editor sits on
  the bottom edge). Split panes keep their own 8 px. With
  `alt_screen_padding = false` a full-screen program (alternate screen:
  vim, htop, less) gets no padding at all, in split panes too.
- **Wheel zoom** (`wheel_zoom`, off): ⌘ + wheel (Ctrl + wheel on Linux)
  makes the font a size bigger or smaller per notch (a trackpad: per 40 px)
  and saves it, like ⌘= / ⌘-; ⇧ added steps the window opacity instead.
  Off, those wheels scroll as before.
- **Settings tab** (⌘,): a tab beside the shells, not an overlay; a sidebar
  search finds a setting on any page, a changed setting shows a dot and a
  reset button, selects open a list.

## Notifications & bell

- **Command alerts**: an alert fires when the command's pane is out of view
  (another tab, a hidden pane, or the window unfocused). While Rift is
  focused it is a toast (`notifications.toasts`) in the focused window, also
  for a pane in another, background window; otherwise a desktop
  notification; `notifications.enabled` is the master switch and a sound
  plays when `play_sound` is on. A failed command alerts when
  `notifications.command_failed` is on, whatever its duration; a command that
  ran at least `notify_threshold_secs` (default 10, `notify_on_completion`)
  alerts whatever its exit. Both are set in Settings → Notifications (*A long
  command finishes*, *Long command threshold*).
- **Desktop notifications**: title = who and what (`✓ Finished in 1m12s`,
  `✕ Failed · exit 101 after 2m04s`, `Claude Code · needs your approval`,
  `Codex · task done`, `Password requested`), subtitle = `tab — ~/folder ·
  branch`, body = the command (a failure adds its last output line) or the
  program's message. On macOS Rift.app posts them itself (UserNotifications):
  Rift's icon, banners from one pane stack together, a click brings Rift
  forward on that pane, and a failed command's banner has *Rerun* (only at
  the shell's prompt; a sample from *Try it* never runs). macOS asks for
  permission the first time; Settings › Notifications shows it, with
  *Allow…* or *Open System Settings*. A build that is not an app bundle
  (`cargo run`) falls back to `osascript` (Script Editor's icon); Linux uses
  `notify-send --icon=rift`; Windows shows a toast through Windows PowerShell
  (its own app name) and plays wav sounds (default: `%SystemRoot%\Media`).
- **Toasts**: at most 2 show at once, for `toast_secs` (default 8, clamped
  2–60).
- **Bell** (`bell`): `visual` (120 ms full-window flash), `audible`
  (`afplay` / `paplay` / `canberra-gtk-play`), `both`, or `none`. A bell in a
  background tab also gives it the new-output status.
- **Dock bounce / urgency** (`request_attention`, off): a bell, or an alert
  for a pane out of view, while no Rift window has keyboard focus bounces
  the Dock icon once (macOS) or sets the window's urgency hint (Linux; the
  taskbar or window manager shows it). A focused window is never
  interrupted.
- `RIFT_NO_NOTIFY=1` suppresses both.

## Tabs, panes, session

- Tabs: create, close, reorder (⌃⇧←/→ or drag: the tab lifts and follows the
  pointer; Esc puts it back), select by number (⌘1–9, ⌘9 = last; hold ⌘
  alone for 300 ms and each tab shows its number in the ×'s place), reopen
  closed (⇧⌘T restores the tab's cwd, its name, colour, pin and group (while the group still has tabs) and its place in the strip, with a fresh shell; stack of 10).
- Tab titles and status: a tab is named for its focused pane's folder
  (`parent/name` when two tabs share the folder name, `src · 2` for a
  second tab on the same folder), or the name it was
  given; the program's own title is its tooltip's. It shows one status, the
  most urgent of its panes (needs you › failed › working › done › new
  output), as a ring or dashed when it is another pane's; `tab_style`
  (Settings › Appearance › Tabs › *Tab style*, picture cards) draws it as a
  dot, an underline, or a second line in words. The tooltip card lists
  every pane's path and state.
- Memory and CPU: the tab card, *Tabs by Memory* (command palette) and the
  phone show what a pane's shell and every program started from it use.
  Memory is the figure Activity Monitor shows on macOS, resident less shared
  memory on Linux, and private memory on Windows. CPU is a percent of one
  core, so a program on several cores reads above 100%. Nothing is measured
  while none of the three is open; an open one looks every 2 s. A pane that
  runs `ssh` or a WSL shell is not measured: its programs run elsewhere.
- Tab settings (Settings › Appearance › Tabs): ⌘T and + open the new tab at
  the end or right after the active tab (`new_tab_placement`); the × shows
  on the hovered tab, always, or never (`tab_close_button`);
  `tab_bar_with_one_tab = false` hides the lone tab (and the vertical rail)
  until a second tab opens.
- Toolbar (Warp's configurable toolbar; `toolbar_left` / `toolbar_right`):
  the file explorer, code review, AI limits, notifications, command palette
  and Settings buttons go left of the tabs, at the strip's right end, or off.
  *Edit toolbar* arranges them (right-click a toolbar button or the empty
  strip → *Rearrange toolbar items*, or Settings › Appearance › Toolbar
  buttons): drag between the Left and Right buckets, click a hidden one to
  add it at the right end, × or drag out to hide one, Tab / ← → / Delete
  by keyboard; Save writes the config. A button that came in a later version
  joins a toolbar you arranged before one time (AI limits: in front of
  Changes; Settings on Windows: at the right end); once you remove it, it
  stays away. Settings is on by default on Windows, which has no menu bar;
  elsewhere it and the command palette start hidden.
- ⌃Tab order (`tab_switch_order`): the strip's order (default), or `mru`:
  the tabs last used first, per window, with a *Recent tabs* switcher while
  ⌃ is held (release switches, Esc cancels; a quick ⌃Tab toggles the two
  most recent tabs); it skips tabs folded in a collapsed group.
- Tab menu (right-click): *Rename…* (inline), *Duplicate*, *Pin*, *Add to
  Group*, *Move to* (a new window, window N), *Color* (six named, or
  *Custom Color…*: any `#rrggbb`), *Close*, *Close Other Tabs*. The menu bar's
  Tab menu has the same and *Synchronize Inputs*. `cycle_tab_color` steps the active
  tab through none → red … cyan; `[[tab_color_rules]]` colour a tab by its
  directory while it has no colour of its own
  ([configuration.md › Tab colours](configuration.md#tab-colours)).
- **Windows** (⌘N, File › New Window): every window runs in the one Rift
  process (it shares the GPU device, fonts, config, workers, the control
  socket and the session file), opens in about 12 ms, and costs about
  9 MiB (`docs/performance.md`). Its first tab starts where a new tab of the
  window it came from would (`working_directory`), and it opens offset from
  that window. Each window has its own tabs, panes, overlays and focus;
  menu commands, the global hotkey and the control API act on the window
  that last had focus. Closing a window (its close button, ⇧⌘W, or its last
  tab) ends its shells and leaves the others open, after the running-job
  warning (`confirm_close_running`) names its running commands; closing the
  last window quits, and ⌘Q quits every window ("Quit Rift?"; closing the
  last tab or pane asks "Close the last tab and quit?").
- **Window size and launch mode**: a window opened without a saved frame
  (first launch, `restore_session = false`) is `window_width` ×
  `window_height` (at least 320 × 200). Left at the defaults (1180 × 760),
  the window is 89% of its screen wide and 60% high, centred on it; ⌘N
  takes the size of the window it came from. `launch_mode` opens every new
  window `maximized` or `fullscreen` (`default`: as its saved frame says).
- **Always on top** (`always_on_top`, off): new windows float above other
  apps' windows; *Toggle Always on Top* (`toggle_always_on_top`, Window ›
  Keep Window on Top) switches the current window, until the setting
  itself changes.
- **Named windows**: *Rename Window* (`rename_window`, Window › Rename
  Window…) names the current window in the palette (prefilled with its
  name; nothing typed clears it). The name is its title (the Window menu,
  Mission Control, the taskbar; secrets masked while `mask_secrets` is on)
  and is saved with the session; a quit clears it with the tabs. The
  drop-down hotkey window has no title: both actions say so in a toast
  there.
- **Resize**: `resize_overlay` (off) shows the grid's columns × rows in the
  window's centre while it is resized, for a second after the last change;
  `snap_to_cells` (off) makes a window resize by whole cells (macOS, X11;
  Wayland has no resize steps).
- **Move tabs and panes between windows** (Warp, Windows Terminal): drag a
  tab out of its strip or rail and release it over another window (it lands
  at the slot under the pointer on that window's strip, else last) or
  outside every window (a new window opens there); the tab menu's *Move to*
  (*New Window*, *Window N: …*) and the pane menu's *More* → *Move to New
  Window* do the same. The shells keep running with their scrollback,
  blocks, pane ids and command-line drafts (selections clear); the
  destination window takes focus, and notifications from a moved pane come
  forward in its new window. A window whose last tab leaves closes without
  ending a shell. The drop-down hotkey window gives and takes tabs: one
  moved in drops it down; when its last tab leaves it hides and gets a fresh
  tab, as when the hotkey first creates it. The last ordinary window's last
  tab does not move into the drop-down window. The session file saves the
  new layout, and a relaunch restores it (the drop-down window is not saved).
  A window's only tab does not move to a new window of its own.
- **New tabs start in** (`working_directory`): `previous` (the active pane's
  directory, default), `home`, or a path (`~` expands; a missing directory
  falls back to home). `confirm_close_running` (on) asks before closing a
  pane, tab or window with a running job; the dialog lists each running
  process with its agent badge.
- A fresh session shows a welcome list (split, palette, history, explorer,
  settings, with their shortcuts) until its first command or background
  output; clearing blocks does not bring it back, a shell reattached after a
  restart or update never shows it, and it never covers text the pane shows
  (a shell's startup output).
- A full-screen program that keeps running across an update (Claude Code, vim)
  comes back full-screen: the session service holds only a pane's last 8 MiB
  of output, which a long-running program fills with redraws, so the window
  saves the terminal's modes (alternate screen, mouse reporting, bracketed
  paste, keyboard protocol) and the shell's screen under the program before
  the restart, restores them before the replay when the replay starts inside
  the program's run, and makes the program draw its screen once more. It also
  saves the program's screen as shown and how much output it had read: the
  pane comes back at that size with that picture, and the replay goes on
  from that point, so a program that repaints only what changes and ignores
  being told the same size twice (an agent's renderer) comes back whole,
  not as its last changes on an empty screen.
- Panes: split right/down, directional focus (⌥⌘arrows), keyboard resize
  (⌃⌘arrows), drag resize, zoom toggle (⇧⌘⏎), close (⌃⇧W/⌘W or the title
  bar's × — last pane closes the tab, last tab exits).
- Pane settings (Settings › Appearance › Panes): unfocused split panes can
  wash lighter (`dim_inactive_panes`, off by default; strength
  `inactive_pane_dim`, 10 % by default); with `focus_follows_mouse` the pane under the pointer (the file
  viewer's too) takes focus as the pointer moves, without a click, while no
  menu, dialog, drag or notifications popover is open.
- Pane sizes follow Warp's pane group: each split holds its panes in a row
  (or column) with a weight each. Splitting along the row adds an equal-weight
  pane to it (⌘D twice: three thirds); splitting across it halves the pane.
  A closed pane's space goes to all its siblings in proportion. ⌃⌘arrows move
  the divider beside the focused pane (after it; before it for the last one)
  10 px that way; dragging a divider trades space between the two panes beside
  it only. Neither leaves a pane under 50 px. A window resize keeps every
  pane's share. Double-clicking a divider gives that row equal shares again;
  `equalize_panes` (palette: *Equalize Pane Sizes*, View menu) does it for the
  whole tab. Saved sessions keep the shares; sessions saved by older versions
  (nested two-pane splits) restore with the same sizes.
- Pane title bars (split tabs): split, ⋮ and × on the focused or hovered
  pane; drag one to move the pane beside another pane (on the side under the
  pointer), swap it with one (the middle third), into another tab (hold to
  open it and place the pane among its panes), or out into a new tab; the
  shell keeps running and keeps its scrollback. The pane menu adds *Maximize
  Pane* and, under *More*, *Move to New Tab* and *Move to New Window*.
- **Synchronized inputs** (⌥⌘I, tab context menu or Window menu): typing and
  submitting in one pane of a split tab goes to the other panes of that tab;
  the tab shows a sync marker while it is on. Input only reaches panes in the
  same mode: raw keys and pastes go to the panes running a program, each
  encoded for that pane's own cursor-key, kitty keyboard and bracketed-paste
  modes; a command submitted from the editor runs only in the panes at a
  prompt, and a toast counts the panes it skipped. A multi-line paste asks
  first if any recipient lacks bracketed paste. A read-only sibling is left
  out.
- **Read-only panes** (pane menu *Make Read-Only* / *Allow Input*, palette
  "Toggle read-only pane", `toggle_read_only`, no default chord): the pane
  refuses typing (editor and raw mode, the rich-input composer), pastes,
  dropped files, a synchronized sibling's input, *Send to Agent…*,
  `ctl send-text` and a paired phone's input (`pane is read-only`), with a
  brief "Pane is read-only" toast. Recalling commands from blocks or the
  history palette also preserves the locked draft;
  moving the caret, selecting blocks (including ⇧↑ / ⇧↓), scrolling
  (the wheel as arrow keys on the alternate screen) and mouse reporting still
  work. Its title bar and tab show a lock; it is kept in the session file.
- **Kept panes and restart** (`close_on_exit`): `always` (default) closes a
  pane when its program exits; `never` keeps it with its last output and a
  bar "Process exited with code N — Restart ⏎ · Close ⌘W"; `graceful` keeps
  it only after a non-zero exit (or a signal: 128 + its number). Enter or
  Restart starts the same launch again in place (profile, program,
  arguments, directory; the same pane id, layout, pane theme and read-only
  state; in the
  session service with durable sessions). *Restart pane* (pane menu,
  palette, `restart_pane`) also restarts a live pane, asking first while a
  job runs in it.
- **Pinned tabs** (tab menu *Pin* / *Unpin*, palette, `pin_tab`):
  pinned tabs move first, compact (their mark only in the strip, one line in
  the rail's *Pinned* section) and leave any group; ⌘W, × or *Close* on
  a pinned tab asks first while a command runs in it. Dragging reorders within the pinned tabs, the
  others, or one group.
- **Tab groups** (Warp): ⌘-click tabs to pick them (⇧-click picks a range)
  and choose *Add to Group* › *New Group from Picked Tabs* (*New Group* for
  one) in the tab menu: a
  group named "Group N" in the next tab color. Its header (a pill before its
  tabs in the strip, a row in the rail) folds and opens the group on click,
  renames it on double-click (Enter keeps, Esc drops), and right-click offers
  Collapse/Expand, Rename, Ungroup and Close Group (which warns about
  running commands as closing tabs does). The active tab is never folded
  away: selecting a tab of a folded group opens it, and folding the active
  tab's group moves to the nearest tab outside it. ⌘1–⌘9, ⌃Tab and ⌃⇧Tab
  count only the tabs shown. A new tab opened from a grouped tab (⌘T, a
  profile, *Duplicate*) joins its group; a tab moved to another window
  leaves its group (a pinned tab stays pinned). Pins and groups (name,
  color, folded) are kept in the session file (version 6).
- **Session restore**: every window's tab layout, cwds and frame persisted
  atomically to `~/.local/share/rift/session.toml` on every structural
  change; reopened on launch when `restore_session = true`, each window
  where it was. The first window stays where older versions read it (they
  reopen it alone); version 4 adds the others (`docs/configuration.md`).
  With `durable_sessions`, every window's shells run in the session service.
- **Saved block output** (`save_transcripts`, off by default): each pane's
  finished blocks (command, exit code, duration, directory, output — newest
  200 blocks / 1 MiB) are written 0600 to `transcripts/<id>.json` when a
  command finishes and on every session save. A relaunch replays them as
  ordinary blocks marked **restored** above the new shell; the processes are
  not running. Replay is text only (escape sequences stripped). Turning the
  setting off, closing the pane, or "Clear saved block transcripts" deletes
  the files; nothing is redacted, so keep it off where output holds secrets.
  Each block also keeps when it finished, its branch and its ssh host's name
  (older files without them still load: those are unknown), which the
  history pane's Results scope searches.
  Loading also enforces the 200-block / 1 MiB decoded text budget (including
  commands and directories), with 16 KiB per command/directory and a bounded
  JSON read. Oversized or malformed saved transcripts are ignored.
- **Vertical tabs** (`tab_layout = "vertical"`, Settings → Appearance, or
  "Toggle vertical tabs"): a 220px rail lists every tab with its icon,
  title, directory and git branch, pane count, sync state, status and
  color; click selects, × closes, dragging a row up or down reorders. When
  the tabs do not fit, the active one stays visible and `+N above` /
  `+N more` lines stand in for the rest, marked with the most urgent status
  among them. A search field at its top (click, or ⇧⌘F `focus_rail_search`)
  filters the rows by title, directory, branch, the command a pane runs or
  last ran, and coding agent (Esc clears it, Enter opens the first match,
  in an empty field only lets go; "No tabs match" when nothing does; with
  `mask_secrets` on, rows and the search see secrets masked). The panes view
  (`toggle_rail_panes`, in the palette) adds a row per pane under each split
  tab; a click focuses that pane. The fold button at the rail's top
  (`toggle_rail_fold`) folds it to a column of tab tiles (colour, status,
  the title as a tooltip) and » opens it again. Rows show their repository's uncommitted `+added
  −removed` lines (the git chip's numbers, untracked files counted as added)
  and the branch's pull request number from the PR chip; the rail starts no
  git work of its own.
- **Agent tabs** (Warp's vertical-tab agent badges): a tab running Claude
  Code, Codex, OpenCode, Gemini CLI or Antigravity (recognized from the command line, or
  from the agent's own notification) shows its state as the tab's status:
  working, needs you (it asked for permission or input and nothing was
  typed since; pulses unless Reduce motion is on), done (exit 0, or at its
  own prompt) and failed (non-zero exit). Done and failed stay until the
  pane is viewed. No brand mark: the tooltip names the agent (`Claude Code —
  waiting for you`), and the screen reader hears the status and the agent.
- **Worktree identity**: a pane inside a linked git worktree shows
  `<worktree dir> · <branch>` (rail subtitle, strip tooltip); the main
  checkout keeps `directory · branch`. Identity is the repository's common
  git directory plus the worktree path, so a branch switch updates the
  label without changing the pane. Remote panes are never inspected locally.
- **New Worktree Tab…** (palette, `new_worktree_tab`, unbound): asks for a
  branch name (suggests the first free `wt-<n>`), runs `git worktree add -b
  <branch> <repo-parent>/<repo>.worktrees/<branch> HEAD` (an argument list,
  no shell, `GIT_TERMINAL_PROMPT=0`, off the UI thread) from the active
  pane's checkout, then opens a tab there. A failure (branch exists, path
  exists, not a repository, invalid name) toasts git's message; a branch git
  created before refusing is deleted again, and anything that could not be
  cleaned up is named in the toast.
- **Session switcher** (⇧⌘O): one fuzzy list of tabs, panes of split tabs
  (directory and running job), the other windows' tabs (`title — window N`;
  focusing one raises that window), tabs of other Rift processes (their
  control sockets), detached session-service shells, and the 40 newest
  finished blocks of this window; Enter jumps there (a block is selected and
  scrolled into view). Other processes and detached shells load in the
  background; the list remains usable while an unresponsive one times out.
- **Hint mode** (⇧⌘H): every visible URL, existing file path and block
  header gets a letter label; typing it opens the link/path or selects the
  block, ⇧ + letter copies it (a block copies its output). Esc cancels.
  Past 26 hints every label is two letters.
- **Send output to a command** (block menu, palette): the block's output is
  previewed, then written to a private temporary file and run as
  `( command ) < file` (fish: `begin; …; end < file`) in the pane. The output
  is never interpolated into the command line. This requires a local,
  writable shell prompt; a running program, remote prompt, closed or
  read-only pane refuses it before any temporary output is written.

## Subshells

Warp's "Warpify subshells". A command that starts an interactive shell
Rift's hooks do not reach — `docker`/`podman` `run`/`exec` ending in `bash`,
`zsh` or `fish`, `poetry shell`, `pipenv shell`, `aws-vault exec`, `flox
activate` (Warp's list), plus your own `subshell_commands` (regular
expressions) — shows a bar at the bottom of its pane 0.8 s after it starts:
*Use Rift's blocks and editor in this subshell?* with **Enable** (⌘⏎;
⌃⇧⏎ on Linux), **Don't ask again** (adds the command to
`subshell_denylist`) and ✕. Enable types one line into that shell: Rift's
bash or zsh hooks (fish's when a word of the command is `fish`) as base64,
decoded with `base64 -d` and evaluated once (a leading space keeps it out
of a history that ignores such lines; one line, because macOS drops typed
input queued between the lines of a multi-line one). The
command's own block then folds (it holds the echo of that line), the
subshell's prompt gets the editor, its commands get blocks with exit codes,
and `exit` returns to the outer shell's prompt. Other shells (`sh`, `dash`)
are left as they are. Plain `bash` and `zsh` typed at a Rift prompt need no
offer: they load the hooks themselves (below), and fish 4 marks its own
prompts. Settings › Input › *Offer Rift in subshells* (`subshell_offer`)
turns the bar off.

## Rich input (composer over a running program)

Warp's "rich input for CLI agents". While a program owns the keys (a
command runs, or a full-screen program is on the alternate screen: Claude
Code, Codex, vim, less), ⌃⇧G / ⌘E (`rich_input`, also in the palette) opens
the **composer**: Rift's command editor docked at the bottom of that pane,
headed *Compose for* and the agent's name (Claude Code, Codex, OpenCode,
Gemini CLI) or the command line. The program keeps running and drawing
above it; its newest rows move up out from under the composer (render only:
the program keeps its size, so it never redraws for it) and its cursor
hides. The composer is the command editor: multi-line, mouse selection,
undo, multi-cursor, vim mode when `vim_mode` is on (Esc leaves Insert first;
in Normal it closes), pasted and dropped files type their paths (Claude
Code and Codex attach an image from its path), an image-only clipboard
reaches the program as an empty paste (they read the image themselves).
Nothing of the shell's applies: no completions, history search, syntax
colors or corrections; ↑ / ↓ recall what was sent from this pane.

- **Send**: ⏎ (⇧⏎ / ⌥⏎ insert a newline); with `rich_input_submit =
  "cmd_enter"`, ⌘⏎ sends and ⏎ inserts a newline. The text goes to that
  pane's program only (never to synchronized panes) as one bracketed paste
  when the program enabled bracketed paste (an embedded end marker is
  removed), else as typed, then Enter (CR). The composer then closes and the
  keys go back to the program. An empty composer sends nothing.
- **Esc** closes it and keeps the draft for that pane; ⌃⇧G again restores
  it. ⌃C clears the draft.
- **The program ends** (its block finishes) or **the pane closes** while
  the composer is open, or while a draft for it waits: nothing is sent
  anywhere; the composer closes and a toast offers the draft with **Copy**
  (it stays until dismissed). A draft never carries over to the pane's next
  program.
- At a shell prompt the action does nothing: the command editor is already
  there.
- **Auto-open** (`rich_input_auto`, Settings › Input): over a coding agent
  (its command names one, as for notifications) that waits for input: its
  own "waiting for your input" notification, or one second of quiet after
  output while its title does not say it is working. Esc suppresses it until
  the agent asks again (its notification), works again (its title), or
  produces new output while you typed nothing into it (the echo of your own
  typing never reopens it).
- `dump` shows `composer=<open|closed> draft_len=N` per pane; the
  accessibility tree names the editor *Compose for …* while it is open.

## Notifications (attention center)

The inbox button in the top bar (or ⇧⌘A) opens a popover listing, newest
first: commands that finished while their pane was out of view or the window
unfocused, every failed command, programs' notification requests (OSC 9,
OSC 777 `notify`, OSC 99), coding-agent notifications, password prompts in
background panes, and bells from background panes — each with the agent,
the pane's git branch at the time, the title, a status line and its age.
Chips filter to all, unread or errors. A click or ⏎ jumps to the pane and
selects the block. The list keeps the newest 200.

- **Read state**: an entry is unread until you open it, look at its pane, or
  press `Mark All as Read`. A command that succeeds faster than the
  long-command threshold (`notify_threshold_secs`) is listed without counting
  as unread (no dot, not under *Unread*, no dot on the inbox button):
  nothing to come back to; its tab still shows it as done until you look. Unread entries put an accent dot on the inbox
  button and a kind-colored dot on their tab.
- **Alerts** (Settings → Notifications, `[notifications]`): for a pane out
  of view, an enabled event also raises a toast (Rift focused) or a desktop
  notification (Rift in the background), and plays its sound. Events: long
  command finished, command failed, agent task completed, needs attention,
  password prompt, AI limit at 90%. Toasts show over the Settings tab too (only the open
  inbox hides them). A card reads as its desktop banner: the result as the
  title ("✕ Failed · exit 1 after 8s"), the command or message · the tab
  below. Settings › Notifications › *Try it* raises a sample of every kind
  (command, agent, password, program, Rift's update card) as a card or a
  desktop notification, plus the Dock bounce and progress and both status
  toasts. Notices nobody just caused (Rift did not quit normally, tabs your
  phone opened while Rift was closed, the session service dropping input
  or output) are Rift's own cards, never status toasts.
- **Coding agents**: Claude Code, Codex, OpenCode, Gemini CLI and
  Antigravity (`agy`) are recognized from the running command; their notifications show the agent's
  badge (the Claude mark for Claude Code). No standard says a program is
  busy, so an agent or a full-screen program works (its tab spins) only on a
  signal that holds now, the strongest first: its Rift plugin (working from
  a prompt or tool to the turn's stop); OSC 9;4 progress (normal or
  indeterminate); its title (`✳ …`, `◇ …` mean idle at once; `◐ ◓ ◑ ◒`, a
  braille frame or `✦` mean working, but only while the screen moves);
  an agent still loading (its command started, nothing drawn yet: its
  prompt always shows something) works; any other title of an agent that
  titles its state is idle; else, for a
  program with no such signal, the screen alone. The screen moves when
  output not caused by your input arrived in the last 2 s (output within
  300 ms of a key is its echo, and a key ends the run before it). On its
  own it is work only after 250 ms of changes (one redraw, a program
  opening, is not) and until 30 s on end (then a live display: htop, a
  clock); Antigravity, which never titles its state, works for as long as
  its screen animates. No
  signal, no mark: Codex's bare project name, OpenCode's `OC | …`, vim or
  htop left open show no spinner. While an agent sits at its prompt its
  block shows the muted `❯`, not the spinner. A plain command spins while
  it runs. ⌃C at an empty prompt makes no block, even under another
  integration that marks it as a command (iTerm2's bare `133;C`, then
  `D;130`). The wording sorts notifications into waiting (permission, approval,
  input), error, or task completed. Words match whole (`incomplete` is not
  `complete`); an explicit request (`needs your permission`) wins, then
  error words (`permission denied`, `failed`) beat a bare `permission`, and
  a negated word of any kind does not count (`no errors`, `0 errors`,
  `This is not an error`, `Not done yet`, `No approval needed`).
  Setup per agent:
  [configuration](configuration.md#notifications--bell).
- **Password prompts**: a running command in a background pane whose cursor
  line ends like `Password:` or `Enter passphrase for key …:` raises one
  alert per command.

### AI limits

The gauge button and Settings › AI limits show how much of each AI plan is
used: Claude, ChatGPT, OpenCode and Antigravity, with several accounts of
each of the first three.

- **Source**: Rift asks the tools themselves, every 5 minutes and when the
  panel opens: Claude Code, Codex and Antigravity (`agy`) on this computer,
  and OpenCode's server with your API key. A question costs nothing of the
  plan. An older Claude Code that does not know the question says that it is
  too old.
- **Accounts**: *Use current sign-in* follows the account the tool is signed
  in to. *Sign in…* adds another one in a folder of its own, so the tool's
  own sign-in stays as it is.
- **Pacing**: a limit used at an even rate ends at its reset. The mark shows
  where even use would be now; a limit that ends sooner at the present rate
  says when.
- **90% alert**: one alert for each limit until it resets, also with several
  windows and after a restart. It comes as a toast or a desktop notification
  with the *Needs attention* sound, and lands in the inbox; a click opens the
  panel. `notify_ai_limit` turns it off on this computer. A paired phone has
  its own switch and gets the alert either way.
- **Privacy**: Rift reads no tokens of the tools. An OpenCode key is kept in
  a file only you can read, after OpenCode accepted it, and in no log.

### Agent plugins

Rift's plugins for Claude Code and Codex (`integrations/`) report exactly
what the agent does, instead of Rift guessing from its title and screen.
Each hook sends one OSC 777 notification titled `rift://cli-agent` whose
body is a JSON object: `v`, `agent` (`claude` / `codex`), `event`,
`session_id`, `cwd`, `project`, and per event the prompt (`query`, 200
characters), the last answer (`response`, 200), `tool_name`, a permission
`summary` ("Wants to run Bash: ls -la") and `error`. Claude Code 2.1.141 and
later get it as the hook's `terminalSequence` output; otherwise the hook
writes it to `/dev/tty`, or, when the agent runs it without a controlling
terminal (Codex), to the terminal of the agent process, if it is yours. Outside Rift (`TERM_PROGRAM` is not `rift`), in
Rift before 0.46 (`TERM_PROGRAM_VERSION`; older versions show the message
raw), or without `jq`, the hooks do nothing.

Install in a shell (not inside the agent):

```sh
claude plugin marketplace add botjaeger/rift
claude plugin install rift@rift

codex plugin marketplace add botjaeger/rift
codex plugin add rift@rift
```

Codex asks you to review and trust the plugin's hooks (`/hooks`) before they
run. Without the plugin, a Claude Code or Codex session in the pane in view
that has run 10 s without a plugin message shows one toast with these
commands (*Copy*), once ever (`agent-plugin-hint` in the data directory).

| Event | Hook | Rift |
|---|---|---|
| `session_start` | SessionStart | at its prompt (the title tells the rest); no alert |
| `prompt_submit`, `tool_complete` | UserPromptSubmit, PostToolUse | the tab spins (working) until the turn's stop or the agent's title is back at its prompt, whichever comes first (a title still spinning after the stop does not count); no alert |
| `permission_request` | PermissionRequest | waiting; "Claude Code · needs your approval", the summary below |
| `agent_needs_input` | Notification (Claude Code) | waiting; "… · needs your input" |
| `idle_prompt` | Notification (Claude Code) | nothing: a minute at its prompt asks nothing |
| `stop` | Stop | done; "… · task done", the answer below |
| `stop_failure` | StopFailure (Claude Code) | error; "… · error", the error below |
| `session_end` | SessionEnd (Claude Code) | the agent quit: its state and open request are cleared; no alert |

Alerts follow the standard: nothing while the pane is on screen, a card
while Rift is in front, a desktop banner otherwise; every one but working
goes to the inbox. The reported state wins over the screen's guess while the
agent's command runs (a later prompt or stop answers an open request); once
it exits, its exit status decides. In a pane without shell integration (no
block to watch) a reported working state holds until the stop or
`session_end`. Codex has no session-end hook: a Codex quit mid-turn in such a
pane keeps showing working. Codex has no idle event, so its idle state
stays Rift's guess. In a pane whose plugin has spoken, the agent's own
notifications (OSC 9, 777 and 99) are dropped as duplicates.

**Notify me when done**: Claude Code's `/rift-notify` (or a prompt such as
"tell me when it's done", in either agent) flags the session (the flag lives in `$TMPDIR/rift-cli-agent-<uid>/`, used only when that folder is yours, is taken by one stop only, and is cleared when the session starts or resumes); its next stop
also alerts your phone, as *Notify me* does for a command (see
[remote access](remote-access.md)).

**A shell's start on a phone**: Rift tells paired phones whether a pane's shell
starts, is ready or ended before its first prompt, from the prompt marks of the
shell integration. A phone's command for a shell that starts waits for that
prompt ([remote access](remote-access.md)). The Mac's own behavior, also
`close_on_exit`, stays the same.

**Data for a phone's view** (Rift 0.49 and later): each hook also sends the
event itself, shortened to what a view shows, for the
[views of a coding agent](remote-protocol.md#views-of-a-coding-agent-feature-views).
It is an OSC 777 notification titled `rift://agent-view` with the body
`<id>;<n>/<m>;<part>`: part `n` of `m` of the event's JSON, each under 4 KiB,
an event 64 KiB at most. The plugin sends it only when `TERM_PROGRAM_VERSION`
is 0.49 or later, because an older Rift shows it as a notification. Rift adds
what the hooks do not say (the messages of a resumed session, Codex's text)
from the agent's session file, only from its own folder
(`~/.claude/projects`, `~/.codex/sessions`, or below `CLAUDE_CONFIG_DIR` /
`CODEX_HOME`).

The message is pane output: Rift reads at most 8 KiB (the OSC parser keeps
4 KiB), cuts every field to 200 characters without control characters,
only shows it and never acts on it. A body under the title that is not such
a message is a plain notification; an unknown event or agent is ignored.

## File explorer and code review

⇧⌘E opens the file explorer: the active pane's project (git working tree,
else its directory) as a lazily expanded tree with ignored files hidden
(dotfiles too with Settings › Files › Show hidden files off) and
git status colors. A folder that cannot be read shows the error (e.g.
`Permission denied`); one with more than 2,000 entries shows the first
2,000 in display order, then a `Show 2000 more entries` row (click, or
arrows then ⏎) that adds the next 2,000 in the same order, so every entry is
reachable (a folder is read no further than 100,000 entries, ignored ones
included; past that a notice says so). A file opens in a read-only viewer pane (or the editor `file_editor` names), the leftmost column of the tab
(line numbers, keyword/string/comment highlighting, 4 MB limit, binary
detection, ⌘F finds in the file, ⌘A selects every line and ⌘C copies the
selected lines or, with none, the whole file, as does the header's copy
button and ⋮ › Copy Contents; CSV and TSV files open as a table, with a
Table | Raw switch: the header row pinned, records numbered and striped,
columns as wide as their widest cell up to 48 characters, numbers aligned
right, quoted fields with commas and line breaks read as one cell, a `;`
delimiter when the first line has semicolons and no commas; Markdown
opens rendered, with a Rendered | Raw switch, `sh` / `bash` / `zsh` / `fish` / `console` code blocks with a
Run… button that asks first and runs the block's text in the tab's terminal
pane, only at a prompt and never in a read-only one, and
`mermaid` blocks as labelled source); ⌥-click inserts its path into the
command line; right-click a row for Copy Path, Copy Relative Path, New
File… and Reveal in Finder. A block that printed a Markdown file (`cat
README.md`) offers *Open in Viewer* in its menu. Preview reads and
highlighting run in the background. Only regular files are accepted, and
the byte limit is enforced during reading, including when a file grows.
config.toml opened from Settings is the one file the pane edits: Save
(⌘S, shut while lint finds an error) / Dismiss, lint marks 150 ms after
typing stops, a Reload / Keep mine bar when the file changes under unsaved
edits, and a Save / Discard / Cancel question before they are lost
([ui.md › config.toml editor](ui.md#configtoml-editor)).

⇧⌘G opens code review: staged and unstaged changes (untracked included) as
file cards of hunks: line numbers, syntax colors, the changed characters of
an edited line highlighted, and "N unmodified lines" bands that open the
unchanged lines between hunks. Panel and cards are opaque; long lines scroll
sideways per file (trackpad, ⇧ + wheel). Stage, unstage or revert a whole
file from its header, or one hunk from the toolbar a hovered line shows (which
also copies the hunk as a unified diff); ⤢ maximizes the panel over the panes
with a file list on the right, Esc restores it. Revert asks first and only discards unstaged work. Hunk actions re-diff,
match the hunk by its line ranges and content, and apply that same checked
diff, so a stale panel never applies the wrong hunk. A hunk cut by the
4,000-line limit offers only file actions. The model loads on a background
thread and reloads when a command finishes; writes run in order on a
background writer thread. Details in [ui.md](ui.md).

The header's base chip picks what the review compares against:
**Uncommitted** (the default: staged and unstaged changes), **Branch:
<default>** (what `origin/HEAD` points at, else `main` / `master`, else
`origin/main` / `origin/master`) or any local or remote branch from a
filterable list. Against a branch the diff runs from `merge-base(branch,
HEAD)` to the working tree, so the branch's commits and the uncommitted work
show together; a strip under the header reads `vs <branch> (merge-base
<sha>)`, and stage, unstage and revert are hidden (`s` / `u` / `r` say why:
reverting against a branch would discard committed work). The choice is kept
per repository until Rift quits.

The commit bar at the panel's foot commits the staged changes: a message
field (Enter adds a line, ⌘⏎ commits), **Commit** (off with the reason when
nothing is staged, the message is empty or the panel compares against a
branch) and **Push**. Both run `git` (so your hooks, credential helpers and
ssh config apply) with an argument array, never a shell string, without a
terminal (`GIT_TERMINAL_PROMPT=0`, ssh in batch mode unless you set your own
ssh command) and off the UI thread with a spinner. A failing hook's output
shows in an error toast. Push sends the current branch to its upstream branch
of the same name; with none it runs `push --set-upstream` to the only remote or
`origin`. An upstream with another name (a branch made with `git checkout -b
feat origin/main`) is refused, like `push.default=simple`: `Upstream is
origin/main, not feat: push from a terminal or set the upstream`. A branch with
no commits yet says `No commits yet: commit first`. It never forces: a
rejected push (non-fast-forward) shows git's refusal; one that needs a password
or passphrase fails with a note that prompts are not supported. A commit or
push that runs past 120 s is stopped together with every process it started
(hooks included). A result whose window closed meanwhile is dropped.

**Send to Agent…** pastes code into another pane — a coding agent's, usually
(Warp's "send to CLI agent"): a review hunk (`a`, or right-click a hunk or
line), a review file's hunks (right-click its header) or the file viewer's
selected lines (click a line, ⇧-click or ⇧↑ ⇧↓ to extend; `a` or ⋮ › Send to
agent…; without a selection, the top line on screen — on a rendered Markdown
page, which maps to no source line, a toast asks to switch to Raw). The text is
`path:start-end` (relative to the target pane's directory when the file is
under it) and a fenced block tagged with the file's language (a hunk keeps its
` ` / `+` / `-` marks), with no Enter after it. A hunk or file the diff line
cap cut names its last kept line and says `(truncated)` after the range. A
picker lists panes running a known agent (Claude Code, Codex, OpenCode, Gemini
CLI) first, then every other pane, across windows, each with its window, tab
(and pane number when the tab is split), title and directory; from the review
panel, the pane that was active is marked `(this pane)`. A shell waiting at
Rift's command editor gets the text in its editor, as a paste would (nothing
runs). Otherwise Enter pastes it bracketed when the target turned bracketed
paste on; a target without it would run each line, so Rift asks first, and
the paste goes to that pane only (not its synchronized siblings). A target
that closed meanwhile gets nothing (error toast).

## SSH profiles

Palette → "SSH: <name>" opens a tab titled after the profile that runs the
system `ssh` (so your ssh config, agent, `known_hosts` checking and prompts
all apply). Profiles are `[[ssh_profiles]]` in config.toml plus every concrete
`Host` of `~/.ssh/config` (and its `Include`s); trailing comments are ignored
and aliases containing `=` are preserved.

The profile's `ssh` shares its connection: Rift adds `-o ControlMaster=auto
-o ControlPath=<data dir>/ssh/%C -o ControlPersist=60` (the directory is
created mode 0700; a path too long for a socket name connects without
sharing). When the profile's args or your ssh config already set a
`ControlPath` (`ssh -G` reports one) or `ControlMaster`, Rift adds nothing
and uses yours.

"Install Rift shell integration on <name>" asks first, then runs an
installer over ssh in a new tab: it writes `~/.local/share/rift/rift.{bash,
zsh,fish}` and the completion servers `complete.{bash,zsh,fish}` on the host
and adds one line ending `# rift-shell-integration`
to `~/.bashrc` and `~/.zshrc` (plus `~/.config/fish/conf.d/rift.fish`). The
hooks load only when `LC_TERMINAL=Rift` arrives with the session: Rift sets
it and passes `-o SendEnv=LC_TERMINAL`, and most servers `AcceptEnv LC_*`.
After reconnecting, remote commands become blocks with the owned editor,
exit codes and the remote directory; images and tmux work over ssh as
locally. Without the hooks (or the env), ssh is an ordinary raw terminal.
The block of the `ssh` command itself ends when the remote prompt starts.
Rift tells a remote directory from a local one by the host the hooks report
(OSC 7 `file://host/path`; empty, `localhost` and this machine's name are
local). While a pane's directory is on another host, nothing reads this
machine's disk for it, and the git, pull request and compose chips clear
instead of describing a local directory with the same path.

**Instant typing echo** (`typing_echo`, `automatic`). Keys that go straight
to a program on another computer (a shell without Rift's hooks, `psql`, vim's
insert mode) show at once, before the answer (the crate `rift-echo`, the
method of Mosh). Rift guesses plain characters, Backspace, ← and → on the
cursor's row, and draws the guess over the row: it never enters the
terminal's text, so copies, blocks, transcripts and the phone hold only what
the program printed.

- A guess shows only after the program echoed a letter on that row. Enter,
  Tab, any other key, a paste and a new row start again without that trust.
  A password prompt echoes nothing, so what is typed there never shows; a
  field that shows `*` or `•` earns no trust either.
- `automatic` guesses under `ssh`, `autossh`, `sshpass`, `slogin`, `telnet`,
  `kubectl`, `aws` and `gcloud`, once the echo takes longer than 30 ms and
  until it takes less than 20 ms. `always` guesses in every program, `off` in
  none. mosh guesses by itself.
- The answer replaces the guess. A guess without an answer is underlined
  after 250 ms (or twice the usual delay) and goes away after 5 s; a wrong
  one goes 30 ms after the screen contradicts it.
- Left to the program: the last column and the wrap, and a line recalled with
  ↑. Where a program hides the cursor and draws its own as one inverse cell,
  that cell is the cursor.

**Remote completions.** A pane on another host completes on that host over
the shared connection of the newest `ssh` command submitted from Rift's
editor (an SSH profile or one typed there; with
`shell_completions` on): one `ssh -S <socket> -o BatchMode=yes` exec per
request, no new login, about 10–35 ms. It lists the directory being completed
(in the remote directory), the remote `$PATH` commands (once per host,
listed again after 10 minutes), git refs where a spec wants them, and the
remote shell's own completions through `rift-complete`, a function the
installed hooks define (it runs the same completion server on the host).
Answers are cached per host: a cached one shows at once while a refresh
runs; otherwise a request waits 400 ms and a later answer fills the cache.
The request travels on the exec's stdin and the command is a fixed script,
so nothing typed is put into a command; remote output is read up to 1 MiB,
5000 lines per section and 512 bytes per line, with escape sequences and
control characters stripped (file names are listed with `ls -q`). Only the
options that pick the destination (`-p -l -F -J -i -S -4 -6` and the `Port`,
`User`, `HostName`, `ControlPath`, `ProxyJump`, `IdentityFile`, `SendEnv`
`-o` keys) are reused from the `ssh` command; a request whose master is gone
fails at once (`ProxyCommand=false`) instead of logging in again. A command
read back from the screen (a remote program can print one with OSC 133
markers) is used only when no editor command is there (a session replayed
after a restart), and keeps only `-p -l -4 -6` and the `Port`, `User`,
`HostName` keys with plain values and a plain `[user@]host`: never a config
file, control socket, jump host or identity. The target is read again only
when the pane's blocks change. An `ssh` typed by hand without a live shared
connection (no `ControlPath` of its own) stays local-only (history, ssh
hosts, spec options), with the menu row "Remote completions need an SSH
profile" after real candidates (alone it opens no menu). Opening an SSH
profile opens its tab at once; `ssh -G` (which can take seconds with
`Match exec`) runs off the UI thread and the command follows at the tab's
first prompt.

## Accessibility

Rift draws every surface itself, so it publishes an AccessKit tree
(`crates/rift-terminal/src/a11y.rs`) to VoiceOver, Orca and other screen readers:

- **Tabs** as a tab list (selected state; activating one switches tabs).
- **Panes** as groups labelled with their directory and running job, each
  holding a list of the newest 50 **command blocks** (label = command, description =
  succeeded/failed with exit code and duration, value = output, last 4000
  characters), the visible **terminal** text, and the owned **command
  editor** as a text field.
- **Panels**: the file explorer and code review, with their buttons; the
  explorer's notices (an unreadable folder, a cut listing) are its text.
- **Overlays**: the palette (query field, result options, selection), find
  bar (query and match count), block filter (its own label, query and
  keep/clear instructions), settings (pages, switches with their state,
  buttons and choices with their current values), block menu, and the
  confirm dialogs.
- **Announcements**: a polite live region says "`command` succeeded/failed …"
  when a command finishes in the visible tab.
- **Actions**: Click on a node clicks its on-screen rect through the normal
  mouse routing, so it behaves exactly like the pointer. Only Click
  activates; Focus is not advertised, so moving the screen reader's focus
  never presses anything.

The tree is only built while an assistive technology is attached and is
pushed only when it changes. The script driver's `dump` prints it.

## Global hotkey

`global_hotkey` is empty (off) by default; `global_hotkey = "alt+space"`
registers a system-wide shortcut (macOS; Windows; X11 on Linux): from any app it brings Rift forward, and when Rift is already the
focused app it hides it (bringing forward the window that last had focus).
Scripted runs never register one.

**Drop-down hotkey window.** With `hotkey_window = true` (Settings ›
General › Hotkey window) the hotkey instead toggles a dedicated window,
Warp's hotkey window:

- The first press creates it with one tab (where a new tab would start).
  It drops onto the screen that has the mouse pointer (Linux: the screen of
  the focused Rift window), or the one `hotkey_window_screen` names
  (`primary`, or `1`, `2`… with 1 the primary; one that is not connected
  falls back to the pointer's). It hangs from that screen's
  `hotkey_window_edge` (`top`, the default, `bottom`, `left` or `right`;
  macOS: inside the menu bar and Dock), is `hotkey_window_height` percent of
  the screen deep (its height at the top or bottom, its width at the sides;
  20–100, default 40) and `hotkey_window_width` percent long along the edge,
  centred (20–100, default 100). A change to any of these (a connected
  numbered screen too) moves a shown window at once. It has no title bar or
  window buttons; the tab bar stays.
- It floats above other apps' windows. On macOS it appears on every Space
  and over full-screen apps (floating level; joins all Spaces, full-screen
  auxiliary, stationary in Mission Control) and slides in from its edge and
  back out over 150 ms, appearing at once when Reduce motion is on. On Linux (X11)
  it is an always-on-top window that appears at once; Wayland has no
  global hotkey.
- The hotkey hides it again when it is shown and focused (and focuses it
  when it is shown but another app is in front). On macOS hiding hands focus
  back to the app that was in front before it dropped down. With
  `hotkey_window_hide_on_blur` (default on) it also hides when it loses
  keyboard focus. Hidden, its shells keep running; the next press shows the
  same tabs.
- It is not saved in the session file: a relaunch or update does not bring
  its tabs back, and quitting ends its shells. An update's restart ends its
  shells too (durable ones included), so none run on unreachable in the
  session service. Closing its last tab closes it; the next press makes a
  new one. Ordinary windows are unaffected.
- It does not keep Rift open: closing the last ordinary window (⇧⌘W, the
  close button, ⌘W on its last tab) quits even while it exists, so that
  close asks first like ⌘Q does: about commands running in any window,
  the drop-down's included, about connected phones, and during an update
  it waits for the install. A phone closing the last ordinary window's
  last tab leaves a fresh tab, as with one window.
- Bringing one of its panes forward while it is hidden (`ctl focus --pane`,
  the session switcher, a notification or its inbox entry) drops it down
  first, so typing never lands in an invisible window. The session switcher
  lists its tabs as "… — hotkey window", and `ctl status`/`list` add
  `"windows": [{"window": N, "kind": "dropdown"}]` (absent while every
  window is ordinary).
- Turning `hotkey_window` off closes it (its shells end) when no command
  runs in it. With a command running it stays and drops down, so the
  command stays in view; it no longer hides on a focus loss, and closes
  like any window (⇧⌘W, or its last tab). The hotkey shows and hides the
  whole app again.
- The script driver's `hotkey` step runs the same toggle; `dump` lists the
  window as `kind=dropdown shown=… frame=[x, y, w, h] screen=[…]`.

## Deferred (by decision, not gaps)

Warp Drive / cloud / teams.
