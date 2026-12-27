import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { chipBlocked, chipCommand, diffRows, isMenuCommand } from "../src/chips";
import { decodeServer, isAbsolute } from "../src/protocol/types";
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
    const chips = src("ui/ChipSheet.tsx");
    // the guard before anything is sent or the confirmation opens
    expect(chips).toMatch(/const held = blocked\(action\.kind\);\s+if \(held\) \{\s+setError\(held\);\s+return;\s+\}\s+const command = chipCommand\(action, loc\?\.pane\.shell\);\s+if \(command === null\) \{\s+setError\(UNQUOTABLE\);\s+return;\s+\}\s+if \(s\.settings\.askBeforeRun\)/);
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

describe("a Windows computer's shells", () => {
  const cmd = (name: string, shell: string) => chipCommand({ kind: "cd", name }, shell);
  it("PowerShell: single quotes doubled, typographic ones too, patterns literal", () => {
    expect(cmd("..", "powershell")).toBe("cd ..");
    expect(cmd("src", "powershell")).toBe("cd .\\src");
    expect(cmd("it's; calc", "powershell")).toBe("cd '.\\it''s; calc'");
    expect(cmd("x\u2019; calc", "powershell")).toBe("cd '.\\x\u2019\u2019; calc'");
    expect(cmd("[id]", "powershell")).toBe("Set-Location -LiteralPath '.\\[id]'");
    expect(cmd("C:/my dir", "powershell")).toBe("cd 'C:/my dir'");
    expect(chipCommand({ kind: "checkout", branch: "a$(b)" }, "powershell")).toBe("git checkout 'a$(b)'");
  });
  it("cmd: double quotes, its cd changes the drive, names it cannot take are refused", () => {
    expect(cmd("a&calc", "cmd")).toBe('cd ".\\a&calc"');
    expect(cmd("D:/my dir", "cmd")).toBe('cd /d "D:/my dir"');
    expect(chipCommand({ kind: "create", branch: "feat/x" }, "cmd")).toBe('git checkout -b "feat/x"');
    expect(cmd("%PATH%", "cmd")).toBeNull();
    expect(cmd('a"&calc', "cmd")).toBeNull();
  });
  it("WSL: POSIX quoting, folders as they are named inside it", () => {
    expect(cmd("it's", "wsl")).toBe("cd './it'\\''s'");
    expect(cmd("//wsl.localhost/Ubuntu/home/me/my dir", "wsl")).toBe("cd '/home/me/my dir'");
    expect(cmd("//wsl.localhost/Ubuntu", "wsl")).toBe("cd /");
    expect(cmd("C:/src", "wsl")).toBe("cd /mnt/c/src");
  });
  it("a control character, or a shell this app does not know: refused", () => {
    expect(cmd("a\rb", "powershell")).toBeNull();
    expect(cmd("src", "nushell")).toBeNull();
  });
  it("Docker logs as its desktop writes them for that shell, nothing else", () => {
    const logs = (dir: string, service: string) => `docker compose --project-directory ${dir} logs --follow --tail 200 ${service}`;
    expect(isMenuCommand(logs("'C:/my dir'", "'it''s'"), "powershell")).toBe(true);
    expect(isMenuCommand(logs("C:/caf\u00e9", "web"), "powershell")).toBe(true);
    expect(isMenuCommand(logs('"C:/my dir"', "web"), "cmd")).toBe(true);
    expect(isMenuCommand(logs('"C:/my dir"', "web"))).toBe(false);
    expect(isMenuCommand(logs("'x'; calc; ''", "web"), "powershell")).toBe(false);
    expect(isMenuCommand(logs("'x\u2019; calc'", "web"), "powershell")).toBe(false);
    expect(isMenuCommand(logs('"%PATH%"', "web"), "cmd")).toBe(false);
    expect(isMenuCommand(logs("web", "web"), "nushell")).toBe(false);
  });
  it("its folders are absolute: listed, opened in and kept as recent", () => {
    const t = decodeServer(JSON.parse(readFileSync(new URL("../../crates/rift-remote/fixtures/server/topology-windows.json", import.meta.url), "utf8")));
    expect(t?.t === "topology" && t.windows[0]!.tabs[0]!.panes.map((p) => [p.shell, isAbsolute(p.cwd!)])).toEqual([
      ["powershell", true],
      ["cmd", true],
    ]);
    expect(isAbsolute("C:")).toBe(false);
    expect(isAbsolute("Users/me")).toBe(false);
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

describe("row 2's fit: the chips that fit, the rest behind +N", () => {
  const chips = [
    { id: "cwd", words: "" },
    { id: "git_branch", words: "main" },
    { id: "git_diff", words: "+23 −2" },
  ];
  const row = (p: Partial<RowTwo>): RowTwo => ({ width: 390 - 12, scale: 1, chips, others: [], ...p });

  const wide = (n: number) => Array.from({ length: n }, (_, i) => ({ id: `x${i}`, words: "a chip far too long for what is left of the row" }));

  it("the pane's other chips fill the room left, in order; +N counts only those without any", () => {
    const main = [chips[0]!, { id: "git_branch", words: "main •" }, { id: "git_diff", words: "+9.3k -7.7k" }];
    // 2026-12-17 phone, 393 pt: one more chip sat behind +1 beside a third of an empty row
    const phone = { width: 393 - 12, chips: main };
    const own = main.map((c) => c.id);
    expect(rowTwoFit(row({ ...phone, others: [{ id: "time24", words: "18:29" }] }))).toEqual({ shown: [...own, "time24"], more: 0 });
    // one too long is passed over for a shorter one after it
    expect(rowTwoFit(row({ ...phone, others: [...wide(1), { id: "php", words: "8.4" }] }))).toEqual({ shown: [...own, "php"], more: 1 });
    expect(rowTwoFit(row({ ...phone, others: wide(1) }))).toEqual({ shown: own, more: 1 });
    // never at the branch's cost: its whole name first
    const long = [main[0]!, { id: "git_branch", words: "feature/login-with-a-code" }, main[2]!];
    expect(rowTwoFit(row({ ...phone, chips: long, others: [{ id: "php", words: "8.4" }] }))).toEqual({ shown: own, more: 1 });
  });

  it("a 390 pt phone shows every chip, at the largest control text size too", () => {
    expect(rowTwoFit(row({}))).toEqual({ shown: ["cwd", "git_branch", "git_diff"], more: 0 });
    expect(rowTwoFit(row({ scale: 1.35, others: wide(4) }))).toEqual({ shown: ["cwd", "git_branch", "git_diff"], more: 4 });
  });

  it("a long branch gives way itself: nothing goes behind +N", () => {
    const long = [chips[0]!, { id: "git_branch", words: "feature/a-very-long-branch-name-for-the-login-flow ↑3" }, chips[2]!];
    expect(rowTwoFit(row({ chips: long })).shown).toEqual(["cwd", "git_branch", "git_diff"]);
  });

  it("no room: the changes, then the branch, go behind +N; the folder stays", () => {
    const big = [chips[0]!, chips[1]!, { id: "git_diff", words: "+123456 −98765" }];
    expect(rowTwoFit(row({ width: 240, chips: big, others: wide(5) }))).toEqual({ shown: ["cwd", "git_branch"], more: 6 });
    expect(rowTwoFit(row({ width: 100, chips: big, others: wide(5) }))).toEqual({ shown: ["cwd"], more: 7 });
  });

  it("the pane draws what the fit says: the chips shown, +N counted", () => {
    const pane = src("app/host/[key]/pane/[id].tsx");
    expect(pane).toContain("const chips = rowOrder.filter((c) => rowFit.shown.includes(c.id));");
    expect(pane).toContain("more={rowFit.more}");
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
    expect(src("ui/ChipSheet.tsx")).toContain("{f.added > 0 ? <Text style={{ color: colors.success }}>+{f.added}</Text> : null}");
  });
});
