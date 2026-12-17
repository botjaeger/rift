import type { ReactNode } from "react";
import { useState } from "react";
import { Pressable, Text, View } from "react-native";
import { replyChoice, type Pick } from "@/answer";
import { optionText } from "@/paneView";
import type { Waiting } from "@/protocol/types";
import { Field } from "./Field";
import { Icon } from "./Icon";
import { CONTROL_FONT_SCALE, font, radius, space, TOUCH, makeStyles, useColors } from "./theme";

/** An option row's height. */
export const ASK_OPTION_HEIGHT = 52;

/**
 * One of Claude's numbered options (consistency rule R8: the pane's question and Answer Claude): a full-width row, the number then the words, a hairline over every one but the
 * first (`first`). `chosen`: the reply option whose field is open under it.
 */
export function AskOption({
  number,
  label,
  first,
  chosen,
  disabled,
  hint,
  onPress,
  maxFontSizeMultiplier = CONTROL_FONT_SCALE,
}: {
  /** The key the program numbers it with ("1"); absent for an unnumbered menu. */
  number?: string;
  label: string;
  first?: boolean;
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
      style={({ pressed }) => [styles.row, !first && styles.rule, pressed && styles.pressed, disabled && styles.disabled]}
    >
      {number ? (
        <Text style={styles.number} maxFontSizeMultiplier={maxFontSizeMultiplier}>
          {number}
        </Text>
      ) : null}
      <Text style={styles.label} numberOfLines={2} maxFontSizeMultiplier={maxFontSizeMultiplier}>
        {label}
      </Text>
    </Pressable>
  );
}

/** The options of one question, edge to edge. */
export function AskOptionList({ children }: { children: ReactNode }) {
  return <View>{children}</View>;
}

/**
 * One question's answers, the same wherever it is answered (R8: the pane's question card and the
 * Answer page): the program's numbered options in its own words (`optionText`); the reply
 * option ("No, and tell Claude what to do differently") opens a field
 * under it, and its send sends that option, then what was typed (nothing typed: the bare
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
        <View key={i}>
          <AskOption
            number={w.numbered ? String(i + 1) : undefined}
            label={optionText(c)}
            first={i === 0}
            chosen={i === replyAt ? replying : undefined}
            disabled={busy}
            hint={i === replyAt ? `Opens a field to tell ${name} what to do instead` : undefined}
            maxFontSizeMultiplier={maxFontSizeMultiplier}
            onPress={() => (i === replyAt ? setReplying(!replying) : void pick({ choice: i }))}
          />
          {i === replyAt && replying ? (
            // R8: the field under the reply option only once it is chosen, its send beside it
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
                onPress={sendReply}
                style={({ pressed }) => [styles.sendTouch, pressed && styles.pressed]}
              >
                <View style={styles.send}>
                  <Icon name="run" size={18} color={colors.onAccent} />
                </View>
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
  row: { minHeight: ASK_OPTION_HEIGHT, flexDirection: "row", alignItems: "center", gap: space.md, paddingHorizontal: space.lg, paddingVertical: 8 },
  rule: { borderTopWidth: 1, borderTopColor: colors.hairline },
  pressed: { opacity: 0.7 },
  disabled: { opacity: 0.45 },
  number: { ...font.mono, color: colors.textMuted },
  label: { ...font.label, flex: 1, color: colors.textBright },
  replyRow: { flexDirection: "row", gap: 4, alignItems: "center", paddingLeft: space.lg, paddingRight: space.md, paddingBottom: space.sm },
  replyField: { flex: 1 },
  sendTouch: { width: TOUCH, height: TOUCH, alignItems: "center", justifyContent: "center" },
  send: { width: 34, height: 34, borderRadius: radius.inner, backgroundColor: colors.accent, alignItems: "center", justifyContent: "center" },
}));
