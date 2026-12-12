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
  it("the Tabs sheet's New tab and Home's + open the New tab sheet (over a pane it takes the pane's place; from Home it opens over it)", () => {
    const sheet = src("src/ui/AllTabs.tsx");
    expect(sheet).toContain('router.push({ pathname: "/new", params: current ? { key, pane: String(current.pane), from: "sheet" } : { key, from: "home" } })');
    expect(sheet).not.toContain("openNewTab");
    expect(src("src/ui/Home.tsx")).toContain('router.push({ pathname: "/new", params: { key, from: "home", ...(run ? { run } : null) } })');
  });
  it("view-only devices get no New tab control", () => {
    expect(src("src/ui/AllTabs.tsx")).toContain("disabled={!host || !online || !operate || !canNewTab(host)}");
    expect(src("src/ui/Home.tsx")).toContain("disabled={!(online && operate && canNewTab(host))}");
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
  it("draws the Stitch key row's one 36 pt line, 5 pt gaps, 10 pt corners; the arrow key a cell like the others", () => {
    expect(row).toContain("export const KEY_H = 36;");
    expect(row).toContain("export const KEY_GAP = 5;");
    expect(row).toContain('row: { flexDirection: "row", gap: KEY_GAP, height: KEY_H, zIndex: 2 },');
    expect(row).toMatch(/key: \{\s*borderRadius: 10,/);
    expect(row).toContain("<ArrowNub disabled={disabled} onKey={onKey} style={styles.cell} />");
  });
  it("keys and words in mono bold, the modifiers by name (esc tab ctrl alt), colour only for a state", () => {
    // the prototype's row writes the modifiers as words, not ⌃ ⌥ ⇧ marks
    expect(keys).toMatch(/id: "ctrl",[^\n]*label: "ctrl"/);
    expect(keys).toMatch(/id: "alt",[^\n]*label: "alt"/);
    expect(keys).toMatch(/id: "shift",[^\n]*label: "shift"/);
    expect(keys).toMatch(/id: "shift\+tab",[^\n]*lead: "shift"/);
    expect(row).toContain('<Icon name={def.icon} size={keyIconSize(def.icon)} weight="medium" color={fg} />');
    expect(row).toContain("label: { fontFamily: monoSemibold, fontSize: 13 },");
    // Paste is our paste icon on every key row, not the word nor iOS's own control (user, 2026-11-07)
    expect(keys).toMatch(/id: "paste",[^\n]*icon: "paste"/);
    expect(row).not.toContain("SystemPasteButton");
    // the Edit row sheet draws each key with the row's own KeyCap
    expect(src("src/app/control-keys.tsx")).toContain("<KeyCap def={k}");
    // a latched modifier filled with the accent, a locked one underlined
    expect(row).toContain("keyLatched: { backgroundColor: colors.accent },");
    expect(row).toContain('lockBar: { position: "absolute", bottom: 4, alignSelf: "center", width: 12, height: 2, borderRadius: 1, backgroundColor: colors.onAccent },');
  });
  it("one line: the second row went with the arrow pad, so the screen above keeps its size", () => {
    expect(row).not.toContain("BLOCK_H");
    expect(row).not.toContain("blockColumns");
  });
});
