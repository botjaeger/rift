import { useActionScope } from "@/ui/useActionScope";
import { FlashList, type FlashListRef } from "@shopify/flash-list";
import { useFocusEffect, useLocalSearchParams, useRouter } from "expo-router";
import { createContext, memo, useCallback, useContext, useEffect, useRef, useState, type RefObject } from "react";
import { AccessibilityInfo, Keyboard, Platform, Pressable, Text, View, type ViewProps } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { paneChips, previewLines, tabList, type Band, type Current, type PaneLine, type TabListItem } from "@/allTabs";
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
import { Home, Lines } from "@/ui/Home";
import { useConfirm } from "@/ui/ConfirmSheet";
import { canNewPane, canNewTab } from "@/ui/newTab";
import { ErrorText } from "@/ui/Notice";
import { ReorderRow, type Dragging } from "@/ui/ReorderRow";
import { Icon } from "@/ui/Icon";
import { ProgramMark } from "@/ui/ProgramMark";
import { IconButton } from "@/ui/Screen";
import { useSheetHeight } from "@/ui/sheet";
import { SheetHeader } from "@/ui/SheetHeader";
import { StatusMark } from "@/ui/StatusMark";
import { SwipeRow } from "@/ui/SwipeRow";
import { TabMenu } from "@/ui/TabMenu";
import { TEXT_FONT_SCALE, font, radius, space, TOUCH, makeStyles, useColors, useStacked } from "@/ui/theme";
import { UndoClose } from "@/ui/UndoClose";
import { useClose } from "@/ui/useClose";
import { useNow } from "@/ui/useNow";
import { useTabRefresh } from "@/ui/useTabRefresh";

const paneRoute = (key: string, id: number) => ({ pathname: "/host/[key]/pane/[id]", params: { key, id: String(id) } }) as const;

/** A tab row's height before it is measured. */
const TAB_ROW_H = 52;

/** Which list of tabs is being dragged (pinned or not) and where. */
interface SheetDrag {
  band: string | null;
  d: Dragging;
}
const NO_DRAG: SheetDrag = { band: null, d: { active: null, slot: 0 } };

/**
 * The root page is Home (ui/Home.tsx); over a pane, the Tabs sheet. `sheet`: a tap on the pane's
 * tab pill (the old Tabs, Panes and host routes land here too).
 */
export function AllTabs({ mode }: { mode: "sheet" | "page" }) {
  return mode === "page" ? <Home /> : <TabList />;
}

/**
 * The Tabs sheet: "Tabs", + for a new tab, ✕; the computer's tabs in its order, one line each: its
 * program's muted mark (a split's for a split tab), its name and, while there is something to say,
 * its state's mark; the current one on a control's fill; its folder only where another tab has its
 * name. A split tab's panes are buttons on its line, each with its own state's mark: up to four,
 * else three and "+N", which unfolds every pane under the tab. Past five tabs a search ("Search
 * Tabs"). Swipe a row left to close it, hold a pane's button to close the pane (actions of their own
 * for a screen reader). Hold a row and drag it among the tabs (pinned and not pinned apart), or let it
 * go where it is for its preview and menu, as on Home (TabMenu.tsx); Move up / Move down for a screen
 * reader, Move left / Move right on a pane.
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
  // the split tabs whose every pane is unfolded under them ("+N")
  const [opened, setOpened] = useState<ReadonlySet<string>>(() => new Set());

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
  const lifted = drag.band === null || drag.d.active === null ? -1 : model.items.findIndex((i) => i.band?.id === drag.band && i.band.index === drag.d.active);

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
  const confirm = useConfirm(true);
  const closeShell = useClose(key, current?.pane ?? -1, setError, confirm.ask, () => {
    if (scope.leave()) router.dismiss();
  });
  // the tab held: its preview and menu over the sheet
  const [held, setHeld] = useState<TabListItem | null>(null);
  const canPlace = (it: TabListItem, by: -1 | 1) => movable && !!it.band && it.band.index + by >= 0 && it.band.index + by < it.band.count;
  const place = (by: -1 | 1) => {
    const b = held?.band;
    if (b) acts.current.moveTab(b.id, b.index, b.index + by);
  };
  const heldPane = held?.row.pane ?? null;

  // the rows' actions, read when used: the memoized rows keep the first callbacks they got
  const acts = useRef<Acts>(null!);
  useEffect(() => {
    acts.current = {
      open,
      close: (pane, kind) => {
        setSwiped(null);
        closeShell(pane, kind);
      },
      hold: (row) => {
        dismissKeyboard();
        setSwiped(null);
        setHeld(model.items.find((i) => i.row.key === row) ?? null);
      },
      swipe: (row, on) => setSwiped((at) => (on ? row : at === row ? null : at)),
      setDrag: (band, d) => {
        setSwiped(null);
        setDrag(d.active === null ? NO_DRAG : { band, d });
      },
      measured: (k, h) => void heights.current.set(k, h),
      heights: (band) => bandItems(band).map((i) => heights.current.get(i.key) ?? TAB_ROW_H),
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
      unfold: (tab, on) =>
        setOpened((was) => {
          const next = new Set(was);
          if (on) next.add(tab);
          else next.delete(tab);
          return next;
        }),
    };
  });

  const refresh = useTabRefresh(host ? [key] : [], drag.band === null);
  const operate = !!host && canOperate(host);
  const render = ({ item }: { item: TabListItem }) => {
    const mine = drag.band !== null && drag.band === item.band?.id;
    return (
      <TabItem
        r={item.row}
        folder={folderOf(item.row, home)}
        twin={item.twin}
        swiped={swiped === item.key ? swiped : null}
        current={item.current}
        panes={item.panes}
        opened={opened.has(item.row.key)}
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
        accessory={<IconButton icon="add" label="New Tab" hint={host ? `Opens a tab on ${name}` : undefined} disabled={!host || !online || !operate || !canNewTab(host)} onPress={newTab} />}
        titleActions={refresh.actions}
      />
      {model.search ? (
        <Field icon="search" label="Search Tabs" placeholder="Search Tabs" value={query} onChangeText={setQuery} autoCapitalize="none" autoCorrect={false} returnKeyType="search" style={styles.search} />
      ) : null}
      {error ? <ErrorText style={styles.error}>{error}</ErrorText> : null}
      <View style={styles.grow}>
        <Lifted.Provider value={lifted}>
          <FlashList
            ref={list}
            refreshControl={refresh.control}
            data={model.items}
            keyExtractor={(it: TabListItem) => it.key}
            renderItem={render}
            extraData={[now, drag, home, swiped, opened]}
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
            <View style={styles.emptyBox} pointerEvents="box-none">
              {/* the words let a pull through to the list under them */}
              <View style={styles.emptyWords} pointerEvents="none">
                <Text style={styles.emptyTitle} accessibilityRole="header">
                  {!host ? "Computer not found" : line ? awayTitle(host.conn, name) : query.trim() ? "No tab matches" : `No tabs on ${name}`}
                </Text>
                <Text style={styles.emptyLine}>{!host ? "It is no longer paired." : line ? line.text : query.trim() ? `Nothing named “${query.trim()}”.` : "Open one with +."}</Text>
              </View>
              {host && line && refusal(host.conn) ? (
                // a refusal: its name in the red pill, whose tap opens Connection (never Try again)
                <View style={styles.emptyAction}>
                  <RefusedPill word={refusal(host.conn)!} name={name} onPress={() => router.push({ pathname: "/connection", params: { key } })} />
                </View>
              ) : line?.retry ? (
                <Button label="Try Again" size="small" onPress={() => fleet.retry(key)} style={styles.emptyAction} />
              ) : null}
            </View>
          </View>
        ) : null}
      </View>
      <View style={[styles.undo, { bottom: (keyboard > 0 ? keyboard : insets.bottom) + 12 }]} pointerEvents="box-none">
        <UndoClose replace />
      </View>
      {held ? (
        <TabMenu
          inSheet
          visible
          onDismiss={() => setHeld(null)}
          title={held.row.title}
          head={{ mark: <ProgramMark program={held.row.program} agent={held.row.agent} size={20} />, state: held.row.kind === "idle" ? null : <StatusMark kind={held.row.kind} size={18} /> }}
          preview={<Lines lines={previewLines(held.row, 8, home)} />}
          items={[
            { icon: "terminal", label: "Open", onPress: heldPane === null ? undefined : () => open(heldPane, held.current) },
            {
              icon: "newPane",
              label: "Split Pane",
              onPress: host && heldPane !== null && canNewPane(host, heldPane) ? () => router.push({ pathname: "/new", params: { key, pane: String(heldPane), mode: "split", from: current ? "sheet" : "home" } }) : undefined,
            },
            { icon: "arrowUp", label: "Move Up", onPress: canPlace(held, -1) ? () => place(-1) : undefined },
            { icon: "arrowDown", label: "Move Down", onPress: canPlace(held, 1) ? () => place(1) : undefined },
            { icon: "close", label: "Close Tab", destructive: true, onPress: heldPane !== null && canClose(host ?? undefined) ? () => acts.current.close(heldPane, "tab") : undefined },
          ]}
        />
      ) : null}
      {confirm.sheet}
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
  /** A tab held (its row's key): its preview and menu. */
  hold: (row: string) => void;
  /** A row slid open over its Close, or back. */
  swipe: (row: string, open: boolean) => void;
  /** A drag in `band` lifted, moved over a place, or ended (`active` null). */
  setDrag: (band: string, d: Dragging) => void;
  /** A tab's height (with its panes unfolded), as laid out. */
  measured: (key: string, height: number) => void;
  /** The heights of a band's tabs, in its order. */
  heights: (band: string) => readonly number[];
  moveTab: (band: string, from: number, to: number) => void;
  movePane: (panes: readonly PaneLine[], from: number, to: number) => void;
  /** Unfold a split tab's every pane under it, or fold them back. */
  unfold: (tab: string, open: boolean) => void;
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
  /** The slid-open row, when it is this tab's. */
  swiped: string | null;
  current: boolean;
  panes: PaneLine[];
  /** Its pane buttons unfolded under it ("+N" tapped). */
  opened: boolean;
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
  function TabItem({ r, folder, twin, swiped, current, panes, opened, onScreen, band, movable, closable, drag, acts }: TabItemProps) {
    const colors = useColors();
    const styles = useStyles();
    const stacked = useStacked();
    const row = `tab:${r.key}`;
    const drags = movable && !!band && band.count > 1 && r.pane !== null;
    const tabDrag = band && drag.band === band.id ? drag.d : NO_DRAG.d;
    const dragging = tabDrag.active !== null;
    const lifted = dragging && tabDrag.active === band?.index;
    const split = panes.length > 1;
    const chips = paneChips(panes);
    // the pane on screen among those +N hides: +N says so and wears its fill
    const hidesOnScreen = !!chips.more && onScreen !== null && panes.slice(chips.shown.length).some((p) => p.id === onScreen);
    // the tab's mark is muted; the current tab's is bright
    const ink = current ? colors.textBright : colors.textMuted;
    const pane = (p: PaneLine, numbered: boolean) => (
      <PaneChip key={p.id} tab={r.title} p={p} panes={panes} current={onScreen === p.id} onCurrent={current} numbered={numbered} closable={closable && !dragging} movable={movable} acts={acts} />
    );
    return (
      <ReorderRow
        holdGrip
        tilt
        index={band?.index ?? 0}
        count={band?.count ?? 1}
        rowH={TAB_ROW_H}
        heightsOf={band ? () => acts.current.heights(band.id) : undefined}
        enabled={drags}
        drag={tabDrag}
        setDrag={(d) => band && acts.current.setDrag(band.id, d)}
        onMove={(from, to) => band && acts.current.moveTab(band.id, from, to)}
        onHold={() => acts.current.hold(r.key)}
      >
        {(handle) => (
          // the tab's line (its pane buttons on it), then, unfolded, every pane's button. Never
          // flattened: the lifted shadow would make it a native view then, remount the row under the
          // finger and end the drag
          <View collapsable={false} style={[styles.item, lifted && styles.lifted]} onLayout={(e) => acts.current.measured(row, e.nativeEvent.layout.height)}>
            <SwipeRow name={r.title} open={swiped === row} onOpenChange={(on) => acts.current.swipe(row, on)} onClose={() => r.pane !== null && acts.current.close(r.pane, "tab")} enabled={closable && r.pane !== null && !dragging}>
              {(swipe) => (
                <View style={[styles.line, (current || lifted) && styles.rowOn]}>
                  {handle.grip(
                    <Pressable
                      accessibilityRole="button"
                      accessibilityState={{ selected: current }}
                      accessibilityLabel={spokenLabel(r.title, current ? "current tab" : null, folder || null, split ? `${panes.length} panes` : null, r.state)}
                      accessibilityActions={[...handle.accessibilityActions, ...swipe.accessibilityActions, { name: "more", label: "Show menu" }]}
                      onAccessibilityAction={(e) => {
                        handle.onAccessibilityAction(e);
                        swipe.onAccessibilityAction(e);
                        if (e.nativeEvent.actionName === "more") acts.current.hold(r.key);
                      }}
                      disabled={r.pane === null}
                      onPress={() => r.pane !== null && acts.current.open(r.pane, current)}
                      // where a hold lifts nothing, it is the menu at once
                      onLongPress={drags ? undefined : () => acts.current.hold(r.key)}
                      style={({ pressed }) => [styles.row, pressed && !current && styles.rowOn]}
                    >
                      <View style={styles.lead} accessibilityElementsHidden importantForAccessibility="no-hide-descendants">
                        {split ? <Icon name="newPane" size={18} color={ink} /> : <ProgramMark program={r.program} agent={r.agent} size={18} color={ink} />}
                      </View>
                      <View style={styles.text}>
                        <Text style={styles.name} numberOfLines={stacked ? 2 : 1} ellipsizeMode="middle">
                          {r.title}
                        </Text>
                        {twin && folder ? (
                          <Text style={styles.folder} numberOfLines={stacked ? 2 : 1} ellipsizeMode="head">
                            {folder}
                          </Text>
                        ) : null}
                      </View>
                      {/* a split tab's state is on its panes' buttons */}
                      {split || r.kind === "idle" ? null : <StatusMark kind={r.kind} size={18} />}
                      {dragging ? <Icon name="grip" size={18} color={colors.textMuted} /> : null}
                    </Pressable>,
                  )}
                  {split && !opened && !dragging ? (
                    <View style={styles.chips}>
                      {chips.shown.map((p) => pane(p, false))}
                      {chips.more ? (
                        <Pressable
                          accessibilityRole="button"
                          accessibilityLabel={spokenLabel(`${chips.more.count} more panes`, chips.more.kind === "idle" ? null : KIND_WORD[chips.more.kind], hidesOnScreen ? "one on screen" : null)}
                          accessibilityHint="Shows every pane of this tab"
                          onPress={() => acts.current.unfold(r.key, true)}
                          style={({ pressed }) => [styles.chip, current && styles.chipOnRow, hidesOnScreen && styles.chipOn, pressed && styles.chipPressed]}
                        >
                          <Text style={styles.more} maxFontSizeMultiplier={TEXT_FONT_SCALE}>{`+${chips.more.count}`}</Text>
                          {chips.more.kind === "idle" ? null : (
                            <View style={styles.chipMark}>
                              <StatusMark kind={chips.more.kind} size={12} />
                            </View>
                          )}
                        </Pressable>
                      ) : null}
                    </View>
                  ) : null}
                  {split && opened ? <IconButton icon="chevronUp" label="Fold panes" onPress={() => acts.current.unfold(r.key, false)} /> : null}
                </View>
              )}
            </SwipeRow>
            {split && opened ? <View style={[styles.unfolded, current && styles.rowOn]}>{panes.map((p) => pane(p, true))}</View> : null}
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
    a.opened === b.opened &&
    a.onScreen === b.onScreen &&
    a.movable === b.movable &&
    a.closable === b.closable &&
    a.drag === b.drag &&
    a.acts === b.acts &&
    sameBand(a.band, b.band) &&
    samePanes(a.panes, b.panes) &&
    sameTabRow(a.r, b.r),
);

const KIND_WORD = { needs: "needs you", working: "working", failed: "failed", idle: "idle" } as const;

/** A pane's spoken name: "Pane 2: cargo", "Pane 2" for one named for its place. */
export function paneSaid(number: number, name: string): string {
  return name.toLowerCase() === `pane ${number}` ? `Pane ${number}` : `Pane ${number}: ${name}`;
}

/**
 * One pane of a split tab, a button on its tab's line (or, unfolded, under it with its number):
 * its program's mark and, while there is something to say, its state's small mark in the corner.
 * Tap opens it; hold closes it (as a Home row's hold closes its tab); a screen reader also gets
 * Close and Move left / Move right.
 */
function PaneChip({ tab, p, panes, current, onCurrent, numbered, closable, movable, acts }: { tab: string; p: PaneLine; panes: readonly PaneLine[]; current: boolean; onCurrent: boolean; numbered: boolean; closable: boolean; movable: boolean; acts: RefObject<Acts> }) {
  const colors = useColors();
  const styles = useStyles();
  const at = p.number - 1;
  const actions = [
    ...(closable ? [{ name: "close", label: `Close ${tab} pane ${p.number}` }] : []),
    ...(movable && at > 0 ? [{ name: "left", label: "Move left" }] : []),
    ...(movable && at < panes.length - 1 ? [{ name: "right", label: "Move right" }] : []),
  ];
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityState={{ selected: current }}
      accessibilityLabel={spokenLabel(paneSaid(p.number, p.name), p.kind === "idle" ? null : KIND_WORD[p.kind], current ? "on screen" : null)}
      accessibilityActions={actions}
      onAccessibilityAction={(e) => {
        if (e.nativeEvent.actionName === "close") acts.current.close(p.id, "pane");
        else if (e.nativeEvent.actionName === "left") acts.current.movePane(panes, at, at - 1);
        else if (e.nativeEvent.actionName === "right") acts.current.movePane(panes, at, at + 1);
      }}
      onPress={() => acts.current.open(p.id, false)}
      onLongPress={closable ? () => acts.current.close(p.id, "pane") : undefined}
      style={({ pressed }) => [styles.chip, numbered && styles.chipWide, onCurrent && styles.chipOnRow, current && styles.chipOn, pressed && styles.chipPressed]}
    >
      <ProgramMark program={p.program} agent={p.agent} size={16} color={current ? colors.textBright : colors.textMuted} />
      {numbered ? (
        <Text style={[styles.chipNumber, current && styles.chipNumberOn]} maxFontSizeMultiplier={TEXT_FONT_SCALE}>
          {p.number}
        </Text>
      ) : null}
      {p.kind === "idle" ? null : (
        <View style={numbered ? styles.chipMarkInline : styles.chipMark}>
          <StatusMark kind={p.kind} size={12} />
        </View>
      )}
    </Pressable>
  );
}

// 52 pt lines edge to edge, 20 in, 12 between; every row paints its own opaque ground (Close lies under it)
const useStyles = makeStyles((colors) => ({
  root: { backgroundColor: colors.sheet },
  grow: { flex: 1 },
  hidden: { opacity: 0 },
  search: { marginHorizontal: space.lg, marginVertical: space.sm },
  error: { paddingHorizontal: space.lg, paddingVertical: space.sm },
  item: { backgroundColor: colors.sheet },
  // lifted (a drag): the soft shadow under it
  lifted: { backgroundColor: colors.sheet, elevation: 6, shadowColor: "#000", shadowOpacity: 0.4, shadowRadius: 20, shadowOffset: { width: 0, height: 12 } },
  // the tab's line: the row's pressable, then its pane buttons
  line: { flexDirection: "row", alignItems: "center", paddingRight: space.lg - space.sm, backgroundColor: colors.sheet },
  row: { flex: 1, minWidth: 0, minHeight: TAB_ROW_H, flexDirection: "row", alignItems: "center", gap: space.md, paddingVertical: 8, paddingLeft: space.lg, paddingRight: space.sm },
  rowOn: { backgroundColor: colors.surface },
  lead: { width: 20, alignItems: "center" },
  text: { flex: 1, minWidth: 0 },
  name: { ...font.name, color: colors.textBright },
  folder: { ...font.mono, color: colors.textMuted },
  // a split tab's panes on its line: 44 pt buttons, 4 apart
  chips: { flexDirection: "row", gap: space.xs, flexShrink: 0 },
  chip: { minWidth: TOUCH, minHeight: TOUCH, borderRadius: radius.control, backgroundColor: colors.surface, alignItems: "center", justifyContent: "center", flexDirection: "row", gap: 6 },
  // on the current tab's ground (the control's fill), a step up
  chipOnRow: { backgroundColor: colors.raised },
  chipOn: { backgroundColor: colors.hairline },
  chipPressed: { opacity: 0.7 },
  chipMark: { position: "absolute", top: 2, right: 2 },
  chipMarkInline: {},
  more: { ...font.label, color: colors.textMuted },
  // unfolded: every pane's button with its number, wrapping, under the name (20 in, the mark, 12)
  unfolded: { flexDirection: "row", flexWrap: "wrap", gap: space.xs, paddingLeft: space.lg + 20 + space.md, paddingRight: space.lg, paddingBottom: space.md, backgroundColor: colors.sheet },
  chipWide: { paddingHorizontal: 10 },
  chipNumber: { ...font.mono, color: colors.textMuted },
  chipNumberOn: { color: colors.textBright },
  undo: { position: "absolute", left: space.lg, right: space.lg, zIndex: 5 },
  emptyOver: { position: "absolute", top: 0, right: 0, bottom: 0, left: 0, justifyContent: "center" },
  emptyBox: { flex: 1, alignItems: "center", justifyContent: "center", gap: 6, paddingHorizontal: 40 },
  emptyWords: { alignItems: "center", gap: 6 },
  emptyAction: { marginTop: 6 },
  emptyTitle: { ...font.name, color: colors.textBright, textAlign: "center" },
  emptyLine: { ...font.bodySmall, color: colors.textMuted, textAlign: "center" },
}));
