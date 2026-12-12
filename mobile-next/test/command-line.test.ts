import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
import ts from "typescript";
import { describe, expect, it, vi } from "vitest";
import { returnTakes } from "../src/chips";
import { anyHeld, heldMods, NO_MODS, spendMods, type Mods } from "../src/controlKeys";

// The command line redesign board: one line with one job each side, context you can tap, the
// completions closest to the keyboard with the first one taken by Return, a running program's Stop.
// The field, the keyboard and the layout's pixels stay device checks.

const source = readFileSync(new URL("../src/ui/Composer.tsx", import.meta.url), "utf8");

describe("Return takes the first completion", () => {
  it("at the end, or wherever the cursor put the new line", () => {
    expect(returnTakes("git pu", "git pu\n", "git pull")).toBe("git pull");
    expect(returnTakes("git pu", "git\n pu", "git pull")).toBe("git pull");
  });
  it("nothing to take, or not one new line: the field keeps what was typed", () => {
    expect(returnTakes("git pu", "git pu\n", undefined)).toBeNull();
    expect(returnTakes("git pu", "git pul", "git pull")).toBeNull();
    expect(returnTakes("git pu", "git pu\n\n", "git pull")).toBeNull();
    // a pasted line with a break is a paste, not Return
    expect(returnTakes("", "ls\n", "ls -la")).toBeNull();
  });

  // the field's own handler, from the screen's source: Return at a prompt puts the completion in
  const onChange = (running: string | null, sticky: Mods = NO_MODS) => {
    const start = source.indexOf("const onChange = (typed: string) => {");
    const end = source.indexOf("\n  const onOpen", start);
    expect(start).toBeGreaterThan(0);
    const compiled = ts.transpileModule(`${source.slice(start, end)}\nexports.on = onChange;`, {
      compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS },
    }).outputText;
    const setDraft = vi.fn();
    const moveCursor = vi.fn();
    const sendKeys = vi.fn();
    const out = { on: (_t: string) => {} };
    runInNewContext(compiled, {
      exports: out,
      running,
      sticky,
      draft: "git pu",
      rows: [{ text: "git pull" }, { text: "git push" }],
      returnTakes,
      plainPunctuation: (t: string) => t,
      setError: () => {},
      setSticky: () => {},
      anyHeld,
      heldMods,
      spendMods,
      insertedChar: (a: string, b: string) => b.slice(a.length) || null,
      stickyKey: (ch: string) => `ctrl+${ch === "\n" ? "j" : ch}`,
      sendKeys,
      moveCursor,
      hostKey: "host",
      paneId: 3,
      pk: "host:3",
      fleet: { setDraft },
      // the rest of the handler: the field's text goes in as typed
      pending: { takeFailure: () => {}, view: () => ({ walking: true }) },
      liveDraft: () => "git pu",
    });
    return { on: out.on, setDraft, moveCursor, sendKeys };
  };
  it("at a prompt Return takes the first; with a program running it is a new line", () => {
    const prompt = onChange(null);
    prompt.on("git pu\n");
    expect(prompt.setDraft).toHaveBeenCalledExactlyOnceWith("host", 3, "git pull");
    expect(prompt.moveCursor).toHaveBeenCalledWith("git pull".length);
    const program = onChange("claude");
    program.on("git pu\n");
    expect(program.setDraft).toHaveBeenCalledExactlyOnceWith("host", 3, "git pu\n");
  });
  it("a held ⌃ makes Return a key, not a completion", () => {
    const held = onChange(null, { ctrl: "once", alt: "off", shift: "off" });
    held.on("git pu\n");
    expect(held.sendKeys).toHaveBeenCalledWith(["ctrl+j"]);
    expect(held.setDraft).not.toHaveBeenCalled();
  });
});

describe("the command line's order", () => {
  const view = source.slice(source.indexOf("  return (\n    <KeyCaptureView"));
  const pos = (s: string) => {
    const i = view.indexOf(s);
    expect(i, s).toBeGreaterThan(0);
    return i;
  };
  it("the completions, then + and the field on one line, then the key row; no ⌨ button (phone plan §4)", () => {
    // the pane's chips live in its top bar now (ui/TabBar.tsx TopChips): none over the line
    expect(source).not.toMatch(/ChipRow|\bchips\?: ReactNode/);
    expect(pos("{completions}")).toBeLessThan(pos("styles.inputRow"));
    expect(pos('accessibilityLabel="Attach"')).toBeLessThan(pos("<TextInput"));
    expect(view).not.toContain('accessibilityLabel="Control keys"');
    expect(pos("<TextInput")).toBeLessThan(pos('accessibilityLabel="Send"'));
    expect(pos('accessibilityLabel="Send"')).toBeLessThan(pos("<ControlRow"));
  });
  it("draws the board's metrics: the 44 pt round + flat on the surface, the 44 pt pill field (radius 22), mono 14/20, the 34 pt round send button", () => {
    expect(source).toMatch(/round: \{\s*width: TOUCH,\s*height: TOUCH,\s*borderRadius: TOUCH \/ 2,\s*backgroundColor: colors\.surface,/);
    expect(source).not.toContain("roundOn");
    expect(source).toMatch(/field: \{[\s\S]*?minHeight: TOUCH,[\s\S]*?paddingLeft: 16,\s*paddingRight: 4,\s*borderRadius: TOUCH \/ 2,[\s\S]*?backgroundColor: colors\.surface,/);
    expect(source).toContain("fieldOn: { borderColor: colors.accent }");
    expect(source).toContain("fontFamily: mono, fontSize: 14, lineHeight: 20");
    // no › before the field any more (the boards' pill)
    expect(view).not.toContain("styles.prompt}");
    // dim on the raised ground while empty, the accent once there is something to send
    expect(source).toContain("send: { width: 34, height: 34, marginBottom: 4, borderRadius: 17, backgroundColor: colors.raised,");
    expect(source).toContain("sendOn: { backgroundColor: colors.accent },");
    // a completion (the PaneCompletions board): the typed part bright, the rest muted; the first's rim in the accent
    expect(source).toContain("<Text style={styles.chipRest} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>{r.rest}</Text>");
    expect(source).toContain("chipRest: { color: colors.textMuted },");
    expect(source).toContain("firstSuggestion: { borderColor: colors.accent },");
  });
  it("the key row shows over the keyboard, or closed per its switch, never under the panel; the pane's set; a hardware keyboard hides it", () => {
    expect(source).toContain("const rowShown = keyRowShown({ keyboard: keyboardUp, closedRow: s.settings.keyRowClosed, panel });");
    expect(source).toContain("const hardware = useHardwareKeyboard();");
    expect(view.slice(pos("{hardware ? ("), pos("<ControlRow"))).toContain(") : rowShown ? (");
    // the key panel comes after the row, in the keyboard's place; no in-place editor any more
    expect(pos("<ControlRow")).toBeLessThan(pos("<KeyPanel"));
    expect(source).not.toContain("KeyEditor");
    expect(view).toContain("ids={s.settings.keySets[keySet]}");
    // nothing reads the dropped "Keys under the command line" switch
    expect(source).not.toContain("showKeys");
  });
  it("Stop only in Send's place (a working Claude), never another Stop on the command line", () => {
    expect(source).not.toContain("Stop ⌃C");
    expect(view.slice(0, pos('accessibilityLabel="Attach"'))).not.toContain('sendKeys(["ctrl+c"])');
    expect(view.match(/sendKeys\(\["ctrl\+c"\]\)/g)).toHaveLength(1);
    expect(pos('accessibilityLabel="Stop"')).toBeLessThan(pos('accessibilityLabel="Send"'));
  });
  it("an empty field says Command, in the command's mono; an agent's in Geist", () => {
    expect(source).toContain(': "Command"');
    // one line tall when empty: the 44 pt pill (its 1 pt line inside) at the default size, the scaled line past it
    expect(source).toContain("const oneLine = { height: Math.max(TOUCH - 2, 22 + Math.ceil(20 * textScale)) };");
    expect(source).toContain('style={[styles.input, agent && styles.inputWords, lines, draft === "" && oneLine]}');
    expect(source).toContain("inputWords: { fontFamily: ui(400), fontSize: 15 },");
    // under a question card the field says it takes an answer too (the PaneAsk board)
    expect(source).toContain('? fitPlaceholder(hint, "Type here", fitWidth)');
    // the text stops growing with the other controls
    expect(source).toContain("maxFontSizeMultiplier={CONTROL_FONT_SCALE}");
  });
});

