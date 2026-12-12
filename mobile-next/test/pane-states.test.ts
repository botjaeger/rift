import { readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import { stubColors } from "./helpers/themeStub";
import { findAll, flat, load, render, textOf, uiDeps, type Node } from "./helpers/render";

// The pane's states against the pane boards (batch 3 of the phone redesign): the loading cards,
// the search in the header's place, a computer not paired, the selection bar, the composer's
// outbox and notes, the table output's Raw chip, the header on its side. Pixels stay device checks
// (the sim captures in the harness).

const src = (p: string) => readFileSync(new URL(`../src/${p}`, import.meta.url), "utf8");
const pane = src("app/host/[key]/pane/[id].tsx");
const composer = src("ui/Composer.tsx");

describe("Find (phone plan §5, the Stitch Find render)", () => {
  it("keeps both rows of the top bar (row 1 only goes with the keyboard) and the terminal: its bar takes the command line's place, the key row goes with it", () => {
    expect(pane).toContain("const rowOne = rowOneShown({ keyboard, keyPanel });");
    // the terminal always shows, its matches marked on it: no list of blocks over it
    expect(pane).toContain("const screenShown = !!host && !closed;");
    expect(pane).not.toContain("FlashList");
    expect(pane).toMatch(/\{host && screenShown \? \([\s\S]*?\{footer\}[\s\S]*?\) : closed \?/);
    // the bar instead of the Composer (which holds the key row and the key panel)
    expect(pane).toContain("const shownComposer = findBar ?? (asking && replying ? null : composer);");
    expect(pane).toContain("<FindBar query={find} found={found} onChange={setFind} onStep={stepFind} onDone={closeFind} />");
    expect(pane).toMatch(/findQuery=\{find\}\s*findStep=\{findStep\}\s*onFindResult=\{setFound\}/);
  });
  it("opens from the top bar, ⋯, This pane and a selection, the key panel put away", () => {
    expect(pane).toMatch(/const openFind = useCallback\(\(text: string\) => \{\s*setFind\(text\);\s*setFound\(null\);\s*setKeyPanel\(false\);/);
    expect(pane).toContain('onSearch={() => (find === null ? openFind("") : closeFind())}');
    expect(pane).toContain('const menuFind = host && !closed ? () => openFind("") : undefined;');
    expect(pane).toContain("onFind={openFind}");
  });
});

describe("a pane whose computer is not paired (PaneNotPaired)", () => {
  it("says so in the page's middle with Add a computer (the Computers page's words), the switcher holding no tab", () => {
    expect(pane).toMatch(/This computer is not paired\.\s*<\/Text>\s*<Button\s*\/\/[^\n]*\n\s*label="Add a computer"\s*variant="primary"\s*size="small"/);
    expect(pane).toContain('onPress={() => router.push("/scan")}');
    expect(pane).toContain('title="—"');
  });
});

describe("the view-only line (PaneViewOnly)", () => {
  it("sits in the command line's pill; the chips are in the top bar as for any pane", () => {
    expect(pane).toMatch(/viewOnly: \{\s*marginHorizontal: 12,\s*marginTop: 2,\s*paddingVertical: 12,\s*paddingHorizontal: 14,\s*borderRadius: 22,/);
    expect(pane).not.toContain("chipRow");
  });
});

describe("the selection bar (Stitch: top-bar-selection)", () => {
  const { SelectionBar } = load("ui/SelectionBar.tsx", uiDeps("ios")) as { SelectionBar: (p: object) => unknown };
  it("floats as one pill on the floating ground with a soft shadow; 32 pt keys, Copy on the accent", () => {
    const tree = render({ type: SelectionBar, props: { onCopy: vi.fn(), onInsert: vi.fn(), onFind: vi.fn(), onAll: vi.fn(), onCancel: vi.fn(), children: [] } }) as Node;
    expect(flat(tree.props.style)).toMatchObject({ position: "absolute", borderRadius: 999, padding: 4, gap: 4, backgroundColor: stubColors.menu });
    expect(flat(tree.props.style).borderWidth).toBeUndefined();
    const keys = findAll(tree, (n) => n.type === "Pressable");
    expect(flat(keys[0]!.props.style)).toMatchObject({ height: 32, paddingHorizontal: 10, borderRadius: 999, backgroundColor: stubColors.accent });
    expect(flat(findAll(keys[0]!, (n) => n.type === "Text")[0]!.props.style)).toMatchObject({ color: stubColors.onAccent, fontSize: 12 });
    expect(flat(keys[1]!.props.style)).toMatchObject({ height: 32, backgroundColor: stubColors.raised });
    expect(textOf(tree)).toBe("CopyInsertFindAll");
  });
});

describe("the command line's states", () => {
  it("what waits to send is a card over the completions (PaneOutbox): 44 pt rows, the amber cursor, ✕ to take it back", () => {
    expect(composer.indexOf("{waitingOut.length > 0 ? (")).toBeLessThan(composer.indexOf("{completions}"));
    expect(composer).toContain("outRow: { flexDirection: \"row\", alignItems: \"center\", gap: 12, minHeight: 44, paddingVertical: 8, paddingHorizontal: 14 },");
    expect(composer).toContain("outCursor: { width: 8, height: 15, borderRadius: 1, backgroundColor: colors.warning },");
  });
  it("a note between the chips and the line, 20 pt in: errors red, one line amber, sending dim with the line dimmed", () => {
    const at = (s: string) => composer.indexOf(s);
    expect(at("{completions ?? (chips ?")).toBeLessThan(at("{shownError ? <ErrorText style={styles.note}>"));
    expect(composer).toContain('<Note tone="amber" style={styles.note}>');
    expect(composer).toContain("{queued.walking ? <Note style={styles.note}>Sending to the computer…</Note> : null}");
    expect(composer).toContain("((waiting && !offlineBox) || queued.walking) && styles.waiting");
    expect(composer).toContain("note: { paddingHorizontal: 8 },");
  });
  it("connected but the pane not sent yet, the line waits too; only out of reach does a message queue (PaneTakingLonger, PaneOutbox)", () => {
    expect(pane).toContain("waiting={waitingForPane}");
    expect(composer).toContain("const offlineBox = waiting && !online && running !== null;");
  });
  it("a note or an error takes the completions' place: the chips stay over it (PaneMultiline, PaneErr*)", () => {
    expect(composer).toContain("const typing = suggesting(draft, focused) && !agent && note === null && shownError === null;");
  });
  it("a token stands out in the line (PaneAttachToken): mono in the accent on its tint", () => {
    expect(composer).toContain("value={tokenParts ? undefined : draft}");
    expect(composer).toContain("token: { fontFamily: mono, color: colors.accent, backgroundColor: colors.tints.accentBadge },");
  });
});

describe("the header on its side (PaneLandscape)", () => {
  const { PaneHeader } = load(
    "ui/TabBar.tsx",
    uiDeps("ios", {
      "react-native-gesture-handler": { Directions: {}, useFlingGesture: () => ({}), useCompetingGestures: () => ({}), GestureDetector: "GestureDetector" },
      "@/haptics": { tabEdge: () => {} },
      "@/paneView": { programMark: () => ({ logo: null }) },
      "@/topBar": { chipWords: () => [] },
      "./AgentLogo": { AgentLogo: "AgentLogo" },
      "./StatusMark": { WaitCursor: "WaitCursor" },
    }),
  ) as { PaneHeader: (p: object) => unknown };
  it("one 28 pt line, 54 pt in: the computer and the tab, then Search and ⋯, no Back and no switcher", () => {
    const tree = render({
      type: PaneHeader,
      props: { host: "MacBook Pro", hostDot: "success", conn: { live: true, label: "MacBook Pro", trying: false }, need: 0, onBack: vi.fn(), onHost: vi.fn(), onSearch: vi.fn(), searching: false, onMore: vi.fn(), moreExpanded: false, rowOne: true, pill: "PILL", chips: "CHIPS", compact: "vim export.rs", children: [] },
    }) as Node;
    expect(flat(tree.props.style)).toMatchObject({ height: 28, paddingHorizontal: 54 });
    expect(textOf(tree)).toBe("MacBook Pro · vim export.rs");
    expect(findAll(tree, (n) => n.type === "Pressable").map((n) => n.props.accessibilityLabel)).toEqual(["MacBook Pro, switch computer", "Find", "More"]);
    expect(pane).toContain('compact={compact ? (rowLoc ? tabTitle(rowLoc.tab) : "") : undefined}');
    // Find open: its glyph in the accent, as the round one of the upright bar
    const glass = (searching: boolean) => {
      const t = render({
        type: PaneHeader,
        props: { host: "MacBook Pro", hostDot: "success", conn: { live: true, label: "MacBook Pro", trying: false }, need: 0, onBack: vi.fn(), onHost: vi.fn(), onSearch: vi.fn(), searching, onMore: vi.fn(), moreExpanded: false, rowOne: true, pill: "PILL", chips: "CHIPS", compact: "vim export.rs", children: [] },
      }) as Node;
      return findAll(t, (n) => n.type === "Icon" && n.props.name === "search")[0]!.props.color;
    };
    expect([glass(false), glass(true)]).toEqual([stubColors.textMuted, stubColors.accent]);
  });
  it("keyboard up (PaneLandscapeKb): the line alone, no Search or ⋯; under the screen only the key row, 54 pt in", () => {
    const tree = render({
      type: PaneHeader,
      props: { host: "MacBook Pro", hostDot: "success", conn: { live: true, label: "MacBook Pro", trying: false }, need: 0, onBack: vi.fn(), onHost: vi.fn(), onSearch: vi.fn(), searching: false, onMore: vi.fn(), moreExpanded: false, rowOne: false, pill: null, chips: null, compact: "vim export.rs", compactBare: true, children: [] },
    }) as Node;
    expect(findAll(tree, (n) => n.type === "Pressable").map((n) => n.props.accessibilityLabel)).toEqual(["MacBook Pro, switch computer"]);
    expect(pane).toContain("compactBare={compact && keyboard}");
    expect(pane).toContain("keysOnly={compact}");
    // only while the screen holds the keyboard: a tap into the message box brings the box back
    expect(composer).toContain("const bareKeys = keysOnly && keyboardUp && !focused && !hardware;");
    expect(composer).toMatch(/\{bareKeys \|\| fieldHidden \? null : \(\s*<>\s*\{\/\* a flick down/);
    expect(composer).toContain("keysBare: { marginTop: 4, marginBottom: -4, paddingHorizontal: 42 },");
  });

  it("keyboard down (PaneLandscape): the screen takes it all, 52 pt in; a tap the program refuses as a click brings the keyboard", () => {
    expect(composer).toContain("const screenOnly = keysOnly && !keyboardUp && !focused && !hardware && !panel;");
    expect(composer).toContain("style={[styles.wrap, screenOnly && styles.gone]}");
    expect(pane).toContain("compact && styles.sides]");
    expect(pane).toContain("sides: { paddingHorizontal: 44 },");
    expect(pane).toContain("tapKeys={compact}");
    const stream = src("ui/StreamTerminal.tsx");
    expect(stream).toContain('const action = (tapKeys || typing) && own === "click" ? "click-or-keyboard" : own;');
  });
});
