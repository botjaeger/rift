import { readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import * as answer from "../src/answer";
import { nextWaiting, type HostView } from "../src/fleet";
import { switcherLine } from "../src/now";
import * as palette from "../src/ui/palette";
import * as paneView from "../src/paneView";
import type { Waiting } from "../src/protocol/types";
import { stubColors, themeStub } from "./helpers/themeStub";
import { findAll, flat, load, render, textOf, uiDeps, type Node } from "./helpers/render";

// Next waiting and the docked question (the UxAsk board): the selector's order, the Next row,
// the question in the dock with its answers, and their caps at the largest text sizes.

const ask = (prompt: string): Waiting =>
  ({ kind: "choice", prompt, choices: ["Yes", "Yes, allow all edits this session", "No, and tell Claude what to do"], context: [], numbered: true }) as unknown as Waiting;

const pane = (id: number, waiting?: Waiting) => ({ id, active: true, cwd: null, job: null, last_command: null, last_exit: null, ...(waiting ? { waiting } : {}) });
const tab = (index: number, title: string, panes: ReturnType<typeof pane>[]) => ({ index, title, active: false, panes });

const host = (key: string, tabs: ReturnType<typeof tab>[], status = "open") =>
  ({ record: { key, name: `${key}-mac` }, conn: { status }, windows: [{ pid: 1, background: false, tabs }] }) as unknown as HostView;

describe("nextWaiting", () => {
  it("is null when nothing else waits (the pane's own question does not count)", () => {
    const hosts = [host("A", [tab(0, "web", [pane(1, ask("Q1"))]), tab(1, "api", [pane(2)])])];
    expect(nextWaiting(hosts, { host: "A", pane: 1 }, () => 0)).toBeNull();
    expect(nextWaiting([], { host: "A", pane: 1 }, () => 0)).toBeNull();
  });

  it("goes oldest first across computers and counts every other one", () => {
    // five questions on two computers; the phone first saw them at these times
    const seen: Record<string, number> = { "A:1": 500, "A:2": 300, "A:3": 100, "B:7": 200, "B:8": 400 };
    const hosts = [
      host("A", [tab(0, "web", [pane(1, ask("Q1"))]), tab(1, "api", [pane(2, ask("Q2")), pane(3, ask("Q3"))])]),
      host("B", [tab(0, "docs", [pane(7, ask("Q7"))]), tab(1, "site", [pane(8, ask("Q8"))])]),
    ];
    const since = (h: string, p: number) => seen[`${h}:${p}`] ?? null;
    // from the newest: the oldest of the other four, A's pane 3
    expect(nextWaiting(hosts, { host: "A", pane: 1 }, since)).toEqual({ next: { host: "A", hostName: "A-mac", pane: 3, tab: "api" }, more: 4 });
    // from the oldest: the next oldest is on the other computer
    expect(nextWaiting(hosts, { host: "A", pane: 3 }, since)?.next).toMatchObject({ host: "B", pane: 7, tab: "docs" });
    // working through all five: each answered one leaves, the next is always the oldest left
    const order: number[] = [];
    let here = { host: "A", pane: 3 };
    const live = structuredClone(hosts) as HostView[];
    const drop = (h: string, p: number) => {
      for (const w of live.find((x) => x.record.key === h)!.windows) for (const t of w.tabs) for (const x of t.panes) if (x.id === p) delete (x as { waiting?: Waiting }).waiting;
    };
    for (;;) {
      order.push(here.pane);
      drop(here.host, here.pane);
      const n = nextWaiting(live, here, since);
      if (!n) break;
      here = { host: n.next.host, pane: n.next.pane };
    }
    expect(order).toEqual([3, 7, 2, 8, 1]);
  });

  it("puts a question not yet seen last and keeps the topology's order on a tie", () => {
    const hosts = [host("A", [tab(0, "web", [pane(1, ask("Q1"))]), tab(1, "api", [pane(2, ask("Q2"))]), tab(2, "cli", [pane(3, ask("Q3"))])])];
    const since = (_h: string, p: number) => (p === 2 ? null : 100);
    expect(nextWaiting(hosts, { host: "X", pane: 0 }, since)?.next.pane).toBe(1);
    expect(nextWaiting(hosts, { host: "A", pane: 1 }, since)?.next.pane).toBe(3);
  });

  it("never leads to one answered elsewhere, nor to a computer it cannot reach", () => {
    const hosts = [host("A", [tab(0, "web", [pane(1, ask("Q1"))]), tab(1, "api", [pane(2, ask("Q2"))])]), host("B", [tab(0, "docs", [pane(7, ask("Q7"))])], "failed")];
    expect(nextWaiting(hosts, { host: "A", pane: 1 }, () => 1)).toEqual({ next: { host: "A", hostName: "A-mac", pane: 2, tab: "api" }, more: 1 });
    // api answered at the desk: the next topology has no question there
    delete (hosts[0]!.windows[0]!.tabs[1]!.panes[0] as { waiting?: Waiting }).waiting;
    expect(nextWaiting(hosts, { host: "A", pane: 1 }, () => 1)).toBeNull();
  });
});

describe("the switcher says how long its question has waited", () => {
  it("Needs you · 2m · tab 2 of 7, and no time for a tab that does not ask", () => {
    const asking = tab(1, "project2", [pane(4, ask("Q"))]) as never;
    expect(switcherLine(asking, 2, 7, null, 2 * 60_000)).toBe("Needs you · 2m · tab 2 of 7");
    expect(switcherLine(asking, 2, 7)).toBe("Needs you · tab 2 of 7");
    expect(switcherLine(tab(0, "x", [pane(1)]) as never, 1, 7, null, 2 * 60_000)).toBe("tab 1 of 7");
  });
});

const card = (o: { fontScale?: number; edit?: (s: string) => string; push?: ReturnType<typeof vi.fn>; useState?: unknown } = {}) => {
  const push = o.push ?? vi.fn();
  const base = uiDeps("ios");
  const deps = uiDeps("ios", {
    ...(o.useState ? { react: { ...(base.react as object), useState: o.useState } } : {}),
    "@/ui/useActionScope": { useActionScope: () => ({ capture: () => () => true }) },
    "@/answer": answer,
    "@/lock": { needsAuthBeforeRun: () => false },
    "@/paneView": paneView,
    "@/runtime": { authenticate: vi.fn(), fleet: { answer: vi.fn(), sendKeys: vi.fn(), waitingSince: () => null }, useApp: () => ({ settings: {} }) },
    "./palette": palette,
    "./theme": { ...themeStub, useStacked: () => (o.fontScale ?? 1) >= 1.6 },
    "expo-router": { useRouter: () => ({ push, back: vi.fn(), replace: vi.fn(), canGoBack: () => true }) },
    "react-native": {
      ...(base["react-native"] as object),
      AccessibilityInfo: { announceForAccessibility() {} },
      Keyboard: { dismiss() {} },
      useWindowDimensions: () => ({ width: 402, height: 874, scale: 3, fontScale: o.fontScale ?? 1 }),
    },
  });
  return load("ui/AskCard.tsx", deps, o.edit) as {
    AskCard: (p: object) => unknown;
    NextRow: (p: object) => unknown;
    ANSWER_FONT_SCALE: number;
  };
};

const w = ask("Create file docs/json.md?");
// Claude Code's permission for a command (the Stitch Claude approval render): its heading and the
// command above "Do you want to proceed?", its own three options
const bash = {
  kind: "choice",
  prompt: "Do you want to proceed?",
  choices: ["Yes", "Yes, and don't ask again for git push commands in ~/code/api", "No, and tell Claude what to do differently (esc)"],
  selected: 0,
  numbered: true,
  context: ["Bash command", "  git push origin main", "  Push main to origin"],
} as Waiting;
const docked = (o: Parameters<typeof card>[0] & { waiting?: Waiting } = {}) => {
  const { AskCard } = card(o);
  return render({ type: AskCard, props: { hostKey: "A", paneId: 31, waiting: o.waiting ?? w, program: "claude", onSay: vi.fn(), children: [] } });
};
const buttons = (tree: unknown) => findAll(tree, (n) => n.type === "Pressable" && n.props.accessibilityRole === "button");
const said = (n: Node) => findAll(n, (t) => t.type === "Text" && !t.props.accessibilityElementsHidden).map(textOf).join("");

describe("the question card over the command line (the Stitch Claude approval render, R8)", () => {
  const tree = docked({ waiting: bash });
  const root = (Array.isArray(tree) ? tree[0] : tree) as Node;

  it("is one flat card: no rim, 14 pt corners, on the surface", () => {
    expect(flat(root.props.style)).toMatchObject({ backgroundColor: stubColors.surface, borderRadius: 14, padding: 14 });
    expect(flat(root.props.style).borderWidth).toBeUndefined();
    expect(findAll(tree, (n) => n.props.accessibilityRole === "header")).toHaveLength(0);
    expect(findAll(tree, (n) => n.props.accessibilityLabel === "Escape")).toHaveLength(0);
  });

  it("heads a permission with an amber dot, 'Claude needs your OK' and the tool, then the command in a code well", () => {
    const head = buttons(tree)[0]!;
    const texts = findAll(head, (n) => n.type === "Text");
    expect(texts.map(textOf)).toEqual(["Claude needs your OK", "Bash", "git push origin main"]);
    const [title, tool, command] = texts.map((n) => flat(n.props.style));
    expect(title).toMatchObject({ fontSize: 15, color: stubColors.textBright });
    expect(tool).toMatchObject({ fontFamily: "mono", color: stubColors.warning });
    expect(command).toMatchObject({ fontFamily: "mono", color: stubColors.textBright });
    const dot = findAll(head, (n) => n.type === "View" && flat(n.props.style).width === 8)[0]!;
    expect(flat(dot.props.style)).toMatchObject({ height: 8, borderRadius: 4, backgroundColor: stubColors.warning });
    // the well: the page's ground inside the card
    const well = findAll(head, (n) => n.type === "View" && flat(n.props.style).backgroundColor === stubColors.bg);
    expect(well).toHaveLength(1);
    expect(head.props.accessibilityLabel).toContain("Bash: git push origin main");
  });

  it("lists Claude's own options, numbered, full width, 44 pt, the first on the accent (R8)", () => {
    const options = buttons(tree).slice(1);
    expect(options.map(said)).toEqual(["1Yes", "2Yes, and don't ask again for git push commands in ~/code/api", "3No, and tell Claude what to do differently"]);
    for (const b of options) expect(flat(b.props.style)).toMatchObject({ minHeight: 44, borderRadius: 14 });
    expect(options.map((b) => flat(b.props.style).backgroundColor)).toEqual([stubColors.accent, stubColors.raised, stubColors.raised]);
    // a reader hears the number and the words
    expect(options.map((b) => b.props.accessibilityLabel)).toEqual(["1, Yes", "2, Yes, and don't ask again for git push commands in ~/code/api", "3, No, and tell Claude what to do differently"]);
    // no field until option 3 is chosen
    expect(findAll(tree, (n) => n.type === "TextInput")).toHaveLength(0);
  });

  it("a question that is no permission says who asks and shows its words", () => {
    const plain = docked();
    const head = buttons(plain)[0]!;
    expect(findAll(head, (n) => n.type === "Text").map(textOf)).toEqual(["Claude Code asks", "Create file docs/json.md?"]);
  });

  it("opens the whole question (its lines, a diff) on the answer page from the head", () => {
    const push = vi.fn();
    const head = buttons(docked({ push }))[0]!;
    (head.props.onPress as () => void)();
    expect(push).toHaveBeenCalledWith({ pathname: "/answer", params: { key: "A", pane: "31", from: "pane" } });
  });

  it("option 3 opens its field under it, saying who to tell", () => {
    const set = vi.fn();
    // AskChoices' first state is `replying`: catch its setter
    let i = 0;
    const useState = (initial: unknown) => [typeof initial === "function" ? (initial as () => unknown)() : initial, i++ === 2 ? set : () => {}];
    const no = buttons(docked({ useState, waiting: bash })).find((b) => said(b).startsWith("3"))!;
    (no.props.onPress as () => void)();
    expect(set).toHaveBeenCalledWith(true);
  });
});

describe("the docked question at the largest text sizes leaves the output its room", () => {
  const big = docked({ fontScale: 3.1, waiting: bash });
  it("caps the head's size and lines", () => {
    const title = findAll(big, (n) => n.type === "Text" && textOf(n) === "Claude needs your OK")[0]!;
    expect(title.props).toMatchObject({ maxFontSizeMultiplier: 1.35, numberOfLines: 1 });
    const command = findAll(big, (n) => n.type === "Text" && textOf(n) === "git push origin main")[0]!;
    expect(command.props).toMatchObject({ maxFontSizeMultiplier: 1.35, numberOfLines: 2 });
  });
  it("caps the options' words, in a box that scrolls past a third of the screen", () => {
    const { ANSWER_FONT_SCALE } = card();
    for (const b of buttons(big).slice(1)) for (const t of findAll(b, (n) => n.type === "Text")) expect(t.props.maxFontSizeMultiplier).toBe(ANSWER_FONT_SCALE);
    const box = findAll(big, (n) => n.type === "ScrollView")[0]!;
    expect(flat(box.props.style).maxHeight).toBe(Math.round(874 * 0.34));
  });
});
describe("the Next row", () => {
  const row = (more: number) => {
    const { NextRow } = card();
    const onPress = vi.fn();
    const tree = render({ type: NextRow, props: { next: { host: "B", hostName: "B-mac", pane: 7, tab: "api" }, more, onPress, children: [] } });
    return { tree, onPress };
  };
  it("says who asks next and how many wait, and one tap goes there", () => {
    const { tree, onPress } = row(1);
    expect(textOf(tree)).toBe("Then api asks · 1 more waitsNext ›");
    const button = tree as Node;
    expect(button.props.accessibilityLabel).toBe("Next: api on B-mac asks. 1 more waits");
    // `nextrow`: radius 10 on the surface with its line, Next › in amber
    expect(flat(button.props.style)).toMatchObject({ borderRadius: 10, backgroundColor: stubColors.surface });
    // flat 2026: no rim
    expect(flat(button.props.style).borderWidth).toBeUndefined();
    expect(flat(button.props.style).borderStyle).toBeUndefined();
    (button.props.onPress as () => void)();
    expect(onPress).toHaveBeenCalledOnce();
    expect(textOf(row(4).tree)).toContain("· 4 more wait");
  });
});

describe("the pane puts the question and Next over the command line", () => {
  const pane = readFileSync(new URL("../src/app/host/[key]/pane/[id].tsx", import.meta.url), "utf8");
  it("the question card, the Next row, then the command line, its field saying it takes an answer (PaneAsk)", () => {
    const at = (s: string) => {
      const i = pane.indexOf(s, pane.indexOf("const footer = ("));
      expect(i, s).toBeGreaterThan(0);
      return i;
    };
    expect(at("<AskCard ")).toBeLessThan(at("{nextRow ?"));
    expect(at("{nextRow ?")).toBeLessThan(at("{shownComposer}"));
    // No, say why's reply box stands in the command line's place (the PaneAskReply board)
    expect(pane).toContain("const shownComposer = findBar ?? (asking && replying ? null : composer);");
    expect(pane).toContain('hint={asking ? "Or type an answer" : ownKeys ? "Type to the program" : undefined}');
    expect(pane).toContain("askCard: { paddingHorizontal: 12, paddingTop: 8, paddingBottom: 6 },");
  });
  it("reads the next one again at the tap, so a question answered meanwhile is never opened", () => {
    expect(pane).toMatch(/const goNext = \(\) => \{[\s\S]*?nextWaiting\(fleet\.state\.hosts,[\s\S]*?if \(!n\) return;[\s\S]*?router\.replace/);
  });
});

// sweep B2 2026-12-11, class "A docked card hides the command line": on its side with the keyboard
// up the card's head and first answer filled the ~110 pt left, the command line behind the keyboard
describe("on its side with the keyboard up the question steps aside", () => {
  it("only then, and never while its own reply field is open", () => {
    const { askStepsAside } = card() as unknown as { askStepsAside: (o: { onSide: boolean; keyboard: boolean; replying: boolean }) => boolean };
    expect(askStepsAside({ onSide: true, keyboard: true, replying: false })).toBe(true);
    expect(askStepsAside({ onSide: true, keyboard: true, replying: true })).toBe(false);
    expect(askStepsAside({ onSide: true, keyboard: false, replying: false })).toBe(false);
    expect(askStepsAside({ onSide: false, keyboard: true, replying: false })).toBe(false);
    const pane = readFileSync(new URL("../src/app/host/[key]/pane/[id].tsx", import.meta.url), "utf8");
    expect(pane).toContain("{asking && waiting && !askStepsAside({ onSide, keyboard, replying }) ? (");
  });
});
