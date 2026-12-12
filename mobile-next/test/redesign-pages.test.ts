import { describe, expect, it, vi } from "vitest";
import * as connStatus from "../src/ui/connStatus";
import * as paneView from "../src/paneView";
import * as answer from "../src/answer";
import type { ConnState } from "../src/protocol/client";
import type { Waiting } from "../src/protocol/types";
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

describe("Connection page: R1's header and Test again", () => {
  const retry = vi.fn();
  const sheet = (c: ConnState) => {
    const deps = uiDeps("ios", {
      "expo-router": { useRouter: () => ({ back: vi.fn(), replace: vi.fn(), canGoBack: () => true }) },
      "@/runtime": { fleet: { retry, speed: () => null }, useApp: () => ({ hosts: [host("A", "studio-mac", c)] }), useLock: () => ({ locked: false, covered: false }) },
      "@/stores": { replacedPairing: () => false },
      "@/computers": { roundTrip: () => null },
      "@/protocol/speed": { summarize: () => null },
      "./connStatus": connStatus,
      "./useNow": { useNow: () => NOW },
      "./paneLoad": { paneSteps: () => ({ steps: [], hint: null }) },
      "./PaneLoading": { PaneSteps: "PaneSteps" },
    });
    const { ConnectionPage } = load("ui/ConnectionPage.tsx", deps) as { ConnectionPage: (p: object) => unknown };
    return render({ type: ConnectionPage, props: { hostKey: "A", children: [] } });
  };
  const buttons = (tree: unknown) => findAll(tree, (n) => n.props.accessibilityRole === "button").map((n) => n.props.accessibilityLabel);

  it("has R1's page header (the round ‹, the title, the computer under it), no Done", () => {
    const tree = sheet(conn({}));
    // the page's title, then the Connected caption over the paths
    expect(findAll(tree, (n) => n.props.accessibilityRole === "header").map(textOf)).toEqual(["Connection", "Connected"]);
    expect(buttons(tree)).toContain("Back");
    expect(buttons(tree)).not.toContain("Done");
  });
  it("offers Test again while connected, which tries this network first", () => {
    const tree = sheet(conn({}));
    expect(buttons(tree)).toContain("Test again");
    expect(buttons(tree)).not.toContain("Try again");
    const test = findAll(tree, (n) => n.props.accessibilityLabel === "Test again")[0]!;
    (test.props.onPress as () => void)();
    expect(retry).toHaveBeenCalledWith("A", { lanFirst: true });
  });
  it("offers Try again (R10: exactly) when it cannot reach it", () => {
    const tree = sheet(conn({ status: "failed", failure: "gave_up", attempt: 5, path: null }));
    expect(buttons(tree)).toContain("Try again");
    expect(buttons(tree)).not.toContain("Test again");
  });
});

describe("Agent question: the program named, Claude's own options, its field for what to do instead (R8)", () => {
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
    // the reply state is AskChoices' own; a fixture opens it by its first value
    if (replying) deps["./AskOptions"] = load("ui/AskOptions.tsx", deps, (s) => s.replace("useState(initialReply && replyAt !== null)", "useState(replyAt !== null)"));
    const { AskCard } = load("ui/AskCard.tsx", deps) as { AskCard: (p: object) => unknown };
    return render({ type: AskCard, props: { hostKey: "A", paneId: 31, waiting: w, program: "claude", onSay: vi.fn(), children: [] } });
  };

  it("names the program and its question (the switcher says where and since when)", () => {
    const tree = card(false);
    expect(findAll(tree, (n) => n.type === "Text").map(textOf).slice(0, 2)).toEqual(["Claude Code asks", "Make this edit to notes.txt?"]);
  });
  it("shows each option in Claude's words after its number; a reader hears both", () => {
    const options = findAll(card(false), (n) => n.props.accessibilityRole === "button").slice(1);
    expect(options.map((b) => b.props.accessibilityLabel)).toEqual(["1, Yes", "2, Yes, and don't ask again this session", "3, No, and tell Claude what to do differently"]);
    expect(options[2]!.props.accessibilityHint).toBe("Opens a field to tell Claude what to do instead");
  });
  it("option 3 chosen: the field under it ('Tell Claude what to do differently…') and its round send, the question still there", () => {
    const tree = card(true);
    expect(textOf(tree)).toContain("Make this edit to notes.txt?");
    const field = findAll(tree, (n) => n.type === "TextInput");
    expect(field).toHaveLength(1);
    expect(field[0]!.props.placeholder).toBe("Tell Claude what to do differently…");
    const send = findAll(tree, (n) => n.props.accessibilityRole === "button" && n.props.accessibilityLabel === "Send No, and tell Claude what to do differently");
    expect(send).toHaveLength(1);
    expect(flat(send[0]!.props.style)).toMatchObject({ width: 44, height: 44, borderRadius: 22 });
    // the field sits right under option 3, after it in the tree and before nothing else
    const labels = findAll(tree, (n) => n.props.accessibilityRole === "button").map((b) => b.props.accessibilityLabel);
    expect(labels.indexOf("Send No, and tell Claude what to do differently")).toBe(labels.indexOf("3, No, and tell Claude what to do differently") + 1);
  });
});

describe("Computers: an unreachable computer's line", () => {
  it("a computer that cannot be reached says when it was last seen", () => {
    const line = connStatus.hostLine(conn({ status: "failed", failure: "gave_up", attempt: 5, path: null }), NOW, null, NOW - 2 * 3_600_000);
    expect(line.text).toBe("Can’t reach it · last seen 2 h ago");
    expect(line.retry).toBe(true);
  });
});

describe("Sheets say it in words", () => {
  // sweep D 2026-12-11: "shell · interactive" beside "agent · MacBook Pro", two patterns on one row
  it("the New tab sheet's tiles say what each one starts and where, in one pattern", async () => {
    const { tileLine, PROGRAMS } = await import("../src/launch");
    expect(PROGRAMS.map((p) => tileLine(p, "MacBook Pro"))).toEqual(["shell · MacBook Pro", "agent · MacBook Pro"]);
    expect(PROGRAMS.map((p) => tileLine(p, "MacBook Pro", "pnpm dev"))).toEqual(["shell · runs pnpm dev", "agent · MacBook Pro"]);
    // every tile, every case: "<kind> · <detail>"
    for (const run of [null, "ls"]) for (const p of PROGRAMS) expect(tileLine(p, "MacBook Pro", run)).toMatch(/^(shell|agent) · \S/);
  });
});

