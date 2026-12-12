import type { ReactNode } from "react";
import { useState } from "react";
import { Pressable, Text, View } from "react-native";
import { primaryChoice, replyChoice, type Pick } from "@/answer";
import { optionText } from "@/paneView";
import type { Waiting } from "@/protocol/types";
import { Field } from "./Field";
import { Icon } from "./Icon";
import { glyph } from "./Screen";
import { CONTROL_FONT_SCALE, mono, ui, makeStyles, useColors } from "./theme";

/** An option row's height (R8: 44 pt). */
export const ASK_OPTION_HEIGHT = 44;

/**
 * One of Claude's numbered options (consistency rule R8: pane approval, Answer Claude, Home's
 * Needs-you card): a full-width 44 pt row, the number then the words, left-aligned; the first one
 * (`primary`) on the accent, the others neutral. `chosen`: the reply option whose field is open
 * under it.
 */
export function AskOption({
  number,
  label,
  primary,
  chosen,
  disabled,
  hint,
  onPress,
  maxFontSizeMultiplier = CONTROL_FONT_SCALE,
}: {
  /** The key the program numbers it with ("1"); absent for an unnumbered menu. */
  number?: string;
  label: string;
  primary?: boolean;
  chosen?: boolean;
  disabled?: boolean;
  hint?: string;
  onPress: () => void;
  maxFontSizeMultiplier?: number;
}) {
  const styles = useStyles();
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={number ? `${number}, ${label}` : label}
      accessibilityHint={hint}
      accessibilityState={{ disabled: !!disabled, ...(chosen === undefined ? null : { expanded: chosen }) }}
      disabled={disabled}
      onPress={onPress}
      style={({ pressed }) => [styles.row, primary ? styles.primary : styles.neutral, pressed && styles.pressed, disabled && styles.disabled]}
    >
      {number ? (
        <Text style={[styles.number, primary && styles.onPrimary]} maxFontSizeMultiplier={maxFontSizeMultiplier}>
          {number}
        </Text>
      ) : null}
      <Text style={[styles.label, primary && styles.onPrimary, chosen && styles.chosen]} numberOfLines={2} maxFontSizeMultiplier={maxFontSizeMultiplier}>
        {label}
      </Text>
    </Pressable>
  );
}

/** The options of one question, 8 pt apart (R8). */
export function AskOptionList({ children }: { children: ReactNode }) {
  const styles = useStyles();
  return <View style={styles.list}>{children}</View>;
}

/**
 * One question's answers, the same wherever it is answered (R8: the pane's question card and the
 * Answer page): the program's numbered options in its own words (`optionText`), the first "Yes"
 * on the accent; the reply option ("No, and tell Claude what to do differently") opens a field
 * under it, and its round send sends that option, then what was typed (nothing typed: the bare
 * option). `onPick` answers; once it reports the answer went, the field closes and empties (the
 * same question asked again starts over). `children` follow the options (the Answer page's keys).
 */
export function AskChoices({
  w,
  name,
  busy,
  onPick,
  initialReply = false,
  onReplying,
  maxFontSizeMultiplier = CONTROL_FONT_SCALE,
  children,
}: {
  w: Waiting;
  /** Who is told what to do instead ("Claude"). */
  name: string;
  /** An answer is on its way: nothing else can be sent. */
  busy: boolean;
  /** Sends the pick; resolves true once it went. */
  onPick: (pick: Pick) => Promise<boolean>;
  /** The reply field starts open (an alert's "No, and tell Claude what to do differently"). */
  initialReply?: boolean;
  /** The reply field opened or closed. */
  onReplying?: (on: boolean) => void;
  maxFontSizeMultiplier?: number;
  children?: ReactNode;
}) {
  const colors = useColors();
  const styles = useStyles();
  const replyAt = replyChoice(w);
  const primary = primaryChoice(w);
  const [replying, setReplyingState] = useState(initialReply && replyAt !== null);
  const [text, setText] = useState("");
  const setReplying = (on: boolean) => {
    setReplyingState(on);
    onReplying?.(on);
  };
  const pick = async (p: Pick) => {
    if (await onPick(p)) {
      setText("");
      if (replying) setReplying(false);
    }
  };
  const sendReply = () => replyAt !== null && void pick({ choice: replyAt, reply: text });
  return (
    <AskOptionList>
      {w.choices.map((c, i) => (
        <View key={i} style={styles.list}>
          <AskOption
            number={w.numbered ? String(i + 1) : undefined}
            label={optionText(c)}
            primary={i === primary && i !== replyAt}
            chosen={i === replyAt ? replying : undefined}
            disabled={busy}
            hint={i === replyAt ? `Opens a field to tell ${name} what to do instead` : undefined}
            maxFontSizeMultiplier={maxFontSizeMultiplier}
            onPress={() => (i === replyAt ? setReplying(!replying) : void pick({ choice: i }))}
          />
          {i === replyAt && replying ? (
            // R8: the field under the reply option only once it is chosen, its round send beside it
            <View style={styles.replyRow}>
              <Field
                value={text}
                onChangeText={setText}
                autoFocus
                placeholder={`Tell ${name} what to do differently…`}
                label={`Tell ${name} what to do instead`}
                accessibilityHint={`Sends ${w.numbered ? replyAt + 1 : "No"}, then what you typed`}
                returnKeyType="send"
                // Return on an empty field sends nothing: the send button sends a bare No
                onSubmitEditing={() => text.trim() !== "" && sendReply()}
                style={styles.replyField}
              />
              <Pressable
                accessibilityRole="button"
                accessibilityLabel={text.trim() ? "Send No and the reply" : `Send ${optionText(c)}`}
                accessibilityState={{ disabled: busy }}
                disabled={busy}
                hitSlop={4}
                onPress={sendReply}
                style={({ pressed }) => [styles.send, pressed && styles.pressed]}
              >
                <Icon name="run" size={glyph(18, 15)} color={colors.accent} />
              </Pressable>
            </View>
          ) : null}
        </View>
      ))}
      {children}
    </AskOptionList>
  );
}

const useStyles = makeStyles((colors) => ({
  list: { gap: 8 },
  // R8: 44 pt, R13's 14 pt corners, 14 in, the number 10 before the words; neutral rows one step
  // over the card (the Stitch approval render), the same on the Answer page's ground
  row: { minHeight: ASK_OPTION_HEIGHT, borderRadius: 14, flexDirection: "row", alignItems: "center", gap: 10, paddingHorizontal: 14, paddingVertical: 8 },
  primary: { backgroundColor: colors.accent },
  neutral: { backgroundColor: colors.raised },
  pressed: { opacity: 0.8 },
  disabled: { opacity: 0.45 },
  number: { fontFamily: mono, color: colors.textMuted, fontSize: 13, lineHeight: 18 },
  label: { flex: 1, fontFamily: ui(500), color: colors.textBright, fontSize: 15, lineHeight: 20 },
  onPrimary: { color: colors.onAccent },
  chosen: { fontFamily: ui(600) },
  // the reply: the field on the page's ground (the Stitch Answer Claude render), the round send
  replyRow: { flexDirection: "row", gap: 8, alignItems: "center" },
  replyField: { flex: 1, backgroundColor: colors.bg },
  send: { width: ASK_OPTION_HEIGHT, height: ASK_OPTION_HEIGHT, borderRadius: ASK_OPTION_HEIGHT / 2, backgroundColor: colors.raised, alignItems: "center", justifyContent: "center" },
}));
