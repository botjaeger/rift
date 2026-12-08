import { requireOptionalNativeModule } from "expo";

/** The module's link-tap event (ios/RiftKeysModule.swift: the primary action of a link tapped in a read-only text field). */
export interface LinkTapsNative {
  addListener?(event: "onLinkTap", listener: (e: { url: string }) => void): { remove(): void };
}

const native = requireOptionalNativeModule<LinkTapsNative>("RiftKeys");

/**
 * Every web link tapped in a pane's output while subscribed (`onUrl`), which then opens it: iOS
 * opened them itself, the computer's `localhost` pages on the phone's own. Returns the
 * unsubscribe. None without the native event (Android puts a caret in the link instead, an iOS
 * before 17 and a build without it keep the system's way).
 */
export function watchLinkTaps(onUrl: (url: string) => void, mod: LinkTapsNative | null = native): () => void {
  const sub = typeof mod?.addListener === "function" ? mod.addListener("onLinkTap", (e) => onUrl(e.url)) : null;
  return () => sub?.remove();
}
