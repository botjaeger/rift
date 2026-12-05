import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const file = (p: string) => readFileSync(new URL(`../${p}`, import.meta.url));

// The native rewrite replaces the Expo app on the phone: same name under the icon, same icon
// (packaging/gen-icon.py writes both apps' copies), never "Rift Next" or Expo's placeholder.
describe("the app's name and icon are Rift's", () => {
  it("is called Rift", () => {
    const config = JSON.parse(file("app.json").toString()) as { expo: { name: string; icon: string; android: { adaptiveIcon: { foregroundImage: string } } } };
    expect(config.expo.name).toBe("Rift");
    expect(config.expo.icon).toBe("./assets/icon.png");
    expect(config.expo.android.adaptiveIcon.foregroundImage).toBe("./assets/adaptive-icon.png");
    expect(file("src/debug/ConnectionDebug.tsx").toString()).not.toContain("Rift Next");
  });

  it("draws the same icon as the Expo app", () => {
    expect(file("assets/icon.png").equals(file("../mobile/assets/icon.png"))).toBe(true);
    expect(file("assets/adaptive-icon.png").equals(file("../mobile/assets/adaptive-icon.png"))).toBe(true);
  });
});
