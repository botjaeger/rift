// The phone's clipboard as a message box's Paste reads it (pending.ts `readClipboard`).

import * as Clipboard from "expo-clipboard";
import { shrinkImage } from "./shrink";
import type { ImageClipboard, TextClipboard } from "./upload";

export const phoneClipboard: ImageClipboard & TextClipboard = {
  hasImageAsync: () => Clipboard.hasImageAsync(),
  getImageAsync: (options) => Clipboard.getImageAsync(options),
  hasStringAsync: () => Clipboard.hasStringAsync(),
  getStringAsync: () => Clipboard.getStringAsync(),
  shrink: shrinkImage,
};
