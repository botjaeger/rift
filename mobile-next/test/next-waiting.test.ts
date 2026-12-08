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
const docked = (o: Parameters<typeof card>[0] = {}) => {
  const { AskCard } = card(o);
  return render({ type: AskCard, props: { hostKey: "A", paneId: 31, waiting: w, program: "claude", onSay: vi.fn(), children: [] } });
};
const buttons = (tree: unknown) => findAll(tree, (n) => n.type === "Pressable" && n.props.accessibilityRole === "button");
const said = (n: Node) => findAll(n, (t) => t.type === "Text" && !t.props.accessibilityElementsHidden).map(textOf).join("");

describe("the question card over the command line (PaneAsk)", () => {
  const tree = docked();
  const root = (Array.isArray(tree) ? tree[0] : tree) as Node;

  it("is one amber block (`.ask`): who asks, the question under it in mono, then the answers; no sheet header, keys or diff", () => {
    expect(flat(root.props.style)).toMatchObject({ backgroundColor: stubColors.askGround, borderRadius: 10, padding: 12 });
    expect(flat(root.props.style).borderTopLeftRadius).toBeUndefined();
    const head = buttons(tree)[0]!;
    expect(textOf(head)).toBe("Claude Code asksCreate file docs/json.md?");
    const [who, question] = findAll(head, (n) => n.type === "Text").map((n) => flat(n.props.style));
    expect(who).toMatchObject({ color: stubColors.warning, fontSize: 13.5 });
    expect(question).toMatchObject({ fontFamily: "mono", color: stubColors.textBright, fontSize: 12.5 });
    expect(findAll(tree, (n) => n.props.accessibilityRole === "header")).toHaveLength(0);
    expect(findAll(tree, (n) => n.props.accessibilityLabel === "Escape")).toHaveLength(0);
    expect(findAll(tree, (n) => n.props.accessibilityLabel === "Fold the question")).toHaveLength(0);
  });

  it("puts the three answers side by side, the first primary, No saying why", () => {
    const answers = buttons(tree).slice(1);
    // the board's `1  Yes`: the program's number, then the answer, in small buttons
    expect(answers.map(said)).toEqual(["1  Yes", "2  Yes, this session", "3  No, say why"]);
    for (const b of answers) expect(flat(b.props.style)).toMatchObject({ minHeight: 34 });
    // the first is the primary button (filled in the accent, the shared kit's Button)
    expect(answers.map((b) => flat(b.props.style).backgroundColor)).toEqual([stubColors.accent, stubColors.surface, stubColors.surface]);
    for (const b of answers) expect(flat(b.props.style)).toMatchObject({ flexGrow: 1, flexBasis: "auto" });
    const row = findAll(tree, (n) => n.type === "ScrollView")[0]!;
    expect(flat(row.props.contentContainerStyle)).toMatchObject({ flexDirection: "row", flexWrap: "wrap" });
  });

  it("opens the whole question (its lines, a diff) on the answer page from the question line", () => {
    const push = vi.fn();
    const head = buttons(docked({ push }))[0]!;
    (head.props.onPress as () => void)();
    expect(push).toHaveBeenCalledWith({ pathname: "/answer", params: { key: "A", pane: "31", from: "pane" } });
  });

  it("No, say why opens the reply box in its place", () => {
    const set = vi.fn();
    // the card's second state is `replying`: catch its setter
    let i = 0;
    const useState = (initial: unknown) => [typeof initial === "function" ? (initial as () => unknown)() : initial, i++ === 0 ? set : () => {}];
    const no = buttons(docked({ useState })).find((b) => said(b) === "3  No, say why")!;
    (no.props.onPress as () => void)();
    expect(set).toHaveBeenCalledWith(true);
    const reply = docked({ edit: (s) => s.replace("const [replying, setReplyingState] = useState(false);", "const [replying, setReplyingState] = useState(true);") });
    expect(textOf(reply)).toContain("3 · No, say why");
    expect(findAll(reply, (n) => n.type === "TextInput")).toHaveLength(1);
    expect(findAll(reply, (n) => n.props.accessibilityLabel === "Back to the answers")).toHaveLength(1);
  });
});

describe("the docked question at the largest text sizes leaves the output its room", () => {
  const big = docked({ fontScale: 3.1 });
  it("caps the question line's size and lines", () => {
    const line = findAll(big, (n) => n.type === "Text" && textOf(n).startsWith("Claude Code asks"))[0]!;
    expect(line.props).toMatchObject({ maxFontSizeMultiplier: 1.35, numberOfLines: 1 });
    const question = findAll(big, (n) => n.type === "Text" && textOf(n) === "Create file docs/json.md?")[0]!;
    expect(question.props).toMatchObject({ maxFontSizeMultiplier: 1.35, numberOfLines: 3 });
  });
  it("stacks the answers full width, their words capped, in a box that scrolls past a third of the screen", () => {
    const { ANSWER_FONT_SCALE } = card();
    const answers = buttons(big).slice(1);
    for (const b of answers) {
      expect(flat(b.props.style).flexBasis).toBe("100%");
      for (const t of findAll(b, (n) => n.type === "Text")) expect(t.props.maxFontSizeMultiplier).toBe(ANSWER_FONT_SCALE);
    }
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
    expect(flat(button.props.style)).toMatchObject({ borderRadius: 10, borderColor: stubColors.hairline, backgroundColor: stubColors.surface });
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
    expect(pane).toContain("const shownComposer = asking && replying ? null : composer;");
    expect(pane).toContain('hint={asking ? "Or type an answer" : ownKeys ? "Type to the program" : undefined}');
    expect(pane).toContain("askCard: { paddingHorizontal: 12, paddingTop: 8, paddingBottom: 6 },");
  });
  it("reads the next one again at the tap, so a question answered meanwhile is never opened", () => {
    expect(pane).toMatch(/const goNext = \(\) => \{[\s\S]*?nextWaiting\(fleet\.state\.hosts,[\s\S]*?if \(!n\) return;[\s\S]*?router\.replace/);
  });
});
