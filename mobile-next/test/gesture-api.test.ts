import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

// Class "deprecated gesture API": react-native-gesture-handler 3 deprecates the `Gesture.*` builder
// (Gesture.Pan(), Gesture.Fling(), Gesture.Race() …) for its hooks (usePanGesture, useFlingGesture,
// useCompetingGestures …); the builder goes in a later version. Every gesture uses the hooks.

const root = fileURLToPath(new URL("..", import.meta.url));
const files = (dir: string): string[] =>
  readdirSync(join(root, dir)).flatMap((n) => {
    const p = join(dir, n);
    return statSync(join(root, p)).isDirectory() ? files(p) : /\.tsx?$/.test(n) ? [p] : [];
  });

describe("gestures use the hook API", () => {
  it("no Gesture.* builder anywhere in the app", () => {
    const sites = [...files("src"), ...files("modules")].filter((f) => {
      const text = readFileSync(join(root, f), "utf8");
      return /\bGesture\.[A-Z]\w*\(/.test(text) || /import\s*\{[^}]*\bGesture\b[^}]*\}\s*from\s*"react-native-gesture-handler"/.test(text);
    });
    expect(sites).toEqual([]);
  });
});
