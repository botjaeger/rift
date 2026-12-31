import { readFileSync } from "node:fs";
import * as phoneThemes from "../src/themes.phone";
import { paletteFrom } from "../src/ui/palette";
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
    expect(SHEET_HEIGHTS).toEqual({ folder: 700, new: 640, confirm: 330, whatsNew: 640, localPage: 560, localPageBlocked: 260, allTabs: 790, thisPane: 788, computers: 788 });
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
  it("every board sheet sizes to its content and shows the system's grabber", () => {
    const layout = src("app/_layout.tsx");
    for (const name of ["new", "new-tab", "new-pane", "whats-new", "confirm", "switch-computer"]) {
      const at = layout.indexOf(`name="${name}"`);
      const options = layout.slice(at, layout.indexOf("/>", at));
      expect(options, name).toContain('sheetAllowedDetents: "fitToContents"');
      expect(options, name).toContain("sheetGrabberVisible: true");
    }
    // every chip menu fits what it holds (Changes and Switch branch too: three rows were a
    // short list in a sheet three quarters of the screen tall)
    const chips = layout.slice(layout.indexOf('name="chips"'), layout.indexOf('name="pane-chips"'));
    expect(chips).toContain('sheetAllowedDetents: "fitToContents"');
    expect(chips).not.toContain("[0.75, 1]");
  });
  it("every board sheet is a SheetFrame of its board", () => {
    const boards: Record<string, string> = {
      "ui/NewSheet.tsx": "new",
      "app/confirm.tsx": "confirm",
      "app/whats-new.tsx": "whatsNew",
      "app/switch-computer.tsx": "computers",
      "ui/ChipSheet.tsx": "folder",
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
    const root = frame("ios", { type: "Button", props: { label: "Run Again", children: [] } });
    expect(root.props.collapsable).toBe(false);
    // the render helper's insets: 47 over, 34 under
    expect(style(root)).toMatchObject({ height: 640 - 34, backgroundColor: stubColors.sheet });
    expect(style(root).flex).toBeUndefined();
    expect(style(root).flexGrow).toBeUndefined();
  });
  it("header, scrolling content, then the foot with the actions", () => {
    const root = frame("ios", { type: "Button", props: { label: "Run Again", children: [] } });
    const [head, body, foot] = parts(root);
    expect(findAll(head, (n) => n.props.accessibilityRole === "header").map(textOf)).toEqual(["New"]);
    expect(body!.type).toBe("ScrollView");
    expect(style(body)).toMatchObject({ flex: 1 });
    expect(findAll(foot, (n) => n.type === "Button" && n.props.label === "Run Again")).toHaveLength(1);
    // 12 pt to the actions, 20 in; iOS: the system's 34 pt under the content is more than the 28
    expect(style(foot)).toMatchObject({ paddingTop: 12, paddingHorizontal: 20, paddingBottom: 0 });
    // the Stitch renders (Run this?): no hairline over the actions
    expect(style(foot).borderTopWidth).toBeUndefined();
  });
  it("Android: the foot is 28 pt over the navigation bar", () => {
    const [, , foot] = parts(frame("android", { type: "Button", props: { label: "Done", children: [] } }));
    expect(style(foot)).toMatchObject({ paddingBottom: 28 + 34 });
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
    expect(c).toContain("padding: 12 }");
  });
  it("Folder: 52 pt rows from edge to edge, the name, its parent beside `..`, the pane's own with the check", () => {
    const c = src("ui/ChipSheet.tsx");
    expect(c).toMatch(/<MenuRow\s+key=\{d\}/);
    expect(c).toContain("selected={here}");
    expect(c).toContain('beside={up && isAbsolute(cwd) ? tildePath(parentPath(cwd), userHome) : undefined}');
    expect(c).toContain('row: { minHeight: 52, flexDirection: "row", alignItems: "center", gap: 12, paddingVertical: 8, paddingHorizontal: 20 }');
  });
});

// What's new: test/start-boards.test.ts

// Settings, Notifications, About, Computers: test/settings-pages.test.ts

describe("Earlier versions and the save error", () => {
  it("every release named, 20 pt in", () => {
    const page = src("app/changelog.tsx");
    expect(page).toContain('title="What’s new"');
    expect(page).toContain("<ReleaseList releases={releases} named />");
    expect(page).toContain("content: { paddingHorizontal: 20,");
  });
  it("the save error: the red note 8 pt under the header and 20 pt in", () => {
    const e = src("ui/SaveError.tsx");
    expect(e).toContain("<ErrorText style={styles.error}>{error}</ErrorText>");
    expect(e).toContain("error: { paddingTop: 8, paddingHorizontal: 20 },");
  });
});

describe("Appearance: Match this phone and the computer, then every theme", () => {
  const set = vi.fn();
  const page = (appearance: Record<string, string>, hosts: object[] = [{ record: { key: "A", name: "studio-mac" }, conn: { status: "open" }, theme: { name: "Dracula" } }]) => {
    const deps = uiDeps("ios", {
      "@/runtime": { fleet: { updateSettings: set }, useApp: () => ({ settings: { appearance }, hosts, lastView: null, lastTheme: null }) },
      "@/themes.phone": phoneThemes,
      "@/ui/Icon": { Icon: "Icon" },
      "@/ui/Rows": { ChoiceRow: "ChoiceRow", PageGroup: "PageGroup", RowCard: "RowCard", SettingsPage: "SettingsPage" },
      "@/ui/SaveError": { SaveError: "SaveError" },
      "@/ui/inView": inView,
      "@/ui/theme": { ...themeStub, paletteOf: paletteFrom },
    });
    const { default: Appearance } = load("app/appearance.tsx", deps) as { default: () => unknown };
    return render({ type: Appearance, props: { children: [] } });
  };
  const tiles = (t: unknown) => findAll(t, (n) => n.type === "Pressable" && n.props.accessibilityRole === "radio");
  const rows = (t: unknown) => findAll(t, (n) => n.type === "ChoiceRow");

  it("every theme the app has, once, Dark and Light first, two to a row", () => {
    const tree = page({ mode: "phone" });
    const names = tiles(tree).map((r) => r.props.accessibilityLabel);
    expect(names.slice(0, 2)).toEqual([phoneThemes.PHONE_DARK.name, phoneThemes.PHONE_LIGHT.name]);
    expect([...names].sort()).toEqual(phoneThemes.APP_THEMES.map((t) => t.name).sort());
    expect(findAll(tree, (n) => style(n).width === "50%")).toHaveLength(names.length);
  });
  it("a tile is drawn in its own theme's colours", () => {
    const tree = page({ mode: "phone" });
    for (const [i, theme] of [phoneThemes.PHONE_DARK, phoneThemes.PHONE_LIGHT].entries()) {
      const p = paletteFrom(theme);
      expect(findAll(tiles(tree)[i], (n) => style(n).backgroundColor === p.bg && style(n).borderColor === p.hairline)).toHaveLength(1);
    }
  });
  it("one choice of them all: the chosen theme has the check, a tap wears another", () => {
    const tree = page({ mode: "theme", theme: "Graphite" });
    expect(tiles(tree).filter((r) => (r.props.accessibilityState as { checked: boolean }).checked).map((r) => r.props.accessibilityLabel)).toEqual(["Graphite"]);
    expect(findAll(tree, (n) => n.type === "Icon" && n.props.name === "check")).toHaveLength(1);
    expect(rows(tree).map((r) => r.props.selected)).toEqual([false, false]);
    (tiles(tree)[0]!.props.onPress as () => void)();
    expect(set).toHaveBeenLastCalledWith({ appearance: { mode: "theme", theme: phoneThemes.PHONE_DARK.name } });
  });
  it("Match this phone and Match the computer say what they give now, and save", () => {
    const tree = page({ mode: "computer" });
    expect(rows(tree).map((r) => [r.props.label, r.props.detail, r.props.selected])).toEqual([
      ["Match this phone", "Light by day, Dark at night", false],
      ["Match studio-mac", "Dracula now", true],
    ]);
    (rows(tree)[0]!.props.onSelect as () => void)();
    expect(set).toHaveBeenLastCalledWith({ appearance: { mode: "phone" } });
    (rows(tree)[1]!.props.onSelect as () => void)();
    expect(set).toHaveBeenLastCalledWith({ appearance: { mode: "computer" } });
  });
  it("with no computer, matching one needs one; with several, a pane uses its own computer's theme", () => {
    const none = rows(page({ mode: "phone" }, []))[1]!;
    expect(none.props).toMatchObject({ label: "Match computer", detail: "Needs a computer", disabled: true });
    const host = (key: string) => ({ record: { key, name: key }, conn: { status: "open" }, theme: null });
    const foot = (mode: string) => findAll(page({ mode }, [host("a"), host("b")]), (n) => n.type === "PageGroup")[0]!.props.footer;
    expect(foot("computer")).toBe("With several computers paired, a pane uses its own computer’s theme.");
    expect(foot("phone")).toBeUndefined();
  });
});
