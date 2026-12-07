// The Live Activity's data, the same in the app (modules/rift-live, a copy the plugin keeps in
// step) and in the widget extension (targets/RiftLive): ActivityKit matches them by name and
// shape.
import ActivityKit
import Foundation

/// The one activity of what waits (the UxLock board): nothing fixed, all of it in the state.
public struct RiftLiveAttributes: ActivityAttributes {
  public struct ContentState: Codable, Hashable {
    /// Questions that need you ("2 need you").
    public var need: Int
    /// "Notify me" waits still working ("1 working").
    public var working: Int
    /// The newest question, else the newest working command ("project2: Create file docs/json.md?").
    public var line: String
    /// The pane Answer (and a tap) opens ("rift://host/<key>/pane/<id>").
    public var link: String

    public init(need: Int, working: Int, line: String, link: String) {
      self.need = need
      self.working = working
      self.line = line
      self.link = link
    }
  }

  public init() {}
}
