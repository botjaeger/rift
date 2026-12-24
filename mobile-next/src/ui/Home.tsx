import { FlashList, type FlashListRef } from "@shopify/flash-list";
import { useFocusEffect, useRouter } from "expo-router";
import { memo, useCallback, useEffect, useRef, useState } from "react";
import { AccessibilityInfo, Keyboard, Platform, Pressable, ScrollView, Text, View, type StyleProp, type TextStyle } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { homeHost, homeModel, peekLines, previewLines, rowDetail, type HomeFilter, type PreviewRun, type RowDetail } from "@/allTabs";
import { hostHome } from "@/chips";
import { roundTrip } from "@/computers";
import { canClose, canOperate, hasFeature, type HostView } from "@/fleet";
import { idleSince, seenIdle, seenWorking, tabKey, tabKind, trackIdle, workingSince, type RowContext, type TabRow } from "@/now";
import { programTitle } from "@/paneView";
import { fleet, useApp } from "@/runtime";
import { replacedPairing } from "@/stores";
import { dismissKeyboard } from "../../modules/rift-keys";
import { Button } from "@/ui/Button";
import { useConfirm } from "@/ui/ConfirmSheet";
import { agoText, awayTitle, hostLine, lastSeenAt, refusal } from "@/ui/connStatus";
import { Field } from "@/ui/Field";
import { FilterMenu } from "@/ui/FilterMenu";
import { spokenLabel } from "@/ui/format";
import { hostDot } from "@/ui/hostDot";
import { Icon } from "@/ui/Icon";
import { canNewTab } from "@/ui/newTab";
import { ErrorText } from "@/ui/Notice";
import type { Palette } from "@/ui/palette";
import { ProgramMark, ProgramTile } from "@/ui/ProgramMark";
import { headerTop, IconButton, useOnSide } from "@/ui/Screen";
import { TitleMark } from "@/ui/Splash";
import { KIND_COLOR, StatusMark } from "@/ui/StatusMark";
import { SwipeRow, type SwipeHandle } from "@/ui/SwipeRow";
import { CONTROL_FONT_SCALE, font, radius, space, TOUCH, makeStyles, useColors, useStacked } from "@/ui/theme";
import { useClose } from "@/ui/useClose";
import { useNow } from "@/ui/useNow";
import { useTabRefresh } from "@/ui/useTabRefresh";
import { Toast, TOAST_MS } from "@/ui/useToast";

const paneRoute = (key: string, id: number) => ({ pathname: "/host/[key]/pane/[id]", params: { key, id: String(id) } }) as const;

/** The bottom bar over its safe area: the search and + (44 pt), 8 over and under, its hairline. */
const BAR = TOUCH + 2 * 8 + 1;

/**
 * Home: Rift's mark (the splash glides into it, ui/Splash.tsx TitleMark), "Tabs", the computer with
 * its round trip (a tap opens Computers) and Settings; the state filter and the list or grid; then
 * the tabs, what waits for you and what failed first, each with what it is doing. A row
 * slides left to Close; a long press asks to close too. The search ("Find a tab or run a command":
 * Return opens the first match, else runs it in a new tab) and + stay at the foot, over the
 * keyboard while it is up.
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
  const closeShell = useClose(key, -1, setError, say, undefined, confirm.ask);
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
  // a view-only phone runs nothing
  const finds = host && !operate ? "Find a tab" : "Find a tab or run a command";
  const typed = query.trim();
  const submit = () => {
    if (!typed) return;
    const first = rows[0];
    if (first) return void open(first);
    newTab(typed);
  };

  // the rows' actions, read when used (the memoized rows keep their first callbacks)
  const acts = useRef<RowActs>(null!);
  useEffect(() => {
    acts.current = {
      open,
      close: (r, held) => {
        setSwiped(null);
        if (r.pane !== null) closeShell(r.pane, "tab", held);
      },
      swipe: (r, on) => setSwiped(on ? r.key : null),
    };
  });

  const titleBar = (actions: boolean) => (
    <View style={[styles.header, { paddingTop: headerTop(insets.top, onSide) }]}>
      <TitleMark />
      <Text style={styles.title} accessibilityRole="header" numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE} {...refresh.actions}>
        Tabs
      </Text>
      <View style={styles.actions}>
        {actions && host ? <Computer host={host} others={paired.length - 1} /> : null}
        {actions ? <IconButton icon="settings" label="Settings" onPress={() => router.push("/settings")} /> : null}
      </View>
    </View>
  );

  // the keychain could not be read (locked, say): the title, then what went wrong and Try again
  if (s.loadError) {
    return (
      <View style={styles.page}>
        {titleBar(false)}
        <Message title="Could not read this device’s keys" text={`${s.loadError}. Unlock the device, then try again.`} action="Try again" onPress={() => void fleet.retryInit()} />
      </View>
    );
  }

  const foot = keyboard > 0 ? 0 : insets.bottom;
  return (
    <View style={[styles.page, { paddingBottom: keyboard }]}>
      {titleBar(true)}
      {model.counts.all > 0 ? (
        <View style={styles.tools}>
          <FilterMenu value={filter} counts={model.counts} onChange={setFilter} />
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
      {host && !online && !host.quiet ? (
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
              <Tile r={item} detail={detail} current={current} closable={closable} acts={acts} home={home} />
            ) : (
              <Row r={item} detail={detail} current={current} compact={compact} roomy={roomy} closable={closable} open={swiped === item.key} acts={acts} home={home} />
            );
          }}
          extraData={[now, currentPane, closable, home, swiped, compact, roomy]}
          ListHeaderComponent={
            typed && canNew ? (
              <Pressable accessibilityRole="button" accessibilityLabel={`Run ${typed} in a new tab`} onPress={() => newTab(typed)} style={({ pressed }) => [styles.run, pressed && styles.pressed]}>
                <Icon name="shell" size={20} color={colors.textBright} />
                <View style={styles.grow}>
                  <Text style={styles.runText} numberOfLines={1}>
                    {typed}
                  </Text>
                  <Text style={styles.quiet}>Run in a new tab</Text>
                </View>
              </Pressable>
            ) : null
          }
          ListEmptyComponent={
            !host ? null : model.counts.all === 0 ? (
              typed ? null : <Message title="No tabs open" text={canNew ? `Type a command below to run it on ${name}, or tap + for a new tab.` : "Tabs opened on the computer show here."} />
            ) : (
              <Text style={styles.none}>{typed ? "No open tab matches." : "No tabs here now."}</Text>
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
      {toast ? (
        <View style={[styles.toast, { bottom: keyboard + foot + BAR + 12 }]} pointerEvents="none">
          <Toast text={toast.text} icon={toast.done ? "check" : undefined} />
        </View>
      ) : null}
      <View style={[styles.bar, { paddingBottom: 8 + foot }]}>
        <Field
          icon="search"
          label={finds}
          placeholder={finds}
          value={query}
          onChangeText={setQuery}
          onSubmitEditing={submit}
          autoCapitalize="none"
          autoCorrect={false}
          returnKeyType="go"
          style={styles.grow}
        />
        <Pressable
          accessibilityRole="button"
          accessibilityLabel="New tab"
          accessibilityState={{ disabled: !canNew }}
          onPress={() => newTab()}
          style={({ pressed }) => [styles.plus, pressed && styles.plusPressed, !canNew && styles.plusOff]}
        >
          <Icon name="add" size={20} color={colors.onAccent} />
        </Pressable>
      </View>
      {confirm.sheet}
    </View>
  );
}

/** The computer in the header: its state's colour on its icon, its name, its round trip or what it is doing. A tap opens Computers. */
function Computer({ host, others }: { host: HostView; others: number }) {
  const colors = useColors();
  const styles = useStyles();
  const router = useRouter();
  const { key, name } = host.record;
  const online = host.conn.status === "open";
  const ms = online ? roundTrip(host.conn) : null;
  const trying = hostDot(host) === "accent";
  const word = online ? (ms === null ? "" : `${ms}ms`) : (refusal(host.conn) ?? (trying ? "Connecting" : "Offline"));
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={spokenLabel(name, online ? "connected" : null, online && ms !== null ? `${ms} ms` : word, others > 0 ? `${others} other ${others === 1 ? "computer" : "computers"}` : null)}
      accessibilityHint="Opens Computers"
      onPress={() => router.push({ pathname: "/computers", params: { key, from: "home" } })}
      style={({ pressed }) => [styles.computer, pressed && styles.pressed]}
    >
      <Icon name="computer" size={16} color={colors[hostDot(host)]} />
      <Text style={styles.computerName} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
        {name}
      </Text>
      {word ? (
        <Text style={[styles.computerWord, refusal(host.conn) !== null && styles.red]} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
          {word}
        </Text>
      ) : null}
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
      action={line.retry ? "Try again" : undefined}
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
  /** `held`: by a hold, which always asks first. */
  close: (r: TabRow, held?: boolean) => void;
  swipe: (r: TabRow, open: boolean) => void;
}

interface RowProps {
  r: TabRow;
  detail: RowDetail;
  current: boolean;
  closable: boolean;
  acts: { current: RowActs };
  home: string | null;
}

/** A preview run's colour: the terminal's own. */
const inkOf = (tone: PreviewRun["tone"], t: Palette["terminal"]): string =>
  ({ ink: t.ink, dim: t.dim, red: t.ansi[1], green: t.ansi[2], yellow: t.ansi[3], blue: t.ansi[4], cyan: t.ansi[6] })[tone] ?? t.ink;

/** Lines of a pane on the terminal's ground. */
function Lines({ lines }: { lines: PreviewRun[][] }) {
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

/** "Waiting" or "Failed" at the end of a row; the quiet states are their mark alone. */
function Word({ r }: { r: TabRow }) {
  const colors = useColors();
  const styles = useStyles();
  if (r.kind !== "needs" && r.kind !== "failed") return null;
  return (
    <Text style={[styles.word, { color: colors[KIND_COLOR[r.kind]] }]} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
      {r.kind === "needs" ? "Waiting" : "Failed"}
    </Text>
  );
}

const spoken = (r: TabRow, detail: RowDetail, current: boolean) => spokenLabel(r.title, current ? "current tab" : null, r.agent ? programTitle(r.program ?? "claude") : null, detail.place, detail.text, r.state);

/** A row's second line: where it is (only when that tells it apart), then what it is doing. */
function Detail({ detail, asks, style }: { detail: RowDetail; asks?: boolean; style?: StyleProp<TextStyle> }) {
  const styles = useStyles();
  return (
    <Text style={[detail.words ? styles.words : styles.command, asks && styles.asked, style]} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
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
        <Text style={styles.age} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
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
const Row = memo(function Row({ r, detail, current, compact, roomy, closable, open, acts }: RowProps & { compact: boolean; roomy: boolean; open: boolean }) {
  const styles = useStyles();
  // at the accessibility sizes the name keeps the line to itself
  const inline = !useStacked() && compact;
  const asks = r.kind === "needs";
  const peek = roomy ? peekLines(r) : [];
  const name = (
    <Text style={[compact ? styles.nameSmall : styles.name, inline ? styles.nameInline : styles.grow]} numberOfLines={1} ellipsizeMode="middle" maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
      {r.title}
    </Text>
  );
  const face = (handle: SwipeHandle) => (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={spoken(r, detail, current)}
      accessibilityHint="Opens it"
      {...handle}
      disabled={r.pane === null}
      onPress={() => acts.current.open(r)}
      onLongPress={closable ? () => acts.current.close(r, true) : undefined}
      style={({ pressed }) => [styles.entry, compact && styles.entryCompact, current && styles.entryCurrent, pressed && styles.pressed]}
    >
      {inline ? (
        <View style={styles.top}>
          <ProgramMark program={r.program} agent={r.agent} size={18} />
          {name}
          <Detail detail={detail} asks={asks} style={styles.grow} />
          <State r={r} small />
        </View>
      ) : (
        <View style={styles.lead}>
          <View style={styles.tile}>
            <ProgramTile program={r.program} agent={r.agent} onFill />
          </View>
          <View style={styles.grow}>
            <View style={styles.top}>
              {name}
              <State r={r} small={false} />
            </View>
            <Detail detail={detail} asks={asks} />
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

/** A tab in the grid: its small screen, its mark and name, what runs in it. */
const Tile = memo(function Tile({ r, detail, current, closable, acts, home }: RowProps) {
  const styles = useStyles();
  const closes = closable && r.pane !== null;
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={spoken(r, detail, current)}
      accessibilityHint="Opens it"
      accessibilityActions={closes ? [{ name: "close", label: `Close ${r.title}` }] : []}
      onAccessibilityAction={(e) => e.nativeEvent.actionName === "close" && acts.current.close(r)}
      disabled={r.pane === null}
      onPress={() => acts.current.open(r)}
      onLongPress={closes ? () => acts.current.close(r, true) : undefined}
      style={({ pressed }) => [styles.cell, current && styles.cellCurrent, pressed && styles.dimmed]}
    >
      <View style={[styles.screen, styles.tileScreen]} accessibilityElementsHidden importantForAccessibility="no-hide-descendants">
        <Lines lines={previewLines(r, 5, home)} />
      </View>
      <View style={styles.caption}>
        <StatusMark kind={r.kind} size={14} />
        <Text style={[styles.nameSmall, styles.grow]} numberOfLines={1} ellipsizeMode="middle" maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
          {r.title}
        </Text>
        <Word r={r} />
      </View>
      <View style={styles.caption}>
        <ProgramMark program={r.program} agent={r.agent} size={14} />
        <Detail detail={detail} style={styles.shrink} />
      </View>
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
  // the tab open last, on the list's lighter ground
  cellCurrent: { backgroundColor: colors.sheet },
  // five small lines
  // its lines end at the bottom, as the terminal's do; what does not fit is cut at the top
  tileScreen: { height: 101, marginTop: 0, paddingHorizontal: 8, justifyContent: "flex-end" },
  caption: { flexDirection: "row", alignItems: "center", gap: 4, marginTop: 4 },
  run: { minHeight: 60, flexDirection: "row", alignItems: "center", gap: 8, paddingVertical: 8, paddingHorizontal: space.lg, borderBottomWidth: 1, borderBottomColor: colors.hairline, backgroundColor: colors.sheet },
  runText: { ...font.mono, color: colors.textBright },
  none: { ...font.bodySmall, color: colors.textMuted, padding: space.lg },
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
