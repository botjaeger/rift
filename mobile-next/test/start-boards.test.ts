import { readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import { releaseName } from "../src/changelog";
import { MONTHS } from "../src/months";
import { needsNewCode } from "../src/ui/pairFailure";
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
    expect(style(header[0])).toMatchObject({ fontSize: 28, marginTop: 20, color: stubColors.textBright });
    expect(style(byText(tree, "Rift on your phone shows the tabs of Rift on your computer."))).toMatchObject({ fontSize: 16, color: stubColors.textMuted });
  });
  it("three numbered steps: mono numbers in the accent, no circles, the words with the bold runs", () => {
    const list = findAll(tree, (n) => n.props.accessibilityRole === "list")[0]!;
    const numbers = findAll(list, (n) => n.type === "Text" && /^[123]$/.test(textOf(n)));
    expect(numbers.map(textOf)).toEqual(["1", "2", "3"]);
    for (const n of numbers) expect(style(n)).toMatchObject({ fontFamily: "monoMedium", color: stubColors.accent });
    expect(findAll(list, (n) => style(n).borderRadius !== undefined)).toHaveLength(0);
    const words = findAll(list, (n) => n.type === "Text" && style(n).fontSize === 16);
    expect(words.map(textOf)).toEqual(["Open Rift on your Mac or Linux computer.", "Go to Settings › Remote access and turn it on.", "Choose Pair a phone and scan the code it shows."]);
    const bold = findAll(list, (n) => n.type === "Text" && style(n).color === stubColors.textBright).map(textOf);
    expect(bold).toEqual(["Settings › Remote access", "Pair a phone"]);
  });
  it("Scan the code over Paste a pairing link, stacked at full height under a hairline", () => {
    const all = buttons(tree);
    expect(all.map((n) => [n.props.label, n.props.variant])).toEqual([
      ["Scan the Code", "primary"],
      // the same neutral button as Add a computer's (R4: one primary per screen)
      ["Paste a Pairing Link", undefined],
    ]);
    const foot = parentOf(tree, all[0]!);
    expect(style(foot)).toMatchObject({ paddingTop: 12, gap: 8 });
    // flat 2026: no hairline over the buttons
    expect(style(foot).borderTopWidth).toBeUndefined();
    expect(style(foot).flexDirection).toBeUndefined();
    for (const b of all) expect(style(b).flex).toBeUndefined();
  });
});

describe("Add a computer (the Stitch Add a computer render; ScanAsk, ScanLive, ScanWrong, ScanBlocked)", () => {
  const scan = (permission: object | null, wrong = false) => {
    const deps = pageDeps({
      "expo-camera": { CameraView: "CameraView", useCameraPermissions: () => [permission, vi.fn()] },
      "expo-router": { useRouter: router },
      "expo-status-bar": { StatusBar: "StatusBar" },
      "react-native": rn({ Linking: { openSettings: vi.fn() } }),
      "@/pairing": { parsePairLink: () => null },
      "@/themes.phone": { PHONE_DARK: {} },
      "@/ui/useAccess": { useAccess: () => ({ contrast: false, bold: false }) },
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

  it("R1: goes Back with the round ‹ under Add a computer", () => {
    const header = findAll(asking, (n) => n.type === "PageHeader")[0]!;
    expect(header.props.title).toBe("Add a Computer");
    expect(header.props.back).toBeTypeOf("function");
  });
  it("draws the frame (288 pt on a 402 pt phone) on the viewfinder's fill, four 24 pt accent corners 16 in, the QR mark until the camera is on", () => {
    expect(style(finder(asking))).toMatchObject({ width: 288, height: 288, borderRadius: 8, backgroundColor: stubColors.viewfinder });
    const corners = findAll(finder(asking), (n) => style(n).borderColor === stubColors.accent);
    expect(corners).toHaveLength(4);
    for (const c of corners) expect(style(c)).toMatchObject({ width: 24, height: 24 });
    expect(style(corners[0])).toMatchObject({ left: 16, top: 16, borderTopLeftRadius: 4, borderTopWidth: 3 });
    expect(findAll(finder(asking), (n) => n.type === "Icon" && n.props.name === "scan").map((n) => n.props.size)).toEqual([36]);
    expect(byText(finder(asking), "Scan QR code")).toBeDefined();
    expect(findAll(finder(live), (n) => n.type === "Icon")).toHaveLength(0);
    expect(findAll(finder(live), (n) => n.type === "CameraView")).toHaveLength(1);
  });
  it("centres the menu path under the frame in the muted body; a heading before iOS asks and when the camera is off", () => {
    expect(style(byText(live, "On your computer: Rift › Settings › Remote access › Pair a phone"))).toMatchObject({ fontSize: 14, textAlign: "center", color: stubColors.textMuted });
    expect(findAll(live, (n) => n.props.accessibilityRole === "header" && n.type === "Text")).toHaveLength(0);
    // before iOS asks (the HigCameraNew board): what the camera is for
    expect(byText(asking, "Scan the code on your computer")!.props.accessibilityRole).toBe("header");
    expect(byText(asking, "Rift uses the camera only to read the pairing code.")).toBeDefined();
    const heading = byText(blocked, "Camera Access Is Off")!;
    expect(style(heading)).toMatchObject({ fontSize: 16, textAlign: "center", color: stubColors.textBright });
    expect(style(parentOf(blocked, heading))).toMatchObject({ paddingTop: 24, gap: 8 });
  });
  it("each state's words and buttons, stacked at full height with no hairline; the paste link neutral (R4)", () => {
    expect(buttons(asking).map((n) => [n.props.label, n.props.variant])).toEqual([
      // one button that goes on to iOS's own question; the link is on the page before
      ["Continue", "primary"],
    ]);
    expect(byText(blocked, "Camera Access Is Off")).toBeDefined();
    expect(byText(blocked, "Rift may not use the camera. Turn it on in Settings, or paste the pairing link instead.")).toBeDefined();
    expect(buttons(blocked).map((n) => n.props.label)).toEqual(["Open Settings", "Paste a Pairing Link"]);
    expect(buttons(live).map((n) => n.props.label)).toEqual(["Paste a Pairing Link"]);
    expect(style(byText(wrong, "That QR code is not a Rift pairing code."))).toMatchObject({ color: stubColors.textBright });
    const foot = parentOf(asking, button(asking, "Continue")!);
    expect(style(foot)).toMatchObject({ paddingTop: 12, gap: 8 });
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
    expect(style(note)).toMatchObject({ color: stubColors.text, fontSize: 14 });
    expect(textOf(findAll(note, (n) => n.type === "Text" && style(n).color === stubColors.textBright)[0])).toBe("Rift › Settings › Remote access › Pair a phone");
    expect(textOf(findAll(empty, (n) => n.type === "SectionTitle")[0])).toBe("Pairing link");
  });
  it("Continue (the one primary) over a neutral Scan the code instead, each its own full width, flat (no hairline)", () => {
    expect(buttons(empty).map((n) => [n.props.label, n.props.variant])).toEqual([
      ["Continue", "primary"],
      ["Scan the Code Instead", undefined],
    ]);
    const foot = parentOf(empty, button(empty, "Continue")!);
    expect(style(foot)).toMatchObject({ gap: 8, paddingTop: 12 });
    expect(style(foot).borderTopWidth).toBeUndefined();
    expect(style(foot).flexDirection).toBeUndefined();
    for (const b of buttons(empty)) expect(style(b).flex).toBeUndefined();
  });
});

describe("Pair (Pair, PairViewOnly, PairAlready, Pairing, PairFailed, PairInvalid)", () => {
  const operate = { name: "studio-mac", key: "R45tcRB39vYhrDdEmorekey", addresses: ["192.168.1.24:7878"], relay: "wss://relay.example.com", permission: "operate" };
  const pairWith = (link: object | null, opts: { paired?: boolean; phase?: string; router?: ReturnType<typeof router> } = {}) => {
    const deps = pageDeps({
      "expo-router": { useRouter: opts.router ? () => opts.router : router, useLocalSearchParams: () => ({ link: "rift-remote://pair?x" }) },
      "@/ui/pairFailure": { needsNewCode },
      "react-native": rn(),
      "@/ui/useActionScope": { useActionScope: () => ({ capture: () => () => true, leave: () => true }) },
      "@/pairing": { parsePairLink: () => link },
      "@/computers": { keyGroups: (k: string) => (k.slice(0, 16).match(/.{1,4}/g) ?? []).join(" ") },
      "@/ui/format": { spokenLabel: (...p: unknown[]) => p.filter(Boolean).join(", ") },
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

  const cards = (t: unknown) => findAll(t, (n) => typeof n.props.accessibilityLabel === "string" && /^(Computer|Compare this key)/.test(n.props.accessibilityLabel as string));

  it("the Computer card: its name, each way in mono under it", () => {
    const [computer] = cards(ready);
    expect(computer!.props.accessibilityLabel).toBe("Computer, studio-mac, 192.168.1.24 · LAN, relay.example.com · relay");
    expect(style(computer)).toMatchObject({ backgroundColor: stubColors.sheet, borderRadius: 8 });
    expect(style(computer).borderWidth).toBeUndefined();
    expect(style(byText(computer, "studio-mac"))).toMatchObject({ fontSize: 16, color: stubColors.textBright });
    expect(style(byText(computer, "192.168.1.24 · LAN"))).toMatchObject({ fontFamily: "mono", color: stubColors.textMuted });
    expect(style(byText(computer, "relay.example.com · relay"))).toMatchObject({ fontFamily: "mono" });
  });
  it("the key card: compare it with the computer's, in mono groups of four", () => {
    const key = cards(ready)[1]!;
    expect(style(byText(key, "R45t cRB3 9vYh rDdE"))).toMatchObject({ fontFamily: "monoSemibold", fontSize: 20, color: stubColors.textBright });
    expect(key.props.accessibilityLabel).toBe("Compare this key with the one on your computer’s screen, R45t cRB3 9vYh rDdE");
  });
  it("view only, no relay: no relay line and no relay note; what it may do in a note", () => {
    const view = pairWith({ ...operate, relay: null, permission: "view" });
    expect(cards(view)[0]!.props.accessibilityLabel).toBe("Computer, studio-mac, 192.168.1.24 · LAN");
    expect(findAll(view, (n) => n.type === "Note").map(textOf)).toEqual(["This phone will see its tabs and panes. It cannot run commands or send keys."]);
    expect(findAll(ready, (n) => n.type === "Note").map(textOf)[0]).toBe("This phone will see its tabs and panes and can run commands there.");
  });
  it("the notes: dim, then the amber already-paired, the red failure, the connecting line", () => {
    expect(findAll(ready, (n) => n.type === "Note")).toHaveLength(2);
    expect(findAll(ready, (n) => n.type === "WarningText")).toHaveLength(0);
    expect(textOf(findAll(pairWith(operate, { paired: true }), (n) => n.type === "WarningText")[0])).toBe("This computer is already paired. Pairing again replaces it.");
    const failed = pairWith(operate, { phase: '{ t: "failed", message: "Could not reach the computer.", rescan: false }' });
    expect(textOf(findAll(failed, (n) => n.type === "ErrorText")[0])).toBe("Could not reach the computer.");
    expect(button(failed, "Try Again")).toBeDefined();
    // a spent or expired code: trying it again cannot work, so the one way on is a new code (sweep C2)
    const nav = router();
    const spent = pairWith(operate, { phase: '{ t: "failed", message: "This pairing code has expired or was already used.", rescan: true }', router: nav });
    expect(button(spent, "Try Again")).toBeUndefined();
    (button(spent, "Scan Again")!.props.onPress as () => void)();
    expect(nav.replace).toHaveBeenCalledWith("/scan");
    expect([needsNewCode("auth"), needsNewCode("key_mismatch"), needsNewCode("invalid"), needsNewCode("unreachable"), needsNewCode("version")]).toEqual([true, true, true, false, false]);
    const pairing = pairWith(operate, { phase: '{ t: "pairing" }' });
    expect(byText(pairing, "Connecting to studio-mac…")).toBeDefined();
    expect(button(pairing, "Pair")!.props.disabled).toBe(true);
  });
  it("R3: Pair full width over a neutral Cancel, stacked 8 apart, no rule over them", () => {
    expect(buttons(ready).map((n) => [n.props.label, n.props.variant])).toEqual([
      ["Pair", "primary"],
      ["Cancel", undefined],
    ]);
    const cancel = button(ready, "Cancel")!;
    expect(style(cancel).flex).toBeUndefined();
    expect(style(parentOf(ready, cancel))).toMatchObject({ gap: 8, paddingTop: 12 });
    expect(style(parentOf(ready, cancel)).flexDirection).toBeUndefined();
    expect(style(parentOf(ready, cancel)).borderTopWidth).toBeUndefined();
  });
  it("not a pairing code: the line in the body's text, Scan again the one primary", () => {
    const bad = pairWith(null);
    expect(findAll(bad, (n) => n.type === "PageHeader")[0]!.props.title).toBe("Not a pairing code");
    expect(style(byText(bad, "This link is not a valid Rift pairing link. Create a new code on your computer and try again."))).toMatchObject({ fontSize: 16, color: stubColors.text, paddingHorizontal: 20 });
    expect(buttons(bad).map((n) => [n.props.label, n.props.variant])).toEqual([["Scan Again", "primary"]]);
  });
});

describe("App lock (Lock, LockNotRecognized, LockTooMany) and the privacy cover", () => {
  const gate = (lock: { locked: boolean; covered: boolean }, error: string | null = null, hosts: { conn: { status: string } }[] = [{ conn: { status: "open" } }]) => {
    const deps = uiDeps("ios", {
      "@/runtime": {
        useApp: () => ({ hosts }),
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

  it("the real mark, the title under it, the line under that", () => {
    expect(findAll(locked, (n) => n.type === "Mark")).toHaveLength(1);
    expect(style(byText(locked, "Rift is locked"))).toMatchObject({ fontSize: 16, marginTop: 24, textAlign: "center" });
    expect(style(byText(locked, "Your tabs stay connected."))).toMatchObject({ fontSize: 14, marginTop: 4, color: stubColors.textMuted });
    expect(findAll(locked, (n) => n.props.accessibilityRole === "alert")).toHaveLength(0);
  });
  // sweep B2 2026-12-11, class "copy that says nothing (or untrue)": the only computer refused this
  // phone and the lock screen still said its tabs stay connected
  it("the line is true for every state: connected, refused or offline, no computer", () => {
    const line = (hosts: { conn: { status: string } }[]) => gate({ locked: true, covered: false }, null, hosts);
    expect(byText(line([{ conn: { status: "failed" } }]), "Your tabs keep running on your computer.")).toBeTruthy();
    expect(byText(line([{ conn: { status: "failed" } }]), "Your tabs stay connected.")).toBeFalsy();
    expect(byText(line([{ conn: { status: "offline" } }, { conn: { status: "closed" } }]), "Your tabs keep running on your computers.")).toBeTruthy();
    expect(byText(line([{ conn: { status: "failed" } }, { conn: { status: "open" } }]), "Your tabs stay connected.")).toBeTruthy();
    const none = line([]);
    for (const t of ["Your tabs stay connected.", "Your tabs keep running on your computer.", "Your tabs keep running on your computers."]) expect(byText(none, t)).toBeFalsy();
  });
  // sweep D 2026-12-11: docs/remote-access.md quoted "Your tabs stay connected" as the lock screen's only line
  it("the docs quote the line for each state, as the screen draws it", () => {
    const docs = readFileSync(new URL("../../docs/remote-access.md", import.meta.url), "utf8").replace(/\s+/g, " ");
    const at = docs.indexOf("the lock screen shows");
    const lock = docs.slice(at, at + 400);
    for (const t of ["Your tabs stay connected.", "Your tabs keep running on your computer."]) expect(lock).toContain(`"${t}"`);
    expect(lock).toContain('"computers"');
    expect(lock).toContain("no line with no computer paired");
  });
  it("the error in red, centred, under the line", () => {
    for (const msg of ["Not recognized. Try again.", "Too many attempts. Unlock the device with its passcode, then try again."]) {
      const err = byText(gate({ locked: true, covered: false }, msg), msg)!;
      expect(err.props.accessibilityRole).toBe("alert");
      expect(style(err)).toMatchObject({ color: stubColors.error, fontSize: 14, textAlign: "center", marginTop: 12 });
    }
  });
  it("Unlock sits at the foot, full width, outside the scrolling middle", () => {
    const unlock = buttons(locked)[0]!;
    expect(unlock.props.variant).toBe("primary");
    const scroll = findAll(locked, (n) => n.type === "ScrollView")[0]!;
    expect(findAll(scroll, (n) => n.type === "Button")).toHaveLength(0);
    expect(style(parentOf(locked, unlock))).toMatchObject({ paddingTop: 12, paddingHorizontal: 20 });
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
    load("ui/ReleaseNotes.tsx", uiDeps("ios", { "@/changelog": { releaseName, releaseKey: (v: string, u: number) => `${v}-u${u}` }, "@/months": { MONTHS } })) as {
      releaseLabel: (r: object) => string;
      releaseDay: (d: string) => string;
      ReleaseList: (p: object) => unknown;
    };
  const latest = { version: "0.11.0", update: 0, date: "2026-12-07", summary: "The pane is calmer.", groups: [{ title: "New", items: [{ title: "Open a tab in a folder", text: "pick the folder." }] }, { title: "Fixed", items: [{ title: "Paths with spaces", text: "fish too." }] }] };
  const older = { version: "0.10.0", update: 5, date: "2026-12-06", summary: "Faster reconnects.", groups: [] };

  it("names a release: 0.10.0 · update 5 · Dec 6", () => {
    expect(notes().releaseLabel(older)).toBe("0.10.0 · update 5 · Dec 6");
    expect(notes().releaseDay("2026-01-31")).toBe("Jan 31");
    expect(notes().releaseDay("soon")).toBe("soon");
  });
  it("a plain list: each release's name in muted mono, its summary, then every note under its title; no cards", () => {
    const tree = render({ type: notes().ReleaseList, props: { releases: [latest, older], named: false, children: [] } });
    expect(style(byText(tree, "The pane is calmer."))).toMatchObject({ fontSize: 14, color: stubColors.textBright });
    // each kind under its icon, a title listed twice drawn once
    const heads = (r: object) => findAll(render({ type: notes().ReleaseList, props: { releases: [r], named: false, children: [] } }), (n) => n.type === "Icon").map((n) => [n.props.name, n.props.color]);
    const g = (title: string) => ({ title, items: [{ title: "a", text: "b" }] });
    expect(heads({ ...latest, groups: ["New", "Improved", "Fixed", "Improved", "Removed"].map(g) })).toEqual([["sparkle", stubColors.accent], ["improved", stubColors.success], ["bug", stubColors.textMuted], ["improved", stubColors.success]]);
    expect(notes().releaseLabel({ ...older, version: "Next version", update: 0, date: "" })).toBe("Next version");
    const item = findAll(tree, (n) => n.props.accessibilityLabel === "New: Open a tab in a folder — pick the folder.")[0]!;
    expect(findAll(tree, (n) => n.props.accessibilityLabel === "Fixed: Paths with spaces — fish too.")).toHaveLength(1);
    expect(findAll(tree, (n) => style(n).backgroundColor !== undefined || style(n).borderRadius !== undefined)).toHaveLength(0);
    expect(style(byText(item, "Open a tab in a folder"))).toMatchObject({ fontSize: 14, color: stubColors.textBright });
    expect(style(byText(item, "pick the folder."))).toMatchObject({ fontSize: 14, color: stubColors.textMuted });
    // the sheet names the first release in its subtitle, not in the list; the page names it too
    const names = (named: boolean) => findAll(render({ type: notes().ReleaseList, props: { releases: [latest, older], named, children: [] } }), (n) => n.type === "Text" && n.props.accessibilityRole === "header");
    expect(names(false).map(textOf)).toEqual(["0.10.0 · update 5 · Dec 6"]);
    expect(names(true).map(textOf)).toEqual(["0.11.0 · Dec 7", "0.10.0 · update 5 · Dec 6"]);
    expect(style(names(true)[0])).toMatchObject({ fontFamily: "mono", fontSize: 13, color: stubColors.textMuted, marginTop: 28, marginBottom: 12 });
  });
  it("the sheet: Done in its header (no footer button), 20 in, no All changes or lead line; the page names the first release", () => {
    const w = src("app/whats-new.tsx");
    expect(w).toContain('title="What’s new"');
    // R4: What's new has no primary; it closes with the sheet header's Done (R2)
    expect(w).not.toContain("footer=");
    expect(w).not.toContain("<Button");
    expect(w).toContain("body: { paddingHorizontal: 20, paddingTop: 8 }");
    expect(w).not.toContain("All changes");
    expect(w).not.toContain("Rift was updated");
    expect(src("app/changelog.tsx")).toContain("<ReleaseList releases={releases} named />");
  });
});

describe("An update that waits", () => {
  it("never asks over the work: no alert at the root (Settings has the row, settings-pages.test.ts)", () => {
    expect(src("app/_layout.tsx")).not.toMatch(/Alert\.alert|reloadAsync/);
  });
});

describe("the start pages' foot buttons at the largest text sizes", () => {
  it("cap their words at 200% (Cancel broke mid-word at AX5)", () => {
    for (const f of ["app/pair.tsx", "app/add.tsx", "app/scan.tsx", "ui/FirstRun.tsx", "ui/LockGate.tsx"]) {
      const s = src(f);
      const buttonsIn = s.match(/<Button\b[\s\S]*?\/>/g) ?? [];
      expect(buttonsIn.length, f).toBeGreaterThan(0);
      for (const b of buttonsIn) expect(b, f).toContain("maxFontSizeMultiplier={TEXT_FONT_SCALE}");
    }
  });
});

describe("Pair at the accessibility text sizes", () => {
  it("each line of the cards wraps in full width (the cards are columns: nothing beside a value to break it mid-word)", () => {
    const p = src("app/pair.tsx");
    expect(p).not.toContain("flexDirection: \"row\", justifyContent: \"space-between\"");
    expect(p).toMatch(/card: \{[^}]*gap: 4 \}/);
    expect(p).not.toContain("useStacked");
  });
});
