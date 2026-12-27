import ExpoModulesCore
import UIKit

/// The app icon's menu (app.json `UIApplicationShortcutItems`): the item chosen, kept until JS takes it
/// (a cold start) and told to JS that listens (`onAppAction`).
public class RiftAppActions: ExpoAppDelegateSubscriber {
  static var pending: String?
  static weak var module: RiftKeysModule?

  public func application(
    _ application: UIApplication, performActionFor shortcutItem: UIApplicationShortcutItem,
    completionHandler: @escaping (Bool) -> Void
  ) {
    RiftAppActions.pending = shortcutItem.type
    RiftAppActions.module?.sendEvent("onAppAction", [:])
    completionHandler(true)
  }

  static func take() -> String? {
    defer { pending = nil }
    return pending
  }
}
