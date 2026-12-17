import { useEffect, useState } from "react";
import { Text, View, type AccessibilityActionEvent } from "react-native";
import { keptZoom, onKeptZoom, setKeptZoom, ZOOM_MAX, ZOOM_MIN, zoomPercent, zoomStep } from "@/paneView";
import { Button } from "./Button";
import { NavRow } from "./Rows";
import { CONTROL_FONT_SCALE, font, space, makeStyles } from "./theme";

/**
 * This pane's Text size over a full-screen program (a pinch does it too): tapping the row shows a row under it, − the
 * size + and Reset, centred. They change the zoom a pinch changes, within its bounds, kept for the
 * app's run the same way (`setKeptZoom`), so the screen behind the sheet follows at once. For a
 * screen reader the size is one adjustable control (swipe up or down); Reset is its own button.
 */
export function TextSizeMenu() {
  const styles = useStyles();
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
        label="Text size"
        detail="Pinch the screen, or here"
        value={percent}
        monoValue
        expanded={open}
        // › only while it is closed
        chevron={!open}
        accessibilityLabel={`Text size, ${percent}`}
        hint="Pinch the screen, or here"
        onPress={() => setOpen((o) => !o)}
      />
      {open ? (
        // under it: − the size + and Reset, centred
        <View style={styles.controls}>
          <View
            accessible
            accessibilityRole="adjustable"
            accessibilityLabel="Text size"
            accessibilityValue={{ min: Math.round(ZOOM_MIN * 100), max: Math.round(ZOOM_MAX * 100), now: Math.round(zoom * 100), text: percent }}
            accessibilityActions={[{ name: "increment" }, { name: "decrement" }]}
            onAccessibilityAction={onAction}
            style={styles.stepper}
          >
            <Button size="small" label="−" accessibilityLabel="Smaller text" disabled={zoom <= ZOOM_MIN} onPress={() => change(zoomStep(zoom, -1))} style={styles.step} />
            <Text style={styles.size} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
              {percent}
            </Text>
            <Button size="small" label="+" accessibilityLabel="Larger text" disabled={zoom >= ZOOM_MAX} onPress={() => change(zoomStep(zoom, 1))} style={styles.step} />
          </View>
          <Button size="small" variant="secondaryAccent" label="Reset" accessibilityLabel="Reset text size" accessibilityHint="Back to 100%" disabled={zoom === 1} onPress={() => change(1)} />
        </View>
      ) : null}
    </View>
  );
}

const useStyles = makeStyles((colors) => ({
  controls: {
    flexDirection: "row",
    flexWrap: "wrap",
    alignItems: "center",
    justifyContent: "center",
    gap: space.md,
    minHeight: 52,
    paddingVertical: 8,
    paddingHorizontal: space.lg,
  },
  stepper: { flexDirection: "row", alignItems: "center", gap: space.md },
  step: { width: 52 },
  size: { ...font.mono, color: colors.textBright, width: 60, textAlign: "center" },
}));
