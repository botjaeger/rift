import { requireOptionalNativeModule } from "expo";

/** The module's app icon menu (ios/RiftAppActions.swift). */
export interface AppActionNative {
  takeAppAction?(): string | null;
  addListener?(event: "onAppAction", listener: () => void): { remove(): void };
}

const native = requireOptionalNativeModule<AppActionNative>("RiftKeys");

/** The item of the app icon's menu that was chosen and not yet taken (its type in app.json), once; else null. */
export function takeAppAction(mod: AppActionNative | null = native): string | null {
  return typeof mod?.takeAppAction === "function" ? mod.takeAppAction() : null;
}

/** Calls `onAction` when an item is chosen while the app runs. Returns the unsubscribe. iOS only. */
export function watchAppAction(onAction: () => void, mod: AppActionNative | null = native): () => void {
  const sub = typeof mod?.takeAppAction === "function" && typeof mod.addListener === "function" ? mod.addListener("onAppAction", onAction) : null;
  return () => sub?.remove();
}
