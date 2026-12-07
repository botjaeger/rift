import { useRouter } from "expo-router";
import { useCallback, useEffect, type ReactNode } from "react";
import { Platform, Pressable, Text, View } from "react-native";
import { Icon } from "./Icon";
import { ChevronTitle } from "./Screen";
import { CONTROL_FONT_SCALE, mono, ui, makeStyles, useColors } from "./theme";

/**
 * The one sheet header (the identity's `.shh`): the grabber, the "›" title (a header for screen
 * readers), a subtitle under it and the round ✕, always. On the web, where a sheet is a plain
 * page, Escape closes it too. `onClose` defaults to Back (Portals when there is nothing behind).
 */
export function SheetHeader({
  title,
  subtitle,
  subtitleColor,
  titleMono,
  subtitleMono,
  accessory,
  onClose,
  closeLabel = "Close",
}: {
  title: string;
  /** Text, or Text runs (Changes' "+12 −3" in their colours). */
  subtitle?: ReactNode;
  subtitleColor?: string;
  /** The title is a command or a path (a block's command, a file's name): cut at its start. */
  titleMono?: boolean;
  /** The subtitle is a path (Change folder's folder). */
  subtitleMono?: boolean;
  /** Beside the ✕ (a diff's line counts). */
  accessory?: ReactNode;
  onClose?: () => void;
  /** What the ✕ says when it does not close (a question's ✕ folds it). */
  closeLabel?: string;
}) {
  const colors = useColors();
  const styles = useStyles();
  const router = useRouter();
  const close = useCallback(() => {
    if (onClose) onClose();
    else if (router.canGoBack()) router.back();
    else router.replace("/");
  }, [onClose, router]);
  useEffect(() => {
    if (Platform.OS !== "web") return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented) return;
      e.preventDefault();
      close();
    };
    // capture: react-native-web's text fields stop their key events from bubbling
    document.addEventListener("keydown", onKey, true);
    return () => document.removeEventListener("keydown", onKey, true);
  }, [close]);
  return (
    <View>
      {/* the boards' 36 × 5 grabber, drawn here on every platform: the system's (`sheetGrabberVisible`) is off, iOS 27 draws a wider one */}
      <View style={styles.grabber} importantForAccessibility="no" accessibilityElementsHidden />

      <View style={styles.row}>
        <View style={styles.titles}>
          <ChevronTitle title={title} head={titleMono} />
          {subtitle ? (
            <Text
              style={[styles.subtitle, subtitleMono && styles.subtitleMono, subtitleColor ? { color: subtitleColor } : null]}
              numberOfLines={1}
              ellipsizeMode={subtitleMono ? "head" : "tail"}
              // beside the round ✕, as the title: past it the computer's name was cut to "On Alex's M…"
              maxFontSizeMultiplier={CONTROL_FONT_SCALE}
            >
              {subtitle}
            </Text>
          ) : null}
        </View>
        {accessory}
        {/* the 32 pt ✕, 44 to the touch */}
        <Pressable accessibilityRole="button" accessibilityLabel={closeLabel} onPress={close} hitSlop={6} style={({ pressed }) => [styles.close, pressed && styles.pressed]}>
          <Icon name="close" size={10} color={colors.textSoft} />
        </Pressable>
      </View>
    </View>
  );
}

const useStyles = makeStyles((colors) => ({
  // `.grab`: 36 × 5 in the line's colour, 8 pt over, 2 under
  grabber: { alignSelf: "center", width: 36, height: 5, borderRadius: 3, marginTop: 8, marginBottom: 2, backgroundColor: colors.hairline },
  // `.shh`: 10 pt over, 6 under, 16 pt in, 10 between, the ✕ at the top
  row: { flexDirection: "row", alignItems: "flex-start", gap: 10, paddingTop: 10, paddingBottom: 6, paddingHorizontal: 16 },
  titles: { flex: 1, minWidth: 0 },
  // `.shh p`: Geist 13, txt3, 3 pt under the title
  subtitle: { fontFamily: ui(400), color: colors.textMuted, fontSize: 13, lineHeight: 17, marginTop: 3 },
  subtitleMono: { fontFamily: mono, fontSize: 13 },
  // `.x`: a 32 pt circle on the raised ground
  close: { width: 32, height: 32, borderRadius: 16, backgroundColor: colors.raised, alignItems: "center", justifyContent: "center" },
  pressed: { opacity: 0.6 },
}));
