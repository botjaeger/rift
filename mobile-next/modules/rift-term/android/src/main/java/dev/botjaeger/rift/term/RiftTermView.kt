package dev.botjaeger.rift.term

import android.animation.ValueAnimator
import android.annotation.SuppressLint
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.graphics.Rect
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.view.Choreographer
import android.view.GestureDetector
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.ScaleGestureDetector
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.VelocityTracker
import android.view.ViewConfiguration
import android.view.accessibility.AccessibilityManager
import android.widget.OverScroller
import androidx.activity.ComponentActivity
import androidx.activity.OnBackPressedCallback
import androidx.core.view.ViewCompat
import androidx.core.view.accessibility.AccessibilityNodeInfoCompat
import androidx.customview.widget.ExploreByTouchHelper
import expo.modules.kotlin.AppContext
import expo.modules.kotlin.viewevent.EventDispatcher
import expo.modules.kotlin.views.ExpoView
import kotlin.math.abs

/**
 * The terminal: rows and history live in the Rust core, which draws them with wgpu (Vulkan)
 * into a SurfaceView; touch drags and flings (OverScroller, the platform's own physics) move
 * the offset, and a Choreographer frame draws it. Nothing here waits on JS or the network.
 *
 * Touch: drag and fling scroll (sideways too when the pane is wider than the view, or one block's
 * output alone when its long lines do not wrap), a tap on a block's switch wraps its long lines or
 * no longer does, pinch zooms (double tap resets), a 450 ms hold selects the word and copies it, the handles move
 * the selection's ends (copied on lift), a tap clears a selection, opens a link or reaches JS
 * as a cell (mouse or keyboard), and Back clears a selection.
 */
@SuppressLint("ViewConstructor")
class RiftTermView(context: Context, appContext: AppContext) :
  ExpoView(context, appContext), SurfaceHolder.Callback, Choreographer.FrameCallback {

  private val onStats by EventDispatcher()
  private val onLink by EventDispatcher()
  private val onTapCell by EventDispatcher()
  private val onCopy by EventDispatcher()
  private val onWheel by EventDispatcher()
  /** What shows: a full-screen program (alt), its wheel mode, and the screen's text. */
  private val onScreen by EventDispatcher()
  /** The pinch zoom settled (the fingers lifted, a double tap): `zoom`, 0.6–2. */
  private val onZoom by EventDispatcher()
  /** A selection began (a hold, select all) or ended (a tap, Back, clearSelection). */
  private val onSelection by EventDispatcher()
  private var selecting = false
  /** The zoom the app keeps (its Text size, the last pinch). */
  private var zoomProp = 1f
  /** The generation the last `onScreen` described, and when it went (ns). */
  private var screenGen = Long.MIN_VALUE
  private var lastScreen = 0L
  private var screenAlt = false
  private var screenWheel = false
  private val surface = SurfaceView(context)
  private val scroller = OverScroller(context)
  /** Moves one block's unwrapped output sideways: its fling, the block, how far (dp) and the most. */
  private val sider = OverScroller(context)
  private var sideBlock = 0L
  private var side = 0f
  private var sideMost = 0f
  /** The drag under way moves that output, not the document. */
  private var sideways = false
  private val config = ViewConfiguration.get(context)
  private val main = Handler(Looper.getMainLooper())
  private var velocity: VelocityTracker? = null
  private var core = 0L
  /** The core handle (RiftCore.nativeNew), 0 while there is no surface; RiftConnModule attaches it. */
  internal val coreHandle: Long get() = core
  /**
   * Counts the cores this view made: a new core can reuse the freed one's address, so the
   * watcher tells them apart by this, not by the handle.
   */
  internal var coreEpoch = 0
    private set
  private var demoRows = 0
  private var palette: String? = null
  private var generation = 0L
  private val density = context.resources.displayMetrics.density
  /** Points (dp) from the document's top and left. */
  private var offset = 0f
  private var offsetX = 0f
  /** Pinch zoom over the fitted size, 0.6–2.0. */
  private var zoom = 1f
  private var following = true
  /** The cursor's document row last shown (a program held tall); -1: none yet. */
  private var cursorRow = -1
  /** The size (dp) the view was last laid out at (`keepBottomEdge`); 0: not yet. */
  private var laidWidth = 0f
  private var laidHeight = 0f

  /**
   * A program held tall: the finger left the view away from its cursor. The cursor moving then
   * never pulls the view back (the person is reading); a finger that brings it into view ends it.
   */
  private var awayFromCursor = false
  private var dragging = false
  /** `dropGesture` ended the finger's drag: its rest does nothing. */
  private var dropped = false

  // the finger that went down on a fling in flight: it stops the fling and taps nothing (no
  // keyboard, no click for the program)
  private var stoppedFling = false
  private var lastX = 0f
  private var lastY = 0f
  private var downX = 0f
  private var downY = 0f
  /** The handle a finger holds (0 start, 1 end), or -1. */
  private var heldEnd = -1
  private var holding = false
  private var pinching = false
  /** Between the scale detector's begin and end: the cells draw larger, laid out on lift. */
  private var scaling = false
  private var dirty = true
  private var posted = false
  private var lastFrame = 0L
  private var wasMoving = false
  private var lastStats = 0L
  /** The last turn of a running block's ring: one round a second, 20 steps of it. */
  private var lastSpin = 0L
  private var hitches = 0L
  private var ticks = 0L
  private var refresh = 60f
  private var firstRow = -1
  private var firstTop = 0f
  /**
   * A full-screen program at its own size: drags and flings move [wheelY], a free runway, and
   * its movement is sent as wheel steps (JS sends them as `scroll`), not local scrolling.
   */
  private var wheelMode = false
  private var wheelY = 0f
  /** A full-screen program shows: pulls past the document's ends turn its wheel. */
  private var altScreen = false
  private var lastWheelY = 0f
  private var wheelPending = 0f
  private var lastWheel = 0L

  init {
    surface.holder.addCallback(this)
    addView(surface)
    refresh = context.display?.refreshRate ?: 60f
    isFocusable = true
  }

  private val back = object : OnBackPressedCallback(false) {
    override fun handleOnBackPressed() = clearSelection()
  }

  override fun onAttachedToWindow() {
    super.onAttachedToWindow()
    (appContext.currentActivity as? ComponentActivity)?.onBackPressedDispatcher?.addCallback(back)
  }

  override fun onDetachedFromWindow() {
    back.remove()
    super.onDetachedFromWindow()
  }

  fun setDemoRows(rows: Int) {
    demoRows = rows
    if (core != 0L && rows > 0) {
      RiftCore.nativeFeedDemo(core, rows)
      invalidateFrame()
    }
  }

  private var demoFullScreen = false

  /** Settings › Haptics: false, a hold that selects a word gives no tick. */
  var haptics = true

  /** Spike only: a full-screen program's screen over the demo. */
  fun setDemoFullScreen(on: Boolean) {
    if (on == demoFullScreen) return
    demoFullScreen = on
    if (core != 0L) {
      RiftCore.nativeFeedDemoFullScreen(core, on)
      invalidateFrame()
    }
  }

  fun setPalette(tokens: String?) {
    palette = tokens
    // none is the default theme
    if (core != 0L && !RiftCore.nativeSetPalette(core, tokens ?: "")) {
      Log.w("rift-term", "palette did not parse: $tokens")
    }
    invalidateFrame()
  }

  /**
   * What lines wider than the view do ("auto", "wrap", "scroll"), and how many times the app chose
   * that: a new count ends the blocks' own switches.
   */
  var longLines = "auto"
    set(v) {
      if (v == field) return
      field = v
      applyLongLines()
    }
  var longLinesAsked = 0
    set(v) {
      if (v == field) return
      field = v
      applyLongLines()
    }

  private fun applyLongLines() {
    if (core == 0L) return
    sider.forceFinished(true)
    RiftCore.nativeSetScroll(core, docScroll())
    val mode = when (longLines) {
      "wrap" -> 1
      "scroll" -> 2
      else -> 0
    }
    keepRow(RiftCore.nativeSetLongLines(core, mode, longLinesAsked))
  }

  /** The rows wrapped again: scrolled to [y], unless the view follows the newest output. */
  private fun keepRow(y: Float) {
    if (!wheelMode && !altScreen && !following) {
      offset = y.coerceIn(0f, maxOffset())
      following = offset >= maxOffset() - 2
    }
    clampOffsets()
    // the rows moved under a screen reader
    firstRow = -1
    invalidateFrame()
  }

  private var stallMs = 0

  fun setStall(ms: Int) {
    stallMs = ms
    if (core != 0L) RiftCore.nativeSetStall(core, ms)
  }

  override fun onLayout(changed: Boolean, l: Int, t: Int, r: Int, b: Int) {
    surface.layout(0, 0, r - l, b - t)
  }

  private fun widthDp() = width / density
  private fun heightDp() = height / density

  override fun surfaceCreated(holder: SurfaceHolder) {
    rebuild()
  }

  override fun surfaceChanged(holder: SurfaceHolder, format: Int, w: Int, h: Int) {
    if (core == 0L) rebuild() else {
      // the place at the bottom edge, before another width wraps the rows again
      RiftCore.nativeSetScroll(core, docScroll())
      RiftCore.nativeHoldPlace(core, laidHeight)
      RiftCore.nativeResize(core, w / density, h / density, density)
      fit()
      keepBottomEdge()
    }
    laidWidth = w / density
    laidHeight = h / density
    invalidateFrame()
  }

  /**
   * The view's size changed (the key panel, the keyboard, the controls under them, a turn of the
   * phone) while it was not following: the rows at its bottom edge stay there. Keeping the top edge instead put
   * the newest rows (an agent's message box) under the panel, the view showing the middle.
   */
  private fun keepBottomEdge() {
    val now = heightDp()
    val same = laidHeight == now && laidWidth == widthDp()
    if (wheelMode || following || laidHeight <= 0f || same || dragging || !scroller.isFinished) return
    offset = (RiftCore.nativePlace(core) - now).coerceIn(0f, maxOffset())
    // within two rows of the newest output (a drag that stopped just short of it): following
    // again, else the rows the program draws once it is resized came in under the bottom edge
    if (maxOffset() - offset <= 2 * RiftCore.nativeRowHeight(core)) {
      following = true
      offset = maxOffset()
    }
  }

  override fun surfaceDestroyed(holder: SurfaceHolder) {
    if (core != 0L) {
      RiftCore.nativeFree(core)
      core = 0L
    }
  }

  private fun rebuild() {
    val holder = surface.holder
    if (!holder.surface.isValid || width == 0 || height == 0) return
    if (core != 0L) RiftCore.nativeFree(core)
    core = RiftCore.nativeNew(holder.surface, widthDp(), heightDp(), density, 13f)
    if (core == 0L) {
      Log.e("rift-term", "the GPU view could not start")
      return
    }
    coreEpoch += 1
    RiftCore.nativeSetFps(core, refresh)
    RiftCore.nativeSetStall(core, stallMs)
    RiftCore.nativeSetPlatformEmoji(core, true)
    RiftCore.nativeSetPalette(core, palette ?: "")
    zoom = zoomProp.coerceIn(0.6f, 2f)
    if (demoRows > 0) RiftCore.nativeFeedDemo(core, demoRows)
    if (demoFullScreen) RiftCore.nativeFeedDemoFullScreen(core, true)
    applyLongLines()
    fit()
    invalidateFrame()
  }

  /**
   * The size the computer was asked to give the program (feature `fit`): its columns (0: none)
   * counted at `fitFont` dp for zoom 1. While the pane is within them the cells are drawn at that
   * size times the zoom (`nativeFontSizeFor`), not fitted to the width and zoomed again.
   */
  private var fitCols = 0
  private var fitFont = 0f

  fun setFit(cols: Int, font: Float) {
    if (cols == fitCols && font == fitFont) return
    fitCols = cols
    fitFont = font
    fit()
  }

  fun fitColsNow() = fitCols

  fun fitFontNow() = fitFont

  /**
   * The size to draw at for zoom `z`: shell output's own (it wraps to the view); a full-screen
   * program's fitted to its columns, or the size the computer counted them at.
   */
  private fun fontSize(z: Float): Float = RiftCore.nativeFontSizeFor(core, z, fitFont, fitCols)

  /** Draw at that size for the pinch zoom. */
  private fun fit() {
    if (core == 0L) return
    // a pinch under way lays the cells out when it ends
    if (!scaling) RiftCore.nativeSetFontSize(core, fontSize(zoom))
    clampOffsets()
  }

  private fun maxOffset(): Float =
    if (core == 0L) 0f else (RiftCore.nativeContentHeight(core) - heightDp()).coerceAtLeast(0f)

  /**
   * A program held tall works where its cursor is, not at the bottom of its thousand rows (a pager
   * at its page's top: `nativeCursorRow`): when that row moved (or the program came), the view
   * scrolls just enough to show it. Never under the finger.
   */
  private fun showCursor() {
    val row = RiftCore.nativeCursorRow(core)
    if (row == cursorRow || dragging || !scroller.isFinished || awayFromCursor) return
    cursorRow = row
    RiftCore.nativeSetScroll(core, offset)
    val h = RiftCore.nativeRowHeight(core)
    val top = RiftCore.nativeRowTop(core, row) + offset
    var to = offset
    if (top < offset) {
      to = top - 2 * h
    } else if (top + h > offset + heightDp()) {
      to = top + 3 * h - heightDp()
    }
    to = to.coerceIn(0f, maxOffset())
    // the document's end shows the row: rest there, following (three rows under the row
    // stopped a pad short of it: ↓ shown, the footer cut)
    if (to > offset && top >= maxOffset() && top + h <= maxOffset() + heightDp()) to = maxOffset()
    following = to >= maxOffset() - 2
    offset = to
  }

  /** Where a finger left a program held tall: its cursor in view (follow it again) or not. */
  private fun noteCursorShown() {
    if (!altScreen || wheelMode || core == 0L) {
      awayFromCursor = false
      return
    }
    RiftCore.nativeSetScroll(core, offset)
    val row = RiftCore.nativeCursorRow(core)
    val top = RiftCore.nativeRowTop(core, row) + offset
    val h = RiftCore.nativeRowHeight(core)
    awayFromCursor = top < offset || top + h > offset + heightDp()
    // shown: what it does next is followed from here
    if (!awayFromCursor) cursorRow = row
  }

  /** The document's offset: the scroll position, or a full-screen program's screen, bottom-aligned. */
  private fun docScroll(): Float = if (wheelMode) maxOffset() else offset

  private fun maxOffsetX(): Float =
    if (core == 0L) 0f else (RiftCore.nativeContentWidth(core) - widthDp()).coerceAtLeast(0f)

  private fun clampOffsets() {
    offset = if (following) maxOffset() else offset.coerceIn(0f, maxOffset())
    offsetX = offsetX.coerceIn(0f, maxOffsetX())
  }

  private fun invalidateFrame() {
    dirty = true
    if (!posted) {
      posted = true
      Choreographer.getInstance().postFrameCallback(this)
    }
  }

  private fun copy(text: String?) {
    if (text.isNullOrEmpty()) return
    val clipboard = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
    clipboard.setPrimaryClip(ClipData.newPlainText("Terminal", text))
    onCopy(mapOf("text" to text))
  }

  private fun syncSelection() {
    val on = core != 0L && RiftCore.nativeHasSelection(core)
    back.isEnabled = on
    if (on != selecting) {
      selecting = on
      onSelection(mapOf("on" to on))
    }
  }

  /** The selection grown to whole words (`kind` "word") or rows ("line"), copied. */
  fun widen(kind: String) {
    if (core == 0L) return
    copy(RiftCore.nativeWidenSelection(core, kind == "line"))
    syncSelection()
    invalidateFrame()
  }

  /** The zoom the app keeps: applied around the view's centre. */
  fun setZoom(z: Float) {
    zoomProp = z
    if (core != 0L && abs(z - zoom) > 0.001f) zoomTo(z, widthDp() / 2, heightDp() / 2)
  }

  fun clearSelection() {
    if (core == 0L) return
    RiftCore.nativeClearSelection(core)
    syncSelection()
    invalidateFrame()
  }

  fun selectAll() {
    if (core == 0L) return
    copy(RiftCore.nativeSelectAll(core))
    syncSelection()
    invalidateFrame()
  }

  /** The rows on screen, as a screen reader's "Copy the screen" gives them. */
  fun copyScreen() {
    if (core == 0L) return
    val rows = RiftCore.nativeVisibleRows(core)
    val first = (rows shr 32).toInt()
    val last = rows.toInt()
    copy((first until last).joinToString("\n") { RiftCore.nativeRowText(core, it) ?: "" }.trimEnd())
  }

  // -- touch --------------------------------------------------------------

  private val hold = Runnable {
    if (core == 0L || dragging || pinching) return@Runnable
    holding = true
    val text = RiftCore.nativeSelectWordAt(core, downX / density, downY / density)
    if (text != null) {
      if (haptics) performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
      copy(text)
    }
    syncSelection()
    invalidateFrame()
  }

  private val scale = ScaleGestureDetector(context, object : ScaleGestureDetector.SimpleOnScaleGestureListener() {
    override fun onScaleBegin(d: ScaleGestureDetector): Boolean {
      pinching = true
      scaling = true
      main.removeCallbacks(hold)
      scroller.forceFinished(true)
      return true
    }

    override fun onScale(d: ScaleGestureDetector): Boolean {
      focusX = d.focusX / density
      focusY = d.focusY / density
      zoomTo(zoom * d.scaleFactor, focusX, focusY, live = true)
      return true
    }

    override fun onScaleEnd(d: ScaleGestureDetector) = endScale()
  }).apply {
    // a double tap resets the zoom; it never starts a one-finger zoom
    isQuickScaleEnabled = false
  }

  private var focusX = 0f
  private var focusY = 0f

  /** The fingers lifted: lay the cells out once, at the new size. */
  private fun endScale() {
    if (!scaling) return
    scaling = false
    zoomTo(zoom, focusX, focusY)
    onZoom(mapOf("zoom" to zoom.toDouble()))
  }

  private val taps = GestureDetector(context, object : GestureDetector.SimpleOnGestureListener() {
    override fun onDoubleTap(e: MotionEvent): Boolean {
      if (switched(e.x / density, e.y / density)) return true
      zoomTo(1f, e.x / density, e.y / density)
      onZoom(mapOf("zoom" to zoom.toDouble()))
      return true
    }

    override fun onSingleTapConfirmed(e: MotionEvent): Boolean {
      if (!stoppedFling) tap(e.x / density, e.y / density)
      return true
    }
  }).apply { setIsLongpressEnabled(false) }

  /**
   * Zoom keeping the document's row under (fx, fy) where it is (the rows wrap again). Live (the fingers still down),
   * the laid-out cells are drawn larger; otherwise they are laid out at the new size.
   */
  private fun zoomTo(z: Float, fx: Float, fy: Float, live: Boolean = false) {
    if (core == 0L) return
    val next = z.coerceIn(0.6f, 2f)
    RiftCore.nativeSetScroll(core, docScroll())
    RiftCore.nativeHoldPlace(core, fy)
    val oldW = RiftCore.nativeContentWidth(core)
    zoom = next
    val size = fontSize(zoom)
    if (live) {
      RiftCore.nativeSetPreview(core, size / RiftCore.nativeFontSize(core))
    } else {
      RiftCore.nativeSetPreview(core, 1f)
      RiftCore.nativeSetFontSize(core, size)
    }
    val w = RiftCore.nativeContentWidth(core)
    offset = RiftCore.nativePlace(core) - fy
    if (oldW > 0) offsetX = (offsetX + fx) * w / oldW - fx
    // following new output, the bottom stays in view (clampOffsets)
    clampOffsets()
    invalidateFrame()
  }

  /** A tap on a block's switch: its long lines wrap, or no longer do; the row at the top stays. */
  private fun switched(x: Float, y: Float): Boolean {
    if (core == 0L) return false
    val at = RiftCore.nativeSwitchWrapAt(core, x, y)
    if (at < 0) return false
    following = false
    keepRow(at)
    return true
  }

  private fun tap(x: Float, y: Float) {
    if (core == 0L || switched(x, y)) return
    if (RiftCore.nativeHasSelection(core)) {
      clearSelection()
      return
    }
    val url = RiftCore.nativeLinkAt(core, x, y)
    if (url != null) {
      onLink(mapOf("url" to url))
      return
    }
    // a command block's header: the tap selects the block (or unselects it)
    if (!altScreen && RiftCore.nativeSelectBlockAt(core, x, y)) {
      invalidateFrame()
      return
    }
    val cell = RiftCore.nativeScreenCellAt(core, x, y)
    onTapCell(
      mapOf(
        "row" to (cell shr 32).toInt(), "col" to cell.toInt(), "x" to x, "y" to y,
        "fullScreen" to wheelMode, "altScreen" to altScreen,
      ),
    )
  }

  @SuppressLint("ClickableViewAccessibility")
  override fun onTouchEvent(e: MotionEvent): Boolean {
    if (core == 0L) return true
    scale.onTouchEvent(e)
    if (heldEnd < 0 && !holding) taps.onTouchEvent(e)
    if (velocity == null) velocity = VelocityTracker.obtain()
    velocity?.addMovement(e)
    when (e.actionMasked) {
      MotionEvent.ACTION_DOWN -> {
        stoppedFling = !scroller.isFinished || !sider.isFinished
        scroller.forceFinished(true)
        sider.forceFinished(true)
        sideways = false
        lastX = e.x
        lastY = e.y
        downX = e.x
        downY = e.y
        dragging = false
        dropped = false
        holding = false
        pinching = false
        heldEnd = RiftCore.nativeHandleAt(core, e.x / density, e.y / density)
        // a hold on a block's switch selects nothing
        if (heldEnd < 0 && switches().none { it.area.contains(e.x.toInt(), e.y.toInt()) }) main.postDelayed(hold, 450)
        parent?.requestDisallowInterceptTouchEvent(true)
      }
      MotionEvent.ACTION_POINTER_DOWN -> {
        // two fingers pinch: no drag, no hold, and a drag already under way stops
        main.removeCallbacks(hold)
        if (heldEnd < 0) {
          pinching = true
          dragging = false
        }
      }
      MotionEvent.ACTION_MOVE -> {
        if (heldEnd >= 0) {
          heldEnd = RiftCore.nativeDragHandle(core, heldEnd, e.x / density, e.y / density)
          invalidateFrame()
          return true
        }
        if (pinching || holding || dropped) return true
        val dx = lastX - e.x
        val dy = lastY - e.y
        if (!dragging && (abs(e.x - downX) > config.scaledTouchSlop || abs(e.y - downY) > config.scaledTouchSlop)) {
          dragging = true
          main.removeCallbacks(hold)
          // sideways on a block's unwrapped output: the drag is that output's to its end
          val b = RiftCore.nativeSideUnder(core, downY / density)
          if (b != null && abs(e.x - downX) > 1.5f * abs(e.y - downY)) {
            sideways = true
            sideBlock = b[0].toLong()
            side = b[1].toFloat()
            sideMost = b[2].toFloat()
          }
        }
        if (dragging && sideways) {
          moveSide(side + dx / density)
          lastX = e.x
          lastY = e.y
          invalidateFrame()
        } else if (dragging) {
          following = false
          if (wheelMode) {
            wheelY += dy / density
          } else {
            val want = offset + dy / density
            offset = want.coerceIn(0f, maxOffset())
            // a held-tall program: pulled past an end, its wheel turns
            // (past the bottom toward the newest: down, negative lines)
            if (altScreen) wheelPending -= (want - offset) / RiftCore.nativeRowHeight(core).coerceAtLeast(1f)
          }
          offsetX = (offsetX + dx / density).coerceIn(0f, maxOffsetX())
          lastX = e.x
          lastY = e.y
          invalidateFrame()
        }
      }
      MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
        main.removeCallbacks(hold)
        if (heldEnd >= 0) {
          heldEnd = -1
          copy(RiftCore.nativeEndDrag(core))
          syncSelection()
        } else if (dragging && !pinching) {
          velocity?.computeCurrentVelocity(1000, config.scaledMaximumFlingVelocity.toFloat())
          val vy = -(velocity?.yVelocity ?: 0f)
          val vx = -(velocity?.xVelocity ?: 0f)
          if (sideways) {
            if (abs(vx) > config.scaledMinimumFlingVelocity) {
              sider.fling((side * density).toInt(), 0, vx.toInt(), 0, 0, (sideMost * density).toInt(), 0, 0)
            }
          } else if (wheelMode && abs(vy) > config.scaledMinimumFlingVelocity) {
            // the runway has no ends: the fling runs its course as wheel steps
            scroller.fling(
              0, (wheelY * density).toInt(), 0, vy.toInt(),
              0, 0, -RUNWAY, RUNWAY,
            )
          } else if (wheelMode) {
            // no fling
          } else if (abs(vy) > config.scaledMinimumFlingVelocity || abs(vx) > config.scaledMinimumFlingVelocity) {
            scroller.fling(
              (offsetX * density).toInt(), (offset * density).toInt(), vx.toInt(), vy.toInt(),
              0, (maxOffsetX() * density).toInt(), 0, (maxOffset() * density).toInt(), 0, (height / 8),
            )
          } else {
            following = offset >= maxOffset() - 2
            noteCursorShown()
          }
        }
        velocity?.recycle()
        velocity = null
        dragging = false
        holding = false
        if (e.actionMasked == MotionEvent.ACTION_UP) pinching = false
        invalidateFrame()
      }
    }
    return true
  }

  /**
   * End the drag or the fling under way: the document it moved is gone (a program came, went or got
   * another size). The finger's rest does nothing.
   */
  private fun dropGesture() {
    if (dragging) dropped = true
    dragging = false
    scroller.forceFinished(true)
  }

  private fun moveSide(x: Float) {
    side = x.coerceIn(0f, sideMost)
    RiftCore.nativeSetSide(core, sideBlock, side)
  }

  // -- screen readers: one virtual node per row on screen -------------------

  private val rows = object : ExploreByTouchHelper(this) {
    override fun getVirtualViewAt(x: Float, y: Float): Int {
      if (core == 0L) return INVALID_ID
      switches().forEachIndexed { i, s -> if (s.area.contains(x.toInt(), y.toInt())) return SWITCHES + i }
      val (first, last) = shown()
      for (r in first until last) {
        // a wrapped row and a block's header are several drawn rows tall, a hidden row none
        if (y / density >= RiftCore.nativeRowTop(core, r) && y / density < RiftCore.nativeRowBottom(core, r)) return r
      }
      return INVALID_ID
    }

    override fun getVisibleVirtualViews(ids: MutableList<Int>) {
      if (core == 0L) return
      val (first, last) = shown()
      for (r in first until last) if (RiftCore.nativeRowLabel(core, r) != null) ids.add(r)
      for (i in switches().indices) ids.add(SWITCHES + i)
    }

    override fun onPopulateNodeForVirtualView(id: Int, node: AccessibilityNodeInfoCompat) {
      if (id >= SWITCHES) {
        val s = switches().getOrNull(id - SWITCHES)
        node.className = "android.widget.Switch"
        node.text = "Wrap lines, ${s?.command ?: ""}"
        node.isCheckable = true
        node.isChecked = s?.wraps == true
        node.addAction(AccessibilityNodeInfoCompat.AccessibilityActionCompat.ACTION_CLICK)
        @Suppress("DEPRECATION")
        node.setBoundsInParent(s?.area ?: Rect(0, 0, 1, 1))
        return
      }
      val text = if (core == 0L) "" else RiftCore.nativeRowLabel(core, id)?.trimEnd() ?: ""
      node.text = text.ifEmpty { "blank" }
      val top = if (core == 0L) 0f else RiftCore.nativeRowTop(core, id)
      val bottom = if (core == 0L) 1f else RiftCore.nativeRowBottom(core, id)
      @Suppress("DEPRECATION")
      node.setBoundsInParent(
        Rect(0, (top * density).toInt().coerceAtLeast(0), width, (bottom * density).toInt().coerceIn(1, height)),
      )
      node.addAction(AccessibilityNodeInfoCompat.AccessibilityActionCompat(R_COPY_SCREEN, "Copy the screen"))
    }

    override fun onPerformActionForVirtualView(id: Int, action: Int, args: Bundle?): Boolean {
      if (id >= SWITCHES && action == AccessibilityNodeInfoCompat.ACTION_CLICK) {
        val area = switches().getOrNull(id - SWITCHES)?.area ?: return false
        if (!switched(area.exactCenterX() / density, area.exactCenterY() / density)) return false
        invalidateVirtualView(id)
        return true
      }
      if (action != R_COPY_SCREEN) return false
      copyScreen()
      return true
    }
  }

  init {
    ViewCompat.setAccessibilityDelegate(this, rows)
    ViewCompat.addAccessibilityAction(this, "Copy the screen") { _, _ ->
      copyScreen()
      true
    }
  }

  /** A block's wrap switch in view, where a finger reaches it (px). */
  private class Switch(val area: Rect, val wraps: Boolean, val command: String)

  private fun switches(): List<Switch> {
    if (core == 0L) return emptyList()
    return generateSequence(0) { it + 1 }.map { RiftCore.nativeSwitch(core, it) }.takeWhile { it != null }.map { s ->
      val f = s!!.split(' ', limit = 6)
      val px = f.take(4).map { (it.toFloat() * density).toInt() }
      Switch(Rect(px[0], px[1], px[2], px[3]), f[4] == "1", f[5])
    }.toList()
  }

  private fun shown(): Pair<Int, Int> {
    val r = RiftCore.nativeVisibleRows(core)
    return Pair((r shr 32).toInt(), r.toInt())
  }

  override fun dispatchHoverEvent(e: MotionEvent): Boolean =
    rows.dispatchHoverEvent(e) || super.dispatchHoverEvent(e)

  private fun a11yOn(): Boolean =
    (context.getSystemService(Context.ACCESSIBILITY_SERVICE) as AccessibilityManager).isTouchExplorationEnabled

  // -- frames ---------------------------------------------------------------

  /** `onScreen` when the screen changed: at once when a full-screen program comes or goes, else at most 4 a second. */
  private fun tellScreen(now: Long) {
    if (generation == screenGen) return
    val switched = altScreen != screenAlt || wheelMode != screenWheel || screenGen == Long.MIN_VALUE
    if (!switched && now - lastScreen < SCREEN_EVERY_NS) return
    screenGen = generation
    lastScreen = now
    screenAlt = altScreen
    screenWheel = wheelMode
    val text = RiftCore.nativeScreenText(core, SCREEN_ROWS) ?: ""
    onScreen(mapOf("alt" to altScreen, "wheel" to wheelMode, "text" to text))
  }

  override fun doFrame(frameTimeNanos: Long) {
    posted = false
    if (core == 0L) return
    val gen = RiftCore.nativeGeneration(core)
    if (gen != generation) {
      generation = gen
      // the pane's columns may have changed
      fit()
      val alt = RiftCore.nativeAltScreen(core)
      val left = altScreen && !alt
      altScreen = alt
      val m = RiftCore.nativeWheelMode(core)
      if (m != wheelMode) {
        wheelMode = m
        wheelPending = 0f
        dropGesture()
        // back from a full-screen program, or one taken from the computer: at the end, following
        cursorRow = -1
        following = true
        awayFromCursor = false
      }
      if (left) {
        // back from a program held tall: at the end, following
        dropGesture()
        cursorRow = -1
        following = true
        awayFromCursor = false
      }
      if (following) offset = maxOffset()
      if (alt && !wheelMode) showCursor()
      syncSelection()
      dirty = true
    }
    tellScreen(frameTimeNanos)
    val flinging = scroller.computeScrollOffset()
    if (flinging && wheelMode) {
      wheelY = scroller.currY / density
    } else if (flinging) {
      offset = scroller.currY / density
      offsetX = scroller.currX / density
      dirty = true
      if (scroller.isFinished) {
        following = offset >= maxOffset() - 2
        noteCursorShown()
      }
    }
    val gliding = sider.computeScrollOffset()
    if (gliding) {
      moveSide(sider.currX / density)
      dirty = true
    }
    val moving = flinging || gliding || dragging
    if (wheelMode || altScreen) {
      if (wheelMode) {
        // down the runway is toward the newest: wheel down (negative lines)
        wheelPending -= (wheelY - lastWheelY) / RiftCore.nativeRowHeight(core).coerceAtLeast(1f)
      }
      lastWheelY = wheelY
      // at most 40 messages a second, 50 lines each (the protocol's limits)
      if (abs(wheelPending) >= 1f && frameTimeNanos - lastWheel >= 25_000_000L) {
        val n = wheelPending.toInt().coerceIn(-50, 50)
        wheelPending -= n
        lastWheel = frameTimeNanos
        onWheel(mapOf("lines" to n))
      }
      if (abs(wheelPending) >= 1f) dirty = true
    }
    // a gap counts only between two frames of one movement
    if (moving && wasMoving && lastFrame > 0) {
      ticks++
      val budget = 1_000_000_000f / refresh
      if (frameTimeNanos - lastFrame > 1.5f * budget) hitches++
    }
    wasMoving = moving
    lastFrame = frameTimeNanos
    if (frameTimeNanos - lastSpin >= 50_000_000L && ValueAnimator.areAnimatorsEnabled()) {
      lastSpin = frameTimeNanos
      if (RiftCore.nativeSpin(core, (frameTimeNanos % 1_000_000_000L) / 1e9f)) dirty = true
    }
    if (dirty) {
      dirty = false
      RiftCore.nativeSetScroll(core, docScroll())
      RiftCore.nativeSetScrollX(core, offsetX)
      RiftCore.nativeRender(core)
      // emoji the frame met for the first time: draw them, then the frame again
      if (EmojiRaster.answer(core)) dirty = true
      if (!moving && a11yOn()) {
        val first = shown().first
        // short output sits at the view's bottom: its rows move while the first one stays
        val top = RiftCore.nativeRowTop(core, first)
        if (first != firstRow || top != firstTop) {
          firstRow = first
          firstTop = top
          rows.invalidateRoot()
        }
      }
    }
    if (frameTimeNanos - lastStats > 1_000_000_000L) {
      lastStats = frameTimeNanos
      val s = RiftCore.nativeStats(core)
      Log.i(
        "rift-term",
        "frames=${s[0].toLong()} slow=${s[1].toLong()} last_ms=${s[2]} max_ms=${s[3]} hitches=$hitches scroll_ticks=$ticks offset=$offset content=${RiftCore.nativeContentHeight(core)}",
      )
      onStats(
        mapOf(
          "frames" to s[0].toDouble(), "slow" to s[1].toDouble(),
          "lastMs" to s[2].toDouble(), "maxMs" to s[3].toDouble(),
          "hitches" to hitches.toDouble(), "scrollTicks" to ticks.toDouble(),
          "fps" to refresh.toDouble(), "offset" to offset.toDouble(),
          "contentHeight" to RiftCore.nativeContentHeight(core).toDouble(),
        ),
      )
    }
    // every vsync, idle too: a streamed pane changes on the core's own
    // thread, and its bytes show on the next frame (as iOS's display link)
    if (moving || dirty) invalidateFrame() else {
      posted = true
      Choreographer.getInstance().postFrameCallback(this)
    }
  }

  private companion object {
    /** The "Copy the screen" action's id on each row node. */
    const val R_COPY_SCREEN = 0x52_49_46_54

    /** The wrap switches' virtual ids, after every row's. */
    const val SWITCHES = 0x4000_0000

    /** The wheel runway's reach either way, in pixels. */
    const val RUNWAY = 100_000_000

    /** At most 4 `onScreen` a second while the screen changes. */
    const val SCREEN_EVERY_NS = 250_000_000L

    /** Rows of the screen `onScreen` carries (a program held tall draws 1000). */
    const val SCREEN_ROWS = 120
  }
}
