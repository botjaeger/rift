import ExpoModulesCore
import GameController
import UIKit

public class RiftKeysModule: Module {
  private var keyboardObservers: [NSObjectProtocol] = []

  /// The module that posts the pane's ⌘ shortcuts while JS listens (one app, one module).
  fileprivate static weak var shortcuts: RiftKeysModule?

  /// The pane's own: ⌘T a new tab, ⌘[ / ⌘] the previous / next tab (the UxHardware board). On the
  /// key window's root view controller: in the responder chain of any field or view in the app,
  /// and taken with nothing focused too (a hardware keyboard needs no field to press ⌘]).
  private static let paneCommands: [UIKeyCommand] = ["t", "[", "]"].map { input in
    let command = UIKeyCommand(input: input, modifierFlags: .command, action: #selector(UIResponder.riftPaneShortcut(_:)))
    command.wantsPriorityOverSystemBehavior = true
    return command
  }

  private static func rootController() -> UIViewController? {
    UIApplication.shared.connectedScenes
      .compactMap { ($0 as? UIWindowScene)?.keyWindow }
      .first?.rootViewController
  }

  fileprivate func postShortcut(_ input: String) {
    sendEvent("onPaneShortcut", ["key": input, "code": "", "ctrl": false, "alt": false, "shift": false, "meta": true])
  }

  public func definition() -> ModuleDefinition {
    Name("RiftKeys")

    // A hardware keyboard (Bluetooth, Smart Keyboard, the simulator's Mac keyboard) is connected:
    // the pane's key row hides while it is (the UxHardware board). onPaneShortcut: ⌘T, ⌘[ or ⌘]
    // was pressed on it, as a key event.
    Events("onHardwareKeyboard", "onPaneShortcut")

    Function("hardwareKeyboard") { () -> Bool in
      GCKeyboard.coalesced != nil
    }

    // Puts the soft keyboard away whoever holds it: React Native's Keyboard.dismiss() only blurs
    // its own text fields, never the terminal's key capture view (a native first responder).
    Function("dismissKeyboard") {
      DispatchQueue.main.async {
        UIApplication.shared.sendAction(#selector(UIResponder.resignFirstResponder), to: nil, from: nil, for: nil)
      }
    }

    OnStartObserving("onHardwareKeyboard") {
      let center = NotificationCenter.default
      let send: (Notification) -> Void = { [weak self] _ in
        self?.sendEvent("onHardwareKeyboard", ["connected": GCKeyboard.coalesced != nil])
      }
      self.keyboardObservers = [
        center.addObserver(forName: .GCKeyboardDidConnect, object: nil, queue: .main, using: send),
        center.addObserver(forName: .GCKeyboardDidDisconnect, object: nil, queue: .main, using: send),
      ]
    }

    OnStopObserving("onHardwareKeyboard") {
      self.keyboardObservers.forEach(NotificationCenter.default.removeObserver)
      self.keyboardObservers = []
    }

    OnStartObserving("onPaneShortcut") {
      RiftKeysModule.shortcuts = self
      DispatchQueue.main.async {
        guard let root = RiftKeysModule.rootController() else {
          return
        }
        for command in RiftKeysModule.paneCommands where !(root.keyCommands ?? []).contains(command) {
          root.addKeyCommand(command)
        }
      }
    }

    OnStopObserving("onPaneShortcut") {
      RiftKeysModule.shortcuts = nil
      DispatchQueue.main.async {
        RiftKeysModule.paneCommands.forEach { RiftKeysModule.rootController()?.removeKeyCommand($0) }
      }
    }

    View(KeyCaptureView.self) {
      Events("onText", "onKey", "onFocusChange", "onPaste")

      Prop("mode") { (view: KeyCaptureView, mode: String) in
        view.mode = mode == "terminal" ? .terminal : .shortcuts
      }

      Prop("captureTab") { (view: KeyCaptureView, capture: Bool) in
        view.captureTab = capture
      }

      AsyncFunction("focus") { (view: KeyCaptureView) in
        view.focusCapture()
      }.runOnQueue(.main)

      AsyncFunction("blur") { (view: KeyCaptureView) in
        view.blurCapture()
      }.runOnQueue(.main)
    }
  }
}

extension UIResponder {
  /// A pane ⌘ shortcut's action: whichever responder the key command reaches first (the focused
  /// field, a view, the root view controller) hands it to the module.
  @objc func riftPaneShortcut(_ command: UIKeyCommand) {
    guard let input = command.input else {
      return
    }
    RiftKeysModule.shortcuts?.postShortcut(input)
  }
}
