# Rift for phones: design reference

The phone app has its own look, the Rift Paper design system
(user decision 2026-12-17; the canvas "Rift screens"). Nothing here applies to
the desktop, and nothing in the desktop's
[DESIGN.md](../DESIGN.md) applies to the phone but the app icon.

- **Faces.** Geist for the interface, JetBrains Mono for what the computer
  says: output, commands, paths, branches, addresses, keys. Never a serif.
- **Sizes** (`src/ui/scale.ts`, `typeScale`): 28/34 a page's title; 16/22
  names, labels and fields; 14/20 everything else; mono 13/19. Mono 12 only
  on thumbnails and the count badge. No other size.
- **Corners** (`radius`): 4 inside a control (the switch's thumb), 6 the
  switch, a text button, a thumbnail; 8 every filled control and a sheet's top; 12 a
  menu of tiles. Only a count badge and a status dot are round.
- **Spacing** (`space`): 4, 8, 12, 20 (a page's margin), 28 (between sections).
- **Grounds.** Page, sheet (menus too), control fill: three flat steps. One
  hairline separates; no gradient, coloured stripe, ring or outline. Only what floats
  over the page has a shadow: a menu, a sheet, the toast, a row being dragged.
- **Lists** run from edge to edge: rows at least 52 pt. Settings and sheet rows
  have no line between them; 28 pt of space and a caption set a group apart,
  and the page header's hairline shows only while scrolled (user decision
  2026-12-17). Rows of content (Tabs, Claude's options) keep a hairline. A
  dropped row stays in its new place while the computer answers; it goes back
  only when the move fails.
- **Hold a tab** (Home, the grid, *Tabs*): the page dims under the tab's last
  lines and a menu: *Open*, *Split Pane*, *Move Up*, *Move Down*, then apart and
  in red *Close Tab*. What cannot be done now is dimmed, never left out. The same
  menu everywhere (`src/ui/TabMenu.tsx`). In the grid the tile is the preview:
  it stays in its place, lit, with the menu under or over it at its outer edge,
  and the moves are *Move Earlier* and *Move Later*.
- **Undo** (`src/ui/UndoClose.tsx`): a close shows at once, with *Undo* in a line
  over the foot for 5 s. Only a running command asks first.
- **Text size:** every page follows the system's text to 200%; from 160% a row
  puts its value under its label (`useStacked`). The key row and a pane's top bar
  stop at 135%. A wrapped row gives its child a `width`, not `flex: 1`, which
  keeps it on one line.
- **Accessibility:** with *Bold Text* every face is one weight heavier, with
  *Increase Contrast* the hairlines and the muted text are stronger
  (`paletteOf`).
- **Words:** buttons and menu items in title case (*Close Tab*,
  *Try Again*); settings rows, captions and sentences in sentence case.
- **Selected text:** on iPhone the system's own menu, light or dark as the
  theme; on Android a bar in the message box's place.
- **Refresh:** a pull on a list of tabs shows the system's own control, in the
  accent, also on an empty list and on an offline computer. It ends when the
  computer answered or failed, 5 s at the latest. No button and no words; a
  screen reader has *Refresh tabs* on the title.
- **What's new:** by kind, each under its icon: New (a spark, accent),
  Improved (an arrow up, success), Fixed (a bug, muted).
- **Switch:** a 44 × 28 track with a square 22 pt thumb that slides 16 pt;
  filled with the accent when on, an outline when off.
- **Chosen:** a check in the accent at the row's end, never a radio ring.
- **Buttons:** 44 pt (36 small), corner 8. One primary (the filled accent) on
  a screen. Red words only for what ends something. Amber only means waiting, and in
AI limits a limit that is nearly reached or runs out before it resets.
- **Icons:** the app's own drawn set (`src/ui/icons.data.ts`, a 24 grid, 1.5
  strokes). A tab shows its program's own logo (Claude Code, Codex,
  OpenCode), the prompt for a shell, a window for anything else.
- **Sheets:** title and ✕ over a hairline. The backdrop fades in place; only
  the sheet slides. A confirmation has no ✕: its Cancel closes it.
- **Terminal:** dark in both themes, on its own ground. Output shorter than
  the view sits at its bottom. Shell output wraps to the view at 11 pt times
  the zoom, after a space where it can; a rule is cut, not wrapped. A table
  does not wrap: it moves sideways in its block, with 28 pt fades at the edges
  that have more. A block with a line wider than the view has a wrap switch at
  its header's end, 10 pt after the time: 28 × 19, corner 4, the icon in the
  dim colour, or the box filled with it while the lines wrap. The header of a
  block taller than the view stays at the top while its rows scroll. A block
  whose command left the history keeps its header until its last row is gone.
- **Instant typing:** a letter shown before the computer answers has the look of
  the letter left of the cursor, so the answer changes nothing on screen. A late
  one has a 1 px underline in its own colour until the answer comes. No mark, no
  spinner, no setting.
- **Shell line:** under a shell's output, on the terminal's ground, in its face,
  size and colours: a ring and *Starting zsh…*, then the prompt (the folder in
  the terminal's blue, the branch and `❯` in its green, a cursor block). Empty
  while a command runs, at the same height. The prompt follows the terminal's
  zoom only, not the system's text size; the words follow both.
- **Key panel:** as tall as the keyboard it replaces. On a phone on its side it
  is never taller than the room under the header, the message box and the key
  row, less 40 pt for the terminal; its keys scroll, its foot row stays.
- **Agent view:** a coding agent's pane shows the agent's text at the phone's
  width, on the terminal's ground, in the terminal's face and colours. It is
  terminal text: no chat bubbles, cards or avatars. The header, key row, message box
  and question card are the same as on any pane, with no "In use" note.
  The first row under the tiles of the "…" menu is *Screen* in the agent view and
  *Agent View* on the agent's own screen, with the terminal icon. It is there only
  for a coding agent on a computer that has views. The change shows no empty
  screen and no spinner: the last picture stays until the new one has text.
- **Contrast:** every text pair at least 4.5:1 in every theme
  (`test/contrast.test.ts`). Every control at least 44 pt to the touch.

Colours (`src/themes.phone.ts`), with Dark the default:

| Token | Dark | Light |
|---|---|---|
| Page | `#1c1b18` | `#f6f3ec` |
| Sheet, menu | `#262420` | `#fcfbf7` |
| Control fill | `#35322b` | `#eae4d7` |
| Hairline | `#3f3b33` | `#d6cfc0` |
| Text | `#ede8dc` | `#1c1b18` |
| Muted text | `#afa99b` | `#5c584f` |
| Accent | `#8db8dc` | `#1e4b6e` |
| On the accent | `#14202b` | `#fcfbf7` |
| Success | `#8cc79b` | `#1e6641` |
| Waiting | `#e3b566` | `#8a4b08` |
| Error | `#f08a80` | `#9e2a2b` |
| Terminal ground | `#0d0c0a` | `#1c1b18` |

The app still wears any desktop theme chosen in *Appearance*; its colours
then come from that theme's tokens (`src/ui/palette.ts`).
