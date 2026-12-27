import { useRouter } from "expo-router";
import { useEffect, useState, type ReactNode } from "react";
import {
  Animated,
  Easing,
  KeyboardAvoidingView,
  Platform,
  Pressable,
  ScrollView,
  Text,
  useWindowDimensions,
  View,
  type StyleProp,
  type ViewStyle,
} from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { Icon, type IconName } from "./Icon";
import { PageHeader } from "./Screen";
import { TEXT_FONT_SCALE, font, radius, space, TOUCH, makeStyles, useColors, useStacked } from "./theme";
import { spokenLabel } from "./format";
import { useReduceMotion } from "./useReduceMotion";

/**
 * The one settings row: full width on the page, `regular` 52 pt (8 pt over and under, 20 in), no
 * line between two (user decision 2026-12-17), with or without a line under the label; `compact` 44 pt only where a row asks for it
 * (Diagnostics' results). Content lists (All tabs) draw their own rows (ui/AllTabs.tsx).
 */
export type RowDensity = "regular" | "compact";
/** A row's chevron size. */
export const CHEVRON = 16;
export const ROW_HEIGHT: Record<RowDensity, number> = { regular: 52, compact: 44 };
export const densityOf = (_detail: unknown, density?: RowDensity): RowDensity => density ?? "regular";

/** A row's label size. */
const LABEL_SIZE = font.label.fontSize;
/**
 * The widest a label's character is drawn, in ems: JetBrains Mono's advance (0.6), and over Geist's
 * widest lowercase runs ("Connection", "mm"), so an estimate never lets a word overrun.
 */
const LABEL_EM = 0.62;
/** The widest list the estimate counts on (a phone upright, with room to spare): past it a label is short anyway. */
const LIST_MAX = 560;
/**
 * The room a row's words have on a screen `width` wide: the row's 20 pt
 * padding, and what sits beside the words in the row (`beside`: a tile, a chevron, gaps).
 */
export const labelRoom = (width: number, beside: number) => Math.min(width, LIST_MAX) - 2 * space.lg - beside;

/**
 * The most a label may grow with the system's text size so that its longest word still fits on
 * one line (`room` pt): past it iOS breaks the word itself ("Connectio / n speed" at AX5). The
 * label still wraps between words; only a word too long for the row holds the size down.
 */
export function wordFitScale(label: string, room: number, fontScale: number, size = LABEL_SIZE): number {
  const longest = label.split(/\s+/).reduce((n, w) => Math.max(n, [...w].length), 0);
  if (longest === 0 || room <= 0) return fontScale;
  return Math.max(1, Math.min(fontScale, room / (longest * size * LABEL_EM)));
}

/**
 * The switch: a 44 × 28 track with a square thumb that slides 16 pt, filled with the accent when
 * on, an outline when off. Drawn; it only shows the state: the row around it is the control. `under`: it sits under its row's words (the accessibility text sizes, useStacked),
 * not beside them.
 */
export function Toggle({ on, under }: { on: boolean; under?: boolean }) {
  const styles = useStyles();
  const still = useReduceMotion();
  const [at] = useState(() => new Animated.Value(on ? 1 : 0));
  useEffect(() => {
    Animated.timing(at, { toValue: on ? 1 : 0, duration: still ? 0 : 120, easing: Easing.out(Easing.quad), useNativeDriver: true }).start();
  }, [on, still, at]);
  return (
    <View
      style={[styles.track, on && styles.trackOn, under && styles.trackUnder]}
      importantForAccessibility="no-hide-descendants"
      accessibilityElementsHidden
    >
      <Animated.View style={[styles.knob, on && styles.knobOn, { transform: [{ translateX: at.interpolate({ inputRange: [0, 1], outputRange: [0, 16] }) }] }]} />
    </View>
  );
}

/**
 * A settings row with a switch; the whole row is one accessible switch (label, detail as the
 * hint, on/off and disabled state) and one touch target: a tap anywhere toggles it, and the
 * switch itself only shows the state (an accessible parent View swallowed the switch's own
 * touches on iOS). At large text sizes the label wraps; at the accessibility sizes the switch
 * goes under it (beside it, it left the label a word per line).
 */
export function SwitchRow({
  label,
  detail,
  value,
  onChange,
  disabled,
  leading,
  aside,
}: {
  label: string;
  detail?: string;
  value: boolean;
  onChange: (v: boolean) => void;
  disabled?: boolean;
  /** Drawn before the label (This pane's RowIcon). */
  leading?: ReactNode;
  /** A muted word beside the switch (App lock's "Face ID"); under the label at the accessibility text sizes. */
  aside?: string;
}) {
  const styles = useStyles();
  const stacked = useStacked();
  const { width, fontScale } = useWindowDimensions();
  // beside the words: the tile (30 + 12), the switch (44 + 12) until it goes under them
  const labelScale = wordFitScale(label, labelRoom(width, (leading ? 42 : 0) + (stacked ? 0 : 56)), fontScale);
  return (
    <Pressable
      style={[styles.row, styles[densityOf(detail)], disabled && styles.disabled]}
      accessibilityRole="switch"
      accessibilityLabel={label}
      accessibilityHint={[aside, detail].filter(Boolean).join(". ") || undefined}
      accessibilityState={{ checked: value, disabled: !!disabled }}
      aria-checked={value}
      disabled={disabled}
      onPress={() => onChange(!value)}
    >
      {leading}
      <View style={styles.text}>
        <Text style={styles.label} maxFontSizeMultiplier={labelScale < fontScale ? labelScale : undefined}>
          {label}
        </Text>
        {detail ? <Text style={styles.detail}>{detail}</Text> : null}
        {aside && stacked ? <Text style={styles.detail}>{aside}</Text> : null}
        {stacked ? <Toggle on={value} under /> : null}
      </View>
      {aside && !stacked ? <Text style={styles.detail}>{aside}</Text> : null}
      {stacked ? null : <Toggle on={value} />}
    </Pressable>
  );
}

/**
 * One choice of a group (a radio button): the whole row is the target; the chosen one has a check
 * in the accent at its end.
 */
export function ChoiceRow({
  label,
  detail,
  selected,
  onSelect,
  leading,
  trailing,
  minHeight,
  disabled,
}: {
  label: string;
  detail?: string;
  selected: boolean;
  onSelect: () => void;
  /** Drawn before the label. */
  leading?: ReactNode;
  /** Drawn at the row's end while not chosen (Choose a theme's ›). */
  trailing?: ReactNode;
  /** A taller row than the settings rows' 68 (Appearance's themes: 76). */
  minHeight?: number;
  /** It cannot be chosen now (Appearance's Match computer with none paired); its detail says why. */
  disabled?: boolean;
}) {
  const colors = useColors();
  const styles = useStyles();
  const { width, fontScale } = useWindowDimensions();
  // beside the words: the check (20 + 12), what leads, the trailing › (16 + 12)
  const labelScale = wordFitScale(label, labelRoom(width, 32 + (leading ? 42 : 0) + (trailing && !selected ? 28 : 0)), fontScale);
  return (
    <Pressable
      style={({ pressed }) => [styles.row, styles[densityOf(detail)], minHeight !== undefined && { minHeight }, pressed && styles.rowPressed, disabled && styles.disabled]}
      accessibilityRole="radio"
      accessibilityLabel={label}
      accessibilityHint={detail}
      accessibilityState={{ checked: selected, disabled: !!disabled }}
      aria-checked={selected}
      disabled={disabled}
      onPress={onSelect}
    >
      {leading}
      <View style={styles.text}>
        <Text style={styles.label} maxFontSizeMultiplier={labelScale < fontScale ? labelScale : undefined}>
          {label}
        </Text>
        {detail ? <Text style={styles.detail}>{detail}</Text> : null}
      </View>
      {selected ? <Icon name="check" size={20} color={colors.accent} /> : (trailing ?? null)}
    </Pressable>
  );
}

/** A plain row; `wrap` lets its children flow onto a second line at large text sizes. */
export function Row({ children, wrap, density = "regular" }: { children: ReactNode; wrap?: boolean; density?: RowDensity }) {
  const styles = useStyles();
  return <View style={[styles.row, styles[density], wrap && styles.wrap]}>{children}</View>;
}

/**
 * A row that opens something: label, detail, a value and a chevron (which turns down while
 * `expanded`). `leading` sits before the label (a status dot, a plus, a program's tile); `accent`
 * draws the label in the accent, `destructive` in the error red with no chevron
 * (Unpair this computer).
 */
export function NavRow({
  label,
  detail,
  value,
  mono: monoDetail,
  monoLabel,
  monoValue,
  leading,
  accent,
  destructive,
  chevron: chevronShown,
  expanded,
  disabled,
  onPress,
  hint,
  accessibilityLabel,
  density,
  path,
  labelPath,
  labelColor,
  trailing,
}: {
  label: string;
  detail?: string;
  value?: string;
  /**
   * The label's own colour, where the row's main words are a value in its tone (This pane's
   * branch row: `main ↑1` in green, the ThisPane board).
   */
  labelColor?: string;
  /** Drawn after the value, before the chevron (This pane's computer row: its status dot). */
  trailing?: ReactNode;
  /** The label is a folder (This pane's Folder row): one line, cut at its start so its last folders show; wrapped at the accessibility sizes. */
  labelPath?: boolean;
  /** The value is a folder: cut at its start, so its last folders show (New tab's Folder). */
  path?: boolean;
  /** The detail is keys or a command (Choose keys' preview). */
  mono?: boolean;
  /** The label is an address or a command: JetBrains Mono at the label's size (Local page's `localhost:5173`). */
  monoLabel?: boolean;
  /** The value is keys, a name or a number: JetBrains Mono at 13 pt (Settings' Name and Keys, Diagnostics). */
  monoValue?: boolean;
  leading?: ReactNode;
  accent?: boolean;
  destructive?: boolean;
  chevron?: boolean;
  expanded?: boolean;
  disabled?: boolean;
  /** Absent: the row only shows (a prompt chip with no menu in This pane): read as one, no chevron. */
  onPress?: () => void;
  hint?: string;
  accessibilityLabel?: string;
  density?: RowDensity;
}) {
  const colors = useColors();
  const styles = useStyles();
  // at the accessibility text sizes the value goes under the label: beside it "Folder" broke to "Fol / der"
  const stacked = useStacked();
  const { width, fontScale } = useWindowDimensions();
  const shown = value ? (
    <Text style={[styles.value, monoValue && styles.monoValue, stacked && styles.valueUnder]} numberOfLines={stacked && !path ? undefined : 1} ellipsizeMode={path ? "head" : "tail"}>
      {value}
    </Text>
  ) : null;
  const chevron = chevronShown ?? (!destructive && onPress !== undefined);
  // what shares the row with the words: the tile (30 + 12), the chevron (16 + 12), the trailing mark (+ 12)
  const beside = (leading ? 42 : 0) + (chevron ? 28 : 0) + (trailing ? 20 : 0);
  // a folder label is cut at its start on one line (or wraps at its slashes); every other word fits whole
  const labelScale = labelPath ? undefined : wordFitScale(label, labelRoom(width, beside), fontScale);
  const rowStyle = [styles.row, styles[densityOf(detail, density)], disabled && styles.disabled];
  const content = (
    <>
      {leading}
      <View style={styles.text}>
        <Text
          style={[styles.label, monoLabel && styles.monoLabel, accent && styles.accent, destructive && styles.destructive, labelColor ? { color: labelColor } : null]}
          numberOfLines={labelPath && !stacked ? 1 : undefined}
          ellipsizeMode={labelPath ? "head" : undefined}
          maxFontSizeMultiplier={labelScale !== undefined && labelScale < fontScale ? labelScale : undefined}
        >
          {label}
        </Text>
        {detail ? <Text style={[styles.detail, monoDetail && styles.monoDetail]}>{detail}</Text> : null}
        {stacked ? shown : null}
      </View>
      {stacked ? null : shown}
      {trailing}
      {chevron ? (
        <View style={[styles.chevron, expanded && styles.turned]} importantForAccessibility="no">
          <Icon name="forward" size={CHEVRON} color={colors.textMuted} />
        </View>
      ) : null}
    </>
  );
  const spoken = accessibilityLabel ?? spokenLabel(label, value, detail);
  return onPress ? (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={spoken}
      accessibilityHint={hint}
      accessibilityState={expanded === undefined ? { disabled: !!disabled } : { expanded, disabled: !!disabled }}
      disabled={disabled}
      onPress={onPress}
      style={({ pressed }) => [...rowStyle, pressed && styles.rowPressed]}
    >
      {content}
    </Pressable>
  ) : (
    <View accessible accessibilityRole="text" accessibilityLabel={spoken} style={rowStyle}>
      {content}
    </View>
  );
}

/**
 * Nothing | Failures | Everything: a radio group of equal segments, the chosen one on the sheet's
 * ground with a hairline and the accent's words (the one control for views that exclude each other). A
 * segment may lead with a mark (`icon`: Home's state dots) and say more than it shows (`spoken`:
 * "Needs you, 1" for a segment drawn as a dot and "1"). At the accessibility text sizes they stand one
 * under the other: side by side "Wrap" was cut to "Wr…".
 */
export function Segmented<T extends string>({
  label,
  options,
  value,
  onChange,
  byLabel = false,
}: {
  label: string;
  options: readonly { value: T; label: string; icon?: ReactNode; spoken?: string }[];
  value: T;
  onChange: (v: T) => void;
  /** Many options: each as wide as its label needs, and the labels shrink before one is cut. */
  byLabel?: boolean;
}) {
  const styles = useStyles();
  const stacked = useStacked() && !byLabel;
  return (
    <View key={stacked ? "stacked" : "row"} style={[styles.segments, stacked && styles.segmentsStacked]} accessibilityRole="radiogroup" accessibilityLabel={label}>
      {options.map((o) => {
        const on = o.value === value;
        return (
          <Pressable
            key={o.value}
            accessibilityRole="radio"
            accessibilityLabel={o.spoken ?? o.label}
            accessibilityState={{ checked: on }}
            aria-checked={on}
            onPress={() => onChange(o.value)}
            style={[styles.segment, byLabel && styles.segmentByLabel, stacked && styles.segmentStacked, on && styles.segmentOn]}
          >
            {o.icon}
            <Text style={[styles.segmentText, byLabel && styles.shrink, on && styles.segmentTextOn]} maxFontSizeMultiplier={TEXT_FONT_SCALE} numberOfLines={1} adjustsFontSizeToFit={byLabel} minimumFontScale={0.6}>{o.label}</Text>
          </Pressable>
        );
      })}
    </View>
  );
}

/**
 * A sheet's list of rows (the chip sheets, This pane), from edge to edge of the sheet.
 */
export function RowStack({ children, style }: { children: ReactNode; style?: StyleProp<ViewStyle> }) {
  const styles = useStyles();
  return <View style={[styles.stack, style]}>{children}</View>;
}

/** One row of a RowStack or a PageGroup; `selected`: the current choice, on a control's fill. */
export function RowCard({ children, selected }: { children: ReactNode; selected?: boolean }) {
  const styles = useStyles();
  return <View style={selected && styles.rowCardOn}>{children}</View>;
}

/** A row's leading icon: 20 pt, muted unless `tint` gives it a state's colour. */
export function RowGlyph({ name, tint }: { name: IconName; tint?: string }) {
  const colors = useColors();
  const styles = useStyles();
  return (
    <View style={styles.glyph} importantForAccessibility="no-hide-descendants" accessibilityElementsHidden>
      <Icon name={name} size={20} color={tint ?? colors.textMuted} />
    </View>
  );
}

/**
 * A page's group: an optional sentence-case caption (Geist 500 14, muted; `aside` at its right in
 * JetBrains Mono), then its rows as RowCards from edge to edge, no lines: the
 * space over it sets a group apart. `footer`: a muted note under it. `bare`: the caption over content of its own
 * in the page's margin (a computer's Key).
 */
export function PageGroup({
  title,
  aside,
  footer,
  bare,
  children,
  style,
}: {
  title?: string;
  aside?: string;
  footer?: string;
  bare?: boolean;
  children: ReactNode;
  style?: StyleProp<ViewStyle>;
}) {
  const styles = usePageStyles();
  return (
    <View style={[styles.group, style]}>
      {title ? (
        <View style={styles.caption}>
          <Text style={styles.captionText} accessibilityRole="header" maxFontSizeMultiplier={TEXT_FONT_SCALE}>
            {title}
          </Text>
          {aside ? (
            <Text style={styles.aside} maxFontSizeMultiplier={TEXT_FONT_SCALE}>
              {aside}
            </Text>
          ) : null}
        </View>
      ) : null}
      {bare ? children : <View style={styles.box}>{children}</View>}
      {footer ? <Text style={styles.footer}>{footer}</Text> : null}
    </View>
  );
}

const usePageStyles = makeStyles((colors) => ({
  group: { gap: 4 },
  caption: { flexDirection: "row", alignItems: "baseline", justifyContent: "space-between", gap: 12 },
  captionText: { ...font.labelSmall, color: colors.textMuted },
  aside: { ...font.mono, color: colors.textMuted },
  box: { marginHorizontal: -space.lg },
  footer: { ...font.bodySmall, color: colors.textMuted, paddingTop: 4 },
}));

/**
 * A Settings page: the page header (‹ Back and the title, `subtitle` under it), then groups 28 pt
 * apart; `notice` stays under the header. `footer`: the page's one primary action (Run a speed
 * test), pinned to the screen's foot. `flush`: the first group has no caption and starts right
 * under the header. The header's line shows only while something is scrolled under it.
 */
export function SettingsPage({
  title,
  subtitle,
  notice,
  footer,
  flush,
  children,
}: {
  title: string;
  subtitle?: string;
  flush?: boolean;
  notice?: ReactNode;
  footer?: ReactNode;
  children: ReactNode;
}) {
  const styles = useStyles();
  const router = useRouter();
  const insets = useSafeAreaInsets();
  const [scrolled, setScrolled] = useState(false);
  const back = () => (router.canGoBack() ? router.back() : router.replace("/"));
  // The header stays put (the Settings board); only the groups under it scroll.
  const page = (
    <View style={styles.fill}>
      <PageHeader title={title} subtitle={subtitle} back={back} line={scrolled} />
      {notice ?? null}
      <ScrollView
        style={styles.fill}
        onScroll={(e) => setScrolled(e.nativeEvent.contentOffset.y > 1)}
        scrollEventThrottle={32}
        contentContainerStyle={{ paddingBottom: footer ? 16 : insets.bottom + 40 }}
        contentInsetAdjustmentBehavior="never"
        automaticallyAdjustContentInsets={false}
        // iOS: the keyboard insets the page and scrolls a focused field above it
        automaticallyAdjustKeyboardInsets
        keyboardShouldPersistTaps="handled"
      >
        <View style={[styles.body, flush && styles.bodyFlush]}>{children}</View>
      </ScrollView>
      {footer ? <View style={[styles.pinned, { paddingBottom: Math.max(16, insets.bottom) }]}>{footer}</View> : null}
    </View>
  );
  // Android 15 draws edge to edge: the padding leaves room to scroll a field above the keyboard
  return Platform.OS === "android" ? (
    <KeyboardAvoidingView style={styles.fill} behavior="padding">
      {page}
    </KeyboardAvoidingView>
  ) : (
    page
  );
}

// Rows run from edge to edge on the page's own ground (a sheet's and a page's content is 20 pt in, so a
// list reaches back over that margin), 52 pt tall, no line between them; 16 pt labels, 14 pt notes.
const useStyles = makeStyles((colors) => ({
  fill: { flex: 1, backgroundColor: colors.bg },
  body: { paddingTop: space.lg, paddingHorizontal: space.lg, gap: space.xl },
  bodyFlush: { paddingTop: 0 },
  pinned: { paddingTop: 8, paddingHorizontal: space.lg },
  stack: { marginHorizontal: -space.lg },
  rowCardOn: { backgroundColor: colors.surface },
  glyph: { width: 20, alignItems: "center" },
  row: { flexDirection: "row", alignItems: "center", gap: 12, paddingHorizontal: space.lg, paddingVertical: 8 },
  regular: { minHeight: ROW_HEIGHT.regular },
  compact: { minHeight: ROW_HEIGHT.compact, paddingVertical: 6 },
  // the wrapped lines centred in the row's height (they pack to its top by default)
  wrap: { flexWrap: "wrap", alignContent: "center" },
  disabled: { opacity: 0.4 },
  rowPressed: { backgroundColor: colors.surface },
  chevron: { width: 16, alignItems: "center" },
  turned: { transform: [{ rotate: "90deg" }] },
  text: { flex: 1, gap: 2 },
  label: { ...font.label, color: colors.textBright },
  accent: { color: colors.accent },
  destructive: { color: colors.error },
  detail: { ...font.bodySmall, color: colors.textMuted },
  monoDetail: { ...font.mono },
  monoLabel: { ...font.monoStrong },
  monoValue: { ...font.mono },
  // a long value wraps or cuts beside its label, never over it
  value: { flexShrink: 1, maxWidth: "58%", textAlign: "right", ...font.bodySmall, color: colors.textMuted },
  // under the label (the accessibility text sizes): from the label's edge, the row's whole width
  valueUnder: { flex: 0, maxWidth: "100%", textAlign: "left" },
  segments: { flexDirection: "row", gap: 4 },
  segmentsStacked: { flexDirection: "column" },
  segmentStacked: { flex: 0, paddingHorizontal: 8, justifyContent: "flex-start" },
  segment: { flex: 1, minHeight: TOUCH, paddingHorizontal: 4, borderRadius: radius.control, borderWidth: 1, borderColor: "transparent", flexDirection: "row", gap: 6, alignItems: "center", justifyContent: "center" },
  segmentByLabel: { flexGrow: 1, flexShrink: 1, flexBasis: "auto", minWidth: TOUCH },
  shrink: { flexShrink: 1 },
  segmentOn: { backgroundColor: colors.segmentOn, borderColor: colors.hairline },
  segmentText: { ...font.labelSmall, color: colors.textMuted },
  segmentTextOn: { color: colors.accent },
  track: { width: 44, height: 28, padding: 2, borderWidth: 1, borderColor: colors.textMuted, borderRadius: radius.small },
  trackOn: { borderColor: colors.accent, backgroundColor: colors.accent },
  trackUnder: { marginTop: 8 },
  knob: { width: 22, height: 22, borderRadius: radius.inner, backgroundColor: colors.textMuted },
  knobOn: { backgroundColor: colors.onAccent },
}));
