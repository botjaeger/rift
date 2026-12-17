import { useRef, useState } from "react";
import { AccessibilityInfo, Pressable, Text, View, type StyleProp, type ViewStyle } from "react-native";
import { controlKey, keyName, latchTap, MAX_ROW_KEYS, modOf, PressGate, type ControlKey, type Latch, type Mods } from "@/controlKeys";
import { latch as latchTick } from "@/haptics";
import { isDoubleTap } from "@/paneView";
import type { OpenKind } from "@/protocol/types";
import { ArrowNub } from "./ArrowNub";
import { Icon, type IconName } from "./Icon";
import { CONTROL_FONT_SCALE, font, radius, TOUCH, makeStyles, useColors } from "./theme";
import { toggleA11y } from "./toggle";

/** A key's height, in the row and on the panel, and the gap between keys. */
export const KEY_H = TOUCH;
export const KEY_GAP = 3;
/** A key's label shrinks to fit its key, down to this much of its size, rather than lose letters ("ctrl" at the largest text size on a 375 pt phone). */
export const KEY_MIN_FONT_SCALE = 0.6;
/** A key's icon size. */
export const keyIconSize = (_icon: IconName): number => 18;

/**
 * A key's face: flat on the surface, its label in JetBrains Mono 13 or its icon. Colour means a state only: a latched modifier is filled
 * with the accent, its ink dark, a locked one (a double tap) also underlined. `style` sizes it.
 */
export function KeyCap({
  def,
  color: colorProp,
  latch = "off",
  ground: groundProp,
  style,
}: {
  def: Pick<ControlKey, "label" | "icon" | "lead" | "paste">;
  color?: string;
  latch?: Latch;
  /** The key's ground (the Keys page tints the keys the row holds). */
  ground?: string;
  style?: StyleProp<ViewStyle>;
}) {
  const colors = useColors();
  const styles = useStyles();
  const color = colorProp ?? colors.textBright;
  const ground = groundProp ?? colors.surface;
  const on = latch !== "off";
  const fg = on ? colors.onAccent : color;
  // the lead icon stands for the label's first character (the ⇧ of ⇧Tab)
  const text = def.lead ? [...def.label].slice(1).join("") : def.label;
  return (
    <View style={[styles.key, { backgroundColor: ground }, style, on && styles.keyLatched]}>
      {def.icon ? (
        <Icon name={def.icon} size={keyIconSize(def.icon)} color={fg} />
      ) : (
        <>
          {def.lead ? <Icon name={def.lead} size={13} color={fg} /> : null}
          <Text style={[styles.label, { color: fg }]} numberOfLines={1} adjustsFontSizeToFit minimumFontScale={KEY_MIN_FONT_SCALE} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            {text}
          </Text>
        </>
      )}
      {latch === "locked" ? <View style={styles.lockBar} /> : null}
    </View>
  );
}

/** Hold a key this long (milliseconds) and the Keys page opens instead of the key being sent. */
export const TIP_DELAY_MS = 450;

/** The screen reader's way to the Keys page, on every key of the row. */
const EDIT_ACTION = { name: "editKeys", label: "Edit the key row" };

/**
 * A key of the row: a tap sends it. Held for 450 ms, it opens the Keys page (`onEdit`) when the
 * finger lifts, and sends nothing. A modifier (`latch` given) is a toggle, announced as selected
 * while it is latched or locked.
 */
function Key({
  def,
  spoken,
  onPress,
  latch,
  disabled,
  hint,
  onEdit,
}: {
  def: Pick<ControlKey, "label" | "icon" | "lead" | "paste">;
  spoken: string;
  onPress: () => void;
  latch?: Latch;
  disabled: boolean;
  hint?: string;
  onEdit?: () => void;
}) {
  const styles = useStyles();
  const [gate] = useState(() => new PressGate());
  const on = latch !== undefined && latch !== "off";
  const toggle = latch === undefined ? null : toggleA11y(on, disabled);
  return (
    <Pressable
      // the modifiers stay on for the next key: toggle buttons, announced as selected while on
      {...(toggle
        ? { ...toggle, accessibilityState: { ...toggle.accessibilityState, selected: on } }
        : { accessibilityRole: "button" as const, accessibilityState: { disabled } })}
      accessibilityLabel={latch === "locked" ? `${spoken}, locked` : spoken}
      accessibilityHint={hint}
      accessibilityActions={onEdit ? [EDIT_ACTION] : undefined}
      onAccessibilityAction={onEdit ? (e) => e.nativeEvent.actionName === EDIT_ACTION.name && onEdit() : undefined}
      disabled={disabled}
      onPressIn={() => gate.begin()}
      delayLongPress={TIP_DELAY_MS}
      // the hold is taken at 450 ms; the sheet opens when the finger lifts (PressGate.lift)
      onLongPress={onEdit ? () => gate.longPress() : undefined}
      onPressOut={() => {
        if (gate.lift()) onEdit?.();
      }}
      onPress={() => {
        if (gate.release() === "send") onPress();
      }}
      style={({ pressed }) => [styles.cell, disabled && styles.disabled, pressed && styles.pressed]}
    >
      <KeyCap def={def} latch={latch} style={styles.fill} />
    </Pressable>
  );
}

/**
 * The key row (phone plan §4): the arrow key, the set's keys (`ids`, six at
 * most) and fn, every cell the same width, never scrolling sideways; a set with fewer keys leaves
 * its slots empty, so fn stays at the row's end and no key changes size. `onKey` gets a key's
 * protocol name, a character key `onChar` (its text), a modifier `onMods` (latched for the next
 * key, locked by a double tap, with a tick), the new tab / new pane keys `onOpen` (disabled
 * without it: the computer's Rift cannot open them), Paste `onPaste` (disabled without it). fn
 * (`onFn`) swaps the keyboard for the key panel under the row and, filled while the panel is open
 * (`panel`), puts it away again. A held key opens the Keys page (`onEdit`).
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
  onFn,
  panel = false,
  onEdit,
}: {
  ids: readonly string[];
  mods: Mods;
  disabled: boolean;
  onMods: (next: Mods) => void;
  onKey: (key: string) => void;
  onChar: (text: string) => void;
  onOpen?: (kind: OpenKind) => void;
  onPaste?: () => void;
  onFn: () => void;
  /** The key panel is open under the row. */
  panel?: boolean;
  onEdit?: () => void;
}) {
  const colors = useColors();
  const styles = useStyles();
  // when each modifier was last tapped: a second tap soon after locks it
  const tapped = useRef<Record<string, number>>({});
  const known = ids.filter((id) => controlKey(id) !== undefined).slice(0, MAX_ROW_KEYS);
  const keys = known.map((id) => {
    const def = controlKey(id)!;
    const common = { def, spoken: keyName(def), hint: def.tip, onEdit };
    if (def.sticky) {
      const mod = modOf(id);
      return (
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
            const name = keyName(def);
            AccessibilityInfo.announceForAccessibility(next === "once" ? `${name} held for the next key` : next === "locked" ? `${name} locked on` : `${name} let go`);
          }}
        />
      );
    }
    if (def.open) {
      const kind = def.open;
      return <Key key={id} {...common} hint={onOpen ? def.tip : "Update Rift on the computer to open tabs and panes from here"} disabled={disabled || !onOpen} onPress={() => onOpen?.(kind)} />;
    }
    if (def.paste) {
      return <Key key={id} {...common} hint={onPaste ? "Pastes the clipboard into the program" : "Update Rift on the computer to paste here"} disabled={disabled || !onPaste} onPress={() => onPaste?.()} />;
    }
    const text = def.char;
    return <Key key={id} {...common} disabled={disabled} onPress={() => (text !== undefined ? onChar(text) : onKey(id))} />;
  });
  // the empty slots of a set with fewer than six keys: the cells keep their width
  const empty = Array.from({ length: MAX_ROW_KEYS - known.length }, (_, i) => <View key={`empty-${i}`} style={styles.cell} importantForAccessibility="no" accessibilityElementsHidden />);
  return (
    <View style={styles.row} accessibilityRole="toolbar" accessibilityLabel="Keys">
      <ArrowNub disabled={disabled} onKey={onKey} style={styles.cell} />
      {keys}
      {empty}
      {/* fn, always the row's last: the key panel in the keyboard's place, and away again */}
      <Pressable
        accessibilityRole="button"
        accessibilityLabel="All keys"
        accessibilityHint={panel ? "Puts the keys away" : "Shows every key in the keyboard's place"}
        accessibilityState={{ expanded: panel }}
        onPress={onFn}
        style={({ pressed }) => [styles.cell, pressed && styles.pressed]}
      >
        <View style={[styles.key, styles.fill, { backgroundColor: panel ? colors.accent : colors.surface }]}>
          <Text style={[styles.label, { color: panel ? colors.onAccent : colors.accent }]} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            fn
          </Text>
        </View>
      </Pressable>
    </View>
  );
}

// One 44 pt line of eight equal cells, 3 pt apart.
const useStyles = makeStyles((colors) => ({
  row: { flexDirection: "row", gap: KEY_GAP, height: KEY_H, zIndex: 2 },
  cell: { flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: 0, height: KEY_H },
  fill: { flex: 1, width: "100%" },
  key: {
    borderRadius: radius.control,
    flexDirection: "row",
    gap: 3,
    alignItems: "center",
    justifyContent: "center",
  },
  // latched: filled with the accent, its ink dark; locked adds a bar under the label
  keyLatched: { backgroundColor: colors.accent },
  lockBar: { position: "absolute", bottom: 8, alignSelf: "center", width: 12, height: 2, borderRadius: 1, backgroundColor: colors.onAccent },
  label: { ...font.monoStrong },
  disabled: { opacity: 0.4 },
  pressed: { opacity: 0.7 },
}));
