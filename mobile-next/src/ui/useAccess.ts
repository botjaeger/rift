// The phone's Bold Text and Increase Contrast (Android: High contrast text), kept up to date while
// the app runs.
import { useSyncExternalStore } from "react";
import { AccessibilityInfo, Platform } from "react-native";
import type { Access } from "./theme";

let now: Access = { bold: false, contrast: false };
const listeners = new Set<() => void>();
let started = false;

function set(next: Partial<Access>) {
  const to = { ...now, ...next };
  if (to.bold === now.bold && to.contrast === now.contrast) return;
  now = to;
  listeners.forEach((l) => l());
}

function start() {
  if (started || Platform.OS === "web") return;
  started = true;
  const bold = (on: boolean) => set({ bold: on });
  const contrast = (on: boolean) => set({ contrast: on });
  const none = () => undefined;
  if (Platform.OS === "ios") {
    void AccessibilityInfo.isBoldTextEnabled().then(bold, none);
    void AccessibilityInfo.isDarkerSystemColorsEnabled().then(contrast, none);
    AccessibilityInfo.addEventListener("boldTextChanged", bold);
    AccessibilityInfo.addEventListener("darkerSystemColorsChanged", contrast);
  } else {
    void AccessibilityInfo.isHighTextContrastEnabled().then(contrast, none);
    AccessibilityInfo.addEventListener("highTextContrastChanged", contrast);
  }
}

const subscribe = (l: () => void) => {
  start();
  listeners.add(l);
  return () => void listeners.delete(l);
};

/** Bold Text and Increase Contrast now, for `paletteOf`. */
export function useAccess(): Access {
  return useSyncExternalStore(subscribe, () => now, () => now);
}
