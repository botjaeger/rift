import ActivityKit
import ExpoModulesCore

/// Starts, updates and ends the lock screen's one Live Activity of what waits on the Rift
/// computers (the UxLock board). Only while the app runs: updates and the end after the app was
/// suspended would need ActivityKit push, which this build has no APNs entitlement for
/// (mobile/README.md › Push).
public class RiftLiveModule: Module {
  /// Shown as out of date this long after its last update: an app that was closed or killed
  /// updates it no more (the next launch ends it).
  private static func staleDate() -> Date { Date().addingTimeInterval(60 * 60) }

  public func definition() -> ModuleDefinition {
    Name("RiftLive")

    Function("isSupported") { () -> Bool in
      if #available(iOS 16.2, *) {
        return ActivityAuthorizationInfo().areActivitiesEnabled
      }
      return false
    }

    AsyncFunction("start") { (need: Int, working: Int, line: String, link: String) -> String? in
      guard #available(iOS 16.2, *), ActivityAuthorizationInfo().areActivitiesEnabled else { return nil }
      let state = RiftLiveAttributes.ContentState(need: need, working: working, line: line, link: link)
      let activity = try Activity.request(
        attributes: RiftLiveAttributes(), content: ActivityContent(state: state, staleDate: Self.staleDate()), pushType: nil)
      return activity.id
    }

    AsyncFunction("update") { (id: String, need: Int, working: Int, line: String, link: String) in
      guard #available(iOS 16.2, *) else { return }
      let state = RiftLiveAttributes.ContentState(need: need, working: working, line: line, link: link)
      for activity in Activity<RiftLiveAttributes>.activities where activity.id == id {
        await activity.update(ActivityContent(state: state, staleDate: Self.staleDate()))
      }
    }

    // nothing waits or works any more: it leaves the lock screen at once
    AsyncFunction("end") { (id: String) in
      guard #available(iOS 16.2, *) else { return }
      for activity in Activity<RiftLiveAttributes>.activities where activity.id == id {
        await activity.end(nil, dismissalPolicy: .immediate)
      }
    }

    AsyncFunction("ids") { () -> [String] in
      guard #available(iOS 16.2, *) else { return [] }
      return Activity<RiftLiveAttributes>.activities.map { $0.id }
    }
  }
}
