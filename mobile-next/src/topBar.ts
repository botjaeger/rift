// The pane's top bar (Paper, Terminal boards): when its second row shows, and what that row's chips
// hold. Pure: tested in node.

/**
 * Row 1 (‹, the tab switcher, search, ⋯) always shows. Row 2 (the folder, the branch, the changes)
 * goes while something is typed in (the keyboard or the key panel), so the output keeps its room;
 * Find keeps it. While the computer is not connected the row says so instead, typing or not.
 */
export function rowTwoShown(o: { keyboard: boolean; keyPanel: boolean; finding: boolean; away: boolean }): boolean {
  return o.away || o.finding || (!o.keyboard && !o.keyPanel);
}

/** What row 2 says in the chips' place while the computer is not connected: it is offline, or why when that is known (computerLine's `state`: "Rift quit", "Pair again"). */
export function awayText(name: string, state: string | null): string {
  return state === null || state === "Offline" || state === "Reconnecting…" ? `${name} is offline` : `${name} · ${state}`;
}

/**
 * What a row-2 chip says: the folder nothing (its icon alone), the changes their
 * added and removed lines ("+23 −2", no file count), any other chip its short words.
 */
export function chipWords<T extends { text: string; color: string }>(c: { id: string; short: readonly T[] }): T[] {
  if (c.id === "cwd") return [];
  if (c.id === "git_diff") return c.short.filter((p) => p.color === "success" || p.color === "error");
  return [...c.short];
}

/** The switcher's pane mark for a tab of several panes ("1/2"), none for one. */
export function paneMark(index: number, count: number): string | null {
  return count > 1 && index >= 0 ? `${index + 1}/${count}` : null;
}

/** JetBrains Mono's advance: 0.6 em for every glyph (the chips' words). */
const MONO_EM = 0.6;

/** What row 2 could hold. */
export interface RowTwo {
  /** The row's width: the screen's, less its 6 pt either side and anything that is not a chip. */
  width: number;
  /** The text size multiplier, already capped at the controls' (CONTROL_FONT_SCALE). */
  scale: number;
  /** Row 2's own chips in order (folder, branch, changes): their id and the words they show (chipWords). */
  chips: readonly { id: string; words: string }[];
  /** The pane's other chips in its order (its time, a version, Docker, …). */
  others: readonly { id: string; words: string }[];
}

/** A chip with its words at their least: a 44 pt touch at least, 2 pt either side of its 10 pt padding. */
const CHIP_PAD = 2 * (2 + 10);
/** A chip's icon and the gap to its words. */
const CHIP_ICON = 14 + 6;
/** The branch gives way down to here (its icon and a few letters), as TabBar.tsx draws it. */
export const BRANCH_MIN = 64;
/** What a letter of the note takes of row 2, at the usual text size. */
const NOTE_LETTER = 7.5;
/** The most of the row kept for the note: a long computer name is cut, never the folder and branch gone. */
export const NOTE_SHARE = 0.5;
export const noteWidth = (note: string | null, row: number, scale: number): number =>
  note === null ? 0 : Math.min(note.length * NOTE_LETTER * scale, row * NOTE_SHARE);

/**
 * Row 2's fit. When its own chips do not all fit the branch gives way first (it is cut at its end),
 * then the changes, then the branch go behind +N; the folder always stays. Room left over takes the
 * pane's other chips, in order, beside the whole branch name: +N counts only what has no room.
 * Widths as TabBar.tsx draws them.
 */
export function rowTwoFit(r: RowTwo): { shown: string[]; more: number } {
  const text = (words: string) => CHIP_PAD + words.length * 13 * MONO_EM * r.scale;
  const whole = (c: { id: string; words: string }) => (c.words === "" ? 44 : Math.max(44, text(c.words) + (c.id === "git_diff" ? 0 : CHIP_ICON)));
  const least = (c: { id: string; words: string }) => (c.id === "git_branch" ? Math.min(BRANCH_MIN, whole(c)) : whole(c));
  const all = r.chips.length + r.others.length;
  const fits = (chips: readonly { id: string; words: string }[], width: (c: { id: string; words: string }) => number) => {
    const more = all - chips.length;
    return chips.map(width).reduce((a, b) => a + b, 0) + (more > 0 ? Math.max(44, text(`+${more}`)) : 0) <= r.width;
  };
  let shown = [...r.chips];
  for (const id of ["git_diff", "git_branch"]) {
    if (fits(shown, least)) break;
    shown = shown.filter((c) => c.id !== id);
  }
  if (shown.length === r.chips.length) {
    // the last one in needs no room for +N
    if (fits([...shown, ...r.others], whole)) shown = [...shown, ...r.others];
    else for (const c of r.others) if (fits([...shown, c], whole)) shown.push(c);
  }
  return { shown: shown.map((c) => c.id), more: all - shown.length };
}
