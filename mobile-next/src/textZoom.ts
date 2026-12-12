// Settings › Text size, kept across runs: the terminal's zoom (paneView.ts `keptZoom`) starts at
// the saved one once the settings are read, and a change from anywhere (Settings, ⋯ › Text size,
// a pinch, a double tap) is saved once it has settled. No React, no native modules.

import { clampZoom } from "./paneView";

/** How long a zoom must stay before it is saved: a pinch passes through many. */
export const TEXT_ZOOM_SAVE_MS = 600;

export interface TextZoomDeps {
  /** The app's store: calls `fn` on every change; returns the unsubscribe. */
  subscribe: (fn: () => void) => () => void;
  /** Whether the settings are read, and the saved zoom. */
  snapshot: () => { ready: boolean; textZoom: number };
  save: (zoom: number) => void;
  /** paneView.ts `setKeptZoom` / `onKeptZoom`. */
  setKept: (zoom: number) => number;
  onKept: (fn: (zoom: number) => void) => () => void;
  setTimer: (fn: () => void, ms: number) => unknown;
  clearTimer: (t: unknown) => void;
}

/** Starts keeping the zoom in step with the settings; returns the stop. */
export function keepTextZoom(d: TextZoomDeps): () => void {
  let started = false;
  let timer: unknown = null;
  const stopKept = d.onKept((z) => {
    if (!started) return;
    if (timer !== null) d.clearTimer(timer);
    timer = d.setTimer(() => {
      timer = null;
      if (clampZoom(z) !== d.snapshot().textZoom) d.save(clampZoom(z));
    }, TEXT_ZOOM_SAVE_MS);
  });
  const start = () => {
    const s = d.snapshot();
    if (started || !s.ready) return;
    // the saved zoom applies before any change is listened for: applying it saves nothing
    d.setKept(s.textZoom);
    started = true;
  };
  const stopStore = d.subscribe(start);
  start();
  return () => {
    stopStore();
    stopKept();
    if (timer !== null) d.clearTimer(timer);
  };
}
