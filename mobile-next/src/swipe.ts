// A list row that slides left over its Close button (ui/SwipeRow.tsx): where it goes. Pure.

/** The Close button's width: how far the row slides. */
export const SWIPE_WIDTH = 96;
/** How far past the button a drag pulls the row. */
const OVER = 32;

/** The row's offset while dragged `dx` from `base` (0 shut, -SWIPE_WIDTH open). */
export const swipeOffset = (base: number, dx: number): number => Math.max(-SWIPE_WIDTH - OVER, Math.min(0, base + dx));

/** Whether the row stays open when let go there: past half the button. */
export const swipeEnd = (base: number, dx: number): boolean => swipeOffset(base, dx) < -SWIPE_WIDTH / 2;
