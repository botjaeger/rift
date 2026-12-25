import { spokenLabel } from "@/ui/format";
import { Stack, useFocusEffect, useIsFocused, useLocalSearchParams, useRouter } from "expo-router";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  AccessibilityInfo,
  Keyboard,
  KeyboardAvoidingView,
  Platform,
  Pressable,
  Text,
  View,
  useWindowDimensions,
  type GestureResponderEvent,
} from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { NO_VIEW, ownsScreen, sizesView, viewRow } from "@/agentView";
import { askingTitle, questionKey } from "@/answer";
import { chipItems, rowChips, sheetChips, type ChipItem } from "@/promptChips";
import { canOperate, draftKey, hasFeature, nextWaiting } from "@/fleet";
import type { FindCount } from "@/find";
import { focusPane, needTabs, paneKind, programName, runningProgram, switcherLine, switcherStep, tabPane } from "@/now";
import { awayText, chipWords, paneMark, rowTwoFit, rowTwoShown, noteWidth } from "@/topBar";
import { keySetFor, NO_MODS, type Mods } from "@/controlKeys";
import { bareScreen as screenIsBare, runsAgent, screenView, takePaneSearch } from "@/paneView";
import { fleet, useApp } from "@/runtime";
import { screenProgram } from "@/terminal";
import { paneShortcut, type PaneShortcut } from "@/keyboard";
import { dismissKeyboard, watchPaneShortcuts } from "../../../../../modules/rift-keys";
import { findPane, paneTitle, runningCommand, tabTitle } from "@/topology";
import { AskCard, askStepsAside, NextRow } from "@/ui/AskCard";
import { PasswordLine } from "@/ui/PasswordLine";
import { closeArrowPads } from "@/ui/ArrowNub";
import { Composer } from "@/ui/Composer";
import { FindBar } from "@/ui/FindBar";
import { HEADER_ROW, PaneHeader, TabPill, TopChips } from "@/ui/TabBar";
import { MoreMenu } from "@/ui/MoreMenu";
import { computerLine } from "@/ui/connLabel";
import { hostDot } from "@/ui/hostDot";
import { useConfirm } from "@/ui/ConfirmSheet";
import { useClose } from "@/ui/useClose";
import { canClose, canRestart } from "@/fleet";
import { canNewPane } from "@/ui/newTab";
import { Button } from "@/ui/Button";
import { ErrorText } from "@/ui/Notice";
import { EndedCard, ReconnectBanner } from "@/ui/PaneLoading";
import { endedWords, pageLoaded, paneLoad, storedScreenView } from "@/ui/paneLoad";
import { lastScreens, useLastScreen } from "@/ui/useLastScreen";
import { canNewTab } from "@/ui/newTab";
import { useRetryTab } from "@/ui/useRetryTab";
import { ShellFailed, ShellStartLine } from "@/ui/ShellStart";
import { shellLine } from "@/shellStart";
import { Toast } from "@/ui/useToast";
import { SelectionBar, SELECTION_BAR_H, selectionFoot, type SelectionActions } from "@/ui/SelectionBar";
import { inUseNote } from "@/deskWide";
import { StreamTerminal } from "@/ui/StreamTerminal";
import { StatusMark } from "@/ui/StatusMark";
import { useBlockHold } from "@/ui/useBlockHold";
import { useNow } from "@/ui/useNow";
import { Icon, type IconName } from "@/ui/Icon";
import { statusBand } from "@/ui/Screen";
import { CONTROL_FONT_SCALE, font, radius, makeStyles, useColors } from "@/ui/theme";

/** In the top bar while the pane shows at the desktop's width (its window is in use): why the screen shows zoomed out. Only a computer without feature `owner`; the others: deskWide.ts `inUseNote`. */
const DESK_WIDE_NOTE = "Desktop is active";
/** Where the ⋯ menu hangs: 4 pt under the header's first row. */
const MENU_TOP = HEADER_ROW + 4;
/** The wall clock, for effects (reads of it in render are flagged as impure). */
const wallClock = () => Date.now();

const noStep = () => false;

/**
 * A pane (the Main, PaneTyping, PaneAgent, PaneAsk, PaneProgram and PaneEmpty boards). On top
 * (ui/TabBar.tsx): Back with the count of tabs that need you, the tab switcher (a tap: Tabs), Find
 * and ⋯ (its menu); under it the pane's chips, or what is wrong while its computer is not connected.
 * In the middle: the pane's terminal, whatever runs in it (a shell's prompt and output, a
 * full-screen program, an agent), opened at the newest output (ui/StreamTerminal.tsx). At the
 * bottom: an agent's question (PaneAsk) and Next waiting, then the command line and its key row
 * (ui/Composer.tsx: the row shows per its Control keys toggle, always under a full-screen program);
 * while Find is open (phone plan §5), its bar in the command line's place and no key row, its
 * matches marked on the terminal.
 */
export default function PaneScreen() {
  const styles = useStyles();
  const colors = useColors();
  const { key, id, restored, toast: toastParam } = useLocalSearchParams<{
    key: string;
    id: string;
    restored?: string;
    toast?: string;
  }>();
  const paneId = Number(id);
  const s = useApp();
  const router = useRouter();
  const insets = useSafeAreaInsets();
  // the pane shows at the desktop's width: its window is in use (StreamTerminal onWide)
  const [deskWide, setDeskWide] = useState(false);
  // This pane's sheet is up (from the chips' +N): the terminal is covered until this screen has focus again
  const [sheetUp, setSheetUp] = useState(false);
  // the ⋯ menu is open (Top bar · ⋯ menu)
  const [moreUp, setMoreUp] = useState(false);
  // raised by one: the terminal selects all of its output (the menu's Select all output)
  const [selectAllAsk, setSelectAllAsk] = useState(0);
  // raised by one: the terminal takes the keyboard for a program with its own keys (the key panel's ABC)
  const [keyboardAsk, setKeyboardAsk] = useState(0);
  // All tabs is up (from the switcher's card): its ⌄ points up until this screen has focus again
  const [tabsUp, setTabsUp] = useState(false);
  // text is selected on the terminal (its bar is over the command line): no Back swipe meanwhile
  const [selecting, setSelecting] = useState<SelectionActions | null>(null);
  // the finger that selected has lifted: the foot goes down to the selection bar's own height. Not
  // before, as the output moves with it and would slide away under the finger
  const [lifted, setLifted] = useState(false);
  const touching = useRef(false);
  const onSelecting = useCallback((actions: SelectionActions | null) => {
    setSelecting(actions);
    setLifted(!touching.current);
  }, []);
  const onTouchStart = useCallback(() => void (touching.current = true), []);
  const onTouchEnd = useCallback((e: GestureResponderEvent) => {
    if (e.nativeEvent.touches.length > 0) return;
    touching.current = false;
    setLifted(true);
  }, []);
  // the key panel (fn) in the keyboard's place: the chips go as for the keyboard; a tap on the screen puts it away
  const [keyPanel, setKeyPanel] = useState(false);
  // a touch on the screen: the panel goes, and an arrow pad left open by a tap
  const onScreenTouch = useCallback(() => {
    setKeyPanel(false);
    closeArrowPads();
  }, []);
  // a close that brought us here says so (useClose), then the toast goes as any other
  const [toast, setToast] = useState(toastParam ?? "");
  const [toastIcon, setToastIcon] = useState<IconName | undefined>(undefined);
  const toastTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  useEffect(() => {
    if (toastParam) toastTimer.current = setTimeout(() => setToast(""), 1600);
    return () => clearTimeout(toastTimer.current);
  }, [toastParam]);
  // a line at the top that goes after a moment (and is announced), as the board's toasts
  const say = useCallback((text: string, icon?: IconName) => {
    clearTimeout(toastTimer.current);
    setToast(text);
    setToastIcon(icon);
    AccessibilityInfo.announceForAccessibility(text);
    toastTimer.current = setTimeout(() => setToast(""), 1600);
  }, []);
  // Find (phone plan §5): its query (null: closed), the terminal's count, each ↑ ↓ raised by one
  const [find, setFind] = useState<string | null>(null);
  const [found, setFound] = useState<FindCount | null>(null);
  const [findStep, setFindStep] = useState<{ seq: number; dir: 1 | -1 }>({ seq: 0, dir: 1 });
  // opened from the top bar, ⋯, This pane or a selection's Find (its text): the key panel goes
  const openFind = useCallback((text: string) => {
    setFind(text);
    setFound(null);
    setKeyPanel(false);
  }, []);
  const closeFind = useCallback(() => {
    setFind(null);
    setFound(null);
  }, []);
  const stepFind = useCallback((dir: 1 | -1) => setFindStep((s) => ({ seq: s.seq + 1, dir })), []);
  const [error, setError] = useState<string | null>(null);
  // this screen, as the pane's holder (the same pane may be pushed twice)
  const [holder] = useState(() => ({}));
  // the keyboard covers the bottom inset: no gap between it and the command line
  const [keyboard, setKeyboard] = useState(false);
  useEffect(() => {
    const ios = Platform.OS === "ios";
    const show = Keyboard.addListener(ios ? "keyboardWillShow" : "keyboardDidShow", () => setKeyboard(true));
    const hide = Keyboard.addListener(ios ? "keyboardWillHide" : "keyboardDidHide", () => setKeyboard(false));
    // the terminal follows its newest output itself as the keyboard changes its height
    return () => {
      show.remove();
      hide.remove();
    };
  }, []);

  const host = s.hosts.find((h) => h.record.key === key);
  const status = host?.conn.status;
  const loc = useMemo(() => (host ? findPane(host.windows, paneId) : null), [host, paneId]);
  // the header's name: the tab's title, else the one last seen for this pane (never a placeholder)
  const cachedTitle = s.paneTitles[draftKey(key, paneId)] ?? null;
  const title = loc ? paneTitle(loc) : (cachedTitle ?? host?.record.name ?? "this pane");
  // the computer's tabs no longer hold it (none at all, too): nothing left to show or type into
  // its shell ended before its first prompt; the computer has closed the pane, as a rule
  const failed = (status === "open" && host?.failed?.find((f) => f.pane === paneId)) || null;
  const closed = !!host && status === "open" && host.topology && (!loc || !!failed);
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
      setTabsUp(false);
      // This pane's Find: the bar opens once the pane is on top again
      if (takePaneSearch(key, paneId)) openFind("");
    }, [key, paneId, openFind]),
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

  // The pane is its terminal: the pane's byte stream drawn by the core (feature `stream`), a
  // shell's prompt and output as much as a full-screen program; a computer whose Rift does not
  // stream says to update it where the terminal would be.
  const streamFeature = hasFeature(host, "stream");
  // what the terminal shows (its view tells the fleet, alternate screen or not)
  const screen = pane?.screen ?? null;
  // What has the terminal (screenView): a full-screen program, an agent (on either screen: Claude
  // Code picks its renderer per launch) or a program no block holds (`tui`: typed into from the
  // screen, the program's key set), else a shell's prompt and output.
  const agent = !!loc && runsAgent(loc.pane);
  // its view at this phone's width in place of the pane's own screen (feature `views`, agentView.ts)
  const agentView = pane?.view;
  // a click or a scroll reaches the program of what shows: not of a feed, which is text
  const points = !agentView || agentView.stream === paneId || agentView.phase === "program";
  const view = loc
    ? screenView(loc.pane, !!screen?.alt, blocksHeld, state !== null && state.blocks.length === 0)
    : { tui: !!screen?.alt, pinned: false };
  const pinned = view.pinned;
  const fullScreen = view.tui;
  // the terminal shows, Find's marks on it too: always, but for a pane that closed
  const screenShown = !!host && !closed;
  const program = (loc && programName(loc.pane)) || screenProgram(running, loc?.pane.job ?? null);
  // the key row's set follows what runs: a coding agent, another full-screen program, else the shell (the UxKeys board)
  const keySet = keySetFor({ agent, alt: !!screen?.alt });

  // While the pane is not live (the UxReconnect board): the last screen stays, dimmed, with one
  // line under it; the steps are in Connection. The wait starts when the page opens, when Try again
  // is pressed, and when the terminal comes back (a closed pane's tab reopened)
  const [waitingSince, setWaitingSince] = useState(() => Date.now());
  const shownScreen = useRef(screenShown);
  useEffect(() => {
    if (shownScreen.current === screenShown) return;
    shownScreen.current = screenShown;
    setWaitingSince(wallClock());
  }, [screenShown]);
  const loaded = pageLoaded({
    fullScreen: screenShown,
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
  // first, then the live one.
  const stored = useLastScreen(key, paneId);
  const storedView = storedScreenView({ stored: !!stored, closed, fullScreen: screenShown, blocks: state !== null, screen: screen !== null });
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
  // the pane's program ended on the computer and the pane stayed (its Restart / Reconnect bar there)
  const ended = (status === "open" && !closed && loc?.pane.ended) || null;
  const [restarting, setRestarting] = useState(false);
  const restart = async () => {
    setRestarting(true);
    const r = await fleet.restartShell(key, paneId);
    setRestarting(false);
    setError(r.ok ? null : r.message);
  };

  const operate = host ? canOperate(host) : false;
  const canOpenTab = !!host && !closed && canNewTab(host);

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

  // Back's badge: the tabs that need you, on every computer
  const need = needTabs(s.hosts);
  // Next waiting (the UxAsk board): the question after this pane's, oldest first, on every computer
  const nextWait = nextWaiting(s.hosts, { host: key, pane: paneId }, (h, p, w) => fleet.waitingSince(h, p, w));
  // on its side the screen needs every row: the header row, no switcher
  const { width: winWidth, height: winHeight, fontScale } = useWindowDimensions();
  const onSide = winWidth > winHeight;
  const compact = fullScreen && onSide;
  // a drop being mended (each return to the app): the page stays as it was, nothing said yet
  const quiet = !!host?.quiet;
  const conn = host && !quiet ? computerLine(host.conn, hostName) : { live: true, label: hostName, trying: false, state: null };
  // row 2 goes while something is typed in (on its side always then: under it the key row went
  // behind the keyboard on a 375 pt phone)
  const rowTwo = rowTwoShown({ keyboard, keyPanel, finding: find !== null, away: !conn.live }) && !(onSide && (keyboard || keyPanel));
  // the header sits right under the status bar (the boards' 54 pt safe area); on its side there is
  // none, and the band left a shell's output one line at the largest text size on a 375 pt phone
  const topPad = statusBand(insets.top, onSide, 50);
  const waiting = loc?.pane.waiting;
  // an agent's menu is answered on the pane, from a card at the bottom
  const asking = !!waiting && waiting.kind === "choice" && waiting.choices.length > 0 && status === "open" && operate && !closed;
  // a password the program reads (sudo): the command line becomes its secure field, the key row
  // hides with the rest of the command line (the Stitch password prompt render)
  const passwordAsk = !!waiting && waiting.kind === "password" && status === "open" && operate && !closed;
  // the key panel goes with the key row
  if (passwordAsk && keyPanel) setKeyPanel(false);
  // Every screen has the command line under it (and over it an agent's question), but a program
  // with its own keys (vim, htop): it types from its screen (a tap on it brings the keyboard) and
  // reaches the key row, no message box (the Stitch htop render; on its side the box comes back
  // when tapped into, and its words go in as keys, no Return after them).
  const ownKeys = fullScreen && !screenIsBare({ fullScreen, asking, agent, pinned, alt: !!screen?.alt });
  // the key row's latched modifiers: the row's, the message box's and the screen's typing take them
  const [mods, setMods] = useState<Mods>(NO_MODS);
  // the home indicator's inset under the command line, less its own 8 pt (the boards' 26 pt)
  // (the key panel reaches the screen's foot and keeps the indicator's room itself)
  const bottomInset = keyboard || keyPanel ? 0 : Math.max(0, insets.bottom - 8);
  // the switcher under the header: the window's tabs either side, its arrows and a swipe go to them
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
  // the New sheet on New tab, on this computer (⌘T: the UxNew board)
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
  // the switcher's tap: All tabs (today's Tabs list; the All tabs sheet comes in batch 5)
  const openAllTabs = useCallback(() => {
    dismissKeyboard();
    setTabsUp(true);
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
  // the desktop's window is in use, so the pane shows at its width: the top bar says so while it lasts
  const onWide = setDeskWide;
  const allChips = chipItems(loc?.pane ?? null, state, {
    git: hasFeature(host, "git"),
    menus: hasFeature(host, "chips"),
    promptChips: hasFeature(host, "prompt_chips"),
  });
  // the header's second row: the folder, branch and changes, then the pane's other chips, as many
  // as fit (topBar.ts rowTwoFit); the rest behind its +N (This pane)
  const rowOrder = sheetChips(allChips);
  const ownCount = rowChips(allChips).length;
  const rowWords = rowOrder.map((c) => ({ id: c.id, words: chipWords(c).map((t) => t.text).join(" ") }));
  const pillPane = rowLoc ? paneMark(rowLoc.tab.panes.findIndex((p) => p.id === paneId), rowLoc.tab.panes.length) : null;
  const textScale = Math.min(fontScale, CONTROL_FONT_SCALE);
  // a computer that says who has the program (feature `owner`): the note is that, and a tap or a scroll takes it
  const owners = hasFeature(host, "owner");
  const inUse = owners && operate && status === "open" && ownsScreen(agentView) && s.pane?.host === key && s.pane.paneId === paneId && s.pane.owner === "theirs";
  const wideNote = !owners && deskWide ? DESK_WIDE_NOTE : null;
  const deskNote = closed ? null : inUse ? inUseNote(hostName) : wideNote;
  const noteMin = noteWidth(deskNote, winWidth - 12, textScale);
  const rowFit = rowTwoFit({
    width: winWidth - 12 - noteMin,
    scale: textScale,
    chips: rowWords.slice(0, ownCount),
    others: rowWords.slice(ownCount),
  });
  const chips = rowOrder.filter((c) => rowFit.shown.includes(c.id));
  const pill = rowLoc ? (
    <TabPill
      title={tabTitle(rowLoc.tab)}
      program={switcherFocus ? runningProgram(switcherFocus) : null}
      agent={!!switcherFocus && runsAgent(switcherFocus)}
      pane={pillPane}
      line={switcherLine(rowLoc.tab, tabIndex + 1, tabCount, ownKeys ? program : null, askSince === null ? null : askClock - askSince)}
      onStep={onStepTab}
      hasPrev={switcherStep(tabIndex, tabCount, -1) !== null}
      hasNext={switcherStep(tabIndex, tabCount, 1) !== null}
      onOpen={openAllTabs}
      onPanes={rowLoc.tab.panes.length > 1 && !closed ? openPanes : undefined}
      open={tabsUp && !focused}
    />
  ) : failed ? (
    // its shell did not start (the fail board): the tab's name stays, a tap opens the other tabs
    <TabPill title={cachedTitle ?? "shell"} program={null} agent={false} pane={null} line="" onStep={noStep} hasPrev={false} hasNext={false} onOpen={openAllTabs} />
  ) : !host && s.ready ? (
    // a computer not paired (the PaneNotPaired board): the pill holds no tab, a tap goes to the start
    <TabPill
      title="—"
      program={null}
      agent={false}
      pane={null}
      line=""
      onStep={noStep}
      hasPrev={false}
      hasNext={false}
      onOpen={() => router.replace("/")}
    />
  ) : null;
  const openChip = (c: ChipItem) => {
    if (!c.opens) return;
    dismissKeyboard();
    router.push({ pathname: "/chips", params: { key, pane: String(paneId), menu: c.opens } });
  };
  // This pane (the UxThisPane board), from the chips' +N; `screen`: the pane shows its terminal
  const openThisPane = () => {
    dismissKeyboard();
    setSheetUp(true);
    router.push({ pathname: "/this-pane", params: { key, pane: String(paneId), screen: screenShown ? "1" : "0" } });
  };
  const goBack = () => {
    dismissKeyboard();
    if (router.canGoBack()) router.back();
    else router.replace("/");
  };
  // Next waiting: while this pane's question is up, and once it is answered (here or at the desk)
  // for as long as the pane is on screen; never while the keyboard is up or the keys are edited
  const [hadAsk, setHadAsk] = useState(false);
  // the reply option's field is open on the question card
  const [replying, setReplying] = useState(false);
  // an answer sent: its toast with the check (the PaneAskSent board)
  const sayAnswer = useCallback((text: string) => say(text, "check"), [say]);
  if (asking && !hadAsk) setHadAsk(true);
  const goNext = () => {
    // read again at the tap: one answered elsewhere since the last render is never opened
    const n = nextWaiting(fleet.state.hosts, { host: key, pane: paneId }, (h, p, w) => fleet.waitingSince(h, p, w));
    if (!n) return;
    dismissKeyboard();
    router.replace({ pathname: "/host/[key]/pane/[id]", params: { key: n.next.host, id: String(n.next.pane), dir: "next" } });
  };
  const nextShown = !keyboard && !keyPanel && !compact;
  const nextRow = (asking || hadAsk) && nextWait && nextShown && !closed ? <NextRow next={nextWait.next} more={nextWait.more} onPress={goNext} /> : null;
  // the chips at the end of the top bar's second row, on every pane screen (R12): in Claude's or a
  // program's tab too, where their sheets browse but hold cd and checkout (chips.ts chipBlocked)
  const rowChipsShown = !closed && !!host;
  const topChips = rowChipsShown ? <TopChips chips={chips} more={rowFit.more} onOpen={openChip} onMore={openThisPane} /> : null;
  const confirm = useConfirm();
  // the ⋯ menu's actions (Top bar · ⋯ menu): each one where this computer and pane allow it
  const onClose = useClose(key, paneId, setError, say, undefined, confirm.ask);
  const closeable = canClose(host) && !!loc;
  const menuNewTab = canOpenTab ? openNewTab : undefined;
  const menuSplit = !!host && !!loc && canNewPane(host, paneId) ? () => router.push({ pathname: "/new", params: { key, pane: String(paneId), mode: "split" } }) : undefined;
  const menuClosePane = closeable && loc.tab.panes.length > 1 ? () => onClose(paneId, "pane") : undefined;
  const menuCloseTab = closeable ? () => onClose(paneId, "tab") : undefined;
  const menuFind = host && !closed ? () => openFind("") : undefined;
  const showAgentView = () =>
    void fleet.showAgentView(key, paneId).then((shown) => {
      if (shown === false) say(NO_VIEW);
    });
  const viewLabel = agentView ? viewRow(agentView, paneId) : null;
  const menuView =
    agent && hasFeature(host, "views") && viewLabel && !closed
      ? { label: viewLabel, onPress: viewLabel === "Screen" ? () => fleet.showScreen(key, paneId) : showAgentView }
      : undefined;
  const menuSelectAll = screenShown && streamFeature ? () => setSelectAllAsk((n) => n + 1) : undefined;
  const openMore = () => {
    dismissKeyboard();
    setMoreUp(true);
  };
  const composer =
    ended ? (
      // the computer's own bar over the pane: nothing there takes what would be typed (the Reconnect boards)
      <View style={{ paddingBottom: bottomInset + 8 }}>
        <EndedCard words={endedWords(ended, hostName, canRestart(host))} busy={restarting} onPress={() => void restart()} />
      </View>
    ) : closed || !host ? null : passwordAsk && waiting ? (
      <View style={{ paddingBottom: bottomInset }}>
        <PasswordLine key={waiting.prompt} hostKey={key} paneId={paneId} waiting={waiting} program={program} hostName={hostName} onSay={sayAnswer} />
      </View>
    ) : operate ? (
      // the home indicator's inset under the command line, less its own 8 pt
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
          ask={asking && waiting ? waiting : null}
          onSay={sayAnswer}
          view={agentView?.phase === "feed" || agentView?.phase === "program" ? agentView.phase : null}
          // connected but the pane not sent yet waits too (the PaneTakingLonger board)
          waiting={waitingForPane && !quiet}
          keystrokes={ownKeys}
          keySet={keySet}
          hint={asking ? "Or type an answer" : ownKeys ? "Type to the program" : undefined}
          mods={mods}
          onMods={setMods}
          panel={keyPanel}
          onPanel={setKeyPanel}
          working={agent && !!loc && paneKind(loc.pane) === "working"}
          waitingFor={hostName}
          keysOnly={compact}
          headerHeight={topPad + (compact ? 28 : HEADER_ROW)}
          // a program with its own keys: its screen reaches the key row (the Stitch htop render)
          fieldHidden={ownKeys && !compact}
          onScreenKeyboard={() => setKeyboardAsk((n) => n + 1)}
        />
      </View>
    ) : (
      // the PaneViewOnly board: the command line's pill, holding why nothing can be typed
      <View style={{ paddingBottom: bottomInset + 8 }}>
        <Text style={styles.viewOnly}>View only: this device cannot run commands here.</Text>
      </View>
    );
  // Find (the Stitch Find render): its bar in the command line's place, the key row hidden with it
  const findBar =
    find !== null && host && !closed ? (
      <View style={{ paddingBottom: bottomInset }}>
        <FindBar query={find} found={found} onChange={setFind} onStep={stepFind} onDone={closeFind} />
      </View>
    ) : null;
  // the bottom (the PaneAsk board): an agent's question and Next waiting over the command line; the
  // reply option's field, open under it, stands in for the command line (R8)
  const shownComposer = findBar ?? (asking && replying ? null : composer);
  // the toast (R11): centred 12 pt over the command line, or over the bottom of the screen without one
  const toastShown = toast ? <Toast text={toast} icon={toastIcon} /> : null;
  const footer = (
    <View style={[styles.footer, selecting && styles.footerSelecting, selecting && lifted && { height: selectionFoot(keyboard ? 0 : insets.bottom) }]}>
      {toastShown ? (
        <View pointerEvents="none" style={styles.toastOver}>
          {toastShown}
        </View>
      ) : null}
      {asking && waiting && !askStepsAside({ onSide, keyboard: keyboard || keyPanel, replying }) ? (
        <AskCard key={questionKey(waiting)} hostKey={key} paneId={paneId} waiting={waiting} program={program} onSay={sayAnswer} onReplying={setReplying} />
      ) : null}
      {nextRow}
      {shownComposer}
      {selecting ? (
        // over the foot: the command line under it stays mounted, past the screen's end while the foot is short
        <View style={styles.selection} accessibilityViewIsModal>
          <SelectionBar {...selecting} />
        </View>
      ) : null}
    </View>
  );
  // under a shell's output: it starts, or its prompt; none in an agent's or a full-screen program's pane
  const startLine = shellLine(loc?.pane ?? null, {
    covered: agent || fullScreen,
    busy: running !== null || lastRunning,
    online: status === "open" || quiet,
    waits: s.waits?.[draftKey(key, paneId)]?.text ?? null,
  });
  const tab = useRetryTab(key, paneId, goPane, setError);
  const closeFailed = closeable
    ? { label: "Close tab", onPress: () => onClose(paneId, "tab") }
    : closedLoc
      ? { label: "Close pane", onPress: () => goPane(closedLoc.pane.id) }
      : { label: "Close tab", onPress: goBack };
  // the one line under the screen while it is not live (the UxReconnect board): a tap, Connection
  // the card says only what the header cannot: a connected computer that is slow to send the pane. Not
  // connected, row 2 says so beside its Try again (Top bar · Offline)
  const banner = load?.banner && status === "open" ? <ReconnectBanner banner={load.banner} onPress={details} onTry={tryAgain} /> : null;

  return (
    <KeyboardAvoidingView style={styles.fill} behavior="padding">
      {/* No Back swipe while text is selected: dragging a handle sideways would take the pane
          away (iOS starts its Back pan over any touch the app handles itself) */}
      <Stack.Screen options={{ headerShown: false, gestureEnabled: selecting === null }} />
      {/* on top: row 1 (‹, the tab switcher, search, ⋯) always, row 2 (the chips) while nothing is
          typed in, or what is wrong while the computer is not connected; on its side one line instead */}
      <View style={{ paddingTop: topPad }}>
        <PaneHeader
          conn={{ live: conn.live || (!rowTwo && !compact), label: awayText(hostName, conn.state) }}
          refused={!!host && !conn.live && hostDot(host) === "error"}
          connecting={status === "connecting"}
          need={need}
          onBack={goBack}
          onTabs={openAllTabs}
          onRetry={tryAgain}
          onRefused={details}
          onSearch={() => (find === null ? openFind("") : closeFind())}
          searching={find !== null}
          onMore={openMore}
          moreExpanded={moreUp}
          note={deskNote}
          noteMin={noteMin}
          pill={pill}
          chips={rowTwo ? topChips : null}
          compact={compact ? (rowLoc ? tabTitle(rowLoc.tab) : "") : undefined}
          compactBare={compact && keyboard}
        />
      </View>
      <MoreMenu
        top={topPad + (compact ? 28 : MENU_TOP)}
        visible={moreUp}
        onDismiss={() => setMoreUp(false)}
        onNewTab={menuNewTab}
        onSplit={menuSplit}
        onClosePane={menuClosePane}
        onCloseTab={menuCloseTab}
        onFind={menuFind}
        onSelectAll={menuSelectAll}
        view={menuView}
        onSettings={() => router.push("/settings")}
        onThisPane={host ? openThisPane : undefined}
      />
      {waiting && status === "open" && !asking && !passwordAsk ? (
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={spokenLabel(askingTitle(waiting, program), waiting.prompt)}
          accessibilityHint="Opens the question"
          onPress={() => router.push({ pathname: "/answer", params: { key, pane: String(paneId), from: "pane" } })}
          style={({ pressed }) => [styles.asking, pressed && styles.pressed]}
        >
          <StatusMark kind="needs" />
          {/* the board wraps the prompt to a second line rather than cut it */}
          <Text style={styles.askingText} numberOfLines={2}>
            {askingTitle(waiting, program)}: <Text style={styles.askingPrompt}>{waiting.prompt}</Text>
          </Text>
          <Text style={styles.askingLink}>Answer</Text>
        </Pressable>
      ) : null}
      {host?.notice ? <ErrorText style={styles.notice}>{host.notice}</ErrorText> : null}
      {error ? <ErrorText style={styles.notice}>{error}</ErrorText> : null}
      {/* the terminal's own ground behind it: dimmed over a light page it would wash out to grey */}
      <View style={[styles.fill, load?.held && !quiet && styles.heldGround]}>
      {/* The pane's terminal, in one place whatever runs; Find marks its matches on it. Black
          under the key block (the New Screen board). */}
      {/* a computer not heard from this run may stream: the terminal paints the stored screen meanwhile */}
      {host && !closed && (streamFeature || !host.welcome) ? (
        <View
          // never flattened: a background coming or going with the switch would make the native
          // tree reparent the terminal, whose Android surface then starts over empty
          collapsable={false}
          onTouchStart={onTouchStart}
          onTouchEnd={onTouchEnd}
          onTouchCancel={onTouchEnd}
          style={[styles.fill, styles.card, load?.held && !quiet && styles.held]}
        >
          <StreamTerminal
            onWide={onWide}
            tapKeys={compact}
            hostKey={key}
            paneId={paneId}
            // before the pane is open: nothing yet, as its agent's view may be what shows
            stream={agentView ? agentView.stream : hasFeature(host, "views") ? null : paneId}
            sizesView={sizesView(agentView)}
            shown={screenShown}
            operate={operate}
            canType={hasFeature(host, "text")}
            online={status === "open"}
            running={running !== null}
            ownKeys={ownKeys}
            canFit={hasFeature(host, "fit") && ownsScreen(agentView)}
            owners={owners}
            inUse={inUse}
            canScroll={hasFeature(host, "scroll") && points}
            canUpload={hasFeature(host, "upload") && operate}
            canUploadFiles={hasFeature(host, "upload_files") && operate}
            onSelecting={onSelecting}
            onFind={openFind}
            findQuery={find}
            findStep={findStep}
            onFindResult={setFound}
            canPaste={hasFeature(host, "paste") && operate}
            canMouse={hasFeature(host, "mouse") && operate && points}
            keepHeight={asking}
            covered={(sheetUp && !focused) || moreUp}
            mods={mods}
            onMods={setMods}
            onTouch={onScreenTouch}
            panelOpen={keyPanel}
            stored={stored}
            onTabSwipe={onStepTab}
            selectAll={selectAllAsk}
            keyboardAsk={keyboardAsk}
          />
        </View>
      ) : null}
      {host && screenShown ? (
        <>
          {streamFeature || !host.welcome ? null : (
            // an older Rift sends no byte stream: its panes cannot show here
            <View style={[styles.fill, styles.card, styles.update]}>
              <Text style={styles.updateTitle} accessibilityRole="header">
                Update Rift on this computer
              </Text>
              <Text style={styles.updateText}>{`Rift on ${hostName} is too old to show this pane here.`}</Text>
            </View>
          )}
          {startLine ? <ShellStartLine line={startLine} /> : null}
          {ended ? null : banner}
          {/* every pane has the command line under it, an agent's question over it (the PaneAsk board) */}
          {footer}
        </>
      ) : closed ? (
        failed ? (
          <ShellFailed failed={failed} onTry={canNewTab(host) ? () => tab.retry(host, failed) : undefined} close={closeFailed} busy={tab.busy} bottom={Math.max(0, insets.bottom - 8)} />
        ) : (
        // the New Blocks board: centred, what happened, the tab's other pane or All tabs; the switcher on top to the other tabs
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
              <Button label="Other pane" variant="primary" size="small" numberOfLines={1} onPress={() => goPane(closedLoc.pane.id)} />
            ) : null}
            <Button label="Tabs" variant={closedLoc ? "secondary" : "primary"} size="small" numberOfLines={1} onPress={openAllTabs} />
          </View>
        </View>
        <View style={{ height: bottomInset + 8 }} />
        </>
        )
      ) : !host ? (
        // a tapped alert opens this page on a cold start before the paired computers are read
        // (the PaneNotPaired board: one line, then Add a computer)
        s.ready ? (
          <View style={styles.fill}>
          <View style={styles.blank}>
            <Text style={styles.closedTitle} accessibilityRole="header">
              This computer is not paired.
            </Text>
            <Button
              // the Computers page's action, its words and mark (one label per action)
              label="Add a computer"
              variant="primary"
              size="small"
              icon={<Icon name="add" size={16} color={colors.onAccent} />}
              accessibilityHint="Opens the camera to scan the code on your computer"
              onPress={() => router.push("/scan")}
              style={styles.pairButton}
            />
          </View>
          </View>
        ) : null
      ) : null}
      </View>
      {/* no command line (a closed pane): over the bottom of the screen */}
      {toastShown && !(host && screenShown) ? (
        <View pointerEvents="none" style={[styles.toastWrap, { bottom: insets.bottom + 12 }]}>
          {toastShown}
        </View>
      ) : null}
      {confirm.sheet}
    </KeyboardAvoidingView>
  );
}

const useStyles = makeStyles((colors) => ({
  fill: { flex: 1, backgroundColor: colors.bg },
  // a computer whose Rift sends no byte stream, where the screen would be
  update: { alignItems: "center", justifyContent: "center", paddingHorizontal: 40, gap: 4 },
  updateTitle: { ...font.name, color: colors.textBright, textAlign: "center" },
  updateText: { ...font.bodySmall, color: colors.textMuted, textAlign: "center" },
  pressed: { opacity: 0.7 },
  // the last screen while the pane reconnects
  held: { opacity: 0.55 },
  heldGround: { backgroundColor: colors.terminal.ground },
  toastWrap: { position: "absolute", left: 0, right: 0, alignItems: "center" },
  toastOver: { position: "absolute", left: 0, right: 0, bottom: "100%", marginBottom: 12, alignItems: "center", zIndex: 1 },
  footer: { backgroundColor: colors.bg },
  footerSelecting: { minHeight: SELECTION_BAR_H },
  selection: { position: "absolute", left: 0, right: 0, top: 0, bottom: 0, zIndex: 5, elevation: 5, backgroundColor: colors.bg },
  // a line centred in the page (a computer not paired)
  blank: { position: "absolute", left: 0, right: 0, top: 0, bottom: 0, alignItems: "center", justifyContent: "center", gap: 4, padding: 24 },
  // a question the pane does not answer (input, a view-only device): a row under the header, one tap to the answer page
  asking: {
    flexDirection: "row",
    alignItems: "center",
    gap: 8,
    minHeight: 52,
    paddingHorizontal: 20,
    paddingVertical: 8,
    borderBottomWidth: 1,
    borderBottomColor: colors.hairline,
  },
  askingText: { ...font.bodySmall, flex: 1, minWidth: 0, color: colors.textBright },
  askingPrompt: { fontFamily: font.mono.fontFamily },
  askingLink: { ...font.labelSmall, color: colors.warning },
  // a pane that closed: centred in the page
  closed: { flex: 1, backgroundColor: colors.bg, alignItems: "center", justifyContent: "center", gap: 4, paddingHorizontal: 40 },
  closedTitle: { ...font.name, color: colors.textBright, textAlign: "center" },
  closedText: { ...font.bodySmall, color: colors.textMuted, textAlign: "center" },
  closedActions: { flexDirection: "row", gap: 8, marginTop: 12 },
  pairButton: { marginTop: 12 },
  notice: { paddingHorizontal: 20, paddingVertical: 8 },
  // the pane's place under the header: edge to edge on the page
  card: { backgroundColor: colors.bg, overflow: "hidden" },
  viewOnly: {
    ...font.bodySmall,
    marginHorizontal: 12,
    marginTop: 8,
    padding: 12,
    borderRadius: radius.control,
    backgroundColor: colors.surface,
    color: colors.textMuted,
    textAlign: "center",
  },
}));
