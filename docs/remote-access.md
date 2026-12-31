# Remote access

The phone companion as a user meets it, and the gateway behind it. The wire
format is in [remote-protocol.md](remote-protocol.md), the trust model in
[mobile-threat-model.md](mobile-threat-model.md), the app itself in
[`mobile-next/`](../mobile-next/README.md).

## Remote access (phone companion)

Off by default. **Settings › Remote access › Allow remote access**
(`remote_access`) starts the gateway (`rift-terminal remote --managed`, one
per user, log in `<data dir>/remote/gateway.log`); turning it off stops it
within about two seconds, and it also exits 30 seconds after the last Rift
window closes. It listens on `remote_listen` (`0.0.0.0:7878`). The page
opens on one card with the switch; while on, it shows *On this Wi-Fi* (the
listening addresses) and *Away from home* (the relay: its round trip while
connected, or the whole error, a retry countdown and *Try again*, which
retries at once). While off, the page shows only the card and the paired
phones (to revoke one). With `mask_secrets` on,
every screen, block output and block command the gateway sends is masked as
on the desktop (also for shells a phone started while no window is open).

- **Pairing.** *Pair a phone* shows the code on the page: a QR code, the
  `rift-remote://pair?…` link with *Copy link*, *Cancel* (the code stops
  working at once), and a 2-minute countdown (then *The code expired* ›
  *Show a new code*). The link works once. *The new phone can only watch*
  makes the next link pair a device that can watch but not run commands or
  send keys (changing it withdraws a shown code).
- **Paired phones** lists each phone with how it is connected (*Connected
  on this network*, *Connected through the relay*, or *Not connected* with
  when it was last seen), its platform and pairing date, a *Can run
  commands* / *View only* choice (raising a phone to run commands asks first; its connections close
  and reconnect with the new permission within a second, and a lowered
  permission applies at once), and *Revoke*, which asks first ("Revoke
  <name>? It disconnects now and cannot reconnect without pairing again."),
  then closes its connections within a second.
- **Recent connections** (folded away until opened) lists the newest 20 connections and failed
  attempts: device (or *Unknown device*), via LAN or Relay, address, start,
  duration or *connected*, and why it ended (`remote history` shows the
  newest 500). Five show at once; the list scrolls through the rest.
- **Relay** (outside your network): a `wss://` relay URL (`remote_relay`)
  makes the gateway also reachable through it, and pairing links carry it.
  It defaults to Rift's public relay, `wss://rift-relay.playhaws.com`, so a
  phone reaches the computer from any network with nothing to set up; an
  empty value turns relaying off (phones then connect only on the local
  network). The gateway contacts the relay only while remote access is on,
  and scripted runs (`--script`) skip the default relay
  (`RIFT_NO_DEFAULT_RELAY`, inherited by the gateway they start).
  Its address and the Cloudflare tunnel sit under *Connection settings*;
  its state shows in the card's *Away from home* tile.
  The relay only forwards encrypted traffic; host one with `rift-terminal
  relay` or `packaging/relay.Dockerfile` (behind a TLS proxy such as Caddy).
  A Tailscale or other private-network address of the computer works
  without a relay: it is listed in the pairing link like any other address.
  Pairing links made in Settings carry the running gateway's relay too.
- **Tabs while Rift is closed** (macOS; part of `remote_access`, needs
  `durable_sessions`, on by default): the
  gateway stays up after the last window closes, and a paired phone that may
  run commands can open a tab (after Face ID or the passcode on the phone).
  The shell runs in the session service; the computer shows a notification
  naming the device. The phone follows and drives it like any pane. The next
  Rift window shows these shells as tabs (with a toast) and the gateway lets
  go of them. At most 8 at a time.
- **Copy to phones** (`remote_clipboard`, *Copy to phones too*, off by default): what a program copies with OSC 52 also reaches the phones that may operate. A phone's tap is a click for a program that tracks the mouse, its several lines reach the program as one paste, and none of it changes the size of a shell.
- **One side at a time** (feature `owner`): a full-screen program (vim, htop,
  less, a coding agent on its own screen) has one size, so the side that used
  the pane last has it. On the computer, use is a key, a click or a scroll in
  that pane; on a phone it is anything sent to the pane, or a tap or a
  scroll that takes it. Focus, watching, another tab and time change nothing. While a phone has
  the program, it has the phone's size in every pane, drawn or not. The
  window keeps its own last picture of it (the chip in the title bar names the
  phone), and the first key, click or scroll there takes the program back and
  is not passed on to it. The computer also gets it back when the phone leaves
  the pane, locks or puts the app in the background, when nothing was heard
  of the phone for 30 seconds, and when the program ends. Of several phones
  the last one used has it.
- **Views of a coding agent** (feature `views`): a phone gets a coding agent at its own width while the agent keeps the
  window's size, so both sides can use it at the same time. For Claude Code and
  Codex, Rift writes the view from what the agent's
  [plugin](features.md#agent-plugins) and session file say: without the plugin
  there is no view. For OpenCode it is the program itself a second time, on the
  same session. A message from the phone leaves the draft in the agent's box on
  the computer. A phone that uses the agent's own screen instead gets it at its
  size, as a full-screen program. Protocol: [Views of a coding
  agent](remote-protocol.md#views-of-a-coding-agent-feature-views).
- **The agent view in the phone app.** A pane that runs a coding agent opens in
  its view. The "…" menu has *Screen* there, and *Agent view* on the agent's own
  screen; the choice holds until the agent quits or the app closes. The app shows
  the agent's own screen when there is no view: the agent shows its start page,
  Rift has no data for it, or the computer does not answer within 2 seconds. When
  *Agent view* finds none, a line says so. The last picture stays until the new one has
  text. *Send* gives a message for a coding agent to the computer, which types
  it, in the agent view and on the agent's own screen alike. If the computer
  refuses it, the reason shows and the text stays in the message box; the app
  does not send it again by itself. One exception: on the agent's own screen,
  or when the agent only says that it needs input, and the computer typed nothing (it cannot read the agent's box, or the agent
  takes no message yet), the app types the text and Return. While a menu or a
  password waits, *Send* types the text as the answer. The number or the exact
  words of one option of the menu answer it as a tap on that option does. A message that
  waited for the computer goes in the same way, but it never answers a menu or a
  password: it goes back into the message box, and a line says that a question
  came first. Keys, *Stop* and answers go to
  the agent as before. In a view of OpenCode, typed text, keys, taps and scrolls
  go to the view. A message with an image or a file
  goes to the agent's own box on the computer, with the words around it.
- **Byte stream** (feature `stream`, for a phone app that runs its own
  terminal; the released phone app does not use it): the gateway sends a
  followed pane's output as the bytes the window's terminal parsed, after a
  repaint of the pane, so the phone's screen and history are the window's
  (docs/remote-protocol.md, Byte stream). A view-only phone may follow one.
  It goes on while the window hangs, and a phone that connects then still
  gets the tabs last known and the pane's present screen. What the phone
  types meanwhile waits in order for the window; after 5 s behind another
  request it is refused ("Your Mac is not answering") and never runs late.
  What was typed after it into the same pane is refused too, until the typing
  pauses for 2 s, so the end of a line whose start was lost never runs.
  While it has the program, a phone that may run commands can hold the
  pane's full-screen coding agent or pager (never an editor or a program
  with a bottom bar, such as vim or htop) 1000 rows tall, its columns kept (`tall`, a
  lease that lapses 8 s after the phone's last renewal), so the phone scrolls
  the program's document itself; the computer that takes the program back gives
  it the window's size.
- **Cloudflare tunnel** (`remote_tunnel`, *Use a Cloudflare tunnel instead*; no server needed; macOS and Linux): the gateway
  runs a relay on a loopback port of this computer and gives it a public
  address with a Cloudflare quick tunnel (`cloudflared tunnel --url`,
  free, no account), then registers there instead of at `remote_relay`.
  Cloudflare and the relay see only Noise ciphertext, and only this
  computer's gateway may register at that relay. Settings checks for
  `cloudflared` (PATH, `/opt/homebrew/bin`, `/usr/local/bin`, `/usr/bin`;
  `RIFT_CLOUDFLARED` names another) and offers *Install* (`brew install
  cloudflared` in a new tab) or *Download* (Cloudflare's page); the gateway
  starts the tunnel by itself within 5 s of the install. The address is
  used 20 s after cloudflared prints it (so the new name resolves), and
  "Pair a phone" waits for it. It is new on every start: phones pair again
  after a restart. A tunnel whose cloudflared exits is restarted after
  30 s; cloudflared ends with the gateway, even a killed one. State:
  `<data dir>/remote/tunnel.json`.
- **Indicator.** While a phone is connected, every window shows a
  *Remote · <device>* chip (*Remote · N devices*) in the tab bar; its
  tooltip names the devices and a click opens the Remote access page.
- **What a phone can do.** See windows, tabs and panes; follow a pane's
  blocks live, page back through older ones, and resume after a dropped
  connection without a gap; get notified when commands finish. An
  `operate` device also runs a command at a pane's prompt (it becomes a
  normal block and history entry; a pane that is running something answers
  *busy*) and sends keys (Ctrl-C, Esc, Tab, arrows, …), which reach the
  program when one is running. Each one shows a toast: "<device> ran <cmd>"
  or "<device> sent ctrl+c". Page Up and Page Down at a prompt do nothing
  (the phone scrolls itself), and keys from a phone skip vim mode.
- **Prompt chips on the phone.** The phone's *This pane* sheet lists the
  chips the desktop draws above that pane's command line (*Edit prompt*'s
  `prompt_chips`, only those with something to show, none in shell-prompt
  mode): the folder, branch and changes first, then the others in that
  order, one row each with its glyph and value (the
  folder's whole path, the branch with its dirty dot, `102 +2.1k −970`, `#42`, a
  version without its patch, `3/4`). A shell pane also shows the folder (its
  icon alone), branch and changes (`+23 −2`) chips in the top bar's second
  row, then as many of the others as have room, with *+N* (*This pane*) for the rest (a long
  branch is cut at its end; when the row is narrow the changes chip, then the
  branch, give way to *+N*, never the tab's own name), in every pane, a coding
  agent's and a full-screen program's too. A tap on a chip or a row
  opens the chip's sheet: *Change folder* (the folder's path, `..` with the
  parent's path, the sub-folders to browse, *cd here* at its foot), *Switch
  branch* (a search that also names a new branch, *Create <name>* first, the
  current branch ticked with its ↑/↓), *Changes* (`N files · +a −d`, each file
  with its status letter, path and counts, staged ones apart) and its *Diff*
  (line numbers, added lines green and removed red, a binary file named as
  such, the header held at the top, ‹ back to *Changes*); the pull
  request in the phone's browser; Python and PHP's versions (a pick runs the
  same `rift-use …`); Docker's containers (a pick follows that service's
  logs, the same command as the desktop's menu); Time on tab with *Reset*
  (`operate` devices; it resets that tab's clock as the card's button does).
  User, Host, Date and Time just show. Picks run as the message box's *Send*
  does at a prompt, so the phone's *Ask before running* applies. While Claude
  or another program runs in the pane, folders still browse but *cd here*,
  a checkout and the other picks are held, saying why ("Quit Claude to cd",
  "Quit vim to switch branch").
- **Full-screen programs and typing (Phase 3).** A pane on the phone is the
  computer's terminal, drawn by the Rust core, for a shell, a coding agent
  and a full-screen program (vim, less, htop) alike. There an `operate` device
  types into the running program (the soft keyboard or a hardware one:
  ctrl/alt combinations, Esc, Tab, arrows, F1–F12, Delete), shown on the
  desktop as "<device> typed into a program", never with the text. Typed
  text never reaches a pane at its prompt (nor one whose command was just
  submitted), and keys at a prompt never recall history, complete or submit
  a line that has text: commands still go through *Send*. A shell without Rift's integration, and a prompt drawn on
  the alternate screen (tmux), look like programs and take typed text. Their TUI shows the pane
  the way Rift draws it (a header row per command, not the shell's prompt
  echo), and the phone wraps a shell's
  lines at its own width as it draws them, or lets a table go on past the edge
  (*Long lines*, below): the pane on the computer keeps its size. A full-screen program that the computer has
  shows at the computer's size with a note that names it, "Remote · MacBook
  Pro"; a tap or a scroll takes the program, which then draws at the phone's
  size, at its newest rows, and neither is passed on to it (*One side at a
  time*, above). With a hardware
  keyboard, ctrl/alt combinations, Esc, Tab and F-keys pressed in the
  command field go to the pane too.
- **Scrolling and pasted images from the phone.** A drag on the pane's
  screen scrolls it as the desktop's mouse wheel over it would: wheel
  reports to a program that tracks the mouse (Claude Code's fullscreen
  renderer, htop), arrow keys under alternate scroll (less), every line of
  a fast flick included, else the phone's own view of the pane: the
  desktop's view stays where its user left it, and the desktop's scrolling
  never moves the phone's. On the primary screen (Claude Code's classic
  renderer, Codex with `--no-alt-screen`, a shell's scrollback) a phone
  that has the lines above the view (`history`) scrolls them itself, at
  its own frame rate with its own momentum, and sends the computer nothing;
  new output never pulls the view down while the finger is on it. A
  view-only phone scrolls a view, never a program. *Paste* (in the *Attach* sheet of
  the message box's **+** wherever images can go, and the key row's *Paste* key where a set holds
  it) puts it in the phone's message box; *Send* sends an image from the phone's clipboard (an operate phone, a running program, at most
  10 MB; PNG, or JPEG for a photo too large as PNG) saves it under
  `<data dir>/remote/uploads/` (kept 24 hours) and pastes its path into
  the program as dropping the file does, so Claude Code and Codex attach
  it; the desktop toasts "<device> pasted an image". It travels as soon as it
  is in the message box (feature `upload_hold`), so *Send* only pastes it;
  removed from the box, it is deleted from the computer. A photo over 3000 px
  on its long side is scaled to 2000 px first; screenshots go as they are. One image goes at a
  time (the phone says while it is sending). A file on the phone's clipboard
  (a Files copy on iOS, a content URI on Android; feature `upload_files`)
  goes the same way with any bytes up to 10 MB, saved under a name the
  computer makes with the file's extension (1 to 8 letters or digits; other
  names are refused, and the rest of the name stays on the phone), 0600 and
  never run; the toast says "pasted a file". At a shell prompt an image or
  file is refused with a message. Nothing pasted reaches the program before
  *Send*: *Attach* (the message box's +) or *Paste* puts an image, a file or a
  long text (more than 3 lines or over 4 KB) in the box as a token at the cursor,
  `[Image 1]`, `[File note.pdf]`, `[Text 12 lines]`, and the user types around
  it. Deleting part of a token deletes all of it. *Send* sends the box in order,
  then Return, one image or file at a time as above, waiting for Claude Code to
  show each image before what follows it; once begun it finishes even if the
  screen is left, and a failure keeps what did not go in the box and names it. A full-screen program that has its own
  keys (vim, htop) has no message box with the phone upright: its screen reaches down
  to the key row, and a tap on it brings the keyboard, which types raw. A coding
  agent's pane always has the phone's message input, whichever screen it
  draws on.
- **View only (Phase 3).** View-only phones get no button that opens, closes
  or runs anything. Every command run from the phone asks to be told when it
  finishes (Settings › Notifications › *Commands I ran here*, on by default).
- **The app's look.** The Rift Paper design (`mobile-next/DESIGN.md`): Geist for the
  interface, JetBrains Mono for what the computer says (output, commands,
  paths, branches, addresses, keys), two themes of its own, *Dark* (the
  default) and *Light* (see *Themes on the phone*). Settings rows run from edge to edge
  with no line between them, the groups set apart by space (a line shows under
  the page's title only once it is scrolled); nothing has a shadow, a gradient or a coloured
  stripe. The accent fills the one primary button on a screen, the tab switcher
  and a latched key, and marks links, focus and what is chosen (a check at the
  row's end); amber means *waiting for you* and nothing else; the error colour
  is for failed and for words that end something (*Close*, *Remove this
  computer*, *New topic*). A switch is a rounded rectangle with a square thumb,
  filled when on. A state has its own mark as well as its colour: a speech mark
  (waiting), an open ring, turning (working), a cross (failed), a circle (idle). A page
  has ‹ and its title, a sheet its title and ✕ (a sheet that drills in has ‹
  before the title; a confirmation has no ✕, its *Cancel* closes it). Every
  sheet also closes with a swipe down or Android's Back; its backdrop fades in
  place while the sheet slides. A tab shows its program's own logo (Claude
  Code, Codex, OpenCode; Lobe Icons, MIT), the prompt for a shell, a window for
  anything else. Text colours are held to 4.5:1 on the ground they are drawn on.
- **Phone-first app.** A cold start reopens the pane shown last (a
  `rift://` link or a tapped alert opens its pane) when the computer answers
  during the opening animation; else, and with no such pane, the root is
  *Home*, and with no computer paired the first-run page. Home then shows the
  tabs the phone saw last, without their states, with a row over them that says
  that it connects, or that the computer does not answer and when it was last
  seen, with *Try Again*. For this the phone stores each tab's name, its panes'
  numbers, its agent's name and its pin: no command, no folder, no output (a
  name that can be a command is stored as *Tab 2*). It is removed when the
  computer is unpaired, and *App lock* covers it. The opening
  animation types "rift" after the mark `>▌` by 0.65 s, then the mark glides
  into Home's title by 0.9 s (a reopened pane: a crossfade; with Reduce Motion,
  the finished prompt, then a crossfade). Only with no tabs known does the
  prompt stay, with *Connecting to <name>…*; after five
  seconds, *Couldn’t reach <name>* with *Try Again* and, under it,
  *Continue Offline* (Home, the computer shown offline).
  A long press on the app's icon has *New Tab*, *Last Tab*, *Waiting Questions*
  and *Scan Code* (iPhone). A pane is, top
  to bottom: the top bar, the pane's terminal, then the message box
  with what goes over and under it (a question, the key row).
- **The top bar.** Row 1 always shows, also while you type: ‹ (*Tabs*, with an
  amber count of the tabs that need you on every computer over its corner), the
  tab switcher, *Find* and ⋯ (the pane's menu). The switcher is solid accent:
  the program's logo, the tab's name (cut in the middle), `1/2` on a tab of
  several panes, and ⌄. A tap on it opens *Tabs*; a swipe or fling left or
  right goes to the next or previous tab of the window (past the first or the
  last only a light vibration says there is none: it does not wrap); a hold
  opens *Tabs* too for a tab that has several panes (they are listed under it).
  On iOS a two-finger sideways swipe on the output does the same; one finger
  still scrolls and selects, and two fingers up or down scroll. A screen reader
  gets the tab's name, state, place and panes on the switcher (*Tab api, Needs
  you, 2m, tab 1 of 3, 2 panes*) with *Next tab*, *Previous tab* and *Panes of
  this tab*. Row 2 has the chips: the folder (its icon), the branch, the
  changes (`+4 −1`), then the pane's others while there is room, each opening
  its sheet, and *+N* for those without (*This pane* lists them all); a long branch gives way first. Row 2 hides
  while the keyboard or the key panel is up. The computer is named only when
  something is wrong with it: while it is not connected row 2 says so in the
  chips' place, keyboard or not (*MacBook Pro is offline*, *MacBook Pro · Rift
  quit*), with *Try again* (a screen reader hears "Your programs keep running
  there."), or *Connection* when it refused this phone, and the message box is
  off and reads "Waiting for MacBook Pro" (a long name cut in the middle where
  it does not fit, never "Waiting…" alone). While the
  computer has the pane's full-screen program, the program shows at the
  computer's size with "Remote · MacBook Pro" (a long name gets the room
  the chips leave, half the row at least), and a tap or a scroll takes it.
  *Find* opens the Find bar (below) and lights its glyph; a second tap closes
  it. With the phone on its side under a full-screen program the top bar is one
  short line (the tab, *Find* and ⋯); the program's screen takes the rest, and
  a tap on it brings the keyboard with the key row over it (a program that
  takes mouse clicks gets the tap as a click instead). A pane closed on the
  computer keeps its top bar: "This pane has closed", where it closed, *Other
  pane* (the tab's other pane) and *Tabs*.
  A pane whose program ended and stayed on the computer shows the computer's
  bar as a card in the command line's place, its last output above it:
  "Lost the session service" with *Reconnect*, which connects to the same
  shell again, or "Process exited with code 3" with *Restart*. The pane
  comes back when either side presses it. A view-only phone gets
  the words without the button.
- **The ⋯ menu.** A menu under ⋯: two tiles, *New Tab* and *Split Pane*, then the
  rows *Find* (opens the Find bar), *Select All Output* (selects the pane's
  whole output, with the selection's menu), *Text Size* with its value (a tap
  puts A−, the size and A+ in its row: 60 to 200 %, the zoom a pinch changes),
  *Long Lines* (*Auto*, *Wrap* or *Scroll*, see *Long lines*; not over a
  full-screen program or in an agent view),
  *This Pane* and *Settings*; apart at the end, in red words, *Close Pane* and
  *Close Tab*. *New Tab* and *Split Pane* open the *New tab*
  sheet; the closes ask once when a command still runs there (see *Undo*).
  A tab of one pane has no *Close Pane*, and an item that cannot work (a
  view-only phone, Rift closed on the computer) is dimmed. A tap outside it or
  a screen reader's escape closes it; on a short screen it scrolls.
- **Undo.** A closed tab or pane goes from the phone at once, and a line says
  *Closed “api”* with *Undo* for 5 seconds. The computer closes it only when
  the time ends, so *Undo* loses nothing. The phone sends the close at once when
  the app leaves the screen, and when a second tab is closed. When the
  computer is lost in that time or refuses, the tab comes back and the line says
  that it did not close. A close of the pane on screen goes to the tab's next
  pane, else to the next tab, else to Home; *Undo* comes back to it.
- **Long lines.** A command's output that is wider than the screen either wraps
  or goes on past the edge. *Auto* (the default) looks at the first 20 lines:
  output with columns that line up (`docker ps`, `ls -l`, `kubectl get`, `df`,
  `git diff --stat`, a database's grid) stays whole, and all other text wraps
  (logs, prose, source code, one long key). *Wrap* and *Scroll* do the same to
  every command. Whole output moves sideways under one finger, that block
  alone: its command stays, a fade shows an edge with more behind it, and the
  drag does not change the tab or go Back (iOS keeps its own swipe from the
  screen's edge). The block's header then has a switch after its time, filled
  while the lines wrap; it changes that block only, and holds until the pane
  closes or *Long lines* is chosen again in the ⋯ menu. The row at the top of
  the screen stays there. Rows outside a command's block (a shell without
  Rift's integration) always wrap. A copied row is one line either way, and
  *Find* moves a block sideways to a match.
- **The bottom of a pane.** Top to bottom: an agent's question (see *Needs
  you*) and *Next waiting*; the message box; the key row when it shows.
- **Find.** *Find* (the top bar's glyph, the ⋯ menu, *This Pane*, or *Find*
  in a selection's menu, which starts with the selection's first line) puts the
  Find bar in the message box's place and hides the key row: a field with the
  count of matches at its end (`2/12`, `0/0` when nothing matches) and a ✕ that
  clears it, ↑ and ↓
  to the previous and the next match (Return takes the previous: from the
  newest up the output; both wrap) and *Done*. It finds in the whole output the
  phone holds, scrollback included, ignoring case. Every match is tinted with
  the theme's yellow (the tint thinned per theme until the text over it keeps
  4.5:1) and the current one is solid yellow, the view scrolled to it. *Done*
  closes Find, clears the marks and goes back to the newest output. A screen
  reader hears the count in words ("2 of 12 matches", "No matches"). A
  view-only phone has a line in the message box's place ("View only: this
  device cannot run commands here.").
- **Hardware keyboard.** While a hardware keyboard is connected (iOS) the key
  row hides, the keyboard having the keys, and the line under the message box
  says "⌘T new tab · ⌘[ ⌘] tabs": ⌘T opens the
  *New tab* sheet, ⌘[ and ⌘] go
  to the previous and next tab like a swipe on the tab switcher (none past
  either end), with a field focused or none, while the pane is on top. A hardware
  Return sends and Shift+Return starts a new line; ctrl/alt combinations,
  Esc, Tab and F-keys typed in the field go to the pane. Android has no ⌘
  shortcuts.
- **The key row.** One row under the message box: the arrow key
  first, six keys, *fn* last, every key the same width (it never scrolls
  sideways; a set with fewer keys leaves its slots empty, so *fn* stays at the
  end). It shows over the keyboard always and, with the keyboard closed, while
  its switch is on (*Show with keyboard closed* on the Keys page; on by
  default). It hides while a hardware keyboard is connected. The six keys come from one of three sets, chosen automatically
  from what the pane runs and following it as it changes: *Claude* for a
  coding agent (on either screen), *Full screen* for any other program on the
  alternate screen (vim, htop, less), *Shell* for everything else. The defaults
  are Shell: esc, tab, ctrl, alt, `|`, `~`; Claude: esc, ctrl, tab, `/`, `@`;
  Full screen: esc, ctrl, `q`, `/`, F9. A set stored at the defaults the row
  had before *fn* takes the new ones; a changed set is kept (its first six).
  The *arrow key*: hold it and slide, and arrows go in that direction,
  repeating faster the further the finger goes (every 220 ms just past an 8 pt
  dead zone, every 35 ms from 64 pt on) until it lifts, anywhere, or the app
  leaves the foreground; a round pad over the row shows the direction. A tap
  (under 350 ms, never leaving the dead zone) leaves the round pad open: a tap
  on one of its four arrows sends it; a tap on the arrow key or the screen
  closes it. A screen reader gets an action per arrow. ctrl, alt and shift are
  latched: a tap fills the key with the accent, with a small vibration, for the
  next key or letter (ctrl then C is one chord, also from the phone keyboard),
  a double tap locks it (a bar under the key) and a tap lets it go; a screen
  reader hears them as selected. *Hold a key* (450 ms) to open the *Keys* page on the pane's set; the screen reader's *Edit the key row* action does
  the same. The page opens when the finger lifts, so its first tap counts.
- **The key panel (fn).** *fn* puts every key in the keyboard's place, under the
  key row; a second tap on *fn* takes the panel away. Its tabs are *Control* (⌃C interrupt,
  ⌃D end input, ⌃Z suspend, ⌃R history, ⌃L redraw, ⌃A line start, ⌃E line
  end, ⌃U clear line, ⌃W delete word, ⌃K delete to end, esc, tab: the word
  under a key is its one name, the one the key row, the Keys page and a screen
  reader use), *Letters*, *Move*, *Fn* (F1–F12) and *Symbols*; the last tab is
  kept. *Letters* has the digits, a to z, shift and `/ . -`: a tap sends that
  key to the program at once, without Return, and the message box keeps its
  text. With *ctrl* held the letters show what they send (*^X*), so ctrl, x, y
  is three taps for a program that asks for ⌃X and then y. Shift holds for one
  letter. Its
  bottom row is *ABC* (the keyboard comes back), space, delete, return and
  *Edit row* (the *Keys* page). On *Letters*, space, delete and return go to the
  program as the letters do. On the other tabs they write in the message box:
  delete takes the character before the cursor, or is Backspace to the program
  with nothing typed. A tap on the screen closes it. Under a program with its own keys (vim,
  htop) *ABC* gives the screen the keyboard.
- **Instant typing.** Over a slow connection a letter you send to a program
  (the *Letters* page, a hardware keyboard, a program with its own keys) shows
  at once, before the computer answers, and Backspace, ← and → act at once too.
  It works as on the computer ([features.md](features.md#ssh-profiles), *Instant typing
  echo*), with two differences: it has no setting, and it works in every
  program, because the phone's own connection can be the slow part. It starts
  once an answer takes longer than 30 ms. A letter without an answer after
  250 ms (or twice the usual delay) is underlined. A password never shows. The
  letters are only drawn: copies, blocks and the stored screen hold what the
  program printed.
- **Putting the keys away.** While the keyboard or the key panel is up, a tap on
  the screen only puts it away: it is never a click for a program that tracks
  the mouse, nor brings the keyboard back. Under a program with its own keys a
  tap the program does not take as a click brings the keyboard.
- **↓ to the newest output.** *↓* goes back to the newest output and follows it,
  also while the view still glides from a flick.
- **The Keys page** (a hold on a key, the key panel's *Edit row*, Settings ›
  *Keys*). The three sets over the row as it will be (the arrow key first, six
  places, *fn* last); a tap on a key in it takes it out. "Row is full. Tap a
  key to take it out." (or "Room for N more. Tap a key below.") and *Reset* (back to the set's defaults); the switch
  *Show with keyboard closed*; then every key a row can hold, grouped (Control,
  Move, Fn, Symbols, More), the row's own in the accent. A tap adds a key at
  the end or takes it out; a seventh is refused with "Row is full: remove a key
  first". Every change is saved at once. Opened from a pane it starts on that
  pane's set. *Paste*, *+Tab* and *+Pane* are keys to add, not defaults;
  *Paste* is also in the message box's **+**.
- **The message box.** One line: **+** opens a small menu over it (*Photo*, *Camera*,
  *File*, *Paste*; the plus turns into its ✕), then the field (*Run a command*
  at a prompt, *Message Claude* for an agent) with its *Send* button, filled
  with the accent only when there is something to send. While a coding
  agent is working and nothing is typed, *Send* is ■ *Stop*, which sends ⌃C. Until
  the computer has what was sent, *Send*'s arrow is a turning ring. An answer that
  is late while the connection lives is waited for; only 45 s without one, or a
  lost connection, says that it may not have gone through.
  The keyboard comes and goes with the field and *fn*; there is no separate
  keyboard button. At a prompt the phone keyboard's
  Return is a new line and only *Send* sends; a command is one line, so a
  field with line breaks says so and *Send* stays off. At a prompt *Send*
  runs the command at once; Settings ›
  *Ask before running* (off by default) shows the
  confirmation first. Suggestions (the desktop's completions and this pane's
  history, the first marked; Return takes it at a prompt) show only while
  text is in the focused field, never for a coding agent. While a program runs
  the field says who it types to ("Message npm"; a long name is cut in the
  middle, never dropped). A coding agent's pane and a shell's prompt send words plus
  Return. A program with its own keys (vim, htop) has no box with the phone
  upright; on its side the box shows "Type to the program":
  its *Send* types the words into the program with no Return after them; a Return
  (the soft keyboard's Return in the box, the key row's ↵, a hardware Return)
  types the words in and then presses Return, and with an empty box is the
  program's Return alone; a tap on the program's screen still brings the
  keyboard and types raw. Repeated taps while authentication or a send is
  pending send the command only once. Leaving a command or answer screen while
  authentication is pending prevents the send, even after returning to that
  screen. A command already sent keeps running; its late acknowledgement
  preserves the screen you returned to. Pending tab, pane and pairing actions
  also leave your subsequent navigation alone. Cancelling a confirmation opened
  from a chip's sheet returns to that sheet; a successful run returns to the
  pane.
- **Home** (the root page when no pane is open; ‹ in a pane). Titled *Tabs*
  after Rift's mark (the opening animation's mark glides into it); at the right
  the computer whose tabs it shows, with its round trip or what it is doing
  (*MacBook Pro 3ms*, *Connecting*, *Offline*, or its refusal in red), and the
  gear to *Settings*. The down arrow after the computer's name shows that a tap
  opens *Computers*, a sheet over the tabs; a tap on one there closes it and
  shows that one's tabs. Home starts with the computer whose pane was open last (else the first one reached). Under the title a menu
  filters the tabs by state (*All · 12*, then *Waiting*, *Running*, *Failed*
  and *Idle* with their counts; a state no tab is in is left out), and two
  buttons choose a list or a grid, kept on the phone. In the list a tab
  has its program's logo, its name and, under it, what it is doing: the question
  it asks, the command that failed and its exit code, a coding agent's session,
  the command that runs or ran last. The row ends with its state: *Waiting*,
  *Failed*, how long it has run, or *Idle* and for how long (an agent's time
  counts from when the phone saw it begin or stop). With up to four tabs a row
  also shows its last output on the terminal's ground: a question's answers, or a
  running program's last line. From nine tabs on a row is one line. In the grid, two columns, every tab is a small screen of
  its pane, its lines at the bottom as in the terminal, with its name under it. The tab open last is on a lighter ground
  in both views. A tap opens a tab; a question is answered there. A
  row slides left over its *Close*, which asks first while a command runs. A
  hold, in both views and in *Tabs*, shows the tab's last lines over a menu:
  *Open*, *Split Pane*, *Move Up*, *Move Down* and, apart and in red, *Close
  Tab*; a screen reader has the menu as an action. In the grid the held tile
  stays in its place with the menu beside it, and the moves are *Move Earlier*
  and *Move Later*. Docked at the foot, over the keyboard while it is up: *Search
  Tabs* (names, commands, folders) and +, the *New tab* sheet.
  While something is typed the first row is *Run “…” in a New Tab*, which runs it
  at once in a new shell when it is tapped. Return only searches: it puts the
  keyboard away and leaves the matches. With no match, *Clear Search* shows all
  tabs again. A computer that cannot be reached keeps its last tabs under a row
  with its reason and *Try Again* (with no tabs known, the reason stands in
  their place; *Open Connection* when it refused this phone). Only the
  rows in view are drawn, so a hundred tabs open as fast as ten.
- **Tabs** (a sheet over the pane: a tap on the tab switcher, a hold on it,
  *This pane › Tabs*). Its header has + (the *New tab* sheet) and ✕; under it
  the pane's computer's tabs in its order. A row has the program's logo (a
  split tab: the split mark), the tab's name (cut in the middle; its folder
  under it only when two tabs share a name) and its state's mark unless it is
  idle; the tab on screen is on a lighter ground. A tab of several panes has a
  button per pane on its line, each with its program's logo (bright for the pane
  on screen) and its state's mark; past four panes, the first three and *+N*,
  which carries the most urgent mark among the panes it hides. A tap on *+N*
  unfolds every pane, numbered, under the row; its chevron
  (*Fold panes*) folds them. A tap on a row
  goes to its pane (the one on screen only closes the sheet), a tap on a pane's
  button to that pane. A tab slides left over its own *Close*; a hold on a
  pane's button closes that pane. From six tabs, *Filter tabs* sits under the
  title. Hold a tab for its menu (see *Home*), or hold it and drag it among the computer's tabs, pinned or not, to
  reorder the desktop window's tabs (the tab bar follows, ⌃⇧← / ⌃⇧→ order; a
  pinned tab stays among the pinned and a grouped one in its group, other
  windows' places are refused), with a small vibration when it lifts. The whole
  list only: a searched one has no drag. Screen readers get *Close*, *Move up*
  and *Move down* on each row, and *Close*, *Move left* and *Move right* on
  each pane (the pane exchanging its place in the split layout). A desktop
  without the `move` feature shows no drag; a view-only phone, neither drag nor
  *Close*.
- **Computers** (a sheet over Home: the computer in its header). Each paired
  computer: its icon in its state's colour, its name, *N need you* when some do, how it is reached
  with its round trip and tabs (*This network · 3ms · 4 tabs*), and *Try
  again* beside one that cannot be reached; the one in view has a check. A tap
  shows that computer's tabs on Home; a hold, or the screen reader's *Computer
  settings* action, opens its page. *Add a Computer* and *Paste a Pairing Link*
  stay at the foot while the list scrolls. Settings › *All computers* is a page
  of its own: the same two rows, then each computer, a tap opening its page.
- **A computer's page**, titled with its name: *Name* (edited in place; the name
  stays on this phone over the one the computer sends, and an empty name goes
  back to the computer's own), *Connection* (how it is reached, a tap opening
  the Connection page), *Speed test* and *Notifications*; then *Details*:
  *Access*, *System*, the *Theme* it sends, *Paired* and the *Key* in groups of
  four; then *Remove this computer* in red, which asks first in a sheet
  (*Remove* over *Cancel*).
- **Connection** (a page) lists each path in its card (*192.168.1.15 · in use · 2ms*,
  the one in use ticked), the pane's steps while it opens (*Reached
  studio-mac on this network*, *Opened this pane*, *Loading the screen…*), the
  round trip and typing delay, and *Test again* while connected (it connects
  again, this network first). Its primary button at the foot is *Run a speed
  test*, or *Try again* when the computer cannot be reached. *Speed test*
  shows the verdict, a bar each for the round trip, the typing echo and the
  scroll frame time, then the live round trip, traffic each way, screen updates
  per second and the measured delays from typing or scrolling, after a second
  without input, to the next screen update; *Run again* starts the counts over.
  Pushed over a sheet (This pane), these pages open full screen above it.
- **The New tab sheet** (Home's +, the + of *Tabs*, ⌘T, the ⋯ menu's *New
  tab* and *Split pane*). Titled *New tab* (*Split this tab* from *Split
  pane*). The folders first: the pane's own (from Home, the computer's active
  pane's), chosen with a check, then the computer's last 5 folders tabs and
  panes were started in from the phone (kept on the phone, dropped on unpair;
  two of one name show where each is), then *Browse…*, which walks the
  computer's folders in the same sheet (*Parent folder*, ‹ back to the recent
  ones; a desktop without `dirs_path` opens *Change folder* instead). Under
  them a tile each for *Shell*, *Claude*, *Codex* and *OpenCode*: a tap starts
  it in the chosen folder, with no other step. A folder other than the pane's
  own is entered with `cd <folder> &&` before the program (a `cd` that fails
  stops there). The program runs once its shell shows a prompt (an older computer
  answers `busy` until then; the phone tries again for a few seconds). A
  command typed on Home runs at once in a new shell, in the current folder.
  With *Ask before running* on, the sheet shows *Run … on …?* with the command
  first; Face ID applies as to any run. With Rift closed on the computer the
  sheet is the *Open a tab* step (a shell only); a computer that is offline and
  a view-only phone get a note instead. When it started, the phone goes to the
  new pane, with a toast naming the phone on the desktop.
- **A new tab says when its shell is ready.** A line under the output reads
  *Starting zsh…* until the first prompt, then it is the prompt: the folder,
  the Git branch, `❯` and a cursor. It is empty while a command runs and keeps
  its place, so the output does not move; an agent and a full-screen program
  have no such line. After 5 s it counts the seconds and says that the shell's
  startup files take long. A command sent before the prompt shows as waiting
  and runs one time when the shell is ready. When the shell ends first, the
  pane says *zsh did not start.* with its exit code and last lines, *Try again*
  (a new tab in the same folder, the waiting command in its message box) and
  *Close tab*. For a shell without Rift's integration (sh, a remote shell) the
  line goes away after a moment, because the computer cannot see its prompt.
  An older computer shows no line.
- **This pane** (⋯ › *This pane*, or the *+N* after the top bar's chips). One
  sheet for the pane: every prompt chip as a row with its value (the folder,
  the branch and the changes first, each opening its sheet), *Memory and CPU*
  (what this pane's programs use, `2.1 GB · 140%`; absent for a pane on a
  server), *AI limits* (how many AI accounts the computer has; absent for an
  older computer), the computer (its
  state's dot; opens *Connection*), *Open a local page*, *Tabs*, *Find* and
  *Notifications* (for all of this computer, as on its page), and *Text size*
  under a full-screen program (− / size / + and *Reset*; one adjustable control
  for a screen reader). *Split*, *New tab* and the closes are the ⋯ menu's, not
  this sheet's. *Memory and CPU* opens a list in this sheet's place: every tab
  of the computer, the heaviest first, with the total under the title. A tap
  goes to the tab. The order stays while the list is open. The computer
  measures only while one of the two is on screen; an older computer shows no
  row. Each of these pages opens in the same sheet, with ‹ back to *This Pane*;
  the same page from the top bar's chips has no ‹. *Find* closes the sheet and opens the pane's Find bar. Toasts
  are one neutral line, centred 12 pt over the message box (or over the bottom
  of the screen where there is none).
  *AI Limits* shows each AI account of the computer with
  its address, when it was read, and a bar for each limit (what is used, the
  reset, a mark where an even use would be now, and *Runs out …* when it ends
  before the reset). A limit from 90% is amber. The computer's own settings
  choose the words. Accounts are added on the computer (Settings › AI limits).
  The sheet asks again every 30 s while it is open.
- **The terminal, selection and links.** Every pane is the computer's
  terminal, drawn by the Rust core: the pane's whole scrollback as the desktop
  keeps it (its `scrollback`, at most 5,000 rows sent when the pane opens), a
  long result readable from its first line to its last, a full-screen program
  (vim, htop) at the phone's size in the same view. Output shorter than the screen sits at its bottom, over the message
  box. Each command is a block in the desktop's block anatomy: a hairline over
  it, the command on a band after its gutter mark (green `❯` after exit 0,
  red ✕ after a failure or ⌃C, an accent ring while it runs) with its result
  and time at the right (`exit 1 · 4.80s`, the elapsed time in the accent
  while it runs), then its output. The header stays at the top of the screen
  while the output of a block taller than the screen scrolls under it. A failed or interrupted block has the
  error wash. A full-screen program's block that left no rows (`claude`,
  `vim`) says *full screen · no output kept*. The shell's open prompt at the
  end is not drawn: the message box is the input. A pane opens at its newest output and stays there
  as output arrives; scrolled up it stays put and ↓ (*Newest output*) in the
  bottom right corner goes back to the newest line. A tap on output puts the keyboard away (a program with its own keys
  takes the tap as a click or a keystroke instead). A hold selects the word
  under the finger, with an accent knob at each end, taken within 44 pt;
  dragging the hold or a knob widens the selection with the system's
  magnifier over the finger (iOS 17 and later), gone when the finger lifts.
  On iPhone the system's own menu then stands at the selection, with *Copy* (the selection to the clipboard), *Insert* (into the command line, its lines joined by spaces;
  only where something can be typed), *Find* (the Find bar with the
  selection's first line), *Select All* (the whole scrollback), *Share…* and,
  for a few words, *Look Up*. It goes while the output scrolls or a knob moves and
  comes back after. On Android a bar at the foot, in place of the message box and
  its keys, has *Copy*, *Insert*, *Find* and *All*. A tap elsewhere,
  or Android's Back, ends the selection; while text is selected a sideways
  drag never goes Back. On the screen, http(s) addresses are found as the
  desktop finds them (a long one the program wrapped onto the next rows
  included) and drawn underlined in the accent; a tap on one opens it in the
  phone's browser (before a program that tracks the mouse gets the click, and
  without raising the keyboard), and a screen reader's row with a link opens it
  on activate. A program's screen keeps the computer's ground under its text
  whatever theme the phone draws with. The folder chip opens what the desktop's chips do (feature
  `chips`): folders (`cd`; with `dirs_path`, *Parent folder* and a folder open
  in the sheet, the pane's own marked *you are here*, and one button runs `cd`
  to the folder shown), local branches (`git checkout`) and the code review
  panel's changed files, each with its diff; the names are shell-quoted; it
  shows the folder and branch the desktop computes for its own chips (feature
  `git`). A `cd` or a `git checkout` from these pages closes the sheet and lands on the pane.
- **The computer's local pages on the phone** (feature `tunnel`). A tap on a
  `localhost` link in a pane (`http://localhost:5173`, `127.0.0.1`, `0.0.0.0`,
  `[::1]`, any port) opens that page of the computer in the phone's browser
  sheet (Safari on iPhone, the default browser's custom tab on Android), over
  the same connection as the pane, Wi-Fi or relay. *Open a local page* (in *This pane*)
  lists the pages the open pane printed (a dev server's "Local:"
  line) and takes any port. The app listens on the phone's own loopback, on the
  same port number when it is free; each connection the browser makes there is
  carried to that port on the computer's loopback, never to another machine.
  Only a phone paired with full control (a view-only phone is refused), and
  only from a computer whose Rift serves it; the listener stops when the sheet
  closes. Live reload over a WebSocket works like any other connection.
- **Themes on the phone.** The app has two themes of its own, *Dark* (the
  default) and *Light*, and can wear any builtin desktop theme. *Settings ›
  Appearance* chooses one of: *Match this phone* (Light by day, Dark at night),
  *Match* followed by the computer's name (its theme, feature `theme`: the
  welcome carries the theme the windows use, and a change in Settings,
  `config.toml` or the system's light or dark reaches the phone within two
  seconds; with several computers a pane uses its own computer's theme, Home
  and Settings the last one opened), or a theme from the grid, *Dark* and
  *Light* first. The choice stays on the phone; the computer keeps its own. A
  phone updated from an older app keeps its choice; one that had picked Dark
  Default or Light Default gets *Dark* or *Light* once. The theme colours the
  whole app, not only the terminal. Every text colour is held to 4.5:1 on the
  grounds the app draws it on; a token that falls short is lifted toward the
  text colour. A computer without the feature leaves *Match* on the last theme,
  *Dark* the first time. A full-screen program's screen keeps the computer's
  colours, which its frames carry.
- **Needs you (answering from the phone).** The desktop tells the phone
  when a pane's running command waits for the user (feature `waiting`): a
  line read without echo (`sudo`, `ssh`, `read -s`: the terminal's echo
  off in line mode, read from the PTY, or the session service for durable
  sessions; or a cursor line that reads like a password prompt), a coding
  agent's menu on the screen's last rows (Claude Code and Codex: the
  question, the entries under the `❯` / `›` selector, numbered or not, an
  entry wrapped on a narrow pane joined whole, whether the agent or the
  terminal wrapped it, and up to 12 lines above the question), or an unread "needs your input" for
  the pane in the attention center (until anything is typed into the pane).
  An `operate` phone answers with arrow keys from the selected entry and
  Enter, "No" can carry what to do
  instead, and a password is typed (never shown, logged or kept on either
  side). Each answer is ordinary input: the desktop shows its toast and the
  pane goes on. The question shows as a card above the message box (which then says
  *Or type an answer*), never over the screen. A tool's approval heads it with the
  waiting mark, *Claude needs your OK* and the tool's name (*Bash*), then what it
  would run or change in a code well (`git push origin main`); any other question
  says who asks and the question (*Claude Code asks*, at most three lines). A tap
  on the head opens the whole question on the answer page, with its file and
  changed lines, *Full diff* for *A change in full* (a page with the hunk header
  and every line of the change) and the keys Esc, ⇧Tab, ↑, ↓. The card and the
  answer page show the same options: full-width rows in Claude's own words
  (without its key hints such as *(esc)*), numbered. The option that asks for a reply (*No, and tell Claude what to do
  differently*) opens a field under it only once it is chosen (*Tell Claude what
  to do differently…*; Return or the send button sends, and an empty reply
  sends the option alone). Past a third of the screen the options scroll. A
  password prompt on an `operate` phone turns the message box into a secure
  field with a lock (*Password for sudo*: dots as it is typed, Return or the send button sends) and hides the key row; *Cancel* after the field sends ⌃C, so the program stops asking and
  the message box comes back; nothing typed there is shown, kept or logged. The tab
  switcher's spoken label says how long it has waited (*Needs you, 2m*). *Next waiting*: while a question
  shows, and after it is answered for as long as the pane is on screen, a row
  *Then api asks · 1 more waits* (*N more wait*; every other waiting
  question counts) leads to the oldest waiting question on any connected
  computer, which opens in its pane, replacing this one; one answered
  elsewhere meanwhile is never opened, and with none left there is no row. The
  row is not shown while the keyboard is up, while the keys are edited or with
  the phone on its side under a full-screen program. A question the card does
  not answer (an agent's *needs your input*, or any question on a view-only
  phone) is a strip under the header instead: who asks, the prompt and *Answer*, which opens the
  answer page.
  The phone alerts when a question starts: the alert is shown 5 seconds later
  (the system's own timer, so it fires even while the app is suspended) and
  cancelled when the question goes, so a question answered at the desk
  within those seconds never alerts. With *Show the command* off (Settings ›
  Notifications, the default) no alert and no *Live Activity* says a command, a
  question, an answer or an account's address: *Claude Code is asking* / *api ·
  MacBook Pro*, *Command Failed* / *api · MacBook Pro* / *Exit code 101 after
  8.4s*. A question's alert then has no buttons, because they quote the program: a tap opens the question.
  With it on, the alert's buttons are the program's own choices in its own words, as the card shows
  them, each on one line: past 36 characters cut in the middle so its start and end
  stay (*Yes, and don't ask…nds in ~/code/api*); at most 4: with five or more, the first
  three and the entry that asks for a reply. That entry (*No, and tell Claude…to do
  differently*) takes a typed reply in the alert itself
  (*What should it do instead?*, *Send*; an empty reply sends the No alone), and
  a tap on the alert opens the question. Alert actions open the app and ask for
  Face ID as before. Blocked agents' alerts are *Time Sensitive*, which needs
  a paid Apple Developer account: a build without one (the free personal team,
  `RIFT_NO_APNS=1`) posts ordinary alerts. The lock screen's one *Live
  Activity* counts *N need you · N working*: the questions on computers whose
  notifications are on, and the commands run from the phone still working whose pane is not asking; its
  line is the tab of the newest question, else of the newest working command (with
  *Show the command* on also the question or the command: *api: Create file docs/json.md?*), with *Answer* (opens that pane) in amber while
  something needs you; with nothing waiting it ends at once, and one left
  without an update for an hour (the app closed) reads *Open Rift to see what
  waits now*.
- **Completion and history from the phone.** A pane's suggestions ask the desktop (feature `complete`) for what its
  command line would complete for the typed line (the same completion
  providers, each result the whole line with its kind) and for the
  commands that ran in the pane before (its blocks newest first with when
  they finished, then its command-line history and the imported shell
  history), bounded to 50 each.
- **Running list.** With feature `running` each pane running a command
  carries when it started and the screen's latest line, so the phone
  can say what works without following every pane. A coding agent (Claude Code,
  Codex) also sends its name for the session (its title without the status
  mark) and whether it waits at its own prompt, so the phone titles the
  session by it and tells an agent that waits from one that works.
- **Security.** Traffic is end-to-end encrypted (Noise XX) and the phone pins
  the desktop's key; see [mobile-threat-model.md](mobile-threat-model.md)
  and the wire format in [remote-protocol.md](remote-protocol.md).
- **CLI.** `rift-terminal remote pair [--view]` prints the QR code and link
  in the terminal, `remote devices` lists devices, `remote revoke ID`
  revokes one, `remote permission ID operate|view` changes one,
  `remote history [--limit N]` lists connections, `remote [--listen ADDR]`
  runs a gateway in the foreground, and `rift-terminal relay [--listen
  ADDR]` (or the standalone `rift-relay` binary) runs a relay
  (`0.0.0.0:8790`; `--trust-forwarded` behind a proxy).
- **The app** (`mobile-next/`): tries the computer's own addresses first and,
  when none of them answers within 250 ms, the relay beside them (the first
  of the computer's own addresses that opens takes over, also from an open
  relay connection), reconnects at once when the phone changes networks
  (moving home upgrades to the direct path), checks an open connection when
  you come back to the app (no answer within 2 seconds: it reconnects at
  once; an image going out keeps its own time), retries an unreachable computer 5 times
  (0.5 s doubling to 10 s; *Computers* counts *retry 2 of 5*) and then stops
  (*Can't reach it · stopped after 5 retries*, with *Try again*, also on Home; and the Connection page puts a refused connection
  in words: "Nothing answered: is Rift open, with Remote access on?"): it tries
  again every 30 seconds while the app is open, when you tap *Try again*, when
  the phone is back online and when the app opens. When the computer quits
  Rift it says so first (`closing`,
  `docs/remote-protocol.md`): the computer reads *Rift quit on this computer*
  with *Try again*, and it tries every 30 seconds while the app is open; when
  Remote access is turned off there while Rift runs, it reads *Remote access
  is off on this computer* with how to turn it on, and tries the same way; a
  computer that refused the phone (*Pair again*, *Key mismatch*, *Update
  Rift*) shows that in red on Home, Computers, Settings, its page and
  its tab list, whose tap opens Connection (*Pair again* there opens the
  camera); when an update restarts Rift it
  reads *Updating Rift · back in about a minute* ("Nothing is wrong"), and
  the app reconnects every 3 s for up to 3 minutes without counting those
  tries against the 5. A connection that drops, as it
  does each time the phone suspends the app, is reconnected in silence for the
  first 5 seconds on screen: the pane, its chips and Home's tabs stay as they
  were. After that, while a pane is not live, it keeps its screen, dimmed,
  and the top bar's second row says so (its *Try again* tries now). A computer whose window is too busy to send the pane is
  asked again every 2 seconds. A computer that is connected but has not sent the pane yet gets a line
  over the message box: *Taking longer than usual*, "This is the screen from
  9:38." (the phone's clock) and
  *Try again*. A tap on the line opens *Connection*, which holds the steps (reach the computer, open the
  pane, get its screen). The screen of each pane is also kept on the phone
  (at most 64 KiB each, 24 panes and 1 MiB in all, the oldest dropped first;
  a file the app did not write for that pane is deleted, never shown), saved at
  most every 10 s while the pane is live and at once when the connection drops
  or the app leaves the foreground, so a pane opened after a launch with the
  computer out of reach shows its last screen, dimmed with its time, until the
  computer's own comes. The stored screen keeps its command blocks (those on
  its rows, in the list format of the stream's block marks, at most a quarter
  of its bytes) and which of them were selected (at most 64); a stored list
  that does not parse drops the whole screen. A selected block stays selected
  across a fresh repaint and when the pane's view comes back (another tab
  shown in between), known by its command and how many newer blocks ran the
  same one. The stored screen is dropped when the pane closes on the computer or
  the computer is unpaired. A message typed while a program runs in the pane
  and the computer is out of reach (the field says *Message Claude · sends
  later*) waits above the field (*waits*, a ✕ to take it back into the field),
  up to five per pane, and goes in order once the computer is back, exactly
  once and only while that program still runs there; one that fails, or whose
  program ended (at a prompt it would run as a command), goes back into the
  box with the reason. It is kept for the app's run only. It shows *Offline* without retrying while
  there is no network, closes its connections 30 seconds after going to the
  background (3 minutes while a command run from the phone is waiting to be told; Android 15+ and iOS
  may cut them sooner, and it reconnects on return), and can require
  Face ID / fingerprint on launch, after 5 minutes away (Settings › *App lock*; the
  lock screen shows Rift's mark, a line for where the tabs are, and *Unlock with Face ID*: "Your
  tabs stay connected." while a computer's connection is open, "Your tabs keep running on your
  computer." (or "computers") while none is, no line with no computer paired), and (with
  *Ask before running* on, Settings › *Confirm with Face ID*) before running
  commands. Settings has *Computers* (each with where it is: *This network · can run
  commands*, *Can't reach it*; past a few, *All computers*; then *Add a computer*), *This phone*
  (*Name*; *Appearance*; *Text size*: A− / size / A+, the zoom every pane starts at, kept across
  launches and changed by a pinch or ⋯ › *Text size* too; *Keys*, the key row's three sets;
  *Notifications*; *Haptics*: the app's own ticks on a hold, each word a selection handle steps to, every copy that lands, a lifted row and a held key), *Safety*
  (*App lock*, *Ask before running*, *Confirm with Face ID*) and *About Rift* (the version,
  updates, what's new, earlier versions). With Reduce Motion
  every page crossfades instead of sliding. The app asks to post alerts once a computer is
  paired (and at launch while a paired computer's alerts are on), since its *Needs you*
  alerts are on from pairing. A computer's page: see *A computer's page* above (rename, system, paired, key,
  *Connection*, *Speed test*, *Access*, *Theme*, *Notifications*, *Remove this computer*). With a push token it hands the computers, they alert through the
  Expo push service while the app is closed (`mobile-next/README.md` › Push and ntfy).
  Settings › Notifications › *Push alerts* › *Alerts through ntfy* also posts them to a random ntfy topic (ntfy.sh
  or self-hosted), which the free ntfy app shows: no push setup needed.
  A coding agent's turn you asked to hear about (the Rift plugin's
  `/rift-notify`, [Agent plugins](features.md#agent-plugins)) alerts every
  device that takes alerts once, as *Notify me* does: "Claude Code · done"
  or "… · failed", its answer (a failed turn: its error), secrets masked, below only with *Show the command* (else the
  computer and tab). The gateway reads them from the windows with
  `remote-agent-alerts` (`{"cmd":"remote-agent-alerts","since":3}`).
  If saving its server address fails, the typed address stays available to
  correct or retry; the previous saved server remains in use.
  Settings › Notifications › *Commands I ran here* (on by default) asks to be
  told about every command run from the phone. On the first request, the
  notification permission dialog finishes before confirmation closes;
  declining notifications does not cancel the command. For other commands, *Other
  commands* chooses *Nothing*, *Failures* or *Everything*
  and *Only if it ran longer than* how long a command must run (10 s – 5
  min); each computer's page (Settings › Computers) and *This pane* have a *Notifications* switch that turns its notifications off; a command run from the phone still notifies
  while *Commands I ran here* is on. *AI limits* › *A limit reaches 90%* (on by
  default) alerts once for each limit of the computer's AI accounts, until it
  resets (the account's address only with *Show the command* on); a tap opens the *AI limits* sheet. A computer's notification preference changes only
  after the phone saves it; a failed save shows an error and leaves the
  control available to retry. A failed Unpair also leaves a retry path.
  Settings keeps an unsaved phone name available after a failed save, and a
  completed save never replaces a newer edit still being typed.
  When iOS does not let Rift send alerts, *Notifications* starts with
  *Notifications Are Off* and *Open Settings*, and its choices are dimmed.
  The hidden *Diagnostics* page (`rift://diagnostics`) shows a sample of each, made on the phone
  and needing no computer: tiles post the alerts (*Finished*, *Failed* with its
  last line, *Agent asking* with the agent's own buttons and typed reply,
  *Password*, *Needs input*) worded and drawn as the real ones, after the same
  permission prompt; a sample's tap or button opens and sends nothing; tapping a tile again replaces its alert. *Send
  failed* ("No answer from …"), *Offline* and *Reconnecting* show the in-app
  message in place for four seconds, and *Haptic* plays the copy tick.

## Decisions taken

Noise XX over WebSocket; QR pairing that carries the addresses (no mDNS);
the topology, blocks and screen as the versioned protocol in
[remote-protocol.md](remote-protocol.md); per-device `operate` / `view`
permissions; a Rift-operated opaque relay (the public one by default,
self-hostable), with private networks such as Tailscale through the address
list; the screen of full-screen programs rendered by the phone (Phase 3).

## What remains

1. Discovery on the local network (mDNS); pairing works without it.
2. Finish alerts while the app is closed on real devices: needs the Expo,
   APNs and FCM accounts.
3. Snapshot, live streaming, disconnect and reconnect on physical iOS and
   Android devices.
4. A security review before an internet-facing release.
