import { spokenLabel } from "./format";
import { useMemo, type ReactNode } from "react";
import { Pressable, Text, View } from "react-native";
import { Directions, GestureDetector, useCompetingGestures, useFlingGesture } from "react-native-gesture-handler";
import { tabEdge } from "@/haptics";
import { programMark } from "@/paneView";
import type { ChipItem } from "@/promptChips";
import { chipWords } from "@/topBar";
import { AgentLogo } from "./AgentLogo";
import { Icon, type IconName } from "./Icon";
import { needYou } from "./needYou";
import { WaitCursor } from "./StatusMark";
import type { ColorName } from "./palette";
import { CONTROL_FONT_SCALE, monoBold, monoSemibold, mono, ui, makeStyles, useColors } from "./theme";

interface PillProps {
  title: string;
  /** The program in the tab's pane, for its mark (Claude Code's logo, else the prompt's `›`). */
  program: string | null;
  agent: boolean;
  /** The tab's state: working (the waiting cursor), needs you (amber), failed (red), none idle. */
  state: "needs" | "working" | "failed" | null;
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
  /** The tab list is open over the pane: the pill's ⌄ points up. */
  open?: boolean;
  /** Its whole name fits (topBar.ts rowTwoFit): it never gives way to the chips. */
  fixed?: boolean;
}

/**
 * The tab pill at the start of the top bar's second row (Top bar · Pane): solid accent, the tab's
 * mark in a dark disc, its name, "1/2" for a tab of panes, its state, ⌄. A tap opens the tab list,
 * a sideways swipe goes to the next or previous tab (past either end only a light haptic: no
 * wrap), a hold the tab's panes. A screen reader gets Next tab / Previous tab as actions too.
 */
export function TabPill({ title, program, agent, state, pane, line, onStep, hasPrev, hasNext, onOpen, onPanes, open = false, fixed = false }: PillProps) {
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
  const logo = programMark(program).logo ?? (agent ? "claude" : null);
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
        hitSlop={{ top: 6, bottom: 6 }}
        style={({ pressed }) => [styles.pill, fixed && styles.pillFixed, pressed && styles.pressed]}
      >
        <View style={styles.disc}>
          {logo ? (
            <AgentLogo logo={logo} size={16} />
          ) : (
            <Text style={styles.discMark} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
              ›
            </Text>
          )}
        </View>
        <Text style={styles.pillName} numberOfLines={1} ellipsizeMode="middle" maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
          {title}
        </Text>
        {pane ? (
          <Text style={styles.pillPane} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            {pane}
          </Text>
        ) : null}
        {state === "working" ? (
          <WaitCursor size={11} color={colors.onAccent} maxScale={CONTROL_FONT_SCALE} />
        ) : state ? (
          <View style={[styles.stateDot, { backgroundColor: colors[state === "needs" ? "warning" : "error"] }]} />
        ) : null}
        <Icon name={open ? "chevronUp" : "chevronDown"} size={13} color={colors.onAccent} weight="semibold" />
      </Pressable>
    </GestureDetector>
  );
}

/**
 * The chips at the end of the top bar's second row (Top bar · Pane): the folder (its icon), the
 * branch, the changes (+N −N), each a tap from its menu (`onOpen`); then a round "+N" for the
 * pane's other chips (`more`, This pane lists them all). A chip with no menu only shows. A long
 * branch gives way (cut at its end) before the pill or the other chips move.
 */
export function TopChips({ chips, more, onOpen, onMore }: { chips: readonly ChipItem[]; more: number; onOpen: (c: ChipItem) => void; onMore: () => void }) {
  const colors = useColors();
  const styles = useStyles();
  if (chips.length === 0 && more === 0) return null;
  return (
    <View style={styles.chips}>
      {chips.map((c) => {
        const words = chipWords(c);
        return (
          <Pressable
            key={c.id}
            accessibilityRole={c.opens ? "button" : "text"}
            accessibilityLabel={c.spoken}
            disabled={!c.opens}
            onPress={() => onOpen(c)}
            hitSlop={{ top: 6, bottom: 6, left: 2, right: 2 }}
            style={({ pressed }) => [words.length === 0 ? styles.roundChip : styles.chip, c.id === "git_branch" && styles.shrinks, pressed && styles.pressed]}
          >
            {c.id === "git_diff" ? null : <Icon name={c.icon} size={13} color={colors.accent} />}
            {words.length > 0 ? (
              <Text style={styles.chipText} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
                {words.map((t, i) => (
                  <Text key={i} style={{ color: colors[t.color] }} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
                    {i > 0 ? " " : ""}
                    {t.text}
                  </Text>
                ))}
              </Text>
            ) : null}
          </Pressable>
        );
      })}
      {more > 0 ? (
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={`${more} more ${more === 1 ? "chip" : "chips"}`}
          accessibilityHint="Opens This pane"
          onPress={onMore}
          hitSlop={{ top: 6, bottom: 6, left: 2, right: 2 }}
          style={({ pressed }) => [styles.roundChip, pressed && styles.pressed]}
        >
          <Text style={styles.moreText} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>{`+${more}`}</Text>
        </Pressable>
      ) : null}
    </View>
  );
}

/** One of row 1's 32 pt round buttons (‹, search, ⋯), 44 to the touch. */
function Round({
  icon,
  label,
  hint,
  onPress,
  expanded,
  badge,
}: {
  icon: IconName;
  label: string;
  hint?: string;
  onPress: () => void;
  expanded?: boolean;
  /** A count over its corner in amber (the tabs that need you). */
  badge?: number;
}) {
  const colors = useColors();
  const styles = useStyles();
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={label}
      accessibilityHint={hint}
      accessibilityState={expanded === undefined ? undefined : { expanded }}
      onPress={onPress}
      hitSlop={6}
      style={({ pressed }) => [styles.round, expanded && styles.roundOn, pressed && styles.pressed]}
    >
      <Icon name={icon} size={15} color={expanded ? colors.accent : colors.textBright} />
      {badge ? (
        <View style={styles.badge} importantForAccessibility="no" accessibilityElementsHidden>
          <Text style={styles.badgeText} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            {badge > 99 ? "99+" : badge}
          </Text>
        </View>
      ) : null}
    </Pressable>
  );
}

/**
 * The pane's top bar (Top bar · Pane, Offline, Key panel). Row 1, while nothing is typed in
 * (`rowOne`, topBar.ts `rowOneShown`): ‹ Home (the count of tabs that need you over its corner),
 * the computer with its status dot and ⌄ (a tap: Computers), search, ⋯ (the pane's menu); while it
 * is not connected the computer reads amber, "MacBook Pro · Reconnecting…" with the waiting cursor, and
 * search goes. Row 2, always, in the same place: the tab pill (`pill`), the chips at the end
 * (`chips`). On its side (`compact`, the PaneLandscape board): one 28 pt line instead.
 */
export function PaneHeader({
  host,
  hostDot,
  conn,
  need,
  onBack,
  onHost,
  onRetry,
  onRefused,
  onSearch,
  searching,
  onMore,
  moreExpanded,
  note = null,
  rowOne,
  pill,
  chips,
  compact,
  compactBare = false,
}: {
  host: string;
  /** The computer's status colour (hostDot). */
  hostDot: ColorName;
  /** connLabel.ts `computerLine`: connected, or what row 1 says instead (`state`: the words after the name). */
  conn: { live: boolean; label: string; trying: boolean; state: string | null };
  /** Tabs that need you, on every paired computer. */
  need: number;
  onBack: () => void;
  /** Computers: another computer, or this one's connection. */
  onHost: () => void;
  /** Not connected: try to reach the computer again now. */
  onRetry: () => void;
  /** Refused (hostDot red: Pair again, another key, another version): the Connection page, which says why. */
  onRefused?: () => void;
  /** Find: opens its bar in the command line's place, or closes it while it is open. */
  onSearch: () => void;
  searching: boolean;
  /** The pane's ⋯ menu. */
  onMore: () => void;
  moreExpanded: boolean;
  /** After the computer, in amber (the desktop in use: its pane shown at its own width), or none. */
  note?: string | null;
  /** Row 1 shows (nothing typed in). */
  rowOne: boolean;
  /** Row 2's tab pill (none while no tab is known). */
  pill: ReactNode;
  /** Row 2's chips. */
  chips: ReactNode;
  /** On its side (the PaneLandscape board): one 28 pt line, "MacBook Pro · vim export.rs" and the bare Search and ⋯; the tab's title. */
  compact?: string;
  /** On its side with the keyboard up (the PaneLandscapeKb board): the line without Search and ⋯. */
  compactBare?: boolean;
}) {
  const colors = useColors();
  const styles = useStyles();
  // a refusal (Pair again, another key, another version: hostDot's red) reads red, as Home and
  // Computers say it; trying again changes nothing, so the tap opens the Connection page instead
  const refused = !conn.live && hostDot === "error";
  if (compact !== undefined)
    return (
      <View style={styles.compact}>
        <Pressable accessibilityRole="button" accessibilityLabel={`${host}, switch computer`} onPress={onHost} hitSlop={8} style={({ pressed }) => [styles.compactHost, pressed && styles.pressed]}>
          <View style={[styles.compactDot, { backgroundColor: colors[hostDot] }]} />
          <Text style={styles.compactText} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            {compact ? `${host} · ${compact}` : host}
          </Text>
        </Pressable>
        {note ? (
          <Text style={styles.compactNote} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            {note}
          </Text>
        ) : null}
        {compactBare ? null : (
        <>
        <Pressable accessibilityRole="button" accessibilityLabel="Find" accessibilityState={{ expanded: searching }} onPress={onSearch} hitSlop={8} style={({ pressed }) => [styles.compactIcon, pressed && styles.pressed]}>
          <Icon name="search" size={14} color={searching ? colors.accent : colors.textMuted} />
        </Pressable>
        <Pressable
          accessibilityRole="button"
          accessibilityLabel="More"
          accessibilityHint="New tab, split, close, find, text size, settings"
          accessibilityState={{ expanded: moreExpanded }}
          onPress={onMore}
          hitSlop={8}
          style={({ pressed }) => [styles.compactIcon, pressed && styles.pressed]}
        >
          <Icon name="more" size={14} color={colors.textMuted} />
        </Pressable>
        </>
        )}
      </View>
    );
  return (
    <View style={styles.top}>
      {rowOne ? (
        <View style={styles.row}>
          <View style={styles.lead}>
            <Round icon="back" label={need > 0 ? `Back to Home, ${needYou(need)}` : "Back to Home"} onPress={onBack} badge={need} />
            {conn.live ? (
              <Pressable
                accessibilityRole="button"
                accessibilityLabel={`${host}, switch computer`}
                onPress={onHost}
                hitSlop={6}
                style={({ pressed }) => [styles.host, pressed && styles.pressed]}
              >
                <View style={[styles.hostDot, { backgroundColor: colors[hostDot] }]} />
                <Text style={styles.hostName} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
                  {host}
                </Text>
                <Icon name="chevronDown" size={13} color={colors.textMuted} />
              </Pressable>
            ) : null}
            {conn.live && note ? (
              // the desktop's window is in use: the pane shows at its width (why it looks zoomed out)
              <View style={styles.note} accessibilityRole="text" accessibilityLiveRegion="polite">
                <Text style={styles.noteText} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
                  {note}
                </Text>
              </View>
            ) : null}
            {conn.live ? null : (
              // not connected (Top bar · Offline): the name and what goes on, amber on its tint, the wait
              // cursor while the phone tries; a tap tries again now (the pane has no reconnect card).
              // Refused: red on its tint, and a tap opens the Connection page (`onRefused`: why, and Pair again)
              <Pressable
                accessibilityRole="button"
                accessibilityLabel={conn.label}
                accessibilityHint={refused ? "Shows why it refused this phone and how to connect again." : "Your programs keep running there. Tries to connect again now."}
                accessibilityLiveRegion="polite"
                onPress={refused ? (onRefused ?? onRetry) : onRetry}
                hitSlop={6}
                style={({ pressed }) => [styles.hostWait, refused && styles.hostRefused, pressed && styles.pressed]}
              >
                {conn.trying ? <WaitCursor size={11} color={colors.warning} maxScale={CONTROL_FONT_SCALE} /> : null}
                {/* the name gives way, cut at its end; why it is not connected stays whole ("Rift quit") */}
                <Text style={[styles.hostWaitName, refused && styles.hostRefusedText]} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
                  {host}
                </Text>
                {conn.state ? (
                  // the dot its own word, so the row's gap spaces it evenly on both sides
                  <>
                    <Text style={[styles.hostWaitText, refused && styles.hostRefusedText]} maxFontSizeMultiplier={CONTROL_FONT_SCALE} importantForAccessibility="no">
                      ·
                    </Text>
                    <Text style={[styles.hostWaitText, refused && styles.hostRefusedText]} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
                      {conn.state}
                    </Text>
                  </>
                ) : null}
              </Pressable>
            )}
          </View>
          <View style={styles.trail}>
            {conn.live ? <Round icon="search" label="Find" onPress={onSearch} expanded={searching} /> : null}
            <Round icon="more" label="More" hint="New tab, split, close, find, text size, settings" onPress={onMore} expanded={moreExpanded} />
          </View>
        </View>
      ) : null}
      {pill || chips ? (
        <View style={styles.row2} accessibilityRole="toolbar" accessibilityLabel="Tab and folder">
          {pill}
          {chips}
        </View>
      ) : null}
    </View>
  );
}

// Top bar (the Stitch renders): the bar on the page's ground, 8 pt under it, its rows 6 apart and
// 10 in; row 1's buttons 32 pt round on the surface; row 2's pill and chips 32 pt high, 4 apart
const useStyles = makeStyles((colors) => ({
  top: { paddingBottom: 8, gap: 6, backgroundColor: colors.chrome },
  row: { flexDirection: "row", alignItems: "center", justifyContent: "space-between", gap: 6, height: 36, paddingHorizontal: 10 },
  lead: { flexDirection: "row", alignItems: "center", gap: 6, flexShrink: 1, minWidth: 0 },
  trail: { flexDirection: "row", alignItems: "center", gap: 4, flexShrink: 0 },
  round: { width: 32, height: 32, borderRadius: 16, backgroundColor: colors.surface, alignItems: "center", justifyContent: "center" },
  roundOn: { backgroundColor: colors.tints.accentBadge },
  badge: {
    position: "absolute",
    top: -5,
    right: -5,
    minWidth: 17,
    height: 17,
    paddingHorizontal: 4,
    borderRadius: 9,
    backgroundColor: colors.warning,
    alignItems: "center",
    justifyContent: "center",
  },
  badgeText: { fontFamily: monoBold, color: colors.onAccent, fontSize: 10.5 },
  host: { flexShrink: 1, minWidth: 0, height: 32, flexDirection: "row", alignItems: "center", gap: 6, paddingHorizontal: 8, borderRadius: 16 },
  hostDot: { width: 8, height: 8, borderRadius: 4 },
  hostName: { flexShrink: 1, fontFamily: ui(500), color: colors.textBright, fontSize: 14 },
  // not connected: amber on its tint, 32 pt, 10 in
  hostWait: { flexShrink: 1, minWidth: 0, height: 32, flexDirection: "row", alignItems: "center", gap: 6, paddingHorizontal: 10, borderRadius: 16, backgroundColor: colors.tints.warningBadge },
  hostWaitName: { flexShrink: 1, fontFamily: ui(600), color: colors.warning, fontSize: 12 },
  hostWaitText: { flexShrink: 0, fontFamily: ui(600), color: colors.warning, fontSize: 12 },
  // the desktop in use: amber on its tint, 24 pt, after the computer; the computer's name gives way first
  note: { flexShrink: 0, height: 24, paddingHorizontal: 8, borderRadius: 12, backgroundColor: colors.tints.warningBadge, justifyContent: "center" },
  noteText: { fontFamily: ui(600), color: colors.warning, fontSize: 11.5 },
  compactNote: { flexShrink: 0, fontFamily: ui(600), color: colors.warning, fontSize: 12 },
  // refused: the same pill in red on its tint (hostDot's red, as Home and Computers draw a refusal)
  hostRefused: { backgroundColor: colors.tints.errorBadge },
  hostRefusedText: { color: colors.error },
  row2: { flexDirection: "row", alignItems: "center", justifyContent: "space-between", gap: 6, height: 32, paddingHorizontal: 10 },
  // the pill: solid accent, 32 pt, 4 in before its disc, 10 after the ⌄; at most 46 % of the row, never under 72 pt.
  // A long branch gives way first: the pill shrinks a quarter as fast as the chips (Yoga weighs shrink by width)
  pill: {
    flexShrink: 0.25,
    minWidth: 72,
    maxWidth: "46%",
    height: 32,
    flexDirection: "row",
    alignItems: "center",
    gap: 6,
    paddingLeft: 4,
    paddingRight: 10,
    borderRadius: 16,
    backgroundColor: colors.accent,
  },
  pillFixed: { flexShrink: 0 },
  disc: { width: 24, height: 24, borderRadius: 12, backgroundColor: colors.onAccent, alignItems: "center", justifyContent: "center" },
  discMark: { fontFamily: monoBold, color: colors.accent, fontSize: 14, lineHeight: 16 },
  pillName: { flexShrink: 1, fontFamily: monoSemibold, color: colors.onAccent, fontSize: 13 },
  pillPane: { fontFamily: mono, color: colors.onAccent, fontSize: 11, opacity: 0.8 },
  stateDot: { width: 8, height: 8, borderRadius: 4, borderWidth: 1.5, borderColor: colors.onAccent },
  chips: { flexDirection: "row", alignItems: "center", gap: 4, flexShrink: 1, minWidth: 0, justifyContent: "flex-end" },
  chip: { flexShrink: 0, height: 32, flexDirection: "row", alignItems: "center", gap: 4, paddingHorizontal: 10, borderRadius: 16, backgroundColor: colors.surface },
  // the branch gives way first: cut at its end, never under its icon and a few letters
  shrinks: { flexShrink: 1, minWidth: 56 },
  roundChip: { flexShrink: 0, width: 32, height: 32, borderRadius: 16, backgroundColor: colors.surface, alignItems: "center", justifyContent: "center" },
  chipText: { flexShrink: 1, fontFamily: mono, color: colors.textBright, fontSize: 12 },
  moreText: { fontFamily: monoSemibold, color: colors.textBright, fontSize: 11.5 },
  pressed: { opacity: 0.7 },
  // on its side: a 28 pt line, 54 pt in (past the sensor housing), muted 12
  compact: { flexDirection: "row", alignItems: "center", gap: 8, height: 28, paddingHorizontal: 54 },
  compactHost: { flex: 1, minWidth: 0, flexDirection: "row", alignItems: "center", gap: 8, height: 28 },
  compactDot: { width: 6, height: 6, borderRadius: 3 },
  compactText: { flexShrink: 1, fontFamily: ui(400), color: colors.textMuted, fontSize: 12 },
  compactIcon: { width: 28, height: 28, alignItems: "center", justifyContent: "center" },
}));
