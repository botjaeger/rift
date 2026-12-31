// How a pushed page (R1: Computers, a computer, Connection, Speed test, Appearance, Keys,
// Notifications, Push alerts, About, Add a computer, Paste a pairing link, Pair) is presented, free of React Native
// imports. Pushed from a page it slides in as a card. Pushed while a sheet is open (Connection
// from This pane, a computer's page from Home's Computers), a card would go under the sheet (react-native-
// screens keeps the sheet presented over the stack), so it comes up full screen over the sheet.

/** The routes presented as sheets (`presentation: "formSheet"` in app/_layout.tsx). */
export const SHEET_ROUTES: ReadonlySet<string> = new Set([
  "tabs",
  "panes",
  "new",
  "new-tab",
  "new-pane",
  "local-page",
  "whats-new",
  "chips",
  "this-pane",
  "switch-computer",
  "pane-chips",
  "usage",
  "ai-limits",
  "diff",
  "confirm",
]);

export type PagePresentation = "card" | "fullScreenModal";

/** `routes`: the stack, bottom first; `key`: the page's own route (absent from the list: being pushed, on top). */
export function pagePresentation(routes: readonly { key: string; name: string }[], key: string): PagePresentation {
  const at = routes.findIndex((r) => r.key === key);
  const below = at < 0 ? routes : routes.slice(0, at);
  return below.some((r) => SHEET_ROUTES.has(r.name)) ? "fullScreenModal" : "card";
}

type NavState = { routes: readonly { key: string; name: string; state?: unknown }[] } | null | undefined;

/**
 * The root layout's stack from the root navigation state: its routes, under the router's own
 * `__root` route where there is one (a state not built yet: none).
 */
export function rootStack(state: NavState): readonly { key: string; name: string }[] {
  let st = state;
  while (st && st.routes.length === 1 && st.routes[0]!.name === "__root" && st.routes[0]!.state) st = st.routes[0]!.state as NavState;
  return st?.routes ?? [];
}
