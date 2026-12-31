# Changelog — Rift for iPhone and Android

User-facing changes of the phone app, newest first. Each section is a native
build (`## <version> — <YYYY-MM-DD>`) or an over-the-air update to one
(`## <version> · update <N> — <YYYY-MM-DD>`); an update's summary is the
message its download carries. Items use `### New`, `### Improved` or
`### Fixed` sections of `- **Title** — text`.

## 0.19.0 · update 2 — 2026-12-31

An arrow beside the computer's name shows that it opens your list of computers.

### Improved

- **Switch computers** — The name of the computer above your tabs has an arrow.
  Tap it, and your computers open in a sheet over the tabs. Tap one to see its
  tabs.
- **Add a computer** — *Add a Computer* and *Paste a Pairing Link* are in the
  same sheet.
- **All Computers** — The list in *Settings* opens the page of each computer.

### Fixed

- **Large text** — A long computer name and the red reason beside it are no
  longer cut off in the list of computers.

## 0.19.0 · update 1 — 2026-12-27

Hold a tab in the grid, and its menu opens beside it.

### Fixed

- **Hold a tab in the grid** — The tab stays in its place with the menu beside
  it. Before, a large card that was almost empty covered the other tabs. The
  menu says *Move Earlier* and *Move Later* there.
- **Hold a tab in the list** — The preview is as tall as its text.

## 0.19.0 — 2026-12-27

Your tabs show at once when you open Rift, and a closed tab has Undo.

### New

- **Undo** — A tab or pane you close has *Undo* for 5 seconds. If the computer
  is lost in that time, the tab comes back.
- **Hold a tab** — See its last lines, and open, split, move or close it.
- **Selected text** — The iPhone's own menu has *Copy*, *Insert*, *Find*,
  *Select All*, *Share…* and *Look Up*.
- **App icon menu** — Hold the Rift icon for *New Tab*, *Last Tab*, *Waiting
  Questions* and *Scan Code*.

### Improved

- **Start** — Your last tabs show at once, also while your computer does not
  answer.
- **Search** — Return only searches. Tap the first row to run what you typed.
- **Large text** — Text grows to 200% on every page. *Bold Text* and *Increase
  Contrast* work too.
- **This Pane** — Its pages open in the same sheet, with a way back.
- **Notifications** — The page says when iOS does not let Rift send alerts, and
  opens the settings.

### Fixed

- **Private Lock Screen** — With *Show the command* off, no alert and no *Live
  Activity* shows a command, a question, an answer or an account's address.
  Update Rift on your computer to 0.53.0 too.

## 0.18.0 — 2026-12-27

See your AI limits, and the memory and CPU of each tab, on your phone. Update Rift on your computer to 0.52.0 first.

### New

- **AI limits** — *This pane* › *AI limits* shows how much of each AI plan is
  used, when it resets, and whether it runs out early. Add the accounts on
  your computer, in Settings › AI limits.
- **Alert at 90%** — Your phone tells you once when an AI limit reaches 90%.
  *Notifications* has a switch for it.
- **Memory and CPU** — *This pane* shows what the pane's programs use. Tap it
  for every tab of the computer, the heaviest first, and tap a tab to go there.

### Improved

- **Error and success text** — Easier to read in the themes where it had too
  little contrast.

## 0.17.0 — 2026-12-25

Letters show the moment you type them, also on a slow connection.

### New

- **Instant typing** — On a slow connection, letters you send from the
  *Letters* keys show before your computer answers. The first letter still
  waits for the answer, and passwords stay hidden.

### Fixed

- **Letters keys** — Space, delete and return on the *Letters* keys now go
  directly to the program, as the letters do.

## 0.16.0 — 2026-12-25

Reconnect a stopped pane from your phone. Update Rift on your computer to 0.50.0 first.

### New

- **Reconnect and Restart** — When a pane loses its session or its program
  ends, the phone says so and shows *Reconnect* or *Restart* in the command
  line's place. You no longer need to go to your computer for it.

### Improved

- **Remote · your computer** — While your computer uses a full-screen program,
  the note at the top names the computer. A long name is shortened.

### Fixed

- **Jumping content** — The text no longer jumps far up when you touch a
  program that your computer had.
- **Blank screen** — A program no longer turns blank when your computer takes
  it back right after your phone took it.

## 0.15.0 — 2026-12-25

Your phone has its own view of every pane. Update Rift on your computer to 0.49.0 first.

### New

- **Your own view** — Shell output wraps to your phone's width, and the pane
  on your computer keeps its size.
- **Agent view** — Claude Code, Codex and OpenCode show at your phone's width
  while your computer keeps its own screen. "…" switches between *Agent view*
  and *Screen*. Claude Code and Codex need Rift's plugin on the computer.
- **In use on your Mac** — A full-screen program has the size of the side that
  used it last. Tap it to use it on your phone.
- **Long lines** — Logs and text wrap; tables stay whole and move sideways
  under your finger. Change one command with the switch in its header, or all
  of them with *Long lines* in "…".
- **Letters** — The key panel has a page of letters and digits that go to the
  program at once. Tap ctrl, x, then y to answer a question that asks for ⌃X
  and y.
- **New tabs say when they are ready** — *Starting zsh…* shows until the
  prompt appears. A command you send earlier waits and runs once. If the shell
  fails to start, you see why, with *Try again*.
- **Pull to refresh** — Pull down on a list of tabs.

### Improved

- **Command headers stay** — The header stays at the top while you scroll long
  output, also when the command itself is no longer in the history.
- **Faster connection** — Away from your own network, Rift connects sooner.
  When you come back to the app it checks the connection, and reconnects
  within about two seconds if it was lost.
- **Moving tabs** — A tab you drop stays in its new place while your computer
  answers.

### Fixed

- **Busy computer** — Live output continues while your computer is busy. What
  you send is refused after 5 seconds instead of running late.

## 0.14.0 · update 3 — 2026-12-23

A tab opens by itself once a busy computer is free, and selecting text leaves more room.

### Improved

- **Selecting text** — The empty row under Copy, Insert, Find and All is gone:
  once you lift your finger, your output uses the space.

### Fixed

- **A busy computer** — When your computer was too busy to send a tab, the tab
  stayed dimmed until you tapped Try again. Rift now asks again by itself.

## 0.14.0 · update 2 — 2026-12-23

Coming back to Rift from another app no longer says your computer is offline.

### Fixed

- **Back from another app** — Your tab stays as you left it while Rift
  reconnects, and so do Home and the Tabs sheet. "Offline" shows only when
  your computer is still out of reach after five seconds.

## 0.14.0 · update 1 — 2026-12-23

Folders and branches work on Windows computers.

### Fixed

- **Windows computers** — Browse folders and open a tab in one. Folders and
  branches with spaces or symbols work in PowerShell, Command Prompt and WSL.

## 0.14.0 — 2026-12-21

Commands look like the blocks on your Mac.

### Improved

- **Blocks** — Each command sits on its own band with a mark: a green ❯
  when it worked, a red ✕ when it failed or you stopped it, and a spinner
  while it runs. The program's name is in the accent colour. A failed
  command shows its exit code next to its time, on a red tint.
- **Running time** — A running command counts its time up at the end of
  its band.
- **Full-screen programs** — A command such as Claude Code or vim, which
  leaves nothing in the history, says "full screen · no output kept" under
  its band, so it no longer looks empty.
- **No second prompt** — The shell's waiting prompt is no longer drawn
  under the last block: the command box is where you type.

## 0.13.0 · update 1 — 2026-12-19

A clearer Tabs sheet: a split tab shows its panes on its own line.

### Improved

- **Tabs** — Each tab is one line with its program's mark. A split tab shows
  a button for each pane on that line, with the pane's state; past four
  panes, the first three and +N, which unfolds them all. Tap a pane to open
  it, hold it to close it.
- **Failed** — The failed mark is now a circled "!", so it no longer looks
  like Close.

## 0.13.0 — 2026-12-18

Try every kind of notification from Settings.

### New

- **Try it** — Settings › Notifications posts a sample of each alert
  (finished, failed, agent asking, password, needs input) on this phone, so
  you can see how each looks. Tapping one again replaces it.
- **Agent alerts** — When Claude Code or Codex runs with Rift's plugin, a
  turn you asked to be told about ends in an alert with its answer (or its
  error).

### Improved

- **Haptics** — Every copy now gives its tick (the selection, the screen, a
  copy from the computer, the push topic), and dragging a selection handle
  ticks at each word it steps to.

## 0.12.1 — 2026-12-18

Links look like links, and sending shows on the send button.

### Improved

- **Links in the terminal** — Links are underlined in the accent colour,
  and a link that wraps onto the next row opens whole.
- **Sending** — The send arrow spins while your message reaches the
  computer, in place of a separate line.

### Fixed

- **No false "No answer"** — A slow computer no longer shows "No answer"
  after 10 seconds; it waits 45, and a dropped connection still shows at once.

## 0.12.0 — 2026-12-17

### New

- **A new look** — Warm, quiet pages in two themes, Dark and Light, with its
  own icons and no lines between settings.
- **Tabs as a list or a grid** — Switch between rows and live previews, and
  filter by what needs you, is working or failed.
- **Agent logos** — Claude Code, Codex and OpenCode tabs show their own mark.
- **Attach menu** — *Photo*, *Camera*, *File* and *Paste* open from the +
  beside the message.

### Improved

- **Faster attachments** — A photo or file travels to the computer while you
  type, so *Send* only pastes it. Needs Rift 0.45.0 on the computer.
- **Smaller photos** — Large photos are scaled down first. Screenshots stay
  as they are.
- **Prompt chips** — The row fills the width before it shows *+1*.
- **Terminal and previews** — Short output sits at the bottom, beside the
  message box.

### Fixed

- **Working spinner** — It turns again.
- **OpenCode** — No more long black gap in the middle of the screen.
- **Sheets** — The dimmed background fades in place instead of sliding up.

## 0.11.1 — 2026-12-13

### Improved

- **Key panel** — *Hide keys* now sits beside the panel's tabs, and *Edit
  row* is the last key of the bottom row.

### Fixed

- **The newest lines under the key panel** — opening the key panel or the
  keyboard while scrolled a little up no longer leaves the view in the
  middle with the newest lines (an agent's message box) hidden under the
  panel: the lines at the bottom stay in view, and a view close to the end
  follows new output again.

## 0.11.0 — 2026-12-12

### Improved

- **Command blocks** — A shell's commands now show as blocks, as on the
  computer: a green ❯ for one that worked, a red ✕ for one that failed or was
  interrupted (with a faint red wash and `exit 1` or `^C 130` beside its
  time), a blue spinner and a running clock while it runs, the program's name
  in blue and a hairline between blocks. Tap a command's line to select its
  block; it stays selected when you come back to the tab, after a reconnect
  and when the app opens again. The last screen a tab showed opens with its
  blocks. Full-screen programs (vim, Claude Code) show as they are.
- **Home** — The first page is now Home: the *Tabs* title with Rift's mark
  and the Settings gear, your computer's card (tap it for Computers), one
  filter for All, Needs you, Working and Failed with their counts, and your
  tabs as live cards in two columns, each with its last lines, its state and a
  × to close it. One question waiting for you sits over the cards with its
  answers, then *N more need you ›*, so your tabs stay in view. At the foot, *Find a tab or run a command* (Return opens the first
  match, or runs it in a new tab) and a round + for a new tab.
- **Tabs** — A tap on the tab pill opens *Tabs*: this computer's tabs in its
  order, each with its folder, its state and ×, the one on screen ticked, a
  split tab's panes under it. From six tabs, *Filter tabs* and *Showing 1–9
  of 40* help you find one. *New tab* is at the foot.
- **New tab** — Choose *Shell* or *Claude*, a recent folder (or *Browse…*),
  then *Open*.
- **Continue offline** — When the computer can't be reached at launch,
  *Continue offline* under *Try again* opens Home without waiting for it.
- **Every pane is a terminal** — A shell's pane shows the computer's terminal
  instead of block cards: a long result reads from its first line to its last,
  with no "Line continues". A pane opens at its newest output, and when you
  scroll up a ↓ button takes you back to the newest line. A tap on the output
  puts the keyboard away.
- **Selecting text** — Hold to select, drag the ends with the magnifier over
  your finger, then *Copy*, *Insert* (into the command line), *Find* or *All*
  from the bar over the selection.
- **A two-row top bar** — The computer, *Find* and ⋯ sit on the first
  row, which steps aside while the keyboard is up. The second row always shows
  the tab pill (tap for all tabs, swipe for the next one) with the folder,
  branch and changes chips beside it; the old tab card and its ‹ › arrows are
  gone. On iPhone, two fingers sideways on the output switch tabs too, and two
  fingers up or down scroll.
- **The ⋯ menu** — New tab, Split pane, Close pane and Close tab, then Find,
  Select all output, Text size, This pane and Settings, in one menu.
- **Offline at a glance** — While the computer is away its name turns amber,
  "Reconnecting…", and the message box says it is waiting for it. Tap the name
  to try again at once; the reconnect card above the message box is gone.
- **Toasts** — One quiet pill, just above the message box.
- **Chip sheets** — *Change folder* shows where you are, `..` with the parent's
  path and *cd here* at the foot; *Switch branch* names a new branch as you type
  (*Create …*) and ticks the current one with how far ahead it is; *Changes*
  lists each file with its letter and counts, and its *Diff* numbers the lines
  and keeps ‹ and *Done* at the top; VoiceOver reads each diff line once ("Line
  2, removed: …"). Every sheet closes with *Done*, except a question: *Run this?*
  and New tab's *Run Shell on MacBook Pro?* have *Run* over *Cancel*.
- **This pane** — Every chip is a row (folder, branch and changes first), then
  the computer, *Open a local page*, *Tabs*, *Find*,
  *Notifications* and *Text size*. Split, New tab and Close live in ⋯.
- **Chips in every tab** — The folder, branch and changes chips show beside a
  Claude or full-screen tab too. Folders still browse there, but *cd here* and a
  checkout wait until it quits ("Quit Claude to cd").
- **Why it is offline** — The amber name says why when the phone knows:
  "Rift quit", "Remote access off", "Can’t reach", "Pair again", "Update
  Rift". A computer that refused this phone says so in red everywhere it is
  listed (Home, Computers, Settings, its page), never "Can’t reach it", and a
  tap on it opens Connection, which offers *Pair again*. Turning Remote access
  off on the computer no longer reads "Rift quit".
- **Computers** — A page of every paired computer with its state, round trip,
  tabs and how many panes need you; the one you are on has a ✓. A tap switches
  to that computer's last pane; hold one for its page. *Add a computer* sits at
  the foot.
- **A computer's page** — Rename the computer on this phone (an empty name goes
  back to its own), see its system, when it was paired and its key in groups of
  four, open *Connection* and *Speed test*, and *Remove this computer*, which asks
  first.
- **Add a computer and Pair** — The camera frame with its corners, the menu path
  on your computer under it, *Paste a pairing link* at the foot. *Pair* shows the
  computer and its key to compare, *Pair* over *Cancel*. A code that expired or
  was already used offers *Scan again*, not a *Try again* that cannot work.
- **Connection and Speed test** — Pages of their own: each path in its card with
  the round trip and typing delay, *Run a speed test* at the foot; the speed test
  shows a bar for the round trip, typing and scrolling, with *Run again*.
- **Appearance** — Dark Default, Light Default, Graphite and Paper as cards, the
  other themes under *More themes*, then switches to follow the computer or the
  phone.
- **Opening** — After "rift" is typed, the mark glides into place on Home. While
  the computer is still connecting the splash says so, and after five seconds
  offers *Try again*.
- **A flatter look** — Pages open with a round ‹ and a large title; buttons,
  fields, cards and chips have rounder corners and no outlines, and sheet
  buttons no line over them, on *Attach*, *Run this?*, *What's new*, *Open a
  local page* and the notification settings too.
- **The key row and fn** — The row is the arrow key, six keys and *fn*, each the
  same width. *fn* puts every key in the keyboard's place (Control, Move, Fn,
  Symbols) with *ABC*, space, delete and return under them. Tap the arrow key
  for a round arrow pad, or hold and slide to repeat. While Claude works, *Send*
  becomes ■ *Stop*.
- **Edit row** — Hold a key, or tap *Edit row* in the key panel: six slots,
  *Reset*, a palette of every key, and a switch to keep the row with the
  keyboard closed.
- **One keyboard button** — The *Control keys* button beside the message box is
  gone; the keyboard comes with the field, and *fn* and *ABC* swap it for the
  key panel.
- **Find** — *Find* puts a field in the message box's place, with the count of
  matches (`2/12`, `0/0`), ↑ ↓ to step between them and *Done*. It searches the
  whole scrollback; every match is tinted and the current one is solid, and
  *Done* clears them and goes back to the newest output. It replaces the old
  search over command cards, and *Wrap long lines* went with those cards.
- **One name per key** — A key has the same name on the row, in the key panel,
  in *Edit row* and for a screen reader: ⌃C is *Interrupt* everywhere, ⌃L
  *Redraw*, ⌃R *History*, ⌃U *Clear line*.
- **Claude's questions** — When Claude asks to run a tool, the card says
  *Claude needs your OK* with an amber dot and the tool's name, and shows the
  command in a code well. Every question, on the card and on the answer page,
  lists Claude's own options as numbered rows, the first one highlighted; the
  option that asks what to do instead opens its field right under it.
- **Password prompts** — When a command asks for a password, the message box
  becomes a secure field with a lock and the key row steps aside. What you type
  shows as dots and is never kept.
- **Full-screen programs** — htop, vim and other programs with their own keys
  fill the screen down to the key row; tap the screen to type.
- **Settings** — Sentence-case groups of flat cards: *Computers* (with *Add a
  computer*, in the Computers page's words, as on an unpaired pane), *This phone* (*Name*, *Text size*, *Appearance*, *App lock*,
  *Haptics*), *Notifications*, *Running commands*, *Panes* (*Keys* and *Key
  row with the keyboard closed*), *About*.
- **Text size kept** — The terminal's text size (Settings, ⋯ › *Text size* or
  a pinch) is kept when the app restarts.
- **Haptics switch** — Turn the app's small vibrations off in Settings.
- **What's new** — Each change is a card with its mark.

### Fixed

- **↓ to the newest output** — Tapping ↓ while the output still glides from a
  flick now goes all the way to the newest output.
- **Claude Code opens at the bottom** — A tab with Claude Code (full screen)
  opens at its newest lines with its footer in view, no ↓ needed, and typing
  no longer jumps the view up the conversation.
- **No blank gap in a short Claude Code chat** — A short conversation sits
  right over the input box instead of at the top of a screen of empty rows.
- **Desktop is active** — While you use the pane's window on the computer, an
  amber *Desktop is active* label stays in the top bar instead of a toast that
  was easy to miss.
- **Hide the key panel** — The key panel (fn) has a hide key at the end of its
  bottom row.
- **Tap to put the keys away** — With the keyboard or the key panel up, a tap on
  the screen puts it away, also over vim, htop or a full-screen Claude, where
  the tap used to click or bring the keyboard back. In vim or htop a tap (or
  *ABC* in the key panel) brings the keyboard again.
- **Long Claude options** — An option that wraps on the phone (*Yes, and don't
  ask again for git push commands in ~/code/api*) shows whole, and the options
  after it are no longer lost. Needs the terminal update.
- **Cancel a password prompt** — The password line has *Cancel*, which sends
  ⌃C: `sudo` stops asking and the message box comes back.
- **Mouse notice under htop** — "The program does not track the mouse." goes
  after a few seconds, or with your next tap.
- **Answer page title** — The title is never cut: *Open pane* moved under the
  note, and a password or other input is titled by what it needs (*Needs a
  password*), with the program in the line under it.
- **Alerts in Claude's words** — A question's alert buttons use Claude's own
  option words, as the card does, cut in the middle when long.
- **Short output with the keyboard up** — A few lines of output no longer
  vanish behind the keyboard or the key panel: the newest line stays in view.
- **Edit row's first tap** — Holding a key opens *Edit row* when your finger
  lifts, so the first tap on a slot counts.
- **Home folders** — Paths are shortened to `~` by the computer's own home, as
  on the computer, wherever that home lives.
- **Long program names** — The message box names a program with a long name,
  cut in the middle, instead of saying "Waiting…".
- **Needs you alerts** — The app now asks to post alerts once a computer is
  paired. Before, a question's alert was dropped unseen unless you had turned
  on another notification first.
- **No Passwords bar on a password prompt** — The password line no longer
  shows iOS's Passwords bar over the keyboard.
- **Readable selections** — Selected text in the terminal stays readable on
  the selection's tint, dim and grey text included.
- **Reduce Motion** — With Reduce Motion on, every page crossfades instead of
  sliding in.
- **Pagers open at the top** — `less`, `man` and git's pager open on their
  document's first lines, as on the computer, instead of a wall of `~` at the
  end of a short one.
- **A pager after the keyboard** — Closing a full-screen program while the
  keyboard was up no longer leaves the next program a row or two taller than
  the screen, its first line cut.
- **A space at the wrap** — A long Claude option the terminal wrapped at a
  space keeps it (*commands in ~/code/api*). Needs the terminal update.
- **Answer with the keyboard up** — The answers no longer cover the note and
  *Open pane* while you type a reply: the page scrolls.
- **New tab tiles** — Both tiles say what they start and where (*shell ·
  MacBook Pro*, *agent · MacBook Pro*).

## 0.11.0 — 2026-12-08

A new look in your computer's colours, the tabs on top of every pane, one list of
all your tabs, and a key row that changes with what runs.

### New

- **A new look** — The whole app wears your computer's theme, Dark Default until
  a computer sends its own (Settings › This phone › Appearance can choose
  another). Geist for words and JetBrains Mono for commands, paths, output and
  keys. One primary button per screen in the accent colour; amber means a
  question needs you. Waiting shows a blinking cursor instead of a spinner.
- **Tabs on top** — A pane's header has *Back* with a count of the tabs that need
  you, the computer's name (tap it to switch computers), *Search output* and ⋯ for
  *This pane*. Under it the tab switcher: ‹ and › or a swipe on the tab's card go
  to the previous or next tab, and a tap on the card opens *All tabs*.
- **Chips above the message box** — On a shell, the folder, branch and changes sit
  above the message box; tap one to change folder, switch branch or see the
  changes.
- **All tabs** — One list of every tab on every computer, grouped by computer,
  what needs you first, with *All*, *Needs you*, *Working* and *Failed* filters, a
  search at the bottom, a split tab's panes under it, and *Try again* or *Pair
  again* on a computer that cannot be reached. Hold a tab to drag it into a new
  place. The *Computers* button there holds each computer's settings, *Connection*,
  *Open a local page*, *Pair a computer* and *Settings*. It replaces Portals, Tabs,
  Panes and the computer menu.
- **One key row** — Three sets of keys, picked from what the pane runs: Shell,
  Agent (Claude Code, Codex, OpenCode) and Full screen (vim, htop, less). An arrow
  nub replaces the arrow pad: hold it and slide, and the arrows repeat faster the
  further you go. ⌃ ⌥ ⇧ latch for the next key (a double tap locks them). Hold a
  key to edit the row in place: drag keys, remove them with ✕, add from a tray, switch
  sets; Settings › Panes › Keys edits the same sets. Your old key list becomes
  the Shell set.
- **New sheet** — One sheet for *New tab* and *Split this tab*, with your recent
  folders per computer and a tile for a shell, Claude Code, Codex and OpenCode: a tap
  starts it (*Ask before running* still asks first).
- **This pane** — From ⋯: the pane's folder, branch and changes, its computer,
  *Search this pane*, *Wrap long lines* or *Text size*, *Notifications*, *Split*,
  *New tab* and *Close…*, which asks once.
- **Next waiting** — A question shows above the message box with its answers side
  by side. After you answer, *Next* goes to the oldest question that waits on any
  computer, and says how many more wait.
- **A hardware keyboard** — The key row hides while one is connected; ⌘T opens a
  new tab and ⌘[ ⌘] step through the tabs.
- **Lock screen** — One Live Activity counts what needs you and what is working,
  with the newest question and an *Answer* button. A question alert shows the
  program's own choices as buttons (up to four), and *No, say why* takes a typed
  reply right in the alert. An alert waits 5 seconds, so a question you answer at
  the desk never buzzes. Alerts for a blocked agent are Time Sensitive when the app
  is built with a paid Apple Developer account; otherwise they are ordinary alerts.
- **Reconnecting keeps your screen** — While a pane is not live, its last screen
  stays, dimmed, with one line under it that says what is known and offers *Try
  now* ("Your programs keep running there. This is the screen from 9:38."). The
  steps moved into *Connection*. The last screen of each pane is kept on the phone,
  so a pane opened after a launch with the computer out of reach shows it.
- **Messages typed offline** — A message typed to a running program while the
  computer is out of reach waits above the box (tap ✕ to take it back) and is sent
  once, in order, when the computer is back.

### Improved

- **No, say why** — The answer that carries a reason says what it does everywhere,
  alerts included (it was *No, explain*).
- **Keys when you want them** — The *Control keys* button beside the field shows
  or hides the key row under it, and it stays as you left it from tab to tab.
  Under a full-screen program such as vim the row always shows; with a hardware
  keyboard it hides. The key at the row's end shows or hides the keyboard.
- **Suggestions** — Command suggestions show only while you are typing.
- **Full screen programs** — For vim, htop and the like, *Send* types your words in
  without a Return; the key row's ↵ or the keyboard's Return types them and presses
  Return.

## 0.10.0 · update 2 — 2026-11-23

Local pages stay open on iPhone.

### Fixed

- **Open a local page** — on iPhone, the page opened from "Open a local page"
  no longer closes again right away.

## 0.10.0 · update 1 — 2026-11-23

Long Claude Code replies show whole when you scroll up.

### Fixed

- **Long replies scrolled up** — scrolling up through a coding agent's long reply
  no longer shows its old spinner and input box where the start of the reply
  belongs: those lines now come from the computer.

## 0.10.0 — 2026-11-23

Open the pages your computer serves on localhost, right from your phone.

### New

- **Your computer's local pages** — tap a `localhost` link in a pane (a dev
  server's "Local: http://localhost:5173/"), or pick *Open a local page* in the
  computer menu, and the page opens in your browser, live reload included. It
  works at home and through the relay, for phones paired with full control, with
  Rift 0.34.0 or later on the computer.

## 0.9.0 · update 13 — 2026-11-22

Links in command output open with a tap, Change folder browses folders, and copying says it worked.

### New

- **Links in command output open with a tap** — Web addresses in a command's output, on its card
  and in its sheet, show underlined in the accent colour. A tap opens one in the browser, and a
  hold still selects text.
- **Browse folders in Change folder** — Open a folder's parent or a subfolder, see which folder
  you are in, and go to the one shown with one button. Your computer needs Rift 0.33.0 or newer.

### Improved

- **Copying says it worked** — Copy, Copy error and the copy-command button change to
  "✓ Copied" for a moment, with a small vibration. The block sheet stays open.
- **A failed command shows its error** — A failed card shows its error message on one line, for
  example "notes.txt: No such file or directory".
- **Sheets fit what they show** — A block with short output opens a short sheet with its buttons
  right under the text. The folder, branch and changes menus are as tall as their contents.
- **Search lists matches from the top** — Results start under the search box, and a tap opens one
  even while the keyboard is up. Its sheet keeps the words marked, says how many matches there
  are and opens at the first.
- **Clearer connection problems** — A pane that loses its computer says "Can't reach" with the
  computer's name and shows Try again. A refused connection is explained in words.
- **Tidier controls** — Time on tab moved to the pane's ⋯ menu, the keys button shows a keyboard,
  Portals has a labelled "+ New tab" button, and empty filters and zero counts are hidden.

### Fixed

- **Pasting an empty clipboard** — It now says "The clipboard is empty."
- **Android: long lines on a card** — The two-line preview of a long line shows its start and no
  longer scrolls when you tap it.
- **Android: holding a link** — A hold on a link selects it and no longer opens the browser.

## 0.9.0 · update 12 — 2026-11-19

Older lines of a full-screen program are ready when you flick, and an old pairing no longer locks you out.

### Improved

- **Flicking up through a full-screen program keeps going** — In `less`, `man` or Claude Code,
  the next lines are asked for sooner the faster you flick, so they are there when you get to
  them instead of the scrolling stopping at the top to wait. Each new batch also appears faster
  however long the page already is.

### Fixed

- **An old pairing no longer locks you out of your computer** — If you paired a computer again,
  its old card kept trying to connect, and after a few app launches the computer refused this
  phone for a minute, the new pairing too ("Can’t reach your computer"). The old card now
  stops trying and says "Paired again · this is the old pairing", with Unpair under it.

## 0.9.0 · update 11 — 2026-11-19

A container list with one container reads as a list, and a cut line says it goes on.

### Fixed

- **`docker ps` with one container is a list** — A table with a single row showed only its
  header, cut short. It now shows as a list with the container's name and status, like a
  longer one.
- **A long first line says it continues** — When a command's first line is longer than the
  card's two rows, "Line continues" shows under it. Tap the card to read the whole output.

## 0.9.0 · update 10 — 2026-11-18

Scrolling a full-screen program always moves, and long conversations scroll back much further.

### Fixed

- **A swipe over a full-screen program always scrolls** — When your computer could not send
  the scrolling page, a swipe did nothing. It now scrolls the program itself until the page
  comes.

### Improved

- **Earlier lines are ready well before you reach them** — Your phone asks for more of the
  conversation while eight screens still wait ahead of you. With Rift 0.30.3 on your computer
  they arrive about a thousand lines at a time.

## 0.9.0 · update 9 — 2026-11-18

Scrolling a full-screen program no longer waits at the edge.

### Improved

- **Scrolling a full-screen program no longer waits at the edge** — The page shows sooner after
  your first swipe, and your phone keeps fetching the earlier rows while you read, so a flick
  finds them already there. Fastest with Rift 0.30.2 on your computer.

## 0.9.0 · update 8 — 2026-11-18

Scrolling a full-screen program no longer stops partway up.

### Fixed

- **Scrolling a full-screen program no longer stops partway up** — When your computer loses its
  place in the page (Claude Code laying a long message out again), your phone asks it to carry
  on a moment later, without another swipe. Best with Rift 0.30.1 on your computer.

## 0.9.0 · update 7 — 2026-11-17

Full-screen programs scroll like a native list, with your phone's own momentum.

### New

- **Native scrolling of full-screen programs** — In Claude Code's full-screen view, `less`, `man`
  and similar programs, you now scroll the whole page with your phone's own momentum; the
  program's header and prompt stay in place, and when you stop, the program on your computer
  follows to where you are. Needs Rift 0.30.0 on the computer.
- **Back to the direct connection** — When your computer's address changes, the app learns the
  new one, and moves from the relay to the faster direct connection as soon as it answers.

## 0.9.0 · update 6 — 2026-11-13

A new tab follows its output to the end, and cards show what they hide.

### Improved

- **Cards** — A card says how many lines of output it hides ("299 more lines"), and while you
  search, it shows the line that matched instead of its first line.
- **Block sheet** — Long output fills the sheet and scrolls inside its box, with Copy staying in
  place; a command without output takes one line. The subtitle no longer repeats the folder.
- **Tabs** — Each row starts with its program's icon, so tabs in the same folder are told apart.
- **Time on tab** — The time chip reads "2m on tab" instead of "last 2m".
- **Changes chip** — When it doesn't fit, it shows the number of changed files instead of a
  number cut in half.
- **Connection** — On the computer page, Connection opens the Connection sheet with its speed
  page. The computer menu's line reads "How it is reached, and how fast".
- **Show the command** — The example under this setting starts with "Shows as", so it no longer
  reads like a real failure.

### Fixed

- **New tabs** — A tab opened from the phone, such as Claude Code, now follows its output to the
  bottom instead of stopping halfway.

## 0.9.0 · update 5 — 2026-11-12

See how fast your phone reaches your computer, and what you type shows up sooner.

### New

- **Connection speed** — In Connection (tap the computer's status line), a page shows the round
  trip to your computer live, with its median, slowest and jitter; the traffic each way; how many
  screen updates arrive a second; and how long typing and scrolling take to show on your phone.

### Improved

- **Typing to screen** — While a program answers what you type, its updates show at once instead
  of at the phone's usual pace. Fastest with Rift 0.29.0 on the computer.

### Fixed

- **Running clocks** — A running command's sheet counts up with its card instead of standing
  still, and a card opened later no longer starts behind.
- **Rows in Diagnostics** — Labels and values sit in the middle of their rows.

## 0.9.0 · update 4 — 2026-11-08

Smooth scrolling in Claude Code and the shell.

### Improved

- **Smooth scrolling** — In Claude Code (its classic screen) and the shell, the screen scrolls
  like any list on your phone, with its own momentum, through everything above what it shows,
  instead of waiting on the computer for every step. New output no longer pulls the view down
  while your finger is on it. Needs Rift 0.28.0 on the computer.
- **Flicks** — A flick keeps its speed more faithfully when the phone is busy drawing.

Lighter tab arrows in the pane header.

### Improved

- **Tab arrows** — ‹ and › beside the tab name are plain grey arrows at the same place as before,
  so Back is the only round button with an arrow in the header.

## 0.9.0 · update 2 — 2026-11-07

The Paste key shows the paste icon.

### Improved

- **Paste key** — Shows the paste icon instead of the word, in the keys and in Settings › Keys.
  On iPhone, tapping it asks once whether Rift may paste.

## 0.9.0 · update 1 — 2026-11-07

Portals keeps your computer's tab order.

### Fixed

- **Tab order on Portals** — A computer's tabs are listed in the order its tab strip shows them,
  and a tab no longer moves when it starts working or needs you.

## 0.9.0 — 2026-11-07

Every screen redrawn to the new plan, with the real Claude, Codex and OpenCode logos.

### New

- **Agent logos** — Tabs, panes and New tab show the real Claude, Codex and OpenCode logos.
- **A change in full** — Full diff on a question shows the whole change on its own page.

### Improved

- **Every screen** — The pane header, command output, command line, Tabs, Panes, Portals,
  pairing, the lock screen, questions, selection and Settings follow one new design.
- **Sheets** — Every sheet has the same handle at the top and keeps its buttons at the bottom.
- **Arrows** — An arrow that opens something points the other way while it is open, and the ⌃
  button shows ⌄ while the keys show.
- **Paste key** — Shows the word Paste on iPhone.
- **Appearance** — Themes are shown as a grid of swatches.

### Fixed

- **Keys and keyboard** — With the keys and the keyboard both up, the pane scrolls so the line
  you are typing on stays in view.
- **Command line** — Its hint no longer gets cut off mid-word on narrow screens.

## 0.8.0 · update 1 — 2026-11-07

The command line is back to + ⌃ and the field, and the ⋯ menu has no dark bands.

### Fixed

- **Command line** — Back to + and ⌃ before the field, which says "Command"; the Stop ⌃C and ⌨
  buttons are gone (⌃C is ⌃ then C on the keys). While a program runs the field says "Message
  for claude" again.
- **⋯ menu** — No dark bands between its groups: one thin line between every row.

## 0.8.0 — 2026-11-07

Themes, the same look on every page, and easier keys and selection.

### New

- **Themes** — The app follows the theme you use in Rift on the computer. In Settings ›
  Appearance you can instead follow this phone's light or dark appearance, or choose any of the
  13 themes.
- **Arrow pad** — The keys show ↑ ← ↓ → as a pad; hold an arrow and it repeats.
- **Text size** — In ⋯ over a full-screen program: make the text smaller or larger, or reset it.
- **Links in programs** — Links shown by programs such as less are underlined and open when you
  tap them, even when they wrap onto the next line.
- **Search marks** — Searching a pane marks every match in the command output.

### Improved

- **The same look everywhere** — Buttons, fields, filters, headers and lists look and behave
  the same on every page, and anything that removes or closes something is red.
- **Command line** — Return takes the first suggestion, holding ⌨ opens the keys settings, and
  while a program runs the first key is Stop ⌃C and the field says what you are typing to.
- **Selection** — One bar under the output: Word, Line, All, To prompt and ✕, with a ✓ Copied
  mark. On Android, Back ends the selection.
- **Pages** — Portals shows a summary line and who needs you first; rows say in words what each
  tab is doing; the computer menu, pane menu, question card, Tabs, Settings, pairing, first run,
  lock screen and Diagnostics are redone.
- **Paste key** — Follows the theme instead of always being dark.

### Fixed

- **Dragging a selection handle went back a page** on iOS.
- **The ⋯ menu opened under the keyboard**, hiding Close pane and Close tab.
- **A failed tab said "Idle"** next to its red mark.
- **After pairing** the app now opens Portals with the new computer.
- **A keychain error left Portals blank** — It shows the error and Try again again.

## 0.7.0 · update 1 — 2026-11-06

Tabs move to the top, lists show what each tab is doing, and selecting text no longer covers your work.

### New

- **Tab row at the top** — Under the pane's header: ‹ and › go to the previous and next tab, which
  slides in from the side it comes from; tap the tab's name to see all tabs.
- **Tabs page** — Every tab of the computer as a row: its name, what it is running or that it is
  idle, and the same status mark and time as on the computer. Search by name, command or folder,
  filter by state, and drag a row by its grip to reorder the tabs on the computer. Pinned tabs
  come first. Opens quickly even with a hundred tabs.
- **Switch computers from the pane** — Tap the computer's name at the top to jump to another
  computer, check the connection, or go back to all portals.
- **Split pane and New tab in ⋯** — No longer only behind the function keys.

### Improved

- **Portals rows** — Each tab shows its name, what its pane is doing, and its status mark with a
  short time, like the tab bar on your computer.
- **Panes page** — The same rows as the Tabs page, with a grip to reorder the panes.
- **Selection bar** — It now sits where the command line and keys are, so the output never jumps
  and the bar never covers the cursor; it stays above a question card when one is showing.
- **Scrolling programs** — Scrolling vim, less or htop is much smoother (best with Rift 0.26.1 on
  your computer).

### Fixed

- **Holding on another block** — Starting a selection on a second block sometimes showed the
  highlight without the bar; it now always starts a fresh selection.
- **A failed tab's time** — A tab with a failed pane shows that pane's exit code beside its red
  mark, even when another pane is the active one.

## 0.7.0 — 2026-11-05

Selecting text gets a bar of its own, tabs get a Switcher and a swipeable tab bar, and the phone now taps back. Pinned tabs need Rift 0.26.0 on your computer.

### New

- **Selection bar** — Hold on output to select it: a bar shows how many lines and characters you
  have, with Line and All for command output, and Word, Line, Screen and To prompt on a program's
  screen. Other blocks dim while you select; a tap elsewhere ends it. On a program's screen the
  handles are easier to grab and a magnifier shows what is under your finger.
- **A little vibration** — Your phone taps when a selection starts, grows a word, is copied, and
  when you lift a row to drag it.
- **Switcher** — Every tab as a card with a preview of its panes; pinned tabs show their pin. Arrange
  drags tabs into another order, pinned ones among themselves. Panes opens as a full page.
- **Tab bar** — Above the message box: swipe it left or right to change tabs, tap it to open the
  Switcher.

### Improved

- **One shape for every key** — The keys above the keyboard share one size and look; Control, Option
  and Shift have icons, and Paste looks like the keys beside it.

### Fixed

- **Dragging tabs and panes** — A long press and drag now moves the row; the sheet's own swipe used
  to take the drag instead.

## 0.6.0 — 2026-11-05

Reorder tabs and panes from your phone, and Live Activities that keep up. Needs Rift 0.25.0 on your computer for reordering.

### New

- **Drag to reorder** — Long-press a tab in the Tabs sheet, or a pane in the Panes sheet, and drag
  it: the computer's tab bar and layout follow. Screen readers get Move up and Move down.

### Improved

- **Tabs in your order** — The Tabs sheet lists tabs as your computer's tab bar does, and panes in
  their layout order.
- **Live Activities** — They name the computer and tab (and the pane when a tab has several), a
  tap opens that pane, and one that finished while the phone was offline ends with ✓ or ✕ when it
  reconnects. One that has not been updated for an hour says "Open Rift" instead of a stale clock.
- **The keyboard keeps you at the end** — Opening or closing the keyboard keeps the latest output
  in view, and dragging the list down puts the keyboard away.
- **Fresher git status** — Every tab's git status keeps updating while the phone is connected.

## 0.5.0 — 2026-11-02

Your phone gets its own screen, and pasted things wait for you to press Send. Needs Rift 0.24.0 on your computer for all of it.

### New

- **Your own screen** — Using the phone no longer resizes the window on your computer. Full-screen
  programs are drawn at the phone's size, and the pane says how old a picture is when it falls behind.
- **Paste, then write** — A pasted image, file or long text goes in the message box as `[Image 1]`,
  `[File note.pdf]` or `[Text 12 lines]`, and you type around it. Nothing reaches the program until
  you press Send. Deleting part of one removes all of it.
- **Attach** — The + beside the message box takes a photo from your library or camera, or a file.
- **Select to copy** — Selecting text in a terminal screen or a block copies it by itself.
- **New tab and New pane** — Open a shell, Claude Code, Codex or OpenCode from the Tabs and Panes sheets.

### Improved

- **Just the terminal** — A pane shows the program's screen or terminal blocks, with no switch between views.
- **Return is a new line** — Only the send button sends. With a hardware keyboard Return sends and
  Shift+Return is a new line.
- **Paste is one tap away** — Paste leads the keys above the keyboard while a program runs.
- **A computer coming back** — One that stopped answering gets a quiet try every 30 seconds while the app is open.

### Fixed

- **Hardware keyboards** — Ctrl+V pastes into the message box, and Ctrl+Z no longer suspends the
  program while you are writing.
- **Taps in programs** — A tap is a click for a program that tracks the mouse.

## 0.4.1 · update 2 — 2026-10-25

Scrolling starts the moment you drag and stops when you leave.

### Fixed

- **Scrolling full-screen programs** — a drag moves the program as soon as it starts, and a quick
  drag no longer flicks on its own. Leaving the screen or switching apps stops a flick, and
  dragging or catching a flick no longer opens the keyboard.

## 0.4.1 · update 1 — 2026-10-24

Smoother scrolling in Claude Code and other full-screen programs.

### Improved

- **Scrolling full-screen programs** — dragging follows your finger, a flick keeps scrolling and
  slows down like any list, and a touch stops it. Smoothest with Rift 0.22.5 on the computer.

## 0.4.1 — 2026-10-24

Safer handling of links that open the app.

### Fixed

- **Links that open the app** — a malformed link can no longer stall the app while it is read.

## 0.4.0 — 2026-10-23

Scroll and paste screenshots into Claude Code and other full-screen programs, and agents keep their message box.

### New

- **Scroll full-screen programs** — swipe on Claude Code, Codex, vim or less to scroll them. Your phone
  keeps its own place: scrolling here no longer moves the view on the computer.
- **Paste screenshots** — Paste with an image on the clipboard sends it to the computer, which pastes
  its path into the program, so Claude Code and Codex attach it. Paste is on the key row wherever images
  can go, and a second Paste while one is sending says so.

### Improved

- **Agents keep the message box** — Claude Code, Codex and other agents get the message input even in
  full-screen mode; vim and less keep the key row.
- **Blocks | Terminal** — the switch shows Terminal while a full-screen program fills the pane.
- **Leaving a screen** — something you started on a screen you then left (a run, a save, Unpair) no
  longer finishes on the screen you are on now.

### Fixed

- **Android: denying notifications** — no longer closes the app during a confirmed run.
- **Confirmations** — closing a confirmation goes back to the pane it came from.
- **Settings and phone name** — an edit you were making is no longer lost or overwritten by an older save.
- **Sent text** — text the computer already took no longer stays in the message box.

## 0.3.0 · update 5 — 2026-10-19

Reconnecting stops after 5 tries, panes have a Cancel button, and you can swipe a computer to unpair it.

### New

- **Swipe to unpair** — swipe a computer left on Portals to unpair it.
- **Cancel** — a pane that is reconnecting has a Cancel button that stops trying and goes back to Portals.
- **Rift quit / Updating Rift** — when the computer quits Rift the app says so and waits for you; when
  Rift is updating it says "back in about a minute" and reconnects by itself.

### Improved

- **Reconnecting** — the app tries 5 times, then stops and waits for Try again (coming back to the app
  or the network also tries again).
- **Swiping across results** — side-scrolling a result no longer switches panes; pick a pane from the list.

## 0.3.0 · update 4 — 2026-10-19

Settings and paired computers no longer get overwritten, and a failed save or Unpair tells you and lets you retry.

### Fixed

- **Turning on the app lock** — an answer to the notification prompt arriving afterwards no longer
  turns the lock back off, and a failed older save no longer cancels a newer choice.
- **Paired computers** — saving or removing computers at the same moment no longer loses one.
- **Notification choices that could not be saved** — the app shows the error and keeps the old choice
  instead of showing one that was not saved; the same control can be tried again.
- **Unpair** — when it fails, the button works again and says what to do.

## 0.3.0 · update 3 — 2026-10-18

Tapping an alert opens the right pane, and a send that timed out says to check first.

### Fixed

- **Opening from an alert** — tapping a notification when the app was closed no longer shows "This
  computer is not paired" before your computers have loaded.
- **A send that timed out** — the message now says it may have gone through, so you check the pane
  before sending it again.
- **After your computer restarts Rift** — the app shows the pane again instead of waiting on an old
  position.

## 0.3.0 · update 2 — 2026-10-18

Text you type while a command is sent is kept, and a few safety fixes.

### Fixed

- **Text typed after Run** — what you type while a command is being sent stays in the command line
  when the computer confirms it.
- **Settings that failed to save** — a setting your computer could not save goes back to what it
  was and says so, instead of showing the change as made.
- **Closing the last pane** — the pane's old output and command line go away with it.
- **Tabs and the app lock** — the Tabs sheet is covered by the app lock and hidden when the app is
  in the background, like the rest of the app.

## 0.3.0 · update 1 — 2026-10-16

Your computer's prompt chips in one row, with their menus.

### New

- **Your computer's prompt chips** — the row above the command line shows the chips Rift draws on
  your computer (folder, branch, changes, pull request, Python, PHP, Docker, time on tab and
  more), in your order and colours. It is one row that never scrolls: what does not fit folds into
  +N, with a dot for each folded chip that needs attention (a Docker container that is down),
  and +N opens This pane with every chip. Needs Rift 0.10.0 or later on the computer with
  prompt chips; an older Rift keeps the folder, branch and changes chips.
- **Chip menus** — a pull request opens in your browser; Python and PHP list the versions and
  switch the shell; Docker lists containers and follows a service's logs; time on tab has
  Reset. Commands honour Ask before running.

## 0.3.0 — 2026-10-16

Your computer's look on your phone, closing tabs and panes, an easier key row, and seeing how
your phone reaches your computer.

### New

- **Connection details** — each computer on the home screen says how it is connected (this
  network or the relay) and what it is doing; tap the line to see both routes, which one is in
  use, its delay, and why the other is not. When it can't be reached it says why and offers
  *Try again*.
- **Opening a pane** — while a pane opens you see each step (reaching your computer, opening
  the pane, loading its blocks), how long it has taken, and after 15 seconds what may be wrong.
  The pane keeps its name instead of "Pane", and reconnecting shows its last blocks dimmed
  instead of an empty screen.

- **Close tabs and panes** — close a pane or a tab from the ⋯ menu, or with ✕ in the tab and
  pane lists. When a command is still running, the phone asks first.
- **Key tips** — hold a key to see what it does; tap it to send it.
- **Prompt chips** — the row above the command line shows your folder, branch and changed
  files; while you type it shows completions instead.

### Improved

- **Portals** — the home screen is now called Portals.
- **Same look as your computer** — the terminal view uses your computer's theme colours,
  the bar beside each command and the status badges, and emoji keep the columns aligned.
- **Warp's colours** — the app uses Warp's dark colours, like Rift on your computer.
- **Blocks or Terminal** — a Blocks | Terminal switch replaces the old button and its note;
  a Claude Code or Codex pane shows only its terminal.
- **Keyboard** — the last line stays above the keyboard, and hiding the keyboard is a small
  key at the end of the row.
- **Default keys** — Esc, Tab, ⌃C, ⌃ and the four arrows, all visible without scrolling.
- **Alerts** — notifications and the lock-screen activity show the Rift logo, the result,
  how long it took and where it ran.

### Fixed

- **Wrap long lines** — the setting now shows only where it applies (Blocks).

## 0.2.0 · update 6 — 2026-10-15

Talk to Claude Code from your phone, and its pane opens in the Terminal view.

### New

- **Message a running program** — while Claude Code or another program runs, the command line
  sends what you type to it, then Return.
- **Zoom fits the program** — with Rift 0.7.0 on your computer, zooming the Terminal view
  resizes the pane, so the program lays itself out for your phone.

### Improved

- **Terminal view for agents** — a pane running Claude Code opens in the Terminal view; the
  terminal button still switches back to the commands.

## 0.2.0 · update 5 — 2026-10-15

A new look: Computers is the home page, panes show commands as cards, and Settings is rebuilt.

### New

- **Computers home** — every computer as a card with its connection, its tabs and what each one
  is doing, chips to show only what needs you, works or waits, and New tab on the card. The gear
  opens Settings and + pairs a computer.
- **Tabs and Panes sheets** — tap a pane's title to switch tabs or open a new one; the pane
  picker lists every pane of the tab.
- **Command cards** — each command shows as a card with its state, output laid out for the
  phone, and its log lines while it runs; tap a card for its actions.
- **Question card** — when an agent asks, the question docks above the command line with its
  answers, and folds away until you are ready.
- **Terminal view** — pinch to zoom the full-screen terminal, or use − and +.

### Improved

- **Settings** — a page of its own behind the gear, with each computer on its own page.
- **Fewer places to look** — Now, the tab bar and the Run page are gone; what they showed now
  lives on Computers and in the pane.

## 0.2.0 · update 4 — 2026-10-15

Now for one computer: its connection at the top, chips to show one kind, and idle agents in view.

### Improved

- **One computer on Now** — with one computer paired or picked, Now names it and its
  connection, chips show only what needs you, works or waits, idle agents are listed with how
  long they have waited, and finished commands fold into one row.

## 0.2.0 · update 3 — 2026-10-15

Now handles several computers: pick one or see all, with what waits folded away.

### New

- **Choose computers on Now** — with two or more paired, the pill under Now shows every
  computer or the one you pick; while it mixes them, each avatar carries the computer's
  two-letter badge in its own color.

### Improved

- **A shorter Now** — Working shows three sessions, then "more working"; idle agents and
  finished and failed commands fold into one row you open when you want them.
- **Sessions by name** — Claude Code and Codex sessions show their own name, with the
  folder and branch beneath (needs Rift 0.6.0 on the computer).
- **Round buttons** — Run is a round button, and a question's answers are round pills.

## 0.2.0 · update 2 — 2026-10-15

A fresh look: glass headers, project avatars, search on Computers and rounder keys.

### New

- **Search tabs and commands** — a search bar on Computers finds tabs on every computer
  by title, command, program or folder.
- **Terminal view** — the pane's header shows its screen as it is, whatever runs, until
  you press it again.
- **Paste and Shift keys** — Paste types your clipboard; Shift applies to the next key.
  Add them in Settings › Keys.

### Improved

- **New look** — round glass headers whose back button counts the panes that need you,
  colored avatars for each project, round keys with icons, and a round command line with
  its own run button.
- **Hide keyboard** — the key row starts with a key that puts the keyboard away.

### Fixed

- **What's New closing itself** — after an update, What's New stays open until you close
  it.

## 0.2.0 · update 1 — 2026-10-15

Page titles stay below the clock after you type.

### Fixed

- **Titles under the clock** — after typing in the Run sheet or any field, the Now,
  Computers and Settings titles no longer slide up under the status bar.

## 0.2.0 — 2026-10-15

Updates you can see and control: what changed, when to check, and the version you run.

### New

- **What's New** — after an update, the app shows what changed once; Settings › About ›
  What's New lists the changes of every version.
- **Update checks** — Settings › About › Check now looks for an update on demand, and
  Check for updates automatically turns the automatic checks off or on.
- **Open a tab while Rift is closed** — when your computer allows it, a computer whose Rift
  window is closed offers Open a tab: the shell starts on the computer, and the tab appears
  there when you open Rift.
- **Opening animation** — the app opens on Rift's prompt typing its name, in under a second.

### Improved

- **Version** — Settings › About names the update you run, such as "0.2.0 · update 1".

## 0.1.0 · update 2 — 2026-10-15

The tab bar is always there and steps aside while you scroll; updates arrive while the app is open.

### Improved

- **Tab bar** — shows from the first launch, before a computer is paired; on iPhone it
  shrinks while you scroll down and returns when you scroll up.
- **Updates** — the app also looks for an update while it is open and when you come back to
  it, and offers to restart once one has downloaded.

### Fixed

- **Page ends** — the last item on a page no longer sits far above the tab bar.

## 0.1.0 · update 1 — 2026-10-14

Smoother screen transitions on iPhone.

### Fixed

- **Screen transitions** — going back no longer flashes a white edge
  around the screen.

## 0.1.0 — 2026-10-14

The first release of the Rift companion: follow and drive the terminals on
your computers from your phone, end to end encrypted.

### New

- **Pairing** — scan the QR code under Rift's Settings → Remote access; the
  phone remembers each computer and reconnects by itself, on your network or
  from anywhere through a relay.
- **Now** — what needs you, what is running and what just finished, across
  every paired computer.
- **Live panes** — follow a pane's blocks as they run, open a block's full
  output, and switch to a terminal view for full-screen programs.
- **Run commands** — type or pick a command, with completions and chips for
  folders, branches and recent commands; ⌃C and the other control keys are
  one tap away.
- **Answers** — when a command waits for yes or no, answer from the alert or
  the lock screen.
- **Live Activities** — a command you asked to watch shows its elapsed time
  on the lock screen until it finishes.
- **Alerts** — finished and failed commands notify you, also while the app
  is closed through ntfy.
- **App lock** — Face ID or the device passcode locks the app, and can
  confirm every command before it runs.
- **Updates** — the app downloads improvements by itself; Settings → About
  shows the version and offers *Restart now* when one is ready.
