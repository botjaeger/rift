/** The router calls a page opened from outside the app needs (expo-router's `router`). */
export interface TopRouter {
  canDismiss(): boolean;
  dismissAll(): void;
  push(href: { pathname: string; params: Record<string, string> }): void;
}

/**
 * Opens a page from outside the app (a link, a tapped alert) as a page of the root's stack: the
 * sheets open now (All tabs, New, This pane) close first. Pushed over a sheet, the page was
 * presented as a modal inside it (Metro: "Route … has no presentation option"), its Back the
 * sheet's.
 */
export function openOnTop(router: TopRouter, href: { pathname: string; params: Record<string, string> }): void {
  if (router.canDismiss()) router.dismissAll();
  router.push(href);
}

/** A pane link's computer and pane (`rift://host/<key>/pane/<id>`, live.ts `paneLink`), else null. */
export function paneOfLink(path: string): { key: string; id: string } | null {
  const m = /(?:^|\/)host\/([^/?#]+)\/pane\/(\d+)(?:[?#].*)?$/.exec(path);
  return m ? { key: decodeURIComponent(m[1]!), id: m[2]! } : null;
}

/** The computer of an AI limits link (`rift://ai-limits?key=<key>`: an ntfy alert's), else null. */
export function limitsOfLink(path: string): string | null {
  const m = /(?:^|\/)ai-limits\/?\?(?:[^#]*&)?key=([^&#]+)/.exec(path);
  return m ? decodeURIComponent(m[1]!) : null;
}
