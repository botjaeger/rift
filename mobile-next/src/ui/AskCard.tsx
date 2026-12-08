import { spokenLabel } from "./format";
import { useActionScope } from "@/ui/useActionScope";
import { useRouter } from "expo-router";
import { useEffect, useRef, useState } from "react";
import { AccessibilityInfo, Pressable, ScrollView, Text, TextInput, View, useWindowDimensions } from "react-native";
import { dismissKeyboard } from "../../modules/rift-keys";
import { primaryChoice, questionKey, replyChoice, type Pick } from "@/answer";
import type { WaitingPane } from "@/fleet";
import { answerReason, needsAuthBeforeRun } from "@/lock";
import { answerLabel, askerName, choiceCommand } from "@/paneView";
import type { Waiting } from "@/protocol/types";
import { authenticate, fleet, useApp } from "@/runtime";
import { Button } from "./Button";
import { Icon } from "./Icon";
import { glyph } from "./Screen";
import { ErrorText } from "./Notice";
import { CONTROL_FONT_SCALE, DOCKED_FONT_SCALE, mono, monoBold, radius, tint, ui, makeStyles, useColors, useStacked } from "./theme";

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
 * An agent's question over the command line (the PaneAsk board), never over
 * the output: the terminal above still shows it in context. One line says who asks and what (a tap
 * opens the whole question with its lines on the answer page, for a long question or a diff), then
 * the answers side by side, the first one primary, each saying what happens; at the accessibility
 * text sizes they stack. "No, say why" opens the reply box in its place (the IdPaneAskNo board).
 * Answers go as the answer page's do (answer.ts `answerPlan` through `fleet.answer`, after the
 * authentication Settings asks for).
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
  /** The reply box is open (No, say why): it stands in the command line's place (the PaneAskReply board). */
  onReplying?: (on: boolean) => void;
}) {
  const colors = useColors();
  const styles = useStyles();
  const s = useApp();
  const scope = useActionScope(`${hostKey}:${paneId}:${questionKey(w)}`);
  const router = useRouter();
  const { height } = useWindowDimensions();
  const stacked = useStacked();
  const [replying, setReplyingState] = useState(false);
  const setReplying = (on: boolean) => {
    setReplyingState(on);
    onReplying?.(on);
  };
  // the card goes (answered, or another question): the command line comes back
  const replyingOff = useRef(onReplying);
  useEffect(() => {
    replyingOff.current = onReplying;
  });
  useEffect(() => () => replyingOff.current?.(false), []);
  const [reply, setReply] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // a second tap before the re-render that disables the buttons sends nothing
  const sending = useRef(false);

  const who = askerName(program);
  const primary = primaryChoice(w);
  const replyAt = replyChoice(w);
  const prompt = w.prompt.trim();

  const send = async (pick: Pick, said: string) => {
    if (sending.current) return;
    const current = scope.capture();
    sending.current = true;
    setError(null);
    if (needsAuthBeforeRun(s.settings)) {
      const auth = await authenticate(answerReason(program, s.hosts.find((h) => h.record.key === hostKey)?.record.name ?? null, w.kind === "choice"));
      if (!current()) { sending.current = false; return; }
      if (!auth.ok) {
        sending.current = false;
        if (auth.message !== "Cancelled.") setError(auth.message);
        return;
      }
    }
    setBusy(true);
    const r = await fleet.answer(hostKey, paneId, w, pick);
    sending.current = false;
    setBusy(false);
    if (!current()) return;
    if (!r.ok) {
      setError(r.message);
      return;
    }
    // answered: back to the answers, for the same question asked again too (the card stays
    // mounted while its wording is unchanged: a program that asks again after a No)
    setReplying(false);
    setReply("");
    dismissKeyboard();
    onSay(said);
  };

  // No, say why: the reply box in the question's place; ✕ goes back to the answers
  if (replying && replyAt !== null) {
    const choice = w.choices[replyAt]!;
    const sendReply = () => void send({ choice: replyAt, reply }, `Sent: ${answerLabel(w, replyAt)}`);
    return (
      <View style={styles.ask}>
        <View style={styles.replyHead}>
          <Text style={[styles.asks, styles.flex]} numberOfLines={2} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            {/* the PaneAskReply board: "3 · No, say why", the answer as its button named it */}
            {w.numbered ? `${replyAt + 1} · ${answerLabel(w, replyAt)}` : answerLabel(w, replyAt)}
          </Text>
          <Pressable
            accessibilityRole="button"
            accessibilityLabel="Back to the answers"
            hitSlop={8}
            onPress={() => {
              setReplying(false);
              setReply("");
            }}
            style={({ pressed }) => [styles.back, pressed && styles.pressed]}
          >
            <Icon name="close" size={glyph(14, 11)} color={colors.textSoft} />
          </Pressable>
        </View>
        <View style={styles.replyRow}>
          <TextInput
            keyboardAppearance={colors.dark ? "dark" : "light"}
            value={reply}
            onChangeText={setReply}
            autoFocus
            multiline
            // Return sends: the reply goes as one message
            submitBehavior="submit"
            placeholder="What should it do instead?"
            placeholderTextColor={colors.placeholder}
            accessibilityLabel={`Tell ${who} what to do instead`}
            returnKeyType="send"
            maxFontSizeMultiplier={ANSWER_FONT_SCALE}
            onSubmitEditing={sendReply}
            style={styles.replyBox}
          />
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={reply.trim() ? "Send No and the reply" : `Send ${choice}`}
            accessibilityState={{ disabled: busy }}
            hitSlop={4}
            disabled={busy}
            onPress={sendReply}
            style={({ pressed }) => [styles.sendButton, pressed && styles.pressed]}
          >
            <Icon name="run" size={glyph(18, 15)} color={colors.onBone} />
          </Pressable>
        </View>
        {error ? <ErrorText style={styles.replyError}>{error}</ErrorText> : null}
      </View>
    );
  }

  return (
    <View style={styles.ask}>
      {/* who asks and what, capped in size: the whole question (and its diff) one tap away */}
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={spokenLabel(`${who} asks`, prompt)}
        accessibilityHint="Opens the whole question"
        onPress={() => router.push({ pathname: "/answer", params: { key: hostKey, pane: String(paneId), from: "pane" } })}
        style={({ pressed }) => [styles.head, pressed && styles.pressed]}
      >
        {/* the PaneAsk board: who asks in amber, the question under it in mono */}
        <Text style={styles.asks} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
          {who} asks
        </Text>
        <Text style={styles.prompt} numberOfLines={3} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
          {prompt}
        </Text>
      </Pressable>
      {w.choices.map((c, i) => {
        const command = choiceCommand(c);
        return command ? (
          <Text key={i} style={styles.runs} maxFontSizeMultiplier={ANSWER_FONT_SCALE} accessibilityLabel={`${answerLabel(w, i)} runs ${command}`}>
            {answerLabel(w, i)} runs: <Text style={styles.runsCommand}>{command}</Text>
          </Text>
        ) : null;
      })}
      {error ? <ErrorText style={styles.error}>{error}</ErrorText> : null}
      {/* a long menu, or the largest text sizes, scroll here: the output above keeps its room */}
      {/* keyed by the layout: a text size changed back left the answers stacked (Yoga kept the old basis) */}
      <ScrollView key={stacked ? "stacked" : "row"} style={{ maxHeight: Math.round(height * ANSWERS_MAX) }} contentContainerStyle={styles.answers} keyboardShouldPersistTaps="handled" nestedScrollEnabled bounces={false}>
        {w.choices.map((c, i) => (
          <Button
            key={i}
            // the board's `1  Yes`: the key the program numbers it with, then the answer, in a small button
            label={w.numbered ? `${i + 1}  ${answerLabel(w, i)}` : answerLabel(w, i)}
            // spoken as shown ("No, say why"), the program's own words after it when they differ
            accessibilityLabel={answerLabel(w, i)}
            accessibilityHint={i === replyAt ? "Opens a box to say why" : c.trim() !== answerLabel(w, i) ? c.trim() : undefined}
            size="small"
            variant={i === primary ? "primary" : "secondary"}
            numberOfLines={stacked ? 2 : 1}
            maxFontSizeMultiplier={ANSWER_FONT_SCALE}
            disabled={busy}
            onPress={() => (i === replyAt ? setReplying(true) : void send({ choice: i }, `Sent: ${answerLabel(w, i)}`))}
            style={[styles.answer, { flexBasis: stacked ? "100%" : w.choices.length <= ROW_ANSWERS ? "auto" : "45%" }]}
          />
        ))}
      </ScrollView>
    </View>
  );
}

/** Up to this many answers share one row; more wrap in halves. */
const ROW_ANSWERS = 3;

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
  // `.ask`: 12 pt in, radius 10, the amber's rim and dark ground (the PaneAsk board)
  ask: {
    padding: 12,
    borderWidth: 1,
    borderColor: tint(colors.warning, 0x55),
    borderRadius: radius.field,
    backgroundColor: colors.askGround,
  },
  // who asks (amber 13.5, 6 over the question), the question (mono 12.5, 10 over the answers)
  head: { gap: 6, marginBottom: 10 },
  asks: { fontFamily: ui(400), color: colors.warning, fontSize: 13.5, lineHeight: 18 },
  prompt: { fontFamily: mono, color: colors.textBright, fontSize: 12.5, lineHeight: 17 },
  // "2 runs: git add deploy.yml" (the PaneAskMany board): muted 12, 10 over the answers
  runs: { fontFamily: ui(400), color: colors.textMuted, fontSize: 12, lineHeight: 17, marginTop: -4, marginBottom: 10 },
  runsCommand: { fontFamily: mono, color: colors.textBright, fontSize: 12 },
  // `.btn.sm` answers 6 apart, side by side; four in two columns
  answers: { flexDirection: "row", flexWrap: "wrap", gap: 6 },
  answer: { flexGrow: 1, flexShrink: 1, paddingHorizontal: 8 },
  // the reply (the PaneAskReply board): "3 · No, say why" in amber with ✕ (`.x` 28 pt), then the
  // 42 pt field with the accent rim and the round bright send beside it
  replyHead: { flexDirection: "row", alignItems: "center", gap: 8, marginBottom: 8 },
  back: { width: 28, height: 28, borderRadius: 14, backgroundColor: colors.raised, alignItems: "center", justifyContent: "center" },
  replyRow: { flexDirection: "row", alignItems: "flex-end", gap: 8 },
  replyBox: {
    flex: 1,
    minHeight: 42,
    maxHeight: 120,
    paddingHorizontal: 12,
    paddingTop: 10,
    paddingBottom: 10,
    borderRadius: radius.field,
    borderWidth: 1,
    borderColor: colors.accent,
    backgroundColor: colors.surface,
    fontFamily: ui(400),
    color: colors.textBright,
    fontSize: 14.5,
    lineHeight: 20,
    textAlignVertical: "top",
  },
  sendButton: { width: 42, height: 42, borderRadius: 21, backgroundColor: colors.bone, alignItems: "center", justifyContent: "center" },
  // `nextrow`: radius 10 on the surface with its line, 8 by 12 in; Next › in amber
  next: {
    minHeight: 36,
    flexDirection: "row",
    alignItems: "center",
    gap: 8,
    paddingHorizontal: 12,
    paddingVertical: 8,
    borderRadius: radius.field,
    borderWidth: 1,
    borderColor: colors.hairline,
    backgroundColor: colors.surface,
  },
  error: { marginBottom: 8 },
  replyError: { marginTop: 8 },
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
    borderWidth: 1,
    borderColor: colors.borderStrong,
    backgroundColor: colors.surface,
    alignItems: "center",
    justifyContent: "center",
  },
  keyText: { fontFamily: monoBold, color: colors.text, fontSize: 13.5 },
}));
