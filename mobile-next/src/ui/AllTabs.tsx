import { useActionScope } from "@/ui/useActionScope";
import { FlashList, type FlashListRef, type ViewToken } from "@shopify/flash-list";
import { useFocusEffect, useLocalSearchParams, useRouter } from "expo-router";
import { createContext, memo, useCallback, useContext, useEffect, useRef, useState, type RefObject } from "react";
import { AccessibilityInfo, Keyboard, Platform, Pressable, Text, View, type ViewProps } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { BADGE, showingText, tabList, tabListTitle, type Band, type Current, type PaneLine, type TabListItem } from "@/allTabs";
import { hostHome, tildePath } from "@/chips";
import { canMove, canOperate } from "@/fleet";
import type { MoveKind } from "@/protocol/types";
import { movedText } from "@/reorder";
import { idleSince, sameTabRow, seenWorking, tabKey, tabKind, trackIdle, type RowContext, type TabKind, type TabRow } from "@/now";
import { fleet, useApp, useLock } from "@/runtime";
import { Tile } from "@/ui/Avatar";
import { Button } from "@/ui/Button";
import { CloseX } from "@/ui/CloseX";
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
import { useSheetHeight } from "@/ui/sheet";
import { SheetHeader } from "@/ui/SheetHeader";
import { StatusMark } from "@/ui/StatusMark";
import { CONTROL_FONT_SCALE, mono, monoMedium, ui, makeStyles, useColors, useStacked } from "@/ui/theme";
import { useClose } from "@/ui/useClose";
import { useNow } from "@/ui/useNow";

/** A row or card counts as in view ("Showing 1–9 of 40") once half of it shows. */
const HALF_SEEN = { itemVisiblePercentThreshold: 50 };
const paneRoute = (key: string, id: number) => ({ pathname: "/host/[key]/pane/[id]", params: { key, id: String(id) } }) as const;

/** A tab row's and a pane row's heights before they are measured. */
const TAB_ROW_H = 60;
const PANE_LINE_H = 44;

/** Which list is being dragged (the tabs, or a split tab's panes: `panes:<tab>`) and where. */
interface SheetDrag {
  band: string | null;
  d: Dragging;
}
const NO_DRAG: SheetDrag = { band: null, d: { active: null, slot: 0 } };
const paneBand = (tabKey: string) => `panes:${tabKey}`;

/**
 * The root page is Home (ui/Home.tsx); over a pane, the Tabs sheet. `sheet`: a tap on the pane's
 * tab pill (the old Tabs, Panes and host routes land here too).
 */
export function AllTabs({ mode }: { mode: "sheet" | "page" }) {
  return mode === "page" ? <Home /> : <TabList />;
}

/**
 * The Tabs sheet (the Stitch "Top bar · Tab list" 4 and 40 renders, R2): "Tabs · 4 on MacBook Pro"
 * with Done; the computer's tabs in its order, each a glyph tile, its name, its folder, a state
 * badge and × (R6); the current one tinted with a ✓; a split tab's panes indented under it, each
 * with its ×. Past five tabs a search ("Filter tabs") and the count, the rows' "Showing 1–9 of 40"
 * at the foot, names cut in the middle. New tab, the sheet's one primary (R4), pinned at the foot.
 * Hold a row and drag it among the tabs (pinned and not pinned apart), or a pane among its tab's
 * panes; Move up / Move down for a screen reader.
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

  // the rows in view, for "Showing 1–9 of 40"
  const [seen, setSeen] = useState<{ first: number; last: number }>({ first: 0, last: 0 });
  const onViewable = useCallback(({ viewableItems }: { viewableItems: ViewToken<TabListItem>[] }) => {
    const at = viewableItems.map((v) => v.index).filter((i): i is number => typeof i === "number");
    if (at.length > 0) setSeen({ first: Math.min(...at), last: Math.max(...at) });
  }, []);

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
      close: (pane, kind) => closeShell(pane, kind),
      setDrag: (band, d) => setDrag(d.active === null ? NO_DRAG : { band, d }),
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
        current={item.current}
        panes={item.panes}
        collapsed={model.search && item.row.panes > 1}
        onScreen={item.onScreen}
        band={item.band}
        movable={movable}
        closable={operate}
        drag={mine ? drag : NO_DRAG}
        acts={acts}
      />
    );
  };

  // the computer cannot be reached (or is gone): what it says, and its Try again
  const line = host && !online ? hostLine(host.conn, now, null, lastSeenAt(host), false) : null;
  const foot = keyboard > 0 ? keyboard - insets.bottom + 8 : 8;
  const more = model.search && seen.last < model.items.length - 1;

  return (
    <View
      collapsable={false}
      style={[styles.root, height !== undefined ? { height } : styles.grow, hidden && styles.hidden]}
      accessibilityElementsHidden={hidden}
      importantForAccessibility={hidden ? "no-hide-descendants" : "auto"}
    >
      <SheetHeader title={host ? tabListTitle(model.total, name) : "Tabs"} onClose={close} />
      {model.search ? (
        <View style={styles.searchRow}>
          <Field icon="search" label="Filter tabs" placeholder="Filter tabs" value={query} onChangeText={setQuery} autoCapitalize="none" autoCorrect={false} returnKeyType="search" style={styles.search} />
          <View style={styles.count} accessible accessibilityLabel={`${model.total} tabs`}>
            <Text style={styles.countText} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
              {model.total} tabs
            </Text>
          </View>
        </View>
      ) : null}
      {error ? <ErrorText style={styles.error}>{error}</ErrorText> : null}
      <View style={styles.grow}>
        <Lifted.Provider value={lifted}>
          <FlashList
            ref={list}
            data={model.items}
            keyExtractor={(it: TabListItem) => it.key}
            renderItem={render}
            extraData={[now, drag, home]}
            CellRendererComponent={LiftCell}
            scrollEnabled={drag.band === null}
            keyboardDismissMode="on-drag"
            keyboardShouldPersistTaps="handled"
            contentContainerStyle={styles.listPad}
            onViewableItemsChanged={onViewable}
            viewabilityConfig={HALF_SEEN}
            maintainVisibleContentPosition={{ disabled: true }}
          />
        </Lifted.Provider>
        {model.items.length === 0 ? (
          <View style={styles.emptyOver} pointerEvents="box-none">
            <View style={styles.emptyBox}>
              <Text style={styles.emptyTitle} accessibilityRole="header">
                {!host ? "Computer not found" : line ? awayTitle(host.conn, name) : query.trim() ? "No tab matches" : `No tabs on ${name}`}
              </Text>
              <Text style={styles.emptyLine}>{!host ? "It is no longer paired." : line ? line.text : query.trim() ? `Nothing named “${query.trim()}”.` : "Open one with New tab."}</Text>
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
      <View style={[styles.foot, { paddingBottom: foot }]}>
        {model.search && model.items.length > 0 ? (
          <View style={styles.showing}>
            <Text style={styles.showingText} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
              {showingText(seen.first, seen.last, model.items.length)}
            </Text>
            {more ? (
              <Text style={styles.showingText} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
                Scroll for more
              </Text>
            ) : null}
          </View>
        ) : null}
        <Button label="New tab" variant="primary" disabled={!host || !online || !operate || !canNewTab(host)} onPress={newTab} maxFontSizeMultiplier={CONTROL_FONT_SCALE} />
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
  current: boolean;
  panes: PaneLine[];
  /** A split tab past five tabs: "· 2 panes" on its line, no pane rows. */
  collapsed: boolean;
  onScreen: number | null;
  band: Band | null;
  /** Its computer serves `move` to this device. */
  movable: boolean;
  /** This device may close it. */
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

/** A state badge's tone (the renders' pills): idle neutral, working the accent's tint, needs you amber, failed red. */
const BADGE_TONE: Record<TabKind, { fill: "raised" | "accentBadge" | "warningBadge" | "errorBadge"; text: "textSoft" | "accent" | "warning" | "error" }> = {
  idle: { fill: "raised", text: "textSoft" },
  working: { fill: "accentBadge", text: "accent" },
  needs: { fill: "warningBadge", text: "warning" },
  failed: { fill: "errorBadge", text: "error" },
};

/** A tab's state as its pill: the word, after its mark (working's ring, needs you's dot, failed's ✕). */
export function StateBadge({ kind }: { kind: TabKind }) {
  const colors = useColors();
  const styles = useStyles();
  const tone = BADGE_TONE[kind];
  const fill = tone.fill === "raised" ? colors.raised : colors.tints[tone.fill];
  return (
    <View style={[styles.badge, { backgroundColor: fill }]}>
      {kind === "working" ? <Icon name="rerun" size={11} color={colors.accent} /> : kind === "needs" ? <View style={[styles.badgeDot, { backgroundColor: colors.warning }]} /> : kind === "failed" ? <Icon name="close" size={10} color={colors.error} /> : null}
      <Text style={[styles.badgeText, { color: colors[tone.text] }]} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
        {BADGE[kind]}
      </Text>
    </View>
  );
}

// re-rendered only when what it draws changed: the sheet re-renders on every publish and clock tick
const TabItem = memo(
  function TabItem({ r, folder, current, panes, collapsed, onScreen, band, movable, closable, drag, acts }: TabItemProps) {
    const colors = useColors();
    const styles = useStyles();
    const stacked = useStacked();
    const tabDrag = band && drag.band === band.id ? drag.d : NO_DRAG.d;
    const panesDrag = drag.band === paneBand(r.key) ? drag.d : NO_DRAG.d;
    const dragging = tabDrag.active !== null;
    const lifted = dragging && tabDrag.active === band?.index;
    const line = [folder, collapsed ? `${r.panes} panes` : ""].filter(Boolean).join(" · ");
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
          // the tab's card: its row, then a split tab's pane rows, indented
          <View style={[styles.card, current && styles.cardCurrent, lifted && styles.lifted]} onLayout={(e) => acts.current.measured(`tab:${r.key}`, e.nativeEvent.layout.height)}>
            <View style={styles.rowLine}>
              {handle.grip(
                <Pressable
                  accessibilityRole="button"
                  accessibilityState={{ selected: current }}
                  accessibilityLabel={spokenLabel(r.title, current ? "current tab" : null, folder, r.panes > 1 ? `${r.panes} panes` : null, r.state)}
                  accessibilityActions={handle.accessibilityActions}
                  onAccessibilityAction={handle.onAccessibilityAction}
                  disabled={r.pane === null}
                  onPress={() => r.pane !== null && acts.current.open(r.pane, current)}
                  style={({ pressed }) => [styles.row, pressed && styles.pressed]}
                >
                  <Tile agent={r.agent} program={r.program} size={36} radius={18} promptSize={12} logoSize={20} />
                  <View style={styles.text}>
                    <View style={styles.nameLine}>
                      <Text style={[styles.name, current && styles.nameCurrent]} numberOfLines={stacked ? 2 : 1} ellipsizeMode="middle">
                        {r.title}
                      </Text>
                      {current ? <Icon name="check" size={13} color={colors.accent} /> : null}
                    </View>
                    {line ? (
                      <Text style={[styles.line, current && styles.lineCurrent]} numberOfLines={stacked ? 2 : 1} ellipsizeMode="head">
                        {line}
                      </Text>
                    ) : null}
                  </View>
                  <StateBadge kind={r.kind} />
                  {dragging ? <Icon name="grip" size={16} color={colors.textDim} /> : null}
                </Pressable>,
              )}
              {closable && r.pane !== null ? <CloseX label={`Close ${r.title}`} onPress={() => acts.current.close(r.pane!, "tab")} /> : null}
            </View>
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
                {(h) => <PaneItem tab={r.title} p={p} current={onScreen === p.id} closable={closable} acts={acts} handle={h} />}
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

/** One pane of a split tab, indented under it (the Tab list 4 render): its state's dot, "pane 1 · pnpm dev", its ×. */
function PaneItem({ tab, p, current, closable, acts, handle }: { tab: string; p: PaneLine; current: boolean; closable: boolean; acts: RefObject<Acts>; handle: RowHandle }) {
  const styles = useStyles();
  return (
    <View style={[styles.paneRow, handle.lifted && styles.paneLifted]}>
      <Pressable
        accessibilityRole="button"
        accessibilityState={{ selected: current }}
        accessibilityLabel={spokenLabel(paneSaid(p.number, p.name), current ? "on screen" : null)}
        accessibilityActions={handle.accessibilityActions}
        onAccessibilityAction={handle.onAccessibilityAction}
        onPress={() => acts.current.open(p.id, false)}
        style={({ pressed }) => [styles.pane, pressed && styles.pressed]}
      >
        <StatusMark kind={p.kind} size={6} />
        <Text style={[styles.paneName, current && styles.paneOn]} numberOfLines={1} ellipsizeMode="middle" maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
          {paneText(p.number, p.name)}
        </Text>
      </Pressable>
      {closable ? <CloseX label={`Close ${tab} pane ${p.number}`} onPress={() => acts.current.close(p.id, "pane")} /> : null}
    </View>
  );
}

const useStyles = makeStyles((colors) => ({
  root: { backgroundColor: colors.sheet },
  grow: { flex: 1 },
  hidden: { opacity: 0 },
  pressed: { opacity: 0.75 },
  // the search (past five tabs): the field, then the count's pill, 8 apart, 16 in
  searchRow: { flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 16, paddingBottom: 8 },
  search: { flex: 1, borderRadius: 23 },
  count: { height: 46, paddingHorizontal: 14, borderRadius: 23, backgroundColor: colors.surface, alignItems: "center", justifyContent: "center" },
  countText: { fontFamily: mono, color: colors.textMuted, fontSize: 12 },
  error: { paddingHorizontal: 16, paddingBottom: 8 },
  // R13: the rows 8 apart, 16 in
  listPad: { paddingHorizontal: 16, paddingBottom: 8 },
  // a tab's card: the surface (the current one on the accent's tint), radius 14, 8 under
  card: { backgroundColor: colors.surface, borderRadius: 14, marginBottom: 8, overflow: "hidden" },
  cardCurrent: { backgroundColor: colors.tints.selected },
  // lifted (a drag): the raised ground and the soft shadow under it
  lifted: { backgroundColor: colors.raised, overflow: "visible", elevation: 6, shadowColor: "#000", shadowOpacity: 0.6, shadowRadius: 20, shadowOffset: { width: 0, height: 18 } },
  rowLine: { flexDirection: "row", alignItems: "center", paddingRight: 10 },
  // the row: 60 pt, 8 over and under, 10 in, 12 between
  row: { flex: 1, minWidth: 0, minHeight: TAB_ROW_H, flexDirection: "row", alignItems: "center", gap: 12, paddingVertical: 8, paddingLeft: 10, paddingRight: 8 },
  text: { flex: 1, minWidth: 0, gap: 2 },
  nameLine: { flexDirection: "row", alignItems: "center", gap: 6 },
  name: { flexShrink: 1, fontFamily: monoMedium, color: colors.textBright, fontSize: 14.5, lineHeight: 19 },
  nameCurrent: { color: colors.accent },
  line: { fontFamily: mono, color: colors.textMuted, fontSize: 12, lineHeight: 16 },
  lineCurrent: { color: colors.accent },
  // the state's pill: fully round (R13), 24 pt, 8 in, its mark 4 before the word
  badge: { flexDirection: "row", alignItems: "center", gap: 4, height: 24, paddingHorizontal: 8, borderRadius: 12 },
  badgeDot: { width: 6, height: 6, borderRadius: 3 },
  badgeText: { fontFamily: ui(600), fontSize: 12 },
  // a pane row: 24 pt in under its tab, the page's ground, radius 10, 36 pt, 6 between
  paneRow: { flexDirection: "row", alignItems: "center", marginLeft: 24, marginRight: 10, marginBottom: 8, paddingRight: 4, borderRadius: 10, backgroundColor: colors.bg },
  pane: { flex: 1, minWidth: 0, minHeight: 36, flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 10 },
  paneLifted: { backgroundColor: colors.raised, elevation: 6, shadowColor: "#000", shadowOpacity: 0.6, shadowRadius: 20, shadowOffset: { width: 0, height: 18 } },
  paneName: { flex: 1, minWidth: 0, fontFamily: mono, fontSize: 12.5, lineHeight: 16, color: colors.textMuted },
  paneOn: { color: colors.textBright },
  emptyOver: { position: "absolute", top: 0, right: 0, bottom: 0, left: 0, justifyContent: "center" },
  emptyBox: { flex: 1, alignItems: "center", justifyContent: "center", gap: 6, paddingHorizontal: 40 },
  emptyAction: { marginTop: 6 },
  emptyTitle: { fontFamily: ui(600), color: colors.textBright, fontSize: 16, lineHeight: 21, textAlign: "center" },
  emptyLine: { fontFamily: ui(400), color: colors.textMuted, fontSize: 14, lineHeight: 20, textAlign: "center" },
  // the foot: "Showing 1–9 of 40" over New tab, 16 in
  foot: { paddingTop: 8, paddingHorizontal: 16, gap: 10 },
  showing: { flexDirection: "row", justifyContent: "space-between", paddingHorizontal: 4 },
  showingText: { fontFamily: mono, color: colors.textMuted, fontSize: 11.5 },
}));
