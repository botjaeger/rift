import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { needTabs, paneSummary, programName, runningProgram, switcherDot, switcherLine, switcherStep, type RowContext } from "../src/now";
import { chipItems, contextParts, rowChips } from "../src/promptChips";
import type { Pane, PaneChip, Tab, Waiting } from "../src/protocol/types";

// The pane's top (the Main, PaneAgent, PaneAsk and PaneProgram boards): Back's need count across
// computers, the switcher's second line and dot, a step at the ends, the chips' parts.

const asks: Waiting = { kind: "choice", prompt: "Edit?", choices: ["Yes", "No"], selected: 0, numbered: true, context: [] };
const pane = (id: number, p: Partial<Pane> = {}): Pane => ({ id, active: id === 1, cwd: "/home/me/code/project1", job: null, last_command: null, last_exit: null, ...p });
const tab = (index: number, panes: Pane[]): Tab => ({ index, title: `tab${index}`, active: index === 0, panes });
const host = (tabs: Tab[][]) => ({ windows: tabs.map((t, pid) => ({ pid, tabs: t })) });

describe("Back's badge: tabs that need you, on every computer", () => {
  it("counts a tab once however many of its panes ask, across windows and computers", () => {
    const quiet = host([[tab(0, [pane(1)])]]);
    expect(needTabs([])).toBe(0);
    expect(needTabs([quiet])).toBe(0);
    const one = host([[tab(0, [pane(1, { waiting: asks }), pane(2, { waiting: asks })])]]);
    expect(needTabs([one])).toBe(1);
    // 12 across two computers and two windows: 7 on the first, 5 on the second
    const a = host([Array.from({ length: 4 }, (_, i) => tab(i, [pane(1, { waiting: asks })])), Array.from({ length: 3 }, (_, i) => tab(i, [pane(1, { waiting: asks })]))]);
    const b = host([[...Array.from({ length: 5 }, (_, i) => tab(i, [pane(1, { waiting: asks })])), tab(5, [pane(1)])]]);
    expect(needTabs([a, b])).toBe(12);
    expect(needTabs([a, b, quiet])).toBe(12);
  });
});

describe("the switcher's second line", () => {
  it("state · place · panes, as the boards write it (PaneAgent: Working · tab 1 of 3)", () => {
    const working = tab(2, [pane(1, { job: "claude", running: { started: null, line: null } as never }), pane(2)]);
    expect(switcherLine(working, 3, 7)).toBe("Working · tab 3 of 7 · 2 panes");
    expect(switcherLine(tab(0, [pane(1, { job: "claude" })]), 1, 3)).toBe("Working · tab 1 of 3");
    // a hundred tabs, 3 panes
    expect(switcherLine(tab(36, [pane(1, { job: "claude" }), pane(2), pane(3)]), 37, 100)).toBe("Working · tab 37 of 100 · 3 panes");
  });
  it("an idle tab says its place alone (Main: tab 2 of 3); one pane says nothing of panes", () => {
    expect(switcherLine(tab(1, [pane(1)]), 2, 3)).toBe("tab 2 of 3");
    expect(switcherLine(tab(0, [pane(1)]), 1, 1)).toBe("tab 1 of 1");
    expect(switcherLine(tab(0, [pane(1), pane(2)]), 1, 1)).toBe("tab 1 of 1 · 2 panes");
  });
  it("needs you first, then working, then failed; the dot by the same order, none idle", () => {
    const asking = tab(4, [pane(1, { job: "claude", waiting: asks })]);
    const failed = tab(3, [pane(1, { last_exit: 1 })]);
    expect(switcherLine(asking, 5, 8)).toBe("Needs you · tab 5 of 8");
    expect(switcherLine(failed, 4, 8)).toBe("1 failed · tab 4 of 8");
    expect(switcherDot(asking)).toBe("needs");
    expect(switcherDot(tab(0, [pane(1, { job: "claude" })]))).toBe("working");
    expect(switcherDot(failed)).toBe("failed");
    expect(switcherDot(tab(0, [pane(1)]))).toBeNull();
  });
  it("a full-screen program with its own keys says no state: the tab's name says it (PaneProgram: tab 3 of 3)", () => {
    const vim = tab(2, [pane(1, { job: "vim", running: { started: null, line: null } as never })]);
    expect(switcherLine(vim, 3, 3, "vim")).toBe("tab 3 of 3");
    expect(switcherLine(vim, 3, 3)).toBe("Working · tab 3 of 3");
  });
});

describe("the switcher's mark follows what runs now", () => {
  const ctx: RowContext = { now: 0, multi: false, waitingSince: () => null, asked: [] };
  const claude = pane(1, { job: "2.1.296", last_command: "claude ask.sh", running: { started: null, line: "" } as never });
  const quit = pane(1, { job: null, last_command: "claude ask.sh", last_exit: 0 });
  it("Claude Code's while it runs, the shell's once it quits (its command stays the last one)", () => {
    expect(runningProgram(claude)).toBe("claude");
    expect(runningProgram(quit)).toBeNull();
    // the name of the last command is still the pane's, elsewhere (the pager)
    expect(programName(quit)).toBe("claude");
    expect(runningProgram(pane(1, { job: "vim", last_command: "vim README.md" }))).toBe("vim");
    // a shell builtin runs with no job: its command names it
    expect(runningProgram(pane(1, { job: null, last_command: "read -s pw", running: { started: null, line: "" } as never }))).toBe("read");
  });
  it("the tab rows' tile too: no agent once it quits", () => {
    expect(paneSummary("h", claude, ctx, new Map())).toMatchObject({ program: "claude", agent: true });
    expect(paneSummary("h", quit, ctx, new Map())).toMatchObject({ program: null, agent: false, activity: "Idle · last: claude ask.sh" });
  });
  it("the pane screen hands the switcher the running program", () => {
    const screen = readFileSync(new URL("../src/app/host/[key]/pane/[id].tsx", import.meta.url), "utf8");
    expect(screen).toContain("program={switcherFocus ? runningProgram(switcherFocus) : null}");
  });
});

describe("a step on the switcher (its arrows, a swipe): next or previous, no wrap", () => {
  it("steps inside the window's tabs", () => {
    expect(switcherStep(2, 7, 1)).toBe(3);
    expect(switcherStep(2, 7, -1)).toBe(1);
    expect(switcherStep(36, 100, 1)).toBe(37);
  });
  it("does nothing past the first or the last tab, nor with one tab", () => {
    expect(switcherStep(0, 7, -1)).toBeNull();
    expect(switcherStep(6, 7, 1)).toBeNull();
    expect(switcherStep(99, 100, 1)).toBeNull();
    expect(switcherStep(0, 1, 1)).toBeNull();
    expect(switcherStep(0, 1, -1)).toBeNull();
    // a tab not in the window (closed meanwhile): nowhere to go
    expect(switcherStep(-1, 7, 1)).toBeNull();
  });
});

describe("the chips' parts and the row's chips", () => {
  const features = { git: true, menus: true, promptChips: true };
  const wire = (kind: string, full: [string, string][]): PaneChip => ({ kind, icon: "accent", full: full.map(([text, tone]) => ({ text, tone })), short: [] }) as never;
  it("folder, branch with ↑, the changed lines; the file count and the dirty mark stay out", () => {
    const items = chipItems(
      pane(1, {
        chips: [
          wire("cwd", [["~/code/project1", "bright"]]),
          wire("git_branch", [["main", "bright"], ["↑1 •", "muted"]]),
          wire("git_diff", [["3", "bright"], ["•", "muted"], ["+14", "success"], ["-2", "error"]]),
          wire("docker", [["flow", "bright"]]),
        ],
      }),
      null,
      features,
    );
    expect(contextParts(items)).toEqual({ folder: "~/code/project1", branch: "main ↑1", added: "+14", removed: "−2" });
    // the row over the command line: folder, branch and changes only (docker stays in This pane)
    expect(rowChips(items).map((c) => c.id)).toEqual(["cwd", "git_branch", "git_diff"]);
  });
  it("no git repo: the folder alone; no chips: nothing", () => {
    const items = chipItems(pane(1, { chips: [wire("cwd", [["~/notes", "bright"]])] }), null, features);
    expect(contextParts(items)).toEqual({ folder: "~/notes", branch: null, added: null, removed: null });
    expect(contextParts([])).toEqual({ folder: null, branch: null, added: null, removed: null });
  });
  it("from a desktop without prompt chips: the folder and git status the gateway sends", () => {
    const items = chipItems(
      pane(1, { cwd: "/tmp/x", git: { branch: "feat/pg16-cutover", ahead: 12, behind: 0, dirty: true, files: 4, added: 1200, removed: 870 } as never }),
      null,
      { git: true, menus: true, promptChips: false },
    );
    const parts = contextParts(items);
    expect(parts.branch).toBe("feat/pg16-cutover ↑12");
    expect(parts.added).toBe("+1200");
    expect(parts.removed).toBe("−870");
  });
});

describe("the status bar follows the app's Night or Day (iOS asks the screen on top)", () => {
  const layout = readFileSync(new URL("../src/app/_layout.tsx", import.meta.url), "utf8");
  it("every screen sets it from the palette; the camera page keeps light", () => {
    // the app-wide StatusBar alone did nothing on iOS: with view-controller-based appearance on, each screen decides
    expect(layout).toContain('statusBarStyle: colors.dark ? "light" : "dark",');
    expect(layout).toMatch(/name="scan" options=\{page\("[^"]*", \{[^}]*\}, statusBarStyle: "light" \}\)\}/);
  });
});
