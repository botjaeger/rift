import { spokenLabel } from "./format";
import { useActionScope } from "@/ui/useActionScope";
import { useRouter } from "expo-router";
import { useRef, useState } from "react";
import { AccessibilityInfo, Pressable, ScrollView, Text, TextInput, View, useWindowDimensions } from "react-native";
import { dismissKeyboard } from "../../modules/rift-keys";
import { primaryChoice, questionKey, replyChoice, type Pick } from "@/answer";
import type { WaitingPane } from "@/fleet";
import { needsAuthBeforeRun } from "@/lock";
import { answerLabel, askerName, choiceCommand } from "@/paneView";
import type { Waiting } from "@/protocol/types";
import { authenticate, fleet, useApp } from "@/runtime";
import { Button } from "./Button";
import { Icon } from "./Icon";
import { ErrorText } from "./Notice";
import { mix } from "./palette";
import { CONTROL_FONT_SCALE, mono, monoMedium, radius, tint, ui, makeStyles, useColors, useStacked } from "./theme";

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
export const ANSWER_FONT_SCALE = 2;

/** The share of the window the docked answers may take before they scroll: the output above keeps the rest. */
const ANSWERS_MAX = 0.34;

/**
 * An agent's question docked in the pane's dock, where the keys are (the UxAsk board), never over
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
}: {
  hostKey: string;
  paneId: number;
  waiting: Waiting;
  program: string | null;
  /** A toast ("Sent: Yes"). */
  onSay: (text: string) => void;
}) {
  const colors = useColors();
  const styles = useStyles();
  const s = useApp();
  const scope = useActionScope(`${hostKey}:${paneId}:${questionKey(w)}`);
  const router = useRouter();
  const { height } = useWindowDimensions();
  const stacked = useStacked();
  const [replying, setReplying] = useState(false);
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
      const auth = await authenticate(`Answer ${program ?? "the program"}`);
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
        <View style={styles.head}>
          <Icon name="warning" size={14} color={colors.warning} />
          <Text style={[styles.asks, styles.flex]} numberOfLines={2} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            {w.numbered ? `${replyAt + 1} · ${choice}` : choice}
          </Text>
          <Pressable
            accessibilityRole="button"
            accessibilityLabel="Back to the answers"
            hitSlop={14}
            onPress={() => {
              setReplying(false);
              setReply("");
            }}
            style={({ pressed }) => pressed && styles.pressed}
          >
            <Icon name="close" size={16} color={colors.textMuted} />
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
            placeholderTextColor={colors.textMuted}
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
            <Icon name="run" size={18} color={colors.onBone} />
          </Pressable>
        </View>
        {error ? <ErrorText>{error}</ErrorText> : null}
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
        <Icon name="warning" size={14} color={colors.warning} />
        <Text style={[styles.asks, styles.flex]} numberOfLines={3} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
          {who} asks <Text style={styles.prompt}>{prompt}</Text>
        </Text>
        <Icon name="forward" size={14} color={colors.textMuted} />
      </Pressable>
      {w.choices.map((c, i) => {
        const command = choiceCommand(c);
        return command ? (
          <Text key={i} style={styles.runs} maxFontSizeMultiplier={ANSWER_FONT_SCALE} accessibilityLabel={`${answerLabel(w, i)} runs ${command}`}>
            {answerLabel(w, i)} runs: <Text style={styles.runsCommand}>{command}</Text>
          </Text>
        ) : null;
      })}
      {error ? <ErrorText>{error}</ErrorText> : null}
      {/* a long menu, or the largest text sizes, scroll here: the output above keeps its room */}
      {/* keyed by the layout: a text size changed back left the answers stacked (Yoga kept the old basis) */}
      <ScrollView key={stacked ? "stacked" : "row"} style={{ maxHeight: Math.round(height * ANSWERS_MAX) }} contentContainerStyle={styles.answers} keyboardShouldPersistTaps="handled" nestedScrollEnabled bounces={false}>
        {w.choices.map((c, i) => (
          <Button
            key={i}
            label={answerLabel(w, i)}
            accessibilityLabel={c}
            answerKey={w.numbered ? String(i + 1) : undefined}
            variant={i === primary ? "primary" : "secondary"}
            numberOfLines={stacked ? 2 : 1}
            maxFontSizeMultiplier={ANSWER_FONT_SCALE}
            disabled={busy}
            onPress={() => (i === replyAt ? setReplying(true) : void send({ choice: i }, `Sent: ${answerLabel(w, i)}`))}
            style={[styles.answer, { flexBasis: stacked ? "100%" : w.choices.length <= ROW_ANSWERS ? 0 : "45%" }]}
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
 * Next waiting (the UxAsk board), at the end of the dock while a question is docked and after it
 * is answered: "Then api asks · 1 more waits · Next ›". One tap goes to that pane, its question
 * docked there (fleet.ts `nextWaiting`: needs you, oldest first, across computers).
 */
export function NextRow({ next, more, onPress }: { next: WaitingPane; more: number; onPress: () => void }) {
  const colors = useColors();
  const styles = useStyles();
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={`Next: ${next.tab} on ${next.hostName} asks. ${moreWaits(more)}`}
      accessibilityHint="Opens it"
      onPress={onPress}
      style={({ pressed }) => [styles.next, { borderColor: mix(colors.hairline, colors.warning, 0.5) }, pressed && styles.pressed]}
    >
      <Icon name="grid" size={16} color={colors.textMuted} />
      <Text style={[styles.nextText, styles.flex]} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
        Then <Text style={styles.nextTab}>{next.tab}</Text> asks · {moreWaits(more)}
      </Text>
      <Text style={styles.nextGo} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
        Next
      </Text>
      <Icon name="forward" size={14} color={colors.warning} />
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
          hitSlop={{ top: 7, bottom: 7 }}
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
  // `.ans`: 10 pt in, the amber at 45 % for its line, radius 12, on the amber's dark ground
  ask: {
    padding: 10,
    gap: 9,
    borderWidth: 1,
    borderColor: tint(colors.warning, 0x73),
    borderRadius: 12,
    backgroundColor: colors.askGround,
  },
  head: { flexDirection: "row", alignItems: "center", gap: 7 },
  // `.q`: who asks in amber 13.5, the question in mono 12.5
  asks: { fontFamily: ui(500), color: colors.warning, fontSize: 13.5, lineHeight: 18 },
  prompt: { fontFamily: mono, color: colors.textBright, fontSize: 12.5 },
  runs: { fontFamily: ui(400), color: colors.textMuted, fontSize: 12, lineHeight: 17 },
  runsCommand: { fontFamily: mono, color: colors.textBright, fontSize: 12 },
  // `.bs`: the answers 6 apart, side by side
  answers: { flexDirection: "row", flexWrap: "wrap", gap: 6 },
  answer: { flexGrow: 1, paddingHorizontal: 6 },
  // the reply: a box with the accent rim and the bone send beside it (IdPaneAskNo)
  replyRow: { flexDirection: "row", alignItems: "center", gap: 8 },
  replyBox: {
    flex: 1,
    minHeight: 44,
    maxHeight: 120,
    paddingHorizontal: 12,
    paddingTop: 11,
    paddingBottom: 11,
    borderRadius: radius.field,
    borderWidth: 1,
    borderColor: colors.accent,
    backgroundColor: colors.bg,
    fontFamily: mono,
    color: colors.textBright,
    fontSize: 14,
    lineHeight: 20,
    textAlignVertical: "top",
  },
  sendButton: { width: 36, height: 36, borderRadius: 10, backgroundColor: colors.bone, alignItems: "center", justifyContent: "center" },
  // `.next`: 46 pt, radius 12, a dashed line half amber, 12 pt in (8 on the right)
  next: {
    minHeight: 46,
    flexDirection: "row",
    alignItems: "center",
    gap: 10,
    paddingLeft: 12,
    paddingRight: 8,
    borderRadius: 12,
    borderWidth: 1,
    borderStyle: "dashed",
  },
  nextText: { fontFamily: ui(400), color: colors.textSoft, fontSize: 13.5 },
  nextTab: { fontFamily: ui(600), color: colors.text },
  nextGo: { fontFamily: ui(600), color: colors.warning, fontSize: 13.5, marginLeft: "auto" },
  keys: { flexDirection: "row", alignItems: "center", gap: 6 },
  // textMuted: the mockup's textDim is 4.49:1 on a surface (palette.ts)
  keysCaption: { fontFamily: ui(500), color: colors.textMuted, fontSize: 12, lineHeight: 16 },
  // the board's keys: 30 pt, 8 pt corners, mono 12 on the surface
  key: {
    height: 30,
    paddingHorizontal: 10,
    borderRadius: 8,
    borderWidth: 1,
    borderColor: colors.borderStrong,
    backgroundColor: colors.surface,
    alignItems: "center",
    justifyContent: "center",
  },
  keyText: { fontFamily: monoMedium, color: colors.text, fontSize: 12 },
}));
