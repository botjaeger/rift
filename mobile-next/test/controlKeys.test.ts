import { afterEach, describe, expect, it, vi } from "vitest";
import {
  ARROW_KEYS,
  CONTROL_KEYS,
  DEFAULT_KEY_SETS,
  KEY_PANEL,
  KEY_SET_NAMES,
  KEY_SET_TITLES,
  MAX_ROW_KEYS,
  NO_MODS,
  NUB_DEAD,
  NUB_FAR,
  NUB_FAST_MS,
  NUB_SLOW_MS,
  NubDrive,
  PAD_TAP_MS,
  PANEL_TABS,
  panelCaption,
  PressGate,
  ROW_PALETTE,
  anyHeld,
  canAddKey,
  controlKey,
  defaultKeySets,
  heldMods,
  keyName,
  keySetFor,
  keysSubtitle,
  latchTap,
  nubDirection,
  nubInterval,
  padTap,
  spendMods,
  toggleRowKey,
  validKeySets,
  type Mods,
} from "../src/controlKeys";
import { DOUBLE_TAP_MS, isDoubleTap } from "../src/paneView";
import { isKeyName } from "../src/protocol/types";

describe("control keys", () => {
  it("every key in the catalogue is a protocol key, a typed character or a sticky modifier; ids are unique", () => {
    for (const k of CONTROL_KEYS)
      expect(k.sticky ? ["ctrl", "alt", "shift"].includes(k.id) : k.open || k.paste || k.char ? !isKeyName(k.id) : isKeyName(k.id), k.id).toBe(true);
    // a character key types itself
    for (const k of CONTROL_KEYS.filter((c) => c.char !== undefined)) expect([k.id, k.label]).toEqual([k.char, k.char]);
    // the new tab / new pane keys open on the computer, they are never sent as keys
    expect(CONTROL_KEYS.filter((k) => k.open).map((k) => [k.id, k.open, k.label])).toEqual([
      ["new_tab", "tab", "+Tab"],
      ["new_pane", "pane", "+Pane"],
    ]);
    expect(new Set(CONTROL_KEYS.map((k) => k.id)).size).toBe(CONTROL_KEYS.length);
    // every key of every default set is in the catalogue
    for (const name of KEY_SET_NAMES) for (const id of DEFAULT_KEY_SETS[name]) expect(controlKey(id), id).toBeDefined();
  });

  it("the Edit row sheet's palette offers every key a row can hold, once, and never an arrow (the arrow key has them)", () => {
    const offered = ROW_PALETTE.flatMap((g) => g.ids);
    expect(new Set(offered).size).toBe(offered.length);
    for (const id of offered) expect(controlKey(id), id).toBeDefined();
    for (const id of ARROW_KEYS) expect(offered).not.toContain(id);
    expect([...offered].sort()).toEqual(CONTROL_KEYS.map((k) => k.id).filter((id) => !ARROW_KEYS.includes(id)).sort());
    expect(ROW_PALETTE.map((g) => g.title)).toEqual(["Control", "Move", "Fn", "Symbols", "More"]);
  });

  it("the key panel: Control / Move / Fn / Symbols, each key a known one; Control's say what they do", () => {
    expect(PANEL_TABS).toEqual(["Control", "Move", "Fn", "Symbols"]);
    for (const t of PANEL_TABS) for (const p of KEY_PANEL[t]) expect(controlKey(p.id), p.id).toBeDefined();
    // the word under each is the key's one name (keyName), as the row key and the Edit row say it
    expect(KEY_PANEL.Control.map((p) => `${controlKey(p.id)!.label} ${panelCaption(p) ?? ""}`.trim())).toEqual([
      "⌃C interrupt",
      "⌃D end input",
      "⌃Z suspend",
      "⌃R history",
      "⌃L redraw",
      "⌃A line start",
      "⌃E line end",
      "⌃U clear line",
      "⌃W delete word",
      "⌃K delete to end",
      "esc",
      "tab",
    ]);
    for (const p of KEY_PANEL.Control) if (panelCaption(p)) expect(panelCaption(p)).toBe(keyName(controlKey(p.id)!).toLowerCase());
    // the panel sends: ⌃C is the protocol's ctrl+c (it stops `sleep 9`)
    expect(isKeyName(KEY_PANEL.Control[0]!.id)).toBe(true);
    expect(KEY_PANEL.Move.map((p) => p.id)).toEqual(["up", "down", "left", "right", "home", "end", "pageup", "pagedown", "shift+tab", "enter"]);
    expect(KEY_PANEL.Fn).toHaveLength(12);
    expect(KEY_PANEL.Symbols.every((p) => controlKey(p.id)!.char === p.id)).toBe(true);
  });

  it("the three default sets of phone plan §4, each in room of the row", () => {
    const labels = (ids: readonly string[]) => ids.map((id) => controlKey(id)!.label).join(" ");
    expect(labels(DEFAULT_KEY_SETS.shell)).toBe("esc tab ctrl alt | ~");
    expect(labels(DEFAULT_KEY_SETS.agent)).toBe("esc ctrl tab / @");
    expect(labels(DEFAULT_KEY_SETS.screen)).toBe("esc ctrl q / F9");
    expect(KEY_SET_TITLES).toEqual({ shell: "Shell", agent: "Claude", screen: "Full screen" });
    for (const name of KEY_SET_NAMES) expect(DEFAULT_KEY_SETS[name].length).toBeLessThanOrEqual(MAX_ROW_KEYS);
    // ⌃C is one key, not ⌃ then C
    expect(controlKey("ctrl+c")!.sticky).toBeUndefined();
    // each call is a fresh copy: an edit never changes the defaults
    const a = defaultKeySets();
    a.shell.push("esc");
    expect(defaultKeySets().shell).toEqual(DEFAULT_KEY_SETS.shell);
  });

  it("a full set takes no more keys: six (the arrow key and fn come on top)", () => {
    expect(MAX_ROW_KEYS).toBe(6);
    const full = ["esc", "tab", "ctrl", "alt", "|", "~"];
    expect(canAddKey(full)).toBe(false);
    expect(canAddKey(full.slice(0, 5))).toBe(true);
    expect(keysSubtitle(6)).toBe("6 of 6 · Row is full");
    expect(keysSubtitle(4)).toBe("4 of 6 · Room for 2 more");
    expect(keysSubtitle(0)).toBe("0 of 6 · Room for 6 more");
  });

  it("the Edit row sheet's tap: a key in the row goes, one not in it goes to the end, a seventh is refused (4.5)", () => {
    const full = [...DEFAULT_KEY_SETS.shell];
    expect(toggleRowKey(full, "f5")).toEqual({ ids: full, full: true });
    expect(toggleRowKey(full, "tab")).toEqual({ ids: ["esc", "ctrl", "alt", "|", "~"], full: false });
    expect(toggleRowKey(["esc"], "f5")).toEqual({ ids: ["esc", "f5"], full: false });
    // arrows and unknown ids change nothing
    expect(toggleRowKey(["esc"], "up")).toEqual({ ids: ["esc"], full: false });
    expect(toggleRowKey(["esc"], "nope")).toEqual({ ids: ["esc"], full: false });
  });

  it("every catalogue key names what it does (tip, a11y hint)", () => {
    for (const k of CONTROL_KEYS) expect(k.tip.length, k.id).toBeGreaterThan(10);
    expect(keyName(controlKey("ctrl+c")!)).toBe("Interrupt");
    expect(keyName(controlKey("ctrl+r")!)).toBe("History");
    expect(controlKey("|")!.tip).toBe("Types |: sends one command's output to the next");
  });

  it("a long press (the Edit row sheet) does not send; a tap sends", () => {
    const sent: string[] = [];
    const gate = new PressGate();
    const press = (long: boolean) => {
      gate.begin();
      if (long) gate.longPress();
      if (gate.release() === "send") sent.push("x");
    };
    press(true);
    expect(sent).toEqual([]);
    press(false);
    expect(sent).toEqual(["x"]);
    press(true);
    press(true);
    expect(sent).toEqual(["x"]);
  });
});

describe("the arrow key's pad", () => {
  it("a tap opens it to stay; a slide, a long hold or a tap on an open pad closes it", () => {
    expect(padTap({ far: 0, ms: 120, wasOpen: false })).toBe(true);
    expect(padTap({ far: NUB_DEAD - 1, ms: PAD_TAP_MS - 1, wasOpen: false })).toBe(true);
    expect(padTap({ far: NUB_DEAD, ms: 120, wasOpen: false })).toBe(false);
    expect(padTap({ far: 0, ms: PAD_TAP_MS, wasOpen: false })).toBe(false);
    expect(padTap({ far: 0, ms: 120, wasOpen: true })).toBe(false);
  });
});

describe("which set the row shows", () => {
  // the pane's state over time, as the pane screen reads it: an agent flag and the alternate screen
  const at = (agent: boolean, alt: boolean) => keySetFor({ agent, alt });

  it("a shell's prompt and a command in the blocks: Shell; a coding agent on either screen: Claude; another full-screen program: Full screen", () => {
    expect(at(false, false)).toBe("shell");
    expect(at(true, false)).toBe("agent");
    expect(at(true, true)).toBe("agent");
    expect(at(false, true)).toBe("screen");
  });

  it("follows the program mid-session: shell → vim → back to the shell; claude starts and quits", () => {
    const session = [
      [false, false], // the prompt
      [false, true], // vim opened from it
      [false, false], // :q, back at the prompt
      [true, false], // claude (its classic renderer, the primary screen)
      [true, true], // claude's fullscreen renderer
      [false, false], // claude quits
    ] as const;
    expect(session.map(([agent, alt]) => at(agent, alt))).toEqual(["shell", "screen", "shell", "agent", "agent", "shell"]);
  });
});

describe("the sets as stored", () => {
  it("before the sets: a customised list becomes the Shell set; the others keep their defaults", () => {
    const custom = ["esc", "ctrl+c", "f5", "ctrl+r"];
    expect(validKeySets(undefined, custom)).toEqual({ shell: custom, agent: [...DEFAULT_KEY_SETS.agent], screen: [...DEFAULT_KEY_SETS.screen] });
    // its arrows went to the arrow key, junk and doubles are dropped, the order kept
    expect(validKeySets(undefined, ["tab", "up", "nope", "tab", 3, "esc"]).shell).toEqual(["tab", "esc"]);
    // a customised empty list stays empty
    expect(validKeySets(undefined, []).shell).toEqual([]);
    // a set stored when a row held eight keeps its first six
    const eight = ["ctrl+c", "tab", "|", "~", "-", "esc", "ctrl+r", "ctrl+d"];
    expect(validKeySets({ shell: eight, agent: ["esc"] })).toEqual({ shell: eight.slice(0, 6), agent: ["esc"], screen: [...DEFAULT_KEY_SETS.screen] });
  });

  it("a set still at its default from before the fn row takes the new default; a changed one stays", () => {
    const old = { shell: ["tab", "ctrl+c", "ctrl+r", "|", "~", "-"], agent: ["esc", "shift+tab", "enter", "/", "@", "ctrl+c"], screen: ["esc", ":", "ctrl", "tab", "q", "ctrl+c"] };
    expect(validKeySets(old)).toEqual(defaultKeySets());
    expect(validKeySets({ ...old, shell: ["tab", "ctrl+c"] }).shell).toEqual(["tab", "ctrl+c"]);
  });

  it("an untouched user (no list, or any default the one list ever had) gets every default set", () => {
    const defaults = defaultKeySets();
    expect(validKeySets(undefined, undefined)).toEqual(defaults);
    for (const old of [
      ["esc", "tab", "ctrl", "enter", "paste"],
      ["ctrl+c", "esc", "tab", "ctrl", "up", "down"],
      ["esc", "tab", "ctrl+c", "ctrl", "left", "up", "down", "right"],
      ["esc", "tab", "ctrl+c", "ctrl", "up", "down", "enter", "ctrl+j"],
      ["esc", "tab", "ctrl+c", "ctrl", "up", "down", "enter"],
    ])
      expect(validKeySets(undefined, old), old.join(" ")).toEqual(defaults);
    // the same keys in another order were chosen: kept
    expect(validKeySets(undefined, ["tab", "esc", "ctrl", "enter", "paste"]).shell).toEqual(["tab", "esc", "ctrl", "enter", "paste"]);
  });

  it("stored sets: each its own list; a missing or broken one is its default; the old list is ignored then", () => {
    const sets = validKeySets({ shell: ["esc"], agent: "nope", screen: ["q", "up", "q", "ctrl"] }, ["f1"]);
    expect(sets).toEqual({ shell: ["esc"], agent: [...DEFAULT_KEY_SETS.agent], screen: ["q", "ctrl"] });
    expect(validKeySets({ agent: [] }).agent).toEqual([]);
    expect(validKeySets([], ["f1"]).shell).toEqual(["f1"]);
  });
});

describe("latched modifiers", () => {
  it("a tap latches for the next key; a quick second tap locks; a later one, or a tap when locked, lets go", () => {
    // the taps' times as the row reads them (the screen's own double tap)
    const tap = (cur: Parameters<typeof latchTap>[0], prev: number | null, now: number) => latchTap(cur, isDoubleTap(prev, now));
    expect(tap("off", null, 1000)).toBe("once");
    expect(tap("once", 1000, 1000 + DOUBLE_TAP_MS - 1)).toBe("locked");
    expect(tap("once", 1000, 1000 + DOUBLE_TAP_MS + 1)).toBe("off");
    expect(tap("locked", 1000, 1050)).toBe("off");
  });

  it("a latched modifier goes with the next key and lets go; a locked one stays", () => {
    const m: Mods = { ctrl: "once", alt: "locked", shift: "off" };
    expect(heldMods(m)).toEqual({ ctrl: true, alt: true, shift: false });
    expect(spendMods(m)).toEqual({ ctrl: "off", alt: "locked", shift: "off" });
    expect(anyHeld(spendMods(spendMods(m)))).toBe(true);
    expect(anyHeld(spendMods({ ...m, alt: "off" }))).toBe(false);
    expect(anyHeld(NO_MODS)).toBe(false);
  });
});

describe("the arrow nub", () => {
  afterEach(() => vi.useRealTimers());

  it("points along the slide's larger axis; nothing inside the dead zone", () => {
    expect(nubDirection(0, 0)).toBeNull();
    expect(nubDirection(NUB_DEAD - 1, 0)).toBeNull();
    expect(nubDirection(NUB_DEAD, 0)).toBe("right");
    expect(nubDirection(-20, 5)).toBe("left");
    expect(nubDirection(3, -20)).toBe("up");
    expect(nubDirection(-6, 30)).toBe("down");
  });

  it("repeats slower near, faster further, never faster than the fastest", () => {
    expect(nubInterval(NUB_DEAD - 0.5)).toBeNull();
    expect(nubInterval(NUB_DEAD)).toBe(NUB_SLOW_MS);
    expect(nubInterval(NUB_FAR)).toBe(NUB_FAST_MS);
    expect(nubInterval(NUB_FAR * 4)).toBe(NUB_FAST_MS);
    const mid = nubInterval((NUB_DEAD + NUB_FAR) / 2)!;
    expect(mid).toBeLessThan(NUB_SLOW_MS);
    expect(mid).toBeGreaterThan(NUB_FAST_MS);
  });

  it("a hold and slide sends arrows that way, repeating, faster further, and stops on release", () => {
    vi.useFakeTimers();
    const sent: string[] = [];
    const d = new NubDrive();
    d.send((a) => sent.push(a));
    d.start();
    d.move(2, 1);
    expect(sent).toEqual([]);
    d.move(0, 12);
    expect(sent).toEqual(["down"]);
    vi.advanceTimersByTime(nubInterval(12)! * 3);
    expect(sent).toHaveLength(4);
    // further: faster
    d.move(0, NUB_FAR);
    const before = sent.length;
    vi.advanceTimersByTime(nubInterval(12)! * 3);
    expect(sent.length - before).toBeGreaterThan(3);
    // released anywhere: no more
    d.end();
    const after = sent.length;
    vi.advanceTimersByTime(5000);
    expect(sent).toHaveLength(after);
    expect(d.repeating).toBe(false);
    expect(new Set(sent)).toEqual(new Set(["down"]));
  });

  it("a tap without a slide sends nothing; a quick flick sends one arrow; turning changes the arrow", () => {
    vi.useFakeTimers();
    const sent: string[] = [];
    const d = new NubDrive();
    d.send((a) => sent.push(a));
    d.start();
    d.end();
    vi.advanceTimersByTime(1000);
    expect(sent).toEqual([]);
    d.start();
    d.move(-20, 0);
    d.end();
    vi.advanceTimersByTime(1000);
    expect(sent).toEqual(["left"]);
    d.start();
    d.move(20, 0);
    d.move(0, -40);
    vi.advanceTimersByTime(nubInterval(20)!);
    d.end();
    expect(sent).toEqual(["left", "right", "up"]);
  });
});
