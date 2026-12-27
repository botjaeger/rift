// The lock screen's one Live Activity of what waits (the HigLockNew board): "2 questions waiting ·
// 1 working", the tab (the question itself only with "Show the command"), and Answer, which opens
// its pane. The widget cannot read the computer's theme, so its colours are the app's own dark
// ones (src/ui/palette.ts, Paper at night); the mark keeps the app icon's own colours
// (assets/icon.png).
import ActivityKit
import SwiftUI
import WidgetKit

private func rgb(_ hex: UInt32) -> Color {
  Color(red: Double(hex >> 16 & 0xff) / 255, green: Double(hex >> 8 & 0xff) / 255, blue: Double(hex & 0xff) / 255)
}

// Paper at night
private let ground = rgb(0x1c1b18)
private let text = rgb(0xede8dc)
/// What waits for you, and the Answer button with the ground's colour on it.
private let amber = rgb(0xe3b566)

// The app icon's colours (assets/icon.png): the mark is the logo, whatever the theme.
private let logoInk = rgb(0x0c0d10)
private let logoBlue = rgb(0x5aa2e0)
private let logoBone = rgb(0xebe6da)

/// "1 question waiting", "2 questions waiting".
private func questions(_ n: Int) -> String {
  n == 1 ? "1 question waiting" : "\(n) questions waiting"
}

/// "2 questions waiting · 1 working" with the questions in amber; either part alone.
private func counts(_ s: RiftLiveAttributes.ContentState) -> Text {
  let need = Text(questions(s.need)).fontWeight(.semibold).foregroundColor(amber)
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

  var body: some View {
    let label = Text("Answer")
      .font(.system(size: 14, weight: .semibold))
      .foregroundColor(ground)
      .lineLimit(1)
      .fixedSize()
      .padding(.horizontal, 16)
      .frame(height: 44)
      .background(RoundedRectangle(cornerRadius: 8, style: .continuous).fill(amber))
    if let link { Link(destination: link) { label } } else { label }
  }
}

/// The counts, on one line: smaller before it is cut.
private struct CountsRow: View {
  let state: RiftLiveAttributes.ContentState

  var body: some View {
    counts(state)
      .font(.system(size: 14))
      .foregroundColor(text)
      .lineLimit(1)
      .minimumScaleFactor(0.8)
  }
}

/// The line under the counts; none when there is nothing to say.
private struct WaitLine: View {
  let state: RiftLiveAttributes.ContentState
  let stale: Bool

  var body: some View {
    let words = line(state, stale: stale)
    if !words.isEmpty {
      Text(words)
        .font(.system(size: 14))
        .foregroundColor(text)
        .lineLimit(1)
        .truncationMode(.tail)
    }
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
          if context.state.need > 0 { AnswerButton(link: URL(string: context.state.link)) }
        }
        DynamicIslandExpandedRegion(.center) {
          CountsRow(state: context.state)
        }
        DynamicIslandExpandedRegion(.bottom) {
          WaitLine(state: context.state, stale: context.isStale)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
      } compactLeading: {
        Mark(size: 20, radius: 5)
      } compactTrailing: {
        // how many questions wait (amber), else how many work
        Text("\(context.state.need > 0 ? context.state.need : context.state.working)")
          .font(.system(size: 14, weight: .bold, design: .monospaced))
          .foregroundColor(context.state.need > 0 ? amber : text)
      } minimal: {
        // beside another app's activity: the number of questions, else the mark
        if context.state.need > 0 {
          Text("\(context.state.need)")
            .font(.system(size: 14, weight: .bold, design: .monospaced))
            .foregroundColor(amber)
            .minimumScaleFactor(0.6)
            .accessibilityLabel(questions(context.state.need))
        } else {
          Mark(size: 20, radius: 5)
        }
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
