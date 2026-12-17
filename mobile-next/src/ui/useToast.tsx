import { Text, View } from "react-native";
import { Icon, type IconName } from "./Icon";
import { font, radius, makeStyles, useColors } from "./theme";

/** How long a toast stays (R11: the pane's, Home's, "Topic copied"). */
export const TOAST_MS = 1600;

/**
 * The toast, one style everywhere: what happened in a few words on the sheet's ground with a
 * hairline, 44 pt, an optional icon (the check when it confirms) before the words. Every screen
 * centres it 12 pt over its command line or the screen's bottom.
 */
export function Toast({ text, icon }: { text: string; icon?: IconName }) {
  const styles = useStyles();
  const colors = useColors();
  return (
    <View style={styles.shadow}>
      <View style={styles.toast} accessible accessibilityLabel={text} accessibilityLiveRegion="polite">
        {icon ? <Icon name={icon} size={16} color={icon === "check" ? colors.success : colors.textBright} /> : null}
        <Text style={styles.text}>{text}</Text>
      </View>
    </View>
  );
}

const useStyles = makeStyles((colors) => ({
  toast: {
    flexDirection: "row",
    alignItems: "center",
    gap: 8,
    minHeight: 44,
    paddingVertical: 8,
    paddingHorizontal: 12,
    borderRadius: radius.control,
    borderWidth: 1,
    borderColor: colors.menuRim,
    overflow: "hidden",
    backgroundColor: colors.menu,
  },
  text: { ...font.labelSmall, color: colors.textBright, flexShrink: 1 },
  // the shadow is the wrapper's: a view that clips its corners clips its shadow too; on the same
  // opaque ground, so Fabric draws the shadow from its shape (no "cannot calculate shadow" advice)
  shadow: {
    alignSelf: "center",
    borderRadius: radius.control,
    backgroundColor: colors.menu,
    shadowColor: "#000000",
    shadowOpacity: 0.3,
    shadowRadius: 12,
    shadowOffset: { width: 0, height: 6 },
    elevation: 8,
  },
}));
