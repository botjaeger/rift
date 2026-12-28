
// The features page reads the table in docs/functions.md (synced into src/content/docs/features.md),
// so it never drifts from the docs. Each row is rendered to small, escaped HTML.
export interface FeatureRow {
  plain: string; // the first cell as text, for grouping
  name: string;
  key: string; // the shortcut, or the place that reaches it: "⌘↑ ⌘↓", "Settings"
  details: string; // HTML
}

const escape = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
const text = (md: string) => md.replace(/[`*]/g, '');
const upper = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);
const sentence = (s: string) => (s && !s.endsWith('.') ? `${s}.` : s);

export function inline(md: string): string {
  return escape(md)
    .split(/(`[^`]*`)/)
    .map((part, i) => (i % 2 ? `<code>${part.slice(1, -1)}</code>` : part.replace(/\*\*([^*]+)\*\*/g, '$1').replace(/\*([^*]+)\*/g, '<em>$1</em>')))
    .join('');
}

// Key chords such as ⇧⌘C, ⌘↑ or ⌃⇧1…9; a modifier joined to a word (⌘-click) is not one.
const CHORD = /[⌘⇧⌥⌃]+(?:[A-Z0-9,=.]|[↑↓←→⏎⌫]|Tab|Space|arrows)(?:…[0-9])?(?![\w-])/g;

// Without a chord, the first of these the text names.
const PLACES = [
  ['Automatic', 'Automatic'], ['On by default', 'On'], ['Palette', 'Palette'], ['Right-click', 'Right-click'], ['Block menu', 'Block menu'],
  ['Settings', 'Settings'], ['config.toml', 'config.toml'], ['Hover', 'Hover'], ['Two selected', 'Block menu'], ['block menu', 'Block menu'],
  ['Double-click', 'Double-click'], ['never', 'config.toml'], ['Review panel', 'Review panel'], ['open "$', 'In any shell'], ['claude plugin', 'In any shell'],
  ['ctl list', 'rift-terminal ctl'], ['paste', 'Asks first'], ['true', 'Setting'],
] as const;

// What reaches a feature: its first two chords, else a place; a row with neither
// stops the build. A chord after "Settings →" does something else to the feature than reach it.
export function keyLabel(how: string): string {
  const plain = text(how);
  if (plain.startsWith('Settings →')) return 'Settings';
  const chords = [...new Set((plain.match(CHORD) ?? []).slice(0, 2))];
  const label = chords.join(' ') || PLACES.find(([find]) => plain.includes(find))?.[1];
  if (!label) throw new Error(`features: no shortcut or place in "${how}"; extend PLACES in src/lib/feature-rows.ts`);
  return label;
}

// "Hint mode (open links by letter)" and "History search; its Results tab …" are a short name and
// the start of its details.
export function splitName(md: string): { name: string; more: string } {
  const [first, ...rest] = md.split(' — ');
  const plain = text(first);
  const at = plain.includes(' (') || plain.length > 34 ? first.search(/ \(|; /) : -1;
  const cut = at < 0 ? '' : first.slice(at).replace(/^; /, '').replace(/^ \(([^)]*)\)/, '$1');
  return {
    name: upper(text(at < 0 ? first : first.slice(0, at))),
    more: [cut, rest.join(' — ')].filter(Boolean).map((s) => sentence(upper(s))).join(' '),
  };
}

export function parseRows(body: string): FeatureRow[] {
  return body
    .split('\n')
    .filter((line) => line.startsWith('| ') && !line.startsWith('| Feature |'))
    .map((line) => {
      const cells = line.replace(/^\| /, '').replace(/ \|$/, '').replace(/\[([^\]]+)\]\([^)]+\)/g, '$1').split(' | ');
      if (cells.length !== 2) throw new Error(`features table: expected 2 cells in "${line}"`);
      const [what, how] = cells;
      const { name, more } = splitName(what);
      return { plain: text(what.replace(' — ', ': ')), name, key: keyLabel(how), details: inline([more, sentence(upper(how))].filter(Boolean).join(' ')) };
    });
}

// Puts each row in the one group whose prefix its name starts with; any row left over, or a
// prefix that matches nothing, stops the build so a new docs/functions.md row is never silently dropped.
export function groupRows<G extends { prefixes: string[] }>(rows: FeatureRow[], groups: G[]): (G & { rows: FeatureRow[] })[] {
  const starts = (name: string, prefix: string) => name.startsWith(prefix) && !/[A-Za-z]/.test(name.charAt(prefix.length));
  const out = groups.map((g) => ({ ...g, rows: [] as FeatureRow[] }));
  for (const row of rows) {
    const hits = out.filter((g) => g.prefixes.some((p) => starts(row.plain, p)));
    if (hits.length !== 1) throw new Error(`features: "${row.plain}" matches ${hits.length} groups; edit the prefixes in src/pages/features.astro`);
    hits[0].rows.push(row);
  }
  for (const g of out)
    for (const p of g.prefixes)
      if (!rows.some((r) => starts(r.plain, p))) throw new Error(`features: prefix "${p}" matches no docs/functions.md row`);
  return out;
}
