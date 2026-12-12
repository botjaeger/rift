import { Text, View } from "react-native";
import { Icon, type IconName } from "./Icon";
import { ui, makeStyles, useColors } from "./theme";

/** How long a toast stays (R11: the pane's, Home's, "Topic copied"). */
export const TOAST_MS = 1600;

/**
 * The toast, one style everywhere (R11): a neutral pill (the menu's opaque ground, fully round), 36 pt,
 * 14 pt in, Geist 500 13 in the bright text, an optional 14 pt icon (the check when it confirms)
 * 8 pt before the words. Every screen centres it 12 pt over its command line or the screen's bottom.
 */
export function Toast({ text, icon }: { text: string; icon?: IconName }) {
  const styles = useStyles();
  const colors = useColors();
  return (
    <View style={styles.shadow}>
      <View style={styles.toast} accessible accessibilityLabel={text} accessibilityLiveRegion="polite">
        {icon ? <Icon name={icon} size={14} color={colors.textBright} /> : null}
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
    minHeight: 36,
    paddingHorizontal: 14,
    borderRadius: 18,
    overflow: "hidden",
    backgroundColor: colors.menu,
  },
  text: { fontFamily: ui(500), color: colors.textBright, fontSize: 13, lineHeight: 18, flexShrink: 1 },
  // the shadow is the wrapper's: a view that clips its corners clips its shadow too; on the same
  // opaque ground, so Fabric draws the shadow from its shape (no "cannot calculate shadow" advice)
  shadow: {
    alignSelf: "center",
    borderRadius: 18,
    backgroundColor: colors.menu,
    // 0 10 30 at .35
    shadowColor: "#000000",
    shadowOpacity: 0.35,
    shadowRadius: 15,
    shadowOffset: { width: 0, height: 10 },
    elevation: 8,
  },
}));
