import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import { describe, expect, it } from "vitest";

// Batch 9, Look and Settings: the flat 2026 look as a source rule. No control draws a rim, a
// highlight or a bevel (the palette's `rim` and `glassRim` stay for the terminal's own lines and
// the themes, never on a control); captions are sentence case (R10), never set in capitals by a
// style; every Pressable says what it is to VoiceOver, or leaves it to an element around it.

const SRC = join(__dirname, "..", "src");

function sources(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) return sources(path);
    return /\.tsx?$/.test(name) ? [path] : [];
  });
}

const files = sources(SRC).map((path) => ({ path: relative(SRC, path), text: readFileSync(path, "utf8") }));

/** The opening tag of each `<Pressable` in `text`: up to its first `>` outside braces (not `=>`). */
export function pressableTags(text: string): string[] {
  const tags: string[] = [];
  for (const m of text.matchAll(/<Pressable\b/g)) {
    let i = m.index + m[0].length;
    let depth = 0;
    for (; i < text.length; i++) {
      const c = text[i];
      if (c === "{") depth++;
      else if (c === "}") depth--;
      else if (c === ">" && depth === 0 && text[i - 1] !== "=") break;
    }
    tags.push(text.slice(m.index, i + 1));
  }
  return tags;
}

// a role given as a prop, or in a spread (a toggle's role and state, Screen.tsx `toggleA11y`)
const hasRole = (tag: string) => /accessibilityRole[=:]|\brole=|accessible=\{false\}/.test(tag);

describe("Look and Settings: source rules", () => {
  it("draws no rim, highlight or bevel on a control (9.1)", () => {
    const offenders = files.filter((f) => /colors\.(rim|glassRim|highlight|bevel)\b/.test(f.text)).map((f) => f.path);
    expect(offenders).toEqual([]);
  });

  it("sets no caption in capitals (R10)", () => {
    const offenders = files.filter((f) => /textTransform:\s*["']uppercase["']/.test(f.text)).map((f) => f.path);
    expect(offenders).toEqual([]);
  });

  it("gives every Pressable a role, or hides it inside an element that has one", () => {
    const offenders = files.flatMap((f) => pressableTags(f.text).filter((t) => !hasRole(t)).map((t) => `${f.path}: ${t.slice(0, 80)}`));
    expect(offenders).toEqual([]);
  });

  // negative controls: the scans find what they look for
  it("the scans catch a rim, capitals and a Pressable with no role", () => {
    expect(/colors\.(rim|glassRim|highlight|bevel)\b/.test("borderColor: colors.rim")).toBe(true);
    expect(/textTransform:\s*["']uppercase["']/.test('{ textTransform: "uppercase" }')).toBe(true);
    const tags = pressableTags('<Pressable onPress={() => go(a > b)} style={({ pressed }) => [s]}><Text /></Pressable>');
    expect(tags).toHaveLength(1);
    expect(hasRole(tags[0]!)).toBe(false);
    expect(hasRole('<Pressable accessibilityRole="button">')).toBe(true);
    expect(files.length).toBeGreaterThan(100);
  });
});
