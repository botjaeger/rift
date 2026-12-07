// Incoming links. A pairing link (rift-remote://pair?…, e.g. from the system camera scanning the
// desktop's QR code) opens the pairing confirmation with the whole link, which parses it; it
// never pairs by itself. A pane's link (rift://host/<key>/pane/<id>, the Live Activity's) while
// the app runs closes the sheets open first, then opens the pane as a page (ui/openOnTop.ts);
// at a cold start it is routed as it is.

import { openOnTop, paneOfLink, type TopRouter } from "../ui/openOnTop";

// the app's router, read when a link comes (imported then: this file loads before the router)
const appRouter = async (): Promise<TopRouter> => (await import("expo-router")).router;

export function redirectSystemPath({ path, initial }: { path: string; initial: boolean }, nav: () => Promise<TopRouter> = appRouter): string | null {
  try {
    if (/^rift-remote:\/\/pair\b/i.test(path)) return `/pair?link=${encodeURIComponent(path)}`;
    const pane = initial ? null : paneOfLink(path);
    if (pane) {
      // after this link's own handling is skipped (null): a navigation now would race it
      setTimeout(() => void nav().then((r) => openOnTop(r, { pathname: "/host/[key]/pane/[id]", params: { key: pane.key, id: pane.id } })), 0);
      return null;
    }
    return path;
  } catch {
    return "/";
  }
}
