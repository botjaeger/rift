// Incoming links. A pairing link (rift-remote://pair?…, e.g. from the system camera scanning the
// desktop's QR code) opens the pairing confirmation with the whole link, which parses it; it
// never pairs by itself. A pane's link (rift://host/<key>/pane/<id>, the Live Activity's) while
// the app runs closes the sheets open first, then opens the pane as a page (ui/openOnTop.ts);
// at a cold start it is routed as it is. So does an AI limits link (an ntfy alert's), a sheet.

import { limitsOfLink, openOnTop, paneOfLink, type TopRouter } from "../ui/openOnTop";

// the app's router, read when a link comes (imported then: this file loads before the router)
const appRouter = async (): Promise<TopRouter> => (await import("expo-router")).router;

// The pairing links that launched this app run, already opened. A development Fast Refresh builds
// the router anew, which reads the launch URL again and hands it here as `initial` once more: the
// pairing screen then came back over the screen in use. Kept on the JS global, which a Fast Refresh
// of this file keeps; a full JS start is caught by the spent secret instead (fleet.pairedWith).
const launchLinks = ((globalThis as { __riftLaunchLinks?: Set<string> }).__riftLaunchLinks ??= new Set<string>());

// The URL the router starts from on iOS is expo-linking's `getLinkingURL()`: the LAST link the app
// was opened with, launch or not, kept natively for the process's life. Every JS start after it (a
// development reload, an over-the-air update's restart, Fast Refresh) opened that link again: a
// pairing link the "Pair with …?" screen, a What's new link What's new. Once a link is handled it is
// forgotten there, after this turn (the router may still read it while it starts).
const forgetLink = () => {
  setTimeout(() => {
    void import("expo-linking").then((l) => l.clearInitialURL()).catch(() => undefined);
  }, 0);
};

export function redirectSystemPath({ path, initial }: { path: string; initial: boolean }, nav: () => Promise<TopRouter> = appRouter, forget: () => void = forgetLink): string | null {
  forget();
  try {
    if (/^rift-remote:\/\/pair\b/i.test(path)) {
      if (initial) {
        if (launchLinks.has(path)) return "/";
        launchLinks.add(path);
      }
      return `/pair?link=${encodeURIComponent(path)}`;
    }
    const pane = initial ? null : paneOfLink(path);
    if (pane) {
      // after this link's own handling is skipped (null): a navigation now would race it
      setTimeout(() => void nav().then((r) => openOnTop(r, { pathname: "/host/[key]/pane/[id]", params: { key: pane.key, id: pane.id } })), 0);
      return null;
    }
    const limits = initial ? null : limitsOfLink(path);
    if (limits !== null) {
      setTimeout(() => void nav().then((r) => openOnTop(r, { pathname: "/ai-limits", params: { key: limits } })), 0);
      return null;
    }
    return path;
  } catch {
    return "/";
  }
}
