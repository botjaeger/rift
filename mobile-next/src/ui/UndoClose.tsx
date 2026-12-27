import { useIsFocused, useRouter } from "expo-router";
import { useEffect, type ReactNode } from "react";
import { AccessibilityInfo, Pressable, Text, View } from "react-native";
import { closedText, UNDO_MS } from "@/closing";
import { fleet, useApp } from "@/runtime";
import { Icon } from "./Icon";
import { font, radius, TOUCH, makeStyles, useColors } from "./theme";

/**
 * "Closed “project3”" with Undo, for the 5 s the phone holds the close (fleet.ts `holdClose`), or why
 * a close did not happen; else `children`, the page's own toast. The page that has the focus shows
 * it, over its command line or its foot. Undo of the pane that was on screen opens it again.
 */
export function UndoClose({ replace, children }: { /** On a pane: the pane opened again takes its place. */ replace?: boolean; children?: ReactNode }) {
  const styles = useStyles();
  const colors = useColors();
  const router = useRouter();
  const focused = useIsFocused();
  const s = useApp();
  const held = s.closing?.find((c) => !c.sent) ?? null;
  const failed = s.closeFailed ?? null;
  const words = !focused ? null : held ? closedText(held.title) : failed;
  const undo = held !== null;
  useEffect(() => {
    if (words) AccessibilityInfo.announceForAccessibility(undo ? `${words}. Undo is there for 5 seconds.` : words);
  }, [words, undo]);
  // why a close did not happen stays as long, from when it is seen
  const seen = focused && !held && failed !== null;
  useEffect(() => {
    if (!seen) return;
    const t = setTimeout(() => fleet.clearCloseFailed(), UNDO_MS);
    return () => clearTimeout(t);
  }, [seen, failed]);
  if (words === null) return children ?? null;
  const back = () => {
    const c = fleet.undoClose();
    if (!c?.shown) return;
    const to = { pathname: "/host/[key]/pane/[id]", params: { key: c.host, id: String(c.pane) } } as const;
    if (replace) router.replace(to);
    else router.push(to);
  };
  return (
    <View style={styles.shadow}>
      <View style={[styles.bar, !undo && styles.told]} accessible={!undo} accessibilityLabel={undo ? undefined : words}>
        <Icon name={undo ? "check" : "warning"} size={16} color={undo ? colors.success : colors.error} />
        <Text style={styles.text}>{words}</Text>
        {undo ? (
          <Pressable accessibilityRole="button" accessibilityLabel="Undo" accessibilityHint={`Opens ${held!.title} again`} onPress={back} style={({ pressed }) => [styles.undo, pressed && styles.pressed]}>
            <Text style={styles.undoText}>Undo</Text>
          </Pressable>
        ) : null}
      </View>
    </View>
  );
}

const useStyles = makeStyles((colors) => ({
  // the whole width between the page's margins, 52 pt (the HigUndoNew board); the ground and shadow are the toast's
  shadow: { alignSelf: "stretch", borderRadius: radius.control, backgroundColor: colors.menu, shadowColor: "#000000", shadowOpacity: 0.3, shadowRadius: 12, shadowOffset: { width: 0, height: 6 }, elevation: 8 },
  bar: { minHeight: 52, flexDirection: "row", alignItems: "center", gap: 8, paddingLeft: 16, paddingRight: 4, borderRadius: radius.control, borderWidth: 1, borderColor: colors.menuRim, backgroundColor: colors.menu, overflow: "hidden" },
  // no Undo at its end
  told: { paddingRight: 16 },
  text: { ...font.bodySmall, flex: 1, minWidth: 0, paddingVertical: 8, color: colors.textBright },
  undo: { minWidth: TOUCH, minHeight: TOUCH, paddingHorizontal: 12, alignItems: "center", justifyContent: "center" },
  undoText: { ...font.label, color: colors.accent },
  pressed: { opacity: 0.7 },
}));
