/**
 * Whether the pane shows wider than the phone's fit asked: the computer's window is in use, so the
 * pane keeps its own width and the phone draws it zoomed out (docs/remote-protocol.md, Phone-sized
 * panes). `fitCols` undefined: no fit held (view devices, older computers); `paneCols` 0: not known.
 */
export const showsDeskWidth = (fitCols: number | undefined, paneCols: number): boolean => fitCols !== undefined && paneCols > 0 && paneCols > fitCols;
