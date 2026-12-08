import { spokenLabel } from "./format";
import { useMemo, type ReactNode } from "react";
import { Pressable, Text, View } from "react-native";
import { Directions, GestureDetector, useCompetingGestures, useFlingGesture } from "react-native-gesture-handler";
import { tabEdge } from "@/haptics";
import { Tile } from "./Avatar";
import { Icon, type IconName } from "./Icon";
import { needYou } from "./needYou";
import type { ColorName } from "./palette";
import { CONTROL_FONT_SCALE, monoBold, ui, makeStyles, useColors } from "./theme";

interface Props {
  title: string;
  /** The program in the tab's pane, for its mark (Claude Code's logo, else the prompt's `>_`). */
  program: string | null;
  agent: boolean;
  /** The tab's state colour beside its name (needs you, working, failed), or none (idle). */
  dot: ColorName | null;
  /** The second line: "Working · tab 1 of 3 · 2 panes" (now.ts `switcherLine`). */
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
  /** All tabs is open over the pane: the card's ⌄ points up. */
  open?: boolean;
}

/**
 * The tab switcher under the pane's header (the Main board): ‹ the previous tab, the tab's card
 * (its mark, its name with its state dot, a second line with its state and place, ⌄), › the next
 * tab; an arrow with no tab on its side is drawn dim and does nothing (no wrap). A swipe on the card
 * also steps, past either end only a light haptic. A tap opens All tabs, a hold the tab's panes. A
 * screen reader gets Next tab / Previous tab as actions on the card too.
 */
export function TabBar({ title, program, agent, dot, line, note, onStep, hasPrev, hasNext, onOpen, onPanes, open = false }: Props) {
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
  const arrow = (dir: 1 | -1) => {
    const can = dir === 1 ? hasNext : hasPrev;
    return (
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={dir === 1 ? "Next tab" : "Previous tab"}
        accessibilityState={{ disabled: !can }}
        disabled={!can}
        onPress={() => onStep(dir)}
        hitSlop={6}
        style={({ pressed }) => [styles.arrow, pressed && styles.pressed]}
      >
        <Icon name={dir === 1 ? "chevronRight" : "chevronLeft"} size={16} color={can ? colors.textSoft : colors.hairline} />
      </Pressable>
    );
  };
  return (
    <View style={styles.switcher}>
      {arrow(-1)}
      <GestureDetector gesture={swipe}>
        <Pressable
          accessibilityRole="button"
          // the line says where the tab is ("tab 3 of 7"): said once, its parts apart
          accessibilityLabel={spokenLabel(`Tab ${title}`, ...line.split(" · "), note)}
          accessibilityHint="Opens all tabs; swipe for the next tab"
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
          style={({ pressed }) => [styles.card, pressed && styles.pressed]}
        >
          <Tile agent={agent} program={program} size={20} radius={5} promptSize={10} logoSize={16} />
          <View style={styles.words}>
            <View style={styles.titleRow}>
              <Text style={styles.title} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
                {title}
              </Text>
              {dot ? <View style={[styles.dot, { backgroundColor: colors[dot] }]} /> : null}
            </View>
            {line || note ? (
              <Text style={styles.line} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
                {line}
                {note ? <Text style={styles.note} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>{` · ${note}`}</Text> : null}
              </Text>
            ) : null}
          </View>
          <Icon name={open ? "chevronUp" : "chevronDown"} size={13} color={colors.textMuted} />
        </Pressable>
      </GestureDetector>
      {arrow(1)}
    </View>
  );
}

/** One of the header's 40 pt square buttons (`.ib`): the surface with its line, radius 10. */
function Square({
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
      hitSlop={2}
      style={({ pressed }) => [styles.square, pressed && styles.pressed]}
    >
      <Icon name={icon} size={17} color={colors.textSoft} />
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
 * The pane's top (the Main board): a 48 pt row with Back (the count of tabs that need you, on
 * every computer, over its corner), the computer's name with its status dot (a tap: Computers, to
 * switch), Search output and ⋯ (This pane); then the tab switcher (`switcher`, none while no tab is
 * known) and a line under it all.
 */
export function PaneHeader({
  host,
  hostDot,
  need,
  onBack,
  onHost,
  onSearch,
  searching,
  onMore,
  moreExpanded,
  switcher,
  compact,
  compactBare = false,
}: {
  host: string;
  /** The computer's status colour (hostDot). */
  hostDot: ColorName;
  /** Tabs that need you, on every paired computer. */
  need: number;
  onBack: () => void;
  /** Computers: another computer, or this one's connection. */
  onHost: () => void;
  /** Search output: opens the search field, or closes it while it is open. */
  onSearch: () => void;
  searching: boolean;
  /** This pane (the This pane sheet). */
  onMore: () => void;
  moreExpanded: boolean;
  switcher: ReactNode;
  /** On its side (the PaneLandscape board): one 28 pt line, "MacBook Pro · vim export.rs" and the bare Search and ⋯; the tab's title. */
  compact?: string;
  /** On its side with the keyboard up (the PaneLandscapeKb board): the line without Search and ⋯. */
  compactBare?: boolean;
}) {
  const colors = useColors();
  const styles = useStyles();
  if (compact !== undefined)
    return (
      <View style={styles.compact}>
        <Pressable accessibilityRole="button" accessibilityLabel={`${host}, switch computer`} onPress={onHost} hitSlop={8} style={({ pressed }) => [styles.compactHost, pressed && styles.pressed]}>
          <View style={[styles.compactDot, { backgroundColor: colors[hostDot] }]} />
          <Text style={styles.compactText} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            {compact ? `${host} · ${compact}` : host}
          </Text>
        </Pressable>
        {compactBare ? null : (
        <>
        <Pressable accessibilityRole="button" accessibilityLabel={searching ? "Close search" : "Search output"} onPress={onSearch} hitSlop={8} style={({ pressed }) => [styles.compactIcon, pressed && styles.pressed]}>
          <Icon name="search" size={14} color={colors.textMuted} />
        </Pressable>
        <Pressable
          accessibilityRole="button"
          accessibilityLabel="More"
          accessibilityHint="This pane: its folder, settings, split and close"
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
      <View style={styles.row}>
        <Square icon="back" label={need > 0 ? `Back to ${host}, ${needYou(need)}` : `Back to ${host}`} onPress={onBack} badge={need} />
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={`${host}, switch computer`}
          onPress={onHost}
          style={({ pressed }) => [styles.host, pressed && styles.pressed]}
        >
          <View style={[styles.hostDot, { backgroundColor: colors[hostDot] }]} />
          <Text style={styles.hostName} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            {host}
          </Text>
          <Icon name="chevronDown" size={13} color={colors.textMuted} />
        </Pressable>
        <Square icon="search" label={searching ? "Close search" : "Search output"} onPress={onSearch} />
        <Square icon="more" label="More" hint="This pane: its folder, settings, split and close" onPress={onMore} expanded={moreExpanded} />
      </View>
      {switcher}
    </View>
  );
}

// `pane_header`: the 48 pt row 12 pt in, 8 between; the switcher 2 pt under it, its card 44 pt,
// radius 8, 10 pt in; the arrows 32 pt; a 1 pt line under it all, 6 pt below the card
const useStyles = makeStyles((colors) => ({
  top: { paddingBottom: 6, borderBottomWidth: 1, borderBottomColor: colors.hairline },
  row: { flexDirection: "row", alignItems: "center", gap: 8, height: 48, paddingHorizontal: 12 },
  square: {
    width: 40,
    height: 40,
    borderRadius: 10,
    borderWidth: 1,
    borderColor: colors.hairline,
    backgroundColor: colors.surface,
    alignItems: "center",
    justifyContent: "center",
  },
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
  host: { flex: 1, minWidth: 0, minHeight: 44, flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 4 },
  hostDot: { width: 8, height: 8, borderRadius: 4 },
  hostName: { flexShrink: 1, fontFamily: ui(600), color: colors.textBright, fontSize: 16 },
  switcher: { flexDirection: "row", alignItems: "center", gap: 8, paddingTop: 2, paddingHorizontal: 12 },
  arrow: { width: 32, height: 44, alignItems: "center", justifyContent: "center" },
  card: {
    flex: 1,
    minWidth: 0,
    height: 44,
    flexDirection: "row",
    alignItems: "center",
    gap: 10,
    paddingHorizontal: 10,
    borderRadius: 8,
    borderWidth: 1,
    borderColor: colors.hairline,
    backgroundColor: colors.surface,
  },
  words: { flex: 1, minWidth: 0 },
  titleRow: { flexDirection: "row", alignItems: "center", gap: 6 },
  title: { flexShrink: 1, fontFamily: ui(500), color: colors.textBright, fontSize: 14, lineHeight: 18 },
  dot: { width: 7, height: 7, borderRadius: 4 },
  line: { fontFamily: ui(400), color: colors.textMuted, fontSize: 11.5, lineHeight: 15 },
  note: { color: colors.warning },
  pressed: { opacity: 0.7 },
  // on its side: a 28 pt line, 54 pt in (past the sensor housing), muted 12
  compact: { flexDirection: "row", alignItems: "center", gap: 8, height: 28, paddingHorizontal: 54 },
  compactHost: { flex: 1, minWidth: 0, flexDirection: "row", alignItems: "center", gap: 8, height: 28 },
  compactDot: { width: 6, height: 6, borderRadius: 3 },
  compactText: { flexShrink: 1, fontFamily: ui(400), color: colors.textMuted, fontSize: 12 },
  compactIcon: { width: 28, height: 28, alignItems: "center", justifyContent: "center" },
}));
