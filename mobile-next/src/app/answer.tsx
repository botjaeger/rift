import { useActionScope } from "@/ui/useActionScope";
import { Stack, useLocalSearchParams, useRouter } from "expo-router";
import { useEffect, useRef, useState, type ComponentRef } from "react";
import { AccessibilityInfo, Keyboard, KeyboardAvoidingView, ScrollView, Text, View } from "react-native";
import { dismissKeyboard } from "../../modules/rift-keys";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { askingTitle, contextLine, keepAsked, sameQuestion, type Pick } from "@/answer";
import { programName } from "@/now";
import { askContext, askTitle, shortAsker } from "@/paneView";
import { canOperate } from "@/fleet";
import { answerReason, needsAuthBeforeRun } from "@/lock";
import type { Waiting } from "@/protocol/types";
import { authenticate, fleet, useApp } from "@/runtime";
import { findPane, tabTitle } from "@/topology";
import { AskKeys } from "@/ui/AskCard";
import { AskChoices } from "@/ui/AskOptions";
import { Button } from "@/ui/Button";
import { Field } from "@/ui/Field";
import { ErrorText, Note } from "@/ui/Notice";
import { PromptText } from "@/ui/PromptText";
import { PageHeader } from "@/ui/Screen";
import { mono, ui, makeStyles } from "@/ui/theme";

/** The agent's lines above its question, a diff drawn as the desktop's review panel draws one. */
function Context({ lines }: { lines: string[] }) {
  const styles = useStyles();
  return (
    <View style={styles.context} accessible accessibilityLabel={`What it is about: ${lines.join(". ")}`}>
      {lines.map((l, i) => {
        const c = contextLine(l);
        return (
          <Text
            key={i}
            style={[
              styles.ctxLine,
              i === 0 && styles.ctxFirst,
              i === lines.length - 1 && styles.ctxLast,
              c.kind === "meta" && styles.ctxMeta,
              c.kind === "added" && styles.ctxAdded,
              c.kind === "removed" && styles.ctxRemoved,
            ]}
            numberOfLines={1}
          >
            {c.text || " "}
          </Text>
        );
      })}
    </View>
  );
}

/**
 * Answering a pane that waits for the user (the P2 Reply board): an agent's menu as Claude's
 * numbered options, as the docked question shows them (AskOptions.tsx `AskChoices`, R8), the reply
 * option opening a field under it; a password or other question as a field.
 */
export default function AnswerScreen() {
  const styles = useStyles();
  const { key, pane: paneParam, reply, from } = useLocalSearchParams<{ key: string; pane: string; reply?: string; from?: string }>();
  const paneId = Number(paneParam);
  const router = useRouter();
  const insets = useSafeAreaInsets();
  const s = useApp();
  const scope = useActionScope(`${key}:${paneId}`);
  const host = s.hosts.find((h) => h.record.key === key);
  const loc = host ? findPane(host.windows, paneId) : null;
  const live = loc?.pane.waiting;
  // the question as first shown: an answer goes only to it (fleet.answer checks it still asks)
  const at = `${key}:${paneId}`;
  const [asked, setAsked] = useState<{ where: string; w: Waiting | undefined }>(() => ({ where: at, w: live }));
  const next = keepAsked(asked, at, live);
  if (next !== asked) setAsked(next);
  const w = next.w;
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  // a second tap before the re-render that disables the buttons sends nothing
  const sending = useRef(false);
  const [error, setError] = useState<string | null>(null);
  // the answers sit at the page's foot inside its one scroll: with the keyboard up (the reply
  // option's field, a password) the page scrolls to them, and what is above scrolls clear of the
  // keyboard instead of lying under the answers (still read out where it was hidden)
  const scroller = useRef<ComponentRef<typeof ScrollView>>(null);
  useEffect(() => {
    const shown = Keyboard.addListener("keyboardDidShow", () => scroller.current?.scrollToEnd({ animated: true }));
    return () => shown.remove();
  }, []);

  const back = () => { if (scope.leave()) { if (router.canGoBack()) router.back(); else router.replace("/"); } };
  // opened from the pane: back to it, not a second copy of it (whose Back would lead to the first)
  const openPane = () =>
    from === "pane" ? back() : scope.leave() && router.replace({ pathname: "/host/[key]/pane/[id]", params: { key, id: String(paneId) } });
  const program = loc ? programName(loc.pane) : null;
  const where = [host?.record.name, loc ? tabTitle(loc.tab) : null, loc ? `pane ${loc.paneIndex + 1}` : null].filter(Boolean).join(" · ");
  const operate = host ? canOperate(host) : false;
  const gone = !!w && !sameQuestion(live, w);

  const send = async (pick: Pick): Promise<boolean> => {
    if (!w || sending.current) return false;
    const current = scope.capture();
    sending.current = true;
    setError(null);
    if (needsAuthBeforeRun(s.settings)) {
      const auth = await authenticate(answerReason(program, host?.record.name ?? null, w.kind === "choice"));
      if (!current()) { sending.current = false; return false; }
      if (!auth.ok) {
        sending.current = false;
        if (auth.message !== "Cancelled.") setError(auth.message);
        return false;
      }
    }
    setBusy(true);
    const r = await fleet.answer(key, paneId, w, pick);
    sending.current = false;
    setBusy(false);
    if (!current()) return false;
    if (!r.ok) {
      setError(r.message);
      return false;
    }
    setText("");
    dismissKeyboard();
    AccessibilityInfo.announceForAccessibility("Answer sent");
    back();
    return true;
  };

  const name = program ?? "the program";

  return (
    <KeyboardAvoidingView style={styles.fill} behavior="padding">
      <Stack.Screen options={{ headerShown: false }} />
      <PageHeader
        // the question card's title (R8: "Claude needs your OK", "Claude Code asks"); a password or
        // other input by what it needs, its program first in the subtitle (R1: never a cut title)
        title={w ? (w.kind === "choice" ? askTitle(w, program) : askingTitle(w, null)) : "Nothing is waiting"}
        subtitle={w && w.kind !== "choice" && program ? `${program} · ${where}` : where}
        back={back}
        backLabel={from === "pane" ? "Back to the pane" : "Back to All tabs"}
      />
      <ScrollView ref={scroller} style={styles.fill} contentContainerStyle={[styles.body, w && !gone && styles.bodyAnswers]} keyboardShouldPersistTaps="handled">
        {w ? (
          <>
            <PromptText text={w.prompt} style={styles.prompt} monoSize={14} />
            {w.context.length > 0 ? <Context lines={w.context} /> : null}
            {/* a change it asks about, in full (A change in full); the docked question links here */}
            {askContext(w.context).rows.length > 0 ? (
              <Button
                label="Full diff"
                variant="text"
                size="small"
                accessibilityHint="Opens the change in full"
                onPress={() => router.push({ pathname: "/change", params: { key, pane: String(paneId), program: program ?? "" } })}
                style={styles.fullDiff}
              />
            ) : null}
            {/* the AnswerMovedOn board: the moved-on line takes the note's place, in amber */}
            {gone ? (
              <Note tone="amber" style={styles.noteBox}>
                <Text style={styles.noteSize}>This question was answered, or the program moved on.</Text>
              </Note>
            ) : (
              <Text style={styles.note}>
                {w.kind === "password"
                  ? `Typed into ${name} on ${host?.record.name ?? "the computer"}. This phone keeps no copy.`
                  : w.kind === "choice"
                    ? "The last lines of the pane, as the agent printed them. Open pane for everything."
                    : "The program asked for input. Open pane to see what it printed."}
              </Text>
            )}
          </>
        ) : (
          <Text style={styles.note}>Nothing in this pane waits for an answer. Open pane to see it.</Text>
        )}
        {/* under the note that names it, as Full diff sits: the header keeps its whole title (R1) */}
        <Button label="Open pane" variant="text" size="small" onPress={openPane} style={styles.fullDiff} />
      {w && !gone ? (
        <View style={[styles.answer, !operate && styles.answerViewOnly, { paddingBottom: Math.max(16, insets.bottom + 0) }]}>
          {error ? <ErrorText>{error}</ErrorText> : null}
          {!operate ? (
            <Text style={styles.viewOnly}>View only: this device cannot answer here.</Text>
          ) : w.kind === "choice" ? (
            // R8: the question card's answers (AskOptions.tsx `AskChoices`, the pane's too): Claude's
            // options in its own words, numbered, the reply option opening its field under it; then
            // the menu's keys (Esc leaves it): the question docked in the pane has its answers only
            <AskChoices w={w} name={shortAsker(program)} busy={busy} onPick={send} initialReply={reply === "1"}>
              <AskKeys hostKey={key} paneId={paneId} onError={setError} />
            </AskChoices>
          ) : (
            // the AnswerPassword / AnswerInput boards: the field (a lock before a password), then Send
            <View style={styles.replyRow}>
              <Field
                icon={w.kind === "password" ? "lock" : undefined}
                value={text}
                onChangeText={setText}
                autoFocus
                secureTextEntry={w.kind === "password"}
                autoCapitalize="none"
                autoCorrect={false}
                spellCheck={false}
                // the computer's password: never offered to, or saved by, this phone's password manager
                textContentType="none"
                autoComplete="off"
                importantForAutofill="noExcludeDescendants"
                placeholder={w.kind === "password" ? "Password" : "Answer"}
                label={w.kind === "password" ? w.prompt : `Answer for ${name}`}
                returnKeyType="send"
                onSubmitEditing={() => text !== "" && void send({ text })}
                style={styles.replyField}
              />
              <Button label="Send" variant="primary" disabled={busy || text === ""} onPress={() => void send({ text })} />
            </View>
          )}
        </View>
      ) : null}
      </ScrollView>
    </KeyboardAvoidingView>
  );
}

// The Answer boards: the question 20 pt in (Geist 17 at 1.45), the lines box and Full diff 12 in,
// the note 20 in (12.5); the answers' panel 12 in on the chrome, 6 between.
const useStyles = makeStyles((colors) => ({
  fill: { flex: 1, backgroundColor: colors.bg },
  body: { paddingHorizontal: 16, paddingTop: 10, paddingBottom: 24, gap: 8 },
  // with answers: the body fills the page and the answers sit at its foot (`answer`'s marginTop)
  bodyAnswers: { flexGrow: 1, paddingBottom: 0 },
  prompt: { fontFamily: ui(400), color: colors.textBright, fontSize: 17, lineHeight: 24.6, paddingHorizontal: 4, paddingBottom: 6 },
  // R13: a flat card, radius 14, no line
  context: { borderRadius: 14, backgroundColor: colors.surface, overflow: "hidden", paddingVertical: 4 },
  ctxLine: { fontFamily: mono, fontSize: 12, lineHeight: 19.2, color: colors.fg, paddingHorizontal: 12 },
  ctxFirst: { paddingTop: 6 },
  ctxLast: { paddingBottom: 6 },
  ctxMeta: { fontFamily: mono, fontSize: 11, color: colors.textMuted },
  ctxAdded: { backgroundColor: colors.tints.answerAdded, color: colors.textBright },
  ctxRemoved: { backgroundColor: colors.tints.answerRemoved, color: colors.textBright },
  // `note(..., size=12.5)`: 20 in
  note: { fontFamily: ui(400), color: colors.textMuted, fontSize: 12.5, lineHeight: 18, paddingHorizontal: 4, paddingVertical: 8 },
  noteBox: { paddingHorizontal: 4, paddingVertical: 8 },
  noteSize: { fontFamily: ui(400), fontSize: 12.5, lineHeight: 18 },
  fullDiff: { alignSelf: "flex-start" },
  // the answers at the foot, 16 in (R13), on the page's ground with no rule (flat)
  answer: {
    marginTop: "auto",
    marginHorizontal: -16,
    paddingTop: 12,
    paddingHorizontal: 16,
    gap: 8,
  },
  // View only: 14 over, 20 in, the words centred
  answerViewOnly: { paddingTop: 14, paddingHorizontal: 20 },
  viewOnly: { fontFamily: ui(400), color: colors.textMuted, fontSize: 13.5, lineHeight: 19, textAlign: "center" },
  replyRow: { flexDirection: "row", gap: 8, alignItems: "center" },
  replyField: { flex: 1 },
}));
