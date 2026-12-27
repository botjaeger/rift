import type { ReactNode } from "react";
import { useEffect, useMemo, useState } from "react";
import { Animated, type AccessibilityActionEvent } from "react-native";
import { GestureDetector, usePanGesture } from "react-native-gesture-handler";
import { dragLift } from "@/haptics";
import { dragRange, shiftOf, shiftOfHeights, slotAt, slotAtHeights, stepTo } from "@/reorder";

/** How long a press holds before the row lifts (the platform's long press). */
const LIFT_MS = 400;

/** A lifted row let go within this many points of its place was held, not dragged. */
const HOLD_SLOP = 8;

/** Which row is being dragged and over which place (React state: the other rows slide to make room). */
export interface Dragging {
  active: number | null;
  slot: number;
}

/** What the row's pressable takes: Move up / Move down for a screen reader. */
export interface RowHandle {
  accessibilityActions: { name: string; label: string }[];
  onAccessibilityAction: (e: AccessibilityActionEvent) => void;
  /** With `grip`: wraps the row's grip, which drags the row at once (the rest of the row stays a button). */
  grip: (node: ReactNode) => ReactNode;
  /** The row is lifted: it draws its own soft shadow, on its own opaque ground (a wrapper with no ground cannot carry one). */
  lifted: boolean;
}

/** The row's drag, made once: handlers read the latest props through `latest`, never while rendering. */
function makeRow(first: Props) {
  // Every handler's state lives in this one object, mutated, never in reassigned variables: the
  // worklets Babel plugin turns gesture callbacks (inline or named) into worklets holding their
  // own copy of each variable they capture, even with runOnJS. `lifted` set in onStart was then
  // still false in onEnd and a drop moved nothing; `latest()` read the props of the first render.
  // A captured object is shared on the JS thread, so its properties stay live.
  const box = { props: first, lifted: false };
  const latest = () => box.props;
  const dy = new Animated.Value(0);
  const reset = () => {
    box.lifted = false;
    latest().setDrag({ active: null, slot: 0 });
  };
  function onStart() {
    box.lifted = true;
    // here, not at the drop: the row would jump back to its old place before the list renders its new one
    dy.setValue(0);
    dragLift();
    const p = latest();
    p.setDrag({ active: p.index, slot: p.index });
  }
  // the drag along the list: down a column, or across a row (`horizontal`)
  const along = (e: { translationX: number; translationY: number }) => (latest().horizontal ? e.translationX : e.translationY);
  // rows of one height (`rowH`), or each its own (`heightsOf`)
  const slotOf = (p: Props, d: number) => (p.heightsOf ? slotAtHeights(p.index, d, p.heightsOf()) : slotAt(p.index, d, p.rowH, p.count));
  function onUpdate(e: { translationX: number; translationY: number }) {
    if (!box.lifted) return;
    const p = latest();
    const [lo, hi] = p.heightsOf ? dragRange(p.index, p.heightsOf()) : [-p.index * p.rowH, (p.count - 1 - p.index) * p.rowH];
    dy.setValue(Math.min(hi, Math.max(lo, along(e))));
    const slot = slotOf(p, along(e));
    // `active` too: a tab opened or closed on the computer moves the row under the finger
    if (slot !== p.drag.slot || p.index !== p.drag.active) p.setDrag({ active: p.index, slot });
  }
  function onEnd(e: { translationX: number; translationY: number }) {
    if (!box.lifted) return;
    const p = latest();
    const slot = slotOf(p, along(e));
    reset();
    if (slot !== p.index) p.onMove(p.index, slot);
    // held, then dropped where it was: not a move
    else if (Math.abs(along(e)) < HOLD_SLOP) p.onHold?.();
  }
  // a cancelled drag (the page closed, another gesture won) puts the row back
  function onFinalize() {
    if (box.lifted) reset();
  }
  // a grip lifts the row on its first movement; a whole row lifts after a long press, so a swipe
  // over it still scrolls the list
  const gesture = (enabled: boolean, grip: boolean) => ({
    runOnJS: true,
    enabled,
    ...(grip ? { minDistance: 1 } : { activateAfterLongPress: LIFT_MS }),
    onActivate: onStart,
    onUpdate,
    onDeactivate: onEnd,
    onFinalize,
  });
  const handle = (p: Props, grip: (node: ReactNode) => ReactNode): RowHandle => {
    const up = stepTo(p.index, -1, p.count);
    const down = stepTo(p.index, 1, p.count);
    return {
      grip,
      lifted: p.drag.active === p.index,
      accessibilityActions: p.enabled
        ? [
            ...(up === null ? [] : [{ name: "moveUp", label: p.horizontal ? "Move left" : "Move up" }]),
            ...(down === null ? [] : [{ name: "moveDown", label: p.horizontal ? "Move right" : "Move down" }]),
          ]
        : [],
      onAccessibilityAction: (e) => {
        const name = e.nativeEvent.actionName;
        if (name !== "moveUp" && name !== "moveDown") return;
        const q = latest();
        const to = stepTo(q.index, name === "moveUp" ? -1 : 1, q.count);
        if (to !== null) q.onMove(q.index, to);
      },
    };
  };
  return { dy, gesture, handle, update: (p: Props) => (box.props = p) };
}

interface Props {
  index: number;
  count: number;
  /** The distance between this row's top and the next one's (its height and the list's gap); across a `horizontal` row, between lefts. */
  rowH: number;
  /** The items sit side by side (the key row's edit mode): dragged left and right, Move left / Move right. */
  horizontal?: boolean;
  /** Whether the row can be dragged at all. */
  enabled: boolean;
  drag: Dragging;
  setDrag: (d: Dragging) => void;
  /** Row `from` was dropped on place `to`. */
  onMove: (from: number, to: number) => void;
  /** The row was held and let go without a move: its menu. */
  onHold?: () => void;
  /** The row drags by its grip (`handle.grip`), at once, rather than by a long press on all of it. */
  grip?: boolean;
  /** The row lifts after a long press on the part `handle.grip` wraps only (a tab, not the pane lines under it, which reorder on their own). */
  holdGrip?: boolean;
  /** Rows of different heights (in order, this list's): read when dragging, in place of `rowH`. */
  heightsOf?: () => readonly number[];
  /** Lifted, the row turns 1.2° (All tabs, the AllTabsReorder board). */
  tilt?: boolean;
  /** Called with the pressable's props. */
  children: (handle: RowHandle) => ReactNode;
}

/**
 * One row of a list that reorders: a long press lifts it, dragging moves it over the others (they
 * slide aside), letting go drops it. The same move is a pair of accessibility actions, "Move up" and
 * "Move down", for a screen reader. Rows are `rowH` apart.
 *
 * The drag is a native pan (gesture handler), not a PanResponder: when these lists were form sheets
 * the sheet's own pan took every movement and cancelled the JS touch; they are full pages now, and
 * once this pan activates (after the long press) it still prevents the scroll view's.
 */
export function ReorderRow(props: Props) {
  const [row] = useState(() => makeRow(props));
  useEffect(() => {
    row.update(props);
  });
  const { index, rowH, drag, enabled } = props;
  const grip = !!props.grip;
  // the part that lifts it: a grip (at once) or `holdGrip`'s part (after the long press)
  const part = grip || !!props.holdGrip;
  const pan = usePanGesture(useMemo(() => row.gesture(enabled, grip), [row, enabled, grip]));
  const lifted = drag.active === index;
  const shift =
    drag.active === null ? 0 : props.heightsOf ? shiftOfHeights(index, drag.active, drag.slot, props.heightsOf()) : shiftOf(index, drag.active, drag.slot, rowH);
  const wrapGrip = (node: ReactNode) => (part ? <GestureDetector gesture={pan}>{node}</GestureDetector> : node);
  const move = (by: Animated.Value | number) => (props.horizontal ? { translateX: by } : { translateY: by });
  // zIndex on both sides: a row that got one only when lifted remounted under the finger (iOS ended the drag)
  const body = (
    <Animated.View
      style={[
        props.horizontal && styleFlex,
        // lifted (the AllTabsReorder board): over the rest, `tilt` turns it 1.2°; its shadow is the row's own (`handle.lifted`)
        lifted
          ? { zIndex: 2, transform: [move(row.dy), { rotate: props.tilt ? "-1.2deg" : "0deg" }] }
          : { zIndex: 0, transform: [move(shift)] },
      ]}
    >
      {props.children(row.handle(props, wrapGrip))}
    </Animated.View>
  );
  return part ? body : <GestureDetector gesture={pan}>{body}</GestureDetector>;
}

/** Side by side, each item takes an equal share of the row. */
const styleFlex = { flex: 1, minWidth: 0 };
