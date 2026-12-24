import { useRef, useState } from "react";
import { Pressable, Text, TextInput, View } from "react-native";
import { dismissKeyboard } from "../../modules/rift-keys";
import { answerReason, needsAuthBeforeRun } from "@/lock";
import type { Waiting } from "@/protocol/types";
import { authenticate, fleet, useApp } from "@/runtime";
import { useActionScope } from "@/ui/useActionScope";
import { Icon } from "./Icon";
import { ErrorText } from "./Notice";
import { CONTROL_FONT_SCALE, font, radius, TOUCH, makeStyles, useColors } from "./theme";

/**
 * A password the pane's program reads without echo (sudo, ssh, a passphrase): the command
 * line becomes one secure field with a lock, its send in the accent once something is typed, and
 * the key row hides. What is typed lives in this field only: never the
 * pane's draft, never a suggestion, never the phone's password manager; the field shows dots. Send
 * (or Return) types it into the program with Return after it, as the Answer page does (answer.ts
 * `answerPlan` through `fleet.answer`, after the authentication Settings asks for). Cancel, in
 * line after the field (as Find's Done), sends ⌃C: the prompt ends and the command
 * line comes back.
 */
export function PasswordLine({
  hostKey,
  paneId,
  waiting: w,
  program,
  hostName,
  onSay,
}: {
  hostKey: string;
  paneId: number;
  waiting: Waiting;
  program: string | null;
  hostName: string;
  /** A toast ("Password sent"). */
  onSay: (text: string) => void;
}) {
  const colors = useColors();
  const styles = useStyles();
  const s = useApp();
  const scope = useActionScope(`${hostKey}:${paneId}:password`);
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // a second Return before the re-render that disables the send sends nothing
  const sending = useRef(false);
  const canSend = text !== "" && !busy;

  const send = async () => {
    if (sending.current || text === "") return;
    const current = scope.capture();
    sending.current = true;
    setError(null);
    if (needsAuthBeforeRun(s.settings)) {
      const auth = await authenticate(answerReason(program, hostName, false));
      if (!current()) { sending.current = false; return; }
      if (!auth.ok) {
        sending.current = false;
        if (auth.message !== "Cancelled.") setError(auth.message);
        return;
      }
    }
    setBusy(true);
    const r = await fleet.answer(hostKey, paneId, w, { text });
    sending.current = false;
    setBusy(false);
    if (!current()) return;
    if (!r.ok) {
      setError(r.message);
      return;
    }
    setText("");
    dismissKeyboard();
    onSay("Password sent");
  };

  // ⌃C, as the key row would send it: the program stops asking (sudo ends), so this line goes
  const cancel = async () => {
    if (sending.current) return;
    const current = scope.capture();
    sending.current = true;
    setError(null);
    setBusy(true);
    const r = await fleet.sendKeys(hostKey, paneId, ["ctrl+c"]);
    sending.current = false;
    setBusy(false);
    if (!current()) return;
    if (!r.ok) {
      setError(r.message);
      return;
    }
    setText("");
  };

  return (
    <View style={styles.wrap}>
      {error ? <ErrorText style={styles.error}>{error}</ErrorText> : null}
      <View style={styles.row}>
        <View style={styles.field}>
          <Icon name="lock" size={18} color={colors.textMuted} />
          <TextInput
            selectionColor={colors.accent}
            keyboardAppearance={colors.dark ? "dark" : "light"}
            value={text}
            onChangeText={setText}
            autoFocus
            secureTextEntry
            // the computer's password: never offered to, or saved by, this phone's password manager.
            // iOS shows its Passwords bar over any secure field typed "none" or "password"; typed as a
            // one-time code it offers only a code from Messages (none here), so the bar goes
            textContentType="oneTimeCode"
            autoComplete="off"
            importantForAutofill="noExcludeDescendants"
            autoCapitalize="none"
            autoCorrect={false}
            spellCheck={false}
            placeholder={program ? `Password for ${program}` : "Password"}
            placeholderTextColor={colors.placeholder}
            accessibilityLabel={w.prompt.trim() || "Password"}
            accessibilityHint={`Typed into ${program ?? "the program"} on ${hostName}. This phone keeps no copy.`}
            returnKeyType="send"
            submitBehavior="submit"
            onSubmitEditing={() => void send()}
            editable={!busy}
            maxFontSizeMultiplier={CONTROL_FONT_SCALE}
            style={styles.input}
          />
          <Pressable
            accessibilityRole="button"
            accessibilityLabel="Send"
            accessibilityHint={`Types it into ${program ?? "the program"}, then Return`}
            accessibilityState={{ disabled: !canSend }}
            disabled={!canSend}
            onPress={() => void send()}
            style={({ pressed }) => [styles.sendTouch, pressed && styles.pressed]}
          >
            <View style={[styles.send, canSend && styles.sendOn]}>
              <Icon name="run" size={18} color={canSend ? colors.onAccent : colors.textMuted} />
            </View>
          </Pressable>
        </View>
        <Pressable
          accessibilityRole="button"
          accessibilityLabel="Cancel"
          accessibilityHint={`Sends Control C to ${program ?? "the program"}: it stops asking`}
          accessibilityState={{ disabled: busy }}
          disabled={busy}
          onPress={() => void cancel()}
          hitSlop={6}
          style={({ pressed }) => [styles.cancel, pressed && styles.pressed]}
        >
          <Text style={styles.cancelText} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            Cancel
          </Text>
        </Pressable>
      </View>
    </View>
  );
}

// The command line's measures (Composer.tsx); Cancel after it as Find's Done.
const useStyles = makeStyles((colors) => ({
  wrap: { paddingHorizontal: 12, paddingVertical: 8, gap: 4 },
  error: { paddingHorizontal: 8 },
  row: { flexDirection: "row", alignItems: "center", gap: 4 },
  field: {
    flex: 1,
    minWidth: 0,
    minHeight: TOUCH,
    flexDirection: "row",
    alignItems: "center",
    gap: 8,
    paddingLeft: 12,
    borderRadius: radius.control,
    backgroundColor: colors.surface,
  },
  input: { flex: 1, minWidth: 0, height: TOUCH, paddingVertical: 0, color: colors.textBright, fontFamily: font.body.fontFamily, fontSize: font.body.fontSize },
  sendTouch: { width: TOUCH, height: TOUCH, alignItems: "center", justifyContent: "center" },
  send: { width: 34, height: 34, borderRadius: radius.inner, backgroundColor: colors.bg, alignItems: "center", justifyContent: "center" },
  sendOn: { backgroundColor: colors.accent },
  cancel: { height: TOUCH, paddingHorizontal: 12, justifyContent: "center" },
  cancelText: { ...font.labelSmall, color: colors.accent },
  pressed: { opacity: 0.7 },
}));
