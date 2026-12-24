import { describe, expect, it, vi } from "vitest";
import { folderChips, folderName, launchAsks, launchCommands, launchProgram, launchVisit, PROGRAMS, READY_TRIES, runWhenReady, withRun } from "../src/launch";
import { DEFAULT_SETTINGS } from "../src/stores";
import type { ActionResult } from "../src/fleet";

const claude = PROGRAMS.find((p) => p.id === "claude")!;
const shell = PROGRAMS.find((p) => p.id === "shell")!;
const busy: ActionResult = { ok: false, code: "busy", message: "a command is running" };

describe("the New sheet's tiles", () => {
  it("are a shell and the three coding agents", () => {
    expect(PROGRAMS.map((p) => [p.title, p.command])).toEqual([["Shell", null], ["Claude", "claude"], ["Codex", "codex"], ["OpenCode", "opencode"]]);
  });

  it("a shell started to run a command (Home's search): the command alone, or after the cd with &&", () => {
    expect(withRun([], "pnpm dev")).toEqual(["pnpm dev"]);
    expect(withRun(["cd '/Users/me/code/web'"], " pnpm dev ")).toEqual(["cd '/Users/me/code/web' && pnpm dev"]);
    expect(withRun(["cd '/x'"], "  ")).toEqual(["cd '/x'"]);
    expect(withRun([], undefined)).toEqual([]);
  });
  it("name a folder by its last part", () => {
    expect(folderName("/Users/me/code/project1")).toBe("project1");
    expect(folderName("/Users/me/code/project1/")).toBe("project1");
    expect(folderName("/")).toBe("/");
  });
});

describe("the folder chips", () => {
  const recent = ["/r/api", "/r/project2", "/r/project1"];
  it("lead with the pane's own folder, then the recent ones, each once", () => {
    expect(folderChips("/r/project1", recent)).toEqual(["/r/project1", "/r/api", "/r/project2"]);
  });
  it("keep at most five", () => {
    expect(folderChips("/own", ["/a", "/b", "/c", "/d", "/e"])).toEqual(["/own", "/a", "/b", "/c", "/d"]);
  });
  it("are the recent ones alone when the pane's folder is unknown, and none before any start", () => {
    expect(folderChips(null, recent)).toEqual(recent);
    expect(folderChips(null, [])).toEqual([]);
    expect(folderChips("/own", [])).toEqual(["/own"]);
  });
  it("leave out what a typed cd cannot carry in every shell, unless the open takes the folder", () => {
    // a ' (PowerShell) or \ (fish) in a quoted word, a control character: untrusted names from the computer
    const odd = ["/r/it's", "/r/a\\b", "/r/line\nbreak", "/r/esc\u001b[2J", "/r/ok dir"];
    expect(folderChips("/own", odd)).toEqual(["/own", "/r/ok dir"]);
    expect(folderChips("/own", odd, true)).toEqual(["/own", ...odd.slice(0, 4)]);
  });
});

describe("what a tile types", () => {
  it("in the pane's own folder: the program alone, and nothing for a shell", () => {
    expect(launchCommands(claude, "/r/p1", "/r/p1")).toEqual(["claude"]);
    expect(launchCommands(shell, "/r/p1", "/r/p1")).toEqual([]);
    expect(launchCommands(claude, null, null)).toEqual(["claude"]);
  });
  it("in another folder: a cd there first (quoted), the program only once it got there", () => {
    // a split or tab whose folder was deleted since: the agent never starts in the tab's folder
    expect(launchCommands(claude, "/r/p1", "/r/my api")).toEqual(["cd '/r/my api' && claude"]);
    expect(launchCommands(shell, "/r/p1", "/r/api")).toEqual(["cd /r/api"]);
  });
  it("with a computer whose open takes the folder: never a cd, whatever the folder's name", () => {
    expect(launchCommands(claude, "/r/p1", "/r/x'; rm -rf ~; '", true)).toEqual(["claude"]);
    expect(launchCommands(shell, "/r/p1", "/r/api", true)).toEqual([]);
  });
});

describe("what starting a program asks first", () => {
  const lockOn = { ...DEFAULT_SETTINGS, biometricLock: true, authBeforeRun: true };
  it("typing nothing (a shell in its own folder) never asks", () => {
    expect(launchAsks([], { ...lockOn, askBeforeRun: true })).toEqual({ confirm: false, auth: false });
  });
  it("what is typed is shown only with Ask before running, a cd as well", () => {
    expect(launchAsks(["claude"], { ...DEFAULT_SETTINGS, askBeforeRun: false }).confirm).toBe(false);
    expect(launchAsks(["claude"], { ...DEFAULT_SETTINGS, askBeforeRun: true }).confirm).toBe(true);
    expect(launchAsks(["cd /r/api"], { ...DEFAULT_SETTINGS, askBeforeRun: true }).confirm).toBe(true);
  });
  it("Face ID follows Run's own rule: lock, auth before run and Ask before running all on", () => {
    expect(launchAsks(["claude"], { ...lockOn, askBeforeRun: true }).auth).toBe(true);
    expect(launchAsks(["claude"], { ...lockOn, askBeforeRun: false }).auth).toBe(false);
    expect(launchAsks(["claude"], { ...DEFAULT_SETTINGS, askBeforeRun: true }).auth).toBe(false);
  });
});

describe("run once the new shell is ready", () => {
  it("tries again while the computer says busy, then succeeds", async () => {
    const run = vi.fn<() => Promise<ActionResult>>().mockResolvedValueOnce(busy).mockResolvedValueOnce(busy).mockResolvedValue({ ok: true });
    const wait = vi.fn(() => Promise.resolve());
    expect(await runWhenReady(run, wait, () => true)).toEqual({ ok: true });
    expect(run).toHaveBeenCalledTimes(3);
    expect(wait).toHaveBeenCalledTimes(2);
  });
  it("gives up after READY_TRIES", async () => {
    const run = vi.fn(() => Promise.resolve(busy));
    expect(await runWhenReady(run, () => Promise.resolve(), () => true)).toEqual(busy);
    expect(run).toHaveBeenCalledTimes(READY_TRIES);
  });
  it("does not retry another refusal", async () => {
    const run = vi.fn(() => Promise.resolve<ActionResult>({ ok: false, code: "forbidden", message: "view only" }));
    await runWhenReady(run, () => Promise.resolve(), () => true);
    expect(run).toHaveBeenCalledTimes(1);
  });
  it("does not retry a computer that did not answer: the command would run late", async () => {
    const lost: ActionResult = { ok: false, code: "busy", message: "Your Mac is not answering.", unanswered: true };
    const run = vi.fn(() => Promise.resolve(lost));
    expect(await runWhenReady(run, () => Promise.resolve(), () => true)).toEqual(lost);
    expect(run).toHaveBeenCalledTimes(1);
  });
  it("stops once the sheet is gone", async () => {
    const run = vi.fn(() => Promise.resolve(busy));
    let alive = true;
    await runWhenReady(run, () => { alive = false; return Promise.resolve(); }, () => alive);
    expect(run).toHaveBeenCalledTimes(1);
  });
});

describe("open, then run", () => {
  const deps = (open: Awaited<ReturnType<Parameters<typeof launchProgram>[1]["open"]>>, run: ActionResult = { ok: true }) => {
    const runFn = vi.fn((_pane: number, _command: string) => Promise.resolve(run));
    return { runFn, d: { open: () => Promise.resolve(open), run: runFn, wait: () => Promise.resolve(), current: () => true } };
  };
  it("a shell is just the open", async () => {
    const { d, runFn } = deps({ ok: true, pane: 7 });
    expect(await launchProgram([], d)).toEqual({ ok: true, pane: 7 });
    expect(runFn).not.toHaveBeenCalled();
  });
  it("a program is typed into the new pane by its name", async () => {
    const { d, runFn } = deps({ ok: true, pane: 7 });
    expect(await launchProgram(["claude"], d)).toEqual({ ok: true, pane: 7 });
    expect(runFn).toHaveBeenCalledExactlyOnceWith(7, "claude");
  });
  it("another folder: the cd, then the program, in that order", async () => {
    const { d, runFn } = deps({ ok: true, pane: 7 });
    expect(await launchProgram(["cd /r/api", "claude"], d)).toEqual({ ok: true, pane: 7 });
    expect(runFn.mock.calls).toEqual([[7, "cd /r/api"], [7, "claude"]]);
  });
  it("types nothing when the open failed or was cancelled", async () => {
    const failed = deps({ ok: false, message: "no" });
    expect(await launchProgram(["claude"], failed.d)).toEqual({ ok: false, message: "no" });
    const cancelled = deps({ ok: false, message: null });
    expect(await launchProgram(["claude"], cancelled.d)).toEqual({ ok: false, message: null });
    expect(failed.runFn).not.toHaveBeenCalled();
    expect(cancelled.runFn).not.toHaveBeenCalled();
  });
  it("does not guess the pane when the computer named none", async () => {
    const { d, runFn } = deps({ ok: true, pane: undefined });
    const r = await launchProgram(["claude"], d);
    expect(r.ok).toBe(false);
    expect(runFn).not.toHaveBeenCalled();
  });
  it("keeps the opened pane when the program does not start, and says why", async () => {
    const { d } = deps({ ok: true, pane: 7 }, { ok: false, code: "forbidden", message: "view only" });
    const r = await launchProgram(["claude"], d);
    expect(r).toMatchObject({ ok: false, opened: 7 });
    expect((r as { message: string }).message).toContain("claude did not start");
    expect((r as { message: string }).message).toContain("view only");
  });
  it("a cd that fails stops there: the program is not typed in the wrong folder", async () => {
    const { d, runFn } = deps({ ok: true, pane: 7 }, { ok: false, code: "forbidden", message: "view only" });
    const r = await launchProgram(["cd /r/api", "claude"], d);
    expect(r).toMatchObject({ ok: false, opened: 7 });
    expect((r as { message: string }).message).toContain("cd /r/api did not start");
    expect(runFn).toHaveBeenCalledTimes(1);
  });
});

describe("launchVisit", () => {
  it("a tab's visit outlasts the active pane changing; a pane's is its pane", () => {
    expect(launchVisit("h", "tab", 3)).toBe(launchVisit("h", "tab", 4));
    expect(launchVisit("h", "pane", 3)).not.toBe(launchVisit("h", "pane", 4));
  });
});
