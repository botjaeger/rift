// Selecting: a selection as it goes into a command line, and where the terminal's floating
// selection bar goes (ui/StreamTerminal.tsx). Pure.

/** A selection as it goes into a command line: its lines trimmed and joined by spaces, so nothing in it runs by itself. */
export const promptText = (selected: string): string =>
  selected
    .split("\n")
    .map((l) => l.trim())
    .filter(Boolean)
    .join(" ");

/** A selection's box on the terminal, in view points (the core's `rift_view_selection_bounds`). */
export type SelectionBox = { left: number; top: number; right: number; bottom: number };

/** The floating selection bar's gap to the selection, and its margins in the terminal's area. */
export const BAR_GAP = 10;
const BAR_EDGE_Y = 6;
const BAR_EDGE_X = 8;

/**
 * Where the floating selection bar goes (its top-left, in the terminal's area): centred over the
 * selection's box, BAR_GAP above it; under it when the box is too near the top for the bar to fit
 * above; always inside the area. Without a box (Android tells none) at the area's top.
 */
export function selectionBarSpot(
  box: SelectionBox | null,
  bar: { width: number; height: number },
  area: { width: number; height: number },
): { left: number; top: number } {
  const maxTop = Math.max(BAR_EDGE_Y, area.height - bar.height - BAR_EDGE_Y);
  const maxLeft = Math.max(BAR_EDGE_X, area.width - bar.width - BAR_EDGE_X);
  if (!box) return { left: Math.round(Math.max(BAR_EDGE_X, (area.width - bar.width) / 2)), top: BAR_EDGE_Y };
  let top = box.top - BAR_GAP - bar.height;
  if (top < BAR_EDGE_Y) top = box.bottom + BAR_GAP;
  const left = (box.left + box.right) / 2 - bar.width / 2;
  return {
    left: Math.round(Math.min(maxLeft, Math.max(BAR_EDGE_X, left))),
    top: Math.round(Math.min(maxTop, Math.max(BAR_EDGE_Y, top))),
  };
}
