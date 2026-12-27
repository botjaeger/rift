import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { tapTarget } from "../src/notify";
import { isSampleAlert, SAMPLE_HOST, sampleAlerts, sampleHost, sampleMessages } from "../src/trySamples";

const byId = (host: string, show: boolean) => Object.fromEntries(sampleAlerts(host, show).map((a) => [a.id, a]));

describe("Try it samples", () => {
  it("words the finished and failed alerts as the real ones", () => {
    const a = byId("MacBook Pro", true);
    expect(a.finished!.parts).toEqual({ title: "✓ 0 · npm run build", subtitle: "Finished in 2m 5s · MacBook Pro · api", body: "Compiled successfully in 41.2s" });
    expect(a.failed!.parts).toEqual({ title: "✕ 1 · npm test", subtitle: "Failed after 8.4s · MacBook Pro · api", body: "1 failing: checkout › applies the coupon" });
    expect(a.finished!.urgent).toBe(false);
  });

  it("hides the command and the last line with Show the command off", () => {
    const a = byId("MacBook Pro", false);
    expect(a.failed!.parts.title).toBe("Command Failed");
    expect(a.failed!.parts.body).toBe("Exit code 1 after 8.4s");
    expect(a.asking!.parts).toEqual({ title: "Claude Code is asking", subtitle: "project2 · MacBook Pro" });
    expect(a.asking!.category).toBeNull();
  });

  it("gives the agent's question its own buttons and a typed reply", () => {
    const ask = byId("MacBook Pro", true).asking!;
    expect(ask.parts).toEqual({ title: "Claude Code is asking", subtitle: "MacBook Pro · project2 · pane 2", body: "Do you want to run npm test?" });
    expect(ask.urgent).toBe(true);
    const acts = ask.category!.actions;
    expect(acts.map((x) => x.identifier)).toEqual(["choice-0", "choice-1", "choice-2"]);
    expect(acts[0]!.textInput).toBeUndefined();
    expect(acts[2]!.textInput?.submitButtonTitle).toBe("Send");
  });

  it("words password and input prompts", () => {
    const a = byId("MacBook Pro", true);
    expect(a.password!.parts.title).toBe("sudo needs a password");
    expect(a.input!.parts.title).toBe("npm needs your input");
  });

  it("answers nothing when a sample's button is pressed", () => {
    for (const a of sampleAlerts("MacBook Pro", true)) {
      expect(isSampleAlert(a.data)).toBe(true);
      const r = { actionIdentifier: "choice-0", userText: "do x", notification: { request: { identifier: a.id, content: { data: a.data } } } };
      expect(tapTarget(r, new Set())).toBeNull();
    }
    // negative control: a real alert's data does open and answer
    const real = { actionIdentifier: "choice-0", notification: { request: { identifier: "r", content: { data: { host: "h", pane: 2, ask: "q" } } } } };
    expect(tapTarget(real, new Set())).toEqual({ host: "h", pane: 2, ask: "q", choice: 0 });
    expect(isSampleAlert({ host: "h", pane: 2 })).toBe(false);
  });

  it("gives each sample one identifier, so repeat taps replace and never stack", () => {
    const ids = sampleAlerts("MacBook Pro", true).map((a) => a.identifier);
    expect(new Set(ids).size).toBe(ids.length);
    expect(sampleAlerts("studio", false).map((a) => a.identifier)).toEqual(ids);
    for (const id of ids) expect(id).toMatch(/^try-/);
    // the post passes it on, and scheduleAlert hands it to the system
    const rt = readFileSync(new URL("../src/runtime.ts", import.meta.url), "utf8");
    const post = rt.slice(rt.indexOf("export async function postSampleAlert"));
    expect(post.slice(0, post.indexOf("\n}\n"))).toMatch(/scheduleAlert\(\{[^}]*identifier: s\.identifier/);
    expect(rt).toMatch(/scheduleNotificationAsync\(\{\s*\.\.\.\(a\.identifier \? \{ identifier: a\.identifier \}/);
  });

  it("words the in-app messages", () => {
    const m = sampleMessages("MacBook Pro", Date.parse("2026-12-18T09:41:00"));
    expect(m.sendFailed).toBe("No answer from MacBook Pro.");
    expect(m.offline.title).toBe("MacBook Pro is offline");
    expect(m.offline.text).toMatch(/^Last seen 2 min ago\. /);
    expect(m.reconnecting.title).toBe("Reconnecting to MacBook Pro");
    expect(m.reconnecting.suffix).toBe("try 3 of 5");
    expect(m.reconnecting.action).toBe("Try Again");
  });

  it("names the first computer, else a stand-in", () => {
    expect(sampleHost(null)).toBe(SAMPLE_HOST);
    expect(sampleHost("  ")).toBe(SAMPLE_HOST);
    expect(sampleHost("studio")).toBe("studio");
    expect(byId(sampleHost(undefined), true).finished!.parts.subtitle).toContain("your computer");
    expect(sampleMessages(SAMPLE_HOST, 0).offline.title).toBe("Your computer is offline");
  });
});
