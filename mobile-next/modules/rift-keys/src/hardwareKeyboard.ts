import { requireOptionalNativeModule } from "expo";
import { useEffect, useState } from "react";
import type { KeyEvent } from "./types";

/** The module's hardware keyboard functions (ios/RiftKeysModule.swift: GameController's GCKeyboard, the root's key commands). */
export interface HardwareKeyboardNative {
  hardwareKeyboard?(): boolean;
  addListener?(event: "onHardwareKeyboard", listener: (e: { connected: boolean }) => void): { remove(): void };
}

const native = requireOptionalNativeModule<HardwareKeyboardNative>("RiftKeys");

/** Whether a hardware keyboard is connected now; false in a build without the native function (Android, the web, an app before it). */
export function hardwareKeyboardNow(mod: HardwareKeyboardNative | null = native): boolean {
  try {
    return typeof mod?.hardwareKeyboard === "function" && mod.hardwareKeyboard() === true;
  } catch {
    return false;
  }
}

/** Every connect and disconnect after now (`onChange`); returns the unsubscribe. None without the native event. */
export function watchHardwareKeyboard(onChange: (connected: boolean) => void, mod: HardwareKeyboardNative | null = native): () => void {
  const sub = typeof mod?.addListener === "function" ? mod.addListener("onHardwareKeyboard", (e) => onChange(e.connected === true)) : null;
  return () => sub?.remove();
}

/** A hardware keyboard is connected (the key row hides: the UxHardware board). */
export function useHardwareKeyboard(): boolean {
  const [connected, setConnected] = useState(() => hardwareKeyboardNow());
  useEffect(() => watchHardwareKeyboard(setConnected), []);
  return connected;
}

/**
 * Every ⌘T, ⌘[ and ⌘] pressed on a hardware keyboard while subscribed, focused field or none, as a
 * key event (`onKey`); returns the unsubscribe. None without the native event (Android, the web).
 */
export function watchPaneShortcuts(onKey: (e: KeyEvent) => void, mod: PaneShortcutsNative | null = native as PaneShortcutsNative | null): () => void {
  const sub = typeof mod?.addListener === "function" ? mod.addListener("onPaneShortcut", onKey) : null;
  return () => sub?.remove();
}

/** The module's ⌘ shortcut event (ios/RiftKeysModule.swift: key commands on the root view controller). */
export interface PaneShortcutsNative {
  addListener?(event: "onPaneShortcut", listener: (e: KeyEvent) => void): { remove(): void };
}
