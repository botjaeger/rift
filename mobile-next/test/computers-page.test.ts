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

const deps = (hosts: HostView[], more: object) =>
  uiDeps("ios", {
    "@/computers": computers,
    "@/ui/needYou": needYouMod,
    "@/stores": { replacedPairing: () => false },
    "@/ui/Button": { Button: "Button" },
    "@/ui/connStatus": connStatus,
    "@/ui/RefusedPill": { RefusedPill: "RefusedPill" },
    "@/ui/format": format,
    "@/ui/hostDot": hostDot,
    "@/ui/Icon": { Icon: "Icon" },
    "@/ui/Rows": { PageGroup: "PageGroup", RowCard: "RowCard", RowGlyph: "RowGlyph", SettingsPage: "SettingsPage" },
    "@/ui/HostRow": { AddComputerRow: "AddComputerRow", HostRow: "HostRow" },
    "@/ui/Notice": { Note: "Note" },
    "@/ui/settingsText": settingsText,
    "@/ui/useNow": { useNow: () => NOW },
    "@/runtime": { useApp: () => ({ hosts, asked: [] }) },
    ...more,
  });

describe("Computers, the sheet over Home: every computer, ✓ on the one on screen", () => {
  const make = (key: string | undefined, last: Record<string, number> = {}, opts: { hosts?: HostView[]; stacked?: boolean } = {}) => {
    const router = { push: vi.fn(), back: vi.fn() };
    const retry = vi.fn();
    const setLastView = vi.fn(async () => {});
    const hosts = opts.hosts ?? board();
    const { default: Sheet } = load(
      "app/switch-computer.tsx",
      deps(hosts, {
        "expo-router": { useRouter: () => router, useLocalSearchParams: () => ({ key }) },
        "@/runtime": { fleet: { retry, setLastView }, useApp: () => ({ hosts, asked: [] }) },
        "@/ui/hostPanes": { hostPanes: { get: (k: string) => last[k] } },
        "@/ui/SheetFrame": { SheetFrame: "SheetFrame" },
        "@/ui/theme": { ...(uiDeps("ios")["./theme"] as object), useStacked: () => opts.stacked ?? false },
      }),
    ) as { default: () => unknown };
    return { tree: render({ type: Sheet, props: { children: [] } }), router, retry, setLastView };
  };
  const rows = (tree: unknown) => findAll(tree, (n) => n.type === "Pressable" && n.props.accessibilityHint === "Shows its tabs. Hold for its settings");
  const frame = (tree: unknown) => findAll(tree, (n) => n.type === "SheetFrame")[0]!;

  it("each computer: its name, the needs-you badge, how it is reached with its round trip and tabs; ✓ on the current only", () => {
    const { tree } = make("mbp");
    expect(frame(tree).props).toMatchObject({ title: "Computers", board: "computers", fit: true });
    expect(rows(tree).map((n) => n.props.accessibilityLabel)).toEqual(["Mac mini, Can’t reach it · last seen 2 h ago", "MacBook Pro, 1 needs you, This network · 4 tabs, on screen"]);
    const cards = findAll(tree, (n) => n.type === "RowCard");
    expect(cards.map((c) => !!c.props.selected)).toEqual([false, true]);
    // a tap chooses, it does not lead on: no ›
    expect(findAll(tree, (n) => n.type === "Icon").map((n) => n.props.name)).toEqual(["check"]);
    // each leads with its icon in its state's colour; what needs you in the caution's words, no pill
    expect(findAll(tree, (n) => n.type === "RowGlyph").map((n) => [n.props.name, n.props.tint])).toEqual([["computer", expect.any(String)], ["computer", stubColors.success]]);
    const badge = findAll(cards[1]!, (n) => n.type === "Text" && textOf(n) === "1 needs you")[0]!;
    expect(badge.props.maxFontSizeMultiplier).toBe(2);
    expect(flat(badge.props.style)).toMatchObject({ fontFamily: "mono", color: stubColors.warning });
  });

  it("a tap shows that computer's tabs and closes the sheet: its last pane, gone its active one, offline the one remembered", () => {
    const tap = (last: Record<string, number>, i: number) => {
      const m = make("mbp", last);
      (rows(m.tree)[i]!.props.onPress as () => void)();
      expect(m.router.back).toHaveBeenCalledTimes(1);
      expect(m.router.push).not.toHaveBeenCalled();
      return m.setLastView.mock.calls[0]! as unknown[];
    };
    expect(tap({ mbp: 4 }, 1)).toEqual([{ host: "mbp", pane: 4 }]);
    expect(tap({ mbp: 99 }, 1)).toEqual([{ host: "mbp", pane: 1 }]);
    expect(tap({ mini: 7 }, 0)).toEqual([{ host: "mini", pane: 7 }]);
  });

  it("a long press opens its page; Try Again only for the one it cannot reach; a refusal opens Connection", () => {
    const { tree, router, retry } = make("mbp");
    (rows(tree)[1]!.props.onLongPress as () => void)();
    expect(router.push).toHaveBeenCalledWith({ pathname: "/computer", params: { key: "mbp" } });
    const again = findAll(tree, (n) => n.type === "Button" && n.props.label === "Try Again");
    expect(again.map((n) => n.props.accessibilityLabel)).toEqual(["Try again to reach Mac mini"]);
    (again[0]!.props.onPress as () => void)();
    expect(retry).toHaveBeenCalledWith("mini");
    const refused = make("a", {}, { hosts: [host("a", "mac", conn({ status: "failed", failure: "key_mismatch", path: null }))] });
    (findAll(refused.tree, (n) => n.type === "RefusedPill")[0]!.props.onPress as () => void)();
    expect(refused.router.push).toHaveBeenCalledWith({ pathname: "/connection", params: { key: "a" } });
  });

  it("Add a Computer is pinned at the foot, over 100 computers too; at the large text sizes it ends the list", () => {
    const hosts = Array.from({ length: 100 }, (_, i) => host(`k${i}`, `mac-${i}`, conn()));
    const { tree } = make("k0", {}, { hosts });
    expect(rows(tree)).toHaveLength(100);
    expect((frame(tree).props.footer as { type: string }).type).toBe("AddComputerRow");
    expect(findAll(frame(tree).props.children, (n) => n.type === "AddComputerRow")).toHaveLength(0);
    const large = make("k0", {}, { hosts, stacked: true }).tree;
    expect(frame(large).props.footer).toBeUndefined();
    expect(findAll(frame(large).props.children, (n) => n.type === "AddComputerRow")).toHaveLength(1);
  });

  it("with none paired, how to pair", () => {
    expect(textOf(findAll(make(undefined, {}, { hosts: [] }).tree, (n) => n.type === "Note")[0])).toContain("No computer is paired yet");
  });
});

describe("Settings › All computers, a page", () => {
  const page = (hosts: HostView[]) => {
    const { default: Page } = load("app/computers.tsx", deps(hosts, {})) as { default: () => unknown };
    return render({ type: Page, props: { children: [] } });
  };
  it("Add a Computer first, then 12 computers, the connected first", () => {
    const tree = page(Array.from({ length: 12 }, (_, i) => host(`k${i}`, `mac-${i}`, i % 2 ? conn() : UNREACHABLE)));
    expect(findAll(tree, (n) => n.type === "SettingsPage")[0]!.props.title).toBe("Computers");
    expect(findAll(tree, (n) => ["AddComputerRow", "HostRow"].includes(String(n.type)))[0]!.type).toBe("AddComputerRow");
    const shown = findAll(tree, (n) => n.type === "HostRow").map((n) => (n.props.host as HostView).record.name);
    expect(shown).toEqual(["mac-1", "mac-3", "mac-5", "mac-7", "mac-9", "mac-11", "mac-0", "mac-2", "mac-4", "mac-6", "mac-8", "mac-10"]);
  });
  it("with none paired, how to pair", () => {
    expect(textOf(findAll(page([]), (n) => n.type === "Note")[0])).toContain("No computer is paired yet");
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
