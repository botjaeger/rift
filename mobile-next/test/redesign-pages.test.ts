import { describe, expect, it, vi } from "vitest";
import * as connStatus from "../src/ui/connStatus";
import * as now from "../src/now";
import * as paneView from "../src/paneView";
import * as answer from "../src/answer";
import type { ConnState } from "../src/protocol/client";
import type { Waiting } from "../src/protocol/types";
import { stubColors } from "./helpers/themeStub";
import { findAll, flat, load, render, textOf, uiDeps } from "./helpers/render";

// The redesign's page contents (the New Screen and New Sheets boards), run as the
// app's own modules: props in, the rendered words, roles and handlers out. Pixels stay device checks.

const NOW = Date.UTC(2026, 10, 6, 12);

const conn = (over: Partial<ConnState>): ConnState =>
  ({
    status: "open",
    path: { kind: "lan", address: "192.168.1.15:7878" },
    paths: [],
    attempt: 0,
    error: null,
    failure: null,
    retryAt: null,
    retryInMs: null,
    since: null,
    closing: null,
    ...over,
  }) as ConnState;

const tab = (index: number, title: string) => ({ index, title, active: index === 0, panes: [{ id: index + 10, active: true, cwd: null, job: null, last_command: null, last_exit: null }] });

const host = (key: string, name: string, c: ConnState, extra: object = {}) => ({
  record: { key, name, addresses: [], permission: "operate", pairedAt: "2026-11-03T09:00:00Z" },
  conn: c,
  gateway: null,
  welcome: null,
  windows: c.status === "open" ? [{ pid: 1, background: false, tabs: [tab(0, "project1"), tab(1, "project2")] }] : [],
  topology: c.status === "open",
  notice: null,
  lastSeen: null,
  ...extra,
});

describe("Connection sheet: the standard header and Test again", () => {
  const retry = vi.fn();
  const sheet = (c: ConnState) => {
    const deps = uiDeps("ios", {
      "expo-router": { useRouter: () => ({ back: vi.fn(), replace: vi.fn(), canGoBack: () => true }) },
      "@/runtime": { fleet: { retry }, useApp: () => ({ hosts: [host("A", "studio-mac", c)] }), useLock: () => ({ locked: false, covered: false }) },
      "@/stores": { replacedPairing: () => false },
      "./connStatus": connStatus,
      "./useNow": { useNow: () => NOW },
      "./paneLoad": { paneSteps: () => ({ steps: [], hint: null }) },
      "./PaneLoading": { PaneSteps: "PaneSteps" },
    });
    const { ConnectionSheet } = load("ui/ConnectionSheet.tsx", deps) as { ConnectionSheet: (p: object) => unknown };
    return render({ type: ConnectionSheet, props: { hostKey: "A", children: [] } });
  };
  const buttons = (tree: unknown) => findAll(tree, (n) => n.props.accessibilityRole === "button").map((n) => n.props.accessibilityLabel);

  it("has the sheet header (title, where, ✕)", () => {
    const tree = sheet(conn({}));
    // the sheet's title, then the PATHS caption (the Connection board)
    expect(findAll(tree, (n) => n.props.accessibilityRole === "header").map(textOf)).toEqual(["Connection", "Paths"]);
    expect(buttons(tree)).toContain("Close");
  });
  it("offers Test again while connected, which tries this network first", () => {
    const tree = sheet(conn({}));
    expect(buttons(tree)).toContain("Test again");
    expect(buttons(tree)).not.toContain("Try again now");
    const test = findAll(tree, (n) => n.props.accessibilityLabel === "Test again")[0]!;
    (test.props.onPress as () => void)();
    expect(retry).toHaveBeenCalledWith("A", { lanFirst: true });
  });
  it("offers Try again now when it cannot reach it", () => {
    const tree = sheet(conn({ status: "failed", failure: "gave_up", attempt: 5, path: null }));
    expect(buttons(tree)).toContain("Try again now");
    expect(buttons(tree)).not.toContain("Test again");
  });
});

describe("Agent question: the program named, buttons that say what happens, Tell it why", () => {
  const w: Waiting = { kind: "choice", prompt: "Make this edit to notes.txt?", choices: ["Yes", "Yes, and don't ask again this session", "No, and tell Claude what to do differently"], context: [], numbered: true } as unknown as Waiting;
  const card = (replying: boolean) => {
    const deps = uiDeps("ios", {
      "@/ui/useActionScope": { useActionScope: () => ({ capture: () => () => true }) },
      "@/answer": answer,
      "@/lock": { needsAuthBeforeRun: () => false },
      "@/paneView": paneView,
      "@/runtime": { authenticate: vi.fn(), fleet: { answer: vi.fn(), sendKeys: vi.fn(), waitingSince: () => null }, useApp: () => ({ settings: {} }) },
      "./useNow": { useNow: () => NOW },
      "./paneLoad": { paneSteps: () => ({ steps: [], hint: null }) },
      "./PaneLoading": { PaneSteps: "PaneSteps" },
      "./PromptText": { PromptText: "PromptText" },
      "expo-router": { useRouter: () => ({ back: vi.fn(), replace: vi.fn(), canGoBack: () => true }) },
      "react-native": { ...(uiDeps("ios")["react-native"] as object), AccessibilityInfo: {}, Keyboard: { dismiss() {} }, useWindowDimensions: () => ({ width: 390, height: 844 }) },
    });
    // the reply state is the card's own; a fixture opens it by its first value
    const { AskCard } = load("ui/AskCard.tsx", deps, (s) => (replying ? s.replace("const [replying, setReplyingState] = useState(false);", "const [replying, setReplyingState] = useState(true);") : s)) as {
      AskCard: (p: object) => unknown;
    };
    return render({ type: AskCard, props: { hostKey: "A", paneId: 31, waiting: w, program: "claude", where: "project4", bottomInset: 0, onSay: vi.fn(), children: [] } });
  };

  it("names the program and its question on one line (the switcher says where and since when)", () => {
    const tree = card(false);
    const text = textOf(tree);
    // the PaneAsk board: who asks, the question under it
    expect(findAll(tree, (n) => n.type === "Text").map(textOf).slice(0, 2)).toEqual(["Claude Code asks", "Make this edit to notes.txt?"]);
    expect(text).not.toContain("project4 · ");
  });
  it("says on each button what it does, after the number the program keys it with; No opens the field for why", () => {
    const buttons = findAll(card(false), (n) => n.props.accessibilityRole === "button");
    const labels = buttons.map((b) => textOf(b));
    // the board's `1  Yes`: the number, then the answer; "No, say why" (decided, everywhere)
    expect(labels).toEqual(expect.arrayContaining(["1  Yes", "2  Yes, this session", "3  No, say why"]));
    expect(labels).not.toContain("3  No…");
    // a reader hears the whole entry
    expect(buttons.find((b) => textOf(b) === "3  No, say why")!.props.accessibilityLabel).toBe("No, say why");
  });
  it("No, say why: the reply box in the question's place, the bone send beside it, ✕ back to the answers", () => {
    const tree = card(true);
    expect(textOf(tree)).toContain("3 · No, say why");
    expect(textOf(tree)).not.toContain("Make this edit to notes.txt?");
    const send = findAll(tree, (n) => n.props.accessibilityRole === "button" && n.props.accessibilityLabel === "Send No, and tell Claude what to do differently");
    expect(send).toHaveLength(1);
    expect(flat(send[0]!.props.style).backgroundColor).toBe(stubColors.bone);
    expect(findAll(tree, (n) => n.props.accessibilityLabel === "Back to the answers")).toHaveLength(1);
  });
});

describe("Computers: a summary line in words, never chips; an unreachable computer's line", () => {
  it("reads the counts as one line, what needs you first", () => {
    const rows = [{ kind: "idle" }, { kind: "working" }, { kind: "needs" }, { kind: "failed" }, { kind: "idle" }] as const;
    expect(now.homeSummary(rows).map((p) => p.text).join(" · ")).toBe("1 needs you · 1 working · 1 failed · 2 idle");
  });
  it("an old pairing that cannot be reached says when it was last seen and when it was paired", () => {
    const line = connStatus.hostLine(conn({ status: "failed", failure: "gave_up", attempt: 5, path: null }), NOW, null, NOW - 2 * 3_600_000);
    expect(`${line.text} · ${connStatus.pairedText("2026-11-03T09:00:00Z", NOW)}`).toBe("Can’t reach it · last seen 2 h ago · paired 3 Nov");
    expect(line.retry).toBe(true);
  });
});

describe("Sheets say it in words", () => {
  it("the New sheet's tiles say where each start runs, or what it is when the folder is unknown", async () => {
    const { tileLine, PROGRAMS } = await import("../src/launch");
    expect(PROGRAMS.map((p) => tileLine(p, "/Users/me/code/project1"))).toEqual(["starts in project1", "starts in project1", "starts in project1", "starts in project1"]);
    expect(PROGRAMS.map((p) => tileLine(p, null))).toEqual(["Runs claude", "Runs codex", "Runs opencode", "A plain shell"]);
  });
  it("a block's status is in words", () => {
    expect(paneView.sheetChip({ state: "done", exit: 1 } as never).text).toBe("✕ Failed with 1");
  });
});

