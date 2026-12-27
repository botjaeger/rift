import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { needYou } from "../src/ui/needYou";

// Class "a count's verb not agreeing with its number": "1 need you" on the lock screen, "4 needs you"
// on Computers (sweep A, D10/D11). Every count of what needs you goes through one helper.

const root = fileURLToPath(new URL("..", import.meta.url));
const files = (dir: string, ext: RegExp): string[] =>
  readdirSync(join(root, dir)).flatMap((n) => {
    const p = join(dir, n);
    if (n === "build" || n === "node_modules") return [];
    return statSync(join(root, p)).isDirectory() ? files(p, ext) : ext.test(n) ? [p] : [];
  });

describe("what needs you, counted", () => {
  it("1 needs you, 0 and 2 and 12 need you", () => {
    expect(needYou(1)).toBe("1 needs you");
    expect(needYou(0)).toBe("0 need you");
    expect(needYou(2)).toBe("2 need you");
    expect(needYou(12)).toBe("12 need you");
  });

  it("no other place builds the count by hand (TypeScript and Swift)", () => {
    const ts = [...files("src", /\.tsx?$/), ...files("modules", /\.tsx?$/)].filter((f) => !f.endsWith("ui/needYou.ts"));
    const swift = [...files("modules", /\.swift$/), ...files("targets", /\.swift$/)];
    const hand = (f: string) => {
      const text = readFileSync(join(root, f), "utf8")
        .split("\n")
        .filter((l) => !/^\s*(\/\/|\*|\/\*)/.test(l))
        // the widget's own helper, held to this one below
        .filter((l) => !l.includes('n == 1 ? "1 needs you" : "\\(n) need you"'))
        .join("\n");
      return /(\$\{[^}]*\}|\\\([^)]*\)) needs? you\b/.test(text);
    };
    expect([...ts, ...swift].filter(hand)).toEqual([]);
  });

  it("the Live Activity counts the questions", () => {
    const widget = readFileSync(join(root, "targets/RiftLive/RiftLiveWidget.swift"), "utf8");
    expect(widget).toContain('n == 1 ? "1 question waiting" : "\\(n) questions waiting"');
    expect(widget).toContain("Text(questions(s.need))");
  });
});
