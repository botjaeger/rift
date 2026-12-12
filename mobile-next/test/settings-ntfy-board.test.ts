import { describe, expect, it, vi } from "vitest";
import * as notify from "../src/notify";
import { stubColors, themeStub } from "./helpers/themeStub";
import { findAll, flat, load, react, render, textOf, uiDeps } from "./helpers/render";

// Settings › While the app is closed (the Ntfy, NtfyOff, NtfyCopied, NtfyBadServer boards), run as
// the app's own page: its words, the server field, the button row, the notes in their order and
// the "Topic copied" toast. The page's state (draft, focus, server error, error, note, toast) is
// set per case, in the order the page asks for it.

const TOPIC = "rift-7f3a91c20bd4e856";
type State = { draft?: string | null; focused?: boolean; serverError?: string | null; error?: string | null; note?: string | null; toast?: boolean };

function draw(state: State = {}, opts: { on?: boolean; old?: string[] } = {}) {
  const order = [state.draft ?? null, state.focused ?? false, state.serverError ?? null, state.error ?? null, state.note ?? null, state.toast ?? false];
  let call = 0;
  const on = opts.on ?? true;
  const deps = uiDeps("ios", {
    react: { ...react, useState: () => [order[call++], vi.fn()] },
    "expo-clipboard": { setStringAsync: vi.fn() },
    "@/fleet": { ntfyUnsupported: () => (opts.old ?? []).map((name) => ({ record: { key: name, name } })) },
    "@/notify": notify,
    "@/runtime": {
      fleet: { setNtfy: vi.fn(), setNtfyServer: vi.fn(), rotateNtfyTopic: vi.fn(), state: { settings: {} } },
      useApp: () => ({
        hosts: [],
        push: { state: "off" },
        settings: { ntfyServer: notify.NTFY_SERVER, ntfyEnabled: on, ntfyTopic: TOPIC, showCommandInNotification: false },
      }),
    },
    "@/ui/confirm": { confirmDestructive: vi.fn() },
    "@/ui/Notice": { Note: "Note" },
    "@/ui/Button": { Button: "Button" },
    "@/ui/Rows": { NavRow: "NavRow", PageGroup: "PageGroup", RowCard: "RowCard", SettingsPage: "SettingsPage", SwitchRow: "SwitchRow" },
    "@/ui/SaveError": { SaveError: "SaveError" },
    "@/ui/useToast": { Toast: "Toast" },
    "@/ui/theme": themeStub,
  });
  const page = load("app/settings-ntfy.tsx", deps) as { default: () => unknown };
  return render({ type: page.default, props: { children: [] } });
}
const all = (tree: unknown, type: string) => findAll(tree, (n) => n.type === type);
const notes = (tree: unknown) => all(tree, "Note").map((n) => [n.props.tone ?? "dim", textOf(n)]);

describe("While the app is closed (the Ntfy boards)", () => {
  it("on: the switch, the footer saying who sees what; Where alerts go as row cards; Copy a small neutral pill, New topic… red words (R4, R5)", () => {
    const tree = draw({}, { old: ["devbox"] });
    const groups = all(tree, "PageGroup");
    expect(groups.map((g) => g.props.title)).toEqual(["ntfy push", "Where alerts go"]);
    expect(groups[0]!.props.footer).toBe("ntfy.sh sees each alert’s computer name, exit status and a link to the pane. Never output.");
    expect(findAll(tree, (n) => n.props.accessibilityLabel === `Topic, keep it secret, ${TOPIC}`)).toHaveLength(1);
    expect(textOf(tree)).toContain(TOPIC);
    // no accent button on this page: nothing here is its one primary
    const buttons = all(tree, "Button");
    expect(buttons.map((b) => [b.props.accessibilityLabel ?? b.props.label, b.props.variant ?? "secondary", b.props.size])).toEqual([
      ["Copy topic", "secondary", "small"],
      ["New topic…", "destructive", undefined],
    ]);
    expect(all(tree, "NavRow").map((n) => n.props.label)).toEqual(["Subscribe in ntfy"]);
    expect(all(tree, "RowCard")).toHaveLength(4);
    // the amber caution, then the last note
    expect(notes(tree)).toEqual([["amber", "Update Rift on devbox to get alerts there through ntfy."]]);
    expect(textOf(tree)).toContain("A new topic stops alerts until the ntfy app subscribes to it.");
    expect(all(tree, "Toast")).toHaveLength(0);
  });

  it("the server: edited in place at the row's right in mono (R9), underlined in the accent while focused", () => {
    const input = all(draw(), "TextInput")[0]!;
    expect(input.props.value).toBe(notify.NTFY_SERVER);
    expect(flat(input.props.style)).toMatchObject({ textAlign: "right", fontFamily: themeStub.mono, color: stubColors.textMuted, borderBottomWidth: 1, borderBottomColor: "transparent" });
    expect(flat(all(draw({ focused: true }), "TextInput")[0]!.props.style).borderBottomColor).toBe(stubColors.accent);
  });

  it("a server that is not allowed: the red line and the error in the caution's place (NtfyBadServer)", () => {
    const bad = "Enter an https server address, like ntfy.example.com. localhost and loopback addresses are not allowed.";
    const tree = draw({ draft: "http://localhost", serverError: bad }, { old: ["devbox"] });
    expect(flat(all(tree, "TextInput")[0]!.props.style).borderBottomColor).toBe(stubColors.error);
    expect(notes(tree)).toEqual([["red", bad]]);
  });

  it("copied, then subscribe: the step under the buttons and the Topic copied toast (NtfyCopied)", () => {
    const step = notify.ntfyManualSteps(notify.NTFY_SERVER);
    const tree = draw({ note: step, toast: true }, { old: ["devbox"] });
    expect(notes(tree)).toEqual([
      ["dim", "The topic is copied. In the ntfy app, tap +, paste it as the topic, then tap Subscribe."],
      ["amber", "Update Rift on devbox to get alerts there through ntfy."],
    ]);
    const toast = all(tree, "Toast")[0]!;
    expect(toast.props.text).toBe("Topic copied");
  });

  it("off: the switch and why alone (NtfyOff)", () => {
    const tree = draw({}, { on: false });
    const groups = all(tree, "PageGroup");
    expect(groups.map((g) => g.props.title)).toEqual(["ntfy push"]);
    expect(groups[0]!.props.footer).toBe("Notifications come from this app while it is open. Allow notifications to get them while it is closed too.");
    expect(all(tree, "Button")).toHaveLength(0);
  });
});
