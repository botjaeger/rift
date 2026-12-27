// The opening animation's timeline, in ms (the "C · Mark as the prompt" splash design and the
// Stitch "Top bar · Splash" renders), free of React Native imports: the mark `>▌` waits at an
// empty prompt and its cursor blinks once, "rift" is typed with the cursor moving along (done by
// 0.65 s), then from 0.65 to 0.90 s the mark glides into Home's title while Home fades in (or the
// splash crossfades to the pane a cold start reopens). A computer still connecting past 0.9 s
// keeps the typed prompt with "Connecting to MacBook Pro…"; past 5 s, "Couldn't reach MacBook Pro"
// with Try again and Continue offline. With Reduce Motion: the finished prompt, then a crossfade.

import type { LastView } from "./stores";

export const SPLASH = {
  word: "rift",
  /** The cursor is off for this span of the wait, then on again as typing starts. */
  blinkOff: { from: 200, to: 400 },
  /** When each letter of `word` appears. */
  typeAt: [400, 470, 540, 610],
  /** The earliest the handoff starts (the word complete) and how long it takes: done by 0.90 s. */
  handoffFrom: 650,
  handoff: 250,
  /** Past this with the computer still connecting: "Connecting to …" under the prompt. */
  slowAt: 900,
  /** This long without the computer (from the launch, or from Try again): "Couldn't reach …". */
  failAfter: 5000,
  /** With reduced motion: the finished prompt, shown this long, then the crossfade. */
  still: 300,
} as const;

/** What the splash shows `t` ms in: how many letters are typed and whether the cursor is lit. */
export function splashFrame(t: number, reduceMotion = false): { typed: number; cursor: boolean } {
  if (reduceMotion) return { typed: SPLASH.word.length, cursor: true };
  const typed = SPLASH.typeAt.filter((at) => at <= t).length;
  const cursor = !(t >= SPLASH.blinkOff.from && t < SPLASH.blinkOff.to);
  return { typed, cursor };
}

/** When the frame can change (each blink edge and letter), in order. */
export function splashSteps(reduceMotion = false): number[] {
  return reduceMotion ? [] : [SPLASH.blinkOff.from, SPLASH.blinkOff.to, ...SPLASH.typeAt];
}

/** When the handoff starts for an app ready at `readyAt` ms (null: not yet): never before the prompt is finished. */
export function handoffAt(readyAt: number | null, reduceMotion = false): number | null {
  if (readyAt === null) return null;
  return Math.max(reduceMotion ? SPLASH.still : SPLASH.handoffFrom, readyAt);
}

/** When the splash has gone, for an app ready at `readyAt` (by default at once: 0.90 s). */
export function splashDuration(reduceMotion = false, readyAt = 0): number {
  return handoffAt(readyAt, reduceMotion)! + SPLASH.handoff;
}

/**
 * What the splash says under the prompt `t` ms in while it waits for the computer: nothing yet
 * (the animation runs), "connecting" past 0.9 s, "failed" once it has waited `failAfter` since
 * `since` (the launch, 0, or the last Try again).
 */
export type SplashWait = "none" | "connecting" | "failed";
export function splashWait(t: number, since = 0): SplashWait {
  if (t - since >= SPLASH.failAfter) return "failed";
  return t >= SPLASH.slowAt ? "connecting" : "none";
}

/**
 * Whether the splash hands over: nothing to wait for, the pairings still unread past the failure
 * time, or Continue offline chosen on the "Couldn't reach" card (Home then shows the computer
 * offline, never a dead end).
 */
export function splashReady(waiting: { name: string | null } | null, t: number, since: number, offline: boolean): boolean {
  return offline || waiting === null || (waiting.name === null && splashWait(t, since) === "failed");
}

/** What the splash knows of the app (fleet's state, cut down). */
export interface SplashApp {
  ready: boolean;
  loadError: string | null;
  /** The app lock is on and closed: the lock screen takes over at once. */
  locked: boolean;
  lastView: LastView | null;
  hosts: readonly {
    key: string;
    name: string;
    status: "idle" | "connecting" | "open" | "closed" | "failed" | "offline";
    /** Its tabs are known on this connection. */
    topology: boolean;
    /** It refused this phone (a changed key, another version): waiting changes nothing. */
    refused: boolean;
    /** Tabs to show now: its last ones, kept on the phone (lastTabs.ts), or a connection's. */
    known: boolean;
  }[];
}

/**
 * Whom the splash waits for: the computer a cold start opens (the pane open last), else the first
 * paired one, while it is not connected with its tabs known; null when there is nothing to wait
 * for (no computer, the pairings could not be read, the app is locked, a refusal, its last tabs are
 * known: they show at once, with the connection in a row over them). `name` is
 * null while the pairings are still being read.
 */
export function waitingFor(app: SplashApp): { key: string | null; name: string | null } | null {
  if (app.locked || app.loadError !== null) return null;
  if (!app.ready) return { key: null, name: null };
  const host = app.hosts.find((h) => h.key === app.lastView?.host) ?? app.hosts[0];
  if (!host || host.refused || host.known) return null;
  return host.status === "open" && host.topology ? null : { key: host.key, name: host.name };
}
