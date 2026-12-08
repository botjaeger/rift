import { readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import { stubColors, themeStub } from "./helpers/themeStub";
import { findAll, flat, load, render, textOf, uiDeps, type Node } from "./helpers/render";
import * as inView from "../src/ui/inView";

// The Settings and Sheets boards (batch 7 of the pixel plan): every sheet's height and pinned
// actions, Settings' rows and words, While the app is closed, Appearance's swatch grid, What's
// new. Run as the app's own modules where they render bare; the rest by their source. Pixels
// stay device checks (the iOS 27 sim and Android API 35).

const src = (p: string) => readFileSync(new URL(`../src/${p}`, import.meta.url), "utf8");
const style = (n: Node | undefined) => flat(n?.props.style);
// ui/sheet.ts imports react-native: run it with the stubs
const { SHEET_HEIGHTS, SHEET_TOP_ROOM, sheetHeight, sheetUnder } = load("ui/sheet.ts", uiDeps("ios")) as {
  SHEET_HEIGHTS: Record<string, number>;
  SHEET_TOP_ROOM: number;
  sheetHeight: (board: string, height: number, top: number, under?: number) => number;
  sheetUnder: (os: string, bottom: number) => number;
};

describe("sheet heights: the boards', to the screen's end", () => {
  it("each board sheet has its board's height on the 402 × 874 phone", () => {
    expect(SHEET_HEIGHTS).toEqual({ attach: 400, folder: 700, block: 640, new: 640, confirm: 330, whatsNew: 640, connection: 700, localPage: 560, localPageBlocked: 260, allTabs: 790, computers: 560, thisPane: 788 });
    // up to the room under the status bar (874 − 62 − 24 = 788): All tabs' 790 (an 844 pt board's) stops there
    for (const board of Object.keys(SHEET_HEIGHTS)) expect(sheetHeight(board, 874, 62), board).toBe(Math.min(SHEET_HEIGHTS[board]!, 874 - 62 - SHEET_TOP_ROOM));
    expect(sheetHeight("allTabs", 874, 62)).toBe(788);
  });
  it("a short screen keeps the sheet clear of the status bar", () => {
    // an iPhone SE: 667 tall, 20 pt status bar
    expect(sheetHeight("block", 667, 20)).toBe(667 - 20 - SHEET_TOP_ROOM);
    // a short sheet keeps its board's height
    expect(sheetHeight("confirm", 667, 20)).toBe(330);
    expect(sheetHeight("block", 100, 80)).toBe(0);
  });
  it("on iOS the content leaves the room the system adds under it (the home indicator's inset)", () => {
    expect(sheetUnder("ios", 34)).toBe(34);
    expect(sheetUnder("android", 48)).toBe(0);
    expect(sheetHeight("connection", 874, 62, sheetUnder("ios", 34))).toBe(700 - 34);
  });
  it("every board sheet sizes to its content and draws no system grabber", () => {
    const layout = src("app/_layout.tsx");
    for (const name of ["new", "new-tab", "new-pane", "attach", "whats-new", "block", "connection", "confirm"]) {
      const at = layout.indexOf(`name="${name}"`);
      const options = layout.slice(at, layout.indexOf("/>", at));
      expect(options, name).toContain('sheetAllowedDetents: "fitToContents"');
      expect(options, name).toContain("sheetGrabberVisible: false");
    }
    // every chip menu fits what it holds (Changes and Change branch too: three rows were a
    // short list in a sheet three quarters of the screen tall)
    const chips = layout.slice(layout.indexOf('name="chips"'), layout.indexOf('name="pane-chips"'));
    expect(chips).toContain('sheetAllowedDetents: "fitToContents"');
    expect(chips).not.toContain("[0.75, 1]");
  });
  it("every board sheet is a SheetFrame of its board", () => {
    const boards: Record<string, string> = {
      "app/attach.tsx": "attach",
      "ui/NewSheet.tsx": "new",
      "app/block.tsx": "block",
      "app/confirm.tsx": "confirm",
      "app/whats-new.tsx": "whatsNew",
      "app/chips.tsx": "folder",
      "ui/ConnectionSheet.tsx": "connection",
    };
    for (const [file, board] of Object.entries(boards)) expect(src(file), file).toContain(`board="${board}"`);
  });
  it("Open a local page: 560 with its port, 260 with only what blocks it (LocalPageOffline, ViewOnly, OldRift)", () => {
    expect(src("app/local-page.tsx")).toContain('board={footer === null ? "localPageBlocked" : "localPage"}');
  });
});

describe("SheetFrame: the header, the content scrolling, the actions pinned to the foot", () => {
  const frame = (platform: "ios" | "android", footer: unknown) => {
    const deps = uiDeps(platform, {
      "expo-router": { useRouter: () => ({ back: vi.fn(), replace: vi.fn(), canGoBack: () => true }) },
      "@/runtime": { useLock: () => ({ locked: false, covered: false }) },
    });
    const { SheetFrame } = load("ui/SheetFrame.tsx", deps) as { SheetFrame: (p: object) => unknown };
    return render({ type: SheetFrame, props: { board: "block", title: "npm test", onClose: vi.fn(), footer, children: [{ type: "Text", props: { children: ["body"] } }] } }) as Node;
  };
  const parts = (root: Node) => (root.props.children as unknown[]).flat().filter(Boolean) as Node[];

  it("is never flattened and has a height of its own, not a growing root (zero-height sheet on iOS 27)", () => {
    const root = frame("ios", { type: "Button", props: { label: "Run again", children: [] } });
    expect(root.props.collapsable).toBe(false);
    // the render helper's insets: 47 over, 34 under
    expect(style(root)).toMatchObject({ height: 640 - 34, backgroundColor: stubColors.sheet });
    expect(style(root).flex).toBeUndefined();
    expect(style(root).flexGrow).toBeUndefined();
  });
  it("header, scrolling content, then the foot with the actions", () => {
    const root = frame("ios", { type: "Button", props: { label: "Run again", children: [] } });
    const [head, body, foot] = parts(root);
    expect(findAll(head, (n) => n.props.accessibilityRole === "header").map(textOf)).toEqual(["npm test"]);
    expect(body!.type).toBe("ScrollView");
    expect(style(body)).toMatchObject({ flex: 1 });
    expect(findAll(foot, (n) => n.type === "Button" && n.props.label === "Run again")).toHaveLength(1);
    // the board's `foot`: a hairline over it, 10 pt to the actions, 16 in; iOS: the system's 34 pt
    // under the content is the board's 34
    expect(style(foot)).toMatchObject({ paddingTop: 10, paddingHorizontal: 16, paddingBottom: 0, borderTopWidth: 1, borderTopColor: stubColors.soft });
  });
  it("Android: the foot is 34 pt over the navigation bar", () => {
    const [, , foot] = parts(frame("android", { type: "Button", props: { label: "Done", children: [] } }));
    expect(style(foot)).toMatchObject({ paddingBottom: 34 + 34 });
  });
  it("no actions: no foot", () => {
    expect(parts(frame("ios", null))).toHaveLength(2);
  });
  it("Run this?, Block, What's new and Connection pin their actions; the New sheet its confirmation", () => {
    for (const f of ["app/block.tsx", "app/confirm.tsx", "app/whats-new.tsx", "ui/ConnectionSheet.tsx"]) expect(src(f), f).toMatch(/footer=\{/);
    expect(src("ui/NewSheet.tsx")).toContain("footer = <ConfirmProgramButtons");
    expect(src("ui/NewSheet.tsx")).toContain("footer={footer}");
    // equal halves 8 apart; a column keeps each button's height (no flex: 1 in it)
    expect(src("ui/SheetFrame.tsx")).toContain('buttons: { flexDirection: "row", gap: 8 }');
    expect(src("ui/SheetFrame.tsx")).toContain('column: { flexDirection: "column", gap: 8 }');
    expect(src("app/confirm.tsx").match(/style=\{styles\.flex\}/g)).toHaveLength(2);
    expect(src("app/block.tsx").match(/style=\{styles\.flex\}/g)).toHaveLength(3);
  });
});

describe("the sheets' contents", () => {
  it("New: Other… opens Change folder for the pane the new one starts from", () => {
    expect(src("ui/NewSheet.tsx")).toContain('router.push({ pathname: "/chips", params: { key, pane: String(startPane), menu: "dirs" } })');
  });
  it("New: no explaining footnote (0.8.0 extra)", () => {
    expect(src("ui/NewSheet.tsx")).not.toContain("The new tab opens beside this one");
    expect(src("ui/NewSheet.tsx")).not.toContain("The new pane starts in");
  });
  it("Run this?: no branch in the where line; the identity's blue › leads the command (not a green ❯)", () => {
    const c = src("app/confirm.tsx");
    expect(c).toContain("const where = loc ? `In ${place} on ${hostName}.` : \"This pane has closed.\";");
    expect(c).toContain("<Text style={{ color: colors.accent }}>› </Text>");
    expect(c).not.toContain("❯");
    expect(src("ui/NewSheet.tsx")).toContain("<Text style={{ color: colors.accent }}>› </Text>");
    expect(c).toContain("padding: 12,");
  });
  it("Block (the BlockSheet board): the command as a mono title, grey subtitle with the duration (the folder on its own line), a mono caption, 150 pt of output growing into the sheet when longer", () => {
    const b = src("app/block.tsx");
    expect(b).toContain('titleMono={!!block && command !== ""}');
    expect(b).not.toContain("subtitleColor");
    expect(b).toContain("outTitle: { flex: 1, fontFamily: mono, color: colors.textMuted, fontSize: 11");
    // a block that is gone says so in the body, not as a subtitle
    expect(b).toContain(">This block is gone.</Text>");
    expect(b).toContain("spacedDuration(block!.duration_ms)");
    // the subtitle no longer repeats the folder, cut at its end
    expect(b).not.toMatch(/spacedDuration\(block!\.duration_ms\),\s+place\[0\]/);
    expect(b).toContain('textTransform: "uppercase"');
    expect(b).toContain("outBox: { height: 172,");
    expect(b).toContain("outGrow: { height: undefined, flexGrow: 1, flexBasis: 0, minHeight: 172 }");
    expect(b).toContain("size={12} lineHeight={18}");
    expect(b).toContain("SelectableText text={`$ ${command");
  });
  it("Change folder (the ChangeFolder board): 52 pt rows with the kit's 30 pt tile, the name in mono, a ›; the field and its line 8 apart", () => {
    const c = src("app/chips.tsx");
    expect(c).toMatch(/<MenuRow\s+key=\{d\}/);
    expect(c).toContain('leading={<RowIcon name={d === ".." ? "chevronUp" : "folder"} />}');
    expect(c).toContain('row: { minHeight: 52, flexDirection: "row", alignItems: "center", gap: 12, paddingVertical: 8, paddingHorizontal: 14 }');
    expect(c).toContain("fieldGroup: { gap: 8, paddingBottom: 8 }");
  });
});

// What's new: test/start-boards.test.ts

describe("Settings (the Settings board)", () => {
  const s = src("app/settings.tsx");
  it("words: App lock's Face ID, no detail under Commands I ran from here, no Notifications footer", () => {
    expect(s).toContain("<SwitchRow label=\"App lock\" detail={bio}");
    expect(s).not.toContain("When a command you ran from this phone finishes");
    expect(s).not.toContain("Nothing notifies for the pane on screen");
    expect(s).toContain('detail="Shows the command first. ⌃C always sends at once."');
    expect(s).toContain('detail="Off: wide output scrolls sideways"');
    // the key row always shows (the UxKeys board): no "Keys under the command line" switch
    expect(s).not.toContain('label="Keys under the command line"');
    expect(s).toContain('<NavRow label="What’s new"');
    // "+ Pair a computer" in the accent, no tile, spoken without the plus
    expect(s).toMatch(/label="\+ Pair a computer"\s+accessibilityLabel="Pair a computer"\s+accent\s+chevron=\{false\}/);
  });
  it("Other commands is a row with its value; the choices open under it, the › gone while open", () => {
    expect(s).toContain("<OtherCommands value={st.notifyPolicy}");
    expect(s).not.toContain("<Segmented");
    expect(s).toMatch(/label="Other commands"\s+value=\{POLICIES\.find/);
    // both expanding rows (SettingsNotifyPolicy, SettingsNotifyDuration)
    expect(s.match(/expanded=\{open\}\s+\/\/[^\n]*\n\s+chevron=\{!open\}/g)).toHaveLength(2);
  });
  it("Keys: the keys as the row's value in mono (the SettingsLower board)", () => {
    expect(s).toMatch(/label="Keys"\s+monoValue\s+value=\{st\.keySets\.shell/);
  });
  it("Name: JetBrains Mono 14 hugging the name, and a ›; renaming: a 190 × 38 field, no line under the label", () => {
    expect(s).toContain("fontFamily: mono,\n    minHeight: 44,\n    paddingVertical: 0,\n    paddingHorizontal: 0,\n    color: colors.textSoft,\n    fontSize: 14,\n    textAlign: \"right\"");
    expect(s).toContain("width: Math.min(NAME_MAX, Math.ceil(width) + 4)");
    expect(s).toContain("const NAME_FIELD = { width: 190, height: 38 };");
    expect(s).toContain("style={editing ? [styles.nameField, NAME_FIELD] :");
    expect(s).toContain("{editing ? null : <Text style={styles.detail}>Computers show it in toasts and logs</Text>}");
    expect(s).toMatch(/<Icon name="forward" size=\{CHEVRON\}/);
  });
  it("Confirm with Face ID stays, dimmed, without biometrics (the SettingsNoBiometrics board)", () => {
    const confirm = s.slice(s.indexOf("function ConfirmWithLock"), s.indexOf("function About"));
    expect(confirm).not.toContain("return null");
    expect(confirm).toContain('"Needs App lock and Ask before running"');
    expect(confirm).toContain("disabled={!runReady}");
  });
  it("Updates: Restart now is the primary button; none while downloading; a failed check in the red", () => {
    const about = s.slice(s.indexOf("function About"), s.indexOf("export default"));
    expect(about).toMatch(/label="Restart now"\s+variant="primary"/);
    expect(about).toContain(': check.state === "downloaded" ? null : (');
    expect(about).toContain("line.failed && styles.failed");
    expect(s).toContain("failed: { color: colors.error },");
  });
  it("While the app is closed: the caption over the card", () => {
    expect(src("app/settings-ntfy.tsx")).toContain('<Group title="Alerts through ntfy" footer={footer}>');
  });
  it("What’s new page (the WhatsNewPage board): the board's title, every release named, 12 pt over and 20 pt in", () => {
    const page = src("app/changelog.tsx");
    expect(page).toContain('title="What’s new"');
    expect(page).toContain("<ReleaseList releases={releases} named />");
    expect(page).toContain("content: { paddingHorizontal: 20, paddingTop: 12,");
  });
  it("the save error: the red note 8 pt under the header and 20 pt in (the SettingsSaveError board)", () => {
    const e = src("ui/SaveError.tsx");
    expect(e).toContain("<ErrorText style={styles.error}>{error}</ErrorText>");
    expect(e).toContain("error: { paddingTop: 8, paddingHorizontal: 20 },");
  });
});

describe("Appearance (the Appearance boards)", () => {
  const set = vi.fn();
  const page = (appearance: Record<string, string>) => {
    const deps = uiDeps("ios", {
      "@/appearance": { computerDetail: () => "studio-mac uses Dracula now" },
      "@/runtime": { fleet: { updateSettings: set }, useApp: () => ({ settings: { appearance }, hosts: [], lastView: null, lastTheme: null }) },
      "@/themes.data": { BUILTIN_THEMES: Array.from({ length: 13 }, (_, i) => ({ name: `Theme ${i}`, dark: true })) },
      "@/ui/Rows": { CardBox: "CardBox", ChoiceRow: "ChoiceRow", Group: "Group", SettingsPage: "SettingsPage" },
      "@/ui/SaveError": { SaveError: "SaveError" },
      "@/ui/inView": inView,
      "@/ui/theme": themeStub,
    });
    const { default: Appearance } = load("app/appearance.tsx", deps) as { default: () => unknown };
    return render({ type: Appearance, props: { children: [] } });
  };
  const tree = page({ mode: "computer" });

  it("the board's words; the settings rows' height and no › on Choose a theme (AppearanceChoose draws none)", () => {
    const rows = findAll(tree, (n) => n.type === "ChoiceRow");
    expect(rows.map((r) => [r.props.label, r.props.detail])).toEqual([
      ["Same as the computer", "studio-mac uses Dracula now"],
      ["Match this phone", "Light Default by day, Dark Default at night"],
      ["Choose a theme", "The same 13 themes as the terminal"],
    ]);
    for (const r of rows) {
      expect(r.props.trailing).toBeUndefined();
      expect(r.props.minHeight).toBeUndefined();
    }
    expect(textOf(tree)).not.toContain("stays on this phone");
    expect(textOf(tree)).toContain("With several computers paired, a pane uses its own computer’s theme");
  });
  it("no swatches until Choose a theme is chosen (the Appearance board)", () => {
    expect(findAll(tree, (n) => n.props.accessibilityRole === "radio")).toHaveLength(0);
  });
  it("chosen: a five-column grid of 52 pt swatches with their names, each a choice (the AppearanceChoose board)", () => {
    const grid = page({ mode: "theme", theme: "Theme 8" });
    const swatches = findAll(grid, (n) => n.props.accessibilityRole === "radio");
    expect(swatches).toHaveLength(13);
    for (const s of swatches) expect(style(s).width).toBe("20%");
    const square = (s: Node) => (s.props.children as Node[])[0]!;
    expect(style(square(swatches[0]!))).toMatchObject({ width: 52, height: 52, borderRadius: 12, borderWidth: 1, padding: 6, alignItems: "flex-end", justifyContent: "flex-end" });
    // the chosen one ringed (2 pt) and its name bright
    expect(style(square(swatches[8]!))).toMatchObject({ borderWidth: 2, borderColor: stubColors.accent });
    expect(swatches[8]!.props.accessibilityState).toEqual({ checked: true });
    expect(textOf(swatches[4])).toBe("Theme 4");
    (swatches[4]!.props.onPress as () => void)();
    expect(set).toHaveBeenCalledWith({ appearance: { mode: "theme", theme: "Theme 4" } });
  });
  it("a choice leads with the radio's mark (the boards' `radio`): the accent filled with a check", () => {
    expect(src("ui/Rows.tsx")).toContain("radioOn: { backgroundColor: colors.accent },");
    expect(src("ui/Rows.tsx")).toContain('{on ? <Icon name="check" size={12} color={colors.onAccent} /> : null}');
  });
});
