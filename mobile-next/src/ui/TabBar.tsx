import { spokenLabel } from "./format";
import { useMemo, type ReactNode } from "react";
import { Pressable, Text, View } from "react-native";
import { Directions, GestureDetector, useCompetingGestures, useFlingGesture } from "react-native-gesture-handler";
import { tabEdge } from "@/haptics";
import type { ChipItem } from "@/promptChips";
import { BRANCH_MIN, chipWords, NOTE_SHARE } from "@/topBar";
import { Icon, type IconName } from "./Icon";
import { needYou } from "./needYou";
import { ProgramMark } from "./ProgramMark";
import { BOX, IconButton } from "./Screen";
import { CONTROL_FONT_SCALE, font, radius, TOUCH, makeStyles, useColors } from "./theme";

interface PillProps {
  title: string;
  /** The program in the tab's pane, for its mark (Claude Code's logo, the shell's prompt, a window). */
  program: string | null;
  agent: boolean;
  /** "1/2" for a tab of several panes, none for one. */
  pane: string | null;
  /** What a screen reader says after the name: "Working · tab 1 of 3 · 2 panes" (now.ts `switcherLine`). */
  line: string;
  /** Goes to the next (1) or previous (-1) tab; false: there is none on that side (no wrap). */
  onStep: (dir: 1 | -1) => boolean;
  hasPrev: boolean;
  hasNext: boolean;
  /** A tap: the tab list. */
  onOpen: () => void;
  /** A hold: the tab's panes; absent for a tab of one pane. */
  onPanes?: () => void;
  /** The tab list is open over the pane: the switcher's ⌄ points up. */
  open?: boolean;
}

/**
 * The tab switcher in row 1: solid accent, the program's mark on a tile of the page's ground, the
 * tab's name, "1/2" for a tab of panes, ⌄. A tap opens the tab list, a sideways swipe goes to the
 * next or previous tab (past either end only a light haptic: no wrap), a hold the tab's panes. A
 * screen reader gets Next tab / Previous tab as actions too, and hears the tab's state.
 */
export function TabPill({ title, program, agent, pane, line, onStep, hasPrev, hasNext, onOpen, onPanes, open = false }: PillProps) {
  const colors = useColors();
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
        // the line says where the tab is ("tab 3 of 7"): said once, its parts apart
        accessibilityLabel={spokenLabel(`Tab ${title}`, ...line.split(" · "))}
        accessibilityHint="Opens the tab list; swipe for the next tab"
        accessibilityState={{ expanded: open }}
        accessibilityActions={actions}
        onAccessibilityAction={(e) => {
          const name = e.nativeEvent.actionName;
          if (name === "next") onStep(1);
          else if (name === "previous") onStep(-1);
          else if (name === "panes") onPanes?.();
        }}
        onPress={onOpen}
        onLongPress={onPanes}
        hitSlop={{ top: 4, bottom: 4 }}
        style={({ pressed }) => [styles.pill, pressed && styles.pressed]}
      >
        <View style={styles.tile}>
          <ProgramMark program={program} agent={agent} size={16} />
        </View>
        <Text style={styles.pillName} numberOfLines={1} ellipsizeMode="middle" maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
          {title}
        </Text>
        {pane ? (
          <Text style={styles.pillPane} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            {pane}
          </Text>
        ) : null}
        <Icon name={open ? "chevronUp" : "chevronDown"} size={14} color={colors.onAccent} />
      </Pressable>
    </GestureDetector>
  );
}

/**
 * Row 2's chips: the folder (its icon), the branch, the changes (+N −N), then the pane's others that
 * fit (topBar.ts `rowTwoFit`), each a tap from its menu (`onOpen`); "+N" for those with no room
 * (`more`, This pane lists them all). A chip with
 * no menu only shows. A long branch gives way (cut at its end) before the others move.
 */
export function TopChips({ chips, more, onOpen, onMore }: { chips: readonly ChipItem[]; more: number; onOpen: (c: ChipItem) => void; onMore: () => void }) {
  const colors = useColors();
  const styles = useStyles();
  if (chips.length === 0 && more === 0) return null;
  return (
    <View style={styles.chips}>
      {chips.map((c) => {
        const words = chipWords(c);
        const text = (t: (typeof words)[number], i: number) => (
          <Text key={i} style={[styles.chipText, { color: colors[t.color] }]} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            {t.text}
          </Text>
        );
        return (
          <Pressable
            key={c.id}
            accessibilityRole={c.opens ? "button" : "text"}
            accessibilityLabel={c.spoken}
            disabled={!c.opens}
            onPress={() => onOpen(c)}
            style={({ pressed }) => [styles.chip, c.id === "git_branch" && styles.shrinks, pressed && styles.pressed]}
          >
            <View style={[styles.chipFill, words.length === 0 && styles.roundFill]}>
              {c.id === "git_diff" ? null : <Icon name={c.icon} size={words.length === 0 ? 16 : 14} color={colors.accent} />}
              {c.id === "git_diff" ? (
                words.map(text)
              ) : words.length > 0 ? (
                <Text style={[styles.chipText, styles.shrink]} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
                  {words.map((t, i) => (
                    <Text key={i} style={{ color: colors[t.color] }} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
                      {i > 0 ? " " : ""}
                      {t.text}
                    </Text>
                  ))}
                </Text>
              ) : null}
            </View>
          </Pressable>
        );
      })}
      {more > 0 ? (
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={`${more} more ${more === 1 ? "chip" : "chips"}`}
          accessibilityHint="Opens This pane"
          onPress={onMore}
          style={({ pressed }) => [styles.chip, pressed && styles.pressed]}
        >
          <View style={styles.chipFill}>
            <Text style={styles.chipText} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>{`+${more}`}</Text>
          </View>
        </Pressable>
      ) : null}
    </View>
  );
}

/** One of row 1's buttons (‹, search, ⋯): 36 pt in a 44 pt place; open, its icon in the accent. */
function Round({ icon, label, hint, onPress, expanded, badge }: { icon: IconName; label: string; hint?: string; onPress: () => void; expanded?: boolean; badge?: number }) {
  const colors = useColors();
  const styles = useStyles();
  return (
    <View style={styles.round}>
      <IconButton filled icon={icon} label={label} hint={hint} onPress={onPress} expanded={expanded} badge={badge} color={expanded ? colors.accent : undefined} />
    </View>
  );
}

/**
 * The pane's header. Row 1, always: ‹ Home (the count of tabs that need you over its corner), the
 * tab switcher (`pill`), search, ⋯ (the pane's menu). Row 2: the chips (`chips`; none while
 * something is typed in, topBar.ts `rowTwoShown`); while the computer is not connected, what is
 * wrong and Try again in their place. The computer is named only then. On its side (`compact`): one
 * 28 pt line instead.
 */
export function PaneHeader({
  conn,
  refused,
  connecting,
  need,
  onBack,
  onTabs,
  onRetry,
  onRefused,
  onSearch,
  searching,
  onMore,
  moreExpanded,
  note = null,
  noteMin = 0,
  pill,
  chips,
  compact,
  compactBare = false,
}: {
  /** connLabel.ts `computerLine`: connected, or what row 2 says instead. */
  conn: { live: boolean; label: string };
  /** The computer refused this phone (Pair again, another key, another version): trying again changes nothing. */
  refused: boolean;
  /** An attempt is out now. */
  connecting: boolean;
  /** Tabs that need you, on every paired computer. */
  need: number;
  onBack: () => void;
  /** The tab list (on its side, where there is no switcher). */
  onTabs: () => void;
  /** Not connected: try to reach the computer again now. */
  onRetry: () => void;
  /** Refused: the Connection page, which says why and pairs again. */
  onRefused: () => void;
  /** Find: opens its bar in the command line's place, or closes it while it is open. */
  onSearch: () => void;
  searching: boolean;
  /** The pane's ⋯ menu. */
  onMore: () => void;
  moreExpanded: boolean;
  /** In the caution colour (the desktop in use: its pane shown at its own width), or none. */
  note?: string | null;
  /** What row 2 keeps for the note (topBar.ts noteWidth); it takes the room the chips leave as well. */
  noteMin?: number;
  /** Row 1's tab switcher (none while no tab is known). */
  pill: ReactNode;
  /** Row 2's chips; null: the row goes (but for `conn` not live, and the note). */
  chips: ReactNode;
  /** On its side: one 28 pt line, the tab's title and the bare Search and ⋯. */
  compact?: string;
  /** On its side with the keyboard up: the line without Search and ⋯. */
  compactBare?: boolean;
}) {
  const colors = useColors();
  const styles = useStyles();
  const fix = refused ? onRefused : onRetry;
  const fixHint = refused ? "Shows why it refused this phone and how to connect again." : "Your programs keep running there. Tries to connect again now.";
  if (compact !== undefined)
    return (
      <View style={styles.compact}>
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={conn.live ? `Tab ${compact}` : conn.label}
          accessibilityHint={conn.live ? "Opens the tab list" : fixHint}
          onPress={conn.live ? onTabs : fix}
          hitSlop={8}
          style={({ pressed }) => [styles.compactName, pressed && styles.pressed]}
        >
          <Text style={[styles.compactText, !conn.live && { color: refused ? colors.error : colors.textBright }]} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            {conn.live ? compact : conn.label}
          </Text>
        </Pressable>
        {note ? (
          <Text style={styles.note} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            {note}
          </Text>
        ) : null}
        {compactBare ? null : (
          <>
            <Pressable accessibilityRole="button" accessibilityLabel="Find" accessibilityState={{ expanded: searching }} onPress={onSearch} hitSlop={8} style={({ pressed }) => [styles.compactIcon, pressed && styles.pressed]}>
              <Icon name="search" size={16} color={searching ? colors.accent : colors.textMuted} />
            </Pressable>
            <Pressable
              accessibilityRole="button"
              accessibilityLabel="More"
              accessibilityHint={MORE_HINT}
              accessibilityState={{ expanded: moreExpanded }}
              onPress={onMore}
              hitSlop={8}
              style={({ pressed }) => [styles.compactIcon, pressed && styles.pressed]}
            >
              <Icon name="more" size={16} color={moreExpanded ? colors.accent : colors.textMuted} />
            </Pressable>
          </>
        )}
      </View>
    );
  return (
    <View style={styles.top}>
      <View style={styles.row}>
        <Round icon="back" label={need > 0 ? `Back to Home, ${needYou(need)}` : "Back to Home"} onPress={onBack} badge={need} />
        <View style={styles.middle}>{pill}</View>
        <Round icon="search" label="Find" onPress={onSearch} expanded={searching} />
        <Round icon="more" label="More" hint={MORE_HINT} onPress={onMore} expanded={moreExpanded} />
      </View>
      {!conn.live ? (
        <View style={[styles.row, styles.away]}>
          <Text style={[styles.awayText, refused && { color: colors.error }]} accessibilityLiveRegion="polite" numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            {conn.label}
          </Text>
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={refused ? "Connection" : connecting ? "Connecting…" : "Try again"}
            accessibilityHint={fixHint}
            accessibilityState={{ disabled: connecting && !refused }}
            disabled={connecting && !refused}
            onPress={fix}
            style={({ pressed }) => [styles.fix, pressed && styles.pressed]}
          >
            <Text style={styles.fixText} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
              {refused ? "Connection" : connecting ? "Connecting…" : "Try again"}
            </Text>
          </Pressable>
        </View>
      ) : chips ? (
        <View style={styles.row} accessibilityRole="toolbar" accessibilityLabel="Folder and branch">
          {chips}
          {note ? (
            // the desktop's window is in use: the pane shows at its width (why it looks zoomed out)
            <Text style={[styles.note, styles.rowNote, { minWidth: noteMin }]} accessibilityLiveRegion="polite" numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
              {note}
            </Text>
          ) : null}
        </View>
      ) : null}
    </View>
  );
}

const MORE_HINT = "New tab, split, close, find, text size, settings";
/** A row of the header: its buttons' 44 pt touch. */
export const HEADER_ROW = TOUCH;

// The bar on the page's ground, 4 pt under it; its rows 44 pt, 6 in (a control's fill is 36 pt, so it
// starts 10 from the edge), every fill with a control's corners
const useStyles = makeStyles((colors) => ({
  top: { paddingBottom: 4, backgroundColor: colors.bg },
  row: { flexDirection: "row", alignItems: "center", height: HEADER_ROW, paddingHorizontal: 6 },
  middle: { flex: 1, minWidth: 0, flexDirection: "row", marginHorizontal: 4 },
  round: { width: TOUCH, height: TOUCH, alignItems: "center", justifyContent: "center" },
  // the switcher: solid accent, as wide as its name, never under 88 pt
  pill: {
    flexShrink: 1,
    minWidth: 88,
    height: BOX,
    flexDirection: "row",
    alignItems: "center",
    gap: 6,
    paddingLeft: 4,
    paddingRight: 10,
    borderRadius: radius.control,
    backgroundColor: colors.accent,
  },
  tile: { width: 28, height: 28, borderRadius: radius.inner, backgroundColor: colors.bg, alignItems: "center", justifyContent: "center" },
  pillName: { ...font.monoStrong, flexShrink: 1, color: colors.onAccent },
  pillPane: { ...font.mono, flexShrink: 0, color: colors.onAccent },
  chips: { flexDirection: "row", alignItems: "center", flexShrink: 1, minWidth: 0 },
  // 44 pt to the touch round its 36 pt fill, the fills 4 apart
  chip: { flexShrink: 0, height: TOUCH, minWidth: TOUCH, paddingHorizontal: 2, alignItems: "center", justifyContent: "center" },
  // the branch gives way first: cut at its end, never under its icon and a few letters
  shrinks: { flexShrink: 1, minWidth: BRANCH_MIN },
  chipFill: { height: BOX, minWidth: BOX, maxWidth: "100%", flexDirection: "row", alignItems: "center", justifyContent: "center", gap: 6, paddingHorizontal: 10, borderRadius: radius.control, backgroundColor: colors.surface },
  roundFill: { width: BOX, paddingHorizontal: 0 },
  chipText: { ...font.mono, color: colors.textBright },
  shrink: { flexShrink: 1 },
  // a long computer name: at most half of the short line on its side
  note: { ...font.labelSmall, flexShrink: 0, maxWidth: `${NOTE_SHARE * 100}%`, color: colors.warning },
  // gives way before the chips do, down to its `noteMin`
  rowNote: { flexShrink: 1000, maxWidth: "100%", marginLeft: "auto", paddingLeft: 8, paddingRight: 6, textAlign: "right" },
  away: { justifyContent: "space-between", gap: 8, paddingLeft: 20 },
  awayText: { ...font.bodySmall, flexShrink: 1, color: colors.textBright },
  fix: { height: TOUCH, paddingHorizontal: 12, justifyContent: "center", flexShrink: 0 },
  fixText: { ...font.labelSmall, color: colors.accent },
  pressed: { opacity: 0.7 },
  // on its side: a 28 pt line, on the terminal's margin (the root layout keeps it clear of the housing)
  compact: { flexDirection: "row", alignItems: "center", gap: 8, height: 28, paddingHorizontal: 12 },
  compactName: { flex: 1, minWidth: 0, height: 28, justifyContent: "center" },
  compactText: { ...font.mono, color: colors.textMuted },
  compactIcon: { width: 28, height: 28, alignItems: "center", justifyContent: "center" },
}));
