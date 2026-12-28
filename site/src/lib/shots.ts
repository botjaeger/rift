// The screenshots of Rift in public/shots: `<name>-dark.webp` and `<name>-light.webp`, at twice the
// size named here (README, Screenshots). `narrow` is the picture a phone shows, its own file
// `<name>-narrow-…`, so the text in it stays readable.
export interface Shot {
  alt: string;
  size: readonly [number, number];
  narrow?: readonly [number, number];
}

const all = {
  hero: { alt: 'Rift with three command blocks: a failed test, the diff that fixes it, and the test that passes', size: [1120, 680], narrow: [358, 520] },
  filter: { alt: 'The output of a failed test, filtered to the five lines with the word wait', size: [548, 400], narrow: [358, 420] },
  review: { alt: 'The Changes panel beside the terminal, with a changed hunk and the Stage hunk button', size: [1120, 640], narrow: [385, 440] },
  'review-half': { alt: 'The Changes panel, with a changed hunk and the Stage hunk button', size: [548, 440] },
  palette: { alt: 'The command palette with the two actions for split', size: [548, 400], narrow: [358, 420] },
  files: { alt: 'A README, rendered, beside the terminal', size: [548, 400], narrow: [385, 400] },
  split: { alt: 'Three panes: Claude Code asks to run the tests, git status, and a test that passed', size: [1120, 640], narrow: [385, 440] },
  inbox: { alt: 'The notifications list: Claude Code needs permission, and a test failed', size: [548, 400], narrow: [358, 420] },
  editor: { alt: 'The completion list under git che, with a description for each command', size: [548, 400], narrow: [385, 400] },
  rail: { alt: 'The side rail with four tabs and the state of each', size: [548, 400], narrow: [385, 400] },
  themes: { alt: 'Four of the 15 themes in Settings', size: [548, 400], narrow: [385, 400] },
  remote: { alt: 'Settings, Remote access: the switch that turns it on', size: [548, 300], narrow: [466, 140] },
  'phone-tabs': { alt: 'The Tabs screen of the phone app: four tabs with their state', size: [402, 874] },
  'phone-grid': { alt: 'The Tabs screen of the phone app as a grid of small pictures', size: [402, 874] },
  'phone-ask': { alt: 'Claude Code asks for permission on the phone, with its three choices as rows', size: [402, 874] },
  'step-alert': { alt: 'The lock screen of a phone: Rift says that 1 question waits in project1, with an Answer button', size: [402, 548] },
  'step-diff': { alt: 'The diff of src/retry.rs on the phone', size: [402, 548] },
  'step-tests': { alt: 'The shell of project1 on the phone: the tests pass', size: [402, 548] },
  'step-page': { alt: 'The page of the dev server on the computer, open on the phone', size: [402, 548] },
  'step-push': { alt: 'The shell on the phone after git commit and git push', size: [402, 548] },
} as const satisfies Record<string, Shot>;

export type ShotName = keyof typeof all;
export const SHOTS: Record<ShotName, Shot> = all;
