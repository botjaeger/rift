import { describe, expect, it, vi } from "vitest";
import * as speed from "../src/protocol/speed";
import { findAll, flat, load, render, textOf, uiDeps, type Node } from "./helpers/render";
import { stubColors, themeStub } from "./helpers/themeStub";
import * as format from "../src/ui/format";

// Speed test (the Stitch "Top bar · Speed test" render, R1 page; the Speed boards): the verdict,
// the headline measures with their bars, then each measure a 52 pt row in its card with its value
// in JetBrains Mono in the muted grey; Run again, the one primary, pinned. Pixels stay device checks.

const snap = (rtt: number[]) => ({ since: 1, at: 2, bytesIn: 2048, bytesOut: 512, frames: 0, rtt, echo: [], scroll: [] });

function page(s: ReturnType<typeof snap> | null, status: string = s ? "open" : "closed", resetSpeed = vi.fn()) {
  const host = { record: { key: "A", name: "MacBook Pro" }, conn: { status, path: { kind: "lan", address: "192.168.1.24:7979" } } };
  const deps = uiDeps("ios", {
    "expo-router": { useLocalSearchParams: () => ({ key: "A" }), useRouter: () => ({ back: vi.fn(), replace: vi.fn(), canGoBack: () => true }) },
    "@/protocol/speed": speed,
    "@/runtime": { fleet: { probe: vi.fn(), speed: () => s, resetSpeed }, useApp: () => ({ hosts: [host] }) },
    "@/ui/Button": { Button: "Button" },
    "@/ui/format": format,
    "@/ui/Notice": { Note: "Note" },
    "@/ui/Rows": { PageGroup: "PageGroup", RowCard: "RowCard", SettingsPage: "SettingsPage" },
    "@/ui/theme": themeStub,
  });
  const { default: Speed } = load("app/speed.tsx", deps) as { default: () => unknown };
  return render({ type: Speed, props: { children: [] } });
}

const stats = (tree: unknown) => findAll(tree, (n) => n.props.accessible === true && flat(n.props.style).minHeight === 52);
const meters = (tree: unknown) => findAll(tree, (n) => n.props.accessible === true && /^(Round trip|Typing echo|Scroll frame time), /.test(String(n.props.accessibilityLabel)));

describe("Speed test", () => {
  it("connected: the verdict in green, the round trip's bar, the board's rows in mono", () => {
    const tree = page(snap([4, 4, 3, 5]));
    const hero = findAll(tree, (n) => String(n.props.accessibilityLabel ?? "").startsWith("Round trip 4 ms"))[0]!;
    expect(textOf(hero)).toBe("Fast · median round trip 4 ms");
    expect(flat(findAll(hero, (n) => n.type === "Text")[0]!.props.style).color).toBe(stubColors.success);
    const pageNode = findAll(tree, (n) => n.type === "SettingsPage")[0]!;
    expect(pageNode.props).toMatchObject({ title: "Speed test", subtitle: "MacBook Pro · This network" });
    expect(meters(tree).map((m) => m.props.accessibilityLabel)).toEqual(["Round trip, median 4 ms", "Typing echo, Type or send in a pane", "Scroll frame time, Scroll a full-screen program"]);
    // the round trip's bar: full when fast, in the accent
    const bar = findAll(meters(tree)[0]!, (n) => flat(n.props.style).height === 4 && flat(n.props.style).width !== undefined)[0]!;
    expect(flat(bar.props.style)).toMatchObject({ backgroundColor: stubColors.accent });
    const rows = stats(tree);
    expect(rows.slice(0, 4).map((r) => r.props.accessibilityLabel)).toEqual(["Last, 5 ms", "Median, 4 ms", "Slowest 5 %, 5 ms", "Range, 3 – 5 ms"]);
    const v = findAll(rows[0]!, (n) => n.type === "Text")[1]!;
    expect(flat(v.props.style)).toMatchObject({ fontFamily: "mono", fontSize: 14, color: stubColors.textMuted });
    expect(flat(findAll(rows[0]!, (n) => n.type === "Text")[0]!.props.style).color).toBe(stubColors.textBright);
  });

  it("Run again: the one primary, pinned at the foot; it starts the counts over", () => {
    const resetSpeed = vi.fn();
    const tree = page(snap([4]), "open", resetSpeed);
    const run = findAll(tree, (n) => n.type === "SettingsPage")[0]!.props.footer as Node;
    expect(run.props).toMatchObject({ label: "Run again", variant: "primary", disabled: false });
    (run.props.onPress as () => void)();
    expect(resetSpeed).toHaveBeenCalledWith("A");
    expect(((findAll(page(null), (n) => n.type === "SettingsPage")[0]!.props.footer as Node).props as unknown as { disabled: boolean }).disabled).toBe(true);
  });

  it("a bar is full at no delay, a sliver at the slow mark or past it", () => {
    const deps = uiDeps("ios", { "@/protocol/speed": speed, "@/runtime": { fleet: {}, useApp: () => ({ hosts: [] }) }, "@/ui/Button": { Button: "Button" }, "@/ui/format": format, "@/ui/Notice": { Note: "Note" }, "@/ui/Rows": {}, "@/ui/theme": themeStub, "expo-router": {} });
    const { barFill } = load("app/speed.tsx", deps) as { barFill: (v: number, slow: number) => number };
    expect(barFill(0, 250)).toBe(1);
    expect(barFill(125, 250)).toBe(0.5);
    expect(barFill(250, 250)).toBe(0.04);
    expect(barFill(900, 250)).toBe(0.04);
  });

  it("measuring: the muted line, Waiting for the first ping", () => {
    const tree = page(snap([]));
    expect(textOf(findAll(tree, (n) => n.props.accessibilityLabel === "Measuring the round trip")[0]!)).toBe("Measuring the round trip…");
    expect(stats(tree)[0]!.props.accessibilityLabel).toBe("Waiting for the first ping, —");
  });

  it("not connected: the note, then the board's groups with nothing measured", () => {
    const tree = page(null);
    expect(textOf(findAll(tree, (n) => n.type === "Note")[0]!)).toBe("Not connected to this computer. The numbers start when it connects.");
    expect(stats(tree).map((r: Node) => r.props.accessibilityLabel)).toEqual(["Waiting for the first ping, —", "Down, —", "Up, —", "Screen updates, —", "Type or send in a pane, —"]);
  });

  // the page follows the connection, not the snapshot it read up to a second ago
  it("just reconnected, no snapshot read yet: measuring, never the not-connected note", () => {
    const tree = page(null, "open");
    expect(findAll(tree, (n) => n.type === "Note")).toHaveLength(0);
    expect(findAll(tree, (n) => n.props.accessibilityLabel === "Measuring the round trip")).toHaveLength(1);
    expect(stats(tree).slice(1, 4).map((r: Node) => r.props.accessibilityLabel)).toEqual(["Down, …", "Up, …", "Screen updates, …"]);
  });

  it("just dropped, the last snapshot still held: the not-connected note, no stale numbers", () => {
    const tree = page(snap([4, 4]), "closed");
    expect(textOf(findAll(tree, (n) => n.type === "Note")[0]!)).toBe("Not connected to this computer. The numbers start when it connects.");
    expect(findAll(tree, (n) => String(n.props.accessibilityLabel ?? "").startsWith("Round trip "))).toHaveLength(0);
    expect(stats(tree)[0]!.props.accessibilityLabel).toBe("Waiting for the first ping, —");
  });
});
