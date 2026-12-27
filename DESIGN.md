# Rift design reference

The rules for anything Rift draws. The source of truth is the Claude Design
project `b819116d-9d1b-4daa-a29d-edc798d62544` (`Runway.dc.html`, the screens,
and `Runway Design Spec.dc.html`, the tokens and metrics). Fetch it with the
DesignSync tool when a value is not listed here. Never invent a color, size,
radius or duration: take it from the spec, the theme tokens, or an existing
constant.

The default look is the cards design (user decision 2026-11-30, built
2026-12-05; the canvas "Rift redesign: cards"): it supersedes Runway's
chrome where they differ, and `layout = "classic"` keeps the Runway look
(see [Cards layout](#cards-layout)).

The phone app has its own look: [mobile-next/DESIGN.md](mobile-next/DESIGN.md).

## Principles

- **Content first.** Terminal output is the product. Chrome is quiet: one
  hairline, muted labels, color only where it carries state.
- **State lives in the gutter and the status column.** A block's result is
  its gutter mark (`❯` green, `✕` red, a spinner while it runs) and the
  status at its row's right end (`exit 1 · 26ms`, `^C 130 · 1.74s`; a
  success shows only its time). Failed and interrupted blocks get a faint
  red wash; the selected block is lifted (no label, user decision
  2026-12-13).
- **No side stripes, no selection rings.** A selected row, tab, block or
  choice is the `selected` fill (radius 4) with bright text, in every
  view and both layouts (owner ruling 2026-12-11). The only ring is
  keyboard focus (1 px accent, 2 px outside the control).
- **Everything is reachable by keyboard** and has a palette entry. The mouse
  is a shortcut, never the only path.
- **One look across themes.** Views read colors from the active `Theme`, so a
  user theme (TOML or Warp YAML) restyles every surface.
- **Accessible by construction.** Every interactive surface has an AccessKit
  node with a name, role and state (`crates/rift-terminal/src/a11y.rs`).

## Color tokens

Every rendered color resolves from a theme token (`rift_core::Theme`,
`crates/rift-core/src/theme/`). Values below are `dark-default`; the
default themes are now Graphite and Paper ([Theme model](#theme-model)).

The `dark-default` and `light-default` themes mirror Warp's colors on Rift's layout (user decision
2026-10-16; it supersedes the spec's colors, not its metrics): `dark-default`
is Warp's "Dark" (background `#050505`, foreground `#ffffff`, accent
`#19aad8`), `light-default` Warp's "Light". Warp derives its UI colors by
laying the foreground over the background at fixed opacities
(`warp_core/src/ui/theme/color.rs`: surfaces 5/10/15 %, text 90/60/40 %); the
tokens below are those values. Only where a Warp color falls below Rift's
contrast floor is it darkened along its hue (noted in the theme files).

| Token | Dark default | Use |
|---|---|---|
| `bg` | `#050505` | Terminal body |
| `bg_chrome` | `#000000` | Tab bar, vertical rail, settings sidebar |
| `bg_gutter` | `#000000` | Space between split panes |
| `surface` | `#1e1e1e` | Modals, dropdowns, menus (Warp surface 2) |
| `border` | `#262629` | Card, menu and control borders |
| `pane_border_inactive` | `#262629` | Split pane divider |
| `fg` | `#ffffff` | Default terminal text |
| `text_bright` | `#ffffff` | Commands, emphasized text |
| `text_ui` | `#e6e6e6` | Chrome labels (Warp main text, 90 %) |
| `text_dim` | `#9b9b9b` | Secondary text (Warp sub text, 60 %) |
| `text_muted` | `#828282` | Tertiary text, metadata, hints (50 %) |
| `accent` | `#19aad8` | Focus, selection wash, running state, links |
| `success` | `#1ca05a` | Exit 0, prompt glyph, git branch |
| `error` | `#ff8272` | Non-zero exit, invalid input |
| `warning` | `#e5a01a` | Vim `NORMAL`, cautions |
| `cursor` | `#19aad8` | Cursor (Warp: the accent) |
| `selection` | `#76a7fa66` | Text selection |
| `search_match` / `search_active` | `#ffd700` / `#ff8000` | Find highlights |
| `syntax.command` / `flag` / `string` / `ghost` | `#19aad8` / `#a5d5fe` / `#fefdc2` / `#696969` | the command line in the editor and block headers (command, flags, strings; `ghost` the suggestion); keywords and numbers in the file viewer and review diff |
| `ansi[0..16]` | Warp Dark (`#616161` `#ff8272` `#b4fa72` `#fefdc2` `#a5d5fe` `#ff8ffd` `#d0d1fe` `#f1f1f1`, bright `#8e8e8e` `#ffc4bd` `#d6fcb9` `#fefdd5` `#c1e3fe` `#ffb1fe` `#e5e6fe` `#feffff`) | Program colors |

Both themes pin the derived roles in a `[colors]` table. `dark-default`:
`card` `#0b0b0c`, `band` `#141416`, `selected` `#1a1a1d`, `selected_band`
`#1e1e1e`, `hairline` `#1c1c1f`. `light-default` follows the spec's light
column: `bg` `#f8f8fa`, `bg_chrome` / `bg_gutter` `#ececef`, `surface`
`#ffffff`, `border` `#d4d4d8`, `fg` / `text_bright` `#09090b`, `text_ui`
`#18181b`, `text_dim` `#52525b`, `text_muted` `#66666e`, `accent` /
`cursor` / `syntax.command` `#0369a1`, `success` `#166534`, `error`
`#991b1b`, `warning` `#b45309`; `[colors]` `card` `#ffffff`, `band`
`#f1f1f4`, `selected` `#e4e4e9`, `selected_band` `#f1f1f4`, `hairline`
`#e4e4e7`.

Builtin themes: `graphite` (default dark), `paper` (default light),
`dark-default`, `light-default`, `catppuccin-mocha`,
`tokyo-night`, `catppuccin-latte`, `dracula`, `gruvbox-dark`,
`gruvbox-light`, `monokai`, `nord`, `one-dark`, `solarized-dark`,
`solarized-light` (`theme/builtin.rs`). A Warp YAML theme is mapped onto the
full token set (`theme/warp.rs`); a gradient `background` / `accent` stays a
two-stop gradient (`bg_gradient`, `accent_gradient`: the ground behind the
panes of an opaque window, the active tab's top edge), every other token
taking its midpoint. `light-default` has a strict contrast test and every
builtin a floor test (`every_builtin_is_readable`); keep text tokens
readable on `bg` when adding a theme.

The only literal colors in views are the spec's overlay values: black scrims
and shadows, and white hairlines and hover tints at fixed alpha; and the
pairing QR code (Settings › Remote access), black modules on a white plate in
every theme so phone cameras can read it; and Windows' own close-button red
(`#c42b1c`, white glyph) on the Windows title bar. New code uses
tokens; mix or alpha them (`Color::with_alpha`, `Color::mix`) instead of
adding hex values.

Shadows are the shape's box blurred by a gaussian (`Layer::shadow`, sigma in
px), like CSS `box-shadow`: past a corner they fade to a quarter of the edge's
darkness, so a rounded card keeps round corners. Hairlines inside a bordered
card stop 1 px short of each side so they never cross the border.

## Typography

| Role | Face | Size |
|---|---|---|
| Terminal grid | Hack (default) or JetBrains Mono, both embedded; any installed monospace family via `font_family` | 13 px default (`font_size`), line height 19/13 (19 px lines, the spec's `term-md`) |
| Command editor | JetBrains Mono | 13 px, 20 px lines (Warp's size) |
| UI chrome, palette, settings | Geist (variable, embedded; `FONT_SANS`) | per spec per surface |
| Emphasis | JetBrains Mono Medium, SemiBold, Bold, Italic, Bold Italic; Hack Bold, Italic, Bold Italic (static faces) | — |
| Prompt chip marks | Symbols Nerd Font (embedded subset, `views/glyphs.rs`) | 12 px on chips, 13 px in menus, tabs and title bars |

Fonts are embedded; the binary has no runtime assets. Text is shaped by
glyphon; shaped runs are cached by content.

## Theme model

A theme file needs four colors and the sixteen ANSI ones: `background`,
`foreground`, `selection`, `cursor`, `ansi` (short form, detected by a
`background` key without `bg`). Every other token is derived
(`Theme::derive`, mix constants in `theme::mix`), and a `[colors]` table
overrides any of them by name (`card`, `selected`, `band`, `focus`,
`working`, `diff_added`, `diff_removed`, `hairline`, `selected_band`,
`error_wash`, the legacy tokens, `syntax.<key>`; an unknown name is an
error). After parsing (a Rift theme file or an imported Warp theme),
`Theme::settle` lifts each colour that falls short on any surface it is
drawn on (`Theme::text_surfaces`: `card`, `surface`, `band`, `selected`,
`selected_band`, `bg_chrome`, `bg` and the error wash over `card`): text
(`text_bright`, `text_ui`, `text_dim`) and the colours of a result
(`success`, `error`: words too) to 4.5:1, `text_muted` to 4.5:1 in a light
theme and 3:1 in a dark one, and `warning`
(glyphs, icons, dots; words use `components::status_text`) to 3:1. While
macOS *Increase Contrast* is on, `Theme::high_contrast` lifts `text_dim` and
`text_muted` to 7:1 and `border` and `hairline` to 3:1, opaque. A colour that already reaches it is unchanged; `accent` is the
scheme's identity and is left as it is.

| Derived | Dark | Light |
|---|---|---|
| `card` (pane card) | `bg` 3 % toward `fg` | `bg` 85 % toward white |
| `surface` (raised: menus, palette, dialogs) | 6 % toward `fg` | 90 % toward white |
| `selected` (active row, pill) | `bg` 9 % toward `fg` | 7 % |
| `border` | 11 % | 9 % |
| `band` (block command row) | `bg` 7 % toward `fg` | `card` 5 % toward `fg` |
| `hairline` (the rule above a block, under heads and rows) | `bg` 9 % toward `fg` | `bg` 8 % toward `fg` |
| `selected_band` (a selected block's command row, the inline filter bar) | `bg` 10 % toward `fg` | `band` |
| `error_wash` (failed and interrupted blocks) | `error` at 10 % | same |
| `layout_ground(cards)` (the window ground) | `bg_chrome` in Cards, `bg` in Classic | same |
| `text_bright` | `fg` 60 % toward white | `fg` 60 % toward black |
| `text_dim` / `text_muted` | `fg` toward `bg`, then settled (above): 4.5:1 / 3:1 on every surface | 4.5:1 for both |
| `focus` (focused card border) | `card` 55 % toward accent and ANSI blue | `card` 65 % toward accent |
| `accent` | `cursor`, else ANSI blue desaturated to 60 % | same |
| `warning` (needs you) | ANSI yellow 33 % toward ANSI red | same |
| `diff_added` / `diff_removed` | `bg` 20 % toward ANSI green / red | same |

Graphite: background `#0b0b0c`, foreground `#d4d4d8`, selection `#2a3550`,
cursor `#a7b4c6`. Paper: background `#f2f1ed`, foreground `#2e2e33`,
selection `#c9d4e6`, cursor `#415c82` (`theme/graphite.toml`,
`theme/paper.toml`). `graphite_and_paper_derive_the_boards_colours` holds
the derivation to the canvas.

## Cards layout

`layout = "cards"` (default). Classic keeps flush panes and the tab strip.

| Element | Value | Constant |
|---|---|---|
| Pane card radius / border / gap (between cards and to the window edge) | 8 px / 1 px `border` (`focus` on the focused pane of a split) / 6 px | `pane::CARD_RADIUS`, `CARD_GAP` |
| Card head (every pane) | 32 px, icon at 17 px, title `text_bright` at 32 px, a hairline below; the focused pane's title `text_bright`, the others' `text_dim` (no pill, user decision 2026-12-13) | `CARD_HEADER_H` |
| Card fill | `card`, at the window's opacity while translucent | `Theme::card_fill` |
| Tabs | on top by default: pills 28 px, radius 7, padding 10, a 16 px icon tile, gap 7, the active one `selected` fill and border, in a 44 px strip on the window ground (`tabbar::CARD_TAB_H`). Side (`tab_layout = "vertical"`): a 240 px rail card headed *Tabs* + (32 px); rows inset 6 px with the shared selected-row fill when active (no edge), status at the left, the last run's time or `exit N` at the right end of line 1 (else `+a −d` on the active tab and `#PR`); line 2 folder (mono, muted) left, panes and branch right | `rail::ROW_INSET`, `HEAD_H` |
| Rail search | 28 px, radius 7, shortcut on the right | `rail::SEARCH_H` |
| Top bar Files / Changes buttons | the classic icon buttons (26 px; explorer sidebar icon, review ±), no labelled pills (user decision 2026-12-08) | `tabbar::TOOLBAR_ITEM_W` |
| Files and Changes panels | on their toolbar buttons' side (default right; on the right Changes outermost, on the left Files), each a card with the gap on its outer side and below | `App::panel_rects`, `Config::panel_on_left` |
| Blocks | the same anatomy as Classic ([Block anatomy](#block-anatomy)); only the sticky header's backdrop differs (the card) | `terminal::CARDS` |
| Classic chrome | a 36 px flat tab strip of 140 px tabs, the active one with a 2 px accent top rule; a 28 px pane title bar only while the tab is split; the rail docked on `bg_chrome` with a hairline under each row | `TAB_BAR_H`, `TAB_W` |

## Block anatomy

One anatomy in Cards and Classic (`views/terminal.rs`):

| Part | Value | Constant |
|---|---|---|
| Hairline above each block | 1 px `hairline` (`border` with `block_dividers`), then a 4 px gap | `HAIRLINE`, `BLOCK_GAP` |
| Command band | `band` (`selected_band` when selected), at least 28 px (the line height when taller) | `HEADER_MIN`, `header_band_h` |
| Gutter | 16 px, then 8 px: `❯` `success` after exit 0, `✕` `error` after a failure or `^C`, an accent spinner (9 dots, 0.8 s) while running, `❯` `text_muted` with no status; a click collapses | `GUTTER_W`, `GUTTER_GAP` |
| Indent | 16 px, the command line's own inset (`editor::PAD_X`): output (in a block or not), the gutter, the chips and the chevron share one left edge; a full-screen program starts at the pane's edge | `BLOCK_INDENT` |
| Command | syntax colours (program in `accent`), cut by cells; then the context `~/path git:(branch)` 12 px `text_dim` (only where it changed, only if it fits whole), `▸ N lines hidden` when collapsed, or the filter pill in `warning` | `render_header` |
| Status column | 12 px mono from the right edge: copy and ⋮ buttons (24 px; on hover, selection or just copied), the duration (accent while running, else `text_dim`, after a failure and `^C` too: 12 px text needs 4.5:1), a failure label in `error` and a muted `·` (`exit 1 · 26ms`, `^C 130 · 1.74s`); no *Selected* label | `header_status` |
| Error wash | `error_wash` behind a block with a non-zero exit (130 included); none for running, exit 0 or unknown | `block_ground` |
| Selected block | lifted: the `selected` fill, radius 4, across the whole block (instead of its wash); no side rule, no ring | `block_ground` |
| Inline filter bar | 44 px under the header (+22 px for an invalid regex's line), `selected_band`, hairline under it | `FILTER_BAR_H`, `FILTER_ERROR_H` |
| No-match row | 48 px: a struck funnel in `error`, `No output lines match "q".` in `text_dim` | `FILTER_EMPTY_H`, `render_filter_empty` |

## Metrics

| Element | Value | Constant |
|---|---|---|
| Tab bar height (Classic) / detailed tab style / Cards | 36 px / 44 px / 44 px | `TAB_BAR_H`, `DETAILED_BAR_H` (`tabbar::bar_h()`) |
| Tab end slots (status, × / ⌘ number), inset | 22 px, 6 px from the tab's edge | `SLOT`, `SLOT_INSET` |
| Traffic light centres (x; y = strip middle) | 20 / 40 / 60 px | `TRAFFIC_X`, `TRAFFIC_GAP` |
| First tab x (after traffic lights) | 78 px (Windows, no traffic lights: 8 px) | `TABS_X` |
| Windows admin badge | shield 14 px + "Admin" 12 px semibold in `warning`, 10 px padding each side, 1 px `border` divider; the word drops below a 720 px strip | `tabbar::admin_badge`, `ADMIN_WORD_MIN_W` |
| Windows window buttons (minimize, maximize, close) | 46 px × strip height each, 10 px glyph, 1 px strokes; hover `text_ui` at 10 % (pressed 16 %), close `#c42b1c` with a white glyph | `win_frame::BUTTON_W`, `tabbar::window_buttons` |
| Tab width (Classic fixed / squeezed minimum) | 140 px / 120 px | `TAB_W`, `MIN_TAB_W` |
| Chrome icon button | 26 px, icon 16 px | `tabbar::icon_button` |
| Vertical rail width / head / search / row height / folded | 240 px / 32 px / 28 px / 54 px / 76 px | `RAIL_W`, `rail::HEAD_H`, `SEARCH_H`, `ROW_H`, `RAIL_FOLDED_W` |
| Split pane padding | 8 px | `PANE_PAD` |
| Split pane title bar, Classic (only while split) | 28 px | `PANE_HEADER_H` |
| Split divider / grab width | 1 px / +4 px each side | `HANDLE`, `HANDLE_GRAB` |
| Blocks | see [Block anatomy](#block-anatomy) | — |
| Editor height / shell-prompt mode | 72 px / 42 px | `EDITOR_H`, `EDITOR_COMPACT_H` |
| Editor extra line | +20 px per line | `LINE_H` |
| Palette width / search / mode chips / row | 640 px / 48 px / 40 px / 36 px | `MODAL_W`, `SEARCH_H`, `MODES_H`, `ROW_H` |
| Completion panel header / row / footer | 32 px / 28 px / 30 px (pane width, ≤ 8 rows) | `completion::HEADER_H`, `ROW_H`, `FOOTER_H` |
| History pane header / row / footer | 36 px / 32 px / 32 px (≤ 8 rows; Cards: an inset card 12 px from the pane's sides, 8 px above the command line) | `history::HEADER_H`, `ROW_H`, `FOOTER_H`, `INSET_X`, `INSET_Y` |
| Context menu width / row | 200 px (up to 320 px for a long label) / 32 px | `MENU_W`, `MENU_MAX_W`, `ROW_H` |
| Notifications popover / toast width | 384 px / 360 px | `notifications::CARD_W`, `TOAST_W` |
| AI limits panel width / limit row / bar / list height at most | 420 px / 24 px / 4 px / 410 px | `ai_limits::CARD_W`, `ROW_LINE_H`, `BAR_H`, `LIST_MAX_H` |
| Recent tabs card / row | 448 px, radius 6 / 44 px | `tab_switcher::CARD_W`, `ROW_H` |
| Find bar padding / row / query | 10 px / 24 px / 176 px | `search::PAD`, `ROW`, `QUERY_W` |
| Settings sidebar width / page row / setting row / body | 224 px / 32 px / 52 px / ≤ 1024 px | `SIDEBAR_W`, `NAV_ROW_H`, `ROW_H`, `BODY_MAX_W` |
| Settings controls | 28 px tall; toggle 36 × 20; select 45 % of the card, 140–220 px | `CONTROL_H`, `ui::TOGGLE_W`, `TOGGLE_H` |
| Welcome list width / row | 560 px / 36 px | `welcome::WIDTH`, `ROW_H` |
| File explorer width / header, path row / row pitch, fill | 260 px / 32 px, 32 px / 30 px, 28 px | `EXPLORER_W`, `HEADER_H`, `SUB_H`, `ROW_H`, `ROW_FILL` |
| Code review width / header / diff line / hunk band / file row inset | 384 px / 32 px / 24 px / 32 px / 6 px | `REVIEW_W`, `HEADER_H`, `ROW_H`, `HUNK_H`, `CARD_X` |
| File viewer head / toolbar / line / line-number column | 32 px / 40 px / 24 px / ≥ 48 px | `viewer::HEADER_H`, `TOOL_H`, `LINE`, `NUM_W` |
| Arranger card (Edit prompt, Edit toolbar) / item × / bucket gap, padding / toolbar item / chip picker width, row | 600 px, padding 24 / 18 px / 10 px, 12 px / 28 px / 360 px, 26 px | `arranger::MODAL_W`, `X_W`, `BUCKET_GAP`, `BUCKET_PAD`, `toolbar_editor::ITEM_H`, `chip_menu::MENU_W` |
| Code review gutter (old + new columns) / maximized file list | 2 × ≥ 40 px / 256 px on the left, 30 px rows (panel ≥ 760 px) | `review_panel::GUTTER_COL`, `SIDEBAR_W` |
| Block cursor | 8 × 17 px; bar and underline 2 px | `CURSOR_H` |
| Terminal scrollbar width / inset from the pane edge / shortest thumb / tick | 6 px (pill) / 1 px / 16 px / 2 px | `scrollbar::WIDTH`, `INSET`, `MIN_THUMB`, `TICK_H` |

## Layers and compositing

`Scene` draws layers in order; within a layer quads draw first, then text.
Everything that floats (a card, a menu, a toast, a dialog, a plate) covers
what is under it, its text included: it draws on `Scene::surface`, which starts
a new sheet of the layer, and its fill is opaque. `Layer::shadow` starts one by
itself. Two cards that can be open together do not overlap when there is room:
notification toasts go under the open AI limits panel.

| Layer | Contents |
|---|---|
| 0 | Chrome: tab bar or rail, gutters |
| 1 | Terminal grid, blocks, images, command editor; file explorer (`bg_chrome`) and code review (opaque `bg`; cards: header `surface`, code `bg_chrome`) panels |
| 2 | Completion panel, history pane, find bar, file viewer (over the pane area), sticky block header, visual-bell flash |
| 3 | The Settings tab's page; the maximized code review; the file viewer's inactive-pane dim |
| 4 | Palette and its modes (history, switcher); an open Settings select list |
| 5 | Block context menu, prompt chip pickers, hint labels, notification toasts and popover, AI limits panel, pane drop zone, a lifted tab |
| 6 | Toasts, confirm dialogs, What's New, Edit prompt, Edit toolbar, the dragged pane's chip |
| 7 | Tooltips and chip hover cards, the item dragged in Edit prompt or Edit toolbar (alone on top: text of a shared layer would draw over their plate) |

A theme's background image draws before layer 0. Inline images draw under
or over text by their z-index. Blending happens in sRGB
space (non-sRGB surface, glyphon `ColorMode::Web`) to match the mock's CSS
compositing — do not switch to linear.

Children of a rounded panel (selected rows, accent edges, footers) are drawn
under a rounded clip set to the panel's inner edge (`Layer::set_clip`), so
they follow its corners instead of squaring them off.

## Radii

| Radius | Used for |
|---|---|
| 0 | Docked surfaces: panes and their title bars, tabs, the completion panel, the history pane, side panels |
| 4 | Controls and menus: buttons, icon buttons, selects and their lists, segmented controls, steppers, chips, key caps, context menus, palette rows |
| 6 | Confirm dialog buttons |
| 8 | Floating cards: palette, notifications popover and toasts, find bar, What's New |
| 12 | Confirm dialogs |
| Pill | Toggles, badges |

Nothing is rounder than 12, and only the confirm dialog is.

## Icons

One stroked set (`views::icons::Icon`, drawn by `icons::draw`): a 16-unit
grid, 1.5 px strokes with round caps at 16 px, the caller's color. Icons are
line, outline and dot quads, never font glyphs, so they sit centred on the
pixel grid in every font. Sizes: 16 px in chrome and lists, 14 px in rows
and title bars, 11–12 px for × and steppers. Colors: `text_dim` at rest,
`text_ui` on hover, `accent` when on, `error` on destructive rows. The set:
terminal, sidebar, split right/down, plus, minus, close, more (⋮), grip,
search, history, revert, refresh, folder, file, inbox, settings, branch,
copy, check, open (↗), chevrons, sync, maximize, restore, keyboard,
bookmark, filter, appearance, themes, launch, info, lock, pencil. Prompt chips and their menu
rows carry Nerd Font glyphs instead (`glyphs.rs`): folder, git branch,
diff, user, laptop, Python, PHP, GitHub, Docker,
calendar, clock; notification badges use its bell and bell outline. A glyph added there must be added to the embedded subset
too. The running spinner in tabs and title bars is drawn, not a glyph: a
third-of-a-turn arc (radius 0.36 × size, stroke 0.13 × size) turning once
per 0.7 s, redrawn every output frame (≤ 120 Hz) so it moves smoothly;
it holds still with Reduce motion. Every animation reads one clock
(`glyphs::anim_secs`), which stands still with Reduce motion.

## Motion

| Effect | Timing |
|---|---|
| Cursor blink | 1.1 s period |
| Visual bell flash | 120 ms, full window |
| Running block | gutter spinner (9 dots, 0.8 s), live elapsed time in `accent`; the spinner still with Reduce motion |
| A tab that needs you | its dot pulses, 1.4 s (steady with Reduce motion) |
| A working tab, underline style | an accent third sweeps its underline, 1.4 s; still with Reduce motion |
| Loading rows (file explorer, file viewer) | a `band` skeleton whose opacity pulses between 40 % and 100 %, 2 s; steady at 70 % with Reduce motion |
| Synchronized output stall | shown after 150 ms |
| Indeterminate tab progress (OSC 9;4) | 2 px `accent` third of the tab width sweeping across, 1.4 s; still with Reduce motion |

No other animation. Motion never delays input.

## Components

- **Shared components** (`views/components.rs`, one home for each control;
  colours from theme roles only): buttons 28 px (padding 12, radius 4) —
  Primary `accent` fill, Secondary `selected` fill with a border
  (`surface` on hover), Destructive `error` fill, QuietAccent /
  QuietDestructive (accent or error text on a 15 % wash, 25 % on hover:
  a paired phone's Revoke, the spec's toast Retry / Open), Ghost, Selected; a pressed one mixes 25 % of `bg` into its fill;
  disabled: a coloured button turns neutral (`band` fill, `border`,
  `text_dim` at 60 %), the others 50 % opacity; icon
  buttons 24 px; inputs 32 px on `card` (accent border focused, error
  border and a message 4 px below when invalid); segmented control 28 px
  of 24 px pills; key caps 18 px (radius 3; an `error` cap for a
  conflicting binding); status chips and badges 20 px; toggles 36 × 20,
  knob 16; list rows 32 px (36 px in the palette and lists); empty states
  (16 px icon, 13 px title, 12 px dim message, an optional Secondary
  button; 17 px muted icon in overlays). Type: 13 / 12 / 11 px.
- **Selected rows**: `row()` draws every selected list row, menu row, rail
  row and switcher row the same way: the `selected` fill, radius 4, bright
  text, the icon in `accent`; hover is `band`. A picked chip or tab is
  `choice()`: the `selected` fill with a border. Never a side stripe, ring
  or outline; only keyboard focus has a ring.
- **Block header**: see [Block anatomy](#block-anatomy). The copy button
  turns a `success` check after a copy; a long command is cut with `…`
  before the status column.
- **Editor**: context chips (18 px tall, 5 px padding, 12 px glyph, `fg` 4 % fill,
  `border` hairline, radius 4, 6 px apart, 12 px mono label centred):
  folder icon + cwd in `text_bright`, branch icon in `success` + branch in
  `text_ui` + arrows and dirty dot muted, file icon + `files • +a −r` in
  `success` / `error` (opt-in chips: docs/ui.md). Then the logo's chevron (11 px
  tall, centred on the block cursor, the logo's proportions with a 2.2 px
  stroke) in `accent`, the logo's blue (`error` after a failure, muted when unfocused).
  Shell-prompt mode shows a 9 px muted chevron.
- **Tabs**: the title in Geist 12.5, centred between two 22 px end slots:
  the × slot (`tab_close_side`) and the status slot. One status per tab,
  told by shape and by colour: `!` `warning` needs you, ✕ `error` failed, ✓
  `success` done, a dot `accent` new output, a spinner `accent` working;
  another pane's mark sits in a 13 px ring (1.5 px; new output is the ring
  alone), or is a spinner at 45 %, a dashed underline (4 on, 3 off)
  or a second line naming the pane. `tab_style`: **dot** — a 9 px mark (the
  dot 8 px) or the 13 px running spinner in the status slot (needs-you
  pulses);
  **underline** — a 2 px rounded line the title's width 5 px under it,
  working an accent third sweeping a 20 % track; **detailed** — a 44 px
  strip, the title and its slots on the first line (middle − 5.5), an
  11 px second line of words after a 6 px dot or 10 px spinner, the
  words in the status colour (working and new output `text_muted`), the
  idle line `text_muted`. The sync icon (`accent`), lock and Settings icon
  sit in the status slot when it holds no status. Classic: the active tab
  sits on the pane ground (no rule under it) with a 2 px `accent` top edge
  (a tab color wins) and, in the dot style, a 2 px `accent` underline under
  its title; a hovered tab lifts 3 %; tabs are divided by 1 px `border`.
  Cards: 28 px pills (radius 7) as wide as their content — a 16 px tile
  (the tab colour at 45 %), the title (≤ 180 px), `N panes` muted, the
  status mark, × in a 20 px box on the active one — the active pill `choice()` (`selected`
  fill and border), a hovered one a 6 % lift, on `bg` with no hairline.
  × shows on the hovered tab only (`tab_close_button = "hover"`). While ⌘
  is held, every tab's number sits in the × slot: Geist 11 medium on a
  16 px pill at 9 % white, radius 3, `text_ui` on the active tab and
  `text_dim` on the others. A dragged tab lifts onto the pane ground with a
  shadow and follows the pointer; its slot shows a 2 px `accent` caret.
  Settings › *Tab style* draws three picture cards (radius 8, 1 px 12 %
  hairline, the chosen one the `selected` fill and an `accent` check; no ring),
  each a 58 px picture of two tabs on `bg_chrome`.
- **Update chip** (Warp's "Update Warp"): a 22 px pill (radius 11) left of
  the inbox, 1 px `warning` outline and `warning` text (Geist 12 medium, 10
  px padding), no fill; hover lifts 8 %. The **remote chip** (a phone is
  connected) is the same pill in `accent`.
- **Buttons**: the kinds under *Shared components*. Text on a solid fill
  is the theme's dark or light extreme, whichever reads better
  (`on_color`). Key caps (`⏎`, `esc`) sit inside buttons that have a key.
- **Selects** (Settings): 220 × 28 px field, value and a chevron; a click
  opens a list under it (above when there is no room): 28 px rows, a check
  on the current value, theme rows with their ground ringed in their accent,
  up to 12 rows with a `n–m of N` note. ↑ ↓ ⏎ Esc work in the list; a click
  outside closes it. Selects never cycle on click.
- **Segmented controls, steppers, toggles** (Settings): 28 px bordered
  groups (radius 4), the selected segment on 11 % white in `text_bright`;
  steppers are − value + with hairline dividers; toggles 36 × 20, knob 16.
  Check boxes 16 px, radius 3: a 1.5 px `text_muted` edge, checked an
  `accent` fill with a `bg` check; the label and its line sit 10 px right.
  A folded section is a 40 px row: a 12 px chevron (› shut, ⌄ open), the
  title in Geist 13 medium and a count tag.
- **Settings status card** (Remote access): the body's width, radius 8,
  2.5 % white over a hairline, 18 px padding: a 40 px icon tile (radius 8;
  `accent` 14 % with an `accent` phone while on, 6 % white and `text_muted`
  off), the title (Geist 15 semibold) and a wrapped 12.5 px line, the switch
  level with the title. While on, two tiles share a row (stacked under 220
  px each): radius 6, 55 % `bg`, an 8 % hairline, 12 px padding; a 20 px
  state badge (check `success`, … `accent`, × `error`, – muted), the label,
  an optional tag (the round trip), a mono value, a wrapped note and the
  whole error in a mono block with Try again. The pairing code sits in an
  `accent`-edged panel (5 % fill, 35 % edge, radius 8).
- **Theme cards** (Settings › Themes): three per row (at least 190 px each,
  14 px apart), 150 px tall, radius 8, 2 % white with a 10 % hairline (28 %
  hovered; the active one the `selected` fill, no ring): a 104
  px small window in the theme's own tokens (`bg`, an 18 px `bg_chrome`
  strip with three dots, an active tab with a 1.5 px `accent` edge, a passed
  block (❯ in the gutter) and a failed one (✕ in `error`) parted by a
  hairline, the prompt's `accent` chevron and a `cursor` block), then the
  name (Geist 13 medium) and a `Dark` / `Light` tag; the active card takes
  the selected fill, no check or *Active* (user decision 2026-12-13). The last card is dashed: Add your own with Open themes folder.
- **Modals** (palette and its modes): `surface` ground, hairline border,
  soft shadow, 40 % black backdrop, radius 8. Rows show a fuzzy match
  highlight and right-aligned key caps resolved from the live keymap.
- **Confirm dialogs**: 460 px `surface` card, radius 12, 45 % black
  backdrop; title (Geist 16 semibold), description and note; the affected
  lines in an inset list (`bg` at 60 %, radius 8) — running processes as
  36 px rows with the program's badge (an agent's brand disc, else a
  terminal mark) and the agent's name, other lines as mono code; a sunken
  footer bar under a hairline with Cancel `esc` and the confirm button `⏎`
  (30 px, radius 6). Close, quit, paste and update: the accent button, and
  Enter presses it. Work, files, accounts or phones that cannot come back:
  the `error` button, no `⏎`, and Enter does nothing until ⇥ or an arrow
  picks a button. The button names the action (*Close Tab*), never *OK*.
- **Arranger dialog** (Edit prompt, Edit toolbar; `views/arranger.rs`): a
  600 px `surface` card, radius 8, over a 40 % black backdrop. Title Geist
  16 semibold with `Restore default` in `accent` on its row (`text_muted`
  and inert at the default). Section labels Geist 11.5 semibold
  `text_dim`. The items in use sit in dashed buckets (1.5 px dashes of 6 /
  4 px, white 38 %; `accent` with a 6 % accent wash while a drag is over
  it), 12 px inside, side by side with 10 px between (Edit toolbar's
  *Left* / *Right*, labelled in 10.5 px caps `text_muted`). Toolbar items
  are 28 px framed buttons (6 % lift, 14 % hairline, radius 5; icon 16 px
  `text_dim`, name Geist 12.5 `text_ui`); prompt chips keep their own chip
  look. Each bucket item carries a × (`text_muted`, `error` on hover); the
  keyboard's item has a 1.5 px `accent` ring. While dragging, a 2 px
  `accent` bar marks the drop place and the item follows the pointer on
  layer 7 with a soft shadow. Footer: `Cancel` with an `esc` key cap and
  `Save changes` with `⏎` (accent fill once something changed, else a 3 %
  lift with a hairline and `text_muted`). The settings rows that open it
  are previews in a hairline box (a 6 % lift on hover, no accent border) with
  `✎ Edit` (pencil icon, Geist 12, `text_muted`, `text_ui` on hover) at
  the right end.
- **Docked panels** (completion, history): pane width, a hairline on the
  edge toward the output, a key-hint footer of caps and labels. The
  history pane is `surface`: in Cards an inset card (radius 8, shadow), in
  Classic square across the pane; header 36 px (icon, `HISTORY`, scope
  chips as `choice()`, count), rows 32 px with the shared selected-row
  fill, footer 32 px on `card`.
- **Context menus**: 200 px `surface` (wider, up to 320 px, when a label
  needs it), radius 4, 32 px rows (the shared selected-row fill): icon
  column, label in Title Case, `›` at the right of a row with a submenu
  (the same card, beside it), a check or a radio dot on a row that is on.
  Right-click menus show no shortcuts. At most about ten rows: the rest goes
  in a submenu. Only a row that discards work is `error`, never Close;
  separators are hairlines.
- **Tooltips**: 24 px `surface` card, radius 4, hairline edge and a soft
  shadow like a context menu; 12 px Geist `text_bright`, then the shortcut
  (or a path) in `text_muted`; 8 px side padding, at most 420 px. Centred
  6 px under the control, above it at the window bottom, 8 px inside the
  window edges. A tab's card has *Memory* and *CPU* columns at its right,
  figures right-aligned in `fg`, heads in `text_muted`, the sum of a split
  tab under a hairline.
- **Chips and pills**: radius 4 (badges keep their pill), muted text, used
  for shortcuts, counts (`3`, `All (N)`), and modes (`NORMAL`).
- **Notifications popover**: `surface` card (radius 8, hairline border,
  soft shadow) right-aligned under the inbox button, no backdrop. Kind colors
  carry meaning: finished `success`, failed `error`, waiting on you
  `warning`, program notification `accent`, bell `text_dim`. Kind badges are
  those colors at 16 % with the mark in full color; an agent badge is its
  24 px brand disc (Claude `#d97757` with the white Claude mark, Codex
  `#f2f2f2`, OpenCode `#3b3b40`, Gemini `#4285f4`, Antigravity `#1f1f1f`
  with a white "A") with an 8 px kind dot ringed in `surface`. Sizes follow Warp's inbox: header medium 13.5, chips
  and the meta line (agent, `⎇ branch`, age) 12, titles `text_bright`
  semibold 13 on 18 px lines, details `text_dim` 12.5. Unread is a 6 px
  `accent` dot. 384 px wide; header 46 px (`Notifications` 13 semibold,
  `Mark All as Read` 11 `text_dim`, ✕); filter chips `All (N)`, `Unread
  (N)`, `Errors (N)` in 11 px tabular figures as `choice()` chips, 24 px
  tall in a 34 px row.
- **AI limits panel**: the notifications popover's card and header, 420 px.
  An account: name 13 medium `text_bright`, address `text_dim`, age 12
  `text_muted` at the right. A limit: name `text_dim`, a 4 px bar (track: a
  lift of 8 %; fill `text_ui`), share in tabular figures, reset time
  right-aligned `text_dim`. The pace mark is a 2 × 12 px `text_muted` line.
  `warning` colours only the bar and share of a limit at 90 % or more, and the
  line that says when a limit runs out.
- **Recent tabs** (⌃Tab): a 448 px `surface` card (radius 6, border) over a
  40 % black scrim, centred; head `RECENT TABS (MRU)` 11 medium
  `text_dim` with a ⌃Tab cap; 44 px rows with the shared selected-row fill:
  status dot, title, `cwd · last command` mono 11, age (`2s ago`) 11
  medium `text_dim` at the right.
- **Find bar**: Cards an inset card at the pane's top right (radius 8,
  shadow), Classic docked to the corner (left and bottom borders); 10 px
  padding, 24 px controls 8 px apart: magnifier, a 176 px query, the
  tabular counter (`1 of 3`; `error` at zero or invalid), a divider, `Aa`
  `.*` (accent fill while on), previous / next / close. An invalid regex
  turns the border, magnifier and caret `error` and adds a second line
  (alert icon, `Invalid regex: …`). The block filter uses the same bar
  inline under its block's header ([Block anatomy](#block-anatomy)).
- **Card or toast** (the standard): a *notification card* is for what you
  did not just do, or what happened where you are not looking: a pane out of
  view finished, failed or asks for you (from any tab or window), an update
  is ready, Rift lacks a permission. A *status toast* is the direct answer to
  what you just did, shown where you did it: a check you asked for, a button
  you pressed, a key that could not act. The test: "did I just cause this?"
  is a toast; "would I want to find this later?" is a card. Cards go to the
  inbox (pane alerts) or stay until dismissed (Rift's own sticky notes), and
  become a desktop banner while another app is in front; toasts never do.
  `notifications.toasts` turns off the cards for panes only; Rift's own
  cards always show.
- **Toasts** (status): 30 px pills (radius 15, `surface`, 12 % hairline
  on every kind, a failure's too: its icon and text carry it; 10 px soft shadow) right-aligned in the
  pane's command-line chip row, 14 px from its right edge, stacking up 6 px
  apart. An 18 px disc of the kind's color at 14 % holds its 11 px icon
  (`success` check, `error` `!`, `accent` info or phone), then the text
  (Geist 12.5, `text_ui`, elided), an `accent` medium button, and ✕
  (`text_muted`) on a failure.
- **Notification cards**: 360 px `surface` cards (radius 8, padding 11
  / 12) under the inbox button, 8 px apart, no stripe. A 26 px kind tile
  (radius 6, the kind's color at 14 %) holds its 15 px icon: check
  (finished), ✕ (failed), hand (needs you), key (password), speech bubble
  (a program's notification), outlined bell (terminal bell), download (an
  update ready); an agent's card keeps its brand badge with the kind dot.
  The text is worded as the desktop banner (`notify::compose`): the result
  as the title, semibold 13 (two lines: "✕ Failed · exit 1 after 8s",
  "Claude Code · needs your approval", "Password requested"), then the
  command, prompt or message · the tab, 12.5 `text_dim` (one line). ✕
  top-right, no buttons: a click opens the pane or runs the note's action.
  Rift's own cards use the same card (download, check once updated, ✕ for
  a failed update or a missing grant). Tabs show it as their status (see
  **Tabs**).
- **Split panes** (Warp style): flush, square-cornered panes divided by a
  1 px `pane_border_inactive` line; the focused pane of a split has its
  `text_bright` title (the others `text_dim`) and an `accent` edge: Cards a
  1 px card outline, Classic a 2 px top edge on its title bar; no pill
  (user decision 2026-12-13); with `dim_inactive_panes` (off by
  default) the others wash lighter under 10 % white (`INACTIVE_LIFT`, as
  Warp's inactive panes; 5 % black on a light theme). Title bar: Cards a
  32 px card head on every pane, Classic 28 px only while the tab is
  split; an `accent` spinner while running, else the terminal mark (a
  lock when read-only), the title (`text_bright` when focused), a
  hairline under it; split, ⋮ and × at the right (Cards on every pane of a
  split and when focused or hovered, Classic on hover). While a pane is dragged by
  its bar, it fades under 60 % `bg`, a 220 × 34 `surface` chip (grip, icon,
  title) follows the pointer, and the drop zone (half of the target pane,
  its whole rect for a swap, a tab, or a tab-sized slot at `+`) shows a 16 %
  `accent` fill with a 1.5 px `accent` border and an `accent` pill naming
  the drop (`Split right`, `Swap`, `New tab`); the pointer is a grabbing
  hand.
- **File viewer header** (Warp's file pane): the same shaded bar with a file
  icon, the path centred in Geist 12, then a segmented **Rendered | Raw**
  switch (Markdown; **Table | Raw** for CSV / TSV; 22 px tall, radius 4,
  10 % `fg` hairline; the selected segment raised on 11 % `fg` in
  `text_bright`, the other
  `text_dim`), ⋮ and ×.
- **Welcome list** (a fresh session): the 40 px app icon (`welcome::logo`,
  the *App icon* geometry), *New session* in Geist 17 semibold over
  `shell · cwd · branch`, then five 36 px rows (icon tile, name,
  `text_dim` description, key caps); hover lifts a row 5 %. It sits on a
  94 % `bg` backing (radius 8) so it stays readable over a background
  image or a translucent window.
- **Settings tab**: a 224 px `bg_chrome` sidebar (search field, page rows
  with icons) and a body at most 1024 px wide, centred in the room right of the sidebar:
  title Geist 22 semibold, subtitle `text_dim`, group labels in small caps,
  flat 52 px rows divided by 6 % hairlines, label left (description
  `text_muted` under it), control right. A setting changed from its default
  shows a 6 px `accent` dot after its label and ↺ left of its control.
- **Rendered Markdown**: 28 px side padding; body Geist 13.5/22 in `fg`;
  H1 24, H2 19 (both over a `border` rule), H3 16, H4–H6 14, semibold
  `text_bright`; bold `text_bright` semibold; links `accent`; inline code
  in the mono font on 8 % white (radius 4); code blocks mono 12.5/19 on
  4.5 % white (radius 4); quotes `text_dim` beside a 3 px `border` bar;
  tables bordered in `border`, header row semibold on 4.5 % white.
- **Keyboard focus** (every shared control, `components::focus_ring`): a
  1 px `accent` ring, radius 6, 2 px outside the control; no fill.
- **Terminal scrollbar** (Windows Terminal's marks): an overlay in the pane's
  right padding, never over text. Thumb `text_muted` at 45 %; under the
  pointer or dragged `text_dim` at 70 % over a 6 % `fg` track. Ticks across
  the bar: prompts `text_dim`, find matches `search_match`, failed commands
  `error`, bookmarks `accent` (later ones over earlier). It appears and goes
  without a fade (Motion: no other animation).
- **Pane colour scheme**: a pane with its own theme draws its body and
  everything in it (blocks, command line, sticky header) from that theme;
  its title bar, dividers and wash stay in the window theme. On a translucent
  window its fill is the least cover that turns the window ground into the
  pane theme's (`Theme::pane_ground`).
- **Masked secrets** (`mask_secrets`): one `•` per cell in the cell's own
  colour, so nothing reflows.
- **Instant typing echo** (`typing_echo`): a guessed letter has the look of
  the letter left of the cursor, so the answer changes nothing on screen; a
  late one has a 1 px underline in its own colour until the answer comes.
- **Find highlights**: `search_match`, the current match `search_active`,
  text on a highlight `#1e1e1e` — in the terminal and the file viewer alike.
  The find field clips its query and scrolls it so the caret stays visible;
  it never runs under the counter or toggles.
- **Vertical rail overflow**: `+N above` / `+N more` lines carry the most
  urgent hidden tab's marker (same tab-marker colors), so a hidden alert is
  never invisible.
- **Notices in lists** (unreadable folder, cut listing, a review hunk too long
  to act on): muted text in the row's place, never clickable.

## App icon

The prompt and the cursor: a `#232326` rounded tile with a white 10 %
hairline, the `❯` in `#569cd6` and a block cursor in `#d4d4d4` (the icon's
own colours, the dark theme's before it followed Warp; the icon is the same
in every theme, and `app_icon` picks one of its colourways). On the 1024 grid: tile 100–924 with radius 185; chevron
polyline (336,360)–(506,512)–(336,664), 96 wide, round caps and joins; cursor
596,372 to 736,652, radius 16. At 48 px and below the tile grows toward the
canvas edge and loses the hairline, so small icons stay legible.

`packaging/gen-icon.py` draws every size from these numbers and
colours into `assets/icon/` (each `app_icon` colourway into
`assets/icon/variants/`). Where each file is used:

| Platform | Surface | File |
|---|---|---|
| macOS | Finder, Dock, app switcher (`Rift.app`) | `rift.icns` |
| macOS | Menu bar icon: the icon as a line drawing on the 18 pt grid — tile outline (1.5,2)–(16.5,16), radius 3.6, 1.5 stroke; chevron (5,6.4)–(7.8,9)–(5,11.6), 1.7 wide; cursor 9.6,6.4 to 12.4,11.6, radius 0.5 — black template (macOS tints it), 36 px | `rift-menubar.png` (embedded) |
| macOS | Dock for an unbundled `cargo run` | `rift-window.png` (embedded, `icon.rs`) |
| Linux | Launcher, dock, taskbar (via `rift.desktop`, app id `rift`) | `hicolor/*/apps/rift.png` |
| Linux X11, Windows | Window title bar, taskbar, Alt-Tab | `rift-window.png` (embedded window icon) |
| Windows | Executable file | `rift.ico` (embedded in `Rift.exe`) |
| iOS | Home screen (companion app) | `mobile-next/assets/icon.png`: opaque `surface` square, the tile's area of the grid filling it (iOS masks the corners) |
| Android | Launcher (companion app) | `mobile-next/assets/adaptive-icon.png` foreground (the tile's area in the central 62 %) on a `surface` background |

Design explorations: the Rift App Icon canvas (Claude Design artifact).

## Verifying visual work

Rendering has no unit tests. Drive the change with the script driver and
compare the `shot` PNG against the design screen (see CLAUDE.md, "Verifying
UI changes"). Check every builtin theme and a split layout, and check the
`dump` accessibility tree names the new element.
