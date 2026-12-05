import { requireOptionalNativeModule } from "expo";

/** What RiftClipboardModule (android/…/RiftClipboardModule.kt, ios/RiftClipboardModule.swift) reads of the clip (upload.ts `NativeFile`). */
export interface ClipFile {
  status: "none" | "ok" | "too_large" | "unreadable";
  data?: string;
  name?: string;
}

/** The clipboard's file (Android: a content URI; iOS: a Files copy); null on the web and on an older build. */
export const clipboardFiles = requireOptionalNativeModule<{ clipFile(): Promise<ClipFile> }>("RiftClipboard");
