import { describe, expect, it } from "vitest";
import {
  ANSWER_LABEL_CHARS,
  answerLabel,
  backStep,
  cutMiddle,
  fitName,
  fitPlaceholder,
  messagePlaceholder,
  askContext,
  bareScreen,
  clampZoom,
  firstLine,
  isDoubleTap,
  optionText,
  askApproval,
  askTitle,
  zoomStep,
  fitFontSize,
  fitSize,
  programSend,
  runsAgent,
  holdsTall,
  screenView,
  boxImages,
  partSend,
  queuePlaceholder,
} from "../src/paneView";
import type { Pane, Waiting } from "../src/protocol/types";

const pane = (id: number, extra: Partial<Pane> = {}): Pane => ({ id, active: false, cwd: null, job: null, last_command: null, last_exit: null, ...extra });
const waiting = (choices: string[], extra: Partial<Waiting> = {}): Waiting => ({
  kind: "choice",
  prompt: "Edit this file?",
  choices,
  selected: 0,
  numbered: true,
  context: [],
  ...extra,
});

describe("zoom", () => {
  it("clamps to 60 % .. 200 %, and a bad number is 100 %", () => {
    expect(clampZoom(0.1)).toBe(0.6);
    expect(clampZoom(5)).toBe(2);
    expect(clampZoom(NaN)).toBe(1);
    expect(clampZoom(1.3)).toBe(1.3);
  });
  it("the buttons step by 15 % and stop at the limits", () => {
    expect(zoomStep(1, 1)).toBeCloseTo(1.15);
    expect(zoomStep(1, -1)).toBeCloseTo(1 / 1.15);
    expect(zoomStep(2, 1)).toBe(2);
    expect(zoomStep(0.6, -1)).toBe(0.6);
  });
  it("two taps within 300 ms are a double tap", () => {
    expect(isDoubleTap(1000, 1250)).toBe(true);
    expect(isDoubleTap(1000, 1400)).toBe(false);
    expect(isDoubleTap(null, 1000)).toBe(false);
  });
});

describe("output lines", () => {
  it("takes the first line without the empty ones", () => {
    expect(firstLine("\n  Already up to date.  \nmore\n")).toBe("Already up to date.");
    expect(firstLine("")).toBe("");
  });
});

describe("the agent's question card", () => {
  const w = waiting(["Yes", "Yes, allow all edits during this session (shift+tab)", "No, and tell Claude what to do differently (esc)"]);
  it("names an answer on one line in the program's own words, cut in the middle (alerts, toasts)", () => {
    expect(w.choices.map(answerLabel)).toEqual(["Yes", "Yes, allow all edi…ring this session", "No, and tell Claud…to do differently"]);
    expect(answerLabel("Bash(curl:*)")).toBe("Bash(curl:*)");
    // the card's words exactly while they fit, never another wording
    for (const c of ["Yes", "No", "Yes, and don't ask again for npm", "Bash(aws:*)"]) expect(answerLabel(c)).toBe(optionText(c));
    // a long one keeps its start and its end (the folder), on one line
    const long = answerLabel("Yes, and don't ask again for git push commands in ~/code/api");
    expect(long).toBe("Yes, and don't ask…nds in ~/code/api");
    expect([...long].length).toBe(ANSWER_LABEL_CHARS);
  });
  it("shows each option in the program's own words, less the key it names (R8)", () => {
    expect(w.choices.map(optionText)).toEqual(["Yes", "Yes, allow all edits during this session", "No, and tell Claude what to do differently"]);
    // a bracket that is part of the words stays
    expect(optionText("Bash(aws:*)")).toBe("Bash(aws:*)");
    expect(optionText("  Yes, and don't ask again for git push commands in ~/code/api  ")).toBe("Yes, and don't ask again for git push commands in ~/code/api");
  });
  it("reads a permission's tool and its one line from the lines above it (Claude needs your OK)", () => {
    const bash = waiting(["Yes", "No"], { prompt: "Do you want to proceed?", context: ["Bash command", "", "  git push origin main", "  Push main to origin"] });
    expect(askApproval(bash)).toEqual({ tool: "Bash", detail: "git push origin main" });
    expect(askTitle(bash, "claude")).toBe("Claude needs your OK");
    expect(askTitle(bash, "codex")).toBe("Codex needs your OK");
    const edit = waiting(["Yes", "No"], { context: ["Edit file", "src/app.txt", "╌╌╌╌", "1 -one", "1 +ONE"] });
    expect(askApproval(edit)).toEqual({ tool: "Edit", detail: "src/app.txt" });
    expect(askApproval(waiting(["Yes", "No"], { context: ["Fetch", "https://example.com"] }))).toEqual({ tool: "Fetch", detail: "https://example.com" });
  });
  it("a plain question is no permission: its title says who asks", () => {
    // no heading, a heading with nothing under it, a sentence that only starts like one
    for (const context of [[], ["Bash command"], ["Pick one of these plans", "Plan A"], ["Searching files"]]) {
      const q = waiting(["One", "Two"], { context });
      expect(askApproval(q)).toBeNull();
      expect(askTitle(q, "claude")).toBe("Claude Code asks");
    }
    expect(askApproval({ kind: "password", prompt: "Password:", choices: [], selected: 0, numbered: false, context: ["Bash command", "x"] })).toBeNull();
  });
  it("reads the context: file, changed rows, kept rows", () => {
    const ctx = askContext([
      "Edit file",
      "mobile/src/app/(tabs)/computers.tsx",
      "116   <View style={styles.tabLine}>",
      "117 -  <Text>running</Text>",
      "117 +  <StateBadge />",
      "+let plain = 1",
      "--- header",
    ]);
    expect(ctx.file).toBe("mobile/src/app/(tabs)/computers.tsx");
    expect(ctx.added).toBe(2);
    expect(ctx.removed).toBe(1);
    expect(ctx.meta).toEqual(["Edit file", "--- header"]);
    expect(ctx.rows.map((r) => [r.n, r.sign])).toEqual([[116, " "], [117, "-"], [117, "+"], [null, "+"]]);
  });
  it("takes a path inside `Update(...)`, and no file from prose", () => {
    expect(askContext(["Update(src/x.ts)", "3 +a"]).file).toBe("src/x.ts");
    expect(askContext(["Do you want to proceed?"]).file).toBeNull();
  });
});

describe("fitting the program to the view", () => {
  it("the font is 11 pt at 100 % and follows the zoom within its limits", () => {
    expect(fitFontSize(1)).toBe(11);
    expect(fitFontSize(1.5)).toBe(16.5);
    expect(fitFontSize(9)).toBe(22);
    expect(fitFontSize(0.1)).toBe(6.6);
  });
  it("columns and rows are what fill the view at that font", () => {
    // 11 pt: 6.6 pt a cell, a 15 pt line (the program screen board)
    expect(fitSize(396, 560, 11)).toEqual({ cols: 60, rows: 37 });
    // a bigger font fits fewer
    expect(fitSize(396, 560, 16.5)).toEqual({ cols: 40, rows: 24 });
  });
  it("stays within the desktop's bounds, and waits for a measured view", () => {
    expect(fitSize(60, 30, 11)).toEqual({ cols: 20, rows: 5 });
    expect(fitSize(5000, 5000, 6.6)).toEqual({ cols: 300, rows: 120 });
    expect(fitSize(0, 500, 11)).toBeNull();
    expect(fitSize(300, -4, 11)).toBeNull();
    expect(fitSize(300, 500, 0)).toBeNull();
  });
});

describe("the Terminal view's default", () => {
  const running = { running: { started: null, line: "" } };
  it("an agent pane runs: Claude Code by name, or any session an agent titled", () => {
    expect(runsAgent(pane(1, { job: "claude" }))).toBe(true);
    expect(runsAgent(pane(1, { last_command: "claude", ...running }))).toBe(true);
    expect(runsAgent(pane(1, { last_command: "codex", running: { started: null, line: "", title: "Fix tests" } }))).toBe(true);
    // one rule for "an agent" everywhere (the key set, the held-tall hold, All tabs, the Computers line)
    expect(runsAgent(pane(1, { job: "codex" }))).toBe(true);
    expect(runsAgent(pane(1, { job: "opencode" }))).toBe(true);
  });
  it("names agents in one place: isAgentProgram is read only by isAgentPane", async () => {
    const { readdirSync, readFileSync } = await import("node:fs");
    const { join } = await import("node:path");
    const walk = (d: string): string[] =>
      readdirSync(d, { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? walk(join(d, e.name)) : /\.tsx?$/.test(e.name) ? [join(d, e.name)] : []));
    const uses = walk(join(__dirname, "../src")).flatMap((f) => (readFileSync(f, "utf8").match(/isAgentProgram\(/g) ?? []).map(() => f.split("/src/")[1]));
    expect(uses).toEqual(["now.ts"]);
  });
  it("a shell, a plain program and an agent that quit are not", () => {
    expect(runsAgent(pane(1))).toBe(false);
    expect(runsAgent(pane(1, { job: "htop" }))).toBe(false);
    expect(runsAgent(pane(1, { last_command: "claude" }))).toBe(false);
  });
  it("held tall: an agent and a pager draw a document to scroll; an editor or a bottom bar never", () => {
    const run = (job: string, last_command: string) => holdsTall(pane(1, { job, last_command, ...running }));
    // agents, the Agent key set's rule
    expect(run("claude", "claude")).toBe(true);
    expect(holdsTall(pane(1, { job: "node", last_command: "codex", running: { started: null, line: "", agent: true } }))).toBe(true);
    // pagers: by name, git's and man's (the job is the process group's leader), a pipe into less
    expect(run("less", "less big.log")).toBe(true);
    expect(run("man", "man ls")).toBe(true);
    expect(run("git", "git log -p")).toBe(true);
    expect(run("git", "git -C ~/code diff")).toBe(true);
    expect(run("cat", "cat big.log | less -R")).toBe(true);
    // editors and bottom bars: the phone's rows
    expect(run("vim", "vim notes.md")).toBe(false);
    expect(run("nano", "nano x")).toBe(false);
    expect(run("htop", "htop")).toBe(false);
    expect(run("lazygit", "lazygit")).toBe(false);
    expect(run("tig", "tig")).toBe(false);
    // git opening an editor (commit, rebase -i) is not its pager
    expect(run("git", "git commit")).toBe(false);
    expect(run("git", "git rebase -i HEAD~3")).toBe(false);
    // a shell at its prompt after `less`: nothing runs
    expect(holdsTall(pane(1, { last_command: "less big.log" }))).toBe(false);
  });
  it("TUI for the alternate screen, an agent, or a program no block holds; no switch to choose", () => {
    const running = { running: { started: null, line: "" } };
    // vim, htop, Claude fullscreen: alt wins whatever blocks say
    expect(screenView(pane(1, { job: "vim", ...running }), true, true).tui).toBe(true);
    // Claude classic on the primary screen
    expect(screenView(pane(1, { job: "claude", ...running }), false, true)).toEqual({ tui: true, pinned: true });
    // reattached program or shell without integration: running, but the last block is not it
    expect(screenView(pane(1, { job: "node", ...running }), false, false)).toEqual({ tui: true, pinned: true });
    expect(screenView(pane(1, running), false, false).tui).toBe(true);
    // a shell without integration: no blocks, no folder, no job; only its screen shows anything
    expect(screenView(pane(1), false, false, true)).toEqual({ tui: true, pinned: true });
    expect(screenView(pane(1, { cwd: "/x" }), false, false, true).tui).toBe(false);
    expect(screenView(pane(1), false, false).tui).toBe(false);
  });
  it("blocks for a shell at a prompt and for any program a block holds", () => {
    const running = { running: { started: null, line: "" } };
    expect(screenView(pane(1), false, false)).toEqual({ tui: false, pinned: false });
    expect(screenView(pane(1, { last_command: "ls" }), false, true).tui).toBe(false);
    // cargo build, tail -f, sleep 30: running, held by a running block
    expect(screenView(pane(1, { job: "cargo", ...running }), false, true)).toEqual({ tui: false, pinned: false });
    expect(screenView(pane(1, { job: "sleep", ...running }), false, true).tui).toBe(false);
  });
  it("alt on the alternate screen needs no pin: the gateway's auto mode sends it", () => {
    expect(screenView(pane(1, { job: "vim", running: { started: null, line: "" } }), true, true)).toEqual({ tui: true, pinned: false });
  });
  it("the desktop's agent flag names an agent whatever its job or title", () => {
    // Codex untitled, or an agent reattached with its version as the job
    expect(runsAgent(pane(1, { job: "2.1.308", last_command: "x", running: { started: null, line: "", agent: true } }))).toBe(true);
    expect(runsAgent(pane(1, { job: "node", running: { started: null, line: "", agent: false } }))).toBe(false);
  });
});

describe("the message input or the key bar", () => {
  const base = { fullScreen: true, asking: false, agent: false, pinned: true, alt: false };
  it("an agent gets the message input on either screen", () => {
    // Claude Code's fullscreen renderer is on the alternate screen, its classic one is not
    expect(bareScreen({ ...base, agent: true, alt: true })).toBe(true);
    expect(bareScreen({ ...base, agent: true, alt: false })).toBe(true);
  });
  it("vim, less and htop keep the key bar", () => {
    expect(bareScreen({ ...base, alt: true })).toBe(false);
    expect(bareScreen({ ...base, pinned: false, alt: true })).toBe(false);
  });
  it("a question, and the Terminal view at a prompt, show the input too; the blocks view never", () => {
    expect(bareScreen({ ...base, asking: true, alt: true })).toBe(true);
    expect(bareScreen({ ...base, alt: false })).toBe(true);
    expect(bareScreen({ ...base, fullScreen: false, agent: true })).toBe(false);
  });
});

describe("the command line while a program runs", () => {
  it("sends a line as text", () => {
    expect(programSend("done?", true)).toEqual({ ok: true, text: "done?" });
  });
  it("an empty line sends nothing and says nothing", () => {
    expect(programSend("  ", true)).toEqual({ ok: false, message: null });
  });
  it("a Rift without text says it is too old", () => {
    const r = programSend("done?", false);
    expect(r.ok).toBe(false);
    expect(r.ok === false && r.message).toMatch(/too old/);
  });
  it("several lines, tabs and long text go as one paste", () => {
    expect(programSend("a\r\nb", true, true)).toEqual({ ok: true, paste: "a\nb" });
    expect(programSend("a\tb", true, true)).toEqual({ ok: true, paste: "a\tb" });
    const long = "é".repeat(513);
    expect(programSend(long, true, true)).toEqual({ ok: true, paste: long });
  });
  it("without paste they go line by line, a tab never reaching a program that would complete it", () => {
    expect(programSend("a\n\tb", true, false)).toEqual({ ok: true, lines: ["a", "    b"] });
  });
  it("what no message can carry is refused here", () => {
    expect(programSend("a\u001b[2Jb", true, true)).toMatchObject({ ok: false });
    expect(programSend("x".repeat(48 * 1024 + 1), true, true)).toMatchObject({ ok: false, message: expect.stringMatching(/too long/) });
  });
  it("names each program's mark: an agent's own logo, Claude's only for Claude, >_ for the rest", async () => {
    const { programMark } = await import("../src/paneView");
    expect(programMark("claude").claude).toBe(true);
    for (const p of ["codex", "opencode", "vim", null]) expect(programMark(p).claude).toBe(false);
    expect(new Set(["claude", "codex", "opencode", "vim"].map((p) => programMark(p).logo ?? programMark(p).mark)).size).toBe(4);
  });
});

describe("messagePlaceholder", () => {
  // the field after + and send (136 pt), 9 pt a mono character: 29 on the 402 pt phone, 26 on the 375
  it("names the program; a long name is cut in the middle, never the field's Waiting…", () => {
    expect(messagePlaceholder("claude", 390)).toBe("Message Claude");
    expect(messagePlaceholder("claude", 320)).toBe("Message Claude");
    expect(messagePlaceholder("a-program-with-a-long-name", 402)).toBe("Message a-program-…-long-name");
    expect(messagePlaceholder("a-program-with-a-long-name", 375)).toBe("Message a-program…ong-name");
    for (const w of [320, 375, 393, 402]) expect(messagePlaceholder("a-program-with-a-very-long-name-indeed", w)).toMatch(/^Message .+….+$/);
  });
});

describe("cutMiddle and fitName (a long program name in the composer)", () => {
  it("keeps the head and the tail, the cut an ellipsis, the result within max", () => {
    expect(cutMiddle("claude", 10)).toBe("claude");
    expect(cutMiddle("abcdefghij", 5)).toBe("ab…ij");
    expect(cutMiddle("abcdefghij", 6)).toBe("abc…ij");
    for (const max of [3, 4, 7, 12]) expect([...cutMiddle("x".repeat(40), max)]).toHaveLength(max);
  });

  it("never cuts inside a character drawn from several code points", () => {
    const family = "👨‍👩‍👧"; // three people joined by U+200D: 5 code points
    // the cut would leave "👨" and a dangling joiner: the whole family goes instead
    expect(cutMiddle(`ab${family}cdefghijkl`, 9)).toBe("ab…ijkl");
    // the tail would start on a joiner: it starts after the family
    expect(cutMiddle(`abcdefghij${family}k`, 7)).toBe("abc…k");
    // an accent stays with its letter
    expect(cutMiddle("abcde\u0301fghijklm", 11)).toBe("abcd…ijklm");
  });

  it("the whole text when it fits; else the name cut with the suffix kept; else the suffix dropped", () => {
    expect(fitName("Message ", "claude", " · sends when back", 834)).toBe("Message claude · sends when back");
    // 34 characters: the name cut to 8, the suffix kept
    expect(fitName("Message ", "a-long-program-name", " · sends when back", 450)).toBe("Message a-lo…ame · sends when back");
    // 29: no room for the suffix and a name of 6, so the name whole and no suffix
    expect(fitName("Message ", "claude", " · sends when back", 402)).toBe("Message claude");
    // the 320 pt screen: 20 characters, no room for the suffix and a name of 6
    expect(fitName("Waiting for ", "a-long-program-name", " · back soon", 320)).toBe("Waiting for a-lo…ame");
    expect(fitName("Waiting for ", "htop", "", 402)).toBe("Waiting for htop");
  });
});

describe("backStep (the key panel's delete)", () => {
  it("one character back, a surrogate pair as one", () => {
    expect(backStep("abc", 3)).toBe(1);
    expect(backStep("a😀", 3)).toBe(2);
    expect(backStep("", 0)).toBe(0);
  });
});

describe("fitPlaceholder", () => {
  // 15 pt mono, 9 pt a character: the 402 pt phone leaves 266 pt, 29 characters
  it("keeps the whole placeholder only when it fits on the field's line", () => {
    expect(fitPlaceholder("Waiting for your computer…", "Waiting…", 320)).toBe("Waiting…");
    expect(fitPlaceholder("Waiting for your computer…", "Waiting…", 402)).toBe("Waiting for your computer…");
    expect(fitPlaceholder("x".repeat(29), "short", 402)).toBe("x".repeat(29));
    expect(fitPlaceholder("x".repeat(30), "short", 402)).toBe("short");
  });
});

describe("boxImages", () => {
  const rows = (...t: string[]) => t.join("\n");
  it("counts the box below the last prompt, not the transcript", () => {
    expect(boxImages(rows("❯ [Image #1] old", "  ⎿ [Image #1]", "──", "❯ [Image #2] x [Image #3]", "──"))).toBe(2);
    expect(boxImages(rows("❯ [Image #1] old", "❯ "))).toBe(0);
    expect(boxImages(rows("no prompt [Image #1]"))).toBe(0);
  });
});

describe("partSend", () => {
  it("blanks between tokens go, and with no typing at all it says why rather than nothing", () => {
    expect(partSend(" ", true)).toEqual({ ok: true, lines: [" "] });
    expect(partSend(" ", false)).toEqual({ ok: false, message: expect.stringContaining("too old") });
  });
});

// sweep D 2026-12-11: less with the keyboard up, then q: the command line came back and the
// keyboard left in one layout, measured while the keyboard still held the height; the program
// stayed 41 rows in a 39-row view and git log's first line sat above the view's top
describe("fitArea: the size a fit counts", () => {
  it("a height that shrank under a hold is taken when the hold ends, with no new layout", async () => {
    const { fitArea } = await import("../src/paneView");
    const tall = { width: 402, height: 660 };
    const short = { width: 402, height: 600 };
    // the keyboard up: the program keeps its rows
    const held = fitArea(tall, short, true);
    expect(held).toBe(tall);
    // the keyboard told gone: the same measured size now counts
    expect(fitArea(held, short, false)).toBe(short);
    // growing, or a new width, counts under a hold too
    expect(fitArea(short, tall, true)).toBe(tall);
    expect(fitArea(tall, { width: 300, height: 500 }, true)).toEqual({ width: 300, height: 500 });
    // nothing changed: the same object (no render loop)
    expect(fitArea(tall, { ...tall }, false)).toBe(tall);
  });
  it("the terminal counts it again when the hold changes, not only on a layout", async () => {
    const { readFileSync } = await import("node:fs");
    const src = readFileSync(new URL("../src/ui/StreamTerminal.tsx", import.meta.url), "utf8");
    expect(src).toContain("const counted = fitArea(area, measured, holdsHeight);");
    expect(src).toContain("if (counted !== area) setArea(counted);");
    expect(src).toContain('Keyboard.addListener("keyboardDidHide", () => setKeyboardUp(false))');
    expect(src).not.toMatch(/keyboardUp\.current/);
  });

  it("offline, the box always says that what is typed waits: a long name gives way to it", () => {
    expect(queuePlaceholder("claude", 402)).toBe("Message Claude · sends later");
    expect(queuePlaceholder("sleep", 375)).toBe("Sends when it is back");
    expect(queuePlaceholder("a-long-program-name", 402)).toBe("Sends when it is back");
  });
});
