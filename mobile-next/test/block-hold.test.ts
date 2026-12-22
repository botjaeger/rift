import { readdirSync, readFileSync, statSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { screenView } from "../src/paneView";
import type { Pane } from "../src/protocol/types";
import { JOB_LAG_MS, blocksHold } from "../src/ui/useBlockHold";

const pane = { id: 1, job: "sleep", last_command: "for i in 1 2 3; do sleep 1; done", cwd: "~/code/project1" } as unknown as Pane;

describe("a block that just ended still holds its program", () => {
  it("holds while the last block runs and for JOB_LAG_MS after it ends", () => {
    expect(blocksHold(true, null, 0)).toBe(true);
    expect(blocksHold(false, 1000, 1000 + JOB_LAG_MS - 1)).toBe(true);
    expect(blocksHold(false, 1000, 1000 + JOB_LAG_MS)).toBe(false);
    expect(blocksHold(false, null, 5000)).toBe(false);
  });

  it("covers the topology's lag (TOPOLOGY_POLL, 1 s) with room for the transport", () => {
    expect(JOB_LAG_MS).toBeGreaterThan(1000);
  });

  it("the pane's stale job right after its block ended shows blocks, not the screen", () => {
    // the command ended 200 ms ago; the topology still says `sleep` runs
    const held = blocksHold(false, 10_000, 10_200);
    expect(screenView(pane, false, held).tui).toBe(false);
    // later, a program no block holds (still named by the pane): the screen
    expect(screenView(pane, false, blocksHold(false, 10_000, 10_000 + JOB_LAG_MS)).tui).toBe(true);
  });
});

// Every screen that picks between blocks and the screen goes through the hold: a raw "is the last
// block running" passed to screenView or a stale `job` read as a program no block holds flashes the
// screen up (and fits the desktop's pane) at every command's end.
describe("the class: blocks vs a pane's job read at different cadences", () => {
  const files: string[] = [];
  const walk = (dir: string) => {
    for (const f of readdirSync(dir)) {
      const p = join(dir, f);
      if (statSync(p).isDirectory()) walk(p);
      else if (/\.tsx?$/.test(f)) files.push(p);
    }
  };
  walk(fileURLToPath(new URL("../src", import.meta.url)));

  it("screenView is called with the held value only", () => {
    const calls = files.flatMap((f) =>
      // the call's arguments: the rest of its line
      [...readFileSync(f, "utf8").matchAll(/\bscreenView\((.*)$/gm)]
        .filter(() => !f.endsWith("paneView.ts"))
        .map((m) => ({ f, args: m[1] })),
    );
    expect(calls.length).toBeGreaterThan(0);
    for (const c of calls) expect(c.args, c.f).not.toMatch(/state\s*===\s*"running"/);
  });
});
