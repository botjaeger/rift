import { FlashList, type FlashListRef } from "@shopify/flash-list";
import { useFocusEffect, useRouter } from "expo-router";
import { memo, useCallback, useEffect, useRef, useState, type ComponentRef } from "react";
import { AccessibilityInfo, Keyboard, Platform, Pressable, ScrollView, Text, View, type StyleProp, type TextStyle } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { homeHost, homeModel, homeMoves, knownWindows, peekLines, previewLines, rowDetail, type HomeFilter, type PreviewRun, type RowDetail } from "@/allTabs";
import { onHomeFilter } from "@/appActions";
import { hostHome } from "@/chips";
import { roundTrip } from "@/computers";
import { canClose, canMove, canOperate, hasFeature, type HostView } from "@/fleet";
import { idleSince, seenIdle, seenWorking, tabKey, tabKind, trackIdle, workingSince, type RowContext, type TabRow } from "@/now";
import { programTitle } from "@/paneView";
import { fleet, useApp } from "@/runtime";
import { replacedPairing } from "@/stores";
import { dragLift } from "@/haptics";
import { dismissKeyboard } from "../../modules/rift-keys";
import { Button } from "@/ui/Button";
import { useConfirm } from "@/ui/ConfirmSheet";
import { agoText, awayTitle, hostLine, lastSeenAt, refusal } from "@/ui/connStatus";
import { Field } from "@/ui/Field";
import { FilterMenu } from "@/ui/FilterMenu";
import { spokenLabel } from "@/ui/format";
import { hostDot } from "@/ui/hostDot";
import { Icon } from "@/ui/Icon";
import { canNewPane, canNewTab } from "@/ui/newTab";
import { ErrorText } from "@/ui/Notice";
import type { Palette } from "@/ui/palette";
import { ProgramMark, ProgramTile } from "@/ui/ProgramMark";
import { headerTop, IconButton, useOnSide } from "@/ui/Screen";
import { TitleMark } from "@/ui/Splash";
import { TabMenu, type TileRect } from "@/ui/TabMenu";
import { KIND_COLOR, StatusMark } from "@/ui/StatusMark";
import { SwipeRow, type SwipeHandle } from "@/ui/SwipeRow";
import { TEXT_FONT_SCALE, font, radius, space, TOUCH, makeStyles, useColors, useIconScale, useStacked } from "@/ui/theme";
import { useClose } from "@/ui/useClose";
import { useNow } from "@/ui/useNow";
import { useTabRefresh } from "@/ui/useTabRefresh";
import { UndoClose } from "@/ui/UndoClose";
import { Toast, TOAST_MS } from "@/ui/useToast";

const paneRoute = (key: string, id: number) => ({ pathname: "/host/[key]/pane/[id]", params: { key, id: String(id) } }) as const;

/** The bottom bar over its safe area: the search and + (44 pt), 8 over and under, its hairline. */
const BAR = TOUCH + 2 * 8 + 1;
/** The search and + at the large text sizes. */
const TALL = 60;

/**
 * Home: Rift's mark (the splash glides into it, ui/Splash.tsx TitleMark), "Tabs", the computer with
 * its round trip (a down arrow: a tap opens the Computers sheet) and Settings; the state filter and the list or grid; then
 * the tabs, what waits for you and what failed first, each with what it is doing. A row
 * slides left to Close; a hold shows its preview and its menu (TabMenu.tsx). While the computer does
 * not answer, a row under the header says so with Try Again, and the last tabs it had show without
 * their states. The search only searches (Return too): its first row runs what is typed in a new tab.
 * The search and + stay at the foot, over the keyboard while it is up. At the large text sizes the
 * computer has a row of its own and each state is in words under its tab.
 */
export function Home() {
  const styles = useStyles();
  const colors = useColors();
  const router = useRouter();
  const insets = useSafeAreaInsets();
  const onSide = useOnSide();
  const s = useApp();
  const records = s.hosts.map((h) => h.record);
  // never an old pairing of a computer paired again: it does not connect on its own
  const paired = s.hosts.filter((h) => !replacedPairing(h.record, records));
  const host = homeHost(paired, s.lastView?.host ?? null);
  const key = host?.record.key ?? "";
  const name = host?.record.name ?? "";

  const [filter, setFilter] = useState<HomeFilter>("all");
  // the app icon's Waiting Questions (appActions.ts)
  useEffect(() => onHomeFilter(setFilter), []);
  const [query, setQuery] = useState("");
  // the one row showing Close
  const [swiped, setSwiped] = useState<string | null>(null);
  const view = s.settings.tabsView;
  useFocusEffect(
    useCallback(
      () => () => {
        setQuery("");
        setSwiped(null);
        dismissKeyboard();
      },
      [setQuery, setSwiped],
    ),
  );

  // the bar rides above the keyboard the search raises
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

  const [toast, setToast] = useState<{ text: string; done: boolean } | null>(null);
  const toastTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  useEffect(() => () => clearTimeout(toastTimer.current), []);
  const say = (text: string, done = true) => {
    clearTimeout(toastTimer.current);
    setToast({ text, done });
    AccessibilityInfo.announceForAccessibility(text);
    toastTimer.current = setTimeout(() => setToast(null), TOAST_MS);
  };

  const online = host?.conn.status === "open";
  const ticking = (online && host.windows.some((w) => w.tabs.some((t) => tabKind(t) === "working"))) || (host?.conn.status === "closed" && host.conn.retryAt !== null);
  const now = useNow(ticking ? 1000 : 30_000);
  const kinds = online ? host.windows.flatMap((w) => w.tabs.map((t) => ({ key: tabKey(key, t), kind: tabKind(t) }))) : [];
  const working = kinds.filter((k) => k.kind === "working");
  const resting = kinds.filter((k) => k.kind !== "working");
  trackIdle(idleSince, seenWorking, working, kinds.filter((k) => k.kind === "idle"), now);
  trackIdle(workingSince, seenIdle, resting, working, now);

  // a new search, filter or view shows what it found from its top
  const list = useRef<FlashListRef<TabRow>>(null);
  useEffect(() => {
    list.current?.scrollToOffset({ offset: 0, animated: false });
  }, [filter, query, view]);

  const ctx: RowContext = { now, multi: false, waitingSince: (h, p, w) => fleet.waitingSince(h, p, w), asked: s.asked };
  const model = homeModel(host, ctx, { filter, query });
  const { rows, compact, roomy } = model;
  const home = hostHome(host?.windows);
  // the tab open last
  const currentPane = s.lastView && s.lastView.host === key ? s.lastView.pane : null;

  const refresh = useTabRefresh(host ? [key] : []);
  const [error, setError] = useState<string | null>(null);
  const confirm = useConfirm();
  const closeShell = useClose(key, -1, setError, confirm.ask);
  // the tab held, and whether its menu is up (mounted until it has gone: Close Tab may ask then)
  const [held, setHeld] = useState<{ r: TabRow; up: boolean; from?: TileRect } | null>(null);
  const stacked = useStacked();
  const operate = !!host && canOperate(host);
  const closable = canClose(host ?? undefined);
  const canNew = online && operate && canNewTab(host);
  const open = (r: TabRow) => r.pane !== null && router.push(paneRoute(r.host, r.pane));
  const newTab = (run?: string) => {
    if (!host) return;
    if (!online) return say(`${name} is offline`, false);
    if (!operate) return say("This device can only view", false);
    if (!canNew) return say(hasFeature(host, "open") ? `${name} has no tab to open one beside` : `Update Rift on ${name} to open tabs`, false);
    router.push({ pathname: "/new", params: { key, from: "home", ...(run ? { run } : null) } });
  };
  const typed = query.trim();
  const move = (r: TabRow, to: number | null, way: "up" | "down" | "earlier" | "later") =>
    to === null || r.pane === null || !host || !canMove(host)
      ? undefined
      : () => {
          setError(null);
          void fleet.moveShell(r.host, r.pane!, "tab", to).then((x) => {
            if (!x.ok) setError(x.message);
            else AccessibilityInfo.announceForAccessibility(`${r.title} moved ${way}`);
          });
        };
  const split = (r: TabRow) => (host && r.pane !== null && canNewPane(host, r.pane) ? () => router.push({ pathname: "/new", params: { key, pane: String(r.pane), mode: "split", from: "home" } }) : undefined);

  // the rows' actions, read when used (the memoized rows keep their first callbacks)
  const acts = useRef<RowActs>(null!);
  useEffect(() => {
    acts.current = {
      open,
      close: (r) => {
        setSwiped(null);
        if (r.pane !== null) closeShell(r.pane, "tab");
      },
      hold: (r, from) => {
        dismissKeyboard();
        setSwiped(null);
        dragLift();
        setHeld({ r, up: true, from });
      },
      swipe: (r, on) => setSwiped(on ? r.key : null),
    };
  });

  const titleBar = (actions: boolean) => (
    <View style={[styles.header, { paddingTop: headerTop(insets.top, onSide) }]}>
      {stacked ? null : <TitleMark />}
      <Text style={styles.title} accessibilityRole="header" numberOfLines={1} maxFontSizeMultiplier={TEXT_FONT_SCALE} {...refresh.actions}>
        Tabs
      </Text>
      <View style={styles.actions}>
        {actions && host && !stacked ? <Computer host={host} others={paired.length - 1} /> : null}
        {actions ? <IconButton icon="settings" label="Settings" onPress={() => router.push("/settings")} /> : null}
      </View>
    </View>
  );

  // the keychain could not be read (locked, say): the title, then what went wrong and Try again
  if (s.loadError) {
    return (
      <View style={styles.page}>
        {titleBar(false)}
        <Message title="Could not read this device’s keys" text={`${s.loadError}. Unlock the device, then try again.`} action="Try Again" onPress={() => void fleet.retryInit()} />
      </View>
    );
  }

  const foot = keyboard > 0 ? 0 : insets.bottom;
  const known = host ? knownWindows(host).windows.length > 0 : false;
  const h = held?.r ?? null;
  const moves = h ? homeMoves(rows, h) : { up: null, down: null };
  const grid = view === "grid";
  return (
    <View style={[styles.page, { paddingBottom: keyboard }]}>
      {titleBar(true)}
      {stacked && host ? <Computer host={host} others={paired.length - 1} own /> : null}
      {host && model.last && known ? <AwayRow host={host} now={now} /> : null}
      {model.counts.all > 0 ? (
        <View style={styles.tools}>
          <FilterMenu value={model.last ? "all" : filter} counts={model.last ? { ...model.counts, needs: 0, working: 0, failed: 0, idle: 0 } : model.counts} onChange={model.last ? undefined : setFilter} />
          <View style={styles.views} accessibilityRole="radiogroup" accessibilityLabel="View">
            {(["list", "grid"] as const).map((v) => (
              <Pressable
                key={v}
                accessibilityRole="radio"
                accessibilityLabel={v === "list" ? "List view" : "Grid view"}
                accessibilityState={{ checked: view === v }}
                onPress={() => {
                  setSwiped(null);
                  void fleet.updateSettings({ tabsView: v });
                }}
                style={({ pressed }) => [styles.view, view === v && styles.viewOn, pressed && styles.pressed]}
              >
                <Icon name={v} size={18} color={view === v ? colors.accent : colors.textMuted} />
              </Pressable>
            ))}
          </View>
        </View>
      ) : null}
      {host?.notice ? <ErrorText style={styles.notice}>{host.notice}</ErrorText> : null}
      {error ? <ErrorText style={styles.notice}>{error}</ErrorText> : null}
      {host && model.last && !known && !online ? (
        <ScrollView refreshControl={refresh.control} contentContainerStyle={styles.away} keyboardDismissMode="on-drag" keyboardShouldPersistTaps="handled">
          <Away host={host} now={now} />
        </ScrollView>
      ) : (
        <FlashList
          // the list and the grid are two lists: the columns cannot change under one
          key={view}
          ref={list}
          refreshControl={refresh.control}
          data={rows}
          numColumns={view === "grid" ? 2 : 1}
          keyExtractor={(r: TabRow) => r.key}
          getItemType={(r: TabRow) => (view === "grid" ? "tile" : roomy && peekLines(r).length > 0 ? "peek" : "row")}
          renderItem={({ item }: { item: TabRow }) => {
            const current = currentPane !== null && item.tab.panes.some((p) => p.id === currentPane);
            const detail = rowDetail(item, rows, home);
            return view === "grid" ? (
              <Tile r={item} detail={detail} current={current} closable={closable} last={model.last} acts={acts} home={home} />
            ) : (
              <Row r={item} detail={detail} current={current} compact={compact} roomy={roomy} closable={closable} last={model.last} open={swiped === item.key} acts={acts} home={home} />
            );
          }}
          extraData={[now, currentPane, closable, home, swiped, compact, roomy, model.last]}
          ListHeaderComponent={
            typed && canNew ? (
              <Pressable accessibilityRole="button" accessibilityLabel={`Run ${typed} in a New Tab`} onPress={() => newTab(typed)} style={({ pressed }) => [styles.run, pressed && styles.pressed]}>
                <Icon name="shell" size={20} color={colors.textBright} />
                <Text style={[styles.runText, styles.grow]} numberOfLines={3}>
                  Run “{typed}” in a New Tab
                </Text>
              </Pressable>
            ) : null
          }
          ListEmptyComponent={
            !host ? null : model.counts.all === 0 ? (
              typed ? null : <Message title="No tabs open" text={canNew ? `Tap + for a new tab on ${name}, or type a command below and tap Run.` : "Tabs opened on the computer show here."} />
            ) : (
              <View style={styles.none}>
                <Text style={styles.quiet}>{typed ? `No tab matches “${typed}”.` : "No tabs here now."}</Text>
                {typed ? <Button label="Clear Search" variant="secondaryAccent" onPress={() => setQuery("")} style={styles.messageAction} /> : null}
              </View>
            )
          }
          onScrollBeginDrag={() => setSwiped(null)}
          keyboardDismissMode="on-drag"
          keyboardShouldPersistTaps="handled"
          contentContainerStyle={view === "grid" ? styles.grid : undefined}
          // a tab that comes in above the others is seen, not kept out of sight over the top
          maintainVisibleContentPosition={{ disabled: true }}
        />
      )}
      <View style={[styles.toast, { bottom: keyboard + foot + (stacked ? BAR + TALL - TOUCH : BAR) + 12 }]} pointerEvents="box-none">
        <UndoClose>{toast ? <Toast text={toast.text} icon={toast.done ? "check" : undefined} /> : null}</UndoClose>
      </View>
      <View style={[styles.bar, { paddingBottom: 8 + foot }]}>
        <Field
          icon="search"
          label="Search Tabs"
          placeholder="Search Tabs"
          value={query}
          onChangeText={setQuery}
          onSubmitEditing={() => dismissKeyboard()}
          autoCapitalize="none"
          autoCorrect={false}
          returnKeyType="search"
          style={[styles.grow, stacked && styles.tall]}
        />
        <Pressable
          accessibilityRole="button"
          accessibilityLabel="New Tab"
          accessibilityState={{ disabled: !canNew }}
          onPress={() => newTab()}
          style={({ pressed }) => [styles.plus, stacked && styles.tall, stacked && styles.wide, pressed && styles.plusPressed, !canNew && styles.plusOff]}
        >
          <Icon name="add" size={stacked ? 28 : 20} color={colors.onAccent} />
        </Pressable>
      </View>
      {h ? (
        <TabMenu
          visible={held!.up}
          onDismiss={() => setHeld({ ...held!, up: false })}
          title={h.title}
          head={{ mark: <ProgramMark program={h.program} agent={h.agent} size={20} />, state: model.last || h.kind === "idle" ? null : <StatusMark kind={h.kind} size={18} /> }}
          preview={<Preview r={h} home={home} />}
          tile={grid && held!.from ? { from: held!.from, face: <TileFace r={h} detail={rowDetail(h, rows, home)} last={model.last} home={home} lit /> } : undefined}
          items={[
            { icon: "terminal", label: "Open", onPress: h.pane === null ? undefined : () => open(h) },
            { icon: "newPane", label: "Split Pane", onPress: split(h) },
            // the grid reads across, then down: the tab before is beside it or at the end of the row above
            ...(grid
              ? ([
                  { icon: "arrowLeft", label: "Move Earlier", onPress: move(h, moves.up, "earlier") },
                  { icon: "arrowRight", label: "Move Later", onPress: move(h, moves.down, "later") },
                ] as const)
              : ([
                  { icon: "arrowUp", label: "Move Up", onPress: move(h, moves.up, "up") },
                  { icon: "arrowDown", label: "Move Down", onPress: move(h, moves.down, "down") },
                ] as const)),
            { icon: "close", label: "Close Tab", destructive: true, onPress: closable && h.pane !== null ? () => acts.current.close(h) : undefined },
          ]}
        />
      ) : null}
      {confirm.sheet}
    </View>
  );
}

/** The held tab's last lines. */
function Preview({ r, home }: { r: TabRow; home: string | null }) {
  const lines = previewLines(r, 8, home);
  return lines.length > 0 ? <Lines lines={lines} /> : null;
}

/** The connection row while the computer does not answer (the HigLaunchNew board): who, since when, and the way back. Its last tabs are under it. */
function AwayRow({ host, now }: { host: HostView; now: number }) {
  const colors = useColors();
  const styles = useStyles();
  const router = useRouter();
  const { key, name } = host.record;
  const { conn } = host;
  const line = hostLine(conn, now, null, lastSeenAt(host), false);
  const refused = refusal(conn) !== null;
  const stacked = useStacked();
  // a try after one that failed is no news: the row would change its words and its height at each
  const trying = (conn.status === "connecting" && conn.attempt === 0) || conn.status === "open" || conn.status === "idle";
  const again = conn.status === "connecting" && !trying;
  const gone = conn.status === "failed" && (conn.failure === "host_quit" || conn.failure === "remote_off");
  const seen = lastSeenAt(host);
  // the large text sizes: the row over it has the computer's mark and name
  const title = trying ? (stacked ? "Connecting" : `Connecting to ${name}`) : conn.status === "offline" ? "This phone has no network" : refused || gone ? awayTitle(conn, name) : stacked ? "Does not answer" : `${name} does not answer`;
  const under = trying ? "Your last tabs, until it answers" : refused || gone ? line.hint : seen !== null ? `Last seen ${agoText(now - seen)}` : "Your last tabs, until it answers";
  const action = refused ? { label: "Connection", go: () => router.push({ pathname: "/connection", params: { key } }) } : (line.retry || again) && !trying ? { label: "Try Again", go: () => void fleet.retry(key) } : null;
  const button = action ? (
    <Pressable accessibilityRole="button" accessibilityLabel={action.label} onPress={action.go} style={({ pressed }) => [styles.awayAction, stacked && styles.awayUnder, pressed && styles.pressed]}>
      <Text style={styles.awayActionText} maxFontSizeMultiplier={TEXT_FONT_SCALE}>
        {action.label}
      </Text>
    </Pressable>
  ) : null;
  return (
    <View key={stacked ? "stacked" : "row"} style={[styles.awayRow, stacked && styles.awayStacked]}>
      {stacked ? null : <Icon name="computer" size={18} color={refused ? colors.error : trying ? colors.accent : colors.warning} />}
      <View style={styles.grow}>
        <View accessible accessibilityLiveRegion="polite">
          <Text style={styles.awayTitle} maxFontSizeMultiplier={TEXT_FONT_SCALE}>
            {title}
          </Text>
          {under ? (
            <Text style={styles.quiet} maxFontSizeMultiplier={TEXT_FONT_SCALE}>
              {under}
            </Text>
          ) : null}
        </View>
        {stacked ? button : null}
      </View>
      {stacked ? null : button}
    </View>
  );
}

/** The computer in the header: its state's colour on its icon, its name, its round trip or what it is doing. A tap opens the Computers sheet, its arrow turned while it is open, as the filter's. `own`: a row of its own (the large text sizes). */
function Computer({ host, others, own }: { host: HostView; others: number; own?: boolean }) {
  const colors = useColors();
  const styles = useStyles();
  const router = useRouter();
  const { key, name } = host.record;
  // the sheet over Home takes the focus: it comes back as the sheet closes
  const [open, setOpen] = useState(false);
  useFocusEffect(useCallback(() => setOpen(false), []));
  const online = host.conn.status === "open";
  const ms = online ? roundTrip(host.conn) : null;
  const trying = hostDot(host) === "accent";
  // away for now: amber, as the row under the header (a refusal stays red)
  const away = !online && !trying && refusal(host.conn) === null;
  const word = online ? (ms === null ? "" : `${ms}ms`) : (refusal(host.conn) ?? (trying ? "Connecting" : "Offline"));
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={spokenLabel(name, online ? "connected" : null, online && ms !== null ? `${ms} ms` : word, others > 0 ? `${others} other ${others === 1 ? "computer" : "computers"}` : null)}
      accessibilityHint="Chooses the computer"
      accessibilityState={{ expanded: open }}
      onPress={() => {
        dismissKeyboard();
        setOpen(true);
        router.push({ pathname: "/switch-computer", params: { key } });
      }}
      style={({ pressed }) => [styles.computer, own && styles.computerRow, (pressed || open) && styles.pressed]}
    >
      <Icon name="computer" size={own ? 24 : 16} color={away ? colors.warning : colors[hostDot(host)]} />
      <Text style={[styles.computerName, own && styles.computerOwn]} numberOfLines={own ? 2 : 1} maxFontSizeMultiplier={TEXT_FONT_SCALE}>
        {name}
      </Text>
      {word ? (
        <Text style={[styles.computerWord, refusal(host.conn) !== null && styles.red, away && styles.amber]} numberOfLines={1} maxFontSizeMultiplier={TEXT_FONT_SCALE}>
          {word}
        </Text>
      ) : null}
      <Icon name={open ? "chevronUp" : "chevronDown"} size={own ? 24 : 16} color={open ? colors.accent : colors.textMuted} />
    </Pressable>
  );
}

/** A computer that is not connected: why, what becomes of its tabs, and the way back. */
function Away({ host, now }: { host: HostView; now: number }) {
  const router = useRouter();
  const { key, name } = host.record;
  const line = hostLine(host.conn, now, null, lastSeenAt(host), false);
  if (refusal(host.conn) !== null)
    return <Message title={awayTitle(host.conn, name)} text={line.hint ?? line.text} action="Open Connection" onPress={() => router.push({ pathname: "/connection", params: { key } })} />;
  if (host.conn.status === "connecting") return <Message title={`Connecting to ${name}`} text={line.text} />;
  const seen = lastSeenAt(host);
  const text =
    host.conn.status === "failed" && host.conn.failure === "gave_up"
      ? `${seen === null ? "" : `Last seen ${agoText(now - seen)}. `}Your tabs keep running there and come back when it connects.`
      : [line.text.endsWith(".") ? line.text : `${line.text}.`, line.hint].filter(Boolean).join(" ");
  return (
    <Message
      title={host.conn.status === "failed" && host.conn.failure !== "gave_up" && host.conn.failure !== "unreachable" ? awayTitle(host.conn, name) : `${name} is offline`}
      text={text}
      action={line.retry ? "Try Again" : undefined}
      onPress={() => void fleet.retry(key)}
    />
  );
}

/** What the page says in place of tabs. */
export function Message({ title, text, action, onPress }: { title: string; text: string; action?: string; onPress?: () => void }) {
  const styles = useStyles();
  return (
    <View style={styles.message}>
      <Text style={styles.messageTitle} accessibilityRole="header">
        {title}
      </Text>
      <Text style={styles.quiet}>{text}</Text>
      {action ? <Button label={action} variant="secondaryAccent" onPress={onPress!} style={styles.messageAction} /> : null}
    </View>
  );
}

interface RowActs {
  open: (r: TabRow) => void;
  close: (r: TabRow) => void;
  /** A hold: the tab's preview and menu; from the grid, where its tile stands. */
  hold: (r: TabRow, from?: TileRect) => void;
  swipe: (r: TabRow, open: boolean) => void;
}

interface RowProps {
  r: TabRow;
  detail: RowDetail;
  current: boolean;
  closable: boolean;
  /** The computer does not answer: no state is known. */
  last: boolean;
  acts: { current: RowActs };
  home: string | null;
}

/** A preview run's colour: the terminal's own. */
const inkOf = (tone: PreviewRun["tone"], t: Palette["terminal"]): string =>
  ({ ink: t.ink, dim: t.dim, red: t.ansi[1], green: t.ansi[2], yellow: t.ansi[3], blue: t.ansi[4], cyan: t.ansi[6] })[tone] ?? t.ink;

/** Lines of a pane on the terminal's ground. */
export function Lines({ lines }: { lines: PreviewRun[][] }) {
  const colors = useColors();
  const styles = useStyles();
  return lines.map((runs, i) => (
    <Text key={i} style={styles.lineSmall} numberOfLines={1} ellipsizeMode="clip" maxFontSizeMultiplier={1}>
      {runs.map((x, j) => (
        <Text key={j} style={{ color: inkOf(x.tone, colors.terminal) }}>
          {x.text}
        </Text>
      ))}
    </Text>
  ));
}

/** A state in words, for the large text sizes: under the tab, with its mark. */
const STATE_WORDS = { needs: "Waiting", working: "Running", failed: "Failed", idle: "Idle" } as const;

/** "Waiting" or "Failed" at the end of a row; the quiet states are their mark alone. */
function Word({ r }: { r: TabRow }) {
  const colors = useColors();
  const styles = useStyles();
  if (r.kind !== "needs" && r.kind !== "failed") return null;
  return (
    <Text style={[styles.word, { color: colors[KIND_COLOR[r.kind]] }]} maxFontSizeMultiplier={TEXT_FONT_SCALE}>
      {r.kind === "needs" ? "Waiting" : "Failed"}
    </Text>
  );
}

/** The hold's menu for a screen reader, which cannot hold. */
const MORE_ACTION = { name: "more", label: "Show menu" };

const spoken = (r: TabRow, detail: RowDetail, current: boolean) => spokenLabel(r.title, current ? "current tab" : null, r.agent ? programTitle(r.program ?? "claude") : null, detail.place, detail.text, r.state);

/** A row's second line: where it is (only when that tells it apart), then what it is doing. */
function Detail({ detail, asks, style }: { detail: RowDetail; asks?: boolean; style?: StyleProp<TextStyle> }) {
  const styles = useStyles();
  const stacked = useStacked();
  if (!detail.place && !detail.text) return null;
  return (
    <Text style={[detail.words ? styles.words : styles.command, asks && styles.asked, style]} numberOfLines={stacked ? 3 : 1} maxFontSizeMultiplier={TEXT_FONT_SCALE}>
      {detail.place ? <Text style={styles.command}>{`${detail.place} · `}</Text> : null}
      {detail.text}
    </Text>
  );
}

/** The end of a row: "Waiting" or "Failed" and its mark, how long it runs, "Idle 18m". A one-line row drops the words. */
function State({ r, small }: { r: TabRow; small: boolean }) {
  const styles = useStyles();
  const age = r.kind === "working" ? r.age : r.kind !== "idle" ? "" : small ? r.age : r.age ? `Idle ${r.age}` : "Idle";
  return (
    <View style={styles.state}>
      {small ? null : <Word r={r} />}
      {age ? (
        <Text style={styles.age} maxFontSizeMultiplier={TEXT_FONT_SCALE}>
          {age}
        </Text>
      ) : null}
      {r.kind === "idle" ? null : <StatusMark kind={r.kind} size={16} />}
    </View>
  );
}

/**
 * A tab in the list: its program's mark, its name and state, what it is doing under it, and with
 * few tabs its last output. One line from `HOME_COMPACT_FROM` tabs on.
 */
const Row = memo(function Row({ r, detail, current, compact, roomy, closable, last, open, acts }: RowProps & { compact: boolean; roomy: boolean; open: boolean }) {
  const styles = useStyles();
  const colors = useColors();
  // at the accessibility sizes the name keeps the line to itself
  const stacked = useStacked();
  const icons = useIconScale();
  const inline = !stacked && compact;
  const asks = r.kind === "needs";
  const peek = roomy ? peekLines(r) : [];
  // a name with nothing under it (the last known tabs): on the tile's middle
  const lone = !detail.place && !detail.text && (last || !stacked) && peek.length === 0;
  const name = (
    <Text style={[compact ? styles.nameSmall : styles.name, inline ? styles.nameInline : styles.grow]} numberOfLines={stacked ? 2 : 1} ellipsizeMode="middle" maxFontSizeMultiplier={TEXT_FONT_SCALE}>
      {r.title}
    </Text>
  );
  const face = (handle: SwipeHandle) => (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={spoken(r, detail, current)}
      accessibilityHint="Opens it. Hold for more"
      {...handle}
      accessibilityActions={[...handle.accessibilityActions, MORE_ACTION]}
      onAccessibilityAction={(e) => (e.nativeEvent.actionName === MORE_ACTION.name ? acts.current.hold(r) : handle.onAccessibilityAction(e))}
      disabled={r.pane === null}
      onPress={() => acts.current.open(r)}
      onLongPress={() => acts.current.hold(r)}
      style={({ pressed }) => [styles.entry, compact && styles.entryCompact, current && styles.entryCurrent, pressed && styles.pressed]}
    >
      {inline ? (
        <View style={styles.top}>
          <ProgramMark program={r.program} agent={r.agent} size={18} />
          {name}
          <Detail detail={detail} asks={asks} style={styles.grow} />
          {last ? null : <State r={r} small />}
        </View>
      ) : (
        <View style={[styles.lead, lone && styles.leadLone]}>
          <View style={styles.tile}>
            <ProgramTile program={r.program} agent={r.agent} onFill scale={icons} />
          </View>
          <View style={styles.grow}>
            <View style={styles.top}>
              {name}
              {last || stacked ? null : <State r={r} small={false} />}
            </View>
            <Detail detail={detail} asks={asks} />
            {stacked && !last ? (
              <View style={styles.stateRow}>
                <StatusMark kind={r.kind} size={24} />
                <Text style={[styles.word, { color: colors[KIND_COLOR[r.kind]] }]} maxFontSizeMultiplier={TEXT_FONT_SCALE}>
                  {[STATE_WORDS[r.kind], r.age].filter(Boolean).join(" ")}
                </Text>
              </View>
            ) : null}
            {peek.length > 0 ? (
              <View style={styles.screen} accessibilityElementsHidden importantForAccessibility="no-hide-descendants">
                <Lines lines={peek} />
              </View>
            ) : null}
          </View>
        </View>
      )}
    </Pressable>
  );
  return (
    <SwipeRow name={r.title} open={open} onOpenChange={(on) => acts.current.swipe(r, on)} onClose={() => acts.current.close(r)} enabled={closable && r.pane !== null}>
      {face}
    </SwipeRow>
  );
});

/** A tile's face: its small screen, its mark and name, what runs in it. `lit`: over the dimmed page, held. */
function TileFace({ r, detail, last, home, lit }: Pick<RowProps, "r" | "detail" | "last" | "home"> & { lit?: boolean }) {
  const styles = useStyles();
  return (
    <View style={lit && styles.lit}>
      <View style={[styles.screen, styles.tileScreen]} accessibilityElementsHidden importantForAccessibility="no-hide-descendants">
        <Lines lines={previewLines(r, 5, home)} />
      </View>
      <View style={styles.caption}>
        {last ? null : <StatusMark kind={r.kind} size={14} />}
        <Text style={[styles.nameSmall, styles.grow]} numberOfLines={1} ellipsizeMode="middle" maxFontSizeMultiplier={TEXT_FONT_SCALE}>
          {r.title}
        </Text>
        <Word r={r} />
      </View>
      <View style={styles.caption}>
        <ProgramMark program={r.program} agent={r.agent} size={14} />
        <Detail detail={detail} style={styles.shrink} />
      </View>
    </View>
  );
}

/** A tab in the grid. */
const Tile = memo(function Tile({ r, detail, current, closable, last, acts, home }: RowProps) {
  const styles = useStyles();
  const closes = closable && r.pane !== null;
  const cell = useRef<ComponentRef<typeof View>>(null);
  const hold = () => {
    if (!cell.current) return acts.current.hold(r);
    cell.current.measureInWindow((x, y, width, height) => acts.current.hold(r, width > 0 ? { x, y, width, height } : undefined));
  };
  return (
    <Pressable
      ref={cell}
      accessibilityRole="button"
      accessibilityLabel={spoken(r, detail, current)}
      accessibilityHint="Opens it. Hold for more"
      accessibilityActions={[...(closes ? [{ name: "close", label: `Close ${r.title}` }] : []), MORE_ACTION]}
      onAccessibilityAction={(e) => (e.nativeEvent.actionName === "close" ? acts.current.close(r) : hold())}
      disabled={r.pane === null}
      onPress={() => acts.current.open(r)}
      onLongPress={hold}
      style={({ pressed }) => [styles.cell, current && styles.cellCurrent, pressed && styles.dimmed]}
    >
      <TileFace r={r} detail={detail} last={last} home={home} />
    </Pressable>
  );
});

const useStyles = makeStyles((colors) => ({
  page: { flex: 1, backgroundColor: colors.bg },
  grow: { flex: 1, minWidth: 0 },
  pressed: { backgroundColor: colors.surface },
  dimmed: { opacity: 0.85 },
  red: { color: colors.error },
  quiet: { ...font.bodySmall, color: colors.textMuted },
  header: { flexDirection: "row", alignItems: "center", gap: 12, paddingHorizontal: space.lg, paddingBottom: 12, borderBottomWidth: 1, borderBottomColor: colors.hairline },
  title: { ...font.title, color: colors.textBright, flexShrink: 0 },
  actions: { flex: 1, minWidth: 0, minHeight: TOUCH, flexDirection: "row", alignItems: "center", justifyContent: "flex-end", gap: 4 },
  computer: { flexShrink: 1, minWidth: 0, height: TOUCH, flexDirection: "row", alignItems: "center", gap: 4, paddingHorizontal: 8, borderRadius: radius.small },
  computerName: { ...font.labelSmall, color: colors.textBright, flexShrink: 1 },
  computerWord: { ...font.mono, color: colors.textMuted, fontVariant: ["tabular-nums"] },
  tools: { flexDirection: "row", alignItems: "center", justifyContent: "space-between", paddingVertical: 4, paddingLeft: 12, paddingRight: space.lg, borderBottomWidth: 1, borderBottomColor: colors.hairline },
  views: { flexDirection: "row", gap: 4 },
  view: { width: TOUCH, height: TOUCH, borderRadius: radius.small, borderWidth: 1, borderColor: "transparent", alignItems: "center", justifyContent: "center" },
  viewOn: { backgroundColor: colors.segmentOn, borderColor: colors.hairline },
  notice: { paddingHorizontal: space.lg, paddingVertical: 8 },
  entry: { gap: 4, paddingVertical: 12, paddingHorizontal: space.lg, borderBottomWidth: 1, borderBottomColor: colors.hairline, backgroundColor: colors.bg },
  entryCompact: { minHeight: TOUCH, paddingVertical: 8, justifyContent: "center" },
  // the tab open last
  entryCurrent: { backgroundColor: colors.sheet },
  top: { flexDirection: "row", alignItems: "center", gap: 8 },
  lead: { flexDirection: "row", alignItems: "flex-start", gap: 12 },
  leadLone: { alignItems: "center" },
  // the 36 pt tile beside the name and the line under it
  tile: { paddingTop: 3 },
  state: { flexDirection: "row", alignItems: "center", gap: 6, flexShrink: 0 },
  age: { ...font.mono, color: colors.textMuted, fontVariant: ["tabular-nums"] },
  shrink: { flexShrink: 1, minWidth: 0 },
  name: { ...font.name, color: colors.textBright },
  nameSmall: { ...font.nameSmall, color: colors.textBright },
  // the name first: what it does gives way
  nameInline: { flexShrink: 1, maxWidth: "65%" },
  word: { ...font.labelSmall },
  words: { ...font.bodySmall, color: colors.textMuted },
  command: { ...font.mono, color: colors.textMuted },
  asked: { color: colors.textBright },
  screen: { marginTop: 4, paddingVertical: 8, paddingHorizontal: 12, borderRadius: radius.small, backgroundColor: colors.terminal.ground, overflow: "hidden" },
  lineSmall: { ...font.monoSmall, color: colors.terminal.ink },
  // with a cell's own 6: 16 at the sides, 12 between the screens
  grid: { paddingHorizontal: space.lg - 6, paddingTop: 6, paddingBottom: space.lg - 6 },
  cell: { padding: 6, borderRadius: radius.small },
  // a held tile: a cell's own 6
  lit: { padding: 6 },
  // the tab open last, on the list's lighter ground
  cellCurrent: { backgroundColor: colors.sheet },
  // five small lines
  // its lines end at the bottom, as the terminal's do; what does not fit is cut at the top
  tileScreen: { height: 101, marginTop: 0, paddingHorizontal: 8, justifyContent: "flex-end" },
  caption: { flexDirection: "row", alignItems: "center", gap: 4, marginTop: 4 },
  amber: { color: colors.warning },
  awayRow: { minHeight: 60, flexDirection: "row", alignItems: "center", gap: 12, paddingVertical: 8, paddingLeft: space.lg, paddingRight: 8, borderBottomWidth: 1, borderBottomColor: colors.hairline, backgroundColor: colors.sheet },
  // the large text sizes: Try Again under the words, at their edge
  awayStacked: { paddingRight: space.lg },
  awayUnder: { alignSelf: "flex-start", paddingHorizontal: 0 },
  awayTitle: { ...font.nameSmall, color: colors.textBright },
  awayAction: { minHeight: TOUCH, justifyContent: "center", paddingHorizontal: 12, borderRadius: radius.control },
  awayActionText: { ...font.labelSmall, color: colors.accent },
  // the large text sizes: the computer's own row, taller search and +
  computerRow: { height: undefined, minHeight: 60, gap: 12, paddingVertical: 8, paddingHorizontal: space.lg, borderRadius: 0, borderBottomWidth: 1, borderBottomColor: colors.hairline },
  computerOwn: { flex: 1 },
  tall: { height: TALL },
  wide: { width: TALL },
  stateRow: { flexDirection: "row", alignItems: "center", gap: 8, marginTop: 4 },
  run: { minHeight: 64, flexDirection: "row", alignItems: "center", gap: 8, paddingVertical: 8, paddingHorizontal: space.lg, borderBottomWidth: 1, borderBottomColor: colors.hairline, backgroundColor: colors.sheet },
  runText: { ...font.body, color: colors.textBright },
  none: { alignItems: "flex-start", gap: 8, padding: space.lg },
  away: { flexGrow: 1 },
  message: { flex: 1, alignItems: "flex-start", gap: 8, paddingVertical: space.xl, paddingHorizontal: space.lg },
  messageTitle: { ...font.name, color: colors.textBright },
  messageAction: { marginTop: 8 },
  toast: { position: "absolute", left: space.lg, right: space.lg, alignItems: "center" },
  bar: { flexDirection: "row", alignItems: "center", gap: 8, paddingTop: 8, paddingHorizontal: space.lg, borderTopWidth: 1, borderTopColor: colors.hairline, backgroundColor: colors.sheet },
  plus: { width: TOUCH, height: TOUCH, borderRadius: radius.control, backgroundColor: colors.accent, alignItems: "center", justifyContent: "center" },
  plusPressed: { opacity: 0.8 },
  // still tapped: it says why
  plusOff: { opacity: 0.4 },
}));
