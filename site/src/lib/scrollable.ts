/** A box that scrolls sideways takes the keyboard's focus, so the arrow keys can scroll it. */
export function reachable(boxes: Iterable<HTMLElement>): void {
  for (const box of boxes) {
    if (box.scrollWidth > box.clientWidth) box.tabIndex = 0;
    else box.removeAttribute('tabindex');
  }
}
