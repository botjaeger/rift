// Find in a pane (phone plan §5): the bar in the command line's place, its query, the terminal's
// count of matches and which one is current. Pure; the terminal (crates/rift-mobile find.rs) finds.

/** The terminal's matches for the query: how many, and the current one (1-based; 0 with none). */
export type FindCount = { count: number; current: number };

/** The query a selection's Find starts with: its first line, trimmed (a whole selection of many lines finds nothing). */
export function findQueryOf(selected: string): string {
  return (selected.trim().split("\n")[0] ?? "").trim();
}

/**
 * The count in the field ("2/6", the Stitch Find render): nothing while nothing is typed, "0/0"
 * when nothing matches; the current one is never past the count, nor 0 while there are matches
 * (an answer from before the last keystroke).
 */
export function findCountLabel(query: string, found: FindCount | null): string {
  if (query === "") return "";
  const count = found?.count ?? 0;
  if (count === 0) return "0/0";
  const current = Math.min(Math.max(1, found?.current ?? 1), count);
  return `${current}/${count}`;
}

/** What a screen reader says for the count: "2 of 6 matches", "No matches". */
export function findCountSpoken(query: string, found: FindCount | null): string {
  if (query === "") return "";
  const count = found?.count ?? 0;
  if (count === 0) return "No matches";
  const current = Math.min(Math.max(1, found?.current ?? 1), count);
  return `${current} of ${count} ${count === 1 ? "match" : "matches"}`;
}
