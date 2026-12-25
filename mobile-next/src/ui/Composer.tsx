import { useActionScope } from "@/ui/useActionScope";
import { useRouter } from "expo-router";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useCallback, useEffect, useRef, useState } from "react";
import { Directions, GestureDetector, useFlingGesture } from "react-native-gesture-handler";
import { rowCharTarget } from "./rowKeys";
import {
  AccessibilityInfo,
  Keyboard,
  Platform,
  Pressable,
  Text,
  TextInput,
  useWindowDimensions,
  View,
  type HostInstance,
  type TextInputInstance,
} from "react-native";
import { phoneClipboard } from "@/phoneClipboard";
import { clipboardFiles, dismissKeyboard, KeyCaptureView, useHardwareKeyboard, type KeyEvent } from "../../modules/rift-keys";
import { commandProblem, utf8Length, type CompleteMsg, type Waiting } from "@/protocol/types";
import type { MessageWay } from "@/agentView";
import { draftKey, type ActionResult } from "@/fleet";
import { applySticky, keyEventToAction, letterAction, PANE_SHORTCUTS_HINT, splitText, stickyKey } from "@/keyboard";
import { keysNeedAuth, keysReason } from "@/lock";
import { authenticate, fleet, useApp } from "@/runtime";
import { AT_PROMPT } from "@/upload";
import { cursorOutOfToken, draftParts, insertedBy, pastesAsToken, spokenLabel, staleField } from "@/draftTokens";
import { ATTACH_GAP_MS, isImageItem, outbox, outHead, outParts, UPLOAD_GAP_MS, waitForImage, pending, PENDING_FULL, plainDraft, readClipboard, sendParts, type AttachRules, type Attached } from "@/pending";
import { completionRows, NO_COMPLETIONS, NO_COMPLETIONS_PROGRAM, returnTakes, suggesting } from "@/chips";
import { answerLabel, backStep, boxImages, commandNote, fieldKey, fitName, fitPlaceholder, isOneLineRefusal, MAX_FIELD_PASTE_BYTES, messageLines, messagePlaceholder, queuePlaceholder, partSend, programSend, typedChoice } from "@/paneView";
import { anyHeld, heldMods, keyRowShown, shownMods, spendMods, type KeySetName, type Mods } from "@/controlKeys";
import { answerAsk } from "./answerAsk";
import { AttachMenu, attachFrom, type AttachRoute } from "./AttachMenu";
import { CloseX } from "./CloseX";
import { ControlRow, KEY_GAP, KEY_H } from "./ControlRow";
import { KeyPanel, panelHeight } from "./KeyPanel";
import { holds, startHolds } from "./holdsRunner";
import { outboxDeps, startOutbox, useOutbox } from "./outboxRunner";
import { usePending } from "./usePending";
import { insertedChar, plainPunctuation } from "./format";
import { Icon } from "./Icon";
import { ErrorText, Note } from "./Notice";
import { WorkingRing } from "./StatusMark";
import { useOpenShell } from "./useOpenShell";
import { useSlow } from "./useSlow";
import { CONTROL_FONT_SCALE, font, radius, TOUCH, makeStyles, useColors } from "./theme";

/** The keyboard's height as last seen (its home indicator's room included): the key panel takes it. */
const keyboardSeen = { height: 0 };
/**
 * The key panel's own height, its home indicator's room left out: its tabs, four lines of keys and
 * its foot (KeyPanel.tsx). It takes the keyboard's height where that is more, so nothing above it
 * moves.
 */
const PANEL_HEIGHT = TOUCH + 4 + 4 * KEY_H + 3 * KEY_GAP + 8 + KEY_H;

/** Completions over the command line: a few, the output above keeps its room. */
const MAX_SUGGESTIONS = 3;
type Field = TextInputInstance;
/** How long after a correction the field may still report a key made from its old text (a held Backspace). */
const STALE_FIELD_MS = 400;
const clock = () => Date.now();
/** How long a cursor the draft set holds against what the field reports. */
const PLACE_HOLD_MS = 150;
/** Wait this long after typing stops before asking the computer for completions. */
const COMPLETE_DELAY_MS = 200;
/** A send answered sooner than this shows no ring: it would only flicker. */
const SEND_RING_MS = 150;

/**
 * The pane's command line (operate permission only), top to bottom: the completions (the
 * desktop's, feature `complete`, and this pane's history), the first marked: the phone keyboard's
 * Return takes it at a prompt; then one line: + (AttachMenu.tsx: photo, camera, file, paste) and
 * the field with Send at its end, in the accent only with something to send, ■ stop (^C) in a
 * working Claude tab with nothing typed; then the key row (ControlRow.tsx: the arrow key, the pane's key
 * set `keySet`, fn), under the field so the field stays in sight above it while the keyboard is up.
 * The row always shows over the keyboard, and with the keyboard closed while Settings' "Key row
 * with the keyboard closed" is on (controlKeys.ts `keyRowShown`); fn puts the key panel
 * (KeyPanel.tsx) in the keyboard's place under the row (`panel`, the pane's), and takes it away
 * again; its ABC brings the keyboard back. It hides while a hardware keyboard is connected (the pane's ⌘ shortcuts are
 * said there instead). A held key opens the Keys page. Send runs; through the Confirm sheet only
 * with Settings › Ask before running on. While a program runs (`running`) the field says who it
 * types to; Send sends the
 * line as text, then Return as a key (feature `text`), with no Confirm sheet. The phone keyboard's Return is a new line; only Run or Send sends. A hardware
 * keyboard's Return sends and Shift+Return is a new line; its ctrl/alt combinations, Escape, Tab and F-keys in the field go to the pane as keys.
 * A program with its own keys (`keystrokes`: vim, htop) is typed into instead: Send types the words
 * in with no Return after them; any Return (the phone keyboard's, the row's ↵, a hardware one) types
 * them in and then Return. A key-row character (":", "q") goes straight to such a program while
 * the field is empty (rowKeys.ts), into the field otherwise. A flick down on the line hides the keyboard.
 * What Attach or Paste brings waits in the field: an image, a file or a long text is a token at the cursor
 * (draftTokens.ts), typed around, and Send sends the draft in order. While the host is not connected (`online` false) nothing can be sent; the draft stays editable.
 */
export function Composer({
  hostKey,
  paneId,
  running,
  program,
  online,
  complete,
  recent,
  label,
  canType,
  canUpload = false,
  canUploadFiles = false,
  canPaste = false,
  agent = false,
  view = null,
  ask = null,
  onSay,
  waiting = false,
  keystrokes = false,
  keySet,
  hint,
  mods: sticky,
  onMods: setSticky,
  panel,
  onPanel,
  working = false,
  waitingFor = "your computer",
  keysOnly = false,
  headerHeight,
  fieldHidden = false,
  onScreenKeyboard,
}: {
  hostKey: string;
  paneId: number;
  running: string | null;
  /** The running program's name ("claude"), for the field's placeholder. */
  program: string;
  online: boolean;
  /** The computer completes command lines (feature `complete`). */
  complete: boolean;
  /** The pane's recent commands, newest first (suggestions without `complete`). */
  recent: string[];
  /** The pane's title, for the field's label ("Command for rift · pane 1"). */
  label: string;
  /** The computer takes typed text (feature `text`): the row's Paste works. */
  canType: boolean;
  /** The computer takes pasted images (feature `upload`): Paste and Attach put the image in the draft. */
  canUpload?: boolean;
  /** The computer takes pasted files (feature `upload_files`). */
  canUploadFiles?: boolean;
  /** The computer takes several lines as one paste (feature `paste`). */
  canPaste?: boolean;
  /** The pane runs a coding agent: ctrl+j starts a new line there and submits nothing. */
  agent?: boolean;
  /** What the pane shows of its agent (feature `views`): in a `program` the words go into the view. */
  view?: "feed" | "program" | null;
  /** The menu that waits over the box (the question card's): its number or its words sent from here answer it. */
  ask?: Waiting | null;
  /** A toast ("Sent: Yes"). */
  onSay?: (text: string) => void;
  /** The computer is not connected (PaneLoading board): the field is off and says it waits. */
  waiting?: boolean;
  /** A program with its own keys (vim, htop): Send types the words in, a Return adds Return. */
  keystrokes?: boolean;
  /** The key row's set: what the pane runs (controlKeys.ts `keySetFor`). */
  keySet: KeySetName;
  /** The field's words when nothing else is said there ("Or type an answer" under a question card, "Type to the program" under a full-screen one). */
  hint?: string;
  /** The key row's latched modifiers, the pane's (its screen's typing takes them too). */
  mods: Mods;
  onMods: (mods: Mods) => void;
  /** The key panel (fn) stands in the keyboard's place. The pane's, so its top bar folds too. */
  panel: boolean;
  onPanel: (on: boolean) => void;
  /** A coding agent works in the pane: with nothing typed, Send is ■ stop (^C; the Stitch Claude working render). */
  working?: boolean;
  /** Who the field waits for while `waiting` ("Waiting for MacBook Pro", Top bar · Offline). */
  waitingFor?: string;
  /** On its side under a full-screen program (the PaneLandscapeKb board): while the screen holds the
   * keyboard, only the key row shows over it; the message box comes back when it is tapped into. */
  keysOnly?: boolean;
  /** The page's header with the status bar's band over it: the key panel stays under both. */
  headerHeight: number;
  /** A program with its own keys (htop, vim; the Stitch htop render): no message box, the program's
   * screen reaches the key row; a tap on the screen brings the keyboard, typing straight into it. */
  fieldHidden?: boolean;
  /** With the field hidden: the keyboard for the screen (the program's own keys), the panel's ABC. */
  onScreenKeyboard?: () => void;
}) {
  const colors = useColors();
  const styles = useStyles();
  const router = useRouter();
  // the home indicator's room under the key panel
  const bottomInset = useSafeAreaInsets().bottom;
  const s = useApp();
  const { width: windowWidth, height: windowHeight, fontScale } = useWindowDimensions();
  // the field's text at the system's size, up to CONTROL_FONT_SCALE (it sits beside buttons that
  // never scale): its one empty line, its five lines and the placeholder that fits follow it
  const textScale = Math.min(Math.max(fontScale, 1), CONTROL_FONT_SCALE);
  const fitWidth = windowWidth / textScale;
  // (one line over the key panel on its side: the panel leaves no room for more)
  const lines = { maxHeight: 20 + Math.ceil((panel && windowWidth > windowHeight ? 1 : 5) * 22 * textScale) };
  const oneLine = { height: Math.max(TOUCH - 2, 20 + Math.ceil(22 * textScale)) };
  const scope = useActionScope(`${hostKey}:${paneId}`);
  const pk = draftKey(hostKey, paneId);
  const draft = s.drafts[pk] ?? "";
  const queued = usePending(pk);
  // a hardware keyboard has its own keys: the row hides (the UxHardware board)
  const hardware = useHardwareKeyboard();
  const [error, setError] = useState<string | null>(null);
  // Return was pressed while not connected
  const [offlineTried, setOfflineTried] = useState(false);
  // why the last send stopped, from whichever screen sent it, until the next edit or send
  const shownError =
    error ?? (queued.failure || null) ?? (offlineTried && !online ? running !== null ? "Not connected. The message stays here; Send sends it once the computer is back." : "Not connected. The command stays here; Run runs it once the computer is back." : null);
  // a command on its way: a ref, not state, so a second Return before the re-render sends nothing
  const sending = useRef(false);
  // the same for the eye: Send's arrow turns into the ring until the computer has it all
  const [busy, setBusy] = useState(false);
  const holdSend = (on: boolean) => {
    sending.current = on;
    setBusy(on);
  };
  const spinning = useSlow(busy || queued.walking, SEND_RING_MS);
  const [completed, setCompleted] = useState<{ draft: string; msg: CompleteMsg } | null>(null);
  // the row leads with Hide keyboard while the keyboard is up
  const [keyboardUp, setKeyboardUp] = useState(false);
  // over the keyboard and over the panel (controlKeys.ts `keyRowShown`)
  const rowShown = keyRowShown({ keyboard: keyboardUp, closedRow: s.settings.keyRowClosed, panel });
  // the panel as last drawn, for the keyboard's listener: the keyboard coming up puts it away
  const panelNow = useRef(panel);
  useEffect(() => {
    panelNow.current = panel;
  });
  const [seenHeight, setSeenHeight] = useState(keyboardSeen.height || 0);
  // the message box and the key row over the key panel, measured once it is there
  const [abovePanel, setAbovePanel] = useState(TOUCH + 16 + KEY_H + 8);
  const flickDown = useFlingGesture({ runOnJS: true, direction: Directions.DOWN, onDeactivate: (e) => !e.canceled && dismissKeyboard() });
  // the field has focus: suggestions show only then
  const [focused, setFocused] = useState(false);
  // on its side with the screen holding the keyboard: the key row alone (the PaneLandscapeKb board)
  const bareKeys = keysOnly && keyboardUp && !focused && !hardware;
  // on its side with the keyboard down: the screen takes it all, a tap on it brings the keys back (the PaneLandscape board)
  const screenOnly = keysOnly && !keyboardUp && !focused && !hardware && !panel;
  // a modifier that no key shows is not held
  const rowIds = s.settings.keySets[keySet];
  useEffect(() => {
    const seen = panel ? sticky : shownMods(sticky, rowIds);
    if (seen !== sticky) setSticky(seen);
  }, [panel, sticky, rowIds, setSticky]);
  const onPanelRef = useRef(onPanel);
  useEffect(() => {
    onPanelRef.current = onPanel;
  });
  useEffect(() => {
    const ios = Platform.OS === "ios";
    const show = Keyboard.addListener(ios ? "keyboardWillShow" : "keyboardDidShow", (e) => {
      setKeyboardUp(true);
      if (e.endCoordinates.height > 0) {
        keyboardSeen.height = e.endCoordinates.height;
        setSeenHeight(e.endCoordinates.height);
      }
      // the field tapped into with the panel up: the keyboard takes its place back
      if (panelNow.current) onPanelRef.current(false);
    });
    const hide = Keyboard.addListener(ios ? "keyboardWillHide" : "keyboardDidHide", () => setKeyboardUp(false));
    return () => {
      show.remove();
      hide.remove();
    };
  }, []);

  // the desktop's completions for the draft, then the pane's history
  const recentKey = recent.join("\n");
  useEffect(() => {
    if (!complete || !online || agent) return;
    let live = true;
    const t = setTimeout(() => {
      void fleet.complete(hostKey, paneId, draft).then((r) => {
        if (!live || !r.ok) return;
        setCompleted({ draft, msg: r.msg });
      });
    }, COMPLETE_DELAY_MS);
    return () => {
      live = false;
      clearTimeout(t);
    };
  }, [complete, online, agent, hostKey, paneId, draft, recentKey]);

  const sendKeys = async (k: string[]) => {
    const current = scope.capture();
    setError(null);
    // A key that submits the line runs a command like Run: it asks the same way (lock.ts).
    if (keysNeedAuth(k, s.settings, agent)) {
      const auth = await authenticate(keysReason(k));
      if (!current()) return;
      if (!auth.ok) {
        if (auth.message !== "Cancelled.") setError(auth.message);
        return;
      }
    }
    const r = await fleet.sendKeys(hostKey, paneId, k);
    if (current() && !r.ok) setError(r.message);
  };
  // a key row character typed straight into a program with its own keys (ui/rowKeys.ts)
  const sendText = async (text: string) => {
    const current = scope.capture();
    setError(null);
    const r = await fleet.sendText(hostKey, paneId, text);
    if (current() && !r.ok) setError(running === null && r.code === "busy" && !r.unanswered ? "This pane is at its prompt: typed text goes to programs only." : r.message);
  };

  // what the field held when a token's deletion last corrected it, until it shows the correction
  const corrected = useRef<{ typed: string; to: string; at: number; cursor?: number } | null>(null);
  const onChange = (typed: string) => {
    const text = plainPunctuation(typed);
    // at a prompt the phone keyboard's Return takes the first completion (marked): a command is one line
    const taken = running === null && !anyHeld(sticky) ? returnTakes(draft, text, rows[0]?.text) : null;
    if (taken !== null) {
      setError(null);
      fleet.setDraft(hostKey, paneId, taken);
      moveCursor(taken.length);
      return;
    }
    if (anyHeld(sticky)) {
      setSticky(spendMods(sticky));
      const ch = insertedChar(draft, text);
      const key = ch ? stickyKey(ch, heldMods(sticky)) : null;
      if (key) {
        void sendKeys([key]);
        return; // the character is a key, not text
      }
    }
    setError(null);
    pending.takeFailure(pk);
    // the send in progress owns the draft, what went leaving it as it goes: only words added after it stay
    if (pending.view(pk).walking) {
      if (text.startsWith(liveDraft())) fleet.setDraft(hostKey, paneId, text);
      return;
    }
    // a key that came before the field took the last correction: it goes, the field takes the draft again
    const fixed = corrected.current;
    if (fixed && clock() - fixed.at < STALE_FIELD_MS && staleField(fixed.typed, fixed.to, text)) {
      // a letter made from the old text is still the user's: it goes in where the correction left the cursor
      const at = fixed.cursor ?? fixed.to.length;
      const late = text.length > fixed.typed.length ? insertedBy(fixed.typed, text).added : "";
      const to = fixed.to.slice(0, at) + late + fixed.to.slice(at);
      if (late !== "") {
        fleet.setDraft(hostKey, paneId, pending.edit(pk, to).text);
        corrected.current = { typed: text, to, at: fixed.at, cursor: at + late.length };
      }
      // and the cursor: the stale key moved it (typing went in before the space a token left)
      moveCursor(at + late.length);
      return;
    }
    // a long paste through the field itself (the phone's Paste menu, a hardware ⌘V) is a token like any other
    if (running !== null) {
      const now = liveDraft();
      const { from, to, added } = insertedBy(now, text);
      // iOS's smart insert pads a paste with a space at each end the clipboard never held
      const pasted = (Platform.OS === "ios" ? added.replace(/^ | $/g, "") : added).replace(/\r?\n$/, "");
      if (pastesAsToken(pasted, utf8Length(pasted), MAX_FIELD_PASTE_BYTES)) {
        const r = pending.edit(pk, now.slice(0, from) + now.slice(to));
        fleet.setDraft(hostKey, paneId, r.text);
        moveCursor(r.cursor ?? from);
        return pasteText(pasted);
      }
    }
    const r = pending.edit(pk, text);
    corrected.current = r.text !== text ? { typed: text, to: r.text, at: clock(), cursor: r.cursor } : null;
    fleet.setDraft(hostKey, paneId, r.text);
    if (r.cursor !== undefined) moveCursor(r.cursor);
  };

  const onOpen = useOpenShell(hostKey, paneId, setError);

  // Where the next pasted text or new line goes; `place` moves the field's cursor after one.
  const cursor = useRef<{ start: number; end: number } | null>(null);
  const [place, setPlace] = useState<{ start: number; end: number } | undefined>(undefined);
  // the field has had its moment to take `place`: from here the user's own cursor rules
  useEffect(() => {
    if (!place) return;
    const t = setTimeout(() => setPlace(undefined), PLACE_HOLD_MS);
    return () => clearTimeout(t);
  }, [place]);
  // the same as a ref: the field's report can come before the render that would show `place` to it
  const placing = useRef<{ start: number; end: number; until: number } | null>(null);
  const moveCursor = (at: number) => {
    cursor.current = { start: at, end: at };
    placing.current = { start: at, end: at, until: clock() + PLACE_HOLD_MS };
    setPlace({ start: at, end: at });
  };
  // The computer pastes an image or a file into the pane itself, never into a `program` view: the words
  // and the Return go there with it.
  const own: [] | [true] = view === "program" && queued.items.some((i) => i.kind !== "text") ? [true] : [];
  // the draft as it is now: a render's value lags a change made in the same tick
  const liveDraft = () => fleet.store.peek().drafts[pk] ?? "";
  const cursorIn = (text: string) => cursor.current ?? { start: text.length, end: text.length };
  const insert = (text: string) => {
    if (pending.view(pk).walking) return;
    // the draft may have changed under the cursor (sent, a completion taken)
    const now = liveDraft();
    const r = pending.insert(pk, now, cursorIn(now), text);
    fleet.setDraft(hostKey, paneId, r.text);
    moveCursor(r.cursor!);
  };

  const onRowKey = (id: string) => {
    // Shift+Return is a new line: ctrl+j reaches every agent, where Return with shift can submit
    const key = id === "shift+enter" ? "ctrl+j" : applySticky(id, heldMods(sticky));
    setSticky(spendMods(sticky));
    // only the send or run button sends: with text in the field Return goes on writing it, and
    // with an empty field it is the program's Return
    // (only new lines from the phone keyboard's Return count as nothing typed: ↵ still confirms a menu)
    const typed = draft.trim() !== "";
    // a program with its own keys: the words go in, then its Return
    if (typed && keystrokes && key === "enter") return void run(true);
    if (typed && (key === "enter" || key === "shift+enter")) return insert("\n");
    if (typed && running !== null && key === "ctrl+j") return insert("\n");
    void sendKeys([key]);
  };
  // a character key (| ~ - / @): into the field at the cursor; with a modifier held, that key
  const onRowChar = (ch: string) => {
    if (anyHeld(sticky)) {
      const key = stickyKey(ch, heldMods(sticky));
      setSticky(spendMods(sticky));
      if (key) return void sendKeys([key]);
    }
    if (rowCharTarget({ keystrokes, running: running !== null, draft }) === "program") return void sendText(ch);
    insert(ch);
  };
  // the panel's Letters: straight to the program in the order of the taps, whatever the box holds
  const onLetter = (ch: string) => {
    const a = letterAction(ch, heldMods(sticky));
    if (anyHeld(sticky)) setSticky(spendMods(sticky));
    void ("keys" in a ? sendKeys(a.keys) : sendText(a.text));
  };
  // that page's delete and return, the same way
  const onDirect = (id: string) => {
    const key = applySticky(id, heldMods(sticky));
    if (anyHeld(sticky)) setSticky(spendMods(sticky));
    // Shift+Return is a new line, as in `onRowKey`
    void sendKeys([key === "shift+enter" ? "ctrl+j" : key]);
  };
  // fn: the panel in the keyboard's place, and away again; its ABC brings the keyboard back
  // (no message box under a program with its own keys: the screen takes the keyboard, `onScreenKeyboard`)
  const showKeyboard = () => {
    onPanel(false);
    if (fieldHidden) onScreenKeyboard?.();
    else input.current?.focus();
  };
  const togglePanel = () => {
    if (panel) return onPanel(false);
    dismissKeyboard();
    onPanel(true);
  };
  // a hold on a key, or the panel's Edit row: the Keys page for this pane's set
  const editRow = () => {
    dismissKeyboard();
    router.push({ pathname: "/control-keys", params: { set: keySet } });
  };
  // the panel's delete, as the keyboard's: the character before the cursor (a selection: all of it);
  // with nothing typed, Backspace to the program or the shell's line
  const deleteBack = () => {
    const now = liveDraft();
    if (now === "") return void sendKeys(["backspace"]);
    const at = cursorIn(now);
    const from = at.start !== at.end ? at.start : Math.max(0, at.start - backStep(now, at.start));
    if (from === at.end) return;
    onChange(now.slice(0, from) + now.slice(at.end));
    moveCursor(from);
  };

  // the row's Paste: also the Attach menu's. Nothing pasted reaches the program
  // before Send. Text goes into the field; an image or file, or a long text, becomes a token at the cursor
  // (pending.ts), typed around. At a prompt there is no program: an image or file is refused, text is the command line's.
  const rules: AttachRules = { atPrompt: running === null, image: canUpload, file: canUploadFiles };
  const accept = (a: Attached) => {
    if (a.kind === "none") return;
    if (a.kind === "error") return setError(a.message);
    if (a.kind === "text") {
      if (!canType && running !== null) return setError("Rift on this computer is too old to type into programs. Update it.");
      setError(null);
      return pending.giveText(pk, a.text);
    }
    setError(pending.add(pk, a.item) ? null : PENDING_FULL);
  };
  const onPaste = async () => {
    const current = scope.capture();
    const a = await readClipboard(phoneClipboard, clipboardFiles, rules);
    if (current()) accept(a);
  };
  const pasteText = (pasted: string) => {
    const text = pasted.replace(/\r?\n$/, "");
    if (running === null || !pastesAsToken(text, utf8Length(text), MAX_FIELD_PASTE_BYTES)) return insert(plainPunctuation(text));
    const body = text.replace(/\r\n?/g, "\n");
    const p = programSend(body, canType, canPaste);
    if (!p.ok) return setError(p.message);
    setError(pending.add(pk, { kind: "text", text: body }) ? null : PENDING_FULL);
  };
  // what arrived (here, from the Attach menu or the screen's Paste) goes in at the cursor once the
  // field is on screen; the draft moved by something else takes its tokens with it
  useEffect(() => {
    // the send in progress: what arrives meanwhile waits for it to end
    if (pending.view(pk).walking) return;
    const now = liveDraft();
    if (pending.stale(pk, now)) {
      const r = pending.edit(pk, now);
      if (r.text !== now) fleet.setDraft(hostKey, paneId, r.text);
    }
    for (const item of pending.view(pk).items) {
      if (item.at >= 0) continue;
      const text = liveDraft();
      const label = plainPunctuation(item.label);
      const r = pending.place(pk, text, cursorIn(text), item.id, label);
      fleet.setDraft(hostKey, paneId, r.text);
      moveCursor(r.cursor!);
      AccessibilityInfo.announceForAccessibility(`${spokenLabel(label)} added to the message`);
    }
    if (pending.view(pk).text === "") return;
    const text = pending.takeText(pk);
    if (text) void Promise.resolve().then(() => pasteText(text));
  });
  // the + menu: over its button, once the keyboard has let the line down
  const attachAt = useRef<HostInstance>(null);
  const [attachOpen, setAttachOpen] = useState(false);
  const [attachBottom, setAttachBottom] = useState(0);
  const showAttach = () =>
    attachAt.current?.measureInWindow((_x, y) => {
      setAttachBottom(windowHeight - y + 8);
      setAttachOpen(true);
    });
  const keyboardDown = useRef<{ remove: () => void } | null>(null);
  useEffect(() => () => keyboardDown.current?.remove(), []);
  const openAttach = () => {
    if (attaching.current) return;
    if (!keyboardUp) return showAttach();
    keyboardDown.current?.remove();
    keyboardDown.current = Keyboard.addListener("keyboardDidHide", () => {
      keyboardDown.current?.remove();
      keyboardDown.current = null;
      showAttach();
    });
    dismissKeyboard();
  };
  // the line gone (a full-screen program, or one typed into raw): its menu does not come back with it
  if (attachOpen && (bareKeys || fieldHidden)) setAttachOpen(false);
  const closeAttach = useCallback(() => setAttachOpen(false), []);
  // one at a time: a picker or a clipboard read is out
  const attaching = useRef(false);
  const attach = async (route: AttachRoute) => {
    if (attaching.current) return;
    attaching.current = true;
    setError(null);
    const current = scope.capture();
    try {
      const a = await attachFrom(route, rules);
      if (!current()) return;
      accept(a);
      // an item's token announces itself when the box places it
      if (a.kind === "text" && (canType || running === null)) AccessibilityInfo.announceForAccessibility("Pasted");
    } finally {
      attaching.current = false;
    }
  };

  // hardware shortcuts taken from the command line (modules/rift-keys, shortcuts mode)
  const onShortcut = (e: KeyEvent) => {
    const action = keyEventToAction(e);
    if (!action || !("keys" in action)) return;
    const name = action.keys[0]!;
    // out of reach only a hardware Return does something: the message waits (run)
    if (!online) {
      if (fieldKey(name) === "send") void run(true);
      return;
    }
    // a hardware keyboard's paste, on Android: the phone's clipboard, as the row's Paste (a program's Ctrl+V reads the computer's)
    if (name === "ctrl+v") return void onPaste();
    // reaching for undo while writing must not suspend the program
    if (name === "ctrl+z" && draft !== "") return;
    // a hardware Return sends (the phone keyboard's is a new line, in the field); Shift+Return writes one
    const k = fieldKey(name);
    if (k === "send") return void run(true);
    if (k === "newline") return insert("\n");
    onRowKey(name);
  };

  // Several lines: one paste where the program takes that, else line by line with New line between.
  const sendWhole = async (p: { paste?: string; lines?: string[] }, ...own: [] | [true]): Promise<ActionResult> => {
    if (p.paste !== undefined) {
      const r = await fleet.sendPaste(hostKey, paneId, p.paste, ...own);
      if (r.ok || !isOneLineRefusal(r.message)) return r;
    }
    const lines = p.lines ?? messageLines(p.paste ?? "");
    for (let i = 0; i < lines.length; i++) {
      for (const text of lines[i] === "" ? [] : splitText(lines[i]!)) {
        const r = await fleet.sendText(hostKey, paneId, text, ...own);
        if (!r.ok) return r;
      }
      if (i < lines.length - 1) {
        const r = await fleet.sendKeys(hostKey, paneId, ["ctrl+j"], ...own);
        if (!r.ok) return r;
      }
    }
    return { ok: true };
  };

  // A program is running: the line goes to it as text, then Return as its own request (a program
  // such as Claude Code reads text with a Return in the same write as a paste, not a send); with
  // `enter` false the text alone (typed into a program with its own keys).
  const sendToProgram = async (authed = false, enter = true) => {
    const current = scope.capture();
    const p = programSend(draft, canType, canPaste);
    if (!p.ok) {
      if (p.message) setError(p.message);
      return;
    }
    holdSend(true);
    setError(null);
    try {
      // the Return submits the line: it asks like Run does, before any text goes out
      if (!authed && enter && keysNeedAuth(["enter"], s.settings)) {
        const auth = await authenticate(keysReason(["enter"]));
        if (!current()) return;
        if (!auth.ok) {
          if (auth.message !== "Cancelled.") setError(auth.message);
          return;
        }
      }
      const t = p.text !== undefined ? await fleet.sendText(hostKey, paneId, p.text) : await sendWhole(p);
      // Accepted text is spent even if this visit ended while its acknowledgement waited.
      // clearDraft only removes that exact draft, preserving anything typed since sending.
      if (t.ok) fleet.clearDraft(hostKey, paneId, draft);
      if (!current()) return;
      if (!t.ok) return setError(t.message);
      if (enter) {
        const k = await fleet.sendKeys(hostKey, paneId, ["enter"]);
        if (!current()) return;
        if (!k.ok) return setError(k.message);
      }
      AccessibilityInfo.announceForAccessibility("Sent");
    } finally {
      holdSend(false);
    }
  };

  // the Return a message ends with asks as Run does, before anything goes; false: it does not go
  const mayReturn = async (): Promise<boolean> => {
    if (!keysNeedAuth(["enter"], s.settings)) return true;
    const current = scope.capture();
    const auth = await authenticate(keysReason(["enter"]));
    if (!current()) return false;
    if (!auth.ok && auth.message !== "Cancelled.") setError(auth.message);
    return auth.ok;
  };
  // A message for a coding agent: the computer types and sends it, and the draft in the agent's box
  // there stays. Refused before anything was typed, it can be typed from here (agentView.ts
  // `messageWay`); any other refusal is said and the text stays here, and nothing sends it again.
  const sendMessage = async (way: MessageWay) => {
    const current = scope.capture();
    const p = programSend(plainDraft(draft, queued.items), true, true);
    if (!p.ok) {
      if (p.message) setError(p.message);
      return;
    }
    holdSend(true);
    setError(null);
    try {
      if (!(await mayReturn())) return;
      const said = await fleet.message(hostKey, paneId, p.text ?? p.paste ?? "", way);
      let r = said ?? (p.text !== undefined ? await fleet.sendText(hostKey, paneId, p.text, true) : await sendWhole(p, true));
      if (r.ok && liveDraft() === draft) {
        // its long texts went with it
        pending.edit(pk, "");
        fleet.clearDraft(hostKey, paneId, draft);
      }
      // typed: its Return is its own request, also once this pane is left (no words without it)
      if (!said && r.ok) r = await fleet.sendKeys(hostKey, paneId, ["enter"], true);
      if (!current()) {
        // shown when this pane's box is back
        if (!r.ok) pending.fail(pk, r.message);
        return;
      }
      if (!r.ok) return setError(r.message);
      AccessibilityInfo.announceForAccessibility("Sent");
    } finally {
      holdSend(false);
    }
  };

  // The number or the words of an option of the menu that waits: the tap on that option in the card,
  // with no Return of its own (the agent takes a digit at once, and the Return then sent the
  // computer's draft).
  const sendChoice = async (w: Waiting, choice: number) => {
    const current = scope.capture();
    holdSend(true);
    setError(null);
    try {
      const hostName = s.hosts.find((h) => h.record.key === hostKey)?.record.name ?? null;
      const r = await answerAsk({ hostKey, paneId, w, pick: { choice }, program, hostName, settings: s.settings, current });
      if (r.ok) fleet.clearDraft(hostKey, paneId, draft);
      if (!current()) return;
      if (!r.ok) return setError(r.message);
      dismissKeyboard();
      onSay?.(`Sent: ${answerLabel(w.choices[choice]!)}`);
    } finally {
      holdSend(false);
    }
  };

  const problem = commandProblem(draft);
  // the box's message queued for when the computer is back; asked for now, like Send asks, since
  // nothing can ask then. False when it cannot wait (the outbox says why: nothing known to run).
  const waitingOut = useOutbox(hostKey, paneId);
  const queueOffline = async (enter: boolean): Promise<boolean> => {
    const text = draft;
    if (text.trim() === "" || !programSend(text, canType, canPaste).ok) return false;
    if (enter && !(await mayReturn())) return true;
    if (!outbox.queue(outboxDeps, hostKey, paneId, text, enter)) return false;
    startOutbox();
    setOfflineTried(false);
    setError(null);
    fleet.clearDraft(hostKey, paneId, text);
    AccessibilityInfo.announceForAccessibility("Waits to send");
    return true;
  };
  // a waiting message taken back: its words are the field's again, before what is there
  const takeBack = (id: number) => {
    const m = outbox.cancel(id);
    if (!m) return;
    const now = liveDraft();
    fleet.setDraft(hostKey, paneId, now === "" ? m.text : `${m.text}\n${now}`);
  };
  useEffect(startHolds, []);
  useEffect(() => {
    // messages waiting from an earlier visit go once the computer is back, this screen or not
    if (waitingOut.length > 0) startOutbox();
  }, [waitingOut.length]);

  // `withReturn`: a Return asked for it, not Send (only a program with its own keys tells them apart)
  const run = async (withReturn = false) => {
    if (sending.current || pending.view(pk).walking) return;
    if (!online) {
      // a message for the program running there waits and goes once the computer is back (the
      // UxReconnect board); a command, an attachment or a pane not known to run a program stays in
      // the field, and says why (a command run later could land somewhere else)
      if (running !== null && queued.items.length === 0 && (await queueOffline(!keystrokes || withReturn))) return;
      setOfflineTried(true);
      return;
    }
    setOfflineTried(false);
    const choice = ask && queued.items.length === 0 ? typedChoice(ask, draft) : null;
    if (ask && choice !== null) return void sendChoice(ask, choice);
    const enter = !keystrokes || withReturn;
    // a Return with nothing typed is the program's Return
    if (keystrokes && running !== null && withReturn && draft.trim() === "" && queued.items.length === 0) return void sendKeys(["enter"]);
    // an image or a file goes through the pane itself, and the words around it with it
    const way = running !== null ? fleet.messageWay(hostKey, paneId, { attachment: queued.items.some((i) => i.kind !== "text"), enter }) : "type";
    if (way === "say" || way === "sayElseType") return void sendMessage(way);
    if (running !== null) return void (queued.items.length > 0 ? sendWithItems(enter) : sendToProgram(false, enter));
    if (queued.items.some((i) => i.kind !== "text")) return setError(AT_PROMPT);
    if (queued.items.length > 0) {
      // the program ended with a long text waiting: at a prompt it is the command line's text
      const plain = plainDraft(draft, queued.items);
      pending.clearTokens(pk, plain);
      return fleet.setDraft(hostKey, paneId, plain);
    }
    if (problem) {
      if (problem !== "empty")
        setError(problem === "too_long" ? "The command is too long (2 KiB at most)." : "The command must be one line.");
      return;
    }
    if (s.settings.askBeforeRun) {
      // the sheet opened over the keyboard would take the full height, under the status bar
      dismissKeyboard();
      router.push({ pathname: "/confirm", params: { key: hostKey, pane: String(paneId) } });
      return;
    }
    holdSend(true);
    setError(null);
    const current = scope.capture();
    const r = await fleet.run(hostKey, paneId, draft);
    holdSend(false);
    if (!current()) return;
    if (!r.ok) setError(r.message);
    else AccessibilityInfo.announceForAccessibility("Command sent");
  };

  // Send with tokens in the draft: it goes in order, text as text, an image or file through the computer
  // (which pastes its path at the cursor), a long text as one paste, then Return as its own request (asked
  // once, before anything goes). What went leaves the box as it goes; a failure stops there, and the failed
  // part and all after it stay in the field, with a message naming it. Once begun it finishes without this
  // screen: leaving half way must not strand the message in the program's input with no Return (`enter` false: no Return after it).
  const sendWithItems = async (enter = true) => {
    const current = scope.capture();
    const parts = outParts(draft, queued.items);
    const plans = new Map(parts.map((part) => [part, "text" in part ? partSend(part.text, canType, canPaste) : part.item.kind === "text" ? programSend(part.item.text, canType, canPaste) : null]));
    for (const plan of plans.values()) {
      if (plan && !plan.ok) {
        if (plan.message) setError(plan.message);
        return;
      }
    }
    holdSend(true);
    setError(null);
    try {
      if (enter && keysNeedAuth(["enter"], s.settings)) {
        const auth = await authenticate(keysReason(["enter"]));
        if (!current()) return;
        if (!auth.ok) {
          if (auth.message !== "Cancelled.") setError(auth.message);
          return;
        }
      }
      if (!pending.beginWalk(pk)) return;
      let failure = "";
      // Claude Code's input box, for its images landing: only while this pane's own screen is what the app follows (an agent view has no such box)
      const shown = () => {
        const p = fleet.store.peek().pane;
        return p?.host === hostKey && p.paneId === paneId && p.view.stream === paneId && p.screen ? boxImages(p.screen.text) : null;
      };
      let before: number | null = null;
      let ahead = false;
      try {
        const r = await sendParts(
          parts,
          async (part) => {
            const plan = plans.get(part);
            if (plan && plan.ok) return plan.text !== undefined ? fleet.sendText(hostKey, paneId, plan.text, ...own) : sendWhole(plan, ...own);
            const item = "item" in part ? part.item : null;
            if (!item || item.kind === "text") return { ok: true as const };
            before = shown();
            const d = await holds.deliver(hostKey, paneId, item);
            ahead = d.ahead;
            return d.result;
          },
          (part) => fleet.setDraft(hostKey, paneId, pending.spend(pk, liveDraft(), outHead(part))),
          (item) => {
            const gap = ahead ? ATTACH_GAP_MS : UPLOAD_GAP_MS;
            return program === "claude" && isImageItem(item) ? waitForImage(before, shown, undefined, undefined, gap) : new Promise((done) => setTimeout(done, gap));
          },
        );
        if (!r.ok) failure = r.message;
        else {
          const k = enter ? await fleet.sendKeys(hostKey, paneId, ["enter"], ...own) : { ok: true as const };
          if (!k.ok) failure = k.message;
          else AccessibilityInfo.announceForAccessibility("Sent");
        }
      } finally {
        pending.endWalk(pk, failure);
      }
    } finally {
      holdSend(false);
    }
  };

  const stickyName = Object.entries(heldMods(sticky))
    .filter(([, on]) => on)
    .map(([mod]) => mod)
    .join("+");
  const note = commandNote(draft, running !== null);
  // out of reach, a message for the program there can still be sent: it waits (the UxReconnect board)
  // (connected but the pane not here yet is plain waiting: nothing would carry it over)
  const offlineBox = waiting && !online && running !== null;
  const canQueue = !online && running !== null && draft.trim() !== "" && queued.items.length === 0;
  const canRun = (online && !waiting && draft.trim() !== "" && note === null) || canQueue;
  // Send turns ■ stop while Claude works and nothing is typed (the Stitch Claude working render)
  const stoppable = working && agent && running !== null && online && !waiting && draft.trim() === "" && queued.items.length === 0;
  // the computer's answer for this draft (or the last one, while the next is on its way), then the pane's history
  // only while typing: text in the field and the field focused (the UxPane board)
  // a note or an error under the chips stands alone: no completions over it (the PaneMultiline and PaneErr* boards)
  const typing = suggesting(draft, focused) && !agent && note === null && shownError === null;
  const answer = complete && online ? completed : null;
  // (the React Compiler memoizes it; the field's Return reads it too)
  const rows = typing ? completionRows(draft, answer?.msg.items ?? [], answer?.msg.history ?? [], recentKey === "" ? [] : recentKey.split("\n"), MAX_SUGGESTIONS) : [];
  // "No completions" only once the computer has answered for this very draft
  const settled = online && (!complete || completed?.draft === draft);
  // the field, for the keyboard key that opens the keyboard
  const input = useRef<Field>(null);
  // the draft cut at its tokens, when each token's label sits where it says (else the plain value)
  const tokens = queued.items.filter((i) => i.at >= 0);
  const tokenParts = tokens.length > 0 && tokens.every((t) => draft.slice(t.at, t.at + t.label.length) === t.label) ? draftParts(draft, tokens) : null;
  // the strip shows completions, or says there are none once the computer has answered
  const strip = typing && (rows.length > 0 || settled);
  const completions = strip ? (
    <View accessibilityRole="toolbar" accessibilityLabel="Completions">
      {rows.length === 0 ? (
        <Text style={styles.none} accessibilityLiveRegion="polite" maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
          {running !== null ? NO_COMPLETIONS_PROGRAM : NO_COMPLETIONS}
        </Text>
      ) : (
        rows.map((r, i) => {
          // the first is marked (on the surface): at a prompt the keyboard's Return takes it
          const first = i === 0 && running === null;
          return (
            <Pressable
              key={r.text}
              accessibilityRole="button"
              accessibilityLabel={`${r.text}, ${r.source}${first ? ", Return takes it" : ""}`}
              accessibilityHint="Puts it in the command line"
              onPress={() => fleet.setDraft(hostKey, paneId, r.text)}
              style={({ pressed }) => [styles.offer, first && styles.firstOffer, pressed && styles.pressed]}
            >
              <Text style={styles.offerText} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
                {r.text}
              </Text>
            </Pressable>
          );
        })
      )}
    </View>
  ) : null;

  return (
    <KeyCaptureView
      mode="shortcuts"
      // Tab completes for a program or the shell's line; with nothing to complete it moves focus
      captureTab={running !== null || draft !== ""}
      onKey={onShortcut}
      style={[styles.wrap, screenOnly && styles.gone]}
    >
      <>
      {/* what waits for the computer, over the chips (the PaneOutbox board) */}
      {waitingOut.length > 0 ? (
        // what waits for the computer, oldest first, each taken back with its ✕ until it goes
        <View accessibilityLiveRegion="polite">
          {waitingOut.map((m, i) => (
            <View key={m.id} style={[styles.outRow, i > 0 && styles.outRule]}>
              <Icon name="clock" size={16} color={colors.warning} />
              <Text style={styles.outText} numberOfLines={2} maxFontSizeMultiplier={CONTROL_FONT_SCALE} accessibilityLabel={`${m.text}. ${m.sending ? "Sending" : "Sends when the computer is back"}`}>
                {m.text}
              </Text>
              <Text style={styles.outState} maxFontSizeMultiplier={CONTROL_FONT_SCALE} accessibilityElementsHidden importantForAccessibility="no">
                {m.sending ? "sending" : "waits"}
              </Text>
              {m.sending ? null : (
                // R6: the one close ×
                <CloseX label={`Don’t send “${m.text}”`} hint="Puts it back in the message box" onPress={() => takeBack(m.id)} />
              )}
            </View>
          ))}
        </View>
      ) : null}
      {/* the completions over the line */}
      {completions}
      {/* a note over the line (the PaneErr*, PaneMultiline and PaneSending boards) */}
      {shownError ? <ErrorText style={styles.note}>{shownError}</ErrorText> : null}
      {note && !shownError ? (
        <Note tone="amber" style={styles.note}>
          {note}
        </Note>
      ) : null}
      {bareKeys || fieldHidden ? null : (
      <>
      {/* a flick down on the message box puts the keyboard away, whoever holds it (the box, or
          the terminal typing raw into a full-screen program, whose own drags scroll it) */}
      <GestureDetector gesture={flickDown}>
      <View style={[styles.inputRow, waiting && !offlineBox && styles.waiting]}>
        <Pressable
          ref={attachAt}
          accessibilityRole="button"
          accessibilityLabel="Attach"
          accessibilityHint="Paste, a photo, the camera or a file"
          accessibilityState={{ disabled: waiting, expanded: attachOpen }}
          disabled={waiting}
          onPress={openAttach}
          style={({ pressed }) => [styles.plus, pressed && styles.pressed]}
        >
          {/* turned, it is the ✕ that closes the menu */}
          <View style={attachOpen && styles.plusOpen}>
            <Icon name="add" size={20} color={attachOpen ? colors.accent : colors.textBright} />
          </View>
        </Pressable>
        <AttachMenu at={{ bottom: attachBottom, left: 12 }} open={attachOpen} rules={rules} onRoute={(route) => void attach(route)} onDismiss={closeAttach} />
        <View style={styles.field}>
          <TextInput
            selectionColor={colors.accent}
            ref={input}
            keyboardAppearance={colors.dark ? "dark" : "light"}
            // a token stands out in the line (the PaneAttachToken board): the words as pieces, the
            // token's on the accent's tint; the plain value while none is there or out of step
            value={tokenParts ? undefined : draft}
            onChangeText={onChange}
            onFocus={() => setFocused(true)}
            onBlur={() => setFocused(false)}
            multiline
            selection={place}
            onSelectionChange={(e) => {
              const sel = e.nativeEvent.selection;
              // a report from before the field took `place` (the key that was just corrected) says nothing
              const held = placing.current;
              if (held && clock() < held.until && (sel.start !== held.start || sel.end !== held.end)) return;
              if (place) setPlace(undefined);
              cursor.current = sel;
              // a cursor set down in a token rests after it: a token is one thing
              const out = sel.start === sel.end ? cursorOutOfToken(sel.start, pending.view(pk).items) : null;
              if (out !== null) moveCursor(out);
            }}
            editable={!waiting || offlineBox}
            placeholder={
              offlineBox
                ? queuePlaceholder(program, fitWidth)
                : waiting
                ? fitName("Waiting for ", waitingFor, "", fitWidth)
                : stickyName
                  ? fitPlaceholder(`Type a letter for ${stickyName}+letter`, "Type a letter", fitWidth)
                  : hint
                    ? fitPlaceholder(hint, "Type here", fitWidth)
                    : running !== null
                      ? messagePlaceholder(program, fitWidth)
                      : "Run a command"
            }
            placeholderTextColor={colors.placeholder}
            autoCapitalize="none"
            autoCorrect={false}
            spellCheck={false}
            // the phone keyboard's Return is a new line; only Send or Run sends (a hardware Return: onShortcut).
            // A program with its own keys takes no lines: Return types the words in, then Return.
            submitBehavior={keystrokes ? "submit" : "newline"}
            onSubmitEditing={keystrokes ? () => void run(true) : undefined}
            accessibilityLabel={running !== null ? `Message for ${program} in ${label}` : `Command for ${label}`}
            accessibilityHint={
              running !== null ? (keystrokes ? "Send types it in; Return types it in and presses Return" : "Send sends it to the program") : s.settings.askBeforeRun ? "Run shows the command first" : "Run runs it"
            }
            // an empty box is one line: iOS keeps the old height when a new line from a hardware
            // keyboard is cleared by JS (Shift+Return then Return)
            maxFontSizeMultiplier={CONTROL_FONT_SCALE}
            style={[styles.input, running === null && draft !== "" && styles.inputMono, lines, draft === "" && oneLine]}
          >
            {tokenParts
              ? tokenParts.map((p, i) =>
                  "text" in p ? (
                    p.text
                  ) : (
                    <Text key={i} style={styles.token}>
                      {p.token.label}
                    </Text>
                  ),
                )
              : null}
          </TextInput>
          {spinning ? (
            // on its way: the loader takes the arrow's place, no line of its own
            <View accessible accessibilityRole="button" accessibilityLabel="Sending" accessibilityState={{ busy: true, disabled: true }} style={styles.sendTouch}>
              <View style={[styles.send, styles.sendOn]}>
                <WorkingRing size={18} color={colors.onAccent} />
              </View>
            </View>
          ) : stoppable ? (
            // a working Claude with nothing typed: ■ stop sends ^C (the Stitch Claude working render)
            <Pressable
              accessibilityRole="button"
              accessibilityLabel="Stop"
              accessibilityHint={`Sends Control C to ${program}`}
              onPress={() => void sendKeys(["ctrl+c"])}
              style={({ pressed }) => [styles.sendTouch, pressed && styles.pressed]}
            >
              <View style={[styles.send, styles.sendOn]}>
                <Icon name="stop" size={18} color={colors.onAccent} />
              </View>
            </Pressable>
          ) : (
            <Pressable
              accessibilityRole="button"
              accessibilityLabel="Send"
              accessibilityHint={running !== null ? undefined : s.settings.askBeforeRun ? "Shows the command first" : "Runs the command"}
              accessibilityState={{ disabled: !canRun }}
              disabled={!canRun}
              onPress={() => void run()}
              style={({ pressed }) => [styles.sendTouch, pressed && styles.pressed]}
            >
              <View style={[styles.send, canRun && styles.sendOn]}>
                <Icon name="run" size={18} color={canRun ? colors.onAccent : colors.textMuted} />
              </View>
            </Pressable>
          )}
        </View>
      </View>
      </GestureDetector>
      </>
      )}
      {hardware ? (
        // the keyboard has the keys; the line under the box says the pane's own shortcuts (the UxHardware board)
        <Text style={styles.hint} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
          {PANE_SHORTCUTS_HINT}
        </Text>
      ) : rowShown ? (
        <View style={[styles.keys, bareKeys && styles.keysBare]}>
          <ControlRow
            ids={s.settings.keySets[keySet]}
            mods={sticky}
            disabled={!online}
            onMods={setSticky}
            onKey={onRowKey}
            onChar={onRowChar}
            onOpen={onOpen}
            onPaste={canType || canUpload || running === null ? () => void onPaste() : undefined}
            onFn={togglePanel}
            panel={panel}
            onEdit={editRow}
          />
        </View>
      ) : null}
      {panel && !hardware ? (
        // fn: every key in the keyboard's place, under the row
          <KeyPanel
            height={panelHeight({ keyboard: seenHeight, own: PANEL_HEIGHT + Math.max(bottomInset, 8), window: windowHeight, header: headerHeight, above: abovePanel })}
            onTop={setAbovePanel}
            bottom={bottomInset}
            disabled={!online}
            mods={sticky}
            onMods={setSticky}
            onLetter={onLetter}
            onKey={onRowKey}
            onChar={onRowChar}
            onAbc={showKeyboard}
            onDirect={onDirect}
            onSpace={() => onRowChar(" ")}
            onDelete={deleteBack}
            onReturn={() => onRowKey("enter")}
            onEdit={editRow}
          />
      ) : null}
      </>
    </KeyCaptureView>
  );
}

// Every part 12 pt in; the completions edge to edge, as rows are.
const useStyles = makeStyles((colors) => ({
  wrap: { backgroundColor: colors.bg },
  pressed: { opacity: 0.7 },
  // a token in the line (`[Image 1]`): mono in the accent on its tint
  token: { fontFamily: font.mono.fontFamily, color: colors.accent, backgroundColor: colors.tints.accentBadge },
  offer: { height: TOUCH, justifyContent: "center", paddingHorizontal: 20, borderBottomWidth: 1, borderBottomColor: colors.hairline },
  firstOffer: { backgroundColor: colors.surface },
  offerText: { ...font.mono, color: colors.textBright },
  none: { ...font.bodySmall, color: colors.textMuted, paddingHorizontal: 20, paddingVertical: 12 },
  note: { paddingHorizontal: 20, paddingTop: 8 },
  hint: { ...font.mono, color: colors.textMuted, textAlign: "center", paddingHorizontal: 12, paddingBottom: 8 },
  inputRow: { flexDirection: "row", gap: 8, alignItems: "flex-end", paddingHorizontal: 12, paddingVertical: 8 },
  // the pane has not opened: the whole row dims
  waiting: { opacity: 0.5 },
  // messages waiting for the computer: plain rows, each taken back with its ✕ until it goes
  outRow: { flexDirection: "row", alignItems: "center", gap: 12, minHeight: 52, paddingLeft: 20, paddingRight: 12, paddingVertical: 4 },
  outRule: { borderTopWidth: 1, borderTopColor: colors.hairline },
  outText: { ...font.mono, flex: 1, minWidth: 0, color: colors.textBright },
  outState: { ...font.bodySmall, color: colors.textMuted },
  plus: { width: TOUCH, height: TOUCH, borderRadius: radius.control, backgroundColor: colors.surface, alignItems: "center", justifyContent: "center" },
  plusOpen: { transform: [{ rotate: "45deg" }] },
  field: {
    flex: 1,
    minWidth: 0,
    minHeight: TOUCH,
    flexDirection: "row",
    alignItems: "flex-end",
    paddingLeft: 11,
    borderRadius: radius.control,
    borderWidth: 1,
    borderColor: "transparent",
    backgroundColor: colors.surface,
  },
  // grows with the message, up to five lines, then scrolls
  input: { flex: 1, minWidth: 0, minHeight: TOUCH - 2, maxHeight: 130, paddingTop: 10, paddingBottom: 10, paddingHorizontal: 0, color: colors.textBright, fontFamily: font.body.fontFamily, fontSize: font.body.fontSize, lineHeight: font.body.lineHeight, textAlignVertical: "top" },
  // a shell command; its empty line's words stay in Geist
  inputMono: { fontFamily: font.mono.fontFamily },
  // Send: 34 pt in the field's end, 44 to the touch
  sendTouch: { width: TOUCH, height: TOUCH, marginVertical: -1, marginRight: -1, alignItems: "center", justifyContent: "center" },
  send: { width: 34, height: 34, borderRadius: radius.inner, backgroundColor: colors.bg, alignItems: "center", justifyContent: "center" },
  sendOn: { backgroundColor: colors.accent },
  keys: { paddingHorizontal: 12, paddingBottom: 8, zIndex: 2 },
  gone: { display: "none" },
  // on its side over the keyboard: 4 pt over and under
  keysBare: { paddingTop: 4, paddingBottom: 4 },
}));
