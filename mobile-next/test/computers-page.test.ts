import { describe, expect, it, vi } from "vitest";
import * as computers from "../src/computers";
import type { HostView } from "../src/fleet";
import * as connStatus from "../src/ui/connStatus";
import * as format from "../src/ui/format";
import * as hostDot from "../src/ui/hostDot";
import * as needYouMod from "../src/ui/needYou";
import * as settingsText from "../src/ui/settingsText";
import { board, conn, host, NOW, UNREACHABLE } from "./helpers/hosts";
import { findAll, flat, load, render, textOf, uiDeps } from "./helpers/render";
import { stubColors } from "./helpers/themeStub";

describe("Computers, opened from a pane or Home: Add a computer, then every computer, ✓ on the one on screen", () => {
  const make = (key: string | undefined, below: object | null = null, last: Record<string, number> = {}, opts: { manage?: string; from?: string; hosts?: HostView[] } = {}) => {
    const router = { push: vi.fn(), back: vi.fn(), dismiss: vi.fn(), dismissTo: vi.fn(), replace: vi.fn(), canGoBack: () => true };
    const nav = { getState: () => ({ routes: [...(below ? [below] : []), { name: "computers" }] }) };
    const retry = vi.fn();
    const setLastView = vi.fn(async () => {});
    const opened: unknown[] = [];
    const deps = uiDeps("ios", {
      "expo-router": { useRouter: () => router, useNavigation: () => nav, useLocalSearchParams: () => ({ key, manage: opts.manage, from: opts.from }) },
      "@/computers": computers,
      "@/ui/needYou": needYouMod,
      "@/runtime": { fleet: { retry, setLastView }, useApp: () => ({ hosts: opts.hosts ?? board(), asked: [] }) },
      "@/stores": { replacedPairing: () => false },
      "@/ui/Button": { Button: "Button" },
      "@/ui/connStatus": connStatus,
      "@/ui/RefusedPill": { RefusedPill: "RefusedPill" },
      "@/ui/format": format,
      "@/ui/hostDot": hostDot,
      "@/ui/hostPanes": { hostPanes: { get: (k: string) => last[k] } },
      "@/ui/Icon": { Icon: "Icon" },
      "@/ui/openOnTop": { openOnTop: (_r: unknown, to: unknown) => opened.push(to) },
      "@/ui/Rows": { CHEVRON: 16, PageGroup: "PageGroup", RowCard: "RowCard", RowGlyph: "RowGlyph", SettingsPage: "SettingsPage" },
      "@/ui/HostRow": { AddComputerRow: "AddComputerRow", HostRow: "HostRow" },
      "@/ui/Notice": { Note: "Note" },
      "@/ui/settingsText": settingsText,
      "@/ui/theme": uiDeps("ios")["./theme"],
      "@/ui/useNow": { useNow: () => NOW },
    });
    const { default: Computers } = load("app/computers.tsx", deps) as { default: () => unknown };
    return { tree: render({ type: Computers, props: { children: [] } }), router, retry, opened, setLastView };
  };
  const rows = (tree: unknown) => findAll(tree, (n) => n.type === "Pressable" && String(n.props.accessibilityHint ?? "").startsWith("Opens its last pane"));

  it("each computer: its name, the needs-you badge, how it is reached with its round trip and tabs; ✓ on the current only", () => {
    const { tree } = make("mbp");
    expect(rows(tree).map((n) => n.props.accessibilityLabel)).toEqual(["Mac mini, Can’t reach it · last seen 2 h ago", "MacBook Pro, 1 needs you, This network · 4 tabs, on screen"]);
    const cards = findAll(tree, (n) => n.type === "RowCard");
    expect(cards.map((c) => !!c.props.selected)).toEqual([false, true]);
    expect(findAll(cards[1]!, (n) => n.type === "Icon").map((n) => n.props.name)).toEqual(["check"]);
    // each leads with its icon in its state's colour; what needs you in the caution's words, no pill
    expect(findAll(tree, (n) => n.type === "RowGlyph").map((n) => [n.props.name, n.props.tint])).toEqual([["computer", expect.any(String)], ["computer", stubColors.success]]);
    const badge = findAll(cards[1]!, (n) => n.type === "Text" && textOf(n) === "1 needs you")[0]!;
    expect(badge.props.maxFontSizeMultiplier).toBe(1.35);
    expect(flat(badge.props.style)).toMatchObject({ fontFamily: "mono", color: stubColors.warning });
  });

  it("from Home a tap shows that computer's tabs there, never a pane of it", () => {
    const { tree, router, opened, setLastView } = make("mbp", { name: "index" }, { mini: 7 }, { from: "home" });
    const mini = findAll(tree, (n) => n.type === "Pressable" && n.props.accessibilityHint === "Shows its tabs. Hold for its settings")[0]!;
    (mini.props.onPress as () => void)();
    expect(setLastView).toHaveBeenCalledWith({ host: "mini", pane: expect.anything() });
    expect(router.back).toHaveBeenCalledTimes(1);
    expect(opened).toEqual([]);
  });

  it("Try again for the one it cannot reach, in place of its ›", () => {
    const { tree, retry } = make("mbp");
    const again = findAll(tree, (n) => n.type === "Button" && n.props.label === "Try again");
    expect(again.map((n) => n.props.accessibilityLabel)).toEqual(["Try again to reach Mac mini"]);
    (again[0]!.props.onPress as () => void)();
    expect(retry).toHaveBeenCalledWith("mini");
  });

  it("Add a computer first, the same row as Settings'; with none paired, how to pair", () => {
    const { tree } = make("mbp");
    expect(findAll(tree, (n) => n.type === "SettingsPage")[0]!.props.title).toBe("Computers");
    expect(findAll(tree, (n) => ["AddComputerRow", "RowCard"].includes(String(n.type))).map((n) => n.type)).toEqual(["AddComputerRow", "RowCard", "RowCard"]);
    const none = make(undefined, null, {}, { hosts: [] }).tree;
    expect(findAll(none, (n) => n.type === "AddComputerRow")).toHaveLength(1);
    expect(textOf(findAll(none, (n) => n.type === "Note")[0])).toContain("No computer is paired yet");
  });

  it("from Settings (12 computers): connected first, each row opens its page, none switches", () => {
    const hosts = Array.from({ length: 12 }, (_, i) => host(`k${i}`, `mac-${i}`, i % 2 ? conn() : UNREACHABLE));
    const { tree } = make(undefined, null, {}, { manage: "1", hosts });
    const shown = findAll(tree, (n) => n.type === "HostRow").map((n) => (n.props.host as HostView).record.name);
    expect(shown).toEqual(["mac-1", "mac-3", "mac-5", "mac-7", "mac-9", "mac-11", "mac-0", "mac-2", "mac-4", "mac-6", "mac-8", "mac-10"]);
    expect(rows(tree)).toHaveLength(0);
  });

  it("a tap switches to that computer's last pane; gone, its active pane; a long press opens its page", () => {
    const { tree, opened, router } = make(undefined, null, { mbp: 4 });
    (rows(tree)[1]!.props.onPress as () => void)();
    expect(opened.at(-1)).toEqual({ pathname: "/host/[key]/pane/[id]", params: { key: "mbp", id: "4" } });
    const gone = make(undefined, null, { mbp: 99 });
    (rows(gone.tree)[1]!.props.onPress as () => void)();
    expect(gone.opened.at(-1)).toEqual({ pathname: "/host/[key]/pane/[id]", params: { key: "mbp", id: "1" } });
    // offline: its tabs unknown, it reopens on the pane remembered
    const offline = make(undefined, null, { mini: 7 });
    (rows(offline.tree)[0]!.props.onPress as () => void)();
    expect(offline.opened.at(-1)).toEqual({ pathname: "/host/[key]/pane/[id]", params: { key: "mini", id: "7" } });
    (rows(tree)[1]!.props.onLongPress as () => void)();
    expect(router.push).toHaveBeenCalledWith({ pathname: "/computer", params: { key: "mbp" } });
  });

  it("opened over that very pane: back to it, never a second copy", () => {
    const { tree, router, opened } = make("mbp", { name: "host/[key]/pane/[id]", params: { key: "mbp", id: "4" } }, { mbp: 4 });
    (rows(tree)[1]!.props.onPress as () => void)();
    expect(router.back).toHaveBeenCalled();
    expect(opened).toHaveLength(0);
  });
});

describe("a computer's row in Settings' lists", () => {
  const draw = (h: HostView) => {
    const push = vi.fn();
    const deps = uiDeps("ios", {
      "expo-router": { useRouter: () => ({ push }) },
      "@/computers": computers,
      "@/ui/connStatus": connStatus,
      "@/ui/format": format,
      "@/ui/hostDot": hostDot,
      "@/ui/RefusedPill": { RefusedPill: "RefusedPill" },
      "@/ui/Rows": { NavRow: "NavRow", RowCard: "RowCard", RowGlyph: "RowGlyph" },
      "@/ui/settingsText": settingsText,
      "@/ui/theme": uiDeps("ios")["./theme"],
    });
    const { HostRow } = load("ui/HostRow.tsx", deps) as { HostRow: (p: object) => unknown };
    const tree = render({ type: HostRow, props: { host: h, children: [] } });
    return { row: findAll(tree, (n) => n.type === "NavRow")[0]!, refused: findAll(tree, (n) => n.type === "RefusedPill")[0], push };
  };
  it("out of reach: Offline; its tap opens its page", () => {
    const { row, refused, push } = draw(host("a", "mac", UNREACHABLE));
    expect(row.props).toMatchObject({ label: "mac", value: "Offline" });
    expect(refused).toBeUndefined();
    (row.props.onPress as () => void)();
    expect(push).toHaveBeenCalledWith({ pathname: "/computer", params: { key: "a" } });
  });
  it("one that refused this phone: why, in red, its own tap opening Connection", () => {
    const { row, refused, push } = draw(host("a", "mac", conn({ status: "failed", failure: "key_mismatch", path: null })));
    expect(row.props.value).toBeUndefined();
    expect(refused!.props.word).toBe("Key mismatch");
    (refused!.props.onPress as () => void)();
    expect(push).toHaveBeenCalledWith({ pathname: "/connection", params: { key: "a" } });
  });
});
