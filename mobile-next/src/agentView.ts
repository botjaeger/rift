// The agent view of the open pane (feature `views`, docs/remote-protocol.md § Views of a coding
// agent): the computer shows a coding agent at this phone's width in a hidden pane with its own id
// (the view), and the phone streams that id in place of the pane's. Which one is streamed, where
// input goes and what the pane screen may do meanwhile are decided here; fleet.ts sends and keeps
// the time. Pure (tested in test/agentView.test.ts).

/** An answer to `view` that has not come by then: the pane's own screen shows. */
export const VIEW_ANSWER_MS = 2_000;
/**
 * A view's stream ended: the next `view` waits this long, as the message that says why can come
 * after the end.
 */
export const VIEW_AGAIN_MS = 300;
/** A view that ends again within this time is not asked for again: the pane's own screen shows. */
export const VIEW_ENDS_MS = 5_000;

/**
 * `off`: no view is wanted (no agent, an older computer, the user chose *Screen*). `asking`: no
 * answer yet. `feed`: text that Rift writes (Claude Code, Codex). `program`: a second program on the
 * agent's session (OpenCode). `none`: the computer has no view now; it says so when it has one.
 */
export type ViewPhase = "off" | "asking" | "feed" | "program" | "none";

export interface AgentView {
  phase: ViewPhase;
  /** The view's own pane id (`feed`, `program`). */
  id: number | null;
  /** The pane id whose bytes the terminal shows: the pane's or a view's; null: none asked yet. */
  stream: number | null;
}

/**
 * Whether the pane is to show its agent's view. `agent`: a coding agent runs there (null: the
 * computer's tabs are not in yet). `screen`: the user chose *Screen* for it. Null: not known yet.
 */
export function wantsView(o: { views: boolean; agent: boolean | null; screen: boolean }): boolean | null {
  if (!o.views || o.screen) return false;
  return o.agent;
}

/** A pane just opened. While a view may come nothing is streamed: the pane's own screen would show for a moment. */
export const startView = (want: boolean | null, pane: number): AgentView =>
  want === false ? { phase: "off", id: null, stream: pane } : { phase: "asking", id: null, stream: null };

/** `view` is about to be sent for a pane without one: what shows stays until the answer. */
export const askView = (v: AgentView): AgentView => (v.id === null ? { ...v, phase: "asking" } : v);

/** No view any more (the agent quit, *Screen*): the pane's own screen. */
export const leaveView = (pane: number): AgentView => ({ phase: "off", id: null, stream: pane });

/** The computer's `view`: an answer, or a change it told by itself. One that comes after the user left is late. */
export function answerView(v: AgentView, msg: { kind: "feed" | "program"; view: number } | { kind: "none" }, pane: number): AgentView {
  if (v.phase === "off") return v;
  if (msg.kind === "none") return { phase: "none", id: null, stream: pane };
  return { phase: msg.kind, id: msg.view, stream: msg.view };
}

/** No answer within VIEW_ANSWER_MS: the pane's own screen, as if there were no view. */
export const silentView = (v: AgentView, pane: number): AgentView => (v.phase === "off" ? v : { phase: "none", id: null, stream: pane });

/** The stream of pane id `ended` ended: the view it was is gone (its last picture stays), any other id changes nothing. */
export const endView = (v: AgentView, ended: number): AgentView => (v.id !== null && v.id === ended ? { ...v, phase: "asking", id: null } : v);

/** Whether the end of the stream of `ended` is the end of `pane` itself: only while its own bytes are what shows. */
export const endsPane = (v: AgentView, pane: number, ended: number): boolean => ended === pane && v.stream === pane;

/** Whether the pane's own screen has the phone: only then `fit`, `take` and the "In use" note. */
export const ownsScreen = (v: AgentView | undefined): boolean => !v || v.phase === "off" || v.phase === "none";

/** Whether the phone's size goes to the computer with `view` (also while it has none: the next one has the right size). */
export const sizesView = (v: AgentView | undefined): boolean => !!v && v.phase !== "off";

/**
 * The pane id input goes to. A `program` takes its own keys, text, paste, clicks and scrolls; a
 * `feed` takes nothing: keys and text go to the pane, and a click or a scroll nowhere (null), as
 * its cells are not the pane's.
 */
export function inputPane(v: AgentView | undefined, pane: number, what: "type" | "point"): number | null {
  if (v?.phase === "program" && v.id !== null) return v.id;
  if (what === "point" && v && v.stream !== pane) return null;
  return pane;
}

/** The ⋯ menu's row: *Screen* in the agent view (also while it is on its way), *Agent view* on the pane's own screen. */
export const viewRow = (v: AgentView, pane: number): "Screen" | "Agent view" => (v.stream !== pane && v.phase !== "off" ? "Screen" : "Agent view");

// --- a message to the agent ---------------------------------------------------------------------

/**
 * How a message goes. `say`: the computer types and sends it, and keeps the draft in the agent's box.
 * `sayElseType`: the same, and typed when the computer refuses before it typed anything
 * (`nothingTyped`). `type`: as text and Return. `answer`: the same, and it answers the menu or the
 * password that waits: Send does that, as its user sees the question; the outbox never does.
 */
export type MessageWay = "say" | "sayElseType" | "type" | "answer";

/**
 * How Send and the outbox give a message to what runs in the pane. `asks`: the kind of question that
 * waits there. A menu or a password takes the typed text as its answer, and `say` is refused under
 * one; an `input` ("needs your input") is answered in the agent's ordinary box, where a draft can be.
 */
export function messageWay(o: {
  views: boolean;
  agent: boolean;
  phase: ViewPhase;
  asks: "password" | "choice" | "input" | null;
  /** An image or a file goes with it: only the pane itself takes those, in order with the words. */
  attachment: boolean;
  /** A Return sends it. */
  enter: boolean;
}): MessageWay {
  if (o.asks === "choice" || o.asks === "password") return "answer";
  if (!o.views || !o.agent || o.attachment || !o.enter || o.phase === "program") return "type";
  return o.phase === "feed" && o.asks === null ? "say" : "sayElseType";
}

/**
 * Whether a refused `say` typed nothing for sure, so the message can be typed instead: the computer's
 * own words (crates/rift-terminal/src/app/say.rs, rift-remote's server.rs). After any other refusal
 * the text can be in the agent's box, or must not go there: never sent again.
 */
export const nothingTyped = (message: string): boolean =>
  message === "the agent's box cannot be read now; type in the terminal instead" ||
  message === "the agent takes no message now; try again in a moment" ||
  /^no coding agent runs in pane \d+$/.test(message);

/** What *Agent view* says when the computer has none. */
export const NO_VIEW = "No agent view now. This is the screen.";

// --- the change of the picture (ui/StreamTerminal.tsx) ------------------------------------------

/** The last picture stays over the new stream for this long at most while that one shows no text. */
export const COVER_MAX_MS = 3_000;
/** The kept picture is drawn by then (a few frames), and may cover the terminal. */
export const COVER_DRAWN_MS = 80;
/** The terminal tells its text at most 4 times a second: what it told by then is of the old stream. */
export const OLD_TEXT_MS = 260;

/**
 * Whether the terminal keeps its last picture as it goes from stream `from` to `to` (undefined: just
 * mounted). A new view can start empty, and a program draws nothing at first. A pane opened on its own
 * stream, and the same stream after a reconnect, need nothing.
 */
export const keepsPicture = (from: number | null | undefined, to: number, pane: number): boolean =>
  from === undefined ? to !== pane : from !== to;

/** Whether the new stream shows something: its picture replaces the kept one. */
export const drawn = (text: string): boolean => text.trim() !== "";
