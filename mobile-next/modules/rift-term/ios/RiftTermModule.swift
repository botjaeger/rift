import ExpoModulesCore

public class RiftTermModule: Module {
  public func definition() -> ModuleDefinition {
    Name("RiftTerm")

    View(RiftTermView.self) {
      Events("onStats", "onLink", "onTapCell", "onCopy", "onWheel", "onScreen", "onZoom", "onSelection")

      Prop("palette") { (view: RiftTermView, tokens: String?) in
        view.palette = tokens
      }

      Prop("demoRows") { (view: RiftTermView, rows: Int) in
        view.demoRows = rows
      }

      Prop("demoFullScreen") { (view: RiftTermView, on: Bool) in
        view.demoFullScreen = on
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

      Prop("debugStallMs") { (view: RiftTermView, ms: Int) in
        view.debugStallMs = ms
      }

      AsyncFunction("selectAll") { (view: RiftTermView) in view.selectAll() }
      AsyncFunction("clearSelection") { (view: RiftTermView) in view.clearSelection() }
      AsyncFunction("copyScreen") { (view: RiftTermView) in view.copyScreen() }
      AsyncFunction("widen") { (view: RiftTermView, kind: String) in view.widen(kind) }
    }
  }
}
