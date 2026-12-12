import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

const SRC = join(__dirname, "../src");
const walk = (dir: string): string[] =>
  readdirSync(dir).flatMap((f) => {
    const p = join(dir, f);
    return statSync(p).isDirectory() ? walk(p) : p.endsWith(".tsx") ? [p] : [];
  });

describe("R3: a sheet that asks has Cancel / Run and no Done (sweep C2)", () => {
  it("every SheetFrame whose file holds a Cancel button turns its Done off", () => {
    const offenders = walk(SRC)
      .filter((f) => {
        const s = readFileSync(f, "utf8");
        return s.includes("<SheetFrame") && s.includes('label="Cancel"') && !/done=\{(false|!asking)\}/.test(s);
      })
      .map((f) => f.slice(SRC.length + 1));
    expect(offenders).toEqual([]);
  });

  it("New tab's Ask before running step drops Done; the plain New tab keeps it", () => {
    const s = readFileSync(join(SRC, "ui/NewSheet.tsx"), "utf8");
    expect(s).toContain("done={!asking}");
  });

  it("every Run / Cancel pair is a column, Run over Cancel: one layout for the one confirmation", () => {
    const pairs = walk(SRC).flatMap((f) => {
      const s = readFileSync(f, "utf8");
      return [...s.matchAll(/<SheetButtons([^>]*)>([\s\S]*?)<\/SheetButtons>/g)]
        .filter((m) => m[2]!.includes('label="Cancel"') && /label=\{?[^}]*"Run"/.test(m[2]!))
        .map((m) => ({ file: f.slice(SRC.length + 1), column: m[1]!.includes("column"), runFirst: m[2]!.indexOf('"Run') < m[2]!.indexOf('label="Cancel"') }));
    });
    expect(pairs.map((p) => p.file).sort()).toEqual(["app/confirm.tsx", "ui/NewSheet.tsx"]);
    for (const p of pairs) expect(p, p.file).toMatchObject({ column: true, runFirst: true });
  });
});
