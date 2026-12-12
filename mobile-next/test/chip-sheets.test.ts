import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { chipBlocked, chipCommand, diffRows } from "../src/chips";
import { rowTwoFit, type RowTwo } from "../src/topBar";
import { sheetChips } from "../src/promptChips";

// Batch 3, the chip sheets (docs/audit/phone-plan.md §3): cd and checkout held while Claude or a
// program runs, the Diff sheet's line numbers, and row 2's fit (long names, many chips).

const src = (p: string) => readFileSync(new URL(`../src/${p}`, import.meta.url), "utf8");

describe("a chip's cd or checkout is held while a program runs in the pane", () => {
  it("at a prompt: nothing held", () => {
    for (const kind of ["cd", "checkout", "create", "run"] as const) expect(chipBlocked(null, false, kind)).toBeNull();
  });
  it("Claude: Quit Claude to cd / to switch branch / to run this", () => {
    expect(chipBlocked("claude", true, "cd")).toBe("Quit Claude to cd");
    expect(chipBlocked("claude", true, "checkout")).toBe("Quit Claude to switch branch");
    expect(chipBlocked("claude", true, "create")).toBe("Quit Claude to switch branch");
    expect(chipBlocked("claude", true, "run")).toBe("Quit Claude to run this");
  });
  it("any other program by its name (a full-screen one or not: the line would go to it)", () => {
    expect(chipBlocked("htop", false, "cd")).toBe("Quit htop to cd");
    expect(chipBlocked("vim", false, "checkout")).toBe("Quit vim to switch branch");
  });
  it("the sheet browses but holds the action; Run this? holds it too", () => {
    const chips = src("app/chips.tsx");
    // the guard before anything is sent or the confirmation opens
    expect(chips).toMatch(/const held = blocked\(action\.kind\);\s+if \(held\) \{\s+setError\(held\);\s+return;\s+\}\s+if \(s\.settings\.askBeforeRun\)/);
    // browsing a folder is not held: only a pick that would cd (an old desktop without browsing)
    expect(chips).toContain("disabled={!operate || sending || opening || (!browses && !!held)}");
    // cd here says why, in its own place
    expect(chips).toContain('label={held ?? "cd here"}');
    expect(src("app/confirm.tsx")).toContain("held === null");
  });
});

describe("Change folder's cd and the branch commands, quoted", () => {
  it("a folder with a space in its name is one word for the shell", () => {
    expect(chipCommand({ kind: "cd", name: "/Users/me/code/my project" })).toBe("cd '/Users/me/code/my project'");
    expect(chipCommand({ kind: "create", branch: "feature/login" })).toBe("git checkout -b feature/login");
  });
});

describe("the Diff sheet's line numbers (Stitch top-bar-diff)", () => {
  it("numbers kept and added lines in the new file, removed ones in the old, from each hunk's header", () => {
    const rows = diffRows([
      ["@", "@@ -14,6 +14,10 @@ export function health()"],
      [" ", "const uptime = process.uptime();"],
      ["-", "return res.json({ ok: true });"],
      ["+", "const dbOk = await pingDb();"],
      ["+", "return res.status(dbOk ? 200 : 503)"],
      [" ", "});"],
      ["@", "@@ -40 +44,2 @@"],
      ["+", "x"],
      [" ", "y"],
    ]);
    expect(rows.map((r) => [r.kind, r.num])).toEqual([
      ["@", null],
      [" ", 14],
      ["-", 15],
      ["+", 15],
      ["+", 16],
      [" ", 17],
      ["@", null],
      ["+", 44],
      [" ", 45],
    ]);
  });
  it("removed lines in a row count on in the old file", () => {
    expect(diffRows([["@", "@@ -7,3 +7 @@"], ["-", "a"], ["-", "b"], ["-", "c"], ["+", "d"]]).map((r) => r.num)).toEqual([null, 7, 8, 9, 7]);
  });
  it("lines before a header, or under one it cannot read, have no number", () => {
    expect(diffRows([[" ", "a"], ["@", "@@ weird @@"], ["+", "b"]]).map((r) => r.num)).toEqual([null, null, null]);
  });
  it("500 lines number on to the end", () => {
    const lines: ["@" | "+", string][] = [["@", "@@ -0,0 +1,500 @@"], ...Array.from({ length: 500 }, (_, i) => ["+", `line ${i}`] as ["+", string])];
    expect(diffRows(lines).at(-1)!.num).toBe(500);
  });
});

describe("row 2's fit: the pill's name whole, the chips giving way (sheet row 3.7)", () => {
  const chips = [
    { id: "cwd", words: "" },
    { id: "git_branch", words: "main" },
    { id: "git_diff", words: "+23 −2" },
  ];
  const row = (p: Partial<RowTwo>): RowTwo => ({ width: 390 - 20, scale: 1, name: "api", pane: null, state: false, chips, more: 0, ...p });

  it("iPhone 17e (390 pt): a short name with every chip fits, the pill never gives way", () => {
    const fit = rowTwoFit(row({}));
    expect(fit).toMatchObject({ shown: ["cwd", "git_branch", "git_diff"], more: 0, pillFixed: true });
    // and still at the largest control text size, a pane mark and a state
    expect(rowTwoFit(row({ scale: 1.35, pane: "1/2", state: true, more: 4 }))).toMatchObject({ shown: ["cwd", "git_branch", "git_diff"], pillFixed: true });
  });

  it("a long branch gives way itself (cut down to 56 pt): nothing goes behind +N", () => {
    const long = [chips[0]!, { id: "git_branch", words: "feature/a-very-long-branch-name-for-the-login-flow ↑3" }, chips[2]!];
    expect(rowTwoFit(row({ chips: long })).shown).toEqual(["cwd", "git_branch", "git_diff"]);
  });

  it("many chips and big counts beside a name that fits: the changes, then the branch, go behind +N; the folder stays", () => {
    const big = [chips[0]!, chips[1]!, { id: "git_diff", words: "+123456 −98765" }];
    // the largest control text size on a 340 pt row: the changes go, the branch stays
    const one = rowTwoFit(row({ width: 340 - 20, pane: "2/3", state: true, scale: 1.35, chips: big, more: 5 }));
    expect(one).toMatchObject({ pillFixed: true, shown: ["cwd", "git_branch"], more: 6 });
    // narrower still: the branch goes too, never the folder, and never the pill's name
    const two = rowTwoFit(row({ width: 200, chips: big, more: 5 }));
    expect(two).toMatchObject({ pillFixed: true, shown: ["cwd"], more: 7 });
  });

  it("a name past 46 % of the row is cut there (as before): the pill gives way, the chips stay", () => {
    const fit = rowTwoFit(row({ name: "my-extremely-long-tab-name-that-never-fits" }));
    expect(fit.pillFixed).toBe(false);
    expect(fit.pill).toBeCloseTo(370 * 0.46);
    expect(fit.shown).toEqual(["cwd", "git_branch", "git_diff"]);
  });

  it("the pane draws what the fit says: the pill fixed, the chips shown, +N counted", () => {
    const pane = src("app/host/[key]/pane/[id].tsx");
    expect(pane).toContain("fixed={rowFit.pillFixed}");
    expect(pane).toContain("const chips = rowCandidates.filter((c) => rowFit.shown.includes(c.id));");
    expect(pane).toContain("more={rowFit.more}");
    expect(src("ui/TabBar.tsx")).toContain("pillFixed: { flexShrink: 0 },");
  });
});

describe("This pane lists the top bar's chips first, then the extras", () => {
  it("folder, branch, changes, then the rest in the pane's order", () => {
    const ids = ["time", "git_diff", "python", "cwd", "git_branch", "docker"];
    const items = ids.map((id) => ({ id })) as never as Parameters<typeof sheetChips>[0];
    expect(sheetChips(items).map((c) => c.id)).toEqual(["git_diff", "cwd", "git_branch", "time", "python", "docker"]);
  });
  it("This pane reads them through sheetChips", () => {
    expect(src("app/this-pane.tsx")).toMatch(/const chips = sheetChips\(\s+chipItems\(/);
  });
});

describe("Diff keeps Back and Done in reach", () => {
  it("holds its header at the top while the lines scroll", () => {
    const diff = src("app/diff.tsx");
    expect(diff).toContain("stickyHeaderIndices={[0]}");
    expect(diff).toMatch(/<View style=\{styles\.head\}>\s+<SheetHeader/);
  });
  it("a binary change says its status, not +0 −0", () => {
    expect(src("app/diff.tsx")).toContain("Number(p.added) + Number(p.removed ?? 0) > 0");
    expect(src("app/chips.tsx")).toContain("{f.added > 0 ? <Text style={{ color: colors.success }}>+{f.added}</Text> : null}");
  });
});
