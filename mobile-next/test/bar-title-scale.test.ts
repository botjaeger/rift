import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

// A bar's title shares its row with fixed-size round buttons: it grows with the system's text size
// only up to CONTROL_FONT_SCALE, or at the accessibility sizes the computer's name was cut to
// "Jar…" and "Portals" broke mid-word.
describe("the class: a bar's title grows past its row with the system's text size", () => {
  const files: string[] = [];
  const walk = (dir: string) => {
    for (const f of readdirSync(dir)) {
      const p = join(dir, f);
      if (statSync(p).isDirectory()) walk(p);
      else if (/\.tsx$/.test(f)) files.push(p);
    }
  };
  walk(new URL("../src", import.meta.url).pathname);
  const tags = files.flatMap((f) => [...readFileSync(f, "utf8").matchAll(/<Text\b[^>]*>/g)].map((m) => ({ f, tag: m[0] })));
  const capped = /maxFontSizeMultiplier=\{CONTROL_FONT_SCALE\}/;

  it("every one-line header is capped", () => {
    // a one-line header is a bar's: the page's, a sheet's, Portals'
    const headers = tags.filter((t) => t.tag.includes('accessibilityRole="header"') && t.tag.includes("numberOfLines={1}"));
    expect(headers.length).toBeGreaterThanOrEqual(3);
    for (const h of headers) expect(h.tag, h.f).toMatch(capped);
  });

  it("the pane's header and its tab row are capped", () => {
    const bar = (file: string) => tags.filter((t) => t.f.endsWith(file) && /styles\.(title|metaText)\b/.test(t.tag));
    const pane = bar("pane/[id].tsx").filter((t) => /styles\.title\b/.test(t.tag));
    const tabRow = bar("ui/TabBar.tsx");
    expect(pane.length).toBe(1);
    expect(tabRow.length).toBe(2);
    for (const t of [...pane, ...tabRow]) expect(t.tag, t.f).toMatch(capped);
  });

  it("a fixed-height list row's text is capped: past it the title and its line did not fit 62 pt", () => {
    const row = tags.filter((t) => t.f.endsWith("ui/ListRow.tsx"));
    expect(row.length).toBe(3);
    for (const t of row) expect(t.tag, t.f).toMatch(capped);
    const count = tags.filter((t) => t.f.endsWith("app/tabs.tsx") && t.tag.includes("styles.panesText"));
    expect(count.length).toBe(1);
    expect(count[0]!.tag).toMatch(capped);
  });

  it("a menu never runs past the screen: it has a most height and its rows scroll", () => {
    const menus = files.flatMap((f) => {
      const src = readFileSync(f, "utf8");
      return [...src.matchAll(/<View accessibilityRole="menu"[^>]*>\s*(?:\{\/\*[^]*?\*\/\}\s*)?(<\w+)/g)].map((m) => ({ f, tag: m[0], first: m[1] }));
    });
    // the computer menu and the pane's ⋯ menu
    expect(menus.length).toBe(2);
    for (const m of menus) {
      expect(m.tag, m.f).toContain("maxHeight");
      expect(m.tag, m.f).toContain("styles.menuWide");
      expect(m.first, m.f).toBe("<ScrollView");
    }
  });

  it("a switch goes under its row's words at the accessibility sizes: beside them it broke them mid-word", () => {
    const uses = files.flatMap((f) => (readFileSync(f, "utf8").match(/.*<Toggle on=.*/g) ?? []).map((line) => ({ f, line })));
    // the settings row's and the ⋯ menu's, each beside and under
    expect(uses.length).toBe(4);
    for (const u of uses) expect(u.line, u.f).toMatch(/\{stacked \? (<Toggle on=\{\w+\} under \/> : null|null : <Toggle on=\{\w+\} \/>)\}/);
  });

  it("the ⋯ menu's rows drop their icons at the accessibility sizes: the words take the width", () => {
    const icons = files
      .filter((f) => /pane\/\[id\]\.tsx$|ui\/TextSizeMenu\.tsx$/.test(f))
      .flatMap((f) => (readFileSync(f, "utf8").match(/.*<Icon name=\S+ size=\{20\} color=\{colors\.text\} \/>.*/g) ?? []).map((line) => ({ f, line })));
    // MenuItem's, MenuSwitch's, Text size's
    expect(icons.length).toBe(3);
    for (const i of icons) expect(i.line, i.f).toMatch(/\{stacked \? null : <Icon/);
  });

  it("the class: text in a fixed-height control is capped, or it is cut in half at the accessibility sizes", () => {
    const misses: string[] = [];
    let controls = 0;
    for (const f of files) {
      const src = readFileSync(f, "utf8");
      // a style of a fixed height that holds text: `name: { ... height: 32 ...` (not minHeight, not a dot)
      const fixed = [...src.matchAll(/^\s+(\w+): \{[^}]*?[^\w]height: ([A-Z_]+|\d+)[^}]*\}/gm)]
        .filter((m) => !/^(\d+)$/.test(m[2]!) || Number(m[2]) >= 28)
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
    expect(page[0]!.tag).toMatch(capped);
    const sheet = readFileSync(files.find((f) => f.endsWith("ui/SheetHeader.tsx"))!, "utf8");
    const at = sheet.indexOf("styles.subtitle,");
    expect(at).toBeGreaterThan(0);
    expect(sheet.slice(at, sheet.indexOf(">", sheet.indexOf("ellipsizeMode", at)))).toMatch(capped);
  });

  it("a row's value goes under its label at the accessibility sizes: beside it the label broke mid-word", () => {
    const rows = readFileSync(files.find((f) => f.endsWith("ui/Rows.tsx"))!, "utf8");
    for (const name of ["ValueRow", "NavRow"]) {
      const body = rows.slice(rows.indexOf(`export function ${name}(`), rows.indexOf("\n}\n", rows.indexOf(`export function ${name}(`)));
      expect(body, name).toContain("const stacked = useStacked();");
      expect(body, name).toContain("stacked && styles.valueUnder");
      expect(body, name).toContain("{stacked ? shown : null}");
      expect(body, name).toContain("{stacked ? null : shown}");
    }
  });

  it("a name in a card or menu wraps at the accessibility sizes instead of being cut to a few letters", () => {
    const at = (file: string, style: RegExp) => tags.filter((t) => t.f.endsWith(file) && style.test(t.tag));
    const names = [...at("app/index.tsx", /styles\.(name|title)\}/), ...at("ui/HostTree.tsx", /styles\.tabTitle\}/), ...at("ui/ComputerMenu.tsx", /styles\.(title|hint)\}.*numberOfLines/)];
    expect(names.length).toBe(7);
    for (const t of names) expect(t.tag, t.f).toMatch(/numberOfLines=\{(stacked \? undefined : 1|lines)\}/);
  });
});
