import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { runInNewContext } from "node:vm";
import ts from "typescript";
import { describe, expect, it, vi } from "vitest";
import { themeStub } from "./helpers/themeStub";

type Element = { type: string; props: Record<string, unknown> & { children: unknown[] } };
const flush = () => new Promise<void>((resolve) => setImmediate(resolve));
function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((r) => { resolve = r; });
  return { promise, resolve };
}

// Actual screen/hook callbacks; only native leaves, router, auth and Fleet I/O are fixtures.
// This proves lifecycle behavior, not layout, native biometrics or gateway authorization.
function harness() {
  const focuses: (() => void | (() => void))[] = [];
  let cleanups: (() => void)[] = [];
  const keyboard: { event: string; fn: () => void }[] = [];
  const router = { back: vi.fn(), replace: vi.fn(), push: vi.fn(), dismiss: vi.fn(), dismissTo: vi.fn(), canGoBack: () => true };
  const auth = deferred<{ ok: true }>();
  const ack = deferred<{ ok: true; pane: number; host?: { key: string } }>();
  const fleet = { state: { hosts: [{ record: { key: "host" }, windows: [] }] }, updateSettings: vi.fn(() => Promise.resolve(true)), answer: vi.fn(() => ack.promise), openShell: vi.fn(() => ack.promise), closeShell: vi.fn(() => ack.promise), holdClose: vi.fn(() => ({ ok: true })), pair: vi.fn(() => ({ result: ack.promise, cancel: vi.fn() })), pairedWith: () => false };
  const waiting = { kind: "choice", choices: ["Yes", "No"], prompt: "Continue?", context: [], numbered: false };
  const host = { record: { key: "host", name: "Fixture" }, conn: { status: "open" }, windows: [] };
  const react = {
    createElement: (type: string, props: object, ...children: unknown[]) => ({ type, props: { ...props, children } }),
    useEffect: (effect: () => (() => void) | undefined) => { const cleanup = effect(); if (cleanup) cleanups.push(cleanup); },
    useCallback: (fn: unknown) => fn,
    useRef: (initial: unknown) => ({ current: initial }),
    useState: (initial: unknown) => [typeof initial === "function" ? initial() : initial, () => {}],
  };
  const dependencies: Record<string, unknown> = {
    "expo-router": { Stack: { Screen: "StackScreen" }, useRouter: () => router, useLocalSearchParams: () => ({ key: "host", pane: "12", link: "fixture" }), useFocusEffect: (effect: () => void | (() => void)) => { focuses.push(effect); const cleanup = effect(); if (cleanup) cleanups.push(cleanup); } },
    "react-native": { Platform: { OS: "web" }, AccessibilityInfo: { announceForAccessibility() {} }, Keyboard: { dismiss() {}, addListener: (event: string, fn: () => void) => { keyboard.push({ event, fn }); return { remove() {} }; } }, StyleSheet: { create: (s: unknown) => s }, Text: "Text", View: "View", Pressable: "Pressable", ScrollView: "ScrollView", TextInput: "TextInput", KeyboardAvoidingView: "KeyboardAvoidingView" },
    "react-native-safe-area-context": { useSafeAreaInsets: () => ({ bottom: 0 }) },
    "../../modules/rift-keys": { dismissKeyboard() {} },
    "@/runtime": { fleet, authenticate: () => auth.promise, biometricSupport: () => Promise.resolve({ label: "Face ID" }), useApp: () => ({ settings: { biometricLock: true }, hosts: [host], ready: true, loadError: null }) },
    "@/answer": { keepAsked: (x: unknown) => x, sameQuestion: () => true, askingTitle: () => "Continue?" },
    "@/now": { programName: () => "Fixture" },
    "@/paneView": { askContext: () => ({ rows: [] }), askTitle: () => "Claude Code asks", shortAsker: (p: string) => p },
    "@/ui/AskCard": { AskKeys: "AskKeys" },
    "@/ui/AskOptions": { AskChoices: "AskChoices" },
    "@/computers": { keyGroups: (k: string) => k },
    "@/ui/pairFailure": { needsNewCode: () => false },
    "@/ui/format": { spokenLabel: (...p: unknown[]) => p.filter(Boolean).join(", ") },
    "@/lock": { needsAuthBeforeRun: () => true, answerReason: () => "Answer" },
    "@/fleet": { canOperate: () => true, hasFeature: () => true },
    "@/topology": { findPane: () => ({ pane: { waiting }, tab: { panes: [{ id: 12 }] }, paneIndex: 0 }), tabTitle: () => "Fixture" },
    "@/pairing": { parsePairLink: () => ({ key: "host", name: "Fixture", addresses: [], relay: null, permission: "operate" }) },
    "@/protocol/relay": { addressHost: (s: string) => s },
    "@/ui/Icon": { Icon: "Icon" }, "@/ui/Notice": { ErrorText: "ErrorText", WarningText: "WarningText", Note: "Note" }, "@/ui/StatusMark": { WaitCursor: "WaitCursor" }, "@/ui/Field": { Field: "Field" },
    "@/ui/PromptText": { PromptText: "PromptText" }, "@/ui/Screen": { PageHeader: "PageHeader" }, "@/ui/Button": { Button: "Button" },
    "@/ui/theme": themeStub,
    "@/closing": { afterClose: () => 13, closedText: () => "Closed", closeConfirm: () => null, closesCurrent: () => true, runningCount: () => 0 },
    "@/ui/Rows": { Group: "Group", CardBox: "CardBox", SwitchRow: "SwitchRow", ROW_HEIGHT: { regular: 68, compact: 44 } },
  };
  function load(path: string): Record<string, unknown> {
    let source = readFileSync(new URL(`../src/${path}`, import.meta.url), "utf8");
    if (path === "app/settings.tsx") source += "\nexport { AppLock };\n";
    if (process.env.RIFT_ACTION_SCOPE_NEGATIVE_CONTROL && path === "ui/useActionScope.ts") source = source.replace("active && at === generation", () => "true");
    const compiled = ts.transpileModule(source, { compilerOptions: { module: ts.ModuleKind.CommonJS, jsx: ts.JsxEmit.React, target: ts.ScriptTarget.ES2022 } }).outputText;
    const module = { exports: {} as Record<string, unknown> };
    runInNewContext(compiled, { module, exports: module.exports, React: react, require: (name: string) => {
      if (name === "react") return react;
      if (name === "@/ui/useActionScope") return load("ui/useActionScope.ts");
      if (name === "@/ui/useSingleFlight") return load("ui/useSingleFlight.ts");
      if (name in dependencies) return dependencies[name];
      if (path === "app/settings.tsx") return {};
      throw new Error(`Unstubbed import ${name}`);
    } }, { filename: path });
    return module.exports;
  }
  function find(tree: unknown, label: string): Element {
    if (Array.isArray(tree)) { for (const item of tree) { const node = find(item, label); if (node) return node; } }
    else if (tree && typeof tree === "object") {
      const node = tree as Element;
      if (node.props?.accessibilityLabel === label || node.props?.label === label || node.type === label) return node;
      return find(node.props?.children, label);
    }
    return undefined as unknown as Element;
  }
  const blur = () => { cleanups.forEach((cleanup) => cleanup()); cleanups = []; };
  const refocus = () => focuses.forEach((effect) => { const cleanup = effect(); if (cleanup) cleanups.push(cleanup); });
  return { load, dependencies, find, router, auth, ack, fleet, blur, refocus, keyboard };
}

describe("mobile action visit lifecycle", () => {
  it("Settings cannot enable the app lock after leaving during authentication", async () => {
    const h = harness(); const tree = (h.load("app/settings.tsx").AppLock as () => Element)();
    (h.find(tree, "SwitchRow").props.onChange as (on: boolean) => void)(true);
    h.blur(); h.refocus(); h.auth.resolve({ ok: true }); await flush();
    expect(h.fleet.updateSettings).not.toHaveBeenCalled();
  });
  it("current answer, open and close acknowledgements retain their normal navigation", async () => {
    const answer = harness(); const tree = (answer.load("app/answer.tsx").default as () => Element)();
    void (answer.find(tree, "AskChoices").props.onPick as (p: object) => Promise<boolean>)({ choice: 0 }); answer.auth.resolve({ ok: true }); await flush();
    answer.ack.resolve({ ok: true, pane: 13 }); await flush(); expect(answer.router.back).toHaveBeenCalledTimes(1);
    const opened = harness(); (opened.load("ui/useOpenShell.ts").useOpenShell as (...args: unknown[]) => (kind: string) => void)("host", 12, vi.fn())("tab");
    opened.ack.resolve({ ok: true, pane: 13 }); await flush(); expect(opened.router.replace).toHaveBeenCalledTimes(1);
    const closed = harness(); (closed.load("ui/useClose.ts").useClose as (...args: unknown[]) => (pane: number, kind: string) => void)("host", 12, vi.fn(), () => Promise.resolve(true))(12, "pane");
    // held for Undo: the screen moves at once
    await flush(); expect(closed.router.dismiss).not.toHaveBeenCalled(); expect(closed.router.replace).toHaveBeenCalledTimes(1);
  });
  it("an old capture stays cancelled after refocus", () => {
    const h = harness();
    const scope = (h.load("ui/useActionScope.ts").createActionScope as () => { capture: () => () => boolean; enter: () => void; leave: () => boolean })();
    const old = scope.capture(); scope.leave(); scope.enter();
    expect(old()).toBe(false); expect(scope.capture()()).toBe(true);
  });
  it("Answer does not send after leaving and returning during authentication", async () => {
    const h = harness(); const tree = (h.load("app/answer.tsx").default as () => Element)();
    void (h.find(tree, "AskChoices").props.onPick as (p: object) => Promise<boolean>)({ choice: 0 });
    h.blur(); h.refocus(); h.auth.resolve({ ok: true }); await flush();
    expect(h.fleet.answer).not.toHaveBeenCalled(); expect(h.router.back).not.toHaveBeenCalled();
  });
  // sweep D 2026-12-11: the reply field's keyboard squeezed the page's scroll to nothing; the
  // answers docked under it covered "The last lines…" and Open pane, still read out where hidden
  it("Answer keeps its answers in the page's one scroll and scrolls to them when the keyboard shows", () => {
    const h = harness(); const tree = (h.load("app/answer.tsx").default as () => Element)();
    const scroll = h.find(tree, "ScrollView");
    expect(h.find(scroll, "AskChoices")).toBeTruthy();
    expect(h.find(scroll, "Open pane")).toBeTruthy();
    const scrollToEnd = vi.fn();
    (scroll.props.ref as { current: unknown }).current = { scrollToEnd };
    const shown = h.keyboard.filter((k) => k.event === "keyboardDidShow");
    expect(shown).toHaveLength(1);
    shown[0]!.fn();
    expect(scrollToEnd).toHaveBeenCalledTimes(1);
  });
  it("a late answer acknowledgement does not navigate a later visit", async () => {
    const h = harness(); const tree = (h.load("app/answer.tsx").default as () => Element)();
    void (h.find(tree, "AskChoices").props.onPick as (p: object) => Promise<boolean>)({ choice: 0 }); h.auth.resolve({ ok: true }); await flush();
    expect(h.fleet.answer).toHaveBeenCalledTimes(1);
    h.blur(); h.refocus(); h.ack.resolve({ ok: true, pane: 13 }); await flush(); expect(h.router.back).not.toHaveBeenCalled();
  });
  it("Pair ignores completion after Cancel while storage is still pending", async () => {
    const h = harness(); const tree = (h.load("app/pair.tsx").default as () => Element)();
    (h.find(tree, "Pair").props.onPress as () => void)(); (h.find(tree, "Cancel").props.onPress as () => void)();
    h.ack.resolve({ ok: true, pane: 13, host: { key: "host" } }); await flush();
    expect(h.router.back).toHaveBeenCalledTimes(1); expect(h.router.push).not.toHaveBeenCalled(); expect(h.router.dismissTo).not.toHaveBeenCalled();
  });
  it("a late open acknowledgement cannot redirect after leaving and returning", async () => {
    const h = harness(); const open = (h.load("ui/useOpenShell.ts").useOpenShell as (...args: unknown[]) => (kind: string) => void)("host", 12, vi.fn());
    open("tab"); h.blur(); h.refocus(); h.ack.resolve({ ok: true, pane: 13 }); await flush(); expect(h.router.replace).not.toHaveBeenCalled();
  });
  // the pane page's guard was a state: two taps before the re-render opened two tabs, and the phone went there after the user had left
  it("Try again opens one tab, puts the command there, and goes there only while the user stays", async () => {
    for (const leaves of [false, true]) {
      const h = harness(); const onPane = vi.fn(); const setDraft = vi.fn();
      Object.assign(h.fleet, { setDraft }); Object.assign(h.fleet.state, { drafts: {} });
      const openNewTab = vi.fn(() => h.ack.promise);
      Object.assign(h.dependencies, { "./newTab": { openNewTab, folderOf: () => "/tmp" }, "@/fleet": { draftKey: (k: string, p: number) => `${k}:${p}` } });
      const { retry } = (h.load("ui/useRetryTab.ts").useRetryTab as (...a: unknown[]) => { retry: (host: object, failed: object) => void })("host", 12, onPane, vi.fn());
      retry({}, { queued: "npm run dev" }); retry({}, { queued: "npm run dev" });
      if (leaves) h.blur();
      h.ack.resolve({ ok: true, pane: 13 }); await flush();
      expect(openNewTab).toHaveBeenCalledTimes(1);
      expect(setDraft).toHaveBeenCalledExactlyOnceWith("host", 13, "npm run dev");
      expect(onPane).toHaveBeenCalledTimes(leaves ? 0 : 1);
    }
  });
  // every action that opens or answers holds a second tap with a ref: a state is set only at the next render
  it("no screen guards a second tap with a state alone", () => {
    const src = fileURLToPath(new URL("../src/", import.meta.url));
    const files = (readdirSync(src, { recursive: true }) as string[]).filter((f) => f.endsWith(".tsx"));
    const misses = files.filter((f) => /if \([^)\n]*\b(busy|retrying|opening|starting)\b(?!\.current)[^)\n]*\) return\b/.test(readFileSync(join(src, f), "utf8")));
    expect(misses).toEqual([]);
    expect(readFileSync(join(src, "ui/PasswordLine.tsx"), "utf8").match(/sending\.current = true;/g)).toHaveLength(2);
  });
  it("a late answer to the close question closes nothing and moves nothing", async () => {
    for (const leaves of [false, true]) {
      const h = harness(); const said = deferred<boolean>(); const beforeMove = vi.fn();
      Object.assign(h.dependencies["@/closing"] as object, { closeConfirm: () => ({ title: "Close", message: "", action: "Close Tab" }) });
      const close = (h.load("ui/useClose.ts").useClose as (...args: unknown[]) => (pane: number, kind: string) => void)("host", 12, vi.fn(), () => said.promise, beforeMove);
      close(12, "pane");
      if (leaves) { h.blur(); h.refocus(); }
      said.resolve(true); await flush();
      const times = leaves ? 0 : 1;
      expect(h.fleet.holdClose).toHaveBeenCalledTimes(times);
      expect(beforeMove).toHaveBeenCalledTimes(times); expect(h.router.replace).toHaveBeenCalledTimes(times);
    }
  });
});
