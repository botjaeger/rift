import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { takeSection } from './docs-transform.mjs';
import { groupRows, inline, keyLabel, parseRows, splitName } from '../src/lib/feature-rows.ts';

test('inline markdown: escaped, code kept literal, emphasis', () => {
  assert.equal(inline('runs `cmd < output` <b>'), 'runs <code>cmd &lt; output</code> &lt;b&gt;');
  assert.equal(inline('**Bold** and *Menu item*'), 'Bold and <em>Menu item</em>');
});

test('table rows parse to name, key and details; header and other lines are skipped', () => {
  const rows = parseRows('intro\n\n| Feature | How to use it |\n|---|---|\n| **Blocks** — header | ⌘↑ |\n| Clear | `clear`; ⌘K wipes |\n\nafter');
  assert.deepEqual(rows[0], { plain: 'Blocks: header', name: 'Blocks', key: '⌘↑', details: 'Header. ⌘↑.' });
  assert.deepEqual(rows[1], { plain: 'Clear', name: 'Clear', key: '⌘K', details: '<code>clear</code>; ⌘K wipes.' });
  assert.throws(() => parseRows('| a | b | c |'), /2 cells/);
});

test('key label: the first two chords, else the place, else the build stops', () => {
  assert.equal(keyLabel('⇧⌘C / ⌥⇧⌘C, or ⌘K'), '⇧⌘C ⌥⇧⌘C');
  assert.equal(keyLabel('the ⌄ beside + or ⌃⇧1…9'), '⌃⇧1…9');
  // A modifier joined to a word is not a chord.
  assert.equal(keyLabel('⌘-click, or Settings → *Files*'), 'Settings');
  assert.equal(keyLabel('Settings → *Tab position: Side*; ⇧⌘F searches'), 'Settings');
  assert.equal(keyLabel('On by default (`restore_session`)'), 'On');
  assert.throws(() => keyLabel('Somewhere'), /no shortcut or place/);
  assert.throws(() => parseRows('| Lost | Somewhere |'), /no shortcut or place/);
});

test('a long first cell is a short name; the rest starts its details, nothing is lost', () => {
  assert.deepEqual(splitName('Hint mode (open links, paths by letter)'), { name: 'Hint mode', more: 'Open links, paths by letter.' });
  assert.deepEqual(splitName('Find in scrollback (case, regex), or inside one block'), { name: 'Find in scrollback', more: 'Case, regex, or inside one block.' });
  assert.deepEqual(splitName('History search; its tab searches output (`is:failed`)'), { name: 'History search', more: 'Its tab searches output (`is:failed`).' });
  assert.deepEqual(splitName('Compose a long prompt for any full-screen program'), { name: 'Compose a long prompt for any full-screen program', more: '' });
});

test('every row of docs/functions.md has a name, a key and details', () => {
  const table = takeSection(readFileSync(new URL('../../docs/functions.md', import.meta.url), 'utf8'), '## Features');
  const rows = parseRows(table);
  assert.equal(rows.length, table.split('\n').filter((l) => l.startsWith('| ')).length - 1);
  for (const r of rows) assert.ok(r.name && r.key && r.details, r.plain);
  assert.equal(new Set(rows.map((r) => r.name)).size, rows.length);
});

test('every row lands in exactly one group, and every prefix is used', () => {
  const rows = parseRows('| Session restore | ⌘A |\n| Session switcher | ⌘B |\n| Window — size | ⌘C |');
  const [a, b] = groupRows(rows, [{ prefixes: ['Session restore', 'Window'] }, { prefixes: ['Session switcher'] }]);
  assert.deepEqual([a.rows.length, b.rows.length], [2, 1]);
  assert.throws(() => groupRows(rows, [{ prefixes: ['Session restore'] }]), /matches 0 groups/);
  assert.throws(() => groupRows(rows, [{ prefixes: ['Session'] }, { prefixes: ['Session restore', 'Window'] }]), /matches 2 groups/);
  assert.throws(() => groupRows(rows, [{ prefixes: ['Session restore', 'Session switcher', 'Window', 'Gone'] }]), /matches no docs\/functions.md row/);
  // A prefix only matches whole words: "Window" is not "Windows".
  assert.throws(() => groupRows(parseRows('| Windows | ⌘A |'), [{ prefixes: ['Window'] }]), /matches 0 groups/);
});
