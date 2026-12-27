// When and what to notify for a finished command (`done`). Pure: the app passes the facts in.
// These are the notifications the app posts itself, while it runs; a computer that holds this
// device's push token alerts through push instead (crates/rift-remote/src/push.rs, same words
// and the same rules: `pushRegistration`).

import { replyChoice } from "./answer";
import { toBase64Url } from "./noise/bytes";
import type { RandomBytes } from "./noise/noise";
import { answerLabel } from "./paneView";
import { isNtfyUrl, type Waiting } from "./protocol/types";
import type { NotifyPolicy } from "./stores";

// --- ntfy (https://ntfy.sh, or a self-hosted server) ------------------------------------------

/** The ntfy server a new topic uses unless the user names another. */
export const NTFY_SERVER = "https://ntfy.sh";

/** The length of a topic `newNtfyTopic` makes (`rift-` and 22 characters). */
export const NTFY_TOPIC_LEN = 27;

/** A new random topic: `rift-` and 22 base64url characters (128 bits): the topic is the secret. */
export function newNtfyTopic(randomBytes: RandomBytes): string {
  return `rift-${toBase64Url(randomBytes(16))}`;
}

/** A topic as the app creates it (and the gateway accepts it). */
export function isNtfyTopic(topic: string): boolean {
  return /^[A-Za-z0-9_-]{1,64}$/.test(topic);
}

/**
 * The server as typed (`ntfy.example.com`, `https://ntfy.example.com:8443/`) as
 * `https://<host>[:port]`, or null when it is not one the gateway would post to (http, a path,
 * a user, a query).
 */
export function normalizeNtfyServer(input: string): string | null {
  let s = input.trim().replace(/\/+$/, "");
  if (!/^[a-z][a-z0-9+.-]*:\/\//i.test(s)) s = `https://${s}`;
  s = s.replace(/^https:\/\//i, "https://");
  // checked with a topic as long as the app makes, so the whole URL stays valid
  return isNtfyUrl(`${s}/${"x".repeat(NTFY_TOPIC_LEN)}`) ? s.toLowerCase() : null;
}


/** The topic URL the gateway posts to, or null when ntfy is off or the settings are not usable. */
export function ntfyUrl(s: { ntfyServer: string; ntfyEnabled: boolean; ntfyTopic: string | null }): string | null {
  if (!s.ntfyEnabled || s.ntfyTopic === null) return null;
  const url = `${s.ntfyServer}/${s.ntfyTopic}`;
  return isNtfyUrl(url) ? url : null;
}

/**
 * The ntfy app's subscribe link, `ntfy://<host>[:port]/<topic>` (docs.ntfy.sh/subscribe/phone,
 * "Integrations"; documented for Android: ntfy for iPhone registers no link, so it fails there
 * and the app shows `ntfyManualSteps` instead).
 */
export function ntfySubscribeLink(server: string, topic: string): string {
  return `ntfy://${serverHost(server)}/${topic}`;
}

/** How to subscribe by hand (ntfy for iPhone): the topic is on the clipboard by then. */
export function ntfyManualSteps(server: string): string {
  const own = server === NTFY_SERVER ? "" : ` turn on “Use another server” and enter ${server},`;
  return `The topic is copied. In the ntfy app, tap +, paste it as the topic,${own} then tap Subscribe.`;
}

/**
 * What to do when the subscribe link did not open: on Android ntfy is not installed (it handles
 * the link), so install it first; on iPhone ntfy has no link, so subscribe by hand (`copied`: the
 * topic is on the clipboard).
 */
export function ntfySubscribeFallback(platform: string, server: string): { copy: boolean; text: string } {
  if (platform === "android") {
    return { copy: false, text: "Install ntfy from Google Play or F-Droid first, then tap Subscribe in ntfy again." };
  }
  return { copy: true, text: ntfyManualSteps(server) };
}

/** After the server changed: the topic stays, but the ntfy app subscribes per server. */
export function ntfyServerChanged(server: string): string {
  return `Subscribe again in ntfy: the topic is the same, but it is now on ${serverHost(server)}.`;
}

/** After "New topic". */
export const NTFY_ROTATED =
  "New topic made. Subscribe to it in ntfy; computers that get it stop posting to the old topic. " +
  "One that is offline may post there until it reconnects, and one unpaired while offline may keep posting there.";

/** What an AI limit's alert carries through a push service, with "Show the command" on ("user@example.com · resets at 11:20"). */
const ACCOUNT_SEEN = " An AI limit’s alert names its account.";

/** An ntfy server as the app shows it, without its `https://`. */
export const serverHost = (server: string): string => server.replace(/^https:\/\//, "");

/**
 * Settings › Notifications › Push alerts: what the ntfy server sees. With "Show the command" on,
 * the command too, and with AI limits on, the account an alert is about. `server` null: the typed one
 * is not usable yet.
 */
export function ntfyFooter(server: string | null, showCommand = false, aiLimits = false): string {
  const who = server === null ? "The server" : serverHost(server);
  return `${who} sees the computer’s name, the exit status and a link to the tab${showCommand ? ", and the command" : ""}.${showCommand && aiLimits ? ACCOUNT_SEEN : ""} Never output.`;
}

/** The default "Notify after": commands at least this long notify without being asked to. */
export const LONG_COMMAND_MS = 30_000;

export interface NotifyFacts {
  /** The app is in the foreground. */
  appActive: boolean;
  /** The pane on screen, if any. */
  viewing: { host: string; pane: number } | null;
  host: string;
  pane: number;
  durationMs: number;
  /** The command's exit status (null: the shell reported none). */
  exit: number | null;
  /** The user asked "Notify me when it finishes" for this command. */
  asked: boolean;
  /** Settings › Notifications. */
  policy: NotifyPolicy;
  /** Settings › Notifications › Notify after. */
  afterMs: number;
  /** The computer's Notifications switch is off. */
  muted: boolean;
}

/** A command that failed: an exit status other than 0 (none reported counts as not failed). */
const failed = (exit: number | null) => exit !== null && exit !== 0;

/**
 * Notify when the user cannot see the result (app in the background, or another screen) and
 * either the user asked for this one, or the computer is not muted and the command ran at
 * least `afterMs` and the policy covers it (all, or failures only).
 */
export function shouldNotify(f: NotifyFacts): boolean {
  const watching = f.appActive && f.viewing !== null && f.viewing.host === f.host && f.viewing.pane === f.pane;
  if (watching) return false;
  if (f.asked) return true;
  if (f.muted || f.policy === "off" || f.durationMs < f.afterMs) return false;
  return f.policy === "all" || failed(f.exit);
}

/** What `push` registers with a computer (`pushRegistration`). */
export interface PushRegistration {
  longMs: number | null;
  failuresOnly: boolean;
  /**
   * Registered with an ntfy topic and no Expo token: the computer then sends no unasked alert
   * about a pane this device follows (no ntfy banner for the pane on screen).
   */
  ntfyOnly?: boolean;
  /** The computer alerts about AI limits too (absent: it does not). */
  aiLimits?: true;
}

/**
 * What `push` registers with a computer, by the same rules: no `long_ms` alerts when the policy
 * is off or the computer is muted ("Notify me" still alerts), else from `afterMs` on, failures
 * only when the policy says so. A computer that cannot filter failures (`failuresSupported`
 * false: no `push_failures` feature) would alert for successes too, so it gets no `long_ms`.
 */
export function pushRegistration(
  policy: NotifyPolicy,
  afterMs: number,
  muted: boolean,
  failuresSupported = true,
): PushRegistration {
  const off = policy === "off" || muted || (policy === "failures" && !failuresSupported);
  return { longMs: off ? null : afterMs, failuresOnly: policy === "failures" };
}

/**
 * Whether a computer registered with `reg` alerts through push for a finished command by
 * itself, as the gateway decides (crates/rift-remote/src/push.rs): a "Notify me" it received
 * (`askSent`), or a command at least `longMs` long, failed when `failuresOnly`, except, for an
 * ntfy-only registration, one about the pane this device follows (`followed`: the gateway drops
 * that ntfy alert). The app then posts nothing of its own; otherwise it does.
 */
export function pushCovers(
  reg: PushRegistration,
  done: { askSent: boolean; durationMs: number; exit: number | null; followed?: boolean },
): boolean {
  if (done.askSent) return true;
  if (reg.ntfyOnly && done.followed) return false;
  return reg.longMs !== null && done.durationMs >= reg.longMs && (!reg.failuresOnly || failed(done.exit));
}


/** The parts of a notification response (expo-notifications) that `tapTarget` reads. */
export interface TapResponse {
  /** The alert's action button pressed (`choice-<n>`, `askCategory`), or the system's default tap. */
  actionIdentifier?: string;
  /** What was typed into a text-input action (absent when nothing was). */
  userText?: string;
  notification: {
    request: { identifier: string; content: { data?: unknown } };
  };
}

/**
 * How long a question's alert waits before it shows (the UxLock board's "quiet while you are at
 * the computer"): one answered at the desk within this never reaches the phone.
 */
export const ASK_QUIET_MS = 5_000;

/**
 * An alert's interruption level: Time Sensitive for a blocked agent (`urgent`: it waits now),
 * where the build carries the entitlement (`entitled`; a free personal team cannot sign it, so
 * an RIFT_NO_APNS build has none); a finished command stays ordinary ("active").
 */
export function interruptionLevel(urgent: boolean, entitled: boolean): "timeSensitive" | "active" {
  return urgent && entitled ? "timeSensitive" : "active";
}

/** Apple's limit: a notification shows at most four actions. */
export const MAX_ALERT_ACTIONS = 4;

/**
 * Which of a question's choices its alert carries (the UxLock board), in menu order: all of them
 * up to four; from five on, the first three and the "No" that asks for an explanation (answer.ts
 * `replyChoice`) when it is not among them, else the first four. Empty for a question that is not
 * a menu.
 */
export function alertChoices(w: Waiting): number[] {
  if (w.kind !== "choice") return [];
  const all = w.choices.map((_, i) => i);
  if (all.length <= MAX_ALERT_ACTIONS) return all;
  const explain = replyChoice(w);
  return explain !== null && explain >= MAX_ALERT_ACTIONS - 1
    ? [...all.slice(0, MAX_ALERT_ACTIONS - 1), explain]
    : all.slice(0, MAX_ALERT_ACTIONS);
}

/** An alert action as expo-notifications `setNotificationCategoryAsync` takes it. */
export interface AlertAction {
  identifier: string;
  buttonTitle: string;
  /** The explain choice: typing the reason in the alert (UNTextInputNotificationAction). */
  textInput?: { submitButtonTitle: string; placeholder: string };
  /** Answering needs the app (it holds the connection) and an unlocked phone. */
  options: { opensAppToForeground: true; isAuthenticationRequired: true };
}

/** The category of a question's alert: its id (the same actions, the same id) and its actions. */
export interface AskCategory {
  id: string;
  actions: AlertAction[];
}

/** A short stable hash (FNV-1a, hex) of `s`: a category id per set of actions. */
function fnv1a(s: string): string {
  let h = 0x811c9dc5;
  for (let i = 0; i < s.length; i++) h = Math.imul(h ^ s.charCodeAt(i), 0x01000193) >>> 0;
  return h.toString(16).padStart(8, "0");
}

/**
 * The actions of a question's alert (the UxLock board): the program's own choices
 * (`alertChoices`) in its own words, as the card shows them (paneView `answerLabel`), the
 * explain choice a text reply; no Open action (a tap on the alert opens the pane). Null when the
 * alert carries none: not a menu, or Settings › "Show the command" is off. The choices can name the
 * command ("don't ask again for npm test"), and nobody must say yes to a question the alert hides.
 */
export function askCategory(w: Waiting, showCommand: boolean): AskCategory | null {
  if (!showCommand) return null;
  const picks = alertChoices(w);
  if (picks.length === 0) return null;
  const explain = replyChoice(w);
  const actions = picks.map(
    (i): AlertAction => ({
      identifier: `choice-${i}`,
      buttonTitle: answerLabel(w.choices[i]!),
      ...(i === explain ? { textInput: { submitButtonTitle: "Send", placeholder: "What should it do instead?" } } : {}),
      options: { opensAppToForeground: true, isAuthenticationRequired: true },
    }),
  );
  return { id: `rift-ask-${fnv1a(JSON.stringify(actions))}`, actions };
}

/** What a tapped notification opens or answers (`tapTarget`). */
export interface TapTarget {
  host: string;
  pane: number;
  /** A "Needs you" alert's question (answer.ts `questionKey`). */
  ask?: string;
  /** The choice its action picked (absent: a tap, which opens the question). */
  choice?: number;
  /** What was typed after the explain choice (absent or empty: the choice alone). */
  reply?: string;
}

/** A tapped AI limit alert: it opens the computer's AI limits, and names no pane. */
export interface LimitsTap {
  host: string;
  limits: true;
}

/**
 * The pane (or the AI limits) a tapped notification opens, once per notification: the launch response and the
 * response listener can both deliver the same tap, and a remounted root layout asks for the
 * launch response again. `handled` holds the identifiers already opened. Null when the tap was
 * handled already or carries no pane.
 */
export function tapTarget(r: TapResponse | null, handled: Set<string>): TapTarget | LimitsTap | null {
  if (!r) return null;
  const id = r.notification.request.identifier;
  if (handled.has(id)) return null;
  const data = r.notification.request.content.data as { host?: unknown; pane?: unknown; ask?: unknown; limits?: unknown } | undefined;
  if (typeof data?.host === "string" && data.limits === true) {
    handled.add(id);
    return { host: data.host, limits: true };
  }
  if (typeof data?.host !== "string" || typeof data.pane !== "number") return null;
  handled.add(id);
  const out: TapTarget = { host: data.host, pane: data.pane };
  // a "Needs you" alert carries its question: its choices answer it, a tap opens it
  if (typeof data.ask === "string") {
    out.ask = data.ask;
    const m = /^choice-(\d+)$/.exec(r.actionIdentifier ?? "");
    if (m) {
      out.choice = Number(m[1]);
      if (r.userText) out.reply = r.userText;
    }
  }
  return out;
}

/**
 * Why there is no push token, in Settings' words. The system's own error (an Android build
 * without its Firebase setup throws a Java message naming FirebaseApp and a docs URL) stays in
 * the log.
 */
export function pushTokenProblem(detail: string): string {
  if (/firebase|fcm/i.test(detail)) return "this build is not set up for Android push.";
  return "this phone gave no push token.";
}

/** Push alerts' note with ntfy off: where notifications come from, and what push carries. */
export function pushFooter(
  push: { state: "on" } | { state: "off" } | { state: "unavailable"; reason: string },
  ntfyOn = false,
  /** AI limit alerts, and "Show the command": together they name an account. */
  accounts = false,
): string {
  // ntfy replaces Expo push for the computers that support it (fleet `sendPush`)
  if (ntfyOn) return "While the app is closed, your computers send these through the ntfy app.";
  switch (push.state) {
    case "on":
      return "While the app is closed, your computers send these through Expo and Apple's or Google's push service: the computer's name, the exit status and, only with “Show the command”, the command line." + (accounts ? ACCOUNT_SEEN : "") + " Never output.";
    case "off":
      return "Notifications come from this app while it is open. Allow notifications to get them while it is closed too.";
    case "unavailable":
      return `Without it, notifications come only while this app is open: ${push.reason}`;
  }
}
