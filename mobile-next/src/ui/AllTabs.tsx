import { useActionScope } from "@/ui/useActionScope";
import { FlashList, type FlashListRef } from "@shopify/flash-list";
import { useLocalSearchParams, useRouter } from "expo-router";
import { createContext, memo, useContext, useEffect, useRef, useState, type RefObject } from "react";
import { AccessibilityInfo, Keyboard, Platform, Pressable, ScrollView, Text, View, type ViewProps } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { allTabs, sheetSubtitle, stateLine, type Band, type Current, type PaneLine, type SheetItem } from "@/allTabs";
import { canMove, canOperate, type HostView } from "@/fleet";
import type { MoveKind } from "@/protocol/types";
import { movedText } from "@/reorder";
import { idleSince, sameTabRow, seenWorking, tabKey, tabKind, trackIdle, type RowContext, type SheetFilter, type TabKind, type TabRow } from "@/now";
import { fleet, useApp, useLock } from "@/runtime";
import { replacedPairing } from "@/stores";
import { Tile } from "@/ui/Avatar";
import { Button } from "@/ui/Button";
import { hostLine, lastSeenAt, pairedText, updating } from "@/ui/connStatus";
import { Field } from "@/ui/Field";
import { FilterChip } from "@/ui/FilterChip";
import { spokenLabel } from "@/ui/format";
import { hostDot } from "@/ui/hostDot";
import { canNewTab } from "@/ui/newTab";
import { ErrorText } from "@/ui/Notice";
import { ReorderRow, type Dragging, type RowHandle } from "@/ui/ReorderRow";
import { ChevronTitle, headerTop, IconButton } from "@/ui/Screen";
import { useSheetHeight } from "@/ui/sheet";
import { SheetHeader } from "@/ui/SheetHeader";
import { StatusMark } from "@/ui/StatusMark";
import { CONTROL_FONT_SCALE, mono, monoMedium, radius, ui, makeStyles, useColors, useStacked } from "@/ui/theme";
import { sheetEmpty } from "@/ui/sheetCopy";
import { useNow } from "@/ui/useNow";

const FILTERS: { filter: SheetFilter; text: string; dot: "warning" | "accent" | "error" | null }[] = [
  { filter: "all", text: "All", dot: null },
  { filter: "needs", text: "Needs you", dot: "warning" },
  { filter: "working", text: "Working", dot: "accent" },
  { filter: "failed", text: "Failed", dot: "error" },
];

/** A state word's colour: Needs you amber, Working blue, a failed exit coral. */
const TONE: Record<TabKind, "warning" | "accent" | "error" | "textMuted"> = { needs: "warning", working: "accent", failed: "error", idle: "textMuted" };

const paneRoute = (key: string, id: number) => ({ pathname: "/host/[key]/pane/[id]", params: { key, id: String(id) } }) as const;

/** A tab row's and a pane line's heights before they are measured (`.row`, the pane line). */
const TAB_ROW_H = 52;
const PANE_LINE_H = 36;

/** Which list is being dragged (a band of tabs, or a split tab's panes: `panes:<tab>`) and where. */
interface SheetDrag {
  band: string | null;
  d: Dragging;
}
const NO_DRAG: SheetDrag = { band: null, d: { active: null, slot: 0 } };
const paneBand = (tabKey: string) => `panes:${tabKey}`;

/**
 * The All tabs sheet (the UxTabs board): every tab of every paired computer, grouped by computer,
 * what waits for you first; a split tab's panes under it, one tap each. A computer's header says
 * how it is reached and carries its fix (Try again, Pair again) or + New tab. The state filters
 * on top, the search and the Computers button at the thumb.
 *
 * `sheet`: over a pane (the dock's grid and switcher, the old Tabs, Panes and host routes), the
 * pane's tab raised. `page`: the root, under everything, when there is no last pane to open.
 */
export function AllTabs({ mode }: { mode: "sheet" | "page" }) {
  const colors = useColors();
  const styles = useStyles();
  const router = useRouter();
  const insets = useSafeAreaInsets();
  const s = useApp();
  const lock = useLock();
  const params = useLocalSearchParams<{ key?: string; pane?: string }>();
  const scope = useActionScope(`${params.key}:${params.pane}`);
  const sheet = mode === "sheet";
  const height = useSheetHeight("allTabs");

  // Presented natively above the app's lock screen: when the app locks, close it.
  useEffect(() => {
    if (sheet && lock.locked && scope.leave()) router.back();
  }, [sheet, lock.locked, router, scope]);
  const hidden = sheet && (lock.covered || lock.locked);

  const [filter, setFilter] = useState<SheetFilter>("all");
  const [query, setQuery] = useState("");
  // a new search or filter shows what it found from its top, not from wherever the list was
  const list = useRef<FlashListRef<SheetItem>>(null);
  useEffect(() => {
    list.current?.scrollToOffset({ offset: 0, animated: false });
  }, [filter, query]);

  // the search is the sheet's foot: it rides above the keyboard it raises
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

  // the working clocks tick each second, else each 30 s (and each second while a computer counts down to its next try)
  const live = s.hosts.filter((h) => h.conn.status === "open");
  const ticking =
    live.some((h) => h.windows.some((w) => w.tabs.some((t) => tabKind(t) === "working"))) ||
    s.hosts.some((h) => h.conn.status === "closed" && h.conn.retryAt !== null);
  const now = useNow(ticking ? 1000 : 30_000);
  // which tab is idle since when (Idle 12m): set when a tab seen working turns idle
  const kinds = live.flatMap((h) => h.windows.flatMap((w) => w.tabs.map((t) => ({ key: tabKey(h.record.key, t), kind: tabKind(t) }))));
  trackIdle(idleSince, seenWorking, kinds.filter((k) => k.kind === "working"), kinds.filter((k) => k.kind === "idle"), now);

  // the pane under the sheet, else (the root) the pane opened last
  const here = Number(params.pane);
  const current: Current | null =
    sheet && params.key && Number.isFinite(here) && params.pane !== undefined
      ? { host: params.key, pane: here }
      : !sheet && s.lastView && s.lastView.pane !== null
        ? { host: s.lastView.host, pane: s.lastView.pane }
        : null;
  const ctx: RowContext = { now, multi: s.hosts.length > 1, waitingSince: (h, p, w) => fleet.waitingSince(h, p, w), asked: s.asked };
  const model = allTabs(s.hosts, ctx, { filter, query, current });
  const narrowed = filter !== "all" || query.trim() !== "";

  // Hold a tab and drag it among its computer's tabs in the same state (its band), or hold a
  // split tab's pane line and drag it among the tab's panes; Move up / Move down for a screen
  // reader. A tab takes the computer's place of the tab it is dropped on. One drag at a time.
  const [drag, setDrag] = useState<SheetDrag>(NO_DRAG);
  const [moveError, setMoveError] = useState<string | null>(null);
  const movable = new Set(s.hosts.filter((h) => canMove(h)).map((h) => h.record.key));
  // each tab's measured height (with its pane lines), by item key
  const heights = useRef(new Map<string, number>());
  const tabItems = model.items.filter((i): i is Extract<SheetItem, { type: "tab" }> => i.type === "tab");
  const bandItems = (band: string) => tabItems.filter((i) => i.band?.id === band).sort((a, b) => a.band!.index - b.band!.index);
  const move = (host: string, pane: number, kind: MoveKind, to: number, name: string, place: number, count: number) => {
    setMoveError(null);
    void fleet.moveShell(host, pane, kind, to).then((r) => {
      if (!r.ok) return setMoveError(r.message);
      AccessibilityInfo.announceForAccessibility(movedText(name, place, count));
    });
  };
  // the row the drag lifted, drawn above the cells after it
  const lifted =
    drag.band === null || drag.d.active === null
      ? -1
      : model.items.findIndex((i) => i.type === "tab" && ((i.band?.id === drag.band && i.band.index === drag.d.active) || paneBand(i.row.key) === drag.band));

  const close = () => {
    if (!scope.leave()) return;
    if (router.canGoBack()) router.back();
    else router.replace("/");
  };
  // a pane: the one under the sheet stays; another takes its place, so Back leads where it led
  // `onScreen`: the tapped row holds the pane under the sheet (its tab is the current one)
  const open = (host: string, id: number, onScreen: boolean) => {
    if (!sheet) {
      router.push(paneRoute(host, id));
      return;
    }
    if (!scope.leave()) return;
    router.dismiss();
    if (current && current.host === host && (current.pane === id || onScreen)) return;
    if (current) router.replace(paneRoute(host, id));
    else router.push(paneRoute(host, id));
  };
  // the New sheet: over a pane the new tab takes its place (both sheets close); from the root it opens over it
  const newTab = (host: string) => router.push({ pathname: "/new", params: { key: host, from: current && sheet ? "sheet" : "home" } });
  const computers = () =>
    router.push({ pathname: "/computers", params: { key: current?.host ?? s.hosts[0]?.record.key ?? "", ...(sheet ? { over: "sheet" } : null) } });
  // the camera is a page: over a pane the sheet closes first
  const pairAgain = () => {
    if (sheet) {
      if (!scope.leave()) return;
      router.dismiss();
    }
    router.push("/scan");
  };

  // the rows' actions, read when used: the memoized rows keep the first callbacks they got
  const acts = useRef<Acts>(null!);
  useEffect(() => {
    acts.current = {
      open,
      newTab,
      retry: (key) => fleet.retry(key),
      pairAgain,
      connection: (key) => router.push({ pathname: "/connection", params: { key } }),
      setDrag: (band, d) => setDrag(d.active === null ? NO_DRAG : { band, d }),
      measured: (key, h) => void heights.current.set(key, h),
      heights: (band) => bandItems(band).map((i) => heights.current.get(i.key) ?? TAB_ROW_H + i.panes.length * PANE_LINE_H),
      moveTab: (band, from, to) => {
        const list = bandItems(band);
        const r = list[from]?.row;
        const dest = list[to]?.row;
        if (r && r.pane !== null && dest) move(r.host, r.pane, "tab", dest.tab.index, r.title, to, list.length);
      },
      movePane: (host, panes, from, to) => {
        const p = panes[from];
        if (p) move(host, p.id, "pane", to, p.name, to, panes.length);
      },
    };
  });

  const records = s.hosts.map((h) => h.record);
  const twin = (h: HostView) => s.hosts.some((o) => o !== h && o.record.name === h.record.name);
  const empty = sheetEmpty(query, filter, FILTERS.find((f) => f.filter === filter)?.text ?? filter);

  const render = ({ item }: { item: SheetItem }) => {
    switch (item.type) {
      case "group":
        return <GroupHeader host={item.host} now={now} twin={twin(item.host)} replaced={replacedPairing(item.host.record, records)} acts={acts} />;
      case "tab": {
        const mine = drag.band !== null && (drag.band === item.band?.id || drag.band === paneBand(item.row.key));
        return (
          <TabItem
            r={item.row}
            current={item.current}
            first={item.first}
            last={item.last}
            panes={item.panes}
            onScreen={item.onScreen}
            band={item.band}
            movable={movable.has(item.row.host)}
            drag={mine ? drag : NO_DRAG}
            acts={acts}
          />
        );
      }
    }
  };

  // every filter with its count, a zero one too: it shows its empty line, never a blank
  const chips = (
    <View style={styles.chips}>
      <ScrollView horizontal showsHorizontalScrollIndicator={false} contentContainerStyle={styles.chipsRow} accessibilityRole="toolbar" accessibilityLabel="Show" keyboardShouldPersistTaps="handled">
        {FILTERS.map((f) => (
          <FilterChip key={f.filter} label={f.text} count={model.counts[f.filter]} dot={f.dot ? colors[f.dot] : undefined} selected={filter === f.filter} onPress={() => setFilter(f.filter)} />
        ))}
      </ScrollView>
    </View>
  );
  const subtitle = sheetSubtitle(model.computers, model.tabs);
  const foot = sheet ? (keyboard > 0 ? keyboard - insets.bottom + 8 : 8) : keyboard > 0 ? keyboard + 8 : insets.bottom + 8;

  return (
    <View
      collapsable={false}
      style={[sheet ? styles.root : styles.page, sheet && height !== undefined ? { height } : styles.grow, hidden && styles.hidden]}
      accessibilityElementsHidden={hidden}
      importantForAccessibility={hidden ? "no-hide-descendants" : "auto"}
    >
      {sheet ? (
        <SheetHeader title="All tabs" subtitle={subtitle} onClose={close} />
      ) : (
        <View style={[styles.pageHead, { paddingTop: headerTop(insets.top) }]}>
          <ChevronTitle title="All tabs" />
          <Text style={styles.subtitle} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            {subtitle}
          </Text>
        </View>
      )}
      {chips}
      {/* the keychain could not be read (locked, say): say so and offer to read it again, never a blank list */}
      {!sheet && s.loadError ? (
        <View style={styles.loadError}>
          <ErrorText>{`Could not read this device’s keys: ${s.loadError}. Unlock the device, then try again.`}</ErrorText>
          <Button label="Try again" variant="primary" onPress={() => void fleet.retryInit()} />
        </View>
      ) : null}
      {/* a move the computer refused (another window's place, a pinned tab leaving the pinned ones) */}
      {moveError ? <ErrorText style={styles.moveError}>{moveError}</ErrorText> : null}
      {/* virtualized: a hundred tabs draw the screenful in view, not every row */}
      <View style={styles.grow}>
        <Lifted.Provider value={lifted}>
          <FlashList
            ref={list}
            data={model.items}
            keyExtractor={(it: SheetItem) => it.key}
            getItemType={(it: SheetItem) => it.type}
            renderItem={render}
            extraData={[now, drag]}
            CellRendererComponent={LiftCell}
            // a drag never scrolls the list under it
            scrollEnabled={drag.band === null}
            keyboardDismissMode="on-drag"
            keyboardShouldPersistTaps="handled"
            contentContainerStyle={styles.listPad}
            // a filter or a search that leaves nothing says so: a line, never a blank sheet
            ListEmptyComponent={
              narrowed ? (
                <View style={styles.emptyBox}>
                  <Text style={styles.emptyTitle} accessibilityRole="header">
                    {empty.title}
                  </Text>
                  <Text style={styles.emptyLine}>{empty.line}</Text>
                  {filter !== "all" ? <Button label="Show all tabs" size="small" onPress={() => setFilter("all")} style={styles.emptyAll} /> : null}
                </View>
              ) : null
            }
          />
        </Lifted.Provider>
      </View>
      <View style={[styles.foot, { paddingBottom: foot }]}>
        <Field
          icon="search"
          label="Search tabs"
          placeholder="Search tabs"
          value={query}
          onChangeText={setQuery}
          autoCapitalize="none"
          autoCorrect={false}
          returnKeyType="search"
          style={styles.search}
        />
        <IconButton glass icon="computer" label="Computers" hint="Every paired computer, Connection, Pair a computer and Settings" onPress={computers} />
      </View>
    </View>
  );
}

/** What a row does, read through a ref so a memoized row never calls the callbacks of an old render. */
interface Acts {
  open: (host: string, pane: number, onScreen: boolean) => void;
  newTab: (host: string) => void;
  retry: (host: string) => void;
  pairAgain: () => void;
  connection: (host: string) => void;
  /** A drag in `band` lifted, moved over a place, or ended (`active` null). */
  setDrag: (band: string, d: Dragging) => void;
  /** A tab's height with its pane lines, as laid out. */
  measured: (key: string, height: number) => void;
  /** The heights of a band's tabs, in its order. */
  heights: (band: string) => readonly number[];
  moveTab: (band: string, from: number, to: number) => void;
  movePane: (host: string, panes: readonly PaneLine[], from: number, to: number) => void;
}

/**
 * The list's cell (FlashList's own is a View): the cell of the row being dragged draws above the
 * cells after it (each cell is a sibling of the others, so the row's own zIndex stays inside its
 * cell). The lifted item's index comes through `Lifted`. Always with a zIndex: a cell that got
 * one only when lifted remounted the row under the finger, and iOS ended the drag.
 */
const Lifted = createContext(-1);
function LiftCell({ index, style, ...rest }: ViewProps & { index: number }) {
  const lifted = useContext(Lifted);
  return <View {...rest} style={[style, { zIndex: lifted === index ? 2 : 0 }]} />;
}

/**
 * A computer's header (the board's `.lab`): its dot, its name and how it is reached, and on the
 * other side its one action: + New tab while it is reached, else its fix (Try again, Pair again).
 * The name and its line open Connection.
 */
function GroupHeader({ host, now, twin, replaced, acts }: { host: HostView; now: number; twin: boolean; replaced: boolean; acts: RefObject<Acts> }) {
  const colors = useColors();
  const styles = useStyles();
  const stacked = useStacked();
  const key = host.record.key;
  const name = host.record.name;
  const online = host.conn.status === "open";
  const line = hostLine(host.conn, now, null, lastSeenAt(host), replaced);
  const paired = twin ? pairedText(host.record.pairedAt, now) : "";
  const viewOnly = !canOperate(host);
  const text = [name, line.text, paired, viewOnly ? "view only" : ""].filter(Boolean).join(" · ");
  const failed = host.conn.status === "failed";
  const unreachable = !online && !updating(host.conn);
  const action: { label: string; spoken: string; run: () => void } | null = online
    ? !viewOnly && canNewTab(host)
      ? { label: "+ New tab", spoken: `New tab on ${name}`, run: () => acts.current.newTab(key) }
      : null
    : unreachable && failed && host.conn.failure === "auth"
      ? { label: "Pair again", spoken: `Pair ${name} again`, run: () => acts.current.pairAgain() }
      : line.retry
        ? { label: "Try again", spoken: `Try again to reach ${name}`, run: () => acts.current.retry(key) }
        : null;
  return (
    <View style={styles.groupBox}>
      <View style={[styles.group, stacked && styles.groupStacked]}>
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={spokenLabel(name, line.text, paired, viewOnly && "view only", "Connection details")}
          accessibilityHint={line.hint ?? undefined}
          // drawn 24 (the board), touched 44
          hitSlop={{ top: 10, bottom: 10 }}
          onPress={() => acts.current.connection(key)}
          style={({ pressed }) => [styles.groupMain, pressed && styles.pressed]}
        >
          <View style={[styles.dot, { backgroundColor: colors[hostDot(host)] }]} />
          {/* two lines before a cut: "Can't reach it · last seen 2h ago" keeps its age */}
          <Text style={styles.groupText} numberOfLines={stacked ? undefined : 2}>
            {text}
          </Text>
        </Pressable>
        {action ? (
          <Pressable accessibilityRole="button" accessibilityLabel={action.spoken} hitSlop={14} onPress={action.run} style={({ pressed }) => pressed && styles.pressed}>
            <Text style={styles.groupAction} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
              {action.label}
            </Text>
          </Pressable>
        ) : null}
      </View>
      {host.notice ? <ErrorText style={styles.notice}>{host.notice}</ErrorText> : null}
    </View>
  );
}

interface TabItemProps {
  r: TabRow;
  current: boolean;
  first: boolean;
  last: boolean;
  panes: PaneLine[];
  onScreen: number | null;
  band: Band | null;
  /** Its computer serves `move` to this device. */
  movable: boolean;
  /** The sheet's drag when it is this tab's band or its panes', else NO_DRAG. */
  drag: SheetDrag;
  acts: RefObject<Acts>;
}

const samePanes = (a: readonly PaneLine[], b: readonly PaneLine[]) =>
  a.length === b.length && a.every((p, i) => { const q = b[i]!; return p.id === q.id && p.number === q.number && p.name === q.name && p.program === q.program && p.agent === q.agent && p.kind === q.kind; });

const sameBand = (a: Band | null, b: Band | null) => a === b || (!!a && !!b && a.id === b.id && a.index === b.index && a.count === b.count);

// re-rendered only when what it draws changed: the sheet re-renders on every publish and clock tick
const TabItem = memo(
  function TabItem({ r, current, first, last, panes, onScreen, band, movable, drag, acts }: TabItemProps) {
    const colors = useColors();
    const styles = useStyles();
    const stacked = useStacked();
    const st = stateLine(r);
    const said = [st.word, st.rest].filter(Boolean).join(" · ");
    const tabDrag = band && drag.band === band.id ? drag.d : NO_DRAG.d;
    const panesDrag = drag.band === paneBand(r.key) ? drag.d : NO_DRAG.d;
    return (
      <ReorderRow
        holdGrip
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
          // the card's part for this tab: its row, then a split tab's pane lines
          <View style={[styles.card, first ? styles.first : styles.rule, last && styles.last]} onLayout={(e) => acts.current.measured(tabItemKey(r), e.nativeEvent.layout.height)}>
            {handle.grip(
              <Pressable
                accessibilityRole="button"
                accessibilityState={{ selected: current }}
                accessibilityLabel={spokenLabel(r.title, current ? "current tab" : null, r.panes > 1 ? `${r.panes} panes` : null, r.state, said)}
                accessibilityActions={handle.accessibilityActions}
                onAccessibilityAction={handle.onAccessibilityAction}
                disabled={r.pane === null}
                onPress={() => r.pane !== null && acts.current.open(r.host, r.pane, current)}
                style={({ pressed }) => [styles.row, current && styles.current, pressed && styles.pressed]}
              >
                <Tile agent={r.agent} program={r.program} size={24} radius={6} promptSize={11} logoSize={16} />
                <View style={styles.text}>
                  <Text style={styles.title} numberOfLines={stacked ? 2 : 1}>
                    {r.title}
                  </Text>
                  <Text style={styles.line} numberOfLines={stacked ? 2 : 1}>
                    {st.word ? <Text style={{ color: colors[TONE[st.tone]] }}>{st.word}</Text> : null}
                    {st.word && st.rest ? " · " : ""}
                    {st.rest}
                  </Text>
                </View>
                {r.when && r.kind !== "working" ? (
                  <Text style={styles.when} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
                    {r.when}
                  </Text>
                ) : null}
                <StatusMark kind={r.kind} />
              </Pressable>,
            )}
            {panes.map((p, i) => (
              <ReorderRow
                key={p.id}
                index={i}
                count={panes.length}
                rowH={PANE_LINE_H}
                enabled={movable}
                drag={panesDrag}
                setDrag={(d) => acts.current.setDrag(paneBand(r.key), d)}
                onMove={(from, to) => acts.current.movePane(r.host, panes, from, to)}
              >
                {(h) => <PaneItem host={r.host} p={p} current={onScreen === p.id} acts={acts} handle={h} />}
              </ReorderRow>
            ))}
          </View>
        )}
      </ReorderRow>
    );
  },
  (a, b) =>
    a.current === b.current &&
    a.first === b.first &&
    a.last === b.last &&
    a.onScreen === b.onScreen &&
    a.movable === b.movable &&
    a.drag === b.drag &&
    a.acts === b.acts &&
    sameBand(a.band, b.band) &&
    samePanes(a.panes, b.panes) &&
    sameTabRow(a.r, b.r),
);

/** The tab item's key, as the model keys it (allTabs.ts): its measured height is kept under it. */
const tabItemKey = (r: TabRow) => `tab:${r.key}`;

/** One pane of a split tab, under it (the board's inline pane line): its mark, its program, its dot. */
function PaneItem({ host, p, current, acts, handle }: { host: string; p: PaneLine; current: boolean; acts: RefObject<Acts>; handle: RowHandle }) {
  const styles = useStyles();
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityState={{ selected: current }}
      accessibilityLabel={spokenLabel(`Pane ${p.number}: ${p.name}`, current ? "on screen" : null)}
      accessibilityActions={handle.accessibilityActions}
      onAccessibilityAction={handle.onAccessibilityAction}
      onPress={() => acts.current.open(host, p.id, false)}
      style={({ pressed }) => [styles.pane, pressed && styles.pressed]}
    >
      <Tile agent={p.agent} program={p.program} size={18} radius={5} promptSize={9} logoSize={16} />
      <Text style={[styles.paneName, current && styles.paneOn]} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
        {p.name}
      </Text>
      <StatusMark kind={p.kind} />
    </Pressable>
  );
}

const useStyles = makeStyles((colors) => ({
  root: { backgroundColor: colors.sheet },
  page: { backgroundColor: colors.bg },
  grow: { flex: 1 },
  hidden: { opacity: 0 },
  pressed: { opacity: 0.75 },
  // the root page: the sheet's header on the page, under the status bar
  pageHead: { paddingHorizontal: 16, paddingBottom: 6 },
  subtitle: { fontFamily: ui(400), color: colors.textMuted, fontSize: 13, lineHeight: 17, marginTop: 3 },
  // the filters: one row, 4 pt over, 10 under, 12 in
  chips: { paddingTop: 4, paddingBottom: 10 },
  chipsRow: { gap: 6, paddingHorizontal: 12 },
  loadError: { gap: 12, paddingHorizontal: 16, paddingBottom: 12 },
  moveError: { paddingHorizontal: 16, paddingBottom: 8 },
  listPad: { paddingBottom: 12 },
  // `.lab`: JetBrains Mono 11, uppercase, txt3; 18 over, 8 under, 20 in
  groupBox: { paddingTop: 18, paddingBottom: 8, paddingHorizontal: 20, gap: 6 },
  group: { flexDirection: "row", alignItems: "center", gap: 8 },
  groupStacked: { flexDirection: "column", alignItems: "flex-start" },
  groupMain: { flex: 1, minWidth: 0, flexDirection: "row", alignItems: "center", gap: 8, minHeight: 24 },
  dot: { width: 7, height: 7, borderRadius: 4 },
  groupText: { flex: 1, minWidth: 0, fontFamily: mono, fontSize: 11, lineHeight: 15, letterSpacing: 0.9, textTransform: "uppercase", color: colors.textMuted },
  groupAction: { fontFamily: ui(400), fontSize: 12, lineHeight: 16, color: colors.accent },
  notice: { marginTop: 2 },
  // `.list` drawn per tab (its row and pane lines): 12 in, the surface, a line round the card,
  // radius 12 at its ends, which clip the current row's ground
  card: { marginHorizontal: 12, backgroundColor: colors.surface, borderLeftWidth: 1, borderRightWidth: 1, borderColor: colors.hairline, overflow: "hidden" },
  first: { borderTopWidth: 1, borderTopLeftRadius: radius.card, borderTopRightRadius: radius.card },
  last: { borderBottomWidth: 1, borderBottomLeftRadius: radius.card, borderBottomRightRadius: radius.card },
  // `.row`: 52 pt, 9 over and under, 14 in, 12 between; a soft rule above every row but the first
  row: { minHeight: 52, flexDirection: "row", alignItems: "center", gap: 12, paddingVertical: 9, paddingHorizontal: 14 },
  rule: { borderTopWidth: 1, borderTopColor: colors.soft },
  // the current tab (`.row.sel`): the raised ground only, no edge bar
  current: { backgroundColor: colors.tints.selected },
  text: { flex: 1, minWidth: 0 },
  title: { fontFamily: ui(400), color: colors.textBright, fontSize: 15, lineHeight: 20 },
  line: { fontFamily: ui(400), color: colors.textMuted, fontSize: 13, lineHeight: 17, marginTop: 2 },
  when: { fontFamily: monoMedium, color: colors.textMuted, fontSize: 12.5, lineHeight: 16, fontVariant: ["tabular-nums"] },
  // the board's pane line: 56 in (under the tab's name), 6 over and under, JetBrains Mono 12 in txt2
  pane: { minHeight: 36, flexDirection: "row", alignItems: "center", gap: 8, paddingVertical: 6, paddingLeft: 56, paddingRight: 14 },
  paneName: { flex: 1, minWidth: 0, fontFamily: mono, fontSize: 12, lineHeight: 16, color: colors.textSoft },
  paneOn: { color: colors.textBright },
  emptyBox: { alignItems: "center", gap: 6, paddingTop: 40, paddingHorizontal: 24 },
  emptyAll: { marginTop: 8 },
  emptyTitle: { fontFamily: ui(600), color: colors.textBright, fontSize: 15, lineHeight: 20, textAlign: "center" },
  emptyLine: { fontFamily: ui(400), color: colors.textMuted, fontSize: 13, lineHeight: 18, textAlign: "center" },
  // the foot: the search and the Computers button, 8 over, 12 in
  foot: { flexDirection: "row", alignItems: "center", gap: 8, paddingTop: 8, paddingHorizontal: 12 },
  search: { flex: 1 },
}));
