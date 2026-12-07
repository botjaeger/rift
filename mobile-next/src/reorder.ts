/** Drag-to-reorder maths for the Tabs and Panes sheets (rows of equal height, one dragged at a time). */

/** The place row `from` lands in when dragged `dy` points, rows `rowH` apart, `count` rows. */
export function slotAt(from: number, dy: number, rowH: number, count: number): number {
  if (count <= 0 || rowH <= 0) return from;
  return Math.min(count - 1, Math.max(0, from + Math.round(dy / rowH)));
}

/** How far row `i` slides to make room while `from` is dragged over `slot`. */
export function shiftOf(i: number, from: number, slot: number, rowH: number): number {
  if (i === from) return 0;
  if (from < slot && i > from && i <= slot) return -rowH;
  if (from > slot && i < from && i >= slot) return rowH;
  return 0;
}

// --- rows of their own heights (All tabs: a split tab carries its pane lines) ---------------------

const sum = (heights: readonly number[], from: number, to: number) => heights.slice(from, to).reduce((a, h) => a + h, 0);

/**
 * The place row `from` lands in when dragged `dy` points over rows of `heights`: it passes a
 * row once it is dragged over half of it.
 */
export function slotAtHeights(from: number, dy: number, heights: readonly number[]): number {
  let slot = from;
  let left = Math.abs(dy);
  const dir = dy > 0 ? 1 : -1;
  for (let i = from + dir; i >= 0 && i < heights.length; i += dir) {
    const h = heights[i]!;
    if (h <= 0 || left < h / 2) break;
    slot = i;
    left -= h;
  }
  return slot;
}

/** How far row `i` slides to make room while `from` (its own height) is dragged over `slot`. */
export function shiftOfHeights(i: number, from: number, slot: number, heights: readonly number[]): number {
  return shiftOf(i, from, slot, heights[from] ?? 0);
}

/** How far row `index` can be dragged up (negative) and down before it leaves the list. */
export const dragRange = (index: number, heights: readonly number[]): [number, number] => [-sum(heights, 0, index), sum(heights, index + 1, heights.length)];

/** Row `from` one place up (-1) or down (1), or null at the end of the list: a screen reader's Move up / Move down. */
export function stepTo(from: number, dir: -1 | 1, count: number): number | null {
  const to = from + dir;
  return to < 0 || to >= count ? null : to;
}

/** `list` with the item at `from` taken out and put at `to`. */
export function moved<T>(list: readonly T[], from: number, to: number): T[] {
  const out = list.slice();
  const [item] = out.splice(from, 1);
  out.splice(to, 0, item as T);
  return out;
}

/** Spoken after a move: "Moved build to position 2 of 5". */
export const movedText = (name: string, to: number, count: number) => `Moved ${name} to position ${to + 1} of ${count}`;
