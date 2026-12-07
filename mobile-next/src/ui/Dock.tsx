import type { ComponentProps, ReactNode } from "react";
import { Pressable, Text, View, type AccessibilityActionEvent } from "react-native";
import { Icon } from "./Icon";
import { needYou } from "./needYou";
import { mix } from "./palette";
import { glyph } from "./Screen";
import { TabBar } from "./TabBar";
import { CONTROL_FONT_SCALE, monoBold, makeStyles, useColors } from "./theme";

/**
 * The pane's one dock at the bottom (the UxPane board): its top bar, the All tabs grid with the
 * count of tabs that need you on every computer (a hold: New tab, the UxNew board), the tab
 * switcher and ⋯ (This pane, the UxThisPane board); then what the
 * pane takes below it (the message box and its keys, or a question card). While the keyboard is up
 * the bar goes and the rest sits on the keyboard (the UxKbd board).
 */
export function Dock({
  switcher,
  need,
  onAll,
  onNewTab,
  onMore,
  moreExpanded,
  hideBar,
  bottomInset = 0,
  children,
}: {
  /** The switcher's props; null: no tab known (the bar keeps the grid and ⋯). */
  switcher: ComponentProps<typeof TabBar> | null;
  /** Tabs that need you, on every paired computer. */
  need: number;
  /** All tabs (the All tabs sheet). */
  onAll: () => void;
  /** A hold on the grid: the New sheet on New tab; absent, the grid has no hold (no tab can open). */
  onNewTab?: () => void;
  /** This pane (the This pane sheet). */
  onMore: () => void;
  moreExpanded: boolean;
  /** The keyboard is up, or no room (landscape): no bar. */
  hideBar: boolean;
  /** Under the dock when nothing below the bar takes the home indicator's inset itself. */
  bottomInset?: number;
  children?: ReactNode;
}) {
  const colors = useColors();
  const styles = useStyles();
  if (hideBar && !children) return null;
  // the grid's hold, for a screen reader too
  const onGridAction = (e: AccessibilityActionEvent) => {
    if (e.nativeEvent.actionName === "newTab") onNewTab?.();
  };
  return (
    <View style={[styles.dock, { paddingBottom: bottomInset }]}>
      {hideBar ? null : (
        <View style={styles.bar}>
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={need > 0 ? `All tabs, ${needYou(need)}` : "All tabs"}
            accessibilityHint={onNewTab ? "Hold for a new tab" : undefined}
            accessibilityActions={onNewTab ? [{ name: "newTab", label: "New tab" }] : undefined}
            onAccessibilityAction={onNewTab ? onGridAction : undefined}
            onPress={onAll}
            onLongPress={onNewTab}
            style={({ pressed }) => [styles.square, need > 0 && { borderColor: mix(colors.hairline, colors.warning, 0.55) }, pressed && styles.pressed]}
          >
            <Icon name="grid" size={glyph(20, 18)} color={need > 0 ? colors.warning : colors.textSoft} />
            {need > 0 ? (
              <View style={styles.badge} importantForAccessibility="no" accessibilityElementsHidden>
                <Text style={styles.badgeText} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
                  {need > 99 ? "99+" : need}
                </Text>
              </View>
            ) : null}
          </Pressable>
          {switcher ? <TabBar {...switcher} /> : <View style={styles.flex} />}
          <Pressable
            accessibilityRole="button"
            accessibilityLabel="This pane"
            accessibilityHint="Its folder, search, settings, split and close"
            accessibilityState={{ expanded: moreExpanded }}
            onPress={onMore}
            style={({ pressed }) => [styles.square, pressed && styles.pressed]}
          >
            <Icon name="more" size={glyph(20, 19)} color={colors.textSoft} />
          </Pressable>
        </View>
      )}
      {children}
    </View>
  );
}

// `.dock`: 6 pt in at the sides and top, 6 between its rows; `.sq`: 52 pt, radius 14; `.badge`: 17 pt amber, 6 over the corner
const useStyles = makeStyles((colors) => ({
  dock: { backgroundColor: colors.bg, paddingHorizontal: 6, paddingTop: 6, gap: 6 },
  bar: { flexDirection: "row", alignItems: "center", gap: 6, height: 52 },
  flex: { flex: 1 },
  square: {
    width: 52,
    height: 52,
    borderRadius: 14,
    borderWidth: 1,
    borderColor: colors.hairline,
    backgroundColor: colors.surface,
    alignItems: "center",
    justifyContent: "center",
  },
  badge: {
    position: "absolute",
    top: -6,
    right: -6,
    minWidth: 17,
    height: 17,
    paddingHorizontal: 4,
    borderRadius: 9,
    backgroundColor: colors.warning,
    alignItems: "center",
    justifyContent: "center",
  },
  badgeText: { fontFamily: monoBold, color: colors.onAccent, fontSize: 10.5 },
  pressed: { opacity: 0.7 },
}));
