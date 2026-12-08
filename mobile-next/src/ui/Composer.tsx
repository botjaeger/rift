import { useActionScope } from "@/ui/useActionScope";
import * as Clipboard from "expo-clipboard";
import { useRouter } from "expo-router";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { Directions, GestureDetector, useFlingGesture } from "react-native-gesture-handler";
import { rowCharTarget } from "./rowKeys";
import {
  AccessibilityInfo,
  Keyboard,
  Platform,
  Pressable,
  ScrollView,
  Text,
  TextInput,
  useWindowDimensions,
  View,
  type TextInputInstance,
} from "react-native";
import { clipboardFiles, dismissKeyboard, KeyCaptureView, useHardwareKeyboard, type KeyEvent } from "../../modules/rift-keys";
import { commandProblem, utf8Length, type CompleteMsg } from "@/protocol/types";
import { draftKey, type ActionResult } from "@/fleet";
import { applySticky, keyEventToAction, PANE_SHORTCUTS_HINT, splitText, stickyKey } from "@/keyboard";
import { keysNeedAuth, keysReason } from "@/lock";
import { authenticate, fleet, useApp } from "@/runtime";
import { AT_PROMPT } from "@/upload";
import { cursorOutOfToken, draftParts, insertedBy, pastesAsToken, spokenLabel, staleField } from "@/draftTokens";
import { isImageItem, outbox, outHead, outParts, UPLOAD_GAP_MS, waitForImage, pending, PENDING_FULL, plainDraft, readClipboard, sendParts, type AttachRules, type Attached } from "@/pending";
import { completionRows, NO_COMPLETIONS, NO_COMPLETIONS_PROGRAM, returnTakes, suggesting } from "@/chips";
import { boxImages, commandNote, fieldKey, fitPlaceholder, isOneLineRefusal, MAX_FIELD_PASTE_BYTES, messageLines, messagePlaceholder, partSend, programSend } from "@/paneView";
import { anyHeld, heldMods, keyRowShown, spendMods, type KeySetName, type Mods } from "@/controlKeys";
import type { ChipItem } from "@/promptChips";
import { ControlRow, KeyEditor } from "./ControlRow";
import { outboxDeps, startOutbox, useOutbox } from "./outboxRunner";
import { usePending } from "./usePending";
import { insertedChar, plainPunctuation } from "./format";
import { Icon } from "./Icon";
import { ErrorText, Note } from "./Notice";
import { glyph } from "./Screen";
import { toggleA11y } from "./toggle";
import { useOpenShell } from "./useOpenShell";
import { CONTROL_FONT_SCALE, mono, TOUCH, ui, makeStyles, useColors } from "./theme";

/** The Control keys toggle as last set, for every pane's command line this run. */
const keysToggle = { on: false };

/** Suggestions shown above the command line (the command line board). */
const MAX_SUGGESTIONS = 6;
type Field = TextInputInstance;
/** How long after a correction the field may still report a key made from its old text (a held Backspace). */
const STALE_FIELD_MS = 400;
const clock = () => Date.now();
/** How long a cursor the draft set holds against what the field reports. */
const PLACE_HOLD_MS = 150;
/** Wait this long after typing stops before asking the computer for completions. */
const COMPLETE_DELAY_MS = 200;

/**
 * The pane's command line (operate permission only; the command line redesign board), top to
 * bottom: the context above the field (the desktop's prompt chips, in its order, as many as fit and
 * "+N" for the rest; folder and branch are chips that open their menus, a timer is plain text);
 * then the completions (the desktop's, feature `complete`, and this pane's history, with where
 * each comes from), the first marked: the phone keyboard's Return takes it at a prompt; then one
 * line (the Main board): + (the Attach sheet: paste, photo, camera, file), Control keys (the key
 * row on and off) and the pill field with its round send button; then the key row (ControlRow.tsx:
 * the pane's key set `keySet`, the arrow nub), under the field so the field stays in sight above it
 * while the keyboard is up. The row shows while Control keys is on, and always under a full-screen
 * program (`alt`; decision 3, controlKeys.ts `keyRowShown`); it hides while a hardware keyboard
 * is connected (the pane's ⌘ shortcuts are said there instead). Held, the row turns editable in place (`editing`, the pane's). Send runs; through the Confirm sheet only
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
  waiting = false,
  keystrokes = false,
  keySet,
  alt = false,
  hint,
  mods: sticky,
  onMods: setSticky,
  editing,
  onEditing,
  chips,
  keysOnly = false,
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
  /** The computer is not connected (PaneLoading board): the field is off and says it waits. */
  waiting?: boolean;
  /** A program with its own keys (vim, htop): Send types the words in, a Return adds Return. */
  keystrokes?: boolean;
  /** The key row's set: what the pane runs (controlKeys.ts `keySetFor`). */
  keySet: KeySetName;
  /** A full-screen program is on screen (the alternate screen): the key row always shows. */
  alt?: boolean;
  /** The field's words when nothing else is said there ("Or type an answer" under a question card, "Type to the program" under a full-screen one). */
  hint?: string;
  /** The key row's latched modifiers, the pane's (its screen's typing takes them too). */
  mods: Mods;
  onMods: (mods: Mods) => void;
  /** The key row is in edit mode (a hold on it; Done or a tap on the terminal ends it). */
  editing: boolean;
  onEditing: (on: boolean) => void;
  /** The chips row over the command line (ChipRow): the completions take its place while they show (the PaneCompletions board). */
  chips?: ReactNode;
  /** On its side under a full-screen program (the PaneLandscapeKb board): while the screen holds the
   * keyboard, only the key row shows over it, 54 pt in; the message box comes back when it is tapped into. */
  keysOnly?: boolean;
}) {
  const colors = useColors();
  const styles = useStyles();
  const router = useRouter();
  const s = useApp();
  const { width: windowWidth, fontScale } = useWindowDimensions();
  // the field's text at the system's size, up to CONTROL_FONT_SCALE (a round field beside round
  // buttons): its one empty line, its five lines and the placeholder that fits follow it
  const textScale = Math.min(Math.max(fontScale, 1), CONTROL_FONT_SCALE);
  const fitWidth = windowWidth / textScale;
  const lines = { maxHeight: 22 + Math.ceil(100 * textScale) };
  const oneLine = { height: Math.max(TOUCH - 2, 22 + Math.ceil(20 * textScale)) };
  const scope = useActionScope(`${hostKey}:${paneId}`);
  const pk = draftKey(hostKey, paneId);
  const draft = s.drafts[pk] ?? "";
  const queued = usePending(pk);
  // a hardware keyboard has its own keys: the row hides (the UxHardware board)
  const hardware = useHardwareKeyboard();
  // the Control keys toggle (decision 3): kept for the next pane, so a tab change keeps the row as it was
  const [keysOn, setKeysOnState] = useState(keysToggle.on);
  const setKeysOn = (on: boolean) => {
    keysToggle.on = on;
    setKeysOnState(on);
  };
  const rowShown = keyRowShown({ on: keysOn, alt });
  const [error, setError] = useState<string | null>(null);
  // Return was pressed while not connected
  const [offlineTried, setOfflineTried] = useState(false);
  // why the last send stopped, from whichever screen sent it, until the next edit or send
  const shownError =
    error ?? (queued.failure || null) ?? (offlineTried && !online ? running !== null ? "Not connected. The message stays here; Send sends it once the computer is back." : "Not connected. The command stays here; Run runs it once the computer is back." : null);
  // a command on its way: a ref, not state, so a second Return before the re-render sends nothing
  const sending = useRef(false);
  const [completed, setCompleted] = useState<{ draft: string; msg: CompleteMsg } | null>(null);
  // the row leads with Hide keyboard while the keyboard is up
  const [keyboardUp, setKeyboardUp] = useState(false);
  const flickDown = useFlingGesture({ runOnJS: true, direction: Directions.DOWN, onDeactivate: (e) => !e.canceled && dismissKeyboard() });
  // the field has focus: suggestions show only then
  const [focused, setFocused] = useState(false);
  // on its side with the screen holding the keyboard: the key row alone (the PaneLandscapeKb board)
  const bareKeys = keysOnly && keyboardUp && !focused && !hardware;
  // on its side with the keyboard down: the screen takes it all, a tap on it brings the keys back (the PaneLandscape board)
  const screenOnly = keysOnly && !keyboardUp && !focused && !hardware && !editing;
  useEffect(() => {
    const ios = Platform.OS === "ios";
    const show = Keyboard.addListener(ios ? "keyboardWillShow" : "keyboardDidShow", () => setKeyboardUp(true));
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
    if (current() && !r.ok) setError(r.message);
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

  // the row's Paste: also iOS's own paste button and the Attach sheet. Nothing pasted reaches the program
  // before Send. Text goes into the field; an image or file, or a long text, becomes a token at the cursor
  // (pending.ts), typed around. At a prompt there is no program: an image or file is refused, text is the command line's.
  const rules: AttachRules = { atPrompt: running === null, image: canUpload, file: canUploadFiles };
  const accept = (a: Attached) => {
    if (a.kind === "none") return;
    if (a.kind === "error") return setError(a.message);
    if (a.kind === "text") {
      if (!canType && running !== null) return;
      setError(null);
      return pending.giveText(pk, a.text);
    }
    setError(pending.add(pk, a.item) ? null : PENDING_FULL);
  };
  const onPaste = async () => {
    const current = scope.capture();
    const a = await readClipboard(Clipboard, clipboardFiles, rules);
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
  // what arrived (here, from the Attach sheet or the screen's Paste) goes in at the cursor once the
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
  const openAttach = () => {
    // the sheet opened over the keyboard would take the full height
    dismissKeyboard();
    router.push({ pathname: "/attach", params: { key: hostKey, pane: String(paneId), program: running !== null ? program : "", running: running !== null ? "1" : "0" } });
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
  const sendWhole = async (p: { paste?: string; lines?: string[] }): Promise<ActionResult> => {
    if (p.paste !== undefined) {
      const r = await fleet.sendPaste(hostKey, paneId, p.paste);
      if (r.ok || !isOneLineRefusal(r.message)) return r;
    }
    const lines = p.lines ?? messageLines(p.paste ?? "");
    for (let i = 0; i < lines.length; i++) {
      for (const text of lines[i] === "" ? [] : splitText(lines[i]!)) {
        const r = await fleet.sendText(hostKey, paneId, text);
        if (!r.ok) return r;
      }
      if (i < lines.length - 1) {
        const r = await fleet.sendKeys(hostKey, paneId, ["ctrl+j"]);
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
    sending.current = true;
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
      sending.current = false;
    }
  };

  const problem = commandProblem(draft);
  // the box's message queued for when the computer is back; asked for now, like Send asks, since
  // nothing can ask then. False when it cannot wait (the outbox says why: nothing known to run).
  const waitingOut = useOutbox(hostKey, paneId);
  const queueOffline = async (enter: boolean): Promise<boolean> => {
    const text = draft;
    if (text.trim() === "" || !programSend(text, canType, canPaste).ok) return false;
    if (enter && keysNeedAuth(["enter"], s.settings)) {
      const current = scope.capture();
      const auth = await authenticate(keysReason(["enter"]));
      if (!current()) return true;
      if (!auth.ok) {
        if (auth.message !== "Cancelled.") setError(auth.message);
        return true;
      }
    }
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
    const enter = !keystrokes || withReturn;
    // a Return with nothing typed is the program's Return
    if (keystrokes && running !== null && withReturn && draft.trim() === "" && queued.items.length === 0) return void sendKeys(["enter"]);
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
    sending.current = true;
    setError(null);
    const current = scope.capture();
    const r = await fleet.run(hostKey, paneId, draft);
    sending.current = false;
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
    sending.current = true;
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
      // Claude Code's input box, for its images landing: only while this pane's screen is what the app follows
      const shown = () => {
        const p = fleet.store.peek().pane;
        return p?.host === hostKey && p.paneId === paneId && p.screen ? boxImages(p.screen.text) : null;
      };
      let before: number | null = null;
      try {
        const r = await sendParts(
          parts,
          async (part) => {
            const plan = plans.get(part);
            if (plan && plan.ok) return plan.text !== undefined ? fleet.sendText(hostKey, paneId, plan.text) : sendWhole(plan);
            const item = "item" in part ? part.item : null;
            before = shown();
            return item && item.kind !== "text" ? fleet.uploadImage(hostKey, paneId, item.b64, item.kind === "file" ? item.ext : undefined) : { ok: true as const };
          },
          (part) => fleet.setDraft(hostKey, paneId, pending.spend(pk, liveDraft(), outHead(part))),
          (item) => (program === "claude" && isImageItem(item) ? waitForImage(before, shown) : new Promise((done) => setTimeout(done, UPLOAD_GAP_MS))),
        );
        if (!r.ok) failure = r.message;
        else {
          const k = enter ? await fleet.sendKeys(hostKey, paneId, ["enter"]) : { ok: true as const };
          if (!k.ok) failure = k.message;
          else AccessibilityInfo.announceForAccessibility("Sent");
        }
      } finally {
        pending.endWalk(pk, failure);
      }
    } finally {
      sending.current = false;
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
  // the computer's answer for this draft (or the last one, while the next is on its way), then the pane's history
  // only while typing: text in the field and the field focused (the UxPane board)
  // a note or an error under the chips stands alone: no completions over it (the PaneMultiline and PaneErr* boards)
  const typing = suggesting(draft, focused) && !agent && note === null && shownError === null;
  const answer = complete && online ? completed : null;
  // (the React Compiler memoizes it; the field's Return reads it too)
  const rows = typing ? completionRows(draft, answer?.msg.items ?? [], answer?.msg.history ?? [], recentKey === "" ? [] : recentKey.split("\n"), MAX_SUGGESTIONS) : [];
  // "No completions" only once the computer has answered for this very draft
  const settled = !(complete && online) || completed?.draft === draft;
  // the field, for the keyboard key that opens the keyboard
  const input = useRef<Field>(null);
  // the draft cut at its tokens, when each token's label sits where it says (else the plain value)
  const tokens = queued.items.filter((i) => i.at >= 0);
  const tokenParts = tokens.length > 0 && tokens.every((t) => draft.slice(t.at, t.at + t.label.length) === t.label) ? draftParts(draft, tokens) : null;
  // the strip shows completions, or says there are none once the computer has answered
  const strip = typing && (rows.length > 0 || settled);
  const completions = strip ? (
    <ScrollView
      // keyed by the first completion: a new list opens at its start, not where the last one was scrolled
      key={`completions:${rows[0]?.text}`}
      horizontal
      showsHorizontalScrollIndicator={false}
      style={styles.chipStrip}
      contentContainerStyle={styles.chips}
      keyboardShouldPersistTaps="always"
      accessibilityRole="toolbar"
      accessibilityLabel="Completions"
    >
      {rows.length === 0 ? (
        settled ? (
          <Text style={styles.none} accessibilityLiveRegion="polite">
            {running !== null ? NO_COMPLETIONS_PROGRAM : NO_COMPLETIONS}
          </Text>
        ) : null
      ) : (
        rows.map((r, i) => {
          // the first is marked: at a prompt the keyboard's Return takes it (its accent rim)
          const first = i === 0 && running === null;
          return (
            <Pressable
              key={r.text}
              accessibilityRole="button"
              accessibilityLabel={`${r.text}, ${r.source}${first ? ", Return takes it" : ""}`}
              accessibilityHint="Puts it in the command line"
              onPress={() => fleet.setDraft(hostKey, paneId, r.text)}
              hitSlop={{ top: 6, bottom: 6 }}
              style={({ pressed }) => [styles.chip, first && styles.firstSuggestion, pressed && styles.pressed]}
            >
              <Text style={styles.chipText} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
                {r.typed}
                <Text style={styles.chipRest} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>{r.rest}</Text>
              </Text>
              <Text style={styles.source} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>{r.source}</Text>
            </Pressable>
          );
        })
      )}
    </ScrollView>
  ) : null;

  return (
    <KeyCaptureView
      mode="shortcuts"
      // Tab completes for a program or the shell's line; with nothing to complete it moves focus
      captureTab={running !== null || draft !== ""}
      onKey={onShortcut}
      style={[styles.wrap, screenOnly && styles.gone]}
    >
      {editing ? (
        // edit mode takes the command line's place (the PaneKeyEdit board): a panel on the sheet's ground under a line
        <View style={styles.editPanel}>
          <KeyEditor sets={s.settings.keySets} inUse={keySet} onSets={(keySets) => void fleet.updateSettings({ keySets })} onDone={() => onEditing(false)} />
        </View>
      ) : (
      <>
      {/* what waits for the computer, over the chips (the PaneOutbox board) */}
      {waitingOut.length > 0 ? (
        // what waits for the computer, oldest first, each taken back with its ✕ until it goes
        <View style={styles.outbox} accessibilityLiveRegion="polite">
          {waitingOut.map((m, i) => (
            <View key={m.id} style={[styles.outRow, i > 0 && styles.outRule]}>
              <View style={styles.outCursor} />
              <Text style={styles.outText} numberOfLines={2} maxFontSizeMultiplier={CONTROL_FONT_SCALE} accessibilityLabel={`${m.text}. ${m.sending ? "Sending" : "Sends when the computer is back"}`}>
                {m.text}
              </Text>
              <Text style={styles.outState} maxFontSizeMultiplier={CONTROL_FONT_SCALE} accessibilityElementsHidden importantForAccessibility="no">
                {m.sending ? "sending" : "waits"}
              </Text>
              {m.sending ? null : (
                <Pressable accessibilityRole="button" accessibilityLabel={`Don’t send “${m.text}”`} accessibilityHint="Puts it back in the message box" hitSlop={8} onPress={() => takeBack(m.id)} style={({ pressed }) => [styles.outX, pressed && styles.pressed]}>
                  <Icon name="close" size={glyph(13, 10)} color={colors.textSoft} />
                </Pressable>
              )}
            </View>
          ))}
        </View>
      ) : null}
      {/* the chips over the line, or the completions in their place */}
      {completions ?? (chips ? <View style={styles.chipsPlace}>{chips}</View> : null)}
      {/* a note between the chips and the line (the PaneErr*, PaneMultiline and PaneSending boards) */}
      {shownError ? <ErrorText style={styles.note}>{shownError}</ErrorText> : null}
      {note && !shownError ? (
        <Note tone="amber" style={styles.note}>
          {note}
        </Note>
      ) : null}
      {queued.walking ? <Note style={styles.note}>Sending to the computer…</Note> : null}
      {bareKeys ? null : (
      <>
      {/* a flick down on the message box puts the keyboard away, whoever holds it (the box, or
          the terminal typing raw into a full-screen program, whose own drags scroll it) */}
      <GestureDetector gesture={flickDown}>
      <View style={[styles.inputRow, ((waiting && !offlineBox) || queued.walking) && styles.waiting]}>
        <Pressable
          accessibilityRole="button"
          accessibilityLabel="Attach"
          accessibilityHint="Paste, a photo, the camera or a file"
          accessibilityState={{ disabled: waiting }}
          disabled={waiting}
          onPress={openAttach}
          style={({ pressed }) => [styles.round, pressed && styles.pressed]}
        >
          {/* the boards' add 20, ⌃ 18 and arrow 18 (glyph: their SF sizes on iOS) */}
          <Icon name="add" size={glyph(20, 15)} color={colors.textSoft} />
        </Pressable>
        {/* Control keys: the key row under the field, on and off; under a full-screen program it always shows (decision 3) */}
        <Pressable
          {...toggleA11y(rowShown && !hardware, alt || hardware)}
          accessibilityLabel="Control keys"
          accessibilityHint={alt ? "A full-screen program always shows its keys" : hardware ? "The hardware keyboard has the keys" : "Shows the key row under the command line"}
          disabled={alt || hardware}
          onPress={() => setKeysOn(!keysOn)}
          style={({ pressed }) => [styles.round, rowShown && !hardware && styles.roundOn, pressed && styles.pressed]}
        >
          <Icon name="keyboard" size={glyph(20, 15)} color={rowShown && !hardware ? colors.onAccent : colors.textSoft} />
        </Pressable>
        <View style={[styles.field, focused && styles.fieldOn]}>
          <TextInput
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
                ? fitPlaceholder(`Message ${program} · sends when back`, "Sends when back", fitWidth)
                : waiting
                ? fitPlaceholder("Waiting for your computer…", "Waiting…", fitWidth)
                : stickyName
                  ? fitPlaceholder(`Type a letter for ${stickyName}+letter`, "Type a letter", fitWidth)
                  : hint
                    ? fitPlaceholder(hint, "Type here", fitWidth)
                    : running !== null
                      ? messagePlaceholder(program, fitWidth)
                      : "Command"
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
            style={[styles.input, agent && styles.inputWords, lines, draft === "" && oneLine]}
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
          <Pressable
            accessibilityRole="button"
            accessibilityLabel="Send"
            accessibilityHint={running !== null ? undefined : s.settings.askBeforeRun ? "Shows the command first" : "Runs the command"}
            accessibilityState={{ disabled: !canRun }}
            disabled={!canRun}
            onPress={() => void run()}
            hitSlop={5}
            style={({ pressed }) => [styles.send, canRun && styles.sendOn, pressed && styles.pressed]}
          >
            <Icon name="run" size={glyph(18, 15)} color={canRun ? colors.onAccent : colors.textMuted} />
          </Pressable>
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
            onHideKeyboard={keyboardUp ? () => dismissKeyboard() : undefined}
            onShowKeyboard={keyboardUp || waiting ? undefined : () => input.current?.focus()}
            onEdit={() => {
              dismissKeyboard();
              onEditing(true);
            }}
          />
        </View>
      ) : null}
      </>
      )}
    </KeyCaptureView>
  );
}

/**
 * The chips over a shell pane's command line (the Main board): the folder, the branch and the
 * changes (promptChips.ts `rowChips`), each a tap from its menu (the folder, branch and changes
 * sheets, `onOpen`); a chip with no menu only shows. A long folder gives way first.
 */
export function ChipRow({ chips, onOpen }: { chips: readonly ChipItem[]; onOpen: (c: ChipItem) => void }) {
  const colors = useColors();
  const styles = useStyles();
  const { width } = useWindowDimensions();
  if (chips.length === 0) return null;
  // each chip at most 70% of the screen, the folder first (the PaneLongNames board: cut at its start,
  // the branch at the screen's edge); what runs past the edge scrolls into reach, never hidden (a long
  // branch pushed the changes chip off the screen and squeezed the folder to "…phone")
  return (
    <ScrollView
      horizontal
      showsHorizontalScrollIndicator={false}
      keyboardShouldPersistTaps="handled"
      style={styles.chipScroll}
      contentContainerStyle={styles.chipRow}
    >
      {chips.map((c) => (
        <Pressable
          key={c.id}
          accessibilityRole={c.opens ? "button" : "text"}
          accessibilityLabel={c.spoken}
          disabled={!c.opens}
          onPress={() => onOpen(c)}
          hitSlop={{ top: 7, bottom: 7 }}
          style={({ pressed }) => [styles.promptChip, { maxWidth: Math.round(width * CHIP_SHARE) }, pressed && styles.pressed]}
        >
          <Icon name={c.icon} size={13} color={colors.accent} />
          <Text style={styles.promptChipText} numberOfLines={1} ellipsizeMode={c.id === "cwd" ? "head" : "tail"} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            {c.full.map((t, i) => (
              <Text key={i} style={{ color: c.id === "git_branch" && t.color === "text" ? colors.success : colors[t.color] }} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
                {i > 0 ? " " : ""}
                {t.text}
              </Text>
            ))}
          </Text>
        </Pressable>
      ))}
    </ScrollView>
  );
}

/** The most of the screen's width a chip takes (the PaneLongNames board's folder: 272 of 390 pt); its words are cut past it. */
const CHIP_SHARE = 0.7;

// The Main board's command line (`composer`): 12 pt in at the sides, 6 pt between its rows, 8 pt
// under the field or the keys.
const useStyles = makeStyles((colors) => ({
  wrap: { paddingHorizontal: 12, paddingBottom: 8, gap: 6 },
  // `chips`: 8 pt over, 6 under, 6 between; each 30 pt, radius 8, on the raised ground with the line
  chipRow: { flexDirection: "row", gap: 6, paddingTop: 8, paddingBottom: 6, paddingHorizontal: 12 },
  chipScroll: { flexGrow: 0 },
  promptChip: {
    flexShrink: 0,
    height: 30,
    flexDirection: "row",
    alignItems: "center",
    gap: 6,
    paddingHorizontal: 10,
    borderRadius: 8,
    borderWidth: 1,
    borderColor: colors.hairline,
    backgroundColor: colors.raised,
  },
  promptChipText: { flexShrink: 1, fontFamily: mono, color: colors.textSoft, fontSize: 12 },
  pressed: { opacity: 0.7 },
  // a token in the line (`[Image 1]`): mono in the accent on its tint
  token: { fontFamily: mono, color: colors.accent, backgroundColor: colors.tints.accentBadge },
  // the chips row reaches the screen's edges (its own 12 pt in), 2 pt over the line
  chipsPlace: { marginHorizontal: -12, marginBottom: -4 },
  // the completions' strip (`comp`: 4 pt over and under the 30 pt chips) reaches 7 pt further each
  // way (a scroll view takes no touch outside it): a 44 pt touch
  chipStrip: { marginTop: -3, marginBottom: -7, marginHorizontal: -12, flexGrow: 0 },
  chips: { gap: 6, paddingVertical: 7, paddingHorizontal: 12 },
  // a completion (`.chip`): 30 pt, radius 8, the raised ground with its line; the first's line in the
  // accent (Return takes it); the typed part bright, the rest muted, where it comes from small after
  chip: {
    height: 30,
    paddingHorizontal: 10,
    borderRadius: 8,
    flexDirection: "row",
    alignItems: "center",
    gap: 6,
    maxWidth: 260,
    borderWidth: 1,
    borderColor: colors.hairline,
    backgroundColor: colors.raised,
  },
  firstSuggestion: { borderColor: colors.accent },
  chipText: { fontFamily: mono, color: colors.textBright, fontSize: 13, flexShrink: 1 },
  chipRest: { color: colors.textMuted },
  source: { fontFamily: ui(400), color: colors.textMuted, fontSize: 10.5 },
  // "No completions · Run runs it as typed": 12.5, 20 pt in
  none: { fontFamily: ui(400), color: colors.textMuted, fontSize: 12.5, lineHeight: 17, paddingHorizontal: 8, paddingVertical: 4 },
  // the notes over the line: 20 pt in (the wrap's 12 and 8)
  note: { paddingHorizontal: 8 },
  // the PaneHardwareKb board's line under the box: mono 12, centred, muted
  hint: { fontFamily: mono, color: colors.textMuted, fontSize: 12, textAlign: "center", paddingTop: 2 },
  inputRow: { flexDirection: "row", gap: 8, alignItems: "flex-end" },
  // the pane has not opened: the board dims the whole row
  waiting: { opacity: 0.5 },
  // messages waiting for the computer (`outbox`): a card on the surface with its line, radius 10;
  // each a 44 pt row, 14 in: the amber cursor, the words in mono 13, sending / waits, ✕ (`.x` 28 pt)
  outbox: { borderWidth: 1, borderColor: colors.hairline, borderRadius: 10, backgroundColor: colors.surface, overflow: "hidden" },
  outRow: { flexDirection: "row", alignItems: "center", gap: 12, minHeight: 44, paddingVertical: 8, paddingHorizontal: 14 },
  outRule: { borderTopWidth: 1, borderTopColor: colors.soft },
  outCursor: { width: 8, height: 15, borderRadius: 1, backgroundColor: colors.warning },
  outText: { flex: 1, minWidth: 0, fontFamily: mono, color: colors.textBright, fontSize: 13, lineHeight: 18 },
  outState: { fontFamily: ui(400), color: colors.textMuted, fontSize: 12.5 },
  // a 28 pt mark, 44 to the touch with its slop
  outX: { width: 28, height: 28, borderRadius: 14, backgroundColor: colors.raised, alignItems: "center", justifyContent: "center" },
  // `composer`'s round buttons: Attach and Control keys, 44 pt, the surface with its line; Control keys filled in the accent while on
  round: {
    width: TOUCH,
    height: TOUCH,
    borderRadius: TOUCH / 2,
    borderWidth: 1,
    borderColor: colors.hairline,
    backgroundColor: colors.surface,
    alignItems: "center",
    justifyContent: "center",
  },
  roundOn: { backgroundColor: colors.accent, borderColor: colors.accent },
  // the pill field: 44 pt, radius 22, the surface with its line (the accent while focused), 16 pt in, 5 after the 34 pt send button
  field: {
    flex: 1,
    minWidth: 0,
    minHeight: TOUCH,
    flexDirection: "row",
    alignItems: "flex-end",
    gap: 6,
    paddingLeft: 16,
    paddingRight: 4,
    borderRadius: TOUCH / 2,
    borderWidth: 1,
    borderColor: colors.hairline,
    backgroundColor: colors.surface,
  },
  fieldOn: { borderColor: colors.accent },
  // JetBrains Mono 14/20 at a prompt; grows with the message, up to five lines, then scrolls
  input: { flex: 1, minWidth: 0, minHeight: TOUCH - 2, maxHeight: 124, paddingTop: 11, paddingBottom: 11, paddingHorizontal: 0, color: colors.textBright, fontFamily: mono, fontSize: 14, lineHeight: 20, textAlignVertical: "top" },
  // an agent's message is words: Geist (the PaneAgent board)
  inputWords: { fontFamily: ui(400), fontSize: 15 },
  // the round send button: 34 pt, dim on the raised ground while there is nothing to send, the accent once there is
  send: { width: 34, height: 34, marginBottom: 4, borderRadius: 17, backgroundColor: colors.raised, alignItems: "center", justifyContent: "center" },
  sendOn: { backgroundColor: colors.accent },
  // the key editor's panel: edge to edge, 10 pt over and 12 in, a line over it
  editPanel: { marginHorizontal: -12, marginBottom: -8, paddingHorizontal: 12, paddingTop: 10, paddingBottom: 8, borderTopWidth: 1, borderTopColor: colors.hairline, backgroundColor: colors.sheet },
  // the key row 8 pt under the field (the wrap's 6 and 2)
  keys: { marginTop: 2, zIndex: 2 },
  // on its side over the keyboard: 4 pt over and under, 54 pt in (the wrap's 12 and 42)
  gone: { display: "none" },
  keysBare: { marginTop: 4, marginBottom: -4, paddingHorizontal: 42 },
}));
