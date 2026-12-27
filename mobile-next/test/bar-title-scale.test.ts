import { readdirSync, readFileSync, statSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

// A bar's title shares its row with fixed-size round buttons: it grows with the system's text size
// only up to TEXT_FONT_SCALE (200%), or at the accessibility sizes the computer's name was cut to
// "Ale…" and "Portals" broke mid-word.
describe("the class: a bar's title grows past its row with the system's text size", () => {
  const files: string[] = [];
  const walk = (dir: string) => {
    for (const f of readdirSync(dir)) {
      const p = join(dir, f);
      if (statSync(p).isDirectory()) walk(p);
      else if (/\.tsx$/.test(f)) files.push(p);
    }
  };
  walk(fileURLToPath(new URL("../src", import.meta.url)));
  const tags = files.flatMap((f) => [...readFileSync(f, "utf8").matchAll(/<Text\b[^>]*>/g)].map((m) => ({ f, tag: m[0] })));
  const capped = /maxFontSizeMultiplier=\{CONTROL_FONT_SCALE\}/;
  // everything but the pane's header and the key row grows to 200% (theme.ts TEXT_FONT_SCALE)
  const grows = /maxFontSizeMultiplier=\{TEXT_FONT_SCALE\}/;

  it("every one-line header is capped", () => {
    // a one-line header is a bar's: the page's and a sheet's (ChevronTitle; All tabs, the root, draws one too)
    const headers = tags.filter((t) => t.tag.includes('accessibilityRole="header"') && t.tag.includes("numberOfLines={1}"));
    expect(headers.length).toBeGreaterThanOrEqual(1);
    for (const h of headers) expect(h.tag, h.f).toMatch(grows);
  });

  it("the pane's top bar (its rows, the pill and the chips) is capped", () => {
    // the pill, its chips, Back's badge, what is wrong while offline, the compact line, "Desktop is active"
    const top = tags.filter((t) => t.f.endsWith("ui/TabBar.tsx"));
    expect(top.length).toBeGreaterThan(8);
    for (const t of top) expect(t.tag, t.f).toMatch(capped);
    // the command line keeps no chips of its own
    expect(tags.filter((t) => t.f.endsWith("ui/Composer.tsx") && /styles\.promptChipText/.test(t.tag))).toEqual([]);
  });

  it("Tabs: a row's name and folder take a second line at the accessibility sizes; a pane button's number and +N are capped", () => {
    const at = (style: string) => tags.filter((t) => t.f.endsWith("ui/AllTabs.tsx") && new RegExp(`style=\\{\\[?styles\\.${style}\\b`).test(t.tag));
    for (const style of ["name", "folder"]) {
      expect(at(style), style).toHaveLength(1);
      expect(at(style)[0]!.tag, style).toContain("numberOfLines={stacked ? 2 : 1}");
    }
    const capped1 = tags.filter((t) => t.f.endsWith("ui/AllTabs.tsx") && /styles\.(chipNumber|more)\b/.test(t.tag));
    expect(capped1).toHaveLength(2);
    for (const t of capped1) expect(t.tag, t.f).toMatch(grows);
  });

  it("a menu never runs past the screen: it has a most height and its rows scroll", () => {
    const menus = files.flatMap((f) => {
      const src = readFileSync(f, "utf8");
      return [...src.matchAll(/<View accessibilityRole="menu"[^>]*>\s*(?:\{\/\*[^]*?\*\/\}\s*)?(<\w+)/g)].map((m) => ({ f, tag: m[0], first: m[1] }));
    });
    // none left (the computer menu and the pane's ⋯ menu became the All tabs and This pane
    // sheets); a menu added later is held to it
    expect(menus.length).toBe(0);
    for (const m of menus) {
      expect(m.tag, m.f).toContain("maxHeight");
      expect(m.tag, m.f).toContain("styles.menuWide");
      expect(m.first, m.f).toBe("<ScrollView");
    }
  });

  it("a switch goes under its row's words at the accessibility sizes: beside them it broke them mid-word", () => {
    const uses = files.flatMap((f) => (readFileSync(f, "utf8").match(/.*<Toggle on=.*/g) ?? []).map((line) => ({ f, line })));
    // the settings row's (This pane's switches are settings rows), beside and under
    expect(uses.length).toBe(2);
    for (const u of uses) expect(u.line, u.f).toMatch(/\{stacked \? (<Toggle on=\{\w+\} under \/> : null|null : <Toggle on=\{\w+\} \/>)\}/);
  });

  it("the class: text in a fixed-height control is capped, or it is cut in half at the accessibility sizes", () => {
    const misses: string[] = [];
    let controls = 0;
    for (const f of files) {
      const src = readFileSync(f, "utf8");
      // a style of a fixed height that holds text: `name: { ... height: 32 ...` (not minHeight, not a dot)
      const fixed = [...src.matchAll(/^\s+(\w+): \{[^}]*?[^\w]height: ([A-Z_]+|\d+)[^}]*\}/gm)]
        .filter((m) => !/^(\d+)$/.test(m[2]!) || Number(m[2]) >= 28)
        // the viewfinder's corners and the splash's cursor hold no text
        .filter((m) => !/^(corner|cursor)$/.test(m[1]!))
        .map((m) => m[1]!);
      for (const name of fixed) {
        // each element styled with it, through its closing tag
        for (const m of src.matchAll(new RegExp(`<(Pressable|View)\\b(?:[^>]|=>)*?styles\\.${name}\\b(?:[^>]|=>)*>`, "g"))) {
          const close = src.indexOf(`</${m[1]}>`, m.index!);
          const body = src.slice(m.index!, close);
          const texts = body.match(/<Text\b[^>]*>/g) ?? [];
          if (texts.length > 0) controls++;
          for (const t of texts) if (!capped.test(t)) misses.push(`${f.split("/src/")[1]} ${name}: ${t}`);
        }
      }
    }
    expect(controls).toBeGreaterThanOrEqual(6);
    expect(misses).toEqual([]);
  });

  it("a bar's subtitle is capped as its title: the page's and the sheet's", () => {
    const page = tags.filter((t) => t.f.endsWith("ui/Screen.tsx") && t.tag.includes("styles.headerSubtitle"));
    expect(page.length).toBe(1);
    expect(page[0]!.tag).toMatch(grows);
    const sheet = readFileSync(files.find((f) => f.endsWith("ui/SheetHeader.tsx"))!, "utf8");
    const at = sheet.indexOf("styles.subtitle,");
    expect(at).toBeGreaterThan(0);
    expect(sheet.slice(at, sheet.indexOf(">", sheet.indexOf("ellipsizeMode", at)))).toMatch(grows);
  });

  it("a row's value goes under its label at the accessibility sizes: beside it the label broke mid-word", () => {
    const rows = readFileSync(files.find((f) => f.endsWith("ui/Rows.tsx"))!, "utf8");
    for (const name of ["NavRow"]) {
      const body = rows.slice(rows.indexOf(`export function ${name}(`), rows.indexOf("\n}\n", rows.indexOf(`export function ${name}(`)));
      expect(body, name).toContain("const stacked = useStacked();");
      expect(body, name).toContain("stacked && styles.valueUnder");
      expect(body, name).toContain("{stacked ? shown : null}");
      expect(body, name).toContain("{stacked ? null : shown}");
    }
  });

  it("a name in a card or menu wraps at the accessibility sizes instead of being cut to a few letters", () => {
    const at = (file: string, style: RegExp) => tags.filter((t) => t.f.endsWith(file) && style.test(t.tag));
    const names = at("ui/Home.tsx", /styles\.messageTitle\}/);
    expect(names.length).toBe(1);
    for (const t of names) expect(t.tag, t.f).not.toContain("numberOfLines");
  });

  it("the class: a row that turns into a column at the accessibility sizes is drawn anew when it turns back (its action was pushed off the screen)", () => {
    // AllTabsHostStates: after AX5 and back, the header kept its column widths and Try again sat past the edge
    const views = files.flatMap((f) => [...readFileSync(f, "utf8").matchAll(/<View\b[^>]*stacked && styles\.\w+Stacked\b[^>]*>/g)].map((m) => ({ f, tag: m[0] })));
    expect(views.length).toBeGreaterThanOrEqual(2);
    for (const v of views) expect(v.tag, v.f).toMatch(/key=\{.*stacked \? "stacked" : "row"/);
  });

  it("the class: a height of N text lines grows with the text size, or it cuts a line in half (the running card at AX5)", () => {
    // every `maxHeight`/`height` worked out from a line height: scaled by the system's text size
    const sized = files.flatMap((f) =>
      [...readFileSync(f, "utf8").matchAll(/\b(?:maxHeight|height): ([^,}]*\b(?:lineHeight|LINE_H)\b[^,}]*)/g)].map((m) => ({ f, expr: m[1]! })),
    );
    for (const s of sized) expect(s.expr, s.f).toMatch(/\b(?:fontScale|textScale)\b/);
  });
});
