import { useEffect, useState } from "react";
import { Pressable, Text, View, type AccessibilityActionEvent } from "react-native";
import { keptZoom, onKeptZoom, setKeptZoom, ZOOM_MAX, ZOOM_MIN, zoomPercent, zoomStep } from "@/paneView";
import { NavRow, RowIcon } from "./Rows";
import { CONTROL_FONT_SCALE, makeStyles, TOUCH, ui, useStacked } from "./theme";

/**
 * This pane's Text size over a full-screen program (the UxThisPane board: "Text size  100 %  ›";
 * pinch stays): tapping the row shows − / the size / + and Reset under it. They change the zoom a
 * pinch changes, within its bounds, kept for the app's run the same way (`setKeptZoom`), so the
 * screen behind the sheet follows at once. For a screen reader the size is one adjustable control
 * (swipe up or down); Reset is its own button.
 */
export function TextSizeMenu({ first }: { first?: boolean }) {
  const styles = useStyles();
  // at the accessibility text sizes Reset goes under the stepper when it has no room
  const stacked = useStacked();
  const [open, setOpen] = useState(false);
  const [zoom, setZoom] = useState(keptZoom.value);
  // a pinch while the sheet is open (or another view) moves the size shown here too
  useEffect(() => onKeptZoom(setZoom), []);
  const change = (z: number) => setZoom(setKeptZoom(z));
  const percent = zoomPercent(zoom);
  const onAction = (e: AccessibilityActionEvent) => {
    if (e.nativeEvent.actionName === "increment") change(zoomStep(zoom, 1));
    else if (e.nativeEvent.actionName === "decrement") change(zoomStep(zoom, -1));
  };
  return (
    <View>
      <NavRow
        first={first}
        leading={<RowIcon name="textSize" />}
        label="Text size"
        value={percent}
        expanded={open}
        hint="Pinch the screen, or here"
        accessibilityLabel={`Text size, ${percent}`}
        onPress={() => setOpen((o) => !o)}
      />
      {open ? (
        <View style={[styles.controls, stacked && styles.controlsStacked]}>
          <View
            accessible
            accessibilityRole="adjustable"
            accessibilityLabel="Text size"
            accessibilityValue={{ min: Math.round(ZOOM_MIN * 100), max: Math.round(ZOOM_MAX * 100), now: Math.round(zoom * 100), text: percent }}
            accessibilityActions={[{ name: "increment" }, { name: "decrement" }]}
            onAccessibilityAction={onAction}
            style={styles.stepper}
          >
            <Pressable
              accessibilityRole="button"
              accessibilityLabel="Smaller text"
              disabled={zoom <= ZOOM_MIN}
              accessibilityState={{ disabled: zoom <= ZOOM_MIN }}
              onPress={() => change(zoomStep(zoom, -1))}
              hitSlop={6}
              style={({ pressed }) => [styles.step, zoom <= ZOOM_MIN && styles.off, pressed && styles.pressed]}
            >
              <Text style={styles.glyph} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>−</Text>
            </Pressable>
            <Text style={styles.size} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>{percent}</Text>
            <Pressable
              accessibilityRole="button"
              accessibilityLabel="Larger text"
              disabled={zoom >= ZOOM_MAX}
              accessibilityState={{ disabled: zoom >= ZOOM_MAX }}
              onPress={() => change(zoomStep(zoom, 1))}
              hitSlop={6}
              style={({ pressed }) => [styles.step, zoom >= ZOOM_MAX && styles.off, pressed && styles.pressed]}
            >
              <Text style={styles.glyph} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>+</Text>
            </Pressable>
          </View>
          <Pressable
            accessibilityRole="button"
            accessibilityLabel="Reset text size"
            accessibilityHint="Back to 100%"
            disabled={zoom === 1}
            accessibilityState={{ disabled: zoom === 1 }}
            onPress={() => change(1)}
            style={({ pressed }) => [styles.reset, zoom === 1 && styles.off, pressed && styles.pressed]}
          >
            <Text style={styles.resetText} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>Reset</Text>
          </Pressable>
        </View>
      ) : null}
    </View>
  );
}

const useStyles = makeStyles((colors) => ({
  pressed: { opacity: 0.7 },
  off: { opacity: 0.4 },
  // under the row, lined up with its label (14 in, the 30 pt tile, 12 between): − size + then Reset
  controls: { flexDirection: "row", alignItems: "center", gap: 10, paddingLeft: 56, paddingRight: 14, paddingBottom: 10 },
  // at the accessibility text sizes: from the row's edge, Reset under the stepper when it has no room
  controlsStacked: { paddingLeft: 14, flexWrap: "wrap" },
  stepper: { flexDirection: "row", alignItems: "center", gap: 8 },
  // the terminal view's zoom buttons (32 pt round, the hit slop makes 44)
  step: { width: 32, height: 32, borderRadius: 16, borderWidth: 1, borderColor: colors.borderStrong, alignItems: "center", justifyContent: "center" },
  glyph: { fontFamily: ui(400), color: colors.textBright, fontSize: 16 },
  size: { fontFamily: ui(500), color: colors.textBright, fontSize: 14, minWidth: 44, textAlign: "center", fontVariant: ["tabular-nums"] },
  reset: { minHeight: TOUCH, justifyContent: "center", paddingHorizontal: 12, marginLeft: "auto" },
  resetText: { fontFamily: ui(500), color: colors.textBright, fontSize: 14 },
}));
