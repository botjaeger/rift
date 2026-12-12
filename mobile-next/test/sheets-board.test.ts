import { readFileSync } from "node:fs";
import { BUILTIN_THEMES } from "../src/themes.data";
import { contrast, paletteFrom, type Palette } from "../src/ui/palette";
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
    expect(SHEET_HEIGHTS).toEqual({ attach: 400, folder: 700, new: 640, confirm: 330, whatsNew: 640, localPage: 560, localPageBlocked: 260, allTabs: 790, thisPane: 788, keyRow: 452 });
    // up to the room under the status bar (874 − 62 − 24 = 788): All tabs' 790 (an 844 pt board's) stops there
    for (const board of Object.keys(SHEET_HEIGHTS)) expect(sheetHeight(board, 874, 62), board).toBe(Math.min(SHEET_HEIGHTS[board]!, 874 - 62 - SHEET_TOP_ROOM));
    expect(sheetHeight("allTabs", 874, 62)).toBe(788);
  });
  it("a short screen keeps the sheet clear of the status bar", () => {
    // an iPhone SE: 667 tall, 20 pt status bar
    expect(sheetHeight("new", 667, 20)).toBe(667 - 20 - SHEET_TOP_ROOM);
    // a short sheet keeps its board's height
    expect(sheetHeight("confirm", 667, 20)).toBe(330);
    expect(sheetHeight("new", 100, 80)).toBe(0);
  });
  it("on iOS the content leaves the room the system adds under it (the home indicator's inset)", () => {
    expect(sheetUnder("ios", 34)).toBe(34);
    expect(sheetUnder("android", 48)).toBe(0);
    expect(sheetHeight("folder", 874, 62, sheetUnder("ios", 34))).toBe(700 - 34);
  });
  it("every board sheet sizes to its content and draws no system grabber", () => {
    const layout = src("app/_layout.tsx");
    for (const name of ["new", "new-tab", "new-pane", "attach", "whats-new", "confirm"]) {
      const at = layout.indexOf(`name="${name}"`);
      const options = layout.slice(at, layout.indexOf("/>", at));
      expect(options, name).toContain('sheetAllowedDetents: "fitToContents"');
      expect(options, name).toContain("sheetGrabberVisible: false");
    }
    // every chip menu fits what it holds (Changes and Switch branch too: three rows were a
    // short list in a sheet three quarters of the screen tall)
    const chips = layout.slice(layout.indexOf('name="chips"'), layout.indexOf('name="pane-chips"'));
    expect(chips).toContain('sheetAllowedDetents: "fitToContents"');
    expect(chips).not.toContain("[0.75, 1]");
  });
  it("every board sheet is a SheetFrame of its board", () => {
    const boards: Record<string, string> = {
      "app/attach.tsx": "attach",
      "ui/NewSheet.tsx": "new",
      "app/confirm.tsx": "confirm",
      "app/whats-new.tsx": "whatsNew",
      "app/chips.tsx": "folder",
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
    return render({ type: SheetFrame, props: { board: "new", title: "New", onClose: vi.fn(), footer, children: [{ type: "Text", props: { children: ["body"] } }] } }) as Node;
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
    expect(findAll(head, (n) => n.props.accessibilityRole === "header").map(textOf)).toEqual(["New"]);
    expect(body!.type).toBe("ScrollView");
    expect(style(body)).toMatchObject({ flex: 1 });
    expect(findAll(foot, (n) => n.type === "Button" && n.props.label === "Run again")).toHaveLength(1);
    // the board's `foot`: a hairline over it, 10 pt to the actions, 16 in; iOS: the system's 34 pt
    // under the content is the board's 34
    expect(style(foot)).toMatchObject({ paddingTop: 10, paddingHorizontal: 16, paddingBottom: 0 });
    // the Stitch renders (Run this?): no hairline over the actions
    expect(style(foot).borderTopWidth).toBeUndefined();
  });
  it("Android: the foot is 34 pt over the navigation bar", () => {
    const [, , foot] = parts(frame("android", { type: "Button", props: { label: "Done", children: [] } }));
    expect(style(foot)).toMatchObject({ paddingBottom: 34 + 34 });
  });
  it("no actions: no foot", () => {
    expect(parts(frame("ios", null))).toHaveLength(2);
  });
  it("Run this? pins its actions, Connection its one primary (R4); What's new has none (its header's Done); the New sheet its confirmation", () => {
    for (const f of ["app/confirm.tsx", "ui/ConnectionPage.tsx"]) expect(src(f), f).toMatch(/footer=\{/);
    expect(src("app/whats-new.tsx")).not.toMatch(/footer=\{/);
    expect(src("ui/NewSheet.tsx")).toContain("footer = <ConfirmProgramButtons");
    expect(src("ui/NewSheet.tsx")).toContain("footer={footer}");
    // equal halves 8 apart; a column keeps each button's height (no flex: 1 in it)
    expect(src("ui/SheetFrame.tsx")).toContain('buttons: { flexDirection: "row", gap: 8 }');
    expect(src("ui/SheetFrame.tsx")).toContain('column: { flexDirection: "column", gap: 8 }');
    // Run this? (R3): Run over Cancel, each full width
    expect(src("app/confirm.tsx")).toContain("<SheetButtons column>");
    expect(src("app/confirm.tsx")).not.toContain("styles.flex");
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
  it("Change folder (Stitch top-bar-change-folder): 52 pt rows apart, a folder icon, the name in mono, a ›; the path and its line 8 apart", () => {
    const c = src("app/chips.tsx");
    expect(c).toMatch(/<MenuRow\s+key=\{d\}/);
    expect(c).toContain('leading={<RowGlyph name={up ? "chevronUp" : "folder"} />}');
    expect(c).toContain('row: { minHeight: 52, flexDirection: "row", alignItems: "center", gap: 12, paddingVertical: 8, paddingHorizontal: 14 }');
    expect(c).toContain("fieldGroup: { gap: 8, paddingBottom: 8 }");
  });
});

// What's new: test/start-boards.test.ts

describe("Settings (the Settings board)", () => {
  const s = src("app/settings.tsx");
  it("words: App lock's Face ID, no detail under Commands I ran from here, no Notifications footer", () => {
    expect(s).toContain("<SwitchRow first label=\"App lock\" detail={bio}");
    expect(s).not.toContain("When a command you ran from this phone finishes");
    expect(s).not.toContain("Nothing notifies for the pane on screen");
    expect(s).toContain('detail="Shows the command first. ⌃C always sends at once."');
    // no Wrap long lines: every pane is the terminal (it went with the block cards)
    expect(s).not.toContain('label="Wrap long lines"');
    // the key row always shows (the UxKeys board): no "Keys under the command line" switch
    expect(s).not.toContain('label="Keys under the command line"');
    expect(s).toContain('<NavRow first label="What’s new"');
    // the Computers page's action in its words, a + before it, no › (Stitch top-bar-settings)
    expect(s).toMatch(/label="Add a computer"\s+leading=\{<RowGlyph name="add" tint=\{colors\.textBright\} \/>\}\s+chevron=\{false\}/);
    expect(s).not.toContain("Pair a computer\"");
  });
  it("is the Stitch top-bar-settings page: sentence-case groups of flat row cards, in its order", () => {
    const page = s.slice(s.indexOf("export default function SettingsScreen"));
    const groups = [...page.matchAll(/<PageGroup title="([^"]+)"|<About /g)].map((m) => m[1] ?? "About");
    expect(groups).toEqual(["Computers", "This phone", "Notifications", "Running commands", "Panes", "About"]);
    expect(s).toContain('<PageGroup title="About">');
    expect(s).not.toMatch(/<Group\b|<CardBox\b/);
    // This phone: Text size (the zoom, kept), Haptics; Panes: the key row with the keyboard closed
    expect(s).toContain("<TextSize />");
    expect(s).toMatch(/label="Haptics"[\s\S]{0,120}value=\{st\.haptics\}/);
    expect(s).toMatch(/label="Key row with the keyboard closed"[\s\S]{0,120}value=\{st\.keyRowClosed\}/);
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
  it("Name: the Computer page's Name row (the render): Geist 500 15 bright hugging the name, and a pencil; renaming: a 190 × 38 field, no line under the label", () => {
    expect(s).toContain("fontFamily: ui(500),\n    minHeight: 44,\n    paddingVertical: 0,\n    paddingHorizontal: 0,\n    color: colors.textBright,\n    fontSize: 15,\n    textAlign: \"right\"");
    expect(s).toContain("width: Math.min(NAME_MAX, Math.ceil(width) + 4)");
    expect(s).toContain("const NAME_FIELD = { width: 190, height: 38 };");
    expect(s).toContain("style={editing ? [styles.nameField, NAME_FIELD] :");
    expect(s).toContain("{editing ? null : <Text style={styles.detail}>Computers show it in toasts and logs</Text>}");
    expect(s).toContain('<Icon name="edit" size={14} color={colors.textMuted} />');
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
    expect(src("app/settings-ntfy.tsx")).toContain('<PageGroup title="ntfy push" footer={footer}>');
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

describe("Appearance (R1, the Stitch Appearance render): the four themes, More themes, the two switches", () => {
  const set = vi.fn();
  const page = (appearance: Record<string, string>, theme: Record<string, unknown> = themeStub) => {
    const deps = uiDeps("ios", {
      "@/ui/palette": { contrast },
      "@/appearance": { computerDetail: () => "studio-mac uses Dracula now" },
      "@/runtime": { fleet: { updateSettings: set }, useApp: () => ({ settings: { appearance }, hosts: [], lastView: null, lastTheme: null }) },
      "@/themes.data": { BUILTIN_THEMES },
      "@/ui/Rows": { NavRow: "NavRow", PageGroup: "PageGroup", RowCard: "RowCard", SettingsPage: "SettingsPage", SwitchRow: "SwitchRow" },
      "@/ui/SaveError": { SaveError: "SaveError" },
      "@/ui/inView": inView,
      "@/ui/theme": theme,
    });
    const { default: Appearance } = load("app/appearance.tsx", deps) as { default: () => unknown };
    return render({ type: Appearance, props: { children: [] } });
  };
  const tree = page({ mode: "computer" });
  const radios = (t: unknown) => findAll(t, (n) => n.props.accessibilityRole === "radio");

  it("a preview the colour of its card keeps an edge (Light Default's white on Paper's card), the others none", () => {
    const of = (name: string) => paletteFrom(BUILTIN_THEMES.find((t) => t.name === name)!);
    const edged = (t: unknown) =>
      radios(t).map((r) => [r.props.accessibilityLabel, (r.props.children as Node[]).filter(Boolean).some((c) => style(c).borderWidth === 1)]);
    const onPaper = page({ mode: "theme", theme: "Paper" }, { ...themeStub, useColors: () => of("Paper"), makeStyles: (f: (c: Palette) => object) => () => f(of("Paper")), paletteOf: paletteFrom });
    expect(edged(onPaper)).toEqual([["Dark Default", false], ["Light Default", true], ["Graphite", false], ["Paper", false]]);
  });

  it("R10: the grid shows Dark Default, Light Default, Graphite and Paper only, two to a row", () => {
    expect(radios(tree).map((r) => r.props.accessibilityLabel)).toEqual(["Dark Default", "Light Default", "Graphite", "Paper"]);
    const cell = findAll(tree, (n) => n.type === "View" && findAll(n, (m) => m === radios(tree)[0]).length > 0 && style(n).width === "50%");
    expect(cell).toHaveLength(1);
  });
  it("More themes holds the rest of the terminal's, open by itself when one of them is chosen", () => {
    const more = findAll(tree, (n) => n.type === "NavRow")[0]!;
    expect(more.props).toMatchObject({ label: "More themes", value: String(BUILTIN_THEMES.length - 4), expanded: false });
    const other = BUILTIN_THEMES.map((t) => t.name).find((n) => !["Dark Default", "Light Default", "Graphite", "Paper"].includes(n))!;
    const open = page({ mode: "theme", theme: other });
    expect(radios(open)).toHaveLength(BUILTIN_THEMES.length);
    expect(findAll(open, (n) => n.type === "NavRow")[0]!.props.label).toBe("Fewer themes");
  });
  it("a chosen theme ringed in the accent; a tap chooses one", () => {
    const grid = page({ mode: "theme", theme: "Graphite" });
    const chosen = radios(grid).find((r) => r.props.accessibilityLabel === "Graphite")!;
    expect(chosen.props.accessibilityState).toEqual({ checked: true });
    const ring = flat(typeof chosen.props.style === "function" ? (chosen.props.style as (s: object) => unknown)({ pressed: false }) : chosen.props.style);
    expect(ring).toMatchObject({ borderWidth: 2, borderColor: stubColors.accent });
    (radios(grid)[3]!.props.onPress as () => void)();
    expect(set).toHaveBeenCalledWith({ appearance: { mode: "theme", theme: "Paper" } });
  });
  it("R9: Follow the computer's theme and Match this phone are switches; off goes back to the theme shown", () => {
    const sw = findAll(tree, (n) => n.type === "SwitchRow");
    expect(sw.map((r) => [r.props.label, r.props.value])).toEqual([
      ["Follow the computer’s theme", true],
      ["Match this phone", false],
    ]);
    expect(sw[0]!.props.detail).toBe("studio-mac uses Dracula now");
    (sw[1]!.props.onChange as (on: boolean) => void)(true);
    expect(set).toHaveBeenCalledWith({ appearance: { mode: "phone" } });
    (sw[0]!.props.onChange as (on: boolean) => void)(false);
    expect(set).toHaveBeenLastCalledWith({ appearance: { mode: "theme", theme: "Dark Default" } });
    expect(String(findAll(tree, (n) => n.type === "PageGroup")[0]!.props.footer)).toContain("With several computers paired, a pane uses its own computer’s theme");
  });
  it("a choice leads with the radio's mark (the boards' `radio`): the accent filled with a check", () => {
    expect(src("ui/Rows.tsx")).toContain("radioOn: { backgroundColor: colors.accent },");
    expect(src("ui/Rows.tsx")).toContain('{on ? <Icon name="check" size={12} color={colors.onAccent} /> : null}');
  });
});
