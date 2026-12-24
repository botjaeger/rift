package dev.botjaeger.rift.term

import android.view.Surface

/** The Rust core (crates/rift-mobile/src/android.rs). A handle of 0 does nothing. */
object RiftCore {
  init {
    System.loadLibrary("rift_mobile")
  }

  @JvmStatic external fun nativeNew(surface: Surface, width: Float, height: Float, scale: Float, fontSize: Float): Long
  @JvmStatic external fun nativeFree(handle: Long)
  @JvmStatic external fun nativeResize(handle: Long, width: Float, height: Float, scale: Float)
  @JvmStatic external fun nativeFeed(handle: Long, data: ByteArray)
  @JvmStatic external fun nativeFeedDemo(handle: Long, rows: Int)
  /** Spike only: show (or leave) a full-screen program's screen. */
  @JvmStatic external fun nativeFeedDemoFullScreen(handle: Long, on: Boolean)
  @JvmStatic external fun nativeSetScroll(handle: Long, y: Float)
  @JvmStatic external fun nativeSetFps(handle: Long, fps: Float)
  /** Benches only: every frame sleeps [ms] (the counters' negative control). */
  @JvmStatic external fun nativeSetStall(handle: Long, ms: Int)
  @JvmStatic external fun nativeContentHeight(handle: Long): Float
  @JvmStatic external fun nativeGeneration(handle: Long): Long
  @JvmStatic external fun nativeRender(handle: Long)
  /** Colour emoji drawn by [EmojiRaster] (the system font is COLRv1, which the core cannot draw). */
  @JvmStatic external fun nativeSetPlatformEmoji(handle: Long, on: Boolean)
  /** Clusters to rasterize, one per line: `key\tpx\ttext`; null when none. */
  @JvmStatic external fun nativeTakeEmojiRequests(handle: Long): String?
  /** Straight (not premultiplied) RGBA, [w]×[h]; true when kept. */
  @JvmStatic external fun nativePutEmoji(handle: Long, key: Long, w: Int, h: Int, rgba: ByteArray): Boolean
  @JvmStatic external fun nativeForgetEmoji(handle: Long, key: Long)
  /** Sideways offset (dp), for a pane wider than the view. */
  @JvmStatic external fun nativeSetScrollX(handle: Long, x: Float)
  @JvmStatic external fun nativeContentWidth(handle: Long): Float
  /** The size that fits the pane's columns (7–14 dp) times [zoom] (0.6–2.0). */
  @JvmStatic external fun nativeFittedFontSize(handle: Long, zoom: Float): Float
  @JvmStatic external fun nativeFontSizeFor(handle: Long, zoom: Float, fitFont: Float, fitCols: Int): Float
  @JvmStatic external fun nativeSetFontSize(handle: Long, size: Float)
  @JvmStatic external fun nativeFontSize(handle: Long): Float
  /** A pinch under way: draw the laid-out cells [k] times larger (1 ends it). */
  @JvmStatic external fun nativeSetPreview(handle: Long, k: Float)
  /** "fg bg accent text_dim selection ansi0 … ansi15 [cursor [text_muted success error]]" as hex; false when they did not parse. */
  @JvmStatic external fun nativeSetPalette(handle: Long, tokens: String): Boolean
  /** The selection handle within reach of a point: 0 start, 1 end, -1 none. */
  @JvmStatic external fun nativeHandleAt(handle: Long, x: Float, y: Float): Int
  /** Selects the word at a point; the text to copy, or null. */
  @JvmStatic external fun nativeSelectWordAt(handle: Long, x: Float, y: Float): String?
  /** Moves a handle; returns the end the finger holds now. */
  @JvmStatic external fun nativeDragHandle(handle: Long, end: Int, x: Float, y: Float): Int
  /** The handle was let go; the text to copy. */
  @JvmStatic external fun nativeEndDrag(handle: Long): String?
  @JvmStatic external fun nativeSelectAll(handle: Long): String?
  @JvmStatic external fun nativeClearSelection(handle: Long)
  /** A tap on a command block's header selects or unselects it; whether it was a header. */
  @JvmStatic external fun nativeSelectBlockAt(handle: Long, x: Float, y: Float): Boolean
  @JvmStatic external fun nativeHasSelection(handle: Long): Boolean

  /** Lines wider than the view: [mode] 0 auto, 1 wrap, 2 scroll; a new [asked] ends the blocks' own switches. The offset that keeps the first row. */
  @JvmStatic external fun nativeSetLongLines(handle: Long, mode: Int, asked: Int): Float
  /** A tap on a block's wrap switch: the offset that keeps the first row, -1 off the switches. */
  @JvmStatic external fun nativeSwitchWrapAt(handle: Long, x: Float, y: Float): Float
  /** The [index]th switch in view: `left top right bottom wraps command` (`wraps` 0 or 1); null past the last one. */
  @JvmStatic external fun nativeSwitch(handle: Long, index: Int): String?
  /** The block whose output moves sideways under a finger at [y]: `[id, how far, the most]`, or null. */
  @JvmStatic external fun nativeSideUnder(handle: Long, y: Float): DoubleArray?
  @JvmStatic external fun nativeSetSide(handle: Long, id: Long, x: Float)
  /** A full-screen program at its own size: drags and flings are wheel steps for it. */
  @JvmStatic external fun nativeWheelMode(handle: Long): Boolean
  @JvmStatic external fun nativeAltScreen(handle: Long): Boolean

  /** Turn a running block's ring (0..1); true while one shows: draw again then. */
  @JvmStatic external fun nativeSpin(handle: Long, turn: Float): Boolean
  @JvmStatic external fun nativeCursorRow(handle: Long): Int
  /** The link at a point (OSC 8 or an http(s) URL), or null. */
  @JvmStatic external fun nativeLinkAt(handle: Long, x: Float, y: Float): String?
  /** The screen cell at a point: `row shl 32 or col`, row negative in history. */
  @JvmStatic external fun nativeScreenCellAt(handle: Long, x: Float, y: Float): Long
  /** The document rows on screen: `first shl 32 or last` (last exclusive). */
  @JvmStatic external fun nativeVisibleRows(handle: Long): Long
  @JvmStatic external fun nativeRowText(handle: Long, row: Int): String?
  /** What a screen reader says of a row as it is drawn (a block's header: its command and result); null when it is not drawn. */
  @JvmStatic external fun nativeRowLabel(handle: Long, row: Int): String?

  /** The selection grown to whole words (`lines` false) or rows; its text. */
  @JvmStatic external fun nativeWidenSelection(handle: Long, lines: Boolean): String?

  /** The screen's last `maxRows` rows with text, one a line. */
  @JvmStatic external fun nativeScreenText(handle: Long, maxRows: Int): String?
  /** A row's top in view dp. */
  @JvmStatic external fun nativeRowTop(handle: Long, row: Int): Float
  /** The bottom of the last drawn row a document row takes (its text wraps). */
  @JvmStatic external fun nativeRowBottom(handle: Long, row: Int): Float
  @JvmStatic external fun nativeRowHeight(handle: Long): Float
  /** Keep the place at view point `y` over a new text size or width; where it is then (-1: none). */
  @JvmStatic external fun nativeHoldPlace(handle: Long, y: Float)
  @JvmStatic external fun nativePlace(handle: Long): Float
  /** `[frames, slow, last_ms, max_ms]`. */
  @JvmStatic external fun nativeStats(handle: Long): FloatArray
}
