import ExpoModulesCore
import UIKit
import UniformTypeIdentifiers

/// The clipboard's file on iOS (a Files copy), as android/…/RiftClipboardModule.kt reads a content
/// URI: its name and bytes in base64, `none` when the clipboard holds no file, or why it cannot go.
/// Reading the clipboard asks "Allow Paste" as any read does (the key row's and Attach's Paste).
public class RiftClipboardModule: Module {
  /// Over this a file does not go (MAX_UPLOAD_BYTES of the protocol).
  private static let maxBytes = 10 * 1024 * 1024

  public func definition() -> ModuleDefinition {
    Name("RiftClipboard")
    AsyncFunction("clipFile") { (promise: Promise) in
      DispatchQueue.main.async {
        // images and text are read by expo-clipboard; a file is data that is neither
        guard let item = UIPasteboard.general.itemProviders.first(where: { Self.fileType(of: $0) != nil }),
          let id = Self.fileType(of: item)
        else {
          promise.resolve(["status": "none"])
          return
        }
        item.loadFileRepresentation(forTypeIdentifier: id) { url, _ in
          var payload: [String: Any] = ["status": "unreadable"]
          if let url {
            let size = (try? url.resourceValues(forKeys: [.fileSizeKey]))?.fileSize ?? Int.max
            if size > Self.maxBytes {
              payload = ["status": "too_large"]
            } else if let data = try? Data(contentsOf: url) {
              var name = url.lastPathComponent
              if url.pathExtension.isEmpty, let ext = UTType(id)?.preferredFilenameExtension {
                name += ".\(ext)"
              }
              payload = ["status": "ok", "name": name, "data": data.base64EncodedString()]
            }
          }
          promise.resolve(payload)
        }
      }
    }
  }

  /// The type a copied file's bytes load as: data, but not an image, text or a URL's own form.
  private static func fileType(of item: NSItemProvider) -> String? {
    if item.canLoadObject(ofClass: UIImage.self) || item.canLoadObject(ofClass: NSString.self) {
      return nil
    }
    return item.registeredTypeIdentifiers.first { id in
      guard let type = UTType(id) else {
        return false
      }
      return type.conforms(to: .data) && !type.conforms(to: .url)
    }
  }
}
