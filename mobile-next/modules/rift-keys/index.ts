// Hardware and soft-keyboard key capture for the terminal view and the composer's shortcuts
// (iOS: ios/KeyCaptureView.swift, Android: android/…/KeyCaptureView.kt, web: the .web.tsx), and
// whether a hardware keyboard is connected (iOS: ios/RiftKeysModule.swift).
export { KeyCaptureView } from "./src/KeyCaptureView";
export { clipboardFiles } from "./src/clipboardFile";
export { dismissKeyboard } from "./src/dismissKeyboard";
export { hardwareKeyboardNow, useHardwareKeyboard, watchHardwareKeyboard, watchPaneShortcuts } from "./src/hardwareKeyboard";
export type { KeyCaptureHandle, KeyCaptureMode, KeyCaptureViewProps, KeyEvent, TextEvent } from "./src/types";
