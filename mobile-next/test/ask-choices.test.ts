import { describe, expect, it, vi } from "vitest";
import * as answer from "../src/answer";
import * as paneView from "../src/paneView";
import type { Waiting } from "../src/protocol/types";
import { findAll, flat, load, render, textOf, uiDeps, type Node } from "./helpers/render";

// R8: one component answers Claude's questions wherever they are answered (the pane's card and
// the Answer page): AskOptions.tsx `AskChoices`, driven here with its real handlers.

const bash: Waiting = {
  kind: "choice",
  prompt: "Do you want to proceed?",
  choices: ["Yes", "Yes, and don't ask again for git push commands in ~/code/api", "No, and tell Claude what to do differently (esc)"],
  selected: 0,
  numbered: true,
  context: ["Bash command", "git push origin main"],
};

const settle = () => new Promise((r) => setTimeout(r, 0));

/** AskChoices with its two states (`replying`, `text`) as given, their setters caught. */
function choices(o: { w?: Waiting; replying?: boolean; text?: string; ok?: boolean } = {}) {
  const sets = [vi.fn(), vi.fn()];
  let i = 0;
  const base = uiDeps("ios");
  const deps = uiDeps("ios", {
    react: {
      ...(base.react as object),
      useState: (initial: unknown) => {
        const at = i++;
        return [at === 0 ? (o.replying ?? false) : at === 1 ? (o.text ?? "") : initial, sets[at] ?? vi.fn()];
      },
    },
    "@/answer": answer,
    "@/paneView": paneView,
    "./Screen": { glyph: (n: number) => n },
  });
  const { AskChoices } = load("ui/AskOptions.tsx", deps) as { AskChoices: (p: object) => unknown };
  const onPick = vi.fn(async () => o.ok ?? true);
  const onReplying = vi.fn();
  const tree = render({ type: AskChoices, props: { w: o.w ?? bash, name: "Claude", busy: false, onPick, onReplying, children: [] } });
  const buttons = findAll(tree, (n) => n.type === "Pressable" && n.props.accessibilityRole === "button");
  const press = (label: string) => (buttons.find((b) => b.props.accessibilityLabel === label)!.props.onPress as () => void)();
  return { tree, buttons, press, onPick, onReplying, setReplying: sets[0]!, setText: sets[1]! };
}

describe("AskChoices (R8)", () => {
  it("Yes sends option 1 at once; Yes, and don't ask again sends option 2", async () => {
    const c = choices();
    c.press("1, Yes");
    expect(c.onPick).toHaveBeenLastCalledWith({ choice: 0 });
    c.press("2, Yes, and don't ask again for git push commands in ~/code/api");
    expect(c.onPick).toHaveBeenLastCalledWith({ choice: 1 });
  });

  it("option 3 sends nothing yet: it opens the field under it", () => {
    const c = choices();
    c.press("3, No, and tell Claude what to do differently");
    expect(c.onPick).not.toHaveBeenCalled();
    expect(c.setReplying).toHaveBeenCalledWith(true);
    expect(c.onReplying).toHaveBeenCalledWith(true);
  });

  it("its round send sends option 3 and what was typed, then closes and empties the field", async () => {
    const c = choices({ replying: true, text: "use a rebase instead" });
    expect(findAll(c.tree, (n) => n.type === "TextInput")).toHaveLength(1);
    c.press("Send No and the reply");
    expect(c.onPick).toHaveBeenCalledWith({ choice: 2, reply: "use a rebase instead" });
    await settle();
    expect(c.setText).toHaveBeenCalledWith("");
    expect(c.setReplying).toHaveBeenCalledWith(false);
    expect(c.onReplying).toHaveBeenCalledWith(false);
  });

  it("an answer that did not go keeps the field and its words", async () => {
    const c = choices({ replying: true, text: "keep me", ok: false });
    c.press("Send No and the reply");
    await settle();
    expect(c.setText).not.toHaveBeenCalled();
    expect(c.setReplying).not.toHaveBeenCalled();
  });

  it("an empty field's send sends the bare option 3", () => {
    const c = choices({ replying: true });
    c.press("Send No, and tell Claude what to do differently");
    expect(c.onPick).toHaveBeenCalledWith({ choice: 2, reply: "" });
  });

  it("every option is a plain row, a hairline between; a menu with no reply option has no field; an unnumbered one no numbers", () => {
    const plan: Waiting = { ...bash, numbered: false, choices: ["Keep planning", "Yes, start", "Cancel"], context: [] };
    const c = choices({ w: plan });
    const rows = c.buttons as Node[];
    expect(rows.map((b) => b.props.accessibilityLabel)).toEqual(["Keep planning", "Yes, start", "Cancel"]);
    expect(rows.map((b) => flat(b.props.style).backgroundColor)).toEqual([undefined, undefined, undefined]);
    expect(rows.map((b) => flat(b.props.style).borderTopWidth)).toEqual([undefined, 1, 1]);
    // no digit drawn before the words
    expect(rows.map(textOf)).toEqual(["Keep planning", "Yes, start", "Cancel"]);
    expect(rows.every((b) => b.props.accessibilityHint === undefined)).toBe(true);
  });
});

describe("the Answer page heads a question as its card does", () => {
  it("one title for a choice on both surfaces; a password keeps its own", async () => {
    const { readFileSync } = await import("node:fs");
    const page = readFileSync(new URL("../src/app/answer.tsx", import.meta.url), "utf8");
    const card = readFileSync(new URL("../src/ui/AskCard.tsx", import.meta.url), "utf8");
    expect(page).toContain('w.kind === "choice" ? askTitle(w, program) : askingTitle(w, null)');
    expect(card).toContain("askTitle(");
    expect(paneView.askTitle(bash, "claude")).toBe("Claude needs your OK");
  });

  it("keeps its whole title at 390 pt: no action beside it, and a title no longer than a card's", async () => {
    const { readFileSync } = await import("node:fs");
    const page = readFileSync(new URL("../src/app/answer.tsx", import.meta.url), "utf8");
    const header = /<PageHeader[\s\S]*?\/>/.exec(page)![0];
    // Open pane moved to the body (it cut "Claude Code is ask…" beside it)
    expect(header).not.toMatch(/\bright=/);
    expect(page).toMatch(/<Button label="Open pane" variant="text" size="small" onPress=\{openPane\}/);
    // the longest titles the page can show, 25 characters at most: 310 pt hold Geist 600 22 at 390 pt
    // ("The command needs your OK" measures 305; "The command needs your input", 328, was cut)
    const pw: Waiting = { ...bash, kind: "password", choices: [] };
    const titles = [
      ...["claude", "codex", "opencode", "aider", null].flatMap((p) => [paneView.askTitle(bash, p), paneView.askTitle({ ...bash, context: [] }, p)]),
      ...(["password", "input", "choice"] as const).map((kind) => answer.askingTitle({ ...pw, kind }, null)),
      "Nothing is waiting",
    ];
    for (const t of titles) expect(t.length, t).toBeLessThanOrEqual(25);
  });
});
