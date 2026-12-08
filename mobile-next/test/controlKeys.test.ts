import { afterEach, describe, expect, it, vi } from "vitest";
import {
  ARROW_KEYS,
  CONTROL_KEYS,
  DEFAULT_KEY_SETS,
  KEY_SET_NAMES,
  MAX_ROW_KEYS,
  NO_MODS,
  NUB_DEAD,
  NUB_FAR,
  NUB_FAST_MS,
  NUB_SLOW_MS,
  NubDrive,
  PressGate,
  addChoices,
  anyHeld,
  canAddKey,
  controlKey,
  defaultKeySets,
  editKeys,
  FKEYS_CHIP,
  heldMods,
  keyName,
  keySetFor,
  keyTipTitle,
  latchTap,
  moveKeyTo,
  nubDirection,
  nubInterval,
  spendMods,
  toggleKey,
  validKeySets,
  type KeyEdit,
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
    expect(addChoices(DEFAULT_KEY_SETS.shell).map((c) => c.label)).toEqual(expect.arrayContaining(["+Tab", "+Pane", "Paste"]));
    expect(new Set(CONTROL_KEYS.map((k) => k.id)).size).toBe(CONTROL_KEYS.length);
    // every key of every default set is in the catalogue
    for (const name of KEY_SET_NAMES) for (const id of DEFAULT_KEY_SETS[name]) expect(controlKey(id), id).toBeDefined();
  });

  it("drag to reorder moves a key anywhere, clamped to the row", () => {
    expect(moveKeyTo(["a", "b", "c", "d"], 0, 2)).toEqual(["b", "c", "a", "d"]);
    expect(moveKeyTo(["a", "b", "c", "d"], 3, 0)).toEqual(["d", "a", "b", "c"]);
    expect(moveKeyTo(["a", "b", "c"], 1, 9)).toEqual(["a", "c", "b"]);
    expect(moveKeyTo(["a", "b", "c"], 1, -4)).toEqual(["b", "a", "c"]);
    expect(moveKeyTo(["a", "b"], 5, 0)).toEqual(["a", "b"]);
  });

  it("the tray and Add a key: every key not in the set and never an arrow, in the UxKeyEdit board's order, found by a search", () => {
    const add = addChoices(DEFAULT_KEY_SETS.shell);
    // the board's tray for the Shell set: Esc ⌃D ⌃Z ⌃L ⌥ ⇧ Home End PgUp PgDn F1 & * Paste
    expect(add.slice(0, 14).map((c) => c.label)).toEqual(["Esc", "⌃D", "⌃Z", "⌃L", "⌥", "⇧", "Home", "End", "PgUp", "PgDn", FKEYS_CHIP, "&", "*", "Paste"]);
    // the arrows are the nub's: never offered, never added
    for (const id of ARROW_KEYS) expect(add.some((c) => c.ids[0] === id)).toBe(false);
    expect(toggleKey(["esc"], "up", true)).toEqual(["esc"]);
    // the function keys: one F1–F12 chip holding the twelve; laid out one by one when it is tapped
    const f = add.find((c) => c.label === FKEYS_CHIP)!;
    expect(f.ids).toEqual(Array.from({ length: 12 }, (_, i) => `f${i + 1}`));
    expect(addChoices(DEFAULT_KEY_SETS.shell, "", true).filter((c) => /^F\d+$/.test(c.label))).toHaveLength(12);
    expect(addChoices([...DEFAULT_KEY_SETS.shell, "f5"]).find((c) => c.label === FKEYS_CHIP)!.ids).toHaveLength(11);
    // a search finds each one
    expect(addChoices(DEFAULT_KEY_SETS.shell, "f5").map((c) => c.label)).toEqual(["F5"]);
    expect(addChoices(CONTROL_KEYS.map((k) => k.id))).toEqual([]);
    // the search: by name, short word or id, any case; nothing when nothing matches
    expect(addChoices(DEFAULT_KEY_SETS.shell, "back tab").map((c) => c.ids[0])).toEqual(["shift+tab"]);
    expect(addChoices(DEFAULT_KEY_SETS.shell, "PgUp").map((c) => c.ids[0])).toEqual(["pageup"]);
    expect(addChoices(DEFAULT_KEY_SETS.shell, "suspend").map((c) => c.ids[0])).toEqual(["ctrl+z"]);
    expect(addChoices(DEFAULT_KEY_SETS.shell, "pipe")).toEqual([]);
    expect(addChoices(DEFAULT_KEY_SETS.agent, "pipe").map((c) => c.ids[0])).toEqual(["|"]);
    expect(addChoices(DEFAULT_KEY_SETS.shell, "  ")).toEqual(add);
    expect(addChoices(DEFAULT_KEY_SETS.shell, "zzz")).toEqual([]);
  });

  it("the three default sets of the UxKeys board, each in room of the row", () => {
    const labels = (ids: readonly string[]) => ids.map((id) => controlKey(id)!.label);
    expect(labels(DEFAULT_KEY_SETS.shell)).toEqual(["Tab", "⌃C", "⌃R", "|", "~", "-"]);
    expect(labels(DEFAULT_KEY_SETS.agent)).toEqual(["Esc", "⇧Tab", "↵", "/", "@", "⌃C"]);
    expect(labels(DEFAULT_KEY_SETS.screen)).toEqual(["Esc", ":", "⌃", "Tab", "q", "⌃C"]);
    for (const name of KEY_SET_NAMES) expect(DEFAULT_KEY_SETS[name].length).toBeLessThanOrEqual(MAX_ROW_KEYS);
    // ⌃C is one key, not ⌃ then C
    expect(controlKey("ctrl+c")!.sticky).toBeUndefined();
    // each call is a fresh copy: an edit never changes the defaults
    const a = defaultKeySets();
    a.shell.push("esc");
    expect(defaultKeySets().shell).toEqual(DEFAULT_KEY_SETS.shell);
  });

  it("a full set takes no more keys: eight (the KeysFull board)", () => {
    expect(MAX_ROW_KEYS).toBe(8);
    const full = ["esc", "tab", "ctrl", "enter", "paste", "ctrl+c", "alt", "shift"];
    expect(canAddKey(full)).toBe(false);
    expect(canAddKey(full.slice(0, 7))).toBe(true);
    expect(toggleKey(full, "f5", true)).toEqual(full);
    expect(toggleKey(full, "esc", false)).toHaveLength(7);
    expect(canAddKey(toggleKey(full, "esc", false))).toBe(true);
  });

  it("every catalogue key names what it does (tip, a11y hint)", () => {
    for (const k of CONTROL_KEYS) {
      expect(k.tip.length, k.id).toBeGreaterThan(10);
      expect(keyTipTitle(k), k.id).toBe(keyName(k));
    }
    // the KeysTip board's card: the name Settings › Keys lists it by
    expect(keyTipTitle(controlKey("ctrl+c")!)).toBe("Interrupt");
    expect(keyName(controlKey("ctrl+r")!)).toBe("History");
    expect(controlKey("|")!.tip).toBe("Types |: sends one command's output to the next");
  });

  it("a long press (tip or edit mode) does not send; a tap sends", () => {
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

  it("toggles: on adds at the end (once), off removes; unknown ids are not added", () => {
    expect(toggleKey(["esc"], "f5", true)).toEqual(["esc", "f5"]);
    expect(toggleKey(["esc", "f5"], "esc", true)).toEqual(["esc", "f5"]);
    expect(toggleKey(["esc", "f5"], "esc", false)).toEqual(["f5"]);
    expect(toggleKey(["esc"], "rm", true)).toEqual(["esc"]);
  });
});

describe("which set the row shows", () => {
  // the pane's state over time, as the pane screen reads it: an agent flag and the alternate screen
  const at = (agent: boolean, alt: boolean) => keySetFor({ agent, alt });

  it("a shell's prompt and a command in the blocks: Shell; a coding agent on either screen: Agent; another full-screen program: Full screen", () => {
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
    // its arrows went to the nub, junk and doubles are dropped, the order kept
    expect(validKeySets(undefined, ["tab", "up", "nope", "tab", 3, "esc"]).shell).toEqual(["tab", "esc"]);
    // a customised empty list stays empty
    expect(validKeySets(undefined, []).shell).toEqual([]);
    // a customised set of the old seven (and a full eight) is kept as stored, order and all
    const seven = ["ctrl+c", "tab", "|", "~", "-", "esc", "ctrl+r"];
    expect(validKeySets({ shell: seven }).shell).toEqual(seven);
    const eight = [...seven, "ctrl+d"];
    expect(validKeySets({ shell: eight, agent: ["esc"] })).toEqual({ shell: eight, agent: ["esc"], screen: [...DEFAULT_KEY_SETS.screen] });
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

describe("edit mode", () => {
  const start = (set: KeyEdit["set"] = "shell"): KeyEdit => ({ set, sets: defaultKeySets() });

  it("removes every key of the set, one ✕ at a time; the other sets stay", () => {
    let e = start();
    for (const id of DEFAULT_KEY_SETS.shell) e = editKeys(e, { type: "remove", id });
    expect(e.sets.shell).toEqual([]);
    expect(e.sets.agent).toEqual(DEFAULT_KEY_SETS.agent);
    expect(e.sets.screen).toEqual(DEFAULT_KEY_SETS.screen);
  });

  it("adds a tray key at the end; a key the set has is refused (nothing changes), so is an eighth", () => {
    const fresh = start();
    // a key the set has, with room left: refused, not moved to the end
    expect(editKeys(fresh, { type: "add", id: "tab" })).toBe(fresh);
    const e = editKeys(fresh, { type: "add", id: "esc" });
    expect(e.sets.shell).toEqual([...DEFAULT_KEY_SETS.shell, "esc"]);
    expect(editKeys(e, { type: "add", id: "esc" })).toBe(e);
    expect(editKeys(e, { type: "add", id: "tab" })).toBe(e);
    expect(editKeys(e, { type: "add", id: "f5" }).sets.shell).toHaveLength(MAX_ROW_KEYS);
    expect(editKeys(e, { type: "add", id: "up" })).toBe(e);
  });

  it("edits another set while one is in use: the chip picks it, the change lands there only", () => {
    // the Shell set is in use (the row opened on it); the Agent chip is chosen
    const e = editKeys(start("shell"), { type: "pick", set: "agent" });
    expect(e.set).toBe("agent");
    const moved = editKeys(e, { type: "move", from: 5, to: 0 });
    expect(moved.sets.agent).toEqual(["ctrl+c", "esc", "shift+tab", "enter", "/", "@"]);
    expect(moved.sets.shell).toEqual(DEFAULT_KEY_SETS.shell);
    const removed = editKeys(moved, { type: "remove", id: "@" });
    expect(removed.sets.agent).not.toContain("@");
    expect(removed.sets.shell).toEqual(DEFAULT_KEY_SETS.shell);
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
