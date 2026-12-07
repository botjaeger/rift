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
  it("the completions, then + and the field on one line, then the key row; no chip row (the UxPane and UxKeys boards)", () => {
    // the chips left the message box: their values are on the pane's context line
    expect(view).not.toContain("<ChipRow");
    expect(pos("{completions}")).toBeLessThan(pos("styles.inputRow"));
    expect(pos('accessibilityLabel="Attach"')).toBeLessThan(pos("<TextInput"));
    expect(pos("<TextInput")).toBeLessThan(pos("<ControlRow"));
  });
  it("draws the board's metrics: 46 pt boxed +, the 46 pt field led by the blue ›, mono 13.5/20, the 34 pt run button", () => {
    expect(source).toMatch(/round: \{\s*width: TOUCH \+ 2,\s*height: TOUCH \+ 2,\s*borderRadius: 12,[\s\S]*?borderColor: colors\.hairline,\s*backgroundColor: colors\.surface,/);
    expect(source).toMatch(/field: \{[\s\S]*?minHeight: TOUCH \+ 2,[\s\S]*?paddingLeft: 12,\s*paddingRight: 5,\s*borderRadius: 12,[\s\S]*?backgroundColor: colors\.surface,/);
    expect(source).toContain("fieldOn: { borderColor: colors.accent }");
    expect(source).toContain("fontFamily: mono, fontSize: 13.5, lineHeight: 20");
    expect(source).toContain("send: { width: 34, height: 34,");
    // the first completion bright, the others in the text colour, whole (no typed / rest split)
    expect(source).toContain("<Text style={[styles.chipText, first && styles.firstText]} numberOfLines={1} maxFontSizeMultiplier={CONTROL_FONT_SCALE}>");
  });
  it("the key row always shows, the pane's set, with no button to hide it; only a hardware keyboard hides it", () => {
    expect(view).not.toContain('accessibilityLabel="Control keys"');
    expect(view).not.toContain('<Icon name="keyboard"');
    expect(source).toContain("const hardware = useHardwareKeyboard();");
    expect(view.slice(pos("{hardware ? ("), pos("<ControlRow"))).toContain("{editing ? (");
    expect(view).toContain("ids={s.settings.keySets[keySet]}");
    // nothing reads the dropped "Keys under the command line" switch
    expect(source).not.toContain("showKeys");
  });
  it("no Stop button on the command line, running or not", () => {
    expect(source).not.toContain("Stop ⌃C");
    expect(view.slice(0, pos('accessibilityLabel="Attach"'))).not.toContain('sendKeys(["ctrl+c"])');
  });
  it("an empty field says Command, in the command's mono", () => {
    expect(source).toContain(': "Command"');
    // one line tall when empty: the 44 pt touch at the default size, the scaled line past it
    expect(source).toContain("const oneLine = { height: Math.max(TOUCH, 24 + Math.ceil(20 * textScale)) };");
    expect(source).toContain('style={[styles.input, lines, draft === "" && oneLine]}');
    // the text stops growing with the other controls
    expect(source).toContain("maxFontSizeMultiplier={CONTROL_FONT_SCALE}");
  });
});

