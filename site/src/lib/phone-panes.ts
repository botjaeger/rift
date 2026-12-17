// What the drawn phone shows (components/RiftPhone.astro): the panes of a made-up computer.
import type { Line, Seg } from './hero-terminal';

const t = (text: string): Seg => ['', text];
const d = (text: string): Seg => ['d', text];
const r = (text: string): Seg => ['r', text];
const g = (text: string): Seg => ['g', text];
const y = (text: string): Seg => ['y', text];
const c = (text: string): Seg => ['c', text];
const b = (text: string): Seg => ['rp-bold', text];
const gap: Line = [];

/** Where the agent in project1 stands: it asks, works, and is done; or it was told no. */
export type AgentState = 'ask' | 'busy' | 'tested' | 'done' | 'no';

export interface Block {
  cmd: string;
  out: Line[];
  took?: string;
  code?: number;
  running?: boolean;
}
export interface Pane {
  name: string;
  program: 'claude' | 'shell' | 'program';
  branch: string;
  added?: number;
  removed?: number;
  blocks?: Block[];
  rows?: Line[];
  /** A full-screen program: its lines never wrap, and it has no message field. */
  screen?: boolean;
  placeholder?: string;
  busy?: boolean;
  /** Asks for a password instead of a line. */
  secret?: boolean;
  keys: string[];
}

const SHELL_KEYS = ['esc', 'tab', 'ctrl', 'alt', '|', '~'];

export const QUESTION = 'Allow edit to src/auth.ts?';
export const ANSWERS = ['Yes', 'Yes, allow all edits this session', 'No, tell Claude what to change'];

export const agent: Pane = {
  name: 'project1',
  program: 'claude',
  branch: 'main',
  added: 12,
  removed: 3,
  placeholder: 'Message Claude',
  keys: ['esc', 'ctrl', 'tab', '/', '@'],
  rows: [
    [d('> refresh runs twice when two requests expire at once. fix it')],
    gap,
    [t('● I’ll look at how the token is refreshed.')],
    gap,
    [t('● '), b('Read'), t('(src/auth.ts)')],
    [d('  ⎿  Read 84 lines')],
    gap,
    [t('● '), b('Search'), t('(pattern: "fetchNewToken")')],
    [d('  ⎿  Found 2 files')],
    gap,
    [t('● Both requests see an expired token and each')],
    [t('  asks for a new one. With a lock around the')],
    [t('  call, the second waits for the first.')],
    gap,
    [t('● '), b('Update'), t('(src/auth.ts)')],
    [d('  ⎿  1 addition, 1 removal')],
    [d('     40'), t('    async refresh() {')],
    [d('     41'), t('      if (!this.expired()) return token;')],
    [r('     42 -    token = await fetchNewToken();')],
    [g('     42 +    token = await lock(fetchNewToken);')],
    [d('     43'), t('      return token;')],
  ],
};

/** The agent's lines after the answer, each with the states it shows in. */
export const AFTER: [states: string, lines: Line[]][] = [
  ['no', [[d('  ⎿  Not applied')]]],
  ['busy tested done', [gap, [t('● '), b('Bash'), t('(npm test)')]]],
  ['tested done', [[d('  ⎿  '), g('38 passed'), d(' in 1.9s')]]],
  ['done', [gap, [t('● Fixed. Two requests that expire together now')], [t('  share one refresh, and the tests pass.')]]],
];

export const api: Pane = {
  name: 'api',
  program: 'shell',
  branch: 'fix/login-redirect',
  added: 2,
  placeholder: 'Run a command',
  keys: SHELL_KEYS,
  blocks: [
    { cmd: 'git status --short', out: [[g('M'), t('  src/lock.ts')]] },
    { cmd: 'cargo build', took: '8.4s', out: [[t('   Compiling api v0.4.1 (~/code/api)')], [t('    Finished dev profile in 8.4s')]] },
    {
      cmd: 'cargo test',
      took: '4.2s',
      code: 101,
      out: [
        [t('   Compiling api v0.4.1 (~/code/api)')],
        [t('    Finished test profile in 3.1s')],
        gap,
        [t('running 25 tests')],
        [t('test auth::login ... '), g('ok')],
        [t('test auth::logout ... '), g('ok')],
        [t('test auth::token_refresh ... '), r('FAILED')],
        [t('test routes::health ... '), g('ok')],
        gap,
        [t("thread 'auth::token_refresh' panicked at")],
        [t('src/auth.rs:118:9:')],
        [r('assertion `left == right` failed')],
        [r('  left: 2')],
        [r(' right: 1')],
        gap,
        [t('test result: '), r('FAILED'), t('. 24 passed; 1 failed')],
      ],
    },
  ],
};

const local: Line = [t('  '), g('➜'), t('  '), b('Local'), t(':   '), c('http://localhost:5173/')];
export const server: Pane = {
  name: 'project2',
  program: 'program',
  branch: 'main',
  placeholder: 'Type to npm',
  busy: true,
  keys: SHELL_KEYS,
  blocks: [
    { cmd: 'git pull', out: [[t('Already up to date.')]] },
    {
      cmd: 'npm run dev',
      running: true,
      out: [gap, [d('> project2@1.4.0 dev')], [d('> vite')], gap, [t('  '), ['g rp-bold', 'VITE v6.1.0'], t('  ready in '), b('184'), t(' ms')], gap, local, [t('  '), g('➜'), t('  '), b('Network'), t(': '), d('use --host to expose')]],
    },
  ],
};

const log: Block = {
  cmd: 'git log --oneline -3',
  out: [[y('9c41e7a'), t(' Move the theme picker')], [y('1f08d22'), t(' Faster cold start')], [y('77ab310'), t(' Update dependencies')]],
};
export const shell: Pane = { name: 'project3', program: 'shell', branch: 'main', placeholder: 'Run a command', keys: SHELL_KEYS, blocks: [log] };

export const password: Pane = {
  name: 'project3',
  program: 'program',
  branch: 'main',
  secret: true,
  keys: [],
  blocks: [log, { cmd: 'sudo softwareupdate --list', running: true, out: [[t('Password:')]] }],
};

const process = (pid: string, cpu: string, mem: string, name: string): string => ` ${pid.padStart(5)}${cpu.padStart(6)}${mem.padStart(6)}  ${name}`;
const bar = (name: string, n: number, color: string, value: string): Line => [t(`${name}[`), [color, '|'.repeat(n)], t(`${' '.repeat(28 - n)}${value.padStart(5)}%]`)];
export const htop: Pane = {
  name: 'project3',
  program: 'program',
  branch: 'main',
  screen: true,
  keys: ['esc', 'ctrl', 'q', '/', 'F9'],
  rows: [
    bar('  0', 12, 'g', '42.3'),
    bar('  1', 5, 'g', '18.9'),
    bar('Mem', 17, 'c', '61.4'),
    gap,
    [t('Tasks: '), b('214'), t(', 2 running   Load: '), b('1.84'), t(' 1.52')],
    gap,
    [g('   PID  CPU%  MEM%  COMMAND')],
    [['c rp-bold', `❯${process('4121', '38.2', '4.1', 'node').slice(1)}`]],
    ...[['3980', '24.7', '6.3', 'rustc'], ['2207', '6.1', '2.8', 'claude'], ['611', '2.4', '1.2', 'postgres'], ['884', '0.9', '0.3', 'redis-server'], ['1532', '0.7', '1.9', 'vite'], ['402', '0.1', '0.1', 'zsh'], ['318', '0.0', '0.1', 'sshd'], ['1', '0.0', '0.2', 'launchd']].map(([pid, cpu, mem, name]): Line => [t(process(pid, cpu, mem, name))]),
    gap,
    [d('F9 Kill  / Search  q Quit')],
  ],
};

/** fn: the panel with every other key. */
export const KEY_PANEL: [tab: string, keys: string[]][] = [
  ['Control', ['esc', 'tab', 'ctrl', 'alt', 'shift', '⇧Tab', '⌃C', '⌃D', '⌃Z', '⌃R', '⌃L', '⌃A', '⌃E', '⌃U', '⌃W', '⌃K']],
  ['Move', ['↑', '↓', '←', '→', 'Home', 'End', 'PgUp', 'PgDn', 'Del', 'Ins', 'New line', 'Paste']],
  ['Fn', Array.from({ length: 12 }, (_, i) => `F${i + 1}`)],
  ['Symbols', [...'|~/\\-_=+*&$#!?`\'";:<>{}[]()%^@']],
];

/** One look of a tab in the list: its status, what it does, and its last lines. */
export interface Look {
  /** The agent states it shows in; without one, always. */
  states?: string;
  status: 'waiting' | 'running' | 'failed' | 'idle';
  since?: string;
  task: string;
  mono?: boolean;
  peek?: Line[];
  tile: Line[];
}
export interface Tab {
  id: string;
  pane: Pane;
  mark: Pane['program'];
  looks: Look[];
}

const prompt = (name: string): Line => [['b', name], t(' '), g('main'), t(' ❯ '), ['rp-cursor', '']];
const ready: Line = [t('❯ '), ['rp-cursor', '']];
const removed: Line = [r('     42 -    token = await fetchNewToken();')];
const added: Line = [g('     42 +    token = await lock(fetchNewToken);')];
const kept: Line = [d('     43'), t('      return token;')];
const bash: Line = [t('● '), b('Bash'), t('(npm test)')];
const passed: Line = [d('  ⎿  '), g('38 passed'), d(' in 1.9s')];
const denied: Line = [d('  ⎿  Not applied')];

/** The list's order: what waits first, then what failed. */
export const TABS: Tab[] = [
  {
    id: 'project1',
    pane: agent,
    mark: 'claude',
    looks: [
      {
        states: 'ask',
        status: 'waiting',
        task: QUESTION,
        peek: [[g('  42 +  token = await lock(fetchNewToken)')], [c('❯ 1. Yes'), t('   2. No')]],
        tile: [[t('● '), b('Update'), t('(src/auth.ts)')], [r('  42 -  token = await fetchNewToken()')], [g('  42 +  token = await lock(fetchNewToken)')], [y(QUESTION)], [c('❯ 1. Yes'), t('   2. No')]],
      },
      { states: 'busy tested', status: 'running', task: 'Fix the token race', peek: [bash], tile: [removed, added, kept, bash, ready] },
      { states: 'done', status: 'idle', since: 'Idle', task: 'Fix the token race', peek: [[t('  share one refresh, and the tests pass.')]], tile: [bash, passed, [t('● Fixed. Two requests that expire together now')], [t('  share one refresh, and the tests pass.')], ready] },
      { states: 'no', status: 'idle', since: 'Idle', task: 'Fix the token race', peek: [denied], tile: [removed, added, kept, denied, ready] },
    ],
  },
  {
    id: 'api',
    pane: api,
    mark: 'program',
    looks: [{ status: 'failed', task: 'cargo test · exit 101', mono: true, tile: [[t('test auth::token_refresh ... '), r('FAILED')], [t('test result: '), r('FAILED'), t('. 24 passed; 1 failed')], prompt('api')] }],
  },
  {
    id: 'project2',
    pane: server,
    mark: 'program',
    looks: [
      {
        status: 'running',
        since: '12m',
        task: 'npm run dev',
        mono: true,
        peek: [[g('➜'), t('  Local: '), c('http://localhost:5173/')]],
        tile: [[['g rp-bold', 'VITE'], g(' v6.1.0'), t('  ready in '), b('184'), t(' ms')], [g('➜'), t('  Local: '), c('http://localhost:5173/')]],
      },
    ],
  },
  { id: 'project3', pane: shell, mark: 'shell', looks: [{ status: 'idle', since: 'Idle 2h', task: 'git pull', mono: true, tile: [prompt('project3')] }] },
];

/** The phone page's scenes. */
export const SCENES = [
  { id: 'working', title: 'Follow a pane live', text: 'Output streams in as it runs, and picks up after a dropped connection without a gap.', pane: agent, state: 'busy' },
  { id: 'ask', title: 'Answer an agent', text: 'When Claude Code or Codex asks, its choices come up as rows. A tap answers.', pane: agent, state: 'ask' },
  { id: 'shell', title: 'Run commands', text: 'Each one becomes a block, on the phone and on your computer.', pane: api },
  { id: 'panel', title: 'Send any key', text: 'The key row has esc, tab and ⌃C. fn opens the rest.', pane: api, panel: true },
  { id: 'full', title: 'Use full-screen programs', text: 'vim, less and htop, in their own colours.', pane: htop },
  { id: 'password', title: 'Type a password', text: 'Never shown, logged or kept on either side.', pane: password },
  { id: 'attach', title: 'Send a photo or file', text: 'From the camera, your photos or Files.', pane: agent, state: 'ask', attach: true },
] as const satisfies { id: string; title: string; text: string; pane: Pane; state?: AgentState; panel?: boolean; attach?: boolean }[];
