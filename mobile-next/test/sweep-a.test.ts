import { describe, expect, it, vi } from "vitest";
import { redirectSystemPath } from "../src/app/+native-intent";
import { limitsOfLink, openOnTop, paneOfLink } from "../src/ui/openOnTop";

// Sweep A (phone UX redesign): a page opened from outside over a sheet, the empty search under a
// filter, the New sheet's foot in Split mode.

const fakeRouter = (sheets: boolean) => {
  const calls: string[] = [];
  return {
    calls,
    canDismiss: () => sheets,
    dismissAll: () => void calls.push("dismissAll"),
    push: (h: { pathname: string; params: Record<string, string> }) => void calls.push(`push ${h.pathname} ${JSON.stringify(h.params)}`),
  };
};

describe("a page opened from outside the app closes the sheets first (D8)", () => {
  it("over a sheet: dismiss all, then push; with none: push", () => {
    const over = fakeRouter(true);
    openOnTop(over, { pathname: "/host/[key]/pane/[id]", params: { key: "mbp", id: "7" } });
    expect(over.calls).toEqual(["dismissAll", 'push /host/[key]/pane/[id] {"key":"mbp","id":"7"}']);
    const bare = fakeRouter(false);
    openOnTop(bare, { pathname: "/answer", params: { key: "mbp", pane: "7" } });
    expect(bare.calls).toEqual(['push /answer {"key":"mbp","pane":"7"}']);
  });
  it("reads a pane's link, with or without its scheme", () => {
    expect(paneOfLink("rift://host/mbp/pane/7")).toEqual({ key: "mbp", id: "7" });
    expect(paneOfLink("/host/a%20b/pane/12?x=1")).toEqual({ key: "a b", id: "12" });
    expect(paneOfLink("/host/mbp")).toBeNull();
    expect(paneOfLink("rift-remote://pair?x")).toBeNull();
  });
  it("a warm pane link is taken over (null) and opened on top; a cold one is routed as it is", async () => {
    vi.useFakeTimers();
    const r = fakeRouter(true);
    expect(redirectSystemPath({ path: "rift://host/mbp/pane/7", initial: false }, async () => r)).toBeNull();
    await vi.runAllTimersAsync();
    expect(r.calls).toEqual(["dismissAll", 'push /host/[key]/pane/[id] {"key":"mbp","id":"7"}']);
    vi.useRealTimers();
    expect(redirectSystemPath({ path: "/host/mbp/pane/7", initial: true })).toBe("/host/mbp/pane/7");
    expect(redirectSystemPath({ path: "/settings", initial: false })).toBe("/settings");
  });
  it("an AI limits link (an ntfy alert's) opens the sheet on top; a cold one is routed as it is", async () => {
    expect(limitsOfLink("rift://ai-limits?key=a%2Fb")).toBe("a/b");
    expect(limitsOfLink("/ai-limits?x=1&key=mbp#top")).toBe("mbp");
    expect(limitsOfLink("rift://ai-limits")).toBeNull();
    expect(limitsOfLink("rift://host/mbp/pane/7?key=x")).toBeNull();
    vi.useFakeTimers();
    const r = fakeRouter(true);
    expect(redirectSystemPath({ path: "rift://ai-limits?key=mbp", initial: false }, async () => r)).toBeNull();
    await vi.runAllTimersAsync();
    expect(r.calls).toEqual(["dismissAll", 'push /ai-limits {"key":"mbp"}']);
    vi.useRealTimers();
    expect(redirectSystemPath({ path: "rift://ai-limits?key=mbp", initial: true })).toBe("rift://ai-limits?key=mbp");
  });
  it("alert taps open on top too", async () => {
    const { readFileSync } = await import("node:fs");
    const layout = readFileSync(new URL("../src/app/_layout.tsx", import.meta.url), "utf8");
    expect(layout).toContain('openOnTop(router, { pathname: "/host/[key]/pane/[id]"');
    expect(layout).toContain('openOnTop(router, { pathname: "/answer"');
    expect(layout).toContain('openOnTop(router, { pathname: "/ai-limits"');
    expect(layout).not.toMatch(/router\.push\(\{ pathname: "\/(answer|host)/);
  });
});

describe("a computer's dot (D10): grey while it cannot be reached, red only for a refusal", () => {
  it("by status and failure", async () => {
    const { hostDot } = await import("../src/ui/hostDot");
    const h = (conn: object) => ({ conn: { status: "closed", failure: null, retryAt: null, retryInMs: null, updating: false, ...conn } }) as never;
    expect(hostDot(h({ status: "open" }))).toBe("success");
    expect(hostDot(h({ status: "connecting" }))).toBe("accent");
    // a closed link with a retry booked is still trying (PaneReconnecting): the accent
    expect(hostDot(h({ status: "closed", retryAt: 5 }))).toBe("accent");
    expect(hostDot(h({ status: "closed", retryInMs: 4000 }))).toBe("accent");
    expect(hostDot(h({ status: "closed" }))).toBe("textDim");
    expect(hostDot(h({ status: "failed", failure: "gave_up" }))).toBe("textDim");
    expect(hostDot(h({ status: "failed", failure: "unreachable" }))).toBe("textDim");
    expect(hostDot(h({ status: "failed", failure: "auth" }))).toBe("error");
    expect(hostDot(h({ status: "failed", failure: "key_mismatch" }))).toBe("error");
  });
});
