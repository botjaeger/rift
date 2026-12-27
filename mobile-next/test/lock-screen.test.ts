// The lock screen (the UxLock board): the one Live Activity's plan, the question alert's actions
// and its interruption level.
import { describe, expect, it } from "vitest";
import type { AskedView, HostView } from "../src/fleet";
import { livePlan, liveState, type LiveState } from "../src/live";
import { alertChoices, askCategory, interruptionLevel, MAX_ALERT_ACTIONS } from "../src/notify";
import type { Pane, Tab, Waiting } from "../src/protocol/types";

const pane = (id: number, extra: Partial<Pane> = {}): Pane => ({
  id,
  active: false,
  cwd: null,
  job: null,
  last_command: null,
  last_exit: null,
  ...extra,
});
const tab = (panes: Pane[], title: string, index = 0): Tab => ({ index, title, active: index === 0, panes });
const host = (key: string, tabs: Tab[], notifications?: boolean): HostView =>
  ({
    record: { key, name: `host-${key}`, addresses: ["10.0.0.1:1"], permission: "operate", pairedAt: "", ...(notifications === false ? { notifications } : {}) },
    conn: { status: "open" },
    gateway: null,
    welcome: null,
    windows: [{ pid: 1, tabs }],
    notice: null,
    lastSeen: null,
  }) as unknown as HostView;
const ask = (prompt: string, choices = ["Yes", "No"]): Waiting => ({ kind: "choice", prompt, choices, selected: 0, numbered: true, context: [] });

describe("the one Live Activity", () => {
  const cargo: AskedView = { host: "A", pane: 1, command: "cargo test", at: 1_000 };

  it("ends when nothing waits or works (0 → end), and starts on the first", () => {
    const idle = [host("A", [tab([pane(1)], "project1")])];
    expect(liveState([], idle, () => null, true)).toBeNull();
    expect(livePlan(null, null)).toBeNull();
    const one = liveState([cargo], idle, () => null, true)!;
    expect(livePlan(null, one)).toBe("start");
    expect(livePlan(one, liveState([], idle, () => null, true))).toBe("end");
  });

  it("shows one question with its tab and the pane Answer opens", () => {
    const hosts = [host("A", [tab([pane(2, { waiting: ask("Create file docs/json.md?") })], "project2")])];
    expect(liveState([], hosts, () => 5, true)).toEqual({
      need: 1,
      working: 0,
      line: "project2: Create file docs/json.md?",
      link: "rift://host/A/pane/2",
    });
  });

  it("names only the tab with Show the command off", () => {
    const asks = [host("A", [tab([pane(2, { waiting: ask("Run deploy --token x?"), cwd: "/code/api", active: true })], "project2")])];
    expect(liveState([], asks, () => 5, false)).toEqual({ need: 1, working: 0, line: "project2", link: "rift://host/A/pane/2" });
    // no folder known: the computer uses the program's own title, which can be the command line
    const bare = [host("A", [tab([pane(1)], "deploy --token x")])];
    expect(liveState([{ ...cargo, command: "deploy --token x" }], bare, () => null, false)).toMatchObject({ working: 1, line: "Tab 1" });
  });

  it("counts three questions and one working wait, and shows the newest question", () => {
    const hosts = [
      host("A", [tab([pane(1), pane(2, { waiting: ask("Old?") })], "project1"), tab([pane(3, { waiting: ask("Newest?") })], "project2", 1)]),
      host("B/c", [tab([pane(4, { waiting: ask("Middle?") })], "api")]),
    ];
    const since: Record<number, number> = { 2: 100, 3: 300, 4: 200 };
    const s = liveState([cargo], hosts, (_h, p) => since[p] ?? null, true)!;
    expect(s).toEqual({ need: 3, working: 1, line: "project2: Newest?", link: "rift://host/A/pane/3" });
    // the newest is asked on the other computer now: it rotates to that one
    since[4] = 400;
    expect(liveState([cargo], hosts, (_h, p) => since[p] ?? null, true)).toMatchObject({ line: "api: Middle?", link: "rift://host/B%2Fc/pane/4" });
  });

  it("with no question, shows the working count and the newest working command", () => {
    const hosts = [host("A", [tab([pane(1)], "project1"), tab([pane(5)], "api", 1)])];
    const build: AskedView = { host: "A", pane: 5, command: "pnpm build", at: 2_000 };
    expect(liveState([cargo, build], hosts, () => null, true)).toEqual({
      need: 0,
      working: 2,
      line: "api: pnpm build",
      link: "rift://host/A/pane/5",
    });
  });

  it("a question answered elsewhere updates it to the next one, then to the working line", () => {
    const asking = (panes: Pane[]) => [host("A", [tab(panes, "project1")])];
    const since = (_h: string, p: number) => p * 10;
    const both = liveState([cargo], asking([pane(1), pane(2, { waiting: ask("First?") }), pane(3, { waiting: ask("Second?") })]), since, true)!;
    expect(both).toMatchObject({ need: 2, working: 1, line: "project1: Second?" });
    const one = liveState([cargo], asking([pane(1), pane(2, { waiting: ask("First?") }), pane(3)]), since, true)!;
    expect(one).toMatchObject({ need: 1, line: "project1: First?" });
    expect(livePlan(both, one)).toBe("update");
    expect(livePlan(one, { ...one })).toBeNull();
    const none = liveState([cargo], asking([pane(1), pane(2), pane(3)]), since, true)!;
    expect(none).toEqual({ need: 0, working: 1, line: "project1: cargo test", link: "rift://host/A/pane/1" });
    expect(livePlan(one, none)).toBe("update");
  });

  it("leaves out questions on a computer whose notifications are off, and a wait whose pane asks counts as needing you", () => {
    const muted = [host("A", [tab([pane(2, { waiting: ask("Muted?") })], "project2")], false)];
    expect(liveState([], muted, () => 1, true)).toBeNull();
    const asks = [host("A", [tab([pane(1, { waiting: ask("Run it?") })], "project1")])];
    expect(liveState([cargo], asks, () => 1, true)).toMatchObject({ need: 1, working: 0 });
  });

  it("changes only when what it shows changes", () => {
    const s: LiveState = { need: 1, working: 0, line: "x", link: "rift://host/A/pane/1" };
    expect(livePlan(s, { ...s, working: 1 })).toBe("update");
    expect(livePlan(s, { ...s, link: "rift://host/A/pane/2" })).toBe("update");
  });
});

describe("a question's alert", () => {
  const claude: Waiting = ask("Do you want to create json.md?", [
    "Yes",
    "Yes, allow all edits during this session (shift+tab)",
    "No, and tell Claude what to do differently (esc)",
  ]);

  it("carries the program's own choices, the explain one a text reply, and no Open", () => {
    const c = askCategory(claude, true)!;
    expect(c.actions).toEqual([
      { identifier: "choice-0", buttonTitle: "Yes", options: { opensAppToForeground: true, isAuthenticationRequired: true } },
      { identifier: "choice-1", buttonTitle: "Yes, allow all edi…ring this session", options: { opensAppToForeground: true, isAuthenticationRequired: true } },
      {
        identifier: "choice-2",
        buttonTitle: "No, and tell Claud…to do differently",
        textInput: { submitButtonTitle: "Send", placeholder: "What should it do instead?" },
        options: { opensAppToForeground: true, isAuthenticationRequired: true },
      },
    ]);
    expect(c.actions.some((a) => /open/i.test(a.buttonTitle))).toBe(false);
    // the same actions, the same category; others, another
    expect(askCategory({ ...claude, prompt: "Another?" }, true)!.id).toBe(c.id);
    expect(askCategory(ask("Q", ["Yes", "No"]), true)!.id).not.toBe(c.id);
    expect(c.id).toMatch(/^rift-ask-[0-9a-f]{8}$/);
  });

  it("never carries more than four: five choices keep the first three and the explain No, else the first four", () => {
    const five = ask("Q?", ["Yes", "Yes, always", "Maybe", "Skip", "No, and tell it why"]);
    expect(alertChoices(five)).toEqual([0, 1, 2, 4]);
    expect(askCategory(five, true)!.actions.map((a) => a.identifier)).toEqual(["choice-0", "choice-1", "choice-2", "choice-4"]);
    expect(askCategory(five, true)!.actions.at(-1)).toHaveProperty("textInput");
    const noExplain = ask("Q?", ["a", "b", "c", "d", "e"]);
    expect(alertChoices(noExplain)).toEqual([0, 1, 2, 3]);
    // four choices: all of them
    const four = ask("Q?", ["Yes", "b", "c", "No, explain"]);
    expect(alertChoices(four)).toEqual([0, 1, 2, 3]);
    for (const w of [five, noExplain, four, claude]) expect(askCategory(w, true)!.actions.length).toBeLessThanOrEqual(MAX_ALERT_ACTIONS);
  });

  it("has no actions with Show the command off: a choice can name the command", () => {
    expect(askCategory(claude, false)).toBeNull();
  });

  it("has no actions for a password or other input (a tap opens it)", () => {
    expect(askCategory({ kind: "password", prompt: "Password:", choices: [], selected: 0, numbered: false, context: [] }, true)).toBeNull();
    expect(alertChoices({ kind: "input", prompt: "Name?", choices: [], selected: 0, numbered: false, context: [] })).toEqual([]);
  });

  it("is Time Sensitive for a blocked agent where the build may, ordinary for a finished command", () => {
    expect(interruptionLevel(true, true)).toBe("timeSensitive");
    expect(interruptionLevel(true, false)).toBe("active");
    expect(interruptionLevel(false, true)).toBe("active");
  });
});
