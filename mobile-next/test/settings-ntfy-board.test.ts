import { describe, expect, it, vi } from "vitest";
import * as notify from "../src/notify";
import { stubColors, themeStub } from "./helpers/themeStub";
import { findAll, flat, load, react, render, textOf, uiDeps } from "./helpers/render";

// Settings › Notifications › Push alerts (the SettingsPush boards), run as the app's own page: its
// words, the server field, the rows, the notes in their order and the "Topic copied" toast. The page's state (draft, focus, server error, error, note, toast) is
// set per case, in the order the page asks for it.

const TOPIC = "rift-7f3a91c20bd4e856";
type State = { draft?: string | null; focused?: boolean; serverError?: string | null; error?: string | null; note?: string | null; toast?: boolean };

const ask = vi.fn(() => Promise.resolve(false));
const rotateNtfyTopic = vi.fn(() => Promise.resolve(true));
const setNtfyServer = vi.fn(() => Promise.resolve(true));

function draw(state: State = {}, opts: { on?: boolean; old?: string[] } = {}) {
  const order = [state.draft ?? null, state.focused ?? false, state.serverError ?? null, state.error ?? null, state.note ?? null, state.toast ?? false];
  let call = 0;
  const on = opts.on ?? true;
  const deps = uiDeps("ios", {
    react: { ...react, useState: () => [order[call++], vi.fn()] },
    "expo-clipboard": { setStringAsync: vi.fn() },
    "@/fleet": { ntfyUnsupported: () => (opts.old ?? []).map((name) => ({ record: { key: name, name } })) },
    "@/notify": notify,
    "@/haptics": { copied: () => {} },
    "@/runtime": {
      fleet: { setNtfy: vi.fn(), setNtfyServer, rotateNtfyTopic, state: { settings: { ntfyServer: notify.NTFY_SERVER } } },
      useApp: () => ({
        hosts: [],
        push: { state: "off" },
        settings: { ntfyServer: notify.NTFY_SERVER, ntfyEnabled: on, ntfyTopic: TOPIC, showCommandInNotification: false, notifyAiLimit: true },
      }),
    },
    "@/ui/ConfirmSheet": { useConfirm: () => ({ ask, sheet: null }) },
    "@/ui/format": { spokenLabel: (...p: unknown[]) => p.filter(Boolean).join(", ") },
    "@/ui/Icon": { Icon: "Icon" },
    "@/ui/settingsText": { TOAST_BOTTOM: 12 },
    "@/ui/Notice": { Note: "Note" },
    "@/ui/Button": { Button: "Button" },
    "@/ui/Rows": { NavRow: "NavRow", PageGroup: "PageGroup", RowCard: "RowCard", SettingsPage: "SettingsPage", SwitchRow: "SwitchRow" },
    "@/ui/SaveError": { SaveError: "SaveError" },
    "@/ui/useToast": { Toast: "Toast", TOAST_MS: 1600 },
    "@/ui/theme": themeStub,
  });
  deps["react-native"] = { ...(deps["react-native"] as object), AccessibilityInfo: { announceForAccessibility: vi.fn() } };
  const page = load("app/settings-ntfy.tsx", deps) as { default: () => unknown };
  return render({ type: page.default, props: { children: [] } });
}
const all = (tree: unknown, type: string) => findAll(tree, (n) => n.type === type);
const notes = (tree: unknown) => all(tree, "Note").map((n) => [n.props.tone ?? "dim", textOf(n)]);

describe("Push alerts", () => {
  it("on: the switch, then Server, Topic with Copy, Subscribe and New topic in red; who sees what under them", () => {
    const tree = draw({}, { old: ["devbox"] });
    expect(all(tree, "SettingsPage")[0]!.props.title).toBe("Push alerts");
    expect(all(tree, "SwitchRow")[0]!.props).toMatchObject({ label: "Alerts through ntfy", detail: "Free, with the ntfy app", value: true });
    expect(findAll(tree, (n) => n.props.accessibilityLabel === `Topic, keep it secret, ${TOPIC}`)).toHaveLength(1);
    expect(textOf(tree)).toContain(TOPIC);
    expect(all(tree, "Button").map((b) => [b.props.accessibilityLabel, b.props.variant])).toEqual([["Copy topic", "text"]]);
    expect(all(tree, "NavRow").map((n) => [n.props.label, !!n.props.destructive])).toEqual([
      ["Subscribe in ntfy", false],
      ["New topic", true],
    ]);
    expect(notes(tree)).toEqual([
      ["amber", "Update Rift on devbox to get alerts there through ntfy."],
      ["dim", "ntfy.sh sees the computer’s name, the exit status and a link to the tab. An AI limit’s alert names its account. Never output."],
    ]);
    expect(all(tree, "Toast")).toHaveLength(0);
  });

  it("New topic asks first in the app's own sheet, and makes one only on a yes", async () => {
    const press = all(draw(), "NavRow")[1]!.props.onPress as () => void;
    press();
    await new Promise((r) => setTimeout(r, 0));
    expect(ask).toHaveBeenCalledWith("Make a new topic?", expect.stringContaining("Alerts stop until the ntfy app subscribes to the new one."), "New topic");
    expect(rotateNtfyTopic).not.toHaveBeenCalled();
    ask.mockResolvedValueOnce(true);
    press();
    await new Promise((r) => setTimeout(r, 0));
    expect(rotateNtfyTopic).toHaveBeenCalledTimes(1);
  });

  it("the server: without its https://, edited in place in mono, underlined in the accent while focused", () => {
    const input = all(draw(), "TextInput")[0]!;
    expect(input.props.value).toBe("ntfy.sh");
    expect(flat(input.props.style)).toMatchObject({ textAlign: "right", fontFamily: themeStub.mono, color: stubColors.textMuted, borderBottomWidth: 1, borderBottomColor: "transparent" });
    expect(flat(all(draw({ focused: true }), "TextInput")[0]!.props.style).borderBottomColor).toBe(stubColors.accent);
  });

  it("an emptied server goes back to ntfy.sh; one not allowed is not saved", async () => {
    (all(draw({ draft: " " }), "TextInput")[0]!.props.onBlur as () => void)();
    await new Promise((r) => setTimeout(r, 0));
    expect(setNtfyServer).toHaveBeenCalledWith(notify.NTFY_SERVER);
    setNtfyServer.mockClear();
    (all(draw({ draft: "http://localhost" }), "TextInput")[0]!.props.onBlur as () => void)();
    await new Promise((r) => setTimeout(r, 0));
    expect(setNtfyServer).not.toHaveBeenCalled();
  });

  it("a server that is not allowed: the red line, and why under Server", () => {
    const bad = "Enter a public https address";
    const tree = draw({ draft: "http://localhost", serverError: bad });
    expect(flat(all(tree, "TextInput")[0]!.props.style).borderBottomColor).toBe(stubColors.error);
    const why = findAll(tree, (n) => n.props.accessibilityRole === "alert")[0]!;
    expect(textOf(why)).toBe(bad);
    expect(flat(why.props.style).color).toBe(stubColors.error);
    expect(notes(tree)).toEqual([["dim", "The server sees the computer’s name, the exit status and a link to the tab. An AI limit’s alert names its account. Never output."]]);
  });

  it("copied, then subscribe: the step under the rows and the Topic copied toast", () => {
    const tree = draw({ note: notify.ntfyManualSteps(notify.NTFY_SERVER), toast: true });
    expect(notes(tree)[0]).toEqual(["dim", "The topic is copied. In the ntfy app, tap +, paste it as the topic, then tap Subscribe."]);
    expect(all(tree, "Toast")[0]!.props.text).toBe("Topic copied");
  });

  it("off: the switch and why alone", () => {
    const tree = draw({}, { on: false });
    const groups = all(tree, "PageGroup");
    expect(groups).toHaveLength(1);
    expect(groups[0]!.props.footer).toBe("Notifications come from this app while it is open. Allow notifications to get them while it is closed too.");
    expect(all(tree, "Button")).toHaveLength(0);
    expect(all(tree, "NavRow")).toHaveLength(0);
  });
});
