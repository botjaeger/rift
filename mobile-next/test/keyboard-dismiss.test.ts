import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it, vi } from "vitest";

vi.mock("expo", () => ({ requireOptionalNativeModule: () => null }));
vi.mock("react-native", () => ({ Keyboard: { dismiss: () => undefined } }));
import { dismissKeyboard } from "../modules/rift-keys/src/dismissKeyboard";
import { rowCharTarget } from "../src/ui/rowKeys";

// Class "keyboard owned by a native view not dismissed by React Native": the terminal's key capture
// view (modules/rift-keys KeyCaptureView) is a native first responder; Keyboard.dismiss() blurs only
// React Native's own fields, so Hide keyboard left vim's raw keyboard up (sweep A, D1).

const root = fileURLToPath(new URL("..", import.meta.url));
const files = (dir: string): string[] =>
  readdirSync(join(root, dir)).flatMap((n) => {
    const p = join(dir, n);
    return statSync(join(root, p)).isDirectory() ? files(p) : /\.tsx?$/.test(n) ? [p] : [];
  });

describe("one way to put the keyboard away", () => {
  it("no screen calls Keyboard.dismiss() itself: dismissKeyboard() also resigns native responders", () => {
    const sites = [...files("src"), ...files("modules")]
      .filter((f) => !f.endsWith("dismissKeyboard.ts"))
      .filter((f) => /Keyboard\.dismiss\(/.test(readFileSync(join(root, f), "utf8")));
    expect(sites).toEqual([]);
  });

  it("dismissKeyboard blurs React Native's fields and asks the native module to resign the first responder", () => {
    const calls: string[] = [];
    dismissKeyboard({ dismissKeyboard: () => calls.push("native") }, { dismiss: () => calls.push("rn") });
    expect(calls).toEqual(["rn", "native"]);
  });

  it("a build without the native function still blurs React Native's fields", () => {
    const calls: string[] = [];
    dismissKeyboard(null, { dismiss: () => calls.push("rn") });
    dismissKeyboard({}, { dismiss: () => calls.push("rn") });
    expect(calls).toEqual(["rn", "rn"]);
  });

  it("the iOS module resigns whichever responder holds the keyboard", () => {
    const swift = readFileSync(join(root, "modules/rift-keys/ios/RiftKeysModule.swift"), "utf8");
    expect(swift).toContain('Function("dismissKeyboard")');
    expect(swift).toContain("sendAction(#selector(UIResponder.resignFirstResponder), to: nil");
  });

  it("a flick down on the message box puts it away", () => {
    const composer = readFileSync(join(root, "src/ui/Composer.tsx"), "utf8");
    expect(composer).toContain("direction: Directions.DOWN, onDeactivate: (e) => !e.canceled && dismissKeyboard()");
    expect(composer).toContain("<GestureDetector gesture={flickDown}>");
  });
});

describe("a key row character goes to a program with its own keys (UxTui)", () => {
  it("vim with an empty box: straight to the program, focused box or not", () => {
    expect(rowCharTarget({ keystrokes: true, running: true, draft: "" })).toBe("program");
  });
  it("words in the box, a shell or an agent, or nothing running: into the box", () => {
    expect(rowCharTarget({ keystrokes: true, running: true, draft: "wq" })).toBe("box");
    expect(rowCharTarget({ keystrokes: false, running: true, draft: "" })).toBe("box");
    expect(rowCharTarget({ keystrokes: true, running: false, draft: "" })).toBe("box");
  });
});

describe("an answered question goes back to its answers (sweep A, D7)", () => {
  it("a sent No + reply leaves reply mode, for the same question asked again too", () => {
    // AskChoices (AskOptions.tsx) closes its field once the answer went (test/ask-choices.test.ts
    // drives it); the card hides the keyboard
    const choices = readFileSync(join(root, "src/ui/AskOptions.tsx"), "utf8");
    const pick = choices.slice(choices.indexOf("const pick = async"), choices.indexOf("const sendReply"));
    expect(pick).toContain("if (replying) setReplying(false);");
    const card = readFileSync(join(root, "src/ui/AskCard.tsx"), "utf8");
    expect(card.slice(card.indexOf("const send = async"), card.indexOf("return (\n"))).toContain("dismissKeyboard();");
  });
});
