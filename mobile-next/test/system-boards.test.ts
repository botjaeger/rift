import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { askCategory } from "../src/notify";
import { askText, doneText } from "../src/notifyText";
import type { Waiting } from "../src/protocol/types";

const file = (p: string) => readFileSync(new URL(`../${p}`, import.meta.url)).toString();

// The system surfaces' boards (s_system.py): what the app hands iOS, word for word.

describe("notifications (Notify* boards)", () => {
  const done = { host: "MacBook Pro", command: "pnpm build", lastLine: null, showCommand: true };

  it("NotifyFinished and NotifyHidden", () => {
    expect(doneText({ ...done, tab: "api", exit: 0, durationMs: 8_400 })).toEqual({
      title: "✓ 0 · pnpm build",
      subtitle: "Finished in 8.4s · MacBook Pro · api",
    });
    expect(
      doneText({ ...done, tab: "web", command: "pnpm test --run", exit: 1, durationMs: 3_100, lastLine: "FAIL src/pricing.test.ts" }),
    ).toEqual({ title: "✕ 1 · pnpm test --run", subtitle: "Failed after 3.1s · MacBook Pro · web", body: "FAIL src/pricing.test.ts" });
    expect(
      doneText({ ...done, tab: "web", command: "pnpm test --run", exit: 1, durationMs: 3_100, lastLine: "FAIL", showCommand: false }),
    ).toEqual({ title: "Command Failed", subtitle: "web · MacBook Pro", body: "Exit code 1 after 3.1s" });
  });

  it("NotifyQuestion and NotifyPassword", () => {
    const ask = { host: "MacBook Pro", pane: 1, program: "claude", tab: "claude", showCommand: true };
    expect(askText({ ...ask, kind: "choice", prompt: "Do you want to make this edit to deploy.yml?" })).toEqual({
      title: "Claude Code is asking",
      subtitle: "MacBook Pro · claude · pane 1",
      body: "Do you want to make this edit to deploy.yml?",
    });
    expect(askText({ ...ask, program: "sudo", tab: "api", pane: 2, kind: "password", prompt: "[sudo] password for dev:" })).toEqual({
      title: "sudo needs a password",
      subtitle: "MacBook Pro · api · pane 2",
      body: "[sudo] password for dev:",
    });
  });

  it("NotifyActions and NotifyReply: Claude's own options, as the card words them, the reply one with a text reply", () => {
    const w: Waiting = {
      kind: "choice",
      prompt: "Do you want to make this edit to deploy.yml?",
      choices: ["Yes", "Yes, allow all edits during this session (shift+tab)", "No, and tell Claude what to do differently (esc)"],
      numbered: true,
      context: [],
    } as unknown as Waiting;
    const c = askCategory(w, true)!;
    expect(c.actions.map((a) => a.buttonTitle)).toEqual(["Yes", "Yes, allow all edi…ring this session", "No, and tell Claud…to do differently"]);
    const always = askCategory({ ...w, choices: ["Yes", "Yes, and don't ask again for this command", "No, and tell Claude what to do differently (esc)"] } as Waiting, true)!;
    expect(always.actions.map((a) => a.buttonTitle)).toEqual(["Yes", "Yes, and don't ask… for this command", "No, and tell Claud…to do differently"]);
    expect(always.actions[2]!.textInput).toEqual({ submitButtonTitle: "Send", placeholder: "What should it do instead?" });
    expect(always.actions.slice(0, 2).every((a) => a.textInput === undefined)).toBe(true);
  });
});

describe("permission purpose strings (Perm* boards)", () => {
  const config = JSON.parse(file("app.json")) as { expo: { ios: { infoPlist: Record<string, unknown> }; plugins: unknown[] } };
  const plugin = (name: string) =>
    (config.expo.plugins.find((p) => Array.isArray(p) && p[0] === name) as [string, Record<string, unknown>])[1];
  const camera = "Rift uses the camera to scan the pairing code on your computer’s screen, and to take a photo you send to the program.";

  it("camera, photos, local network and Face ID say what Rift does with them", () => {
    expect(plugin("expo-camera").cameraPermission).toBe(camera);
    expect(plugin("expo-image-picker").cameraPermission).toBe(camera);
    expect(plugin("expo-image-picker").photosPermission).toBe("Rift sends the photo or screenshot you pick to the program on your computer.");
    expect(config.expo.ios.infoPlist.NSLocalNetworkUsageDescription).toBe(
      "Rift connects to the Rift gateway on your computer over the local network to show your terminal sessions.",
    );
    expect(plugin("expo-local-authentication").faceIDPermission).toBe(
      "Rift uses Face ID to unlock the app and to confirm commands before they run on your computer.",
    );
  });
});

describe("Live Activity and Dynamic Island colours (LiveActivity*, Island* boards)", () => {
  const swift = file("targets/RiftLive/RiftLiveWidget.swift");

  it("draws in the app's own night colours (HigLockNew)", () => {
    for (const hex of ["0x1c1b18", "0xede8dc", "0xe3b566"]) expect(swift).toContain(`rgb(${hex})`);
    // the old identity's chrome colours are gone; the mark keeps the app icon's own
    for (const old of ["0xe8eaf0", "0xf2b33d"]) expect(swift).not.toContain(old);
    // Answer is 44 pt, amber; the smallest island has the number of questions
    expect(swift).toContain(".frame(height: 44)");
    expect(swift).toMatch(/minimal: \{[\s\S]*?if context\.state\.need > 0 \{\s*Text\("\\\(context\.state\.need\)"\)/);
    expect(swift).toContain('"Open Rift to see what waits now"');
  });
});
