import { useRouter } from "expo-router";
import { useCallback, useEffect, type ReactNode } from "react";
import { Platform, Pressable, Text, View } from "react-native";
import { Icon } from "./Icon";
import { ChevronTitle, SHEET_TITLE_LINE as TITLE_LINE } from "./Screen";
import { CONTROL_FONT_SCALE, mono, ui, makeStyles, useColors } from "./theme";

/**
 * The one sheet header (consistency rule R2): the grabber, then the title on the left (Geist 600
 * 17, a header for screen readers) with a subtitle line under it, and "Done" on the right, the
 * accent's words with no fill (never a ✕). A sheet that drills down (Diff) has a round 36 pt ‹
 * before its title (`onBack`). A confirmation (Run this?, R3) has no Done (`done={false}`): its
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
  onClose,
  onBack,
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
  /** Before Done (a value the title needs beside it). */
  accessory?: ReactNode;
  /** Done (and Escape on the web). */
  onClose?: () => void;
  /** A drilled-down sheet's ‹: back to the sheet it came from (Diff to Changes). */
  onBack?: () => void;
  /** false: no Done (a confirmation sheet, R3: its Cancel closes it). */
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
      {/* the boards' 36 × 5 grabber, drawn here on every platform: the system's (`sheetGrabberVisible`) is off, iOS 27 draws a wider one */}
      <View style={styles.grabber} importantForAccessibility="no" accessibilityElementsHidden />

      <View style={styles.row}>
        {onBack ? (
          // R2: a drilled-down sheet's round 36 pt ‹, 44 to the touch
          <Pressable accessibilityRole="button" accessibilityLabel="Back" onPress={onBack} hitSlop={4} style={({ pressed }) => [styles.back, pressed && styles.pressed]}>
            <Icon name="back" size={15} color={colors.textBright} />
          </Pressable>
        ) : null}
        <View style={styles.titles}>
          <ChevronTitle title={title} head={titleMono} />
          {subtitle ? (
            <Text
              style={[styles.subtitle, subtitleMono && styles.subtitleMono, subtitleColor ? { color: subtitleColor } : null]}
              numberOfLines={subtitleLines}
              ellipsizeMode={subtitleMono ? "head" : "tail"}
              // beside Done, as the title: past it the computer's name was cut to "On Alex's M…"
              maxFontSizeMultiplier={CONTROL_FONT_SCALE}
            >
              {subtitle}
            </Text>
          ) : null}
        </View>
        {accessory}
        {done ? (
          // R2: "Done", the accent's words, no fill; 44 pt to the touch
          <Pressable accessibilityRole="button" accessibilityLabel="Done" onPress={close} hitSlop={{ top: 8, bottom: 8, left: 8, right: 8 }} style={({ pressed }) => [styles.done, pressed && styles.pressed]}>
            <Text style={styles.doneText} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
              Done
            </Text>
          </Pressable>
        ) : null}
      </View>
    </View>
  );
}

const useStyles = makeStyles((colors) => ({
  // `.grab`: 36 × 5, a step over the sheet, 8 pt over, 4 under
  grabber: { alignSelf: "center", width: 36, height: 5, borderRadius: 3, marginTop: 8, marginBottom: 4, backgroundColor: colors.switchOff },
  // `.sh`: 6 pt over, 10 under, 16 pt in, 10 between; ‹ and Done centred on the title's line, so
  // Done sits at one height on every sheet, with a line under the title or not (R2)
  row: { flexDirection: "row", alignItems: "flex-start", gap: 10, paddingTop: 6, paddingBottom: 10, paddingHorizontal: 16 },
  titles: { flex: 1, minWidth: 0 },
  // `.sh p`: Geist 13, muted, 2 pt under the title
  subtitle: { fontFamily: ui(400), color: colors.textMuted, fontSize: 13, lineHeight: 17, marginTop: 2 },
  subtitleMono: { fontFamily: mono, fontSize: 13 },
  // Done: Geist 600 15 in the accent, no fill, 28 pt tall (44 with its slop)
  done: { minHeight: 28, marginTop: (TITLE_LINE - 28) / 2, justifyContent: "center", paddingHorizontal: 2 },
  doneText: { fontFamily: ui(600), color: colors.accent, fontSize: 15 },
  // the drilled-down sheet's ‹: a 36 pt circle on the surface (R2)
  back: { width: 36, height: 36, marginTop: (TITLE_LINE - 36) / 2, borderRadius: 18, backgroundColor: colors.surface, alignItems: "center", justifyContent: "center" },
  pressed: { opacity: 0.6 },
}));
