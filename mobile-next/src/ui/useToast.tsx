import { Text, View } from "react-native";
import { ui, makeStyles } from "./theme";

/**
 * The toast (the identity's `.toast`): a 42 pt bone pill, radius 12, Geist 500 14 in the ink. The
 * pane screen places it under its context line.
 */
export function Toast({ text }: { text: string }) {
  const styles = useStyles();
  return (
    <View style={styles.shadow}>
      <Text style={styles.toast} accessibilityLiveRegion="polite">
        {text}
      </Text>
    </View>
  );
}

const useStyles = makeStyles((colors) => ({
  toast: {
    alignSelf: "center",
    fontFamily: ui(500),
    color: colors.onBone,
    fontSize: 14,
    lineHeight: 20,
    paddingVertical: 11,
    paddingHorizontal: 14,
    borderRadius: 12,
    overflow: "hidden",
    backgroundColor: colors.bone,
  },
  // the shadow is the wrapper's: a Text that clips its corners clips its shadow too
  shadow: {
    alignSelf: "center",
    borderRadius: 12,
    // 0 10 30 at .35
    shadowColor: "#000000",
    shadowOpacity: 0.35,
    shadowRadius: 15,
    shadowOffset: { width: 0, height: 10 },
    elevation: 8,
  },
}));
