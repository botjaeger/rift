import { useLocalSearchParams } from "expo-router";
import { useEffect, useRef, useState } from "react";
import { AccessibilityInfo, Pressable, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import {
  DEFAULT_KEY_SETS,
  KEY_SET_NAMES,
  KEY_SET_TITLES,
  MAX_ROW_KEYS,
  ROW_FULL,
  ROW_PALETTE,
  controlKey,
  keyName,
  toggleRowKey,
  type KeySetName,
} from "@/controlKeys";
import { fleet, useApp } from "@/runtime";
import { Button } from "@/ui/Button";
import { KeyCap } from "@/ui/ControlRow";
import { Icon } from "@/ui/Icon";
import { PageGroup, RowCard, Segmented, SettingsPage, SwitchRow } from "@/ui/Rows";
import { SaveError } from "@/ui/SaveError";
import { keyRowStatus, TOAST_BOTTOM } from "@/ui/settingsText";
import { CONTROL_FONT_SCALE, font, makeStyles, radius, space, TOUCH, useColors } from "@/ui/theme";
import { Toast } from "@/ui/useToast";

/**
 * Keys (Settings › Keys; the key panel's Edit row and a hold on a key open it on that pane's set):
 * which of the three key rows, then the row as the pane draws it: the arrow key, six places and fn
 * (both fixed). A tap on a key in the row takes it out; one on a key below adds it at the end, or
 * takes it out when the row has it; a seventh is refused with a toast. Every change is saved at once.
 */
export default function ControlKeysScreen() {
  const colors = useColors();
  const styles = useStyles();
  const insets = useSafeAreaInsets();
  const s = useApp();
  const params = useLocalSearchParams<{ set?: string }>();
  const [keySet, setKeySet] = useState<KeySetName>(KEY_SET_NAMES.find((n) => n === params.set) ?? "shell");
  const title = KEY_SET_TITLES[keySet];
  const ids = s.settings.keySets[keySet].filter((id) => controlKey(id) !== undefined);
  const full = ids.length >= MAX_ROW_KEYS;
  const defaults = DEFAULT_KEY_SETS[keySet];
  const isDefault = ids.length === defaults.length && ids.every((id, i) => id === defaults[i]);
  const [toast, setToast] = useState("");
  const toastTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  useEffect(() => () => clearTimeout(toastTimer.current), []);
  const say = (text: string) => {
    clearTimeout(toastTimer.current);
    setToast(text);
    // iOS reads no live region
    AccessibilityInfo.announceForAccessibility(text);
    toastTimer.current = setTimeout(() => setToast(""), 2000);
  };
  const save = (next: string[]) => void fleet.updateSettings({ keySets: { ...s.settings.keySets, [keySet]: next } });
  const tap = (id: string) => {
    const r = toggleRowKey(ids, id);
    if (r.full) return say(ROW_FULL);
    save(r.ids);
  };

  return (
    <View style={styles.fill}>
      <SettingsPage title="Keys" notice={<SaveError />}>
        <View style={styles.editor}>
          <Segmented label="Key row for" options={KEY_SET_NAMES.map((n) => ({ value: n, label: KEY_SET_TITLES[n] }))} value={keySet} onChange={setKeySet} />
          {/* the row as the pane draws it */}
          <View style={styles.slots} accessibilityRole="list" accessibilityLabel={`${title} key row`}>
            <View style={[styles.slot, styles.fixed]} accessibilityLabel="Arrows, always first" accessible>
              <Icon name="arrows" size={20} color={colors.textMuted} />
            </View>
            {Array.from({ length: MAX_ROW_KEYS }, (_, i) => {
              const id = ids[i];
              if (id === undefined) return <View key={`empty-${i}`} style={[styles.slot, styles.empty]} accessible accessibilityLabel={`Place ${i + 1}, empty`} />;
              const k = controlKey(id)!;
              return (
                <Pressable
                  key={id}
                  accessibilityRole="button"
                  accessibilityLabel={`${keyName(k)}, ${i + 1} of ${MAX_ROW_KEYS}`}
                  accessibilityHint="Takes it out of the row"
                  onPress={() => save(ids.filter((x) => x !== id))}
                  style={({ pressed }) => [styles.slot, pressed && styles.pressed]}
                >
                  <KeyCap def={k} color={colors.textBright} style={styles.cap} />
                </Pressable>
              );
            })}
            <View style={[styles.slot, styles.fixed]} accessible accessibilityLabel="fn, always last">
              <Text style={styles.fn} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
                fn
              </Text>
            </View>
          </View>
          <View style={styles.status}>
            <Text style={styles.statusText} accessibilityLiveRegion="polite">
              {keyRowStatus(ids.length)}
            </Text>
            <Button
              label="Reset"
              variant="text"
              size="small"
              accessibilityHint={`Back to the ${title} row's own keys: ${defaults.map((id) => keyName(controlKey(id)!)).join(", ")}`}
              disabled={isDefault}
              onPress={() => save([...defaults])}
            />
          </View>
        </View>
        <PageGroup>
          <RowCard>
            <SwitchRow label="Show with keyboard closed" value={s.settings.keyRowClosed} onChange={(on) => void fleet.updateSettings({ keyRowClosed: on })} />
          </RowCard>
        </PageGroup>
        {ROW_PALETTE.map((g) => (
          <PageGroup key={g.title} title={g.title} bare style={styles.group}>
            <View style={styles.palette}>
              {g.ids.map((id) => {
                const k = controlKey(id)!;
                const on = ids.includes(id);
                return (
                  <Pressable
                    key={id}
                    accessibilityRole="button"
                    accessibilityLabel={on ? `${keyName(k)}, in the row` : keyName(k)}
                    accessibilityHint={on ? "Takes it out of the row" : full ? ROW_FULL : "Adds it at the row's end"}
                    accessibilityState={{ selected: on }}
                    onPress={() => tap(id)}
                    style={({ pressed }) => [styles.paletteKey, pressed && styles.pressed]}
                  >
                    <KeyCap def={k} color={on ? colors.accent : colors.textBright} ground={on ? colors.surface : colors.sheet} style={styles.paletteCap} />
                  </Pressable>
                );
              })}
            </View>
          </PageGroup>
        ))}
      </SettingsPage>
      {toast ? (
        <View pointerEvents="none" style={[styles.toast, { bottom: insets.bottom + TOAST_BOTTOM }]}>
          <Toast text={toast} />
        </View>
      ) : null}
    </View>
  );
}

const useStyles = makeStyles((colors) => ({
  fill: { flex: 1, backgroundColor: colors.bg },
  // the editor runs 12 pt from the screen's edges, as the pane's own row does
  editor: { marginHorizontal: space.md - space.lg, gap: 12 },
  slots: { flexDirection: "row", gap: 3, paddingVertical: 4 },
  slot: { flex: 1, minWidth: 0, height: TOUCH },
  fixed: { alignItems: "center", justifyContent: "center" },
  empty: { borderRadius: radius.small, backgroundColor: colors.sheet },
  cap: { flex: 1, width: "100%", borderRadius: radius.small },
  fn: { ...font.mono, color: colors.textMuted },
  status: { minHeight: TOUCH, flexDirection: "row", alignItems: "center", justifyContent: "space-between", gap: 8, paddingLeft: 8 },
  statusText: { ...font.bodySmall, flex: 1, color: colors.textMuted },
  // the palette's groups sit closer than the page's
  group: { marginTop: space.lg - space.xl },
  palette: { flexDirection: "row", flexWrap: "wrap", gap: 4 },
  paletteKey: { minWidth: 48, height: TOUCH },
  // as wide as its label (never the row's width: a 100% width would stack one per line)
  paletteCap: { flex: 1, paddingHorizontal: 10, borderRadius: radius.small },
  pressed: { opacity: 0.7 },
  toast: { position: "absolute", left: 0, right: 0, alignItems: "center" },
}));
