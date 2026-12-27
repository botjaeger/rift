import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { handoffAt, SPLASH, splashDuration, splashFrame, splashReady, splashSteps, splashWait, waitingFor, type SplashApp } from "../src/splash";

describe("splash timeline", () => {
  it("blinks once at the empty prompt, then types rift with the cursor lit", () => {
    expect(splashFrame(0)).toEqual({ typed: 0, cursor: true });
    expect(splashFrame(199)).toEqual({ typed: 0, cursor: true });
    expect(splashFrame(200)).toEqual({ typed: 0, cursor: false });
    expect(splashFrame(399)).toEqual({ typed: 0, cursor: false });
    expect(splashFrame(400)).toEqual({ typed: 1, cursor: true });
    expect(splashFrame(469)).toEqual({ typed: 1, cursor: true });
    expect(splashFrame(470)).toEqual({ typed: 2, cursor: true });
    expect(splashFrame(540)).toEqual({ typed: 3, cursor: true });
    expect(splashFrame(610)).toEqual({ typed: 4, cursor: true });
    expect(SPLASH.word.slice(0, splashFrame(10_000).typed)).toBe("rift");
  });

  it("changes only at its steps, which run in order", () => {
    const steps = splashSteps();
    expect(steps).toEqual([...steps].sort((a, b) => a - b));
    for (let t = 1; t < handoffAt(0)!; t++) {
      if (!steps.includes(t)) expect(splashFrame(t)).toEqual(splashFrame(t - 1));
    }
  });

  it("types rift by 0.65 s, then glides into Home from 0.65 to 0.90 s", () => {
    expect(Math.max(...SPLASH.typeAt)).toBeLessThan(650);
    expect(handoffAt(0)).toBe(650);
    expect(splashDuration()).toBe(900);
  });

  it("hands over only when the app is ready, never before the prompt is finished", () => {
    expect(handoffAt(null)).toBeNull();
    expect(handoffAt(120)).toBe(650);
    expect(handoffAt(2400)).toBe(2400);
    expect(splashDuration(false, 2400)).toBe(2650);
  });

  it("shows the finished prompt at once with reduced motion, then crossfades", () => {
    expect(splashFrame(0, true)).toEqual({ typed: SPLASH.word.length, cursor: true });
    expect(splashSteps(true)).toEqual([]);
    expect(splashDuration(true)).toBeLessThan(splashDuration());
  });

  it("says Connecting past 0.9 s, Couldn't reach 5 s after the launch or after Try again", () => {
    expect(splashWait(899)).toBe("none");
    expect(splashWait(900)).toBe("connecting");
    expect(splashWait(4999)).toBe("connecting");
    expect(splashWait(5000)).toBe("failed");
    // Try again at 6 s: connecting again until 11 s
    expect(splashWait(6000, 6000)).toBe("connecting");
    expect(splashWait(10_999, 6000)).toBe("connecting");
    expect(splashWait(11_000, 6000)).toBe("failed");
  });
});

describe("whom the splash waits for", () => {
  const host = (key: string, status: SplashApp["hosts"][number]["status"], topology = false, refused = false, known = false) => ({ key, name: `Mac ${key}`, status, topology, refused, known });
  const app = (over: Partial<SplashApp>): SplashApp => ({ ready: true, loadError: null, locked: false, lastView: null, hosts: [], ...over });

  it("the computer a cold start opens, else the first, until it is connected with its tabs", () => {
    const hosts = [host("A", "connecting"), host("B", "connecting")];
    expect(waitingFor(app({ hosts }))).toEqual({ key: "A", name: "Mac A" });
    expect(waitingFor(app({ hosts, lastView: { host: "B", pane: 3 } }))).toEqual({ key: "B", name: "Mac B" });
    expect(waitingFor(app({ hosts: [host("A", "open", false)] }))).toEqual({ key: "A", name: "Mac A" });
    expect(waitingFor(app({ hosts: [host("A", "open", true)] }))).toBeNull();
  });

  it("nothing to wait for: no computer, locked, unreadable pairings, a refusal", () => {
    expect(waitingFor(app({}))).toBeNull();
    expect(waitingFor(app({ locked: true, hosts: [host("A", "connecting")] }))).toBeNull();
    expect(waitingFor(app({ loadError: "keychain", hosts: [host("A", "connecting")] }))).toBeNull();
    expect(waitingFor(app({ hosts: [host("A", "failed", false, true)] }))).toBeNull();
  });

  it("its last tabs are known: nothing to wait for, connected or not; the lock and the read still come first", () => {
    expect(waitingFor(app({ hosts: [host("A", "connecting", false, false, true)] }))).toBeNull();
    expect(waitingFor(app({ hosts: [host("A", "closed", false, false, true)] }))).toBeNull();
    // the prompt is typed and gone in under a second, whatever the computer does
    expect(splashReady(waitingFor(app({ hosts: [host("A", "closed", false, false, true)] })), 0, 0, false)).toBe(true);
    expect(splashDuration(false, 0)).toBeLessThan(1000);
    expect(waitingFor(app({ ready: false, hosts: [host("A", "closed", false, false, true)] }))).toEqual({ key: null, name: null });
  });

  it("the pairings still being read: waits, with no name yet", () => {
    expect(waitingFor(app({ ready: false }))).toEqual({ key: null, name: null });
  });
});

// the dead end (the Stitch "reconnect failed" render): Try again was the only way on while the
// computer stayed away. Continue offline, neutral under the primary (R3/R4), hands over to Home.
describe("Continue Offline", () => {
  it("hands over at once once chosen, whatever the wait says", () => {
    const at = 1_000;
    const mbp = { name: "MacBook Pro" };
    expect(splashReady(mbp, at, 0, false)).toBe(false);
    expect(splashReady(mbp, at, 0, true)).toBe(true);
    // waiting on no one, or on a computer with no name that failed: ready without it
    expect(splashReady(null, at, 0, false)).toBe(true);
  });

  it("sits under Try again, full width and neutral; it closes what a cold start reopened and lands on Home", () => {
    const src = readFileSync(new URL("../src/ui/Splash.tsx", import.meta.url), "utf8");
    const foot = src.slice(src.indexOf('<Button label="Try Again"'), src.indexOf("</View>", src.indexOf('<Button label="Try Again"')));
    expect(foot).toContain('<Button label="Try Again" variant="primary"');
    expect(foot).toMatch(/<Button label="Continue Offline" (?![^>]*variant)[^>]*onPress=\{goOffline\} \/>/);
    expect(foot.indexOf("Try Again")).toBeLessThan(foot.indexOf("Continue Offline"));
    expect(src).toMatch(/const goOffline = \(\) => \{\s*if \(router\.canDismiss\(\)\) router\.dismissAll\(\);[\s\S]*?setOffline\(true\);/);
    expect(src).toContain("const ready = splashReady(waiting, now, since, offline);");
  });
});
