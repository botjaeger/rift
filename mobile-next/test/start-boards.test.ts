import { readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import { releaseName } from "../src/changelog";
import { stubColors, themeStub } from "./helpers/themeStub";
import { findAll, flat, load, render, textOf, uiDeps, type Node } from "./helpers/render";

// The start boards (s_start.py: FirstRun, Scan*, Add*, Pair*, Lock*, PrivacyCover, WhatsNew), run
// as the app's own modules: the words, order and measures each board draws. Pixels stay device
// checks (the sim shots).

const src = (p: string) => readFileSync(new URL(`../src/${p}`, import.meta.url), "utf8");
const style = (n: Node | undefined) => flat(n?.props.style);
const byText = (tree: unknown, text: string) => findAll(tree, (n) => n.type === "Text" && textOf(n) === text)[0];
const buttons = (tree: unknown) => findAll(tree, (n) => n.type === "Button");
const button = (tree: unknown, label: string) => buttons(tree).find((n) => n.props.label === label);
const parentOf = (tree: unknown, child: Node) => findAll(tree, (n) => n.type === "View" && (n.props.children as unknown[]).flat(3).includes(child))[0]!;
const router = () => ({ push: vi.fn(), back: vi.fn(), replace: vi.fn(), dismissTo: vi.fn(), canGoBack: () => true });
const rn = (extra: object = {}) => ({ ...(uiDeps("ios")["react-native"] as object), useWindowDimensions: () => ({ width: 402, height: 874 }), ...extra });
const pageDeps = (extra: Record<string, unknown>) =>
  uiDeps("ios", {
    "@/ui/Button": { Button: "Button" },
    "@/ui/Icon": { Icon: "Icon" },
    "@/ui/Notice": { ErrorText: "ErrorText", WarningText: "WarningText", Note: "Note" },
    "@/ui/StatusMark": { WaitCursor: "WaitCursor" },
    "@/ui/Screen": { PageHeader: "PageHeader", SectionTitle: "SectionTitle" },
    "@/ui/theme": themeStub,
    ...extra,
  });

describe("First run (the FirstRun board)", () => {
  const deps = uiDeps("ios", { "expo-router": { useRouter: () => ({ push: vi.fn() }) }, "./Button": { Button: "Button" }, "./Icon": { Icon: "Icon" } });
  const { FirstRun } = load("ui/FirstRun.tsx", deps) as { FirstRun: () => unknown };
  const tree = render({ type: FirstRun, props: { children: [] } });

  it("no rift title: the laptop in the accent, then Connect your computer 28 and what the app is", () => {
    const header = findAll(tree, (n) => n.props.accessibilityRole === "header");
    expect(header.map(textOf)).toEqual(["Connect your computer"]);
    expect(findAll(tree, (n) => n.type === "Text" && textOf(n) === "rift")).toHaveLength(0);
    expect(findAll(tree, (n) => n.type === "Icon" && n.props.name === "laptop").map((n) => [n.props.size, n.props.color])).toEqual([[30, stubColors.accent]]);
    expect(style(header[0])).toMatchObject({ fontSize: 28, marginTop: 18, color: stubColors.textBright });
    expect(style(byText(tree, "Rift on your phone shows the tabs of Rift on your computer."))).toMatchObject({ fontSize: 15, color: stubColors.textMuted });
  });
  it("three numbered steps: 28 pt rings, mono numbers in the accent, words 15.5 with the bold runs", () => {
    const list = findAll(tree, (n) => n.props.accessibilityRole === "list")[0]!;
    const rings = findAll(list, (n) => style(n).width === 28);
    expect(rings.map((c) => [style(c).height, style(c).borderRadius, style(c).borderWidth, textOf(c)])).toEqual([
      [28, 14, 1, "1"],
      [28, 14, 1, "2"],
      [28, 14, 1, "3"],
    ]);
    expect(style(findAll(rings[0], (n) => n.type === "Text")[0])).toMatchObject({ fontFamily: "mono", color: stubColors.accent, fontSize: 13 });
    const words = findAll(list, (n) => n.type === "Text" && style(n).fontSize === 15.5);
    expect(words.map(textOf)).toEqual(["Open Rift on your Mac or Linux computer.", "Go to Settings › Remote access and turn it on.", "Choose Pair a phone and scan the code it shows."]);
    const bold = findAll(list, (n) => n.type === "Text" && style(n).color === stubColors.textBright).map(textOf);
    expect(bold).toEqual(["Settings › Remote access", "Pair a phone"]);
  });
  it("Scan the code over Paste a pairing link, stacked at full height under a hairline", () => {
    const all = buttons(tree);
    expect(all.map((n) => [n.props.label, n.props.variant])).toEqual([
      ["Scan the code", "primary"],
      ["Paste a pairing link", "text"],
    ]);
    const foot = parentOf(tree, all[0]!);
    expect(style(foot)).toMatchObject({ borderTopWidth: 1, paddingTop: 10, gap: 8 });
    expect(style(foot).flexDirection).toBeUndefined();
    for (const b of all) expect(style(b).flex).toBeUndefined();
  });
});

describe("Pair a computer (ScanAsk, ScanLive, ScanWrong, ScanBlocked)", () => {
  const scan = (permission: object | null, wrong = false) => {
    const deps = pageDeps({
      "expo-camera": { CameraView: "CameraView", useCameraPermissions: () => [permission, vi.fn()] },
      "expo-router": { useRouter: router },
      "expo-status-bar": { StatusBar: "StatusBar" },
      "react-native": rn({ Linking: { openSettings: vi.fn() } }),
      "@/pairing": { parsePairLink: () => null },
      "@/ui/palette": { DARK_DEFAULT: {} },
    });
    const edit = wrong ? (s: string) => s.replace("const [wrongCode, setWrongCode] = useState(false);", "const [wrongCode, setWrongCode] = useState(true);") : undefined;
    const { default: Scan } = load("app/scan.tsx", deps, edit) as { default: () => unknown };
    return render({ type: Scan, props: { children: [] } });
  };
  const asking = scan({ granted: false, canAskAgain: true });
  const blocked = scan({ granted: false, canAskAgain: false });
  const live = scan({ granted: true, canAskAgain: true });
  const wrong = scan({ granted: true, canAskAgain: true }, true);
  const finder = (t: unknown) => findAll(t, (n) => n.props.accessibilityLabel === "Camera view with a frame for the code")[0]!;

  it("goes Back with ‹ under Pair a computer", () => {
    const header = findAll(asking, (n) => n.type === "PageHeader")[0]!;
    expect(header.props.title).toBe("Pair a computer");
    expect(header.props.back).toBeTypeOf("function");
  });
  it("draws the 264 pt frame with four 34 pt accent corners on its edges, the camera mark in it until the camera is on", () => {
    expect(style(finder(asking))).toMatchObject({ width: 264, height: 264, borderRadius: 16 });
    expect(style(finder(asking)).backgroundColor).toBeUndefined();
    const corners = findAll(finder(asking), (n) => style(n).borderColor === stubColors.accent);
    expect(corners).toHaveLength(4);
    for (const c of corners) expect(style(c)).toMatchObject({ width: 34, height: 34 });
    expect(style(corners[0])).toMatchObject({ left: 0, top: 0, borderTopLeftRadius: 14, borderTopWidth: 3 });
    expect(findAll(finder(asking), (n) => n.type === "Icon" && n.props.name === "camera").map((n) => n.props.size)).toEqual([40]);
    expect(findAll(finder(live), (n) => n.type === "Icon")).toHaveLength(0);
    expect(findAll(finder(live), (n) => n.type === "CameraView")).toHaveLength(1);
  });
  it("centres the 19 pt heading and the 14.5 line under the frame", () => {
    const heading = byText(asking, "Scan the code on your computer")!;
    expect(style(heading)).toMatchObject({ fontSize: 19, textAlign: "center", color: stubColors.textBright });
    expect(style(byText(asking, "Rift › Settings › Remote access › Pair a phone"))).toMatchObject({ fontSize: 14.5, textAlign: "center", color: stubColors.textMuted });
    expect(style(parentOf(asking, heading))).toMatchObject({ paddingTop: 26, gap: 8 });
  });
  it("each state's words and buttons, stacked at full height with no hairline", () => {
    expect(buttons(asking).map((n) => [n.props.label, n.props.variant])).toEqual([
      ["Allow camera", "primary"],
      ["Paste a pairing link", "text"],
    ]);
    expect(byText(blocked, "Camera access is off")).toBeDefined();
    expect(byText(blocked, "Rift may not use the camera. Turn it on in Settings, or paste the pairing link instead.")).toBeDefined();
    expect(buttons(blocked).map((n) => n.props.label)).toEqual(["Open Settings", "Paste a pairing link"]);
    expect(buttons(live).map((n) => n.props.label)).toEqual(["Paste a pairing link"]);
    expect(style(byText(wrong, "That QR code is not a Rift pairing code."))).toMatchObject({ color: stubColors.textBright });
    const foot = parentOf(asking, button(asking, "Allow camera")!);
    expect(style(foot)).toMatchObject({ paddingTop: 10, gap: 8 });
    expect(style(foot).borderTopWidth).toBeUndefined();
    for (const b of buttons(asking)) expect(style(b).flex).toBeUndefined();
  });
});

describe("Paste a pairing link (AddEmpty, AddTyping, AddError)", () => {
  const add = (text = "", error: string | null = null) => {
    const deps = pageDeps({ "expo-router": { useRouter: router }, "@/pairing": { parsePairLink: () => null }, "@/ui/Field": { Field: "Field" } });
    const edit = (s: string) =>
      s
        .replace('const [text, setText] = useState("");', `const [text, setText] = useState(${JSON.stringify(text)});`)
        .replace("const [error, setError] = useState<string | null>(null);", `const [error, setError] = useState<string | null>(${JSON.stringify(error)});`);
    const { default: Add } = load("app/add.tsx", deps, edit) as { default: () => unknown };
    return render({ type: Add, props: { children: [] } });
  };
  const empty = add();
  const failed = add("https://example.com/pair", "Not a Rift pairing link. It starts with rift-remote://pair?");
  const field = (t: unknown) => findAll(t, (n) => n.type === "Field")[0]!;

  it("Continue is dimmed while the field is empty, live once it holds text", () => {
    expect(button(empty, "Continue")!.props.disabled).toBe(true);
    expect(button(add("rift-remote://pair?v=1&h="), "Continue")!.props.disabled).toBe(false);
  });
  it("the link is mono; the field's line goes red with the error, which sits right under it", () => {
    expect(field(empty).props).toMatchObject({ mono: true, error: false, icon: "paste", placeholder: "rift-remote://pair?…" });
    expect(field(failed).props.error).toBe(true);
    const err = findAll(failed, (n) => n.type === "ErrorText")[0]!;
    expect(textOf(err)).toBe("Not a Rift pairing link. It starts with rift-remote://pair?");
    const scroll = findAll(failed, (n) => n.type === "ScrollView")[0]!;
    const kids = (scroll.props.children as unknown[]).flat(3).filter((c) => c && typeof c === "object") as Node[];
    expect(kids.indexOf(err)).toBe(kids.indexOf(field(failed)) + 1);
    expect(findAll(empty, (n) => n.type === "ErrorText")).toHaveLength(0);
  });
  it("the note in the body's text with its path bold, then the caption", () => {
    const note = findAll(empty, (n) => n.type === "Text" && textOf(n).startsWith("On your computer:"))[0]!;
    expect(style(note)).toMatchObject({ color: stubColors.text, fontSize: 14.5 });
    expect(textOf(findAll(note, (n) => n.type === "Text" && style(n).color === stubColors.textBright)[0])).toBe("Rift › Settings › Remote access › Pair a phone");
    expect(textOf(findAll(empty, (n) => n.type === "SectionTitle")[0])).toBe("Pairing link");
  });
  it("Continue over Scan the code instead, each its own 46 pt, under a hairline", () => {
    expect(buttons(empty).map((n) => [n.props.label, n.props.variant])).toEqual([
      ["Continue", "primary"],
      ["Scan the code instead", "text"],
    ]);
    const foot = parentOf(empty, button(empty, "Continue")!);
    expect(style(foot)).toMatchObject({ gap: 8, paddingTop: 10, borderTopWidth: 1 });
    expect(style(foot).flexDirection).toBeUndefined();
    for (const b of buttons(empty)) expect(style(b).flex).toBeUndefined();
    expect(button(empty, "Scan the code instead")!.props.icon).toBeTruthy();
  });
});

describe("Pair (Pair, PairViewOnly, PairAlready, Pairing, PairFailed, PairInvalid)", () => {
  const operate = { name: "studio-mac", key: "R45tcRB39vYhrDdEmorekey", addresses: ["192.168.1.24:7878"], relay: "wss://relay.example.com", permission: "operate" };
  const pairWith = (link: object | null, opts: { paired?: boolean; phase?: string } = {}) => {
    const deps = pageDeps({
      "expo-router": { useRouter: router, useLocalSearchParams: () => ({ link: "rift-remote://pair?x" }) },
      "react-native": rn(),
      "@/ui/useActionScope": { useActionScope: () => ({ capture: () => () => true, leave: () => true }) },
      "@/pairing": { parsePairLink: () => link },
      "@/protocol/relay": { addressHost: (a: string) => a.replace(/:\d+$/, ""), relayHost: () => "relay.example.com" },
      "@/runtime": { fleet: { pairedWith: () => false, pair: vi.fn() }, useApp: () => ({ hosts: opts.paired ? [{ record: { key: operate.key } }] : [], ready: true, loadError: null }) },
      "@/ui/Rows": { ROW_HEIGHT: { regular: 52, compact: 44 }, CardBox: "CardBox", Group: "Group" },
    });
    const edit = opts.phase
      ? (s: string) => s.replace('useState<{ link?: string; phase: Phase }>({ phase: { t: "ready" } })', `useState<{ link?: string; phase: Phase }>({ link: "rift-remote://pair?x", phase: ${opts.phase} })`)
      : undefined;
    const { default: Pair } = load("app/pair.tsx", deps, edit) as { default: () => unknown };
    return render({ type: Pair, props: { children: [] } });
  };
  const ready = pairWith(operate);
  const rows = (t: unknown) => findAll(t, (n) => typeof n.props.accessibilityLabel === "string" && /^(Computer|Address|Relay|Access|Key): |^[\d.]+ · LAN$/.test(n.props.accessibilityLabel as string));

  it("the intro: the laptop in a 40 pt tile, the access line in the body's text", () => {
    const tile = findAll(ready, (n) => style(n).width === 40)[0]!;
    expect(style(tile)).toMatchObject({ height: 40, borderRadius: 7, backgroundColor: stubColors.raised });
    expect(findAll(tile, (n) => n.type === "Icon").map((n) => [n.props.name, n.props.size, n.props.color])).toEqual([["laptop", 20, stubColors.accent]]);
    expect(style(byText(ready, "This phone will see its tabs and panes and can run commands there."))).toMatchObject({ fontSize: 15, color: stubColors.text });
    expect(byText(pairWith({ ...operate, permission: "view" }), "This phone will see its tabs and panes. It cannot run commands or send keys.")).toBeDefined();
  });
  it("From the code: 52 pt rows, label 15 bright, value 14 muted; addresses, relay and key mono, the key bright", () => {
    expect(findAll(ready, (n) => n.type === "Group")[0]!.props.title).toBe("From the code");
    const r = rows(ready);
    expect(r.map((x) => x.props.accessibilityLabel)).toEqual(["Computer: studio-mac", "Address: 192.168.1.24 · LAN", "Relay: relay.example.com", "Access: Can run commands", "Key: R45t cRB3 9vYh rDdE"]);
    expect(style(r[0])).toMatchObject({ minHeight: 52, paddingHorizontal: 14 });
    expect(style(r[1])).toMatchObject({ minHeight: 52, borderTopWidth: 1, borderTopColor: stubColors.soft });
    expect(style(byText(r[0], "Computer"))).toMatchObject({ fontSize: 15, color: stubColors.textBright });
    expect(style(byText(r[0], "studio-mac"))).toMatchObject({ fontSize: 14, color: stubColors.textMuted });
    expect(style(byText(r[1], "192.168.1.24 · LAN"))).toMatchObject({ fontFamily: "mono", color: stubColors.textMuted });
    expect(style(byText(r[2], "relay.example.com"))).toMatchObject({ fontFamily: "mono" });
    expect(style(byText(r[3], "Can run commands")).fontFamily).not.toBe("mono");
    expect(style(byText(r[4], "R45t cRB3 9vYh rDdE"))).toMatchObject({ fontFamily: "mono", color: stubColors.textBright });
  });
  it("view only, no relay: no Relay row and no relay note", () => {
    const view = pairWith({ ...operate, relay: null, permission: "view" });
    expect(rows(view).map((x) => x.props.accessibilityLabel)).toContain("Access: View only");
    expect(rows(view).some((x) => (x.props.accessibilityLabel as string).startsWith("Relay"))).toBe(false);
    expect(findAll(view, (n) => n.type === "Note").map(textOf)).toEqual(["Check the key matches the one on your computer's screen."]);
  });
  it("the notes: dim, then the amber already-paired, the red failure, the connecting line", () => {
    expect(findAll(ready, (n) => n.type === "Note")).toHaveLength(2);
    expect(findAll(ready, (n) => n.type === "WarningText")).toHaveLength(0);
    expect(textOf(findAll(pairWith(operate, { paired: true }), (n) => n.type === "WarningText")[0])).toBe("This computer is already paired. Pairing again replaces it.");
    const failed = pairWith(operate, { phase: '{ t: "failed", message: "Could not reach the computer." }' });
    expect(textOf(findAll(failed, (n) => n.type === "ErrorText")[0])).toBe("Could not reach the computer.");
    expect(button(failed, "Try again")).toBeDefined();
    const pairing = pairWith(operate, { phase: '{ t: "pairing" }' });
    expect(byText(pairing, "Connecting to studio-mac…")).toBeDefined();
    expect(button(pairing, "Pair")!.props.disabled).toBe(true);
  });
  it("Cancel and Pair in equal halves, 8 apart, under a hairline", () => {
    const cancel = button(ready, "Cancel")!;
    expect(style(cancel).flex).toBe(1);
    expect(style(button(ready, "Pair")).flex).toBe(1);
    expect(style(parentOf(ready, cancel))).toMatchObject({ flexDirection: "row", gap: 8, paddingTop: 10, borderTopWidth: 1 });
  });
  it("not a pairing code: the line in the body's text, Scan again with the code mark", () => {
    const bad = pairWith(null);
    expect(findAll(bad, (n) => n.type === "PageHeader")[0]!.props.title).toBe("Not a pairing code");
    expect(style(byText(bad, "This link is not a valid Rift pairing link. Create a new code on your computer and try again."))).toMatchObject({ fontSize: 15, color: stubColors.text, paddingHorizontal: 20 });
    expect(buttons(bad).map((n) => [n.props.label, n.props.variant, !!n.props.icon])).toEqual([["Scan again", "primary", true]]);
  });
});

describe("App lock (Lock, LockNotRecognized, LockTooMany) and the privacy cover", () => {
  const gate = (lock: { locked: boolean; covered: boolean }, error: string | null = null) => {
    const deps = uiDeps("ios", {
      "@/runtime": {
        appLock: { unlock: vi.fn() },
        authenticate: vi.fn(() => Promise.resolve({ ok: false, message: "Cancelled." })),
        biometricSupport: () => Promise.resolve({ label: "Require Face ID" }),
        useLock: () => lock,
      },
      "react-native": rn({ Keyboard: { dismiss() {}, addListener: () => ({ remove() {} }) } }),
      "./Splash": { Mark: "Mark" },
      "./Button": { Button: "Button" },
    });
    const edit = (s: string) => s.replace("const [error, setError] = useState<string | null>(null);", `const [error, setError] = useState<string | null>(${JSON.stringify(error)});`);
    const { LockGate } = load("ui/LockGate.tsx", deps, edit) as { LockGate: (p: object) => unknown };
    return render({ type: LockGate, props: { children: [] } });
  };
  const locked = gate({ locked: true, covered: false });

  it("the real mark, the 20 pt title 22 under it, the 14.5 line 6 under that", () => {
    expect(findAll(locked, (n) => n.type === "Mark")).toHaveLength(1);
    expect(style(byText(locked, "Rift is locked"))).toMatchObject({ fontSize: 20, marginTop: 22, textAlign: "center" });
    expect(style(byText(locked, "Your tabs stay connected."))).toMatchObject({ fontSize: 14.5, marginTop: 6, color: stubColors.textMuted });
    expect(findAll(locked, (n) => n.props.accessibilityRole === "alert")).toHaveLength(0);
  });
  it("the error in red, centred, 14 under the line", () => {
    for (const msg of ["Not recognized. Try again.", "Too many attempts. Unlock the device with its passcode, then try again."]) {
      const err = byText(gate({ locked: true, covered: false }, msg), msg)!;
      expect(err.props.accessibilityRole).toBe("alert");
      expect(style(err)).toMatchObject({ color: stubColors.error, fontSize: 14, textAlign: "center", marginTop: 14 });
    }
  });
  it("Unlock sits at the foot, full width, outside the scrolling middle", () => {
    const unlock = buttons(locked)[0]!;
    expect(unlock.props.variant).toBe("primary");
    const scroll = findAll(locked, (n) => n.type === "ScrollView")[0]!;
    expect(findAll(scroll, (n) => n.type === "Button")).toHaveLength(0);
    expect(style(parentOf(locked, unlock))).toMatchObject({ paddingTop: 10, paddingHorizontal: 16 });
    expect(style(unlock).flex).toBeUndefined();
  });
  it("the privacy cover shows the mark alone", () => {
    const cover = gate({ locked: false, covered: true });
    expect(findAll(cover, (n) => n.type === "Mark")).toHaveLength(1);
    expect(byText(cover, "Rift is locked")).toBeUndefined();
    expect(findAll(gate({ locked: false, covered: false }), (n) => n.type === "Mark")).toHaveLength(0);
  });
});

describe("What's new (the WhatsNew sheet; the page shares the list)", () => {
  const notes = () =>
    load("ui/ReleaseNotes.tsx", uiDeps("ios", { "@/changelog": { releaseName, releaseKey: (v: string, u: number) => `${v}-u${u}` } })) as {
      releaseLabel: (r: object) => string;
      releaseDay: (d: string) => string;
      ReleaseList: (p: object) => unknown;
    };
  const latest = { version: "0.11.0", update: 0, date: "2026-12-07", summary: "The pane is calmer.", groups: [{ title: "New", items: [{ title: "Open a tab in a folder", text: "pick the folder." }] }, { title: "Fixed", items: [{ title: "Paths with spaces", text: "fish too." }] }] };
  const older = { version: "0.10.0", update: 5, date: "2026-12-06", summary: "Faster reconnects.", groups: [] };

  it("names a release as the board: 0.10.0 · update 5 · 6 Dec", () => {
    expect(notes().releaseLabel(older)).toBe("0.10.0 · update 5 · 6 Dec");
    expect(notes().releaseDay("2026-01-31")).toBe("31 Jan");
    expect(notes().releaseDay("soon")).toBe("soon");
  });
  it("the summary 14.5 in the body's text, group titles mono 11 in their colour, items 14 led by a coloured •", () => {
    const tree = render({ type: notes().ReleaseList, props: { releases: [latest, older], named: false, children: [] } });
    expect(style(byText(tree, "The pane is calmer."))).toMatchObject({ fontSize: 14.5, color: stubColors.text });
    expect(style(byText(tree, "New"))).toMatchObject({ fontFamily: "mono", fontSize: 11, color: stubColors.accent, textTransform: "uppercase" });
    expect(style(byText(tree, "Fixed"))).toMatchObject({ color: stubColors.warning });
    const item = findAll(tree, (n) => n.props.accessibilityLabel === "Open a tab in a folder — pick the folder.")[0]!;
    expect(style(item)).toMatchObject({ flexDirection: "row", gap: 10 });
    expect(style(byText(item, "•"))).toMatchObject({ color: stubColors.accent });
    expect(style(findAll(item, (n) => n.type === "Text" && style(n).fontSize === 14 && style(n).flex === 1)[0])).toMatchObject({ color: stubColors.textSoft });
    // the older release: its name 14.5 600 with the day muted after a ·, its summary softer
    const name = findAll(tree, (n) => n.props.accessibilityRole === "header" && style(n).fontSize === 14.5)[0]!;
    expect(textOf(name)).toBe("0.10.0 · update 5 · 6 Dec");
    expect(style(byText(tree, "Faster reconnects."))).toMatchObject({ fontSize: 14, color: stubColors.textSoft });
    // the sheet names the first release in its subtitle, not in the list
    expect(findAll(tree, (n) => n.props.accessibilityRole === "header" && textOf(n).startsWith("0.11.0"))).toHaveLength(0);
  });
  it("the sheet: one Done pinned, 20 in, no All changes or lead line; the page names the first release", () => {
    const w = src("app/whats-new.tsx");
    expect(w).toContain('title="What\'s new"');
    expect(w).toContain('footer={<Button label="Done" variant="primary"');
    expect(w).toContain("body: { paddingHorizontal: 20, paddingTop: 4 }");
    expect(w).not.toContain("All changes");
    expect(w).not.toContain("Rift was updated");
    expect(src("app/changelog.tsx")).toContain("<ReleaseList releases={releases} named />");
  });
});

describe("Update ready (the UpdateReady alert)", () => {
  it("asks once, Later then Restart, in the board's words", () => {
    const l = src("app/_layout.tsx");
    expect(l).toContain('Alert.alert("Update ready", "Restart Rift to use the new version.", [');
    expect(l).toMatch(/\{ text: "Later", style: "cancel" \},\s*\{ text: "Restart", onPress: \(\) => void Updates\.reloadAsync\(\) \}/);
  });
});

describe("the start pages' foot buttons at the largest text sizes", () => {
  it("cap their words at the control scale (Cancel broke mid-word at AX5)", () => {
    for (const f of ["app/pair.tsx", "app/add.tsx", "app/scan.tsx", "ui/FirstRun.tsx", "ui/LockGate.tsx"]) {
      const s = src(f);
      const buttonsIn = s.match(/<Button\b[\s\S]*?\/>/g) ?? [];
      expect(buttonsIn.length, f).toBeGreaterThan(0);
      for (const b of buttonsIn) expect(b, f).toContain("maxFontSizeMultiplier={CONTROL_FONT_SCALE}");
    }
  });
});

describe("Pair at the accessibility text sizes", () => {
  it("puts each value under its label, left-aligned (beside it both broke mid-word)", () => {
    const link = { name: "studio-mac", key: "R45tcRB39vYhrDdEmorekey", addresses: ["192.168.1.24:7878"], relay: null, permission: "operate" };
    const deps = pageDeps({
      "expo-router": { useRouter: router, useLocalSearchParams: () => ({ link: "rift-remote://pair?x" }) },
      "react-native": rn(),
      "@/ui/theme": { ...themeStub, useStacked: () => true },
      "@/ui/useActionScope": { useActionScope: () => ({ capture: () => () => true, leave: () => true }) },
      "@/pairing": { parsePairLink: () => link },
      "@/protocol/relay": { addressHost: (a: string) => a.replace(/:\d+$/, ""), relayHost: () => "" },
      "@/runtime": { fleet: { pairedWith: () => false, pair: vi.fn() }, useApp: () => ({ hosts: [], ready: true, loadError: null }) },
      "@/ui/Rows": { ROW_HEIGHT: { regular: 52, compact: 44 }, CardBox: "CardBox", Group: "Group" },
    });
    const { default: Pair } = load("app/pair.tsx", deps) as { default: () => unknown };
    const tree = render({ type: Pair, props: { children: [] } });
    const row = findAll(tree, (n) => n.props.accessibilityLabel === "Access: Can run commands")[0]!;
    expect(style(row)).toMatchObject({ flexDirection: "column", alignItems: "flex-start" });
    expect(style(byText(row, "Can run commands"))).toMatchObject({ textAlign: "left", flex: 0 });
  });
});
