import { readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";

vi.mock("expo", () => ({ requireOptionalNativeModule: () => null }));
import { watchLinkTaps } from "../modules/rift-keys/src/linkTaps";
import { load } from "./helpers/render";

// A link tapped in a pane's output (the LocalPageAlert board): iOS opened every detected link
// itself, in Safari, so a `localhost` page opened on the phone's own localhost and never through
// the tunnel, and a computer out of reach gave a blank page instead of the alert.

const src = (f: string) => readFileSync(new URL(`../${f}`, import.meta.url), "utf8");

describe("a link tapped in the output", () => {
  it("the subscription: each tapped URL to the handler, nothing without the native event (Android, the web)", () => {
    const listeners: Record<string, (e: { url: string }) => void> = {};
    let removed = 0;
    const mod = { addListener: (event: string, l: (e: { url: string }) => void) => ((listeners[event] = l), { remove: () => void removed++ }) };
    const got: string[] = [];
    const stop = watchLinkTaps((url) => got.push(url), mod as never);
    listeners.onLinkTap?.({ url: "http://localhost:5173/" });
    expect(got).toEqual(["http://localhost:5173/"]);
    stop();
    expect(removed).toBe(1);
    expect(() => watchLinkTaps(() => {}, null)()).not.toThrow();
    expect(() => watchLinkTaps(() => {}, {})()).not.toThrow();
  });
  it("the app opens them through its link handler (the tunnel for the computer's own pages)", () => {
    expect(src("src/app/_layout.tsx")).toContain("setLinkHandler(openLinkThroughTunnel);");
    expect(src("src/app/_layout.tsx")).toMatch(/^const stopLinkTaps = watchLinkTaps\(openLink\);$/m);
    expect(src("src/app/_layout.tsx")).toContain("hot?.dispose(stopLinkTaps)");
  });
  it("iOS: the text view delegate's primary action for a web link goes to JS while it listens", () => {
    const swift = src("modules/rift-keys/ios/RiftKeysModule.swift");
    expect(swift).toContain('Events("onHardwareKeyboard", "onPaneShortcut", "onLinkTap", "onAppAction")');
    expect(swift).toContain('NSClassFromString("RCTBackedTextViewDelegateAdapter")');
    expect(swift).toContain('NSSelectorFromString("textView:primaryActionForTextItem:defaultAction:")');
    expect(swift).toContain('RiftKeysModule.linkTaps?.sendEvent("onLinkTap", ["url": url.absoluteString])');
  });
});

describe("opening the computer's page out of reach (LocalPageAlert)", () => {
  function open(target: object | null) {
    const alert = vi.fn();
    const openLocal = vi.fn(() => Promise.resolve());
    const mod = load("tunnel/open.ts", {
      "react-native": { Alert: { alert }, Linking: { openURL: vi.fn() } },
      "../fleet": { canTunnel: () => true },
      "../runtime": { fleet: { paneHost: "k", host: () => ({}), tunnelTarget: () => target } },
      "./index": { NOT_CONNECTED: "Not connected to the computer", openLocal, tunnelAvailable: true },
      "./url": { localUrl: () => ({ port: 5173, path: "/" }) },
    }) as { openPort: (host: string, port: number, path?: string) => Promise<void> };
    return { alert, openLocal, openPort: mod.openPort };
  }
  it("says so in the alert alone: no browser opens over it", async () => {
    const s = open(null);
    await s.openPort("k", 5173, "/");
    expect(s.alert).toHaveBeenCalledWith("Couldn't open the page", "Not connected to the computer");
    expect(s.openLocal).not.toHaveBeenCalled();
  });
  it("connected: the browser opens through the tunnel, no alert", async () => {
    const s = open({ path: {} });
    await s.openPort("k", 5173, "/");
    expect(s.openLocal).toHaveBeenCalledTimes(1);
    expect(s.alert).not.toHaveBeenCalled();
  });
});
