// The home page's terminal: the commands it knows and what they print. Pure, for the tests
// (scripts/hero-terminal.test.mjs); components/HeroTerminal.astro draws it.

/** A run of text and its colour class (global.css): r, g, y, b, c, d, or '' for plain. */
export type Seg = [cls: string, text: string];
export type Line = Seg[];
export interface Result {
  /** How long it appears to run. */
  ms: number;
  took: string;
  code: number;
  out: Line[];
}

const t = (text: string): Seg => ['', text];

const COMMANDS: Record<string, Result> = {
  'git status --short': { ms: 120, took: '14ms', code: 0, out: [[['r', ' M'], t(' src/server.ts')], [['d', '??'], t(' notes.md')]] },
  'pnpm test': {
    ms: 1100,
    took: '4.2s',
    code: 0,
    out: [[['g', ' ✓'], t(' tests/upload.test.ts (38)')], [['g', ' ✓'], t(' tests/server.test.ts (176)')], [t('')], [t(' Tests  '), ['g', '214 passed'], t(' (214)')]],
  },
  'cargo build': {
    ms: 1300,
    took: '38.1s',
    code: 101,
    out: [
      [['g', '   Compiling'], t(' project2 v0.1.0')],
      [['y', 'warning'], t(': unused import: `fs`')],
      [['r', 'error[E0425]'], t(': cannot find value `cfg` in this scope')],
      [['b', '  --> '], t('src/main.rs:41:18')],
      [['r', 'error'], t(': could not compile `project2`')],
    ],
  },
  'git log --oneline': {
    ms: 120,
    took: '9ms',
    code: 0,
    out: [[['y', 'a1b2c3d'], t(' fix: retry the upload once')], [['y', '9f8e7d6'], t(' feat: show upload progress')], [['y', '4c5b6a7'], t(' docs: how to run the tests')]],
  },
  ls: { ms: 60, took: '6ms', code: 0, out: [[['b', 'src'], t('  '), ['b', 'tests'], t('  README.md  notes.md  package.json')]] },
  pwd: { ms: 40, took: '2ms', code: 0, out: [[t('~/code/project1')]] },
  help: {
    ms: 40,
    took: '3ms',
    code: 0,
    out: [
      [t('This is a drawing of Rift, so it knows only a few commands:')],
      [['b', 'git status'], t('  '), ['b', 'git log'], t('  '), ['b', 'pnpm test'], t('  '), ['b', 'cargo build'], t('  '), ['b', 'ls'], t('  '), ['b', 'clear']],
    ],
  },
};
const ALIASES: Record<string, string> = {
  'git status': 'git status --short',
  'git log': 'git log --oneline',
  'cargo build --release': 'cargo build',
  'pnpm test --run': 'pnpm test',
};

/** The blocks on screen before anything is typed, and the Try it row. */
export const START = ['git status --short', 'pnpm test', 'cargo build'];
export const TRY = ['git status', 'git log', 'pnpm test', 'cargo build', 'ls'];
export const MAX_BLOCKS = 30;

export const lineText = (line: Line): string => line.map(([, text]) => text).join('');

/** What a trimmed, non-empty command prints. */
export function run(cmd: string): Result {
  const key = Object.hasOwn(ALIASES, cmd) ? ALIASES[cmd] : cmd;
  if (Object.hasOwn(COMMANDS, key)) return COMMANDS[key];
  const word = cmd.split(/\s+/)[0];
  if (word === 'echo') return { ms: 40, took: '1ms', code: 0, out: [[t(cmd.slice(4).trim().replace(/^(["'])(.*)\1$/, '$2'))]] };
  return { ms: 40, took: '2ms', code: 127, out: [[t(`zsh: command not found: ${word}`)]] };
}

export const meta = (r: Result): string => (r.code ? `exit ${r.code} · ` : '') + r.took;

export function matching(out: Line[], query: string): Line[] {
  const q = query.toLowerCase();
  return q ? out.filter((l) => lineText(l).toLowerCase().includes(q)) : out;
}

/** The index ⌘↑ (-1) or ⌘↓ (1) selects; from no selection, the last or the first. */
export function step(selected: number, count: number, by: -1 | 1): number {
  if (selected < 0) return by < 0 ? count - 1 : 0;
  return Math.max(0, Math.min(count - 1, selected + by));
}
