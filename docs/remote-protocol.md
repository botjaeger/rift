# Remote protocol (version 2)

The wire format between the Rift remote gateway (crate `rift-remote`, run by
`rift-terminal remote`) and the mobile companion (`mobile-next/`). Phase 1 of the
[mobile companion](remote-access.md): paired devices, end-to-end encryption,
command entry and control keys on the local network; Phase 2 adds the relay
and push, Phase 3 the terminal screen for full-screen programs, typed text,
more keys and output paging (§ Phase 3). The
[threat model](mobile-threat-model.md) says what it protects.

The Rust types in `crates/rift-remote/src/protocol.rs` and the TypeScript
types in `mobile-next/src/protocol/types.ts` both decode every file in
`crates/rift-remote/fixtures/`; a change to the format changes those files
first, and both test suites fail until both sides follow. The Noise
interoperability transcript in `fixtures/noise/` is produced by the Rust side
(`snow`) and replayed by the TypeScript side.

## Transport

- One WebSocket per connection, **binary** frames only (a text frame closes
  the connection).
- Every connection runs the Noise handshake
  `Noise_XX_25519_ChaChaPoly_BLAKE2s` with the prologue `rift-remote/2`
  (ASCII). Handshake message 1 (client → gateway), 2 (gateway → client) and
  3 (client → gateway) are one WebSocket frame each. After it, every frame is
  one Noise transport message.
- **Pinning.** The client knows the gateway's static public key from pairing
  and aborts the handshake when message 2 carries another key.
- **Payloads.** Message 2 carries the gateway's `hello` (below); message 3
  carries the client's `hello`.
- **Messages.** After the handshake, each protocol message is a UTF-8 JSON
  object, encrypted in chunks: every Noise plaintext starts with one flag
  byte, `0x00` for the last chunk of a message and `0x01` when more follow,
  then at most 65 000 bytes of the JSON text. A message is decoded once its
  last chunk arrives. Flag `0x02` is a byte-stream frame (§ Byte stream),
  sent only to a phone that asked for one.
- Every JSON object carries `"t"`, its type. Unknown `"t"` from the client
  gets `error` `bad_request`; the client ignores unknown types (forward
  compatibility).
- The gateway listens on `0.0.0.0:7878` by default (`remote_listen`); the
  pairing link lists every non-loopback IPv4 address it is reachable on.

### Handshake payloads

Gateway (message 2):

```json
{"v":2,"host":"studio-mac","os":"macos","version":"0.1.0"}
```

`host` (here, in `welcome` and in the pairing link's `n`) is the computer's
name as its owner sees it: macOS's ComputerName, Linux's `PRETTY_HOSTNAME`
from `/etc/machine-info`, else the network hostname. The app shows the
latest one it received.

Client (message 3), from a paired device:

```json
{"v":2,"name":"Sam's iPhone","platform":"ios","started":1765400000000}
```

and when pairing (first connection with a pairing secret):

```json
{"v":2,"name":"Sam's iPhone","platform":"ios","pair":"<pairing secret, base64url>"}
```

- The gateway accepts the connection when the client's static key is a
  paired device, or when `pair` is a live pairing secret: it then records the
  device (name, platform, static key, the secret's permission) and spends the
  secret. Name and platform are kept to 64 characters without control or
  bidirectional formatting characters (the desktop's toasts drop those from
  a command too). Anything else gets `error` `auth` and the socket closes.
- `started` (optional, epoch ms): when the app made the connection object, the
  same on each of its reconnects. Of one device's sessions the gateway keeps
  the newest object's: a session with a later `started` ends the device's
  sessions with an earlier or equal one, and one with an earlier `started`
  than a live session of the device is refused with `error` `busy` ("a newer
  connection from this device is open"; history `replaced`, not a failure).
  A reloaded app leaves its old objects connected and pinging; this frees
  their slots. Only the Noise-proven key's own sessions; never tunnels;
  sessions without `started` (older apps) are untouched.
- `v` other than 2 gets `error` `version` and the socket closes.
- The first message after the handshake is the gateway's `welcome`.

## Pairing link

`rift-terminal remote pair` and Settings › Remote access › *Pair a phone*
create a one-time secret (16 random bytes, valid 2 minutes, one use) and
show it as a QR code and as text. Settings' *Cancel* (and changing *The new
phone can only watch* while a code shows) removes the secret from
`pairing.json` at once:

```
rift-remote://pair?a=192.168.1.29:7878,10.0.0.5:7878&k=<gateway static public key, base64url>&s=<secret, base64url>&n=studio-mac&p=operate
```

- `a`: addresses to try in order; `k`: the key the client pins; `s`: the
  secret; `n`: the host name to show; `p`: `operate` or `view`.
- The app opens this link from its scanner, from a paste, or as a deep link
  (the system camera scanning the QR opens it).

## Devices and permissions

- `operate`: everything below. `view`: no `run`, `keys`, `text`, `paste`, `say`, `mouse`, `fit`, `take`, `tall`, `open`, `close`, `restart`, `move`, `start`,
  `upload`, `attach`, `drop` or
  `complete` (its history can hold secrets typed on a command line, and
  path completion lists any folder), and no `diff` of an untracked file
  (its whole content: a `.env`, a key); they get `ack` with `error`
  `forbidden`. A `view` device may open a `feed` view of a coding agent,
  never a `program` one (§ Views of a coding agent). `changes` still lists untracked files to `view` devices
  (path, status and line counts, no content). A `view` device may `scroll`
  a pane's own view (the primary screen), not send its program the wheel
  (wheel reports, or arrow keys under alternate scroll): that `scroll` is
  `forbidden`.
- The desktop lists, renames nothing, and revokes devices (Settings ›
  Remote access, or `rift-terminal remote devices` / `revoke ID`). A revoked
  device's open connections close within 1 second, and its key is refused
  from then on.
- A client may remove itself with `forget`.

## Limits

| Limit | Value |
|---|---|
| Client message | 4 KiB of JSON (an `upload` chunk 62 KiB); larger closes the connection. The larger limit holds only for an authenticated `operate` device and only for a message whose `t` is `upload` (told before the rest is parsed); handshake frames and a `view` device's frames stay within the 4 KiB message's frame |
| Gateway message | 1 MiB of JSON (in ≤ 65 000-byte chunks); an answer to a request with an `id` that would be larger (JSON escapes can grow a bounded page several times) is an `ack` `too_large` instead |
| Concurrent connections | 8; the ninth is refused with `error` `busy` after the handshake, unless its key has connections silent for half the idle timeout, or sessions from an older connection object (`started`): those end instead (what a dropped network or a reloaded app left behind) |
| Handshake deadline | 5 s after the socket opens |
| Failed handshakes | 10 per minute per remote address; then refused for a minute. A socket the peer closes before it sent a byte of the first Noise message (a phone dials several addresses at once and drops those that lose) is not one, nor is one through the relay that closes before the whole message (no address is limited there); one held open until the handshake deadline is |
| Open sockets | 16, those still in their handshake included; one more is closed without an answer |
| Idle | the gateway pings every 15 s and drops a client silent for 45 s |
| Blocks per `snapshot` / `older` | 30, newest last |
| A block's `command` | at most 16 KiB (cut on a character boundary) |
| Output per block | the last 500 lines and at most 64 KiB; `dropped` counts the lines before them (a row the scrollback limit already discarded counts as one line) |
| Replay ring | the last 256 `update`s per pane |
| Poll interval | 100 ms for subscribed panes (a pane's screen every 16 ms for 600 ms after a `scroll`, `keys` or `text` to it), 1 s for the topology |
| `run` | 4 per second per connection; the command at most 2 KiB, one line |
| `keys` | 20 keys per message, 20 messages per second per connection |
| `text` | 1 KiB per message, one line without control characters; counts against the `keys` rate |
| `paste` | 48 KiB of text per message, line breaks and tabs the only control characters; counts against the `keys` rate; only an `operate` device's message may pass 4 KiB |
| `say` | as `paste` |
| `mouse` | a click per message; counts against the `keys` rate |
| `open`, `close`, `restart`, `start` | 2 per second per connection, together |
| `fit` | 4 per second per connection; `cols` 20 to 300, `rows` 5 to 120 (clamped) |
| `take` | 4 per second per connection |
| `view` | 4 per second per connection; `cols` and `rows` as in `fit`; 4 open views for one phone and 16 in all, and one more closes the one unused for the longest time |
| `tall` | 4 per second per connection (apart from `fit`); a hold lasts 8 s after the last `on` |
| `scroll` | at most 50 lines either way (clamped), 40 per second per connection (apart from `keys`); every line of a `scroll` reaches the program as a wheel report or an arrow key |
| `history` | at most 200 lines and 1 MiB per answer (a longer range keeps its end; lines leave from its start until it fits), 10 requests per second per connection |
| `upload` | an image of at most 10 MiB, PNG or JPEG by its first bytes, or with `ext` (1 to 8 of `a-z0-9`) a file of any bytes; chunks of 1 to 45 000 bytes (60 000 base64 characters); one upload in flight and 1 started per second per connection; at most 2 in flight across the gateway; 60 s from the first chunk to the last; at most 8 held (`hold`) per device |
| `output` | 1 to 500 lines and at most 64 KiB per answer, 10 requests per second per connection |
| `screen` | at most 300 columns and 120 rows (the top-left part of a larger screen), one per 100 ms (per 16 ms for 600 ms after a `scroll`, `keys` or `text`) |
| `usage` | at most 1000 panes per answer (`more`); shares `output`'s rate |
| `ai_limits` | at most 100 accounts of 20 limits; an account's `who`, `age` and `note` 300 characters, every other text 80 (cut, without control characters); shares `output`'s rate |
| `ai_limit_alert` | `title` and `text` 300 characters each; at most 12 taken from the desktop at once |
| `complete` | the line at most 1 KiB; at most 50 `items` and 50 `history` entries of 1 KiB each; shares `output`'s rate |
| A pane's `waiting` / `running` | prompt 300 characters, 9 choices of 200, 12 context lines of 200; `running.line` 200 characters |
| `failed` | 8 shells, 8 lines of 200 characters each, without control characters |
| `topology` text | a tab's `title`, a pane's `job` and `last_command` at most 1024 characters each (cut) |
| Requests at work | 64 per connection; past that the gateway stops reading the socket until one is done (and does not count the client as silent) |
| A request's wait | 5 s behind others of its connection; then it is refused, not carried out (see Order) |
| Inputs after a lost one | refused for the same pane until 2 s after the last such refusal (see Order) |

### Order

A window can take seconds to answer. What needs it holds up nothing else:

- Requests that need a window are carried out one after another, in the order
  they were sent, and answered in that order. `ping`, `visible`, `push`,
  `notify` and `forget` do not wait for them: a `pong` can come before the
  answer to an earlier request. Live output, screens and `stream` frames go
  on meanwhile. The `update` and `done` a request causes can come before
  its `ack`; the `topology` it causes always does (`open`, `close`, `restart`, `move`).
- A request with an `id` that waited over 5 s behind others is answered
  `ack` `busy` ("Your Mac is not answering", "Your computer is not
  answering" elsewhere) with `"not_answering": true`, and is not carried
  out. Chunks of an `upload` are exempt (it has its own deadline), and so is
  a `fit` that gives the size back.
- `not_answering` is also set when the window itself did not answer an input
  within 5 s. It is absent in every other `ack`, and from older gateways. A
  client shows the `message`, does not read the `busy` as "at its prompt" or
  "running a command", and does not send the request again by itself.
- A client may send inputs without waiting for their answers, so one lost
  input would leave the end of a line, with its `enter`, to run alone. After
  an input (`run`, `keys`, `text`, `paste`, `mouse`, `attach`) to a pane was
  answered with `not_answering`, every other input of the connection to that
  pane is refused the same way: those that wait, and those that arrive less
  than 2 s after the last such refusal was sent. Each refusal starts the 2 s
  again. Other panes, and other requests, are not affected. After `keys`,
  `text` or `paste` refused with `rate`, the same holds for the next `keys`,
  `text` and `paste` to that pane; a `run` still goes.
- The rate of an input counts when the gateway read it, not when the window
  got to it.
- When the gateway ends a connection (`revoked`, `permission`, `displaced`,
  `too_slow`, `stopped`), or the device sends `forget`, requests that still
  wait are dropped. When the client closes it, the ones the gateway had read
  are still carried out, unless the device is revoked before their turn.

## Client → gateway

```json
{"t":"subscribe","pane":12,"after":null}
{"t":"subscribe","pane":12,"after":41}
{"t":"older","pane":12,"before":87}
{"t":"unsubscribe"}
{"t":"run","id":"r1","pane":12,"command":"cargo fmt --all"}
{"t":"keys","id":"k1","pane":12,"keys":["ctrl+c"]}
{"t":"forget"}
{"t":"ping","n":3}
{"t":"push","token":"ExponentPushToken[…]","ntfy":null,"long_ms":30000,"show_command":false,"failures_only":true}
{"t":"push","token":null,"ntfy":"https://ntfy.sh/rift-x7Kq2mP9vT4wL8nR3sY6hZ","long_ms":30000,"show_command":false,"failures_only":false}
{"t":"push","token":null,"ntfy":null,"long_ms":null,"show_command":false,"failures_only":false}
{"t":"push","token":null,"ntfy":"https://ntfy.sh/rift-x7Kq2mP9vT4wL8nR3sY6hZ","long_ms":null,"show_command":false,"failures_only":false,"ai_limits":true}
{"t":"notify","pane":12}
{"t":"notify","pane":12,"off":true}
{"t":"visible","on":false}
{"t":"text","id":"x1","pane":12,"text":":wq"}
{"t":"paste","id":"p1","pane":12,"text":"first line\nsecond line\n\tindented"}
{"t":"mouse","id":"m1","pane":12,"col":4,"row":7}
{"t":"screen","pane":12,"mode":"auto"}
{"t":"output","id":"o1","pane":12,"block":86,"from":0,"limit":500}
{"t":"open","id":"n1","pane":12,"kind":"tab"}
{"t":"open","id":"n3","pane":12,"kind":"tab","cwd":"/Users/me/code/project1"}
{"t":"close","id":"c1","pane":12,"kind":"pane"}
{"t":"close","id":"c2","pane":12,"kind":"tab"}
{"t":"restart","id":"r1","pane":12}
{"t":"move","id":"v1","pane":12,"kind":"tab","to":0}
{"t":"move","id":"v2","pane":14,"kind":"pane","to":1}
{"t":"chip","id":"m5","pane":12,"kind":"docker"}
{"t":"reset_elapsed","id":"r7","pane":12}
{"t":"scroll","id":"s1","pane":12,"lines":3}
{"t":"upload","id":"u1","pane":12,"size":68,"offset":0,"data":"iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII="}
{"t":"upload","id":"u2","pane":12,"size":5,"offset":0,"data":"aGVsbG8=","ext":"txt"}
{"t":"upload","id":"u3","pane":12,"size":5,"offset":0,"data":"aGVsbG8=","ext":"txt","hold":true}
{"t":"attach","id":"a1","pane":12,"file":"rift-paste-1760364000123-0a1b2c3d.png"}
{"t":"drop","id":"d1","file":"rift-paste-1760364000123-0a1b2c3d.png"}
```

- `subscribe` follows one pane (a new `subscribe` replaces the old one).
  `after` is the last `seq` the client applied for that pane: when the ring
  still holds every `update` after it, the gateway replays them; otherwise (or
  with `after: null`) it sends a fresh `snapshot`.
- `older` asks for up to 30 blocks older than block id `before`.
- `run` submits a command line to a pane that is at its prompt, exactly as if
  it were typed in the pane's editor and Enter pressed: it becomes a block,
  goes into history, and the desktop shows a toast naming the device. A pane
  that is running something answers `ack` with `error` `busy`; use `keys`
  there. The command may not contain a newline or a control character.
  While the pane's shell is `starting` (its `start`, below) the command waits
  for the first prompt and runs then, one time; a second one is `busy`. When
  the shell ends, or the computer cannot see its prompt, the command never runs.
  It also never runs when the device was removed or may only view by then, or
  when remote access went off.
- `keys` sends keys to the pane as if pressed on the desktop (raw to the
  program when one is running, to the editor at a prompt). At a prompt no
  key puts text on the command line: `shift+enter`, `alt+enter`,
  `alt+space`, `up`/`down` (history), `ctrl+r` (history search), `tab`
  (completion) and `ctrl+right` (the ghost suggestion) do nothing, and
  `enter` while the command line has text (the desktop user's draft)
  answers `ack` with `error` `busy`, message `the command line has text;
  send the command with run` (an empty line's `enter` passes). A command
  line only arrives through `run`. A name is
  optional modifiers, in this order and each at most once, `ctrl+`,
  `alt+`, `shift+`, then a base key: `esc`, `tab`, `enter`, `backspace`,
  `delete`, `insert`, `up`, `down`, `left`, `right`, `home`, `end`,
  `pageup`, `pagedown`, `f1` … `f12` (with any modifiers or none); `a` …
  `z` and `space` only with `ctrl+` and/or `alt+` and without `shift+`
  (plain letters are `text`). So `ctrl+c`, `shift+tab`, `alt+b`,
  `ctrl+alt+delete`, `shift+f5`, `ctrl+space`; not `ctrl+A`, `shift+ctrl+c`,
  `shift+a`, `a`, `space`.
- `text` types printable text into the program running in the pane, as if
  typed on the desktop's keyboard (the program's keyboard mode applies;
  under the kitty keyboard protocol's "report all keys" each character is
  one key press). It is one line without control characters (`enter`,
  `tab`, `backspace` are `keys`), at most 1 KiB. A pane at its prompt, or
  one whose submitted command the shell has not started yet, answers `ack`
  with `error` `busy`: a command line goes through `run`, so it is always
  confirmed as one. Two exceptions, where the gateway cannot tell a
  prompt from a program, take text: a shell without Rift's shell
  integration, and a prompt drawn on the alternate screen (tmux, screen,
  an ssh session running one). A pane whose last block reads as a prompt
  while a program other than the shell holds its terminal (a reattached
  agent whose replay lost its command's start, a program printing a prompt
  marker) is running that program: it takes text and images, as the
  topology's `running` says, and `run` is `busy` there. The desktop's
  toast names the device, never the text (it may be a password).
- `screen` sets what the gateway sends of the subscribed pane's terminal
  screen (§ Phase 3): `off` (the default after every `subscribe`), `auto`
  (while the pane shows the alternate screen: vim, less, htop) or `on`
  (always). `pane` must be the subscribed pane, else `error` `bad_request`;
  a `screen` for the pane whose `subscribe` was just refused (`no_pane`: it
  closed while the app was away) is dropped without a second error.
- `output` asks for lines `from` … `from + limit - 1` of a block's output
  (§ Phase 3).
- `fit` (`{"t":"fit","id":"f1","pane":12,"cols":64,"rows":40}`, feature `fit`)
  says the phone's size for the subscribed pane: a full-screen program there
  has it while the phone owns the program (§ Who has a full-screen program); `{"t":"fit","id":"f2","pane":12,"cols":null,"rows":null}`
  releases it. `cols` and `rows` are both numbers or both `null`, else `ack`
  with `error` `bad_request`; so is a `fit` for a pane the client does not
  follow. Answered with `ack` like `keys`; `view` devices get `forbidden`.
- `take` (`{"t":"take","pane":12}`, feature `owner`) makes this phone the
  owner of the pane's full-screen program without input to it (§ Who has a
  full-screen program). It carries no `id` and gets no `ack`: the `owner`
  message on the stream answers it. A refusal is an `error` (`forbidden` for
  `view` devices, `rate`, `no_pane`).
- `tall` (`{"t":"tall","id":"h1","pane":12,"on":true}`, feature `tall`, with
  `stream`) holds the pane's full-screen program 1000 rows tall, its columns
  kept, so a phone following its byte stream scrolls the program's document
  on its own (§ Byte stream); `"on":false` gives its size back. A lease: the
  desktop gives the size back 8 s after the last `on`, so the phone sends it
  again every 3 s while it wants the hold. Refused with `busy` unless
  the pane shows a full-screen program that this phone owns;
  `view` devices get `forbidden`. The new size reaches the phone as a
  `stream_resize` in byte order.
- `open` (feature `open`) opens a shell next to `pane`: `kind` `tab` is a
  new tab in the pane's window, `pane` a new pane split to its right; both
  start in `cwd` when the phone names one (feature `open_cwd`; absolute,
  a folder on the computer, whatever the desktop's `working_directory`
  says), else where a new pane from that pane would (its folder, or the
  desktop's `working_directory`). A `cwd` that is not a folder there
  (deleted since the phone kept it, relative, past 1024 bytes) is refused
  with `ack` `error` `bad_request` before anything opens; the folder never
  travels as a typed `cd`. The desktop shows it and a toast naming the
  device. Every connection gets the `topology` holding the new pane before
  the `ack`, which names it in `pane`. A window that cannot split the pane
  answers `ack` with `error` `busy`.
- `close` (feature `close`) ends a shell: `kind` `pane` closes `pane` (its
  shell ends, as ⌘W on the desktop), `tab` closes the whole tab holding
  it. The desktop does not ask about running commands (the phone asks its
  user first) and shows a toast naming the device; closing the window's
  last tab closes the window, as ⌘W does. Every connection gets the
  `topology` without the closed panes before the plain `ack` (`{"t":"ack",
  "id":"c1","ok":true}`). A pane that does not exist answers `ack` with
  `error` `no_pane`; `view` devices and a desktop with `remote_access` off
  answer `forbidden`. A background shell (see `start`) is a tab of one
  pane: both kinds end it.
- `restart` (feature `restart`) brings a pane with `ended` (§ topology,
  below) back in its place, as the bar over it does on the desktop: a pane
  that lost the session service connects to the same shell again
  (Reconnect), any other one starts its program again (Restart). The desktop
  shows a toast naming the device. Every connection gets the `topology`
  where the pane has no `ended` before the plain `ack`; the app then
  subscribes to the pane again, because its blocks can be another shell's. A
  pane that runs is left as it is, with a plain `ack`: two devices can press
  at the same time. `no_pane` for an unknown pane; `view` devices and a
  desktop with `remote_access` off answer `forbidden`.
- `chip` (feature `prompt_chips`) asks what a pull request, interpreter, Docker
  or Time on tab chip opens: `kind` is `pr`, `python`, `php`, `docker` or
  `elapsed` (§ Prompt chip menus); answered with `chip`.
- `move` (feature `move`; `{"t":"move","id":"v1","pane":12,"kind":"tab","to":0}`) reorders: `kind`
  `tab` moves the tab holding `pane` to position `to`, counted over the tabs of the pane's
  desktop process as `topology` lists them (a tab's `index`); `kind` `pane` moves `pane` to
  position `to` among its tab's panes (0-based, as listed), exchanging its place in the split
  layout with each pane it passes. The desktop keeps the active tab and pane, and refuses
  (`ack` `busy`) a position outside the pane's own window or tab, or across the pinned / group
  zone of a tab (as its own tab drag). Every connection gets the new `topology` before the plain
  `ack`; `no_pane` for an unknown pane; `view` devices and a desktop with `remote_access` off answer
  `forbidden`. A background shell cannot be moved. Limit: 4 per second per connection, apart from
  `open` / `close`.
- `usage` (`{"t":"usage","id":"u1"}`, feature `usage`) asks what the programs
  in every pane use; answered with `usage` (§ Memory and CPU). `view` devices
  may ask.
- `ai_limits` (`{"t":"ai_limits","id":"l1"}`, feature `ai-limits`) asks for
  the limits of the computer's AI accounts; answered with `ai_limits` (§ AI
  limits). `view` devices may ask.
- `reset_elapsed` (feature `prompt_chips`) restarts the clock of the tab
  holding `pane`, as the Time on tab card's Reset does on the desktop. Answered
  with `ack`; `view` devices and a desktop with `remote_access` off answer
  `forbidden`, an unknown pane `no_pane`. Every connection gets the new
  `topology` before the `ack`.
- `start` (`{"t":"start","id":"n2"}`, feature `start`) starts a shell on a
  computer whose user allows it while no Rift window is open
  (macOS, `remote_access` with durable sessions): the gateway keeps the shell in the session
  service and lists it in a background window (`{"pid":0,"background":true,
  "tabs":[…]}`; at most 8 shells), whose panes take `subscribe`, `run`,
  `keys`, `text`, `screen`, `output` and `open` `tab` (another background
  shell) like any other. With a window open it opens a tab there instead.
  Every connection gets the `topology` with the new pane before the `ack`,
  and the computer shows a notification naming the device. When Rift opens
  it shows the background shells as tabs, and the background window leaves
  the `topology`. A computer that does not allow it answers `ack` with
  `error` `forbidden`.
- `scroll` (feature `scroll`) scrolls `pane` as the desktop's mouse wheel
  over it would: `lines` up (negative: down, toward the newest), at most 50
  either way (clamped; 0 does nothing). The desktop decides what that is
  from the pane's terminal modes, exactly as for its own wheel: a program
  that tracks the mouse (Claude Code's fullscreen renderer, vim with
  `mouse=a`, htop) gets that many wheel reports at the middle of
  its screen, with no modifiers; a full-screen program without mouse
  tracking under alternate scroll (DECSET 1007: less, man) gets arrow keys
  in its cursor mode; any other alternate screen nothing; on the primary
  screen the phones' own view of the pane moves: the styled screen that
  `screen` `on` sends, scrolled within that screen's own list of lines
  (clamped to its top, so scrolling back down starts at once). The
  desktop's view never moves for a phone, and the desktop's scrolling never
  moves the phones'. The phones' view stays on what it shows as new output
  arrives (as the desktop's does), and follows the end again once it is
  scrolled back down or a phone sends `run`, `keys` or `text` to the pane.
  Answered with `ack`. A `view` device may move the view; where the wheel
  would reach the program it gets `forbidden`. A pane in the background
  window (`start`) has no view: `busy`. No toast: scrolling is not typing.
- `paste` (feature `paste`) gives text to the program running in `pane` as one
  paste: bracketed where the program asked for bracketed paste (DECSET 2004),
  so its line breaks submit nothing. Several lines to a program without it are
  refused (`the program takes one line at a time`), never typed: each break
  would press Enter. Any other control character is `bad_request`, so no
  escape sequence leaves the paste; over 48 KiB is `too_large`. A pane at its
  prompt is `busy`, as for `text`.
- `mouse` (feature `mouse`) is a left click, press and release, at a 0-based
  cell of `pane`'s screen, for a program that tracks the mouse. Any other
  program answers `the program does not track the mouse`; the phone says so
  under the screen for 4 seconds or until the next tap (held tall, it opens
  the keyboard instead and says nothing).
- `upload` (feature `upload`) pastes an image into the program running in
  `pane`, as a file dropped on the desktop window is: the desktop saves it
  and pastes its path (shell-quoted, a space after), which Claude Code and
  Codex read as an attached image. The image goes in chunks: `size` is its
  length in bytes (1 to 10 MiB), every chunk carries the same `id`, `pane`
  and `size`, `offset` is the chunk's first byte (0, then the bytes sent
  so far: in order, no gaps) and `data` 1 to 45 000 bytes in standard
  base64 (with padding; a chunk of whole 3-byte groups decodes on its own).
  A chunk at offset 0 starts a new upload and drops one still arriving.
  The gateway answers once: `ack` after the last chunk once the path is
  pasted, or an error `ack` at the first chunk that fails, whose later
  chunks it then drops unanswered. The first chunk is checked against the
  pane before any more arrive (a pane at its prompt is `busy` at once).
  The gateway holds `size` bytes for the image from its first chunk, at
  most 2 images across all connections at once, and drops one that has not
  arrived whole within 60 s of its first chunk. The type comes from the
  first bytes only, PNG (`89 50 4E 47 0D 0A 1A 0A`) or JPEG (`FF D8 FF`),
  else `bad_request`; nothing the client sends names the file. Errors, by
  `message`:
  - `forbidden`: `this device may only view` (`view` devices),
    `remote access is off on the desktop`.
  - `rate`: more than one upload started a second.
  - `too_large`: `size` over 10 MiB.
  - `bad_request`: `the image is empty`, `not a PNG or JPEG image`, `an
    upload chunk out of order` (a gap, another `id`, `pane` or `size`),
    `data is not base64`, `a chunk holds 1 to 45000 bytes`, `more bytes than
    the upload's size`.
  - `busy`: `pane N is at its prompt; an image goes to a running program`
    (also while a submitted command has not started yet, as for `text`),
    `the image took longer than 60 s to arrive; try again` (past the
    deadline, answered without waiting for another chunk), `other images are
    arriving; try again in a moment` (2 already), `the desktop cannot hold
    the image now` (its memory refused `size`), `images and files go to a shell in a
    Rift window` (a background shell), `cannot save the upload: …` (the
    uploads folder is not writable, or is not a folder: a link there is
    refused), or the window's own reason when it did not answer.
  - `no_pane`: `no pane N`.

  The desktop shows a toast naming the device ("<device> pasted an
  image").

  With `ext` (feature `upload_files`) the upload is a file of any bytes,
  never sniffed: `ext` is its extension, 1 to 8 of `a-z0-9`, and every chunk
  carries the same one. All of the above holds (operate only, a running
  program, 10 MiB, the rates and the deadline), with "file" for "image" in
  each message, plus `bad_request` `ext holds 1 to 8 of a-z and 0-9` (`PNG`,
  `../x`, nine characters, empty). The phone's file name never leaves it:
  the gateway makes the name and only `ext` ends it. The file is saved 0600,
  nothing runs it, and only its shell-quoted path is pasted, with no Return.
  Without `ext` a GIF or anything else that is not a PNG or JPEG stays refused;
  a gateway without the feature refuses a file that way too, so the app checks
  the feature first. The toast says "<device> pasted a file" for anything but
  `.png` and `.jpg`.

  With `"hold":true` on every chunk (feature `upload_hold`) the upload is
  saved and not pasted, so the phone sends an attachment while its message is
  still being written. The checks and errors are the same; the `ack` carries
  the saved file's name as `file`.
- `attach` (feature `upload_hold`) pastes a held upload's path into the
  program running in `pane`, as `upload` does, with the same errors. `file` must be one
  this device held and has not attached, else `no_file` (also after the
  gateway restarted, or once the file is gone): the phone then sends the
  whole upload. A refused paste keeps the file for another `attach`.
- `drop` (feature `upload_hold`) deletes a held upload that was not attached;
  one this device does not hold is left alone and answered `ok`. A device
  holds at most 8 uploads, and one more deletes its oldest. `attach` and
  `drop` are for `operate` devices and count against the `keys` rate.
- `id` is chosen by the client (at most 64 characters) and returned in `ack`
  (or, for `output`, in the `output` answer).
- `forget` removes this device from the desktop's paired devices and closes
  the connection.
- `ping` is answered with `pong` carrying the same `n`.
- `push`, `notify` and `visible`: alerts while the app is closed (see § Push). No
  reply; a malformed one gets `error` `bad_request`.

## Gateway → client

```json
{"t":"welcome","v":2,"host":"studio-mac","os":"macos","version":"0.1.0","device":"d3f1","permission":"operate","features":["screen","text","output","push_failures","push_ntfy","git","notify_off","chips","waiting","complete","running","open","close","move","fit","prompt_chips","closing","scroll","upload","upload_files","upload_hold","paste","mouse","clipboard","history","stitch"],"addresses":["192.168.1.29:7878"]}
{"t":"topology","windows":[{"pid":4242,"tabs":[{"index":0,"title":"rift","active":true,"panes":[{"id":12,"active":true,"cwd":"/Users/me/rift","job":null,"last_command":"cargo test","last_exit":0,"git":{"branch":"main","ahead":1,"behind":0,"dirty":true,"files":3,"added":42,"removed":7}}]}]}]}
{"t":"snapshot","pane":12,"seq":41,"blocks":[Block],"has_older":true}
{"t":"update","pane":12,"seq":42,"blocks":[Block],"removed":[80]}
{"t":"older","pane":12,"blocks":[Block],"has_older":false}
{"t":"ack","id":"r1","ok":true}
{"t":"ack","id":"r2","ok":false,"error":"busy","message":"pane 12 is running a command"}
{"t":"ack","id":"x3","ok":false,"error":"busy","message":"Your Mac is not answering","not_answering":true}
{"t":"ack","id":"n1","ok":true,"pane":14}
{"t":"done","pane":12,"block":87,"command":"cargo test","exit":0,"duration_ms":260500}
{"t":"pong","n":3}
{"t":"theme","theme":Theme}
{"t":"closing","reason":"update","back_in_s":60}
{"t":"closing","reason":"quit"}
{"t":"closing","reason":"remote_off"}
{"t":"error","code":"auth","message":"this device is not paired"}
{"t":"screen","pane":12,"cols":80,"rows":24,"alt":true,"cursor":[23,1],"full":false,"lines":[[0,[["top - 10:02:11 up 3 days",null,null,1]]],[7,[]]]}
{"t":"screen","pane":12,"cols":80,"rows":24,"alt":false,"cursor":null,"full":true,"fg":"d4d4d4","bg":"1e1e1e","rules":[[0,"3fb950"],[1,"3fb950"]],"lines":[[0,[["▾ ls",null,null,1],["✓ 0","3fb950","1a3a22",0]]],[1,[["a.txt",null,null,0]]]]}
{"t":"screen_end","pane":12}
{"t":"output","id":"o1","pane":12,"block":86,"from":0,"text":"   Compiling rift-pty v0.1.0\n","total":40}
```

- `welcome` carries `addresses`: where the phone can reach the gateway
  now, `host:port`, at most 16 (the configured ones, else the computer's
  current interface addresses; absent from older gateways and when there is
  no network). See Relay for how the app uses them.
- `welcome` follows the handshake, then `topology`, which is sent again
  whenever it changes. When a window does not answer within 300 ms, a gateway
  that knows an earlier `topology` sends that one, and the present one after
  it if it differs. A pane's `id` is the gateway's: the window's pid
  times 2^24 plus the window's own pane id (every window numbers its panes
  from 1), so it names one pane among all windows. Tabs come in the
  window's tab-strip order, a tab's panes in its layout order (left to
  right, top to bottom), not the order they were opened in. A tab pinned on
  the desktop's tab bar carries `"pinned":true` (absent when not); pinned
  tabs come first, as on the desktop. `features` lists what this gateway serves beyond
  Phase 2: `screen`, `text`, `output` (§ Phase 3), `push_failures`
  (`push.failures_only`, § Push), `push_ntfy` (`push.ntfy` and `visible`, § Push), `git`
  (a pane's `git` in `topology`, below), `notify_off` (`notify` with
  `off`, § Push), `chips` (`dirs`, `branches`, `changes`, `diff`, §
  Phase 3), `dirs_path` (`dirs` with a `path`, § Prompt chip menus), `open_cwd` (`open` with a `cwd`, below), `waiting` (a pane's `waiting` in `topology`, below),
  `complete` (§ Phase 3), `running` (a pane's `running` in
  `topology`, below), `fit` and `owner` (§ Phase 3), `views` (§ Views of a coding agent), `prompt_chips` (a pane's `chips`
  in `topology`, below, and the `chip` and `reset_elapsed` requests, §
  Prompt chip menus), `open` and `close`, `restart` (and a pane's `ended` in `topology`, below), `move` (tab and pane reorder), `closing` (below), `scroll` and
  `upload`, `upload_files`, `upload_hold`, `paste` and `mouse` (above), `clipboard`, `theme` and `history` (below), `usage` (§ Memory and CPU), `ai-limits` (listed only when the
  desktop has AI limits: `ai_limits`, `ai_limit_alert` and `push.ai_limits`, § AI limits), and `start` (listed only while
  the computer allows it: macOS, `remote_access`, durable sessions). A
  gateway that leaves
  the field out serves none of them; the app then hides what needs them.
- A pane's `ended` (gateways with the `restart` feature) says that its
  program ended and the desktop kept the pane, with its Restart or
  Reconnect bar: `{"exit":3}`, `exit` `null` when the code is not known, and
  `"lost":true` when the desktop lost the session service, which can still
  hold the shell. It is absent while the program runs. An ended pane has no
  `waiting`, `running` or `start`: nothing there takes an answer. The app
  shows the same words and the same action in the command line's place.
- A pane's `git` (gateways with the `git` feature) is the git status the
  desktop shows in its own prompt chips for that pane: `branch` (a short
  commit id when detached), `ahead` and `behind` its upstream, `dirty`
  (any change, untracked files included), and the uncommitted diff against
  HEAD as `files` changed, lines `added` and `removed`. It is absent when
  the pane is not in a repository or the desktop has not looked yet. The
  desktop refreshes it after a `cd` or a finished command, and every 3 s
  while a window is in use or a phone is connected: the panes of each
  window's active tab, and with a phone connected the panes of every tab.
  Without a phone, a pane in another tab keeps the value from when its tab was
  last active. Without the feature the field never appears
  and the app shows no git chips.
- A pane's `chips` (gateways with the `prompt_chips` feature) are the prompt
  chips the desktop draws above that pane's command line, exactly as it
  renders them: the pane's configured `prompt_chips` order, only those with
  something to show right now (none in shell-prompt mode), computed by the
  desktop's own chip code (`crates/rift-terminal/src/views/prompt_chips.rs`).
  Each is `{"kind":"docker","icon":"accent","full":[{"text":"flow","tone":"bright"},
  {"text":"3/4","tone":"success"}],"short":[{"text":"3/4","tone":"success"}],"attention":true}`.
  `kind` is the chip (`cwd`, `git_branch`, `git_diff`, `user`, `host`,
  `python`, `php`, `github_pr`, `docker`, `date`, `time12`, `time24`,
  `elapsed`); `full` is what the desktop shows, `short` the same shortened
  for a narrow row (a folder's name, the branch with its dirty dot, `102 +2.1k
  −970`, `#42`, a version without its patch, `3/4`) and equal to `full` for
  the chips with nothing to cut; both are runs of `{text, tone}`. `tone` names
  the desktop theme's colour role, so the phone draws its own palette:
  `bright`, `ui`, `dim`, `muted` (`text_bright`, `text_ui`, `text_dim`,
  `text_muted`), `success`, `error`, `warning`, `accent`, `magenta` (ANSI
  magenta, a merged pull request) and `indigo` (PHP's mark); `icon` is the
  glyph's tone. `attention` (left out when false) means the chip needs a look:
  a Docker container down or unhealthy. At most 16 chips of at most 6 runs of
  at most 200 characters. An app ignores a `kind` or `tone` it does not know
  (it draws the text in `ui`). The field is absent from a desktop without the
  feature; the app then draws a folder chip and, with `git`, the branch and
  changed files.
- A pane's `waiting` (gateways with the `waiting` feature) says the pane's
  running command waits for the user, and how to answer it:
  `{"kind":"choice","prompt":"Do you want to make this edit to session.rs?","choices":["Yes","Yes, allow all edits during this session (shift+tab)","No, and tell Claude what to do differently (esc)"],"selected":0,"numbered":true,"context":["Edit file","…"]}`.
  `kind` is `password` (the terminal reads a line without echo in line
  mode — `sudo`, `ssh`, `read -s` — or the cursor line reads like a
  password prompt; any program), `choice` (a coding agent's menu with its
  `❯` / `›` selector on the screen's last rows, Claude Code and Codex
  style; only while the pane runs a coding agent, so another program's
  menu-shaped output never takes a phone's answer) or `input` (an unread
  "needs your input" for the pane in the desktop's attention center, e.g.
  an agent's OSC 9 / 777 notification, while its command runs and until
  anything is typed into the pane — focus and mouse reports the terminal
  sends do not count; the phone answers with text its user types).
  `prompt` is the
  question (at most 300 characters), `choices` the menu's entries without
  their numbers (at most 9, each at most 200 characters; an entry wrapped
  over several rows is one entry, its rows joined), `selected` the
  entry under the selector, `numbered` whether the entries are numbered,
  `context` up to 12 screen lines above the question (each at most 200
  characters). `password` and `input` carry no choices and no context.
  Absent when nothing waits. A phone answers any choice, `numbered` or not, with `up` / `down`
  from `selected`, then `enter` (`keys`). A password is answered with
  `text` and `enter`, never echoed or kept.
- A pane's `running` (gateways with the `running` feature) describes its
  running command for a list of everything running without following each
  pane: `{"started":1760364000,"line":"test session::resize ... ok"}`.
  `started` is when the command started (Unix seconds, the desktop's
  clock; null without shell integration), `line` the screen's last
  non-empty line at or above the cursor (at most 200 characters; empty
  while a full-screen program runs). Absent at the prompt. A coding agent
  (Claude Code, Codex) adds `title`, its name for the session (the pane's
  own title without the agent's status mark, at most 200 characters), and
  `"idle":true` while it waits at its own prompt (it runs, but is not
  working), and `"agent":true` (with or without a `title`: an agent whose
  title is empty has none); all three are absent for any other program,
  and an app reads a missing `idle` as working. An agent may draw on
  either screen (Claude Code picks its renderer per launch: the classic one
  on the primary screen, the fullscreen one on the alternate screen), so
  the app gives every `agent` pane its message input. The topology is sent again when `line`
  changes, at most once per topology poll.
- A pane's `start` (optional) says how far its shell is:
  `{"shell":"zsh","state":"starting","seconds":8,"queued":"npm run dev"}`
  before the first prompt, `{"shell":"zsh","state":"ready"}` after it.
  `seconds` counts from the start of the shell; `queued` is the command of a
  phone that waits. `ready` stays while commands run: the pane is at its prompt
  when it is `ready` and has no `running`. A pane is `ready` from the first
  prompt mark (OSC 133;A) of its shell; the blocks of a restored transcript do
  not count. Before it, zsh, bash and fish (on Windows also PowerShell and cmd)
  are `starting` while they show no readable text, and for 10 s after their
  first text. Any other program, which never sends the mark, is `starting` for
  1.5 s after its first text and at most 10 s. After that, and for a
  full-screen program or a reattached shell whose marks are lost, `start` is
  absent: the computer cannot tell. An older computer never sends it.
- The topology's `failed` (optional) lists the shells that ended before their
  first prompt in the last 10 minutes, the newest last:
  `[{"pane":14,"shell":"zsh","exit":3,"lines":["…"],"queued":"npm run dev"}]`.
  `exit` is null when it is not known; `lines` are the last lines it printed.
  The pane itself is closed as `close_on_exit` says, so it is often in no
  window. A pane whose shell starts again leaves the list.
  When the failed pane was the last one of the app, Rift quits and cannot tell.
- `seq` is per pane and per gateway run: `update` N+1 follows `update` (or
  `snapshot`) N. A client that sees a gap re-subscribes with its last `seq`.
  A run's first `seq` is the gateway's start time in milliseconds, not 0, so
  a `subscribe{after}` carrying a `seq` of an earlier run (a gateway that
  restarted) never lines up with the new run's replay ring and is answered
  with a `snapshot`; a client treats `seq` as an opaque counter.
- `update.blocks` are whole blocks that are new or changed since the
  previous `seq` (upsert by `id`); `removed` lists ids gone from the pane
  (`clear`, scrollback trim), including ids the client received through
  `older`. A running block's clock alone is not a change: `duration_ms` is
  current whenever the block is sent for another reason.
- No gateway message exceeds 1 MiB: a larger `update` is split into several,
  each with its own `seq`; a `snapshot` or `older` page that would not fit
  leaves out its oldest blocks and reports `has_older: true`.
- `done` is sent to every connection when any pane's command finishes (for
  notifications), whether or not the client follows that pane.
- A pane that closes is reported by `topology` and by `error` `no_pane` for
  its subscription.
- `closing` (gateways with the `closing` feature) is sent to every
  connected, authenticated device just before the gateway stops, after
  what was queued for it before (also to a full queue), and to a device
  that connects after it right after its `topology`. `reason` is `quit`
  (Rift quit on the computer; the gateway is gone for good), `update`
  (Rift is updating and restarting; nothing is wrong) or `remote_off`
  (`remote_access` was turned off on the computer; Rift goes on running
  there). An app older than `remote_off` cannot parse that `closing`, ignores
  it, and sees the drop as any other (it retries, then *Can't reach it*);
  `back_in_s` is about
  when the gateway is back, in seconds (the desktop sends 60 with
  `update`), left out when unknown. The desktop calls
  `Gateway::announce_closing`, then `Gateway::flush` to wait briefly until
  every connection has written it, then stops. An app that does not know
  the type ignores it (every app ignores an unknown `t`), so it needs no
  negotiation. The app remembers it until the next `welcome`, and when the
  connection then drops:
  - `update`: it reconnects every 3 s for up to 180 s after the message,
    without counting those rounds against its 5 retries; the computer's
    card says "Updating Rift · back in about a minute" (the time left of
    `back_in_s`, then "taking a little longer than expected") and the pane
    "*host* is updating Rift", with no retry counter. After the 180 s it
    falls back to its usual backoff and its 5 retries, counted from the
    first. Cancel stops it like any reconnect; Try again tries at once.
  - `quit`: it does not retry; it stops with "Rift quit on this computer"
    until Try again, the phone coming back online, or the app opening.
  - `remote_off`: as `quit` (failure `remote_off`), with "Remote access is
    off on this computer" and how to turn it on (Rift's Settings › Remote
    access).
- Error codes: `auth`, `version`, `bad_request`, `busy`, `forbidden`,
  `no_pane`, `no_block`, `no_file`, `too_large`, `rate`. `ack.error` uses the same
  codes.

### Block

```json
{
  "id": 87,
  "command": "cargo test --workspace",
  "state": "running",
  "exit": null,
  "duration_ms": 252000,
  "cwd": "/Users/me/rift",
  "branch": "main",
  "output": "test block::tests::osc133_idempotent ... ok\n",
  "dropped": 0,
  "restored": false
}
```

- `state`: `running` or `done` (a prompt being typed is not sent).
- `exit`: the exit status once `done` (may stay `null` when the shell did
  not report one).
- `duration_ms`: elapsed time while `running`, final duration when `done`.
- `output`: plain text, no escape sequences; soft-wrapped rows are joined.
- `dropped`: the number of output lines before `output`, which is also the
  line number of its first line (`output` request, § Phase 3). A row
  already gone from the window's scrollback counts as one line.
- `restored`: replayed from a saved transcript of an earlier session.

## Relay (Phase 2)

For use outside the local network, a gateway can also be reached through a
relay: `rift-terminal relay` (or the `packaging/relay.Dockerfile` image),
which anyone can host. The relay only splices WebSocket connections; it
never holds a key and only ever sees Noise ciphertext (and the routing id).
It listens on plain `ws://`; put it behind a TLS reverse proxy and give
gateways and phones its `wss://` URL. Without a server, `remote_tunnel`
("Use a Cloudflare tunnel instead") makes the gateway run the relay itself on a
loopback port behind a Cloudflare quick tunnel and register at the
tunnel's `wss://` address (`scripts/relay-local.sh` does the same with the
Docker image); the address changes on every start, so phones pair again
each time. Nothing on the wire changes: it is an ordinary relay, except
that it lets only this computer's gateway register (any other routing id is
closed after its key proof, as an unproven one is) and holds at most 192
open sockets (every one arrives through the tunnel, so none is limited per
address; the bound keeps a flood from spending the gateway's threads).

- **Routing id**: base64url of the first 16 bytes of SHA-256 over the
  gateway's static public key. It names the gateway at the relay and is no
  secret.
- **Gateway registration**: the gateway (config `remote_relay = "wss://…"`)
  keeps one control connection open to `<relay>/gateway` and sends
  `{"t":"register","id":"<routing id>","key":"<static public key, base64url>","secret":"<32 random bytes, base64url>"}`.
  The relay closes it unless `id` is `key`'s routing id, then checks that
  the gateway holds the key: it sends `{"t":"prove","m":"<base64url>"}`,
  message 1 of a `Noise_NK_25519_ChaChaPoly_BLAKE2s` handshake (prologue
  `rift-relay/1`, empty payload) to `key`, and the gateway answers
  `{"t":"proof","m":"<base64url>"}` with message 2; a proof that does not
  read closes the connection. So only the key's holder can claim its id:
  a proved registration replaces any earlier control connection and secret
  of that id (a reconnect or a restart). When the relay holds 1000 ids it
  forgets the one offline the longest (without pairs) to make room, and
  answers `{"t":"error","code":"full"}` only when every id is online or
  busy. The HTTP upgrade and the whole registration must finish within
  10 s of the socket opening. The relay pings control connections every 20 s and drops one silent for
  60 s; the gateway pings every 15 s, redials after 45 s of silence, and
  backs off 1 s → 30 s between attempts. A path in the relay URL is kept
  (`wss://host/rift` → `/rift/gateway`). The secret is kept in
  `<data dir>/remote/relay.json` (0600) so restarts keep the id. A
  successful registration is answered with `{"t":"registered"}`.
- **Phone connection**: the phone opens `<relay>/connect?id=<routing id>`.
  The relay sends `{"t":"open","conn":"<random 16-byte id, base64url>"}` on
  the gateway's control connection; the gateway opens
  `<relay>/accept?id=<routing id>&conn=<conn>` with the header
  `Authorization: Bearer <secret>` (never in the URL, which proxies log) and
  the relay then forwards every binary frame between the two sockets
  unchanged, in both directions. The gateway treats that socket like a
  direct one (same Noise handshake and limits), but relay sockets have
  their own budget of 8 sessions and 16 sockets, so `open`s, which anyone
  who knows the routing id can cause, never refuse a phone on the LAN.
  A phone whose gateway does not accept within 10 seconds is closed. Text
  frames on a spliced pair close both. Through the relay, WebSocket pongs
  come from the relay itself, so the gateway's 45 s idle limit counts only
  the phone's Noise messages (the app pings in them every 15 s).
- **Relay limits**: 32 pairs per id (waiting and spliced), 1 MiB per frame,
  60 s idle per pair (Noise pings keep live ones open), 30 `/connect` per
  minute per remote address, 64 open sockets per address, 1000 registered
  ids, 4096 sockets, 10 s for an upgrade in total (a request sent a byte at
  a time is cut there). Addresses count per IPv4 address or IPv6 /64.
  Control messages are text frames of at most 1 KiB. Refusals are HTTP
  statuses at the upgrade: `/connect` 400 (bad id), 404 (gateway offline),
  429 (rate), 503 (pairs full); `/accept` 400 (no secret), 403 (wrong secret
  or id), 404 (unknown conn). Behind a reverse proxy, `--trust-forwarded`
  takes the client address from the last `X-Forwarded-For` entry (the one
  the proxy wrote; when it is not an address, the peer's) and does not
  count sockets per address.
- **Pairing link**: `r=<relay URL>` is added when the gateway has a relay;
  a round that starts at an address dials the addresses 50 ms apart (1.5 s
  each) and, when none has opened after 250 ms, the relay beside them; when
  all of them failed sooner, the relay at once. The first address that opens
  takes over; when its handshake fails, the round goes on with the other
  addresses and the relay. A paired host's rounds start at the path that last
  reached `welcome`; one that starts at the relay tries the addresses after
  it, one at a time. A network change starts at the first address. A LAN
  address that answers with another key than the pinned one is skipped; a
  mismatch on the relay (once no address is still being tried), or on every
  path of a round, stops the client
  (`key_mismatch`) until the user retries or the network changes.
- **Addresses that change**: the computer moves between networks, so the
  link's addresses go stale. The app puts a `welcome`'s `addresses` first
  and the older ones after them, 4 addresses in all (all of the welcome's
  when it names more). Over the relay, it opens each new
  address beside the relay (1.5 s); the first that answers takes the
  connection over, its handshake on that socket, and the relay closes.
  None that answers leaves the relay as it was. `status.json` (what
  `remote pair` lists) follows the interfaces too.
- **What the relay learns**: which routing ids are online, when phones
  connect, from which addresses, and how many bytes flow. Never content,
  keys or device identities.

## Push (alerts while the app is closed)

The app can only post notifications while it runs, and Android 15+ and iOS
stop a backgrounded app's network within seconds. So a device can hand the
gateway an Expo push token, and the gateway alerts through the Expo push
service (which hands on to Apple's APNs or Google's FCM) by itself. A device
can also (or instead) hand it an ntfy topic URL: the gateway then posts each
alert to that ntfy topic (ntfy.sh or a self-hosted server), and the free
ntfy app subscribed to it shows the alert. This needs no push setup in the
Rift app, so it works in builds without an Apple Developer Program account.

- `push` stores (or with `token: null` and `ntfy: null` removes) this
  device's registration in `devices.json`: the Expo half as
  `"push":{"token","long_ms","show_command","failures_only"}` (only with a
  token: the shape Rift builds before ntfy read, so a downgrade keeps
  working) and the ntfy half as
  `"ntfy":{"url","long_ms","show_command","failures_only"}` (a field older
  builds ignore). A file without `ntfy` has none.
  `failures_only` (default `false`) limits the `long_ms` alerts to commands
  that failed (an exit status other than 0); `notify` alerts either way.
  A gateway without the `push_failures` feature ignores the field, so the
  app then registers no `long_ms` with it rather than get alerts for
  successes. The token
  must look like `ExponentPushToken[…]` / `ExpoPushToken[…]` (URL-safe
  inside, at most 200 characters); `long_ms` is at most a day.
- `ntfy` (default `null`; send it only to a gateway with the `push_ntfy`
  feature) is `https://<host>[:port]/<topic>`: https only, a host name or
  IPv4 address, a topic of `[A-Za-z0-9_-]{1,64}`, no user, query or
  fragment, at most 200 characters. Never `localhost` / `*.localhost`, nor
  an IPv4 address that is loopback (127/8), 0/8, link-local (169.254/16),
  broadcast or multicast (224/4); a numeric last label must be a plain
  dotted quad (`127.1`, `2130706433`, `0x7f.0.0.1` are refused). Private
  LAN and 100.64/10 addresses are allowed. The app makes the topic
  `rift-<22 random base64url characters>`; the topic name is the secret
  (anyone who knows it can read the alerts). A bad token or URL refuses the
  whole message (`bad_request`) and keeps the previous registration.
- `ai_limits` (default `false`; the app sends it only as `true`, and only to a
  gateway with the `ai-limits` feature) asks for an alert when a limit of an
  AI account is nearly reached (§ AI limits). Each half in `devices.json`
  keeps it as `"ai_limits":true`, absent when false; older builds ignore it.
  `long_ms` and `failures_only` do not change these alerts; without
  `show_command` the account's address stays out (*Resets at 11:20*).
- `notify` asks for one alert when the next command in `pane` finishes,
  whatever its length ("Notify me"); at most 32 panes per device, each
  forgotten after 24 h. `"off": true` (only to a gateway with
  `notify_off`; an older one would read it as a new wait) drops this
  device's wait on the pane: the bell switched off on a running block.
- For every `done` the gateway alerts each device with a token or an ntfy
  URL that asked about that pane (the wait is used up) or whose `long_ms`
  the command reached, at most 12 per device per minute (one alert counts
  once, through Expo, ntfy or both). While a device has a registration the
  gateway watches every pane even with nobody connected.
- The request is a POST of JSON to `https://exp.host/--/api/v2/push/send`
  (with `curl`, https only): `title` `✓ 0 · <command>` or
  `✕ N · <command>` (the command cut at 40 characters with `…`), `subtitle` `Finished in 113ms · <host> · <tab>` or
  `Failed after 8.4s · <host> · <tab>` (the pane's tab as the phone names it:
  its title without an agent's leading status marks, cut at 40 characters,
  `Tab N` when empty; left out when the pane is gone). Without `show_command`
  the three parts are `Command Finished` or `Command Failed`, `<tab> · <host>`,
  and a `body` of `Took 113ms` or `Exit code N after 8.4s`; an agent's answer
  stays out too, and `<tab>` is `Tab N` when the focused pane has no `cwd` (the
  title is then the program's own, which can be the command). `data` `{"host":"<gateway key>","pane":N}` (a tap opens
  the pane), `priority` `high`, `sound` `default`. Output never goes out.
- A token the service answers with `DeviceNotRegistered` is removed (an
  ntfy URL next to it stays).
- An ntfy alert is a POST to the device's topic URL (with `curl`, https
  only, 5 s to connect and 15 s in all, the reply not read or logged), on a
  thread per device: a slow or dead ntfy server holds up no other device
  and no Expo post. While a device's post is under way its next alerts wait
  behind it, at most 12 (the per-minute rate; more are dropped and
  logged), and the same thread posts them next, so one dead server costs at
  most one thread and a few queued alerts. The body is the
  Expo subtitle (`Finished in 113ms · <host> · <tab>`) and, when there is
  one, the Expo body on the next line; at most 4096 bytes (ntfy turns longer ones into attachments).
  Headers: `Title` the same words as the Expo title (as an RFC 2047
  `=?UTF-8?B?…?=` word when it is not printable ASCII, e.g. a host named
  `Jo’s Mac`), `Priority` `high` for a failed command else `default`, `Tags`
  `x` or `white_check_mark`, and `Click`
  `rift://host/<gateway key, percent-encoded>/pane/<pane id>`, the app's
  link to that pane. Output never goes out.
- No ntfy alert goes out about a pane the device follows right now (a live
  connection subscribed to it whose app is on screen and that was heard
  from within 20 s: the app pings every 15 s, and a dropped connection
  stays open until the 45 s idle timeout) unless the device asked for it
  (`notify`): the user is looking at it, and Rift cannot drop the ntfy
  app's banner. An Expo token still gets that alert (the app drops it in
  the foreground). With ntfy on, the app sends no token to a `push_ntfy`
  gateway: ntfy replaces Expo there (one alert per command).
- `visible` `{"on":bool}` says whether the app is on screen; a connection
  starts visible. The app sends `on: false` when it goes to the
  `background` (it keeps its socket for a while, but iOS suspends it, so it
  cannot notify; `inactive`, e.g. a Face ID prompt, is still on screen),
  `on: true` when it is `active` again, and after a `welcome` only when it
  is in the background. While not visible, the pane it
  follows gets ntfy alerts again. Sent only to a gateway whose `welcome`
  lists `push_ntfy` (the feature covers `push.ntfy` and `visible`); an
  older gateway never gets it.
- The app then posts no notification of its own for that computer (one alert
  per command), and drops an Expo alert about the pane on screen. With ntfy
  and no token, it notifies by itself about the pane it follows while it is
  on screen (the gateway sent nothing), by its own rules: not while that
  pane is shown.

## Phase 3: terminal screen, typed text, output paging

### Terminal screen

Full-screen programs (vim, less, htop, an ssh session's prompt) are not
command blocks. With `screen` `auto` or `on` the gateway sends the
subscribed pane's visible screen as text runs:

```json
{"t":"screen","pane":12,"cols":80,"rows":24,"alt":true,"cursor":[23,1],"full":true,"lines":[[0,[["top",null,null,1],[" - 10:02",null,"1e1e1e",0]]],[1,[]]]}
```

- `cols`, `rows`: the screen's size as sent (at most 300 × 120: a larger
  screen is cut to its top-left part). They are the
  phone's `fit` while it owns the pane's full-screen program (§ Who has a
  full-screen program), else the desktop's.
- On the alternate screen the rows are the program's grid. On the primary
  screen (`on`) they are Rift's own view of the pane, as the desktop draws
  it, bottom-anchored with the last `rows` lines, or as far up as the pane
  is scrolled (the desktop's wheel, a phone's `scroll`): each command's echoed
  prompt is one header row (`▾ cargo test  ~/rift git:(main)` at the left, the
  state badge `running`, `✓ 0` or `✕ 2` and the duration right-aligned; the
  command bold in the bright colour, the context dim; `▸` and `N lines
  hidden` for a collapsed block, whose output is left out), stray blank
  lines are left out, and the live prompt, which the desktop's editor owns,
  is not shown (nor the cursor, then). `cursor` is the row the program's
  cursor is on, or `null` when that line is not shown.
- `fg`, `bg`: the pane theme's default foreground and background
  (`"rrggbb"`), which runs with a `null` `fg` / `bg` are drawn in (the
  program's own default colours, reverse video already applied). Present on
  every frame, alternate screen included; absent from a gateway that does
  not send them (draw your own).
- `age_ms`: only from a desktop before the `owner` feature, on a capture the
  program's output has moved on from: how far behind it is, in whole
  seconds, from 3000 on; absent otherwise.
- `scrollback`: on the primary screen, where its rows sit among the pane's
  numbered lines (§ Scrollback the phone scrolls); absent otherwise.
- `rules`: `[[row, "rrggbb"], …]`, every screen row that carries a block
  rule, the 2px bar the desktop draws left of a command block, header and
  output rows alike, and its colour: success green for exit 0, error red
  for a failure, the accent while the command runs, muted when no exit is
  known. Rows outside blocks (padding, the alternate screen) are not
  listed; the field is absent when no row has one. It is always the
  whole list, also in diff frames (`full: false`): a client replaces its
  rules with it; a change of rules alone (a command finished) is a frame
  with `lines: []`. A frame sent without styles (below) keeps `fg`, `bg`
  and `rules`.
- A header's state badge is a pill on the desktop: its run carries a `bg`,
  the badge colour at 13 % over the theme background.
- `alt`: the pane shows the alternate screen.
- `cursor`: `[row, column] while the program shows its cursor, else
  `null`.
- `lines`: `[row, runs]`, row 0 at the top. With `full: true` every row
  `0 … rows-1` is present (the first `screen` after `screen` `auto`/`on`
  or a re-`subscribe`, and whenever `cols` or `rows` change); otherwise only
  the rows that changed since the previous `screen`.
- A run is `[text, fg, bg, flags]`: `fg`/`bg` are the resolved colours
  (`"rrggbb"`, lowercase; the pane's theme and the program's palette
  changes applied, reverse video already swapped) or `null` for the
  default foreground / background; `flags` adds 1 bold, 2 italic, 4
  underline, 8 dim, 16 strikethrough. A wide character is one character of
  `text` that takes two columns. Blank cells in the default style at the
  end of a row are left out; an empty row is `[]`.
- A cell carries at most 16 combining marks (the rest are left out). A
  wide character in the last column sent (its second half cut off by the
  300-column limit) is sent as a space: a row never takes more than
  `cols` columns.
- A screen (or a diff) that would exceed 1 MiB is sent full without styles
  (every run `null`, `null`, `0`), each row's text cut so the message
  fits. Later diffs are against that unstyled screen: rows that differ
  from it come again with their styles.
- Screens come at most every 100 ms, only when something changed (a
  cursor move is a change). For 600 ms after a `scroll`, `keys` or `text`
  to the pane they come up to every 16 ms, so the program's redraw shows
  in a frame or two. Each diff is against the screen the phone was
  last sent; a phone that reads slower than the screen changes gets fewer
  screens (the newest, diffed against what it has), never a backlog.
- `screen_end` says screens stopped: mode `auto` and the pane left the
  alternate screen (also when the mode changes from `on` to `auto` while
  the pane is on the primary screen), or mode `off` was set. A new
  `subscribe` or `unsubscribe` stops them silently (and resets the mode
  to `off`).

### Who has a full-screen program (features `fit` and `owner`)

A program on the alternate screen has one size at a time, so one side owns it:
the side that used the pane last. The shell (the primary screen) is nobody's.
It always has the desktop's size, and the phone wraps its lines itself.

A coding agent on the primary screen (Claude Code and Codex can run there)
counts as a full-screen program once a phone that sent a `fit` uses its pane
without an open view of it (§ Views of a coding agent). A phone with an open
view of a pane never owns its program: its input still reaches the program.

- **Use on the desktop** is a key, a click or a scroll in that pane. **Use on a
  phone** is a `keys`, `text`, `paste`, `run`, `mouse`, `upload`, `attach` or
  a `scroll` that reaches the program, or `take`. Window focus, another pane
  or tab, watching a pane, a `fit` and time are no use.
- A program that starts belongs to the side whose input started it, and to the
  desktop when nobody used the pane.
- With several phones the last one used owns the program, at its own `fit`.
- The desktop gets the program back when it uses the pane, when the owning
  phone releases its `fit`, follows another pane, unsubscribes or says
  `visible` false, and when the phone was not heard for 30 seconds (a lost
  connection waits for that, so a reconnect keeps the program). It also gets
  the pane back when the program leaves the alternate screen, or when the
  agent on the primary screen quits (its command's block ends, or, without
  shell integration, its process is not in the foreground any more).

While a phone owns the program, the pane's PTY has that phone's `fit`, also in
a pane that is not drawn (another tab, a minimized window). `cols` and `rows`
may be larger than the window's. A phone that sent no `fit` leaves the size as
it is. The window shows its last picture of the program; the key, click or scroll that takes it back is not passed on. A
`mouse` that takes the program and changes its size only takes it: the cell
under the finger is somewhere else now.

The gateway tells a phone who owns the program of the pane it streams:

```json
{"t":"owner","pane":12,"yours":true}
{"t":"owner","pane":12,"yours":true,"none":true}
```

`yours` false: the desktop or another phone has it. `none`: the pane shows no
full-screen program. The message comes in order with the stream: after the
whole repaint of a `stream_start`, at once on each change, and before the
`stream_resize` that the change brings. A stream that begins fresh (`after`
`null`) on a pane without a full-screen program sends none until there is one;
a resumed one always starts with it.

The phone sends its `fit` for a full-screen program, again every 10 seconds
while it holds one, and releases it when the app goes to the background. Its
height ignores the keyboard, which only covers the program's last rows (they
scroll into sight). A phone from before `owner` sends no `take`, and its input
takes the program all the same.

### Views of a coding agent (feature `views`)

A view shows a coding agent on one phone at the width of that phone, while the
agent keeps the desktop's size. It is a hidden pane with its own id that only
its phone knows and may use: it is in no `topology`, and another phone's
request for it is `no_pane`.

```json
{"t":"view","pane":12,"cols":50,"rows":38}
{"t":"view","pane":12,"view":16777215,"kind":"feed"}
{"t":"stream","pane":16777215,"after":null}
{"t":"say","id":"s1","pane":12,"text":"Fix the greeting.\nThen run the tests."}
{"t":"ack","id":"s1","ok":true}
{"t":"view","pane":12,"kind":"none"}
{"t":"unview","pane":12}
```

- `view` from the phone opens the view of `pane`, or gives an open one a new
  size (it keeps its id; the stream sends a new `stream_start`). It carries no
  `id`. The answer is always a `view`, or an `error` `rate`. The phone sends it
  again on each connection and for each new size.
- `view` from the gateway comes as the answer, and by itself at each change,
  until `unview` or the end of the connection. The gateway looks for changes
  every 500 ms.

  | `kind` | Program | What the view is |
  |---|---|---|
  | `feed` | Claude Code, Codex | Text that Rift writes from the events of the agent's plugin and its session file |
  | `program` | OpenCode | `opencode -s <id>`, a second program on the same session. `operate` devices only |
  | `none` | all others, or no data | No view: the phone shows the pane itself |

  `none` has no `view`. An agent that has said nothing yet (its start page) is
  `none`; its first message brings `feed`. OpenCode is `none` for about a
  second at first, while its session is looked for. `none` comes again when the
  agent quits, when a hidden program ends, and when the window is gone.
  A view that closed because nobody streamed it, or because it gave its place
  to another one, sends no `view`: its stream ends, and a new `view` from the
  phone opens it again under a new id.
- The phone streams the id in `view` as it streams a pane. A changed `view`
  id is a new view: stream that one. When a view closes, its stream ends
  (`stream_end` `gone`). The `view` that says so can come before or after it.
- **Input.** In a `feed` view, messages go with `say` to `pane`, and keys and
  answers with `keys` and `text` to `pane`: the feed's id takes no input
  (`no_pane`). In a `program` view, `keys`, `text`, `paste`, `mouse` and
  `scroll` go to the view's id.
- `say` types `text` into the agent as one message and sends it. It has the
  limits and the permission of `paste`. The draft in the agent's box on the
  computer stays: Claude Code puts it away first (ctrl+s) and gives it back
  after the turn. Two messages at once go one after the other; one that would
  wait too long for its `ack` is refused with "try again". The `ack` comes
  when the message was sent. Refusals are `busy` with a `message` for the user,
  and nothing was sent then:

  | `message` | Reason |
  |---|---|
  | `no coding agent runs in pane N` | |
  | `the agent asks a question; answer it first` | A question is answered with its own keys |
  | `the agent's box on the computer holds a draft; send or clear it first` | Codex and other agents cannot put a draft away |
  | `the agent's box cannot be read now; type in the terminal instead` | A menu is open, or the screen is not known |
  | `the agent takes no message now; try again in a moment` | It does not take a paste yet, or too many messages wait |
  | `the draft on the computer could not be put away; nothing was sent` | Claude Code did not answer ctrl+s within 1 s |
- A view closes on `unview`, when its pane closes, when Remote access goes
  off, and 30 s after the phone stopped its stream or was last heard. The end
  of a connection closes nothing at once, so a phone that reconnects within 30 s
  gets the same id and can resume with `after`.
- A phone with an open view sends no `fit` and no `take` for the pane. To use
  the agent's own screen (a menu such as `/model`), it sends `unview`, streams
  the pane and sends its `fit`; then the rule above holds.

### What programs copy (feature `clipboard`)

With the desktop's `remote_clipboard` on (off by default) what a program copies
with OSC 52, as far as `clipboard_access` lets it, also goes to the `operate`
devices connected, at most 48 KiB, within about half a second:

```json
{"t":"clipboard","text":"copied by the program"}
```

The phone puts it on its clipboard and says so. Off by default because a
program, or a host reached over ssh from it, could otherwise write to the
phone's clipboard without anyone asking.

### The desktop's theme (feature `theme`)

The welcome carries the theme the desktop draws with (`theme`, absent from
an older gateway), resolved as its windows show it (`theme`, or
`theme_light` while the system is light with `sync_os_theme` on; with no
window open, the configured `theme`). When it changes (Settings, a
`config.toml` edit, the system switching light or dark), every connection
gets a `theme` message within two seconds (the gateway reads the windows'
theme with the topology, then checks it every `THEME_POLL`, 1 s); one may repeat the theme its
welcome had.

```json
{"t":"welcome","v":2,"host":"studio-mac","os":"macos","version":"0.27.0","device":"d3f1","permission":"operate","features":["screen","text","output","clipboard","theme"],"theme":{"name":"Dark Default","dark":true,"bg":"050505","bg_chrome":"000000","surface":"1e1e1e","border":"ffffff1a","fg":"ffffff","text_bright":"ffffff","text_ui":"e6e6e6","text_dim":"9b9b9b","text_muted":"828282","accent":"19aad8","success":"1ca05a","error":"ff8272","warning":"e5a01a","selection":"76a7fa66","ansi":["616161","ff8272","b4fa72","fefdc2","a5d5fe","ff8ffd","d0d1fe","f1f1f1","8e8e8e","ffc4bd","d6fcb9","fefdd5","c1e3fe","ffb1fe","e5e6fe","feffff"]}}
{"t":"theme","theme":{"name":"Dracula","dark":true,"bg":"282a36",…,"ansi":[…16 colours]}}
```

A `Theme` is the theme's `name` (1 to 64 UTF-16 code units; the desktop
cuts a longer theme-file name to fit, ending it in "…", and sends "Custom" for an empty one), `dark` (its `bg`
is dark), the tokens `bg`, `bg_chrome`, `surface`, `border`, `fg`,
`text_bright`, `text_ui`, `text_dim`, `text_muted`, `accent`, `success`,
`error`, `warning`, `selection` as `rrggbb` or `rrggbbaa` (no `#`), and the
16 `ansi` colours, named as in the desktop's theme files
(docs/configuration.md, Themes), then `cursor`, the colour the desktop draws
its terminal cursor in (an older desktop leaves it out: a phone draws the
cursor in `accent` then). The app drops a malformed theme from a
welcome (the welcome still counts) and ignores a malformed `theme`
message. It makes its colours from the tokens (Settings › Appearance, Same
as the computer), holds each text colour to 4.5:1 on the grounds it draws it
on, and keeps the last theme a computer sent for one that sends none.

### Output paging

`Block.output` is the tail of a block's output. Earlier lines are fetched
on request:

```json
{"t":"output","id":"o1","pane":12,"block":86,"from":0,"limit":500}
{"t":"output","id":"o1","pane":12,"block":86,"from":0,"text":"…","total":40}
```

- Lines are numbered from 0, the block's first output line, the way
  `dropped` counts them (soft-wrapped rows joined; a row gone from
  scrollback is one line).
- The answer holds lines from `from` on, at most `limit` (1 … 500) lines
  and 64 KiB, cut at the end of a line (a single line longer than 64 KiB
  keeps its first 64 KiB). Its `from` is the first line it holds: when the
  requested lines are already gone from scrollback it is the first line
  still held (and `text` may be empty). `text` ends with a line break
  unless it reaches the block's unfinished last line.
- `total`: the block's output lines so far (a running block grows).
- `from` at or past `total` gives an empty `text`.
- An unknown block (or one being typed at the prompt) answers `ack` with
  `error` `no_block`; an unknown pane `no_pane`; past the rate `rate`.
  `view` devices may page.

### Scrollback the phone scrolls (feature `history`)

On the primary screen (`screen` `on`) the phone scrolls the lines above
Rift's view of the pane itself, with its own scrolling, instead of sending
`scroll` for every step of a drag. Each styled `screen` carries
`scrollback`:

```json
{"t":"screen","pane":12,"cols":80,"rows":24,"alt":false,"cursor":[3,2],"full":false,"lines":[[23,[["hello",null,null,0]]]],"scrollback":{"epoch":7,"first":120,"top":400}}
```

- Every line of the view (the display list `screen` draws: block headers,
  output, padding) has a number. Screen row `i` is line `top + i`; `first`
  is the oldest line the computer still holds.
- A line keeps its number while the numbering (`epoch`) lasts: new lines
  come at the end, trimmed scrollback takes the oldest away (`first`
  grows). Any other change above the screen (a block folded or unfolded,
  the width reflowed) starts a new numbering; its epoch was never given
  out before, also by an earlier run of Rift. A change of `scrollback`
  alone is a frame with `lines: []`.
- The alternate screen and a shell kept while Rift is closed have no
  `scrollback`.

Lines above the screen come on request:

```json
{"t":"history","id":"h1","pane":12,"epoch":7,"from":340,"to":400}
{"t":"history","id":"h1","pane":12,"epoch":7,"first":120,"from":398,"lines":[[["▾ cargo test","e6e6e6",null,1]],[["running 12 tests",null,null,0]]],"rules":[[0,"3fb950"]]}
```

- The answer holds lines `from` … `to - 1` that the computer still holds,
  styled as `screen` rows, at most 200 (a longer range keeps its end, the
  lines nearest the screen) and at most 1 MiB (lines leave from its start
  until it fits). Its `from` is the number of `lines[0]`. `rules`:
  `[[index, "rrggbb"], …]`, the lines carrying a block rule, by their
  index in `lines`.
- Another `epoch` than the one asked for answers with the current one and
  no `lines`: the phone's lines are out of date; it starts again from the
  next `screen`.
- `from` must be below `to` (else `ack` `bad_request`); an unknown pane
  answers `no_pane`; past the rate `rate`. `view` devices may read it.

### A full-screen program stitched into one page (feature `stitch`)

A program on the alternate screen draws only the rows in view: what is
above or below exists nowhere until it draws it. With `stitch`, the gateway
scrolls the program itself (a local round trip per wheel step), reads each
screen once it rests, and joins the screens into one page the phone
scrolls natively.

```json
{"t":"page_ahead","id":"g1","pane":12,"epoch":0,"dir":"up","rows":72}
{"t":"page_seek","id":"g2","pane":12,"epoch":3,"at":-40}
{"t":"page","pane":12,"epoch":3,"area":[1,37,0,81],"top":-40,"bottom":36,"at":-40,"from":-40,"lines":[[["❯ question 40",null,null,1]]],"ends":[true,false],"state":"ok"}
```

- `page_ahead` asks for up to `rows` (1 to 500) more rows past the page's end
  in `dir`; `page_seek` moves the program so that page row `at` is the first
  row of its area. Each is acked at once (`busy` while a job runs on the
  pane, `forbidden` from a `view` device, `rate` past 5 a second), then
  answered with `page` messages: the whole page when it is new, else the rows
  it added, at most 200 rows each (`from`, `lines`); a seek carries no rows.
  Rows added at both ends (a held-tall screen also shows a few new rows on
  the side not asked for) go as two runs of messages, never as one span over
  the rows the phone already has.
- `epoch` 0, or one the gateway no longer holds, or a screen that shows no
  part of the page (the program moved, or drew something else) starts a new
  page from the screen as it is, with a new `epoch`.
- Page rows are numbered from the screen the page started from (its first
  area row is 0, rows above it negative); `top..bottom` is the page, `at`
  the row the program shows first. `area` is the scrolling rectangle: screen
  rows `[0]..[1]`, columns `[2]..[3]`; `lines` are that rectangle's cells.
- How the gateway joins screens (`crates/rift-remote/src/stitch.rs`): it
  scrolls 3 wheel lines a step at first, then past the page's end as many as
  bring about a third of the area (from the last step's rows a line, growing
  by half at most a step, at most 2/5 of the area past the overlap: Claude
  Code moves up to 2.5 rows a line under a repeated wheel); more inside rows
  the page already holds. It
  reads the screen once it has not changed for 30 ms (Claude Code redraws a
  scroll in pieces; a step it does not answer within 150 ms moved nothing).
  From the first 8 screens it learns the area: the rows whose text moves
  from one screen to the next (a sticky header, a "jump to bottom" hint, a
  status line change in place and stay out) and the columns that change,
  widened to the screen's edges or a pane border (`│`). Screens at the start
  that join none after them are left out and the page starts at the first
  that does (at least 3 left): a program may show its screen laid out for
  the size before the phone's until the first wheel event redraws it (less).
  A screen joins the
  page only past an overlap of at least 4 rows with the page's end, or is
  found inside the page; it never adds wrong rows. A screen too far to join
  (Claude Code jumps tens or hundreds of rows now and then, laying a long
  message out anew) sends the program back in steps that double (at most a
  quarter of the page) until a screen joins or is found, then on at half the
  step that went too far; after 4 such jumps in a job, or a screen caught mid-redraw that never
  joins, the page stops growing (`stopped`).
- The first page comes at the pane's own size (it shows within about 1.5 s).
  For every `page_ahead` after it the gateway holds the pane tall
  (`Source::tall`, 1000 rows, `TALL_ROWS`; the columns stay; only while the
  phone owns the program, else it goes on at the pane's own size): the
  program then draws up to 1000 rows of its document at once, a wheel step
  brings hundreds of rows, and a screen that jumped still has rows in common
  with the page. A step there turns at most 333 wheel lines (`TALL_STEP_LINES`,
  a third of the tall screen, in `scroll`s of 50), so a program that moves one
  row a line brings a third of the screen a step too. Measured on Claude
  Code: about 1250 rows a job of 1.5 to 3 s (at the pane's own size: about 90
  rows a second); on less, about 1160 rows a job of 1.9 to 2.4 s (at 100
  lines a step it was 3.2 s). There it first takes two
  small steps (1 line, then 2): a program that draws a taller screen's rows
  late shows them after the first (Claude Code), and the two screens tell
  which rows scroll at that height, which is not the short screen's area
  moved down (Claude Code docks a panel under the conversation that a short
  screen has no room for). The rows above the area stay out as on the short
  screen, and so does the last row of the run (a "jump to bottom" hint is
  drawn over it). A tall screen joins only past 24 rows in common
  (`MIN_OVERLAP_TALL`), blank rows at its ends left out (a program with less
  to show than the screen holds fills the rest with nothing); it is read once
  the page's rows have not changed for 160 ms (`SETTLE_TALL`: a clock, a
  spinner or a panel beside them never rests). A pane that shows no document
  when tall (nothing moves there: a short document, a program that lays its
  screen out differently) is not held tall again for that page. When the job
  ends the pane has its own size back and `at` says where the program is; a
  program a jump took past the page is walked back until it shows the page
  again. A job that panics drops the pane's page and answers `stopped`: the
  worker goes on.
- `page_seek` steps at the pane's own size: as many lines as the rows left
  divided by the most rows a line moved the program so far (Claude Code: one
  to six), so 900 rows take under a second.
- `stopped` is not the end: the phone asks again after 1.5 s (on its own
  twice in a row while the view is near that edge, again from each drag). A seek that
  finds rows the page does not hold (the program laid them out anew since)
  answers `stopped` too; the next `page_ahead` then starts a new page there.
- `ends`: the program's start and end were reached (two steps moved nothing
  in the area: a status line or a clock changing beside it does not count).
  `state` `flat`: nothing on the screen scrolls like a document (htop, a
  menu), so there is no page; the phone keeps the wheel (`scroll`).
- While a job runs the pane's screens wait (none go out); afterwards the
  screen shows where the program is now. A job stops after 3 s, and a page
  at 20 000 rows.

### Prompt chip menus (feature `chips`)

What the desktop's prompt chips open, for the pane's chips on the phone:
the folder chip's directories, the branch chip's local branches, and the
code review panel's changed files with each file's diff.

```json
{"t":"dirs","id":"m1","pane":12}
{"t":"dirs","id":"m1","pane":12,"cwd":"/Users/me/rift","parent":true,"dirs":["crates","docs","mobile"],"more":false}
{"t":"dirs","id":"m5","pane":12,"path":"/Users/me"}
{"t":"dirs","id":"m5","pane":12,"cwd":"/Users/me","parent":true,"dirs":["code","rift"],"more":false}
{"t":"branches","id":"m2","pane":12}
{"t":"branches","id":"m2","pane":12,"current":"main","branches":["feat/chips","main"],"more":false}
{"t":"changes","id":"m3","pane":12}
{"t":"changes","id":"m3","pane":12,"branch":"main","files":[{"path":"docs/ui.md","status":"A","added":12,"removed":0,"staged":true}],"more":false}
{"t":"diff","id":"m4","pane":12,"path":"docs/ui.md","staged":true}
{"t":"diff","id":"m4","pane":12,"path":"docs/ui.md","staged":true,"binary":false,"truncated":false,"lines":[["@","@@ -0,0 +1,12 @@"],["+","# UI"]]}
```

- `dirs`: the pane's directory (`cwd`, null when unknown), whether it has a
  parent, and its sub-directories by name, sorted case-insensitively,
  hidden ones (a leading `.`) left out: what the desktop's folder menu
  lists. Picking one runs `cd ..` or `cd ./<name>` (shell-quoted) as an
  ordinary `run`. With `path` (feature `dirs_path`; absolute, at most
  1,024 bytes; on Windows `C:/…`) it lists that folder instead, `cwd` being the folder as the
  system resolves it: the phone browses up and into folders before one
  `cd <cwd>`. `operate` devices only (`view` gets `ack` `forbidden`); a
  relative, missing or unreadable path answers `ack` `bad_request`.
- `branches`: the repository's local branches, the checked-out one
  (`current`; a short commit id when detached) first, then by name; empty
  and null outside a repository; a branch whose name starts with `-` is
  left out (`git checkout -x` would read it as an option). Picking one
  runs `git checkout <name>`, a new name `git checkout -b <name>`
  (shell-quoted), as the desktop's branch menu does; both offer a new name
  only when it does not start with `-` and has none of whitespace,
  `~ ^ : ? * [ \`.
- `changes`: the code review panel's files: `staged` ones (HEAD → index)
  first, then the working tree's (untracked included), each with its
  repository-relative `path`, `status` (`M`, `A`, `D`, `R`, `C`, `T`, `?`
  untracked, `U` conflicted), `added` and `removed` lines. `branch` is null
  outside a repository (then `files` is empty).
- `diff`: one file of `changes` (`path` and `staged` as listed): its lines
  in order as `[kind, text]`, kind `@` a hunk header, `" "` context, `+`
  added, `-` removed. `binary` files have no lines. A path that is not
  among the changes answers `ack` `no_block`; `path` is matched
  literally, never as a pattern. An untracked file's diff (its whole
  content) answers `view` devices `ack` `forbidden`.
- Bounds: at most 500 `dirs`, `branches` or `files` (`more`: some were
  left out), names and paths of at most 1024 bytes (longer ones are left
  out), and a `diff` of at most 2,000 lines and 256 KiB, each line cut at
  1,000 characters (`truncated`: something was cut). A request's `path`
  is at most 1,024 bytes (the longest path `changes` lists). The four requests share `output`'s rate.
- An unknown pane answers `ack` with `error` `no_pane`. `view` devices
  may read the lists and tracked files' diffs; only `operate` devices can
  run the commands they lead to. The names come from the computer's file system and repository:
  the app shell-quotes them and never runs one unquoted. A pane whose shell
  does not read POSIX quoting says so in `topology` (`"shell":"powershell"` or
  `"cmd"`; `"wsl"` reads POSIX quoting but names `C:/x` `/mnt/c/x` and
  `//wsl.localhost/<name>/x` `/x`; absent otherwise); the app quotes for it, and refuses a name that
  shell cannot take (cmd: `"`, two `%`) or a shell it does not know.

### Pull request, interpreter, Docker and Time on tab menus (feature `prompt_chips`)

What the rest of the desktop's chips open. The desktop answers from the same
code its own chip menus use (`crates/rift-terminal/src/views/chip_menu.rs`);
the phone runs a row's command through `run`, so Settings › Ask before
running and view-only devices apply as for any command.

```json
{"t":"chip","id":"m7","pane":12,"kind":"pr"}
{"t":"chip","id":"m7","pane":12,"kind":"pr","number":42,"state":"open","url":"https://github.com/me/flow/pull/42","more":false}
{"t":"chip","id":"m8","pane":12,"kind":"python"}
{"t":"chip","id":"m8","pane":12,"kind":"python","current":"3.12.4","versions":[{"version":"3.12.4","source":"pyenv","current":true,"command":"rift-use pyenv '3.12.4'"}],"more":false}
{"t":"chip","id":"m5","pane":12,"kind":"docker"}
{"t":"chip","id":"m5","pane":12,"kind":"docker","project":"flow","error":null,"containers":[{"service":"api","state":"running","running":true,"ports":["8080→8080"],"uptime":"2 hours","health":null,"logs":"docker compose --project-directory '/Users/me/flow' logs --follow --tail 200 'api'"}],"more":false}
{"t":"chip","id":"m6","pane":12,"kind":"elapsed"}
{"t":"chip","id":"m6","pane":12,"kind":"elapsed","seconds":23580,"counting":true,"line":"Started 09:15 am","more":false}
```

- `pr`: the pull request of the checked-out branch (`state` `open`, `draft`,
  `merged` or `closed`; the desktop's `gh` lookup). The phone opens `url` in
  its browser, `https` only.
- `python`, `php`: the installed interpreters as the desktop's menu lists
  them, newest first, with the one the pane's shell runs (`current`).
  `command` is the desktop menu's own `rift-use …` line for the row; the
  phone runs it as a command in the pane.
- `docker`: the compose project's containers, running ones first: `state`
  (`running`, `exited`, …), `ports` as the desktop's table prints them
  (`3306→3306`, `/udp` only for UDP), `uptime` (`2 hours`, or the whole
  status when stopped), `health` (`healthy`, `starting`, `unhealthy` or
  null). `logs` is the command the row runs, following the service's logs.
  `error` says why there are none (Docker is not running). The window asks
  Docker for fresh state after each answer.
- `elapsed`: the Time on tab chip's card. `seconds` and `counting` are the
  chip's clock, `line` its hover line (`Started 03:48 pm`, or `Counted 2h 05m
  · running now` when it counts running commands only). `reset_elapsed`
  restarts it.
- The phone runs only commands of the two shapes these menus build
  (`rift-use <php|python|pyenv> '<path or version>'` and `docker compose
  --project-directory <dir> logs --follow --tail 200 <service>`).
- A chip with nothing to open (no pull request, no compose project, no
  clock yet) answers `ack` with `error` `no_pane` and a message saying so
  (`pane 12 unavailable: no pull request`), as the other menus do when the
  window cannot answer. Bounds,
  rate and errors are the other chip menus' (`more` is true when entries
  were left out); `view` devices may read these menus.

### AI limits (feature `ai-limits`)

`ai_limits` is answered with every AI account of the computer and its limits,
in the computer's order, to the phone that asked and to no other:

```json
{"t":"ai_limits","id":"l1","accounts":[
  {"name":"Claude","who":"user@example.com","age":"2 min ago","rows":[
    {"name":"5-hour","used":0.62,"pace":0.4,"percent":"62% used","reset":"resets 11:20","runs_out":"Runs out at 10:50, 30 min early","near":false}]},
  {"name":"Claude","who":"team@example.com","age":"3 h ago","rows":[],"note":"The sign-in has expired.","sign_in":true}]}
```

- The computer words every text, because its settings say how: used or left,
  a date or the time left, pacing. The phone only writes `reset` with a
  capital letter.
- `who` is the account's address, empty when it is not known. `age` says when
  the limits were read. `note` says why there are none, or why they are old.
  `sign_in` `true` (absent when false) says that the sign-in has expired; the
  phone then says *Sign in again on* and the computer's name instead of `note`.
- `used` is the used share from 0 to 1, also where `percent` says what is
  left. `pace` is the share of the limit's time that is over: the mark on the
  bar. `near` is `true` from 90% used.
- `age`, `note`, `pace`, `reset` and `runs_out` are absent when there is none.
- An empty `accounts` means that no account was added. When the desktop cannot
  say (it does not answer), the request gets an `ack` with `busy`; a computer
  without the feature answers `bad_request`.
- The answer holds what the computer read last: a request starts no read. The
  phone asks when *This pane* or its *AI limits* sheet opens, and again every
  30 s while one of them is in front.

When a limit reaches 90%, the desktop hands the gateway one alert, once for
each limit until it resets. The gateway sends it:

- to every connection, as `{"t":"ai_limit_alert","title":"Claude: 90% of the
  5-hour limit","text":"user@example.com · resets at 11:20"}`. The app shows it
  itself unless its registration covers it (`push` with `ai_limits`), the
  setting is off or the computer's notifications are off;
- through push to each device whose registration has `ai_limits`, also when
  it follows a pane, within the 12 alerts per minute (§ Push). The Expo
  message has `title`, `subtitle` (the text) and `data`
  `{"host":"<gateway key>","limits":true}`: `limits` and no `pane` tell it
  apart from a command's alert. The ntfy post has the same title and text,
  `Priority` `default`, `Tags` `warning` and `Click`
  `rift://ai-limits?key=<gateway key, percent-encoded>`. A tap opens the *AI
  limits* sheet of that computer.

The text carries the account's address through the push service; the phone's
*Push alerts* page says so while the switch is on.

### Memory and CPU (feature `usage`)

What each pane's shell and every program started from it use.

```json
{"t":"usage","id":"u1"}
{"t":"usage","id":"u1","panes":[{"pane":12,"memory":2254857830,"cpu":140},{"pane":13,"memory":9437184},{"pane":14,"elsewhere":"remote"},{"pane":15,"elsewhere":"wsl"}],"more":false}
```

- `memory` is in bytes. `cpu` is a percent of one core, above 100 with more
  than one busy. It needs two looks: the first answer leaves it out, and the
  phone asks again after 600 ms.
- `elsewhere` stands in place of the numbers for a pane whose programs run on
  another computer (`remote`: ssh) or in WSL's Linux (`wsl`). An app shows a
  value it does not know as `remote`.
- A pane whose shell has ended is absent.
- Nothing is measured unless a phone asks. The app asks every 2 s while
  *This pane* or its *Memory and CPU* list is in front.

### Completion and history (feature `complete`)

What the desktop's command line would complete, and what ran in the pane
before, for the phone's Run sheet and the pane's suggestions:

```json
{"t":"complete","id":"k1","pane":12,"line":"cargo t","cursor":7}
{"t":"complete","id":"k1","pane":12,"items":[{"text":"cargo test","kind":"subcommand"},{"text":"cargo tree","kind":"subcommand"}],"history":[{"text":"cargo test --workspace","at":1760364000},{"text":"cargo test -p rift-remote","at":null}],"more":false}
```

- `items`: the desktop editor's completions for the word at `cursor` (a
  byte offset into `line`, at a character boundary), each as the whole
  resulting command line (`text`) and its `kind`: `command`,
  `subcommand`, `option`, `path`, `history` or `value`.
- `history`: commands starting with `line`, newest first and each once:
  the pane's blocks (`at`: when it finished, Unix seconds; null while it
  runs), then the pane's command-line history and the shell history the
  desktop imported (`at` null). Lines the desktop's ghost-text ✕ ignored
  (`ignored-suggestions.json`) are left out, as from its own suggestions.
- Bounds: `line` at most 1,024 bytes; at most 50 `items` and 50
  `history` entries (`more`: some were left out), each `text` at most
  1,024 bytes. It shares `output`'s rate. An unknown pane answers `ack`
  `no_pane`; a `cursor` outside `line` or inside a character
  `bad_request`; a `view` device `forbidden` (history can hold secrets
  typed on a command line, and path completion lists any folder).

### Local web servers (feature `tunnel`)

The phone opens a page served on the computer's `localhost` (a dev
server's `http://localhost:5173`) in its browser sheet. It runs a listener
on its own loopback; every connection the browser makes to it is carried
over a second connection to the gateway and connected to the same port on
the computer's loopback.

- The second connection is an ordinary one (same pairing, same Noise
  handshake, LAN or relay) whose hello adds `"role":"tunnel"`:

  ```json
  {"v":2,"name":"Sam's iPhone","platform":"ios","role":"tunnel"}
  ```

  No `welcome` follows. A `view` device gets `error` `forbidden` and the
  socket closes (a local server's pages can change things); an unpaired key
  gets `error` `auth` as on any connection. A gateway without the feature
  treats the hello as a session's, so the app opens a tunnel only when the
  session's `welcome.features` has `tunnel`. The connection ends with the
  device's sessions: revoked, its permission changed, displaced, or idle
  for 45 s (the app pings).
- Its messages are **binary**, one per Noise message (chunked like JSON
  ones), not JSON. Each starts with an op byte; numbers are big-endian;
  `stream` is a nonzero `u32` the phone picks.

  | Op | Bytes | Direction | Meaning |
  |---|---|---|---|
  | `open` | `01 stream:u32 port:u16` | phone → computer | connect `port` (1–65535) on `127.0.0.1`, else `::1` |
  | `opened` | `02 stream:u32` | computer → phone | connected; data may flow |
  | `data` | `03 stream:u32 bytes…` | both | 1 to 32,768 bytes |
  | `ack` | `04 stream:u32 n:u32` | both | `n` (1 to 262,144) bytes of the stream were written on |
  | `end` | `05 stream:u32` | both | the sender sends no more (half close) |
  | `reset` | `06 stream:u32 reason:u8` | both | the stream is gone: 1 `refused` (nothing listens), 2 `limit`, 3 `error`, 4 `protocol`, 5 `aborted` |
  | `ping` / `pong` | `07` / `08` | phone → computer / back | keepalive |

  Fixtures: `crates/rift-remote/fixtures/tunnel/frames.json` (each frame's
  bytes and fields, and frames that must be refused).
- Flow control: each side has at most 262,144 bytes of a stream in flight
  that the other has not acknowledged; past that the stream is reset
  `protocol`. A side acknowledges data once it wrote it on (to the local
  server, to the browser), so a slow reader stalls its own stream only.
- Bounds: 64 streams at once and 50 opens a second (`limit`); `data`
  before `opened` or after `end`, or an id in use, resets the stream
  `protocol`; a malformed frame ends the connection. A stream is done once
  both sides sent `end`, or either sent `reset`.
- Only the computer's loopback: the phone names a port, never a host, so
  the tunnel reaches what a command run on the computer could, and no
  other machine on its network.

### Byte stream (feature `stream`)

The phone runs its own terminal and follows one pane's output as the bytes
the desktop's terminal parsed, so its screen and history are the desktop's
(not a picture of them). A `view` device may stream: the stream is
read-only.

- **Client → gateway.**

  ```json
  {"t":"stream","pane":12,"after":null}
  {"t":"stream","pane":12,"after":4096}
  {"t":"stream","pane":null}
  ```

  `after` is the last stream `seq` the phone applied (the end offset of the
  bytes it holds); `null` or absent starts fresh. A new `stream` replaces the
  old one (which ends `stopped`); `pane` `null` stops. At most 4 a second
  (`error` `rate`, and the request is dropped): the phone core sends at most
  4 in any 1.25 s and holds one more back until then, sending what it
  follows by that time. The stream opens after the requests sent before it
  (a `fit` applies first), but waits for them 300 ms at most.
- **Gateway → client, JSON**, in order with the binary frames:

  ```json
  {"t":"stream_start","pane":12,"seq":4096,"cols":80,"rows":24,"resume":false,"ambiguous_wide":false,"scrollback":10000}
  {"t":"stream_resize","pane":12,"seq":6000,"cols":100,"rows":30}
  {"t":"owner","pane":12,"yours":true}
  {"t":"stream_end","pane":12,"reason":"gone"}
  ```

  - `stream_start` with `resume` false: reset the terminal to `cols` ×
    `rows` and feed it the repaint (binary kind 0), then live bytes from
    `seq`. The phone clamps a size (here and in `stream_resize`) to at most
    1500 × 1000 (`STREAM_MAX_COLS` × `STREAM_MAX_ROWS`), far past any
    desktop pane. It can come again mid-stream (the phone fell behind, or the pane
    changed in a way its bytes do not carry: ⌘K, output parsed apart after
    the session service reconnected, a change of East Asian Ambiguous
    width): start over the same way.
  - `resume` true: the gateway still held everything after `after`; keep
    the terminal, live bytes go on at `seq` (= `after`).
  - `ambiguous_wide` (every `stream_start`): the desktop measures East
    Asian Ambiguous characters (`±`, `→`, `Ω`, …) two cells wide
    (`ambiguous_width = "wide"`) when true, one when false. The terminal
    measures them the same from then on, a resumed one included, or the
    rows it lays out drift from the desktop's. When the setting changes the
    live bytes end and a fresh `stream_start` follows with the new value.
    A desktop from before the field sends none: read it as false.
  - `scrollback` (a fresh `stream_start`): the history rows the desktop's
    pane keeps at most (its `scrollback` setting). The phone's terminal
    keeps as many, up to 6000 (`STREAM_HISTORY` 5000 plus
    `STREAM_MAX_ROWS`): a resize that pushes rows into history and pulls
    them back out then drops the same rows on both sides. A desktop from
    before the field sends none: keep 6000.
  - `stream_resize`: resize the terminal at that point of the stream (after
    the bytes up to `seq`).
  - Another shell in the pane's place (`restart`, or Restart on the
    computer) does not end the stream: a fresh `stream_start` follows, with
    `seq` numbers of its own. A command that the end of its shell ended
    (`exit 3`) gets its `133;D` marker in the bytes.
  - `stream_end` `reason`: `gone` (the pane closed, or never was), `stopped`
    (the phone stopped it or replaced it), `denied` (the computer does not
    stream, or Remote access is off).
- **Binary frames.** One Noise message each, never chunked: the plaintext
  is flag byte `0x02`, then `kind` u8 (0 repaint, 1 live), `pane` u64 LE,
  `seq` u64 LE, then at most 64 000 bytes. Repaint: `seq` is the offset
  within the repaint. Live: `seq` is the stream offset of the first byte.
  Only a connection that sent `stream` gets one; a gateway treats a `0x02`
  message from the phone as a broken chunk flag (`error` `bad_request`,
  closed). An app that never streams skips them.
- **Repaint.** VT bytes that, fed to a fresh terminal of `cols` × `rows`
  (alacritty's `Term` with 5000 history rows), rebuild the pane: every cell
  (text, zero-width characters, wide characters, SGR, hyperlinks) of up to
  5000 history rows and the screen with the wrapped-line flags; the
  alternate screen over its saved primary (and a hidden alternate screen's
  content, which `?47` shows again); the cursor (position, style,
  visibility, pending wrap) and the DECSC cursor of both screens; the scroll
  region; origin, autowrap, insert and LNM modes; charsets G0–G3 and the
  active one; tab stops; the SGR template; palette overrides (OSC 4/10/11/12);
  the mouse, focus and bracketed-paste modes; the character `CSI b` repeats;
  the character cluster before the cursor, when the next combining character
  or joiner would still join it.
  It may end inside a synchronized update (`CSI ? 2026 h`) the desktop
  holds: the live bytes after it finish it.
- **Live bytes** are exactly what the desktop's parser was fed, gathered per
  pane into frames: a frame goes once the pane has been quiet for 2 ms
  (a keystroke's echo leaves at once), or 16 ms after its first byte
  during a redraw. They include what Rift feeds its terminal
  itself: the line break after output that ended mid-row when its command
  finished, kitty keyboard flags popped then (`CSI < 65535 u`), leaving the
  alternate screen of a program that died on it, an image's cursor move,
  and `CSI ? 2026 l` where the desktop ended a synchronized update itself
  (its timeout, a shell marker).
- **The phone's terminal reads them as Rift does:** `CSI 3 J` keeps the
  history (Rift's `clear` keeps scrollback), and a program's own resize
  request (XTWINOPS 8, DECCOLM, DECSLPP) applies at once; the desktop's own
  resizes come as `stream_resize`. An edit that splits a wide character
  (an insertion, deletion or erase through half of it, a cut by a resize)
  blanks both halves; a combining character or joiner after an edit that
  replaced its cluster's cell starts afresh; a wrap flag or leading spacer
  left inside a row by a column change or a deletion is dropped.
- **Block marks.** The phone draws the pane's command blocks (a gutter
  mark, the command, its duration or exit status, a hairline between them)
  from marks in the bytes, at the rows the cursor is on when each arrives:
  the shell's own OSC 133 (`A` prompt, `B` input, `C` output with kitty's
  `cmdline_url=<percent-encoded line>`, `D;<exit>` done), which the live
  bytes carry as the desktop got them, and, since the repaint redraws rows
  but not the marks that were in them, one Rift OSC right after a fresh
  start's repaint (before its `CSI ? 2026 h`, if any) that names the blocks
  the desktop already holds:

  ```text
  ESC ] 6974 ; 1 ; <block> ; <block> … ESC \
  <block> = prompt,output,end,exit,ms,state,command
  ESC ] 6974 ; f ; <prompt> ; <prompt> … ESC \
  ```

  The second OSC, right after the list and only when one applies, names
  the listed blocks whose program showed the alternate screen while it ran
  (`claude`, `vim`), by their `prompt` rows: the phone says so under such a
  block when it left no rows. A phone before it ignores it (its version is
  not `1`); a phone that follows the live bytes also marks a running block
  itself when the alternate screen comes. It counts only within the
  repaint, as the list does, with the list's bounds (4000 rows, each within
  ±10 000 000); a malformed one is dropped.

  `1` is the format's version (another is ignored). Rows are relative to the
  screen's first row (negative: in the history). The list names each block
  with a row that the repaint holds. When the prompt is above those rows (a
  long output), `prompt` is the row just above them and `output` is the first
  of them: the phone keeps the header, with the command, over the rows that
  are left, and a phone from before that skips the block. `output`, `end` and `exit` are empty when unknown; `ms` is the
  elapsed time of a running block, the duration of a finished one; `state`
  is `p` (the shell's prompt), `r` (running) or `d` (done); `command` is the
  command line, at most 512 bytes, with every byte but letters, digits and
  `-_./~` as `%XX`. At most the newest 4000 blocks and 500 KiB (after the
  repaint's own 16 MiB bound). A block's rows go out in order (prompt ≤
  output ≤ end, an `end` only with an `output`): one whose rows are not (a
  program moved the cursor up before its shell's mark) is clamped to its
  prompt row, so no entry drops the list. The list replaces what the phone
  knew (the blocks selected on the phone stay selected); marks then go on
  from the live bytes. Only a repaint's list counts: an OSC 6974 in the
  live bytes is the pane's program's own (`printf '\e]6974;1;…'`) and the
  phone ignores it, so a program cannot forge the blocks. A
  phone counts rows pushed into its history as the desktop does (trimmed
  ones too), so a block keeps its rows past the history's cap, and moves
  them as the desktop does when a resize re-wraps them; `CSI 3 J` (`clear`)
  drops the blocks, as the desktop's soft clear does. The phone treats all
  of it as untrusted output: the list is bounded (512 KiB, 4000 blocks,
  1536 encoded bytes a command, rows within ±10 000 000), dropped whole when
  any block is malformed or out of order, and a command is drawn, never
  typed (its first line, control characters dropped). A phone before the
  marks ignores the OSC, as any terminal ignores an unknown one; a desktop
  before them sends no list, and the phone draws blocks from the next
  command on.
- **Limits.** The desktop keeps each followed pane's last 2 MiB of bytes,
  for 60 s after its last follower left: a phone that reconnects within it
  resumes with `after`; a pane nobody follows keeps only the bytes its
  parser has not finished. A repaint carries at most 5000 history rows and
  16 MiB (`MAX_REPAINT_BYTES`: past it, fewer history rows). A
  connection with more than 1 MiB of live bytes unsent drops them and gets a
  fresh `stream_start` (no resume); the repaint is not counted.
- **Desktop side.** The gateway asks the pane's window with
  `{"cmd":"remote-stream","pane":12,"after":null,"owner":true}` on its
  control socket (`owner`: the gateway knows the owner frame; none is sent
  without it; `phone`, the device id, is needed for a view's id).
  The answer `{"ok":true}` is followed, on the same connection, by frames
  until either side closes it: `kind` u8 (0 start, 1 bytes, 2 resize,
  3 end, 4 owner), `seq` u64 LE, `len` u32 LE, then `len` bytes (start: `cols` u16,
  `rows` u16, `resume` u8, `ambiguous_wide` u8, the repaint; resize: `cols` u16, `rows` u16;
  end: `reason` u8, 0 gone, 1 stopped, 2 denied; owner: u8, 0 no program,
  1 the computer, 2 a phone, then that phone's device id, at most 64 bytes). A gateway that stops
  reading for 5 s ends it. The control connection's own thread answers it,
  not the window's UI thread, so a phone gets the pane's present screen and
  what follows while the window hangs. Errors: `remote access is off`,
  `no such pane`. Fixtures: `stream*.json` in `fixtures/client`
  and `fixtures/server`.
- **Held tall** (feature `tall`). While the followed pane shows a
  full-screen program that draws a document to scroll (a coding agent, or a
  pager: `less`, `man`, git's pager), the phone asks for it 1000 rows tall
  (`tall`, a lease); the program then draws a thousand rows of its document
  at once, which the phone scrolls locally at the display's rate. An editor
  or a program with a bottom bar (vim, nano, htop) is never held: it gets
  the phone's rows, so its last line sits on the phone's last row. The
  phone classes the program from the topology (`job`, `last_command`,
  `running.agent`). A program at its
  own size gets the phone's drags as `scroll` and its taps as `mouse`. The
  computer that takes the program back gives it the window's size (`owner`,
  then `stream_resize`).

## Connection history and permissions (Phase 2)

- `<data dir>/remote/history.jsonl` (0600): one line per closed
  connection, `{"device","name","via":"lan"|"relay","address","start","end","reason"}`
  (times RFC 3339, whole seconds), 500 kept. Failed handshakes are
  recorded with `device` and `name` null; when the file is full they are
  dropped first (oldest first), so a flood of refused attempts never pushes
  out a paired device's connections. A socket that closes before it sent a
  byte of the first Noise message is not recorded. `reason` is one of `closed`,
  `error`, `idle`, `too_slow`, `too_large`, `bad_request`, `revoked`,
  `permission`, `forgotten`, `stopped`, or for a failed handshake
  `handshake`, `version`, `auth`, `busy`.
- Through the relay the gateway cannot see the phone's address: `address`
  is the relay's `host:port`, and the per-address failed-handshake limit
  does not apply there (the relay's per-address `/connect` limit does).
  Someone who knows a routing id can occupy that gateway's relay sockets
  (within the relay's per-address limits) and slow relay phones down; LAN
  phones are unaffected (separate budget).
- A device's permission can be changed on the desktop (Settings › Remote
  access, or `rift-terminal remote permission ID operate|view`); open
  connections of that device close within a second so the next handshake
  carries the new permission. The gateway reads `devices.json` at every
  handshake and checks its file stamp before each operation requiring `operate`
  (including `run`, `keys`, `text`, uploads, shell actions and completions),
  re-reading it when it changed. A lowered permission applies at once, even
  before the open connections close; missing or unreadable permission data
  refuses the operation.

## Desktop side

| Path (under `<data dir>/remote/`, directory 0700, files 0600) | Holds |
|---|---|
| `gateway.key` | The gateway's static X25519 private key (32 bytes), created once |
| `devices.json` | `[{"id","name","platform","key","permission","paired_at","last_seen","push"?,"ntfy"?}]` (`key` base64url, times RFC 3339, `push` and `ntfy` see § Push) |
| `pairing.json` | Live pairing secrets: `[{"hash","permission","expires_at"}]` (SHA-256 of the secret, never the secret) |
| `status.json` | Written by the running gateway: `{"pid","addresses":[...],"clients":[{"device","name","since","via"}],"relay"?:{"url","state","error"?,"latency_ms"?,"retry_at_ms"?}}` (`relay` only while one is configured; `latency_ms` is the last ping's round trip to the relay while connected, `retry_at_ms` the next try's Unix time while `error`); removed when it stops |
| `relay-retry` | Empty file a window writes (Settings › Remote access › Try again); the relay connection removes it and retries at once instead of after its backoff |
| `relay.json` | `{"secret":"<32 bytes, base64url>"}`: the gateway's `/accept` secret at the relay |
| `history.jsonl` | Connection history (see above) |
| `uploads/` | Images and files phones pasted (`upload`) or sent ahead of *Send* (`hold`), as `rift-paste-<unix ms>-<8 random hex>.<ext>` (`.png` or `.jpg` for an image), each 0600; a name the gateway makes, never one the phone sent. Files older than 24 hours are removed at the next upload and when the gateway starts |
| `gateway.lock` | Held (flock) by the running gateway; one gateway per user |

- `remote_access = false` (config, default) keeps the gateway stopped. When
  it is `true`, every Rift window makes sure a gateway runs
  (`rift-terminal remote --managed`, detached); the gateway exits within 2
  seconds after `remote_access` becomes `false`. On macOS with durable
  sessions it stays running after the last window closes, with a menu bar
  icon, until *Quit Rift Completely* or Remote access is turned off.
  Otherwise it exits 30 seconds after the last Rift window is gone.
- A gateway counts as running only while `gateway.lock` is held; a stale
  `status.json` is ignored. A window starts one at most every 5 seconds.
- The gateway reads windows through their control sockets: `status`
  (with the window's resolved `theme`, as the welcome carries it),
  `blocks` (read-only; `"meta": true` leaves the output out, which the
  `done` probe uses), `screen` (`{"cmd":"screen","pane":12,"force":false}`:
  the pane's screen, or none when it is not on the alternate screen and
  `force` is false, with the pane's output `generation`, which every
  parsed chunk of output, resize, clear and theme change moves; with
  `"since":N` and the generation still `N` the answer is
  `{"ok":true,"generation":N,"unchanged":true}` and no screen is built, so
  the gateway's 100 ms reads of an idle pane cost the window nothing) and
  `output`
  (`{"cmd":"output","pane":12,"block":86,"from":0,"limit":500}`), `history`
  (`{"cmd":"history","pane":12,"epoch":7,"from":340,"to":400}`:
  `{"ok":true,"pane":12,"history":{"epoch","first","from","lines","rules"}}`), `menu`
  (`{"cmd":"menu","pane":12,"kind":"dirs"}`, `kind` also `branches` or
  `changes`: `{"ok":true,"pane":12,"menu":{…}}`), `diff`
  (`{"cmd":"diff","pane":12,"path":"docs/ui.md","staged":true}`:
  `{"ok":true,"pane":12,"diff":{"binary","truncated","untracked","lines"}}`,
  or the error `no such change`), `complete`
  (`{"cmd":"complete","pane":12,"line":"cargo t","cursor":7}`; these three
  read the file system and Git, so a thread of the window's answers them,
  never its UI thread; the pane's `waiting` and `running` come with
  `status`, as does its `start`; `failed` stands beside the windows), and
  `remote-input`
  (`{"cmd":"remote-input","pane":12,"device":"Sam's iPhone","command":"…"}`,
  `{…,"keys":["ctrl+c"]}` or `{…,"text":":wq"}`), which a window accepts only while
  `remote_access` is `true`, independent of `control_api`. Its errors:
  `remote access is off`, `no such pane`, `busy` (the pane is running
  something, or a command was submitted and has not started yet; for
  `text`: the pane is at its prompt, or a command was submitted and has
  not started yet; a `command` for a shell that starts waits for its first
  prompt, and only a second one is `busy`), `the command line has text; send the command with run`
  (`keys` with `enter` at a prompt with a draft; the gateway's `busy`),
  `bad request: …`. `remote-fit`
  (`{"cmd":"remote-fit","pane":12,"phone":"<device id>","cols":64,"rows":40}`,
  or both `null` to release, or both `null` with `"keep":true` to say only
  that the phone is still there; sent again every 10 s while the phone is
  heard) has the same gate and the errors `remote access is off`, `no such
  pane` and `bad request: …`; the window forgets the phone at the release or
  after 30 s without a refresh. `remote-take`
  (`{"cmd":"remote-take","pane":12,"phone":"<device id>"}`) is the phone's
  `take`, with the same gate. `remote-input`, `remote-paste`,
  `remote-mouse`, `remote-upload` and `remote-scroll` name the phone in
  `phone` too, which makes it the owner; a gateway from before `owner` leaves
  it out and all its phones count as one. The gateway's own scroll steps
  (stitching) name none and are no use of the pane.
  `remote-tall` (`{"cmd":"remote-tall","pane":12,"phone":"<device id>","rows":1000}`, or
  `null` to release) holds the pane's program at that many rows, its columns as they
  are, while the gateway reads its document (stitching), for 8 s at most
  (`TALL_LEASE`); same gate, and `busy: …` unless that phone owns
  a full-screen program there. `screen` then answers a full-screen
  program's rows up to 1000 (what goes to a phone is cut to 120 by the
  gateway).
  `remote-view`
  (`{"cmd":"remote-view","pane":12,"phone":"<device id>","cols":50,"rows":38,"operate":true,"open":true}`,
  answered with `"view":{"kind":"feed","view":16777215}`) says how the
  phone's view of the pane stands; `open` false (the gateway's look every
  500 ms) opens nothing that was closed. `remote-unview`
  (`{"cmd":"remote-unview","pane":12,"phone":"<device id>"}`) closes it. The
  control connection's own thread answers both, never the UI thread.
  `remote-say`
  (`{"cmd":"remote-say","pane":12,"phone":"<device id>","device":"Sam's iPhone","text":"…"}`)
  has the same gate as `remote-paste`; its answer comes when the message was
  sent or refused.
  `remote-open`
  (`{"cmd":"remote-open","pane":12,"device":"Sam's iPhone","kind":"tab"}`,
  answering the new pane as `pane`) has the same gate and the errors
  `remote access is off`, `no such pane` and `cannot split this pane`.
  `remote-close`
  (`{"cmd":"remote-close","pane":12,"device":"Sam's iPhone","kind":"pane"}`,
  `kind` `pane` or `tab`; no confirmation, answering `ok`) has the same gate
  and the errors `remote access is off` and `no such pane`.
  `remote-restart` (`{"cmd":"remote-restart","pane":12,"device":"Sam's iPhone"}`,
  answering `ok`, also for a pane that runs) has the same gate and errors.
  `remote-paste` (`{"cmd":"remote-paste","pane":12,"device":"Sam's iPhone","text":"…"}`),
  `remote-mouse` (`{"cmd":"remote-mouse","pane":12,"col":4,"row":7}`) and
  `remote-clipboard` (`{"cmd":"remote-clipboard","since":3}`, answered with
  `clipboard_seq` and `clipboard` when a newer copy exists) carry those messages.
  `remote-scroll`
  (`{"cmd":"remote-scroll","pane":12,"lines":-3,"operate":false}`; `operate`
  whether the device may send the program input, false when left out) has
  the same gate and the errors `remote access is off`, `no such pane`,
  `bad request: …` (`lines` 0 or past 50) and `view only: the wheel goes to
  the program` (the gateway's `forbidden`). A view move changes the
  phones' own view of the pane (the one `screen` builds), never the
  desktop's `view_offset`. `remote-upload`
  (`{"cmd":"remote-upload","pane":12,"device":"Sam's iPhone","name":"rift-paste-1760364000123-0a1b2c3d.png"}`)
  pastes the path of `uploads/<name>`, a file the gateway saved: the window
  takes only a name of that form (`rift-paste-<ms>-<8 hex>.<ext>`, `ext` 1 to 8 of `a-z0-9`) and a
  plain file (not a link) there, else `bad request: …`; the same gate, and
  `busy` where `text` is busy. The gateway removes the file again when the
  window refuses it (a held one stays for another `attach`). With `"check":true` (no `name`) it only answers
  whether the pane takes an image now; the gateway asks so at an upload's
  first chunk.
- A request whose caller stopped waiting (the socket answers `window did
  not answer` after 5 s) is dropped when the window reaches it, never
  carried out late.
- Every window shows a tab-bar chip while at least one device is connected
  (from `status.json`); clicking it opens Settings › Remote access. After
  every `status.json` change the gateway sends `{"cmd":"remote-status"}`
  (best effort, 500 ms timeout, same level as `status`) to each window, which
  re-reads the file and redraws, so an idle window updates within a second.
