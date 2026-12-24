import { Text, View } from "react-native";
import { fleet, useApp } from "@/runtime";
import type { LongLines } from "@/stores";
import { Icon } from "./Icon";
import { Segmented } from "./Rows";
import { CONTROL_FONT_SCALE, font, radius, makeStyles, useColors } from "./theme";

const MODES: readonly { value: LongLines; label: string }[] = [
  { value: "auto", label: "Auto" },
  { value: "wrap", label: "Wrap" },
  { value: "scroll", label: "Scroll" },
];

/**
 * The ⋯ menu's Long lines: what a block's lines wider than the screen do, on every pane. A choice
 * (the same one again too) ends the switches of single blocks, so it always shows. Absent over a
 * full-screen program, which has no blocks.
 */
export function LongLinesRow() {
  const colors = useColors();
  const styles = useStyles();
  const s = useApp();
  if (s.pane?.screen?.alt) return null;
  const { longLines, longLinesAsked } = s.settings;
  return (
    <View style={styles.row}>
      <View style={styles.head}>
        <Icon name="wrapLines" size={18} color={colors.textMuted} />
        <Text style={styles.label} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
          Long lines
        </Text>
      </View>
      <Segmented label="Long lines" options={MODES} value={longLines} onChange={(v) => void fleet.updateSettings({ longLines: v, longLinesAsked: longLinesAsked + 1 })} />
    </View>
  );
}

// a menu row (MoreMenu.tsx) of two lines: the label, then the choices over its whole width
const useStyles = makeStyles((colors) => ({
  row: { gap: 4, paddingTop: 12, paddingBottom: 4, paddingHorizontal: 12, borderRadius: radius.control, backgroundColor: colors.surface },
  head: { flexDirection: "row", alignItems: "center", gap: 10 },
  label: { ...font.labelSmall, flex: 1, color: colors.textBright },
}));
