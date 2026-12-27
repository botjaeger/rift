// The native terminal view (crates/rift-mobile drawing with wgpu): iOS in
// ios/RiftTermView.swift, Android in android/…/RiftTermView.kt.
import { requireNativeView, requireOptionalNativeModule } from "expo";
import type { Ref } from "react";
import type { ViewProps } from "react-native";

export type FrameStats = {
  /** Frames the core drew since the view started. */
  frames: number;
  /** Frames whose CPU work took longer than one display frame. */
  slow: number;
  lastMs: number;
  maxMs: number;
  /** Display frames shown twice while scrolling (stutters). */
  hitches: number;
  /** Display frames counted while scrolling. */
  scrollTicks: number;
  fps: number;
  offset: number;
  contentHeight: number;
};

/** A tap that was not on a link and cleared no selection: a cell of the
 *  screen (row negative in history) and the point, in view points.
 *  `fullScreen`: a full-screen program at its own size, for which the tap
 *  is a click (protocol `mouse`). */
export type TapCell = { row: number; col: number; x: number; y: number; fullScreen: boolean; altScreen?: boolean };

/** What the terminal shows: `alt` a full-screen program (at its own size or
 *  held tall), `wheel` one at its own size (drags are its wheel), and the
 *  screen's text (not its history; its last 120 rows with text). */
export type ScreenInfo = { alt: boolean; wheel: boolean; text: string; /** The pane's columns as the computer has them (iOS; 0 before any). */ cols?: number };

/** The selection as the view tells it: whether there is one, and (iOS) its text and box. */
export type SelectionInfo = { on: boolean; text?: string; left?: number; top?: number; right?: number; bottom?: number };

/** An item of the menu iOS shows over a selection. "all" (Select All), Share and Look Up are the view's own. */
export type MenuAction = "copy" | "insert" | "find" | "all";

/** Find's matches as the view tells them: how many, and the current one (1-based; 0 with none). */
export type FindResult = { count: number; current: number };

export type RiftTermViewRef = {
  selectAll(): Promise<void>;
  clearSelection(): Promise<void>;
  /** Back to the newest output, following it again (the ↓ button). iOS only. */
  scrollToEnd?(): Promise<void>;
  /** Find's next match (1) or previous (-1), round past the ends, scrolled into view. iOS only. */
  findStep?(delta: 1 | -1): Promise<void>;
  /** Copy the rows on screen (the screen reader's "Copy the screen"). */
  copyScreen(): Promise<void>;
  /** Grow the selection to whole words or whole rows (iOS: onSelection; Android: copied, onCopy). */
  widen(kind: "word" | "line"): Promise<void>;
  /** The terminal as a stored snapshot of at most `maxBytes` (src/lastScreen.ts); null while it
   *  holds nothing from the computer (empty, or itself a stored screen). iOS only. */
  snapshot?(maxBytes: number): Promise<string | null>;
  /** Paints a stored snapshot until the live repaint replaces it, only into a terminal nothing
   *  fed yet; the core checks it as untrusted. iOS only. */
  restore?(text: string): Promise<boolean>;
  /** Resolves once what the view holds now is on the screen (iOS; absent on Android). */
  drawn?(): Promise<void>;
};

/** A stored last screen's file, as listed: its name, size and when it was written (epoch ms). */
export type ScreenFile = { name: string; bytes: number; at: number };

/** The files the last screens live in (Application Support/RiftScreens); null where the native
 *  side has none (Android, web, tests). */
export type ScreenFiles = {
  screenList(): Promise<ScreenFile[]>;
  screenRead(name: string): Promise<string | null>;
  screenWrite(name: string, text: string): Promise<boolean>;
  screenDelete(name: string): Promise<void>;
};

const termModule = requireOptionalNativeModule<Partial<ScreenFiles>>("RiftTerm");
export const screenFiles: ScreenFiles | null =
  termModule && typeof termModule.screenList === "function" && typeof termModule.screenRead === "function" && typeof termModule.screenWrite === "function" && typeof termModule.screenDelete === "function"
    ? (termModule as ScreenFiles)
    : null;

export type RiftTermViewProps = ViewProps & {
  ref?: Ref<RiftTermViewRef>;
  /** The desktop theme: "fg bg accent text_dim selection ansi0 … ansi15 cursor",
   *  22 hex colours (21 without the cursor: the accent). */
  palette?: string;
  /** The zoom (0.6–2), applied around the view's centre: over 11 pt for shell output, which wraps
   *  to the view, and over the fitted size for a full-screen program. */
  zoom?: number;
  /** The columns the computer was asked to size a full-screen program to (feature `fit`; 0: none), counted
   *  at `fitFont` pt for zoom 1. While the pane is within them its cells are drawn at that size
   *  times the zoom: fitted to the width and zoomed again, the zoom would count twice. */
  fitCols?: number;
  fitFont?: number;
  /** What a block's lines wider than the view do: a table's go on past the edge and the block's
   *  output moves sideways alone, all others wrap ("auto", the default), every one wraps, or none
   *  does. A block's own switch goes before this. */
  longLines?: "auto" | "wrap" | "scroll";
  /** How many times `longLines` was chosen: a new count ends the blocks' own switches. */
  longLinesAsked?: number;
  /** Settings › Haptics: false, a hold that selects a word gives no tick (default true). */
  haptics?: boolean;
  /** What the system's menu over a selection offers, in its order; absent or empty: no menu. iOS only
   *  (Android has the pane's SelectionBar). */
  menuActions?: MenuAction[];
  /** iOS: the theme is dark, so the menu, Share and Look Up are too. */
  dark?: boolean;
  /** "copy", "insert" or "find" was chosen there: the selection is the one last told. */
  onMenu?: (e: { nativeEvent: { action: MenuAction } }) => void;
  /** Spike and benches: feed a busy document of this many rows. */
  demoRows?: number;
  /** Spike only: show (or leave) a full-screen program's screen. */
  demoFullScreen?: boolean;
  /** Benches only: every frame sleeps this long (the counters' negative control). */
  debugStallMs?: number;
  /** Find: every match of this text in the output and its history (any case) tinted, the
   *  current one on the solid accent; the newest is current at first, and in view. Empty: Find
   *  closed, no marks. iOS only. */
  findQuery?: string;
  /** Find's matches: how many, and which is current (1-based; 0 with none). Told when either
   *  changes, output included (at most 4 a second). iOS only. */
  onFindResult?: (e: { nativeEvent: FindResult }) => void;
  onStats?: (e: { nativeEvent: FrameStats }) => void;
  /** A tap on a link (OSC 8 or an http(s) URL). */
  onLink?: (e: { nativeEvent: { url: string } }) => void;
  onTapCell?: (e: { nativeEvent: TapCell }) => void;
  /** Text the view put on the clipboard: Copy the screen (a screen reader's action); on
   *  Android also a selection (a hold, a handle let go, select all). */
  onCopy?: (e: { nativeEvent: { text: string } }) => void;
  /** A full-screen program at its own size scrolls itself: drags and flings
   *  arrive as wheel steps, `lines` up (negative: down), at most 50 and 40 a
   *  second (protocol `scroll`). */
  onWheel?: (e: { nativeEvent: { lines: number } }) => void;
  /** The screen changed: at once when a full-screen program comes or goes,
   *  else at most 4 a second. */
  onScreen?: (e: { nativeEvent: ScreenInfo }) => void;
  /** A pinch ended or a double tap reset the zoom: the new one (0.6–2). */
  onZoom?: (e: { nativeEvent: { zoom: number } }) => void;
  /** A selection began (a hold, select all), changed, moved or ended (a tap, Back,
   *  clearSelection). iOS also sends its text and its box in view points; Android sends `on` alone (and the text as onCopy). */
  onSelection?: (e: { nativeEvent: SelectionInfo }) => void;
  /** The view left the newest output (a finger scrolled it up: `away`) or came back to it. iOS only. */
  onFollow?: (e: { nativeEvent: { away: boolean } }) => void;
  /** A two-finger sideways swipe: `dir` 1 leftward (the next tab), -1 rightward (the previous). iOS only. */
  onTabSwipe?: (e: { nativeEvent: { dir: number } }) => void;
};

export const RiftTermView = requireNativeView<RiftTermViewProps>("RiftTerm");
