import { useState, type ReactNode } from "react";
import { Modal, Pressable, ScrollView, Text, useWindowDimensions, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { Icon, type IconName } from "./Icon";
import { CONTROL_FONT_SCALE, font, radius, makeStyles, useColors } from "./theme";
import { useCloseOnLock } from "./useCloseOnLock";

/** The menu's width, and a tile's: two to a row, 6 pt apart, 8 pt in from the menu's edge. */
export const TILE_MENU_WIDTH = 268;
const MENU_PAD = 8;
const TILE_GAP = 6;
/** The least left free between the menu's far end and the screen's. */
const MENU_MARGIN = 8;
const TILE_WIDTH = (TILE_MENU_WIDTH - 2 * MENU_PAD - TILE_GAP) / 2;

export interface MenuPlace {
  top?: number;
  bottom?: number;
  left?: number;
  right?: number;
}

export interface MenuTile {
  icon: IconName;
  label: string;
  /** Absent: it cannot be done here (drawn dim, does nothing). */
  onPress?: () => void;
  destructive?: boolean;
  hint?: string;
}

/**
 * A menu of icon tiles hanging from a button: the pane's ⋯ (under it, with rows below the tiles)
 * and the composer's + (over it). Each item closes the menu, then does its thing; a tap outside
 * closes it. `at`: where it hangs, `top` and `bottom` from the window's edges, `left` and `right` from
 * the pages' (inside the phone's housing on its side). Taller than the room there, it scrolls. An item that opens the system's own page
 * (a photo picker) or a Modal (a question) waits for `onGone`: iOS drops what is presented over a menu still going away, so
 * such a menu stays mounted and turns `visible` off. It closes when the app locks.
 */
export function TileMenu({ label, at, tiles, onDismiss, visible = true, onGone, children }: { label: string; at: MenuPlace; tiles: readonly MenuTile[]; onDismiss: () => void; visible?: boolean; onGone?: () => void; children?: ReactNode }) {
  const colors = useColors();
  const styles = useStyles();
  const insets = useSafeAreaInsets();
  const { height } = useWindowDimensions();
  useCloseOnLock(visible, onDismiss);
  // the items' height once laid out (the border with them): a menu over a button near the screen's
  // top (the key panel open, the phone on its side) comes down over the button rather than show a sliver
  const [items, setItems] = useState(0);
  const bottom = at.bottom === undefined ? undefined : Math.max(insets.bottom, Math.min(at.bottom, height - insets.top - MENU_MARGIN - items));
  const place = {
    ...at,
    ...(bottom !== undefined && { bottom }),
    ...(at.left !== undefined && { left: at.left + insets.left }),
    ...(at.right !== undefined && { right: at.right + insets.right }),
    maxHeight: height - (at.top ?? insets.top) - (bottom ?? insets.bottom) - MENU_MARGIN,
  };
  return (
    <Modal transparent visible={visible} animationType="fade" onRequestClose={onDismiss} onDismiss={onGone} supportedOrientations={["portrait", "landscape"]}>
      <Pressable style={styles.backdrop} accessibilityLabel="Close menu" accessibilityRole="button" onPress={onDismiss} />
      <View style={[styles.menu, place]} accessibilityRole="menu" accessibilityLabel={label} accessibilityViewIsModal onAccessibilityEscape={onDismiss}>
        <ScrollView alwaysBounceVertical={false} contentContainerStyle={styles.content} onContentSizeChange={(_, h) => setItems(h + 2)}>
          <View style={styles.grid}>
            {tiles.map((t) => (
              <Pressable
                key={t.label}
                accessibilityRole="menuitem"
                accessibilityLabel={t.label}
                accessibilityHint={t.hint}
                accessibilityState={{ disabled: !t.onPress }}
                disabled={!t.onPress}
                onPress={() => {
                  onDismiss();
                  t.onPress?.();
                }}
                style={({ pressed }) => [styles.tile, !t.onPress && styles.disabled, pressed && styles.pressed]}
              >
                <Icon name={t.icon} size={20} color={t.destructive ? colors.error : t.icon === "add" ? colors.accent : colors.textBright} />
                {/* a half-width tile: its words shrink to fit, never "Close pa…" */}
                <Text style={[styles.tileText, t.destructive && styles.red]} numberOfLines={1} adjustsFontSizeToFit minimumFontScale={0.7} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
                  {t.label}
                </Text>
              </Pressable>
            ))}
          </View>
          {children}
        </ScrollView>
      </View>
    </Modal>
  );
}

const useStyles = makeStyles((colors) => ({
  backdrop: { position: "absolute", left: 0, right: 0, top: 0, bottom: 0 },
  menu: {
    position: "absolute",
    width: TILE_MENU_WIDTH,
    borderRadius: radius.menu,
    borderWidth: 1,
    borderColor: colors.menuRim,
    backgroundColor: colors.menu,
    shadowColor: "#000",
    shadowOpacity: colors.dark ? 0.5 : 0.15,
    shadowRadius: 20,
    shadowOffset: { width: 0, height: 12 },
    elevation: 12,
  },
  content: { padding: MENU_PAD - 1, gap: 8 },
  grid: { flexDirection: "row", flexWrap: "wrap", gap: TILE_GAP },
  tile: { width: TILE_WIDTH, gap: 8, padding: 12, borderRadius: radius.control, backgroundColor: colors.surface, alignItems: "flex-start" },
  tileText: { ...font.labelSmall, color: colors.textBright },
  red: { color: colors.error },
  disabled: { opacity: 0.4 },
  pressed: { opacity: 0.7 },
}));
