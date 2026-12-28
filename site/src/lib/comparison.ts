// Rift against other terminals by vtebench. The samples are in src/data/terminal-comparison.json, which the
// site serves as /bench/results.json; every number on the pages is worked out from them.
import data from '../data/terminal-comparison.json' with { type: 'json' };

type Samples = Record<string, number[]>;
export interface Result {
  id: string;
  name: string;
  version: string;
  /** Milliseconds to take in 1 MiB, by test. */
  tests: Record<string, number>;
  mean: number;
}

const median = (values: number[]): number => {
  const v = [...values].sort((a, b) => a - b);
  return (v[Math.floor((v.length - 1) / 2)] + v[Math.ceil((v.length - 1) / 2)]) / 2;
};
const geometricMean = (v: number[]): number => Math.exp(v.reduce((sum, n) => sum + Math.log(n), 0) / v.length);

/** The names of the tests, in order. */
export const TESTS = Object.keys(data.terminals[0].rounds[0]).sort();

/** The fastest first. A test's number is the median of the three rounds' medians. */
export const RESULTS: Result[] = data.terminals
  .map(({ id, name, version, rounds }) => {
    const tests = Object.fromEntries(TESTS.map((t) => [t, median((rounds as Samples[]).map((r) => median(r[t])))]));
    return { id, name, version, tests, mean: geometricMean(Object.values(tests)) };
  })
  .sort((a, b) => a.mean - b.mean);

export const RUN = { machine: data.machine, system: data.system, date: new Date(data.date).toLocaleDateString('en-GB', { day: 'numeric', month: 'long', year: 'numeric', timeZone: 'UTC' }) };

/** What the pages say about the numbers; scripts/comparison.test.mjs holds them to it. */
export const CLAIM = { title: 'Faster than WezTerm, Terminal and iTerm2', near: 'About level with kitty.', behind: 'Ghostty and Alacritty are faster.' };
export const VTEBENCH_URL = 'https://github.com/alacritty/vtebench';
