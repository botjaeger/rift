/**
 * Whether the pane shows wider than the phone's fit asked: the computer's window is in use, so the
 * pane keeps its own width and the phone draws it zoomed out (docs/remote-protocol.md, Phone-sized
 * panes). `fitCols` undefined: no fit held (view devices, older computers); `paneCols` 0: not known.
 */
export const showsDeskWidth = (fitCols: number | undefined, paneCols: number): boolean => fitCols !== undefined && paneCols > 0 && paneCols > fitCols;

/**
 * What the top bar says while the computer (or another phone) has the pane's full-screen program
 * (feature `owner`): the phone keeps its last picture of it, and a tap takes it.
 */
export const inUseNote = (os: string): string => (os === "macos" ? "In use on your Mac" : "In use on your computer");
