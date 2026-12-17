import type { DiffRow } from "@/chips";

/** A changed file's status letter, said. */
export const FILE_STATUS: Record<string, string> = {
  M: "modified",
  A: "added",
  D: "deleted",
  R: "renamed",
  C: "copied",
  T: "type changed",
  "?": "untracked",
  U: "conflicted",
};

/** A diff line as one screen-reader stop: "Line 2, removed: line two", never "2" then "dash line two". */
export function diffRowSpoken(row: DiffRow): string {
  const at = row.num == null ? "Line" : `Line ${row.num}`;
  const how = row.kind === "+" ? ", added" : row.kind === "-" ? ", removed" : "";
  return `${at}${how}: ${row.text === "" ? "blank" : row.text}`;
}
