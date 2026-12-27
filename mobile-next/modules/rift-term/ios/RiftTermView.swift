import ExpoModulesCore
import QuartzCore
@_implementationOnly import RiftMobileCore
import UIKit

/// The layer the Rust core draws into with wgpu (Metal).
final class MetalHostView: UIView {
  override class var layerClass: AnyClass { CAMetalLayer.self }
}

/// The terminal: rows and history live in the Rust core, which draws them;
/// an invisible UIScrollView over the drawing gives the platform's own
/// scrolling (momentum, rubber band, scroll-to-top) and its offset is all
/// a frame needs. Nothing here waits on JS or the network.
///
/// Touch: drag and fling scroll (sideways too when the pane is wider than
/// the view, or one block's output alone when its long lines do not wrap), a
/// tap on a block's switch wraps its long lines or no longer does, pinch zooms (double tap resets), a 0.45 s hold selects the
/// word and a drag on from it extends the selection, the handles move the
/// selection's ends (the system's loupe magnifies under the finger while
/// either drags), and a tap clears a selection, opens a link or reaches JS
/// as a cell (mouse or keyboard). The system's edit menu stands over a
/// selection (`menuActions`): JS copies, inserts and finds it (`onMenu`), the rest is done here.
final class RiftTermView: ExpoView, UIScrollViewDelegate, UIGestureRecognizerDelegate, UIEditMenuInteractionDelegate {
  let onStats = EventDispatcher()
  let onLink = EventDispatcher()
  let onTapCell = EventDispatcher()
  let onCopy = EventDispatcher()
  let onWheel = EventDispatcher()
  /// What shows: a full-screen program (alt), its wheel mode, and the screen's text.
  let onScreen = EventDispatcher()
  /// The pinch zoom settled (the fingers lifted, a double tap): `zoom`, 0.6–2.
  let onZoom = EventDispatcher()
  /// The selection: `on`, its text and its box in view points (`left`, `top`, `right`,
  /// `bottom`), told when it begins, changes, moves (a scroll, a zoom) and ends.
  let onSelection = EventDispatcher()
  /// An item of the selection's menu for JS: `action` "copy", "insert" or "find".
  let onMenu = EventDispatcher()
  /// What the selection's menu offers ("copy", "insert", "find", "all"), in its order; empty: no menu.
  var menuActions: [String] = []
  /// The app theme's look: the menu, Share and Look Up take it, not the phone's own.
  var dark = true {
    didSet { overrideUserInterfaceStyle = dark ? .dark : .light }
  }
  /// The view left the newest output (`away` true: a finger scrolled up) or came back to it.
  let onFollow = EventDispatcher()
  /// Two fingers swiped sideways: `dir` 1 leftward (the next tab), -1 rightward (the previous).
  let onTabSwipe = EventDispatcher()
  /// Find's matches: `count`, and `current` (1-based; 0 with none), told when either changes.
  let onFindResult = EventDispatcher()
  /// Find's query (empty: Find closed, no marks): every match tinted, the current one solid.
  var findQuery: String = "" {
    didSet { if findQuery != oldValue { runFind() } }
  }
  /// Find's count and current match as last told; when output last made it look again.
  private var toldFind: (UInt32, UInt32) = (.max, .max)
  private var findStale = false
  private var lastFindRefresh: CFTimeInterval = 0
  /// The matches the last find or refresh counted.
  private var foundCount: UInt32 = 0
  private var selecting = false
  /// The selection as last told: its text and box.
  private var selectedText = ""
  private var toldBox: [Float] = []
  private var lastBoxTold: CFTimeInterval = 0
  /// Away from the newest output, as last told (`onFollow`).
  private var toldAway = false
  /// The end a hold's drag moves (0 start, 1 end; they swap when one passes the other).
  private var holdEnd: Int32 = 1
  /// The system's magnifier over a dragged selection (UITextLoupeSession, iOS 17).
  private var loupe: AnyObject?

  /// The system's menu over the selection, and what Share or Look Up shows.
  private lazy var editMenu = UIEditMenuInteraction(delegate: self)
  private weak var presented: UIViewController?

  private let host = MetalHostView()
  private let scroller = TermScroller()
  private let spacer = UIView()
  /// Moves one block's unwrapped output sideways (`sideBlock`).
  private let sider = SideScroller()
  private var sideBlock: UInt64 = 0
  private var core: OpaquePointer?
  /// The core (rift_view_new_metal), nil while there is no layer size; RiftConnModule attaches it.
  var coreHandle: OpaquePointer? { core }
  /// Counts the cores this view made: a new core can reuse the freed one's address, so the
  /// watcher tells them apart by this, not by the pointer.
  private(set) var coreEpoch = 0
  private var link: CADisplayLink?
  private var dirty = true
  private var generation: UInt64 = 0
  private var lastStats = CACurrentMediaTime()
  private var lastTick: CFTimeInterval = 0
  /// The last turn of a running block's ring: one round a second, 20 steps of it.
  private var lastSpin: CFTimeInterval = 0
  /// Display-link intervals longer than 1.5 frames: frames the screen
  /// showed twice while it scrolled (what a person sees as a stutter).
  private var hitches: UInt64 = 0
  private var ticks: UInt64 = 0
  private var wasMoving = false
  /// Following new output: the view stays at the bottom while it grows.
  private var following = true
  /// A program held tall: the finger left the view away from its cursor.
  /// The cursor moving then never pulls the view back (the person is
  /// reading); a finger that brings the cursor into view ends it.
  private var awayFromCursor = false
  /// Pinch zoom over the fitted size, 0.6–2.0.
  private var zoom: Float = 1
  private var pinchStart: Float = 1
  /// The handle a finger holds (0 start, 1 end), or -1.
  private var heldEnd: Int32 = -1
  private var touchDown = CGPoint.zero
  private var firstRow: UInt32 = .max
  /// A full-screen program at its own size: drags and flings are wheel
  /// steps for it (sent by JS as `scroll`), the scroll view only measures
  /// them, over a tall empty runway recentred when the movement stops.
  private var wheelMode = false
  /// A full-screen program shows (also held tall): a pull past the
  /// document's ends turns its wheel.
  private var altScreen = false
  /// The cursor's document row last shown (a program held tall); .max: none yet.
  private var cursorRow: UInt32 = .max
  /// The size the view was last laid out at (`keepBottomEdge`); zero: not yet.
  private var laidSize = CGSize.zero
  /// Who waits for the view to be drawn (`drawn`), and the frames since.
  private var drawnWaiters: [Promise] = []
  private var drawnTicks = 0
  /// How far the drag has pulled past an end (points, up positive).
  private var overPull: CGFloat = 0
  /// `dropGesture` ended the drag or glide that the scroll view still reports.
  private var dropped = false
  private var wheelPending: CGFloat = 0
  private var lastWheel: CFTimeInterval = 0
  private var lastWheelOffset: CGFloat = 0
  private static let runway: CGFloat = 40_000
  /// Log the text digest with the frame stats (tests: -RiftLogDigest YES).
  private static let logDigest = UserDefaults.standard.bool(forKey: "RiftLogDigest")
  /// This view in the log lines (several terminal views can be alive at once).
  private lazy var viewId = String(UInt(bitPattern: ObjectIdentifier(self).hashValue), radix: 16)
  /// The generation the last `onScreen` described, and when it went.
  private var screenGen: UInt64 = .max
  private var lastScreen: CFTimeInterval = 0
  private var screenAlt = false
  private var screenWheel = false
  /// The pane's columns the last `onScreen` carried (the computer's, not the fit).
  private var screenCols: UInt32 = 0
  /// At most 4 `onScreen` a second while the screen changes (a change of
  /// screen at once), the last change always told.
  private static let screenEvery: CFTimeInterval = 0.25
  /// Rows of the screen `onScreen` carries (a program held tall draws 1000).
  private static let screenRows: UInt32 = 120

  private lazy var pinch = UIPinchGestureRecognizer(target: self, action: #selector(onPinch(_:)))
  private lazy var doubleTap: UITapGestureRecognizer = {
    let g = UITapGestureRecognizer(target: self, action: #selector(onDoubleTap(_:)))
    g.numberOfTapsRequired = 2
    g.delegate = self
    return g
  }()
  private lazy var singleTap: UITapGestureRecognizer = {
    let g = UITapGestureRecognizer(target: self, action: #selector(onTap(_:)))
    g.require(toFail: doubleTap)
    return g
  }()
  private lazy var hold: UILongPressGestureRecognizer = {
    let g = UILongPressGestureRecognizer(target: self, action: #selector(onHold(_:)))
    g.minimumPressDuration = 0.45
    g.delegate = self
    return g
  }()
  private lazy var handlePan: UIPanGestureRecognizer = {
    let g = UIPanGestureRecognizer(target: self, action: #selector(onHandle(_:)))
    g.delegate = self
    return g
  }()
  /// Two fingers moving sideways switch tabs; up or down they scroll the document (the scroll
  /// view's own pan, `TermScroller`). One finger never: it scrolls, holds to select.
  private lazy var tabSwipe: UIPanGestureRecognizer = {
    let g = UIPanGestureRecognizer(target: self, action: #selector(onTabSwipe(_:)))
    g.minimumNumberOfTouches = 2
    g.maximumNumberOfTouches = 2
    g.delegate = self
    return g
  }()

  /// The desktop theme's tokens (see rift_view_set_palette).
  var palette: String? {
    didSet {
      applyPalette()
      dirty = true
    }
  }
  /// The zoom the app keeps (its Text size, the last pinch): applied
  /// around the view's centre.
  var zoomProp: Float = 1 {
    didSet {
      if abs(zoomProp - zoom) > 0.001 {
        zoom(to: zoomProp, at: CGPoint(x: bounds.midX, y: bounds.midY))
      }
    }
  }
  /// The size the computer was asked to give the program (feature `fit`):
  /// its columns (0: none) counted at `fitFont` pt for zoom 1. While the
  /// pane is within them the cells are drawn at that size times the zoom
  /// (`rift_view_font_size_for`), not fitted to the width and zoomed again.
  var fitCols: Int = 0 { didSet { if fitCols != oldValue { fit() } } }
  var fitFont: Float = 0 { didSet { if fitFont != oldValue { fit() } } }
  /// What lines wider than the view do ("auto", "wrap", "scroll"), and how many times the app
  /// chose that: a new count ends the blocks' own switches.
  var longLines = "auto" { didSet { if longLines != oldValue { applyLongLines() } } }
  var longLinesAsked: Int = 0 { didSet { if longLinesAsked != oldValue { applyLongLines() } } }
  /// Benches only: every frame sleeps this long (the counters' negative
  /// control).
  var debugStallMs: Int = 0 { didSet { rift_view_set_stall(core, UInt32(max(0, debugStallMs))) } }
  /// A stored last screen (src/snapshot.rs) to paint until the computer's repaint replaces it:
  /// kept while the core is not up yet or may be built again, dropped once live output came.
  private var restoreData: Data?
  /// Settings › Haptics: false, a hold that selects a word gives no tick.
  var haptics = true
  /// Spike only: a full-screen program's screen over the demo.
  var demoFullScreen = false {
    didSet {
      if demoFullScreen != oldValue {
        rift_view_feed_demo_full_screen(core, demoFullScreen)
        dirty = true
      }
    }
  }
  var demoRows: Int = 0 {
    didSet {
      if demoRows > 0 {
        rift_view_feed_demo(core, UInt32(demoRows))
        dirty = true
      }
    }
  }

  required init(appContext: AppContext? = nil) {
    super.init(appContext: appContext)
    backgroundColor = UIColor(red: 5 / 255, green: 5 / 255, blue: 5 / 255, alpha: 1)
    host.isUserInteractionEnabled = false
    // until a new size is drawn the last frame keeps its scale, its newest rows at the bottom
    host.contentMode = .bottomLeft
    addSubview(host)
    scroller.backgroundColor = .clear
    scroller.showsVerticalScrollIndicator = true
    scroller.indicatorStyle = .white
    scroller.alwaysBounceVertical = true
    scroller.isDirectionalLockEnabled = true
    scroller.contentInsetAdjustmentBehavior = .never
    scroller.delegate = self
    scroller.addSubview(spacer)
    addSubview(scroller)
    for g in [pinch, doubleTap, singleTap, hold, handlePan, tabSwipe] as [UIGestureRecognizer] {
      scroller.addGestureRecognizer(g)
    }
    // a finger moving sideways on a block's unwrapped output moves that output, never the
    // document; a drag that began up or down stays the document's
    sider.begins = { [weak self] g in self?.beginSide(g) ?? false }
    sider.moved = { [weak self] x in
      guard let self = self else { return }
      rift_view_set_side(self.core, self.sideBlock, Float(x))
      self.dirty = true
    }
    addSubview(sider)
    scroller.addGestureRecognizer(sider.panGestureRecognizer)
    scroller.taken = { [weak self] g in self?.onSide(g) ?? false }
    // a drag that starts on a handle moves the handle, not the document
    scroller.panGestureRecognizer.require(toFail: handlePan)
    sider.panGestureRecognizer.require(toFail: handlePan)
    // two fingers up or down scroll as one does; sideways they are the tab swipe's
    // (TermScroller), and spreading or closing they pinch
    scroller.panGestureRecognizer.maximumNumberOfTouches = 2
    addInteraction(editMenu)
    // what stands over the app stands over its lock screen too: gone once the app leaves the screen
    NotificationCenter.default.addObserver(
      self, selector: #selector(leftScreen), name: UIApplication.didEnterBackgroundNotification, object: nil)
    isAccessibilityElement = false
    accessibilityCustomActions = [copyScreenAction()]
  }

  override func layoutSubviews() {
    super.layoutSubviews()
    let old = laidSize
    // the place at the bottom edge, before another width wraps the rows again
    if core != nil, old.height > 0 {
      rift_view_set_scroll(core, docScroll())
      rift_view_hold_place(core, Float(old.height))
    }
    host.frame = bounds
    scroller.frame = bounds
    if sider.frame != bounds {
      sider.frame = bounds
      sider.stop()
    }
    let scale = window?.screen.scale ?? UIScreen.main.scale
    (host.layer as? CAMetalLayer)?.contentsScale = scale
    (host.layer as? CAMetalLayer)?.drawableSize = CGSize(
      width: bounds.width * scale, height: bounds.height * scale)
    if core == nil {
      rebuild()
    } else {
      rift_view_resize(core, Float(bounds.width), Float(bounds.height), Float(scale))
      fit()
      keepBottomEdge(from: old)
      if old != bounds.size { drawInLayout() }
      dirty = true
    }
    laidSize = bounds.size
  }

  /// Draws a new size in the update that lays it out: a frame later, the old picture would show
  /// in the new frame first (a black strip where it does not reach).
  private func drawInLayout() {
    guard let core = core, window != nil, bounds.width > 0, bounds.height > 0 else { return }
    let layer = host.layer as? CAMetalLayer
    layer?.presentsWithTransaction = true
    rift_view_set_scroll(core, docScroll())
    rift_view_set_scroll_x(core, Float(scroller.contentOffset.x))
    rift_view_render(core)
    layer?.presentsWithTransaction = false
  }

  /// The view's size changed (the key panel, the keyboard, the controls under them, a turn of the
  /// phone) while it was not following: the rows at its bottom edge stay there. Keeping the top edge instead
  /// put the newest rows (an agent's message box) under the panel, the view showing the middle.
  private func keepBottomEdge(from old: CGSize) {
    guard !wheelMode, !following, old.height > 0, old != bounds.size, !scroller.isDragging,
      !scroller.isDecelerating
    else { return }
    let maxY = max(0, scroller.contentSize.height - bounds.height)
    let edge = CGFloat(rift_view_place(core))
    scroller.contentOffset.y = min(max(0, edge - bounds.height), maxY)
    // within two rows of the newest output (a drag that stopped just short of it): following
    // again, else the rows the program draws once it is resized came in under the bottom edge
    let rows = 2 * CGFloat(rift_view_row_height(core))
    if followY() - scroller.contentOffset.y <= rows {
      following = true
      scroller.contentOffset.y = followY()
    }
    tellFollow()
  }

  override func didMoveToWindow() {
    super.didMoveToWindow()
    if window == nil {
      link?.invalidate()
      link = nil
      tellDrawn()
      return
    }
    guard link == nil else { return }
    let l = CADisplayLink(target: self, selector: #selector(tick(_:)))
    let max = Float(window?.screen.maximumFramesPerSecond ?? 60)
    l.preferredFrameRateRange = CAFrameRateRange(minimum: 60, maximum: max, preferred: max)
    l.add(to: .main, forMode: .common)
    link = l
    rift_view_set_fps(core, max)
  }

  deinit {
    link?.invalidate()
    rift_view_free(core)
  }

  private func rebuild() {
    guard bounds.width > 0, bounds.height > 0 else { return }
    let scale = window?.screen.scale ?? UIScreen.main.scale
    if let old = core {
      rift_view_free(old)
      core = nil
    }
    let layer = Unmanaged.passUnretained(host.layer).toOpaque()
    core = rift_view_new_metal(
      layer, Float(bounds.width), Float(bounds.height), Float(scale), 13)
    if core == nil {
      NSLog("[rift-term] the GPU view could not start")
      return
    }
    coreEpoch += 1
    if demoRows > 0 {
      rift_view_feed_demo(core, UInt32(demoRows))
    }
    if demoFullScreen {
      rift_view_feed_demo_full_screen(core, true)
    }
    if let data = restoreData { paint(data) }
    // the system's loupe magnifies a dragged selection (beginLoupe): the core draws none
    rift_view_set_system_loupe(core, true)
    rift_view_set_stall(core, UInt32(max(0, debugStallMs)))
    zoom = min(max(zoomProp, 0.6), 2)
    rift_view_set_fps(core, Float(window?.screen.maximumFramesPerSecond ?? 60))
    applyPalette()
    applyLongLines()
    fit()
    // a core built again finds again what Find holds
    if !findQuery.isEmpty { runFind() }
    dirty = true
  }

  private func applyPalette() {
    guard let core = core else { return }
    // none is the default theme
    let tokens = palette ?? ""
    if !rift_view_set_palette(core, tokens) {
      NSLog("[rift-term] palette did not parse: %@", tokens)
    }
  }

  /// The app's choice for lines wider than the view; the row at the top stays there (at the
  /// newest output, the view stays at that).
  private func applyLongLines() {
    guard let core = core else { return }
    sider.stop()
    rift_view_set_scroll(core, docScroll())
    let mode: UInt32 = longLines == "wrap" ? 1 : longLines == "scroll" ? 2 : 0
    keepRow(rift_view_set_long_lines(core, mode, UInt32(clamping: longLinesAsked)))
  }

  /// The rows wrapped again: the document's new height, scrolled to `y` unless the view follows.
  private func keepRow(_ y: Float) {
    rowsKey.2 = .max
    dirty = true
    syncContent()
    guard !wheelMode, !altScreen, !following else { return }
    let maxY = max(0, scroller.contentSize.height - bounds.height)
    scroller.contentOffset.y = min(max(0, CGFloat(y)), maxY)
    following = atBottom()
    tellFollow()
  }

  /// The size to draw at for zoom `z`: shell output's own (it wraps to the
  /// view); a full-screen program's fitted to its columns, or the size the
  /// computer counted them at.
  private func fontSize(_ core: OpaquePointer, _ z: Float) -> Float {
    rift_view_font_size_for(core, z, fitFont, UInt32(max(0, fitCols)))
  }

  /// Draw at that size for the pinch zoom.
  private func fit() {
    guard let core = core else { return }
    // a pinch under way lays the cells out when it ends
    if pinch.state != .began && pinch.state != .changed {
      rift_view_set_font_size(core, fontSize(core, zoom))
    }
    syncContent()
  }

  /// The scroll view's content follows the document's size; while
  /// following, the view stays at its bottom.
  private func syncContent() {
    if wheelMode {
      let size = CGSize(
        width: max(CGFloat(rift_view_content_width(core)), bounds.width),
        height: bounds.height + Self.runway)
      if scroller.contentSize != size {
        scroller.contentSize = size
        spacer.frame = CGRect(origin: .zero, size: size)
        recentre()
      }
      return
    }
    let height = max(CGFloat(rift_view_content_height(core)), bounds.height)
    let width = max(CGFloat(rift_view_content_width(core)), bounds.width)
    if scroller.contentSize.height != height || scroller.contentSize.width != width {
      scroller.contentSize = CGSize(width: width, height: height)
      spacer.frame = CGRect(x: 0, y: 0, width: width, height: height)
    }
    // following: at the newest output, also when only the view's height changed (the keyboard,
    // the controls under it): the old offset left the newest rows under the bottom edge, or a
    // black band past the document's end. The document ends with the rows in use (a shell's
    // blank rows under its prompt are no part of it), and output shorter than the view sits at
    // the view's bottom: the core lays it out for each height
    let end = followY()
    if following, scroller.contentOffset.y != end, !held {
      scroller.contentOffset.y = end
    }
  }

  /// A finger or its glide moves the view (not one that `dropGesture` ended).
  private var held: Bool {
    !dropped && (scroller.isDragging || scroller.isDecelerating)
  }

  /// End the drag or the glide under way: the document it moved is gone (a program came, went or
  /// got another size). The scroll view reports it a moment longer, thus `dropped`; the next
  /// drag begins as usual.
  private func dropGesture() {
    guard held else { return }
    dropped = true
    scroller.panGestureRecognizer.isEnabled = false
    scroller.panGestureRecognizer.isEnabled = true
    scroller.setContentOffset(scroller.contentOffset, animated: false)
    overPull = 0
  }

  /// Where the view rests while it follows (rift_view_follow_offset), within the scroll view.
  private func followY() -> CGFloat {
    let bottom = max(0, scroller.contentSize.height - bounds.height)
    guard let core = core else { return bottom }
    return min(bottom, max(0, CGFloat(rift_view_follow_offset(core))))
  }

  /// Back to the newest output, following it again (the ↓ button).
  func scrollToEnd() {
    guard !wheelMode else { return }
    following = true
    awayFromCursor = false
    // stops a glide in progress; the scroll view still reports it decelerating until the next
    // turn of the run loop, so syncContent would leave the offset alone: set the end here
    scroller.setContentOffset(scroller.contentOffset, animated: false)
    syncContent()
    scroller.contentOffset.y = followY()
    // a program held tall: its cursor in view again on the next frame (showCursor)
    if altScreen { cursorRow = .max }
    dirty = true
    tellFollow()
  }

  /// `onFollow` when the view left the newest output or came back to it: away while a finger
  /// took it up from the bottom of a document (not a full-screen program at its own size).
  private func tellFollow() {
    let away = !wheelMode && !following && !atBottom()
    guard away != toldAway else { return }
    toldAway = away
    onFollow(["away": away])
  }

  func scrollViewDidScroll(_ scrollView: UIScrollView) {
    if wheelMode, let core = core {
      // down the runway is toward the newest: wheel down (negative lines).
      // Only a finger's drag or its fling turns the wheel: the offset the
      // view sets itself (a new content size, the runway's recentring) is
      // no step, else entering a program sent it hundreds of lines up.
      let d = scroller.contentOffset.y - lastWheelOffset
      lastWheelOffset = scroller.contentOffset.y
      if held {
        wheelPending -= d / CGFloat(max(1, rift_view_row_height(core)))
      }
    } else if altScreen, let core = core {
      // a held-tall program: the drag's pull past an end turns its wheel
      // (the bounce halves the finger's travel: counted twice)
      let y = scroller.contentOffset.y
      let bottom = max(0, scroller.contentSize.height - scroller.bounds.height)
      let over: CGFloat = y < 0 ? -y : (y > bottom ? bottom - y : 0)
      if held, scroller.isDragging, abs(over) > abs(overPull), over * overPull >= 0 {
        wheelPending += 2 * (over - overPull) / CGFloat(max(1, rift_view_row_height(core)))
      }
      overPull = held && scroller.isDragging ? over : 0
    }
    dirty = true
  }

  /// The document's offset: the scroll view's, or for a full-screen
  /// program its screen, bottom-aligned.
  private func docScroll() -> Float {
    wheelMode
      ? max(0, rift_view_content_height(core) - Float(bounds.height))
      : Float(scroller.contentOffset.y)
  }

  /// A program held tall works where its cursor is, not at the bottom of its
  /// thousand rows (a pager at its page's top: `rift_view_cursor_row`): when
  /// that row moved (or the program came), the view scrolls just enough to show it. Never under the finger, nor once the
  /// finger took the view away from the cursor (`awayFromCursor`).
  private func showCursor(_ core: OpaquePointer) {
    let row = rift_view_cursor_row(core)
    guard row != cursorRow, !held, !awayFromCursor
    else { return }
    cursorRow = row
    let y = scroller.contentOffset.y
    rift_view_set_scroll(core, Float(y))
    let h = CGFloat(rift_view_row_height(core))
    let top = CGFloat(rift_view_row_top(core, row)) + y
    let bottom = max(0, scroller.contentSize.height - bounds.height)
    var to = y
    if top < y {
      to = top - 2 * h
    } else if top + h > y + bounds.height {
      to = top + 3 * h - bounds.height
    }
    to = min(max(0, to), bottom)
    // the document's end shows the row: rest there, following (three rows under the row
    // stopped a pad short of it: ↓ shown, the footer cut)
    if to > y, top >= bottom, top + h <= bottom + bounds.height { to = bottom }
    following = to >= bottom - 1
    if to != y { scroller.contentOffset.y = to }
  }

  /// The runway's middle, without counting the jump as a wheel step.
  private func recentre() {
    let mid = Self.runway / 2
    lastWheelOffset = mid
    scroller.contentOffset = CGPoint(x: scroller.contentOffset.x, y: mid)
    lastWheelOffset = mid
  }

  func scrollViewWillBeginDragging(_ scrollView: UIScrollView) {
    dropped = false
    following = false
    // the selection moves away under it: back once the view rests
    editMenu.dismissMenu()
  }

  func scrollViewDidScrollToTop(_ scrollView: UIScrollView) {
    following = atBottom()
    tellFollow()
  }

  func scrollViewDidEndDecelerating(_ scrollView: UIScrollView) {
    if dropped { return }
    if selecting { showMenu() }
    if wheelMode {
      recentre()
      return
    }
    following = atBottom()
    noteCursorShown()
    rowsMoved()
  }

  func scrollViewDidEndDragging(_ scrollView: UIScrollView, willDecelerate: Bool) {
    if dropped { return }
    if selecting, !willDecelerate { showMenu() }
    if !willDecelerate, wheelMode {
      recentre()
    } else if !willDecelerate {
      following = atBottom()
      noteCursorShown()
      rowsMoved()
    }
  }

  /// At the newest output (`followY`), or past it in the bounce.
  private func atBottom() -> Bool {
    scroller.contentOffset.y >= followY() - 2
  }

  /// Where a finger left a program held tall: its cursor in view (follow
  /// it again) or not (`awayFromCursor`).
  private func noteCursorShown() {
    guard altScreen, !wheelMode, let core = core else {
      awayFromCursor = false
      return
    }
    let y = scroller.contentOffset.y
    rift_view_set_scroll(core, Float(y))
    let row = rift_view_cursor_row(core)
    let top = CGFloat(rift_view_row_top(core, row)) + y
    let h = CGFloat(rift_view_row_height(core))
    awayFromCursor = top < y || top + h > y + bounds.height
    // shown: what it does next is followed from here
    if !awayFromCursor { cursorRow = row }
  }

  // MARK: - Selection and taps

  /// The selected text the core returned (freed here), kept for `onSelection`.
  private func took(_ s: UnsafeMutablePointer<CChar>?) {
    guard let s = s else { return }
    selectedText = String(cString: s)
    rift_string_free(s)
  }

  func clearSelection() {
    endLoupe()
    editMenu.dismissMenu()
    rift_view_clear_selection(core)
    dirty = true
    tellSelection()
  }

  func selectAll() {
    took(rift_view_select_all(core))
    dirty = true
    tellSelection()
    showMenu()
  }

  /// The selection grown to whole words (`line` false) or rows.
  func widen(_ kind: String) {
    took(rift_view_widen_selection(core, kind == "line"))
    dirty = true
    tellSelection()
    showMenu()
  }

  /// The selection's box in view points, [left, top, right, bottom], or none.
  private func selectionBox() -> [Float] {
    guard let core = core else { return [] }
    rift_view_set_scroll(core, docScroll())
    rift_view_set_scroll_x(core, Float(scroller.contentOffset.x))
    var b: [Float] = [0, 0, 0, 0]
    return b.withUnsafeMutableBufferPointer { rift_view_selection_bounds(core, $0.baseAddress) } ? b : []
  }

  /// `onSelection`: the selection began, changed or ended (`force`), or (from the frame) its
  /// box moved under a scroll or a zoom.
  private func tellSelection(force: Bool = true) {
    let on = core != nil && rift_view_has_selection(core)
    if !on {
      selectedText = ""
      toldBox = []
      guard selecting else { return }
      selecting = false
      editMenu.dismissMenu()
      onSelection(["on": false])
      return
    }
    let box = selectionBox()
    guard force || !selecting || box != toldBox else { return }
    selecting = true
    toldBox = box
    lastBoxTold = CACurrentMediaTime()
    var e: [String: Any] = ["on": true, "text": selectedText]
    if box.count == 4 {
      e["left"] = Double(box[0])
      e["top"] = Double(box[1])
      e["right"] = Double(box[2])
      e["bottom"] = Double(box[3])
    }
    onSelection(e)
    editMenu.updateVisibleMenuPosition(animated: false)
  }

  // MARK: - The selection's menu (the HigSelectNew board)

  /// The selection as the menu points at it: its box, kept within the view.
  private func menuRect() -> CGRect? {
    let b = selectionBox()
    guard b.count == 4 else { return nil }
    let box = CGRect(x: CGFloat(b[0]), y: CGFloat(b[1]), width: CGFloat(b[2] - b[0]), height: CGFloat(b[3] - b[1]))
    let shown = box.intersection(bounds)
    return shown.isNull || shown.isEmpty ? nil : shown
  }

  /// Shows the menu at the selection, once nothing moves it any more. Off the screen it has none.
  private func showMenu() {
    // a turn of the run loop later: an item of the menu that is just closing asks for it too
    DispatchQueue.main.async { [weak self] in
      guard let self = self, !self.menuActions.isEmpty, self.window != nil, let core = self.core,
        rift_view_has_selection(core), let r = self.menuRect()
      else { return }
      self.editMenu.presentEditMenu(
        with: UIEditMenuConfiguration(identifier: nil, sourcePoint: CGPoint(x: r.midX, y: r.minY)))
    }
  }

  func editMenuInteraction(
    _ interaction: UIEditMenuInteraction, targetRectFor configuration: UIEditMenuConfiguration
  ) -> CGRect {
    menuRect() ?? CGRect(origin: configuration.sourcePoint, size: .zero)
  }

  func editMenuInteraction(
    _ interaction: UIEditMenuInteraction, menuFor configuration: UIEditMenuConfiguration,
    suggestedActions: [UIMenuElement]
  ) -> UIMenu? {
    let titles = ["copy": "Copy", "insert": "Insert", "find": "Find", "all": "Select All"]
    var items: [UIMenuElement] = menuActions.compactMap { action in
      guard let title = titles[action] else { return nil }
      return UIAction(title: title) { [weak self] _ in
        if action == "all" { self?.selectAll() } else { self?.onMenu(["action": action]) }
      }
    }
    let text = selectedText.trimmingCharacters(in: .whitespacesAndNewlines)
    if !text.isEmpty {
      items.append(UIAction(title: "Share…") { [weak self] _ in self?.share() })
      // a word or a few: a page of output is nothing to look up
      if text.count <= 80, !text.contains("\n") {
        items.append(UIAction(title: "Look Up") { [weak self] _ in
          self?.show(UIReferenceLibraryViewController(term: text))
        })
      }
    }
    return UIMenu(children: items)
  }

  private func share() {
    show(UIActivityViewController(activityItems: [selectedText], applicationActivities: nil))
  }

  private func show(_ page: UIViewController) {
    guard var top = window?.rootViewController else { return }
    while let next = top.presentedViewController { top = next }
    // iPad shows Share in a popover, which needs its place
    page.popoverPresentationController?.sourceView = self
    page.popoverPresentationController?.sourceRect = menuRect() ?? bounds
    page.overrideUserInterfaceStyle = dark ? .dark : .light
    presented = page
    top.present(page, animated: true)
  }

  @objc private func leftScreen() {
    editMenu.dismissMenu()
    presented?.dismiss(animated: false)
  }

  /// The system's magnifier over a dragged selection end at `p` (iOS 17 on; the core draws
  /// none, `rift_view_set_system_loupe`).
  private func moveLoupe(to p: CGPoint) {
    guard #available(iOS 17.0, *), let core = core else { return }
    // the caret on the row under the finger
    let h = CGFloat(rift_view_row_height(core))
    let caret = CGRect(x: p.x, y: max(0, p.y - h / 2), width: 2, height: h)
    if let session = loupe as? UITextLoupeSession {
      session.move(to: p, withCaretRect: caret, trackingCaret: false)
    } else {
      loupe = UITextLoupeSession.begin(at: p, fromSelectionWidgetView: nil, in: self)
    }
  }

  private func endLoupe() {
    guard #available(iOS 17.0, *) else { return }
    (loupe as? UITextLoupeSession)?.invalidate()
    loupe = nil
  }

  // MARK: - Find

  /// Find `findQuery` (empty: none): the newest match current and in view.
  private func runFind() {
    guard let core = core else { return }
    findStale = false
    foundCount = rift_view_find(core, findQuery)
    dirty = true
    tellFind()
    revealMatch()
  }

  /// The next match (1) or the previous (-1), round past the ends, scrolled into view.
  func findStep(_ delta: Int) {
    guard let core = core, !findQuery.isEmpty else { return }
    rift_view_find_step(core, Int32(max(-1, min(1, delta))))
    dirty = true
    tellFind()
    revealMatch()
  }

  /// `onFindResult` when the count or the current match changed.
  private func tellFind() {
    guard let core = core else { return }
    let count = findQuery.isEmpty ? 0 : foundCount
    let current = count == 0 ? 0 : rift_view_find_current(core) + 1
    guard (count, current) != toldFind else { return }
    toldFind = (count, current)
    onFindResult(["count": Int(count), "current": Int(current)])
  }

  /// The current match in view: scrolled to the middle when it is off the screen (up or down,
  /// and sideways in a pane wider than the view). A full-screen program at its own size has no
  /// history to scroll: its matches are on the screen.
  private func revealMatch() {
    guard let core = core, !wheelMode else { return }
    rift_view_set_scroll(core, docScroll())
    rift_view_set_scroll_x(core, Float(scroller.contentOffset.x))
    var b: [Float] = [0, 0, 0, 0]
    let found = b.withUnsafeMutableBufferPointer { rift_view_find_bounds(core, $0.baseAddress) }
    guard found else { return }
    // a block's header kept at the top covers the rows under it
    let covered = CGFloat(rift_view_stuck_height(core))
    let (left, top, right, bottom) = (CGFloat(b[0]), CGFloat(b[1]), CGFloat(b[2]), CGFloat(b[3]))
    var o = scroller.contentOffset
    if top < covered || bottom > bounds.height {
      let maxY = max(0, scroller.contentSize.height - bounds.height)
      o.y = min(max(0, o.y + top - (bounds.height - (bottom - top)) / 2), maxY)
    }
    if left < 0 || right > bounds.width {
      let maxX = max(0, scroller.contentSize.width - bounds.width)
      o.x = min(max(0, o.x + left - 16), maxX)
    }
    guard o != scroller.contentOffset else { return }
    following = false
    scroller.contentOffset = o
    following = atBottom()
    tellFollow()
    dirty = true
  }

  // MARK: - The last screen kept on the phone (src/snapshot.rs)

  /// The terminal as a snapshot of at most `maxBytes`; nil while it holds nothing from the
  /// computer (empty, or itself a stored screen).
  func snapshot(_ maxBytes: Int) -> String? {
    guard let core = core, let s = rift_view_snapshot(core, UInt32(max(0, min(maxBytes, 256 * 1024)))) else { return nil }
    defer { rift_string_free(s) }
    return String(cString: s)
  }

  /// Paints a stored snapshot until the live repaint replaces it (only into a terminal nothing
  /// fed yet; the core checks it as untrusted). Before the core is up it waits for it.
  func restore(_ text: String) -> Bool {
    let data = Data(text.utf8)
    guard let core = core else {
      restoreData = data
      return true
    }
    guard rift_view_generation(core) == 0 else { return false }
    restoreData = data
    return paint(data)
  }

  /// Resolves once what the view holds now is on the screen: a new view has no renderer yet.
  func drawn(_ promise: Promise) {
    guard window != nil else { return promise.resolve(nil) }
    drawnWaiters.append(promise)
    drawnTicks = 0
    dirty = true
  }

  private func tellDrawn() {
    let waiting = drawnWaiters
    drawnWaiters = []
    for p in waiting { p.resolve(nil) }
  }

  @discardableResult
  private func paint(_ data: Data) -> Bool {
    let ok = data.withUnsafeBytes { buf -> Bool in
      guard let base = buf.bindMemory(to: UInt8.self).baseAddress else { return false }
      return rift_view_restore(core, base, buf.count)
    }
    if !ok { restoreData = nil }
    dirty = true
    return ok
  }

  /// The rows on screen, as a screen reader's "Copy the screen" gives them.
  func copyScreen() {
    guard let core = core else { return }
    var first: UInt32 = 0
    var last: UInt32 = 0
    rift_view_visible_rows(core, &first, &last)
    var lines: [String] = []
    for r in first..<max(first, last) { lines.append(rowText(r)) }
    let text = lines.joined(separator: "\n").replacingOccurrences(
      of: "\\s+$", with: "", options: .regularExpression)
    guard !text.isEmpty else { return }
    UIPasteboard.general.string = text
    onCopy(["text": text])
  }

  private func rowText(_ row: UInt32) -> String {
    guard let s = rift_view_row_text(core, row) else { return "" }
    defer { rift_string_free(s) }
    return String(cString: s)
  }

  /// A hold selects the word under the finger; dragging on from it moves the selection's
  /// end (the start, once it passes it), the loupe over the finger; the lift ends it.
  @objc private func onHold(_ g: UILongPressGestureRecognizer) {
    guard let core = core else { return }
    let p = g.location(in: self)
    switch g.state {
    case .began:
      rift_view_set_scroll(core, docScroll())
      if let s = rift_view_select_word_at(core, Float(p.x), Float(p.y)) {
        if haptics { UIImpactFeedbackGenerator(style: .medium).impactOccurred() }
        took(s)
        holdEnd = 1
      }
    case .changed:
      guard rift_view_has_selection(core) else { return }
      editMenu.dismissMenu()
      let before = selectionBox()
      holdEnd = rift_view_drag_handle(core, holdEnd, Float(p.x), Float(p.y))
      tickIfMoved(from: before)
      moveLoupe(to: p)
    default:
      endLoupe()
      if rift_view_has_selection(core) { took(rift_view_end_drag(core)) }
      showMenu()
    }
    dirty = true
    tellSelection()
  }

  @objc private func onTap(_ g: UITapGestureRecognizer) {
    guard let core = core else { return }
    let p = g.location(in: self)
    // a block's switch: its long lines wrap, or no longer do; the row at the top stays there
    let y = rift_view_switch_wrap_at(core, Float(p.x), Float(p.y))
    if y >= 0 {
      following = false
      keepRow(y)
      return
    }
    if rift_view_has_selection(core) {
      clearSelection()
      return
    }
    if let s = rift_view_link_at(core, Float(p.x), Float(p.y)) {
      let url = String(cString: s)
      rift_string_free(s)
      onLink(["url": url])
      return
    }
    // a command block's header: the tap selects the block (or unselects it)
    if !altScreen && rift_view_select_block_at(core, Float(p.x), Float(p.y)) {
      dirty = true
      return
    }
    var row: Int32 = 0
    var col: Int32 = 0
    rift_view_screen_cell_at(core, Float(p.x), Float(p.y), &row, &col)
    onTapCell([
      "row": row, "col": col, "x": Double(p.x), "y": Double(p.y), "fullScreen": wheelMode,
      "altScreen": altScreen,
    ])
  }

  @objc private func onDoubleTap(_ g: UITapGestureRecognizer) {
    zoom(to: 1, at: g.location(in: self))
    onZoom(["zoom": Double(zoom)])
  }

  @objc private func onPinch(_ g: UIPinchGestureRecognizer) {
    switch g.state {
    case .began:
      pinchStart = zoom
    case .changed:
      zoom(to: pinchStart * Float(g.scale), at: g.location(in: self), live: true)
    case .ended, .cancelled, .failed:
      zoom(to: zoom, at: g.location(in: self), live: false)
      onZoom(["zoom": Double(zoom)])
    default:
      break
    }
  }

  /// Zoom keeping the document's row under `focus` where it is (the rows wrap again). Live (the
  /// fingers still down), the laid-out cells are drawn larger; otherwise
  /// they are laid out at the new size.
  private func zoom(to z: Float, at focus: CGPoint, live: Bool = false) {
    guard let core = core else { return }
    rift_view_set_scroll(core, docScroll())
    rift_view_hold_place(core, Float(focus.y))
    let oldW = CGFloat(rift_view_content_width(core))
    zoom = min(max(z, 0.6), 2)
    let size = fontSize(core, zoom)
    if live {
      rift_view_set_preview(core, size / rift_view_font_size(core))
    } else {
      rift_view_set_preview(core, 1)
      rift_view_set_font_size(core, size)
    }
    let w = CGFloat(rift_view_content_width(core))
    let wasFollowing = following
    following = false
    syncContent()
    var o = scroller.contentOffset
    // a full-screen program's runway stays where it is
    if !wheelMode { o.y = CGFloat(rift_view_place(core)) - focus.y }
    if oldW > 0 {
      o.x = (o.x + focus.x) * w / oldW - focus.x
    }
    let maxY = max(0, scroller.contentSize.height - bounds.height)
    let maxX = max(0, scroller.contentSize.width - bounds.width)
    o.y = wasFollowing ? followY() : min(max(0, o.y), maxY)
    o.x = min(max(0, o.x), maxX)
    following = wasFollowing
    scroller.contentOffset = o
    dirty = true
  }

  func gestureRecognizer(_ g: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
    let p = touch.location(in: self)
    if g === handlePan {
      touchDown = p
      // a finger down stops an output that still glides
      sider.stop()
    }
    // on a block's switch a tap is at once, and a hold selects nothing
    if g === doubleTap || g === hold { return !rift_view_on_switch(core, Float(p.x), Float(p.y)) }
    return true
  }

  /// Whether a finger moves sideways on a block's unwrapped output.
  private func onSide(_ g: UIPanGestureRecognizer) -> Bool {
    TermScroller.sideways(g.velocity(in: self))
      && rift_view_side_under(core, Float(g.location(in: self).y), nil, nil, nil)
  }

  /// A finger begins to move the block's output under it.
  private func beginSide(_ g: UIPanGestureRecognizer) -> Bool {
    guard onSide(g) else { return false }
    var side: Float = 0
    var most: Float = 0
    var block: UInt64 = 0
    guard rift_view_side_under(core, Float(g.location(in: self).y), &block, &side, &most) else { return false }
    sideBlock = block
    sider.start(at: CGFloat(side), most: CGFloat(most))
    return true
  }

  override func gestureRecognizerShouldBegin(_ g: UIGestureRecognizer) -> Bool {
    if g === tabSwipe {
      // sideways, and not while a selection is being dragged
      guard let core = core, !rift_view_has_selection(core), !onSide(tabSwipe) else { return false }
      return TermScroller.sideways(tabSwipe.velocity(in: self))
    }
    guard g === handlePan else { return super.gestureRecognizerShouldBegin(g) }
    heldEnd = rift_view_handle_at(core, Float(touchDown.x), Float(touchDown.y))
    return heldEnd >= 0
  }

  /// The two-finger sideways swipe: once the fingers lift past 40 pt (or flicked), the tab beside.
  @objc private func onTabSwipe(_ g: UIPanGestureRecognizer) {
    guard g.state == .ended else { return }
    let dx = g.translation(in: self).x
    let vx = g.velocity(in: self).x
    guard abs(dx) >= 40 || abs(vx) >= 500 else { return }
    let left = abs(dx) >= 40 ? dx < 0 : vx < 0
    onTabSwipe(["dir": left ? 1 : -1])
  }

  /// A drag stepped the selection to another word or row: a selection tick
  /// (Settings › Haptics), as the system's own text handles give.
  private func tickIfMoved(from before: [Float]) {
    guard haptics, selectionBox() != before else { return }
    stepTick.selectionChanged()
    stepTick.prepare()
  }
  private lazy var stepTick = UISelectionFeedbackGenerator()

  @objc private func onHandle(_ g: UIPanGestureRecognizer) {
    guard let core = core, heldEnd >= 0 else { return }
    let p = g.location(in: self)
    switch g.state {
    case .began, .changed:
      editMenu.dismissMenu()
      let before = selectionBox()
      heldEnd = rift_view_drag_handle(core, heldEnd, Float(p.x), Float(p.y))
      tickIfMoved(from: before)
      moveLoupe(to: p)
    default:
      heldEnd = -1
      endLoupe()
      took(rift_view_end_drag(core))
      showMenu()
    }
    dirty = true
    tellSelection()
  }

  // MARK: - Screen readers: one element per row on screen

  private func copyScreenAction() -> UIAccessibilityCustomAction {
    UIAccessibilityCustomAction(name: "Copy the screen") { [weak self] _ in
      self?.copyScreen()
      return true
    }
  }

  /// The row elements, kept: an element made fresh on every read is gone
  /// before the screen reader asks it anything.
  private var rowElements: [UIAccessibilityElement] = []
  private var rowsKey: (UInt32, UInt32, UInt64, Float, CGFloat, CGFloat) = (0, 0, .max, 0, -1, -1)

  override var accessibilityElements: [Any]? {
    get {
      guard let core = core else { return [] }
      var first: UInt32 = 0
      var last: UInt32 = 0
      rift_view_set_scroll(core, docScroll())
      rift_view_visible_rows(core, &first, &last)
      // the height too: output shorter than the view sits at its bottom, at the same offset
      let key = (
        first, last, generation, rift_view_font_size(core),
        scroller.contentOffset.y, bounds.height
      )
      if key == rowsKey { return rowElements }
      rowsKey = key
      let action = copyScreenAction()
      rowElements = (first..<max(first, last)).compactMap { r -> UIAccessibilityElement? in
        // a row that is not drawn (the prompt's, under a block's header) has no element
        guard let s = rift_view_row_label(core, r) else { return nil }
        defer { rift_string_free(s) }
        let e = UIAccessibilityElement(accessibilityContainer: self)
        let text = String(cString: s).trimmingCharacters(in: .whitespaces)
        e.accessibilityLabel = text.isEmpty ? "blank" : text
        e.accessibilityTraits = .staticText
        // every drawn row its text wraps to; a header is as tall as its command
        let top = CGFloat(rift_view_row_top(core, r))
        e.accessibilityFrameInContainerSpace = CGRect(
          x: 0, y: top, width: bounds.width, height: CGFloat(rift_view_row_bottom(core, r)) - top)
        e.accessibilityCustomActions = [action]
        return e
      }
      // each switch in view after its header's row (or first: a header kept at the top)
      var i: UInt32 = 0
      var area: [Float] = [0, 0, 0, 0]
      var wraps = false
      while let s = area.withUnsafeMutableBufferPointer({ rift_view_switch(core, i, $0.baseAddress, &wraps) }) {
        defer { rift_string_free(s) }
        i += 1
        let e = UIAccessibilityElement(accessibilityContainer: self)
        e.accessibilityLabel = "Wrap lines, \(String(cString: s))"
        e.accessibilityTraits = wraps ? [.button, .selected] : .button
        let frame = CGRect(
          x: CGFloat(area[0]), y: CGFloat(area[1]), width: CGFloat(area[2] - area[0]),
          height: CGFloat(area[3] - area[1]))
        e.accessibilityFrameInContainerSpace = frame
        let row = rowElements.lastIndex { $0.accessibilityFrameInContainerSpace.minY <= frame.midY }
        rowElements.insert(e, at: row.map { $0 + 1 } ?? 0)
      }
      return rowElements
    }
    set {}
  }

  /// Three-finger swipes page the document.
  override func accessibilityScroll(_ direction: UIAccessibilityScrollDirection) -> Bool {
    let page = bounds.height * 0.9
    if wheelMode, let core = core {
      // a full-screen program pages itself
      let n = min(50, max(1, Int(page / CGFloat(max(1, rift_view_row_height(core))))))
      switch direction {
      case .up: onWheel(["lines": n])
      case .down: onWheel(["lines": -n])
      default: return false
      }
      return true
    }
    var o = scroller.contentOffset
    switch direction {
    case .up: o.y -= page
    case .down: o.y += page
    default: return false
    }
    o.y = min(max(0, o.y), max(0, scroller.contentSize.height - bounds.height))
    following = false
    scroller.contentOffset = o
    following = atBottom()
    rowsMoved()
    UIAccessibility.post(notification: .pageScrolled, argument: nil)
    return true
  }

  /// The rows on screen changed: a screen reader reads the new ones.
  private func rowsMoved() {
    guard UIAccessibility.isVoiceOverRunning, let core = core else { return }
    rift_view_set_scroll(core, docScroll())
    var first: UInt32 = 0
    var last: UInt32 = 0
    rift_view_visible_rows(core, &first, &last)
    if first != firstRow {
      firstRow = first
      UIAccessibility.post(notification: .layoutChanged, argument: nil)
    }
  }

  // MARK: - Frames

  /// `onScreen` when the screen changed: at once when a full-screen
  /// program comes or goes, else at most every `screenEvery`.
  private func tellScreen(_ core: OpaquePointer, at now: CFTimeInterval) {
    guard generation != screenGen else { return }
    // a stored screen is not what the pane shows now: the page waits for the live one
    if rift_view_restored(core) { return }
    let cols = rift_view_pane_cols(core)
    let switched = altScreen != screenAlt || wheelMode != screenWheel || cols != screenCols || screenGen == .max
    guard switched || now - lastScreen >= Self.screenEvery else { return }
    screenGen = generation
    lastScreen = now
    screenAlt = altScreen
    screenWheel = wheelMode
    screenCols = cols
    var text = ""
    if let s = rift_view_screen_text(core, Self.screenRows) {
      text = String(cString: s)
      rift_string_free(s)
    }
    onScreen(["alt": altScreen, "wheel": wheelMode, "text": text, "cols": Int(cols)])
  }

  @objc private func tick(_ l: CADisplayLink) {
    guard let core = core else { return }
    let gen = rift_view_generation(core)
    if gen != generation {
      generation = gen
      // live output replaced the stored screen: a core built again waits for the stream, not it
      if restoreData != nil && !rift_view_restored(core) { restoreData = nil }
      // the pane's columns may have changed
      fit()
      let alt = rift_view_alt_screen(core)
      let left = altScreen && !alt
      altScreen = alt
      let m = rift_view_wheel_mode(core)
      if m != wheelMode {
        wheelMode = m
        // before the size: a drag that goes on over the new document left it at its first row
        dropGesture()
        scroller.showsVerticalScrollIndicator = !m
        scroller.contentSize = .zero
        // back from a full-screen program, or one taken from the computer: at the end, following
        cursorRow = .max
        following = true
        awayFromCursor = false
        syncContent()
        // what the switch itself moved is no wheel step
        wheelPending = 0
      }
      if left {
        // back from a program held tall: at the end, following
        dropGesture()
        cursorRow = .max
        following = true
        awayFromCursor = false
        syncContent()
        scroller.contentOffset.y = followY()
      }
      if alt && !wheelMode { showCursor(core) }
      if !findQuery.isEmpty { findStale = true }
      dirty = true
    }
    // output moved or added matches: looked for again at most 4 times a second
    if findStale, l.timestamp - lastFindRefresh >= 0.25 {
      findStale = false
      lastFindRefresh = l.timestamp
      foundCount = rift_view_find_refresh(core)
      tellFind()
    }
    // at most 40 wheel messages a second, 50 lines each (the protocol's limits)
    if wheelMode || altScreen, abs(wheelPending) >= 1, l.timestamp - lastWheel >= 0.025 {
      let n = max(-50, min(50, Int(wheelPending)))
      wheelPending -= CGFloat(n)
      lastWheel = l.timestamp
      onWheel(["lines": n])
    }
    tellScreen(core, at: l.timestamp)
    if selecting, !rift_view_has_selection(core) {
      tellSelection()
    } else if selecting, l.timestamp - lastBoxTold >= 0.05 {
      // a scroll or a zoom moved the selection: its bar follows it
      tellSelection(force: false)
    }
    tellFollow()
    let moving = scroller.isDragging || scroller.isDecelerating
    // a gap counts only between two frames of one movement
    defer { wasMoving = moving }
    if moving, wasMoving, lastTick > 0 {
      ticks += 1
      if l.timestamp - lastTick > 1.5 * (l.targetTimestamp - l.timestamp) {
        hitches += 1
      }
    }
    lastTick = l.timestamp
    if l.timestamp - lastSpin >= 0.05, !UIAccessibility.isReduceMotionEnabled {
      lastSpin = l.timestamp
      if rift_view_spin(core, Float(l.timestamp.truncatingRemainder(dividingBy: 1))) { dirty = true }
    }
    if dirty {
      dirty = false
      rift_view_set_scroll(core, docScroll())
      rift_view_set_scroll_x(core, Float(scroller.contentOffset.x))
      rift_view_render(core)
    }
    if !drawnWaiters.isEmpty {
      drawnTicks += 1
      // the frame rendered first is shown a few refreshes later
      if drawnTicks > 3 { tellDrawn() }
    }
    if l.timestamp - lastStats >= 1 {
      lastStats = l.timestamp
      let s = rift_view_stats(core)
      NSLog(
        "[rift-term] view=%@ frames=%llu slow=%llu last_ms=%.2f max_ms=%.2f hitches=%llu scroll_ticks=%llu offset=%.0f content=%.0f",
        viewId, s.frames, s.slow, s.last_ms, s.max_ms, hitches, ticks, scroller.contentOffset.y,
        scroller.contentSize.height)
      // tests compare the phone with the window (launch argument -RiftLogDigest YES)
      if Self.logDigest, let d = rift_view_digest(core) {
        NSLog("[rift-term] view=%@ digest=%@", viewId, String(cString: d))
        rift_string_free(d)
      }
      onStats([
        "frames": s.frames, "slow": s.slow, "lastMs": s.last_ms, "maxMs": s.max_ms,
        "hitches": hitches, "scrollTicks": ticks,
        "fps": Double(window?.screen.maximumFramesPerSecond ?? 60),
        "offset": Double(scroller.contentOffset.y),
        "contentHeight": Double(scroller.contentSize.height),
      ])
    }
  }
}

/// The terminal's scroll view: two fingers moving sideways are the tab swipe's (RiftTermView
/// `tabSwipe`), never a scroll; up or down they scroll as one finger does.
final class TermScroller: UIScrollView {
  /// A pan that is not this view's: it moves a block's output sideways.
  var taken: (UIPanGestureRecognizer) -> Bool = { _ in false }

  /// More sideways than up or down, by half again.
  static func sideways(_ v: CGPoint) -> Bool { abs(v.x) > abs(v.y) * 1.5 }

  override func gestureRecognizerShouldBegin(_ g: UIGestureRecognizer) -> Bool {
    if g === panGestureRecognizer, panGestureRecognizer.numberOfTouches >= 2,
      TermScroller.sideways(panGestureRecognizer.velocity(in: self))
    {
      return false
    }
    if g === panGestureRecognizer, taken(panGestureRecognizer) { return false }
    return super.gestureRecognizerShouldBegin(g)
  }
}

/// Never seen: its pan is on the terminal's scroll view, and its offset moves one block's output
/// sideways with the system's momentum, to its ends and no further.
final class SideScroller: UIScrollView, UIScrollViewDelegate {
  var begins: (UIPanGestureRecognizer) -> Bool = { _ in false }
  var moved: (CGFloat) -> Void = { _ in }

  init() {
    super.init(frame: .zero)
    isHidden = true
    bounces = false
    // the status bar's tap is the terminal's
    scrollsToTop = false
    contentInsetAdjustmentBehavior = .never
    panGestureRecognizer.maximumNumberOfTouches = 2
  }

  required init?(coder: NSCoder) { nil }

  /// The output is moved `x` of at most `most`; what this sets moves nothing.
  func start(at x: CGFloat, most: CGFloat) {
    delegate = nil
    contentSize = CGSize(width: bounds.width + most, height: bounds.height)
    setContentOffset(CGPoint(x: x, y: 0), animated: false)
    delegate = self
  }

  func stop() {
    if isDecelerating { setContentOffset(contentOffset, animated: false) }
    if !held { park() }
  }

  /// A finger moves it (`isDragging` can stay true while it glides).
  private var held: Bool { [.began, .changed].contains(panGestureRecognizer.state) }

  /// At rest it can move both ways: the system does not ask `begins` for a pan that its own
  /// content could not follow.
  func park() {
    delegate = nil
    contentSize = CGSize(width: bounds.width * 3, height: bounds.height)
    setContentOffset(CGPoint(x: bounds.width, y: 0), animated: false)
    delegate = self
  }

  func scrollViewDidEndDragging(_ scrollView: UIScrollView, willDecelerate decelerate: Bool) {
    if !decelerate { park() }
  }

  func scrollViewDidEndDecelerating(_ scrollView: UIScrollView) {
    if !held { park() }
  }

  func scrollViewDidScroll(_ scrollView: UIScrollView) { moved(contentOffset.x) }

  override func gestureRecognizerShouldBegin(_ g: UIGestureRecognizer) -> Bool {
    g === panGestureRecognizer ? begins(panGestureRecognizer) : super.gestureRecognizerShouldBegin(g)
  }
}
