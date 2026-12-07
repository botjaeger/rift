import { spokenLabel } from "@/ui/format";
import { FlashList, type FlashListRef } from "@shopify/flash-list";
import { Stack, useFocusEffect, useIsFocused, useLocalSearchParams, useRouter } from "expo-router";
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import {
  AccessibilityInfo,
  Keyboard,
  KeyboardAvoidingView,
  Platform,
  Pressable,
  StyleSheet,
  Text,
  View,
  useWindowDimensions,
  type NativeScrollEvent,
  type NativeSyntheticEvent,
} from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { askingTitle, questionKey } from "@/answer";
import { chipItems, contextParts } from "@/promptChips";
import { canOperate, draftKey, hasFeature, isAsked, nextWaiting, wrapsLines } from "@/fleet";
import { focusPane, foldBlocks, needTabs, programName, runningProgram, switcherLine, switcherStep, tabPane, type PaneItem } from "@/now";
import { keySetFor, NO_MODS, type Mods } from "@/controlKeys";
import { bareScreen as screenIsBare, runsAgent, screenView, takePaneSearch } from "@/paneView";
import { canLoadOlder, MAX_BLOCKS } from "@/protocol/store";
import type { Block } from "@/protocol/types";
import { fleet, useApp } from "@/runtime";
import { atEnd, screenProgram } from "@/terminal";
import { paneShortcut, type PaneShortcut } from "@/keyboard";
import { dismissKeyboard, watchPaneShortcuts } from "../../../../../modules/rift-keys";
import { findPane, paneTitle, runningCommand, tabTitle } from "@/topology";
import { AskCard, NextRow } from "@/ui/AskCard";
import { FailedCard, FoldRow, RunningCard } from "@/ui/BlockCards";
import { BlockView } from "@/ui/BlockView";
import { SelectionItem, SelectionScope, type SelectionScopeHandle } from "@/ui/SelectionScope";
import { Composer } from "@/ui/Composer";
import { ContextLine } from "@/ui/ContextLine";
import { Dock } from "@/ui/Dock";
import { hostDot } from "@/ui/hostDot";
import { Button } from "@/ui/Button";
import { ErrorText } from "@/ui/Notice";
import { BlockSkeleton, ReconnectBanner } from "@/ui/PaneLoading";
import { pageLoaded, paneLoad, storedScreenView } from "@/ui/paneLoad";
import { lastScreens, useLastScreen } from "@/ui/useLastScreen";
import { canNewTab } from "@/ui/newTab";
import { Field } from "@/ui/Field";
import { IconButton } from "@/ui/Screen";
import { Toast } from "@/ui/useToast";
import { StreamTerminal } from "@/ui/StreamTerminal";
import { useBlockHold } from "@/ui/useBlockHold";
import { useNow } from "@/ui/useNow";
import { useSingleFlight } from "@/ui/useSingleFlight";
import { mix } from "@/ui/palette";
import { radius, ui, makeStyles } from "@/ui/theme";

/** Within this many points of the end counts as "at the bottom" (stick to new output). */
const LIST_BOTTOM_SLOP = 48;
/** After "tab N of M" while the desktop's window is in use: why the screen shows zoomed out. */
const DESK_WIDE_NOTE = "desktop in use, its width";
/** The wall clock, for effects (reads of it in render are flagged as impure). */
const wallClock = () => Date.now();

/** Blocks whose command or output holds `query` (any case); all of them for an empty query. */
function matching(blocks: Block[], query: string): Block[] {
  const q = query.trim().toLowerCase();
  if (q === "") return blocks;
  return blocks.filter((b) => b.command.toLowerCase().includes(q) || b.output.toLowerCase().includes(q));
}

const itemKey = (it: PaneItem) => (it.kind === "fold" ? `fold:${it.ids[0]}` : String(it.block.id));

/**
 * A pane (the UxPane board): one read-only context line on top (computer, folder, branch, changes;
 * a tap opens This pane); the pane in its card; one dock at the bottom with the tab switcher (swipe
 * for the next tab, tap for all tabs), the All tabs grid with what needs you and ⋯, then the
 * message box and its keys (ui/Dock.tsx). In the card: its blocks with the earlier successes
 * folded; an agent's question docked at the bottom (the PaneAsking board); or, while a
 * full-screen program runs (vim, htop, less: the alternate screen) or the pane runs an agent or a program no block holds,
 * the pane's screen (the FullScreen board).
 */
export default function PaneScreen() {
  const styles = useStyles();
  const { key, id, block: blockParam, restored, toast: toastParam } = useLocalSearchParams<{
    key: string;
    id: string;
    block?: string;
    restored?: string;
    toast?: string;
  }>();
  const paneId = Number(id);
  const s = useApp();
  const router = useRouter();
  const insets = useSafeAreaInsets();
  const list = useRef<FlashListRef<PaneItem>>(null);
  const atBottom = useRef(true);
  // a finger moved the list since it last scrolled itself (onScrollEnd)
  const dragged = useRef(false);
  // the pane shows at the desktop's width: its window is in use (StreamTerminal onWide)
  const [deskWide, setDeskWide] = useState(false);
  // This pane's sheet is up (from ⋯ or the context line): its ⌄ points up until this screen has focus again
  const [sheetUp, setSheetUp] = useState(false);
  // the selection bar while text is selected in the output (SelectionScope) or on the screen (TerminalView)
  const [selBar, setSelBar] = useState<ReactNode | null>(null);
  const [barH, setBarH] = useState(0);
  // the key row's edit mode (a hold on the row, the UxKeyEdit board): Done or a tap on the terminal ends it
  const [editingKeys, setEditingKeys] = useState(false);
  const endKeyEdit = () => {
    if (editingKeys) setEditingKeys(false);
    return false;
  };
  // a close that brought us here says so (useClose), then the toast goes as any other
  const [toast, setToast] = useState(toastParam ?? "");
  const toastTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  useEffect(() => {
    if (toastParam) toastTimer.current = setTimeout(() => setToast(""), 1600);
    return () => clearTimeout(toastTimer.current);
  }, [toastParam]);
  // a line at the top that goes after a moment (and is announced), as the board's toasts
  const say = useCallback((text: string) => {
    clearTimeout(toastTimer.current);
    setToast(text);
    AccessibilityInfo.announceForAccessibility(text);
    toastTimer.current = setTimeout(() => setToast(""), 1600);
  }, []);
  // opened at a block (Now › Finished): unfolded, so the block is in the list
  const [unfolded, setUnfolded] = useState(() => blockParam !== undefined);
  const [search, setSearch] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  // this screen, as the pane's holder (the same pane may be pushed twice)
  const [holder] = useState(() => ({}));
  // the keyboard covers the bottom inset: no gap between it and the command line
  const [keyboard, setKeyboard] = useState(false);
  useEffect(() => {
    const ios = Platform.OS === "ios";
    const show = Keyboard.addListener(ios ? "keyboardWillShow" : "keyboardDidShow", () => setKeyboard(true));
    const hide = Keyboard.addListener(ios ? "keyboardWillHide" : "keyboardDidHide", () => setKeyboard(false));
    // the list shrinks as the keyboard comes up (and grows as it goes): keep its end in sight once
    // it has (the screen's own ScrollView follows its end itself)
    const toEnd = () => {
      if (!atBottom.current) return;
      dragged.current = false;
      list.current?.scrollToEnd({ animated: false });
    };
    const settled = Keyboard.addListener("keyboardDidShow", toEnd);
    const closed = Keyboard.addListener("keyboardDidHide", toEnd);
    return () => {
      show.remove();
      hide.remove();
      settled.remove();
      closed.remove();
    };
  }, []);

  const host = s.hosts.find((h) => h.record.key === key);
  const status = host?.conn.status;
  const loc = useMemo(() => (host ? findPane(host.windows, paneId) : null), [host, paneId]);
  // the header's name: the tab's title, else the one last seen for this pane (never a placeholder)
  const cachedTitle = s.paneTitles[draftKey(key, paneId)] ?? null;
  const title = loc ? paneTitle(loc) : (cachedTitle ?? host?.record.name ?? "this pane");
  // the computer's tabs no longer hold it (none at all, too): nothing left to show or type into
  const closed = !!host && status === "open" && host.topology && !loc;
  // The tab's other panes, as last seen: once this pane has closed, the tab row stays (that tab's)
  // and "Other pane" goes to the first of them still open (the New Blocks board).
  const othersNow = loc ? loc.tab.panes.filter((p) => p.id !== paneId).map((p) => p.id) : null;
  const [tabmates, setTabmates] = useState<number[]>([]);
  if (othersNow && othersNow.join(",") !== tabmates.join(",")) setTabmates(othersNow);
  const closedLoc = closed && host ? (tabmates.map((p) => findPane(host.windows, p)).find((l) => l !== null) ?? null) : null;
  // the tab row's tab: this pane's, else (closed) the tab it was in
  const rowLoc = loc ?? closedLoc;

  // A cold start's pane that has closed meanwhile: back to the root (All tabs) rather than a dead
  // page. Only once it is on top: dismissing to the root would also close a sheet over it (What's New).
  const focused = useIsFocused();
  useFocusEffect(
    useCallback(() => {
      setSheetUp(false);
      // This pane's Search this pane: the field opens once the pane is on top again
      if (takePaneSearch(key, paneId)) setSearch("");
    }, [key, paneId]),
  );
  useEffect(() => {
    if (closed && restored === "1" && focused) router.dismissTo("/");
  }, [closed, restored, focused, router]);

  // Subscribe once connected and whenever this screen regains focus (a no-op when already
  // followed): a pane pushed on top (a notification tap) follows its own pane, and closes it
  // when it goes back, so this one must follow again.
  useFocusEffect(
    useCallback(() => {
      // a closed pane is not followed: the gateway refuses it, and its screen requests with it
      if (Number.isSafeInteger(paneId) && status === "open" && !closed) fleet.openPane(key, paneId, holder);
    }, [key, paneId, status, holder, closed]),
  );
  useEffect(() => () => fleet.closePane(key, paneId, holder), [key, paneId, holder]);

  // Notifications skip the pane on screen; a cold start comes back to it.
  useFocusEffect(
    useCallback(() => {
      fleet.setViewing({ host: key, pane: paneId });
      if (Number.isSafeInteger(paneId) && fleet.state.hosts.some((h) => h.record.key === key))
        void fleet.setLastView({ host: key, pane: paneId });
      // the pager's replace focuses the next pane's screen before this one goes
      return () => fleet.leaveViewing(key, paneId);
    }, [key, paneId]),
  );

  const pane = s.pane?.host === key && s.pane.paneId === paneId ? s.pane : null;
  const state = pane?.state ?? null;
  const blocks = useMemo(() => state?.blocks ?? [], [state]);
  // the last block runs (unknown counts as running), or ended so lately that the pane's job may
  // still name its program (useBlockHold): no program then runs outside the blocks
  const lastRunning = state === null || state.blocks.at(-1)?.state === "running";
  const blocksHeld = useBlockHold(lastRunning);
  const running = blocksHeld && !lastRunning ? null : runningCommand(loc?.pane ?? null, state);

  // The view follows the pane: its screen while a full-screen program runs, blocks otherwise.
  // The screen is the pane's byte stream drawn by the core (feature `stream`); a computer whose
  // Rift does not stream says to update it where the screen would be.
  const streamFeature = hasFeature(host, "stream");
  // what the terminal shows (its view tells the fleet, alternate screen or not)
  const screen = pane?.screen ?? null;
  // TUI or blocks by one rule, no switch (screenView): the alternate screen, an agent (on either
  // screen: Claude Code picks its renderer per launch) or a program no block holds show the
  // screen; everything else, blocks.
  const agent = !!loc && runsAgent(loc.pane);
  const view = loc
    ? screenView(loc.pane, !!screen?.alt, blocksHeld, state !== null && state.blocks.length === 0)
    : { tui: !!screen?.alt, pinned: false };
  const pinned = view.pinned;
  // Search output searches the blocks: over a full-screen program it shows them until it closes
  const fullScreen = view.tui && search === null;
  const program = (loc && programName(loc.pane)) || screenProgram(running, loc?.pane.job ?? null);
  // the key row's set follows what runs: a coding agent, another full-screen program, else the shell (the UxKeys board)
  const keySet = keySetFor({ agent, alt: !!screen?.alt });
  const searching = search;
  // the Search output query, marked in the blocks it shows (undefined: no search)
  const found = searching?.trim() || undefined;

  // While the pane is not live (the UxReconnect board): the last screen stays, dimmed, with one
  // line under it; the steps are in Connection. The wait starts when the page opens, when Try now
  // is pressed, and when the view switches between blocks and the screen (that one has its own
  // thing to wait for)
  const [waitingSince, setWaitingSince] = useState(() => Date.now());
  const shownScreen = useRef(fullScreen);
  useEffect(() => {
    if (shownScreen.current === fullScreen) return;
    shownScreen.current = fullScreen;
    setWaitingSince(wallClock());
  }, [fullScreen]);
  const loaded = pageLoaded({
    fullScreen,
    blocks: state !== null,
    screen: screen !== null,
    streamEnd: pane?.streamEnd ?? null,
    welcomed: host?.welcome != null,
    streams: streamFeature,
  });
  const waitingForPane = !closed && !(status === "open" && loaded);
  // ticks while the pane loads
  const now = useNow(1000, waitingForPane && focused);
  const hostName = host?.record.name ?? "this computer";
  // The screen this pane had when it was last left, kept on the phone (lastScreen.ts): painted
  // first, then the live one. A shell pane whose blocks are not here yet shows it on its screen.
  const stored = useLastScreen(key, paneId);
  const storedView = storedScreenView({ stored: !!stored, closed, fullScreen, blocks: state !== null, screen: screen !== null });
  const screenShown = fullScreen || storedView.paint;
  const load = host && !closed ? paneLoad({
    conn: host.conn,
    now,
    waitingSince,
    hostName,
    view: screenShown ? "screen" : "blocks",
    loaded,
    // what shows was current when: this visit's blocks or screen (the computer last seen), else the stored screen's time
    heldSince: loaded ? (host.lastSeen ?? waitingSince) : storedView.shown && stored ? stored.at : null,
  }) : null;
  // a pane closed on the computer, or no longer among its tabs: its stored screen goes
  const paneIds = host?.conn.status === "open" && host.topology ? host.windows.flatMap((w) => w.tabs.flatMap((t) => t.panes.map((p) => p.id))).join(",") : null;
  useEffect(() => {
    if (paneIds !== null) void lastScreens.keepPanes(key, paneIds === "" ? [] : paneIds.split(",").map(Number));
  }, [key, paneIds]);
  const details = () => router.push({ pathname: "/connection", params: { key, pane: String(paneId), view: screenShown ? "screen" : "blocks" } });
  const tryAgain = () => {
    setWaitingSince(Date.now());
    if (status === "open") fleet.refreshPane(key, paneId);
    else fleet.retry(key);
  };

  const wrap = wrapsLines(s, key, paneId);
  const operate = host ? canOperate(host) : false;
  const canOpenTab = !!host && !closed && canNewTab(host);
  const onActions = useCallback(
    // opened from Search output: the sheet keeps the words marked
    (blockId: number) => router.push({ pathname: "/block", params: { key, pane: String(paneId), block: String(blockId), ...(found ? { mark: found } : {}) } }),
    [router, key, paneId, found],
  );
  const onBell = useCallback((b: Block, on: boolean) => fleet.setNotify(key, paneId, b.command, on), [key, paneId]);
  const onStop = useCallback(() => {
    setError(null);
    void fleet.sendKeys(key, paneId, ["ctrl+c"]).then((r) => {
      if (r.ok) say("⌃C sent");
      else setError(r.message);
    });
  }, [key, paneId, say]);
  // a Run again on its way: a second tap (a double tap) must not run the command twice
  const once = useSingleFlight();
  const onRunAgain = useCallback(
    (b: Block) => {
      if (!operate) return setError("View only: this device cannot run commands here.");
      setError(null);
      if (fleet.state.settings.askBeforeRun) {
        // the same path as Run: the Confirm sheet, with this block's command instead of the draft
        router.push({ pathname: "/confirm", params: { key, pane: String(paneId), block: String(b.id) } });
        return;
      }
      void once(async () => {
        const r = await fleet.run(key, paneId, b.command, { fromDraft: false });
        if (r.ok) say(`Sent to ${loc ? tabTitle(loc.tab) : "the pane"}`);
        else setError(r.message);
      });
    },
    [router, key, paneId, operate, once, say, loc],
  );
  const asked = s.asked;
  const extraData = useMemo(() => ({ wrap, asked, found }), [wrap, asked, found]);
  const items = useMemo(
    () => (searching === null ? foldBlocks(blocks, unfolded) : foldBlocks(matching(blocks, searching), true)),
    [blocks, searching, unfolded],
  );
  const shownBlocks = items.filter((i) => i.kind === "block").length;

  // A Finished row of Now opens the pane at its block: unfold it, then scroll it into view.
  const target = blockParam !== undefined ? Number(blockParam) : null;
  const reached = useRef<number | null>(null);
  // cleared when the page goes, not when new output changes `items` (that would drop the second scroll)
  const scrollTimers = useRef<ReturnType<typeof setTimeout>[]>([]);
  useEffect(() => () => scrollTimers.current.forEach(clearTimeout), []);
  useEffect(() => {
    if (target === null || reached.current === target || !state) return;
    const index = items.findIndex((i) => i.kind === "block" && i.block.id === target);
    if (index === -1) return;
    reached.current = target;
    atBottom.current = false;
    // once now, and again after the rows above it measured themselves
    scrollTimers.current = [50, 400].map((ms) => setTimeout(() => list.current?.scrollToIndex({ index, viewPosition: 0.2, animated: false }), ms));
  }, [target, items, state]);

  // the output's selection scope: it measures the selected field again after a scroll
  const selectionScope = useRef<SelectionScopeHandle>(null);
  // Judged when a drag or fling ends, not on every scroll event: the list shrinking under the
  // keyboard also reports a scroll, with the end now out of reach, and that read as "scrolled up".
  // Only a scroll a finger started: iOS also ends the list's own scrolls (to the end) with a
  // momentum end, its offset behind output that came meanwhile.
  const onScrollEnd = useCallback((e: NativeSyntheticEvent<NativeScrollEvent>) => {
    if (dragged.current) {
      const { contentOffset, contentSize, layoutMeasurement } = e.nativeEvent;
      atBottom.current = atEnd(contentOffset.y, contentSize.height, layoutMeasurement.height, LIST_BOTTOM_SLOP);
    }
    // the selected field moved: a tap on it (or its handles) must still keep the selection
    selectionScope.current?.refresh();
  }, []);

  const onContentSizeChange = useCallback(() => {
    if (!atBottom.current) return;
    dragged.current = false;
    list.current?.scrollToEnd({ animated: false });
  }, []);

  // another pane takes this one's place: Back still leads where it led
  const goPane = useCallback(
    (next: number | null) => next !== null && router.replace({ pathname: "/host/[key]/pane/[id]", params: { key, id: String(next) } }),
    [router, key],
  );

  const recent = useMemo(() => {
    const out: string[] = [];
    for (let i = blocks.length - 1; i >= 0 && out.length < 6; i--) {
      const c = blocks[i]!.command.trim();
      if (c && !out.includes(c)) out.push(c);
    }
    return out;
  }, [blocks]);

  // With no room left, older blocks would be trimmed straight back off, so none are fetched.
  const header =
    searching !== null ? null : canLoadOlder(state) ? (
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={pane?.loadingOlder ? "Loading earlier blocks" : "Earlier blocks"}
        accessibilityHint="Loads older commands of this pane"
        accessibilityState={{ disabled: !!pane?.loadingOlder, busy: !!pane?.loadingOlder }}
        disabled={pane?.loadingOlder}
        onPress={() => fleet.loadOlder()}
        hitSlop={{ top: 4, bottom: 4 }}
        style={({ pressed }) => [styles.older, pressed && styles.pressed]}
      >
        <Text style={styles.olderText}>{pane?.loadingOlder ? "Loading earlier blocks…" : "Earlier blocks"}</Text>
      </Pressable>
    ) : state?.hasOlder ? (
      <Text style={styles.capped}>Showing the most recent {Math.min(state.blocks.length, MAX_BLOCKS)} blocks</Text>
    ) : null;

  // the grid button's badge: the tabs that need you, on every computer
  const need = needTabs(s.hosts);
  // Next waiting (the UxAsk board): the question after this pane's, oldest first, on every computer
  const nextWait = nextWaiting(s.hosts, { host: key, pane: paneId }, (h, p, w) => fleet.waitingSince(h, p, w));
  const lastBlock = blocks.at(-1);
  // on its side the screen needs every row: one header line, no picker
  const { width: winWidth, height: winHeight } = useWindowDimensions();
  const compact = fullScreen && winWidth > winHeight;
  // the context line sits right under the status bar (the boards' 50 pt safe area)
  const topPad = compact ? Math.max(insets.top, 6) : Math.max(insets.top, 50);
  const waiting = loc?.pane.waiting;
  // an agent's menu is answered on the pane, from a card at the bottom
  const asking = !!waiting && waiting.kind === "choice" && waiting.choices.length > 0 && status === "open" && operate && !closed;
  // Every screen has the dock under it, the message box (or the question) and the key row (the
  // UxTui board). A program with its own keys (vim, htop) also types from its screen: a tap on it
  // brings the keyboard, and the message box types its words in as keys, no Return after them.
  const ownKeys = fullScreen && !screenIsBare({ fullScreen, asking, agent, pinned, alt: !!screen?.alt });
  // the key row's latched modifiers: the row's, the message box's and the screen's typing take them
  const [mods, setMods] = useState<Mods>(NO_MODS);
  const bottomInset = keyboard ? 0 : Math.max(0, insets.bottom - 14);
  // the tab bar over the command line: the window's tabs either side, a swipe goes to them
  const siblings = rowLoc?.window.tabs ?? [];
  const prevTab = rowLoc ? (siblings[siblings.indexOf(rowLoc.tab) - 1] ?? null) : null;
  const nextTab = rowLoc ? (siblings[siblings.indexOf(rowLoc.tab) + 1] ?? null) : null;
  // stable across renders: the bar's swipe gesture is rebuilt when these change, and a pane
  // streaming output re-renders many times a second (a rebuilt gesture drops a swipe in progress)
  const prevPane = prevTab ? tabPane(prevTab) : null;
  const nextPane = nextTab ? tabPane(nextTab) : null;
  // the next tab slides in from the right, the previous one from the left (the pane screen's
  // animation reads `dir`, _layout.tsx)
  const goPaneOf = useCallback(
    (to: number | null, dir: "next" | "prev") => {
      if (to !== null) router.replace({ pathname: "/host/[key]/pane/[id]", params: { key, id: String(to), dir } });
    },
    [router, key],
  );
  // a swipe on the switcher: the next or previous tab, none past either end (no wrap: the bar's haptic says so)
  const onStepTab = useCallback(
    (dir: 1 | -1) => {
      const to = dir === 1 ? nextPane : prevPane;
      if (to === null) return false;
      goPaneOf(to, dir === 1 ? "next" : "prev");
      return true;
    },
    [goPaneOf, nextPane, prevPane],
  );
  // the New sheet on New tab, on this computer (⌘T, a hold on the dock's grid: the UxNew board)
  const openNewTab = useCallback(() => {
    dismissKeyboard();
    router.push({ pathname: "/new-tab", params: { key, pane: String(paneId) } });
  }, [router, key, paneId]);
  // a hardware keyboard's ⌘ shortcuts (the UxHardware board): ⌘T a new tab, ⌘[ / ⌘] the
  // switcher's step to the previous / next tab (none past either end)
  const onPaneKey = (shortcut: PaneShortcut) => {
    if (shortcut === "new-tab") {
      if (canOpenTab) openNewTab();
    } else onStepTab(shortcut === "next-tab" ? 1 : -1);
  };
  const paneKey = useRef(onPaneKey);
  useEffect(() => {
    paneKey.current = onPaneKey;
  });
  // only while this pane is on top: a sheet over it (New tab) leaves the pane under it alone
  useEffect(() => {
    if (!focused) return;
    return watchPaneShortcuts((e) => {
      const shortcut = paneShortcut(e);
      if (shortcut) paneKey.current(shortcut);
    });
  }, [focused]);
  // the switcher's tap and the grid: All tabs (today's Tabs list; the All tabs sheet comes in batch 5)
  const openAllTabs = useCallback(() => {
    dismissKeyboard();
    router.push({ pathname: "/tabs", params: { key, pane: String(paneId) } });
  }, [router, key, paneId]);
  // a hold on the switcher: the tab's panes (the pane row left the pane)
  const openPanes = useCallback(() => router.push({ pathname: "/panes", params: { key, pane: String(paneId) } }), [router, key, paneId]);
  const tabIndex = rowLoc ? rowLoc.window.tabs.indexOf(rowLoc.tab) : -1;
  const tabCount = rowLoc?.window.tabs.length ?? 0;
  const switcherFocus = rowLoc ? (rowLoc.tab.panes.find((p) => p.id === paneId) ?? focusPane(rowLoc.tab)) : undefined;
  // how long the tab's question has waited, on the switcher's line ("Needs you · 2m", the UxAsk board)
  const askPane = rowLoc?.tab.panes.find((p) => p.waiting);
  const askClock = useNow(30_000, focused && !!askPane);
  const askSince = askPane?.waiting ? fleet.waitingSince(key, askPane.id, askPane.waiting) : null;
  const switcher = rowLoc
    ? {
        title: tabTitle(rowLoc.tab),
        program: switcherFocus ? runningProgram(switcherFocus) : null,
        agent: !!switcherFocus && runsAgent(switcherFocus),
        line: switcherLine(rowLoc.tab, tabIndex + 1, tabCount, ownKeys ? program : null, askSince === null ? null : askClock - askSince),
        note: deskWide ? DESK_WIDE_NOTE : null,
        onStep: onStepTab,
        hasPrev: switcherStep(tabIndex, tabCount, -1) !== null,
        hasNext: switcherStep(tabIndex, tabCount, 1) !== null,
        onOpen: openAllTabs,
        onPanes: rowLoc.tab.panes.length > 1 && !closed ? openPanes : undefined,
      }
    : null;
  const allChips = chipItems(loc?.pane ?? null, state, {
    git: hasFeature(host, "git"),
    menus: hasFeature(host, "chips"),
    promptChips: hasFeature(host, "prompt_chips"),
  });
  // the context line's folder, branch and changes; every chip (and its menu) stays a tap away in This pane
  const context = contextParts(allChips);
  // This pane (the UxThisPane board), from the dock's ⋯ and a tap on the context line; `screen`:
  // the pane shows its screen (Text size there), not blocks (Wrap long lines)
  const openThisPane = () => {
    dismissKeyboard();
    setSheetUp(true);
    router.push({ pathname: "/this-pane", params: { key, pane: String(paneId), screen: fullScreen ? "1" : "0" } });
  };
  const composer =
    closed || !host ? null : operate ? (
      // the home indicator's inset under the keys, less the message box's own 8 pt
      <View style={{ paddingBottom: bottomInset }}>
        <Composer
          hostKey={key}
          paneId={paneId}
          running={running}
          program={program}
          online={status === "open"}
          complete={hasFeature(host, "complete") && operate}
          recent={recent}
          label={title}
          canType={hasFeature(host, "text")}
          canUpload={hasFeature(host, "upload")}
          canUploadFiles={hasFeature(host, "upload_files")}
          canPaste={hasFeature(host, "paste")}
          agent={agent}
          waiting={status !== "open"}
          keystrokes={ownKeys}
          keySet={keySet}
          mods={mods}
          onMods={setMods}
          editing={editingKeys}
          onEditing={setEditingKeys}
        />
      </View>
    ) : (
      <Text style={[styles.viewOnly, { paddingBottom: insets.bottom + 10 }]}>View only: this device cannot run commands here.</Text>
    );
  // the dock's bar goes while the keyboard is up (the message box rides it), while the key row is
  // edited in place (the UxKeyEdit board: the tray takes its room) and on its side (no room)
  const barShown = !keyboard && !editingKeys && !compact;
  // the dock: its bar, then what the pane takes under it (`below`); alone, it takes the home indicator's inset
  const dock = (below: ReactNode, inset = below === null) => (
    <Dock
      switcher={switcher}
      need={need}
      onAll={openAllTabs}
      onNewTab={canOpenTab ? openNewTab : undefined}
      onMore={openThisPane}
      moreExpanded={sheetUp && !focused}
      hideBar={!barShown}
      bottomInset={inset ? bottomInset + 6 : 0}
    >
      {below}
    </Dock>
  );
  // Next waiting: while this pane's question is docked, and once it is answered (here or at the
  // desk) for as long as the pane is on screen; never while the keyboard is up (the UxAsk board)
  const [hadAsk, setHadAsk] = useState(false);
  if (asking && !hadAsk) setHadAsk(true);
  const goNext = () => {
    // read again at the tap: one answered elsewhere since the last render is never opened
    const n = nextWaiting(fleet.state.hosts, { host: key, pane: paneId }, (h, p, w) => fleet.waitingSince(h, p, w));
    if (!n) return;
    dismissKeyboard();
    router.replace({ pathname: "/host/[key]/pane/[id]", params: { key: n.next.host, id: String(n.next.pane), dir: "next" } });
  };
  const nextRow = (asking || hadAsk) && nextWait && barShown && !closed ? <NextRow next={nextWait.next} more={nextWait.more} onPress={goNext} /> : null;
  // the question docks in the dock, where the keys are (the UxAsk board): the bar, the question, Next
  const footer =
    asking && waiting ? (
      dock(
        <>
          <AskCard key={questionKey(waiting)} hostKey={key} paneId={paneId} waiting={waiting} program={program} onSay={say} />
          {nextRow}
        </>,
        true,
      )
    ) : (
      dock(
        nextRow ? (
          <>
            {nextRow}
            {composer}
          </>
        ) : (
          composer
        ),
      )
    );
  // while text is selected its bar is docked where the controls are: drawn over them, which stay
  // in place, hidden, so the output does not move under the finger. A question card stays: it is
  // the pane's answer, not its controls.
  const docked = selBar !== null && !(asking && waiting);
  // the one line under the screen while it is not live (the UxReconnect board): a tap, Connection
  const banner = load?.banner ? <ReconnectBanner banner={load.banner} onPress={details} onTry={tryAgain} /> : null;
  // controls shorter than the bar (no chips row): the place grows to the bar, all of it in reach
  const dockedFooter = (
    <View style={docked ? { minHeight: barH + bottomInset } : null}>
      {/* over a question card, which stays, the bar goes above it */}
      {selBar !== null && !docked ? <View style={styles.overCard}>{selBar}</View> : null}
      <View style={docked ? styles.underBar : null} pointerEvents={docked ? "none" : "auto"} accessibilityElementsHidden={docked} importantForAccessibility={docked ? "no-hide-descendants" : "auto"}>
        {footer}
      </View>
      {docked ? (
        <View style={[styles.dock, { bottom: bottomInset }]} onLayout={(e) => setBarH(e.nativeEvent.layout.height)}>
          {selBar}
        </View>
      ) : null}
    </View>
  );

  return (
    <KeyboardAvoidingView style={styles.fill} behavior="padding">
      {/* No Back swipe while text is selected: dragging a handle sideways would take the pane
          away (iOS starts its Back pan over any touch the app handles itself) */}
      <Stack.Screen options={{ headerShown: false, gestureEnabled: selBar === null }} />
      {/* the one line on top: computer, folder, branch, changes; a tap opens This pane */}
      <View style={{ paddingTop: topPad }}>
        <ContextLine host={hostName} dot={host ? hostDot(host) : "textMuted"} parts={context} open={sheetUp && !focused} onPress={openThisPane} />
      </View>
      {/* Search output (from This pane): the field, then how many blocks hold the words */}
      {searching !== null ? (
        <View style={styles.search}>
          <View style={styles.searchRow}>
            <View style={styles.flex}>
              <Field
                icon="search"
                label="Search output"
                value={searching}
                onChangeText={setSearch}
                autoFocus
                autoCapitalize="none"
                autoCorrect={false}
                placeholder="Search commands and output"
                returnKeyType="search"
              />
            </View>
            <IconButton glass icon="close" label="Close search" onPress={() => setSearch(null)} />
          </View>
          {searching.trim() !== "" ? (
            <Text style={styles.searchCount} accessibilityLiveRegion="polite">
              {`${shownBlocks} of ${blocks.length} ${blocks.length === 1 ? "block" : "blocks"}`}
            </Text>
          ) : null}
        </View>
      ) : null}
      {waiting && status === "open" && !asking ? (
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={spokenLabel(askingTitle(waiting, program), waiting.prompt)}
          accessibilityHint="Opens the question"
          onPress={() => router.push({ pathname: "/answer", params: { key, pane: String(paneId), from: "pane" } })}
          style={({ pressed }) => [styles.asking, pressed && styles.pressed]}
        >
          <View style={styles.askingDot} />
          <Text style={styles.askingText} numberOfLines={1}>
            {askingTitle(waiting, program)}: {waiting.prompt}
          </Text>
          <Text style={styles.askingLink}>Answer</Text>
        </Pressable>
      ) : null}
      {host?.notice ? <ErrorText style={styles.notice}>{host.notice}</ErrorText> : null}
      {error ? <ErrorText style={styles.notice}>{error}</ErrorText> : null}
      <View style={styles.fill}>
      {/* The pane's terminal, in one place whatever shows: on screen for a full-screen program,
          else under the blocks (still telling the pane what runs). Kept mounted, the switch to
          the screen draws at once. Black under the key block (the New Screen board). */}
      {/* a computer not heard from this run may stream: the terminal paints the stored screen meanwhile */}
      {host && !closed && (streamFeature || !host.welcome) ? (
        <View
          // never flattened: a background coming or going with the switch would make the native
          // tree reparent the terminal, whose Android surface then starts over empty
          collapsable={false}
          style={screenShown ? [styles.fill, styles.card, load?.held && styles.held] : StyleSheet.absoluteFill}
        >
          <StreamTerminal
            onWide={setDeskWide}
            hostKey={key}
            paneId={paneId}
            shown={screenShown}
            operate={operate}
            canType={hasFeature(host, "text")}
            online={status === "open"}
            running={running !== null}
            ownKeys={ownKeys}
            canFit={hasFeature(host, "fit")}
            canScroll={hasFeature(host, "scroll")}
            canUpload={hasFeature(host, "upload") && operate}
            canUploadFiles={hasFeature(host, "upload_files") && operate}
            onBar={screenShown ? setSelBar : undefined}
            canPaste={hasFeature(host, "paste") && operate}
            canMouse={hasFeature(host, "mouse") && operate}
            keepHeight={asking}
            covered={sheetUp && !focused}
            mods={mods}
            onMods={setMods}
            editing={editingKeys}
            onEditing={setEditingKeys}
            stored={stored}
          />
        </View>
      ) : null}
      {host && screenShown && !closed ? (
        <>
          {streamFeature || !host.welcome ? null : (
            // an older Rift sends no byte stream: its screens cannot show here
            <View style={[styles.fill, styles.card, styles.update]}>
              <Text style={styles.updateTitle} accessibilityRole="header">
                Update Rift on this computer
              </Text>
              <Text style={styles.updateText}>{`Rift on ${hostName} is too old to show this pane's screen here. Its commands still show as blocks once the program ends.`}</Text>
            </View>
          )}
          {banner}
          {/* every screen has the dock under it: the message box and the key row, or the question (the UxTui board) */}
          {dockedFooter}
        </>
      ) : closed ? (
        // the New Blocks board: centred, what happened, the tab's other pane or All tabs; the dock's bar to the other tabs
        <>
        <View style={styles.closed}>
          <Text style={styles.closedTitle} accessibilityRole="header" accessibilityLiveRegion="polite">
            This pane has closed
          </Text>
          <Text style={styles.closedText}>
            {closedLoc
              ? `It was closed on ${hostName}. Its tab has ${closedLoc.tab.panes.length === 1 ? "one other pane" : `${closedLoc.tab.panes.length} other panes`}.`
              : `It was closed on ${hostName}, with its tab.`}
          </Text>
          <View style={styles.closedActions}>
            {closedLoc ? (
              <Button label="Other pane" variant="primary" numberOfLines={1} style={styles.closedAction} onPress={() => goPane(closedLoc.pane.id)} />
            ) : null}
            <Button label="All tabs" variant={closedLoc ? "secondary" : "primary"} numberOfLines={1} style={styles.closedAction} onPress={openAllTabs} />
          </View>
        </View>
        {dock(null)}
        </>
      ) : (
        <View style={styles.fill}>
          {/* a touch on the blocks ends the key row's edit mode, and goes on to what it touched */}
          <View style={[styles.fill, styles.card, load?.held && styles.held]} onStartShouldSetResponderCapture={endKeyEdit}>
            {/* what the card holds when it holds no blocks: said in the card */}
            {!host ? (
              // a tapped alert opens this page on a cold start before the paired computers are read
              s.ready ? <Text style={styles.empty}>This computer is not paired.</Text> : null
            ) : !state ? null : blocks.length === 0 ? (
              <Text style={styles.empty}>No commands in this pane yet.</Text>
            ) : searching !== null && searching.trim() !== "" && shownBlocks === 0 ? (
              <Text style={styles.empty}>No block holds “{searching.trim()}”.</Text>
            ) : null}
            <SelectionScope ref={selectionScope} hostKey={key} paneId={paneId} canPrompt={operate} onBar={setSelBar}>
              {/* the opening card stands alone on the page (the New Blocks board) */}
              {!state && host ? <BlockSkeleton /> : null}
              {/* Not inverted: oldest first, so the reading order (and swiping through with a
                  screen reader) ends at the newest block, which the list starts scrolled to. */}
              <FlashList
                ref={list}
                data={items}
                keyExtractor={itemKey}
                getItemType={(it) => (it.kind === "fold" ? "fold" : it.block.state === "running" ? "running" : it.block.exit ? "failed" : "block")}
                extraData={extraData}
                renderItem={({ item }) =>
                  item.kind === "fold" ? (
                    <View style={styles.cardGap}>
                      <FoldRow count={item.count} onShow={() => setUnfolded(true)} />
                    </View>
                  ) : item.block.state === "running" && item.block === lastBlock ? (
                    <SelectionItem owner={`block:${item.block.id}`}>
                      <View style={styles.cardGap}>
                        <RunningCard
                          block={item.block}
                          onActions={onActions}
                          notify={isAsked(s, key, paneId, item.block.command)}
                          onBell={onBell}
                          onStop={operate ? onStop : undefined}
                          mark={found}
                          started={loc?.pane.running?.started ?? null}
                        />
                      </View>
                    </SelectionItem>
                  ) : item.block.state === "done" && item.block.exit !== null && item.block.exit !== 0 ? (
                    <SelectionItem owner={`block:${item.block.id}`}>
                      <View style={styles.cardGap}>
                        {/* keyed: a recycled card must not keep another block's state */}
                        <FailedCard key={item.block.id} block={item.block} onActions={onActions} onRunAgain={operate ? onRunAgain : undefined} onCopied={say} mark={found} />
                      </View>
                    </SelectionItem>
                  ) : (
                    <SelectionItem owner={`block:${item.block.id}`}>
                      <View style={styles.cardGap}>
                        <BlockView key={item.block.id} block={item.block} onActions={onActions} wrap={wrap} mark={found} />
                      </View>
                    </SelectionItem>
                  )
                }
                ListHeaderComponent={header}
                // opened at a block: no sticking to the bottom, which would scroll past it; search
                // results list from the top, under the field, not pinned to the bottom like live output
                maintainVisibleContentPosition={
                  target === null && found === undefined
                    ? { startRenderingFromBottom: true, autoscrollToBottomThreshold: 0.1, animateAutoScrollToBottom: false }
                    : {}
                }
                // with the keyboard up (searching), the first tap on a result opens it
                keyboardShouldPersistTaps="handled"
                onScrollBeginDrag={() => {
                  dragged.current = true;
                  atBottom.current = false;
                }}
                onScrollEndDrag={onScrollEnd}
                // the keyboard follows a drag down the list (the only way to put it away at a prompt)
                keyboardDismissMode="interactive"
                onMomentumScrollEnd={onScrollEnd}
                onContentSizeChange={onContentSizeChange}
                contentContainerStyle={styles.listContent}
                accessibilityLabel="Command blocks, newest at the bottom"
              />
            </SelectionScope>
          </View>
          {banner}
          {dockedFooter}
        </View>
      )}
      </View>
      {/* under the context line */}
      {toast ? (
        <View pointerEvents="none" style={[styles.toastWrap, { top: topPad + 34 + 8 }]}>
          <Toast text={toast} />
        </View>
      ) : null}
    </KeyboardAvoidingView>
  );
}

const useStyles = makeStyles((colors) => ({
  fill: { flex: 1, backgroundColor: colors.bg },
  // a computer whose Rift sends no byte stream, where the screen would be
  update: { alignItems: "center", justifyContent: "center", padding: 24, gap: 8 },
  updateTitle: { fontFamily: ui(600), color: colors.text, fontSize: 17, textAlign: "center" },
  updateText: { fontFamily: ui(400), color: colors.textMuted, fontSize: 14, textAlign: "center" },
  flex: { flex: 1 },
  pressed: { opacity: 0.7 },
  // the selection bar over the pane's controls (hidden in place under it)
  underBar: { opacity: 0 },
  dock: { position: "absolute", left: 0, right: 0, backgroundColor: colors.chrome },
  overCard: { backgroundColor: colors.chrome },
  // blocks held in memory while the pane reconnects (PaneLoading board)
  held: { opacity: 0.55 },
  toastWrap: { position: "absolute", left: 0, right: 0, alignItems: "center" },
  cardGap: { paddingHorizontal: 12, paddingVertical: 4 },
  // a question the card does not answer (a password, input, a view-only device): one tap to the answer page
  asking: {
    flexDirection: "row",
    alignItems: "center",
    gap: 10,
    minHeight: 44,
    paddingHorizontal: 16,
    backgroundColor: colors.surface,
    borderBottomWidth: 1,
    borderBottomColor: `${colors.warning}55`,
  },
  askingDot: { width: 8, height: 8, borderRadius: 4, backgroundColor: colors.warning },
  askingText: { flex: 1, fontFamily: ui(400), color: colors.textBright, fontSize: 13 },
  askingLink: { fontFamily: ui(400), color: colors.accent, fontSize: 13 },
  // the board's 12 pt around the cards (with the cards' own 4)
  listContent: { paddingTop: 8, paddingBottom: 8 },
  older: {
    alignSelf: "center",
    minHeight: 36,
    marginTop: 8,
    marginBottom: 6,
    paddingHorizontal: 12,
    justifyContent: "center",
    borderRadius: radius.control,
    borderWidth: 1,
    borderColor: colors.hairline,
  },
  olderText: { fontFamily: ui(400), color: colors.textMuted, fontSize: 12 },
  capped: { fontFamily: ui(400), color: colors.textDim, fontSize: 12, textAlign: "center", padding: 12 },
  empty: { fontFamily: ui(400), color: colors.textMuted, fontSize: 14, padding: 16 },
  // a pane that closed: centred in the page, 14 pt apart, 24 pt in
  closed: { flex: 1, backgroundColor: colors.bg, alignItems: "center", justifyContent: "center", gap: 14, padding: 24 },
  closedTitle: { fontFamily: ui(600), color: colors.textBright, fontSize: 18, lineHeight: 24, textAlign: "center" },
  closedText: { fontFamily: ui(400), color: colors.textMuted, fontSize: 14, lineHeight: 20, textAlign: "center" },
  // two buttons of one width side by side (the board's 106 pt each), the words fitted to them
  closedActions: { flexDirection: "row", gap: 10 },
  closedAction: { width: 106, paddingHorizontal: 8 },
  notice: { paddingHorizontal: 16, paddingVertical: 6 },
  // the search field under the context line
  search: { paddingHorizontal: 12, paddingBottom: 8, gap: 8 },
  searchRow: { flexDirection: "row", alignItems: "center", gap: 8 },
  // the pane's card (`.pane.focus`): 2 pt under the context line, 6 in at the sides, radius 12,
  // its line blended 55 % toward the blue (the pane in focus)
  card: {
    marginTop: 2,
    marginHorizontal: 6,
    borderRadius: 12,
    borderWidth: 1,
    borderColor: mix(colors.hairline, colors.accent, 0.55),
    backgroundColor: colors.surface,
    overflow: "hidden",
  },
  // "2 of 14 blocks", centred under the field
  searchCount: { fontFamily: ui(400), color: colors.textMuted, fontSize: 12, lineHeight: 16, textAlign: "center" },
  viewOnly: {
    fontFamily: ui(400),
    color: colors.textDim,
    fontSize: 13,
    textAlign: "center",
    paddingTop: 10,
    backgroundColor: colors.chrome,
    borderTopWidth: 1,
    borderTopColor: colors.hairline,
  },
}));
