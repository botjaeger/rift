import { Text, View } from "react-native";
import { Icon, type IconName } from "./Icon";
import { ui, makeStyles, useColors } from "./theme";

/**
 * The toast (the boards' `.toast`): a 40 pt pill in the bright text's tone, radius 10, 14 pt in,
 * Geist 500 14 in the page's ink, an optional 15 pt icon 10 pt before the words. The pane screen
 * places it under its header.
 */
export function Toast({ text, icon }: { text: string; icon?: IconName }) {
  const styles = useStyles();
  const colors = useColors();
  return (
    <View style={styles.shadow}>
      <View style={styles.toast} accessible accessibilityLabel={text} accessibilityLiveRegion="polite">
        {icon ? <Icon name={icon} size={15} color={colors.onBone} /> : null}
        <Text style={styles.text}>{text}</Text>
      </View>
    </View>
  );
}

const useStyles = makeStyles((colors) => ({
  toast: {
    flexDirection: "row",
    alignItems: "center",
    gap: 10,
    minHeight: 40,
    paddingHorizontal: 14,
    borderRadius: 10,
    overflow: "hidden",
    backgroundColor: colors.bone,
  },
  text: { fontFamily: ui(500), color: colors.onBone, fontSize: 14, lineHeight: 20, flexShrink: 1 },
  // the shadow is the wrapper's: a view that clips its corners clips its shadow too
  shadow: {
    alignSelf: "center",
    borderRadius: 10,
    // 0 10 30 at .35
    shadowColor: "#000000",
    shadowOpacity: 0.35,
    shadowRadius: 15,
    shadowOffset: { width: 0, height: 10 },
    elevation: 8,
  },
}));
