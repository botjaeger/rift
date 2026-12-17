import { useActionScope } from "@/ui/useActionScope";
import { FlashList, type FlashListRef } from "@shopify/flash-list";
import { useFocusEffect, useLocalSearchParams, useRouter } from "expo-router";
import { createContext, memo, useCallback, useContext, useEffect, useRef, useState, type RefObject } from "react";
import { AccessibilityInfo, Keyboard, Platform, Pressable, Text, View, type ViewProps } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { tabList, type Band, type Current, type PaneLine, type TabListItem } from "@/allTabs";
import { hostHome, tildePath } from "@/chips";
import { canClose, canMove, canOperate } from "@/fleet";
import type { MoveKind } from "@/protocol/types";
import { movedText } from "@/reorder";
import { idleSince, sameTabRow, seenWorking, tabKey, tabKind, trackIdle, type RowContext, type TabRow } from "@/now";
import { fleet, useApp, useLock } from "@/runtime";
import { Button } from "@/ui/Button";
import { awayTitle, hostLine, lastSeenAt, refusal } from "@/ui/connStatus";
import { RefusedPill } from "@/ui/RefusedPill";
import { dismissKeyboard } from "../../modules/rift-keys";
import { Field } from "@/ui/Field";
import { spokenLabel } from "@/ui/format";
import { Home } from "@/ui/Home";
import { canNewTab } from "@/ui/newTab";
import { ErrorText } from "@/ui/Notice";
import { ReorderRow, type Dragging, type RowHandle } from "@/ui/ReorderRow";
import { Icon } from "@/ui/Icon";
import { ProgramTile } from "@/ui/ProgramMark";
import { IconButton } from "@/ui/Screen";
import { useSheetHeight } from "@/ui/sheet";
import { SheetHeader } from "@/ui/SheetHeader";
import { StatusMark } from "@/ui/StatusMark";
import { SwipeRow } from "@/ui/SwipeRow";
import { CONTROL_FONT_SCALE, font, space, makeStyles, useColors, useStacked } from "@/ui/theme";
import { useClose } from "@/ui/useClose";
import { useNow } from "@/ui/useNow";

const paneRoute = (key: string, id: number) => ({ pathname: "/host/[key]/pane/[id]", params: { key, id: String(id) } }) as const;

/** A tab row's and a pane row's heights before they are measured. */
const TAB_ROW_H = 56;
const PANE_LINE_H = 44;

/** Which list is being dragged (the tabs, or a split tab's panes: `panes:<tab>`) and where. */
interface SheetDrag {
  band: string | null;
  d: Dragging;
}
const NO_DRAG: SheetDrag = { band: null, d: { active: null, slot: 0 } };
const paneBand = (tabKey: string) => `panes:${tabKey}`;
/** A pane row's key, beside the tab rows' own (which of them is slid open). */
const paneKey = (id: number) => `pane:${id}`;

/**
 * The root page is Home (ui/Home.tsx); over a pane, the Tabs sheet. `sheet`: a tap on the pane's
 * tab pill (the old Tabs, Panes and host routes land here too).
 */
export function AllTabs({ mode }: { mode: "sheet" | "page" }) {
  return mode === "page" ? <Home /> : <TabList />;
}

/**
 * The Tabs sheet: "Tabs", + for a new tab, ✕; the computer's tabs in its order, each its program's
 * mark, its name and, while there is something to say, its state's mark; the current one on a
 * control's fill; its folder only where another tab has its name. A split tab's panes sit indented
 * under it. Past five tabs a search ("Filter tabs"), and a split tab says "2 panes" instead. Swipe a
 * row left to close it (an action of its own for a screen reader). Hold a row and drag it among the
 * tabs (pinned and not pinned apart), or a pane among its tab's panes; Move up / Move down for a
 * screen reader.
 */
function TabList() {
  const styles = useStyles();
  const router = useRouter();
  const insets = useSafeAreaInsets();
  const s = useApp();
  const lock = useLock();
  const params = useLocalSearchParams<{ key?: string; pane?: string }>();
  const key = params.key ?? s.lastView?.host ?? s.hosts[0]?.record.key ?? "";
  const scope = useActionScope(`${params.key}:${params.pane}`);
  const height = useSheetHeight("allTabs");
  const host = s.hosts.find((h) => h.record.key === key) ?? null;
  const name = host?.record.name ?? "";

  // Presented natively above the app's lock screen: when the app locks, close it.
  useEffect(() => {
    if (lock.locked && scope.leave()) router.back();
  }, [lock.locked, router, scope]);
  const hidden = lock.covered || lock.locked;

  const [query, setQuery] = useState("");
  // leaving (a tab opened, a sheet over it): the search is done, and the keyboard put away
  useFocusEffect(
    useCallback(
      () => () => {
        setQuery("");
        dismissKeyboard();
      },
      [],
    ),
  );
  const list = useRef<FlashListRef<TabListItem>>(null);
  useEffect(() => {
    list.current?.scrollToOffset({ offset: 0, animated: false });
  }, [query]);

  // the foot rides above the keyboard the search raises
  const [keyboard, setKeyboard] = useState(0);
  useEffect(() => {
    const ios = Platform.OS === "ios";
    const show = Keyboard.addListener(ios ? "keyboardWillShow" : "keyboardDidShow", (e) => setKeyboard(e.endCoordinates.height));
    const hide = Keyboard.addListener(ios ? "keyboardWillHide" : "keyboardDidHide", () => setKeyboard(0));
    return () => {
      show.remove();
      hide.remove();
    };
  }, []);

  // the working clocks tick each second, else each 30 s
  const online = host?.conn.status === "open";
  const ticking = (online && host.windows.some((w) => w.tabs.some((t) => tabKind(t) === "working"))) || (host?.conn.status === "closed" && host.conn.retryAt !== null);
  const now = useNow(ticking ? 1000 : 30_000);
  const kinds = online ? host.windows.flatMap((w) => w.tabs.map((t) => ({ key: tabKey(key, t), kind: tabKind(t) }))) : [];
  trackIdle(idleSince, seenWorking, kinds.filter((k) => k.kind === "working"), kinds.filter((k) => k.kind === "idle"), now);

  const here = Number(params.pane);
  const current: Current | null = params.key && params.pane !== undefined && Number.isFinite(here) ? { host: params.key, pane: here } : null;
  const ctx: RowContext = { now, multi: false, waitingSince: (h, p, w) => fleet.waitingSince(h, p, w), asked: s.asked };
  const model = host ? tabList(host, ctx, { query, current }) : { total: 0, search: false, items: [] };
  const home = hostHome(host?.windows);

  // the one row slid open over its Close
  const [swiped, setSwiped] = useState<string | null>(null);

  const [drag, setDrag] = useState<SheetDrag>(NO_DRAG);
  const [error, setError] = useState<string | null>(null);
  const movable = !!host && canMove(host);
  const heights = useRef(new Map<string, number>());
  const bandItems = (band: string) => model.items.filter((i) => i.band?.id === band).sort((a, b) => a.band!.index - b.band!.index);
  const move = (pane: number, kind: MoveKind, to: number, label: string, place: number, count: number) => {
    setError(null);
    void fleet.moveShell(key, pane, kind, to).then((r) => {
      if (!r.ok) return setError(r.message);
      AccessibilityInfo.announceForAccessibility(movedText(label, place, count));
    });
  };
  const lifted =
    drag.band === null || drag.d.active === null ? -1 : model.items.findIndex((i) => (i.band?.id === drag.band && i.band.index === drag.d.active) || paneBand(i.row.key) === drag.band);

  const close = () => {
    if (!scope.leave()) return;
    if (router.canGoBack()) router.back();
    else router.replace("/");
  };
  // a pane: the one under the sheet stays; another takes its place, so Back leads where it led
  const open = (id: number, onScreen: boolean) => {
    if (!scope.leave()) return;
    router.dismiss();
    if (current && (current.pane === id || onScreen)) return;
    if (current) router.replace(paneRoute(key, id));
    else router.push(paneRoute(key, id));
  };
  // the New tab sheet: over a pane it starts in that pane's folder, beside it, and the new tab takes its place (both sheets close)
  const newTab = () => router.push({ pathname: "/new", params: current ? { key, pane: String(current.pane), from: "sheet" } : { key, from: "home" } });
  // closing the tab on screen: the sheet goes first, the pane beside takes the closed one's place
  const closeShell = useClose(key, current?.pane ?? -1, setError, undefined, () => {
    if (scope.leave()) router.dismiss();
  });

  // the rows' actions, read when used: the memoized rows keep the first callbacks they got
  const acts = useRef<Acts>(null!);
  useEffect(() => {
    acts.current = {
      open,
      close: (pane, kind) => {
        setSwiped(null);
        closeShell(pane, kind);
      },
      swipe: (row, on) => setSwiped((at) => (on ? row : at === row ? null : at)),
      setDrag: (band, d) => {
        setSwiped(null);
        setDrag(d.active === null ? NO_DRAG : { band, d });
      },
      measured: (k, h) => void heights.current.set(k, h),
      heights: (band) => bandItems(band).map((i) => heights.current.get(i.key) ?? TAB_ROW_H + i.panes.length * PANE_LINE_H),
      moveTab: (band, from, to) => {
        const rows = bandItems(band);
        const r = rows[from]?.row;
        const dest = rows[to]?.row;
        if (r && r.pane !== null && dest) move(r.pane, "tab", dest.tab.index, r.title, to, rows.length);
      },
      movePane: (panes, from, to) => {
        const p = panes[from];
        if (p) move(p.id, "pane", to, p.name, to, panes.length);
      },
    };
  });

  const operate = !!host && canOperate(host);
  const render = ({ item }: { item: TabListItem }) => {
    const mine = drag.band !== null && (drag.band === item.band?.id || drag.band === paneBand(item.row.key));
    return (
      <TabItem
        r={item.row}
        folder={folderOf(item.row, home)}
        twin={item.twin}
        swiped={swiped !== null && (swiped === item.key || item.panes.some((p) => swiped === paneKey(p.id))) ? swiped : null}
        current={item.current}
        panes={item.panes}
        collapsed={model.search && item.row.panes > 1}
        onScreen={item.onScreen}
        band={item.band}
        movable={movable}
        closable={canClose(host ?? undefined)}
        drag={mine ? drag : NO_DRAG}
        acts={acts}
      />
    );
  };

  // the computer cannot be reached (or is gone): what it says, and its Try again
  const line = host && !online ? hostLine(host.conn, now, null, lastSeenAt(host), false) : null;
  const foot = keyboard > 0 ? keyboard - insets.bottom + 8 : 8;

  return (
    <View
      collapsable={false}
      style={[styles.root, { paddingLeft: insets.left, paddingRight: insets.right }, height !== undefined ? { height } : styles.grow, hidden && styles.hidden]}
      accessibilityElementsHidden={hidden}
      importantForAccessibility={hidden ? "no-hide-descendants" : "auto"}
    >
      <SheetHeader
        title="Tabs"
        onClose={close}
        accessory={<IconButton icon="add" label="New tab" hint={host ? `Opens a tab on ${name}` : undefined} disabled={!host || !online || !operate || !canNewTab(host)} onPress={newTab} />}
      />
      {model.search ? (
        <Field icon="search" label="Filter tabs" placeholder="Filter tabs" value={query} onChangeText={setQuery} autoCapitalize="none" autoCorrect={false} returnKeyType="search" style={styles.search} />
      ) : null}
      {error ? <ErrorText style={styles.error}>{error}</ErrorText> : null}
      <View style={styles.grow}>
        <Lifted.Provider value={lifted}>
          <FlashList
            ref={list}
            data={model.items}
            keyExtractor={(it: TabListItem) => it.key}
            renderItem={render}
            extraData={[now, drag, home, swiped]}
            CellRendererComponent={LiftCell}
            scrollEnabled={drag.band === null}
            keyboardDismissMode="on-drag"
            keyboardShouldPersistTaps="handled"
            contentContainerStyle={{ paddingBottom: foot }}
            onScrollBeginDrag={() => setSwiped(null)}
            maintainVisibleContentPosition={{ disabled: true }}
          />
        </Lifted.Provider>
        {model.items.length === 0 ? (
          <View style={styles.emptyOver} pointerEvents="box-none">
            <View style={styles.emptyBox}>
              <Text style={styles.emptyTitle} accessibilityRole="header">
                {!host ? "Computer not found" : line ? awayTitle(host.conn, name) : query.trim() ? "No tab matches" : `No tabs on ${name}`}
              </Text>
              <Text style={styles.emptyLine}>{!host ? "It is no longer paired." : line ? line.text : query.trim() ? `Nothing named “${query.trim()}”.` : "Open one with +."}</Text>
              {host && line && refusal(host.conn) ? (
                // a refusal: its name in the red pill, whose tap opens Connection (never Try again)
                <View style={styles.emptyAction}>
                  <RefusedPill word={refusal(host.conn)!} name={name} onPress={() => router.push({ pathname: "/connection", params: { key } })} />
                </View>
              ) : line?.retry ? (
                <Button label="Try again" size="small" onPress={() => fleet.retry(key)} style={styles.emptyAction} />
              ) : null}
            </View>
          </View>
        ) : null}
      </View>
    </View>
  );
}

/** A tab's folder as its row says it ("~/code/api"): the folder of the pane that speaks for it. */
const folderOf = (r: TabRow, home: string | null): string => {
  const p = r.tab.panes.find((q) => q.id === r.pane) ?? r.tab.panes[0];
  return p?.cwd ? tildePath(p.cwd, home) : "";
};

/** What a row does, read through a ref so a memoized row never calls the callbacks of an old render. */
interface Acts {
  open: (pane: number, onScreen: boolean) => void;
  close: (pane: number, kind: "tab" | "pane") => void;
  /** A row slid open over its Close, or back. */
  swipe: (row: string, open: boolean) => void;
  /** A drag in `band` lifted, moved over a place, or ended (`active` null). */
  setDrag: (band: string, d: Dragging) => void;
  /** A tab's height with its pane rows, as laid out. */
  measured: (key: string, height: number) => void;
  /** The heights of a band's tabs, in its order. */
  heights: (band: string) => readonly number[];
  moveTab: (band: string, from: number, to: number) => void;
  movePane: (panes: readonly PaneLine[], from: number, to: number) => void;
}

/**
 * The list's cell (FlashList's own is a View): the cell of the row being dragged draws above the
 * cells after it. Always with a zIndex: a cell that got one only when lifted remounted the row
 * under the finger, and iOS ended the drag.
 */
const Lifted = createContext(-1);
function LiftCell({ index, style, ...rest }: ViewProps & { index: number }) {
  const lifted = useContext(Lifted);
  return <View {...rest} style={[style, { zIndex: lifted === index ? 2 : 0 }]} />;
}

interface TabItemProps {
  r: TabRow;
  folder: string;
  /** Another tab has its name: the row shows its folder. */
  twin: boolean;
  /** The slid-open row, when it is this tab's or one of its panes'. */
  swiped: string | null;
  current: boolean;
  panes: PaneLine[];
  /** A split tab past five tabs: "· 2 panes" on its line, no pane rows. */
  collapsed: boolean;
  onScreen: number | null;
  band: Band | null;
  /** Its computer serves `move` to this device. */
  movable: boolean;
  /** Its computer serves `close` to this device. */
  closable: boolean;
  drag: SheetDrag;
  acts: RefObject<Acts>;
}

const samePanes = (a: readonly PaneLine[], b: readonly PaneLine[]) =>
  a.length === b.length &&
  a.every((p, i) => {
    const q = b[i]!;
    return p.id === q.id && p.number === q.number && p.name === q.name && p.program === q.program && p.agent === q.agent && p.kind === q.kind;
  });

const sameBand = (a: Band | null, b: Band | null) => a === b || (!!a && !!b && a.id === b.id && a.index === b.index && a.count === b.count);

// re-rendered only when what it draws changed: the sheet re-renders on every publish and clock tick
const TabItem = memo(
  function TabItem({ r, folder, twin, swiped, current, panes, collapsed, onScreen, band, movable, closable, drag, acts }: TabItemProps) {
    const colors = useColors();
    const styles = useStyles();
    const stacked = useStacked();
    const row = `tab:${r.key}`;
    const tabDrag = band && drag.band === band.id ? drag.d : NO_DRAG.d;
    const panesDrag = drag.band === paneBand(r.key) ? drag.d : NO_DRAG.d;
    const dragging = tabDrag.active !== null;
    const lifted = dragging && tabDrag.active === band?.index;
    const line = [twin ? folder : "", collapsed ? `${r.panes} panes` : ""].filter(Boolean).join(" · ");
    return (
      <ReorderRow
        holdGrip
        tilt
        index={band?.index ?? 0}
        count={band?.count ?? 1}
        rowH={TAB_ROW_H}
        heightsOf={band ? () => acts.current.heights(band.id) : undefined}
        enabled={movable && !!band && band.count > 1 && r.pane !== null}
        drag={tabDrag}
        setDrag={(d) => band && acts.current.setDrag(band.id, d)}
        onMove={(from, to) => band && acts.current.moveTab(band.id, from, to)}
      >
        {(handle) => (
          // the tab's row, then a split tab's pane rows, indented. Never flattened: the lifted
          // shadow would make it a native view then, remount the row under the finger and end the drag
          <View collapsable={false} style={[styles.item, lifted && styles.lifted]} onLayout={(e) => acts.current.measured(row, e.nativeEvent.layout.height)}>
            <SwipeRow name={r.title} open={swiped === row} onOpenChange={(on) => acts.current.swipe(row, on)} onClose={() => r.pane !== null && acts.current.close(r.pane, "tab")} enabled={closable && r.pane !== null && !dragging}>
              {(swipe) =>
                handle.grip(
                  <Pressable
                    accessibilityRole="button"
                    accessibilityState={{ selected: current }}
                    accessibilityLabel={spokenLabel(r.title, current ? "current tab" : null, folder, r.panes > 1 ? `${r.panes} panes` : null, r.state)}
                    accessibilityActions={[...handle.accessibilityActions, ...swipe.accessibilityActions]}
                    onAccessibilityAction={(e) => {
                      handle.onAccessibilityAction(e);
                      swipe.onAccessibilityAction(e);
                    }}
                    disabled={r.pane === null}
                    onPress={() => r.pane !== null && acts.current.open(r.pane, current)}
                    style={({ pressed }) => [styles.row, (current || lifted || pressed) && styles.rowOn]}
                  >
                    <ProgramTile agent={r.agent} program={r.program} onFill={!current && !lifted} />
                    <View style={styles.text}>
                      <Text style={styles.name} numberOfLines={stacked ? 2 : 1} ellipsizeMode="middle">
                        {r.title}
                      </Text>
                      {line ? (
                        <Text style={styles.line} numberOfLines={stacked ? 2 : 1} ellipsizeMode="head">
                          {line}
                        </Text>
                      ) : null}
                    </View>
                    {r.kind === "idle" ? null : <StatusMark kind={r.kind} size={18} />}
                    {dragging ? <Icon name="grip" size={18} color={colors.textMuted} /> : null}
                  </Pressable>,
                )
              }
            </SwipeRow>
            {panes.map((p, i) => (
              <ReorderRow
                key={p.id}
                index={i}
                count={panes.length}
                rowH={PANE_LINE_H}
                enabled={movable}
                drag={panesDrag}
                setDrag={(d) => acts.current.setDrag(paneBand(r.key), d)}
                onMove={(from, to) => acts.current.movePane(panes, from, to)}
              >
                {(h) => <PaneItem tab={r.title} p={p} current={onScreen === p.id} open={swiped === paneKey(p.id)} closable={closable && !dragging} acts={acts} handle={h} />}
              </ReorderRow>
            ))}
          </View>
        )}
      </ReorderRow>
    );
  },
  (a, b) =>
    a.current === b.current &&
    a.folder === b.folder &&
    a.twin === b.twin &&
    a.swiped === b.swiped &&
    a.collapsed === b.collapsed &&
    a.onScreen === b.onScreen &&
    a.movable === b.movable &&
    a.closable === b.closable &&
    a.drag === b.drag &&
    a.acts === b.acts &&
    sameBand(a.band, b.band) &&
    samePanes(a.panes, b.panes) &&
    sameTabRow(a.r, b.r),
);

/** A pane row's spoken name: "Pane 2: cargo", "Pane 2" for one named for its place. */
export function paneSaid(number: number, name: string): string {
  return name.toLowerCase() === `pane ${number}` ? `Pane ${number}` : `Pane ${number}: ${name}`;
}

/** A pane row's words ("pane 1 · pnpm dev"; "pane 2" for one named for its place). */
export const paneText = (number: number, name: string): string => (name.toLowerCase() === `pane ${number}` ? `pane ${number}` : `pane ${number} · ${name}`);

/** One pane of a split tab, indented under it: "pane 1 · pnpm dev", its state's mark; it slides left over its own Close. */
function PaneItem({ tab, p, current, open, closable, acts, handle }: { tab: string; p: PaneLine; current: boolean; open: boolean; closable: boolean; acts: RefObject<Acts>; handle: RowHandle }) {
  const styles = useStyles();
  const row = paneKey(p.id);
  return (
    <SwipeRow name={`${tab} pane ${p.number}`} open={open} onOpenChange={(on) => acts.current.swipe(row, on)} onClose={() => acts.current.close(p.id, "pane")} enabled={closable && !handle.lifted}>
      {(swipe) => (
        <Pressable
          accessibilityRole="button"
          accessibilityState={{ selected: current }}
          accessibilityLabel={spokenLabel(paneSaid(p.number, p.name), current ? "on screen" : null)}
          accessibilityActions={[...handle.accessibilityActions, ...swipe.accessibilityActions]}
          onAccessibilityAction={(e) => {
            handle.onAccessibilityAction(e);
            swipe.onAccessibilityAction(e);
          }}
          onPress={() => acts.current.open(p.id, false)}
          style={({ pressed }) => [styles.pane, (handle.lifted || pressed) && styles.rowOn]}
        >
          <Text style={[styles.paneName, current && styles.paneOn]} numberOfLines={1} ellipsizeMode="middle" maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            {paneText(p.number, p.name)}
          </Text>
          {p.kind === "idle" ? null : <StatusMark kind={p.kind} size={16} />}
        </Pressable>
      )}
    </SwipeRow>
  );
}

// 56 pt rows edge to edge, 20 in, 12 between; every row paints its own opaque ground (Close lies under it)
const useStyles = makeStyles((colors) => ({
  root: { backgroundColor: colors.sheet },
  grow: { flex: 1 },
  hidden: { opacity: 0 },
  search: { marginHorizontal: space.lg, marginVertical: space.sm },
  error: { paddingHorizontal: space.lg, paddingVertical: space.sm },
  item: { backgroundColor: colors.sheet },
  // lifted (a drag): the soft shadow under it
  lifted: { backgroundColor: colors.sheet, elevation: 6, shadowColor: "#000", shadowOpacity: 0.4, shadowRadius: 20, shadowOffset: { width: 0, height: 12 } },
  row: { minHeight: TAB_ROW_H, flexDirection: "row", alignItems: "center", gap: space.md, paddingVertical: 8, paddingHorizontal: space.lg, backgroundColor: colors.sheet },
  rowOn: { backgroundColor: colors.surface },
  text: { flex: 1, minWidth: 0 },
  name: { ...font.name, color: colors.textBright },
  line: { ...font.mono, color: colors.textMuted },
  // a pane row: under its tab's name (20 in, the 36 pt tile, 12)
  pane: { minHeight: PANE_LINE_H, flexDirection: "row", alignItems: "center", gap: space.md, paddingLeft: space.lg + 36 + space.md, paddingRight: space.lg, backgroundColor: colors.sheet },
  paneName: { ...font.mono, flex: 1, minWidth: 0, color: colors.textMuted },
  paneOn: { color: colors.textBright },
  emptyOver: { position: "absolute", top: 0, right: 0, bottom: 0, left: 0, justifyContent: "center" },
  emptyBox: { flex: 1, alignItems: "center", justifyContent: "center", gap: 6, paddingHorizontal: 40 },
  emptyAction: { marginTop: 6 },
  emptyTitle: { ...font.name, color: colors.textBright, textAlign: "center" },
  emptyLine: { ...font.bodySmall, color: colors.textMuted, textAlign: "center" },
}));
