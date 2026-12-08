// The class: a clean-up a store offers that nothing calls. LastScreens.keepHosts (the last screens
// of computers no longer paired) was written and tested, never called: an unpair that failed after
// the computer was removed, or ended with the app, left its panes' screens on the phone for good.
// Every keep/forget/drop/clear/prune/purge/remove method of a class in src is called from the app.
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const src = fileURLToPath(new URL("../src", import.meta.url));

function files(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const p = join(dir, name);
    return statSync(p).isDirectory() ? files(p) : /\.tsx?$/.test(name) ? [p] : [];
  });
}

describe("the class: a clean-up nothing calls", () => {
  const all = files(src).map((p) => ({ p, text: readFileSync(p, "utf8") }));

  it("every clean-up method a class in src offers is called from the app", () => {
    const methods = all.flatMap(({ p, text }) =>
      [...text.matchAll(/^ {2}(?:async )?((?:keep|forget|drop|clear|prune|purge|remove)[A-Za-z]*)\(/gm)].map((m) => ({ p, name: m[1]! })),
    );
    expect(methods.map((m) => m.name)).toContain("keepHosts");
    const uncalled = methods.filter(({ name }) => !all.some(({ text }) => new RegExp(`\\.${name}\\(`).test(text)));
    expect(uncalled.map(({ p, name }) => `${p.slice(src.length + 1)} ${name}`)).toEqual([]);
  });

  it("the last screens of computers no longer paired go once the computers are read at launch", () => {
    const runtime = all.find(({ p }) => p.endsWith("/runtime.ts"))!.text;
    expect(runtime).toMatch(/if \(ready && !screensKept\) \{\s*screensKept = true;\s*void lastScreens\.keepHosts\(hosts\.map\(\(h\) => h\.record\.key\)\);/);
  });
});
