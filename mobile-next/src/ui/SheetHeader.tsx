import { useRouter } from "expo-router";
import { useCallback, useEffect, type ReactNode } from "react";
import { Platform, Pressable, Text, View } from "react-native";
import { Icon } from "./Icon";
import { ChevronTitle, type TitleActions } from "./Screen";
import { TEXT_FONT_SCALE, font, radius, TOUCH, makeStyles, useColors } from "./theme";

/**
 * The one sheet header: the title on the left (Geist 600 16, a header for screen readers) with a
 * subtitle line under it, ✕ on the right, a hairline under both. A sheet that drills down (Diff)
 * has a ‹ before its title (`onBack`). A confirmation (Run this?) has no ✕ (`done={false}`): its
 * Cancel is pinned at its foot. On the web, where a sheet is a plain page, Escape closes it too.
 * `onClose` defaults to Back (Portals when there is nothing behind).
 */
export function SheetHeader({
  title,
  subtitle,
  subtitleColor,
  titleMono,
  subtitleMono,
  subtitleLines = 1,
  accessory,
  titleActions,
  onClose,
  onBack,
  backLabel = "Back",
  done = true,
}: {
  title: string;
  /** Text, or Text runs (Changes' "+12 −3" in their colours). */
  subtitle?: ReactNode;
  subtitleColor?: string;
  /** The title is a command or a path (a block's command, a file's name): cut at its start. */
  titleMono?: boolean;
  /** The subtitle is a path (Change folder's folder). */
  subtitleMono?: boolean;
  /**
   * The lines the subtitle may take before it is cut: 1 (a name, a path); 2 for a sentence (Time on
   * this tab's "1 h 12 min on this tab. Counts only while…", Docker's "Tap a service to follow its
   * logs · runs docker compose logs in api": the TimeOnTab and Docker boards wrap it).
   */
  subtitleLines?: number;
  /** Before ✕ (a value the title needs beside it). */
  accessory?: ReactNode;
  /** What a screen reader can do on the title (Tabs: refresh). */
  titleActions?: TitleActions;
  /** ✕ (and Escape on the web). */
  onClose?: () => void;
  /** A drilled-down sheet's ‹: back to the sheet it came from (Diff to Changes). */
  onBack?: () => void;
  /** Where ‹ leads ("Back to This Pane"). */
  backLabel?: string;
  /** false: no ✕ (a confirmation sheet: its Cancel closes it). */
  done?: boolean;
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
      <View style={[styles.row, onBack && styles.rowBack, !done && styles.rowPlain]}>
        {onBack ? (
          <Pressable accessibilityRole="button" accessibilityLabel={backLabel} onPress={onBack} style={({ pressed }) => [styles.button, styles.back, pressed && styles.pressed]}>
            <Icon name="back" size={20} color={colors.textBright} />
          </Pressable>
        ) : null}
        <View style={styles.titles}>
          <ChevronTitle title={title} head={titleMono} actions={titleActions} />
          {subtitle ? (
            <Text
              style={[styles.subtitle, subtitleMono && styles.subtitleMono, subtitleColor ? { color: subtitleColor } : null]}
              numberOfLines={subtitleLines}
              ellipsizeMode={subtitleMono ? "head" : "tail"}
              // beside ✕, as the title: past it the computer's name was cut to "On Alex's M…"
              maxFontSizeMultiplier={TEXT_FONT_SCALE}
            >
              {subtitle}
            </Text>
          ) : null}
        </View>
        {accessory}
        {done ? (
          <Pressable accessibilityRole="button" accessibilityLabel="Close" onPress={close} style={({ pressed }) => [styles.button, pressed && styles.pressed]}>
            <Icon name="close" size={20} color={colors.textMuted} />
          </Pressable>
        ) : null}
      </View>
    </View>
  );
}

const useStyles = makeStyles((colors) => ({
  row: { flexDirection: "row", alignItems: "center", gap: 4, minHeight: 60, paddingLeft: 20, paddingRight: 8, paddingVertical: 8, borderBottomWidth: 1, borderBottomColor: colors.hairline },
  rowBack: { paddingLeft: 8 },
  // a confirmation: no line under the title, its words follow
  rowPlain: { borderBottomWidth: 0, paddingRight: 20, paddingTop: 20 },
  titles: { flex: 1, minWidth: 0 },
  subtitle: { ...font.bodySmall, color: colors.textMuted },
  subtitleMono: { ...font.mono },
  button: { width: TOUCH, height: TOUCH, borderRadius: radius.control, alignItems: "center", justifyContent: "center" },
  back: {},
  pressed: { backgroundColor: colors.surface },
}));
