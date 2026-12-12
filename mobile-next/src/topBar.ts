// The pane's top bar (docs/audit/phone-plan.md, Top bar): when its first row shows, and what its
// second row's chips hold. Pure: tested in node.

/**
 * Row 1 (‹, the computer, search, ⋯) shows while nothing is typed in: it hides while the keyboard
 * or the key panel is open. Searching keeps it (Top bar · Find: its search glyph lit). Row 2 (the
 * tab pill and the chips) always shows. The key panel is the one place batch 4 adds its flag.
 */
export function rowOneShown(o: { keyboard: boolean; keyPanel: boolean }): boolean {
  return !o.keyboard && !o.keyPanel;
}

/** The chips past row 2's folder, branch and changes: the round "+N" (This pane lists them), 0 for none. */
export function moreChipCount(all: readonly { id: string }[], shown: readonly { id: string }[]): number {
  const ids = new Set(shown.map((c) => c.id));
  return all.filter((c) => !ids.has(c.id)).length;
}

/**
 * What a row-2 chip says (Top bar · Pane): the folder nothing (its icon alone), the changes their
 * added and removed lines ("+23 −2", no file count), any other chip its short words.
 */
export function chipWords<T extends { text: string; color: string }>(c: { id: string; short: readonly T[] }): T[] {
  if (c.id === "cwd") return [];
  if (c.id === "git_diff") return c.short.filter((p) => p.color === "success" || p.color === "error");
  return [...c.short];
}

/** The pill's pane mark for a tab of several panes ("1/2"), none for one. */
export function paneMark(index: number, count: number): string | null {
  return count > 1 && index >= 0 ? `${index + 1}/${count}` : null;
}

/** JetBrains Mono's advance: 0.6 em for every glyph (the pill's name, the chips' words). */
const MONO_EM = 0.6;

/** What row 2 holds: the pill's name and pane mark, whether it shows a state, and its chips' words. */
export interface RowTwo {
  /** The row's width: the screen's, less the row's 10 pt either side. */
  width: number;
  /** The text size multiplier, already capped at the controls' (CONTROL_FONT_SCALE). */
  scale: number;
  name: string;
  pane: string | null;
  state: boolean;
  /** Row 2's chips in order (folder, branch, changes): their id and the words they show (chipWords). */
  chips: readonly { id: string; words: string }[];
  /** The chips behind +N before this fit (This pane's others). */
  more: number;
}

/**
 * Row 2's fit (Top bar · Pane; sheet row 3.7): the pill keeps its whole name up to 46 % of the row
 * (`pillFixed`: it never gives way then), the branch gives way down to 56 pt, and when even that
 * leaves the pill too little the changes, then the branch, go behind +N (`shown`, `more`). A name
 * longer than 46 % is cut there, as before. Widths as TabBar.tsx draws them.
 */
export function rowTwoFit(r: RowTwo): { shown: string[]; more: number; pillFixed: boolean; pill: number } {
  const glyph = (size: number) => size * MONO_EM * r.scale;
  // the pill: 4 in, the 24 pt disc, 6, the name (13), 6 and the mark (11), 6 and the state (11), 6, the ⌄ (13), 10
  const natural = 4 + 24 + 6 + [...r.name].length * glyph(13) + (r.pane ? 6 + r.pane.length * glyph(11) : 0) + (r.state ? 6 + 11 : 0) + 6 + 13 + 10;
  const pill = Math.max(72, Math.min(natural, r.width * 0.46));
  const chipMin = (c: { id: string; words: string }) =>
    c.words === "" ? 32 : c.id === "git_branch" ? 56 : 10 + (c.id === "git_diff" ? 0 : 13 + 4) + c.words.length * glyph(12) + 10;
  const shown = [...r.chips];
  let more = r.more;
  const need = () => {
    const items = shown.map(chipMin).concat(more > 0 ? [32] : []);
    return pill + 6 + items.reduce((a, b) => a + b, 0) + Math.max(0, items.length - 1) * 4;
  };
  // the changes go first, then the branch; the folder (32 pt) always stays
  for (const id of ["git_diff", "git_branch"]) {
    if (need() <= r.width) break;
    const i = shown.findIndex((c) => c.id === id);
    if (i >= 0) {
      shown.splice(i, 1);
      more++;
    }
  }
  return { shown: shown.map((c) => c.id), more, pillFixed: natural <= r.width * 0.46, pill };
}
