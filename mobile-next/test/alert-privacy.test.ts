// The lock screen shows an alert to everyone: with "Show the command" off, no builder of an alert or of
// the Live Activity may let a command, a question, an answer or an account through. A new builder
// belongs in this table (rift-remote's push.rs has the same test for the computer's side).
import { readdirSync, readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import type { HostView } from "../src/fleet";
import { liveState } from "../src/live";
import { askCategory, ntfyFooter, pushFooter } from "../src/notify";
import { askText, doneText, limitText } from "../src/notifyText";
import type { Waiting } from "../src/protocol/types";
import { alertTabTitle } from "../src/topology";
import { sampleAlerts } from "../src/trySamples";
import { notifyExample } from "../src/ui/settingsText";

const waiting = (kind: Waiting["kind"]): Waiting => ({ kind, prompt: "Run SECRET?", choices: ["Yes, always for SECRET", "No"], selected: 0, numbered: true, context: ["SECRET"] });
const bareTab = { index: 0, title: "SECRET", active: true, panes: [{ id: 2, active: true, cwd: null, job: null, last_command: "SECRET", last_exit: null, waiting: waiting("choice") }] };
const hosts = [{ record: { key: "A", name: "mac" }, conn: { status: "open" }, windows: [{ pid: 1, tabs: [bareTab] }] }] as unknown as HostView[];

const builders: Record<string, (show: boolean) => unknown> = {
  "a finished command": (show) => [0, 1, null].map((exit) => doneText({ host: "mac", tab: "api", command: "SECRET", exit, durationMs: 1000, lastLine: "SECRET", showCommand: show })),
  "a question": (show) => (["choice", "password", "input"] as const).map((kind) => askText({ program: "SECRET", kind, host: "mac", tab: "api", pane: 2, prompt: "SECRET", showCommand: show })),
  "a question's buttons": (show) => askCategory(waiting("choice"), show),
  "an AI limit": (show) => ["SECRET@example.com · resets at 11:20", "SECRET", "SECRET · resets Dec 29, 09:41"].map((t) => limitText(t, show)),
  "the tab's name when it is the program's title": (show) => alertTabTitle(bareTab as never, show),
  "the tab's name in a split, when the focused pane has no folder": (show) =>
    alertTabTitle({ ...bareTab, panes: [bareTab.panes[0]!, { ...bareTab.panes[0]!, id: 3, active: false, cwd: "/code/api" }] } as never, show),
  "the Live Activity, a question": (show) => liveState([], hosts, () => 1, show),
  "the Live Activity, a command": (show) => liveState([{ host: "A", pane: 9, command: "SECRET", at: 1 }, { host: "A", pane: 2, command: "SECRET", at: 2 }], [{ ...hosts[0]!, windows: [{ pid: 1, tabs: [{ ...bareTab, panes: [{ ...bareTab.panes[0]!, waiting: undefined }] }] }] } as unknown as HostView], () => null, show),
};

describe("Show the command", () => {
  for (const [name, build] of Object.entries(builders)) {
    it(`${name}: private when off, said when on`, () => {
      expect(JSON.stringify(build(false)) ?? "").not.toContain("SECRET");
      expect(JSON.stringify(build(true))).toContain("SECRET");
    });
  }

  it("the samples and the example follow the switch too", () => {
    const off = JSON.stringify([sampleAlerts("mac", false).map((a) => [a.parts, a.category]), notifyExample("mac", false)]);
    expect(off).not.toMatch(/npm|sudo|Password:|run|Compiled|coupon|user@/i);
    expect(JSON.stringify(sampleAlerts("mac", true).map((a) => a.parts))).toMatch(/npm/);
  });

  it("says who sees the account only when the alert names it", () => {
    expect(ntfyFooter("https://ntfy.sh", false, true)).not.toContain("account");
    expect(ntfyFooter("https://ntfy.sh", true, true)).toContain("account");
    expect(pushFooter({ state: "on" }, false, false)).not.toContain("account");
  });

  it("no source file words an alert beside these builders", () => {
    const src = new URL("../src/", import.meta.url);
    const files = (readdirSync(src, { recursive: true }) as string[]).filter((f) => /\.tsx?$/.test(f));
    const uses = (re: RegExp) => files.filter((f) => re.test(readFileSync(new URL(f, src), "utf8"))).sort();
    expect(uses(/\baskText\(/)).toEqual(["fleet.ts", "notifyText.ts", "trySamples.ts"]);
    expect(uses(/\bdoneText\(/)).toEqual(["fleet.ts", "notifyText.ts", "trySamples.ts", "ui/settingsText.ts"]);
    expect(uses(/\bnotify\(\{|scheduleNotificationAsync\(/)).toEqual(["fleet.ts", "runtime.ts"]);
  });
});
