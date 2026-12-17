import assert from 'node:assert/strict';
import { test } from 'node:test';
import { START, TRY, lineText, matching, meta, run, step } from '../src/lib/hero-terminal.ts';

const text = (cmd) => run(cmd).out.map(lineText).join('\n');

test('known commands and aliases; everything on screen is known', () => {
  for (const cmd of [...START, ...TRY, 'help', 'pwd']) assert.notEqual(run(cmd).code, 127, cmd);
  assert.equal(run('git status'), run('git status --short'));
  assert.equal(run('cargo build --release'), run('cargo build'));
  assert.equal(meta(run('cargo build')), 'exit 101 · 38.1s');
  assert.equal(meta(run('ls')), '6ms');
});

test('unknown commands, names every object has among them', () => {
  for (const cmd of ['constructor', '__proto__', 'toString', 'hasOwnProperty x', 'vim', '<img src=x onerror=1>']) {
    assert.equal(run(cmd).code, 127, cmd);
    assert.equal(text(cmd), `zsh: command not found: ${cmd.split(' ')[0]}`);
  }
  assert.equal(run('echoes').code, 127);
});

test('echo prints its argument, without one pair of matching quotes', () => {
  assert.equal(text('echo hi there'), 'hi there');
  assert.equal(text('echo "hi there"'), 'hi there');
  assert.equal(text(`echo "it's`), `"it's`);
  assert.equal(text('echo'), '');
  assert.equal(text('echo <b>$&</b>'), '<b>$&</b>');
});

test('filter keeps matching lines, ignoring case', () => {
  const { out } = run('cargo build');
  assert.equal(matching(out, 'ERROR').length, 2);
  assert.equal(matching(out, '').length, out.length);
  assert.equal(matching(out, 'nothing like it').length, 0);
});

test('⌘↑ and ⌘↓ stop at the ends', () => {
  assert.deepEqual([step(-1, 3, -1), step(-1, 3, 1), step(0, 3, -1), step(2, 3, 1), step(1, 3, -1)], [2, 0, 0, 2, 0]);
});
