// The lock screen's one Live Activity of what waits (iOS 16.2+; ios/RiftLiveModule.swift and the
// widget in targets/RiftLive). Elsewhere, or in a build without the module, nothing happens.
import { requireOptionalNativeModule } from "expo";

interface RiftLiveNative {
  isSupported(): boolean;
  /** `link`: the pane Answer (and a tap) opens. */
  start(need: number, working: number, line: string, link: string): Promise<string | null>;
  update(id: string, need: number, working: number, line: string, link: string): Promise<void>;
  end(id: string): Promise<void>;
  ids(): Promise<string[]>;
}

const native = requireOptionalNativeModule<RiftLiveNative>("RiftLive");

/** What the activity shows (src/live.ts `LiveState`). */
export interface LiveContent {
  need: number;
  working: number;
  line: string;
  link: string;
}

export const liveActivities = {
  supported: (): boolean => {
    try {
      return native?.isSupported() ?? false;
    } catch {
      return false;
    }
  },
  start: (s: LiveContent) => (native ? native.start(s.need, s.working, s.line, s.link).catch(() => null) : Promise.resolve(null)),
  update: (id: string, s: LiveContent) =>
    native ? native.update(id, s.need, s.working, s.line, s.link).catch(() => undefined) : Promise.resolve(),
  end: (id: string) => (native ? native.end(id).catch(() => undefined) : Promise.resolve()),
  ids: () => (native ? native.ids().catch(() => []) : Promise.resolve([])),
};
