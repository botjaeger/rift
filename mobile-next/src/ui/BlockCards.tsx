import * as Clipboard from "expo-clipboard";
import { memo, useState, type ReactNode } from "react";
import { AccessibilityInfo, Pressable, Text, View, type StyleProp, type ViewStyle } from "react-native";
import * as haptics from "@/haptics";
import { failureMessage, lastLines, liveDuration, parseLogLines } from "@/paneView";
import type { Block } from "@/protocol/types";
import { Button } from "./Button";
import { formatClock } from "./format";
import { Icon } from "./Icon";
import { Marked } from "./Marked";
import { glyph } from "./Screen";
import { SelectableText } from "./SelectableText";
import { CONTROL_FONT_SCALE, mono, monoMedium, ui, makeStyles, useColors, useStacked } from "./theme";
import { useFlash } from "./useFlash";
import { useNow } from "./useNow";

/** "✓ 3 earlier commands succeeded … Show": the folded successes (now.ts `foldBlocks`), the board's 36 pt pill. */
export function FoldRow({ count, onShow }: { count: number; onShow: () => void }) {
  const colors = useColors();
  const styles = useStyles();
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={`${count} earlier commands succeeded`}
      accessibilityHint="Shows them"
      hitSlop={{ top: 4, bottom: 4 }}
      onPress={onShow}
      style={({ pressed }) => [styles.fold, pressed && styles.pressed]}
    >
      <Icon name="check" size={glyph(14, 11)} color={colors.success} />
      <Text style={[styles.foldText, styles.foldMid]} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>{count} earlier commands succeeded</Text>
      <Text style={styles.foldShow} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>Show</Text>
    </Pressable>
  );
}

/**
 * For a search (`query`): the failed command's first output line that holds the words, as the
 * card's message, when its own message (the last line and the path it names) does not; else null.
 */
export function searchedLine(output: string, query: string | undefined): { text: string; path: null } | null {
  const q = query?.trim().toLowerCase();
  if (!q) return null;
  const fail = failureMessage(output);
  if (fail && (fail.text.toLowerCase().includes(q) || fail.path?.toLowerCase().includes(q))) return null;
  const line = output.split("\n").find((l) => l.toLowerCase().includes(q));
  return line ? { text: line.trim(), path: null } : null;
}

/** A running block's clock "4:12", ticking locally between gateway updates (liveDuration). */
export function Elapsed({ ms, started = null }: { ms: number; started?: number | null }) {
  const colors = useColors();
  const styles = useStyles();
  const now = useNow(1000);
  const [seen, setSeen] = useState({ ms, at: now });
  // a fresh duration from the gateway restarts the local count
  if (seen.ms !== ms) setSeen({ ms, at: now });
  return <Text style={[styles.status, { color: colors.textMuted }]}>{formatClock(liveDuration(ms, seen.at, now, started))}</Text>;
}

/** The output lines a running card shows (the PaneRunningLogs board): the last two. */
export const RUNNING_LINES = 2;

/**
 * A running command's waiting mark (the PaneRunningLogs board's 11 pt ring, a quarter open, in the
 * accent), between the command and its clock. Decorative: the card's label says it runs.
 */
export function RunMark() {
  const styles = useStyles();
  return <View accessibilityElementsHidden importantForAccessibility="no-hide-descendants" style={styles.runMark} />;
}

/**
 * A block's card (the New Blocks board): surface, 12 pt corners, a 1 pt border in the state's
 * colour, 10 / 12 pt in, 5 pt between its lines. The head (command and status) opens the block
 * sheet; the output under it is selectable text (selecting copies, SelectableText) and the pills
 * are their own buttons.
 */
export function CardFrame({
  ground,
  border,
  label,
  onOpen,
  head,
  children,
  pills,
  aside,
}: {
  ground: string;
  border: string;
  /** What the card is, for screen readers: "git pull, succeeded". */
  label: string;
  onOpen: () => void;
  head: ReactNode;
  children?: ReactNode;
  pills?: ReactNode;
  /** A control at the head's end, beside the command (the PaneTableNoWrap board's Raw). */
  aside?: ReactNode;
}) {
  const styles = useStyles();
  // at the accessibility sizes the status (✓ 4.2s, the clock) goes under the command, which keeps the
  // card's width: beside it, it left "slee…" of `sleep 25` (the ledger's row text crushed beside a growing control)
  const stacked = useStacked();
  const frame: StyleProp<ViewStyle> = [styles.card, { backgroundColor: ground, borderColor: border }];
  return (
    <View style={frame}>
      <View style={styles.headRow}>
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={`${label}: full output and actions`}
          onPress={onOpen}
          style={({ pressed }) => [styles.headPress, pressed && styles.pressed]}
        >
          {/* keyed by the layout: Yoga can keep a dropped flexBasis after a text size change (AskCard's answers) */}
          <View key={stacked ? "stacked" : "row"} style={[styles.head, stacked && styles.headStacked]}>
            {head}
          </View>
        </Pressable>
        {aside}
      </View>
      {children}
      {pills ? <View style={styles.pills}>{pills}</View> : null}
    </View>
  );
}

/**
 * A command run by a path ("…/billing-worker/target/release/reconcile --from …"): the path and the
 * rest; null for any other command, which shows as it is.
 */
export function commandPath(command: string): { path: string; rest: string } | null {
  const m = /^(\S*\/\S*)(\s.*)?$/s.exec(command);
  return m ? { path: m[1]!, rest: m[2] ?? "" } : null;
}

/**
 * The command on one line (the PaneLongNames board): one run by a long path cuts the path at its
 * start, so the program's name stays, and the arguments give way first; any other is cut at its end.
 */
export function CommandText({ command, mark }: { command: string; mark?: string }) {
  const styles = useStyles();
  // the whole first line of a stacked head (CardFrame): what follows wraps under it
  const whole = useStacked() ? styles.commandWhole : null;
  const byPath = commandPath(command);
  if (!byPath)
    return (
      <Text style={[styles.command, whole]} numberOfLines={1}>
        <Marked text={command || " "} query={mark} />
      </Text>
    );
  return (
    <View style={[styles.commandRow, whole]}>
      <Text style={[styles.command, styles.commandPath]} numberOfLines={1} ellipsizeMode="head">
        <Marked text={byPath.path} query={mark} />
      </Text>
      {byPath.rest ? (
        <Text style={[styles.command, styles.commandRest]} numberOfLines={1}>
          <Marked text={byPath.rest} query={mark} />
        </Text>
      ) : null}
    </View>
  );
}

/** The command on one line, and its status as plain mono text in the state's colour (the board's `cmd` and `status`). */
export function CardHead({ command, status, color, mark }: { command: string; status: string; color: string; mark?: string }) {
  return (
    <>
      <CommandText command={command} mark={mark} />
      {status ? <CardStatus status={status} color={color} /> : null}
    </>
  );
}

/** The head's `✓ 4.2s`, alone: after a control that sits before it (the PaneTableNoWrap board's Raw). */
export function CardStatus({ status, color }: { status: string; color: string }) {
  const styles = useStyles();
  return <Text style={[styles.status, { color }]}>{status}</Text>;
}

interface CardProps {
  block: Block;
  /** Opens the block sheet. */
  onActions: (id: number) => void;
  /** The Search output query: its matches in the command and output are marked. */
  mark?: string;
}

/**
 * A failed command: `✕ 127`, its message and path, Run again (not for a view-only device: no
 * `onRunAgain`), Copy error. Search results (`mark`) show the matching lines only, no actions.
 */
export const FailedCard = memo(function FailedCard({
  block,
  onActions,
  onRunAgain,
  onCopied,
  mark,
}: CardProps & { onRunAgain?: (b: Block) => void; /** Says a copy landed (the pane's toast). */ onCopied?: (text: string) => void }) {
  const colors = useColors();
  const styles = useStyles();
  const [copied, flash] = useFlash();
  // a search result shows the line that holds the words, when the message does not (the New Blocks board)
  const found = searchedLine(block.output, mark) ?? failureMessage(block.output);
  // one line, as the shell printed it: "notes.txt: No such file or directory"
  const fail = found ? (found.path ? `${found.path}: ${found.text}` : found.text) : null;
  return (
    <CardFrame
      ground={colors.surface}
      border={`${colors.error}88`}
      label={`${block.command || "Command"}, failed, exit ${block.exit}${fail ? `, ${fail}` : ""}`}
      onOpen={() => onActions(block.id)}
      head={<CardHead command={block.command} status={`✕ ${block.exit}`} color={colors.error} mark={mark} />}
      pills={
        mark ? undefined : <>
          {onRunAgain ? (
            <Button
              label="Run again"
              size="small"
              icon={<Icon name="rerun" size={glyph(14, 12)} color={colors.text} />}
              onPress={() => onRunAgain(block)}
            />
          ) : null}
          {/* nothing to copy from a command that printed nothing (`false`) */}
          {block.output !== "" ? (
            <Button
              label={copied ? "Copied" : "Copy error"}
              size="small"
              accessibilityLabel={copied ? "Copied" : "Copy error: copies the output"}
              icon={copied ? <Icon name="check" size={glyph(14, 11)} color={colors.success} /> : undefined}
              onPress={() =>
                void Clipboard.setStringAsync(block.output).then(
                  () => {
                    haptics.copied();
                    flash();
                    // the pane's kit toast, as the PaneCopied board words it
                    if (onCopied) onCopied("Copied");
                    else AccessibilityInfo.announceForAccessibility("Error copied");
                  },
                  () => AccessibilityInfo.announceForAccessibility("Could not copy the output"),
                )
              }
            />
          ) : null}
        </>
      }
    >
      {/* All selects the whole output (the bar's promise), not only the line the card shows */}
      {fail ? <SelectableText text={fail} whole={block.output} style={styles.output} lineHeight={17} mark={mark} /> : null}
    </CardFrame>
  );
});

/**
 * The running command (the PaneRunningLogs board): its waiting mark and clock, the last two output
 * lines, Stop (control C, neutral; not for a view-only device: no `onStop`) and the bell (not while
 * the program asks for a password: no `onBell`, the PaneAskingPassword board).
 */
export const RunningCard = memo(function RunningCard({
  block,
  onActions,
  notify,
  onBell,
  onStop,
  mark,
  started = null,
}: CardProps & {
  notify: boolean;
  onBell?: (b: Block, on: boolean) => void;
  onStop?: () => void;
  /** When the pane's command started (the desktop's Unix seconds), for the clock. */
  started?: number | null;
}) {
  const colors = useColors();
  const styles = useStyles();
  const latest = lastLines(block.output, RUNNING_LINES);
  const logs = parseLogLines(latest);
  return (
    <CardFrame
      ground={colors.tints.running}
      border={`${colors.accent}66`}
      label={`${block.command || "Command"}, running`}
      onOpen={() => onActions(block.id)}
      head={
        <>
          <CommandText command={block.command} mark={mark} />
          <View style={styles.runMeta}>
            <RunMark />
            <Elapsed ms={block.duration_ms} started={started} />
          </View>
        </>
      }
      pills={
        mark ? undefined : <>
          {onStop ? (
            <Button
              label="Stop"
              accessibilityLabel="Stop, sends control C"
              size="small"
              icon={<Icon name="stop" size={glyph(12, 9)} color={colors.textSoft} />}
              onPress={onStop}
            />
          ) : null}
          {/* the accent's text on the tint over the running ground is 4.3:1, so the label stays in the text colour */}
          {onBell ? <Button
            label={notify ? "Notifies when done" : "Notify when done"}
            accessibilityLabel="Notify when done"
            size="small"
            pressed={notify}
            icon={<Icon name={notify ? "bellFill" : "bell"} size={glyph(14, 12)} color={notify ? colors.accent : colors.text} />}
            onPress={() => onBell(block, !notify)}
          /> : null}
        </>
      }
    >
      {logs ? (
        <>
          {logs.source ? <Text style={styles.logSource}>{logs.source} · latest</Text> : null}
          {logs.rows.map((r, i) => (
            <View key={i} style={styles.logRow}>
              <Text style={[styles.logLevel, { color: r.level === "WARN" || r.level === "ERROR" || r.level === "FATAL" ? colors.textBright : colors.accent }]}>
                {r.level}
              </Text>
              <View style={styles.logMessage}>
                <SelectableText text={r.message} whole={block.output} style={styles.logMessageText} lineHeight={17} lines={1} mark={mark} />
              </View>
              {r.time ? <Text style={styles.logTime}>{r.time}</Text> : null}
            </View>
          ))}
        </>
      ) : (
        latest.map((l, i) => (
          <SelectableText key={i} text={l} whole={block.output} style={styles.output} lineHeight={17} lines={1} mark={mark} />
        ))
      )}
    </CardFrame>
  );
});

const useStyles = makeStyles((colors) => ({
  pressed: { opacity: 0.7 },
  // the folded successes: a 36 pt outlined row, 10 pt corners
  fold: {
    height: 36,
    flexDirection: "row",
    alignItems: "center",
    gap: 8,
    paddingHorizontal: 12,
    borderRadius: 10,
    borderWidth: 1,
    borderColor: colors.hairline,
  },
  foldText: { fontFamily: ui(400), color: colors.textMuted, fontSize: 13, lineHeight: 18 },
  foldMid: { flex: 1 },
  foldShow: { fontFamily: ui(600), color: colors.accent, fontSize: 13 },
  card: { borderRadius: 12, borderWidth: 1, overflow: "hidden", paddingVertical: 10, paddingHorizontal: 12, gap: 5 },
  head: { flexDirection: "row", alignItems: "flex-start", gap: 8 },
  headStacked: { flexWrap: "wrap", rowGap: 2 },
  commandWhole: { flexBasis: "100%" },
  headRow: { flexDirection: "row", alignItems: "center", gap: 8 },
  headPress: { flex: 1, minWidth: 0 },
  // Run again / Copy error (Stop / Notify when done): 8 pt apart, 4 pt more above them
  pills: { flexDirection: "row", flexWrap: "wrap", gap: 8, paddingTop: 4 },
  // the running card's mark and clock: the 11 pt ring, 6 pt before the clock
  runMeta: { flexDirection: "row", alignItems: "center", gap: 6, minHeight: 18 },
  runMark: { width: 11, height: 11, borderRadius: 5.5, borderWidth: 1.6, borderColor: colors.accent, borderRightColor: "transparent", transform: [{ rotate: "45deg" }] },
  command: { flex: 1, minWidth: 0, fontFamily: mono, color: colors.textBright, fontSize: 13, lineHeight: 18 },
  // a command run by a path: the path keeps its end, the arguments shrink first (to nothing)
  commandRow: { flex: 1, minWidth: 0, flexDirection: "row" },
  commandPath: { flex: 0, flexShrink: 1 },
  commandRest: { flex: 0, flexShrink: 1000 },
  status: { fontFamily: monoMedium, fontSize: 11, lineHeight: 18, fontVariant: ["tabular-nums"] },
  // output lines: JetBrains Mono 12/17 in the text colour
  output: { fontFamily: mono, color: colors.text, fontSize: 12 },
  // the Pane board's log lines: source, then level · message · time
  logSource: { fontFamily: ui(400), color: colors.fg, fontSize: 11 },
  logRow: { flexDirection: "row", alignItems: "baseline", gap: 8 },
  logLevel: { width: 38, fontFamily: ui(600), fontSize: 11 },
  logMessage: { flex: 1, minWidth: 0 },
  logMessageText: { fontFamily: mono, color: colors.text, fontSize: 12 },
  logTime: { fontFamily: mono, color: colors.fg, fontSize: 12 },
}));
