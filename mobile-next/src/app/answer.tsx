import { useActionScope } from "@/ui/useActionScope";
import { Stack, useLocalSearchParams, useRouter } from "expo-router";
import { useRef, useState } from "react";
import { AccessibilityInfo, KeyboardAvoidingView, Pressable, ScrollView, Text, View } from "react-native";
import { dismissKeyboard } from "../../modules/rift-keys";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { askingTitle, contextLine, keepAsked, primaryChoice, replyChoice, sameQuestion, type Pick } from "@/answer";
import { programName } from "@/now";
import { answerLabel, askContext, askerName } from "@/paneView";
import { canOperate } from "@/fleet";
import { answerReason, needsAuthBeforeRun } from "@/lock";
import type { Waiting } from "@/protocol/types";
import { authenticate, fleet, useApp } from "@/runtime";
import { findPane, tabTitle } from "@/topology";
import { AskKeys } from "@/ui/AskCard";
import { Icon } from "@/ui/Icon";
import { Button } from "@/ui/Button";
import { Field } from "@/ui/Field";
import { ErrorText, Note } from "@/ui/Notice";
import { PromptText } from "@/ui/PromptText";
import { PageHeader } from "@/ui/Screen";
import { mono, ui, makeStyles, useColors } from "@/ui/theme";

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
 * Answering a pane that waits for the user (the P2 Reply board): an agent's menu as buttons,
 * the answers named as the docked question names them (answerLabel), "No, say why" as a field
 * ("What should it do instead?"); a password or other question as a field.
 */
export default function AnswerScreen() {
  const colors = useColors();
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

  const back = () => { if (scope.leave()) { if (router.canGoBack()) router.back(); else router.replace("/"); } };
  // opened from the pane: back to it, not a second copy of it (whose Back would lead to the first)
  const openPane = () =>
    from === "pane" ? back() : scope.leave() && router.replace({ pathname: "/host/[key]/pane/[id]", params: { key, id: String(paneId) } });
  const program = loc ? programName(loc.pane) : null;
  const where = [host?.record.name, loc ? tabTitle(loc.tab) : null, loc ? `pane ${loc.paneIndex + 1}` : null].filter(Boolean).join(" · ");
  const operate = host ? canOperate(host) : false;
  const gone = !!w && !sameQuestion(live, w);

  const send = async (pick: Pick) => {
    if (!w || sending.current) return;
    const current = scope.capture();
    sending.current = true;
    setError(null);
    if (needsAuthBeforeRun(s.settings)) {
      const auth = await authenticate(answerReason(program, host?.record.name ?? null, w.kind === "choice"));
      if (!current()) { sending.current = false; return; }
      if (!auth.ok) {
        sending.current = false;
        if (auth.message !== "Cancelled.") setError(auth.message);
        return;
      }
    }
    setBusy(true);
    const r = await fleet.answer(key, paneId, w, pick);
    sending.current = false;
    setBusy(false);
    if (!current()) return;
    if (!r.ok) {
      setError(r.message);
      return;
    }
    setText("");
    dismissKeyboard();
    AccessibilityInfo.announceForAccessibility("Answer sent");
    back();
  };

  const replyAt = w ? replyChoice(w) : null;
  const primary = w ? primaryChoice(w) : 0;
  const numbered = w?.kind === "choice" && w.numbered;
  // the answers as the question docked in the pane names them (answerLabel: "No, say why")
  const label = (i: number) => (numbered ? `${i + 1} · ${answerLabel(w!, i)}` : answerLabel(w!, i));
  const name = program ?? "the program";

  return (
    <KeyboardAvoidingView style={styles.fill} behavior="padding">
      <Stack.Screen options={{ headerShown: false }} />
      <PageHeader
        // the Answer board: an agent's question by its name ("Claude Code is asking"); sudo and other programs by their command
        title={w ? askingTitle(w, w.kind === "choice" && program ? askerName(program) : program) : "Nothing is waiting"}
        subtitle={where}
        back={back}
        backLabel={from === "pane" ? "Back to the pane" : "Back to All tabs"}
        right={<Button label="Open pane" variant="text" size="small" onPress={openPane} />}
      />
      <ScrollView style={styles.fill} contentContainerStyle={styles.body} keyboardShouldPersistTaps="handled">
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
      </ScrollView>
      {w && !gone ? (
        <View style={[styles.answer, !operate && styles.answerViewOnly, { paddingBottom: Math.max(16, insets.bottom + 0) }]}>
          {error ? <ErrorText>{error}</ErrorText> : null}
          {!operate ? (
            <Text style={styles.viewOnly}>View only: this device cannot answer here.</Text>
          ) : w.kind === "choice" ? (
            <>
              {w.choices.map((_, i) =>
                i === replyAt ? null : (
                  <Button
                    key={i}
                    label={label(i)}
                    variant={i === primary ? "primary" : "secondary"}
                    numberOfLines={2}
                    disabled={busy}
                    onPress={() => void send({ choice: i })}
                  />
                ),
              )}
              {replyAt !== null ? (
                // the Answer board: the field, then a round 46 pt send (the `.ib` with its ↑)
                <View style={styles.replyRow}>
                  <Field
                    value={text}
                    onChangeText={setText}
                    autoFocus={reply === "1"}
                    placeholder={`${numbered ? `${replyAt + 1} · ` : ""}What should it do instead?`}
                    label={`Tell ${name} what to do instead`}
                    accessibilityHint={`Sends ${numbered ? replyAt + 1 : "No"}, then what you typed`}
                    returnKeyType="send"
                    // Return on an empty field sends nothing: the send button sends a bare No
                    onSubmitEditing={() => text.trim() !== "" && void send({ choice: replyAt, reply: text })}
                    style={styles.replyField}
                  />
                  <Pressable
                    accessibilityRole="button"
                    accessibilityLabel={text.trim() ? "Send No and the reply" : `Send ${answerLabel(w, replyAt)}`}
                    accessibilityState={{ disabled: busy }}
                    disabled={busy}
                    onPress={() => void send({ choice: replyAt, reply: text })}
                    style={({ pressed }) => [styles.sendButton, pressed && styles.pressed]}
                  >
                    <Icon name="run" size={18} color={colors.textSoft} />
                  </Pressable>
                </View>
              ) : null}
              {/* the menu's keys (Esc leaves it): the question docked in the pane has its answers only */}
              <AskKeys hostKey={key} paneId={paneId} onError={setError} />
            </>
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
    </KeyboardAvoidingView>
  );
}

// The Answer boards: the question 20 pt in (Geist 17 at 1.45), the lines box and Full diff 12 in,
// the note 20 in (12.5); the answers' panel 12 in on the chrome, 6 between.
const useStyles = makeStyles((colors) => ({
  fill: { flex: 1, backgroundColor: colors.bg },
  pressed: { opacity: 0.75 },
  body: { paddingHorizontal: 12, paddingTop: 10, paddingBottom: 24, gap: 8 },
  prompt: { fontFamily: ui(400), color: colors.textBright, fontSize: 17, lineHeight: 24.6, paddingHorizontal: 8, paddingBottom: 6 },
  context: { borderRadius: 8, backgroundColor: colors.chrome, borderWidth: 1, borderColor: colors.hairline, overflow: "hidden" },
  ctxLine: { fontFamily: mono, fontSize: 12, lineHeight: 19.2, color: colors.fg, paddingHorizontal: 12 },
  ctxFirst: { paddingTop: 6 },
  ctxLast: { paddingBottom: 6 },
  ctxMeta: { fontFamily: mono, fontSize: 11, color: colors.textMuted },
  ctxAdded: { backgroundColor: colors.tints.answerAdded, color: colors.textBright },
  ctxRemoved: { backgroundColor: colors.tints.answerRemoved, color: colors.textBright },
  // `note(..., size=12.5)`: 20 in
  note: { fontFamily: ui(400), color: colors.textMuted, fontSize: 12.5, lineHeight: 18, paddingHorizontal: 8, paddingVertical: 8 },
  noteBox: { paddingHorizontal: 8, paddingVertical: 8 },
  noteSize: { fontFamily: ui(400), fontSize: 12.5, lineHeight: 18 },
  fullDiff: { alignSelf: "flex-start" },
  answer: {
    backgroundColor: colors.chrome,
    borderTopWidth: 1,
    borderTopColor: colors.hairline,
    paddingTop: 12,
    paddingHorizontal: 12,
    gap: 6,
  },
  // View only: 14 over, 20 in, the words centred
  answerViewOnly: { paddingTop: 14, paddingHorizontal: 20 },
  viewOnly: { fontFamily: ui(400), color: colors.textMuted, fontSize: 13.5, lineHeight: 19, textAlign: "center" },
  replyRow: { flexDirection: "row", gap: 8, alignItems: "center" },
  replyField: { flex: 1 },
  // `.ib`: 46 pt round, the surface with a line
  sendButton: { width: 46, height: 46, borderRadius: 23, borderWidth: 1, borderColor: colors.hairline, backgroundColor: colors.surface, alignItems: "center", justifyContent: "center" },
}));
