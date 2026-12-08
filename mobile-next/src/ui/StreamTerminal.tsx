import * as Clipboard from "expo-clipboard";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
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
import { clipboardFiles, KeyCaptureView, type KeyCaptureHandle, type KeyEvent } from "../../modules/rift-keys";
import { RiftTermView, type RiftTermViewRef, type ScreenInfo, type TapCell } from "../../modules/rift-term";
import { showsDeskWidth } from "@/deskWide";
import { draftKey } from "@/fleet";
import { SCREEN_MAX_BYTES, SCREEN_SAVE_EVERY_MS, type StoredScreen } from "@/lastScreen";
import { applySticky, keyEventToAction, stickyKey, terminalInput, textToActions, type InputAction, type InputBatcher } from "@/keyboard";
import { openLink as openTappedLink } from "@/links";
import { SubmitAuthHold, keysReason } from "@/lock";
import {
  FIT_BASE_FONT,
  FIT_DEBOUNCE_MS,
  FIT_REFRESH_MS,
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
import { notTracking, tapAction } from "@/terminal";
import { anyHeld, heldMods, spendMods, type Mods } from "@/controlKeys";
import { ErrorText, WarningText } from "./Notice";
import { Toast } from "./useToast";
import { SelectionBar } from "./SelectionBar";
import { CONTROL_FONT_SCALE, mono, ui, makeStyles, useColors } from "./theme";
import { useActionScope } from "./useActionScope";
import { useFlash } from "./useFlash";
import { lastScreens } from "./useLastScreen";

/** The rows' inset the fit leaves (the core draws the cells inside a padding of about this). */
const PADDING = 8;
const PADDING_X = 10;
/** How long the pane must show wider than its fit before the header says the computer is in use. */
export const WIDE_AFTER_MS = 1500;

/** How long the zoom controls stay after a pinch. */
const ZOOM_SHOWN_MS = 2500;
/** Attaching before the native view is mounted fails: tried again this often, this many times. */
const ATTACH_RETRY_MS = 100;
const ATTACH_TRIES = 50;

/**
 * The followed pane's terminal: the Rust core draws the pane's byte stream (feature `stream`) in
 * a native view, scrolls its history at the display's rate, selects (a hold, the handles), opens
 * links and zooms (pinch, double tap). Mounted while the pane is followed, `shown` or not: hidden
 * under the blocks it still tells the pane what shows (`onScreen`: a full-screen program or not).
 *
 * Shown, on an operate device it takes typing for a program with its own keys (`ownKeys`: a tap
 * brings the keyboard; keyboard.ts, as `text` and `keys`, with the key row's latched modifiers
 * `mods`), paste into the pane's message box, mouse taps for a program that tracks the mouse, the
 * wheel for a program at its own size, and (feature `fit`) asks the computer to size the program
 * to the view. The key row and the command line are under it (the PaneProgram board). A key
 * that submits a line asks for authentication like Run (lock.ts).
 */
export function StreamTerminal({
  hostKey,
  paneId,
  shown,
  operate,
  canType,
  online,
  running,
  ownKeys,
  canFit,
  canScroll,
  canUpload,
  canUploadFiles,
  canPaste,
  canMouse,
  keepHeight,
  covered,
  onBar,
  onWide,
  tapKeys = false,
  mods,
  onMods,
  editing,
  onEditing,
  stored,
}: {
  /** The pane's last screen kept on the phone: painted first, until the computer's own comes (the UxReconnect board). */
  stored?: StoredScreen | null;
  hostKey: string;
  paneId: number;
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
  /** The selection bar while text is selected, else null (over the pane's controls). */
  onBar?: (bar: ReactNode | null) => void;
  /** The pane shows wider than the fit asked (the computer's window is in use, so it keeps its own width), or not. */
  onWide?: (wide: boolean) => void;
  /** On its side, no key row under the screen (the PaneLandscape board): a tap a program does not take as a click brings the keyboard. */
  tapKeys?: boolean;
  /** The key row's latched modifiers (the key row's): the next key or letter typed here takes them. */
  mods: Mods;
  onMods: (mods: Mods) => void;
  /** The key row is in edit mode (a hold on it; Done or a tap on the terminal ends it). */
  editing: boolean;
  onEditing: (on: boolean) => void;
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
  const [error, setError] = useState<string | null>(null);
  const [atPrompt, setAtPrompt] = useState(false);
  const [hold] = useState(() => new SubmitAuthHold());
  const live = useRef({ settings: s.settings, online, running, hostKey, paneId });
  useEffect(() => {
    live.current = { settings: s.settings, online, running, hostKey, paneId };
  });

  // The pane's bytes go into this view: again once connected (a no-op for the same view), and
  // the view leaves with the page.
  useEffect(() => {
    if (!online) return;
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
      void fleet.attachTerminal(hostKey, paneId, tag).then((ok) => {
        if (!ok) retry();
      });
    };
    attach(0);
    return () => {
      gone = true;
      if (timer) clearTimeout(timer);
    };
  }, [online, hostKey, paneId]);
  useEffect(() => () => void fleet.detachTerminal(hostKey, paneId), [hostKey, paneId]);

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
      setPaneCols(e.nativeEvent.cols ?? 0);
      setScreen((cur) => (cur && cur.alt === info.alt && cur.wheel === info.wheel ? cur : info));
      fleet.setScreen(hostKey, paneId, info);
      // the computer's screen changed (a stored one sends no event): kept on the phone soon
      if (live.current.online) keepSoon();
    },
    [hostKey, paneId, keepSoon],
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
    const a = await readClipboard(Clipboard, clipboardFiles, rules);
    if (current()) deliver(a);
  };
  const typing = operate && canType && ownKeys;

  // A tap: a click for a program that tracks the mouse (at its own size), else the keyboard.
  const onTapCell = (e: { nativeEvent: TapCell }) => {
    const t = e.nativeEvent;
    const own = tapAction(t);
    // with no key row to open it, a click the program refuses opens the keyboard
    const action = tapKeys && own === "click" ? "click-or-keyboard" : own;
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
  };
  // A program at its own size scrolls itself: the view's drags arrive as wheel steps.
  const onWheel = (e: { nativeEvent: { lines: number } }) => {
    if (!canScroll) return;
    void fleet.sendScroll(hostKey, paneId, e.nativeEvent.lines).then((r) => {
      if (!r.ok && r.code !== "rate") setError(r.message);
    });
  };
  const onLink = (e: { nativeEvent: { url: string } }) => openTappedLink(e.nativeEvent.url);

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

  // Selection: the core selects and copies (a hold, the handles); the bar says what was copied and
  // grows it (Word, Line, All), puts it in the command line, or ends it.
  const [selecting, setSelecting] = useState(false);
  const [selected, setSelected] = useState("");
  const [copied, flashCopied] = useFlash();
  const onCopy = (e: { nativeEvent: { text: string } }) => {
    setSelected(e.nativeEvent.text);
    AccessibilityInfo.announceForAccessibility("Copied");
    if (!selecting) {
      // Copy the screen: no selection to show, only that it went
      flashCopied();
    }
  };
  const onSelection = (e: { nativeEvent: { on: boolean } }) => {
    setSelecting(e.nativeEvent.on);
    if (!e.nativeEvent.on) setSelected("");
  };
  const endSelection = useCallback(() => void term.current?.clearSelection(), []);
  const latest = useRef({ selected, hostKey, paneId });
  useEffect(() => {
    latest.current = { selected, hostKey, paneId };
  });
  const toPrompt = useCallback(() => {
    const { selected: sel, hostKey: h, paneId: p } = latest.current;
    const text = promptText(sel);
    if (text === "") return;
    const draft = fleet.store.peek().drafts[draftKey(h, p)] ?? "";
    fleet.setDraft(h, p, draft === "" || /\s$/.test(draft) ? draft + text : `${draft} ${text}`);
    AccessibilityInfo.announceForAccessibility("Added to the command line");
    endSelection();
  }, [endSelection]);
  // the message box is always under the screen (the UxTui board)
  const prompts = operate;
  const selectionBar = useMemo(
    () =>
      selecting && shown ? (
        <SelectionBar
          selected={selected}
          copied={selected !== ""}
          of="screen"
          note="Screen held"
          onWord={() => void term.current?.widen("word")}
          onLine={() => void term.current?.widen("line")}
          onAll={() => void term.current?.selectAll()}
          onPrompt={prompts ? toPrompt : undefined}
          promptOff="This device cannot type here."
          onCancel={endSelection}
        />
      ) : null,
    [selecting, shown, selected, prompts, toPrompt, endSelection],
  );
  useEffect(() => {
    onBar?.(selectionBar);
  }, [selectionBar, onBar]);
  useEffect(() => () => onBar?.(null), [onBar]);

  // Fit (feature `fit`, operate): the program sized to the view at the zoomed font, sent once the
  // size settles and again while held, released when the screen closes. Under the keyboard, a
  // docked card or the selection bar the program keeps its size.
  const [area, setArea] = useState({ width: 0, height: 0 });
  const keyboardUp = useRef(false);
  useEffect(() => {
    const ios = Platform.OS === "ios";
    const show = Keyboard.addListener(ios ? "keyboardWillShow" : "keyboardDidShow", () => {
      keyboardUp.current = true;
    });
    const hide = Keyboard.addListener("keyboardDidHide", () => {
      keyboardUp.current = false;
    });
    return () => {
      show.remove();
      hide.remove();
    };
  }, []);
  const onArea = (e: LayoutChangeEvent) => {
    const { width, height } = e.nativeEvent.layout;
    setArea((a) => (a.width === width && (height >= a.height || !(keyboardUp.current || keepHeight || selecting)) ? { width, height } : a.width !== width ? { width, height } : a));
  };
  const fitting = !!canFit && operate && online && shown;
  const size = fitting ? fitSize(area.width - PADDING_X * 2, area.height - PADDING * 2, fitFontSize(zoom)) : null;
  const cols = size?.cols;
  const rows = size?.rows;
  useEffect(() => {
    if (cols === undefined || rows === undefined) return;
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
  }, [cols, rows, hostKey, paneId]);
  const held = cols !== undefined;
  // Wider than the fit asked: the computer's window is in use and keeps its own width, so the
  // screen shows zoomed out. Said once it lasts WIDE_AFTER_MS (a fit takes a moment to apply).
  const wide = showsDeskWidth(cols, paneCols);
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
      accessibilityLabel={screen?.alt ? "Terminal screen, full-screen program" : "Terminal screen"}
      onScreen={onScreen}
      onTapCell={onTapCell}
      onWheel={onWheel}
      onLink={onLink}
      onCopy={onCopy}
      onZoom={onZoom}
      onSelection={onSelection}
    />
  );

  return (
    // never flattened (nor the one under it): a change of these props at the switch would
    // reparent the terminal, whose Android surface then starts over empty
    <View collapsable={false} style={[styles.fill, { backgroundColor: colors.bg }]} pointerEvents={shown ? "auto" : "none"} accessibilityElementsHidden={!shown} importantForAccessibility={shown ? "auto" : "no-hide-descendants"}>
      {/* a touch on the screen ends the key row's edit mode, and goes on to the screen */}
      <View
        collapsable={false}
        style={styles.fill}
        onLayout={onArea}
        onStartShouldSetResponderCapture={() => {
          if (editing) onEditing(false);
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
        {shown && (zoomShown || readerOn) && !selecting ? zoomRow : null}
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
  // the PaneZoom board: − the size + on the raised ground, 4 pt in and apart, radius 10, 16 pt from
  // the right; − and + small buttons (34 pt), the size in mono 13, 48 pt wide
  zoomRow: { position: "absolute", top: 6, right: 16, flexDirection: "row", alignItems: "center", gap: 4, padding: 4, borderRadius: 10, backgroundColor: colors.raised, borderWidth: 1, borderColor: colors.borderStrong, elevation: 8 },
  zoomButton: { width: 34, height: 34, borderRadius: 8, borderWidth: 1, borderColor: colors.hairline, backgroundColor: colors.surface, alignItems: "center", justifyContent: "center" },
  zoomGlyph: { fontFamily: ui(500), color: colors.textBright, fontSize: 13.5 },
  zoomValue: { fontFamily: mono, color: colors.textBright, fontSize: 13, width: 48, textAlign: "center" },
  copiedBar: { position: "absolute", top: 14, left: 0, right: 0, alignItems: "center" },
  // a note over the command line (the PaneAtPrompt board): 20 pt in, 6 under
  bareError: { paddingHorizontal: 20, paddingBottom: 6 },
  disabled: { opacity: 0.45 },
  pressed: { opacity: 0.7 },
}));
