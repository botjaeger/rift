import { useRef, useState, type ComponentRef } from "react";
import { Modal, Pressable, Text, View } from "react-native";
import { HOME_FILTERS, type HomeFilter } from "@/allTabs";
import { spokenLabel } from "./format";
import { Icon } from "./Icon";
import { StatusMark } from "./StatusMark";
import { TEXT_FONT_SCALE, font, radius, TOUCH, makeStyles, useColors } from "./theme";
import { useCloseOnLock } from "./useCloseOnLock";

/**
 * Home's filter: the one in use with its count, a menu of the states some tab is in under it. A
 * state no tab is in is left out, unless it is the one chosen. No `onChange`: the count alone (the
 * computer does not answer, so no state is known).
 */
export function FilterMenu({ value, counts, onChange }: { value: HomeFilter; counts: Record<HomeFilter, number>; onChange?: (v: HomeFilter) => void }) {
  const colors = useColors();
  const styles = useStyles();
  const button = useRef<ComponentRef<typeof View>>(null);
  // where the menu hangs; null: shut
  const [at, setAt] = useState<{ left: number; top: number } | null>(null);
  useCloseOnLock(at !== null, () => setAt(null));
  const shown = HOME_FILTERS.filter((f) => f.filter === "all" || f.filter === value || counts[f.filter] > 0);
  const current = HOME_FILTERS.find((f) => f.filter === value)!;
  return (
    <View ref={button} collapsable={false}>
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={`Show ${current.text}, ${counts[value]}`}
        accessibilityHint={onChange ? "Chooses which tabs are listed" : undefined}
        disabled={!onChange}
        accessibilityState={{ expanded: at !== null }}
        onPress={() => button.current?.measureInWindow((x, y, _w, h) => setAt({ left: x, top: y + h + 4 }))}
        style={({ pressed }) => [styles.button, (pressed || at !== null) && styles.pressed]}
      >
        <Text style={styles.word} maxFontSizeMultiplier={TEXT_FONT_SCALE}>
          {current.text}
        </Text>
        <Text style={styles.count} maxFontSizeMultiplier={TEXT_FONT_SCALE}>{`· ${counts[value]}`}</Text>
        {onChange ? <Icon name={at ? "chevronUp" : "chevronDown"} size={16} color={at ? colors.accent : colors.textMuted} /> : null}
      </Pressable>
      {at ? (
        <Modal transparent visible animationType="fade" onRequestClose={() => setAt(null)} supportedOrientations={["portrait", "landscape"]}>
          <Pressable style={styles.backdrop} accessibilityRole="button" accessibilityLabel="Close menu" onPress={() => setAt(null)} />
          <View style={[styles.menu, at]} accessibilityRole="menu" accessibilityLabel="Filter tabs by state" accessibilityViewIsModal onAccessibilityEscape={() => setAt(null)}>
            {shown.map((f) => {
              const on = f.filter === value;
              return (
                <Pressable
                  key={f.filter}
                  accessibilityRole="menuitem"
                  accessibilityLabel={spokenLabel(f.text, String(counts[f.filter]))}
                  accessibilityState={{ selected: on }}
                  onPress={() => {
                    setAt(null);
                    onChange?.(f.filter);
                  }}
                  style={({ pressed }) => [styles.option, (on || pressed) && styles.pressed]}
                >
                  <View style={styles.mark}>
                    {f.filter !== "all" ? <StatusMark kind={f.filter} still /> : on ? <Icon name="check" size={16} color={colors.accent} /> : null}
                  </View>
                  <Text style={[styles.word, styles.grow]} maxFontSizeMultiplier={TEXT_FONT_SCALE}>
                    {f.text}
                  </Text>
                  {on && f.filter !== "all" ? <Icon name="check" size={16} color={colors.accent} /> : null}
                  <Text style={styles.count} maxFontSizeMultiplier={TEXT_FONT_SCALE}>
                    {counts[f.filter]}
                  </Text>
                </Pressable>
              );
            })}
          </View>
        </Modal>
      ) : null}
    </View>
  );
}

const useStyles = makeStyles((colors) => ({
  button: { minHeight: TOUCH, flexDirection: "row", alignItems: "center", gap: 4, paddingHorizontal: 8, borderRadius: radius.small },
  pressed: { backgroundColor: colors.surface },
  word: { ...font.labelSmall, color: colors.textBright },
  grow: { flex: 1 },
  count: { ...font.mono, color: colors.textMuted, fontVariant: ["tabular-nums"] },
  backdrop: { position: "absolute", left: 0, right: 0, top: 0, bottom: 0 },
  menu: {
    position: "absolute",
    width: 240,
    paddingVertical: 4,
    borderRadius: radius.control,
    borderWidth: 1,
    borderColor: colors.menuRim,
    backgroundColor: colors.menu,
    shadowColor: "#000",
    shadowOpacity: colors.dark ? 0.5 : 0.15,
    shadowRadius: 20,
    shadowOffset: { width: 0, height: 12 },
    elevation: 12,
  },
  option: { minHeight: TOUCH, flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 12 },
  mark: { width: 16 },
}));
