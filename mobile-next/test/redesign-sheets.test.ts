import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const src = (path: string) => readFileSync(new URL(`../${path}`, import.meta.url), "utf8");

// The wiring of the New tab, New pane and Attach sheets and the 44 pt key row, read from the
// screens' own source (rendering and navigation are device checks, rows 5.1 to 5.8).
describe("the redesign's sheets are wired", () => {
  const layout = src("src/app/_layout.tsx");
  it("registers each as a form sheet, as the other sheets are", () => {
    for (const name of ["new", "new-tab", "new-pane", "attach"]) {
      const at = layout.indexOf(`name="${name}"`);
      expect(at, name).toBeGreaterThan(0);
      expect(layout.slice(at, at + 400), name).toContain('presentation: "formSheet"');
    }
  });
  it("All tabs' + New tab opens the New sheet (over a pane it takes the pane's place; from the root it opens over it)", () => {
    const sheet = src("src/ui/AllTabs.tsx");
    expect(sheet).toContain('router.push({ pathname: "/new", params: { key: host, from: current && sheet ? "sheet" : "home" } })');
    expect(sheet).not.toContain("openNewTab");
  });
  it("view-only devices get no New tab control", () => {
    expect(src("src/ui/AllTabs.tsx")).toContain("!viewOnly && canNewTab(host)");
  });
  it("there is no split direction to choose", () => {
    for (const f of ["src/app/new-pane.tsx", "src/ui/NewSheet.tsx", "src/ui/useLaunch.ts"]) expect(src(f), f).not.toMatch(/"(horizontal|vertical)"/i);
  });
  it("a program is typed through run, which Ask before running and Face ID govern", () => {
    const hook = src("src/ui/useLaunch.ts");
    expect(hook).toContain("launchAsks(start.commands, s.settings).auth");
    expect(hook).toContain("fleet.run(hostKey, target, command");
    expect(src("src/launch.ts")).toContain("confirm: settings.askBeforeRun");
  });
  it("Rift closed goes through start (Face ID) with a shell only", () => {
    expect(src("src/ui/NewSheet.tsx")).toContain("<StartTab host={host} onOpened={launch.finish} />");
    expect(src("src/ui/newTab.ts")).toContain("fleet.startShell(key)");
  });
});

describe("the message box and the Attach sheet", () => {
  const composer = src("src/ui/Composer.tsx");
  it("+ opens Attach; the Paste and Photo icons are gone from the field", () => {
    expect(composer).toContain('accessibilityLabel="Attach"');
    expect(composer).toContain('pathname: "/attach"');
    expect(composer).not.toContain("Attach a photo");
    expect(composer).not.toContain("SystemPasteButton");
    expect(composer).not.toContain("ImagePicker");
  });
  it("Paste is an ordinary row that reads the clipboard, never iOS's paste control", () => {
    // UIPasteControl got no paste on a phone inside this sheet, which iOS draws scaled (2026-12-05)
    const attach = src("src/app/attach.tsx");
    expect(attach).toContain('<Row icon="paste" title="Paste" line={PASTE_LINE} disabled={busy} onPress={() => void paste()} />');
    expect(attach).toContain("await readClipboard(Clipboard, clipboardFiles, rules)");
    // at a prompt the AttachAtPrompt board draws the row at .45 (still tappable: text goes in the command line)
    expect(attach).toContain("<View style={!inProgram && styles.atPrompt}>");
    expect(attach).toContain("atPrompt: { opacity: 0.45 },");
    expect(attach).not.toContain("SystemPasteButton");
    expect(() => src("modules/rift-keys/ios/RiftPasteButton.swift")).toThrow();
    expect(src("modules/rift-keys/expo-module.config.json")).not.toContain("RiftPaste");
  });
  it("Attach has the four routes and returns through the pane's own store, never a draft write", () => {
    const attach = src("src/app/attach.tsx");
    for (const t of ["Paste", "Photo library", "Take a photo", "File"]) expect(attach).toContain(`"${t}"`);
    expect(attach).toContain('const PASTE_LINE = "Text, an image or a file from the clipboard";');
    expect(attach).toContain("pending.add(box, a.item)");
    expect(attach).toContain("pending.giveText(box, a.text)");
    expect(attach).not.toContain("setDraft");
    expect(attach).not.toContain("clearDraft");
  });
  it("the camera's usage text is in the app config and says what it is for", () => {
    const config = JSON.parse(src("app.json")) as { expo: { plugins: unknown[] } };
    const plugin = (name: string) => (config.expo.plugins.find((p) => Array.isArray(p) && p[0] === name) as [string, Record<string, unknown>])[1];
    expect(plugin("expo-camera").cameraPermission).toMatch(/take a photo/);
    // the image picker must not block the camera permission the scanner needs
    expect(plugin("expo-image-picker").cameraPermission).toBe(plugin("expo-camera").cameraPermission);
  });
});

describe("the key row", () => {
  const row = src("src/ui/ControlRow.tsx");
  const keys = src("src/controlKeys.ts");
  it("draws the UxKeys board's one 42 pt line, 5 pt gaps, 9 pt corners; the nub round (21 pt corners)", () => {
    expect(row).toContain("export const KEY_H = 42;");
    expect(row).toContain("const GAP = 5;");
    expect(row).toContain("row: { flexDirection: \"row\", gap: GAP, height: KEY_H },");
    expect(row).toMatch(/key: \{\s*borderRadius: 9,/);
    expect(src("src/ui/ArrowNub.tsx")).toMatch(/nub: \{\s*height: 42,\s*borderRadius: 21,/);
  });
  it("draws every symbol from the one icon set, keys and words in mono bold, colour only for a state", () => {
    // ⌃ ⌥ ⇧ are icons now, not font glyphs; ⇧Tab leads with the shift icon
    expect(keys).toMatch(/id: "ctrl",[^\n]*icon: "control"/);
    expect(keys).toMatch(/id: "alt",[^\n]*icon: "option"/);
    expect(keys).toMatch(/id: "shift",[^\n]*icon: "shift"/);
    expect(keys).toMatch(/id: "shift\+tab",[^\n]*lead: "shift"/);
    expect(row).toContain('<Icon name={def.icon} size={keyIconSize(def.icon)} weight="medium" color={fg} />');
    expect(row).toContain('Platform.OS !== "ios" ? 18 : icon === "control" ? 12 : 14');
    // the UxKeys board's JetBrains Mono 600 13
    expect(row).toContain("label: { fontFamily: monoSemibold, fontSize: 13 },");
    // Paste is our paste icon on every key row, not the word nor iOS's own control (user, 2026-11-07)
    expect(keys).toMatch(/id: "paste",[^\n]*icon: "paste"/);
    expect(row).not.toContain("{def.label}</Text>");
    expect(row).not.toContain("SystemPasteButton");
    // Settings › Keys' Add a key chip draws it the same way
    expect(src("src/app/control-keys.tsx")).toContain("{k.icon ? (");
    // a latched modifier filled with the accent (the PaneKeysLatched board's `.key.on`, steel = accent), a locked one underlined (`.k.lock`)
    expect(row).toContain("keyLatched: { backgroundColor: colors.accent, borderColor: colors.accent },");
    expect(row).toContain("lockBar: { position: \"absolute\", bottom: 5, alignSelf: \"center\", width: 12, height: 2, borderRadius: 1, backgroundColor: colors.onAccent },");
  });
  it("one line: the second row went with the arrow pad, so the screen above keeps its size", () => {
    expect(row).not.toContain("BLOCK_H");
    expect(row).not.toContain("blockColumns");
  });
});
