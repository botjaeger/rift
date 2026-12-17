// Selecting: a selection as it goes into a command line (ui/StreamTerminal.tsx). Pure.

/** A selection as it goes into a command line: its lines trimmed and joined by spaces, so nothing in it runs by itself. */
export const promptText = (selected: string): string =>
  selected
    .split("\n")
    .map((l) => l.trim())
    .filter(Boolean)
    .join(" ");
