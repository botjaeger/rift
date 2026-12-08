import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const file = (p: string) => readFileSync(new URL(`../${p}`, import.meta.url));

// The native rewrite replaces the Expo app on the phone: same name under the icon, never "Rift
// Next" or Expo's placeholder; its icon is the same mark recoloured to the phone identity's Night
// set (packaging/gen-icon.py writes both apps' copies, the IdIcon board).
describe("the app's name and icon are Rift's", () => {
  it("is called Rift", () => {
    const config = JSON.parse(file("app.json").toString()) as { expo: { name: string; icon: string; android: { adaptiveIcon: { foregroundImage: string } } } };
    expect(config.expo.name).toBe("Rift");
    expect(config.expo.icon).toBe("./assets/icon.png");
    expect(config.expo.android.adaptiveIcon.foregroundImage).toBe("./assets/adaptive-icon.png");
    expect(file("src/debug/ConnectionDebug.tsx").toString()).not.toContain("Rift Next");
  });

  it("draws the mark in the Night colours: ink ground, blue chevron, bone cursor", () => {
    const gen = file("../packaging/gen-icon.py").toString();
    expect(gen).toContain('"surface": (0x0C, 0x0D, 0x10)');
    expect(gen).toContain('"accent": (0x5A, 0xA2, 0xE0)');
    expect(gen).toContain('"cursor": (0xEB, 0xE6, 0xDA)');
    expect(gen).toContain('("mobile-next", PHONE_COLORS)');
    // the recoloured mark, not the Expo app's
    expect(file("assets/icon.png").equals(file("../mobile/assets/icon.png"))).toBe(false);
    expect(file("assets/adaptive-icon.png").equals(file("../mobile/assets/adaptive-icon.png"))).toBe(false);
    // Android's adaptive ground is the icon's ink; the launch ground is Dark Default's page (#050505),
    // so launch → app shows no colour jump
    const config = JSON.parse(file("app.json").toString()) as { expo: { backgroundColor: string; android: { adaptiveIcon: { backgroundColor: string } } } };
    expect([config.expo.backgroundColor, config.expo.android.adaptiveIcon.backgroundColor]).toEqual(["#050505", "#0c0d10"]);
  });
});
