import { readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import * as lock from "../src/lock";
import type { Waiting } from "../src/protocol/types";
import { stubColors } from "./helpers/themeStub";
import { findAll, flat, load, render, uiDeps } from "./helpers/render";

// The password prompt (the Stitch password prompt render): the command line becomes a secure
// field with a lock, the key row hidden; what is typed goes only to the program.

const pw: Waiting = { kind: "password", prompt: "[sudo] password for dev:", choices: [], selected: 0, numbered: false, context: [] };
const settle = () => new Promise((r) => setTimeout(r, 0));
const src = (p: string) => readFileSync(new URL(`../src/${p}`, import.meta.url), "utf8");

function line(o: { text?: string; ok?: boolean; auth?: boolean; keysOk?: boolean } = {}) {
  const sets: ReturnType<typeof vi.fn>[] = [];
  const base = uiDeps("ios");
  const answer = vi.fn(async () => (o.ok === false ? { ok: false, message: "Not connected." } : { ok: true }));
  const authenticate = vi.fn(async () => ({ ok: true }));
  const sendKeys = vi.fn(async () => (o.keysOk === false ? { ok: false, message: "Not connected." } : { ok: true }));
  const deps = uiDeps("ios", {
    react: {
      ...(base.react as object),
      useState: (initial: unknown) => {
        const set = vi.fn();
        sets.push(set);
        return [sets.length === 1 ? (o.text ?? "") : initial, set];
      },
    },
    "@/lock": { ...lock, needsAuthBeforeRun: () => !!o.auth },
    "@/runtime": { authenticate, fleet: { answer, sendKeys }, useApp: () => ({ settings: {} }) },
    "@/ui/useActionScope": { useActionScope: () => ({ capture: () => () => true }) },
    "./Screen": { glyph: (n: number) => n },
  });
  const { PasswordLine } = load("ui/PasswordLine.tsx", deps) as { PasswordLine: (p: object) => unknown };
  const onSay = vi.fn();
  const tree = render({ type: PasswordLine, props: { hostKey: "A", paneId: 4, waiting: pw, program: "sudo", hostName: "MacBook Pro", onSay, children: [] } });
  const input = findAll(tree, (n) => n.type === "TextInput")[0]!;
  const send = findAll(tree, (n) => n.props.accessibilityLabel === "Send")[0]!;
  const cancel = findAll(tree, (n) => n.type === "Pressable" && n.props.accessibilityLabel === "Cancel")[0];
  return { tree, input, send, cancel, answer, sendKeys, authenticate, onSay, setText: sets[0]!, setError: sets[2]! };
}

describe("the password line", () => {
  it("is one secure field with a lock: dots, no autofill, no suggestions, the program's prompt as its name", () => {
    const { tree, input } = line();
    expect(input.props).toMatchObject({
      secureTextEntry: true,
      // iOS shows its Passwords bar over a secure field typed "none"; a one-time code has none
      textContentType: "oneTimeCode",
      autoComplete: "off",
      autoCorrect: false,
      spellCheck: false,
      autoFocus: true,
      accessibilityLabel: "[sudo] password for dev:",
    });
    expect(findAll(tree, (n) => n.type === "Icon" && n.props.name === "lock")).toHaveLength(1);
    // no + (Attach), no key row: the field and its send only
    expect(findAll(tree, (n) => n.props.accessibilityLabel === "Attach")).toHaveLength(0);
    expect(findAll(tree, (n) => n.type === "ControlRow")).toHaveLength(0);
  });

  it("Send waits for something typed, then is in the accent", () => {
    expect(line().send.props.disabled).toBe(true);
    const on = line({ text: "hunter2" }).send;
    expect(on.props.disabled).toBe(false);
    expect(flat(findAll(on, (n) => n.type === "View")[0]!.props.style).backgroundColor).toBe(stubColors.accent);
  });

  it("types it into the program with Return (fleet.answer), then empties the field and says so", async () => {
    const l = line({ text: "hunter2" });
    (l.send.props.onPress as () => void)();
    await settle();
    expect(l.answer).toHaveBeenCalledWith("A", 4, pw, { text: "hunter2" });
    expect(l.setText).toHaveBeenCalledWith("");
    expect(l.onSay).toHaveBeenCalledWith("Password sent");
    // Return sends too
    const r = line({ text: "x" });
    (r.input.props.onSubmitEditing as () => void)();
    await settle();
    expect(r.answer).toHaveBeenCalledOnce();
  });

  it("a send that failed keeps the field (and says why); Face ID first when Settings asks", async () => {
    const l = line({ text: "hunter2", ok: false });
    (l.send.props.onPress as () => void)();
    await settle();
    expect(l.setText).not.toHaveBeenCalled();
    const a = line({ text: "hunter2", auth: true });
    (a.send.props.onPress as () => void)();
    await settle();
    expect(a.authenticate).toHaveBeenCalledWith("Answer sudo on MacBook Pro");
  });

  it("Cancel, a text button after the field, sends ⌃C: the program stops asking (no key row to send it from)", async () => {
    const l = line({ text: "hunt" });
    expect(l.cancel, "a Cancel on the password line").toBeDefined();
    expect(findAll(l.cancel!, (n) => n.type === "Text").flatMap((n) => n.props.children)).toEqual(["Cancel"]);
    // as Find's Done: the accent's words, never a fill
    expect(flat(findAll(l.cancel!, (n) => n.type === "Text")[0]!.props.style).color).toBe(stubColors.accent);
    expect(flat(l.cancel!.props.style).backgroundColor).toBeUndefined();
    (l.cancel!.props.onPress as () => void)();
    await settle();
    expect(l.sendKeys).toHaveBeenCalledWith("A", 4, ["ctrl+c"]);
    expect(l.answer).not.toHaveBeenCalled();
    expect(l.setText).toHaveBeenCalledWith("");
    // a ⌃C that did not go says why and keeps what was typed
    const f = line({ text: "hunt", keysOk: false });
    (f.cancel!.props.onPress as () => void)();
    await settle();
    expect(f.setError).toHaveBeenCalledWith("Not connected.");
    expect(f.setText).not.toHaveBeenCalled();
  });

  it("keeps no copy: never the pane's draft, never stored", () => {
    const file = src("ui/PasswordLine.tsx");
    expect(file).not.toMatch(/setDraft|drafts|AsyncStorage|SecureStore|lastScreen/);
  });

  it("stands in the pane's command line while a password is asked, the strip to the Answer page gone", () => {
    const pane = src("app/host/[key]/pane/[id].tsx");
    expect(pane).toContain('const passwordAsk = !!waiting && waiting.kind === "password" && status === "open" && operate && !closed;');
    expect(pane).toMatch(/closed \|\| !host \? null : passwordAsk && waiting \? \(\s*<View style=\{\{ paddingBottom: bottomInset \}\}>\s*<PasswordLine /);
    expect(pane).toContain('{waiting && status === "open" && !asking && !passwordAsk ? (');
  });
});
