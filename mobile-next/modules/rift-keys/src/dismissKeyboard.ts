import { requireOptionalNativeModule } from "expo";
import { Keyboard } from "react-native";

/** The module's keyboard function (ios/RiftKeysModule.swift: resigns the app's first responder). */
export interface DismissKeyboardNative {
  dismissKeyboard?(): void;
}

const native = requireOptionalNativeModule<DismissKeyboardNative>("RiftKeys");

/**
 * Puts the soft keyboard away, whoever holds it: a React Native field (`Keyboard.dismiss()`) or a
 * native view that took the focus itself, such as the terminal's key capture (raw typing into a
 * full-screen program), which `Keyboard.dismiss()` alone never reaches. The app's only way to hide
 * the keyboard (test/keyboard-dismiss.test.ts).
 */
export function dismissKeyboard(mod: DismissKeyboardNative | null = native, rn: { dismiss(): void } = Keyboard): void {
  rn.dismiss();
  try {
    if (typeof mod?.dismissKeyboard === "function") mod.dismissKeyboard();
  } catch {
    // a build without the native function: the React Native fields were blurred above
  }
}
