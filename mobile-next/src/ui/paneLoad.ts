// What a pane's page says while it is not live (the UxReconnect board): the last screen stays,
// dimmed, with one line under it that says what is known and offers Try again; the steps (reach
// the computer, open the pane, get its screen) live in the Connection sheet. Free of React
// Native imports (tested in node). The wording is the board's.

import { MAX_RETRIES, type ConnState } from "../protocol/client";
import { failureLabel } from "./connLabel";
import { backInText, failNote, QUIT_HINT, REMOTE_OFF_HINT, retryRound, UPDATE_HINT, updating } from "./connStatus";

/** After this long connected without the pane the line says "Taking longer than usual". */
export const SLOW_MS = 15_000;

export interface PaneStep {
  /** The step's mark: done ✓, current ◌ (drawn as the waiting cursor), to do ○, failed ✕. */
  mark: "✓" | "◌" | "○" | "✕";
  tone: "done" | "now" | "todo" | "bad";
  label: string;
  note: string;
}

/** The one line under the screen (the UxReconnect board). */
export interface PaneBanner {
  /** "Reconnecting to MacBook Pro" (bold). */
  title: string;
  /** After the title: "try 2 of 5"; "" for none. */
  suffix: string;
  /** "Your programs keep running there. This is the screen from 9:38." */
  detail: string;
  tone: "busy" | "quiet" | "bad";
  /** The one action; null when another try cannot help (the computer refused this device, an update, no network). */
  action: "Try again" | null;
}

/** The card in the command line's place while the pane's program has ended (the Reconnect boards). */
export interface EndedWords {
  title: string;
  /** "" for none. */
  detail: string;
  tone: "quiet" | "bad";
  /** The button, and what it says while the computer answers; null when this device may not. */
  action: { label: string; busy: string } | null;
}

/**
 * What the card says: the words and the button of the bar the computer shows over the pane
 * (crates/rift-terminal/src/views/exited.rs). `canRestart`: this device may.
 */
export function endedWords(ended: { exit: number | null; lost?: boolean }, hostName: string, canRestart: boolean): EndedWords {
  if (ended.lost)
    return {
      title: "Lost the session service",
      detail: `The shell may still be running on ${hostName}.`,
      tone: "bad",
      action: canRestart ? { label: "Reconnect", busy: "Reconnecting" } : null,
    };
  return {
    title: ended.exit === null ? "Process exited" : `Process exited with code ${ended.exit}`,
    detail: "",
    tone: ended.exit ? "bad" : "quiet",
    action: canRestart ? { label: "Restart", busy: "Restarting" } : null,
  };
}

export interface PaneLoad {
  /** The line under the screen; null while nothing needs saying (live, or the first moments of opening). */
  banner: PaneBanner | null;
  /** Show what is held (the blocks in memory, the last screen) dimmed: it is not live. */
  held: boolean;
}

export interface PaneLoadInput {
  conn: ConnState;
  now: number;
  /** Epoch ms this page began waiting (it opened, or Try again was pressed). */
  waitingSince: number;
  hostName: string;
  /** What the page shows: the blocks, or the pane's screen (agent / terminal view). */
  view: "blocks" | "screen";
  /** What the page shows is the live one. */
  loaded: boolean;
  /** Epoch ms what is shown was last current (the computer last seen, or the stored screen's time); null: nothing is shown. */
  heldSince: number | null;
}

/**
 * Whether the pane page has what it shows (`PaneLoadInput.loaded`). The blocks: once they came.
 * The screen: once the terminal had one, unless the computer refused the stream since (`denied`:
 * its window did not answer, or Remote access is off; Try again asks again); a computer without the
 * stream (`streams` false once welcomed) has no screen to wait for, its update note shows at once.
 */
export function pageLoaded(p: {
  fullScreen: boolean;
  blocks: boolean;
  screen: boolean;
  streamEnd: "gone" | "denied" | null;
  welcomed: boolean;
  streams: boolean;
}): boolean {
  if (!p.fullScreen) return p.blocks;
  return (p.screen && p.streamEnd !== "denied") || (p.welcomed && !p.streams);
}

/**
 * Where the stored last screen shows (lastScreen.ts): `paint` on the pane's screen in place of
 * blocks not here yet (a shell pane opened before its blocks came, or offline after a launch);
 * `shown` whether what is on screen is the stored one (painted there, or under a full-screen
 * program's screen that has not come yet), so its time is the stored one's.
 */
export function storedScreenView(p: { stored: boolean; closed: boolean; fullScreen: boolean; blocks: boolean; screen: boolean }): { paint: boolean; shown: boolean } {
  const paint = p.stored && !p.closed && !p.fullScreen && !p.blocks;
  return { paint, shown: paint || (p.stored && !p.closed && p.fullScreen && !p.screen) };
}

/** "9:38" (the phone's own clock and format): when a held screen was current. */
export function screenTime(at: number): string {
  return new Date(at).toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });
}

/** A reason as a sentence: a capital first letter and one full stop ("connection error" → "Connection error."). */
export function asSentence(reason: string): string {
  const text = reason.trim().replace(/[.\s]+$/, "");
  return text === "" ? "" : `${text[0]!.toUpperCase()}${text.slice(1)}.`;
}

/** Why the computer cannot be reached, in full: the client's failure, else what the paths reported. */
export function reachFailure(conn: ConnState): string {
  if (conn.status === "failed") return failureLabel(conn);
  const failed = conn.paths.filter((p) => p.state === "failed");
  // the relay is the last resort: its words say most
  const last = failed.at(-1);
  return last ? failNote(last) : (conn.error ?? "Could not reach the computer.");
}

/** "try 2 of 5": the reconnect round now (connecting) or next (waiting to retry); "" on a first try. */
export function tryText(conn: Pick<ConnState, "status" | "attempt">): string {
  if (conn.status === "connecting" && conn.attempt === 0) return "";
  return `try ${Math.min(conn.attempt + 1, MAX_RETRIES)} of ${MAX_RETRIES}`;
}

const KEEP = "Your programs keep running there.";

export function paneLoad(i: PaneLoadInput): PaneLoad {
  const { conn } = i;
  const open = conn.status === "open";
  if (open && i.loaded) return { banner: null, held: false };
  const held = i.heldSince !== null;
  const since = held ? (i.view === "screen" ? `This is the screen from ${screenTime(i.heldSince!)}.` : `These blocks are from ${screenTime(i.heldSince!)}.`) : "";
  const detail = (...parts: string[]) => parts.filter(Boolean).join(" ");
  const banner = (b: Omit<PaneBanner, "suffix"> & { suffix?: string }): PaneLoad => ({ banner: { suffix: "", ...b }, held });

  if (open) {
    // connected and opening: silent, the last screen shows, until it takes too long
    const wait = Math.max(0, i.now - Math.max(i.waitingSince, conn.since ?? 0));
    if (wait < SLOW_MS) return { banner: null, held };
    return banner({ title: "Taking longer than usual", detail: detail(`${i.hostName} is connected but has not sent this pane yet.`, since), tone: "busy", action: "Try again" });
  }
  if (updating(conn) && conn.closing) {
    // Rift restarts on the computer: expected, so no try counter and no "Can’t reach"
    const back = backInText(conn.closing, i.now);
    return banner({ title: `${i.hostName} is updating Rift`, detail: detail(`${back[0]!.toUpperCase()}${back.slice(1)}.`, UPDATE_HINT, since), tone: "busy", action: null });
  }
  switch (conn.status) {
    case "connecting":
      return banner({ title: `${held ? "Reconnecting" : "Connecting"} to ${i.hostName}`, suffix: tryText(conn), detail: detail(KEEP, since), tone: "busy", action: "Try again" });
    case "closed":
    case "failed": {
      if (conn.status === "closed" && conn.retryAt === null && conn.retryInMs === null) break;
      if (conn.status === "closed") {
        // retrying stays quiet: what failed is in Connection
        return banner({ title: `Reconnecting to ${i.hostName}`, suffix: tryText(conn), detail: detail(KEEP, since), tone: "busy", action: "Try again" });
      }
      if (conn.failure === "host_quit") return banner({ title: `Rift quit on ${i.hostName}`, detail: detail("Open Rift there, then tap Try again.", since), tone: "quiet", action: "Try again" });
      if (conn.failure === "remote_off")
        return banner({ title: `Remote access is off on ${i.hostName}`, detail: detail("Turn it on in Rift there (Settings › Remote access), then tap Try again.", since), tone: "quiet", action: "Try again" });
      if (conn.failure === "gave_up")
        return banner({
          title: `Can’t reach ${i.hostName}`,
          detail: detail(conn.attempt >= MAX_RETRIES ? `Rift stopped after ${MAX_RETRIES} tries.` : "Rift stopped trying.", KEEP, since),
          tone: "bad",
          action: "Try again",
        });
      if (conn.failure === "auth") return banner({ title: "Can’t open this pane", detail: detail(asSentence(reachFailure(conn)), since), tone: "bad", action: null });
      // another key or another version answered: it was reached and refused, and trying again never answers it
      if (conn.failure === "key_mismatch" || conn.failure === "version")
        return banner({ title: `Can’t connect to ${i.hostName}`, detail: detail(asSentence(reachFailure(conn)), since), tone: "bad", action: null });
      return banner({ title: `Can’t reach ${i.hostName}`, detail: detail(asSentence(reachFailure(conn)), KEEP, since), tone: "bad", action: "Try again" });
    }
    case "offline":
      return banner({ title: "Offline · this phone has no network", detail: detail("Rift reconnects as soon as it is back.", since), tone: "quiet", action: null });
  }
  // idle, or closed with nothing scheduled (the app was in the background): not trying right now
  return banner({ title: `Not connected to ${i.hostName}`, detail: detail(KEEP, since), tone: "quiet", action: "Try again" });
}

const step = (tone: PaneStep["tone"], label: string, note = ""): PaneStep => ({
  tone,
  label,
  note,
  mark: tone === "done" ? "✓" : tone === "now" ? "◌" : tone === "bad" ? "✕" : "○",
});

const viaPhrase = (conn: ConnState) => (conn.path?.kind === "relay" ? "through the relay" : "on this network");

/** What the first step says while a path is being tried. */
function reachNote(conn: ConnState): string {
  const p = conn.path;
  if (!p) return "Connecting…";
  if (p.kind === "relay") {
    const status = conn.paths.find((x) => x.path.kind === "relay");
    if (status?.reached) return "Relay answered · waiting for your computer";
    return conn.paths.some((x) => x.path.kind === "lan" && x.state === "failed") ? "Not on this network · through the relay" : "Connecting through the relay";
  }
  return "Looking on this network";
}

/**
 * The pane's steps for the Connection sheet (they left the pane, the UxReconnect board): reach
 * the computer, open the pane, get its screen (or blocks), each done, current, to do or failed,
 * with a note where it waits on something, and a hint under them saying what happens next.
 */
export function paneSteps(i: { conn: ConnState; now: number; hostName: string; view: "blocks" | "screen"; paneKnown: boolean; loaded: boolean }): { steps: PaneStep[]; hint: string | null } {
  const { conn } = i;
  const reach = `Reach ${i.hostName}`;
  const open = conn.status === "open";
  const load =
    i.loaded && open
      ? step("done", i.view === "blocks" ? "Loaded its blocks" : "Got the screen")
      : open && i.paneKnown
        ? step("now", i.view === "blocks" ? "Load its blocks" : "Get the screen", i.view === "blocks" ? "Loading the pane’s blocks…" : "Loading the screen…")
        : step("todo", i.view === "blocks" ? "Load its blocks" : "Get the screen");
  const pane = open && i.paneKnown ? step("done", "Opened this pane") : open ? step("now", "Open this pane", "Waiting for the computer’s tab list") : step("todo", "Open this pane");
  const with3 = (first: PaneStep, hint: string | null) => ({ steps: [first, pane, load], hint });
  if (open) return with3(step("done", `Reached ${i.hostName} ${viaPhrase(conn)}`), null);
  if (updating(conn) && conn.closing) {
    const back = backInText(conn.closing, i.now);
    return with3(step("now", reach, `${back[0]!.toUpperCase()}${back.slice(1)}`), UPDATE_HINT);
  }
  switch (conn.status) {
    case "connecting":
      return with3(step("now", reach, reachNote(conn)), null);
    case "closed":
    case "failed": {
      if (conn.status === "closed" && conn.retryAt === null && conn.retryInMs === null) break;
      if (conn.status === "closed") {
        const round = retryRound(conn, i.now);
        return with3(
          step("now", reach, `${round[0]!.toUpperCase()}${round.slice(1)}`),
          [asSentence(reachFailure(conn)), `Rift retries ${MAX_RETRIES} times, then stops and waits for you.`].filter(Boolean).join(" "),
        );
      }
      if (conn.failure === "host_quit") return { steps: [step("bad", reach, "Rift quit on this computer")], hint: QUIT_HINT };
      if (conn.failure === "remote_off") return { steps: [step("bad", reach, `Remote access is off on ${i.hostName}`)], hint: REMOTE_OFF_HINT };
      // the ConnectionGaveUp board: the ✕ step, then the two steps it never got to
      if (conn.failure === "gave_up")
        return with3(
          step("bad", reach, conn.attempt >= MAX_RETRIES ? `No answer after ${MAX_RETRIES} retries` : "Stopped"),
          `Rift stopped trying. Check that ${i.hostName} is on and Rift is running there, then try again.`,
        );
      return with3(step("bad", reach, reachFailure(conn)), "Open Rift on your computer and check Settings › Remote access.");
    }
    // the ConnectionOffline board: one step, waiting; nothing after it is tried until the network is back
    case "offline":
      return { steps: [step("now", reach, "Waiting for a network")], hint: "Rift reconnects as soon as this phone is back online." };
  }
  return with3(step("now", reach, "Not connected"), null);
}
