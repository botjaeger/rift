import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
import ts from "typescript";
import { describe, expect, it, vi } from "vitest";
import * as controlKeys from "../src/controlKeys";
import { applySticky, letterAction } from "../src/keyboard";
import { findAll, load, render, uiDeps, type Node } from "./helpers/render";

// The key panel's Letters page: one tap is one key for the program, never text in the message box.
// Which pane or view gets the key is the fleet's (agentView.test.ts, rules 7 and 8), and that `keys`
// and `text` keep their order past the rate is the client's (client.test.ts).
const { heldMods, letterFace, LETTER_KEYS, NO_MODS, spendMods } = controlKeys;
type Mods = controlKeys.Mods;
const src = (p: string) => readFileSync(new URL(`../src/${p}`, import.meta.url), "utf8");
const none = { ctrl: false, alt: false, shift: false };

describe("the letters and what they send", () => {
  it("four lines of ten, each key once", () => {
    expect(LETTER_KEYS).toHaveLength(40);
    expect(new Set(LETTER_KEYS).size).toBe(40);
    expect(LETTER_KEYS.slice(0, 10).join("")).toBe("1234567890");
    expect(LETTER_KEYS.slice(10, 20).join("")).toBe("qwertyuiop");
    expect(LETTER_KEYS.slice(20, 30).join("")).toBe("asdfghjkl/");
    expect(LETTER_KEYS.slice(30).join(" ")).toBe("shift z x c v b n m . -");
  });
  it("a letter as it is, a capital with shift, a key with ctrl or alt; a digit or a symbol takes none", () => {
    expect(letterAction("y", none)).toEqual({ text: "y" });
    expect(letterAction("y", { ...none, shift: true })).toEqual({ text: "Y" });
    expect(letterAction("x", { ...none, ctrl: true })).toEqual({ keys: ["ctrl+x"] });
    expect(letterAction("x", { ...none, ctrl: true, shift: true })).toEqual({ keys: ["ctrl+x"] });
    expect(letterAction("b", { ...none, alt: true })).toEqual({ keys: ["alt+b"] });
    for (const ch of ["1", "/", ".", "-"]) expect(letterAction(ch, { ...none, ctrl: true }), ch).toEqual({ text: ch });
  });
  it("the key shows and says what it sends", () => {
    expect(letterFace("x", none)).toEqual({ label: "x", name: "X" });
    expect(letterFace("x", { ...none, ctrl: true })).toEqual({ label: "^X", name: "Control X" });
    expect(letterFace("x", { ...none, alt: true })).toEqual({ label: "x", name: "Alt X" });
    expect(letterFace("x", { ...none, shift: true })).toEqual({ label: "X", name: "Capital X" });
    expect(letterFace("1", { ...none, ctrl: true })).toEqual({ label: "1", name: "1" });
    expect(["/", ".", "-"].map((c) => letterFace(c, none).name)).toEqual(["Slash", "Period", "Dash"]);
  });
});

describe("a tap goes out at once, in the order of the taps", () => {
  /** The Composer's own handlers; the modifiers are the screen's state from tap to tap. */
  function composer(edit: (s: string) => string = (s) => s) {
    const source = edit(src("ui/Composer.tsx"));
    const part = (from: string, to: string) => {
      const a = source.indexOf(from);
      const b = source.indexOf(to, a);
      expect(a, from).toBeGreaterThan(0);
      expect(b, to).toBeGreaterThan(a);
      return source.slice(a, b);
    };
    const code = ts.transpileModule(
      part("const sendKeys = async (k: string[]) => {", "\n  // what the field held") + part("const onLetter = (ch: string) => {", "\n  // fn: the panel") + "\nout.on = onLetter; out.direct = onDirect;",
      { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS } },
    ).outputText;
    const sent: string[] = [];
    const setDraft = vi.fn();
    const errors: (string | null)[] = [];
    const state = { mods: NO_MODS as Mods, answer: { ok: true } as object, running: "claude" as string | null };
    // no answer comes before the next tap
    const fleet = {
      sendKeys: (_h: string, _p: number, k: string[]) => (sent.push(`keys ${k.join(" ")}`), Promise.resolve(state.answer)),
      sendText: (_h: string, _p: number, t: string) => (sent.push(`text ${t}`), Promise.resolve(state.answer)),
      setDraft,
    };
    const tap = (ch: string, direct = false) => {
      const out = {} as { on: (ch: string) => void; direct: (id: string) => void };
      runInNewContext(code, {
        out, fleet, letterAction, applySticky, heldMods, spendMods, anyHeld: controlKeys.anyHeld, sticky: state.mods, setSticky: (m: Mods) => (state.mods = m),
        scope: { capture: () => () => true }, setError: (e: string | null) => errors.push(e), keysNeedAuth: () => false, s: { settings: {} }, agent: true,
        hostKey: "h", paneId: 12, running: state.running, draft: "half a message",
      });
      (direct ? out.direct : out.on)(ch);
    };
    return { tap, sent, setDraft, errors, state };
  }
  it("ctrl, x, y without a wait: ctrl+x, then y; the draft stays", () => {
    const c = composer();
    c.state.mods = { ...NO_MODS, ctrl: "once" };
    c.tap("x");
    c.tap("y");
    expect(c.sent).toEqual(["keys ctrl+x", "text y"]);
    expect(c.state.mods).toEqual(NO_MODS);
    expect(c.setDraft).not.toHaveBeenCalled();
  });
  it("space, delete and return: in order with the letters, a held key goes with one of them, the draft stays", () => {
    const c = composer();
    c.tap("l");
    c.tap(" ");
    c.tap("backspace", true);
    c.tap("enter", true);
    c.state.mods = { ...NO_MODS, shift: "once" };
    c.tap("enter", true);
    c.state.mods = { ...NO_MODS, alt: "once" };
    c.tap("backspace", true);
    expect(c.sent).toEqual(["text l", "text  ", "keys backspace", "keys enter", "keys ctrl+j", "keys alt+backspace"]);
    expect(c.state.mods).toEqual(NO_MODS);
    expect(c.setDraft).not.toHaveBeenCalled();
  });
  it("shift is for one letter; a locked ctrl stays", () => {
    const c = composer();
    c.state.mods = { ...NO_MODS, shift: "once" };
    c.tap("y");
    c.tap("y");
    c.state.mods = { ...NO_MODS, ctrl: "locked" };
    c.tap("x");
    c.tap("x");
    expect(c.sent).toEqual(["text Y", "text y", "keys ctrl+x", "keys ctrl+x"]);
  });
  it("a shell at its prompt refuses a letter: the reason, and the draft stays", async () => {
    const c = composer();
    c.state.running = null;
    c.state.answer = { ok: false, code: "busy", message: "This pane is at its prompt; send the command with run." };
    c.tap("y");
    await new Promise((done) => setTimeout(done, 0));
    expect(c.errors.at(-1)).toBe("This pane is at its prompt: typed text goes to programs only.");
    expect(c.setDraft).not.toHaveBeenCalled();
  });
});

// shift was held on the page, the panel put away: no key showed it, and the next Return was a new line
describe("a modifier no key shows", () => {
  it("lets go once the panel is gone, unless the row has its key; one the row shows stays", () => {
    const { shownMods, DEFAULT_KEY_SETS, KEY_SET_NAMES } = controlKeys;
    const held: Mods = { ctrl: "once", alt: "off", shift: "once" };
    for (const name of KEY_SET_NAMES) expect(shownMods(held, DEFAULT_KEY_SETS[name]), name).toEqual({ ...NO_MODS, ctrl: "once" });
    expect(shownMods(held, ["shift", "ctrl"])).toBe(held);
    expect(shownMods({ ctrl: "locked", alt: "locked", shift: "off" }, ["esc"])).toEqual(NO_MODS);
    expect(shownMods(NO_MODS, [])).toBe(NO_MODS);
  });
  it("the message box asks it whenever the panel, the row's keys or the modifiers change", () => {
    const code = src("ui/Composer.tsx");
    expect(code).toMatch(/const seen = panel \? sticky : shownMods\(sticky, rowIds\);\s*if \(seen !== sticky\) setSticky\(seen\);\s*\}, \[panel, sticky, rowIds, setSticky\]\);/);
    expect(code).toContain("const rowIds = s.settings.keySets[keySet];");
  });
});

describe("the page on the panel", () => {
  const tick = vi.fn();
  function draw(mods: Mods = NO_MODS, disabled = false, page = "Letters") {
    const deps = uiDeps("ios", { "expo-router": {}, "./Rows": { Segmented: "Segmented" }, "@/controlKeys": controlKeys, "@/haptics": { latch: tick }, "./ControlRow": { KEY_GAP: 3, KEY_H: 44, KEY_MIN_FONT_SCALE: 0.6, keyIconSize: () => 18 } });
    const { KeyPanel } = load("ui/KeyPanel.tsx", deps, (s) => s.replace('{ tab: "Control" }', () => `{ tab: "${page}" }`)) as { KeyPanel: (p: object) => unknown };
    const onLetter = vi.fn(), onMods = vi.fn(), onChar = vi.fn(), onKey = vi.fn(), onDirect = vi.fn(), onSpace = vi.fn(), onDelete = vi.fn(), onReturn = vi.fn();
    const tree = render(KeyPanel({ height: 300, bottom: 34, disabled, mods, onMods, onLetter, onChar, onKey, onDirect, onSpace, onDelete, onReturn }));
    const key = (name: string): Node => {
      const all = findAll(tree, (n) => n.type === "Pressable" && n.props.accessibilityLabel === name);
      expect(all, name).toHaveLength(1);
      return all[0]!;
    };
    return { tree, key, press: (name: string) => (key(name).props.onPress as () => void)(), onLetter, onMods, onChar, onKey, onDirect, foot: [onSpace, onDelete, onReturn] };
  }
  it("the page's tab is selected, and a letter goes to onLetter only", () => {
    const p = draw();
    const tabs = findAll(p.tree, (n) => n.type === "Segmented")[0]!;
    expect(tabs.props.value).toBe("Letters");
    expect((tabs.props.options as { label: string }[]).map((o) => o.label)).toEqual(["Control", "Letters", "Move", "Fn", "Symbols"]);
    p.press("Y");
    expect(p.onLetter).toHaveBeenCalledExactlyOnceWith("y");
    expect(p.onChar).not.toHaveBeenCalled();
    expect(p.onKey).not.toHaveBeenCalled();
  });
  // space went to the message box while the letters went to the program: "ls -la" came out as "ls-la"
  it("space, delete and return go where the letters go; on another page, to the message box", () => {
    const p = draw();
    for (const name of ["Space", "Delete", "Return"]) p.press(name);
    expect(p.onLetter).toHaveBeenCalledExactlyOnceWith(" ");
    expect(p.onDirect.mock.calls).toEqual([["backspace"], ["enter"]]);
    for (const f of p.foot) expect(f).not.toHaveBeenCalled();
    const other = draw(NO_MODS, false, "Control");
    for (const name of ["Space", "Delete", "Return"]) other.press(name);
    for (const f of other.foot) expect(f).toHaveBeenCalledTimes(1);
    expect(other.onLetter).not.toHaveBeenCalled();
    expect(other.onDirect).not.toHaveBeenCalled();
  });
  it("with ctrl held every letter is Control and its name", () => {
    const p = draw({ ...NO_MODS, ctrl: "once" });
    expect(findAll(p.tree, (n) => String(n.props.accessibilityLabel).startsWith("Control ") && n.type === "Pressable")).toHaveLength(26);
    p.press("Control X");
    expect(p.onLetter).toHaveBeenCalledExactlyOnceWith("x");
  });
  it("shift latches with a tick and says it is selected; out of reach every key is off", () => {
    const p = draw();
    p.press("Shift");
    expect(p.onMods).toHaveBeenCalledExactlyOnceWith({ ...NO_MODS, shift: "once" });
    expect(tick).toHaveBeenCalledTimes(1);
    expect(p.onLetter).not.toHaveBeenCalled();
    const held = draw({ ...NO_MODS, shift: "once" });
    expect(held.key("Shift").props.accessibilityState).toMatchObject({ selected: true });
    held.key("Capital Y");
    held.press("Shift");
    expect(held.onMods).toHaveBeenCalledExactlyOnceWith(NO_MODS);
    expect(draw(NO_MODS, true).key("Y").props.disabled).toBe(true);
  });
  it("five names on the narrowest phone: each tab as wide as its name, and a name shrinks before it is cut", () => {
    expect(src("ui/KeyPanel.tsx")).toMatch(/<Segmented [^\n]*byLabel \/>/);
    const rows = src("ui/Rows.tsx");
    expect(rows).toContain('segmentByLabel: { flexGrow: 1, flexShrink: 1, flexBasis: "auto", minWidth: TOUCH }');
    expect(rows).toContain("adjustsFontSizeToFit={byLabel} minimumFontScale={0.6}");
  });
});
