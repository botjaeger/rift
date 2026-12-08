import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { redirectSystemPath } from "../src/app/+native-intent";

// The class "module-level resource re-created by Fast Refresh", the launch link's shape: a
// development Fast Refresh builds expo-router's store anew, which reads the launch URL again and
// hands it to redirectSystemPath as `initial` a second time. The pairing link the app was opened
// with then showed "Pair with …?" again over the screen in use (sweep C, sim A). A launch link is
// opened once per app run; a link that comes while the app runs (a second scan) always opens.

const pair = (s: string) => `rift-remote://pair?a=10.0.0.5:7878&k=K&s=${s}&n=mac&p=operate`;

describe("the launch pairing link is opened once per app run", () => {
  it("handed again as the initial URL: the root, not the pairing screen", () => {
    const link = pair("launch-once");
    expect(redirectSystemPath({ path: link, initial: true })).toBe(`/pair?link=${encodeURIComponent(link)}`);
    expect(redirectSystemPath({ path: link, initial: true })).toBe("/");
  });
  it("a link that comes while the app runs opens each time (a second scan of the same code)", () => {
    const link = pair("while-running");
    expect(redirectSystemPath({ path: link, initial: false })).toBe(`/pair?link=${encodeURIComponent(link)}`);
    expect(redirectSystemPath({ path: link, initial: false })).toBe(`/pair?link=${encodeURIComponent(link)}`);
    // and a launch with it afterwards is still its first launch
    expect(redirectSystemPath({ path: link, initial: true })).toBe(`/pair?link=${encodeURIComponent(link)}`);
  });
  it("the handled set outlives a Fast Refresh of the file (kept on the JS global, not in the module)", () => {
    const src = readFileSync(new URL("../src/app/+native-intent.tsx", import.meta.url), "utf8");
    expect(src).toMatch(/globalThis as \{ __riftLaunchLinks\?: Set<string> \}\)\.__riftLaunchLinks \?\?= new Set/);
  });
});

// Second shape, found on sim A: on iOS the router starts from expo-linking's `getLinkingURL()`,
// which is the LAST link the app was opened with (launch or not) for the process's life. A
// development reload (and an over-the-air update's restart) opened it again: What's new came back
// after a reload, opened once by rift://changelog minutes before. Every handled link is forgotten.
describe("a handled link is not opened again by the next JS start", () => {
  it("every link, initial or not, pairing or page, is forgotten once handled", () => {
    let forgot = 0;
    const forget = () => void forgot++;
    redirectSystemPath({ path: "rift://changelog", initial: false }, undefined, forget);
    redirectSystemPath({ path: "rift://changelog", initial: true }, undefined, forget);
    redirectSystemPath({ path: pair("forgotten"), initial: true }, undefined, forget);
    expect(forgot).toBe(3);
  });
  it("forgetting clears expo-linking's kept URL", () => {
    const src = readFileSync(new URL("../src/app/+native-intent.tsx", import.meta.url), "utf8");
    expect(src).toMatch(/import\("expo-linking"\)\)?\.then\(\(l\) => l\.clearInitialURL\(\)\)/);
    expect(src).toMatch(/: string \| null \{\n {2}forget\(\);/);
  });
});
