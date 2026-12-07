// The lock screen's one Live Activity of what waits (the UxLock board): "2 need you · 1 working",
// the newest question (else the newest working command), and Answer, which opens its pane.
// Colours from the identity kit (src/ui/palette.ts NIGHT).
import ActivityKit
import SwiftUI
import WidgetKit

private func rgb(_ hex: UInt32) -> Color {
  Color(red: Double(hex >> 16 & 0xff) / 255, green: Double(hex >> 8 & 0xff) / 255, blue: Double(hex & 0xff) / 255)
}

private let ink = rgb(0x0c0d10)
private let txt = rgb(0xe8eaf0)
private let blue = rgb(0x5aa2e0)
private let bone = rgb(0xebe6da)
private let onbone = rgb(0x0c0d10)
private let amber = rgb(0xf2b33d)
/// The board's card ground, rgba(14,16,20,.92).
private let ground = Color(red: 14 / 255, green: 16 / 255, blue: 20 / 255).opacity(0.92)

/// "1 needs you", "2 need you": as the app says it (src/ui/needYou.ts).
private func needYou(_ n: Int) -> String {
  n == 1 ? "1 needs you" : "\(n) need you"
}

/// "2 need you · 1 working" with the need part bold; "2 need you" / "1 working" alone.
private func counts(_ s: RiftLiveAttributes.ContentState) -> Text {
  let need = Text(needYou(s.need)).fontWeight(.semibold)
  let working = Text("\(s.working) working")
  if s.need > 0 && s.working > 0 { return need + Text(" · ") + working }
  return s.need > 0 ? need : working
}

/// The line under the counts; once stale (no update for its hour: the app is closed or
/// suspended), what it said may be over, so it says to open Rift instead.
private func line(_ s: RiftLiveAttributes.ContentState, stale: Bool) -> String {
  stale ? "Open Rift to see what waits now" : s.line
}

/// The Rift mark (IdIcon): a blue rounded chevron and a bone cursor on the ink ground.
private struct Mark: View {
  var size: CGFloat = 34
  var radius: CGFloat = 8

  var body: some View {
    Canvas { ctx, canvas in
      let k = canvas.width / 1024
      ctx.fill(Path(CGRect(origin: .zero, size: canvas)), with: .color(ink))
      var chevron = Path()
      chevron.move(to: CGPoint(x: 292 * k, y: 322 * k))
      chevron.addLine(to: CGPoint(x: 490 * k, y: 512 * k))
      chevron.addLine(to: CGPoint(x: 292 * k, y: 700 * k))
      ctx.stroke(chevron, with: .color(blue), style: StrokeStyle(lineWidth: 118 * k, lineCap: .round, lineJoin: .round))
      let cursor = CGRect(x: 616 * k, y: 338 * k, width: 174 * k, height: 348 * k)
      ctx.fill(Path(roundedRect: cursor, cornerRadius: 22 * k), with: .color(bone))
    }
    .frame(width: size, height: size)
    .clipShape(RoundedRectangle(cornerRadius: radius, style: .continuous))
  }
}

/// The one button: opens the newest question's pane.
private struct AnswerButton: View {
  let link: URL?
  var height: CGFloat = 34

  var body: some View {
    let label = Text("Answer")
      .font(.system(size: 13.5, weight: .semibold))
      .foregroundColor(onbone)
      .padding(.horizontal, 14)
      .frame(height: height)
      .background(Capsule().fill(bone))
    if let link { Link(destination: link) { label } } else { label }
  }
}

private struct LockScreen: View {
  let state: RiftLiveAttributes.ContentState
  var stale = false

  var body: some View {
    HStack(spacing: 10) {
      // amber: something needs you (the identity's needs-you mark)
      if state.need > 0 {
        Circle().fill(amber).frame(width: 10, height: 10)
      }
      VStack(alignment: .leading, spacing: 1) {
        counts(state)
          .font(.system(size: 14))
          .foregroundColor(txt)
          .lineLimit(1)
        Text(line(state, stale: stale))
          .font(.system(size: 12.5))
          .foregroundColor(txt.opacity(0.7))
          .lineLimit(1)
      }
      Spacer(minLength: 8)
      if state.need > 0 { AnswerButton(link: URL(string: state.link)) }
    }
    .padding(.vertical, 14)
    .padding(.horizontal, 16)
    .overlay(RoundedRectangle(cornerRadius: 22, style: .continuous).stroke(Color.white.opacity(0.08), lineWidth: 1))
  }
}

struct RiftLiveActivity: Widget {
  var body: some WidgetConfiguration {
    ActivityConfiguration(for: RiftLiveAttributes.self) { context in
      LockScreen(state: context.state, stale: context.isStale)
        .activityBackgroundTint(ground)
        .activitySystemActionForegroundColor(txt)
        // a tap opens the pane it shows
        .widgetURL(URL(string: context.state.link))
    } dynamicIsland: { context in
      DynamicIsland {
        DynamicIslandExpandedRegion(.leading) { Mark(size: 28, radius: 7) }
        DynamicIslandExpandedRegion(.trailing) {
          if context.state.need > 0 { AnswerButton(link: URL(string: context.state.link), height: 30) }
        }
        DynamicIslandExpandedRegion(.center) {
          counts(context.state)
            .font(.system(size: 14))
            .foregroundColor(txt)
            .lineLimit(1)
        }
        DynamicIslandExpandedRegion(.bottom) {
          Text(line(context.state, stale: context.isStale))
            .font(.system(size: 12.5))
            .foregroundColor(txt.opacity(0.7))
            .lineLimit(1)
        }
      } compactLeading: {
        Mark(size: 20, radius: 5)
      } compactTrailing: {
        // how many need you (amber), else how many work
        Text("\(context.state.need > 0 ? context.state.need : context.state.working)")
          .font(.system(size: 13, weight: .semibold))
          .monospacedDigit()
          .foregroundColor(context.state.need > 0 ? amber : txt)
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
