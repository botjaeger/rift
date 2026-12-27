import ExpoModulesCore

/// The last screens kept on the phone (src/lastScreen.ts decides what and how much): one file a
/// pane in Application Support/RiftScreens, out of iCloud backups. Names are the store's own
/// (letters, digits, `_`, `-`); anything else is refused.
enum ScreenFiles {
  static let maxBytes = 512 * 1024

  static var dir: URL? {
    guard let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first else { return nil }
    var url = base.appendingPathComponent("RiftScreens", isDirectory: true)
    if !FileManager.default.fileExists(atPath: url.path) {
      try? FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
      var values = URLResourceValues()
      values.isExcludedFromBackup = true
      try? url.setResourceValues(values)
    }
    return url
  }

  static func file(_ name: String) -> URL? {
    guard !name.isEmpty, name.count <= 200,
      name.unicodeScalars.allSatisfy({ CharacterSet.alphanumerics.contains($0) && $0.isASCII || $0 == "_" || $0 == "-" })
    else { return nil }
    return dir?.appendingPathComponent(name + ".screen")
  }

  static func list() -> [[String: Any]] {
    guard let dir = dir,
      let urls = try? FileManager.default.contentsOfDirectory(
        at: dir, includingPropertiesForKeys: [.fileSizeKey, .contentModificationDateKey])
    else { return [] }
    return urls.filter { $0.pathExtension == "screen" }.map { url in
      let v = try? url.resourceValues(forKeys: [.fileSizeKey, .contentModificationDateKey])
      return [
        "name": url.deletingPathExtension().lastPathComponent,
        "bytes": v?.fileSize ?? 0,
        "at": (v?.contentModificationDate?.timeIntervalSince1970 ?? 0) * 1000,
      ]
    }
  }

  static func read(_ name: String) -> String? {
    guard let url = file(name),
      let size = (try? url.resourceValues(forKeys: [.fileSizeKey]))?.fileSize, size <= maxBytes,
      let data = try? Data(contentsOf: url)
    else { return nil }
    return String(data: data, encoding: .utf8)
  }

  static func write(_ name: String, _ text: String) -> Bool {
    guard let url = file(name), text.utf8.count <= maxBytes else { return false }
    return (try? Data(text.utf8).write(to: url, options: [.atomic, .completeFileProtectionUntilFirstUserAuthentication])) != nil
  }

  static func remove(_ name: String) {
    guard let url = file(name) else { return }
    try? FileManager.default.removeItem(at: url)
  }
}

public class RiftTermModule: Module {
  public func definition() -> ModuleDefinition {
    Name("RiftTerm")

    AsyncFunction("screenList") { () -> [[String: Any]] in ScreenFiles.list() }
    AsyncFunction("screenRead") { (name: String) -> String? in ScreenFiles.read(name) }
    AsyncFunction("screenWrite") { (name: String, text: String) -> Bool in ScreenFiles.write(name, text) }
    AsyncFunction("screenDelete") { (name: String) in ScreenFiles.remove(name) }

    View(RiftTermView.self) {
      Events("onStats", "onLink", "onTapCell", "onCopy", "onWheel", "onScreen", "onZoom", "onSelection", "onMenu", "onFollow", "onTabSwipe", "onFindResult")

      Prop("findQuery") { (view: RiftTermView, query: String?) in
        view.findQuery = query ?? ""
      }

      Prop("palette") { (view: RiftTermView, tokens: String?) in
        view.palette = tokens
      }

      Prop("demoRows") { (view: RiftTermView, rows: Int) in
        view.demoRows = rows
      }

      Prop("demoFullScreen") { (view: RiftTermView, on: Bool) in
        view.demoFullScreen = on
      }

      Prop("haptics") { (view: RiftTermView, on: Bool?) in
        view.haptics = on ?? true
      }

      Prop("menuActions") { (view: RiftTermView, actions: [String]?) in
        view.menuActions = actions ?? []
      }

      Prop("dark") { (view: RiftTermView, on: Bool?) in
        view.dark = on ?? true
      }

      Prop("zoom") { (view: RiftTermView, z: Double) in
        view.zoomProp = Float(z)
      }

      Prop("fitCols") { (view: RiftTermView, cols: Int) in
        view.fitCols = cols
      }

      Prop("fitFont") { (view: RiftTermView, size: Double) in
        view.fitFont = Float(size)
      }

      Prop("longLines") { (view: RiftTermView, mode: String?) in
        view.longLines = mode ?? "auto"
      }

      Prop("longLinesAsked") { (view: RiftTermView, count: Int?) in
        view.longLinesAsked = count ?? 0
      }

      Prop("debugStallMs") { (view: RiftTermView, ms: Int) in
        view.debugStallMs = ms
      }

      AsyncFunction("selectAll") { (view: RiftTermView) in view.selectAll() }
      AsyncFunction("clearSelection") { (view: RiftTermView) in view.clearSelection() }
      AsyncFunction("scrollToEnd") { (view: RiftTermView) in view.scrollToEnd() }
      AsyncFunction("findStep") { (view: RiftTermView, delta: Int) in view.findStep(delta) }
      AsyncFunction("copyScreen") { (view: RiftTermView) in view.copyScreen() }
      AsyncFunction("widen") { (view: RiftTermView, kind: String) in view.widen(kind) }
      AsyncFunction("snapshot") { (view: RiftTermView, maxBytes: Int) -> String? in view.snapshot(maxBytes) }
      AsyncFunction("restore") { (view: RiftTermView, text: String) -> Bool in view.restore(text) }
      AsyncFunction("drawn") { (view: RiftTermView, promise: Promise) in view.drawn(promise) }
    }
  }
}
