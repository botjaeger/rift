import { readdirSync, readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import type { ConnState } from "../src/protocol/client";
import { failureLabel, failureShort } from "../src/ui/connLabel";
import { awayTitle, hostLine, pathRows, refusal } from "../src/ui/connStatus";
import { hostDot } from "../src/ui/hostDot";
import { hostValue, placeWord } from "../src/ui/settingsText";
import { stubColors } from "./helpers/themeStub";
import { findAll, flat, load, render, uiDeps, type Node } from "./helpers/render";

// Sweep C2 (2026-12-11), class "A refusal shown as unreachable": Settings and a computer's page
// said "Can’t reach it" for a computer that refused this phone, and Computers, Home and the tab
// list offered Try again, which a refusal never answers. Every surface that shows a computer's
// state names the refusal in the red pill (the pane's top bar's), whose tap opens Connection.
// And "Rift quit" while Rift runs: remote access turned off on the computer is its own state.

const conn = (extra: Partial<ConnState> = {}): ConnState => ({
  status: "failed",
  attempt: 0,
  retryInMs: null,
  error: null,
  failure: null,
  address: null,
  path: null,
  paths: [],
  since: null,
  retryAt: null,
  closing: null,
  ...extra,
});

describe("a refusal by name, never as unreachable", () => {
  it("Settings and a computer's page say the pane's words", () => {
    expect(placeWord(conn({ failure: "key_mismatch" }))).toBe("Key mismatch");
    expect(placeWord(conn({ failure: "auth" }))).toBe("Pair again");
    expect(placeWord(conn({ failure: "version" }))).toBe("Update Rift");
    expect(placeWord(conn({ failure: "host_quit" }))).toBe("Rift quit");
    expect(placeWord(conn({ failure: "remote_off" }))).toBe("Remote access off");
    // only a computer that does not answer is out of reach
    expect(placeWord(conn({ failure: "gave_up" }))).toBe("Can’t reach it");
    expect(placeWord(conn({ failure: "unreachable" }))).toBe("Can’t reach it");
    expect(placeWord(conn({ status: "closed" }))).toBe("Can’t reach it");
    expect(hostValue(conn({ failure: "host_quit" }), null).text).toBe("Rift quit");
  });
  it("refusal() names only a refusal", () => {
    expect(refusal(conn({ failure: "auth" }))).toBe("Pair again");
    expect(refusal(conn({ failure: "key_mismatch" }))).toBe("Key mismatch");
    expect(refusal(conn({ failure: "version" }))).toBe("Update Rift");
    for (const f of ["gave_up", "unreachable", "host_quit", "remote_off"] as const) expect(refusal(conn({ failure: f }))).toBeNull();
    expect(refusal(conn({ status: "open", failure: "auth" }))).toBeNull();
  });
  it("an empty tab list's title says why", () => {
    expect(awayTitle(conn({ failure: "key_mismatch" }), "MacBook Pro")).toBe("Can’t connect to MacBook Pro");
    expect(awayTitle(conn({ failure: "host_quit" }), "MacBook Pro")).toBe("Rift quit on MacBook Pro");
    expect(awayTitle(conn({ failure: "remote_off" }), "MacBook Pro")).toBe("Remote access is off on MacBook Pro");
    expect(awayTitle(conn({ failure: "gave_up" }), "MacBook Pro")).toBe("Can’t reach MacBook Pro");
  });
});

describe("the red pill", () => {
  const { RefusedPill } = load("ui/RefusedPill.tsx", uiDeps("ios", { "./format": { spokenLabel: (...p: unknown[]) => p.filter(Boolean).join(", ") } })) as {
    RefusedPill: (p: object) => unknown;
  };
  it("reads red on its tint, says the computer and why, and its tap opens Connection", () => {
    const onPress = vi.fn();
    const tree = render({ type: RefusedPill, props: { word: "Key mismatch", name: "MacBook Pro", onPress, children: [] } }) as Node;
    const pill = findAll(tree, (n) => n.type === "Pressable")[0]!;
    expect(flat(pill.props.style)).toMatchObject({
      backgroundColor: stubColors.tints.errorBadge,
      borderRadius: 6,
      // grows with its word at the large text sizes
      minHeight: 32,
    });
    expect(pill.props.accessibilityLabel).toBe("MacBook Pro, Key mismatch");
    expect(findAll(pill, (n) => n.type === "Text").map((t) => flat(t.props.style).color)).toEqual([stubColors.error]);
    (pill.props.onPress as () => void)();
    expect(onPress).toHaveBeenCalledTimes(1);
  });
});

describe("every surface that shows a computer's state draws a refusal as the red pill", () => {
  const root = new URL("../src/", import.meta.url);
  const read = (p: string) => readFileSync(new URL(p, root), "utf8");
  // where the state is drawn: the dot (hostDot), the line (hostLine) or the word (placeWord)
  const files = (readdirSync(root, { recursive: true }) as string[]).filter((f) => /\.tsx$/.test(f) && /\b(hostDot|hostLine|hostValue|placeWord)\(/.test(read(f)));
  // the pane's top bar has its own pill (sweep-B3-refusal); This pane's Connection row is a dot
  // inside the row that opens Connection; Connection itself says the refusal's sentence in red
  const own = new Set(["app/host/[key]/pane/[id].tsx", "app/this-pane.tsx", "ui/ConnectionPage.tsx"]);
  it("finds the surfaces", () => {
    expect(files.filter((f) => !own.has(f)).sort()).toEqual(["app/computer.tsx", "app/switch-computer.tsx", "ui/AllTabs.tsx", "ui/Home.tsx", "ui/HostRow.tsx"]);
  });
  it("Home names it in its header, in red, and gives the page's one action to Connection", () => {
    const src = readFileSync(new URL("../src/ui/Home.tsx", import.meta.url), "utf8");
    expect(src).toContain('(refusal(host.conn) ?? (trying ? "Connecting" : "Offline"))');
    expect(src).toContain("refusal(host.conn) !== null && styles.red");
    expect(src).toMatch(/if \(refusal\(host\.conn\) !== null\)\s*return <Message title=\{awayTitle\(host\.conn, name\)\}[^>]*action="Open Connection"/);
  });
  it.each(files.filter((f) => !own.has(f) && f !== "ui/Home.tsx"))("%s names a refusal in the RefusedPill", (f) => {
    const src = read(f);
    expect(src).toContain("refusal(");
    expect(src).toContain("<RefusedPill");
  });
  it("Connection has the fix a revoked pairing needs: Pair again", () => {
    const page = read("ui/ConnectionPage.tsx");
    expect(page).toContain('host.conn.failure === "auth" ? (');
    expect(page).toContain('<Button label="Pair Again" variant="primary"');
    expect(page).toContain('onPress={() => router.push("/scan")}');
  });
});

describe("remote access turned off on the computer: its own state, never “Rift quit”", () => {
  const off = conn({ failure: "remote_off" });
  it("each status line names it, with its fix", () => {
    expect(failureShort(off)).toBe("Remote access off");
    expect(failureLabel(off)).toBe("Remote access is off on this computer. Turn it on in Rift there (Settings › Remote access), then tap Try Again.");
    expect(hostLine(off, 0, null)).toMatchObject({ text: "Remote access is off on this computer", tone: "dim", retry: true, hint: "Turn it on in Rift there (Settings › Remote access), then tap Try Again." });
  });
  it("a grey dot (the person's own doing), and its paths not tried", () => {
    expect(hostDot({ conn: off } as never)).toBe("textDim");
    const rows = pathRows({ ...off, paths: [{ path: { kind: "lan", address: "10.0.0.2:7878" }, state: "ok", error: null, waitedMs: null, latencyMs: null, reached: false }] });
    expect(rows.map((r) => r.note)).toEqual(["Not tried yet"]);
  });
});
