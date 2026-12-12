import { spokenLabel } from "./format";
import { useActionScope } from "@/ui/useActionScope";
import { useRouter } from "expo-router";
import { useEffect, useRef, useState } from "react";
import { AccessibilityInfo, Pressable, ScrollView, Text, View, useWindowDimensions } from "react-native";
import { dismissKeyboard } from "../../modules/rift-keys";
import { questionKey, type Pick } from "@/answer";
import type { WaitingPane } from "@/fleet";
import { answerReason, needsAuthBeforeRun } from "@/lock";
import { answerLabel, askApproval, askTitle, shortAsker } from "@/paneView";
import type { Waiting } from "@/protocol/types";
import { authenticate, fleet, useApp } from "@/runtime";
import { AskChoices } from "./AskOptions";
import { ErrorText } from "./Notice";
import { CONTROL_FONT_SCALE, DOCKED_FONT_SCALE, mono, monoBold, radius, ui, makeStyles } from "./theme";

/** The keys an agent's menus use: the board's caption, the protocol name, what screen readers say. */
const KEYS = [
  { cap: "Esc", key: "esc", label: "Escape" },
  { cap: "⇧Tab", key: "shift+tab", label: "Shift Tab" },
  { cap: "↑", key: "up", label: "Up" },
  { cap: "↓", key: "down", label: "Down" },
] as const;

/**
 * The most a docked answer's words grow with the system's text size: past it the question and its
 * buttons took the whole screen at the largest sizes and hid the output they answer (the b1 walk).
 */
export const ANSWER_FONT_SCALE = DOCKED_FONT_SCALE;

/** The share of the window the docked answers may take before they scroll: the output above keeps the rest. */
const ANSWERS_MAX = 0.34;

/**
 * An agent's question over the command line (the Stitch Claude approval render), never over the
 * output: the terminal above still shows it in context. Its head says who asks (an amber dot,
 * "Claude needs your OK" for a permission, the tool on the right) and a tap on it opens the whole
 * question on the Answer page; then what is asked about (a permission's command or file in a code
 * well, else the question's own words); then Claude's numbered options as one list (AskOptions.tsx
 * `AskChoices`, R8: the Answer page's too), the reply option opening its field under it. Answers go
 * as the Answer page's do (answer.ts `answerPlan` through `fleet.answer`, after the authentication
 * Settings asks for); a sent answer says so in the pane's toast.
 */
export function AskCard({
  hostKey,
  paneId,
  waiting: w,
  program,
  onSay,
  onReplying,
}: {
  hostKey: string;
  paneId: number;
  waiting: Waiting;
  program: string | null;
  /** A toast ("Sent: Yes"). */
  onSay: (text: string) => void;
  /** The reply field is open (No, and tell Claude…): the command line steps aside for it. */
  onReplying?: (on: boolean) => void;
}) {
  const styles = useStyles();
  const s = useApp();
  const scope = useActionScope(`${hostKey}:${paneId}:${questionKey(w)}`);
  const router = useRouter();
  const { height } = useWindowDimensions();
  // the card goes (answered, or another question): the command line comes back
  const replyingOff = useRef(onReplying);
  useEffect(() => {
    replyingOff.current = onReplying;
  });
  useEffect(() => () => replyingOff.current?.(false), []);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // a second tap before the re-render that disables the buttons sends nothing
  const sending = useRef(false);

  const approval = askApproval(w);
  const title = askTitle(w, program);
  const prompt = w.prompt.trim();

  const send = async (pick: Pick): Promise<boolean> => {
    if (sending.current || !("choice" in pick)) return false;
    const current = scope.capture();
    sending.current = true;
    setError(null);
    if (needsAuthBeforeRun(s.settings)) {
      const auth = await authenticate(answerReason(program, s.hosts.find((h) => h.record.key === hostKey)?.record.name ?? null, w.kind === "choice"));
      if (!current()) { sending.current = false; return false; }
      if (!auth.ok) {
        sending.current = false;
        if (auth.message !== "Cancelled.") setError(auth.message);
        return false;
      }
    }
    setBusy(true);
    const r = await fleet.answer(hostKey, paneId, w, pick);
    sending.current = false;
    setBusy(false);
    if (!current()) return false;
    if (!r.ok) {
      setError(r.message);
      return false;
    }
    // answered: AskChoices closes the reply field (for the same question asked again too: the
    // card stays mounted while its wording is unchanged, a program that asks again after a No)
    dismissKeyboard();
    onSay(`Sent: ${answerLabel(w.choices[pick.choice]!)}`);
    return true;
  };

  return (
    <View style={styles.ask}>
      {/* who asks, and the tool: the whole question (and its diff) one tap away */}
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={spokenLabel(title, approval ? `${approval.tool}: ${approval.detail}` : prompt)}
        accessibilityHint="Opens the whole question"
        onPress={() => router.push({ pathname: "/answer", params: { key: hostKey, pane: String(paneId), from: "pane" } })}
        style={({ pressed }) => [styles.head, pressed && styles.pressed]}
      >
        <View style={styles.headRow}>
          <View style={styles.dot} />
          <Text style={styles.title} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            {title}
          </Text>
          {approval ? (
            <Text style={styles.tool} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
              {approval.tool}
            </Text>
          ) : null}
        </View>
        {approval ? (
          // the command (or the file) in a code well, one line, cut in the middle of nothing: the end shows on the Answer page
          <View style={styles.well}>
            <Text style={styles.detail} numberOfLines={2} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
              {approval.detail}
            </Text>
          </View>
        ) : (
          <Text style={styles.prompt} numberOfLines={3} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            {prompt}
          </Text>
        )}
      </Pressable>
      {error ? <ErrorText style={styles.error}>{error}</ErrorText> : null}
      {/* a long menu, or the largest text sizes, scroll here: the output above keeps its room */}
      <ScrollView style={{ maxHeight: Math.round(height * ANSWERS_MAX) }} keyboardShouldPersistTaps="handled" nestedScrollEnabled bounces={false}>
        <AskChoices w={w} name={shortAsker(program)} busy={busy} onPick={send} onReplying={onReplying} maxFontSizeMultiplier={ANSWER_FONT_SCALE} />
      </ScrollView>
    </View>
  );
}

/**
 * On its side with the keyboard up the card steps aside: the keyboard leaves about 110 pt, and the
 * card's head and first answer took them all, the command line (and what is typed) behind the
 * keyboard. Its own reply field open, the card stays: that field is the command line then.
 */
export const askStepsAside = (o: { onSide: boolean; keyboard: boolean; replying: boolean }): boolean => o.onSide && o.keyboard && !o.replying;

/** "1 more waits", "4 more wait": how many other questions wait (the next one included). */
export const moreWaits = (more: number): string => (more === 1 ? "1 more waits" : `${more} more wait`);

/**
 * Next waiting (the UxAsk board), over the command line while a question is docked and after it
 * is answered: "Then api asks · 1 more waits · Next ›". One tap goes to that pane, its question
 * docked there (fleet.ts `nextWaiting`: needs you, oldest first, across computers).
 */
export function NextRow({ next, more, onPress }: { next: WaitingPane; more: number; onPress: () => void }) {
  const styles = useStyles();
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={`Next: ${next.tab} on ${next.hostName} asks. ${moreWaits(more)}`}
      accessibilityHint="Opens it"
      onPress={onPress}
      hitSlop={{ top: 4, bottom: 4 }}
      style={({ pressed }) => [styles.next, pressed && styles.pressed]}
    >
      <Text style={[styles.nextText, styles.flex]} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
        Then <Text style={styles.nextTab}>{next.tab}</Text> asks · {moreWaits(more)}
      </Text>
      <Text style={styles.nextGo} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
        Next ›
      </Text>
    </Pressable>
  );
}

/**
 * The keys an agent's menu uses (Esc leaves it, ⇧Tab, ↑ ↓), on the whole question's page: the
 * docked question has its answers only (the UxAsk board).
 */
export function AskKeys({ hostKey, paneId, onError }: { hostKey: string; paneId: number; onError: (message: string | null) => void }) {
  const styles = useStyles();
  const sendKey = async (key: string, cap: string) => {
    onError(null);
    const r = await fleet.sendKeys(hostKey, paneId, [key]);
    if (!r.ok) onError(r.message);
    else AccessibilityInfo.announceForAccessibility(`Sent ${cap}`);
  };
  return (
    <View style={styles.keys} accessibilityRole="toolbar" accessibilityLabel="Keys">
      <Text style={styles.keysCaption}>Keys</Text>
      {KEYS.map((k) => (
        <Pressable
          key={k.key}
          accessibilityRole="button"
          accessibilityLabel={k.label}
          onPress={() => void sendKey(k.key, k.cap)}
          hitSlop={{ top: 5, bottom: 5 }}
          style={({ pressed }) => [styles.key, pressed && styles.pressed]}
        >
          <Text style={styles.keyText} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            {k.cap}
          </Text>
        </Pressable>
      ))}
    </View>
  );
}

const useStyles = makeStyles((colors) => ({
  pressed: { opacity: 0.7 },
  flex: { flex: 1, minWidth: 0 },
  // the Stitch approval card: flat on the surface (no rim, R13's 14 pt corners), 14 in, 12 between its parts
  ask: { padding: 14, gap: 12, borderRadius: 14, backgroundColor: colors.surface },
  // the head: the amber dot, who asks (15 semibold), the tool on the right in amber mono; 10 over the well
  head: { gap: 10 },
  headRow: { flexDirection: "row", alignItems: "center", gap: 8 },
  dot: { width: 8, height: 8, borderRadius: 4, backgroundColor: colors.warning },
  title: { flex: 1, minWidth: 0, fontFamily: ui(600), color: colors.textBright, fontSize: 15, lineHeight: 20 },
  tool: { fontFamily: mono, color: colors.warning, fontSize: 12.5, lineHeight: 17 },
  // the command in a code well: the page's ground in the card, 10 pt corners, mono 13.5
  well: { borderRadius: 10, backgroundColor: colors.bg, paddingHorizontal: 12, paddingVertical: 10 },
  detail: { fontFamily: mono, color: colors.textBright, fontSize: 13.5, lineHeight: 19 },
  // a question that is no permission: its words in mono
  prompt: { fontFamily: mono, color: colors.textBright, fontSize: 13, lineHeight: 18 },
  error: { marginTop: -4 },
  // `nextrow`: radius 10 on the surface with its line, 8 by 12 in; Next › in amber
  next: {
    minHeight: 36,
    flexDirection: "row",
    alignItems: "center",
    gap: 8,
    paddingHorizontal: 12,
    paddingVertical: 8,
    borderRadius: radius.field,
    backgroundColor: colors.surface,
  },
  nextText: { fontFamily: ui(400), color: colors.textSoft, fontSize: 13 },
  nextTab: { fontFamily: ui(600), color: colors.textBright },
  nextGo: { fontFamily: ui(600), color: colors.warning, fontSize: 13 },
  keys: { flexDirection: "row", alignItems: "center", gap: 6 },
  // textMuted: the mockup's textDim is 4.49:1 on a surface (palette.ts)
  keysCaption: { width: 40, fontFamily: ui(500), color: colors.textMuted, fontSize: 12, lineHeight: 16 },
  // the Answer board's keys (`.key` at 34 pt): sharing the row, 8 pt corners, mono bold 13.5 on the surface
  key: {
    flex: 1,
    minWidth: 0,
    height: 34,
    borderRadius: 8,
    backgroundColor: colors.surface,
    alignItems: "center",
    justifyContent: "center",
  },
  keyText: { fontFamily: monoBold, color: colors.text, fontSize: 13.5 },
}));
