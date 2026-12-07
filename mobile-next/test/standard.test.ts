import { readFileSync, readdirSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import { paneSummary, type RowContext } from "../src/now";
import type { Pane } from "../src/protocol/types";
import { stubColors } from "./helpers/themeStub";
import { findAll, flat, load, render, textOf, uiDeps, type Node } from "./helpers/render";

// The Standard board's shared parts (Button, FilterChip, Field, PageHeader, SheetHeader, the
// list rows' densities, a row's line in words), run as the app's own modules: props in, the
// rendered labels, roles, variants and handlers out. Pixels stay device checks.

const router = () => ({ back: vi.fn(), replace: vi.fn(), canGoBack: () => true });
const byLabel = (tree: unknown, label: string) => findAll(tree, (n) => n.props.accessibilityLabel === label);
const one = (tree: unknown, label: string): Node => {
  const found = byLabel(tree, label);
  expect(found, label).toHaveLength(1);
  return found[0]!;
};

describe("Button: Primary, Secondary, Text, Destructive, Pairing; regular and small (IdKitButtons)", () => {
  const { Button } = load("ui/Button.tsx", uiDeps("ios", { "./StatusMark": { WaitCursor: "WaitCursor" } })) as { Button: (p: object) => unknown };
  const draw = (p: object) => render({ type: Button, props: { label: "Run again", onPress: () => {}, children: [], ...p } });
  const box = (p: object) => flat((draw(p) as Node).props.style);
  const label = (p: object) => flat(findAll(draw(p), (n) => n.type === "Text")[0]!.props.style);

  it("is one button named by its label, or by what it says more", () => {
    const b = draw({}) as Node;
    expect(b.type).toBe("Pressable");
    expect(b.props.accessibilityRole).toBe("button");
    expect(b.props.accessibilityLabel).toBe("Run again");
    expect(textOf(b)).toBe("Run again");
    expect((draw({ accessibilityLabel: "Stop, sends control C" }) as Node).props.accessibilityLabel).toBe("Stop, sends control C");
  });
  it("a small button (a pill) caps its words at the control scale; a regular one grows with the text size", () => {
    const words = (p: object) => findAll(draw(p), (n) => n.type === "Text").at(-1)!.props.maxFontSizeMultiplier;
    expect(words({ size: "small" })).toBe(1.35);
    expect(words({})).toBeUndefined();
    expect(words({ size: "small", maxFontSizeMultiplier: 2 })).toBe(2);
  });
    it("draws each variant in its own colours", () => {
    // primary: the cursor's bone, the ink on it
    expect(box({ variant: "primary" })).toMatchObject({ backgroundColor: stubColors.bone, borderColor: stubColors.bone });
    expect(label({ variant: "primary" }).color).toBe(stubColors.onBone);
    expect(stubColors.bone).toBe("#ebe6da");
    // secondary: a quiet card button, the card's ground and its line
    expect(box({})).toMatchObject({ backgroundColor: stubColors.surface, borderColor: stubColors.rim, borderWidth: 1 });
    expect(stubColors.rim).toBe("#2a2e37");
    expect(label({}).color).toBe(stubColors.text);
    expect(box({ variant: "text" }).backgroundColor).toBeUndefined();
    expect(label({ variant: "text" }).color).toBe(stubColors.accent);
    // destructive is coral on its dark tint, never the needs-you amber
    expect(label({ variant: "destructive" }).color).toBe(stubColors.error);
    expect(box({ variant: "destructive" })).toMatchObject({ backgroundColor: stubColors.tints.errorBadge, borderColor: `${stubColors.error}66` });
    // pairing: the blue, the ink on it
    expect(box({ variant: "pairing" }).backgroundColor).toBe(stubColors.accent);
    expect(label({ variant: "pairing" }).color).toBe(stubColors.onAccent);
    for (const v of ["primary", "secondary", "text", "destructive", "pairing"]) expect(JSON.stringify([box({ variant: v }), label({ variant: v })])).not.toContain(stubColors.warning);
  });
  it("busy: the waiting cursor after the label, no second press, said busy", () => {
    const b = draw({ variant: "primary", busy: true }) as Node;
    expect(b.props.disabled).toBe(true);
    expect(b.props.accessibilityState).toEqual({ disabled: false, busy: true });
    const cursor = findAll(b, (n) => n.type === "WaitCursor");
    expect(cursor).toHaveLength(1);
    expect(cursor[0]!.props.color).toBe(stubColors.onBone);
    expect(findAll(draw({}), (n) => n.type === "WaitCursor")).toHaveLength(0);
  });
  it("is 46 pt radius 11 in Geist 500 15 (600 filled), small 34 pt radius 9 in 13.5 with a 44 pt hit area", () => {
    expect(box({}).borderRadius).toBe(11);
    expect(box({ size: "small" }).borderRadius).toBe(9);
    expect([box({}).minHeight, box({}).paddingHorizontal]).toEqual([46, 18]);
    expect([box({ size: "small" }).minHeight, box({ size: "small" }).paddingHorizontal]).toEqual([34, 12]);
    expect([label({}).fontFamily, label({}).fontSize]).toEqual(["ui", 15]);
    expect([label({ size: "small" }).fontFamily, label({ size: "small" }).fontSize]).toEqual(["ui", 13.5]);
    expect((draw({ size: "small" }) as Node).props.hitSlop).toEqual({ top: 5, bottom: 5 });
    expect((draw({}) as Node).props.hitSlop).toBeUndefined();
  });
  it("reports disabled, and a toggle's state", () => {
    expect((draw({ disabled: true }) as Node).props.accessibilityState).toEqual({ disabled: true });
    const on = draw({ pressed: true }) as Node;
    expect(on.props.accessibilityRole).toBe("togglebutton");
    expect(on.props.accessibilityState).toEqual({ checked: true, disabled: false });
    expect(flat(on.props.style).backgroundColor).toBe(stubColors.tints.accentBadge);
  });
});

describe("FilterChip: one filter, the chosen one filled", () => {
  const { FilterChip } = load("ui/FilterChip.tsx", uiDeps("ios")) as { FilterChip: (p: object) => unknown };
  const draw = (p: object) => render({ type: FilterChip, props: { label: "Working", onPress: () => {}, children: [], ...p } }) as Node;
  it("says its word and count, as a toggle", () => {
    const chip = draw({ count: 2, selected: false });
    expect(chip.props.accessibilityLabel).toBe("Working 2");
    expect(chip.props.accessibilityRole).toBe("togglebutton");
    expect(chip.props.accessibilityState).toEqual({ checked: false, disabled: false });
    expect(textOf(chip)).toBe("Working 2");
    expect(draw({ selected: false }).props.accessibilityLabel).toBe("Working");
  });
  it("fills the chosen one and outlines the rest, 32 pt round", () => {
    const on = flat(draw({ count: 2, selected: true }).props.style);
    const off = flat(draw({ count: 2, selected: false }).props.style);
    expect(on.backgroundColor).toBe(stubColors.bone);
    expect(off.backgroundColor).toBeUndefined();
    expect(off.borderColor).toBe(stubColors.rim);
    expect([on.height, on.borderRadius, on.paddingHorizontal]).toEqual([32, 16, 12]);
    expect(draw({ count: 2, selected: true }).props.accessibilityState).toEqual({ checked: true, disabled: false });
  });
});

describe("Field: 46 pt, radius 11, an icon, Geist, the blue line and ring while focused, a clear button while it holds text", () => {
  const { Field } = load("ui/Field.tsx", uiDeps("ios")) as { Field: (p: object) => unknown };
  const draw = (p: object) => render({ type: Field, props: { icon: "search", label: "Search tabs", value: "", onChangeText: () => {}, children: [], ...p } });
  it("names the field and draws words in Geist, placeholder included", () => {
    const tree = draw({ placeholder: "Search by name" });
    const input = findAll(tree, (n) => n.type === "TextInput")[0]!;
    expect(input.props.accessibilityLabel).toBe("Search tabs");
    expect(input.props.placeholder).toBe("Search by name");
    expect(flat(input.props.style).fontFamily).toBe("ui");
    expect(input.props.placeholderTextColor).toBe(stubColors.placeholder);
    expect(findAll(tree, (n) => n.type === "Icon")[0]!.props.name).toBe("search");
    const box = flat((tree as Node).props.style);
    expect([box.height, box.borderRadius, box.backgroundColor, box.borderColor]).toEqual([46, 11, stubColors.surface, stubColors.hairline]);
    expect([box.paddingLeft, box.paddingRight]).toEqual([12, 8]);
  });
  it("draws its rim in the accent while it has focus, and still calls the caller's focus handlers", () => {
    // one render: the focus flag comes from useState, so a field drawn focused shows the accent rim
    const { Field: Focused } = load("ui/Field.tsx", uiDeps("ios"), (s) => s.replace("useState(false)", "useState(true)")) as { Field: (p: object) => unknown };
    const focused = render({ type: Focused, props: { icon: "search", label: "Search tabs", value: "", onChangeText: () => {}, children: [] } }) as Node;
    expect(flat(focused.props.style).borderColor).toBe(stubColors.accent);
    expect(flat(focused.props.style).boxShadow).toEqual([{ offsetX: 0, offsetY: 0, spreadDistance: 3, color: stubColors.tints.accentBadge }]);
    const onFocus = vi.fn();
    const onBlur = vi.fn();
    const input = findAll(draw({ onFocus, onBlur }), (n) => n.type === "TextInput")[0]!;
    (input.props.onFocus as (e: unknown) => void)("f");
    (input.props.onBlur as (e: unknown) => void)("b");
    expect([onFocus.mock.calls, onBlur.mock.calls]).toEqual([[["f"]], [["b"]]]);
  });
  it("draws Clear as a 16 pt round mark in a 28 pt button, 44 to the touch", () => {
    const clear = one(draw({ value: "proj" }), "Clear");
    expect([flat(clear.props.style).width, flat(clear.props.style).height, clear.props.hitSlop]).toEqual([28, 28, 8]);
  });
  it("offers Clear only with text, and Clear empties it", () => {
    expect(byLabel(draw({}), "Clear")).toHaveLength(0);
    const change = vi.fn();
    (one(draw({ value: "proj", onChangeText: change }), "Clear").props.onPress as () => void)();
    expect(change).toHaveBeenCalledExactlyOnceWith("");
  });
  it("passes other TextInput props through", () => {
    const input = findAll(draw({ returnKeyType: "search", autoCapitalize: "none" }), (n) => n.type === "TextInput")[0]!;
    expect([input.props.returnKeyType, input.props.autoCapitalize]).toEqual(["search", "none"]);
  });
});

describe("PageHeader: ‹ Back (✕ only for a camera or a lock), a title, a subtitle, actions", () => {
  const { PageHeader } = load("ui/Screen.tsx", uiDeps("ios")) as { PageHeader: (p: object) => unknown };
  const draw = (p: object) => render({ type: PageHeader, props: { title: "Tabs", children: [], ...p } });
  it("has a Back that goes back, and the title as a header", () => {
    const back = vi.fn();
    const tree = draw({ subtitle: "studio-mac · 30 tabs", back });
    (one(tree, "Back").props.onPress as () => void)();
    expect(back).toHaveBeenCalledOnce();
    expect(findAll(tree, (n) => n.type === "Icon").map((n) => n.props.name)).toContain("back");
    const header = findAll(tree, (n) => n.props.accessibilityRole === "header");
    expect(header.map(textOf)).toEqual(["Tabs"]);
    expect(textOf(tree)).toContain("studio-mac · 30 tabs");
  });
  it("sets the title in JetBrains Mono 600 17, led by a blue › that is drawn, not said", () => {
    const tree = draw({ back: () => {} });
    const title = findAll(tree, (n) => n.props.accessibilityRole === "header")[0]!;
    expect(flat(title.props.style)).toMatchObject({ fontFamily: "monoSemibold", fontSize: 17, color: stubColors.textBright });
    const chevron = findAll(tree, (n) => n.type === "Text" && textOf(n) === "›")[0]!;
    expect(flat(chevron.props.style)).toMatchObject({ fontFamily: "monoBold", fontSize: 17, color: stubColors.accent });
    expect(chevron.props.importantForAccessibility).toBe("no");
    expect(chevron.props.accessibilityElementsHidden).toBe(true);
  });
  it("goes Back with ‹ on every page, the camera page too (the New Pairing board)", () => {
    const tree = draw({ back: () => {} });
    expect(byLabel(tree, "Back")).toHaveLength(1);
    expect(byLabel(tree, "Close")).toHaveLength(0);
    expect(readFileSync(new URL("../src/ui/Screen.tsx", import.meta.url), "utf8")).not.toContain("backIcon");
  });
  it("cuts a long title once, and draws its actions", () => {
    const tree = draw({ title: "customer-portal-migration-2026-q4", back: () => {}, right: { type: "Action", props: { children: [] } } });
    expect(findAll(tree, (n) => n.props.accessibilityRole === "header")[0]!.props.numberOfLines).toBe(1);
    expect(findAll(tree, (n) => n.type === "Action")).toHaveLength(1);
  });
});

describe("SheetHeader: grabber, title, subtitle, round ✕, always", () => {
  const draw = (platform: "ios" | "android" | "web", p: object, r = router()) => {
    const { SheetHeader } = load("ui/SheetHeader.tsx", uiDeps(platform, { "expo-router": { useRouter: () => r } })) as { SheetHeader: (p: object) => unknown };
    return render({ type: SheetHeader, props: { title: "New tab", children: [], ...p } });
  };
  it("has the title as a header, the subtitle, and a ✕ named Close on every platform", () => {
    for (const platform of ["ios", "android", "web"] as const) {
      const tree = draw(platform, { subtitle: "On studio-mac" });
      expect(findAll(tree, (n) => n.props.accessibilityRole === "header").map(textOf)).toEqual(["New tab"]);
      expect(textOf(tree)).toContain("On studio-mac");
      expect(one(tree, "Close").props.accessibilityRole).toBe("button");
    }
  });
  it("draws the boards' 36 × 5 grabber on every platform (the system's is off: iOS 27 draws a wider one)", () => {
    const grabbers = (platform: "ios" | "android" | "web") => findAll(draw(platform, {}), (n) => flat(n.props.style).width === 36 && flat(n.props.style).height === 5);
    for (const platform of ["ios", "android", "web"] as const) expect(grabbers(platform), platform).toHaveLength(1);
    const layout = readFileSync(new URL("../src/app/_layout.tsx", import.meta.url), "utf8");
    expect(layout).not.toContain("sheetGrabberVisible: true");
    expect(layout.match(/sheetGrabberVisible: false/g)?.length).toBe(layout.match(/presentation: "formSheet"/g)?.length);
  });
  it("closes through onClose, else goes back", () => {
    const onClose = vi.fn();
    (one(draw("ios", { onClose }), "Close").props.onPress as () => void)();
    expect(onClose).toHaveBeenCalledOnce();
    const r = router();
    (one(draw("ios", {}, r), "Close").props.onPress as () => void)();
    expect(r.back).toHaveBeenCalledOnce();
  });
});

describe("list rows: one row in two densities", () => {
  const rows = load("ui/Rows.tsx", uiDeps("ios", { "expo-router": { useRouter: router } })) as {
    densityOf: (detail: unknown, d?: string) => string;
    ROW_HEIGHT: Record<string, number>;
    NavRow: (p: object) => unknown;
  };
  it("is 52 pt with or without a line under the label (`.row`: 9 over and under, 14 in); compact (44 pt) only when asked", () => {
    expect(rows.ROW_HEIGHT).toEqual({ regular: 52, compact: 44 });
    expect(rows.densityOf("Opens the camera")).toBe("regular");
    expect(rows.densityOf(undefined)).toBe("regular");
    expect(rows.densityOf(undefined, "compact")).toBe("compact");
    const style = (p: object) => flat((render({ type: rows.NavRow, props: { label: "What's New", onPress: () => {}, children: [], ...p } }) as Node).props.style);
    expect(style({ first: true }).minHeight).toBe(52);
    expect(style({ first: true, detail: "The changes in each version" }).minHeight).toBe(52);
    // a row under a hairline keeps its 52 pt under it; the rule between rows is the soft line
    expect([style({}).minHeight, style({}).borderTopWidth, style({}).borderTopColor]).toEqual([53, 1, stubColors.soft]);
    expect([style({}).paddingVertical, style({}).paddingHorizontal]).toEqual([9, 14]);
  });
  it("draws the label in the text colour 15/20, a value in 14/19 and the chevron in txt3", () => {
    const tree = render({ type: rows.NavRow, props: { label: "Appearance", value: "Same as the computer", onPress: () => {}, children: [] } });
    const text = (s: string) => flat(findAll(tree, (n) => n.type === "Text" && textOf(n) === s)[0]!.props.style);
    expect(text("Appearance")).toMatchObject({ color: stubColors.text, fontSize: 15, lineHeight: 20 });
    expect(stubColors.text).toBe("#e8eaf0");
    expect(text("Same as the computer")).toMatchObject({ color: stubColors.textMuted, fontSize: 14, lineHeight: 19 });
    expect(findAll(tree, (n) => n.type === "Icon")[0]!.props).toMatchObject({ name: "forward", size: 8, color: stubColors.textMuted });
  });
  it("draws a destructive row in the error red, without a chevron", () => {
    const tree = render({ type: rows.NavRow, props: { label: "Unpair this computer", destructive: true, onPress: () => {}, children: [] } });
    const label = findAll(tree, (n) => n.type === "Text" && textOf(n) === "Unpair this computer")[0]!;
    expect(flat(label.props.style).color).toBe(stubColors.error);
    expect(findAll(tree, (n) => n.type === "Icon")).toHaveLength(0);
  });
  const long = "Aurora Borealis Midnight Variant with Extra Contrast for Late Ni…";
  const valueOf = (source: typeof rows) => {
    const tree = render({ type: source.NavRow, props: { label: "Theme", value: long, onPress: () => {}, children: [] } });
    return findAll(tree, (n) => n.type === "Text" && textOf(n) === long)[0]!;
  };
  it("keeps the label and chevron beside a long value: one line that shrinks, at most 60 %", () => {
    const value = valueOf(rows);
    expect(value.props.numberOfLines).toBe(1);
    expect(flat(value.props.style)).toMatchObject({ flexShrink: 1, maxWidth: "60%" });
  });
  it("a path value still takes the room its label leaves, cut at its head", () => {
    const { ValueRow } = load("ui/Rows.tsx", uiDeps("ios", { "expo-router": { useRouter: router } })) as { ValueRow: (p: object) => unknown };
    const tree = render({ type: ValueRow, props: { path: true, label: "Folder", value: "~", children: [] } });
    const value = findAll(tree, (n) => n.type === "Text" && textOf(n) === "~")[0]!;
    expect(flat(value.props.style)).toMatchObject({ flex: 1, maxWidth: "100%", textAlign: "right" });
    expect(value.props.ellipsizeMode).toBe("head");
  });
  it("negative control: a value that cannot shrink is caught", () => {
    const loose = load("ui/Rows.tsx", uiDeps("ios", { "expo-router": { useRouter: router } }), (s) =>
      s.replace('value: { flexShrink: 1, maxWidth: "60%", ', "value: { "),
    ) as typeof rows;
    expect(flat(valueOf(loose).props.style).flexShrink).toBeUndefined();
  });
});

describe("the identity's switch, segments, boxed buttons, sheet header and page ground", () => {
  const deps = () => uiDeps("ios", { "expo-router": { useRouter: router } });
  const rows = load("ui/Rows.tsx", deps()) as { Toggle: (p: object) => unknown; SwitchRow: (p: object) => unknown; SettingsPage: (p: object) => unknown };
  it("draws a 46 × 28 track with a round 22 pt knob 3 pt in: blue when on, raised with a line when off (`.tog`)", () => {
    const track = (on: boolean) => render({ type: rows.Toggle, props: { on, children: [] } }) as Node;
    for (const on of [true, false]) {
      const t = track(on);
      expect(flat(t.props.style)).toMatchObject({ width: 46, height: 28, borderRadius: 14, borderWidth: 1, backgroundColor: on ? stubColors.accent : stubColors.switchOff, borderColor: on ? stubColors.accent : stubColors.hairline });
      const knob = flat((t.props.children[0] as Node).props.style);
      // 2 inside the 1 pt line: 3 from the track's edge
      expect(knob).toMatchObject({ width: 22, height: 22, borderRadius: 11, top: 2, ...(on ? { right: 2, backgroundColor: stubColors.onAccent } : { left: 2, backgroundColor: stubColors.textMuted }) });
    }
  });
  it("draws the segments on the ink with a line, the chosen one raised with a line (`.seg`)", () => {
    const { Segmented } = load("ui/Rows.tsx", deps()) as { Segmented: (p: object) => unknown };
    const tree = render({ type: Segmented, props: { label: "Notify", value: "a", options: [{ value: "a", label: "Night" }, { value: "b", label: "Day" }], onChange: () => {}, children: [] } }) as Node;
    expect(flat(tree.props.style)).toMatchObject({ padding: 3, gap: 2, borderRadius: 10, borderWidth: 1, borderColor: stubColors.hairline, backgroundColor: stubColors.bg });
    const [on, off] = findAll(tree, (n) => n.props.accessibilityRole === "radio");
    expect(flat(on!.props.style)).toMatchObject({ height: 32, borderRadius: 7, backgroundColor: stubColors.segmentOn, borderColor: stubColors.hairline });
    expect(flat(off!.props.style).backgroundColor).toBeUndefined();
    const word = (n: Node) => flat(findAll(n, (t) => t.type === "Text")[0]!.props.style);
    expect(word(on!)).toMatchObject({ color: stubColors.textBright, fontSize: 13.5 });
    expect(word(off!)).toMatchObject({ color: stubColors.textSoft, fontSize: 13.5 });
  });
  it("a switch row is one switch to a screen reader and draws the drawn switch, not the system's", () => {
    const row = render({ type: rows.SwitchRow, props: { label: "App lock", detail: "Face ID", value: true, onChange: () => {}, children: [] } }) as Node;
    expect([row.props.accessibilityRole, row.props.accessibilityState]).toEqual(["switch", { checked: true, disabled: false }]);
    expect(findAll(row, (n) => n.type === "Switch")).toHaveLength(0);
    expect(findAll(row, (n) => flat(n.props.style).width === 46 && flat(n.props.style).height === 28)).toHaveLength(1);
    // This pane's switches are the same rows; the pane draws no switch of its own
    const sheet = readFileSync(new URL("../src/app/this-pane.tsx", import.meta.url), "utf8");
    expect(sheet.match(/<SwitchRow\b/g)).toHaveLength(2);
    expect(readFileSync(new URL("../src/app/host/[key]/pane/[id].tsx", import.meta.url), "utf8")).not.toContain("<Toggle");
  });
  it("puts a settings page on the ink with no rule under its header, cards 12 pt in, groups 18 pt apart, captions 20 pt in", () => {
    const tree = render({ type: rows.SettingsPage, props: { title: "Settings", children: [] } }) as Node;
    expect(flat(tree.props.style).backgroundColor).toBe(stubColors.bg);
    const scroll = findAll(tree, (n) => n.type === "ScrollView")[0]!;
    expect(flat(scroll.props.style).backgroundColor).toBe(stubColors.bg);
    const body = flat((scroll.props.children[0] as Node).props.style);
    expect([body.paddingTop, body.paddingHorizontal, body.gap]).toEqual([18, 12, 18]);
    expect(findAll(tree, (n) => flat(n.props.style).borderBottomWidth === 1)).toHaveLength(0);
    const { Group } = load("ui/Rows.tsx", deps()) as { Group: (p: object) => unknown };
    const group = render({ type: Group, props: { title: "Computers", children: [] } }) as Node;
    const caption = findAll(group, (n) => n.props.accessibilityRole === "header")[0]!;
    // `.lab` 20 pt in, the card 12: the caption's 4 and the group's 4 over the page's 12
    expect(flat(caption.props.style).paddingHorizontal).toBe(4);
    expect(flat((group.props.children[0] as Node).props.style).paddingHorizontal).toBe(4);
  });
  it("draws the header's boxed buttons 40 pt radius 10 (`.ib`), bare in a bar, 44 to the touch", () => {
    const { IconButton } = load("ui/Screen.tsx", uiDeps("ios")) as { IconButton: (p: object) => unknown };
    const b = render({ type: IconButton, props: { glass: true, icon: "back", label: "Back", onPress: () => {}, children: [] } }) as Node;
    expect(flat(b.props.style)).toMatchObject({ width: 40, height: 40, borderRadius: 10, backgroundColor: stubColors.glass, borderColor: stubColors.glassRim });
    expect([stubColors.glass, stubColors.glassRim]).toEqual([stubColors.surface, stubColors.hairline]);
    expect(b.props.hitSlop).toBe(2);
    const bare = render({ type: IconButton, props: { bare: true, icon: "back", label: "Back", onPress: () => {}, children: [] } }) as Node;
    expect(flat(bare.props.style)).toMatchObject({ width: 40, height: 40 });
    expect(flat(bare.props.style).backgroundColor).toBeUndefined();
    // the icon in txt2
    expect(findAll(b, (n) => n.type === "Icon")[0]!.props.color).toBe(stubColors.textSoft);
    // the boards' glyphs: ‹ at the default 18, + and the gear drawn smaller
    const size = (icon: string) => findAll(render({ type: IconButton, props: { glass: true, icon, label: icon, onPress: () => {}, children: [] } }), (n) => n.type === "Icon")[0]!.props.size;
    expect([size("back"), size("add"), size("settings")]).toEqual([undefined, 12, 16]);
  });
  it("lays the sheet header out as `.shh`: 10 over, 6 under, 16 in, a 32 pt raised ✕ 44 to the touch, a mono subtitle 13/17", () => {
    const { SheetHeader } = load("ui/SheetHeader.tsx", uiDeps("android", { "expo-router": { useRouter: router } })) as { SheetHeader: (p: object) => unknown };
    const tree = render({ type: SheetHeader, props: { title: "Change folder", subtitle: "~/code/project1", subtitleMono: true, children: [] } }) as Node;
    const row = flat((tree.props.children[1] as Node).props.style);
    expect([row.paddingTop, row.paddingBottom, row.paddingHorizontal, row.gap]).toEqual([10, 6, 16, 10]);
    const close = one(tree, "Close");
    expect([flat(close.props.style).width, flat(close.props.style).height, flat(close.props.style).backgroundColor, close.props.hitSlop]).toEqual([32, 32, stubColors.raised, 6]);
    expect(findAll(close, (n) => n.type === "Icon")[0]!.props).toMatchObject({ name: "close", size: 10 });
    const sub = findAll(tree, (n) => n.type === "Text" && textOf(n) === "~/code/project1")[0]!;
    expect(flat(sub.props.style)).toMatchObject({ fontFamily: "mono", fontSize: 13, lineHeight: 17 });
    const grabber = findAll(tree, (n) => flat(n.props.style).width === 36 && flat(n.props.style).height === 5)[0]!;
    expect(flat(grabber.props.style).backgroundColor).toBe(stubColors.hairline);
  });
});

describe("a row's line says what a pane does, in words (the New Lists board: all Geist)", () => {
  it("names the command it ran, failed at or runs, and the question it asks", () => {
    const pane = (extra: Partial<Pane>): Pane => ({ id: 1, active: false, cwd: null, job: null, last_command: null, last_exit: null, ...extra });
    const ctx: RowContext = { now: 0, multi: false, waitingSince: () => null, asked: [] };
    expect(paneSummary("h", pane({ cwd: "/tmp/project1", last_command: "echo one", last_exit: 0 }), ctx, new Map()).activity).toBe("Idle · last: echo one");
    expect(paneSummary("h", pane({ cwd: "/tmp/project1" }), ctx, new Map()).activity).toBe("Idle · /tmp/project1");
    expect(paneSummary("h", pane({ last_command: "cargo test", last_exit: 101 }), ctx, new Map()).activity).toBe("cargo test · failed with 101");
    const asking = paneSummary("h", pane({ last_command: "rm -rf build", waiting: { kind: "choice", prompt: "Run rm -rf build?", choices: ["Yes", "No"], context: [], numbered: false } as unknown as Pane["waiting"] }), ctx, new Map());
    expect(asking.activity).toBe("Waiting for you · Run rm -rf build?");
  });
});

// Every route and sheet uses the one page header or the one sheet header (rendering is a device check).
describe("the standard is wired into every page and sheet", () => {
  const src = (p: string) => readFileSync(new URL(`../src/${p}`, import.meta.url), "utf8");
  const routes = [...readdirSync(new URL("../src/app", import.meta.url)).filter((f) => f.endsWith(".tsx") && !f.startsWith("_") && !f.startsWith("+")).map((f) => `app/${f}`), "app/host/[key]/index.tsx"];
  const SHEETS = ["attach", "block", "chips", "confirm", "connection", "diff", "local-page", "new", "new-pane", "new-tab", "pane-chips", "this-pane", "whats-new"];
  // the root page keeps its large title; Settings' pages draw PageHeader through SettingsPage
  const PAGE_VIA = { "app/index.tsx": "FirstRun", "app/settings.tsx": "SettingsPage", "app/settings-ntfy.tsx": "SettingsPage", "app/computer.tsx": "SettingsPage", "app/appearance.tsx": "SettingsPage" } as Record<string, string>;
  it("pages draw PageHeader, sheets SheetHeader", () => {
    for (const r of routes) {
      const name = r.slice(4, -4);
      const text = src(r);
      if (name === "connection") expect(src("ui/ConnectionSheet.tsx")).toContain("<SheetFrame");
      // All tabs (the old Tabs and Panes routes) is one sheet; a computer's old page leads to it
      else if (name === "tabs" || name === "panes") expect(text, r).toContain('<AllTabs mode="sheet" />');
      else if (name === "host/[key]/index") expect(text, r).toContain('<Redirect href={{ pathname: "/tabs", params: { key } }} />');
      else if (name === "computers") expect(text, r).toContain("<SheetFrame");
      // the New sheet (the old New tab and New pane routes land on it)
      else if (["new", "new-tab", "new-pane"].includes(name)) expect(text, r).toContain("<NewSheet");
      else if (["attach", "block", "confirm", "whats-new", "local-page"].includes(name)) expect(text, r).toContain("<SheetFrame");
      // This pane (the old pane-chips route lands on it)
      else if (name === "this-pane") expect(text, r).toContain('<SheetFrame board="thisPane"');
      else if (name === "pane-chips") expect(text, r).toContain("<ThisPaneScreen />");
      // Change folder is a SheetFrame, the chips' other menus the header over one scroll view
      else if (name === "chips") expect(text, r).toMatch(/<SheetFrame\s+board="folder"[\s\S]*<SheetHeader/);
      else if (SHEETS.includes(name)) expect(text, r).toContain("<SheetHeader");
      else expect(text, r).toContain(PAGE_VIA[r] ? `<${PAGE_VIA[r]}` : "<PageHeader");
    }
    expect(src("ui/SheetFrame.tsx")).toContain("<SheetHeader");
    expect(src("ui/NewSheet.tsx")).toContain("<SheetFrame");
    expect(src("ui/Rows.tsx")).toContain("<PageHeader");
  });
  it("All tabs closes with its sheet header's ✕ (the root draws no ✕); Diagnostics has the app's header, not the system's", () => {
    expect(src("ui/AllTabs.tsx")).toContain('<SheetHeader title="All tabs" subtitle={subtitle} onClose={close} />');
    expect(src("ui/AllTabs.tsx")).toContain('<ChevronTitle title="All tabs" />');
    expect(src("app/_layout.tsx")).toContain('name="diagnostics" options={{ headerShown: false');
  });
  it("destructive actions are red, never the needs-you orange", () => {
    expect(src("app/this-pane.tsx")).toContain('variant="destructive" style={styles.action} label="Close…"');
    expect(src("app/computer.tsx")).toMatch(/<Button\s+variant="destructive"/);
    expect(src("app/control-keys.tsx")).not.toContain("colors.warning");
    expect(src("ui/BlockCards.tsx")).not.toContain("colors.warning");
    expect(src("app/settings-ntfy.tsx")).toContain('variant="destructive"');
  });
  it("Paste link, Pair, Diagnostics and Keys sit on the bg under the header's chrome, as Settings does", () => {
    for (const page of ["app/add.tsx", "app/pair.tsx", "app/diagnostics.tsx", "app/control-keys.tsx"]) {
      expect(src(page), page).toContain("fill: { flex: 1, backgroundColor: colors.bg },");
      expect(src(page), page).toContain("<PageHeader");
    }
  });
  it("a selection draws in the theme's selection colour, in a block and on a program's screen", () => {
    // the selection colour, except on iOS in a field holding a link: iOS draws detected links in the
    // field's tint, which the translucent selection colour left unreadable (about 2:1)
    expect(src("ui/SelectableText.tsx")).toContain('selectionColor={Platform.OS === "ios" && links.length > 0 ? colors.accent : colors.selection}');
    // the screen's: the core draws it in the palette's selection slot, which is the theme's own
    // (the pane's palette is the theme's raw tokens, `terminalPalette`)
    expect(src("ui/StreamTerminal.tsx")).toContain("palette={colors.term}");
    expect(src("terminal.ts")).toMatch(/\[theme\.fg, theme\.bg, theme\.accent, theme\.text_dim, theme\.selection,/);
  });
});

describe("waiting is the blinking cursor, never a spinner (IdKitFeedback)", () => {
  const sources = (dir: URL): string[] =>
    readdirSync(dir, { withFileTypes: true }).flatMap((e) =>
      e.isDirectory() ? sources(new URL(`${e.name}/`, dir)) : /\.tsx?$/.test(e.name) ? [new URL(e.name, dir).pathname] : [],
    );
  it("no ActivityIndicator or drawn spinner left in src; the one wait is WaitCursor", () => {
    const offenders = sources(new URL("../src/", import.meta.url)).filter((f) => /\bActivityIndicator\b|\bSpinner\b/.test(readFileSync(f, "utf8")));
    expect(offenders).toEqual([]);
    const mark = readFileSync(new URL("../src/ui/StatusMark.tsx", import.meta.url), "utf8");
    expect(mark).toContain("export function WaitCursor(");
  });
  it("blinks between full and .55 in the bone tone, .6em × 1.15em, still under Reduce Motion", () => {
    const { WaitCursor } = load("ui/StatusMark.tsx", uiDeps("ios", { "react-native": { ...(uiDeps("ios")["react-native"] as object), AccessibilityInfo: { isReduceMotionEnabled: () => Promise.resolve(false), addEventListener: () => ({ remove() {} }) }, Animated: { View: "Animated.View", Value: class { constructor(public v: number) {} } } } })) as { WaitCursor: (p: object) => unknown };
    const cursor = render({ type: WaitCursor, props: { size: 20, children: [] } }) as Node;
    expect(cursor.type).toBe("Animated.View");
    expect(flat(cursor.props.style)).toMatchObject({ width: 12, height: 23, backgroundColor: stubColors.bone });
    expect(cursor.props.accessibilityElementsHidden).toBe(true);
    const mark = readFileSync(new URL("../src/ui/StatusMark.tsx", import.meta.url), "utf8");
    expect(mark).toContain("Animated.sequence([step(0.55), step(1)])");
    expect(mark).toMatch(/if \(still\) \{\s*fade\.setValue\(1\);/);
  });
});
