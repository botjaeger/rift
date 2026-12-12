import { useRouter } from "expo-router";
import type { ReactNode } from "react";
import {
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
import { PageHeader, SectionTitle } from "./Screen";
import { CONTROL_FONT_SCALE, mono, radius, ui, makeStyles, useColors, useStacked } from "./theme";
import { spokenLabel } from "./format";

/**
 * The one settings row (the boards' `.row`): `regular` 52 pt (8 pt over and under, 14 in; a
 * hairline over every row but the first, inside the 52),
 * with or without a line under the label; `compact` 44 pt only where a row asks for it
 * (Diagnostics' results). Content lists (All tabs) draw their own rows (ui/AllTabs.tsx).
 */
export type RowDensity = "regular" | "compact";
/** A row's chevron size: the boards' › (a 16 px stroke chevron, about 5 × 9). */
export const CHEVRON = 12;
export const ROW_HEIGHT: Record<RowDensity, number> = { regular: 52, compact: 44 };
export const densityOf = (_detail: unknown, density?: RowDensity): RowDensity => density ?? "regular";

/** A row's label size (`.row .a`: 15 pt). */
const LABEL_SIZE = 15;
/**
 * The widest a label's character is drawn, in ems: JetBrains Mono's advance (0.6), and over Geist's
 * widest lowercase runs ("Connection", "mm"), so an estimate never lets a word overrun.
 */
const LABEL_EM = 0.62;
/** A list's widest: a sheet's content (SheetFrame's 560) and a page's (720) hold no wider list. */
const LIST_MAX = 560;
/**
 * The room a row's words have on a screen `width` wide: the list's 12 pt gutters, the row's 14 pt
 * padding, and what sits beside the words in the row (`beside`: a tile, a chevron, gaps).
 */
export const labelRoom = (width: number, beside: number) => Math.min(width, LIST_MAX) - 2 * 12 - 2 * 14 - beside;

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
 * The boards' switch (`.tog`): a 44 × 26 track, the accent when on, a step over the card when
 * off, no line, and a round 20 pt knob 3 pt in (the ink on the accent, the muted grey when off). Drawn, not
 * the system's (iOS 27 draws a wider capsule); it only shows the state: the row around it is the
 * control. `under`: it sits under its row's words (the accessibility text sizes, useStacked),
 * not beside them.
 */
/** The switch's knob (R9: iOS's own, white on the accent and on the off track alike). */
export const SWITCH_KNOB = "#ffffff";

export function Toggle({ on, under }: { on: boolean; under?: boolean }) {
  const colors = useColors();
  const styles = useStyles();
  return (
    <View
      style={[styles.track, under && styles.trackUnder, { backgroundColor: on ? colors.accent : colors.switchOff }]}
      importantForAccessibility="no-hide-descendants"
      accessibilityElementsHidden
    >
      <View style={[styles.knob, on ? styles.knobOn : styles.knobOff]} />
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
  first,
  disabled,
  leading,
}: {
  label: string;
  detail?: string;
  value: boolean;
  onChange: (v: boolean) => void;
  first?: boolean;
  disabled?: boolean;
  /** Drawn before the label (This pane's RowIcon). */
  leading?: ReactNode;
}) {
  const styles = useStyles();
  const stacked = useStacked();
  const { width, fontScale } = useWindowDimensions();
  // beside the words: the tile (30 + 12), the switch (44 + 12) until it goes under them
  const labelScale = wordFitScale(label, labelRoom(width, (leading ? 42 : 0) + (stacked ? 0 : 56)), fontScale);
  return (
    <Pressable
      style={[styles.row, styles[densityOf(detail)], !first && styles.divider, !first && styles.ruled, disabled && styles.disabled]}
      accessibilityRole="switch"
      accessibilityLabel={label}
      accessibilityHint={detail}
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
        {stacked ? <Toggle on={value} under /> : null}
      </View>
      {stacked ? null : <Toggle on={value} />}
    </Pressable>
  );
}

/**
 * One choice of a group (a radio button, the boards' `radio`): the whole row is the target, led by
 * its 20 pt mark (a ring; the chosen one filled with the accent and a check, on the current row's
 * ground, `.row.sel`, no edge bar).
 */
export function ChoiceRow({
  label,
  detail,
  selected,
  onSelect,
  first,
  leading,
  trailing,
  minHeight,
}: {
  label: string;
  detail?: string;
  selected: boolean;
  onSelect: () => void;
  first?: boolean;
  /** Drawn after the mark, before the label (a theme's swatch). */
  leading?: ReactNode;
  /** Drawn at the row's end while not chosen (Choose a theme's ›). */
  trailing?: ReactNode;
  /** A taller row than the settings rows' 68 (Appearance's themes: 76). */
  minHeight?: number;
}) {
  const styles = useStyles();
  const { width, fontScale } = useWindowDimensions();
  // beside the words: the mark (20 + 12), a swatch or tile (30 + 12), the trailing › (16 + 12)
  const labelScale = wordFitScale(label, labelRoom(width, 32 + (leading ? 42 : 0) + (trailing && !selected ? 28 : 0)), fontScale);
  return (
    <Pressable
      style={({ pressed }) => [styles.row, styles[densityOf(detail)], !first && styles.divider, !first && styles.ruled, minHeight !== undefined && { minHeight }, selected && styles.current, pressed && styles.rowPressed]}
      accessibilityRole="radio"
      accessibilityLabel={label}
      accessibilityHint={detail}
      accessibilityState={{ checked: selected }}
      aria-checked={selected}
      onPress={onSelect}
    >
      <Radio on={selected} />
      {leading}
      <View style={styles.text}>
        <Text style={styles.label} maxFontSizeMultiplier={labelScale < fontScale ? labelScale : undefined}>
          {label}
        </Text>
        {detail ? <Text style={styles.detail}>{detail}</Text> : null}
      </View>
      {trailing && !selected ? trailing : null}
    </Pressable>
  );
}

/** A radio's mark (the boards' `radio`): a 20 pt ring, or filled with the accent and a check when on. Drawn only: the row says its state. */
export function Radio({ on }: { on: boolean }) {
  const colors = useColors();
  const styles = useStyles();
  return (
    <View style={[styles.radio, on ? styles.radioOn : styles.radioOff]} importantForAccessibility="no-hide-descendants" accessibilityElementsHidden>
      {on ? <Icon name="check" size={12} color={colors.onAccent} /> : null}
    </View>
  );
}

/** A row's icon in its tile (the boards' `.ico`: 30 pt, radius 7, the raised ground with a line, the icon in the accent). `tint`: the icon's own colour. */
export function RowIcon({ name, tint }: { name: IconName; tint?: string }) {
  const colors = useColors();
  const styles = useStyles();
  return (
    <View style={styles.rowIcon} importantForAccessibility="no-hide-descendants" accessibilityElementsHidden>
      <Icon name={name} size={16} color={tint ?? colors.accent} />
    </View>
  );
}

/** A plain row; `wrap` lets its children flow onto a second line at large text sizes. */
export function Row({ children, first, wrap, density = "regular" }: { children: ReactNode; first?: boolean; wrap?: boolean; density?: RowDensity }) {
  const styles = useStyles();
  return <View style={[styles.row, styles[density], wrap && styles.wrap, !first && styles.divider, !first && density === "regular" && styles.ruled]}>{children}</View>;
}

/**
 * A read-only row: the label, and its value on the right (Connection, System, Starts in). Read as
 * one. A `path` value is mono and keeps its last folders when cut.
 */
export function ValueRow({
  label,
  detail,
  value,
  first,
  path,
}: {
  label: string;
  detail?: string;
  value: string;
  first?: boolean;
  path?: boolean;
}) {
  const styles = useStyles();
  // at the accessibility text sizes the value goes under the label: beside it the label broke mid-word
  const stacked = useStacked();
  const shown = (
    <Text style={[styles.value, path && styles.pathValue, stacked && styles.valueUnder]} numberOfLines={path ? 1 : undefined} ellipsizeMode={path ? "head" : undefined}>
      {value}
    </Text>
  );
  return (
    <View style={[styles.row, styles[densityOf(detail)], !first && styles.divider, !first && styles.ruled]} accessible accessibilityLabel={spokenLabel(label, value, detail)}>
      <View style={path && !stacked ? styles.labelOnly : styles.text}>
        <Text style={styles.label}>{label}</Text>
        {detail ? <Text style={styles.detail}>{detail}</Text> : null}
        {stacked ? shown : null}
      </View>
      {stacked ? null : shown}
    </View>
  );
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
  first,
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
  /** The value is keys, a name or a number: JetBrains Mono at the value's 14 pt (Settings' Name and Keys, Diagnostics). */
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
  first?: boolean;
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
  const rowStyle = [styles.row, styles[densityOf(detail, density)], !first && styles.divider, !first && densityOf(detail, density) === "regular" && styles.ruled, disabled && styles.disabled];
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
        // the boards' › : a 3 × 6 pt mark in a 14 pt column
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
 * Nothing | Failures | Everything: a radio group of equal segments (the identity's `.seg`; R7: the
 * one control for views that exclude each other, Home's filter and the key panel's tabs). A
 * segment may lead with a mark (`icon`: Home's state dots) and say more than it shows (`spoken`:
 * "Needs you, 1" for a segment drawn as a dot and "1").
 */
export function Segmented<T extends string>({
  label,
  options,
  value,
  onChange,
}: {
  label: string;
  options: readonly { value: T; label: string; icon?: ReactNode; spoken?: string }[];
  value: T;
  onChange: (v: T) => void;
}) {
  const styles = useStyles();
  return (
    <View style={styles.segments} accessibilityRole="radiogroup" accessibilityLabel={label}>
      {options.map((o) => {
        const on = o.value === value;
        return (
          <Pressable
            key={o.value}
            accessibilityRole="radio"
            accessibilityLabel={o.spoken ?? o.label}
            accessibilityState={{ checked: on }}
            aria-checked={on}
            // 34 pt segments, 44 pt to the touch (the group's padding and the slop)
            hitSlop={{ top: 5, bottom: 5 }}
            onPress={() => onChange(o.value)}
            style={[styles.segment, on && styles.segmentOn]}
          >
            {o.icon}
            <Text style={[styles.segmentText, on && styles.segmentTextOn]} maxFontSizeMultiplier={CONTROL_FONT_SCALE} numberOfLines={1}>{o.label}</Text>
          </Pressable>
        );
      })}
    </View>
  );
}

/** A group of rows: a caption, the rows (a CardBox), a note under it. */
export function Group({ title, footer, children, style }: { title?: string; footer?: string; children: ReactNode; style?: StyleProp<ViewStyle> }) {
  const styles = useStyles();
  return (
    <View style={[styles.group, style]}>
      {title ? <SectionTitle style={styles.caption}>{title}</SectionTitle> : null}
      {children}
      {footer ? <Text style={styles.footer}>{footer}</Text> : null}
    </View>
  );
}

/** The card of a Group: settings rows sit in cards, content rows edge to edge. */
export function CardBox({ children, style }: { children: ReactNode; style?: StyleProp<ViewStyle> }) {
  const styles = useStyles();
  return <View style={[styles.card, style]}>{children}</View>;
}

/**
 * A sheet's list of rows apart (R13: the chip sheets, This pane): each row its own flat card,
 * radius 14 on the surface with no line round it, 8 pt between rows. Give every row `first`: a
 * card holds one row, so none draws the line over it.
 */
export function RowStack({ children, style }: { children: ReactNode; style?: StyleProp<ViewStyle> }) {
  const styles = useStyles();
  return <View style={[styles.stack, style]}>{children}</View>;
}

/** One row's card in a RowStack (R13); `selected`: the current choice, on the accent's tint (Switch branch's branch). */
export function RowCard({ children, selected }: { children: ReactNode; selected?: boolean }) {
  const styles = useStyles();
  // the tint laid over the card's surface, not the sheet's ground
  return <View style={styles.rowCard}>{selected ? <View style={styles.rowCardOn}>{children}</View> : children}</View>;
}

/** A row's icon without a tile (the chip sheets and This pane, the Stitch renders): 16 pt in the accent, 20 pt wide. */
export function RowGlyph({ name, tint }: { name: IconName; tint?: string }) {
  const colors = useColors();
  const styles = useStyles();
  return (
    <View style={styles.glyph} importantForAccessibility="no-hide-descendants" accessibilityElementsHidden>
      <Icon name={name} size={16} color={tint ?? colors.accent} />
    </View>
  );
}

/**
 * A pushed page's group (R13, the Stitch "Top bar" pages: Computers, a computer, Connection,
 * Appearance, While the app is closed): an optional sentence-case caption (Geist 13, muted; `aside`
 * at its right in JetBrains Mono: Text size's "12.5 pt"), then the group, round 14 pt on the
 * page's faint fill (`tints.group`), 8 pt in, holding its rows as RowCards 8 pt apart (give every
 * row `first`). `footer`: a muted note under it. `bare`: the caption over one card of its own,
 * no group box around it (a computer's Key).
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
          <Text style={styles.captionText} accessibilityRole="header" maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            {title}
          </Text>
          {aside ? (
            <Text style={styles.aside} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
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
  group: { gap: 8 },
  caption: { flexDirection: "row", alignItems: "baseline", justifyContent: "space-between", gap: 12, paddingHorizontal: 4 },
  captionText: { fontFamily: ui(500), color: colors.textMuted, fontSize: 13, lineHeight: 17 },
  aside: { fontFamily: mono, color: colors.textMuted, fontSize: 12.5, lineHeight: 17 },
  // R13: radius 14, 8 pt in, its row cards 8 apart
  box: { backgroundColor: colors.tints.group, borderRadius: 14, padding: 8, gap: 8 },
  footer: { fontFamily: ui(400), color: colors.textMuted, fontSize: 13, lineHeight: 18, paddingHorizontal: 4 },
}));

/**
 * A Settings page (Settings, While the app is closed, a computer, Appearance, Computers,
 * Connection, Speed test): the page header (R1: ‹ Back and the title, `subtitle` under it), then
 * groups in a 16 pt gutter, 24 pt apart (R13); `notice` stays under the header. `footer`: the
 * page's one primary action (R4: Add a computer, Run a speed test), pinned to the screen's foot.
 */
export function SettingsPage({
  title,
  subtitle,
  notice,
  footer,
  children,
}: {
  title: string;
  subtitle?: string;
  notice?: ReactNode;
  footer?: ReactNode;
  children: ReactNode;
}) {
  const styles = useStyles();
  const router = useRouter();
  const insets = useSafeAreaInsets();
  const back = () => (router.canGoBack() ? router.back() : router.replace("/"));
  // The header stays put (the Settings board); only the groups under it scroll.
  const page = (
    <View style={styles.fill}>
      <PageHeader title={title} subtitle={subtitle} back={back} />
      {notice ? <View style={styles.page}>{notice}</View> : null}
      <ScrollView
        style={styles.fill}
        contentContainerStyle={{ paddingBottom: footer ? 16 : insets.bottom + 40 }}
        contentInsetAdjustmentBehavior="never"
        automaticallyAdjustContentInsets={false}
        // iOS: the keyboard insets the page and scrolls a focused field above it
        automaticallyAdjustKeyboardInsets
        keyboardShouldPersistTaps="handled"
      >
        <View style={[styles.page, styles.body]}>{children}</View>
      </ScrollView>
      {footer ? <View style={[styles.page, styles.pinned, { paddingBottom: Math.max(16, insets.bottom) }]}>{footer}</View> : null}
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

// The boards' lists (`.list`): a card 12 pt in from the page's edge, radius 8, its rows 14 pt in,
// 52 pt tall, the soft hairline between them; 15 pt labels in the bright text, 13 pt lines; the
// caption 20 pt in. A card ends 18 pt above the next caption, a footer 8 pt under its card.
const useStyles = makeStyles((colors) => ({
  fill: { flex: 1, backgroundColor: colors.bg },
  page: { maxWidth: 720, width: "100%", alignSelf: "center" },
  // R13: 16 pt screen margins, 24 pt between groups
  body: { paddingTop: 8, paddingHorizontal: 16, gap: 24 },
  // R4: the page's one primary action, pinned to its foot, 16 pt in
  pinned: { paddingTop: 8, paddingHorizontal: 16 },
  group: { gap: 8 },
  caption: { paddingHorizontal: 4 },
  // the boards' note under a group: 12.5 pt, 8 over, 24 in from the page's edge
  footer: { fontFamily: ui(400), color: colors.textMuted, fontSize: 12.5, lineHeight: 18, paddingHorizontal: 12 },
  card: { backgroundColor: colors.surface, borderRadius: radius.card, overflow: "hidden" },
  stack: { gap: 8 },
  rowCard: { backgroundColor: colors.surface, borderRadius: 14, overflow: "hidden" },
  rowCardOn: { backgroundColor: colors.tints.accentBadge },
  glyph: { width: 20, alignItems: "center" },
  row: { flexDirection: "row", alignItems: "center", gap: 12, paddingHorizontal: 14, paddingVertical: 8 },
  regular: { minHeight: ROW_HEIGHT.regular },
  compact: { minHeight: ROW_HEIGHT.compact, paddingVertical: 6 },
  // the wrapped lines centred in the row's height (they pack to its top by default)
  wrap: { flexWrap: "wrap", alignContent: "center" },
  divider: { borderTopWidth: 1, borderTopColor: colors.soft },
  // the hairline over a row sits inside its 52 pt (`.row` is border-box)
  ruled: { minHeight: ROW_HEIGHT.regular },
  disabled: { opacity: 0.4 },
  rowPressed: { opacity: 0.7 },
  // `.row.sel`: the bright text's faint tint (no edge bar: the user's rule)
  current: { backgroundColor: colors.tints.selected },
  chevron: { width: 16, alignItems: "center" },
  rowIcon: { width: 30, height: 30, borderRadius: 7, backgroundColor: colors.raised, alignItems: "center", justifyContent: "center" },
  turned: { transform: [{ rotate: "90deg" }] },
  // the radio's 20 pt mark: a 1.5 pt ring, or the accent filled
  radio: { width: 20, height: 20, borderRadius: 10, alignItems: "center", justifyContent: "center" },
  radioOff: { borderWidth: 1.5, borderColor: colors.borderStrong },
  radioOn: { backgroundColor: colors.accent },
  text: { flex: 1, gap: 2 },
  labelOnly: { gap: 2 },
  // `.row .a`: the bright text
  label: { fontFamily: ui(400), color: colors.textBright, fontSize: 15, lineHeight: 20 },
  accent: { color: colors.accent },
  destructive: { color: colors.error },
  detail: { fontFamily: ui(400), color: colors.textMuted, fontSize: 13, lineHeight: 17 },
  monoDetail: { fontFamily: mono, fontSize: 12 },
  // `.row .a` holding a `.mono` span: the face only, at the label's size
  monoLabel: { fontFamily: mono },
  // `.v.mono`: the value's 14 pt and colour, in JetBrains Mono
  monoValue: { fontFamily: mono },
  // a long value (a theme file's name) wraps or cuts beside its label, never over it; R9: every
  // row's value right-aligned in JetBrains Mono, muted (Version, Access and Appearance as much as Keys)
  value: { flexShrink: 1, maxWidth: "60%", textAlign: "right", fontFamily: mono, color: colors.textMuted, fontSize: 14, lineHeight: 19 },
  pathValue: { flex: 1, maxWidth: "100%", textAlign: "right", fontFamily: mono, fontSize: 12.5 },
  // under the label (the accessibility text sizes): from the label's edge, the row's whole width
  valueUnder: { flex: 0, maxWidth: "100%", textAlign: "left" },
  // `.seg` (R7: the neutral track, flat): the card's fill, radius 8, 2 pt in; 32 pt segments, radius 6, 10 pt in
  segments: { flexDirection: "row", padding: 2, borderRadius: 8, borderWidth: 1, borderColor: "transparent", backgroundColor: colors.surface },
  segment: { flex: 1, height: 32, paddingHorizontal: 10, borderRadius: 6, flexDirection: "row", gap: 5, alignItems: "center", justifyContent: "center" },
  segmentOn: { backgroundColor: colors.segmentOn },
  segmentText: { fontFamily: ui(400), color: colors.textSoft, fontSize: 13 },
  segmentTextOn: { color: colors.textBright },
  // `.tog`: 44 × 26, the knob 3 pt in
  track: { width: 44, height: 26, borderRadius: 13 },
  trackUnder: { marginTop: 8 },
  knob: { position: "absolute", top: 3, width: 20, height: 20, borderRadius: 10 },
  // R9 "the same iOS switch" (Stitch top-bar-settings): a white knob on either track, in every theme
  knobOff: { left: 3, backgroundColor: SWITCH_KNOB },
  knobOn: { right: 3, backgroundColor: SWITCH_KNOB },
}));
