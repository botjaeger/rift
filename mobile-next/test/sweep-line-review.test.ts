import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import { describe, expect, it, vi } from "vitest";
import { rowDetail } from "../src/allTabs";
import type { Pane, Tab } from "../src/protocol/types";
import type { TabRow } from "../src/now";
import { findAll, load, render, uiDeps, type Node } from "./helpers/render";

// The line review of the Paper redesign: each class it found, over every file of src.

const SRC = join(__dirname, "../src");
const walk = (dir: string): string[] =>
  readdirSync(dir).flatMap((f) => {
    const p = join(dir, f);
    return statSync(p).isDirectory() ? walk(p) : /\.tsx?$/.test(p) ? [p] : [];
  });
/** The sources without their comments. */
const files = walk(SRC).map((p) => ({ path: relative(SRC, p), text: readFileSync(p, "utf8").replace(/\/\*[\s\S]*?\*\//g, "").replace(/(^|\s)\/\/.*$/gm, "") }));

describe("the class: a Modal is drawn over the lock screen", () => {
  it("every Modal closes when the app locks", () => {
    const modals = files.filter((f) => /<Modal\b/.test(f.text));
    expect(modals.length).toBeGreaterThanOrEqual(3);
    expect(modals.filter((f) => !/useCloseOnLock\(/.test(f.text)).map((f) => f.path)).toEqual([]);
  });

  const confirm = (o: { locked?: boolean; busy?: boolean }) => {
    const base = uiDeps("ios");
    const animated = (base["react-native"] as { Animated: object }).Animated;
    const deps = {
      ...base,
      react: { ...(base.react as object), useEffect: (fn: () => void) => void fn() },
      "react-native": { ...(base["react-native"] as object), Modal: "Modal", Animated: animated, Easing: { out: (f: unknown) => f, in: (f: unknown) => f, cubic: (t: number) => t } },
      "./Button": { Button: "Button" },
      "@/runtime": { useLock: () => ({ locked: o.locked ?? false, covered: false }) },
    };
    const { ConfirmSheet } = load("ui/ConfirmSheet.tsx", deps) as { ConfirmSheet: (p: object) => unknown };
    const onCancel = vi.fn();
    const tree = render({ type: ConfirmSheet, props: { visible: true, title: "Remove?", action: "Remove", busy: o.busy, onConfirm: () => {}, onCancel, children: [] } }) as Node;
    return { tree, onCancel };
  };

  it("a question is hidden at once and not confirmed", () => {
    const t = confirm({ locked: true });
    expect(t.tree.props.visible).toBe(false);
    expect(t.onCancel).toHaveBeenCalledOnce();
    expect(confirm({}).tree.props.visible).toBe(true);
  });

  it("one whose action is out is hidden, never cancelled: by the lock, the dimmed page or Back", () => {
    const t = confirm({ locked: true, busy: true });
    expect(t.tree.props.visible).toBe(false);
    (t.tree.props.onRequestClose as () => void)();
    (findAll(t.tree, (n) => n.props.accessibilityLabel === "Cancel")[0]!.props.onPress as () => void)();
    expect(t.onCancel).not.toHaveBeenCalled();
    const idle = confirm({});
    (findAll(idle.tree, (n) => n.props.accessibilityLabel === "Cancel")[0]!.props.onPress as () => void)();
    expect(idle.onCancel).toHaveBeenCalledOnce();
  });
});

describe("the class: an action offered where the computer does not serve it", () => {
  it("every screen that closes a tab or pane asks canClose (the close feature), not canOperate alone", () => {
    const closers = files.filter((f) => /\buseClose\(/.test(f.text) && f.path !== "ui/useClose.ts");
    expect(closers.length).toBeGreaterThanOrEqual(3);
    expect(closers.filter((f) => !/\bcanClose\(/.test(f.text)).map((f) => f.path)).toEqual([]);
  });
});

describe("the class: a split tab speaks for the wrong pane", () => {
  const pane = (id: number, extra: Partial<Pane>): Pane => ({ id, active: false, cwd: null, job: null, last_command: null, last_exit: null, ...extra });
  it("a failed tab names the command that failed, not the active pane's last one", () => {
    const tab: Tab = { index: 0, title: "api", active: true, panes: [pane(1, { active: true, last_command: "git status", last_exit: 0 }), pane(2, { last_command: "cargo test", last_exit: 101 })] };
    const row = { tab, pane: 1, kind: "failed", agent: false, program: null, title: "api" } as unknown as TabRow;
    expect(rowDetail(row, [row], null)).toEqual({ place: "2 panes", text: "cargo test · exit 101", words: false });
  });
});

describe("the class: one measure written two ways", () => {
  it("a shown time in ms has no space (12ms); only what is spoken does", () => {
    const loose = files
      .filter((f) => !f.path.startsWith("debug/"))
      .flatMap((f) => f.text.split("\n").filter((l) => /\$\{[^}]*\} ms\b/.test(l.replace(/accessibilityLabel=\{.*$/, ""))).map((l) => `${f.path}: ${l.trim()}`));
    expect(loose).toEqual([]);
  });
});

describe("the class: a colour nobody draws", () => {
  // grounds the contrast check holds the text colours to, drawn by no screen now
  const GROUNDS = ["raised", "askGround", "successBadge", "warningBadge", "bellOn"];
  it("every colour and tint of the palette is used by a screen", () => {
    const palette = files.find((f) => f.path === "ui/palette.ts")!.text;
    const rest = files.filter((f) => f.path !== "ui/palette.ts").map((f) => f.text).join("\n");
    const names = ["ColorName", "TintName"].flatMap((t) => [...new RegExp(`export type ${t} =([^;]*);`).exec(palette)![1]!.matchAll(/"(\w+)"/g)].map((m) => m[1]!));
    expect(names.length).toBeGreaterThan(30);
    expect(names.filter((n) => !GROUNDS.includes(n) && !new RegExp(`\\.${n}\\b|"${n}"`).test(rest))).toEqual([]);
  });
});
