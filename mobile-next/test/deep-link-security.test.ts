import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { describe, expect, it } from "vitest";

// A deep link's query reaches the router. expo-router 57 parsed it with query-string, whose
// decode-uri-component took quadratic time on malformed input (the old app patched it); 58 parses it
// with URLSearchParams and no longer depends on either. Follow the actual router dependency.
const require = createRequire(import.meta.url);
const routerPkg = require.resolve("expo-router/package.json");
const router = createRequire(routerPkg);
const pkg = JSON.parse(readFileSync(routerPkg, "utf8")) as { dependencies?: Record<string, string> };

describe("router query decoder security", () => {
  it("the router depends on no query-string or decode-uri-component", () => {
    expect(Object.keys(pkg.dependencies ?? {})).not.toContain("query-string");
    expect(Object.keys(pkg.dependencies ?? {})).not.toContain("decode-uri-component");
  });

  it("parses a link's query with URLSearchParams, which bounds malformed input", () => {
    const forks = readFileSync(router.resolve("./build/fork/getStateFromPath-forks.js"), "utf8");
    expect(forks).toContain("searchParams.getAll(name)");
    const params = new URLSearchParams(`a=${"%FF".repeat(10_000)}&name=hello+world&value=%FF%C3%A9`);
    expect(params.get("a")).toBe("�".repeat(10_000));
    expect(params.get("name")).toBe("hello world");
    expect(params.get("value")).toBe("�é");
  });
});
