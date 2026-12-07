import { spokenLabel } from "./format";
import { useMemo } from "react";
import { Pressable, Text, View } from "react-native";
import { Directions, GestureDetector, useCompetingGestures, useFlingGesture } from "react-native-gesture-handler";
import { tabEdge } from "@/haptics";
import { Tile } from "./Avatar";
import { CONTROL_FONT_SCALE, mono, ui, makeStyles } from "./theme";

interface Props {
  title: string;
  /** The program in the tab's pane, for its mark (Claude Code's logo, else the prompt's `>_`). */
  program: string | null;
  agent: boolean;
  /** The second line: "Working · 3 of 7 · 2 panes" (now.ts `switcherLine`). */
  line: string;
  /** Said after the line in the warning colour (the desktop in use, its pane shown at its own width), or none. */
  note?: string | null;
  /** Goes to the next (1) or previous (-1) tab; false: there is none on that side (no wrap). */
  onStep: (dir: 1 | -1) => boolean;
  hasPrev: boolean;
  hasNext: boolean;
  /** A tap: All tabs. */
  onOpen: () => void;
  /** A hold: the tab's panes; absent for a tab of one pane. */
  onPanes?: () => void;
}

/**
 * The tab switcher, the dock's top bar (the UxPane board): the tab's mark, its name and a second
 * line with its state, place and panes, as wide at one tab as at a hundred. A swipe left or right
 * goes to the next or previous tab; past the first or the last only a light haptic says there is
 * none (no wrap). A tap opens All tabs, a hold the tab's panes. A swipe is never the only way: a
 * screen reader gets Next tab / Previous tab as actions, and All tabs lists every tab.
 */
export function TabBar({ title, program, agent, line, note, onStep, hasPrev, hasNext, onOpen, onPanes }: Props) {
  const styles = useStyles();
  // flings only: a tap still taps, a hold still holds
  // configs kept across renders: a pane streaming output re-renders many times a second
  const [toNext, toPrev] = useMemo(() => {
    const go = (dir: 1 | -1) => {
      if (!onStep(dir)) tabEdge();
    };
    return [
      { runOnJS: true, direction: Directions.LEFT, onDeactivate: (e: { canceled: boolean }) => !e.canceled && go(1) },
      { runOnJS: true, direction: Directions.RIGHT, onDeactivate: (e: { canceled: boolean }) => !e.canceled && go(-1) },
    ];
  }, [onStep]);
  const swipe = useCompetingGestures(useFlingGesture(toNext), useFlingGesture(toPrev));
  const actions = [
    ...(hasNext ? [{ name: "next", label: "Next tab" }] : []),
    ...(hasPrev ? [{ name: "previous", label: "Previous tab" }] : []),
    ...(onPanes ? [{ name: "panes", label: "Panes of this tab" }] : []),
  ];
  return (
    <GestureDetector gesture={swipe}>
      <Pressable
        accessibilityRole="button"
        // the line says where the tab is ("3 of 7"): said once, its parts apart
        accessibilityLabel={spokenLabel(`Tab ${title}`, ...line.split(" · "), note)}
        accessibilityHint="Swipe for the next tab, tap for all tabs"
        accessibilityActions={actions}
        onAccessibilityAction={(e) => {
          const name = e.nativeEvent.actionName;
          if (name === "next") onStep(1);
          else if (name === "previous") onStep(-1);
          else if (name === "panes") onPanes?.();
        }}
        onPress={onOpen}
        onLongPress={onPanes}
        style={({ pressed }) => [styles.bar, pressed && styles.pressed]}
      >
        <Tile agent={agent} program={program} size={24} radius={6} promptSize={11} logoSize={16} />
        <View style={styles.words}>
          <Text style={styles.title} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            {title}
          </Text>
          <Text style={styles.line} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            {line}
            {note ? <Text style={styles.note} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>{` · ${note}`}</Text> : null}
          </Text>
        </View>
        <Text style={styles.peek} maxFontSizeMultiplier={CONTROL_FONT_SCALE} accessibilityElementsHidden importantForAccessibility="no">
          ‹ ›
        </Text>
        {/* the bone underline of the tab you are on (`.sw::after`) */}
        <View style={styles.underline} />
      </Pressable>
    </GestureDetector>
  );
}

// `.tb .sw`: 52 pt, radius 14, 10 pt in and between, the surface with its line
const useStyles = makeStyles((colors) => ({
  bar: {
    flex: 1,
    minWidth: 0,
    height: 52,
    flexDirection: "row",
    alignItems: "center",
    gap: 10,
    paddingHorizontal: 10,
    borderRadius: 14,
    borderWidth: 1,
    borderColor: colors.hairline,
    backgroundColor: colors.surface,
  },
  words: { flex: 1, minWidth: 0, gap: 1 },
  title: { fontFamily: ui(600), color: colors.text, fontSize: 15, lineHeight: 19 },
  line: { fontFamily: ui(400), color: colors.textMuted, fontSize: 12, lineHeight: 15 },
  note: { color: colors.warning },
  peek: { fontFamily: mono, color: colors.textMuted, fontSize: 10 },
  underline: { position: "absolute", left: 46, width: 26, bottom: -1, height: 2, borderRadius: 1, backgroundColor: colors.bone },
  pressed: { opacity: 0.7 },
}));
