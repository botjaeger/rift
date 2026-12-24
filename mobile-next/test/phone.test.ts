import { describe, expect, it } from "vitest";
import { answerPlan, askingTitle, contextLine, keepAsked, replyChoice, sameQuestion } from "../src/answer";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import {
  agoShort,
  programName,
  trackIdle,
} from "../src/now";
import { decodeServer, type TopologyMsg } from "../src/protocol/types";
import { alertAuth } from "../src/lock";
import { tapTarget } from "../src/notify";
import { DEFAULT_SETTINGS } from "../src/stores";
import type { Waiting } from "../src/protocol/types";

const menu: Waiting = {
  kind: "choice",
  prompt: "Do you want to make this edit to app.txt?",
  choices: ["Yes", "Yes, and switch to accept edits for this session (shift+tab)", "No"],
  selected: 0,
  numbered: true,
  context: [],
};
const trust: Waiting = { ...menu, prompt: "Trust this folder?", choices: ["No, exit", "Yes, I trust this folder"], numbered: false };
const password: Waiting = { kind: "password", prompt: "[sudo] password for me:", choices: [], selected: 0, numbered: false, context: [] };

describe("Now", () => {
  it("times an idle agent from when it stopped working; one never seen working has no time", () => {
    const since = new Map<string, number>();
    const seen = new Set<string>();
    trackIdle(since, seen, [{ key: "a" }], [{ key: "b" }], 1);
    expect([...since]).toEqual([]);
    trackIdle(since, seen, [], [{ key: "a" }, { key: "b" }], 5);
    trackIdle(since, seen, [], [{ key: "a" }], 9);
    expect([...since]).toEqual([["a", 5]]);
    trackIdle(since, seen, [{ key: "a" }], [], 12);
    expect([...since]).toEqual([]);
  });

  it("reads an idle agent's session from the shared topology fixture", () => {
    const t = decodeServer(
      JSON.parse(readFileSync(fileURLToPath(new URL("../../crates/rift-remote/fixtures/server/topology.json", import.meta.url)), "utf8")),
    ) as TopologyMsg;
    const p16 = t.windows[0]!.tabs[0]!.panes.find((p) => p.id === 16)!;
    expect(p16.running).toEqual({ started: 1760363000, line: "> ", title: "Code changes overview", idle: true, agent: true });
    const bad = (running: unknown) =>
      decodeServer({ t: "topology", windows: [{ pid: 1, tabs: [{ index: 0, title: "", active: true, panes: [{ ...p16, running }] }] }] });
    expect(bad({ started: 1, line: "", idle: "yes" })).toBeNull();
    expect(bad({ started: 1, line: "", agent: 1 })).toBeNull();
    expect(bad({ started: 1, line: "", title: "x".repeat(201) })).toBeNull();
    expect(bad({ started: 1, line: "", title: "x", idle: false })).not.toBeNull();
  });

  it("names the program: its job, else (a version, or none) the command", () => {
    expect(programName({ job: "sudo", last_command: "sudo apt upgrade" })).toBe("sudo");
    expect(programName({ job: "2.1.296", last_command: "cd x && git pull; claude --resume" })).toBe("claude");
    expect(programName({ job: "node", last_command: "cd x && codex" })).toBe("codex");
    expect(programName({ job: "node", last_command: "npx codex-like" })).toBe("node");
    expect(programName({ job: null, last_command: "read -s pw; echo done" })).toBe("read");
    expect(programName({ job: null, last_command: "/usr/bin/vim a" })).toBe("vim");
    expect(programName({ job: null, last_command: null })).toBeNull();
  });

  it("says how long ago, Now and Run style", () => {
    expect([0, 59_999, 60_000, 3_599_999, 3_600_000, 86_400_000, 3 * 86_400_000].map(agoShort)).toEqual([
      "now",
      "now",
      "1 min",
      "59 min",
      "1 h",
      "yesterday",
      "3 d",
    ]);
  });
});

describe("answering", () => {
  it("plans any pick as arrows from the selected entry and Enter", () => {
    expect(answerPlan(menu, { choice: 1 })).toEqual([{ keys: ["down", "enter"] }]);
    expect(answerPlan(trust, { choice: 1 })).toEqual([{ keys: ["down", "enter"] }]);
    expect(answerPlan({ ...trust, selected: 1 }, { choice: 0 })).toEqual([{ keys: ["up", "enter"] }]);
    expect(answerPlan({ ...trust, selected: 1 }, { choice: 1 })).toEqual([{ keys: ["enter"] }]);
  });

  it("plans a reply after No with a pause, the text and Enter; a blank reply is the bare No", () => {
    expect(answerPlan(menu, { choice: 2, reply: "  use lowercase " })).toEqual([
      { keys: ["down", "down", "enter"] },
      { pauseMs: 600 },
      { text: "use lowercase" },
      { keys: ["enter"] },
    ]);
    expect(answerPlan(menu, { choice: 2, reply: "  " })).toEqual([{ keys: ["down", "down", "enter"] }]);
  });

  it("types a password or other text with Enter, and refuses picks that do not fit", () => {
    expect(answerPlan(password, { text: "s3cret" })).toEqual([{ text: "s3cret" }, { keys: ["enter"] }]);
    expect(answerPlan(password, { text: "" })).toBeNull();
    expect(answerPlan(password, { choice: 0 })).toBeNull();
    expect(answerPlan(menu, { text: "yes" })).toBeNull();
    expect(answerPlan(menu, { choice: 3 })).toBeNull();
    expect(answerPlan(menu, { choice: -1 })).toBeNull();
  });

  it("finds the reply answer", () => {
    expect([replyChoice(menu), replyChoice(trust), replyChoice(password)]).toEqual([2, null, null]);
    // a way out takes no words: a tap on it answers at once
    const last = (no: string) => replyChoice({ ...menu, choices: ["Yes", no] });
    expect(["No, go back", "No, exit", "No", "No, keep planning"].map(last)).toEqual([null, null, 1, 1]);
  });

  it("reads the context's diff lines and titles the question", () => {
    expect([" 12 +let x", " 12 -let y", " 3  kept", "+plain", "Edit file", "@@ -1 +1 @@", "--flag"].map(contextLine)).toEqual([
      { kind: "added", text: "+let x" },
      { kind: "removed", text: "-let y" },
      { kind: "kept", text: " kept" },
      { kind: "added", text: "+plain" },
      { kind: "meta", text: "Edit file" },
      { kind: "meta", text: "@@ -1 +1 @@" },
      { kind: "meta", text: "--flag" },
    ]);
    expect([askingTitle(menu, "claude"), askingTitle(password, "sudo"), askingTitle({ ...password, kind: "input" }, null)]).toEqual([
      "claude is asking",
      "sudo needs a password",
      "Needs your input",
    ]);
    // without a program (the Answer page's title: the program goes to its subtitle)
    expect([askingTitle(password, null), askingTitle(menu, null)]).toEqual(["Needs a password", "Asking"]);
    expect(sameQuestion(menu, { ...menu })).toBe(true);
    expect(sameQuestion(menu, { ...menu, choices: ["Yes", "No"] })).toBe(false);
    expect(sameQuestion(undefined, menu)).toBe(false);
    // the same wording about other lines (another edit) is another question
    expect(sameQuestion({ ...menu, context: [" 2 +other"] }, menu)).toBe(false);
  });

  it("keeps the question first shown, takes one that loads later, and starts over for another pane", () => {
    const first = { where: "H:1", w: undefined };
    const loaded = keepAsked(first, "H:1", menu);
    expect(loaded).toEqual({ where: "H:1", w: menu });
    // the program moved on to another question: the page still answers (and checks) the first
    expect(keepAsked(loaded, "H:1", trust)).toBe(loaded);
    expect(keepAsked(loaded, "H:1", undefined)).toBe(loaded);
    expect(keepAsked(first, "H:1", undefined)).toBe(first);
    expect(keepAsked(loaded, "H:2", trust)).toEqual({ where: "H:2", w: trust });
  });

  it("an alert's answer asks for the lock's unlock, or Face ID with the lock on, whatever Ask before running says", () => {
    expect(alertAuth(DEFAULT_SETTINGS, false)).toBe("none");
    expect(alertAuth({ ...DEFAULT_SETTINGS, biometricLock: true, askBeforeRun: false }, false)).toBe("authenticate");
    expect(alertAuth({ ...DEFAULT_SETTINGS, biometricLock: true }, true)).toBe("unlock");
  });

  it("reads an alert's chosen action, its reply and its question", () => {
    const r = (actionIdentifier: string | undefined, data: unknown, userText?: string, id = "n1") => ({
      actionIdentifier,
      ...(userText !== undefined ? { userText } : {}),
      notification: { request: { identifier: id, content: { data } } },
    });
    expect(tapTarget(r("choice-1", { host: "H", pane: 1, ask: "Q?" }), new Set())).toEqual({ host: "H", pane: 1, ask: "Q?", choice: 1 });
    // the explain choice with what was typed; nothing typed: the choice alone
    expect(tapTarget(r("choice-2", { host: "H", pane: 1, ask: "Q?" }, "use lowercase"), new Set())).toEqual({
      host: "H",
      pane: 1,
      ask: "Q?",
      choice: 2,
      reply: "use lowercase",
    });
    expect(tapTarget(r("choice-2", { host: "H", pane: 1, ask: "Q?" }, ""), new Set())).toEqual({ host: "H", pane: 1, ask: "Q?", choice: 2 });
    // a tap (and an old build's yes / no / open) opens the question
    expect(tapTarget(r("com.apple.UNNotificationDefaultActionIdentifier", { host: "H", pane: 1, ask: "Q?" }), new Set())).toEqual({
      host: "H",
      pane: 1,
      ask: "Q?",
    });
    expect(tapTarget(r("yes", { host: "H", pane: 1, ask: "Q?" }), new Set())).not.toHaveProperty("choice");
    // a finish alert has no question: it opens the pane as before
    expect(tapTarget(r("choice-1", { host: "H", pane: 1 }), new Set())).toEqual({ host: "H", pane: 1 });
  });
});
