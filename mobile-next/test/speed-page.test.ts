import { describe, expect, it, vi } from "vitest";
import * as speed from "../src/protocol/speed";
import { findAll, flat, load, render, textOf, uiDeps, type Node } from "./helpers/render";
import { stubColors, themeStub } from "./helpers/themeStub";
import * as format from "../src/ui/format";

// The Speed, SpeedMeasuring and SpeedNotConnected boards: the hero (the median in JetBrains Mono
// 52, " ms" in the muted grey, the verdict under it), the groups, each measure a 52 pt row with
// its value in JetBrains Mono in the muted grey. Pixels stay device checks.

const snap = (rtt: number[]) => ({ since: 1, at: 2, bytesIn: 2048, bytesOut: 512, frames: 0, rtt, echo: [], scroll: [] });

function page(s: ReturnType<typeof snap> | null, status: string = s ? "open" : "closed") {
  const host = { record: { key: "A", name: "MacBook Pro" }, conn: { status, path: { kind: "lan", address: "192.168.1.24:7979" } } };
  const deps = uiDeps("ios", {
    "expo-router": { useLocalSearchParams: () => ({ key: "A" }), useRouter: () => ({ back: vi.fn(), replace: vi.fn(), canGoBack: () => true }) },
    "@/protocol/speed": speed,
    "@/runtime": { fleet: { probe: vi.fn(), speed: () => s }, useApp: () => ({ hosts: [host] }) },
    "@/ui/format": format,
    "@/ui/Notice": { Note: "Note" },
    "@/ui/Rows": { CardBox: "CardBox", Group: "Group" },
    "@/ui/Screen": { PageHeader: "PageHeader" },
    "@/ui/theme": themeStub,
  });
  const { default: Speed } = load("app/speed.tsx", deps) as { default: () => unknown };
  return render({ type: Speed, props: { children: [] } });
}

const stats = (tree: unknown) => findAll(tree, (n) => n.props.accessible === true && flat(n.props.style).minHeight === 52);

describe("Connection speed", () => {
  it("connected: the median large in mono with a muted ms, Fast in green, the board's rows", () => {
    const tree = page(snap([4, 4, 3, 5]));
    const hero = findAll(tree, (n) => String(n.props.accessibilityLabel ?? "").startsWith("Round trip"))[0]!;
    const value = findAll(hero, (n) => n.type === "Text")[0]!;
    expect(flat(value.props.style)).toMatchObject({ fontSize: 52 });
    const unit = findAll(value, (n) => n.type === "Text" && textOf(n) === " ms")[0]!;
    expect(flat(unit.props.style)).toMatchObject({ fontSize: 22, color: stubColors.textMuted });
    expect(textOf(hero)).toBe("4 msFast · median round trip");
    expect(flat(findAll(hero, (n) => n.type === "Text" && textOf(n) === "Fast · median round trip")[0]!.props.style).color).toBe(stubColors.success);
    const header = findAll(tree, (n) => n.type === "PageHeader")[0]!;
    expect(header.props.subtitle).toBe("MacBook Pro · This network");
    const rows = stats(tree);
    expect(rows.slice(0, 4).map((r) => r.props.accessibilityLabel)).toEqual(["Last, 5 ms", "Median, 4 ms", "Slowest 5 %, 5 ms", "Range, 3 – 5 ms"]);
    const v = findAll(rows[0]!, (n) => n.type === "Text")[1]!;
    expect(flat(v.props.style)).toMatchObject({ fontSize: 14, color: stubColors.textMuted });
    expect(flat(findAll(rows[0]!, (n) => n.type === "Text")[0]!.props.style).color).toBe(stubColors.textBright);
  });

  it("measuring: … and the muted line, Waiting for the first ping", () => {
    const tree = page(snap([]));
    expect(textOf(findAll(tree, (n) => n.props.accessibilityLabel === "Measuring the round trip")[0]!)).toBe("… msMeasuring the round trip");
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
    expect(findAll(tree, (n) => String(n.props.accessibilityLabel ?? "").startsWith("Round trip"))).toHaveLength(0);
    expect(stats(tree)[0]!.props.accessibilityLabel).toBe("Waiting for the first ping, —");
  });
});
