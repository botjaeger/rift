import { describe, expect, it, vi } from "vitest";
import * as pendingModel from "../src/pending";
import { findAll, load, render, textOf, uiDeps, type Node } from "./helpers/render";

// The message box's + menu (ui/AttachMenu.tsx): Photo, Camera, File, Paste; what a shell prompt and
// an old Rift take; when a route runs.

const PROGRAM = { atPrompt: false, image: true, file: true };
const PROMPT = { ...PROGRAM, atPrompt: true };
const OLD = { atPrompt: false, image: false, file: false };

function menu(o: { platform?: "ios" | "android"; rules?: object; open?: boolean; locked?: boolean; clipboard?: string } = {}) {
  const pickFile = vi.fn(async () => ({ file: null }));
  const pickLibraryPhoto = vi.fn(async () => null);
  const takePhoto = vi.fn(async () => null);
  const base = uiDeps(o.platform ?? "ios");
  const ref = <T,>(current: T) => ({ current });
  const deps = {
    ...base,
    react: { ...(base.react as object), useEffect: (fn: () => void) => void fn(), useRef: ref },
    "react-native": { ...(base["react-native"] as object), Modal: "Modal" },
    "@/phoneClipboard": { phoneClipboard: { getStringAsync: async () => o.clipboard ?? "", hasStringAsync: async () => false, hasImageAsync: async () => false } },
    "../../modules/rift-keys": { clipboardFiles: { clipFile: async () => ({ status: "none" }) } },
    "@/pending": pendingModel,
    "@/pickFile": { pickFile },
    "@/pickPhoto": { pickLibraryPhoto, takePhoto },
    "@/runtime": { useLock: () => ({ locked: o.locked ?? false }) },
  };
  const m = load("ui/AttachMenu.tsx", deps) as {
    AttachMenu: (p: object) => unknown;
    attachNote: (r: object) => string | null;
    attachFrom: (route: string, r: object) => Promise<{ kind: string; message?: string }>;
  };
  const onRoute = vi.fn();
  const onDismiss = vi.fn();
  const tree = render({ type: m.AttachMenu, props: { at: { left: 12, bottom: 100 }, open: o.open ?? true, rules: o.rules ?? PROGRAM, onRoute, onDismiss, children: [] } }) as Node;
  const tiles = findAll(tree, (n) => n.props.accessibilityRole === "menuitem");
  const tap = (label: string) => (tiles.find((t) => t.props.accessibilityLabel === label)!.props.onPress as () => void)();
  return { ...m, tree, tiles, tap, onRoute, onDismiss, pickFile, pickLibraryPhoto, takePhoto };
}

describe("the + menu", () => {
  it("a program: Photo, Camera, File and Paste, no words under them", () => {
    const t = menu();
    expect(t.tiles.map((n) => [n.props.accessibilityLabel, n.props.disabled])).toEqual([["Photo", false], ["Camera", false], ["File", false], ["Paste", false]]);
    expect(t.attachNote(PROGRAM)).toBeNull();
  });

  it("a shell prompt, and a Rift too old for files: only Paste, and why", () => {
    for (const [rules, why] of [[PROMPT, "Photos and files need a running program."], [OLD, "Rift on this computer cannot take files from the phone. Update it."]] as const) {
      const t = menu({ rules });
      expect(t.tiles.filter((n) => !n.props.disabled).map((n) => n.props.accessibilityLabel)).toEqual(["Paste"]);
      expect(textOf(t.tree)).toContain(why);
    }
  });

  it("iOS: the route runs once the menu is gone (a picker over a closing menu is dropped); a menu closed without a choice runs none", () => {
    const t = menu();
    const gone = t.tree.props.onDismiss as () => void;
    gone();
    expect(t.onRoute).not.toHaveBeenCalled();
    t.tap("Photo");
    expect(t.onDismiss).toHaveBeenCalledOnce();
    expect(t.onRoute).not.toHaveBeenCalled();
    gone();
    expect(t.onRoute).toHaveBeenCalledExactlyOnceWith("photo");
    gone();
    expect(t.onRoute).toHaveBeenCalledOnce();
  });

  it("Android tells nothing of a menu going: the route runs at once", () => {
    const t = menu({ platform: "android" });
    t.tap("File");
    expect(t.onRoute).toHaveBeenCalledExactlyOnceWith("file");
  });

  it("closes when the app locks: it is drawn over the lock screen", () => {
    expect(menu({ locked: true }).onDismiss).toHaveBeenCalledOnce();
    expect(menu({ locked: true, open: false }).onDismiss).not.toHaveBeenCalled();
  });
});

describe("attachFrom", () => {
  it("at a prompt an image or a file is refused before any picker opens", async () => {
    const t = menu();
    for (const route of ["photo", "camera", "file"]) expect((await t.attachFrom(route, PROMPT)).kind, route).toBe("error");
    for (const pick of [t.pickFile, t.pickLibraryPhoto, t.takePhoto]) expect(pick).not.toHaveBeenCalled();
  });

  it("at a prompt Paste still gives the clipboard's text", async () => {
    const t = menu({ clipboard: "pnpm dev" });
    expect(await t.attachFrom("paste", PROMPT)).toEqual({ kind: "text", text: "pnpm dev" });
  });

  it("a picker closed without a choice gives nothing", async () => {
    const t = menu();
    expect(await t.attachFrom("photo", PROGRAM)).toEqual({ kind: "none" });
    expect(t.pickLibraryPhoto).toHaveBeenCalledOnce();
  });
});
