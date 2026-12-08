import { useRef, useState } from "react";
import { AccessibilityInfo, Platform, Pressable, ScrollView, Text, View, type LayoutChangeEvent, type StyleProp, type ViewStyle } from "react-native";
import {
  addChoices,
  controlKey,
  editKeys,
  FKEYS_CHIP,
  KEY_SET_NAMES,
  KEY_SET_TITLES,
  keyName,
  keyTipTitle,
  latchTap,
  modOf,
  PressGate,
  type ControlKey,
  type KeyEditAction,
  type KeySetName,
  type KeySets,
  type Latch,
  type Mods,
} from "@/controlKeys";
import { latch as latchTick } from "@/haptics";
import { isDoubleTap } from "@/paneView";
import type { OpenKind } from "@/protocol/types";
import { ArrowNub } from "./ArrowNub";
import { Button } from "./Button";
import { FilterChip } from "./FilterChip";
import { Icon, type IconName } from "./Icon";
import { ReorderRow, useReorder } from "./ReorderRow";
import { CONTROL_FONT_SCALE, mono, monoSemibold, ui, makeStyles, useColors } from "./theme";
import { toggleA11y } from "./toggle";

/** The row's key height (`.kr2 .k`: 42 pt, 5 pt apart). */
export const KEY_H = 42;
const GAP = 5;
/** A tray key's height (`.k` at 38 pt in the tray's grid of seven). */
const TRAY_KEY_H = 36;
const TRAY_COLUMNS = 7;
/** A key's label shrinks to fit its key, down to this much of its size, rather than lose letters ("F1–12" in a tray cell at the largest text size). */
export const KEY_MIN_FONT_SCALE = 0.6;

/**
 * A key's icon size: SF Symbols draw larger than the boards' Material glyphs at 18, so 14 (⌃,
 * whose board glyph is the smallest, 12) matches them on iOS; Android draws the Material glyphs.
 */
export const keyIconSize = (icon: IconName): number => (Platform.OS !== "ios" ? 18 : icon === "control" ? 12 : 14);

/** A key wider than one character (`.k.wide`: Tab, ⌃C, Esc) takes a larger share of the row. */
const wide = (k: Pick<ControlKey, "label" | "icon">) => !k.icon && [...k.label].length > 1;

/**
 * A key's face (the UxKeys board's `.k`): the surface ground with the line, 9 pt corners, its
 * label in JetBrains Mono SemiBold 13 or its icon. Colour means a state only: a latched modifier is
 * filled with the accent, its ink dark, a locked one (a double tap) also underlined. `style` sizes it.
 */
export function KeyCap({
  def,
  color: colorProp,
  latch = "off",
  ground: groundProp,
  dashed,
  style,
}: {
  def: Pick<ControlKey, "label" | "icon" | "lead" | "paste">;
  color?: string;
  latch?: Latch;
  /** The key's ground (Settings › Keys draws its list's keys on the page). */
  ground?: string;
  /** Edit mode's keys: a dashed rim (they move and go). */
  dashed?: boolean;
  style?: StyleProp<ViewStyle>;
}) {
  const colors = useColors();
  const styles = useStyles();
  const color = colorProp ?? colors.text;
  const ground = groundProp ?? colors.surface;
  const on = latch !== "off";
  const fg = on ? colors.onAccent : color;
  // the lead icon stands for the label's first character (the ⇧ of ⇧Tab)
  const text = def.lead ? [...def.label].slice(1).join("") : def.label;
  return (
    <View style={[styles.key, { backgroundColor: ground }, style, dashed && styles.dashed, on && styles.keyLatched]}>
      {def.icon ? (
        <Icon name={def.icon} size={keyIconSize(def.icon)} weight="medium" color={fg} />
      ) : (
        <>
          {def.lead ? <Icon name={def.lead} size={13} weight="medium" color={fg} /> : null}
          <Text style={[styles.label, { color: fg }]} numberOfLines={1} adjustsFontSizeToFit minimumFontScale={KEY_MIN_FONT_SCALE} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            {text}
          </Text>
        </>
      )}
      {latch === "locked" ? <View style={styles.lockBar} /> : null}
    </View>
  );
}

/** What a long press on a key shows: its name and what it sends. */
export interface Tip {
  title: string;
  text: string;
}

/** Hold a key this long (milliseconds) and its tip shows, or (in a pane) the row turns editable, instead of the key being sent. */
export const TIP_DELAY_MS = 450;

export const tipOf = (k: ControlKey): Tip => ({ title: keyTipTitle(k), text: k.tip });
const HIDE_TIP: Tip = { title: "Hide keyboard", text: "Closes the keyboard; tap the command field to bring it back" };
const SHOW_TIP: Tip = { title: "Show keyboard", text: "Opens the keyboard for this pane" };

/**
 * The tip card (the KeysTip board): the key's name in bold, what it sends under it, in the page's
 * flow under the preview (where "Hold a key to see what it sends." stands while no key is held).
 */
export function KeyTip({ tip }: { tip: Tip }) {
  const styles = useStyles();
  return (
    <View pointerEvents="none" style={styles.tip} accessibilityElementsHidden importantForAccessibility="no-hide-descendants">
      <Text style={styles.tipTitle}>{tip.title}</Text>
      <Text style={styles.tipText}>{tip.text}</Text>
    </View>
  );
}

/** The screen reader's way into edit mode, on every key of a pane's row. */
const EDIT_ACTION = { name: "editKeys", label: "Edit keys" };

/**
 * A key of the row: a tap sends it. Held for 450 ms it turns the row editable (`onEdit`, in a pane)
 * or shows its tip (`onTip`, Settings › Keys' preview), and lifting the finger sends nothing. The
 * tip is also the screen reader's hint. A modifier (`latch` given) is a toggle, announced as
 * selected while it is latched or locked.
 */
function Key({
  def,
  spoken,
  onPress,
  latch,
  disabled,
  hint,
  tip,
  onTip,
  onEdit,
  color,
  lit,
}: {
  def: Pick<ControlKey, "label" | "icon" | "lead" | "paste">;
  spoken: string;
  onPress: () => void;
  latch?: Latch;
  /** The face's ink (the keyboard key's is muted). */
  color?: string;
  disabled: boolean;
  hint?: string;
  tip?: Tip;
  onTip?: (tip: Tip | null) => void;
  onEdit?: () => void;
  /** Its tip shows: drawn lit (`.key.on`, the KeysTip board). */
  lit?: boolean;
}) {
  const colors = useColors();
  const styles = useStyles();
  const [gate] = useState(() => new PressGate());
  const on = latch !== undefined && latch !== "off";
  const toggle = latch === undefined ? null : toggleA11y(on, disabled);
  const held = onEdit ?? (tip && onTip ? () => onTip(tip) : undefined);
  return (
    <Pressable
      // the modifiers stay on for the next key: toggle buttons, announced as selected while on
      {...(toggle
        ? { ...toggle, accessibilityState: { ...toggle.accessibilityState, selected: on } }
        : { accessibilityRole: "button" as const, accessibilityState: { disabled } })}
      accessibilityLabel={latch === "locked" ? `${spoken}, locked` : spoken}
      accessibilityHint={hint ?? tip?.text}
      accessibilityActions={onEdit ? [EDIT_ACTION] : undefined}
      onAccessibilityAction={onEdit ? (e) => e.nativeEvent.actionName === EDIT_ACTION.name && onEdit() : undefined}
      disabled={disabled}
      onPressIn={() => gate.begin()}
      delayLongPress={TIP_DELAY_MS}
      onLongPress={
        held
          ? () => {
              gate.longPress();
              held();
            }
          : undefined
      }
      onPressOut={() => onTip?.(null)}
      onPress={() => {
        if (gate.release() === "send") onPress();
      }}
      style={({ pressed }) => [styles.cell, wide(def) && styles.wide, disabled && styles.disabled, pressed && styles.pressed]}
    >
      <KeyCap def={def} color={color ?? colors.text} latch={lit ? "once" : latch} style={styles.fill} />
    </Pressable>
  );
}

const icon = (name: IconName, label: string) => ({ icon: name, label });

/**
 * The key row (the UxKeys board), one line for the message box and a full-screen program alike:
 * the arrow nub, the set's keys (`ids`), the keyboard key. `onKey` gets a key's protocol name, a
 * character key `onChar` (its text), a modifier `onMods` (latched for the next key, locked by a
 * double tap, with a tick), the new tab / new pane keys `onOpen` (disabled without it: the
 * computer's Rift cannot open them), Paste `onPaste` (disabled without it). The keyboard key hides
 * the keyboard (`onHideKeyboard`) or opens it (`onShowKeyboard`). `onEdit`: a held key turns the
 * row editable (in a pane); else, with `onTip`, a held key hands its tip to the page (Settings ›
 * Keys' preview draws it under the row) and is drawn lit while held.
 */
export function ControlRow({
  ids,
  mods,
  disabled,
  onMods,
  onKey,
  onChar,
  onOpen,
  onPaste,
  onHideKeyboard,
  onShowKeyboard,
  onEdit,
  onTip: onTipProp,
}: {
  ids: readonly string[];
  mods: Mods;
  disabled: boolean;
  onMods: (next: Mods) => void;
  onKey: (key: string) => void;
  onChar: (text: string) => void;
  onOpen?: (kind: OpenKind) => void;
  onPaste?: () => void;
  onHideKeyboard?: () => void;
  /** The keyboard is down: the keyboard key opens it. */
  onShowKeyboard?: () => void;
  onEdit?: () => void;
  /** A held key's tip, null when it is let go (Settings › Keys' preview). */
  onTip?: (tip: Tip | null) => void;
}) {
  const colors = useColors();
  const styles = useStyles();
  const [heldTip, setHeldTip] = useState<Tip | null>(null);
  // when each modifier was last tapped: a second tap soon after locks it
  const tapped = useRef<Record<string, number>>({});
  const onTip =
    onEdit || !onTipProp
      ? undefined
      : (t: Tip | null) => {
          setHeldTip(t);
          onTipProp(t);
        };
  const keys = ids.flatMap((id) => {
    const def: ControlKey | undefined = controlKey(id);
    if (!def) return [];
    const common = { def, spoken: def.spoken, tip: tipOf(def), onTip, onEdit, lit: heldTip !== null && heldTip.title === tipOf(def).title };
    if (def.sticky) {
      const mod = modOf(id);
      return [
        <Key
          key={id}
          {...common}
          disabled={disabled}
          latch={mods[mod]}
          onPress={() => {
            const now = Date.now();
            const next = latchTap(mods[mod], isDoubleTap(tapped.current[mod] ?? null, now));
            tapped.current[mod] = now;
            onMods({ ...mods, [mod]: next });
            if (next !== "off") latchTick();
            const name = def.short ?? def.spoken;
            AccessibilityInfo.announceForAccessibility(next === "once" ? `${name} held for the next key` : next === "locked" ? `${name} locked on` : `${name} let go`);
          }}
        />,
      ];
    }
    if (def.open) {
      const kind = def.open;
      return [
        <Key
          key={id}
          {...common}
          hint={onOpen ? undefined : "Update Rift on the computer to open tabs and panes from here"}
          disabled={disabled || !onOpen}
          onPress={() => onOpen?.(kind)}
        />,
      ];
    }
    if (def.paste) {
      return [
        <Key
          key={id}
          {...common}
          hint={onPaste ? "Pastes the clipboard into the program" : "Update Rift on the computer to paste here"}
          disabled={disabled || !onPaste}
          onPress={() => onPaste?.()}
        />,
      ];
    }
    const text = def.char;
    return [<Key key={id} {...common} disabled={disabled} onPress={() => (text !== undefined ? onChar(text) : onKey(id))} />];
  });
  return (
    <View style={styles.host}>
      <View style={styles.row} accessibilityRole="toolbar" accessibilityLabel="Keys">
        <ArrowNub disabled={disabled} onKey={onKey} style={styles.nub} />
        {keys}
        {/* the keyboard key (`.k.kbk`, its icon muted), always the row's last */}
        {onHideKeyboard ? (
          <Key def={icon("hideKeyboard", "⌨")} color={colors.textMuted} spoken="Hide keyboard" tip={HIDE_TIP} onTip={onTip} onEdit={onEdit} disabled={false} onPress={onHideKeyboard} />
        ) : (
          <Key
            def={icon("keyboard", "⌨")}
            color={colors.textMuted}
            spoken="Show keyboard"
            hint={onShowKeyboard ? undefined : "This computer's Rift takes keys only; update it to type here"}
            tip={SHOW_TIP}
            onTip={onTip}
            onEdit={onEdit}
            disabled={disabled || !onShowKeyboard}
            onPress={() => onShowKeyboard?.()}
          />
        )}
      </View>
    </View>
  );
}

/**
 * The row in edit mode (the UxKeyEdit board), in its place: "› Shell keys · drag to move, ✕ to
 * remove" and Done; the chosen set's keys, each with ✕ and dragged to a new place; under them the
 * tray: the set chips (Shell, Agent, Full screen; the one in use chosen first) and every other key,
 * a tap adding it at the end. Every change is saved at once (`onSets`), the same data as Settings ›
 * Keys. Done (or a tap on the terminal, the pane's) ends it.
 */
export function KeyEditor({ sets, inUse, onSets, onDone }: { sets: KeySets; inUse: KeySetName; onSets: (sets: KeySets) => void; onDone: () => void }) {
  const colors = useColors();
  const styles = useStyles();
  const [set, setSet] = useState<KeySetName>(inUse);
  const [everyFKey, setEveryFKey] = useState(false);
  const reorder = useReorder();
  const [rowW, setRowW] = useState(0);
  const [trayW, setTrayW] = useState(0);
  // floored: a fraction over the row wraps its seventh key onto the next line
  const trayKeyW = trayW > 0 ? Math.floor((trayW - GAP * (TRAY_COLUMNS - 1)) / TRAY_COLUMNS) : 0;
  // known keys only (loading already drops unknown ids: validKeySets); never a crash on one
  const ids = sets[set].filter((id) => controlKey(id) !== undefined);
  const apply = (a: KeyEditAction) => {
    const next = editKeys({ set, sets }, a);
    if (next.sets !== sets) onSets(next.sets);
  };
  const tray = addChoices(ids, "", everyFKey);
  // the distance between two keys' lefts: the row's width shared out, and the gap
  const step = ids.length > 0 && rowW > 0 ? (rowW - GAP * (ids.length - 1)) / ids.length + GAP : 0;
  const title = KEY_SET_TITLES[set];
  return (
    <View style={styles.editor}>
      <View style={styles.editHead}>
        <Text style={styles.editTitle} maxFontSizeMultiplier={CONTROL_FONT_SCALE} accessibilityRole="header">
          <Text style={styles.editMark}>{"› "}</Text>
          {`${title} keys`}
        </Text>
        <Text style={styles.editHint} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
          · drag to move, ✕ to remove
        </Text>
        <View style={styles.flex} />
        <Button label="Done" variant="primary" size="small" accessibilityHint="Ends editing the keys" onPress={onDone} />
      </View>
      <View style={[styles.row, styles.editRow]} accessibilityRole="list" accessibilityLabel={`${title} keys`} onLayout={(e: LayoutChangeEvent) => setRowW(e.nativeEvent.layout.width)}>
        {ids.length === 0 ? (
          <Text style={styles.empty} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            No keys: add one from below.
          </Text>
        ) : null}
        {ids.map((id, i) => {
          const k = controlKey(id)!;
          return (
            <ReorderRow
              key={id}
              horizontal
              grip
              index={i}
              count={ids.length}
              rowH={step}
              enabled={ids.length > 1 && step > 0}
              drag={reorder.drag}
              setDrag={reorder.setDrag}
              onMove={(from, to) => apply({ type: "move", from, to })}
            >
              {(handle) => (
                <View
                  style={styles.editCell}
                  accessible
                  accessibilityLabel={`${keyName(k)}, ${i + 1} of ${ids.length}`}
                  accessibilityActions={[...handle.accessibilityActions, { name: "remove", label: `Remove ${keyName(k)}` }]}
                  onAccessibilityAction={(e) => (e.nativeEvent.actionName === "remove" ? apply({ type: "remove", id }) : handle.onAccessibilityAction(e))}
                >
                  {/* the drag's native view: never flattened away (gesture handler) */}
                  {handle.grip(
                    <View collapsable={false} style={styles.fill}>
                      <KeyCap def={k} dashed style={styles.fill} />
                    </View>,
                  )}
                  {/* the cell's Remove action says it: the ✕ is for the finger only */}
                  <Pressable
                    accessibilityElementsHidden
                    importantForAccessibility="no-hide-descendants"
                    onPress={() => apply({ type: "remove", id })}
                    hitSlop={12}
                    style={({ pressed }) => [styles.remove, pressed && styles.pressed]}
                  >
                    <Icon name="close" size={8} weight="medium" color={colors.textSoft} />
                  </Pressable>
                </View>
              )}
            </ReorderRow>
          );
        })}
      </View>
      <View style={styles.tray}>
        <View style={styles.chips} accessibilityRole="tablist">
          {KEY_SET_NAMES.map((name) => (
            <FilterChip key={name} label={KEY_SET_TITLES[name]} selected={set === name} onPress={() => setSet(name)} />
          ))}
        </View>
        <ScrollView style={styles.trayScroll} contentContainerStyle={styles.trayGrid} accessibilityLabel="Other keys" onLayout={(e: LayoutChangeEvent) => setTrayW(e.nativeEvent.layout.width)}>
          {tray.map((c) => {
            const k = controlKey(c.ids[0]!)!;
            const fkeys = c.label === FKEYS_CHIP;
            return (
              <Pressable
                key={c.label}
                accessibilityRole="button"
                accessibilityLabel={fkeys ? "Function keys, F1 to F12" : `Add ${k.spoken}`}
                accessibilityHint={fkeys ? "Shows each one to add" : undefined}
                onPress={() => (fkeys ? setEveryFKey(true) : apply({ type: "add", id: k.id }))}
                style={({ pressed }) => [styles.trayCell, { width: trayKeyW }, pressed && styles.pressed]}
              >
                {/* the twelve in one 38 pt cell: "F1–12" (the whole "F1–F12" is cut there) */}
                <KeyCap def={fkeys ? { label: "F1–12" } : k} color={colors.text} style={styles.fill} />
              </Pressable>
            );
          })}
        </ScrollView>
      </View>
    </View>
  );
}

// The UxKeys board's `.kr2`: one 42 pt line, 5 pt gaps; `.k` 9 pt corners on the surface with the
// line, JetBrains Mono SemiBold 13; `.wide` keys take 1.35 shares, the nub 1.2. The UxKeyEdit
// board's edit mode: the dashed keys with a 16 pt ✕ over their corner, the tray on the sheet ground.
const useStyles = makeStyles((colors) => ({
  host: { zIndex: 2 },
  row: { flexDirection: "row", gap: GAP, height: KEY_H },
  cell: { flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: 0, height: KEY_H },
  wide: { flexGrow: 1.35 },
  nub: { flexGrow: 1.2, flexShrink: 1, flexBasis: 0, minWidth: 0 },
  fill: { flex: 1, width: "100%" },
  flex: { flex: 1 },
  // the KeysTip board's card: 10 x 12 in, 10 pt corners, on the menu's ground with its rim; the
  // name bold, what it sends 13 pt muted 2 under it
  tip: {
    paddingVertical: 10,
    paddingHorizontal: 12,
    gap: 2,
    borderRadius: 10,
    backgroundColor: colors.menu,
    borderWidth: 1,
    borderColor: colors.glassRim,
  },
  tipTitle: { fontFamily: ui(600), color: colors.textBright, fontSize: 15, lineHeight: 20 },
  tipText: { fontFamily: ui(400), color: colors.textMuted, fontSize: 13, lineHeight: 18 },
  key: {
    borderRadius: 9,
    flexDirection: "row",
    gap: 3,
    alignItems: "center",
    justifyContent: "center",
    borderWidth: 1,
    borderColor: colors.hairline,
  },
  // `.key.on` (the PaneKeysLatched board): filled with the accent, its ink dark; locked adds a 12 x 2 bar 5 pt over the bottom
  keyLatched: { backgroundColor: colors.accent, borderColor: colors.accent },
  lockBar: { position: "absolute", bottom: 5, alignSelf: "center", width: 12, height: 2, borderRadius: 1, backgroundColor: colors.onAccent },
  dashed: { borderStyle: "dashed" },
  label: { fontFamily: monoSemibold, fontSize: 13 },
  disabled: { opacity: 0.4 },
  pressed: { opacity: 0.7 },
  editor: { gap: 10 },
  editHead: { flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 2 },
  // the PaneKeyEdit board's head: › in the accent (mono), the set's name bright, the hint muted
  editTitle: { fontFamily: ui(600), color: colors.textBright, fontSize: 13 },
  editMark: { fontFamily: mono, color: colors.accent },
  editHint: { fontFamily: ui(400), color: colors.textMuted, fontSize: 13, flexShrink: 1 },
  editCell: { flex: 1, height: KEY_H },
  // the last key's ✕ sits 6 pt over its corner: 6 pt short of the screen's edge
  editRow: { marginTop: 2 },
  empty: { fontFamily: ui(400), color: colors.textMuted, fontSize: 13, alignSelf: "center", flex: 1, textAlign: "center" },
  remove: {
    position: "absolute",
    top: -6,
    right: -6,
    width: 16,
    height: 16,
    borderRadius: 8,
    borderWidth: 1,
    borderColor: colors.hairline,
    backgroundColor: colors.raised,
    alignItems: "center",
    justifyContent: "center",
  },
  // under the keys: the sets' chips, 10 over a grid of seven 36 pt keys (the PaneKeyEdit board)
  tray: { gap: 10, paddingTop: 4 },
  chips: { flexDirection: "row", gap: 6 },
  // two rows of the grid show; the rest scroll
  trayScroll: { maxHeight: TRAY_KEY_H * 2 + GAP },
  trayGrid: { flexDirection: "row", flexWrap: "wrap", gap: GAP },
  trayCell: { height: TRAY_KEY_H },
}));
