import { useLocalSearchParams, useRouter } from "expo-router";
import { useRef, useState } from "react";
import { KeyboardAvoidingView, Platform, Pressable, ScrollView, Text, View, type ScrollViewInstance } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import {
  DEFAULT_KEY_SETS,
  KEY_SET_NAMES,
  KEY_SET_TITLES,
  keysSubtitle,
  FKEYS_CHIP,
  addChoices,
  canAddKey,
  controlKey,
  keyName,
  moveKeyTo,
  NO_MODS,
  toggleKey,
  type KeySetName,
} from "@/controlKeys";
import { fleet, useApp } from "@/runtime";
import { Button } from "@/ui/Button";
import { ControlRow, KeyCap } from "@/ui/ControlRow";
import { Field } from "@/ui/Field";
import { FilterChip } from "@/ui/FilterChip";
import { Icon } from "@/ui/Icon";
import { ReorderRow, useReorder, type RowHandle } from "@/ui/ReorderRow";
import { SaveError } from "@/ui/SaveError";
import { addKeyEmpty } from "@/ui/sheetCopy";
import { PageHeader, SectionTitle } from "@/ui/Screen";
import { CONTROL_FONT_SCALE, mono, radius, TOUCH, ui, makeStyles, useColors } from "@/ui/theme";

/** A list row's height: the distance one row's drag moves it. */
const ROW = 52;

/**
 * One key of the set: the grip drags it to a new place (ReorderRow); screen readers get Move up
 * / Move down and Remove actions instead. Remove is the muted ✕ at its end (the IdKeys board).
 */
function KeyRow({ id, index, count, handle, onRemove }: { id: string; index: number; count: number; handle: RowHandle; onRemove: () => void }) {
  const colors = useColors();
  const styles = useStyles();
  const k = controlKey(id)!;
  const what = keyName(k);
  const { grip, accessibilityActions, onAccessibilityAction } = handle;
  return (
    <View style={[styles.keyRow, index > 0 && styles.divider]}>
      {grip(
        <View style={styles.handle} accessibilityElementsHidden importantForAccessibility="no-hide-descendants">
          <Icon name="grip" size={16} weight="medium" color={colors.textMuted} />
        </View>,
      )}
      <View
        style={styles.keyBody}
        accessible
        accessibilityLabel={`${what}, ${k.label}, position ${index + 1} of ${count}`}
        accessibilityActions={[...accessibilityActions, { name: "remove", label: `Remove ${what}` }]}
        onAccessibilityAction={(e) => {
          if (e.nativeEvent.actionName === "remove") onRemove();
          else onAccessibilityAction(e);
        }}
      >
        <KeyCap def={k} ground={colors.bg} style={styles.cap} />
        <Text style={styles.what} numberOfLines={2}>
          {what}
        </Text>
      </View>
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={`Remove ${what}`}
        onPress={onRemove}
        style={({ pressed }) => [styles.remove, pressed && styles.pressed]}
      >
        <Icon name="close" size={14} weight="medium" color={colors.textMuted} />
      </Pressable>
    </View>
  );
}

/**
 * Settings › Keys (the IdKeys board), the key row's sets without a gesture (screen readers, the
 * whole list): the set chips (Shell, Agent, Full screen; `set` from the link, else Shell), a
 * preview of that set's row, its keys in their order (drag ≡ to reorder, ✕ removes), and Add
 * a key with a search. The same data as the row's own edit mode. The nub and the keyboard key are
 * every row's: neither is listed.
 */
export default function ControlKeysScreen() {
  const colors = useColors();
  const styles = useStyles();
  const router = useRouter();
  const insets = useSafeAreaInsets();
  const s = useApp();
  const params = useLocalSearchParams<{ set?: string }>();
  const [keySet, setKeySet] = useState<KeySetName>(() => KEY_SET_NAMES.find((n) => n === params.set) ?? "shell");
  const title = KEY_SET_TITLES[keySet];
  const ids = s.settings.keySets[keySet];
  const reorder = useReorder();
  const [query, setQuery] = useState("");
  // Search keys sits at the page's foot: focused, the page scrolls it to the top so its results
  // show above the keyboard (they were under it, and a tap there hit the keyboard)
  const scroller = useRef<ScrollViewInstance>(null);
  const addAt = useRef(0);
  const showAdd = () => setTimeout(() => scroller.current?.scrollTo({ y: Math.max(0, addAt.current - 8), animated: true }), 300);
  // the F1–F12 chip, tapped: the twelve laid out
  const [everyFKey, setEveryFKey] = useState(false);
  const set = (next: string[]) => void fleet.updateSettings({ keySets: { ...s.settings.keySets, [keySet]: next } });
  const defaults = DEFAULT_KEY_SETS[keySet];
  const isDefault = ids.length === defaults.length && ids.every((id, i) => id === defaults[i]);
  const known = ids.filter((id) => controlKey(id));
  const full = !canAddKey(known);
  const choices = addChoices(known, query, everyFKey);
  // the keys the search names that the row has already (said when nothing is left to add)
  const inRow = query.trim() === "" ? [] : addChoices([], query, true).flatMap((c) => c.ids).filter((id) => known.includes(id));

  // Android 15 draws edge to edge: the padding leaves room to scroll Search keys above the keyboard
  return (
    <KeyboardAvoidingView style={styles.fill} behavior="padding" enabled={Platform.OS === "android"}>
      <PageHeader
        title="Keys"
        // counts what the list below shows (the nub's and the keyboard key's places are not among them)
        subtitle={keysSubtitle(known.length)}
        back={() => (router.canGoBack() ? router.back() : router.replace("/settings"))}
        backLabel="Back"
        right={
          <Button
            label="Reset"
            variant="text"
            size="small"
            accessibilityHint={`Back to the ${title} set's own keys: ${defaults.map((id) => controlKey(id)!.spoken).join(", ")}`}
            disabled={isDefault}
            onPress={() => set([...defaults])}
          />
        }
      />
      <SaveError />
      <ScrollView
        ref={scroller}
        scrollEnabled={reorder.scrollEnabled}
        keyboardShouldPersistTaps="handled"
        // iOS: the keyboard insets the page and scrolls Search keys (at its foot) above it
        automaticallyAdjustKeyboardInsets
        contentContainerStyle={[styles.content, { paddingBottom: insets.bottom + 24 }]}
      >
        <View style={styles.chips} accessibilityRole="tablist">
          {KEY_SET_NAMES.map((name) => (
            <FilterChip key={name} label={KEY_SET_TITLES[name]} selected={keySet === name} onPress={() => setKeySet(name)} />
          ))}
        </View>
        <View style={styles.section}>
          <SectionTitle>Preview</SectionTitle>
          <View style={styles.preview}>
            {/* the pane's key row as it sits there (no rule over it: the UxKeys board), 28 pt under it for the tip */}
            <View style={styles.keyArea}>
            <ControlRow
              ids={known}
              mods={NO_MODS}
              disabled={false}
              onMods={() => undefined}
              onKey={() => undefined}
              onChar={() => undefined}
              onOpen={() => undefined}
              onPaste={() => undefined}
              onShowKeyboard={() => undefined}
              tipBelow
            />
            </View>
          </View>
          <Text style={styles.previewHint}>Hold a key to see what it sends.</Text>
        </View>

        {known.length > 0 ? (
          <View style={styles.section}>
            <SectionTitle>In the key row · drag ≡ to reorder</SectionTitle>
            <View style={styles.card} accessibilityRole="list" accessibilityLabel={`${title} keys`}>
              {known.map((id, i) => (
                <ReorderRow
                  key={id}
                  grip
                  index={i}
                  count={known.length}
                  rowH={ROW}
                  enabled={known.length > 1}
                  drag={reorder.drag}
                  setDrag={reorder.setDrag}
                  onMove={(from, to) => set(moveKeyTo(known, from, to))}
                >
                  {(handle) => <KeyRow id={id} index={i} count={known.length} handle={handle} onRemove={() => set(toggleKey(known, id, false))} />}
                </ReorderRow>
              ))}
            </View>
          </View>
        ) : null}

        <View style={styles.section} onLayout={(e) => (addAt.current = e.nativeEvent.layout.y)}>
          <SectionTitle>{full ? "Add a key · the row is full: remove one first" : "Add a key"}</SectionTitle>
          <Field icon="search" value={query} onChangeText={setQuery} label="Search keys" placeholder="Search keys" autoCapitalize="none" returnKeyType="search" onFocus={showAdd} />
          <View style={styles.add}>
            {choices.length === 0 ? <Text style={styles.empty}>{addKeyEmpty(query, inRow.map((id) => keyName(controlKey(id)!)))}</Text> : null}
            {choices.map((c) => {
              if (c.label === FKEYS_CHIP)
                return (
                  <Pressable
                    key={c.label}
                    accessibilityRole="button"
                    accessibilityLabel="Function keys, F1 to F12"
                    accessibilityHint="Shows each one to add"
                    accessibilityState={{ disabled: full }}
                    disabled={full}
                    onPress={() => setEveryFKey(true)}
                    hitSlop={4}
                    style={({ pressed }) => [styles.addChip, full && styles.disabled, pressed && styles.pressed]}
                  >
                    <Text style={styles.addKey} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>{FKEYS_CHIP}</Text>
                  </Pressable>
                );
              const k = controlKey(c.ids[0]!)!;
              // the key as the row shows it, then its word ("⌃D End input")
              const word = k.short ?? keyName(k);
              return (
                <Pressable
                  key={c.label}
                  accessibilityRole="button"
                  accessibilityLabel={`Add ${k.spoken}`}
                  accessibilityState={{ disabled: full }}
                  disabled={full}
                  onPress={() => set(toggleKey(known, k.id, true))}
                  hitSlop={4}
                  style={({ pressed }) => [styles.addChip, full && styles.disabled, pressed && styles.pressed]}
                >
                  {/* the key as the row draws it: its icon, or its label in mono (⇧Tab leads with the shift icon) */}
                  {k.icon ? (
                    <Icon name={k.icon} size={14} weight="medium" color={colors.textBright} />
                  ) : k.label !== word ? (
                    <>
                      {k.lead ? <Icon name={k.lead} size={12} weight="medium" color={colors.textBright} /> : null}
                      <Text style={styles.addKey} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>{k.lead ? [...k.label].slice(1).join("") : k.label}</Text>
                    </>
                  ) : null}
                  <Text style={styles.addText} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>{word}</Text>
                </Pressable>
              );
            })}
          </View>
        </View>
      </ScrollView>
    </KeyboardAvoidingView>
  );
}

const useStyles = makeStyles((colors) => ({
  fill: { flex: 1, backgroundColor: colors.bg },
  // the Keys board: captions 18 pt over and 8 under, 20 pt in; cards 16 pt in
  content: { paddingTop: 18, paddingHorizontal: 16, gap: 18, maxWidth: 720, width: "100%", alignSelf: "center" },
  section: { gap: 8 },
  chips: { flexDirection: "row", gap: 6 },
  pressed: { opacity: 0.6 },
  disabled: { opacity: 0.45 },
  previewHint: { fontFamily: ui(400), color: colors.textMuted, fontSize: 12, lineHeight: 16, paddingHorizontal: 4 },
  // the board's preview: the keys as the pane draws them, on the chrome ground
  preview: {
    zIndex: 2,
    borderRadius: radius.card,
    backgroundColor: colors.chrome,
    borderWidth: 1,
    borderColor: colors.hairline,
  },
  keyArea: { paddingTop: 10, paddingHorizontal: 12, paddingBottom: 28 },
  empty: { fontFamily: ui(400), color: colors.textMuted, fontSize: 13, paddingVertical: 8 },
  card: {
    backgroundColor: colors.surface,
    borderRadius: radius.card,
    borderWidth: 1,
    borderColor: colors.hairline,
  },
  keyRow: {
    minHeight: ROW,
    flexDirection: "row",
    alignItems: "center",
    gap: 12,
    paddingLeft: 10,
    paddingRight: 12,
    borderRadius: radius.card - 1,
    backgroundColor: colors.surface,
  },
  divider: { borderTopWidth: 1, borderTopColor: colors.hairline, borderTopLeftRadius: 0, borderTopRightRadius: 0 },
  // the grip 16 pt in, the key 12 pt after it (the grip's 28 pt touch column overlaps that gap)
  handle: { width: 28, height: ROW, marginRight: -6, alignItems: "center", justifyContent: "center" },
  keyBody: { flex: 1, minWidth: 0, flexDirection: "row", alignItems: "center", gap: 12 },
  // the board's list key: 44 x 34
  cap: { width: 44, height: 34 },
  what: { fontFamily: ui(400), flex: 1, color: colors.text, fontSize: 15, lineHeight: 20 },
  remove: { width: TOUCH, height: TOUCH, alignItems: "center", justifyContent: "center" },
  add: { flexDirection: "row", flexWrap: "wrap", gap: 8, paddingTop: 4 },
  // the board's Add chips: 36 pt, 8 pt corners, the key in mono then its word
  addChip: {
    height: 36,
    flexDirection: "row",
    gap: 5,
    paddingHorizontal: 12,
    alignItems: "center",
    justifyContent: "center",
    borderRadius: 8,
    borderWidth: 1,
    borderColor: colors.borderStrong,
    backgroundColor: colors.surface,
  },
  addKey: { color: colors.textBright, fontFamily: mono, fontSize: 13 },
  addText: { color: colors.text, fontFamily: ui(400), fontSize: 13 },
}));
