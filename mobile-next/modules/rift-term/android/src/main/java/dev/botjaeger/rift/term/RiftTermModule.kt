package dev.botjaeger.rift.term

import expo.modules.kotlin.modules.Module
import expo.modules.kotlin.modules.ModuleDefinition

class RiftTermModule : Module() {
  override fun definition() = ModuleDefinition {
    Name("RiftTerm")

    View(RiftTermView::class) {
      Events("onStats", "onLink", "onTapCell", "onCopy", "onWheel", "onScreen", "onZoom", "onSelection")

      Prop("palette") { view: RiftTermView, tokens: String? ->
        view.setPalette(tokens)
      }

      Prop("demoRows") { view: RiftTermView, rows: Int ->
        view.setDemoRows(rows)
      }

      Prop("demoFullScreen") { view: RiftTermView, on: Boolean ->
        view.setDemoFullScreen(on)
      }

      Prop("haptics") { view: RiftTermView, on: Boolean? ->
        view.haptics = on ?: true
      }

      Prop("zoom") { view: RiftTermView, z: Double ->
        view.setZoom(z.toFloat())
      }

      Prop("fitCols") { view: RiftTermView, cols: Int ->
        view.setFit(cols, view.fitFontNow())
      }

      Prop("fitFont") { view: RiftTermView, size: Double ->
        view.setFit(view.fitColsNow(), size.toFloat())
      }

      Prop("longLines") { view: RiftTermView, mode: String? ->
        view.longLines = mode ?: "auto"
      }

      Prop("longLinesAsked") { view: RiftTermView, count: Int? ->
        view.longLinesAsked = count ?: 0
      }

      Prop("debugStallMs") { view: RiftTermView, ms: Int ->
        view.setStall(ms)
      }

      AsyncFunction("selectAll") { view: RiftTermView -> view.selectAll() }
      AsyncFunction("clearSelection") { view: RiftTermView -> view.clearSelection() }
      AsyncFunction("copyScreen") { view: RiftTermView -> view.copyScreen() }
      AsyncFunction("widen") { view: RiftTermView, kind: String -> view.widen(kind) }
    }
  }
}
