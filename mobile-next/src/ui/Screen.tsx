import type { ReactNode } from "react";
import { Platform, Pressable, Text, View, useWindowDimensions, type StyleProp, type ViewStyle } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { Icon, type IconName } from "./Icon";
import { CONTROL_FONT_SCALE, TOUCH, monoBold, monoSemibold, ui, makeStyles, useColors } from "./theme";
import { toggleA11y } from "./toggle";

/**
 * The band a page keeps over its top for the status bar: the boards' 47 pt (`upright`) on an upright
 * phone. On its side iOS hides the status bar (inset 0): the safe area only, 4 pt at least, as the
 * pane does; the upright band there took a seventh of the screen's height (the class "board's
 * status-bar band on its side", test/sweep-C-landscape.test.ts).
 */
export const statusBand = (inset: number, onSide: boolean, upright = 47) => (onSide ? Math.max(inset, 4) : Math.max(inset, upright));
/** The mockups' top inset for a header (the large Portals title too): 54 pt on a 47 pt status bar. */
export const headerTop = (inset: number, onSide: boolean) => statusBand(inset, onSide) + 7;
/** Whether the phone is on its side (the window wider than tall). */
export function useOnSide(): boolean {
  const { width, height } = useWindowDimensions();
  return width > height;
}

/**
 * An icon size from the boards: `material`, their Material Symbols size (Android and the web draw
 * those), `sf`, the SF Symbols size that matches it on iOS (SF draws larger at the same size).
 */
export const glyph = (material: number, sf: number): number => (Platform.OS === "ios" ? sf : material);

/** A boxed header button's size (back, +, ⚙, ⌕, ⋯): the identity's `.ib`, 40 pt. */
export const GLASS = 40;

/**
 * The glyph sizes in a glass button that the boards draw smaller than the 18 pt default: their +
 * is about 9 pt across, the gear about 13 (measured on the planned frames); their ⋯ is 19.
 */
export const GLASS_ICON: Partial<Record<IconName, number>> = { add: 12, settings: 16, more: 19 };

/** A group's caption in sentence case, as written (R10: "Computers", "Pairing link"): Geist 500 13, muted. */
export function SectionTitle({ children, style }: { children: string; style?: StyleProp<ViewStyle> }) {
  const styles = useStyles();
  return (
    <View style={style}>
      <Text style={styles.sectionTitle} accessibilityRole="header">
        {children}
      </Text>
    </View>
  );
}

/**
 * A sheet's or a list's title as the boards set it (`.sh h2`): Geist 600 17 in the bright text, one
 * line, read as a header. `head`: the title is a command or a path, set in JetBrains Mono and cut
 * at its start. (The name is the old identity's, whose titles a "›" led; the boards draw none.)
 */
/** A sheet title's line: SheetHeader centres its ‹ and Done on it. */
export const SHEET_TITLE_LINE = 22;
/** A page's round ‹ and its title's line (Geist 600 22). */
const PAGE_BACK = 36;
const PAGE_TITLE_LINE = 28;

export function ChevronTitle({ title, head }: { title: string; head?: boolean }) {
  const styles = useStyles();
  return (
    <View style={styles.chevronTitle}>
      <Text style={[styles.title, head && styles.titleMono]} numberOfLines={1} ellipsizeMode={head ? "head" : "tail"} maxFontSizeMultiplier={CONTROL_FONT_SCALE} accessibilityRole="header">
        {title}
      </Text>
    </View>
  );
}

/** A 44 pt icon button (header actions). */
export function IconButton({
  icon,
  label,
  onPress,
  color: colorProp,
  pressed: pressedState,
  hint,
  disabled,
  glass,
  bare,
  badge,
  expanded,
}: {
  icon: IconName;
  label: string;
  onPress: () => void;
  color?: string;
  /** Reported as a toggle button's state (aria-pressed). */
  pressed?: boolean;
  hint?: string;
  disabled?: boolean;
  /** The identity's boxed `.ib` (40 pt, reaching 44 with its slop): back with a count, header actions. */
  glass?: boolean;
  /** The `.ib.bare` of a bar (40 pt, no box): Back without a count. */
  bare?: boolean;
  /** A count on the badge's corner (the panes that need you), in the caution colour. */
  badge?: number;
  /** It opens a menu: reported as expanded while that is open (the pane's ⋯). */
  expanded?: boolean;
}) {
  const colors = useColors();
  const color = colorProp ?? colors.textSoft;
  const styles = useStyles();
  return (
    <Pressable
      {...(pressedState === undefined
        ? { accessibilityRole: "button" as const, accessibilityState: { disabled: !!disabled, ...(expanded === undefined ? null : { expanded }) } }
        : toggleA11y(pressedState, !!disabled))}
      accessibilityLabel={label}
      accessibilityHint={hint}
      disabled={disabled}
      onPress={onPress}
      hitSlop={glass || bare ? 2 : undefined}
      style={({ pressed }) => [
        glass ? styles.glassButton : bare ? styles.bareButton : styles.iconButton,
        pressed && styles.pressed,
        disabled && styles.disabled,
      ]}
    >
      <Icon name={icon} size={glass || bare ? GLASS_ICON[icon] : undefined} color={color} />
      {badge ? (
        <View style={styles.badge} importantForAccessibility="no">
          <Text style={styles.badgeText} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>{badge > 99 ? "99+" : badge}</Text>
        </View>
      ) : null}
    </Pressable>
  );
}

/**
 * The one page header of a pushed page (consistency rule R1): the round 36 pt ‹ Back on the left,
 * then the title (Geist 600 22, left-aligned) with its context under it as a muted 13 pt subtitle
 * (a computer's name), never at the right; no Done. At most two actions on the right (Answer's
 * Open pane). On the page's ground with no rule under it.
 */
export function PageHeader({
  title,
  subtitle,
  subtitleColor: subtitleColorProp,
  subtitleLines = 1,
  dot,
  back,
  backLabel,
  backBadge,
  right,
}: {
  title?: string;
  subtitle?: string;
  subtitleColor?: string;
  /** Lines the subtitle may take; a one-line subtitle is cut once, at its end. */
  subtitleLines?: number;
  /** A status dot before the subtitle. */
  dot?: string;
  back?: () => void;
  backLabel?: string;
  /** A count on the back button (the panes elsewhere that need you). */
  backBadge?: number;
  /** At most two actions (IconButton glass, or one Button). */
  right?: ReactNode;
}) {
  const colors = useColors();
  const subtitleColor = subtitleColorProp ?? colors.textMuted;
  const styles = useStyles();
  const insets = useSafeAreaInsets();
  const onSide = useOnSide();
  return (
    // R1: ‹ stays centred on the title's line, a subtitle under the title or not (Connection's
    // "MacBook Pro" pushed it 5 pt down from every other page's)
    <View style={[styles.pageHeader, subtitle ? styles.pageHeaderSub : null, { paddingTop: headerTop(insets.top, onSide) }]}>
      {back ? (
        // R1: the round 36 pt ‹ (44 to the touch), the same as a drilled-down sheet's (SheetHeader)
        <Pressable accessibilityRole="button" accessibilityLabel={backLabel ?? "Back"} onPress={back} hitSlop={4} style={({ pressed }) => [styles.back, pressed && styles.pressed]}>
          <Icon name="back" size={15} color={colors.textBright} />
          {backBadge ? (
            <View style={styles.badge} importantForAccessibility="no">
              <Text style={styles.badgeText} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>{backBadge > 99 ? "99+" : backBadge}</Text>
            </View>
          ) : null}
        </Pressable>
      ) : null}
      <View style={[styles.headerText, subtitle ? styles.headerTextSub : null]}>
        {title ? (
          <Text style={styles.pageTitle} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE} accessibilityRole="header">
            {title}
          </Text>
        ) : null}
        {subtitle ? (
          <View style={styles.subtitleRow} accessible accessibilityLiveRegion="polite">
            {dot ? <View style={[styles.dot, { backgroundColor: dot }]} /> : null}
            <Text style={[styles.headerSubtitle, { color: subtitleColor }]} numberOfLines={subtitleLines} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
              {subtitle}
            </Text>
          </View>
        ) : null}
      </View>
      {right ? <View style={[styles.headerActions, subtitle ? styles.headerActionsSub : null]}>{right}</View> : null}
    </View>
  );
}

const useStyles = makeStyles((colors) => ({
  // R10: sentence case, as written; the Stitch pages' caption (Rows.tsx PageGroup): Geist 500 13, muted
  sectionTitle: {
    fontFamily: ui(500),
    color: colors.textMuted,
    fontSize: 13,
    lineHeight: 17,
    paddingHorizontal: 4,
  },
  iconButton: { width: TOUCH, height: TOUCH, borderRadius: TOUCH / 2, alignItems: "center", justifyContent: "center" },
  // `.ib`: 40 pt, radius 10, the glass fill, no rim (flat 2026)
  glassButton: {
    width: GLASS,
    height: GLASS,
    borderRadius: 10,
    backgroundColor: colors.glass,
    alignItems: "center",
    justifyContent: "center",
  },
  bareButton: { width: GLASS, height: GLASS, borderRadius: 10, alignItems: "center", justifyContent: "center" },
  // `.badge`: 17 pt, amber, JetBrains Mono 700 10.5, 5 pt over the corner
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
  pressed: { opacity: 0.6 },
  disabled: { opacity: 0.45 },
  // R1: a 48 pt bar, 16 pt in (R13's margin), 12 between, on the page's ground, no rule
  pageHeader: {
    flexDirection: "row",
    alignItems: "center",
    gap: 12,
    minHeight: 48,
    paddingHorizontal: 16,
    paddingBottom: 8,
    backgroundColor: colors.chrome,
  },
  // R1: the round 36 pt ‹ on the neutral fill (SheetHeader's drilled-down ‹)
  back: { width: PAGE_BACK, height: PAGE_BACK, borderRadius: PAGE_BACK / 2, backgroundColor: colors.surface, alignItems: "center", justifyContent: "center" },
  headerText: { flex: 1, minWidth: 0 },
  headerActions: { flexDirection: "row", alignItems: "center", gap: 8 },
  // with a subtitle the row tops out: the title's line sits where it does without one, centred on ‹
  pageHeaderSub: { alignItems: "flex-start" },
  headerTextSub: { marginTop: (PAGE_BACK - PAGE_TITLE_LINE) / 2 },
  headerActionsSub: { minHeight: PAGE_BACK },
  // R1: the title, Geist 600 22 in the bright text, left-aligned
  pageTitle: { fontFamily: ui(600), color: colors.textBright, fontSize: 22, lineHeight: PAGE_TITLE_LINE, letterSpacing: -0.2 },
  // `.sh h2`: Geist 600 17 in the bright text
  chevronTitle: { flexDirection: "row", alignItems: "center", minWidth: 0 },
  title: { flexShrink: 1, fontFamily: ui(600), color: colors.textBright, fontSize: 17, lineHeight: SHEET_TITLE_LINE },
  titleMono: { fontFamily: monoSemibold, fontSize: 16 },
  subtitleRow: { flexDirection: "row", alignItems: "center", gap: 6 },
  dot: { width: 7, height: 7, borderRadius: 4 },
  // R1: the context under the title, Geist 13, muted
  headerSubtitle: { fontFamily: ui(400), fontSize: 13, lineHeight: 17, flexShrink: 1 },
}));
