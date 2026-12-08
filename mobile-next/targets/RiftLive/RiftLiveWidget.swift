// The lock screen's one Live Activity of what waits (the UxLock board): "2 need you · 1 working",
// the newest question (else the newest working command), and Answer, which opens its pane
// (boards LiveActivity, LiveActivityWorking, LiveActivityStale, IslandExpanded, IslandCompact,
// IslandCompactWorking, IslandMinimal). The widget cannot read the computer's theme, so its
// colours are the app's fallback theme, Dark Default (src/themes.data.ts, src/ui/palette.ts);
// the mark keeps the app icon's own colours (assets/icon.png).
import ActivityKit
import SwiftUI
import WidgetKit

private func rgb(_ hex: UInt32) -> Color {
  Color(red: Double(hex >> 16 & 0xff) / 255, green: Double(hex >> 8 & 0xff) / 255, blue: Double(hex & 0xff) / 255)
}

// Dark Default's tokens
private let bg = rgb(0x050505)
private let textBright = rgb(0xffffff)
private let text = rgb(0xe6e6e6)
private let textDim = rgb(0x9b9b9b)
private let warning = rgb(0xe5a01a)
/// The theme's `border`, #ffffff1a (26 / 255).
private let hairline = Color.white.opacity(26.0 / 255)
/// The card's ground: bg at 92 %, as the board lays it over the wallpaper.
private let ground = bg.opacity(0.92)
/// The Answer button: bone (text_bright) with bg on it, as the app's bone/onBone.
private let bone = textBright
private let onBone = bg

// The app icon's colours (assets/icon.png): the mark is the logo, whatever the theme.
private let logoInk = rgb(0x0c0d10)
private let logoBlue = rgb(0x5aa2e0)
private let logoBone = rgb(0xebe6da)

/// "1 needs you", "2 need you": as the app says it (src/ui/needYou.ts).
private func needYou(_ n: Int) -> String {
  n == 1 ? "1 needs you" : "\(n) need you"
}

/// "2 need you · 1 working" with the need part bold and bright; "2 need you" / "1 working" alone.
private func counts(_ s: RiftLiveAttributes.ContentState) -> Text {
  let need = Text(needYou(s.need)).fontWeight(.bold).foregroundColor(textBright)
  let working = Text("\(s.working) working")
  if s.need > 0 && s.working > 0 { return Text("\(need) · \(working)") }
  return s.need > 0 ? need : working
}

/// The line under the counts; once stale (no update for its hour: the app is closed or
/// suspended), what it said may be over, so it says to open Rift instead.
private func line(_ s: RiftLiveAttributes.ContentState, stale: Bool) -> String {
  stale ? "Open Rift to see what waits now" : s.line
}

/// The Rift mark (the app icon): a blue rounded chevron and a bone cursor on the ink ground.
private struct Mark: View {
  var size: CGFloat = 34
  var radius: CGFloat = 8

  var body: some View {
    Canvas { ctx, canvas in
      let k = canvas.width / 1024
      ctx.fill(Path(CGRect(origin: .zero, size: canvas)), with: .color(logoInk))
      var chevron = Path()
      chevron.move(to: CGPoint(x: 292 * k, y: 322 * k))
      chevron.addLine(to: CGPoint(x: 490 * k, y: 512 * k))
      chevron.addLine(to: CGPoint(x: 292 * k, y: 700 * k))
      ctx.stroke(chevron, with: .color(logoBlue), style: StrokeStyle(lineWidth: 118 * k, lineCap: .round, lineJoin: .round))
      let cursor = CGRect(x: 616 * k, y: 338 * k, width: 174 * k, height: 348 * k)
      ctx.fill(Path(roundedRect: cursor, cornerRadius: 22 * k), with: .color(logoBone))
    }
    .frame(width: size, height: size)
    .clipShape(RoundedRectangle(cornerRadius: radius, style: .continuous))
  }
}

/// The one button: opens the newest question's pane.
private struct AnswerButton: View {
  let link: URL?
  var height: CGFloat = 32

  var body: some View {
    let label = Text("Answer")
      .font(.system(size: 14, weight: .semibold))
      .foregroundColor(onBone)
      .padding(.horizontal, 14)
      .frame(height: height)
      .background(Capsule().fill(bone))
    if let link { Link(destination: link) { label } } else { label }
  }
}

/// The counts row: the warning dot when something needs you, then the counts.
private struct CountsRow: View {
  let state: RiftLiveAttributes.ContentState
  var dot: CGFloat = 9

  var body: some View {
    HStack(spacing: 7) {
      // warning: something needs you (the app's needs-you dot)
      if state.need > 0 {
        Circle().fill(warning).frame(width: dot, height: dot)
      }
      counts(state)
        .font(.system(size: 15))
        .foregroundColor(text)
        .lineLimit(1)
    }
  }
}

/// The line under the counts, dim.
private struct WaitLine: View {
  let state: RiftLiveAttributes.ContentState
  let stale: Bool

  var body: some View {
    Text(line(state, stale: stale))
      .font(.system(size: 13.5))
      .foregroundColor(textDim)
      .lineLimit(1)
      .truncationMode(.tail)
  }
}

private struct LockScreen: View {
  let state: RiftLiveAttributes.ContentState
  var stale = false

  var body: some View {
    HStack(spacing: 12) {
      Mark(size: 28, radius: 7)
      VStack(alignment: .leading, spacing: 3) {
        CountsRow(state: state)
        WaitLine(state: state, stale: stale)
      }
      Spacer(minLength: 8)
      if state.need > 0 { AnswerButton(link: URL(string: state.link)) }
    }
    .padding(.vertical, 14)
    .padding(.horizontal, 16)
    .overlay(RoundedRectangle(cornerRadius: 22, style: .continuous).stroke(hairline, lineWidth: 1))
  }
}

struct RiftLiveActivity: Widget {
  var body: some WidgetConfiguration {
    ActivityConfiguration(for: RiftLiveAttributes.self) { context in
      LockScreen(state: context.state, stale: context.isStale)
        .activityBackgroundTint(ground)
        .activitySystemActionForegroundColor(text)
        // a tap opens the pane it shows
        .widgetURL(URL(string: context.state.link))
    } dynamicIsland: { context in
      DynamicIsland {
        DynamicIslandExpandedRegion(.leading) { Mark(size: 28, radius: 7) }
        DynamicIslandExpandedRegion(.trailing) {
          if context.state.need > 0 { AnswerButton(link: URL(string: context.state.link), height: 30) }
        }
        DynamicIslandExpandedRegion(.center) {
          CountsRow(state: context.state, dot: 8)
        }
        DynamicIslandExpandedRegion(.bottom) {
          WaitLine(state: context.state, stale: context.isStale)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
      } compactLeading: {
        Mark(size: 20, radius: 5)
      } compactTrailing: {
        // how many need you (warning), else how many work
        Text("\(context.state.need > 0 ? context.state.need : context.state.working)")
          .font(.system(size: 14, weight: .bold, design: .monospaced))
          .foregroundColor(context.state.need > 0 ? warning : textBright)
      } minimal: {
        Mark(size: 20, radius: 5)
      }
      .widgetURL(URL(string: context.state.link))
    }
  }
}

@main
struct RiftLiveBundle: WidgetBundle {
  var body: some Widget {
    RiftLiveActivity()
  }
}
