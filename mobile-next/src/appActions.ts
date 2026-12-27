// The app icon's menu (app.json `UIApplicationShortcutItems`; modules/rift-keys tells which was chosen):
// where each item leads, once the settings are read and the app is unlocked.
import { homeHost, type HomeFilter } from "./allTabs";
import type { HostView } from "./fleet";
import type { LastView } from "./stores";
import { openOnTop, type TopRouter } from "./ui/openOnTop";

/** app.json's `UIApplicationShortcutItemType`s. */
export const APP_ACTIONS = ["new-tab", "last-tab", "questions", "scan"] as const;
export type AppAction = (typeof APP_ACTIONS)[number];
export const isAppAction = (t: string | null): t is AppAction => APP_ACTIONS.includes(t as AppAction);

/** One was chosen in this app run: a cold start by it does not reopen the last pane (app/index.tsx). */
let chosen = false;
export const noteAppAction = () => void (chosen = true);
export const startedByAction = () => chosen;

/** The filter Home takes when it is next on screen (Waiting Questions). */
let asked: HomeFilter | null = null;
const listeners = new Set<() => void>();
export function askHomeFilter(f: HomeFilter): void {
  asked = f;
  listeners.forEach((l) => l());
}
/** Hands Home each asked filter, one asked before it was there too. Returns the unsubscribe. */
export function onHomeFilter(take: (f: HomeFilter) => void): () => void {
  const l = () => {
    const f = asked;
    asked = null;
    if (f) take(f);
  };
  listeners.add(l);
  l();
  return () => void listeners.delete(l);
}

export interface ActionApp {
  hosts: readonly HostView[];
  lastView: LastView | null;
}

/** The first tab of `h` with a question, by its pane; null: none. */
const asking = (h: HostView): number | null => h.windows.flatMap((w) => w.tabs).flatMap((t) => t.panes).find((p) => p.waiting)?.id ?? null;

/**
 * Does `action`. Home is under every page, so each starts from there. `hosts` are the paired computers
 * (no pairing replaced by a newer one). Without one, only Scan Code leads somewhere: the rest shows the
 * first run. Waiting Questions shows another computer's when the one on Home has none (`show`).
 */
export function runAppAction(action: AppAction, app: ActionApp, router: TopRouter & { dismissTo(href: string): void }, show: (view: LastView) => void): void {
  const host = homeHost(app.hosts, app.lastView?.host ?? null);
  if (action === "scan") return openOnTop(router, { pathname: "/scan", params: {} });
  if (action === "new-tab" && host) return openOnTop(router, { pathname: "/new", params: { key: host.record.key, from: "home" } });
  if (action === "last-tab" && host && app.lastView?.host === host.record.key && app.lastView.pane !== null)
    return openOnTop(router, { pathname: "/host/[key]/pane/[id]", params: { key: host.record.key, id: String(app.lastView.pane) } });
  if (action === "questions" && host) {
    const other = asking(host) === null ? app.hosts.find((h) => asking(h) !== null) : undefined;
    if (other) show({ host: other.record.key, pane: asking(other) });
    askHomeFilter("needs");
  }
  router.dismissTo("/");
}
