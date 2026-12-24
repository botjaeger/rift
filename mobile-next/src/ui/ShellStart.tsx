import { useEffect, useState, type ReactNode } from "react";
import { Text, View } from "react-native";
import { keptZoom, onKeptZoom } from "@/paneView";
import type { PaneFailed } from "@/protocol/types";
import type { ShellLine } from "@/shellStart";
import { LINE_RATIO } from "@/terminal";
import { Button } from "./Button";
import { spokenLabel } from "./format";
import { WorkingRing } from "./StatusMark";
import { DOCKED_FONT_SCALE, font, makeStyles, monoSemibold, tint, useColors } from "./theme";

/** Shell output's text at zoom 1, as the core draws it (rift-mobile `WRAP_FONT`). */
const SIZE = 11;
const LINE = SIZE * LINE_RATIO;

/**
 * Text on the terminal's ground, at the terminal's own zoom, as large as a docked line may get.
 * `drawn`: a line that stands for the terminal's own (the prompt) follows the zoom alone, as the
 * output over it does, never the system's text size.
 */
function Mono({ children, color, bold, lines, drawn }: { children: ReactNode; color: string; bold?: boolean; lines?: number; drawn?: boolean }) {
  const styles = useStyles();
  const [zoom, setZoom] = useState(keptZoom.value);
  useEffect(() => onKeptZoom(setZoom), []);
  return (
    <Text style={[styles.text, { color, fontSize: SIZE * zoom, lineHeight: LINE * zoom }, bold && styles.bold]} numberOfLines={lines} allowFontScaling={!drawn} maxFontSizeMultiplier={DOCKED_FONT_SCALE}>
      {children}
    </Text>
  );
}

/** A command that did not run yet, as a block: its header, and under it what happens to it. */
function WaitingBlock({ command, state, note }: { command: string; state: string; note: string }) {
  const { terminal } = useColors();
  const styles = useStyles();
  return (
    <View accessible accessibilityLabel={spokenLabel(command, state, note)}>
      <View style={styles.head}>
        <View style={styles.command}>
          <Mono color={terminal.ink} lines={2}>
            <Text style={[styles.text, { color: terminal.dim }]}>{"· "}</Text>
            {command}
          </Mono>
        </View>
        <Mono color={terminal.dim}>{state}</Mono>
      </View>
      <View style={styles.free}>
        <Mono color={terminal.dim}>{note}</Mono>
      </View>
    </View>
  );
}

/**
 * The line under the terminal's output while the pane is a shell: "Starting zsh…" until its first
 * prompt (after 5 s with the seconds and why it can take long, over it a command that waits), then
 * the prompt itself. While a command runs the prompt keeps its place, empty: the output never moves.
 */
export function ShellStartLine({ line }: { line: ShellLine }) {
  const { terminal } = useColors();
  const styles = useStyles();
  if (line.kind === "prompt")
    return (
      <View
        style={[styles.line, !line.shown && styles.hidden]}
        accessible={line.shown}
        accessibilityLabel="Ready"
        accessibilityLiveRegion="polite"
        accessibilityElementsHidden={!line.shown}
        importantForAccessibility={line.shown ? "yes" : "no-hide-descendants"}
      >
        <View style={styles.prompt}>
          <Mono color={terminal.ansi[4]!} lines={1} drawn>
            {line.folder ? `${line.folder} ` : ""}
            <Text style={[styles.text, { color: terminal.ansi[2] }]} allowFontScaling={false}>{line.branch ? `${line.branch} ❯ ` : "❯ "}</Text>
            <Text style={[styles.text, { backgroundColor: terminal.cursor }]} allowFontScaling={false}> </Text>
          </Mono>
        </View>
      </View>
    );
  return (
    <View style={styles.ground}>
      {line.waits ? (
        <WaitingBlock command={line.waits} state="waits" note="Runs when the shell is ready." />
      ) : line.slow ? (
        <View style={styles.free}>
          <Mono color={terminal.dim}>The startup files of your shell take long. You can send a command now. It runs when the shell is ready.</Mono>
        </View>
      ) : null}
      {/* the seconds are not read out each time they change */}
      <View style={[styles.line, styles.starting]} accessible accessibilityLabel={line.label} accessibilityLiveRegion="polite">
        <WorkingRing size={14} color={terminal.dim} />
        <Mono color={terminal.dim}>{line.text}</Mono>
      </View>
    </View>
  );
}

/** In the pane's place when its shell ended before its first prompt: why, and what to do. */
export function ShellFailed({
  failed,
  onTry,
  close,
  busy,
  bottom,
}: {
  failed: PaneFailed;
  /** Undefined: this phone may not open a tab here. */
  onTry?: () => void;
  close: { label: string; onPress: () => void };
  busy: boolean;
  bottom: number;
}) {
  const { terminal } = useColors();
  const styles = useStyles();
  return (
    <>
      <View style={styles.failed}>
        <View accessibilityLiveRegion="polite">
          {failed.queued ? <WaitingBlock command={failed.queued} state="did not run" note={onTry ? "Try again puts it in the message box." : "Its shell ended."} /> : null}
          <View style={styles.free}>
            <Mono color={terminal.ansi[1]!} bold>{`${failed.shell} did not start.`}</Mono>
            <Mono color={terminal.dim}>
              {`It ended ${failed.exit === null ? "" : `with code ${failed.exit} `}before the first prompt${failed.lines.length > 0 ? ":" : "."}`}
            </Mono>
            {failed.lines.map((text, i) => (
              <Mono key={i} color={terminal.ink}>
                {text}
              </Mono>
            ))}
          </View>
        </View>
      </View>
      <View style={[styles.actions, { paddingBottom: bottom + 8 }]}>
        {onTry ? <Button label="Try again" variant="primary" numberOfLines={1} maxFontSizeMultiplier={DOCKED_FONT_SCALE} busy={busy} onPress={onTry} style={styles.action} /> : null}
        <Button label={close.label} numberOfLines={1} maxFontSizeMultiplier={DOCKED_FONT_SCALE} onPress={close.onPress} style={styles.action} />
      </View>
    </>
  );
}

const useStyles = makeStyles((colors) => ({
  text: { fontFamily: font.mono.fontFamily },
  bold: { fontFamily: monoSemibold },
  ground: { backgroundColor: colors.terminal.ground },
  line: { paddingTop: 8, paddingHorizontal: 14, paddingBottom: 8, backgroundColor: colors.terminal.ground },
  prompt: { flexDirection: "row" },
  hidden: { opacity: 0 },
  starting: { flexDirection: "row", alignItems: "center", gap: 8 },
  free: { paddingHorizontal: 14 },
  // a block's header: the ink at 11 % over the terminal's ground, as the terminal draws it
  head: { flexDirection: "row", alignItems: "flex-start", gap: 10, paddingVertical: 4, paddingHorizontal: 14, backgroundColor: tint(colors.terminal.ink, 0x1c) },
  command: { flex: 1, minWidth: 0 },
  // over the ground's end, as short output sits
  failed: { flex: 1, minHeight: 0, justifyContent: "flex-end", paddingVertical: 8, overflow: "hidden", backgroundColor: colors.terminal.ground },
  actions: { flexDirection: "row", gap: 8, paddingTop: 8, paddingHorizontal: 12, backgroundColor: colors.bg },
  action: { flex: 1 },
}));
