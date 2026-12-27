import { useRef, type ReactNode } from "react";
import { Modal, Platform, Pressable, ScrollView, StyleSheet, Text, View } from "react-native";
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

/**
 * What a hold on a tab opens (the HigHoldNew board): the page dimmed, the tab's preview card, and its
 * menu under it: Open, Split Pane, Move Up, Move Down, and Close Tab apart, last and red. Every item
 * closes the menu first. Close Tab can ask in a sheet, so it waits until the menu is gone: iOS drops a
 * Modal presented over one still going away (keep it mounted, and turn `visible` off). `inSheet`: drawn
 * inside a presented sheet (over one iOS shows no second Modal).
 */
export function TabMenu({
  title,
  head,
  preview,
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
  items: readonly TabMenuItem[];
  visible: boolean;
  onDismiss: () => void;
  inSheet?: boolean;
}) {
  const styles = useStyles();
  const colors = useColors();
  const insets = useSafeAreaInsets();
  useCloseOnLock(visible, onDismiss);
  const later = useRef<(() => void) | null>(null);
  const gone = () => {
    const fn = later.current;
    later.current = null;
    fn?.();
  };
  const item = (i: TabMenuItem, first: boolean) => (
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
      style={({ pressed }) => [styles.item, !first && styles.line, pressed && styles.pressed]}
    >
      <Text style={[styles.itemText, i.destructive && styles.red, !i.onPress && styles.off]} maxFontSizeMultiplier={TEXT_FONT_SCALE}>
        {i.label}
      </Text>
      <View style={!i.onPress && styles.off}>
        <Icon name={i.icon} size={20} color={i.destructive ? colors.error : colors.textBright} />
      </View>
    </Pressable>
  );
  const body = (
    <View style={StyleSheet.absoluteFill} accessibilityViewIsModal onAccessibilityEscape={onDismiss}>
      <Pressable style={styles.scrim} accessibilityRole="button" accessibilityLabel="Close menu" onPress={onDismiss} />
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
        <View style={styles.menu} accessibilityRole="menu" accessibilityLabel={`Actions for ${title}`}>
          {items.filter((i) => !i.destructive).map((i, n) => item(i, n === 0))}
          <View style={styles.gap} />
          {items.filter((i) => i.destructive).map((i, n) => item(i, n === 0))}
        </View>
      </ScrollView>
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
  screen: { minHeight: 101, justifyContent: "flex-end", paddingVertical: 12, paddingHorizontal: 16, backgroundColor: colors.terminal.ground },
  menu: { width: 250, maxWidth: "100%", borderRadius: radius.menu, borderWidth: 1, borderColor: colors.menuRim, backgroundColor: colors.menu, overflow: "hidden" },
  item: { minHeight: TOUCH, flexDirection: "row", alignItems: "center", justifyContent: "space-between", gap: space.md, paddingVertical: 8, paddingHorizontal: 16 },
  line: { borderTopWidth: 1, borderTopColor: colors.menuRim },
  itemText: { ...font.body, flexShrink: 1, color: colors.textBright },
  gap: { height: 8, backgroundColor: colors.surface },
  red: { color: colors.error },
  off: { opacity: 0.4 },
  pressed: { backgroundColor: colors.surface },
}));
