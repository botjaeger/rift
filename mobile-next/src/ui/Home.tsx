import { FlashList, type FlashListRef } from "@shopify/flash-list";
import { useFocusEffect, useRouter } from "expo-router";
import { memo, useCallback, useEffect, useRef, useState } from "react";
import { AccessibilityInfo, Keyboard, Platform, Pressable, Text, View, useWindowDimensions } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { cardLines, cardsInView, compactFilter, HOME_FILTERS, homeHost, homeModel, otherComputers, rangeText, type CardRun, type HomeFilter } from "@/allTabs";
import type { Pick as AnswerPick } from "@/answer";
import { hostHome, tildePath } from "@/chips";
import { connectedLine } from "@/computers";
import { canOperate, type HostView } from "@/fleet";
import { answerReason, needsAuthBeforeRun } from "@/lock";
import { idleSince, seenWorking, tabKey, tabKind, trackIdle, type RowContext, type TabRow } from "@/now";
import { answerLabel, askApproval, shortAsker } from "@/paneView";
import { authenticate, fleet, useApp } from "@/runtime";
import { replacedPairing } from "@/stores";
import { dismissKeyboard } from "../../modules/rift-keys";
import { AskChoices } from "@/ui/AskOptions";
import { Button } from "@/ui/Button";
import { CloseX } from "@/ui/CloseX";
import { hostLine, lastSeenAt, refusal, updating } from "@/ui/connStatus";
import { RefusedPill } from "@/ui/RefusedPill";
import { Field } from "@/ui/Field";
import { spokenLabel } from "@/ui/format";
import { hostDot } from "@/ui/hostDot";
import { Icon } from "@/ui/Icon";
import { canNewTab } from "@/ui/newTab";
import { ErrorText } from "@/ui/Notice";
import { Segmented } from "@/ui/Rows";
import { headerTop, useOnSide } from "@/ui/Screen";
import { TitleMark } from "@/ui/Splash";
import type { ColorName } from "@/ui/palette";
import { KIND_COLOR, StatusMark } from "@/ui/StatusMark";
import { CONTROL_FONT_SCALE, mono, monoMedium, ui, makeStyles, useColors, useStacked } from "@/ui/theme";
import { useClose } from "@/ui/useClose";
import { useNow } from "@/ui/useNow";
import { Toast, TOAST_MS } from "@/ui/useToast";

/** The list's space over its header. */
const LIST_TOP = 16;
const paneRoute = (key: string, id: number) => ({ pathname: "/host/[key]/pane/[id]", params: { key, id: String(id) } }) as const;

/** What Home says when the filter or the search leaves no card. */
const EMPTY: Record<HomeFilter, { title: string; line: string }> = {
  all: { title: "No tabs yet", line: "Open one with the + below." },
  needs: { title: "Nothing needs you", line: "Questions from Claude and password prompts land here." },
  working: { title: "Nothing is working", line: "Long commands and agents at work show here." },
  failed: { title: "Nothing failed", line: "Commands that exit with an error show here." },
};

/**
 * Home (the Stitch "Top bar · Home" and "Home 100" renders): no top bar; the "Tabs" title with
 * Rift's mark (the splash glides into it, ui/Splash.tsx TitleMark) and the Settings gear; the
 * computer's card (its state, round trip and tabs; "+1 other computer"; a tap opens Computers);
 * the All / Needs you / Working / Failed filter (R7, icons and numbers when tight); what asks for
 * you as its own cards (R8's options, Open in the header); then a 2-column grid of live cards, the
 * current one outlined in the accent, each with its × (R6). The search ("Find a tab or run a
 * command": Return opens the first match, else runs it in a new tab) and the round + docked at
 * the foot, over the keyboard while it is up.
 */
export function Home() {
  const colors = useColors();
  const styles = useStyles();
  const router = useRouter();
  const insets = useSafeAreaInsets();
  const onSide = useOnSide();
  const { width, fontScale } = useWindowDimensions();
  const s = useApp();
  const records = s.hosts.map((h) => h.record);
  // never an old pairing of a computer paired again: it does not connect on its own
  const paired = s.hosts.filter((h) => !replacedPairing(h.record, records));
  const host = homeHost(paired, s.lastView?.host ?? null);
  const key = host?.record.key ?? "";

  const [filter, setFilter] = useState<HomeFilter>("all");
  const [query, setQuery] = useState("");
  useFocusEffect(
    useCallback(
      () => () => {
        setQuery("");
        dismissKeyboard();
      },
      [setQuery],
    ),
  );

  // the dock rides above the keyboard the search raises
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

  const [toast, setToast] = useState<string | null>(null);
  const toastTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  useEffect(() => () => clearTimeout(toastTimer.current), []);
  const say = (text: string) => {
    clearTimeout(toastTimer.current);
    setToast(text);
    AccessibilityInfo.announceForAccessibility(text);
    toastTimer.current = setTimeout(() => setToast(null), TOAST_MS);
  };

  const online = host?.conn.status === "open";
  const ticking = (online && host.windows.some((w) => w.tabs.some((t) => tabKind(t) === "working"))) || (host?.conn.status === "closed" && host.conn.retryAt !== null);
  const now = useNow(ticking ? 1000 : 30_000);
  const kinds = online ? host.windows.flatMap((w) => w.tabs.map((t) => ({ key: tabKey(key, t), kind: tabKind(t) }))) : [];
  trackIdle(idleSince, seenWorking, kinds.filter((k) => k.kind === "working"), kinds.filter((k) => k.kind === "idle"), now);

  // a new search or filter shows what it found from its top
  const list = useRef<FlashListRef<TabRow>>(null);
  useEffect(() => {
    list.current?.scrollToOffset({ offset: 0, animated: false });
  }, [filter, query]);

  const ctx: RowContext = { now, multi: false, waitingSince: (h, p, w) => fleet.waitingSince(h, p, w), asked: s.asked };
  const model = homeModel(host, ctx, { filter, query });
  const compact = compactFilter(model.counts, width, fontScale);
  const home = hostHome(host?.windows);
  // the card of the pane open last
  const currentPane = s.lastView && s.lastView.host === key ? s.lastView.pane : null;

  // the cards in view, from the scroll offset and the laid-out heights: FlashList's own viewability
  // counted the cards under the dock; none while the header fills the screen: then no range
  const geo = useRef({ header: 0, row: 0, list: 0, y: 0 });
  const [seen, setSeen] = useState<{ first: number; last: number } | null>(null);
  const dockH = (keyboard > 0 ? keyboard + 8 : Math.max(8, insets.bottom - 4)) + 56;
  const measure = () => {
    const g = geo.current;
    setSeen(cardsInView(g.y, g.list - dockH, LIST_TOP + g.header, g.row, model.cards.length));
  };
  const range = seen ? rangeText(seen.first, seen.last, model.cards.length) : null;

  const [error, setError] = useState<string | null>(null);
  const closeShell = useClose(key, -1, setError, say);
  const operate = !!host && canOperate(host);
  const open = (r: TabRow) => r.pane !== null && router.push(paneRoute(r.host, r.pane));
  const newTab = (run?: string) => router.push({ pathname: "/new", params: { key, from: "home", ...(run ? { run } : null) } });
  const submit = () => {
    const q = query.trim();
    if (!q) return;
    const first = model.cards[0];
    if (first) return void open(first);
    if (online && operate && canNewTab(host)) newTab(q);
  };

  // the rows' actions, read when used (the memoized cards keep their first callbacks)
  const acts = useRef<CardActs>(null!);
  useEffect(() => {
    acts.current = { open, close: (r) => r.pane !== null && closeShell(r.pane, "tab") };
  });

  // the keychain could not be read (locked, say): the title, then what went wrong and Try again
  if (s.loadError) {
    return (
      <View style={[styles.page, styles.grow]}>
        <View style={[styles.head, { paddingTop: headerTop(insets.top, onSide) }]}>
          <Text style={styles.title} accessibilityRole="header" maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            Tabs
          </Text>
        </View>
        <View style={styles.emptyBox}>
          <Text style={styles.emptyTitle} accessibilityRole="header">
            Could not read this device’s keys
          </Text>
          <Text style={styles.emptyLine}>{`Could not read this device’s keys: ${s.loadError}. Unlock the device, then try again.`}</Text>
          <Button label="Try again" variant="primary" size="small" onPress={() => void fleet.retryInit()} style={styles.emptyAction} />
        </View>
      </View>
    );
  }

  const narrowed = filter !== "all" || query.trim() !== "";
  const empty = !host
    ? null
    : !online
      ? null
      : query.trim()
        ? { title: "No tab matches", line: operate && canNewTab(host) ? `Press Return to run “${query.trim()}” in a new tab.` : `Nothing named “${query.trim()}”.` }
        : EMPTY[filter];

  // the title, pinned over the list: Rift's mark (the splash's handoff target), "Tabs", the range in view, the gear
  const titleBar = (
    <View style={[styles.titleBar, { paddingTop: headerTop(insets.top, onSide) }]}>
      <View style={styles.titleRow}>
        <View style={styles.titleMark}>
          <TitleMark />
          <Text style={styles.title} accessibilityRole="header" numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            Tabs
          </Text>
        </View>
        {range ? (
          <Text style={styles.range} maxFontSizeMultiplier={CONTROL_FONT_SCALE} accessibilityLabel={`Showing ${range}`}>
            {range}
          </Text>
        ) : null}
        <Pressable accessibilityRole="button" accessibilityLabel="Settings" hitSlop={4} onPress={() => router.push("/settings")} style={({ pressed }) => [styles.round, pressed && styles.pressed]}>
          <Icon name="settings" size={17} color={colors.textSoft} />
        </Pressable>
      </View>
    </View>
  );

  const header = (
    <View
      style={styles.header}
      onLayout={(e) => {
        geo.current.header = e.nativeEvent.layout.height;
        measure();
      }}
    >
      {host ? <ComputerCard host={host} now={now} others={paired.length - 1} replaced={false} /> : null}
      {online ? (
        <Segmented
          label="Show"
          value={filter}
          onChange={setFilter}
          options={HOME_FILTERS.map((f) => {
            const n = model.counts[f.filter];
            const mark = f.filter === "all" ? null : <FilterMark filter={f.filter} />;
            return { value: f.filter, label: f.filter === "all" || !compact ? `${f.text} ${n}` : String(n), icon: mark, spoken: `${f.text}, ${n}` };
          })}
        />
      ) : null}
      {error ? <ErrorText>{error}</ErrorText> : null}
      {model.needs.map((r) => (
        <NeedsCard key={r.key} row={r} folder={folderOf(r, home)} onOpen={() => open(r)} onSay={say} />
      ))}
      {model.moreNeeds > 0 ? (
        <Pressable accessibilityRole="button" onPress={() => setFilter("needs")} hitSlop={8} style={({ pressed }) => [styles.more, pressed && styles.pressed]}>
          <Text style={styles.moreText} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            {`${model.moreNeeds} more ${model.moreNeeds === 1 ? "needs" : "need"} you ›`}
          </Text>
        </Pressable>
      ) : null}
    </View>
  );

  // the dock: 8 over the screen's end (the home indicator's room), 8 over the keyboard
  const dockBottom = dockH - 56;

  return (
    <View style={[styles.page, styles.grow]}>
      {titleBar}
      <FlashList
        ref={list}
        data={model.cards}
        numColumns={2}
        keyExtractor={(r: TabRow) => r.key}
        renderItem={({ item, index }: { item: TabRow; index: number }) => (
          <View
            style={index % 2 === 0 ? styles.cellLeft : styles.cellRight}
            onLayout={
              index === 0
                ? (e) => {
                    geo.current.row = e.nativeEvent.layout.height;
                    measure();
                  }
                : undefined
            }
          >
            <LiveCard r={item} folder={folderOf(item, home)} current={currentPane !== null && item.tab.panes.some((p) => p.id === currentPane)} closable={operate} acts={acts} home={home} />
          </View>
        )}
        extraData={[now, currentPane, operate, home]}
        ListHeaderComponent={header}
        ListEmptyComponent={
          empty && (narrowed || model.counts.all === 0) ? (
            <View style={styles.emptyBox}>
              <Text style={styles.emptyTitle} accessibilityRole="header">
                {empty.title}
              </Text>
              <Text style={styles.emptyLine}>{empty.line}</Text>
              {filter !== "all" ? <Button label="Show all tabs" size="small" onPress={() => setFilter("all")} style={styles.emptyAction} /> : null}
            </View>
          ) : null
        }
        onScroll={(e) => {
          geo.current.y = e.nativeEvent.contentOffset.y;
          measure();
        }}
        scrollEventThrottle={100}
        onLayout={(e) => {
          geo.current.list = e.nativeEvent.layout.height;
          measure();
        }}
        keyboardDismissMode="on-drag"
        keyboardShouldPersistTaps="handled"
        contentContainerStyle={{ paddingTop: LIST_TOP, paddingHorizontal: 16, paddingBottom: dockBottom + 64 }}
      />
      {toast ? (
        <View style={[styles.toast, { bottom: dockBottom + 56 }]} pointerEvents="none">
          <Toast text={toast} icon="check" />
        </View>
      ) : null}
      {/* the dock: the search and the round +, over the page's ground */}
      <View style={[styles.dock, { paddingBottom: dockBottom }]}>
        <Field
          icon="search"
          label="Find a tab or run a command"
          placeholder="Find a tab or run a command"
          value={query}
          onChangeText={setQuery}
          onSubmitEditing={submit}
          autoCapitalize="none"
          autoCorrect={false}
          returnKeyType="go"
          style={styles.search}
        />
        <Pressable
          accessibilityRole="button"
          accessibilityLabel="New tab"
          accessibilityState={{ disabled: !(online && operate && canNewTab(host)) }}
          disabled={!(online && operate && canNewTab(host))}
          onPress={() => newTab()}
          style={({ pressed }) => [styles.plus, pressed && styles.pressed, !(online && operate && canNewTab(host)) && styles.disabled]}
        >
          <Icon name="add" size={20} color={colors.onAccent} />
        </Pressable>
      </View>
    </View>
  );
}

/** A tab's folder as its card says it: the folder of the pane that speaks for it. */
const folderOf = (r: TabRow, home: string | null): string => {
  const p = r.tab.panes.find((q) => q.id === r.pane) ?? r.tab.panes[0];
  return p?.cwd ? tildePath(p.cwd, home) : "";
};

/** A filter segment's mark: Needs you's amber dot, Working's ring, Failed's ✕ (the Home renders). */
function FilterMark({ filter }: { filter: Exclude<HomeFilter, "all"> }) {
  const colors = useColors();
  const styles = useStyles();
  if (filter === "needs") return <View style={[styles.filterDot, { backgroundColor: colors.warning }]} />;
  return <Icon name={filter === "working" ? "rerun" : "close"} size={11} color={colors[KIND_COLOR[filter]]} />;
}

/**
 * The computer's card: its state's dot, its name, its line ("This network · 3 ms · 4 tabs", or
 * why it cannot be reached), and at its right "+1 other computer" or its fix (Try again, or a
 * refusal's red pill, which opens Connection). A tap opens Computers.
 */
function ComputerCard({ host, now, others, replaced }: { host: HostView; now: number; others: number; replaced: boolean }) {
  const colors = useColors();
  const styles = useStyles();
  const stacked = useStacked();
  const router = useRouter();
  const key = host.record.key;
  const name = host.record.name;
  const online = host.conn.status === "open";
  const tabs = online ? host.windows.reduce((n, w) => n + w.tabs.length, 0) : null;
  const reached = online && tabs !== null ? { text: connectedLine(host.conn, tabs), retry: false, hint: null } : hostLine(host.conn, now, tabs, lastSeenAt(host), replaced);
  // a computer that refused this phone's key says so; its sentence (Pair it again…) in red under it
  const line = host.conn.status === "failed" && host.conn.failure === "auth" ? { ...reached, text: "This computer no longer accepts this device" } : reached;
  const unreachable = !online && !updating(host.conn);
  // a refusal: its name in the red pill, whose tap opens Connection (why, and Pair again or Try again
  // there), as the pane's top bar and every list of computers draw it; its sentence in red under it
  const word = refusal(host.conn);
  const refused = word !== null ? line.hint : null;
  const fix = unreachable && word === null && line.retry ? { label: "Try again", spoken: `Try again to reach ${name}`, run: () => fleet.retry(key) } : null;
  const more = otherComputers(others);
  return (
    <View style={styles.computerBox}>
      <View style={styles.computer}>
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={spokenLabel(name, line.text, more || null)}
          accessibilityHint="Opens Computers"
          onPress={() => router.push({ pathname: "/computers", params: { key } })}
          style={({ pressed }) => [styles.computerMain, pressed && styles.pressed]}
        >
          <View style={[styles.computerDot, { backgroundColor: colors[hostDot(host)] }]} />
          <View style={styles.computerText}>
            <Text style={styles.computerName} numberOfLines={stacked ? undefined : 1}>
              {name}
            </Text>
            <Text style={styles.computerLine} numberOfLines={2}>
              {line.text}
            </Text>
          </View>
          {!fix && !word && more ? (
            <View style={styles.pill}>
              <Text style={styles.pillText} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
                {more}
              </Text>
            </View>
          ) : null}
        </Pressable>
        {fix ? <Button label={fix.label} size="small" accessibilityLabel={fix.spoken} onPress={fix.run} style={styles.fix} /> : null}
        {word ? (
          <View style={styles.fix}>
            <RefusedPill word={word} name={name} onPress={() => router.push({ pathname: "/connection", params: { key } })} />
          </View>
        ) : null}
      </View>
      {host.notice ? <ErrorText style={styles.notice}>{host.notice}</ErrorText> : refused ? <ErrorText style={styles.notice}>{refused}</ErrorText> : null}
    </View>
  );
}

/**
 * A question on Home (R8: the one question card): "Needs you", the tab's folder, Open on the
 * right; what is asked ("Claude asks to run git push origin main"), then Claude's numbered
 * options, the first on the accent. Answers go as the pane's question card sends them.
 */
function NeedsCard({ row, folder, onOpen, onSay }: { row: TabRow; folder: string; onOpen: () => void; onSay: (text: string) => void }) {
  const styles = useStyles();
  const s = useApp();
  const ask = row.ask!;
  const w = ask.waiting;
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const sending = useRef(false);
  const approval = askApproval(w);
  const who = shortAsker(ask.program);
  const send = async (pick: AnswerPick): Promise<boolean> => {
    if (sending.current || !("choice" in pick)) return false;
    sending.current = true;
    setError(null);
    try {
      if (needsAuthBeforeRun(s.settings)) {
        const auth = await authenticate(answerReason(ask.program, row.hostName, w.kind === "choice"));
        if (!auth.ok) {
          if (auth.message !== "Cancelled.") setError(auth.message);
          return false;
        }
      }
      setBusy(true);
      const r = await fleet.answer(row.host, ask.pane, w, pick);
      if (!r.ok) {
        setError(r.message);
        return false;
      }
      dismissKeyboard();
      onSay(`Sent: ${answerLabel(w.choices[pick.choice]!)}`);
      return true;
    } finally {
      sending.current = false;
      setBusy(false);
    }
  };
  return (
    <View style={styles.needs} accessibilityLabel={`Needs you: ${row.title}`}>
      <View style={styles.needsHead}>
        <View style={[styles.filterDot, styles.needsDot]} />
        <Text style={styles.needsWord} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
          Needs you
        </Text>
        <Text style={styles.needsWhere} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
          {[row.title, folder].filter(Boolean).join(" · ")}
        </Text>
        <Pressable accessibilityRole="button" accessibilityLabel={`Open ${row.title}`} hitSlop={12} onPress={onOpen} style={({ pressed }) => pressed && styles.pressed}>
          <Text style={styles.open} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
            Open
          </Text>
        </Pressable>
      </View>
      {approval ? (
        <Text style={styles.question} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
          {`${who} asks to run `}
          <Text style={styles.questionMono}>{approval.detail}</Text>
        </Text>
      ) : (
        <Text style={styles.question} numberOfLines={3} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
          {w.prompt.trim()}
        </Text>
      )}
      {error ? <ErrorText>{error}</ErrorText> : null}
      <AskChoices w={w} name={who} busy={busy} onPick={send} />
    </View>
  );
}

interface CardActs {
  open: (r: TabRow) => void;
  close: (r: TabRow) => void;
}

/** A run's colour on a live card's preview. */
const RUN_TONE: Record<CardRun["tone"], ColorName> = {
  dir: "text",
  accent: "accent",
  text: "textBright",
  muted: "textMuted",
  success: "success",
  warning: "warning",
  error: "error",
};

/**
 * A tab's live card (the Home renders): what its pane shows of late in a well on the page's ground
 * (three lines of JetBrains Mono), then its state's dot, its name and its folder, and its × (R6).
 * The tab open last is on the accent's tint, outlined in the accent.
 */
const LiveCard = memo(function LiveCard({ r, folder, current, closable, acts, home }: { r: TabRow; folder: string; current: boolean; closable: boolean; acts: { current: CardActs }; home: string | null }) {
  const colors = useColors();
  const styles = useStyles();
  const lines = cardLines(r, home);
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={spokenLabel(r.title, current ? "current tab" : null, folder, r.state)}
      accessibilityHint="Opens it"
      disabled={r.pane === null}
      onPress={() => acts.current.open(r)}
      style={({ pressed }) => [styles.card, current && styles.cardCurrent, pressed && styles.pressed]}
    >
      <View style={styles.well} importantForAccessibility="no-hide-descendants" accessibilityElementsHidden>
        {[0, 1, 2].map((i) => (
          <Text key={i} style={styles.wellLine} numberOfLines={1} maxFontSizeMultiplier={1}>
            {(lines[i] ?? []).map((run, j) => (
              <Text key={j} style={{ color: colors[RUN_TONE[run.tone]] }}>
                {run.text}
              </Text>
            ))}
          </Text>
        ))}
      </View>
      <View style={styles.cardFoot}>
        <View style={styles.cardText}>
          <View style={styles.cardName}>
            <StatusMark kind={r.kind} size={8} />
            <Text style={[styles.name, current && styles.nameCurrent]} numberOfLines={1} ellipsizeMode="middle" maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
              {r.title}
            </Text>
          </View>
          {folder ? (
            <Text style={[styles.folder, current && styles.folderCurrent]} numberOfLines={1} ellipsizeMode="head" maxFontSizeMultiplier={CONTROL_FONT_SCALE}>
              {folder}
            </Text>
          ) : null}
        </View>
        {closable && r.pane !== null ? <CloseX label={`Close ${r.title}`} onPress={() => acts.current.close(r)} /> : null}
      </View>
    </Pressable>
  );
});

const useStyles = makeStyles((colors) => ({
  page: { backgroundColor: colors.bg },
  grow: { flex: 1 },
  pressed: { opacity: 0.75 },
  disabled: { opacity: 0.4 },
  head: { paddingHorizontal: 20, paddingBottom: 10 },
  // the list's head: 16 between its parts (R13's groups)
  header: { gap: 16, paddingBottom: 16 },
  titleBar: { paddingHorizontal: 16, backgroundColor: colors.bg },
  titleRow: { flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 4 },
  titleMark: { flex: 1, minWidth: 0, flexDirection: "row", alignItems: "center", gap: 8 },
  title: { fontFamily: ui(600), color: colors.textBright, fontSize: 22, lineHeight: 28, letterSpacing: -0.22 },
  range: { fontFamily: mono, color: colors.textMuted, fontSize: 13, fontVariant: ["tabular-nums"] },
  // R1's round 36 pt button on the surface
  round: { width: 36, height: 36, borderRadius: 18, backgroundColor: colors.surface, alignItems: "center", justifyContent: "center" },
  // the computer's card: R13's flat card, 12 in
  computerBox: { gap: 6 },
  computer: { flexDirection: "row", alignItems: "center", borderRadius: 14, backgroundColor: colors.surface, paddingRight: 12 },
  computerMain: { flex: 1, minWidth: 0, flexDirection: "row", alignItems: "center", gap: 10, paddingVertical: 10, paddingLeft: 12, paddingRight: 4 },
  computerDot: { width: 10, height: 10, borderRadius: 5 },
  computerText: { flex: 1, minWidth: 0, gap: 2 },
  computerName: { fontFamily: ui(500), color: colors.textBright, fontSize: 15, lineHeight: 20 },
  computerLine: { fontFamily: mono, color: colors.textMuted, fontSize: 11.5, lineHeight: 15, fontVariant: ["tabular-nums"] },
  pill: { borderRadius: 999, paddingHorizontal: 10, paddingVertical: 4, backgroundColor: colors.raised },
  pillText: { fontFamily: ui(600), color: colors.textSoft, fontSize: 12 },
  fix: {},
  notice: { paddingHorizontal: 4 },
  filterDot: { width: 7, height: 7, borderRadius: 4 },
  more: { alignSelf: "flex-start", paddingHorizontal: 4 },
  moreText: { fontFamily: ui(500), color: colors.warning, fontSize: 14 },
  // the Needs-you card: the caution's ground (askGround), radius 14, 12 in, 8 between
  needs: { borderRadius: 14, backgroundColor: colors.askGround, padding: 12, gap: 10 },
  needsHead: { flexDirection: "row", alignItems: "center", gap: 6 },
  needsDot: { backgroundColor: colors.warning },
  needsWord: { fontFamily: ui(600), color: colors.warning, fontSize: 12 },
  needsWhere: { flex: 1, minWidth: 0, fontFamily: mono, color: colors.warning, fontSize: 11, opacity: 0.8 },
  open: { fontFamily: ui(600), color: colors.accent, fontSize: 13 },
  question: { fontFamily: ui(500), color: colors.textBright, fontSize: 14, lineHeight: 19 },
  questionMono: { fontFamily: mono, fontSize: 13 },
  // the grid: two columns, 8 apart (each cell 4 in on its inner side), 8 between rows
  cellLeft: { paddingRight: 4, paddingBottom: 8 },
  cellRight: { paddingLeft: 4, paddingBottom: 8 },
  card: { borderRadius: 14, backgroundColor: colors.surface, padding: 8, gap: 8, borderWidth: 2, borderColor: "transparent" },
  cardCurrent: { backgroundColor: colors.tints.selected, borderColor: colors.accent },
  // the preview well: the page's ground, radius 8, 8 in, three lines of mono 11
  well: { borderRadius: 8, backgroundColor: colors.bg, paddingHorizontal: 8, paddingVertical: 7, gap: 2 },
  wellLine: { fontFamily: mono, color: colors.textMuted, fontSize: 11, lineHeight: 14 },
  cardFoot: { flexDirection: "row", alignItems: "flex-start", gap: 4 },
  cardText: { flex: 1, minWidth: 0, gap: 1 },
  cardName: { flexDirection: "row", alignItems: "center", gap: 5 },
  name: { flexShrink: 1, fontFamily: monoMedium, color: colors.textBright, fontSize: 13, lineHeight: 17 },
  nameCurrent: { color: colors.accent },
  folder: { fontFamily: mono, color: colors.textMuted, fontSize: 11, lineHeight: 14 },
  folderCurrent: { color: colors.accent },
  emptyBox: { flex: 1, alignItems: "center", justifyContent: "center", gap: 6, paddingHorizontal: 24, paddingVertical: 40 },
  emptyAction: { marginTop: 6 },
  emptyTitle: { fontFamily: ui(600), color: colors.textBright, fontSize: 16, lineHeight: 21, textAlign: "center" },
  emptyLine: { fontFamily: ui(400), color: colors.textMuted, fontSize: 14, lineHeight: 20, textAlign: "center" },
  toast: { position: "absolute", left: 16, right: 16, alignItems: "center" },
  // the dock: the search pill and the round +, 16 in, on the page's ground
  dock: { position: "absolute", left: 0, right: 0, bottom: 0, flexDirection: "row", alignItems: "center", gap: 8, paddingTop: 8, paddingHorizontal: 16, backgroundColor: colors.bg },
  search: { flex: 1, borderRadius: 23 },
  // the one primary on Home (R4): the round + on the accent, 46 pt
  plus: { width: 46, height: 46, borderRadius: 23, backgroundColor: colors.accent, alignItems: "center", justifyContent: "center" },
}));
