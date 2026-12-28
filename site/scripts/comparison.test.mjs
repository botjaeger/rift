import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { CLAIM, RESULTS, TESTS } from '../src/lib/comparison.ts';

const by = Object.fromEntries(RESULTS.map((r) => [r.name, r]));
const wins = (name) => TESTS.filter((t) => by[name].tests[t] < by.Rift.tests[t]).length;

test('the page claims no more than the numbers say', () => {
  for (const { name, mean } of RESULTS) {
    if (name === 'Rift') continue;
    if (CLAIM.title.includes(name)) assert.ok(mean > by.Rift.mean * 2 && wins(name) <= 1, `${name} is not clearly slower`);
    else if (CLAIM.behind.includes(name)) assert.ok(mean < by.Rift.mean, `${name} is not faster`);
    else assert.ok(CLAIM.near.includes(name), `the page leaves out ${name}`);
  }
});

test('every terminal has every test, in three rounds', () => {
  const data = JSON.parse(readFileSync(new URL('../src/data/terminal-comparison.json', import.meta.url), 'utf8'));
  assert.equal(TESTS.length, 12);
  for (const t of data.terminals) {
    assert.equal(t.rounds.length, 3, t.id);
    for (const r of t.rounds) for (const name of TESTS) assert.ok(r[name]?.length, `${t.id} ${name}`);
  }
});

test('the script to run it yourself works out the same numbers', () => {
  const dir = mkdtempSync(join(tmpdir(), 'rift-bench-'));
  try {
    const data = JSON.parse(readFileSync(new URL('../src/data/terminal-comparison.json', import.meta.url), 'utf8'));
    const files = data.terminals.find((t) => t.id === 'kitty').rounds.map((round, i) => {
      // vtebench's own format: a column per test, blank where a test has fewer samples.
      const rows = [`${TESTS.join(' ')} `];
      for (let n = 0; TESTS.some((t) => n < round[t].length); n++) rows.push(`${TESTS.map((t) => round[t][n] ?? '').join(' ')} `);
      const file = join(dir, `${i}.dat`);
      writeFileSync(file, `${rows.join('\n')}\n`);
      return file;
    });
    const script = fileURLToPath(new URL('../public/bench/compare.sh', import.meta.url));
    const out = execFileSync('bash', [script, '--summary', ...files], { encoding: 'utf8' });
    const said = Object.fromEntries(out.trim().split('\n').map((l) => /^(.*?) +([\d.]+) ms$/.exec(l).slice(1)));
    for (const t of TESTS) assert.equal(Number(said[t]), by.kitty.tests[t], t);
    assert.equal(said['geometric mean'], by.kitty.mean.toFixed(1));
  } finally {
    rmSync(dir, { recursive: true });
  }
});
