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
  2026-12-17). Rows of content (Tabs, Claude's options) keep a hairline.
- **What's new:** by kind, each under its icon: New (a spark, accent),
  Improved (an arrow up, success), Fixed (a bug, muted).
- **Switch:** a 44 × 28 track with a square 22 pt thumb that slides 16 pt;
  filled with the accent when on, an outline when off.
- **Chosen:** a check in the accent at the row's end, never a radio ring.
- **Buttons:** 44 pt (36 small), corner 8. One primary (the filled accent) on
  a screen. Red words only for what ends something. Amber only means waiting.
- **Icons:** the app's own drawn set (`src/ui/icons.data.ts`, a 24 grid, 1.5
  strokes). A tab shows its program's own logo (Claude Code, Codex,
  OpenCode), the prompt for a shell, a window for anything else.
- **Sheets:** title and ✕ over a hairline. The backdrop fades in place; only
  the sheet slides. A confirmation has no ✕: its Cancel closes it.
- **Terminal:** dark in both themes, on its own ground. Output shorter than
  the view sits at its bottom.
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
