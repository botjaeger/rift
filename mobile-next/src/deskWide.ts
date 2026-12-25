/**
 * Whether the pane shows wider than the phone's fit asked: the computer's window is in use, so the
 * pane keeps its own width and the phone draws it zoomed out (docs/remote-protocol.md, Phone-sized
 * panes). `fitCols` undefined: no fit held (view devices, older computers); `paneCols` 0: not known.
 */
export const showsDeskWidth = (fitCols: number | undefined, paneCols: number): boolean => fitCols !== undefined && paneCols > 0 && paneCols > fitCols;

/**
 * What the top bar says while the computer (or another phone) has the pane's full-screen program
 * (feature `owner`): the phone keeps its last picture of it, and a tap or a scroll takes it.
 * The words of the chip in the computer's title bar, which names the phone.
 */
export const inUseNote = (computer: string): string => `Remote · ${computer}`;

/** A pause this long (ms) ends a scroll, as on the computer. */
export const WHEEL_REST = 400;
/**
 * Whose a wheel step is: the scroll that takes the program from the computer is not the program's,
 * to the scroll's end (it has another size by then). `spent`: when the last such step came, 0 for none.
 */
export const wheelTakes = (inUse: boolean, spent: number, now: number): "take" | "spent" | "send" =>
  spent > 0 && now - spent < WHEEL_REST ? "spent" : inUse ? "take" : "send";
