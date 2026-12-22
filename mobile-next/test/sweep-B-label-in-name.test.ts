import { readdirSync, readFileSync, statSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { join, relative } from "node:path";
import { describe, expect, it } from "vitest";

// The class "a spoken name without the visible words" (label in name, WCAG 2.5.3): a Button whose
// accessibilityLabel replaces its label says something a voice-control user cannot read off the
// screen ("No" for the "No, say why" answer). The spoken name carries the visible words: every
// word of a string in `label` and every helper `label` calls is in `accessibilityLabel` too.
describe("the class: a spoken name without the visible words", () => {
  const src = fileURLToPath(new URL("../src", import.meta.url));
  const files: string[] = [];
  const walk = (dir: string) => {
    for (const f of readdirSync(dir)) {
      const p = join(dir, f);
      if (statSync(p).isDirectory()) walk(p);
      else if (f.endsWith(".tsx")) files.push(p);
    }
  };
  walk(src);
  // a prop's value: a "string" or a {…} expression up to its balanced brace
  const prop = (body: string, name: string): string | null => {
    const m = new RegExp(`(?:^|\\s)${name}=`).exec(body);
    if (!m) return null;
    let i = m.index + m[0].length;
    if (body[i] === '"') return body.slice(i, body.indexOf('"', i + 1) + 1);
    let depth = 0;
    const start = i;
    for (; i < body.length; i++) {
      if (body[i] === "{") depth++;
      else if (body[i] === "}" && --depth === 0) return body.slice(start, i + 1);
    }
    return null;
  };
  // what a label shows: its words (strings with a letter, template interpolations taken out) and the helpers it calls
  const shown = (expr: string) => {
    const strings = [...expr.matchAll(/"([^"]*)"|`([^`]*)`/g)].map((m) => (m[1] ?? m[2] ?? "").replace(/\$\{[^}]*\}/g, " ").replace(/[…·]/g, " ").trim());
    const words = strings.filter((s) => /[a-z]/i.test(s));
    const calls = [...expr.matchAll(/\b([a-zA-Z_]\w*)\(/g)].map((m) => m[1]!);
    return { words, calls };
  };
  // toggles keep one name and say their state (accessibilityState): the name of the action, not its state's wording
  const ALLOWED = ["ui/BlockCards.tsx: Notifies when done"];

  it("every Button's accessibilityLabel holds the words its label shows", () => {
    const hits: string[] = [];
    for (const f of files) {
      const text = readFileSync(f, "utf8");
      for (const m of text.matchAll(/<Button\b([\s\S]*?)\/>/g)) {
        const body = m[1]!;
        const label = prop(body, "label");
        const spoken = prop(body, "accessibilityLabel");
        if (!label || !spoken) continue;
        const said = spoken.toLowerCase();
        const { words, calls } = shown(label);
        for (const w of words) {
          // each visible word, in the spoken name (case aside)
          const missing = w.toLowerCase().split(/\s+/).filter((x) => x && !said.includes(x.replace(/[^a-z0-9]/gi, "")));
          const hit = `${relative(src, f)}: ${w}`;
          if (missing.length && !ALLOWED.includes(hit)) hits.push(`${hit} (spoken: ${spoken.slice(0, 80)})`);
        }
        for (const c of calls) if (!spoken.includes(`${c}(`)) hits.push(`${relative(src, f)}: ${c}() shown, not spoken (spoken: ${spoken.slice(0, 80)})`);
      }
    }
    expect(hits).toEqual([]);
  });
});

// The same answer named two ways: the reply box's head said "3 · No" under a button that said
// "No, say why". Since R8 an option is shown in Claude's own words, through optionText only (its
// key hint cut), in the one component both the pane's card and the Answer page draw it with.
describe("the class: an answer shown by its raw words beside its button's name", () => {
  it("the question's options are shown only through optionText, in AskOptions.tsx alone", () => {
    const shownRaw = /`[^`]*\$\{(choice|c|w\.choices\[[^\]]*\])\}[^`]*`|\{\s*(choice|c)\s*\}(?!\s*\))|label=\{c(\.trim\(\))?\}/;
    for (const f of ["ui/AskOptions.tsx", "ui/AskCard.tsx", "app/answer.tsx"]) {
      const text = readFileSync(new URL(`../src/${f}`, import.meta.url), "utf8");
      // spoken words (labels, hints) may name the program's own answer; shown ones may not
      const raw = text.split("\n").filter((l) => shownRaw.test(l) && !/accessibility(Label|Hint)=/.test(l));
      expect(raw, f).toEqual([]);
    }
    expect(readFileSync(new URL("../src/ui/AskOptions.tsx", import.meta.url), "utf8")).toContain("label={optionText(c)}");
    // neither surface draws its own option rows
    for (const f of ["ui/AskCard.tsx", "app/answer.tsx"]) expect(readFileSync(new URL(`../src/${f}`, import.meta.url), "utf8"), f).not.toMatch(/<AskOption\b|w\.choices\.map/);
  });
});

// The class "Reduce Motion read once": an animation that runs as long as its screen does (the
// loading pulse, the working mark) follows the setting while it runs, so turning Reduce Motion on
// stops it there and then. Only a one-shot animation (the 2 s splash) may read it once.
describe("the class: Reduce Motion read once by an ongoing animation", () => {
  it("every file reading Reduce Motion follows its changes", () => {
    const src = fileURLToPath(new URL("../src", import.meta.url));
    const files: string[] = [];
    const walk = (dir: string) => {
      for (const f of readdirSync(dir)) {
        const p = join(dir, f);
        if (statSync(p).isDirectory()) walk(p);
        else if (/\.tsx?$/.test(f)) files.push(p);
      }
    };
    walk(src);
    const ONE_SHOT = ["ui/Splash.tsx"];
    const once = files
      .filter((f) => readFileSync(f, "utf8").includes("isReduceMotionEnabled"))
      .map((f) => relative(src, f))
      .filter((f) => !ONE_SHOT.includes(f) && !readFileSync(join(src, f), "utf8").includes('"reduceMotionChanged"'));
    expect(once).toEqual([]);
  });
});

// The board's status-bar band (54 pt) kept where there is no status bar: on its side a shell's pane
// kept 50 pt empty over its header, a seventh of a 375 pt landscape screen. Only full-screen
// programs dropped it. On its side every pane starts under the real safe area.
describe("the class: the boards' status-bar band on a screen on its side", () => {
  it("the pane's top padding is the safe area alone whenever the window is on its side", () => {
    const text = readFileSync(new URL("../src/app/host/[key]/pane/[id].tsx", import.meta.url), "utf8");
    expect(text).toMatch(/const onSide = winWidth > winHeight;/);
    // through the one home (ui/Screen.tsx statusBand: the safe area, 4 pt at least, on its side)
    expect(text).toMatch(/const topPad = statusBand\(insets\.top, onSide, 50\);/);
  });
});

// The class "one spoken name for every item's control": each waiting message's ✕ said "Don’t send
// it", so Voice Control and the rotor listed two equal buttons. A control drawn per item of a list
// names its item. Scan: a constant accessibilityLabel within a `.map((…` item; the listed ones sit
// outside the item (the list's own control) and were checked by hand.
describe("the class: one spoken name for every item's control", () => {
  it("no constant label inside a list item", () => {
    const src = fileURLToPath(new URL("../src", import.meta.url));
    const files: string[] = [];
    const walk = (dir: string) => {
      for (const f of readdirSync(dir)) {
        const p = join(dir, f);
        if (statSync(p).isDirectory()) walk(p);
        else if (f.endsWith(".tsx")) files.push(p);
      }
    };
    walk(src);
    const OUTSIDE = new Set([
      "app/appearance.tsx: Follow",
      "app/control-keys.tsx: Arrows, always first",
      "app/control-keys.tsx: fn, always last",
      "app/index.tsx: Loading",
      "ui/ArrowNub.tsx: Arrows",
      "ui/Composer.tsx: Send",
      "ui/Composer.tsx: Sending",
      "ui/Composer.tsx: Stop",
      "ui/KeyPanel.tsx: Show the keyboard",
      "ui/NewSheet.tsx: Browse…",
    ]);
    const hits = new Set<string>();
    for (const f of files) {
      const lines = readFileSync(f, "utf8").split("\n");
      lines.forEach((l, i) => {
        if (!/\.map\(\(/.test(l)) return;
        for (const near of lines.slice(i, i + 25)) {
          const m = /accessibilityLabel="([^"]+)"/.exec(near);
          if (m) hits.add(`${relative(src, f)}: ${m[1]}`);
        }
      });
    }
    expect([...hits].filter((h) => !OUTSIDE.has(h))).toEqual([]);
  });
});
