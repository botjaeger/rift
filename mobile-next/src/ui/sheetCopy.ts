import { EMPTY_FILTER, type SheetFilter } from "../now";

/**
 * What the All tabs sheet says when a search or a filter leaves nothing. A search under a filter
 * names the filter (`filterName`, its chip's word), so a match under All is never reported as none
 * ("No Working tab matches “vim”"); the sheet then offers Show all tabs.
 */
export function sheetEmpty(query: string, filter: SheetFilter, filterName: string): { title: string; line: string } {
  const q = query.trim();
  if (!q) return EMPTY_FILTER[filter];
  if (filter === "all") return { title: `No tab matches “${q}”`, line: "Search looks in names, commands, folders and computers." };
  return { title: `No ${filterName} tab matches “${q}”`, line: "The filter is on: search looks only in its tabs." };
}

/**
 * The New sheet's foot: where the tile's program will start. A new tab opens beside the pane's
 * tab (the UxNew board); a split opens in that tab, so "beside" would name the wrong place.
 */
export function newFootnote(mode: "tab" | "split", computer: string, tab: string | null): string {
  if (mode === "split" && tab) return `A tap starts it in a new pane of ${tab}, on ${computer}.`;
  return `A tap starts it. On ${computer}${tab ? `, beside ${tab}` : ""}.`;
}

/**
 * Settings › Keys' Add a key when nothing is left to add: a key the search names that is in the
 * row already says so ("Q is in the row already."), never "No key matches" for a key the row
 * shows; `inRow` are the names of the matching keys in the row.
 */
export function addKeyEmpty(query: string, inRow: readonly string[]): string {
  const q = query.trim();
  if (inRow.length > 0) return `${inRow.join(", ")} ${inRow.length === 1 ? "is" : "are"} in the row already.`;
  return q === "" ? "Every key is in the row." : `No key matches “${q}”.`;
}
