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

export type RiftTermViewRef = {
  selectAll(): Promise<void>;
  clearSelection(): Promise<void>;
  /** Copy the rows on screen (the screen reader's "Copy the screen"). */
  copyScreen(): Promise<void>;
  /** Grow the selection to whole words or whole rows, and copy it (onCopy). */
  widen(kind: "word" | "line"): Promise<void>;
  /** The terminal as a stored snapshot of at most `maxBytes` (src/lastScreen.ts); null while it
   *  holds nothing from the computer (empty, or itself a stored screen). iOS only. */
  snapshot?(maxBytes: number): Promise<string | null>;
  /** Paints a stored snapshot until the live repaint replaces it, only into a terminal nothing
   *  fed yet; the core checks it as untrusted. iOS only. */
  restore?(text: string): Promise<boolean>;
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
   *  22 hex colours (21 without the cursor: the accent). The font size fits the pane's columns; pinch zooms. */
  palette?: string;
  /** The zoom over the fitted size (0.6–2), applied around the view's centre. */
  zoom?: number;
  /** The columns the computer was asked to size the program to (feature `fit`; 0: none), counted
   *  at `fitFont` pt for zoom 1. While the pane is within them its cells are drawn at that size
   *  times the zoom: fitted to the width and zoomed again, the zoom would count twice. */
  fitCols?: number;
  fitFont?: number;
  /** Spike and benches: feed a busy document of this many rows. */
  demoRows?: number;
  /** Spike only: show (or leave) a full-screen program's screen. */
  demoFullScreen?: boolean;
  /** Benches only: every frame sleeps this long (the counters' negative control). */
  debugStallMs?: number;
  onStats?: (e: { nativeEvent: FrameStats }) => void;
  /** A tap on a link (OSC 8 or an http(s) URL). */
  onLink?: (e: { nativeEvent: { url: string } }) => void;
  onTapCell?: (e: { nativeEvent: TapCell }) => void;
  /** Text the view put on the clipboard (a hold, a handle let go, select all). */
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
  /** A selection began (a hold, select all) or ended (a tap, Back, clearSelection). */
  onSelection?: (e: { nativeEvent: { on: boolean } }) => void;
};

export const RiftTermView = requireNativeView<RiftTermViewProps>("RiftTerm");
