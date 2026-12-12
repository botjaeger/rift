import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import { describe, expect, it } from "vitest";
import { CONTROL_KEYS, controlKey, keyName, PressGate } from "../src/controlKeys";

// Defects of the phone redesign's batch 5 (2026-12-10), each a class with its guard.
const src = (p: string) => readFileSync(new URL(`../src/${p}`, import.meta.url), "utf8");

// ^C had two names: the Edit row slot said "Interrupt", the row key "Control C, interrupt".
describe("the class: a key has one name, from one helper, on every surface", () => {
  it("keyName is the name: ^C is Interrupt, a key without one keeps its full name", () => {
    expect(keyName(controlKey("ctrl+c")!)).toBe("Interrupt");
    expect(keyName(controlKey("ctrl+r")!)).toBe("History");
    expect(keyName(controlKey("esc")!)).toBe("Escape");
    for (const k of CONTROL_KEYS) expect(keyName(k), k.id).not.toBe("");
  });
  it("the row key, the key panel, the Edit row's slots, palette and Reset all say keyName", () => {
    for (const f of ["ui/ControlRow.tsx", "ui/KeyPanel.tsx", "app/control-keys.tsx"]) {
      expect(src(f), f).not.toMatch(/\.spoken\b/);
      expect(src(f), f).toContain("keyName(");
    }
    expect(src("ui/ControlRow.tsx")).toContain("spoken: keyName(def)");
    expect(src("ui/KeyPanel.tsx")).toContain("accessibilityLabel={keyName(k)}");
  });
});

// A hold on a row key opened the Edit row sheet while the finger was still down; it now opens when
// the finger lifts.
describe("a hold on a row key opens the Edit row sheet when the finger lifts", () => {
  it("lift says once that the hold asked for the sheet; a tap never does", () => {
    const g = new PressGate();
    g.begin();
    g.longPress();
    expect(g.release()).toBe("none");
    expect(g.lift()).toBe(true);
    expect(g.lift()).toBe(false);
    g.begin();
    expect(g.release()).toBe("send");
    expect(g.lift()).toBe(false);
    // a hold, then a new touch before the lift was read: the new touch starts clean
    g.longPress();
    g.begin();
    expect(g.lift()).toBe(false);
  });
  it("the key opens it from onPressOut, never from onLongPress", () => {
    const row = src("ui/ControlRow.tsx");
    expect(row).toContain("onLongPress={onEdit ? () => gate.longPress() : undefined}");
    expect(row).toMatch(/onPressOut=\{\(\) => \{\s*if \(gate\.lift\(\)\) onEdit\?\.\(\);/);
  });
});

// Fabric's "(ADVICE) View … has a shadow set but cannot calculate shadow efficiently": a shadow on
// a view without an opaque ground. A soft shadow only on sheets, toasts and menus, each opaque.
describe("the class: a shadow sits on an opaque ground", () => {
  const files: string[] = [];
  const walk = (dir: string) => {
    for (const f of readdirSync(dir)) {
      const p = join(dir, f);
      if (statSync(p).isDirectory()) walk(p);
      else if (f.endsWith(".tsx")) files.push(p);
    }
  };
  const root = new URL("../src", import.meta.url).pathname;
  walk(root);
  const OPAQUE = /backgroundColor: colors\.(menu|sheet|surface|bg|raised)\b/;
  it("a lifted reorder row's shadow is the row's own: the wrapper that moves it has no ground, so none", () => {
    const reorder = readFileSync(join(root, "ui/ReorderRow.tsx"), "utf8");
    expect(reorder).not.toMatch(/shadow(Opacity|Radius|Color|Offset)|elevation/);
    expect(reorder).toContain("lifted: p.drag.active === p.index,");
    const tabs = readFileSync(join(root, "ui/AllTabs.tsx"), "utf8");
    expect(tabs).toContain("lifted && styles.lifted");
    expect(tabs).toContain("handle.lifted && styles.paneLifted");
  });
  it("every style with a shadow has an opaque ground", () => {
    const hits: string[] = [];
    for (const f of files) {
      const name = relative(root, f);
      const text = readFileSync(f, "utf8");
      // each style object (`name: { … }`) holding shadowOpacity, up to its closing brace
      for (const m of text.matchAll(/\n {2}(\w+): \{([^{}]*(?:\{[^{}]*\}[^{}]*)*)\}/g)) {
        if (m[2]!.includes("shadowOpacity") && !OPAQUE.test(m[2]!)) hits.push(`${name}: ${m[1]}`);
      }
    }
    expect(hits).toEqual([]);
  });
  it("the ↓ to the newest output is flat: no shadow, no rim", () => {
    const toEnd = /toEnd: \{[^}]*\}/.exec(src("ui/StreamTerminal.tsx"))![0];
    expect(toEnd).not.toContain("shadow");
    expect(toEnd).not.toContain("borderWidth");
  });
});
