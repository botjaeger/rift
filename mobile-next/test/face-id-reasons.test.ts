import { readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import * as answer from "../src/answer";
import * as lock from "../src/lock";
import * as paneView from "../src/paneView";
import type { Waiting } from "../src/protocol/types";
import { DEFAULT_SETTINGS } from "../src/stores";
import { findAll, load, render, uiDeps } from "./helpers/render";

// The line under the Face ID glyph at each place that asks (FaceIdAnswer, FaceIdKeys,
// FaceIdOpenTab): every caller words it through lock.ts, never its own template.

const settings = { ...DEFAULT_SETTINGS, biometricLock: true, authBeforeRun: true, askBeforeRun: true };
const settle = () => new Promise((r) => setTimeout(r, 0));
const src = (path: string) => readFileSync(new URL(`../src/${path}`, import.meta.url), "utf8");

describe("Face ID reasons at their call sites", () => {
  it("the docked question's answer: 'Answer Claude Code on MacBook Pro'", async () => {
    const authenticate = vi.fn(async () => ({ ok: false as const, message: "Cancelled." }));
    const w = { kind: "choice", prompt: "Make this edit?", choices: ["Yes", "No"], context: [], numbered: true } as unknown as Waiting;
    const deps = uiDeps("ios", {
      "@/ui/useActionScope": { useActionScope: () => ({ capture: () => () => true }) },
      "@/answer": answer,
      "@/lock": lock,
      "@/paneView": paneView,
      "@/runtime": {
        authenticate,
        fleet: { answer: vi.fn(), sendKeys: vi.fn() },
        useApp: () => ({ settings, hosts: [{ record: { key: "A", name: "MacBook Pro" } }] }),
      },
      "./PromptText": { PromptText: "PromptText" },
      "expo-router": { useRouter: () => ({ push: vi.fn() }) },
      "react-native": { ...(uiDeps("ios")["react-native"] as object), AccessibilityInfo: {}, Keyboard: { dismiss() {} } },
    });
    const { AskCard } = load("ui/AskCard.tsx", deps) as { AskCard: (p: object) => unknown };
    const tree = render({ type: AskCard, props: { hostKey: "A", paneId: 3, waiting: w, program: "claude", onSay: vi.fn(), children: [] } });
    const yes = findAll(tree, (n) => n.props.accessibilityRole === "button" && n.props.accessibilityLabel === "1, Yes")[0]!;
    (yes.props.onPress as () => void)();
    await settle();
    expect(authenticate).toHaveBeenCalledWith("Answer Claude Code on MacBook Pro");
  });

  it("New tab with Rift closed: 'Open a tab on MacBook Pro'", async () => {
    const authenticate = vi.fn(async () => ({ ok: false as const, message: "Cancelled." }));
    const deps = {
      "@/fleet": { canOperate: () => true, hasFeature: () => true },
      "@/topology": { findPane: () => null },
      "@/lock": lock,
      "@/runtime": { authenticate, fleet: { startShell: vi.fn() } },
      "./StartTab": { canStartTab: () => true },
    };
    const { openNewTab } = load("ui/newTab.ts", deps) as { openNewTab: (h: object) => Promise<unknown> };
    expect(await openNewTab({ record: { key: "A", name: "MacBook Pro" }, windows: [] })).toEqual({ ok: false, message: null });
    expect(authenticate).toHaveBeenCalledWith("Open a tab on MacBook Pro");
  });

  it("the wordings", () => {
    expect(lock.keysReason(["ctrl+c"])).toBe("Send ⌃C");
    expect(lock.keysReason(["enter"])).toBe("Send Return");
    expect(lock.openTabReason("MacBook Pro")).toBe("Open a tab on MacBook Pro");
    expect(lock.answerReason("claude", "MacBook Pro")).toBe("Answer Claude Code on MacBook Pro");
  });

  it("every other caller words it through lock.ts (no template of its own)", () => {
    const calls = (path: string) => [...src(path).matchAll(/authenticate\(([^)]*\)?)\)/g)].map((m) => m[1]!);
    expect(calls("ui/Composer.tsx")).toEqual(["keysReason(k)", 'keysReason(["enter"])', 'keysReason(["enter"])', 'keysReason(["enter"])']);
    expect(calls("ui/StreamTerminal.tsx")).toEqual(["keysReason(keys)"]);
    expect(calls("ui/StartTab.tsx")).toEqual(["openTabReason(name)"]);
    expect(src("app/answer.tsx")).toContain('authenticate(answerReason(program, host?.record.name ?? null, w.kind === "choice"))');
    expect(src("app/_layout.tsx")).toContain("authenticate(answerReason(loc ? programName(loc.pane) : null, h?.record.name ?? null))");
    // no caller spells "Send …", "Answer …" or "Open a tab …" itself
    for (const path of ["ui/Composer.tsx", "ui/StreamTerminal.tsx", "ui/StartTab.tsx", "ui/newTab.ts", "ui/AskCard.tsx", "ui/PasswordLine.tsx", "app/answer.tsx", "app/_layout.tsx"])
      expect(src(path), path).not.toMatch(/authenticate\(\s*[`"](Send|Answer|Open a tab)/);
  });
});
