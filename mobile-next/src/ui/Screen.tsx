import type { ReactNode } from "react";
import { Pressable, Text, View, useWindowDimensions, type StyleProp, type TextProps, type ViewStyle } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { Icon, type IconName } from "./Icon";
import { CONTROL_FONT_SCALE, TEXT_FONT_SCALE, font, mono, radius, space, TOUCH, makeStyles, useColors } from "./theme";
import { toggleA11y } from "./toggle";

/**
 * The band a page keeps over its top for the status bar: the boards' 47 pt (`upright`) on an upright
 * phone. On its side iOS hides the status bar (inset 0): the safe area only, 4 pt at least, as the
 * pane does; the upright band there took a seventh of the screen's height (the class "board's
 * status-bar band on its side", test/sweep-C-landscape.test.ts).
 */
export const statusBand = (inset: number, onSide: boolean, upright = 47) => (onSide ? Math.max(inset, 4) : Math.max(inset, upright));
/** A page header's top inset: 8 pt under the status bar. */
export const headerTop = (inset: number, onSide: boolean) => statusBand(inset, onSide) + 8;
/** Whether the phone is on its side (the window wider than tall). */
export function useOnSide(): boolean {
  const { width, height } = useWindowDimensions();
  return width > height;
}

/** A filled header button's size (the pane's back, find and ⋯); 44 pt to the touch. */
export const BOX = 36;

/** A group's caption in sentence case, as written ("Computers", "Pairing link"): Geist 500 14, muted. */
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

/** What a screen reader can do on a page's or a sheet's title. */
export type TitleActions = Pick<TextProps, "accessibilityActions" | "onAccessibilityAction">;

/**
 * A sheet's title: Geist 600 16 in the bright text, one line, read as a header. `head`: the title is
 * a command or a path, set in JetBrains Mono and cut at its start.
 */
export function ChevronTitle({ title, head, actions }: { title: string; head?: boolean; actions?: TitleActions }) {
  const styles = useStyles();
  return (
    <View style={styles.chevronTitle}>
      <Text style={[styles.title, head && styles.titleMono]} numberOfLines={1} ellipsizeMode={head ? "head" : "tail"} maxFontSizeMultiplier={TEXT_FONT_SCALE} accessibilityRole="header" {...actions}>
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
  filled,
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
  /** On a control's fill, 36 pt (44 to the touch): the pane's header. */
  filled?: boolean;
  /** A count on the badge's corner (the panes that need you), in the caution colour. */
  badge?: number;
  /** It opens a menu: reported as expanded while that is open (the pane's ⋯). */
  expanded?: boolean;
}) {
  const colors = useColors();
  const color = colorProp ?? (filled ? colors.textBright : colors.textMuted);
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
      hitSlop={filled ? (TOUCH - BOX) / 2 : undefined}
      style={({ pressed }) => [
        filled ? styles.filled : styles.iconButton,
        pressed && (filled ? styles.dimmed : styles.pressed),
        disabled && styles.disabled,
      ]}
    >
      <Icon name={icon} size={filled ? 18 : 20} color={color} />
      {badge ? (
        <View style={styles.badge} importantForAccessibility="no">
          <Text style={styles.badgeText} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>{badge > 99 ? "99+" : badge}</Text>
        </View>
      ) : null}
    </Pressable>
  );
}

/**
 * The one page header: ‹ Back on the left, then the title (Geist 600 28) with its context under it
 * as a muted subtitle (a computer's name). At most two actions on the right. A hairline under it (`line`).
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
  line = true,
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
  /** At most two actions (IconButton, or one Button). */
  right?: ReactNode;
  /** The hairline under it; a settings page shows it only while scrolled. */
  line?: boolean;
}) {
  const colors = useColors();
  const subtitleColor = subtitleColorProp ?? colors.textMuted;
  const styles = useStyles();
  const insets = useSafeAreaInsets();
  const onSide = useOnSide();
  return (
    <View style={[styles.pageHeader, back ? styles.pageHeaderBack : null, !line && styles.pageHeaderOpen, { paddingTop: headerTop(insets.top, onSide) }]}>
      {back ? (
        <Pressable accessibilityRole="button" accessibilityLabel={backLabel ?? "Back"} onPress={back} style={({ pressed }) => [styles.back, pressed && styles.pressed]}>
          <Icon name="back" size={24} color={colors.textBright} />
          {backBadge ? (
            <View style={styles.badge} importantForAccessibility="no">
              <Text style={styles.badgeText} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>{backBadge > 99 ? "99+" : backBadge}</Text>
            </View>
          ) : null}
        </Pressable>
      ) : null}
      <View style={styles.headerText}>
        {title ? (
          <Text style={styles.pageTitle} numberOfLines={1} adjustsFontSizeToFit minimumFontScale={0.7} maxFontSizeMultiplier={TEXT_FONT_SCALE} accessibilityRole="header">
            {title}
          </Text>
        ) : null}
        {subtitle ? (
          <View style={styles.subtitleRow} accessible accessibilityLiveRegion="polite">
            {dot ? <View style={[styles.dot, { backgroundColor: dot }]} /> : null}
            <Text style={[styles.headerSubtitle, { color: subtitleColor }]} numberOfLines={subtitleLines} maxFontSizeMultiplier={TEXT_FONT_SCALE}>
              {subtitle}
            </Text>
          </View>
        ) : null}
      </View>
      {right ? <View style={styles.headerActions}>{right}</View> : null}
    </View>
  );
}

const useStyles = makeStyles((colors) => ({
  sectionTitle: { ...font.labelSmall, color: colors.textMuted },
  iconButton: { width: TOUCH, height: TOUCH, borderRadius: radius.control, alignItems: "center", justifyContent: "center" },
  filled: { width: BOX, height: BOX, borderRadius: radius.control, backgroundColor: colors.surface, alignItems: "center", justifyContent: "center" },
  // 16 pt (taller at a larger text size), round, over the button's corner
  badge: {
    position: "absolute",
    top: -4,
    right: -4,
    minWidth: 16,
    minHeight: 16,
    paddingHorizontal: 4,
    borderRadius: radius.round,
    backgroundColor: colors.warning,
    alignItems: "center",
    justifyContent: "center",
  },
  badgeText: { fontFamily: mono, color: colors.onAccent, fontSize: 12, lineHeight: 16 },
  pressed: { backgroundColor: colors.surface },
  dimmed: { opacity: 0.7 },
  disabled: { opacity: 0.4 },
  pageHeader: {
    flexDirection: "row",
    alignItems: "center",
    gap: 8,
    paddingHorizontal: space.lg,
    paddingBottom: space.md,
    backgroundColor: colors.chrome,
    borderBottomWidth: 1,
    borderBottomColor: colors.hairline,
  },
  pageHeaderOpen: { borderBottomColor: "transparent" },
  pageHeaderBack: { gap: 0, paddingLeft: space.sm },
  back: { width: TOUCH, height: TOUCH, borderRadius: radius.control, alignItems: "center", justifyContent: "center" },
  headerText: { flex: 1, minWidth: 0 },
  headerActions: { flexDirection: "row", alignItems: "center", gap: 4 },
  pageTitle: { ...font.title, color: colors.textBright },
  chevronTitle: { flexDirection: "row", alignItems: "center", minWidth: 0 },
  title: { flexShrink: 1, ...font.name, color: colors.textBright },
  titleMono: { ...font.monoStrong },
  subtitleRow: { flexDirection: "row", alignItems: "center", gap: 6 },
  dot: { width: 8, height: 8, borderRadius: radius.round },
  headerSubtitle: { ...font.bodySmall, flexShrink: 1 },
}));
