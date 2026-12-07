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
/// the view), pinch zooms (double tap resets), a 0.45 s hold selects the
/// word and copies it, the handles move the selection's ends (copied on
/// lift), and a tap clears a selection, opens a link or reaches JS as a
/// cell (mouse or keyboard).
final class RiftTermView: ExpoView, UIScrollViewDelegate, UIGestureRecognizerDelegate {
  let onStats = EventDispatcher()
  let onLink = EventDispatcher()
  let onTapCell = EventDispatcher()
  let onCopy = EventDispatcher()
  let onWheel = EventDispatcher()
  /// What shows: a full-screen program (alt), its wheel mode, and the screen's text.
  let onScreen = EventDispatcher()
  /// The pinch zoom settled (the fingers lifted, a double tap): `zoom`, 0.6–2.
  let onZoom = EventDispatcher()
  /// A selection began (a hold, select all) or ended (a tap, clearSelection).
  let onSelection = EventDispatcher()
  private var selecting = false

  private let host = MetalHostView()
  private let scroller = UIScrollView()
  private let spacer = UIView()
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
  /// How far the drag has pulled past an end (points, up positive).
  private var overPull: CGFloat = 0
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
    return g
  }()
  private lazy var handlePan: UIPanGestureRecognizer = {
    let g = UIPanGestureRecognizer(target: self, action: #selector(onHandle(_:)))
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
  /// Benches only: every frame sleeps this long (the counters' negative
  /// control).
  var debugStallMs: Int = 0 { didSet { rift_view_set_stall(core, UInt32(max(0, debugStallMs))) } }
  /// A stored last screen (src/snapshot.rs) to paint until the computer's repaint replaces it:
  /// kept while the core is not up yet or may be built again, dropped once live output came.
  private var restoreData: Data?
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
    for g in [pinch, doubleTap, singleTap, hold, handlePan] as [UIGestureRecognizer] {
      scroller.addGestureRecognizer(g)
    }
    // a drag that starts on a handle moves the handle, not the document
    scroller.panGestureRecognizer.require(toFail: handlePan)
    // two fingers pinch; they never drag the document (or stop following)
    scroller.panGestureRecognizer.maximumNumberOfTouches = 1
    isAccessibilityElement = false
    accessibilityCustomActions = [copyScreenAction()]
  }

  override func layoutSubviews() {
    super.layoutSubviews()
    host.frame = bounds
    scroller.frame = bounds
    let scale = window?.screen.scale ?? UIScreen.main.scale
    (host.layer as? CAMetalLayer)?.contentsScale = scale
    (host.layer as? CAMetalLayer)?.drawableSize = CGSize(
      width: bounds.width * scale, height: bounds.height * scale)
    if core == nil {
      rebuild()
    } else {
      rift_view_resize(core, Float(bounds.width), Float(bounds.height), Float(scale))
      fit()
      dirty = true
    }
  }

  override func didMoveToWindow() {
    super.didMoveToWindow()
    if window == nil {
      link?.invalidate()
      link = nil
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
    rift_view_set_stall(core, UInt32(max(0, debugStallMs)))
    zoom = min(max(zoomProp, 0.6), 2)
    rift_view_set_fps(core, Float(window?.screen.maximumFramesPerSecond ?? 60))
    applyPalette()
    fit()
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

  /// The size to draw at for zoom `z`: fitted to the pane's columns, or
  /// the size the computer counted the program's columns at.
  private func fontSize(_ core: OpaquePointer, _ z: Float) -> Float {
    rift_view_font_size_for(core, z, fitFont, UInt32(max(0, fitCols)))
  }

  /// Draw at the size that fits the pane's columns, times the pinch zoom.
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
      if following {
        scroller.contentOffset.y = max(0, height - bounds.height)
      }
    }
  }

  func scrollViewDidScroll(_ scrollView: UIScrollView) {
    if wheelMode, let core = core {
      // down the runway is toward the newest: wheel down (negative lines).
      // Only a finger's drag or its fling turns the wheel: the offset the
      // view sets itself (a new content size, the runway's recentring) is
      // no step, else entering a program sent it hundreds of lines up.
      let d = scroller.contentOffset.y - lastWheelOffset
      lastWheelOffset = scroller.contentOffset.y
      if scroller.isDragging || scroller.isDecelerating {
        wheelPending -= d / CGFloat(max(1, rift_view_row_height(core)))
      }
    } else if altScreen, let core = core {
      // a held-tall program: the drag's pull past an end turns its wheel
      // (the bounce halves the finger's travel: counted twice)
      let y = scroller.contentOffset.y
      let bottom = max(0, scroller.contentSize.height - scroller.bounds.height)
      let over: CGFloat = y < 0 ? -y : (y > bottom ? bottom - y : 0)
      if scroller.isDragging, abs(over) > abs(overPull), over * overPull >= 0 {
        wheelPending += 2 * (over - overPull) / CGFloat(max(1, rift_view_row_height(core)))
      }
      overPull = scroller.isDragging ? over : 0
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
  /// thousand rows: when the cursor moved (or the program came), the view
  /// scrolls just enough to show it. Never under the finger, nor once the
  /// finger took the view away from the cursor (`awayFromCursor`).
  private func showCursor(_ core: OpaquePointer) {
    let row = rift_view_cursor_row(core)
    guard row != cursorRow, !scroller.isDragging, !scroller.isDecelerating, !awayFromCursor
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
    following = false
  }

  func scrollViewDidEndDecelerating(_ scrollView: UIScrollView) {
    if wheelMode {
      recentre()
      return
    }
    following = atBottom()
    noteCursorShown()
    rowsMoved()
  }

  func scrollViewDidEndDragging(_ scrollView: UIScrollView, willDecelerate: Bool) {
    if !willDecelerate, wheelMode {
      recentre()
    } else if !willDecelerate {
      following = atBottom()
      noteCursorShown()
      rowsMoved()
    }
  }

  private func atBottom() -> Bool {
    scroller.contentOffset.y >= scroller.contentSize.height - scroller.bounds.height - 2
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

  private func copy(_ s: UnsafeMutablePointer<CChar>?) {
    guard let s = s else { return }
    let text = String(cString: s)
    rift_string_free(s)
    guard !text.isEmpty else { return }
    UIPasteboard.general.string = text
    onCopy(["text": text])
  }

  func clearSelection() {
    rift_view_clear_selection(core)
    dirty = true
    tellSelection()
  }

  func selectAll() {
    copy(rift_view_select_all(core))
    dirty = true
    tellSelection()
  }

  /// The selection grown to whole words (`line` false) or rows, copied.
  func widen(_ kind: String) {
    copy(rift_view_widen_selection(core, kind == "line"))
    dirty = true
    tellSelection()
  }

  /// `onSelection` when a selection began or ended.
  private func tellSelection() {
    let on = core != nil && rift_view_has_selection(core)
    guard on != selecting else { return }
    selecting = on
    onSelection(["on": on])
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

  @objc private func onHold(_ g: UILongPressGestureRecognizer) {
    guard g.state == .began, let core = core else { return }
    let p = g.location(in: self)
    if let s = rift_view_select_word_at(core, Float(p.x), Float(p.y)) {
      UIImpactFeedbackGenerator(style: .medium).impactOccurred()
      copy(s)
    }
    dirty = true
    tellSelection()
  }

  @objc private func onTap(_ g: UITapGestureRecognizer) {
    guard let core = core else { return }
    let p = g.location(in: self)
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

  /// Zoom keeping the document point under `focus` where it is. Live (the
  /// fingers still down), the laid-out cells are drawn larger; otherwise
  /// they are laid out at the new size.
  private func zoom(to z: Float, at focus: CGPoint, live: Bool = false) {
    guard let core = core else { return }
    let oldH = CGFloat(rift_view_content_height(core))
    let oldW = CGFloat(rift_view_content_width(core))
    zoom = min(max(z, 0.6), 2)
    let size = fontSize(core, zoom)
    if live {
      rift_view_set_preview(core, size / rift_view_font_size(core))
    } else {
      rift_view_set_preview(core, 1)
      rift_view_set_font_size(core, size)
    }
    let h = CGFloat(rift_view_content_height(core))
    let w = CGFloat(rift_view_content_width(core))
    let wasFollowing = following
    following = false
    syncContent()
    var o = scroller.contentOffset
    if oldH > 0, oldW > 0 {
      o.y = (o.y + focus.y) * h / oldH - focus.y
      o.x = (o.x + focus.x) * w / oldW - focus.x
    }
    let maxY = max(0, scroller.contentSize.height - bounds.height)
    let maxX = max(0, scroller.contentSize.width - bounds.width)
    o.y = wasFollowing ? maxY : min(max(0, o.y), maxY)
    o.x = min(max(0, o.x), maxX)
    following = wasFollowing
    scroller.contentOffset = o
    dirty = true
  }

  func gestureRecognizer(_ g: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
    if g === handlePan { touchDown = touch.location(in: self) }
    return true
  }

  override func gestureRecognizerShouldBegin(_ g: UIGestureRecognizer) -> Bool {
    guard g === handlePan else { return super.gestureRecognizerShouldBegin(g) }
    heldEnd = rift_view_handle_at(core, Float(touchDown.x), Float(touchDown.y))
    return heldEnd >= 0
  }

  @objc private func onHandle(_ g: UIPanGestureRecognizer) {
    guard let core = core, heldEnd >= 0 else { return }
    let p = g.location(in: self)
    switch g.state {
    case .began, .changed:
      heldEnd = rift_view_drag_handle(core, heldEnd, Float(p.x), Float(p.y))
    default:
      heldEnd = -1
      copy(rift_view_end_drag(core))
    }
    dirty = true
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
  private var rowsKey: (UInt32, UInt32, UInt64, Float, CGFloat) = (0, 0, .max, 0, -1)

  override var accessibilityElements: [Any]? {
    get {
      guard let core = core else { return [] }
      var first: UInt32 = 0
      var last: UInt32 = 0
      rift_view_set_scroll(core, docScroll())
      rift_view_visible_rows(core, &first, &last)
      let key = (first, last, generation, rift_view_font_size(core), scroller.contentOffset.y)
      if key == rowsKey { return rowElements }
      rowsKey = key
      let h = CGFloat(rift_view_row_height(core))
      let action = copyScreenAction()
      rowElements = (first..<max(first, last)).map { r in
        let e = UIAccessibilityElement(accessibilityContainer: self)
        let text = rowText(r).trimmingCharacters(in: .whitespaces)
        e.accessibilityLabel = text.isEmpty ? "blank" : text
        e.accessibilityTraits = .staticText
        e.accessibilityFrameInContainerSpace = CGRect(
          x: 0, y: CGFloat(rift_view_row_top(core, r)), width: bounds.width, height: h)
        e.accessibilityCustomActions = [action]
        return e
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
        scroller.showsVerticalScrollIndicator = !m
        scroller.contentSize = .zero
        // back from a full-screen program: at the end, following
        following = true
        awayFromCursor = false
        syncContent()
        // what the switch itself moved is no wheel step
        wheelPending = 0
      }
      if left {
        // back from a program held tall: at the end, following
        cursorRow = .max
        following = true
        awayFromCursor = false
        syncContent()
        scroller.contentOffset.y = max(0, scroller.contentSize.height - bounds.height)
      }
      if alt && !wheelMode { showCursor(core) }
      dirty = true
    }
    // at most 40 wheel messages a second, 50 lines each (the protocol's limits)
    if wheelMode || altScreen, abs(wheelPending) >= 1, l.timestamp - lastWheel >= 0.025 {
      let n = max(-50, min(50, Int(wheelPending)))
      wheelPending -= CGFloat(n)
      lastWheel = l.timestamp
      onWheel(["lines": n])
    }
    tellScreen(core, at: l.timestamp)
    if selecting, !rift_view_has_selection(core) { tellSelection() }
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
    if dirty {
      dirty = false
      rift_view_set_scroll(core, docScroll())
      rift_view_set_scroll_x(core, Float(scroller.contentOffset.x))
      rift_view_render(core)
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
