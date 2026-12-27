import { copied as copyTick } from "@/haptics";
import * as Clipboard from "expo-clipboard";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import {
  AccessibilityInfo,
  AppState,
  Keyboard,
  Platform,
  Pressable,
  Text,
  View,
  findNodeHandle,
  type HostInstance,
  type LayoutChangeEvent,
} from "react-native";
import { phoneClipboard } from "@/phoneClipboard";
import { clipboardFiles, dismissKeyboard, KeyCaptureView, type KeyCaptureHandle, type KeyEvent } from "../../modules/rift-keys";
import { RiftTermView, type MenuAction, type RiftTermViewRef, type ScreenInfo, type SelectionInfo, type TapCell } from "../../modules/rift-term";
import { COVER_DRAWN_MS, COVER_MAX_MS, drawn, keepsPicture, OLD_TEXT_MS } from "@/agentView";
import { showsDeskWidth, wheelTakes } from "@/deskWide";
import { draftKey } from "@/fleet";
import { findQueryOf, type FindCount } from "@/find";
import { SCREEN_MAX_BYTES, SCREEN_SAVE_EVERY_MS, type StoredScreen } from "@/lastScreen";
import { applySticky, keyEventToAction, stickyKey, terminalInput, textToActions, type InputAction, type InputBatcher } from "@/keyboard";
import { openLink as openTappedLink } from "@/links";
import { SubmitAuthHold, keysReason } from "@/lock";
import {
  FIT_BASE_FONT,
  FIT_DEBOUNCE_MS,
  FIT_REFRESH_MS,
  fitArea,
  fitFontSize,
  fitSize,
  keptZoom,
  onKeptZoom,
  programSend,
  setKeptZoom,
  ZOOM_MAX,
  ZOOM_MIN,
  zoomPercent,
  zoomStep,
} from "@/paneView";
import { pending, PENDING_FULL, readClipboard, type AttachRules, type Attached } from "@/pending";
import { authenticate, fleet, useApp } from "@/runtime";
import { promptText } from "@/selection";
import { NOT_TRACKING_MS, dropNotTracking, notTracking, tapAction } from "@/terminal";
import { anyHeld, heldMods, spendMods, type Mods } from "@/controlKeys";
import { ErrorText, WarningText } from "./Notice";
import { Toast } from "./useToast";
import type { SelectionActions } from "./SelectionBar";
import { Icon } from "./Icon";
import { CONTROL_FONT_SCALE, font, radius, TOUCH, makeStyles, useColors } from "./theme";
import { useActionScope } from "./useActionScope";
import { useFlash } from "./useFlash";
import { lastScreens } from "./useLastScreen";

/** The rows' inset the fit leaves (the core draws the cells inside a padding of about this). */
const PADDING = 8;
const PADDING_X = 12;
/** How long the pane must show wider than its fit before the header says the computer is in use. */
export const WIDE_AFTER_MS = 1500;

/** How long the zoom controls stay after a pinch. */
const ZOOM_SHOWN_MS = 2500;
/** Attaching before the native view is mounted fails: tried again this often, this many times. */
const ATTACH_RETRY_MS = 100;
const ATTACH_TRIES = 50;

/**
 * The followed pane's terminal, the pane's one view (a shell's prompt and output, a full-screen
 * program, an agent): the Rust core draws the pane's byte stream (feature `stream`) in a native
 * view, keeps its history (as many rows as the desktop pane: `stream_start`'s `scrollback`),
 * scrolls it at the display's rate, opens at the newest output and follows it, selects (a hold and
 * a drag, the handles, with the system's loupe), opens links and zooms (pinch, double tap). A ↓
 * shows while scrolled up from the newest output. Find (`findQuery`) marks its matches in the
 * output and its history, and ↑ ↓ (`findStep`) bring each into view. Mounted while the pane is
 * followed, `shown` or not: hidden, it still tells the pane what shows (`onScreen`).
 *
 * Shown, on an operate device it takes typing for a program with its own keys (`ownKeys`: a tap
 * brings the keyboard; keyboard.ts, as `text` and `keys`, with the key row's latched modifiers
 * `mods`), paste into the pane's message box, mouse taps for a program that tracks the mouse, the
 * wheel for a program at its own size, and (feature `fit`) asks the computer to size the program
 * to the view. The key row and the command line are under it (the PaneProgram board). A key
 * that submits a line asks for authentication like Run (lock.ts).
 *
 * `stream` is the pane id whose bytes it draws: the pane's, or its agent view's (agentView.ts). When
 * that changes, the last picture stays over the terminal until the new stream shows something.
 */
export function StreamTerminal({
  hostKey,
  paneId,
  stream = paneId,
  sizesView = false,
  shown,
  operate,
  canType,
  online,
  running,
  ownKeys,
  canFit,
  owners,
  inUse,
  canScroll,
  canUpload,
  canUploadFiles,
  canPaste,
  canMouse,
  keepHeight,
  covered,
  onSelecting,
  onFind,
  onWide,
  tapKeys = false,
  mods,
  onMods,
  onTouch,
  panelOpen = false,
  stored,
  onTabSwipe,
  selectAll = 0,
  keyboardAsk = 0,
  findQuery = null,
  findStep,
  onFindResult,
}: {
  /** Find's query (null: Find closed): its matches marked on the screen; closing it goes back to the newest output. */
  findQuery?: string | null;
  /** Raised (`seq`) for each ↑ or ↓: the previous (-1) or next (1) match, in view. */
  findStep?: { seq: number; dir: 1 | -1 };
  /** The terminal's count of matches and the current one. */
  onFindResult?: (found: FindCount) => void;
  /** The pane's last screen kept on the phone: painted first, until the computer's own comes (the UxReconnect board). */
  stored?: StoredScreen | null;
  hostKey: string;
  paneId: number;
  /** The pane id whose bytes show: the pane's own (default) or its agent view's; null: none yet. */
  stream?: number | null;
  /** The computer is told the view's size for the pane's agent view (feature `views`), on any device. */
  sizesView?: boolean;
  /** On screen (else under the blocks: no keys, no fit, no touches). */
  shown: boolean;
  operate: boolean;
  /** The gateway takes `text` (feature `text`). */
  canType: boolean;
  online: boolean;
  /** The pane runs a program (not at its prompt). */
  running: boolean;
  /** A program with its own keys (vim, htop): a tap on the screen types into it. */
  ownKeys: boolean;
  /** The gateway sizes programs to the view (feature `fit`). */
  canFit?: boolean;
  /** The gateway says who has a full-screen program (feature `owner`): it keeps the fit until this phone has it. */
  owners?: boolean;
  /** The computer or another phone has the full-screen program: the screen shows its last picture here, and a tap takes it. */
  inUse?: boolean;
  /** A program at its own size takes the drags as its wheel (feature `scroll`). */
  canScroll?: boolean;
  canUpload?: boolean;
  canUploadFiles?: boolean;
  canPaste?: boolean;
  /** A tap goes to a program that tracks the mouse as a click (feature `mouse`). */
  canMouse?: boolean;
  /** Something docked over the view (a question card): the program keeps its height. */
  keepHeight?: boolean;
  /** A menu is open over the view: the keyboard goes away. */
  covered?: boolean;
  /** Text is selected: what can be done with it, for the pane's selection bar (and it turns off its Back swipe: a handle dragged sideways took the pane away). Null once it is not. */
  onSelecting?: (actions: SelectionActions | null) => void;
  /** The selection bar's Find: the pane's search with the selected text. */
  onFind?: (text: string) => void;
  /** The pane shows wider than the fit asked (the computer's window is in use, so it keeps its own width), or not. */
  onWide?: (wide: boolean) => void;
  /** On its side, no key row under the screen (the PaneLandscape board): a tap a program does not take as a click brings the keyboard. */
  tapKeys?: boolean;
  /** The key row's latched modifiers (the key row's): the next key or letter typed here takes them. */
  mods: Mods;
  onMods: (mods: Mods) => void;
  /** A touch on the screen (before the screen takes it): the key panel and the arrow pad go. */
  onTouch?: () => void;
  /** The key panel (fn) is up: a tap on the screen only puts it away. */
  panelOpen?: boolean;
  /** A two-finger sideways swipe on the screen: the next tab (1, leftward) or the previous (-1). */
  onTabSwipe?: (dir: 1 | -1) => void;
  /** Raised by one: select all of the output (the ⋯ menu's Select all output). */
  selectAll?: number;
  /** Raised by one: the keyboard for a program with its own keys (the key panel's ABC). */
  keyboardAsk?: number;
}) {
  const colors = useColors();
  const styles = useStyles();
  const s = useApp();
  const scope = useActionScope(`${hostKey}:${paneId}`);
  const term = useRef<RiftTermViewRef>(null);
  const capture = useRef<KeyCaptureHandle>(null);
  useEffect(() => {
    if (covered || !shown) capture.current?.blur();
  }, [covered, shown]);
  // the ⋯ menu's Select all output: each raise selects the whole output (its bar then shows)
  useEffect(() => {
    if (selectAll > 0) void term.current?.selectAll();
  }, [selectAll]);
  // Find's ↑ ↓: each raise steps once
  const findSeq = findStep?.seq ?? 0;
  const findDir = findStep?.dir ?? 1;
  useEffect(() => {
    if (findSeq > 0) void term.current?.findStep?.(findDir);
  }, [findSeq, findDir]);
  // Find closed (Done): its marks go (the empty query) and the view is back at the newest output
  const findOpen = findQuery !== null;
  const wasFinding = useRef(findOpen);
  useEffect(() => {
    if (wasFinding.current && !findOpen) void term.current?.scrollToEnd?.();
    wasFinding.current = findOpen;
  }, [findOpen]);
  const [error, setError] = useState<string | null>(null);
  // a not-tracking refusal says why one tap did nothing, then goes (htop that takes no clicks)
  useEffect(() => {
    if (!error || !notTracking(error)) return;
    const t = setTimeout(() => setError((cur) => (cur === error ? null : cur)), NOT_TRACKING_MS);
    return () => clearTimeout(t);
  }, [error]);
  const [atPrompt, setAtPrompt] = useState(false);
  // set as a finger comes down on the screen: a tap from it only puts the keyboard or panel away
  const tapDismisses = useRef(false);
  const [hold] = useState(() => new SubmitAuthHold());
  const live = useRef({ settings: s.settings, online, running, hostKey, paneId });
  useEffect(() => {
    live.current = { settings: s.settings, online, running, hostKey, paneId };
  });

  // The last picture, over the terminal while the bytes change to another pane id's: a new agent view
  // can start empty, and a program draws nothing at first (agentView.ts). `ready`: it is drawn.
  const [cover, setCover] = useState<{ data: string; ready: boolean } | null>(null);
  const coverView = useRef<RiftTermViewRef>(null);
  // the change to a new stream: `old`, what the terminal tells is not the new one's yet; `blank`, it
  // is and shows no text; null, none on its way
  const settling = useRef<"old" | "blank" | null>(null);
  const settleTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  // what a new stream without text told last: the screen's state once it shows as it is
  const blankScreen = useRef<(() => void) | null>(null);
  const settled = useCallback(() => {
    clearTimeout(settleTimer.current);
    settling.current = null;
    setCover(null);
    const tell = blankScreen.current;
    blankScreen.current = null;
    tell?.();
  }, []);
  const coverData = cover?.data ?? null;
  useEffect(() => {
    if (coverData === null) return;
    let gone = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const show = () => {
      timer = setTimeout(() => {
        if (!gone) setCover((c) => (c ? { ...c, ready: true } : c));
      }, COVER_DRAWN_MS);
    };
    const view = coverView.current;
    // a new view has no renderer yet: it shows black until its first frame
    view
      ?.restore?.(coverData)
      .then(() => view.drawn?.())
      .then(show, () => undefined);
    return () => {
      gone = true;
      clearTimeout(timer);
    };
  }, [coverData]);
  // the pane id this terminal last drew (undefined: just mounted)
  const drew = useRef<number | null | undefined>(undefined);
  const storedNow = useRef(stored?.data ?? null);
  useEffect(() => {
    storedNow.current = stored?.data ?? null;
  });
  useEffect(
    () => () => {
      clearTimeout(settleTimer.current);
    },
    [],
  );

  // The pane's bytes go into this view: again once connected (a no-op for the same view), and
  // the view leaves with the page.
  useEffect(() => {
    if (!online || stream === null) return;
    // the native view's own tag: the connection looks the RiftTermView up by it. Right after the
    // first render the native side may not have mounted the view yet (no view with that tag):
    // try again a little later, until it is there.
    let gone = false;
    let timer: ReturnType<typeof setTimeout> | null = null;
    const attach = (tries: number) => {
      const tag = findNodeHandle(term.current as unknown as HostInstance);
      const retry = () => {
        if (!gone && tries < ATTACH_TRIES) timer = setTimeout(() => attach(tries + 1), ATTACH_RETRY_MS);
      };
      if (tag == null) return retry();
      void fleet.attachTerminal(hostKey, stream, tag).then((ok) => {
        if (!ok) retry();
      });
    };
    const from = drew.current;
    drew.current = stream;
    // a change the connection cut short goes on as one
    if (settling.current === null && !keepsPicture(from, stream, paneId)) attach(0);
    else {
      settling.current = "old";
      blankScreen.current = null;
      clearTimeout(settleTimer.current);
      void term.current?.clearSelection();
      const start = () => {
        if (gone) return;
        settling.current = "blank";
        attach(0);
        settleTimer.current = setTimeout(settled, COVER_MAX_MS);
      };
      // a painted stored screen gives no snapshot: it is the picture then
      void Promise.resolve(term.current?.snapshot?.(SCREEN_MAX_BYTES))
        .catch(() => null)
        .then((data) => {
          if (gone) return;
          const picture = data || storedNow.current;
          // a picture that covers already stays
          if (picture) setCover((c) => c ?? { data: picture, ready: false });
          // what the old stream still tells, and the picture's first frames, come first
          timer = setTimeout(start, typeof from === "number" ? OLD_TEXT_MS : picture ? COVER_DRAWN_MS * 2 : 0);
        });
    }
    return () => {
      gone = true;
      if (timer) clearTimeout(timer);
    };
  }, [online, hostKey, paneId, stream, settled]);
  useEffect(() => {
    if (stream === null) return;
    return () => void fleet.detachTerminal(hostKey, stream);
  }, [hostKey, stream]);

  // The last screen kept on the phone: painted before the computer answers (the core paints it
  // only into a terminal nothing fed yet, so a live screen that came first stays), and kept again
  // from what the computer shows: at most every SCREEN_SAVE_EVERY_MS while it changes, at once
  // when the connection drops or the app leaves the foreground. The core gives no snapshot of a
  // painted stored screen (its time would be wrong).
  const storedData = stored?.data ?? null;
  useEffect(() => {
    if (storedData === null) return;
    let gone = false;
    let timer: ReturnType<typeof setTimeout> | null = null;
    const paint = (tries: number) => {
      const view = term.current;
      if (view?.restore) return void view.restore(storedData).catch(() => undefined);
      if (!gone && tries < ATTACH_TRIES) timer = setTimeout(() => paint(tries + 1), ATTACH_RETRY_MS);
    };
    paint(0);
    return () => {
      gone = true;
      if (timer) clearTimeout(timer);
    };
  }, [storedData]);
  const keepScreen = useCallback(() => {
    // the new stream shows nothing yet: the picture kept before is the last one
    if (settling.current) return;
    const { hostKey: h, paneId: p } = live.current;
    void term.current
      ?.snapshot?.(SCREEN_MAX_BYTES)
      .then((data) => (data ? lastScreens.save(h, p, data) : undefined))
      .catch(() => undefined);
  }, []);
  const lastKept = useRef(0);
  const keepTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const keepSoon = useCallback(() => {
    if (keepTimer.current !== undefined) return;
    const wait = Math.max(0, lastKept.current + SCREEN_SAVE_EVERY_MS - Date.now());
    keepTimer.current = setTimeout(() => {
      keepTimer.current = undefined;
      lastKept.current = Date.now();
      keepScreen();
    }, wait);
  }, [keepScreen]);
  const wasOnline = useRef(online);
  useEffect(() => {
    if (wasOnline.current && !online) keepScreen();
    wasOnline.current = online;
  }, [online, keepScreen]);
  useEffect(() => {
    const sub = AppState.addEventListener("change", (state) => {
      if (state !== "active" && live.current.online) keepScreen();
    });
    return () => {
      sub.remove();
      clearTimeout(keepTimer.current);
      keepTimer.current = undefined;
    };
  }, [keepScreen]);
  // leaving the pane: kept once more while the view is still there (a layout effect's cleanup
  // runs before the view's ref is let go)
  useLayoutEffect(
    () => () => {
      if (live.current.online) keepScreen();
    },
    [keepScreen],
  );

  const [screen, setScreen] = useState<ScreenInfo | null>(null);
  // the pane's columns as the computer has them (iOS tells them; 0 unknown)
  const [paneCols, setPaneCols] = useState(0);
  const onScreen = useCallback(
    (e: { nativeEvent: ScreenInfo }) => {
      const info = { alt: e.nativeEvent.alt, wheel: e.nativeEvent.wheel, text: e.nativeEvent.text };
      const cols = e.nativeEvent.cols ?? 0;
      const tell = () => {
        setPaneCols(cols);
        setScreen((cur) => (cur && cur.alt === info.alt && cur.wheel === info.wheel ? cur : info));
        // a program that left the screen takes its refusal with it: the shell under it never sent it
        if (!info.alt && !info.wheel) setError(dropNotTracking);
        fleet.setScreen(hostKey, paneId, info);
        // the computer's screen changed (a stored one sends no event): kept on the phone soon
        if (live.current.online) keepSoon();
      };
      if (!settling.current) return tell();
      // the old stream's, or nothing drawn yet: the kept picture stays
      if (settling.current === "old") return;
      blankScreen.current = tell;
      if (drawn(info.text)) settled();
    },
    [hostKey, paneId, keepSoon, settled],
  );

  // Input waits for the next frame, the gateway's rate and any authentication before a submit
  // key (keyboard.ts), and goes out in order; what is queued goes out when the view closes.
  const batcher = useRef<InputBatcher | null>(null);
  useEffect(() => {
    const b = terminalInput({
      sendKeys: (keys) => fleet.sendKeys(live.current.hostKey, live.current.paneId, keys),
      sendText: (text) => fleet.sendText(live.current.hostKey, live.current.paneId, text),
      online: () => live.current.online,
      delay: () => fleet.inputDelay(live.current.hostKey),
      authorize: (keys) => {
        const current = scope.capture();
        const { settings, running: busy } = live.current;
        if (!hold.needs(keys, settings, busy)) return null;
        return authenticate(keysReason(keys)).then((auth) => {
          if (!current()) return false;
          if (!auth.ok) {
            if (auth.message !== "Cancelled.") setError(auth.message);
            return false;
          }
          hold.grant(live.current.running);
          return true;
        });
      },
      report: (r) => {
        if (r === "ok") {
          setError(null);
          setAtPrompt(false);
        } else if (r === "busy") {
          setAtPrompt(true);
        } else {
          setError(r.error);
        }
      },
      schedule: (fn, delay) => {
        if (delay > 0) setTimeout(fn, delay);
        else requestAnimationFrame(fn);
      },
      now: () => Date.now(),
    });
    batcher.current = b;
    return () => {
      batcher.current = null;
      b.flush(true);
    };
  }, [hold, scope]);
  const push = (...actions: InputAction[]) => batcher.current?.push(...actions);

  // The authentication holds until the view closes or the app leaves the foreground.
  useEffect(() => {
    const sub = AppState.addEventListener("change", (state) => {
      if (state !== "active") hold.end();
    });
    return () => {
      sub.remove();
      hold.end();
    };
  }, [hold]);

  // the modifiers the next key or letter takes; a latched one lets go, a locked one stays
  const takeSticky = () => {
    if (anyHeld(mods)) onMods(spendMods(mods));
    return heldMods(mods);
  };
  // One character typed with sticky ctrl / alt is that key (ctrl+r); other text goes as typed.
  const typed = (text: string) => {
    const held = takeSticky();
    const key = [...text].length === 1 ? stickyKey(text, held) : null;
    push(...(key ? [{ keys: [key] }] : textToActions(text)));
  };
  const onKey = (e: KeyEvent) => {
    const action = keyEventToAction(e);
    if (!action) return;
    if ("text" in action) typed(action.text);
    else {
      const held = takeSticky();
      push({ keys: action.keys.map((k) => applySticky(k, held)) });
    }
  };

  // Paste: nothing reaches the program before Send: what was pasted goes to the pane's message
  // box, under the screen.
  const box = draftKey(hostKey, paneId);
  const rules: AttachRules = { atPrompt: !running, image: !!canUpload, file: !!canUploadFiles };
  const deliver = (a: Attached) => {
    if (a.kind === "none") return;
    if (a.kind === "error") return setError(a.message);
    if (a.kind === "text") {
      if (!canType && running) return;
      const p = running ? programSend(a.text, canType, canPaste) : null;
      if (p && !p.ok) {
        if (p.message) setError(p.message);
        return;
      }
      pending.giveText(box, a.text);
    } else if (!pending.add(box, a.item)) return setError(PENDING_FULL);
    setError(null);
  };
  const onPaste = async () => {
    const current = scope.capture();
    const a = await readClipboard(phoneClipboard, clipboardFiles, rules);
    if (current()) deliver(a);
  };
  const typing = operate && canType && ownKeys;
  // the key panel's ABC under a program with its own keys: the screen takes the keyboard
  const typingNow = useRef(typing && shown);
  useEffect(() => {
    typingNow.current = typing && shown;
  });
  useEffect(() => {
    if (keyboardAsk > 0 && typingNow.current) capture.current?.focus();
  }, [keyboardAsk]);

  // A tap: a click for a program that tracks the mouse (at its own size), else the keyboard for a
  // program with its own keys; on output that takes no typing (a shell's, an agent's) it puts the
  // keyboard away (a tap that ends a selection never comes here).
  const take = () => {
    tapDismisses.current = false;
    fleet.takePane(hostKey, paneId);
  };
  const onTapCell = (e: { nativeEvent: TapCell }) => {
    const t = e.nativeEvent;
    // the last tap's refusal goes with the next tap (it comes back if this one is refused too)
    setError(dropNotTracking);
    // in use elsewhere: the tap takes the program, and is not the program's
    if (inUse) return take();
    // the keyboard or the key panel was up when the finger came down: the tap only puts them
    // away (never a click, nor the keyboard back for a program with its own keys)
    if (tapDismisses.current) {
      tapDismisses.current = false;
      capture.current?.blur();
      dismissKeyboard();
      return;
    }
    // the picture under the finger is not the new stream's
    if (settling.current) return dismissKeyboard();
    const own = tapAction(t);
    // with no key row to open it, or under a program typed into from the screen, a click the
    // program refuses opens the keyboard
    const action = (tapKeys || typing) && own === "click" ? "click-or-keyboard" : own;
    if (action !== "keyboard" && canMouse && operate) {
      void fleet.sendMouse(hostKey, paneId, t.col, t.row).then((r) => {
        if (r.ok) return;
        // held tall, a program that does not track the mouse: the tap is for the keyboard
        if (action === "click-or-keyboard" && notTracking(r.message)) {
          if (typing) capture.current?.focus();
          return;
        }
        setError(r.message);
      });
      return;
    }
    if (typing) capture.current?.focus();
    else dismissKeyboard();
  };
  // A program at its own size scrolls itself: the view's drags arrive as wheel steps. In use
  // elsewhere: the scroll takes the program, and is not the program's.
  const wheelSpent = useRef(0);
  const onWheel = (e: { nativeEvent: { lines: number } }) => {
    const now = Date.now();
    const whose = wheelTakes(!!inUse, wheelSpent.current, now);
    wheelSpent.current = whose === "send" ? 0 : now;
    if (whose === "take") return take();
    if (whose === "spent" || !canScroll || settling.current) return;
    void fleet.sendScroll(hostKey, paneId, e.nativeEvent.lines).then((r) => {
      if (!r.ok && r.code !== "rate") setError(r.message);
    });
  };
  const onLink = (e: { nativeEvent: { url: string } }) => (inUse ? take() : openTappedLink(e.nativeEvent.url));

  // Pinch to zoom, double tap to reset (the core does both); kept for the app's run and set by
  // This pane's Text size. The − / + controls float over the screen after a pinch.
  const [zoom, setZoomState] = useState(keptZoom.value);
  useEffect(() => onKeptZoom(setZoomState), []);
  const [zoomShown, setZoomShown] = useState(false);
  const zoomTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  useEffect(() => () => clearTimeout(zoomTimer.current), []);
  const showZoom = () => {
    setZoomShown(true);
    clearTimeout(zoomTimer.current);
    zoomTimer.current = setTimeout(() => setZoomShown(false), ZOOM_SHOWN_MS);
  };
  const setZoom = (z: number) => {
    setKeptZoom(z);
    showZoom();
  };
  const onZoom = (e: { nativeEvent: { zoom: number } }) => setZoom(e.nativeEvent.zoom);
  const [readerOn, setReaderOn] = useState(false);
  useEffect(() => {
    void AccessibilityInfo.isScreenReaderEnabled().then(setReaderOn);
    const sub = AccessibilityInfo.addEventListener("screenReaderChanged", setReaderOn);
    return () => sub.remove();
  }, []);

  // Selection: the core selects (a hold and a drag, the handles) and tells its text. On iOS the system's
  // menu over it (RiftTermView.swift), on Android the pane's bar (SelectionBar.tsx) copies it, puts it in
  // the command line, finds it or selects all.
  const [selecting, setSelecting] = useState(false);
  const [selected, setSelected] = useState("");
  const [copied, flash] = useFlash();
  // every copy that landed: the Copied toast and the copy haptic (haptics.ts)
  const flashCopied = useCallback(() => {
    flash();
    copyTick();
  }, [flash]);
  // a program on the computer copied to this phone (OSC 52, fleet's `copiedAt`): the same Copied toast
  const programCopy = s.hosts.find((h) => h.record.key === hostKey)?.copiedAt;
  const seenCopy = useRef(programCopy);
  useEffect(() => {
    if (programCopy === seenCopy.current) return;
    seenCopy.current = programCopy;
    AccessibilityInfo.announceForAccessibility("Copied from the computer");
    flashCopied();
  }, [programCopy, flashCopied]);
  // Copy the screen (a screen reader's action), and on Android a selection: on the clipboard already
  const onCopy = (e: { nativeEvent: { text: string } }) => {
    if (selecting) {
      setSelected(e.nativeEvent.text);
      return;
    }
    AccessibilityInfo.announceForAccessibility("Copied");
    flashCopied();
  };
  const onSelection = (e: { nativeEvent: SelectionInfo }) => {
    const { on, text } = e.nativeEvent;
    setSelecting(on);
    if (!on) {
      setSelected("");
      return;
    }
    if (text !== undefined) setSelected(text);
  };
  const endSelection = useCallback(() => void term.current?.clearSelection(), []);
  const latest = useRef({ selected, hostKey, paneId });
  useEffect(() => {
    latest.current = { selected, hostKey, paneId };
  });
  const copySelection = () => {
    const text = latest.current.selected;
    if (text.trim() === "") return;
    void Clipboard.setStringAsync(text).then(
      () => {
        AccessibilityInfo.announceForAccessibility("Copied");
        flashCopied();
      },
      () => setError("Could not copy."),
    );
    endSelection();
  };
  const toPrompt = () => {
    const { selected: sel, hostKey: h, paneId: p } = latest.current;
    const text = promptText(sel);
    if (text === "") return;
    const draft = fleet.store.peek().drafts[draftKey(h, p)] ?? "";
    fleet.setDraft(h, p, draft === "" || /\s$/.test(draft) ? draft + text : `${draft} ${text}`);
    AccessibilityInfo.announceForAccessibility("Added to the command line");
    endSelection();
  };
  const findSelection = () => {
    const text = findQueryOf(latest.current.selected);
    if (text === "" || !onFind) return;
    endSelection();
    onFind(text);
  };
  // the pane's selection bar: made once per selection, each tap runs the latest render's handler
  const acts = useRef({ copySelection, toPrompt, findSelection });
  useEffect(() => {
    acts.current = { copySelection, toPrompt, findSelection };
  });
  const canFind = !!onFind;
  useEffect(() => {
    onSelecting?.(
      selecting && shown
        ? {
            onCopy: () => acts.current.copySelection(),
            onInsert: operate ? () => acts.current.toPrompt() : undefined,
            onFind: canFind ? () => acts.current.findSelection() : undefined,
            onAll: () => void term.current?.selectAll(),
            onCancel: endSelection,
          }
        : null,
    );
  }, [selecting, shown, operate, canFind, onSelecting, endSelection]);
  useEffect(() => () => onSelecting?.(null), [onSelecting]);
  const menuActions = useMemo<MenuAction[]>(() => ["copy", ...(operate ? (["insert"] as const) : []), ...(canFind ? (["find"] as const) : []), "all"], [operate, canFind]);
  const onMenu = (e: { nativeEvent: { action: MenuAction } }) => {
    const { action } = e.nativeEvent;
    if (action === "copy") copySelection();
    else if (action === "insert") toPrompt();
    else if (action === "find") findSelection();
  };
  // ↓: shown while a finger took the view up from the newest output (iOS tells it)
  const [away, setAway] = useState(false);
  const onFollow = (e: { nativeEvent: { away: boolean } }) => setAway(e.nativeEvent.away);
  const toEnd = () => {
    setAway(false);
    void term.current?.scrollToEnd?.();
  };

  // Fit (feature `fit`, operate): the program sized to the view at the zoomed font, sent once the
  // size settles and again while held, released when the screen closes. Under the keyboard, a
  // docked card or the selection bar the program keeps its size. Shell output wraps to the view by
  // itself, so a computer that sizes the pane at once (no feature `owner`) is asked only while a
  // full-screen program shows; the others keep the size until this phone has one.
  // the view's size as last laid out, and the size the fit counts (`fitArea`): a smaller one
  // measured while something holds the height is taken once that lets go, with no new layout
  const [measured, setMeasured] = useState({ width: 0, height: 0 });
  const [area, setArea] = useState({ width: 0, height: 0 });
  const [keyboardUp, setKeyboardUp] = useState(false);
  useEffect(() => {
    const ios = Platform.OS === "ios";
    const show = Keyboard.addListener(ios ? "keyboardWillShow" : "keyboardDidShow", () => setKeyboardUp(true));
    const hide = Keyboard.addListener("keyboardDidHide", () => setKeyboardUp(false));
    return () => {
      show.remove();
      hide.remove();
    };
  }, []);
  const onArea = (e: LayoutChangeEvent) => {
    const { width, height } = e.nativeEvent.layout;
    // the selection bar's shorter foot makes the view taller for a moment: the program keeps its rows
    if (selecting && width === measured.width) return;
    setMeasured((m) => (m.width === width && m.height === height ? m : { width, height }));
  };
  const holdsHeight = keyboardUp || !!keepHeight || selecting;
  // counted on every render, so a hold that ends (the keyboard told gone) takes the measured size
  const counted = fitArea(area, measured, holdsHeight);
  if (counted !== area) setArea(counted);
  const fitting = !!canFit && operate && online && shown && (!!owners || !!screen?.alt);
  const sizing = sizesView && online && shown;
  const size = fitting || sizing ? fitSize(area.width - PADDING_X * 2, area.height - PADDING * 2, fitFontSize(zoom)) : null;
  // drawn at that size: a screen the phone sizes, never the computer's own (a view-only device)
  const cols = fitting || stream !== paneId ? size?.cols : undefined;
  const rows = size?.rows;
  useEffect(() => {
    if (!fitting || cols === undefined || rows === undefined) return;
    const send = () => void fleet.sendFit(hostKey, paneId, { cols, rows });
    let refresh: ReturnType<typeof setInterval> | undefined;
    const settle = setTimeout(() => {
      send();
      refresh = setInterval(send, FIT_REFRESH_MS);
    }, FIT_DEBOUNCE_MS);
    return () => {
      clearTimeout(settle);
      clearInterval(refresh);
    };
  }, [fitting, cols, rows, hostKey, paneId]);
  // the agent view has the same size, settled alike
  const viewCols = size?.cols;
  useEffect(() => {
    if (!sizing || viewCols === undefined || rows === undefined) return;
    const settle = setTimeout(() => fleet.setViewSize(hostKey, paneId, { cols: viewCols, rows }), FIT_DEBOUNCE_MS);
    return () => clearTimeout(settle);
  }, [sizing, viewCols, rows, hostKey, paneId]);
  const held = fitting && cols !== undefined;
  // Wider than the fit asked: the computer's window is in use and keeps its own width, so the
  // screen shows zoomed out. Said once it lasts WIDE_AFTER_MS (a fit takes a moment to apply).
  const wide = fitting && showsDeskWidth(cols, paneCols);
  useEffect(() => {
    if (!onWide) return;
    if (!wide) {
      onWide(false);
      return;
    }
    const t = setTimeout(() => onWide(true), WIDE_AFTER_MS);
    return () => clearTimeout(t);
  }, [wide, onWide]);
  useEffect(() => () => onWide?.(false), [onWide]);
  useEffect(() => {
    if (!held) return;
    return () => void fleet.sendFit(hostKey, paneId, null);
  }, [held, hostKey, paneId]);

  const zoomRow = (
    <View style={styles.zoomRow}>
      <Pressable
        accessibilityRole="button"
        accessibilityLabel="Smaller text"
        disabled={zoom <= ZOOM_MIN}
        accessibilityState={{ disabled: zoom <= ZOOM_MIN }}
        onPress={() => setZoom(zoomStep(zoom, -1))}
        hitSlop={5}
        style={({ pressed }) => [styles.zoomButton, zoom <= ZOOM_MIN && styles.disabled, pressed && styles.pressed]}
      >
        <Text style={styles.zoomGlyph} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>−</Text>
      </Pressable>
      <Text style={styles.zoomValue} accessibilityLabel={`Zoom ${zoomPercent(zoom)}`} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
        {zoomPercent(zoom)}
      </Text>
      <Pressable
        accessibilityRole="button"
        accessibilityLabel="Larger text"
        disabled={zoom >= ZOOM_MAX}
        accessibilityState={{ disabled: zoom >= ZOOM_MAX }}
        onPress={() => setZoom(zoomStep(zoom, 1))}
        hitSlop={5}
        style={({ pressed }) => [styles.zoomButton, zoom >= ZOOM_MAX && styles.disabled, pressed && styles.pressed]}
      >
        <Text style={styles.zoomGlyph} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>+</Text>
      </Pressable>
    </View>
  );

  const view = (
    <RiftTermView
      ref={term}
      style={styles.fill}
      palette={colors.term}
      zoom={zoom}
      fitCols={cols ?? 0}
      fitFont={cols === undefined ? 0 : FIT_BASE_FONT}
      haptics={s.settings.haptics}
      longLines={s.settings.longLines}
      longLinesAsked={s.settings.longLinesAsked}
      accessibilityLabel={screen?.alt ? "Terminal screen, full-screen program" : "Terminal screen"}
      onScreen={onScreen}
      onTapCell={onTapCell}
      onWheel={onWheel}
      onLink={onLink}
      onCopy={onCopy}
      onZoom={onZoom}
      onSelection={onSelection}
      menuActions={menuActions}
      dark={colors.dark}
      onMenu={onMenu}
      onFollow={onFollow}
      onTabSwipe={onTabSwipe ? (e) => onTabSwipe(e.nativeEvent.dir === 1 ? 1 : -1) : undefined}
      findQuery={findQuery ?? ""}
      onFindResult={onFindResult ? (e) => onFindResult({ count: e.nativeEvent.count, current: e.nativeEvent.current }) : undefined}
    />
  );

  // drawn as the terminal is
  const look = { palette: colors.term, zoom, fitCols: cols ?? 0, fitFont: cols === undefined ? 0 : FIT_BASE_FONT, longLines: s.settings.longLines, longLinesAsked: s.settings.longLinesAsked };
  // the kept picture over it: drawn unseen first, as a terminal starts dark
  const kept = cover ? (
    <View collapsable={false} pointerEvents="none" accessibilityElementsHidden importantForAccessibility="no-hide-descendants" style={[styles.cover, { opacity: cover.ready ? 1 : 0 }]}>
      <RiftTermView ref={coverView} style={styles.fill} {...look} />
    </View>
  ) : null;

  return (
    // never flattened (nor the one under it): a change of these props at the switch would
    // reparent the terminal, whose Android surface then starts over empty
    <View collapsable={false} style={[styles.fill, { backgroundColor: colors.bg }]} pointerEvents={shown ? "auto" : "none"} accessibilityElementsHidden={!shown} importantForAccessibility={shown ? "auto" : "no-hide-descendants"}>
      {/* a touch on the screen puts the key panel and the arrow pad away, and goes on to the screen */}
      <View
        collapsable={false}
        style={styles.fill}
        onLayout={onArea}
        onStartShouldSetResponderCapture={() => {
          tapDismisses.current = keyboardUp || !!panelOpen;
          onTouch?.();
          return false;
        }}
      >
        {/* Always wrapped, whether it takes keys or not: a different parent would mount a new
            terminal view, which starts empty and detached (on the main screen, not the alternate),
            and the pane would fall back to its blocks. Shortcuts mode with no field inside takes
            nothing. */}
        <KeyCaptureView
          ref={capture}
          mode={typing && shown ? "terminal" : "shortcuts"}
          onText={typing && shown ? (e) => typed(e.text) : undefined}
          onKey={typing && shown ? onKey : undefined}
          onPaste={typing && shown ? () => void onPaste() : undefined}
          style={styles.fill}
        >
          {view}
        </KeyCaptureView>
        {kept}
        {shown && (zoomShown || readerOn) && !selecting ? zoomRow : null}
        {shown && away && !selecting ? (
          <Pressable
            accessibilityRole="button"
            accessibilityLabel="Newest output"
            accessibilityHint="Scrolls to the end of the output"
            onPress={toEnd}
            style={({ pressed }) => [styles.toEnd, pressed && styles.pressed]}
          >
            <Icon name="toEnd" size={20} color={colors.textBright} />
          </Pressable>
        ) : null}
        {shown && !selecting && copied ? (
          // the PaneCopied board: the toast, under the header
          <View style={styles.copiedBar} pointerEvents="none">
            <Toast text="Copied" icon="check" />
          </View>
        ) : null}
      </View>
      {!shown ? null : (
        <>
          {atPrompt && typing ? <WarningText style={styles.bareError}>This pane is at its prompt: typed text goes to programs only.</WarningText> : null}
          {error ? <ErrorText style={styles.bareError}>{error}</ErrorText> : null}
        </>
      )}
    </View>
  );
}

const useStyles = makeStyles((colors) => ({
  fill: { flex: 1 },
  cover: { position: "absolute", left: 0, right: 0, top: 0, bottom: 0 },
  // − the size +, on the menus' ground at the top right
  zoomRow: { position: "absolute", top: 8, right: 12, flexDirection: "row", alignItems: "center", gap: 4, padding: 4, borderRadius: radius.control, borderWidth: 1, borderColor: colors.hairline, backgroundColor: colors.sheet, elevation: 8 },
  zoomButton: { width: 36, height: 36, borderRadius: radius.small, backgroundColor: colors.surface, alignItems: "center", justifyContent: "center" },
  zoomGlyph: { ...font.label, color: colors.textBright },
  zoomValue: { ...font.mono, color: colors.textBright, width: 48, textAlign: "center" },
  // the toast (R11): 12 pt over the command line, which sits right under the terminal
  copiedBar: { position: "absolute", bottom: 12, left: 0, right: 0, alignItems: "center" },
  // ↓ (newest output)
  toEnd: {
    position: "absolute",
    right: 12,
    bottom: 12,
    width: TOUCH,
    height: TOUCH,
    borderRadius: radius.control,
    borderWidth: 1,
    borderColor: colors.hairline,
    alignItems: "center",
    justifyContent: "center",
    backgroundColor: colors.sheet,
  },
  // a note over the command line, 20 pt in
  bareError: { paddingHorizontal: 20, paddingVertical: 8 },
  disabled: { opacity: 0.45 },
  pressed: { opacity: 0.7 },
}));
