import { useState, type ReactNode } from "react";
import { Platform, ScrollView, View, type StyleProp, type ViewStyle } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useLock } from "@/runtime";
import { sheetUnder, useSheetHeight, type SheetBoard } from "./sheet";
import { SheetHeader } from "./SheetHeader";
import { makeStyles, space } from "./theme";

/**
 * The frame of every board sheet (New tab, New pane, Attach, Change folder, Block, Run this?,
 * What's new, Connection): the sheet header (title, subtitle, ✕), the content, which
 * scrolls when it is longer than the sheet, and `footer`, the sheet's actions, pinned to its foot
 * with no line over them (12 pt over, 20 in, 28 pt to the screen's end, the home indicator's
 * room). The root has the board's height (`board`): the sheet fits its content
 * (`fitToContents`), so a growing root would collapse it to nothing.
 */
export function SheetFrame({
  title,
  subtitle,
  subtitleColor,
  titleMono,
  subtitleMono,
  subtitleLines,
  onClose,
  onBack,
  backLabel,
  done,
  board,
  footer,
  footerStyle,
  bodyStyle,
  fill = false,
  fit = false,
  children,
}: {
  title: string;
  subtitle?: ReactNode;
  subtitleColor?: string;
  titleMono?: boolean;
  subtitleMono?: boolean;
  /** The subtitle's lines before it is cut (SheetHeader): 2 for a sentence. */
  subtitleLines?: number;
  onClose: () => void;
  /** SheetHeader's ‹ (a drilled-down sheet). */
  onBack?: () => void;
  backLabel?: string;
  /** false: no ✕ (a confirmation sheet). */
  done?: boolean;
  board: SheetBoard;
  footer?: ReactNode;
  /** The footer's edges, when it is rows rather than buttons (Computers): full width, a line over them. */
  footerStyle?: StyleProp<ViewStyle>;
  /** The content's gutter and gaps, when a sheet's differ. */
  bodyStyle?: StyleProp<ViewStyle>;
  /** The content fills the sheet and does not scroll: a child scrolls itself (Block's long
   * output), so the room above the footer is its bound instead of running on under it. */
  fill?: boolean;
  /** The sheet is as tall as its header, content and footer, up to the board's height (a
   * block's one line of output, a short list): no empty room between the content and the footer. */
  fit?: boolean;
  children: ReactNode;
}) {
  const styles = useStyles();
  const insets = useSafeAreaInsets();
  const height = useSheetHeight(board);
  const lock = useLock();
  // Hidden while the app is in the app switcher, locked, or under a Face ID prompt (the sheet
  // sits above the lock cover). Kept laid out: a sheet sized to its content must not collapse.
  const hidden = lock.covered || lock.locked;
  // `fit`: the parts' measured heights; the sheet keeps the board's height until all three are known
  // (a footer that came and went counts as none: its last height is not kept)
  const [parts, setParts] = useState<{ head: number; body: number; foot: number }>({ head: 0, body: 0, foot: 0 });
  const measure = (part: "head" | "body" | "foot", h: number) =>
    setParts((p) => (Math.abs(p[part] - h) < 0.5 ? p : { ...p, [part]: h }));
  const footH = footer ? parts.foot : 0;
  const natural = fit && parts.head > 0 && parts.body > 0 && (!footer || footH > 0) ? Math.max(SHEET_MIN, Math.ceil(parts.head + parts.body + footH)) : null;
  const rootHeight = height === undefined ? undefined : natural !== null ? Math.min(height, natural) : height;
  // the room to the screen's end: on iOS the room the system adds under the content
  // (the home indicator's inset) counts; Android draws the sheet under the navigation bar
  const foot = Platform.OS === "ios" ? Math.max(0, SHEET_FOOT - sheetUnder("ios", insets.bottom)) : SHEET_FOOT + (Platform.OS === "android" ? insets.bottom : 0);
  return (
    // Never flattened: react-native-screens resizes a form sheet's top-level scroll view to the
    // whole sheet (over the header), so the scroll view must sit inside this root, not beside it
    <View
      collapsable={false}
      // on its side a sheet runs under the phone's housing: its content keeps clear of it
      style={[styles.fill, { paddingLeft: insets.left, paddingRight: insets.right }, rootHeight === undefined ? styles.grow : { height: rootHeight }, hidden && styles.hidden]}
      accessibilityElementsHidden={hidden}
      importantForAccessibility={hidden ? "no-hide-descendants" : "auto"}
    >
      <View onLayout={fit ? (e) => measure("head", e.nativeEvent.layout.height) : undefined}>
        <SheetHeader title={title} subtitle={subtitle} subtitleColor={subtitleColor} titleMono={titleMono} subtitleMono={subtitleMono} subtitleLines={subtitleLines} onClose={onClose} onBack={onBack} backLabel={backLabel} done={done} />
      </View>
      {fill ? (
        <View style={[styles.grow, styles.body, bodyStyle, { paddingBottom: footer ? 12 : foot }]}>{children}</View>
      ) : (
        <ScrollView
          style={styles.grow}
          contentContainerStyle={[styles.body, bodyStyle, { paddingBottom: footer ? 12 : foot }]}
          keyboardShouldPersistTaps="handled"
          onContentSizeChange={fit ? (_, h) => measure("body", h) : undefined}
        >
          {children}
        </ScrollView>
      )}
      {footer ? (
        <View style={[styles.pinned, footerStyle, { paddingBottom: foot }]} onLayout={fit ? (e) => measure("foot", e.nativeEvent.layout.height) : undefined}>
          {footer}
        </View>
      ) : null}
    </View>
  );
}

/** The least height of a sheet sized to its content: iOS draws a shorter one shrunk, its last line cut. */
const SHEET_MIN = 200;

/** The boards' room under a sheet's pinned actions (or its content), to the screen's end. */
export const SHEET_FOOT = 28;

/**
 * A sheet's actions: side by side, equal halves 8 pt apart (Cancel / Run: each button takes
 * `flex: 1`), or `column`, stacked 8 pt apart (Continue over Scan the code instead), where no
 * button takes `flex: 1`: each keeps its own 44 pt.
 */
export function SheetButtons({ children, column }: { children: ReactNode; column?: boolean }) {
  const styles = useStyles();
  return <View style={column ? styles.column : styles.buttons}>{children}</View>;
}

const useStyles = makeStyles((colors) => ({
  fill: { backgroundColor: colors.sheet },
  grow: { flex: 1 },
  hidden: { opacity: 0 },
  // lists run to the sheet's edges (Rows.tsx), the rest keeps the page's margin
  body: { gap: 12, paddingHorizontal: space.lg },
  pinned: { paddingTop: 12, paddingHorizontal: space.lg },
  buttons: { flexDirection: "row", gap: 8 },
  column: { flexDirection: "column", gap: 8 },
}));
