import { readFileSync, readdirSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import { paneSummary, type RowContext } from "../src/now";
import type { Pane } from "../src/protocol/types";
import { stubColors, themeStub } from "./helpers/themeStub";
import { findAll, flat, load, render, textOf, uiDeps, type Node } from "./helpers/render";

// The Standard board's shared parts (Button, Field, PageHeader, SheetHeader, the
// list rows' densities, a row's line in words), run as the app's own modules: props in, the
// rendered labels, roles, variants and handlers out. Pixels stay device checks.

const router = () => ({ back: vi.fn(), replace: vi.fn(), canGoBack: () => true });
const byLabel = (tree: unknown, label: string) => findAll(tree, (n) => n.props.accessibilityLabel === label);
const one = (tree: unknown, label: string): Node => {
  const found = byLabel(tree, label);
  expect(found, label).toHaveLength(1);
  return found[0]!;
};

describe("Button: Primary, Secondary, Quiet, Text, Destructive, Pairing; regular and small", () => {
  const { Button } = load("ui/Button.tsx", uiDeps("ios", { "./StatusMark": { WaitCursor: "WaitCursor" } })) as { Button: (p: object) => unknown };
  const draw = (p: object) => render({ type: Button, props: { label: "Run Again", onPress: () => {}, children: [], ...p } });
  const box = (p: object) => flat((draw(p) as Node).props.style);
  const label = (p: object) => flat(findAll(draw(p), (n) => n.type === "Text")[0]!.props.style);

  it("is one button named by its label, or by what it says more", () => {
    const b = draw({}) as Node;
    expect(b.type).toBe("Pressable");
    expect(b.props.accessibilityRole).toBe("button");
    expect(b.props.accessibilityLabel).toBe("Run Again");
    expect(textOf(b)).toBe("Run Again");
    expect((draw({ accessibilityLabel: "Stop, sends control C" }) as Node).props.accessibilityLabel).toBe("Stop, sends control C");
  });
  it("a small button (a pill) grows with the text size to 200%, as every page; a regular one has no cap of its own", () => {
    const words = (p: object) => findAll(draw(p), (n) => n.type === "Text").at(-1)!.props.maxFontSizeMultiplier;
    expect(words({ size: "small" })).toBe(2);
    expect(words({})).toBeUndefined();
    expect(words({ size: "small", maxFontSizeMultiplier: 2 })).toBe(2);
  });
  it("draws each variant in its own colours", () => {
    // primary (`.btn.pri`): the accent filled, the page's ink on it
    expect(box({ variant: "primary" })).toMatchObject({ backgroundColor: stubColors.accent, borderColor: stubColors.accent });
    expect(label({ variant: "primary" }).color).toBe(stubColors.onAccent);
    expect([stubColors.accent, stubColors.onAccent]).toEqual(["#8db8dc", "#14202b"]);
    // secondary: a control's fill, no line (the 1 pt stays transparent, so no size moves)
    expect(box({})).toMatchObject({ backgroundColor: stubColors.surface, borderColor: "transparent", borderWidth: 1 });
    expect(label({}).color).toBe(stubColors.textBright);
    // quiet (Cancel under an action): no fill, a hairline round it
    expect(box({ variant: "quiet" })).toMatchObject({ borderColor: stubColors.hairline });
    expect(box({ variant: "quiet" }).backgroundColor).toBeUndefined();
    expect(box({ variant: "text" }).backgroundColor).toBeUndefined();
    expect(label({ variant: "text" }).color).toBe(stubColors.accent);
    // destructive: a control's fill with red words, never the needs-you amber; armed (Tap again
    // to unpair): the red's tint, no outline
    expect(label({ variant: "destructive" }).color).toBe(stubColors.error);
    expect(box({ variant: "destructive" })).toMatchObject({ backgroundColor: stubColors.surface, borderColor: "transparent" });
    expect(box({ variant: "destructive", armed: true })).toMatchObject({ backgroundColor: stubColors.tints.errorBadge, borderColor: "transparent" });
    for (const v of ["primary", "secondary", "quiet", "text", "destructive"]) expect(JSON.stringify([box({ variant: v }), label({ variant: v })])).not.toContain(stubColors.warning);
  });
  it("busy: the waiting cursor after the label, no second press, said busy", () => {
    const b = draw({ variant: "primary", busy: true }) as Node;
    expect(b.props.disabled).toBe(true);
    expect(b.props.accessibilityState).toEqual({ disabled: false, busy: true });
    const cursor = findAll(b, (n) => n.type === "WaitCursor");
    expect(cursor).toHaveLength(1);
    expect(cursor[0]!.props.color).toBe(stubColors.onAccent);
    expect(findAll(draw({}), (n) => n.type === "WaitCursor")).toHaveLength(0);
  });
  it("is 44 pt, corner 8, 20 in, in Geist 500 14; small 36 pt with a 44 pt hit area", () => {
    for (const size of ["regular", "small"]) {
      expect(box({ size }).borderRadius).toBe(8);
      expect(label({ size })).toMatchObject({ fontFamily: "ui500", fontSize: 14, lineHeight: 20 });
    }
    expect([box({}).minHeight, box({}).paddingHorizontal]).toEqual([44, 20]);
    expect([box({ size: "small" }).minHeight, box({ size: "small" }).paddingHorizontal]).toEqual([36, 12]);
    // a filled button keeps the weight
    expect(label({ variant: "primary" }).fontFamily).toBe("ui500");
    expect((draw({ size: "small" }) as Node).props.hitSlop).toEqual({ top: 4, bottom: 4 });
    expect((draw({}) as Node).props.hitSlop).toBeUndefined();
  });
  it("reports disabled", () => {
    expect((draw({ disabled: true }) as Node).props.accessibilityState).toEqual({ disabled: true });
    expect((draw({}) as Node).props.accessibilityRole).toBe("button");
  });
});

describe("Field: 44 pt, corner 8, an optional icon, Geist (or mono), a hairline, the accent one while focused, the red one on an error, a ✕ while it holds text", () => {
  const { Field } = load("ui/Field.tsx", uiDeps("ios")) as { Field: (p: object) => unknown };
  const draw = (p: object) => render({ type: Field, props: { icon: "search", label: "Search tabs", value: "", onChangeText: () => {}, children: [], ...p } });
  it("names the field and draws words in Geist, placeholder included", () => {
    const tree = draw({ placeholder: "Search by name" });
    const input = findAll(tree, (n) => n.type === "TextInput")[0]!;
    expect(input.props.accessibilityLabel).toBe("Search tabs");
    expect(input.props.placeholder).toBe("Search by name");
    expect(flat(input.props.style)).toMatchObject({ fontFamily: "ui400", fontSize: 16 });
    expect(input.props.placeholderTextColor).toBe(stubColors.placeholder);
    expect(findAll(tree, (n) => n.type === "Icon")[0]!.props).toMatchObject({ name: "search", size: 18, color: stubColors.textMuted });
    const box = flat((tree as Node).props.style);
    expect([box.height, box.borderRadius, box.backgroundColor, box.borderColor]).toEqual([44, 8, stubColors.bg, stubColors.hairline]);
    expect(box.paddingLeft).toBe(12);
  });
  it("draws no icon when given none, mono words for a link, and the red line on an error", () => {
    const tree = draw({ icon: undefined, mono: true, error: true });
    expect(findAll(tree, (n) => n.type === "Icon")).toHaveLength(0);
    expect(flat(findAll(tree, (n) => n.type === "TextInput")[0]!.props.style).fontFamily).toBe("mono");
    expect(flat((tree as Node).props.style).borderColor).toBe(stubColors.error);
    expect(flat((draw({}) as Node).props.style).borderColor).toBe(stubColors.hairline);
  });
  it("draws its rim in the accent while it has focus, and still calls the caller's focus handlers", () => {
    // one render: the focus flag comes from useState, so a field drawn focused shows the accent rim
    const { Field: Focused } = load("ui/Field.tsx", uiDeps("ios"), (s) => s.replace("useState(false)", "useState(true)")) as { Field: (p: object) => unknown };
    const focused = render({ type: Focused, props: { icon: "search", label: "Search tabs", value: "", onChangeText: () => {}, children: [] } }) as Node;
    expect(flat(focused.props.style).borderColor).toBe(stubColors.accent);
    // the board's `.field.focus` changes the line alone
    expect(flat(focused.props.style).boxShadow).toBeUndefined();
    const onFocus = vi.fn();
    const onBlur = vi.fn();
    const input = findAll(draw({ onFocus, onBlur }), (n) => n.type === "TextInput")[0]!;
    (input.props.onFocus as (e: unknown) => void)("f");
    (input.props.onBlur as (e: unknown) => void)("b");
    expect([onFocus.mock.calls, onBlur.mock.calls]).toEqual([[["f"]], [["b"]]]);
  });
  it("draws Clear as the muted ✕, the field's whole height to the touch", () => {
    const clear = one(draw({ value: "proj" }), "Clear");
    expect([flat(clear.props.style).width, flat(clear.props.style).height]).toEqual([42, 42]);
    expect(findAll(clear, (n) => n.type === "Icon")[0]!.props).toMatchObject({ name: "close", color: stubColors.textMuted });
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
  it("the ‹ in a 44 pt target, then the title left in Geist 600 28, the context under it in 14 muted, a hairline under the header, nothing on the right", () => {
    const tree = draw({ back: () => {}, subtitle: "macOS · paired 14 Oct" }) as Node;
    const title = findAll(tree, (n) => n.props.accessibilityRole === "header")[0]!;
    expect(flat(title.props.style)).toMatchObject({ fontFamily: "ui600", fontSize: 28, lineHeight: 34, color: stubColors.textBright });
    const sub = findAll(tree, (n) => n.type === "Text" && textOf(n) === "macOS · paired 14 Oct")[0]!;
    expect(flat(sub.props.style)).toMatchObject({ fontSize: 14, color: stubColors.textMuted });
    // no round button, no fill: the arrow alone
    const back = flat(one(tree, "Back").props.style);
    expect(back).toMatchObject({ width: 44, height: 44, borderRadius: 8 });
    expect(back.backgroundColor).toBeUndefined();
    expect(findAll(one(tree, "Back"), (n) => n.type === "Icon")[0]!.props).toMatchObject({ name: "back", size: 24, color: stubColors.textBright });
    expect(flat(tree.props.style)).toMatchObject({ borderBottomWidth: 1, borderBottomColor: stubColors.hairline, alignItems: "center" });
    // a settings page at its top: no line
    expect(flat((draw({ back: () => {}, line: false }) as Node).props.style).borderBottomColor).toBe("transparent");
    // no action: the back and the title alone, no spacer
    const kids = (tree.props.children as unknown[]).flat().filter(Boolean) as Node[];
    expect(kids).toHaveLength(2);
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

describe("SheetHeader: title, subtitle, ✕, a hairline; no grabber of its own, no Done", () => {
  const draw = (platform: "ios" | "android" | "web", p: object, r = router()) => {
    const { SheetHeader } = load("ui/SheetHeader.tsx", uiDeps(platform, { "expo-router": { useRouter: () => r } })) as { SheetHeader: (p: object) => unknown };
    return render({ type: SheetHeader, props: { title: "New Tab", children: [], ...p } });
  };
  it("has the title as a header, the subtitle, and one ✕ said Close, on every platform", () => {
    for (const platform of ["ios", "android", "web"] as const) {
      const tree = draw(platform, { subtitle: "On studio-mac" });
      expect(findAll(tree, (n) => n.props.accessibilityRole === "header").map(textOf)).toEqual(["New Tab"]);
      expect(textOf(tree)).toBe("New TabOn studio-mac");
      const close = one(tree, "Close");
      expect(close.props.accessibilityRole).toBe("button");
      expect(flat(close.props.style)).toMatchObject({ width: 44, height: 44 });
      expect(findAll(close, (n) => n.type === "Icon")[0]!.props).toMatchObject({ name: "close", size: 20, color: stubColors.textMuted });
      expect(byLabel(tree, "Back")).toHaveLength(0);
    }
  });
  it("a confirmation has no ✕ and no line; a drilled-down sheet a ‹ before its title", () => {
    const ask = draw("ios", { done: false });
    expect(byLabel(ask, "Close")).toHaveLength(0);
    const lines = (t: unknown) => findAll(t, (n) => flat(n.props.style).borderBottomWidth === 1).length;
    expect([lines(ask), lines(draw("ios", {}))]).toEqual([0, 1]);
    const onBack = vi.fn();
    const back = one(draw("ios", { onBack }), "Back");
    expect(flat(back.props.style)).toMatchObject({ width: 44, height: 44 });
    (back.props.onPress as () => void)();
    expect(onBack).toHaveBeenCalledOnce();
  });
  // the HigSheetNew board: iOS draws its own grabber on every sheet
  it("draws no grabber itself: the system does, on every sheet", () => {
    for (const platform of ["ios", "android", "web"] as const) expect(findAll(draw(platform, {}), (n) => flat(n.props.style).height === 5), platform).toHaveLength(0);
    const layout = readFileSync(new URL("../src/app/_layout.tsx", import.meta.url), "utf8");
    expect(layout).not.toContain("sheetGrabberVisible: false");
    expect(layout.match(/sheetGrabberVisible: true/g)?.length).toBe(layout.match(/presentation: "formSheet"/g)?.length);
  });
  it("closes through onClose, else goes back", () => {
    const onClose = vi.fn();
    (one(draw("ios", { onClose }), "Close").props.onPress as () => void)();
    expect(onClose).toHaveBeenCalledOnce();
    const r = router();
    (one(draw("ios", {}, r), "Close").props.onPress as () => void)();
    expect(r.back).toHaveBeenCalledOnce();
  });
  it("is 60 pt, the title in Geist 600 16, a path under it in JetBrains Mono 13", () => {
    const tree = draw("ios", { title: "Change folder", subtitle: "~/code/project1", subtitleMono: true });
    const row = findAll(tree, (n) => flat(n.props.style).minHeight === 60)[0]!;
    expect(flat(row.props.style)).toMatchObject({ paddingLeft: 20, paddingRight: 8, borderBottomColor: stubColors.hairline });
    const title = findAll(tree, (n) => n.props.accessibilityRole === "header")[0]!;
    expect(flat(title.props.style)).toMatchObject({ fontFamily: "ui600", fontSize: 16, color: stubColors.textBright });
    const sub = findAll(tree, (n) => n.type === "Text" && textOf(n) === "~/code/project1")[0]!;
    expect(flat(sub.props.style)).toMatchObject({ fontFamily: "mono", fontSize: 13, lineHeight: 19, color: stubColors.textMuted });
    expect(sub.props.ellipsizeMode).toBe("head");
  });
});

describe("list rows: one row in two densities", () => {
  const rows = load("ui/Rows.tsx", uiDeps("ios", { "expo-router": { useRouter: router } })) as {
    densityOf: (detail: unknown, d?: string) => string;
    ROW_HEIGHT: Record<string, number>;
    NavRow: (p: object) => unknown;
  };
  it("is 52 pt with or without a line under the label (8 over and under, 20 in); compact (44 pt) only when asked", () => {
    expect(rows.ROW_HEIGHT).toEqual({ regular: 52, compact: 44 });
    expect(rows.densityOf("Opens the camera")).toBe("regular");
    expect(rows.densityOf(undefined)).toBe("regular");
    expect(rows.densityOf(undefined, "compact")).toBe("compact");
    const style = (p: object) => flat((render({ type: rows.NavRow, props: { label: "What's New", onPress: () => {}, children: [], ...p } }) as Node).props.style);
    expect(style({ value: "x" }).minHeight).toBe(52);
    expect(style({ detail: "The changes in each version" }).minHeight).toBe(52);
    // no line between two rows
    expect([style({}).minHeight, style({}).borderTopWidth, style({}).borderBottomWidth]).toEqual([52, undefined, undefined]);
    expect([style({}).paddingVertical, style({}).paddingHorizontal]).toEqual([8, 20]);
    // flat on the page: no card, no corners
    expect([style({}).backgroundColor, style({}).borderRadius]).toEqual([undefined, undefined]);
  });
  it("draws the label in the bright text 16/22, a value in 14/20 muted and the chevron muted", () => {
    const tree = render({ type: rows.NavRow, props: { label: "Appearance", value: "Same as the computer", onPress: () => {}, children: [] } });
    const text = (s: string) => flat(findAll(tree, (n) => n.type === "Text" && textOf(n) === s)[0]!.props.style);
    expect(text("Appearance")).toMatchObject({ color: stubColors.textBright, fontFamily: "ui500", fontSize: 16, lineHeight: 22 });
    // the Dark theme's ede8dc, a step lighter: it must read on the gold of a find match
    expect(stubColors.textBright).toBe("#eee9dd");
    expect(text("Same as the computer")).toMatchObject({ color: stubColors.textMuted, fontSize: 14, lineHeight: 20 });
    expect(findAll(tree, (n) => n.type === "Icon")[0]!.props).toMatchObject({ name: "forward", size: 16, color: stubColors.textMuted });
  });
  it("draws a destructive row in the error red, without a chevron", () => {
    const tree = render({ type: rows.NavRow, props: { label: "Unpair this computer", destructive: true, onPress: () => {}, children: [] } });
    const label = findAll(tree, (n) => n.type === "Text" && textOf(n) === "Unpair this computer")[0]!;
    expect(flat(label.props.style).color).toBe(stubColors.error);
    expect(findAll(tree, (n) => n.type === "Icon")).toHaveLength(0);
  });
  it("sets a value in Geist, and in JetBrains Mono 13 only where it is keys, an address or a command", () => {
    const text = (p: object, s: string) => {
      const tree = render({ type: rows.NavRow, props: { onPress: () => {}, children: [], ...p } });
      return flat(findAll(tree, (n) => n.type === "Text" && textOf(n) === s)[0]!.props.style);
    };
    expect(text({ label: "Keys", value: "Tab ⌃C", monoValue: true }, "Tab ⌃C")).toMatchObject({ fontFamily: themeStub.mono, fontSize: 13, color: stubColors.textMuted });
    expect(text({ label: "localhost:5173", value: "/", monoLabel: true }, "localhost:5173")).toMatchObject({ fontFamily: themeStub.monoMedium, fontSize: 13, color: stubColors.textBright });
    expect(text({ label: "Access", value: "Can run commands" }, "Can run commands")).toMatchObject({ fontFamily: "ui400", color: stubColors.textMuted });
    expect(text({ label: "localhost:5173", value: "/" }, "localhost:5173").fontFamily).toBe("ui500");
  });
  const long = "Aurora Borealis Midnight Variant with Extra Contrast for Late Ni…";
  const valueOf = (source: typeof rows) => {
    const tree = render({ type: source.NavRow, props: { label: "Theme", value: long, onPress: () => {}, children: [] } });
    return findAll(tree, (n) => n.type === "Text" && textOf(n) === long)[0]!;
  };
  it("keeps the label and chevron beside a long value: one line that shrinks, at most 58 %", () => {
    const value = valueOf(rows);
    expect(value.props.numberOfLines).toBe(1);
    expect(flat(value.props.style)).toMatchObject({ flexShrink: 1, maxWidth: "58%" });
  });
  it("negative control: a value that cannot shrink is caught", () => {
    const loose = load("ui/Rows.tsx", uiDeps("ios", { "expo-router": { useRouter: router } }), (s) =>
      s.replace('value: { flexShrink: 1, maxWidth: "58%", ', "value: { "),
    ) as typeof rows;
    expect(flat(valueOf(loose).props.style).flexShrink).toBeUndefined();
  });
});

describe("the switch, the chosen row, icon tile, segments, header buttons and page ground", () => {
  const deps = () => uiDeps("ios", { "expo-router": { useRouter: router } });
  const rows = load("ui/Rows.tsx", deps()) as {
    Toggle: (p: object) => unknown;
    SwitchRow: (p: object) => unknown;
    SettingsPage: (p: object) => unknown;
    ChoiceRow: (p: object) => unknown;
  };
  it("draws a 44 × 28 track with a square 22 pt thumb that slides 16: filled with the accent when on, an outline when off", () => {
    const track = (on: boolean) => render({ type: rows.Toggle, props: { on, children: [] } }) as Node;
    for (const on of [true, false]) {
      const t = track(on);
      expect(flat(t.props.style)).toMatchObject({ width: 44, height: 28, borderRadius: 6, borderWidth: 1, borderColor: on ? stubColors.accent : stubColors.textMuted });
      expect(flat(t.props.style).backgroundColor).toBe(on ? stubColors.accent : undefined);
      const knob = flat((t.props.children[0] as Node).props.style);
      expect(knob).toMatchObject({ width: 22, height: 22, borderRadius: 4, backgroundColor: on ? stubColors.onAccent : stubColors.textMuted });
      expect(knob.transform).toEqual([{ translateX: on ? 16 : 0 }]);
    }
  });
  it("marks the chosen row with a check in the accent at its end; the others draw nothing there", () => {
    const row = (selected: boolean) => render({ type: rows.ChoiceRow, props: { label: "Failures", selected, onSelect: () => {}, children: [] } }) as Node;
    const on = row(true);
    expect([on.props.accessibilityRole, (on.props.accessibilityState as { checked: boolean }).checked]).toEqual(["radio", true]);
    const kids = (on.props.children as unknown[]).flat().filter(Boolean) as Node[];
    expect(kids.at(-1)).toMatchObject({ type: "Icon", props: { name: "check", size: 20, color: stubColors.accent } });
    expect(flat(on.props.style).backgroundColor).toBeUndefined();
    expect(findAll(row(false), (n) => n.type === "Icon")).toHaveLength(0);
    expect(textOf(on)).toBe("Failures");
  });
  it("draws the segments 44 pt tall with no band, the chosen one on the sheet's ground with a hairline and the accent's words", () => {
    const { Segmented } = load("ui/Rows.tsx", deps()) as { Segmented: (p: object) => unknown };
    const tree = render({ type: Segmented, props: { label: "Notify", value: "a", options: [{ value: "a", label: "Night" }, { value: "b", label: "Day" }], onChange: () => {}, children: [] } }) as Node;
    expect(flat(tree.props.style).backgroundColor).toBeUndefined();
    const [on, off] = findAll(tree, (n) => n.props.accessibilityRole === "radio");
    expect(flat(on!.props.style)).toMatchObject({ minHeight: 44, borderRadius: 8, backgroundColor: stubColors.segmentOn, borderColor: stubColors.hairline });
    expect(flat(off!.props.style)).toMatchObject({ minHeight: 44, borderColor: "transparent" });
    expect(flat(off!.props.style).backgroundColor).toBeUndefined();
    const word = (n: Node) => flat(findAll(n, (t) => t.type === "Text")[0]!.props.style);
    expect(word(on!)).toMatchObject({ color: stubColors.accent, fontSize: 14 });
    expect(word(off!)).toMatchObject({ color: stubColors.textMuted, fontSize: 14 });
    // the accessibility text sizes: one under the other, but many short ones (`byLabel`) shrink in their row
    const big = load("ui/Rows.tsx", uiDeps("ios", { "expo-router": { useRouter: router }, "./theme": { ...themeStub, useStacked: () => true } })) as { Segmented: (p: object) => unknown };
    const at = (byLabel: boolean) => flat((render({ type: big.Segmented, props: { label: "Notify", value: "a", options: [], onChange: () => {}, byLabel, children: [] } }) as Node).props.style).flexDirection;
    expect([at(false), at(true), flat(tree.props.style).flexDirection]).toEqual(["column", "row", "row"]);
  });
  it("a switch row is one switch to a screen reader and draws the drawn switch, not the system's", () => {
    const row = render({ type: rows.SwitchRow, props: { label: "App lock", detail: "Face ID", value: true, onChange: () => {}, children: [] } }) as Node;
    expect([row.props.accessibilityRole, row.props.accessibilityState]).toEqual(["switch", { checked: true, disabled: false }]);
    expect(findAll(row, (n) => n.type === "Switch")).toHaveLength(0);
    expect(findAll(row, (n) => flat(n.props.style).width === 44 && flat(n.props.style).height === 28)).toHaveLength(1);
    // This pane's switches are the same rows; the pane draws no switch of its own
    const sheet = readFileSync(new URL("../src/app/this-pane.tsx", import.meta.url), "utf8");
    expect(sheet.match(/<SwitchRow\b/g)).toHaveLength(1);
    expect(readFileSync(new URL("../src/app/host/[key]/pane/[id].tsx", import.meta.url), "utf8")).not.toContain("<Toggle");
  });
  it("puts a settings page on the page's ground under one hairline, its rows from edge to edge, groups 28 pt apart, captions in the margin", () => {
    const tree = render({ type: rows.SettingsPage, props: { title: "Settings", children: [] } }) as Node;
    expect(flat(tree.props.style).backgroundColor).toBe(stubColors.bg);
    const scroll = findAll(tree, (n) => n.type === "ScrollView")[0]!;
    expect(flat(scroll.props.style).backgroundColor).toBe(stubColors.bg);
    const body = flat((scroll.props.children[0] as Node).props.style);
    expect([body.paddingTop, body.paddingHorizontal, body.gap]).toEqual([20, 20, 28]);
    expect(findAll(tree, (n) => flat(n.props.style).borderBottomWidth === 1)).toHaveLength(1);
    const { PageGroup } = load("ui/Rows.tsx", deps()) as { PageGroup: (p: object) => unknown };
    const group = render({ type: PageGroup, props: { title: "Computers", children: [] } }) as Node;
    const caption = findAll(group, (n) => n.props.accessibilityRole === "header")[0]!;
    expect(flat(caption.props.style)).toMatchObject({ fontFamily: "ui500", fontSize: 14, color: stubColors.textMuted });
    // the rows reach back over the page's 20 pt
    expect(findAll(group, (n) => flat(n.props.style).marginHorizontal === -20)).toHaveLength(1);
  });
  it("draws a header button as a 44 pt target with no fill, and a filled one 36 pt, corner 8, 44 to the touch", () => {
    const { IconButton } = load("ui/Screen.tsx", uiDeps("ios")) as { IconButton: (p: object) => unknown };
    const bare = render({ type: IconButton, props: { icon: "settings", label: "Settings", onPress: () => {}, children: [] } }) as Node;
    expect(flat(bare.props.style)).toMatchObject({ width: 44, height: 44 });
    expect(flat(bare.props.style).backgroundColor).toBeUndefined();
    expect(findAll(bare, (n) => n.type === "Icon")[0]!.props).toMatchObject({ size: 20, color: stubColors.textMuted });
    const b = render({ type: IconButton, props: { filled: true, icon: "back", label: "Back", onPress: () => {}, children: [] } }) as Node;
    expect(flat(b.props.style)).toMatchObject({ width: 36, height: 36, borderRadius: 8, backgroundColor: stubColors.surface });
    expect(b.props.hitSlop).toBe(4);
    expect(findAll(b, (n) => n.type === "Icon")[0]!.props).toMatchObject({ size: 18, color: stubColors.textBright });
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
  const SHEETS = ["ai-limits", "attach", "block", "chips", "confirm", "connection", "diff", "local-page", "new", "new-pane", "new-tab", "pane-chips", "switch-computer", "this-pane", "usage", "whats-new"];
  // the root page keeps its large title; Settings' pages draw PageHeader through SettingsPage
  const PAGE_VIA = { "app/index.tsx": "FirstRun", "app/settings.tsx": "SettingsPage", "app/settings-ntfy.tsx": "SettingsPage", "app/computer.tsx": "SettingsPage", "app/appearance.tsx": "SettingsPage", "app/speed.tsx": "SettingsPage", "app/control-keys.tsx": "SettingsPage", "app/notifications.tsx": "SettingsPage", "app/about.tsx": "SettingsPage", "app/diagnostics.tsx": "SettingsPage" } as Record<string, string>;
  it("pages draw PageHeader, sheets SheetHeader", () => {
    for (const r of routes) {
      const name = r.slice(4, -4);
      const text = src(r);
      // R1's pushed pages (Computers, Connection) draw SettingsPage's PageHeader
      if (name === "connection") expect(src("ui/ConnectionPage.tsx")).toContain("<SettingsPage");
      // All tabs (the old Tabs and Panes routes) is one sheet; a computer's old page leads to it
      else if (name === "tabs" || name === "panes") expect(text, r).toContain('<AllTabs mode="sheet" />');
      else if (name === "host/[key]/index") expect(text, r).toContain('<Redirect href={{ pathname: "/tabs", params: { key } }} />');
      else if (name === "computers") expect(text, r).toContain("<SettingsPage");
      // the New sheet (the old New tab and New pane routes land on it)
      else if (["new", "new-tab", "new-pane"].includes(name)) expect(text, r).toContain("<NewSheet");
      // the sheet's body is shared with This Pane, which shows it as a page of its own
      else if (name === "ai-limits") expect([text, src("ui/AiLimitsSheet.tsx")]).toEqual([expect.stringContaining("<AiLimitsSheet"), expect.stringContaining("<SheetFrame")]);
      else if (["attach", "block", "confirm", "whats-new", "local-page", "usage", "switch-computer"].includes(name)) expect(text, r).toContain("<SheetFrame");
      // This pane (the old pane-chips route lands on it)
      else if (name === "this-pane") expect(text, r).toContain('<SheetFrame board="thisPane"');
      else if (name === "pane-chips") expect(text, r).toContain("<ThisPaneScreen />");
      // every chip menu is one SheetFrame (the ChangeFolder … TimeOnTab boards)
      else if (name === "chips") expect([text, src("ui/ChipSheet.tsx")], r).toEqual([expect.stringContaining("<ChipSheet"), expect.stringMatching(/<SheetFrame\s+board="folder"/)]);
      else if (SHEETS.includes(name)) expect(text, r).toContain("<SheetHeader");
      else expect(text, r).toContain(PAGE_VIA[r] ? `<${PAGE_VIA[r]}` : "<PageHeader");
    }
    expect(src("ui/SheetFrame.tsx")).toContain("<SheetHeader");
    expect(src("ui/NewSheet.tsx")).toContain("<SheetFrame");
    expect(src("ui/Rows.tsx")).toContain("<PageHeader");
  });
  it("Tabs closes with its sheet header's ✕ (Home draws none); Diagnostics has the app's header, not the system's", () => {
    expect(src("ui/AllTabs.tsx")).toMatch(/<SheetHeader\s+title="Tabs"\s+onClose=\{close\}/);
    // Home's title (the Home render): Rift's mark, then "Tabs", a header, no ✕
    expect(src("ui/Home.tsx")).toMatch(/\{stacked \? null : <TitleMark \/>\}\s*<Text style=\{styles\.title\} accessibilityRole="header"[^>]*>\s*Tabs\s*<\/Text>/);
    expect(src("ui/Home.tsx")).toContain("title: { ...font.title, color: colors.textBright");
    expect(src("app/_layout.tsx")).toContain('name="diagnostics" options={{ headerShown: false');
  });
  it("destructive actions are red, never the needs-you orange", () => {
    // Close Pane and Close Tab are the last rows of the ⋯ menu, in red words
    expect(src("ui/MoreMenu.tsx")).toMatch(/label="Close Tab" destructive/);
    expect(src("app/this-pane.tsx")).not.toContain("Close…");
    expect(src("app/computer.tsx")).toContain('<NavRow destructive label="Remove this computer"');
    expect(src("app/control-keys.tsx")).not.toContain("colors.warning");
    expect(src("app/settings-ntfy.tsx")).toContain('<NavRow destructive label="New topic"');
  });
  it("Paste link and Pair sit on the bg under the header's chrome, as Settings does", () => {
    for (const page of ["app/add.tsx", "app/pair.tsx"]) {
      expect(src(page), page).toContain("fill: { flex: 1, backgroundColor: colors.bg },");
      expect(src(page), page).toContain("<PageHeader");
    }
  });
  it("a selection draws in the theme's selection colour on a program's screen", () => {
    // the screen's: the core draws it in the palette's selection slot, which is the theme's own
    // (the pane's palette is the theme's raw tokens, `terminalPalette`)
    expect(src("ui/StreamTerminal.tsx")).toContain("palette={colors.term}");
    expect(src("terminal.ts")).toMatch(/\[\s*theme\.fg,\s*theme\.bg,\s*theme\.accent,\s*theme\.text_dim,\s*theme\.selection,/);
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
  it("the ring at work turns all the way round without end; a legend's and the other marks hold still", () => {
    const started: object[] = [];
    class Value { setValue() {} interpolate(o: object) { return o; } }
    const Animated = { View: "Animated.View", Value, timing: (_v: unknown, o: object) => o, loop: (o: object) => ({ start: () => started.push(o), stop() {} }) };
    const native = uiDeps("ios")["react-native"] as object;
    const react = uiDeps("ios")["react"] as object;
    const mount = (reduce: boolean, props: object) => {
      started.length = 0;
      const { StatusMark } = load("ui/StatusMark.tsx", uiDeps("ios", {
        "react": { ...react, useEffect: (f: () => void) => void f(), useState: (v: unknown) => [typeof v === "function" ? (v as () => unknown)() : v, () => undefined] },
        "react-native": { ...native, Animated, Easing: { linear: "linear" } },
        "./useReduceMotion": { useReduceMotion: () => reduce },
      })) as { StatusMark: (p: object) => unknown };
      return render({ type: StatusMark, props: { ...props, children: [] } }) as Node;
    };
    const ring = mount(false, { kind: "working", size: 16 });
    expect(ring.type).toBe("Animated.View");
    expect(flat(ring.props.style)).toMatchObject({ width: 16, height: 16, transform: [{ rotate: { outputRange: ["0deg", "360deg"] } }] });
    expect(started).toMatchObject([{ toValue: 1, easing: "linear", useNativeDriver: true }]);
    mount(true, { kind: "working" });
    expect(started).toEqual([]);
    for (const p of [{ kind: "working", still: true }, { kind: "needs" }, { kind: "failed" }, { kind: "idle" }]) {
      expect(mount(false, p).type).not.toBe("Animated.View");
      expect(started).toEqual([]);
    }
  });
});
