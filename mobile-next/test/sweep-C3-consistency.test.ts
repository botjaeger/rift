import { readFileSync, readdirSync, statSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

// Sweep C (2026-12-11): one action, one control, one label everywhere (R9, R10, R5), as classes
// over every screen's source, so a new screen that goes its own way fails here.

const root = fileURLToPath(new URL("../src/", import.meta.url));
const files = (dir: string): string[] =>
  readdirSync(dir).flatMap((f) => {
    const p = join(dir, f);
    return statSync(p).isDirectory() ? files(p) : /\.tsx?$/.test(f) ? [p] : [];
  });
const screens = [...files(join(root, "app")), ...files(join(root, "ui"))].map((p) => ({ name: p.slice(root.length), src: readFileSync(p, "utf8") }));

describe("the class: one action worded two ways (R10)", () => {
  it("retrying is “Try again” exactly: no “Try now”, “Try again now”, “Retry” or “Reconnect” on a control", () => {
    const off: string[] = [];
    for (const { name, src } of screens)
      for (const m of src.matchAll(/\b(?:label=|action: |action=)(?:\{\s*)?["'`]([^"'`]*)["'`]/g)) {
        const label = m[1]!;
        if ((/^Try again/.test(label) && label !== "Try again") || /^(Retry|Reconnect|Try now)\b/.test(label)) off.push(`${name}: ${label}`);
      }
    expect(off).toEqual([]);
  });
});

describe("the class: a row's value in its own face (R9)", () => {
  it("every row value style is JetBrains Mono, never Geist", () => {
    const off: string[] = [];
    for (const { name, src } of screens)
      for (const m of src.matchAll(/^\s+value: \{([^}]*)\}/gm)) if (/fontFamily: ui\(/.test(m[1]!)) off.push(name);
    expect(off).toEqual([]);
  });
});

describe("the class: one rename control (the Computer page's Name row)", () => {
  it("every name edited in place ends with the pencil, never a › (a › opens a page)", () => {
    const named = screens.filter(({ src }) => /accessibilityLabel="(Name|This phone's name)"/.test(src));
    expect(named.map((f) => f.name).sort()).toEqual(["app/computer.tsx", "app/settings.tsx"]);
    for (const { name, src } of named) {
      const row = src.slice(src.search(/accessibilityLabel="(Name|This phone's name)"/));
      const end = row.indexOf("</Pressable>");
      expect(row.slice(0, end), name).toContain('name="edit"');
      expect(row.slice(0, end), name).not.toContain('name="forward"');
    }
  });
});

describe("the class: red words for what did not fail (R5)", () => {
  it("an ErrorText (red, announced at once) only ever holds an error, a refusal or a notice", () => {
    const off: string[] = [];
    for (const { name, src } of screens)
      for (const m of src.matchAll(/<ErrorText[^>]*>\s*\{([^}]+)\}\s*<\/ErrorText>/g))
        if (!/error|notice|refused|failure|message/i.test(m[1]!)) off.push(`${name}: ${m[1]}`);
    expect(off).toEqual([]);
  });
});

describe("the class: a value cut beside its label at the accessibility text sizes", () => {
  it("every rename row puts the name under its label when stacked (useStacked), as the value rows do", () => {
    for (const f of ["app/computer.tsx", "app/settings.tsx"]) {
      const src = screens.find((s) => s.name === f)!.src;
      expect(src, f).toContain("const stacked = useStacked();");
      expect(src, f).toMatch(/stacked \? (styles\.nameUnder|<View style=\{styles\.nameUnder\})/);
    }
  });
  it("a NavRow's value wraps under its label when stacked (System, Paired cut to “macOS · R…”); a path keeps one line", () => {
    const rows = screens.find((s) => s.name === "ui/Rows.tsx")!.src;
    expect(rows).toContain("numberOfLines={stacked && !path ? undefined : 1}");
  });
});
