import { useRef, useState, type ReactNode } from "react";
import { Modal, Platform, Pressable, ScrollView, StyleSheet, Text, useWindowDimensions, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { Icon, type IconName } from "./Icon";
import { font, makeStyles, radius, space, TEXT_FONT_SCALE, tint, TOUCH, useColors } from "./theme";
import { useCloseOnLock } from "./useCloseOnLock";

export interface TabMenuItem {
  icon: IconName;
  label: string;
  /** Absent: it cannot be done here (drawn dim, does nothing). */
  onPress?: () => void;
  destructive?: boolean;
}

/** Where a held tile stands in the window. */
export interface TileRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

/**
 * The tops of a held tile and of its menu between `top` and `bottom`: the tile where it is, the menu
 * under it, else over it, else the tile moved up by what the menu needs. Null: no room for both.
 */
export function menuPlace(from: TileRect, menu: number, top: number, bottom: number): { tile: number; menu: number } | null {
  const h = from.height;
  const at = Math.max(top, Math.min(from.y, bottom - h));
  if (at + h + space.md + menu <= bottom) return { tile: at, menu: at + h + space.md };
  if (at - space.md - menu >= top) return { tile: at, menu: at - space.md - menu };
  const up = bottom - menu - space.md - h;
  return up >= top ? { tile: up, menu: bottom - menu } : null;
}

/**
 * What a hold on a tab opens (the HigHoldNew board): the page dimmed, the tab's preview card, and its
 * menu under it: Open, Split Pane, the two moves, and Close Tab apart, last and red. A tile of the
 * grid is a preview already: it stays where it is, lit, with the menu beside it (`tile`). Every item
 * closes the menu first. Close Tab can ask in a sheet, so it waits until the menu is gone: iOS drops a
 * Modal presented over one still going away (keep it mounted, and turn `visible` off). `inSheet`: drawn
 * inside a presented sheet (over one iOS shows no second Modal).
 */
export function TabMenu({
  title,
  head,
  preview,
  tile,
  items,
  visible,
  onDismiss,
  inSheet,
}: {
  title: string;
  /** The tab's mark and state, beside its name. */
  head: { mark: ReactNode; state: ReactNode };
  /** What it shows now, on the terminal's ground; null: nothing known. */
  preview: ReactNode;
  /** The grid: the held tile's face and where it stands, in place of the card. */
  tile?: { face: ReactNode; from: TileRect };
  items: readonly TabMenuItem[];
  visible: boolean;
  onDismiss: () => void;
  inSheet?: boolean;
}) {
  const styles = useStyles();
  const colors = useColors();
  const insets = useSafeAreaInsets();
  const page = useWindowDimensions();
  // the menu's height: as designed, then as measured (larger text)
  const [tall, setTall] = useState(items.length * TOUCH + 10);
  const place = tile ? menuPlace(tile.from, tall, insets.top + space.sm, page.height - insets.bottom - space.sm) : null;
  useCloseOnLock(visible, onDismiss);
  const later = useRef<(() => void) | null>(null);
  const gone = () => {
    const fn = later.current;
    later.current = null;
    fn?.();
  };
  const item = (i: TabMenuItem, n: number) => (
    <Pressable
      key={i.label}
      accessibilityRole="menuitem"
      accessibilityLabel={i.label}
      accessibilityState={{ disabled: !i.onPress }}
      disabled={!i.onPress}
      onPress={() => {
        // only iOS tells when a Modal has gone
        const wait = !!i.destructive && !inSheet && Platform.OS === "ios";
        if (wait) later.current = i.onPress ?? null;
        onDismiss();
        if (!wait) i.onPress?.();
      }}
      style={({ pressed }) => [styles.item, n > 0 && styles.line, pressed && styles.pressed]}
    >
      <Text style={[styles.itemText, i.destructive && styles.red, !i.onPress && styles.off]} maxFontSizeMultiplier={TEXT_FONT_SCALE}>
        {i.label}
      </Text>
      <View style={!i.onPress && styles.off}>
        <Icon name={i.icon} size={20} color={i.destructive ? colors.error : colors.textBright} />
      </View>
    </Pressable>
  );
  const menu = (
    <View style={styles.menu} accessibilityRole="menu" accessibilityLabel={`Actions for ${title}`}>
      {items.filter((i) => !i.destructive).map(item)}
      <View style={styles.gap} />
      {items.filter((i) => i.destructive).map(item)}
    </View>
  );
  const beside = (t: NonNullable<typeof tile>, at: NonNullable<typeof place>) => {
    const { x, width } = t.from;
    // the menu starts at the tile's outer edge
    const side = x + width / 2 < page.width / 2 ? { left: x } : { right: page.width - x - width };
    return (
      <>
        <View style={[styles.lit, { left: x, top: at.tile, width }]} accessible accessibilityRole="header" accessibilityLabel={title}>
          {t.face}
        </View>
        <View style={[styles.beside, side, { top: at.menu }]} onLayout={(e) => setTall(e.nativeEvent.layout.height)}>
          {menu}
        </View>
      </>
    );
  };
  const body = (
    <View style={StyleSheet.absoluteFill} accessibilityViewIsModal onAccessibilityEscape={onDismiss}>
      <Pressable style={styles.scrim} accessibilityRole="button" accessibilityLabel="Close menu" onPress={onDismiss} />
      {tile && place ? (
        beside(tile, place)
      ) : (
        <ScrollView
          pointerEvents="box-none"
          alwaysBounceVertical={false}
          contentContainerStyle={[styles.content, { paddingTop: (inSheet ? 0 : insets.top) + space.lg, paddingBottom: insets.bottom + space.lg }]}
        >
          <Pressable style={styles.gone} accessible={false} onPress={onDismiss} />
          <View style={styles.card} accessible accessibilityRole="header" accessibilityLabel={title}>
            <View style={styles.head}>
              {head.mark}
              <Text style={styles.title} numberOfLines={2} maxFontSizeMultiplier={TEXT_FONT_SCALE}>
                {title}
              </Text>
              {head.state}
            </View>
            {preview ? <View style={styles.screen}>{preview}</View> : null}
          </View>
          {menu}
        </ScrollView>
      )}
    </View>
  );
  if (inSheet) return visible ? <View style={styles.over}>{body}</View> : null;
  return (
    <Modal transparent visible={visible} animationType="fade" onRequestClose={onDismiss} onDismiss={gone} statusBarTranslucent supportedOrientations={["portrait", "landscape"]}>
      {body}
    </Modal>
  );
}

const useStyles = makeStyles((colors) => ({
  over: { ...StyleSheet.absoluteFill, zIndex: 10 },
  scrim: { ...StyleSheet.absoluteFill, backgroundColor: tint(colors.camera, 0x99) },
  content: { flexGrow: 1, justifyContent: "center", alignItems: "flex-start", gap: space.md, paddingHorizontal: space.lg },
  // a tap beside the card and the menu closes them too
  gone: StyleSheet.absoluteFill,
  card: { alignSelf: "stretch", borderRadius: radius.menu, backgroundColor: colors.bg, overflow: "hidden" },
  head: { flexDirection: "row", alignItems: "center", gap: space.md, minHeight: 52, paddingVertical: 8, paddingHorizontal: 16 },
  title: { ...font.name, flex: 1, minWidth: 0, color: colors.textBright },
  // the tile over the dimmed page, on a lighter ground
  lit: { position: "absolute", borderRadius: radius.small, backgroundColor: colors.sheet },
  beside: { position: "absolute" },
  // as tall as its lines: one line is no empty screen
  screen: { paddingVertical: 12, paddingHorizontal: 16, backgroundColor: colors.terminal.ground },
  menu: { width: 250, maxWidth: "100%", borderRadius: radius.menu, borderWidth: 1, borderColor: colors.menuRim, backgroundColor: colors.menu, overflow: "hidden" },
  item: { minHeight: TOUCH, flexDirection: "row", alignItems: "center", justifyContent: "space-between", gap: space.md, paddingVertical: 8, paddingHorizontal: 16 },
  line: { borderTopWidth: 1, borderTopColor: colors.menuRim },
  itemText: { ...font.body, flexShrink: 1, color: colors.textBright },
  gap: { height: 8, backgroundColor: colors.surface },
  red: { color: colors.error },
  off: { opacity: 0.4 },
  pressed: { backgroundColor: colors.surface },
}));
