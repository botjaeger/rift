import { useLocalSearchParams, useRouter } from "expo-router";
import { useEffect, useRef, useState } from "react";
import { AccessibilityInfo, Pressable, Text, View } from "react-native";
import {
  DEFAULT_KEY_SETS,
  KEY_SET_NAMES,
  KEY_SET_TITLES,
  MAX_ROW_KEYS,
  ROW_FULL,
  ROW_PALETTE,
  controlKey,
  keyName,
  keysSubtitle,
  toggleRowKey,
  type KeySetName,
} from "@/controlKeys";
import { fleet, useApp } from "@/runtime";
import { Button } from "@/ui/Button";
import { KeyCap } from "@/ui/ControlRow";
import { Icon } from "@/ui/Icon";
import { RowCard, Segmented, SwitchRow } from "@/ui/Rows";
import { SaveError } from "@/ui/SaveError";
import { SectionTitle } from "@/ui/Screen";
import { SheetFrame } from "@/ui/SheetFrame";
import { Toast } from "@/ui/useToast";
import { CONTROL_FONT_SCALE, monoSemibold, ui, makeStyles, useColors } from "@/ui/theme";

/** A slot's and a palette key's height (the Stitch Edit row sheet: 40 pt). */
const SLOT_H = 40;

/**
 * The Edit row sheet (phone plan §4, the Stitch Edit row render; R2): "Key row · Shell" and Done;
 * the row as it will be, the arrow key, six slots and fn (fixed, always last), a tap on a key in a
 * slot taking it out; "6 of 6 · Row is full" and Reset; the switch "Key row with the keyboard
 * closed"; then every key a row can hold, grouped, the row's own tinted: a tap adds one at the
 * end, or takes it out, and a seventh is refused with a toast. Opened from a pane (the key panel's
 * Edit row, a hold on a key) it edits that pane's set (`set`); from Settings › Keys it has the sets'
 * segmented control over it. Every change is saved at once.
 */
export default function ControlKeysScreen() {
  const colors = useColors();
  const styles = useStyles();
  const router = useRouter();
  const s = useApp();
  const params = useLocalSearchParams<{ set?: string }>();
  const fromPane = KEY_SET_NAMES.find((n) => n === params.set);
  const [keySet, setKeySet] = useState<KeySetName>(fromPane ?? "shell");
  const title = KEY_SET_TITLES[keySet];
  const ids = s.settings.keySets[keySet].filter((id) => controlKey(id) !== undefined);
  const full = ids.length >= MAX_ROW_KEYS;
  const defaults = DEFAULT_KEY_SETS[keySet];
  const isDefault = ids.length === defaults.length && ids.every((id, i) => id === defaults[i]);
  // the refusal's toast (R11), centred over the sheet's foot
  const [toast, setToast] = useState("");
  const toastTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  useEffect(() => () => clearTimeout(toastTimer.current), []);
  const say = (text: string) => {
    clearTimeout(toastTimer.current);
    setToast(text);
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
      <SheetFrame board="keyRow" title={`Key row · ${title}`} onClose={() => router.back()} bodyStyle={styles.body}>
        <SaveError />
        {fromPane ? null : (
          <Segmented label="Key row" options={KEY_SET_NAMES.map((n) => ({ value: n, label: KEY_SET_TITLES[n] }))} value={keySet} onChange={setKeySet} />
        )}
        {/* the row as the pane draws it: the arrow key, six slots, fn */}
        <View style={styles.slots} accessibilityRole="list" accessibilityLabel={`${title} key row`}>
          <View style={[styles.slot, styles.fixed]} accessibilityLabel="Arrows, always first" accessible>
            <Icon name="arrows" size={15} weight="medium" color={colors.accent} />
          </View>
          {Array.from({ length: MAX_ROW_KEYS }, (_, i) => {
            const id = ids[i];
            if (id === undefined) return <View key={`empty-${i}`} style={[styles.slot, styles.empty]} accessible accessibilityLabel={`Slot ${i + 1}, empty`} />;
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
                <KeyCap def={k} color={colors.textBright} style={styles.fillKey} />
                <View style={styles.remove} importantForAccessibility="no-hide-descendants" accessibilityElementsHidden>
                  <Icon name="close" size={7} weight="medium" color={colors.textSoft} />
                </View>
              </Pressable>
            );
          })}
          <View style={[styles.slot, styles.fixed, { backgroundColor: colors.tints.accentBadge }]} accessible accessibilityLabel="fn, always last">
            <Text style={styles.fn} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
              fn
            </Text>
          </View>
        </View>
        <View style={styles.countRow}>
          <Text style={styles.count} accessibilityLiveRegion="polite">
            {keysSubtitle(ids.length)}
          </Text>
          <Button
            label="Reset"
            size="small"
            accessibilityHint={`Back to the ${title} row's own keys: ${defaults.map((id) => keyName(controlKey(id)!)).join(", ")}`}
            disabled={isDefault}
            onPress={() => save([...defaults])}
          />
        </View>
        <RowCard>
          <SwitchRow
            first
            label="Key row with the keyboard closed"
            detail="Over the keyboard it always shows: fn opens every key."
            value={s.settings.keyRowClosed}
            onChange={(on) => void fleet.updateSettings({ keyRowClosed: on })}
          />
        </RowCard>
        {ROW_PALETTE.map((g) => (
          <View key={g.title} style={styles.group}>
            <SectionTitle style={styles.caption}>{g.title}</SectionTitle>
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
                    style={({ pressed }) => [styles.paletteKey, !on && full && styles.dim, pressed && styles.pressed]}
                  >
                    <KeyCap def={k} color={on ? colors.accent : colors.textBright} ground={on ? colors.tints.accentBadge : colors.surface} style={styles.paletteCap} />
                  </Pressable>
                );
              })}
            </View>
          </View>
        ))}
      </SheetFrame>
      {toast ? (
        <View pointerEvents="none" style={styles.toast}>
          <Toast text={toast} />
        </View>
      ) : null}
    </View>
  );
}

// The Stitch Edit row sheet: the slots 5 pt apart, 40 pt, flat, their ✕ a 16 pt round mark over the
// top right corner; the count line muted 13 with Reset at its end; the palette's keys 44 pt wide,
// 6 pt apart, the row's own on the accent's tint
const useStyles = makeStyles((colors) => ({
  // no flex: the sheet fits its content (SheetFrame has the height)
  fill: { backgroundColor: colors.sheet },
  body: { gap: 14, paddingTop: 6 },
  slots: { flexDirection: "row", gap: 5, paddingTop: 6 },
  slot: { flex: 1, minWidth: 0, height: SLOT_H },
  fixed: { borderRadius: 10, alignItems: "center", justifyContent: "center", backgroundColor: colors.surface },
  empty: { borderRadius: 10, backgroundColor: colors.faint },
  fillKey: { flex: 1, width: "100%" },
  remove: {
    position: "absolute",
    top: -5,
    right: -5,
    width: 16,
    height: 16,
    borderRadius: 8,
    backgroundColor: colors.raised,
    alignItems: "center",
    justifyContent: "center",
  },
  fn: { fontFamily: monoSemibold, color: colors.accent, fontSize: 14 },
  countRow: { flexDirection: "row", alignItems: "center", justifyContent: "space-between", gap: 8 },
  count: { flex: 1, fontFamily: ui(400), color: colors.textMuted, fontSize: 13 },
  group: { gap: 8 },
  caption: { paddingHorizontal: 2 },
  palette: { flexDirection: "row", flexWrap: "wrap", gap: 6 },
  paletteKey: { minWidth: 44, height: SLOT_H },
  // the chip is as wide as its label (never the row's width: a 100% width would stack one per line)
  paletteCap: { flex: 1, paddingHorizontal: 10 },
  dim: { opacity: 0.4 },
  pressed: { opacity: 0.7 },
  toast: { position: "absolute", left: 0, right: 0, bottom: 48, alignItems: "center" },
}));
